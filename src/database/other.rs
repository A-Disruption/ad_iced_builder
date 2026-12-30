//! Reads a database that was not made here, to start a project from. The file
//! is only looked at: what is in it is copied.

use super::quoted;
use super::store::{read_as, written};
use crate::enum_builder::{FieldType, TypeSystem, validate_field_name, validate_type_name};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// What there is in the file.
#[derive(Clone, Default, PartialEq)]
pub struct Found {
    pub tables: Vec<FoundTable>,
    /// What was left out, and why.
    pub notes: Vec<String>,
}

impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let counts = self.tables.iter().map(|table| (&table.name, table.rows.len()));
        f.debug_map().entries(counts).finish()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundTable {
    /// What a struct for its rows would be called.
    pub name: String,
    /// What it is called in the file.
    pub table: String,
    /// The fields that have the key of a row in another table, with that.
    pub links: Vec<(usize, String)>,
    /// Which of the fields tells the rows apart.
    pub key: usize,
    pub fields: Vec<(String, FieldType)>,
    pub rows: Vec<Vec<Option<String>>>,
}

/// One column as SQLite describes it.
struct Column {
    name: String,
    declared: String,
    is_key: bool,
}

pub fn read(path: &Path) -> Result<Found, String> {
    let said = |error: rusqlite::Error| format!("The file cannot be read: {error}");
    // Someone may have it open, and then the last changes are in another file.
    // If not, nothing at all is written next to it this way.
    let busy = path.with_file_name(format!(
        "{}-wal",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let mut flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    let mut name = path.to_string_lossy().into_owned();
    if !busy.exists() {
        flags |= OpenFlags::SQLITE_OPEN_URI;
        let path = name.replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23");
        name = format!("file:///{}?immutable=1", path.trim_start_matches('/'));
    }
    let file = Connection::open_with_flags(&name, flags).map_err(said)?;

    let mut list = file
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' \
             ESCAPE '\\' AND name <> '_builder' AND sql NOT LIKE 'CREATE VIRTUAL%' ORDER BY rowid",
        )
        .map_err(said)?;
    let tables: Vec<String> = list
        .query_map([], |row| row.get(0))
        .and_then(Iterator::collect)
        .map_err(said)?;

    let mut found = Found::default();
    let mut left = crate::logic::run::MOST_ROWS;
    for table in tables {
        let one = read_table(&file, &table, &mut left, &mut found.notes).map_err(said)?;
        found.tables.extend(one);
    }
    match found.tables.is_empty() {
        true => Err("There are no tables in this file".to_string()),
        false => Ok(found),
    }
}

fn read_table(
    file: &Connection,
    table: &str,
    left: &mut usize,
    notes: &mut Vec<String>,
) -> rusqlite::Result<Option<FoundTable>> {
    let mut about = file.prepare(&format!("PRAGMA table_info({})", quoted(table)))?;
    let columns: Vec<Column> = about
        .query_map([], |row| {
            Ok(Column {
                name: row.get(1)?,
                declared: row.get::<_, String>(2)?.to_uppercase(),
                is_key: row.get::<_, i64>(5)? > 0,
            })
        })?
        .collect::<Result<_, _>>()?;

    let mut query = file.prepare(&format!("SELECT * FROM {} LIMIT {left}", quoted(table)))?;
    let cells: Vec<Vec<Value>> = query
        .query_map([], |row| (0..columns.len()).map(|at| row.get(at)).collect())?
        .collect::<Result<_, _>>()?;
    let all: i64 =
        file.query_row(&format!("SELECT count(*) FROM {}", quoted(table)), [], |row| row.get(0))?;
    if all as usize > cells.len() {
        notes.push(format!("Only {} of the {all} rows of {table} were copied", cells.len()));
    }
    *left -= cells.len();

    // One that takes several columns, or not the key, cannot be a link.
    let mut foreign = file.prepare(
        "SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1) f \
         WHERE (SELECT count(*) FROM pragma_foreign_key_list(?1) g WHERE g.id = f.id) = 1 \
         AND (\"to\" IS NULL OR EXISTS (SELECT 1 FROM pragma_table_info(f.\"table\") t \
              WHERE t.pk = 1 AND t.name = f.\"to\" COLLATE NOCASE))",
    )?;
    let foreign: Vec<(String, String)> = foreign
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut links = Vec::new();

    let mut fields: Vec<(String, FieldType)> = Vec::new();
    let mut rows = vec![Vec::new(); cells.len()];
    let keys: Vec<_> = columns.iter().filter(|column| column.is_key).collect();
    let mut key = None;
    for (at, column) in columns.iter().enumerate() {
        let is_blob = |row: &Vec<Value>| matches!(row[at], Value::Blob(_));
        if column.declared.contains("BLOB") || cells.iter().any(is_blob) {
            notes.push(format!("{}.{} was left out, as it is not text", table, column.name));
            continue;
        }
        let values: Vec<_> = cells.iter().map(|row| written(row[at].clone())).collect();
        let kind = kind_of(&column.declared, &values);
        let ty = field_type(kind);
        if column.is_key && keys.len() == 1 && super::can_be_key(&ty) {
            key = Some(fields.len());
        }
        let is_it = |(from, _): &&(String, String)| from.eq_ignore_ascii_case(&column.name);
        if let Some((_, to)) = foreign.iter().find(is_it) {
            links.push((fields.len(), to.clone()));
        }
        let ty = match values.iter().any(Option::is_none) {
            true => FieldType::Option(Box::new(ty)),
            false => ty,
        };
        let name = unused(field_name(&column.name), |name| fields.iter().any(|f| f.0 == name));
        fields.push((name, ty));
        for (row, value) in rows.iter_mut().zip(values) {
            row.push(value.and_then(|value| read_as(&value, kind)));
        }
    }
    let key = key.unwrap_or_else(|| {
        let name = unused("id".to_string(), |name| fields.iter().any(|f| f.0 == name));
        fields.insert(0, (name, FieldType::I64));
        links.iter_mut().for_each(|(at, _)| *at += 1);
        for (at, row) in rows.iter_mut().enumerate() {
            row.insert(0, Some((at + 1).to_string()));
        }
        0
    });
    // Nothing can be told apart by an empty key.
    if matches!(fields[key].1, FieldType::Option(_)) {
        notes.push(format!("{table} was left out, as some of its rows have no key"));
        return Ok(None);
    }
    Ok(Some(FoundTable { name: type_name(table), table: table.to_string(), links, key, fields, rows }))
}

/// What a column holds, going by how it is declared and what is in it.
fn kind_of(declared: &str, values: &[Option<String>]) -> &'static str {
    let fits = |kind: &str| values.iter().flatten().all(|value| read_as(value, kind).is_some());
    let has = |words: &[&str]| words.iter().any(|word| declared.contains(word));

    let likely: &[&str] = if has(&["BOOL"]) {
        &["yes_no", "whole"]
    } else if has(&["DATETIME", "TIMESTAMP"]) {
        &["date_time", "whole"]
    } else if has(&["DATE"]) {
        &["date", "whole"]
    } else if has(&["INT"]) {
        &["whole", "real"]
    } else if has(&["REAL", "FLOA", "DOUB"]) {
        &["real"]
    } else if has(&["DEC", "NUMERIC", "MONEY"]) {
        &["decimal", "real"]
    } else if values.iter().flatten().next().is_none() {
        match has(&["UUID", "GUID"]) {
            true => &["uuid"],
            false => &[],
        }
    } else if values.iter().flatten().all(|value| value.trim().len() == 10) {
        &["date"]
    } else {
        &["uuid", "date_time"]
    };
    likely.iter().copied().find(|kind| fits(kind)).unwrap_or("text")
}

fn field_type(kind: &str) -> FieldType {
    match kind {
        "whole" => FieldType::I64,
        "real" => FieldType::F64,
        "yes_no" => FieldType::Bool,
        "decimal" => FieldType::Decimal,
        "date" => FieldType::Date,
        "date_time" => FieldType::DateTime,
        "uuid" => FieldType::Uuid,
        _ => FieldType::String,
    }
}

fn words(name: &str) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let snake = super::snake(&clean);
    let words: Vec<_> = snake.split('_').filter(|word| !word.is_empty()).collect();
    match words.join("_") {
        name if name.starts_with(|c: char| c.is_ascii_digit()) => format!("n{name}"),
        name if name.is_empty() => "unnamed".to_string(),
        name => name,
    }
}

fn field_name(column: &str) -> String {
    let name = words(column);
    match validate_field_name(&name) {
        Ok(()) => name,
        Err(_) => format!("{name}_value"),
    }
}

/// `order_items` holds an `OrderItem` in every row.
fn type_name(table: &str) -> String {
    let name = words(table);
    let one = match name.as_str() {
        name if name.ends_with("ies") && name.len() > 4 => format!("{}y", &name[..name.len() - 3]),
        name if ["sses", "xes", "ches", "shes"].iter().any(|end| name.ends_with(end)) => {
            name[..name.len() - 2].to_string()
        }
        name if name.ends_with('s') && !["ss", "us", "is"].iter().any(|e| name.ends_with(e)) => {
            name[..name.len() - 1].to_string()
        }
        name => name.to_string(),
    };
    let name: String = one
        .split('_')
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect();
    match validate_type_name(&name) {
        Ok(()) => name,
        Err(_) => format!("{name}Row"),
    }
}

fn unused(base: String, taken: impl Fn(&str) -> bool) -> String {
    std::iter::once(base.clone())
        .chain((2..).map(|number| format!("{base}_{number}")))
        .find(|name| !taken(name))
        .expect("there is always another number")
}

/// Gives the project a struct for each table, and says what to put in them.
pub fn add(types: &mut TypeSystem, found: &Found) -> Result<Vec<uuid::Uuid>, String> {
    let mut made = Vec::new();
    for table in &found.tables {
        let name = unused(table.name.clone(), |name| {
            types.get_struct_by_name(name).is_some() || types.get_enum_by_name(name).is_some()
        })
        .replace('_', "");
        let id = types.add_struct(name)?;
        for (name, ty) in &table.fields {
            types.add_struct_field(id, name.clone(), ty.clone())?;
        }
        let def = types.structs.get_mut(&id).expect("it was just added");
        def.table = Some(crate::enum_builder::TableDef { key: def.fields[table.key].id, shown: None });
        made.push(id);
    }
    // Now that every struct is there. A link has to be of the same type as
    // the key it points at.
    for (table, id) in found.tables.iter().zip(&made) {
        for (at, other) in &table.links {
            let Some(to) = found.tables.iter().position(|table| table.table.eq_ignore_ascii_case(other)) else {
                continue;
            };
            let key = types.key_type(made[to]).clone();
            let field = &mut types.structs.get_mut(id).expect("it was added").fields[*at];
            if *at != table.key && *field.field_type.base() == key {
                field.field_type = field.field_type.with_base(&FieldType::Link(made[to]));
            }
        }
    }
    Ok(made)
}
