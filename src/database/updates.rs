//! The SQL that brings a file's tables up to date with a project.
//!
//! Nothing here deletes what a user put in. A column or table the project no
//! longer has stays behind, marked as gone, and takes up its place again if
//! it comes back.

use super::{Column, Kind, Schema, Table, quoted, text_literal};
use uuid::Uuid;

/// What a table is called while its key is changed.
const UNUSED: &str = "old_";

/// The tables after an update, with those left behind, and the SQL for it.
pub fn updates(from: &Schema, to: &Schema) -> (Schema, String) {
    let mut sql = String::new();
    let mut now = from.clone();
    for table in &mut now.tables {
        table.gone = to.table(table.id).is_none();
    }
    for wanted in &to.tables {
        match now.tables.iter().position(|table| table.id == wanted.id) {
            Some(at) => change(&mut now, at, wanted, &mut sql),
            None => {
                move_away(&mut now, &wanted.name, wanted.id, &mut sql);
                sql += &wanted.create();
                now.tables.push(wanted.clone());
            }
        }
    }
    (now, sql)
}

/// A name nothing else has.
fn unused(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let name = format!("{UNUSED}{name}");
    std::iter::once(name.clone())
        .chain((2..).map(|number| format!("{name}_{number}")))
        .find(|name| !taken(name))
        .expect("there is always another number")
}

/// Has the table that is called this, if it is another one, go by a name
/// nobody wants.
fn move_away(now: &mut Schema, name: &str, id: Uuid, sql: &mut String) {
    let Some(at) = now.tables.iter().position(|table| table.name == name && table.id != id) else {
        return;
    };
    let free = unused(name, |name| now.tables.iter().any(|table| table.name == name));
    *sql += &format!("ALTER TABLE {} RENAME TO {};\n", quoted(name), quoted(&free));
    now.tables[at].name = free;
}

fn change(now: &mut Schema, at: usize, wanted: &Table, sql: &mut String) {
    if now.tables[at].name != wanted.name {
        move_away(now, &wanted.name, wanted.id, sql);
        let table = &mut now.tables[at];
        *sql +=
            &format!("ALTER TABLE {} RENAME TO {};\n", quoted(&table.name), quoted(&wanted.name));
        table.name = wanted.name.clone();
    }

    let old = &now.tables[at];
    let its_key = old.columns.iter().find(|column| column.id == old.key);
    let same_key = old.key == wanted.key
        && its_key.is_some_and(|key| key.kind.sql() == wanted.key().kind.sql())
        && its_key.is_some_and(|key| key.kind == wanted.key().kind);
    if !same_key {
        return make_again(now, at, wanted, sql);
    }

    let table = &mut now.tables[at];
    let name = quoted(&table.name);
    for column in &mut table.columns {
        column.gone = !wanted.columns.iter().any(|other| other.id == column.id);
    }
    for new in &wanted.columns {
        // Whoever has the name now has to give it up.
        let holds = |column: &Column| column.name == new.name && column.id != new.id;
        if let Some(other) = table.columns.iter().position(holds) {
            rename_column(table, other, None, sql);
        }
        let Some(at) = table.columns.iter().position(|column| column.id == new.id) else {
            *sql += &format!("ALTER TABLE {name} ADD COLUMN {};\n", new.sql());
            table.columns.push(new.clone());
            continue;
        };
        if table.columns[at].name != new.name {
            rename_column(table, at, Some(&new.name), sql);
        }
        let old = table.columns[at].clone();
        if old.optional != new.optional || old.kind.name_of_type() != new.kind.name_of_type() {
            // A column cannot get another type, so another takes its place.
            rename_column(table, at, None, sql);
            let before = table.columns[at].name.clone();
            let instead = match new.optional {
                true => "NULL".to_string(),
                false => text_literal(&new.kind.blank()),
            };
            *sql += &format!(
                "ALTER TABLE {name} ADD COLUMN {};\nUPDATE {name} SET {} = {};\n",
                new.sql(),
                quoted(&new.name),
                match new.link {
                    Some(_) => as_key(&quoted(&before), &new.kind, &instead),
                    None => converted(&quoted(&before), &old.kind, &new.kind, &instead),
                },
            );
            if old.kind.name_of_type() == new.kind.name_of_type() {
                // Every value came along.
                *sql += &format!("ALTER TABLE {name} DROP COLUMN {};\n", quoted(&before));
                table.columns[at] = new.clone();
            } else {
                table.columns[at].id = Uuid::new_v4();
                table.columns[at].gone = true;
                table.columns.push(new.clone());
            }
            continue;
        }
        rename_values(&name, &old, new, sql);
        table.columns[at] = new.clone();
    }
    // In the order of the struct, with what was left behind last.
    let place = |column: &Column| wanted.columns.iter().position(|other| other.id == column.id);
    table.columns.sort_by_key(|column| place(column).unwrap_or(usize::MAX));
}

fn rename_column(table: &mut Table, at: usize, to: Option<&str>, sql: &mut String) {
    let old = table.columns[at].name.clone();
    let new = match to {
        Some(name) => name.to_string(),
        None => unused(&old, |name| table.columns.iter().any(|column| column.name == name)),
    };
    *sql += &format!(
        "ALTER TABLE {} RENAME COLUMN {} TO {};\n",
        quoted(&table.name),
        quoted(&old),
        quoted(&new)
    );
    table.columns[at].name = new;
}

/// SQL for the key of a row as another kind of value.
fn as_key(cell: &str, to: &Kind, instead: &str) -> String {
    format!("coalesce(as_key({cell}, {}), {instead})", text_literal(&to.name()))
}

/// SQL for a cell as another kind of value.
fn converted(cell: &str, from: &Kind, to: &Kind, instead: &str) -> String {
    let renamed = renamed(cell, from, to);
    let cell = renamed.as_deref().unwrap_or(cell);
    let is_packed = |kind: &Kind| matches!(kind, Kind::Packed { .. });
    match (is_packed(from), is_packed(to)) {
        (true, true) => format!("coalesce({cell}, {instead})"),
        (false, true) => format!("CASE WHEN {cell} IS NULL THEN {instead} ELSE json_object('value', CAST({cell} AS TEXT)) END"),
        (true, false) => format!(
            "read_as(json_extract({cell}, '$.value'), {}, {instead})",
            text_literal(&to.name())
        ),
        _ => format!("read_as({cell}, {}, {instead})", text_literal(&to.name())),
    }
}

/// SQL for a cell with the names in it that its kind has now, if any of them
/// is another one.
fn renamed(cell: &str, from: &Kind, to: &Kind) -> Option<String> {
    if let (
        Kind::Packed { inside: old, variants: old_variants },
        Kind::Packed { inside: new, variants: new_variants },
    ) = (from, to)
    {
        let fields = old.iter().filter_map(|(id, old)| {
            let (_, new) = new.iter().find(|(other, new)| other == id && new != old)?;
            Some(serde_json::json!([old, new]))
        });
        let names = old_variants.iter().filter_map(|(id, place, old)| {
            let (_, _, new) = new_variants.iter().find(|(o, _, new)| o == id && new != old)?;
            Some(serde_json::json!([place, old, new]))
        });
        let all: Vec<_> = fields.chain(names).collect();
        let list = serde_json::Value::from(all.clone()).to_string();
        return (!all.is_empty()).then(|| format!("rename_inside({cell}, {})", text_literal(&list)));
    }
    let new = to.choices();
    let changed: Vec<_> = from
        .choices()
        .into_iter()
        .filter_map(|(id, old)| {
            let (_, new) = new.iter().find(|(other, new)| *other == id && *new != old)?;
            Some((text_literal(old), text_literal(new)))
        })
        .collect();
    if changed.is_empty() {
        return None;
    }
    let whens = |value: &str| {
        let whens = changed.iter().map(|(old, new)| format!(" WHEN {old} THEN {new}"));
        format!("CASE {value}{} ELSE {value} END", whens.collect::<String>())
    };
    Some(match from {
        Kind::Packed { .. } => {
            let value = whens(&format!("json_extract({cell}, '$.value')"));
            format!("json_set({cell}, '$.value', {value})")
        }
        _ => whens(cell),
    })
}

/// Follows the names that are inside the cells of a column.
fn rename_values(table: &str, old: &Column, new: &Column, sql: &mut String) {
    let cell = quoted(&new.name);
    if let Some(renamed) = renamed(&cell, &old.kind, &new.kind) {
        *sql += &format!("UPDATE {table} SET {cell} = {renamed};\n");
    }
}

/// SQLite cannot give a table another key, so another table takes its place.
fn make_again(now: &mut Schema, at: usize, wanted: &Table, sql: &mut String) {
    let old = now.tables[at].clone();
    let free = unused(&old.name, |name| now.tables.iter().any(|table| table.name == name));
    *sql += &format!("ALTER TABLE {} RENAME TO {};\n", quoted(&old.name), quoted(&free));
    *sql += &wanted.create();
    let cells = wanted.columns.iter().map(|new| {
        let before = old.columns.iter().find(|column| column.id == new.id);
        let is_key = new.id == wanted.key;
        let instead = match (&new.kind, is_key, new.optional) {
            (Kind::Whole, true, _) => "rowid".to_string(),
            (_, true, _) => NEW_UUID.to_string(),
            (_, _, true) => "NULL".to_string(),
            _ => text_literal(&new.kind.blank()),
        };
        match before {
            // The same everywhere, so that what belongs to a row still does.
            Some(before) if is_key => as_key(&quoted(&before.name), &new.kind, &instead),
            Some(before) => converted(&quoted(&before.name), &before.kind, &new.kind, &instead),
            None => instead,
        }
    });
    // Two rows cannot have the same key. The other one is still in the old
    // table.
    *sql += &format!(
        "INSERT OR IGNORE INTO {} ({}) SELECT {} FROM {} ORDER BY rowid;\n",
        quoted(&wanted.name),
        wanted.names().join(", "),
        cells.collect::<Vec<_>>().join(", "),
        quoted(&free)
    );
    let mut old = old;
    (old.id, old.name, old.gone) = (Uuid::new_v4(), free, true);
    now.tables[at] = wanted.clone();
    now.tables.push(old);
}

const NEW_UUID: &str = "lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || \
    substr(hex(randomblob(2)), 2) || '-a' || substr(hex(randomblob(2)), 2) || '-' || \
    hex(randomblob(6)))";
