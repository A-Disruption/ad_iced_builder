//! The structs and enums a project defines, and the one language its types
//! are written in.
//!
//! A struct's field, what an enum's variant carries and a view's own state all
//! hold a [`FieldType`]. A type the user made is referred to by ID, so it can
//! be renamed without anything losing track of it.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

/// A type the user made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TypeId {
    Enum(Uuid),
    Struct(Uuid),
}

impl TypeId {
    pub fn uuid(self) -> Uuid {
        match self {
            Self::Enum(id) | Self::Struct(id) => id,
        }
    }
}

/// The type of one value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FieldType {
    String,
    F32,
    F64,
    I32,
    I64,
    U32,
    U64,
    Usize,
    Bool,
    Date,
    DateTime,
    Decimal,
    Uuid,
    CustomEnum(Uuid),
    CustomStruct(Uuid),
    /// One of the rows of a struct that is kept in the database, by its key.
    Link(Uuid),
    Option(Box<FieldType>),
    Vec(Box<FieldType>),
    /// A type an old project named that it does not have.
    Missing(String),
}

impl FieldType {
    /// Every type that is not made of others.
    pub const PRIMITIVES: [Self; 13] = [
        Self::String,
        Self::Bool,
        Self::I32,
        Self::I64,
        Self::U32,
        Self::U64,
        Self::Usize,
        Self::F32,
        Self::F64,
        Self::Decimal,
        Self::Date,
        Self::DateTime,
        Self::Uuid,
    ];

    pub fn rust_type(&self, types: &TypeSystem) -> String {
        match self {
            Self::String => "String".to_string(),
            Self::F32 => "f32".to_string(),
            Self::F64 => "f64".to_string(),
            Self::I32 => "i32".to_string(),
            Self::I64 => "i64".to_string(),
            Self::U32 => "u32".to_string(),
            Self::U64 => "u64".to_string(),
            Self::Usize => "usize".to_string(),
            Self::Bool => "bool".to_string(),
            Self::Date => "chrono::NaiveDate".to_string(),
            Self::DateTime => "chrono::NaiveDateTime".to_string(),
            Self::Decimal => "rust_decimal::Decimal".to_string(),
            Self::Uuid => "uuid::Uuid".to_string(),
            Self::CustomEnum(id) => types
                .get_enum(*id)
                .map_or_else(|| "UnknownEnum".to_string(), |def| def.name.clone()),
            Self::CustomStruct(id) => types
                .get_struct(*id)
                .map_or_else(|| "UnknownStruct".to_string(), |def| def.name.clone()),
            Self::Link(id) => types.key_type(*id).rust_type(types),
            Self::Option(inner) => format!("Option<{}>", inner.rust_type(types)),
            Self::Vec(inner) => format!("Vec<{}>", inner.rust_type(types)),
            Self::Missing(name) => name.clone(),
        }
    }

    /// What a value starts as, in Rust.
    pub fn default_value(&self, types: &TypeSystem) -> String {
        match self {
            Self::String => "String::new()".to_string(),
            Self::F32 | Self::F64 => "0.0".to_string(),
            Self::I32 | Self::I64 | Self::U32 | Self::U64 | Self::Usize => "0".to_string(),
            Self::Bool => "false".to_string(),
            Self::Date => "chrono::NaiveDate::default()".to_string(),
            Self::DateTime => "chrono::NaiveDateTime::default()".to_string(),
            Self::Decimal => "rust_decimal::Decimal::ZERO".to_string(),
            Self::Uuid => "uuid::Uuid::nil()".to_string(),
            Self::CustomEnum(id) => types
                .get_enum(*id)
                .and_then(|def| def.default_value_expr(types))
                .unwrap_or_else(|| "Default::default()".to_string()),
            Self::CustomStruct(id) => types
                .get_struct(*id)
                .map(|def| format!("{}::new()", def.name))
                .unwrap_or_else(|| "Default::default()".to_string()),
            Self::Link(id) => types.key_type(*id).default_value(types),
            Self::Option(_) => "None".to_string(),
            Self::Vec(_) => "Vec::new()".to_string(),
            Self::Missing(name) => format!("{name}::new()"),
        }
    }

    /// Rust that turns `value`, a place holding this type, into a `String` to
    /// show.
    pub fn text_expr(&self, value: &str, types: &TypeSystem) -> String {
        match self {
            Self::Link(id) => {
                let table = crate::database::name_of_table(*id, types);
                format!("crate::store::name_of(\"{table}\", &{value}.to_string())")
            }
            Self::String => format!("{value}.clone()"),
            Self::Option(inner) => format!(
                "{value}.as_ref().map(|value| {}).unwrap_or_default()",
                inner.text_expr("value", types)
            ),
            Self::Vec(_) => format!("format!(\"{{}} items\", {value}.len())"),
            _ => format!("{value}.to_string()"),
        }
    }

    /// Rust for what `text` is given to show `value`.
    pub fn shown_expr(&self, value: &str, types: &TypeSystem) -> String {
        match self {
            Self::String => format!("&{value}"),
            _ => self.text_expr(value, types),
        }
    }

    /// How it is written in the editor.
    pub fn label(&self, types: &TypeSystem) -> String {
        match self {
            Self::String => "Text".to_string(),
            Self::Bool => "Yes/no".to_string(),
            Self::Date => "Date".to_string(),
            Self::DateTime => "Date and time".to_string(),
            Self::Decimal => "Decimal".to_string(),
            Self::Uuid => "UUID".to_string(),
            Self::Link(id) => {
                let name = types.get_struct(*id).map_or("nothing", |def| def.name.as_str());
                format!("Link to {name}")
            }
            Self::Option(inner) => format!("{}, optional", inner.label(types)),
            Self::Vec(inner) => format!("List of {}", inner.label(types)),
            Self::Missing(name) => format!("{name} (missing)"),
            _ => self.rust_type(types),
        }
    }

    /// The type itself, without the list or optional around it.
    pub fn base(&self) -> &Self {
        match self {
            Self::Option(inner) | Self::Vec(inner) => inner.base(),
            _ => self,
        }
    }

    /// This type with another one inside the same list or optional.
    pub fn with_base(&self, base: &Self) -> Self {
        match self {
            Self::Option(inner) => Self::Option(Box::new(inner.with_base(base))),
            Self::Vec(inner) => Self::Vec(Box::new(inner.with_base(base))),
            _ => base.clone(),
        }
    }

    /// The type the user made that this one uses, however it is wrapped.
    pub fn custom(&self) -> Option<TypeId> {
        match self.base() {
            Self::CustomEnum(id) => Some(TypeId::Enum(*id)),
            Self::CustomStruct(id) => Some(TypeId::Struct(*id)),
            _ => None,
        }
    }

    /// The type the user made that this one has to do with, a link to its rows
    /// included.
    pub fn about(&self) -> Option<TypeId> {
        match self.base() {
            Self::Link(id) => Some(TypeId::Struct(*id)),
            _ => self.custom(),
        }
    }

    /// The type the user made that is stored right inside this one.
    ///
    /// A list keeps its items elsewhere, so a type may hold a list of itself.
    /// It cannot hold an optional itself: Rust could not tell how big it is.
    fn held(&self) -> Option<TypeId> {
        match self {
            Self::Vec(_) => None,
            Self::Option(inner) => inner.held(),
            _ => self.custom(),
        }
    }

    /// Every type a value can have on its own, the user's included.
    pub fn choices(types: &TypeSystem) -> Vec<Self> {
        let mut choices = Self::PRIMITIVES.to_vec();
        choices.extend(types.all_enums().iter().map(|def| Self::CustomEnum(def.id)));
        choices.extend(types.all_structs().iter().map(|def| Self::CustomStruct(def.id)));
        let kept = types.all_structs().into_iter().filter(|def| def.table.is_some());
        choices.extend(kept.map(|def| Self::Link(def.id)));
        choices
    }
}

impl From<TypeId> for FieldType {
    fn from(id: TypeId) -> Self {
        match id {
            TypeId::Enum(id) => Self::CustomEnum(id),
            TypeId::Struct(id) => Self::CustomStruct(id),
        }
    }
}

/// A type with the words for it, which is what a pick list needs.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeChoice {
    pub label: String,
    pub field_type: FieldType,
}

impl TypeChoice {
    pub fn new(field_type: FieldType, types: &TypeSystem) -> Self {
        Self {
            label: field_type.label(types),
            field_type,
        }
    }

    /// Every type on offer, and the one in use if it is none of those.
    pub fn all(types: &TypeSystem, selected: &FieldType) -> Vec<Self> {
        let mut choices = FieldType::choices(types);
        if !choices.contains(selected) {
            choices.push(selected.clone());
        }
        choices.into_iter().map(|choice| Self::new(choice, types)).collect()
    }
}

impl std::fmt::Display for TypeChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A named value: a struct's field, or one a variant carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldDef {
    pub id: Uuid,
    pub name: String,
    pub field_type: FieldType,
}

/// A single variant within an enum
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnumVariant {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub fields: Vec<FieldDef>,
}

impl EnumVariant {
    pub fn new(name: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            name,
            fields: Vec::new(),
        }
    }
}

/// User-defined enum for use with widgets
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnumDef {
    pub id: Uuid,
    pub name: String,
    pub variants: Vec<EnumVariant>,
}

impl EnumDef {
    pub fn default_value_expr(&self, types: &TypeSystem) -> Option<String> {
        self.variants.first().map(|variant| {
            if variant.fields.is_empty() {
                format!("{}::{}", self.name, variant.name)
            } else {
                let fields = variant
                    .fields
                    .iter()
                    .map(|field| {
                        format!("{}: {}", field.name, field.field_type.default_value(types))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}::{} {{ {} }}", self.name, variant.name, fields)
            }
        })
    }
}

/// User-defined struct for use with tables, state and data binding
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructDef {
    pub id: Uuid,
    pub name: String,
    pub fields: Vec<FieldDef>,
    /// Set if it is kept in the database.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableDef>,
}

/// How a struct is kept in the database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableDef {
    /// The field that tells the rows apart.
    pub key: Uuid,
    /// The field that stands for a row wherever it is linked to. Without one
    /// it is the first text.
    #[serde(default)]
    pub shown: Option<Uuid>,
}

/// What a list of fields belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FieldOwner {
    Struct(Uuid),
    Variant { enum_id: Uuid, variant_id: Uuid },
}

impl FieldOwner {
    fn type_id(self) -> TypeId {
        match self {
            Self::Struct(id) => TypeId::Struct(id),
            Self::Variant { enum_id, .. } => TypeId::Enum(enum_id),
        }
    }
}

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "gen", "try",
];

/// Whether Rust would take this as a name.
fn validate_name(name: &str) -> Result<(), String> {
    let Some(first) = name.chars().next() else {
        return Err("A name cannot be empty".to_string());
    };
    if !first.is_alphabetic() && first != '_' {
        return Err(format!("'{name}' must start with a letter or underscore"));
    }
    if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return Err(format!(
            "'{name}' can only contain letters, numbers and underscores"
        ));
    }
    if name.chars().all(|c| c == '_') {
        return Err("A name needs at least one letter".to_string());
    }
    if KEYWORDS.contains(&name) {
        return Err(format!("'{name}' is a word Rust keeps for itself"));
    }
    Ok(())
}

/// Whether Rust would take this as the name of a type or variant.
pub fn validate_type_name(name: &str) -> Result<(), String> {
    // These would hide the ones generated code relies on.
    const TAKEN: &[&str] = &[
        "Option", "Some", "None", "Vec", "String", "Box", "Result", "Ok", "Err", "Default",
        "Message", "View", "ViewMessages", "Element", "Theme", "Task", "Length", "Subscription",
    ];

    validate_name(name)?;
    if TAKEN.contains(&name) {
        return Err(format!("'{name}' is already used by the generated code"));
    }
    Ok(())
}

pub fn validate_field_name(name: &str) -> Result<(), String> {
    validate_name(name)?;
    if name.chars().any(char::is_uppercase) {
        return Err(format!("'{name}' should be lowercase, like 'paid_on'"));
    }
    Ok(())
}

/// The types a project defines.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TypeSystem {
    #[serde(default)]
    pub enums: BTreeMap<Uuid, EnumDef>,
    #[serde(default)]
    pub structs: BTreeMap<Uuid, StructDef>,
}

const RECURSIVE: &str = "A type cannot contain itself. It can contain a list of itself";

impl TypeSystem {
    pub fn new() -> Self {
        Self::default()
    }

    /// The types stored right inside another.
    fn held_by(&self, id: TypeId) -> Vec<TypeId> {
        let fields: Vec<&FieldDef> = match id {
            TypeId::Enum(id) => self
                .get_enum(id)
                .into_iter()
                .flat_map(|def| def.variants.iter().flat_map(|variant| &variant.fields))
                .collect(),
            TypeId::Struct(id) => self
                .get_struct(id)
                .into_iter()
                .flat_map(|def| &def.fields)
                .collect(),
        };
        fields
            .into_iter()
            .filter_map(|field| field.field_type.held())
            .collect()
    }

    /// Whether `owner` could hold a value of this type and still have a size.
    pub fn check_holds(&self, owner: TypeId, field_type: &FieldType) -> Result<(), String> {
        let mut left: Vec<TypeId> = field_type.held().into_iter().collect();
        let mut seen = HashSet::new();

        while let Some(id) = left.pop() {
            if id == owner {
                return Err(RECURSIVE.to_string());
            }
            if seen.insert(id) {
                left.extend(self.held_by(id));
            }
        }
        Ok(())
    }

    /// Whether a type or enum may be called this.
    fn check_type_name(&self, name: &str, renaming: Option<TypeId>) -> Result<(), String> {
        validate_type_name(name)?;

        let taken = self
            .enums
            .values()
            .map(|def| (TypeId::Enum(def.id), &def.name))
            .chain(
                self.structs
                    .values()
                    .map(|def| (TypeId::Struct(def.id), &def.name)),
            )
            .any(|(id, taken)| Some(id) != renaming && taken == name);

        if taken {
            return Err(format!("There already is a '{name}'"));
        }
        Ok(())
    }

    pub fn name(&self, id: TypeId) -> Option<&str> {
        match id {
            TypeId::Enum(id) => self.get_enum(id).map(|def| def.name.as_str()),
            TypeId::Struct(id) => self.get_struct(id).map(|def| def.name.as_str()),
        }
    }

    pub fn rename(&mut self, id: TypeId, name: String) -> Result<(), String> {
        self.check_type_name(&name, Some(id))?;

        let slot = match id {
            TypeId::Enum(id) => self.enums.get_mut(&id).map(|def| &mut def.name),
            TypeId::Struct(id) => self.structs.get_mut(&id).map(|def| &mut def.name),
        };
        *slot.ok_or("Type not found")? = name;
        Ok(())
    }

    /// Takes a type out. Whether anything uses it is for
    /// [`uses`](crate::schema::uses) to say, since this cannot see the views.
    pub fn remove(&mut self, id: TypeId) {
        match id {
            TypeId::Enum(id) => {
                self.enums.remove(&id);
            }
            TypeId::Struct(id) => {
                self.structs.remove(&id);
            }
        }
    }

    // ==================== ENUMS ====================

    pub fn add_enum(&mut self, name: String, variants: Vec<String>) -> Result<Uuid, String> {
        self.check_type_name(&name, None)?;
        if variants.is_empty() {
            return Err("An enum needs at least one variant".to_string());
        }

        let mut next = self.clone();
        let id = Uuid::new_v4();
        next.enums.insert(
            id,
            EnumDef {
                id,
                name,
                variants: Vec::new(),
            },
        );
        for variant in variants {
            next.add_variant(id, variant)?;
        }
        *self = next;
        Ok(id)
    }

    fn enum_mut(&mut self, id: Uuid) -> Result<&mut EnumDef, String> {
        self.enums
            .get_mut(&id)
            .ok_or_else(|| "Enum not found".to_string())
    }

    pub fn add_variant(&mut self, enum_id: Uuid, name: String) -> Result<Uuid, String> {
        validate_name(&name)?;

        let def = self.enum_mut(enum_id)?;
        if def.variants.iter().any(|variant| variant.name == name) {
            return Err(format!("'{}' already has a '{name}'", def.name));
        }

        let variant = EnumVariant::new(name);
        let id = variant.id;
        def.variants.push(variant);
        Ok(id)
    }

    pub fn remove_variant(&mut self, enum_id: Uuid, variant_id: Uuid) -> Result<(), String> {
        let def = self.enum_mut(enum_id)?;
        if def.variants.len() < 2 {
            return Err("An enum needs at least one variant".to_string());
        }
        def.variants.retain(|variant| variant.id != variant_id);
        Ok(())
    }

    pub fn update_variant(
        &mut self,
        enum_id: Uuid,
        variant_id: Uuid,
        name: String,
    ) -> Result<(), String> {
        validate_name(&name)?;

        let def = self.enum_mut(enum_id)?;
        if def
            .variants
            .iter()
            .any(|variant| variant.id != variant_id && variant.name == name)
        {
            return Err(format!("'{}' already has a '{name}'", def.name));
        }

        def.variants
            .iter_mut()
            .find(|variant| variant.id == variant_id)
            .ok_or("Variant not found")?
            .name = name;
        Ok(())
    }

    pub fn get_enum(&self, enum_id: Uuid) -> Option<&EnumDef> {
        self.enums.get(&enum_id)
    }

    pub fn get_enum_by_name(&self, name: &str) -> Option<&EnumDef> {
        self.enums.values().find(|def| def.name == name)
    }

    /// By name, which is also the order they are generated in.
    pub fn all_enums(&self) -> Vec<&EnumDef> {
        let mut enums: Vec<_> = self.enums.values().collect();
        enums.sort_by(|a, b| a.name.cmp(&b.name));
        enums
    }

    pub fn enum_names(&self) -> Vec<String> {
        self.all_enums().iter().map(|def| def.name.clone()).collect()
    }

    // ==================== STRUCTS ====================

    pub fn add_struct(&mut self, name: String) -> Result<Uuid, String> {
        self.check_type_name(&name, None)?;

        let id = Uuid::new_v4();
        self.structs.insert(
            id,
            StructDef {
                id,
                name,
                fields: Vec::new(),
                table: None,
            },
        );
        Ok(id)
    }

    /// Gives a struct a table in the database, or takes it away. It needs a
    /// field to tell the rows apart, and gets one if it has none.
    pub fn keep(&mut self, id: Uuid, kept: bool) -> Result<(), String> {
        let def = self.structs.get_mut(&id).ok_or("The struct is gone")?;
        if !kept {
            def.table = None;
            return Ok(());
        }
        let is_key = |field: &&FieldDef| {
            field.name == "id" && crate::database::can_be_key(&field.field_type)
        };
        let key = match def.fields.iter().find(is_key) {
            Some(field) => field.id,
            None if def.fields.iter().any(|field| field.name == "id") => {
                return Err("Its field id has to be a UUID, a text or a whole number".to_string());
            }
            None => {
                let id = Uuid::new_v4();
                let field = FieldDef { id, name: "id".to_string(), field_type: FieldType::Uuid };
                def.fields.insert(0, field);
                id
            }
        };
        def.table = Some(TableDef { key, shown: None });
        Ok(())
    }

    /// What the rows of a struct are told apart by.
    pub fn key_type(&self, id: Uuid) -> &FieldType {
        let key = self.get_struct(id).and_then(crate::database::key);
        key.map_or(&FieldType::Uuid, |key| &key.field_type)
    }

    /// The structs whose rows something links to.
    pub fn linked(&self) -> std::collections::BTreeSet<Uuid> {
        let links = self.field_types().filter_map(|ty| match ty.base() {
            FieldType::Link(id) => Some(*id),
            _ => None,
        });
        links.filter(|id| self.get_struct(*id).and_then(crate::database::key).is_some()).collect()
    }

    pub fn get_struct(&self, struct_id: Uuid) -> Option<&StructDef> {
        self.structs.get(&struct_id)
    }

    pub fn get_struct_by_name(&self, name: &str) -> Option<&StructDef> {
        self.structs.values().find(|def| def.name == name)
    }

    /// By name, which is also the order they are generated in.
    pub fn all_structs(&self) -> Vec<&StructDef> {
        let mut structs: Vec<_> = self.structs.values().collect();
        structs.sort_by(|a, b| a.name.cmp(&b.name));
        structs
    }

    // ==================== FIELDS ====================

    pub fn fields(&self, owner: FieldOwner) -> Option<&Vec<FieldDef>> {
        match owner {
            FieldOwner::Struct(id) => self.structs.get(&id).map(|def| &def.fields),
            FieldOwner::Variant {
                enum_id,
                variant_id,
            } => self
                .enums
                .get(&enum_id)?
                .variants
                .iter()
                .find(|variant| variant.id == variant_id)
                .map(|variant| &variant.fields),
        }
    }

    pub fn fields_mut(&mut self, owner: FieldOwner) -> Result<&mut Vec<FieldDef>, String> {
        match owner {
            FieldOwner::Struct(id) => self.structs.get_mut(&id).map(|def| &mut def.fields),
            FieldOwner::Variant {
                enum_id,
                variant_id,
            } => self
                .enums
                .get_mut(&enum_id)
                .and_then(|def| {
                    def.variants
                        .iter_mut()
                        .find(|variant| variant.id == variant_id)
                })
                .map(|variant| &mut variant.fields),
        }
        .ok_or_else(|| "The type this field belongs to is gone".to_string())
    }

    pub fn add_field(
        &mut self,
        owner: FieldOwner,
        name: String,
        field_type: FieldType,
    ) -> Result<Uuid, String> {
        validate_field_name(&name)?;
        self.check_holds(owner.type_id(), &field_type)?;

        let fields = self.fields_mut(owner)?;
        if fields.iter().any(|field| field.name == name) {
            return Err(format!("There already is a field '{name}'"));
        }

        let id = Uuid::new_v4();
        fields.push(FieldDef {
            id,
            name,
            field_type,
        });
        Ok(id)
    }

    pub fn remove_field(&mut self, owner: FieldOwner, field_id: Uuid) -> Result<(), String> {
        self.fields_mut(owner)?.retain(|field| field.id != field_id);
        Ok(())
    }

    pub fn rename_field(
        &mut self,
        owner: FieldOwner,
        field_id: Uuid,
        name: String,
    ) -> Result<(), String> {
        validate_field_name(&name)?;

        let fields = self.fields_mut(owner)?;
        if fields
            .iter()
            .any(|field| field.id != field_id && field.name == name)
        {
            return Err(format!("There already is a field '{name}'"));
        }

        fields
            .iter_mut()
            .find(|field| field.id == field_id)
            .ok_or("Field not found")?
            .name = name;
        Ok(())
    }

    pub fn set_field_type(
        &mut self,
        owner: FieldOwner,
        field_id: Uuid,
        field_type: FieldType,
    ) -> Result<(), String> {
        self.check_holds(owner.type_id(), &field_type)?;

        self.fields_mut(owner)?
            .iter_mut()
            .find(|field| field.id == field_id)
            .ok_or("Field not found")?
            .field_type = field_type;
        Ok(())
    }

    pub fn add_struct_field(
        &mut self,
        struct_id: Uuid,
        name: String,
        field_type: FieldType,
    ) -> Result<Uuid, String> {
        self.add_field(FieldOwner::Struct(struct_id), name, field_type)
    }

    pub fn add_variant_field(
        &mut self,
        enum_id: Uuid,
        variant_id: Uuid,
        name: String,
        field_type: FieldType,
    ) -> Result<Uuid, String> {
        self.add_field(
            FieldOwner::Variant {
                enum_id,
                variant_id,
            },
            name,
            field_type,
        )
    }

    /// Every type written down anywhere in the definitions.
    pub fn field_types(&self) -> impl Iterator<Item = &FieldType> {
        self.structs
            .values()
            .flat_map(|def| &def.fields)
            .chain(
                self.enums
                    .values()
                    .flat_map(|def| def.variants.iter().flat_map(|variant| &variant.fields)),
            )
            .map(|field| &field.field_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(types: &mut TypeSystem) -> Uuid {
        types
            .add_enum("Status".to_string(), vec!["Ready".to_string()])
            .unwrap()
    }

    #[test]
    fn a_renamed_type_keeps_its_id() {
        let mut types = TypeSystem::new();
        let id = status(&mut types);

        types.rename(TypeId::Enum(id), "Stage".to_string()).unwrap();
        assert_eq!(FieldType::CustomEnum(id).rust_type(&types), "Stage");
    }

    #[test]
    fn names_rust_will_not_take_are_refused() {
        let mut types = TypeSystem::new();
        let id = types.add_struct("Order".to_string()).unwrap();

        assert!(types.add_enum("Order".to_string(), vec!["A".to_string()]).is_err());
        assert!(types.add_enum("Lang".to_string(), vec!["C++".to_string()]).is_err());
        assert!(types.enums.is_empty());
        assert!(types.add_struct("Vec".to_string()).is_err());

        for name in ["", "type", "Total", "2nd", "a b", "_"] {
            let added = types.add_struct_field(id, name.to_string(), FieldType::String);
            assert!(added.is_err(), "{name:?}");
        }
    }

    #[test]
    fn the_last_variant_stays() {
        let mut types = TypeSystem::new();
        let id = status(&mut types);
        let only = types.enums[&id].variants[0].id;

        assert!(types.remove_variant(id, only).is_err());
        assert_eq!(types.enums[&id].variants.len(), 1);
    }

    #[test]
    fn a_type_holds_itself_only_in_a_list() {
        let mut types = TypeSystem::new();
        let status = status(&mut types);
        let item = types.add_struct("Item".to_string()).unwrap();
        let variant = types.enums[&status].variants[0].id;
        types
            .add_variant_field(
                status,
                variant,
                "item".to_string(),
                FieldType::Option(Box::new(FieldType::CustomStruct(item))),
            )
            .unwrap();

        let boxed = |inner: FieldType| Box::new(inner);
        for refused in [
            FieldType::CustomStruct(item),
            FieldType::CustomEnum(status),
            FieldType::Option(boxed(FieldType::CustomStruct(item))),
        ] {
            let added = types.add_struct_field(item, "child".to_string(), refused);
            assert_eq!(added.unwrap_err(), RECURSIVE);
        }

        types
            .add_struct_field(
                item,
                "children".to_string(),
                FieldType::Vec(boxed(FieldType::CustomStruct(item))),
            )
            .unwrap();
    }
}
