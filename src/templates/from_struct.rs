//! Pages made from a struct: a list of them, one of them, or a form for one.
//!
//! The page is a copy, and laying it out is up to the user from then on. It
//! only remembers which fields it was offered, so that one added to the
//! struct later can be pointed out.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Node, Slot, builtin, insert_page};
use crate::data_structures::types::type_implementations::DataTableColumn;
use crate::data_structures::types::types::{AppView, WidgetId, WidgetType};
use crate::enum_builder::{FieldDef, FieldType, StructDef, TypeSystem};

/// What a page does with the struct it is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    List,
    Detail,
    Form,
}

impl Shape {
    pub const ALL: [Self; 3] = [Self::List, Self::Detail, Self::Form];

    pub fn label(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Detail => "Detail",
            Self::Form => "Form",
        }
    }
}

/// What a view remembers about the struct it was made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MadeFrom {
    pub struct_id: Uuid,
    shape: Shape,
    /// The widget the fields are in: a data table, or a column.
    fields: WidgetId,
    /// Every field the user has had the chance to have here. One they have
    /// since taken out is not missing.
    known: BTreeSet<Uuid>,
}

/// Fields a struct has gained since a page was made from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub view: Uuid,
    pub view_name: String,
    pub struct_id: Uuid,
    pub struct_name: String,
    pub fields: Vec<String>,
}

/// `line_items` and `LineItems` both as a person would write them.
pub fn in_words(name: &str) -> String {
    let mut words = String::new();
    let mut after_small = false;
    for letter in name.chars() {
        if letter.is_uppercase() && after_small {
            words.push(' ');
        }
        after_small = letter.is_lowercase() || letter.is_numeric();
        words.extend(match letter {
            '_' => ' '.to_lowercase(),
            letter => letter.to_lowercase(),
        });
    }
    let words = words.trim();
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn plural(word: &str) -> String {
    let vowel_y = ["ay", "ey", "oy", "uy"].iter().any(|end| word.ends_with(end));
    if word.ends_with('y') && !vowel_y {
        format!("{}ies", &word[..word.len() - 1])
    } else if ["s", "x", "ch", "sh"].iter().any(|end| word.ends_with(end)) {
        format!("{word}es")
    } else {
        format!("{word}s")
    }
}

/// A field on a detail page or a form.
fn entry(field: &FieldDef, shape: Shape, types: &TypeSystem) -> Node {
    let label = in_words(&field.name);
    let field_type = match &field.field_type {
        FieldType::Option(inner) => inner,
        whole => whole,
    };

    // Several of something are a table of them wherever they are.
    if let FieldType::Vec(inner) = field_type
        && let FieldType::CustomStruct(id) = **inner
        && let Some(def) = types.get_struct(id)
    {
        return builtin::labelled(&label, table(def).named(&field.name).fit_height());
    }

    if shape == Shape::Detail {
        let sample = match field_type {
            FieldType::Bool => "Yes".to_string(),
            // What it holds has fields of its own, and no one way to say them.
            FieldType::CustomStruct(_) => field_type.label(types),
            _ => crate::views::preview::sample_value_for_type(field_type, types, 0),
        };
        return builtin::labelled(&label, builtin::text(sample));
    }

    let input = |hint: &str| Node::new(WidgetType::TextInput).text(hint).named(&field.name);
    let value = match field_type {
        FieldType::Bool => {
            return Node::new(WidgetType::Checkbox).text(label).named(&field.name);
        }
        FieldType::CustomEnum(id) => {
            let options = types
                .get_enum(*id)
                .map(|def| def.variants.iter().map(|variant| variant.name.clone()).collect())
                .unwrap_or_default();
            Node::new(WidgetType::PickList)
                .text("Choose one")
                .named(&field.name)
                .options(options)
        }
        FieldType::Date => Node::new(WidgetType::DatePicker)
            .text("Choose a date")
            .named(&field.name),
        // The date picker has no time in it.
        FieldType::DateTime => input("2026-01-31 09:30"),
        FieldType::F32 | FieldType::F64 | FieldType::Decimal => input("0.00"),
        FieldType::I32 | FieldType::I64 | FieldType::U32 | FieldType::U64 | FieldType::Usize => {
            input("0")
        }
        FieldType::String | FieldType::Uuid => input(&label),
        // Not something one widget can fill in, so the page says what goes
        // here instead of leaving it out.
        FieldType::CustomStruct(_)
        | FieldType::Vec(_)
        | FieldType::Option(_)
        | FieldType::Missing(_) => builtin::text(field_type.label(types)),
    };
    builtin::labelled(&label, value)
}

fn table(def: &StructDef) -> Node {
    Node::new(WidgetType::DataTable).rows_of(
        def.id,
        def.fields.iter().map(|field| field.name.clone()).collect(),
    )
}

/// What a page for `def` is called and what is on it.
fn page(def: &StructDef, shape: Shape, types: &TypeSystem) -> (String, Node) {
    let one = in_words(&def.name);
    let entries: Vec<Node> = def.fields.iter().map(|field| entry(field, shape, types)).collect();

    match shape {
        Shape::List => {
            let many = plural(&one);
            let page = builtin::list().titled(&many).with(Slot::Rows, &[table(def).fill()]);
            (many, page)
        }
        Shape::Detail => {
            let page = builtin::detail().titled(&one).with(Slot::Fields, &entries);
            (format!("{one} details"), page)
        }
        Shape::Form => {
            let page = builtin::form().titled(&one).with(Slot::Fields, &entries);
            (format!("{one} form"), page)
        }
    }
}

/// Makes a page from a struct and selects it.
pub fn insert(
    views: &mut BTreeMap<Uuid, AppView>,
    selected: &mut Uuid,
    types: &TypeSystem,
    struct_id: Uuid,
    shape: Shape,
) -> bool {
    let Some(def) = types.get_struct(struct_id) else {
        return false;
    };
    let (name, node) = page(def, shape, types);
    insert_page(views, selected, &name, node.widget());

    let slot = if shape == Shape::List { Slot::Rows } else { Slot::Fields };
    let mut path = node.path_to(slot).expect("the page has the slot");
    if shape == Shape::List {
        path.push(0);
    }
    let view = views.get_mut(selected).expect("just made");
    let fields = path
        .iter()
        .fold(view.hierarchy.root(), |widget, &index| &widget.children[index]);

    view.made_from = Some(MadeFrom {
        struct_id,
        shape,
        fields: fields.id,
        known: def.fields.iter().map(|field| field.id).collect(),
    });
    true
}

/// The fields `view` has not been offered, unless there is no longer a place
/// for them.
fn new_fields<'a>(view: &AppView, types: &'a TypeSystem) -> Option<(&'a StructDef, Vec<&'a FieldDef>)> {
    let made = view.made_from.as_ref()?;
    let def = types.get_struct(made.struct_id)?;
    let place = view.hierarchy.get_widget_by_id(made.fields)?;

    let has_room = match made.shape {
        Shape::List => {
            place.widget_type == WidgetType::DataTable
                && place.properties.data_table_referenced_struct == Some(def.id)
        }
        Shape::Detail | Shape::Form => {
            matches!(place.widget_type, WidgetType::Column | WidgetType::Row)
        }
    };
    if !has_room {
        return None;
    }

    let shown = |field: &FieldDef| {
        made.shape == Shape::List
            && place
                .properties
                .data_table_columns
                .iter()
                .any(|column| column.field == field.name)
    };
    let fields: Vec<_> = def
        .fields
        .iter()
        .filter(|field| !made.known.contains(&field.id) && !shown(field))
        .collect();

    (!fields.is_empty()).then_some((def, fields))
}

pub fn missing(views: &BTreeMap<Uuid, AppView>, types: &TypeSystem) -> Vec<Missing> {
    let mut missing: Vec<_> = views
        .values()
        .filter_map(|view| {
            let (def, fields) = new_fields(view, types)?;
            let entry = Missing {
                view: view.id,
                view_name: view.name.clone(),
                struct_id: def.id,
                struct_name: def.name.clone(),
                fields: fields.iter().map(|field| in_words(&field.name)).collect(),
            };
            Some((view.order, entry))
        })
        .collect();
    missing.sort_by_key(|(order, _)| *order);
    missing.into_iter().map(|(_, entry)| entry).collect()
}

/// Puts a page's missing fields after the ones it has, or with `add` false
/// only stops mentioning them.
pub fn settle(view: &mut AppView, types: &TypeSystem, add: bool) -> bool {
    let Some((_, fields)) = new_fields(view, types) else {
        return false;
    };
    let made = view.made_from.clone().expect("it has missing fields");

    if add {
        for field in &fields {
            if made.shape == Shape::List {
                view.hierarchy
                    .get_widget_by_id_mut(made.fields)
                    .expect("there is a place for them")
                    .properties
                    .data_table_columns
                    .push(DataTableColumn::new(field.name.clone()));
            } else {
                let widget = entry(field, made.shape, types).widget();
                let added = view.hierarchy.insert_subtree(made.fields, widget, usize::MAX);
                debug_assert!(added.is_ok());
            }
        }
    }

    let known = &mut view.made_from.as_mut().expect("it has missing fields").known;
    known.extend(fields.iter().map(|field| field.id));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_like_words() {
        assert_eq!(in_words("LineItem"), "Line item");
        assert_eq!(in_words("due_date"), "Due date");
        assert_eq!(plural("Category"), "Categories");
        assert_eq!(plural("Day"), "Days");
        assert_eq!(plural("Box"), "Boxes");
    }

    #[test]
    fn a_page_says_what_its_struct_gained_and_takes_it_once() {
        for shape in Shape::ALL {
            let (mut types, order, _) = crate::code_gen_version_two::order_types();
            let FieldType::CustomStruct(id) = order else { unreachable!() };
            let mut views = BTreeMap::new();
            let mut selected = Uuid::nil();
            assert!(insert(&mut views, &mut selected, &types, id, shape));
            assert!(missing(&views, &types).is_empty());

            types
                .add_struct_field(id, "ship_by".to_string(), FieldType::Date)
                .unwrap();
            assert_eq!(missing(&views, &types)[0].fields, ["Ship by"]);

            let view = views.get_mut(&selected).unwrap();
            let size = |view: &AppView| {
                let fields = view.made_from.as_ref().unwrap().fields;
                let place = view.hierarchy.get_widget_by_id(fields).unwrap();
                place.children.len() + place.properties.data_table_columns.len()
            };
            let before = size(view);
            assert!(settle(view, &types, true));
            assert_eq!(size(view), before + 1);
            assert!(!settle(view, &types, true));

            // Ignoring one leaves the page alone.
            types
                .add_struct_field(id, "extra".to_string(), FieldType::Bool)
                .unwrap();
            let view = views.get_mut(&selected).unwrap();
            assert!(settle(view, &types, false));
            assert_eq!(size(view), before + 1);
            assert!(missing(&views, &types).is_empty());
        }
    }
}
