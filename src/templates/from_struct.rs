//! Pages made from a struct: a list of them, one of them, or a form for one.
//!
//! The page is a copy, and laying it out is up to the user from then on. It
//! only remembers which fields it was offered, so that one added to the
//! struct later can be pointed out.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::wiring::{self, Spot};
use super::{Node, Slot, builtin, insert_page};
use crate::action_system::CustomStateField;
use crate::action_system::flow::AppFlow;
use crate::code_gen_version_two::builder::to_snake_case;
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
    pub(super) shape: Shape,
    /// The widget the fields are in: a data table, or a column.
    pub(super) fields: WidgetId,
    /// The state that came with it: the list of them, the one it shows, or the
    /// one that is being filled in.
    #[serde(default)]
    pub(super) item: Option<Uuid>,
    /// Which one of the list that is, if any.
    #[serde(default)]
    pub(super) place: Option<Uuid>,
    /// What is wrong with what was filled in.
    #[serde(default)]
    pub(super) problem: Option<Uuid>,
    /// Where a form's fields get their values, and where they are taken from.
    #[serde(default)]
    pub(super) load: Option<Spot>,
    #[serde(default)]
    pub(super) save: Option<Spot>,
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

pub fn plural(word: &str) -> String {
    let vowel_y = ["ay", "ey", "oy", "uy"].iter().any(|end| word.ends_with(end));
    if word.ends_with('y') && !vowel_y {
        format!("{}ies", &word[..word.len() - 1])
    } else if ["s", "x", "ch", "sh"].iter().any(|end| word.ends_with(end)) {
        format!("{word}es")
    } else {
        format!("{word}s")
    }
}

/// Whether a field is there to tell one from another, and nothing to show.
pub(super) fn is_id(def: &StructDef, field: &FieldDef) -> bool {
    let is_key = crate::database::key(def).is_some_and(|key| key.id == field.id);
    match field.field_type {
        FieldType::Uuid => is_key || field.name == "id",
        // Someone has to come up with a text.
        FieldType::String => false,
        // The next number is found when one is added.
        _ => is_key,
    }
}

/// A field on a detail page or a form. `item` is Rust for what the page is
/// about.
fn entry(field: &FieldDef, shape: Shape, types: &TypeSystem, item: &str) -> Node {
    let place = format!("{item}.{}", field.name);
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
        return builtin::labelled(&label, table(def).rows_from(place, false).named(&field.name).fit_height());
    }

    if shape == Shape::Detail {
        let shown = match (&field.field_type, field_type) {
            (FieldType::Bool, _) => format!("if {place} {{ \"Yes\" }} else {{ \"No\" }}"),
            // What it holds has fields of its own, and no one way to say them.
            (_, FieldType::CustomStruct(_)) => {
                return builtin::labelled(&label, builtin::text(field_type.label(types)));
            }
            _ => place,
        };
        let sample = format!("{{{shown}}}");
        return builtin::labelled(&label, builtin::text(sample));
    }

    let input = |hint: &str| Node::new(WidgetType::TextInput).text(hint).named(&field.name);
    let value = match field_type {
        FieldType::Bool => {
            return Node::new(WidgetType::Checkbox).text(label).named(&field.name);
        }
        FieldType::CustomEnum(id) => Node::new(WidgetType::PickList)
            .text("Choose one")
            .named(&field.name)
            .choices_of(*id),
        FieldType::Link(id) => Node::new(WidgetType::PickList)
            .text("Choose one")
            .named(&field.name)
            .rows_to_choose(*id),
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
        def.fields.iter().filter(|field| !is_id(def, field)).map(|field| field.name.clone()).collect(),
    )
}

/// What a page for `def` is called and what is on it.
fn page(def: &StructDef, shape: Shape, types: &TypeSystem, item: &str) -> (String, Node) {
    let one = in_words(&def.name);
    let entries: Vec<Node> = def
        .fields
        .iter()
        .filter(|field| !is_id(def, field))
        .map(|field| entry(field, shape, types, item))
        .collect();

    match shape {
        Shape::List => {
            let many = plural(&one);
            let page = builtin::list()
                .titled(&many)
                // There is nothing yet that a search could do.
                .without("search")
                .with(Slot::Rows, &[table(def).rows_from(item.to_string(), true).fill()]);
            (many, page)
        }
        Shape::Detail => {
            let page = builtin::detail()
                .titled(&one)
                .beside("delete", false, &builtin::button("Back").named("back"))
                .with(Slot::Fields, &entries);
            (format!("{one} details"), page)
        }
        Shape::Form => {
            let page = builtin::form()
                .titled(&one)
                .with(Slot::Fields, &entries)
                .beside("cancel", true, &builtin::text("{self.problem}").named("what is wrong"));
            (format!("{one} form"), page)
        }
    }
}

/// The state a page comes with: what it is about, and what goes with that.
fn state(def: &StructDef, shape: Shape) -> Vec<CustomStateField> {
    let own = FieldType::CustomStruct(def.id);
    let field = |name: String, ty: FieldType, initial: &str| {
        let mut field = CustomStateField::new(name);
        field.field_type = ty;
        field.default_expr = initial.to_string();
        field
    };
    let blank = format!("{}::new()", def.name);
    let place = || {
        let ty = FieldType::Option(Box::new(FieldType::Usize));
        field("place".to_string(), ty, "None")
    };
    // A struct can be called what Rust or the page has a use for.
    let usable = |name: String| {
        match crate::enum_builder::validate_field_name(&name).is_ok() && name != "place" {
            true => name,
            false => format!("the_{name}"),
        }
    };
    let name = to_snake_case(&def.name);
    match shape {
        Shape::List => {
            vec![field(usable(plural(&name)), FieldType::Vec(Box::new(own)), "Vec::new()")]
        }
        Shape::Detail => vec![field(usable(name), own, &blank), place()],
        Shape::Form => vec![
            field("draft".to_string(), own, &blank),
            place(),
            field("problem".to_string(), FieldType::String, "String::new()"),
        ],
    }
}

/// Makes a page from a struct and selects it. Returns the flows that make it
/// work with the pages there are.
pub fn insert(
    views: &mut BTreeMap<Uuid, AppView>,
    selected: &mut Uuid,
    types: &TypeSystem,
    flows: &[AppFlow],
    struct_id: Uuid,
    shape: Shape,
) -> Option<Vec<AppFlow>> {
    let def = types.get_struct(struct_id)?;
    let state = state(def, shape);
    let item = format!("self.{}", state[0].name);
    let (name, node) = page(def, shape, types, &item);
    insert_page(views, selected, &name, node.widget());

    let slot = if shape == Shape::List { Slot::Rows } else { Slot::Fields };
    let mut path = node.path_to(slot).expect("the page has the slot");
    if shape == Shape::List {
        path.push(0);
    }
    let view = views.get_mut(selected).expect("just made");
    let fields = path
        .iter()
        .fold(view.hierarchy.root(), |widget, &index| &widget.children[index])
        .id;
    let id = |at: usize| state.get(at).map(|field| field.id);

    view.made_from = Some(MadeFrom {
        struct_id,
        shape,
        fields,
        item: id(0),
        place: id(1),
        problem: id(2),
        load: None,
        save: None,
        known: def.fields.iter().map(|field| field.id).collect(),
    });
    view.custom_state.extend(state);
    crate::schema::keep_a_list(types, views, struct_id);
    Some(wiring::connect(views, types, flows, *selected))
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
        .filter(|field| !made.known.contains(&field.id) && !shown(field) && !is_id(def, field))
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
/// only stops mentioning them. Returns the flows this changed, as they were.
pub fn settle(
    views: &mut BTreeMap<Uuid, AppView>,
    types: &TypeSystem,
    flows: &mut [AppFlow],
    view: Uuid,
    add: bool,
) -> Option<Vec<AppFlow>> {
    let id = view;
    let view = views.get_mut(&id)?;
    let (_, fields) = new_fields(view, types)?;
    let made = view.made_from.clone()?;
    let item = view.custom_state.iter().find(|field| Some(field.id) == made.item);
    let item = item.map_or("self".to_string(), |field| format!("self.{}", field.name));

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
                let widget = entry(field, made.shape, types, &item).widget();
                let added = view.hierarchy.insert_subtree(made.fields, widget, usize::MAX);
                debug_assert!(added.is_ok());
            }
        }
    }

    let known = &mut view.made_from.as_mut().expect("it has missing fields").known;
    known.extend(fields.iter().map(|field| field.id));

    let fields: Vec<_> = fields.into_iter().filter(|_| add).cloned().collect();
    Some(match made.shape == Shape::Form && !fields.is_empty() {
        true => wiring::extend(views, types, flows, id, &fields),
        false => Vec::new(),
    })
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
            assert!(insert(&mut views, &mut selected, &types, &[], id, shape).is_some());
            assert!(missing(&views, &types).is_empty());

            types
                .add_struct_field(id, "ship_by".to_string(), FieldType::Date)
                .unwrap();
            assert_eq!(missing(&views, &types)[0].fields, ["Ship by"]);

            let size = |view: &AppView| {
                let fields = view.made_from.as_ref().unwrap().fields;
                let place = view.hierarchy.get_widget_by_id(fields).unwrap();
                place.children.len() + place.properties.data_table_columns.len()
            };
            let before = size(&views[&selected]);
            let mut settle = |views: &mut _, types: &_, add| {
                settle(views, types, &mut [], selected, add).is_some()
            };
            assert!(settle(&mut views, &types, true));
            assert_eq!(size(&views[&selected]), before + 1);
            assert!(!settle(&mut views, &types, true));

            // Ignoring one leaves the page alone.
            types
                .add_struct_field(id, "extra".to_string(), FieldType::Bool)
                .unwrap();
            assert!(settle(&mut views, &types, false));
            assert_eq!(size(&views[&selected]), before + 1);
            assert!(missing(&views, &types).is_empty());
        }
    }
}
