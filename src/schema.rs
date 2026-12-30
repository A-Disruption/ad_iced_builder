//! What a project's structs, enums and state are used for, and how they hang
//! together.

use std::collections::BTreeMap;

use serde_json::Value as Json;
use uuid::Uuid;

use crate::action_system::flow::{self, AppFlow};
use crate::action_system::node_kinds::ActionValue;
use crate::data_structures::types::types::{AppView, Widget};
use crate::enum_builder::{FieldDef, FieldType, TypeId, TypeSystem};

/// Everything that would be left pointing at nothing if this type went away.
pub fn uses(
    target: TypeId,
    types: &TypeSystem,
    views: &BTreeMap<Uuid, AppView>,
    flows: &[AppFlow],
) -> Vec<String> {
    let of_target = |field_type: &FieldType| field_type.custom() == Some(target);
    let mut found = Vec::new();

    // What a type says about itself goes with it.
    for def in types.all_structs() {
        if TypeId::Struct(def.id) != target {
            for field in def.fields.iter().filter(|field| of_target(&field.field_type)) {
                found.push(format!("{}.{}", def.name, field.name));
            }
        }
    }
    for def in types.all_enums() {
        if TypeId::Enum(def.id) != target {
            for variant in &def.variants {
                for field in variant.fields.iter().filter(|field| of_target(&field.field_type)) {
                    found.push(format!("{}::{}.{}", def.name, variant.name, field.name));
                }
            }
        }
    }

    for view in views.values() {
        for field in view.custom_state.iter().filter(|field| of_target(&field.field_type)) {
            found.push(format!("{} state: {}", view.name, field.name));
        }
        each_widget(view.hierarchy.root(), &mut |widget| {
            if widget_types(widget).contains(&target) {
                let name = match widget.properties.widget_name.as_str() {
                    "" => format!("{:?}", widget.widget_type),
                    name => name.to_string(),
                };
                found.push(format!("{}: {name}", view.name));
            }
        });
    }

    if let TypeId::Enum(_) = target
        && let Some(name) = types.name(target)
    {
        for flow in flows {
            if let Ok(json) = serde_json::to_value(&flow.graph)
                && mentions(&json, name)
            {
                found.push(format!("Flow: {}", flow.name));
            }
        }
    }

    found
}

/// The types a widget reads from.
fn widget_types(widget: &Widget) -> Vec<TypeId> {
    let props = &widget.properties;
    props
        .referenced_enum
        .map(TypeId::Enum)
        .into_iter()
        .chain(props.table_referenced_struct.map(TypeId::Struct))
        .chain(props.data_table_referenced_struct.map(TypeId::Struct))
        .collect()
}

pub fn each_widget(widget: &Widget, visit: &mut impl FnMut(&Widget)) {
    visit(widget);
    for child in &widget.children {
        each_widget(child, visit);
    }
}

fn each_widget_mut(widget: &mut Widget, visit: &mut impl FnMut(&mut Widget)) {
    visit(widget);
    for child in &mut widget.children {
        each_widget_mut(child, visit);
    }
}

/// Keys a flow keeps an enum's name under.
const ENUM_KEYS: [&str; 3] = ["type_name", "enum_name", "enum_type"];

fn mentions(json: &Json, enum_name: &str) -> bool {
    match json {
        Json::Object(map) => map.iter().any(|(key, value)| {
            (ENUM_KEYS.contains(&key.as_str()) && value.as_str() == Some(enum_name))
                || mentions(value, enum_name)
        }),
        Json::Array(items) => items.iter().any(|item| mentions(item, enum_name)),
        _ => false,
    }
}

/// What everything was called before an edit.
///
/// Types refer to each other by ID, but data table columns, style conditions
/// and flows keep the names of fields, variants and state. This is how they
/// find out about a new one.
pub struct Names {
    types: TypeSystem,
    state: BTreeMap<(Uuid, Uuid), String>,
}

/// One thing that is called something else now.
struct Renamed {
    enums: Vec<(String, String)>,
    /// The enum by the name it has now, then the variant's old and new one.
    variants: Vec<(String, String, String)>,
    /// By struct.
    fields: Vec<(Uuid, String, String)>,
    /// By view and field.
    state: Vec<(Uuid, Uuid, String, String)>,
}

impl Names {
    pub fn new(types: &TypeSystem, views: &BTreeMap<Uuid, AppView>) -> Self {
        Self {
            types: types.clone(),
            state: views
                .values()
                .flat_map(|view| {
                    view.custom_state
                        .iter()
                        .map(|field| ((view.id, field.id), field.name.clone()))
                })
                .collect(),
        }
    }

    fn renamed(&self, types: &TypeSystem, views: &BTreeMap<Uuid, AppView>) -> Renamed {
        let changed = |old: &str, new: &str| (old != new).then(|| (old.to_string(), new.to_string()));
        let mut renamed = Renamed {
            enums: Vec::new(),
            variants: Vec::new(),
            fields: Vec::new(),
            state: Vec::new(),
        };

        for (id, old) in &self.types.enums {
            let Some(new) = types.enums.get(id) else { continue };
            renamed.enums.extend(changed(&old.name, &new.name));

            for old in &old.variants {
                if let Some(variant) = new.variants.iter().find(|variant| variant.id == old.id)
                    && let Some((from, to)) = changed(&old.name, &variant.name)
                {
                    renamed.variants.push((new.name.clone(), from, to));
                }
            }
        }
        for (id, old) in &self.types.structs {
            let Some(new) = types.structs.get(id) else { continue };
            let find = |id: Uuid| new.fields.iter().find(|field: &&FieldDef| field.id == id);

            for old in &old.fields {
                if let Some((from, to)) = find(old.id).and_then(|new| changed(&old.name, &new.name)) {
                    renamed.fields.push((*id, from, to));
                }
            }
        }
        for ((view, id), old) in &self.state {
            let new = views
                .get(view)
                .and_then(|view| view.custom_state.iter().find(|field| field.id == *id));
            if let Some((from, to)) = new.and_then(|new| changed(old, &new.name)) {
                renamed.state.push((*view, *id, from, to));
            }
        }

        renamed
    }

    /// Passes on every name that changed since.
    pub fn follow(
        self,
        types: &TypeSystem,
        views: &mut BTreeMap<Uuid, AppView>,
        flows: &mut Vec<AppFlow>,
    ) {
        let renamed = self.renamed(types, views);

        for view in views.values_mut() {
            let view_id = view.id;

            for value in view.custom_state_values.values_mut() {
                if let ActionValue::EnumVariant { type_name, variant } = value {
                    renamed.enum_value(type_name, variant);
                }
            }

            each_widget_mut(view.hierarchy.root_mut(), &mut |widget| {
                let props = &mut widget.properties;

                for (id, from, to) in &renamed.fields {
                    if props.data_table_referenced_struct == Some(*id) {
                        for column in &mut props.data_table_columns {
                            if column.field == *from {
                                column.field = to.clone();
                            }
                        }
                    }
                }
                if let Some(field) = &mut props.style_condition_field {
                    for (view, _, from, to) in &renamed.state {
                        if *view == view_id && field == from {
                            *field = to.clone();
                            break;
                        }
                    }
                }
                if let Some(value) = &mut props.style_condition_value
                    && let Some((type_name, variant)) = value.split_once("::")
                {
                    let (mut type_name, mut variant) = (type_name.to_string(), variant.to_string());
                    renamed.enum_value(&mut type_name, &mut variant);
                    *value = format!("{type_name}::{variant}");
                }
            });
        }

        if renamed.enums.is_empty() && renamed.variants.is_empty() && renamed.state.is_empty() {
            return;
        }
        // Names sit in a dozen kinds of node. Their saved form has them all
        // under the same few keys.
        if let Ok(mut json) = serde_json::to_value(&*flows) {
            renamed.in_flow(&mut json);
            if let Ok(next) = serde_json::from_value(json) {
                *flows = next;
                flow::rebuild_cached_graph_ports(flows);
            }
        }
    }
}

impl Renamed {
    fn enum_value(&self, type_name: &mut String, variant: &mut String) {
        if let Some((_, to)) = self.enums.iter().find(|(from, _)| from == type_name) {
            *type_name = to.clone();
        }
        if let Some((.., to)) = self
            .variants
            .iter()
            .find(|(name, from, _)| name == type_name && from == variant)
        {
            *variant = to.clone();
        }
    }

    fn in_flow(&self, json: &mut Json) {
        match json {
            Json::Object(map) => {
                if let Some(key) = ENUM_KEYS.iter().find(|key| map.get(**key).is_some_and(Json::is_string))
                {
                    let mut type_name = map[*key].as_str().unwrap_or_default().to_string();
                    let mut unused = String::new();
                    self.enum_value(&mut type_name, &mut unused);

                    for key in ["variant", "variants", "arms"] {
                        if let Some(value) = map.get_mut(key) {
                            self.in_variants(&type_name, value);
                        }
                    }
                    map.insert(key.to_string(), Json::String(type_name));
                }

                let state = map
                    .get("field_id")
                    .and_then(Json::as_str)
                    .and_then(|id| self.state.iter().find(|(_, field, ..)| field.to_string() == id));
                if let Some((.., to)) = state
                    && map.contains_key("field_name")
                {
                    map.insert("field_name".to_string(), Json::String(to.clone()));
                }

                map.values_mut().for_each(|value| self.in_flow(value));
            }
            Json::Array(items) => items.iter_mut().for_each(|item| self.in_flow(item)),
            _ => {}
        }
    }

    fn in_variants(&self, type_name: &str, json: &mut Json) {
        match json {
            Json::String(variant) => {
                if let Some((.., to)) = self
                    .variants
                    .iter()
                    .find(|(name, from, _)| name == type_name && from == variant)
                {
                    *variant = to.clone();
                }
            }
            Json::Array(items) => items
                .iter_mut()
                .for_each(|item| self.in_variants(type_name, item)),
            _ => {}
        }
    }
}
