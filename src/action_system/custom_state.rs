use crate::enum_builder::{FieldType, TypeSystem};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A user-defined state field that is not auto-generated from widget properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomStateField {
    pub id: Uuid,
    /// snake_case Rust field name, e.g. "user_list"
    pub name: String,
    /// UI label, e.g. "User List"
    pub display_name: String,
    pub field_type: FieldType,
    /// Rust for the initial value, when it is not the one its type starts
    /// with. Empty otherwise, so it follows the type through a rename.
    pub default_expr: String,
}

impl CustomStateField {
    pub fn new(name: String) -> Self {
        let display_name = name.replace('_', " ");
        Self {
            id: Uuid::new_v4(),
            name,
            display_name,
            field_type: FieldType::String,
            default_expr: String::new(),
        }
    }

    /// Rust for the value it starts with.
    pub fn initial(&self, types: &TypeSystem) -> String {
        match self.default_expr.trim() {
            "" => self.field_type.default_value(types),
            expr => expr.to_string(),
        }
    }
}
