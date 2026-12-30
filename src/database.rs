//! The tables behind the structs that are kept in a database.
//!
//! [`Schema`] says what the tables look like, for the file. [`rust`] writes
//! how a struct becomes a row and back, for the exported application and the
//! preview alike.

pub mod other;
pub mod store;
pub mod test_db;
pub mod updates;

#[cfg(test)]
mod tests;

use crate::enum_builder::{EnumDef, FieldDef, FieldType, StructDef, TypeId, TypeSystem};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use uuid::Uuid;

/// Every table of a project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Schema {
    pub tables: Vec<Table>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// The struct its rows are.
    pub id: Uuid,
    pub name: String,
    /// The column that tells its rows apart.
    pub key: Uuid,
    pub columns: Vec<Column>,
    /// Whether the project no longer has it, and only its rows are left.
    #[serde(default)]
    pub gone: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    /// The field it holds.
    pub id: Uuid,
    pub name: String,
    pub kind: Kind,
    pub optional: bool,
    /// Whether the project no longer has it, and only its values are left.
    #[serde(default)]
    pub gone: bool,
}

/// What a column holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Text,
    Whole,
    Real,
    YesNo,
    Decimal,
    Date,
    DateTime,
    Uuid,
    /// One of some names.
    Choice(Vec<(Uuid, String)>),
    /// Something with other values in it, which have names of their own: what
    /// they are of, and where they are.
    Packed {
        inside: Vec<(String, String)>,
        /// The variants the values can be: what they are of, where, and what
        /// they are called.
        #[serde(default)]
        variants: Vec<(String, String, String)>,
    },
}

/// Words SQL has a use for.
const RESERVED: &str = " add all alter and as asc between by case check collate column commit \
    constraint create current_date current_time current_timestamp default deferrable delete desc \
    distinct drop else end escape except exists foreign from group having if in index insert \
    intersect into is isnull join key left like limit not notnull null offset on or order outer \
    primary references right rowid select set table temp then to transaction trigger union unique \
    update using values view when where with ";

/// A name as SQL takes it.
pub fn quoted(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    match plain && !RESERVED.contains(&format!(" {} ", name.to_lowercase())) {
        true => name.to_string(),
        false => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

fn text_literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

impl Kind {
    fn of(ty: &FieldType, types: &TypeSystem) -> Self {
        match ty {
            FieldType::String => Self::Text,
            FieldType::F32 | FieldType::F64 => Self::Real,
            FieldType::I32
            | FieldType::I64
            | FieldType::U32
            | FieldType::U64
            | FieldType::Usize => Self::Whole,
            FieldType::Bool => Self::YesNo,
            FieldType::Date => Self::Date,
            FieldType::DateTime => Self::DateTime,
            FieldType::Decimal => Self::Decimal,
            FieldType::Uuid => Self::Uuid,
            FieldType::CustomEnum(id) => match types.get_enum(*id).filter(|def| is_plain(def)) {
                Some(def) => {
                    Self::Choice(def.variants.iter().map(|v| (v.id, v.name.clone())).collect())
                }
                None => Self::packed(ty, types),
            },
            _ => Self::packed(ty, types),
        }
    }

    fn packed(ty: &FieldType, types: &TypeSystem) -> Self {
        let (mut inside, mut variants) = (Vec::new(), Vec::new());
        let at = (String::new(), "value".to_string());
        names_inside(ty, types, at, &mut Vec::new(), &mut inside, &mut variants);
        Self::Packed { inside, variants }
    }

    /// What there is to choose from, by what it is of.
    pub fn choices(&self) -> Vec<(String, &str)> {
        match self {
            Self::Choice(names) => {
                names.iter().map(|(id, name)| (id.to_string(), name.as_str())).collect()
            }
            Self::Packed { variants, .. } => variants
                .iter()
                .filter(|(_, place, _)| place == "value")
                .map(|(id, _, name)| (id.trim_start_matches('=').to_string(), name.as_str()))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Its name, whatever there is to choose from or inside it.
    pub fn name_of_type(&self) -> String {
        match self {
            Self::Choice(_) => "choice".to_string(),
            Self::Packed { .. } => "packed".to_string(),
            kind => kind.name(),
        }
    }

    /// What SQLite calls it.
    fn sql(&self) -> &'static str {
        match self {
            Self::Whole | Self::YesNo => "INTEGER",
            Self::Real => "REAL",
            _ => "TEXT",
        }
    }

    /// The name [`store::read_as`] knows it by.
    pub fn name(&self) -> String {
        match self {
            Self::Text | Self::Packed { .. } => "text".to_string(),
            Self::Whole => "whole".to_string(),
            Self::Real => "real".to_string(),
            Self::YesNo => "yes_no".to_string(),
            Self::Decimal => "decimal".to_string(),
            Self::Date => "date".to_string(),
            Self::DateTime => "date_time".to_string(),
            Self::Uuid => "uuid".to_string(),
            Self::Choice(names) => {
                let names: Vec<_> = names.iter().map(|(_, name)| name.as_str()).collect();
                format!("one of {}", names.join(" "))
            }
        }
    }

    /// What a cell starts as. The same as in Rust.
    pub fn blank(&self) -> String {
        match self {
            Self::Text => String::new(),
            Self::Whole | Self::Real | Self::YesNo | Self::Decimal => "0".to_string(),
            Self::Date => "1970-01-01".to_string(),
            Self::DateTime => "1970-01-01T00:00:00".to_string(),
            Self::Uuid => Uuid::nil().to_string(),
            Self::Choice(names) => names.first().map(|(_, name)| name.clone()).unwrap_or_default(),
            Self::Packed { .. } => "{}".to_string(),
        }
    }
}

/// The fields inside a value, by their IDs and by their names, with what is
/// further in after what holds it.
fn names_inside(
    ty: &FieldType,
    types: &TypeSystem,
    (ids, names): (String, String),
    held: &mut Vec<TypeId>,
    all: &mut Vec<(String, String)>,
    variants: &mut Vec<(String, String, String)>,
) {
    match ty {
        FieldType::Option(inner) => names_inside(inner, types, (ids, names), held, all, variants),
        FieldType::Vec(inner) => {
            let at = (format!("{ids}.*"), format!("{names}.*"));
            names_inside(inner, types, at, held, all, variants);
        }
        _ => {
            // A type can hold a list of itself, which has no end.
            let Some(id) = ty.custom().filter(|id| !held.contains(id)) else { return };
            let fields: Vec<&FieldDef> = match id {
                TypeId::Struct(id) => types.get_struct(id).into_iter().flat_map(|def| &def.fields).collect(),
                TypeId::Enum(id) => types
                    .get_enum(id)
                    .into_iter()
                    .flat_map(|def| def.variants.iter().flat_map(|variant| &variant.fields))
                    .collect(),
            };
            if let TypeId::Enum(id) = id {
                let its = types.get_enum(id).into_iter().flat_map(|def| &def.variants);
                variants.extend(
                    its.map(|one| (format!("{ids}={}", one.id), names.clone(), one.name.clone())),
                );
            }
            held.push(id);
            for field in fields {
                let (ids, names) =
                    (format!("{ids}.{}", field.id), format!("{names}.{}", field.name));
                all.push((ids.clone(), names.clone()));
                names_inside(&field.field_type, types, (ids, names), held, all, variants);
            }
            held.pop();
        }
    }
}

impl Column {
    /// How it is declared. A column always has something to start with, so
    /// that it can be added to a table with rows, and be left behind.
    fn sql(&self) -> String {
        let (name, kind) = (quoted(&self.name), self.kind.sql());
        match self.optional {
            true => format!("{name} {kind}"),
            false => {
                let blank = match self.kind.sql() {
                    "TEXT" => text_literal(&self.kind.blank()),
                    _ => self.kind.blank(),
                };
                format!("{name} {kind} NOT NULL DEFAULT {blank}")
            }
        }
    }
}

impl Table {
    pub fn key(&self) -> &Column {
        self.columns.iter().find(|column| column.id == self.key).expect("a table has its key")
    }

    fn names(&self) -> Vec<String> {
        self.columns.iter().map(|column| quoted(&column.name)).collect()
    }

    pub fn create(&self) -> String {
        let columns = self.columns.iter().map(|column| match column.id == self.key {
            true => format!("    {} {} NOT NULL PRIMARY KEY", quoted(&column.name), column.kind.sql()),
            false => format!("    {}", column.sql()),
        });
        let columns = columns.collect::<Vec<_>>().join(",\n");
        format!("CREATE TABLE {} (\n{columns}\n) STRICT;\n", quoted(&self.name))
    }

    pub fn select(&self) -> String {
        format!("SELECT {} FROM {} ORDER BY rowid", self.names().join(", "), quoted(&self.name))
    }

    pub fn insert(&self) -> String {
        let places: Vec<_> = (1..=self.columns.len()).map(|at| format!("?{at}")).collect();
        format!(
            "INSERT INTO {} ({}) VALUES ({})",
            quoted(&self.name),
            self.names().join(", "),
            places.join(", ")
        )
    }

    /// Takes a row's values and then the key it had.
    pub fn update(&self) -> String {
        let names = self.names();
        let set: Vec<_> =
            names.iter().enumerate().map(|(at, name)| format!("{name} = ?{}", at + 1)).collect();
        format!(
            "UPDATE {} SET {} WHERE {} = ?{}",
            quoted(&self.name),
            set.join(", "),
            quoted(&self.key().name),
            names.len() + 1
        )
    }

    pub fn delete(&self) -> String {
        format!("DELETE FROM {} WHERE {} = ?1", quoted(&self.name), quoted(&self.key().name))
    }

    pub fn clear(&self) -> String {
        format!("DELETE FROM {}", quoted(&self.name))
    }
}

/// `OrderItem` as `order_item`.
pub fn snake(name: &str) -> String {
    let mut out = String::new();
    let mut before = '_';
    for c in name.chars() {
        if c.is_uppercase() && (before.is_lowercase() || before.is_ascii_digit()) {
            out.push('_');
        }
        out.extend(c.to_lowercase());
        before = c;
    }
    out
}

fn is_plain(def: &EnumDef) -> bool {
    def.variants.iter().all(|variant| variant.fields.is_empty())
}

/// The field that tells the rows of a struct apart, if it is kept in a table.
pub fn key(def: &StructDef) -> Option<&FieldDef> {
    let key = def.table.as_ref()?.key;
    def.fields.iter().find(|field| field.id == key && can_be_key(&field.field_type))
}

pub fn can_be_key(ty: &FieldType) -> bool {
    matches!(
        ty,
        FieldType::Uuid
            | FieldType::String
            | FieldType::I32
            | FieldType::I64
            | FieldType::U32
            | FieldType::U64
            | FieldType::Usize
    )
}

impl Schema {
    pub fn of(types: &TypeSystem) -> Self {
        let mut taken = BTreeSet::new();
        let kept = types.all_structs().into_iter().filter_map(|def| Some((def, key(def)?.id)));
        let tables = kept
            .map(|(def, key)| {
                let name = crate::templates::from_struct::plural(&snake(&def.name));
                let name = std::iter::once(name.clone())
                    .chain((2..).map(|number| format!("{name}_{number}")))
                    .find(|name| taken.insert(name.clone()))
                    .expect("there is always another number");
                let columns = def.fields.iter().map(|field| {
                    let (inner, optional) = match &field.field_type {
                        FieldType::Option(inner) => (&**inner, true),
                        whole => (whole, false),
                    };
                    Column {
                        id: field.id,
                        name: field.name.clone(),
                        kind: Kind::of(inner, types),
                        optional,
                        gone: false,
                    }
                });
                Table { id: def.id, name, key, columns: columns.collect(), gone: false }
            })
            .collect();
        Self { tables }
    }

    pub fn table(&self, id: Uuid) -> Option<&Table> {
        self.tables.iter().find(|table| table.id == id)
    }
}

// ─── Rust for the rows ───────────────────────────────────────────────────────

/// Rust that turns a value into the text of its cell. `place` can be looked
/// at; `value` is the value itself.
fn written(ty: &FieldType, place: &str, value: &str, types: &TypeSystem) -> String {
    match ty {
        FieldType::String => format!("{place}.clone()"),
        FieldType::Bool => format!("if {value} {{ \"1\".to_string() }} else {{ \"0\".to_string() }}"),
        // With a T between the day and the time, which is how it is read.
        FieldType::DateTime => format!("format!(\"{{:?}}\", {place})"),
        ty if is_packed(ty, types) => format!(
            "{{ let mut to = store::Packed::new(); let at = \"value\"; {} to.text() }}",
            packing(ty, place, value, types)
        ),
        _ => format!("{place}.to_string()"),
    }
}

/// Rust that reads a value from the text of its cell.
fn reading(ty: &FieldType, text: &str, types: &TypeSystem) -> String {
    match ty {
        FieldType::String => text.to_string(),
        FieldType::Bool => format!("{text} == \"1\""),
        FieldType::CustomEnum(_) if !is_packed(ty, types) => {
            format!("{}::named(&{text})", ty.rust_type(types))
        }
        ty if is_packed(ty, types) => format!(
            "{{ let from = store::Packed::read({text}); let at = \"value\"; {} }}",
            unpacking(ty, types)
        ),
        _ => format!(
            "{text}.parse::<{}>().unwrap_or({})",
            ty.rust_type(types),
            ty.default_value(types)
        ),
    }
}

fn is_packed(ty: &FieldType, types: &TypeSystem) -> bool {
    match ty {
        FieldType::CustomEnum(id) => !types.get_enum(*id).is_some_and(is_plain),
        FieldType::CustomStruct(_) | FieldType::Vec(_) | FieldType::Option(_) => true,
        FieldType::Missing(_) => true,
        _ => false,
    }
}

/// Rust that puts a value into `to`, under the name in `at`.
fn packing(ty: &FieldType, place: &str, value: &str, types: &TypeSystem) -> String {
    match ty {
        FieldType::Option(inner) => format!(
            "if let Some(value) = &{place} {{ {} }}",
            packing(inner, "value", "*value", types)
        ),
        FieldType::Vec(inner) => format!(
            "to.put(at, {place}.len().to_string()); \
             for (index, item) in {place}.iter().enumerate() {{ \
             let at = &format!(\"{{at}}.{{index}}\"); {} }}",
            packing(inner, "item", "*item", types)
        ),
        FieldType::CustomStruct(_) | FieldType::CustomEnum(_) if is_packed(ty, types) => {
            format!("{place}.pack(&mut to, at);")
        }
        _ => format!("to.put(at, {});", written(ty, place, value, types)),
    }
}

/// Rust that takes such a value out of `from` again.
fn unpacking(ty: &FieldType, types: &TypeSystem) -> String {
    match ty {
        FieldType::Option(inner) => {
            format!("if from.has(at) {{ Some({}) }} else {{ None }}", unpacking(inner, types))
        }
        FieldType::Vec(inner) => format!(
            "{{ let mut all = Vec::new(); \
             for index in 0..from.get(at).parse::<usize>().unwrap_or(0) {{ \
             let at = &format!(\"{{at}}.{{index}}\"); all.push({}); }} all }}",
            unpacking(inner, types)
        ),
        FieldType::CustomStruct(_) | FieldType::CustomEnum(_) if is_packed(ty, types) => {
            format!("{}::unpack(&from, at)", ty.rust_type(types))
        }
        _ => reading(ty, "from.get(at)", types),
    }
}

/// How the types of a project are read and written: what the tables' structs
/// need, and whatever is in those.
pub fn rust(types: &TypeSystem) -> String {
    let schema = Schema::of(types);
    let mut code = String::new();
    let mut packed = BTreeSet::new();
    let mut named = BTreeSet::new();
    let mut left = Vec::new();

    let look = |ty: &FieldType, left: &mut Vec<TypeId>, named: &mut BTreeSet<Uuid>| {
        if let Some(id) = ty.custom() {
            match FieldType::from(id) {
                FieldType::CustomEnum(id) if !is_packed(&FieldType::CustomEnum(id), types) => {
                    named.insert(id);
                }
                _ => left.push(id),
            }
        }
    };
    for table in &schema.tables {
        let def = types.get_struct(table.id).expect("the table is of a struct");
        def.fields.iter().for_each(|field| look(&field.field_type, &mut left, &mut named));
        code += &rows_of(def, table, types);
    }
    while let Some(id) = left.pop() {
        if !packed.insert(id) {
            continue;
        }
        let fields: Vec<&FieldDef> = match id {
            TypeId::Struct(id) => {
                types.get_struct(id).map(|def| def.fields.iter().collect()).unwrap_or_default()
            }
            TypeId::Enum(id) => types
                .get_enum(id)
                .map(|def| def.variants.iter().flat_map(|variant| &variant.fields).collect())
                .unwrap_or_default(),
        };
        fields.into_iter().for_each(|field| look(&field.field_type, &mut left, &mut named));
    }
    for id in named {
        let def = types.get_enum(id).expect("it is there");
        let arms = def
            .variants
            .iter()
            .map(|variant| format!("            \"{0}\" => Self::{0},\n", variant.name));
        code += &format!(
            "\nimpl {} {{\n    /// The variant with this name, or else the first.\n    \
             pub fn named(name: &str) -> Self {{\n        match name {{\n{}            \
             _ => Self::new(),\n        }}\n    }}\n}}\n",
            def.name,
            arms.collect::<String>()
        );
    }
    for id in packed {
        code += &match id {
            TypeId::Struct(id) => types.get_struct(id).map(|def| packed_struct(def, types)),
            TypeId::Enum(id) => types.get_enum(id).map(|def| packed_enum(def, types)),
        }
        .unwrap_or_default();
    }
    code
}

fn rows_of(def: &StructDef, table: &Table, types: &TypeSystem) -> String {
    let values = def.fields.iter().map(|field| {
        let place = format!("self.{}", field.name);
        let value = match &field.field_type {
            FieldType::Option(inner) => format!(
                "{place}.as_ref().map(|value| {})",
                written(inner, "value", "*value", types)
            ),
            ty => format!("Some({})", written(ty, &place, &place, types)),
        };
        format!("            {value},\n")
    });
    let fields = def.fields.iter().enumerate().map(|(at, field)| {
        let text = format!("row.text({at})");
        let value = match &field.field_type {
            FieldType::Option(inner) => format!(
                "if row.is_empty({at}) {{ None }} else {{ Some({}) }}",
                reading(inner, &text, types)
            ),
            ty => reading(ty, &text, types),
        };
        format!("            {}: {value},\n", field.name)
    });
    let key = key(def).expect("the table has one");
    let key = written(&key.field_type, &format!("self.{}", key.name), "", types);
    let name = &def.name;
    let quoted = |sql: String| format!("{sql:?}");
    format!(
        r#"
impl {name} {{
    /// Its cells, in the order of the columns.
    fn values(&self) -> Vec<Option<String>> {{
        vec![
{}        ]
    }}

    pub fn from_row(row: &store::Row) -> Self {{
        Self {{
{}        }}
    }}

    /// What tells it from the others.
    pub fn row_key(&self) -> String {{
        {key}
    }}

    pub fn insert(&self) {{
        store::change({}, self.values());
    }}

    /// Saves it over the row with the key it had.
    pub fn update(&self, key: String) {{
        let mut values = self.values();
        values.push(Some(key));
        store::change({}, values);
    }}

    pub fn delete(&self) {{
        store::change({}, vec![Some(self.row_key())]);
    }}

    /// Has the table hold these and nothing else.
    pub fn replace_all(all: &[{name}]) {{
        store::change({}, Vec::new());
        for one in all {{
            one.insert();
        }}
    }}
}}
"#,
        values.collect::<String>(),
        fields.collect::<String>(),
        quoted(table.insert()),
        quoted(table.update()),
        quoted(table.delete()),
        quoted(table.clear()),
    )
}

fn packed_fields(fields: &[FieldDef], of: &str, types: &TypeSystem) -> String {
    let field = |field: &FieldDef| {
        let place = format!("{of}{}", field.name);
        let value = match of == "its_" {
            true => format!("*{place}"),
            false => place.clone(),
        };
        format!(
            "{{ let at = &format!(\"{{at}}.{}\"); {} }}\n",
            field.name,
            packing(&field.field_type, &place, &value, types)
        )
    };
    fields.iter().map(field).collect()
}

fn unpacked_fields(fields: &[FieldDef], types: &TypeSystem) -> String {
    let field = |field: &FieldDef| {
        format!(
            "{}: {{ let at = &format!(\"{{at}}.{}\"); {} }},\n",
            field.name,
            field.name,
            unpacking(&field.field_type, types)
        )
    };
    fields.iter().map(field).collect()
}

/// `pack` and `unpack` are given `to` and `from` as references.
fn packed_impl(name: &str, pack: String, unpack: String) -> String {
    let pack = pack.replace(".pack(&mut to, at)", ".pack(to, at)");
    let unpack = unpack.replace("::unpack(&from, at)", "::unpack(from, at)");
    format!(
        "\nimpl {name} {{\n    fn pack(&self, to: &mut store::Packed, at: &str) {{\n{pack}    }}\n\n    \
         fn unpack(from: &store::Packed, at: &str) -> Self {{\n{unpack}    }}\n}}\n"
    )
}

fn packed_struct(def: &StructDef, types: &TypeSystem) -> String {
    packed_impl(
        &def.name,
        format!("to.put(at, String::new());\n{}", packed_fields(&def.fields, "self.", types)),
        format!("Self {{\n{}}}\n", unpacked_fields(&def.fields, types)),
    )
}

fn packed_enum(def: &EnumDef, types: &TypeSystem) -> String {
    let pack = def.variants.iter().map(|variant| {
        let name = &variant.name;
        let put = format!("to.put(at, \"{name}\".to_string());");
        if variant.fields.is_empty() {
            return format!("Self::{name} => {{ {put} }}\n");
        }
        // By other names, which nothing around them has.
        let names = variant.fields.iter().map(|field| format!("{0}: its_{0}", field.name));
        format!(
            "Self::{name} {{ {} }} => {{ {put}\n{} }}\n",
            names.collect::<Vec<_>>().join(", "),
            packed_fields(&variant.fields, "its_", types)
        )
    });
    let unpack = def.variants.iter().map(|variant| match variant.fields.is_empty() {
        true => format!("\"{0}\" => Self::{0},\n", variant.name),
        false => format!(
            "\"{0}\" => Self::{0} {{\n{1}}},\n",
            variant.name,
            unpacked_fields(&variant.fields, types)
        ),
    });
    packed_impl(
        &def.name,
        format!("match self {{\n{}}}\n", pack.collect::<String>()),
        format!("match from.get(at).as_str() {{\n{}_ => Self::new(),\n}}\n", unpack.collect::<String>()),
    )
}

