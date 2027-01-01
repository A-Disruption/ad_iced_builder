//! The inside of a node: what is chosen on it, and the pins its wires attach
//! to.
//!
//! Every control hands back the whole node as it should be, so there is one
//! message for all of them.

use super::editor::{Message, Pin};
use crate::data_structures::widget_hierarchy::ListOfItems;
use super::flow::{
    FieldSource,
    AppFlow, Change, Destination, EventRow, FieldRef, Is, ItemChange, Keys, Which, Node, NodeKind, TRIGGER, Test,
    Trigger, Value,
};
use crate::data_structures::types::types::WidgetId;
use crate::enum_builder::{FieldDef, FieldType, TypeSystem};
use crate::logic::flows::{Local, at_hand, covers_all};
use crate::logic::parts;
use crate::logic::project::{Found, Project};
use iced::Widget as _;
use crate::ui;
use crate::ui::widget::{button, checkbox, column, container, filter_list, row, space, text, text_editor, text_input};
use iced::{Alignment, Element, Font, Length};
use iced_nodegraph::prelude::*;
use std::collections::HashMap;
use tree_sitter_highlighter::{TreeSitterIcedHighlighter, TsSettings};
use uuid::Uuid;

pub const NODE_WIDTH: f32 = 330.0;
const SMALL: f32 = ui::SMALL;
/// Room for a pin on each side of a row, so that the pins are in a line.
pub const GUTTER: f32 = 14.0;

/// Something to pick, by what it is called.
#[derive(Debug, Clone)]
pub struct Choice<T> {
    pub label: String,
    pub value: T,
}

impl<T: PartialEq> PartialEq for Choice<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn choice<T>(label: impl Into<String>, value: T) -> Choice<T> {
    Choice { label: label.into(), value }
}

#[derive(Debug, Clone)]
pub struct WidgetChoice {
    pub place: (Uuid, WidgetId),
    pub events: Vec<&'static str>,
}

impl PartialEq for WidgetChoice {
    fn eq(&self, other: &Self) -> bool {
        self.place == other.place
    }
}

/// What the project has to choose from.
#[derive(Debug, Clone, Default)]
pub struct Choices {
    pub types: TypeSystem,
    pub fields: Vec<(Choice<FieldRef>, Found)>,
    /// State with a type that nothing here can pick, but a node may be set to.
    pub others: Vec<Choice<FieldRef>>,
    pub widgets: Vec<Choice<WidgetChoice>>,
    pub destinations: Vec<Choice<Destination>>,
    /// What going there does to the state of a page switcher.
    pub sets: Vec<(Destination, String)>,
    /// The flows that wait to be run by another.
    pub called: Vec<Choice<Uuid>>,
    /// How a formula in each flow writes each field.
    pub written: HashMap<Uuid, Vec<(FieldRef, String)>>,
    /// What the values of each node can use by name.
    pub at_hand: HashMap<(Uuid, u64), Vec<Local>>,
}

impl Choices {
    pub fn gather(project: &Project<'_>, flows: &[AppFlow]) -> Self {
        let types = project.types;
        let mut choices = Self { types: types.clone(), ..Self::default() };
        let mut views: Vec<_> = project.views.values().collect();
        views.sort_by_key(|view| view.order);
        // The pages in a switcher are offered there first.
        let switched = |page: Uuid| {
            let mut all = project.refs.values().flatten().filter(|refs| refs.is_multi());
            all.any(|refs| refs.held().any(|(id, _)| id == page))
        };
        let mut whole = Vec::new();

        for view in &views {
            for state in project.state(view.id) {
                let field =
                    FieldRef { view: view.id, source: state.source.clone(), path: Vec::new() };
                choices.add_field(project, field, &view.name, 3);
            }

            crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
                let names = &project.names[&view.id];
                let events: Vec<_> =
                    parts::events(widget, names, types).iter().map(|event| event.name).collect();
                if !events.is_empty() {
                    let label = format!("{}: {}", view.name, names[&widget.id]);
                    let place = (view.id, widget.id);
                    choices.widgets.push(choice(label, WidgetChoice { place, events }));
                }
            });

            let is_bar =
                project.title_bar.as_ref().is_some_and(|bar| bar.view_id == view.id);
            if !is_bar && views.len() > 1 {
                let label = match switched(view.id) {
                    true => format!("{}, in the whole window", view.name),
                    false => view.name.clone(),
                };
                whole.push(choice(label, Destination::Page(view.id)));
            }
        }
        for view in &views {
            for switcher in project.refs[&view.id].iter().filter(|refs| refs.is_multi()) {
                for (page, _) in switcher.held() {
                    let name = project.views.get(&page).map_or("?", |page| page.name.as_str());
                    let shows =
                        Destination::Switcher { view: view.id, widget: switcher.widget_id, page };
                    let label = format!("{name}, in {}: {}", view.name, switcher.field_name);
                    choices.destinations.push(choice(label, shows.clone()));
                    let variant = switcher.selection(page).unwrap_or_default();
                    let sets = format!("Sets {}_selection to {variant}", switcher.field_name);
                    choices.sets.push((shows, sets));
                }
            }
        }

        choices.destinations.extend(whole);

        for flow in flows {
            let home = crate::logic::flows::home(flow, project.main);
            let written = choices.fields.iter().filter_map(|(field, found)| {
                let path = project.path(home, field.value.view)?;
                Some((field.value.clone(), format!("self{path}.{}", found.name)))
            });
            let written = written.collect();
            choices.written.insert(flow.id, written);
            if flow.trigger == Trigger::Called {
                choices.called.push(choice(&flow.name, flow.id));
            }
            for node in &flow.nodes {
                choices.at_hand.insert((flow.id, node.id), at_hand(project, flow, node));
            }
        }
        choices
    }

    /// Adds a field and the ones inside it.
    fn add_field(&mut self, project: &Project<'_>, field: FieldRef, view: &str, deep: usize) {
        let Some(found) = project.find(&field) else {
            return;
        };
        let Some(ty) = found.ty.clone() else {
            self.others.push(choice(format!("{view}: {}", found.name), field));
            return;
        };
        self.fields.push((choice(format!("{view}: {}", found.name), field.clone()), found));
        if let FieldType::CustomStruct(id) = ty
            && let Some(def) = project.types.get_struct(id).filter(|_| deep > 0)
        {
            for inner in &def.fields {
                let mut field = field.clone();
                field.path.push(inner.id);
                self.add_field(project, field, view, deep - 1);
            }
        }
    }

    /// The lists of structs a view keeps.
    pub fn lists(&self, view: Uuid) -> Vec<ListOfItems> {
        let own = self.fields.iter().filter(|(field, _)| {
            field.value.view == view && matches!(field.value.source, FieldSource::Own(_))
        });
        own.filter_map(|(_, found)| match found.ty.as_ref()? {
            FieldType::Vec(inner) => match **inner {
                FieldType::CustomStruct(item) => {
                    Some(ListOfItems { code: format!("self.{}", found.name), item })
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
    }

    /// A field as something picked, also when it cannot be picked here.
    fn named(&self, field: &FieldRef) -> Choice<FieldRef> {
        let mut known = self.fields.iter().map(|(field, _)| field).chain(&self.others);
        let known = known.find(|known| known.value == *field).cloned();
        known.unwrap_or_else(|| choice("(gone)", field.clone()))
    }

    fn type_of(&self, field: &FieldRef) -> Option<&FieldType> {
        self.fields.iter().find(|(other, _)| other.value == *field)?.1.ty.as_ref()
    }

    pub fn find(&self, field: &FieldRef) -> Option<Found> {
        self.fields.iter().find(|(other, _)| other.value == *field).map(|(_, found)| found.clone())
    }

    fn type_of_value(&self, node: (Uuid, u64), value: &Value) -> Option<FieldType> {
        match value {
            Value::Field(field) => self.type_of(field).cloned(),
            Value::Event(name) => {
                self.at_hand.get(&node)?.iter().find(|(other, _)| other == name)?.1.clone()
            }
            Value::Variant(id) => self
                .types
                .all_enums()
                .into_iter()
                .find(|def| def.variants.iter().any(|variant| variant.id == *id))
                .map(|def| FieldType::CustomEnum(def.id)),
            Value::Opposite => Some(FieldType::Bool),
            Value::Typed(_) | Value::Formula(_) => None,
        }
    }

    /// What is in a list.
    fn item_of(&self, list: Option<&FieldRef>) -> Option<FieldType> {
        match self.type_of(list?)? {
            FieldType::Vec(item) => Some((**item).clone()),
            _ => None,
        }
    }

    /// The fields of a struct.
    fn fields_in(&self, ty: Option<&FieldType>) -> &[FieldDef] {
        let def = match ty {
            Some(FieldType::CustomStruct(id)) => self.types.get_struct(*id),
            _ => None,
        };
        def.map_or(&[], |def| &def.fields)
    }

    fn variants(&self, ty: Option<&FieldType>) -> Option<Vec<Choice<Uuid>>> {
        let inner = match ty? {
            FieldType::Option(inner) => inner,
            ty => ty,
        };
        let FieldType::CustomEnum(id) = inner else {
            return None;
        };
        let def = self.types.get_enum(*id)?;
        Some(def.variants.iter().map(|variant| choice(&variant.name, variant.id)).collect())
    }
}

type Body<'a> = Vec<Element<'a, Message>>;

/// The Rust in nodes, each piece with its cursor: the flow's, the node's and
/// the place on the node, counted as in `logic::flows::values_of`.
pub type Codes = HashMap<(Uuid, u64, usize), text_editor::Content>;

/// Where on a node a value is.
#[derive(Clone, Copy)]
struct Place<'a> {
    node: (Uuid, u64),
    at: usize,
    codes: &'a Codes,
    /// Whether the value goes where there is one already.
    has_value: bool,
}

impl<'a> Place<'a> {
    fn nth(self, more: usize) -> Self {
        Self { at: self.at + more, ..self }
    }

    fn with_value(self, has_value: bool) -> Self {
        Self { has_value, ..self }
    }

    /// Room to write Rust in. It is as tall as what is in it.
    fn code(self, hint: &'a str, written: &'a str) -> Element<'a, Message> {
        let (flow, id) = self.node;
        let at = self.at;
        let Some(content) = self.codes.get(&(flow, id, at)) else {
            return text(written).font(ui::CODE).size(SMALL).boxed();
        };
        let settings = TsSettings { text: content.text().into() };
        text_editor(content)
            .placeholder(hint)
            .highlight_with::<TreeSitterIcedHighlighter>(settings, ui::code)
            .on_action(move |action| Message::Coded(id, at, action))
            .wrapping(text::Wrapping::WordOrGlyph)
            .font(ui::CODE)
            .size(SMALL)
            .padding(6)
            .boxed()
    }
}

/// One row, with the pins that belong to it.
fn line<'a>(
    left: Option<Pin>,
    content: impl iced::Widget<Message> + 'a,
    right: Option<Pin>,
) -> Element<'a, Message> {
    let dot = || space().width(1).height(10);
    let gutter = |inner: Element<'a, Message>| {
        container(inner).width(Length::Fixed(GUTTER)).height(Length::Fixed(14.0))
    };
    let left = match left {
        Some(id) => pin!(Left, id, dot(), Input, ()).boxed(),
        None => space().boxed(),
    };
    let right = match right {
        Some(id) => pin!(Right, id, dot(), Output, ()).boxed(),
        None => space().boxed(),
    };
    row![gutter(left), container(content).width(Length::Fill), gutter(right)]
        .spacing(4)
        .align_y(Alignment::Center)
        .boxed()
}

fn label<'a>(content: impl text::IntoFragment<'a>) -> iced::widget::Text<'a, iced::Theme> {
    text(content).size(SMALL)
}

fn small_button<'a>(content: &'a str, message: Message) -> Element<'a, Message> {
    button(label(content)).on_press(message).padding([2, 5]).style(button::text).boxed()
}

/// A list to pick one of, by typing too. `None` in the list's place says that there is
/// nothing to pick.
fn pick<'a, T: Clone + PartialEq + 'a>(
    selected: Option<Choice<T>>,
    options: Vec<Choice<T>>,
    placeholder: &str,
    on: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let names: Vec<String> = options.iter().map(ToString::to_string).collect();
    let selected = selected.map(|choice| {
        let at = options.iter().position(|option| *option == choice);
        (choice.to_string(), at)
    });
    filter_list(selected, names, placeholder, SMALL, move |at| on(options[at].value.clone()))
}

fn typed<'a>(
    placeholder: &'a str,
    value: impl text::IntoFragment<'a>,
    on: impl Fn(String) -> Message + 'a,
) -> iced::widget::TextInput<'a, Message> {
    text_input(placeholder, value.into_fragment()).on_input(on).size(SMALL).padding([3, 6]).width(Length::Fill)
}

fn field_picker<'a>(
    selected: Option<&FieldRef>,
    choices: &'a Choices,
    on: impl Fn(FieldRef) -> Message + 'a,
) -> Element<'a, Message> {
    let options: Vec<_> = choices.fields.iter().map(|(field, _)| field.clone()).collect();
    let selected = selected.map(|field| choices.named(field));
    pick(selected, options, "Choose a field", on)
}

/// Where a value comes from, and the value.
fn value_editor<'a>(
    value: &'a Value,
    wanted: Option<FieldType>,
    place: Place<'a>,
    choices: &'a Choices,
    on: impl Fn(Value) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    let variants = choices.variants(wanted.as_ref());
    let plain = match &variants {
        Some(variants) => variants.first().map_or(Value::default(), |v| Value::Variant(v.value)),
        None => Value::default(),
    };
    // A field of the right type is the likelier one.
    let field = choices
        .fields
        .iter()
        .find(|(_, found)| wanted.is_none() || found.ty == wanted)
        .or(choices.fields.first());
    let node = place.node;
    let brought = choices.at_hand.get(&node).map_or(&[][..], Vec::as_slice);

    let mut sources = vec![choice("Value", plain)];
    sources.extend(field.map(|(field, _)| choice("Field", Value::Field(field.value.clone()))));
    sources.extend(
        brought.first().map(|(name, _)| choice("By name", Value::Event(name.clone()))),
    );
    // A formula goes on from what is there.
    let begun = match value {
        Value::Field(field) => choices
            .written
            .get(&node.0)
            .and_then(|written| written.iter().find(|(other, _)| other == field))
            .map(|(_, code)| code.clone()),
        Value::Event(name) => Some(name.clone()),
        _ => None,
    };
    sources.push(choice("Formula", Value::Formula(begun.unwrap_or_default())));

    let same = |a: &Value, b: &Value| match (a, b) {
        (
            Value::Typed(_) | Value::Variant(_) | Value::Opposite,
            Value::Typed(_) | Value::Variant(_) | Value::Opposite,
        ) => true,
        (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
    };
    let source = sources.iter().find(|source| same(&source.value, value)).cloned();
    let set = on.clone();
    let source = container(pick(source, sources, "From", set)).width(Length::Fixed(88.0));

    let editor: Element<'a, Message> = match value {
        Value::Typed(_) | Value::Variant(_) if variants.is_some() => {
            let variants = variants.unwrap_or_default();
            let selected = variants.iter().find(|v| *value == Value::Variant(v.value)).cloned();
            pick(selected, variants, "Choose", move |id| on(Value::Variant(id)))
        }
        Value::Typed(_) | Value::Opposite if wanted == Some(FieldType::Bool) => {
            let mut options =
                ["true", "false"].map(|word| choice(word, Value::Typed(word.to_string()))).to_vec();
            if place.has_value {
                options.push(choice("toggle", Value::Opposite));
            }
            let selected = options.iter().find(|option| option.value == *value).cloned();
            pick(selected, options, "Choose", on)
        }
        Value::Typed(text) => {
            let hint = match &wanted {
                Some(FieldType::Date) => "2026-01-31",
                Some(FieldType::DateTime) => "2026-01-31 14:30",
                Some(FieldType::String) => "Text",
                Some(FieldType::CustomStruct(_) | FieldType::Vec(_)) => "Choose where it is from",
                None => "Value",
                Some(_) => "0",
            };
            typed(hint, text, move |text| on(Value::Typed(text))).boxed()
        }
        Value::Variant(_) | Value::Opposite => label("(not one of these)").boxed(),
        Value::Field(field) => {
            field_picker(Some(field), choices, move |field| on(Value::Field(field)))
        }
        Value::Event(name) => {
            let options: Vec<_> =
                brought.iter().map(|(name, _)| choice(name, name.clone())).collect();
            pick(Some(choice(name, name.clone())), options, "Choose", move |name| {
                on(Value::Event(name))
            })
        }
        // All the width there is, as Rust is long.
        Value::Formula(code) => {
            return column![source, place.code("self.count + 1", code)].spacing(4).boxed();
        }
    };
    row![source, editor].spacing(4).align_y(Alignment::Center).boxed()
}

/// A copy of a list with one item changed.
fn with<T: Clone>(all: &[T], at: usize, change: impl FnOnce(&mut T)) -> Vec<T> {
    let mut all = all.to_vec();
    if let Some(item) = all.get_mut(at) {
        change(item);
    }
    all
}

fn without<T: Clone>(all: &[T], at: usize) -> Vec<T> {
    let mut all = all.to_vec();
    if at < all.len() {
        all.remove(at);
    }
    all
}

fn more<T: Clone + Default>(all: &[T]) -> Vec<T> {
    let mut all = all.to_vec();
    all.push(T::default());
    all
}

/// Everything under a node's title.
pub fn body<'a>(
    node: &'a Node,
    flow: &'a AppFlow,
    choices: &'a Choices,
    codes: &'a Codes,
) -> Element<'a, Message> {
    let id = node.id;
    let here = (flow.id, id);
    let place = Place { node: here, at: 0, codes, has_value: false };
    let edited = move |kind| Message::Edited(id, kind);
    let on = Some(Pin::Way(0));
    let rows: Body<'a> = match &node.kind {
        NodeKind::Set(changes) => {
            let mut rows = vec![line(Some(Pin::In), label("Then"), on)];
            for (at, change) in changes.iter().enumerate() {
                let wanted = change.field.as_ref().and_then(|field| choices.type_of(field));
                let field = field_picker(change.field.as_ref(), choices, move |field| {
                    edited(NodeKind::Set(with(changes, at, |change| {
                        // A value of the old type is of no use.
                        if choices.type_of(&field)
                            != change.field.as_ref().and_then(|field| choices.type_of(field))
                        {
                            change.value = first_value(&field, choices);
                        }
                        change.field = Some(field);
                    })))
                });
                let gone = small_button("\u{2715}", edited(NodeKind::Set(without(changes, at))));
                rows.push(line(None, row![field, gone].align_y(Alignment::Center), None));
                let value =
                    value_editor(&change.value, wanted.cloned(), place.nth(at).with_value(true), choices, move |value| {
                        edited(NodeKind::Set(with(changes, at, |change| change.value = value)))
                    });
                rows.push(line(None, value, None));
            }
            let add = small_button("+ Another field", edited(NodeKind::Set(more::<Change>(changes))));
            rows.push(line(None, add, None));
            rows
        }
        NodeKind::If { tests, any } => {
            let any = *any;
            let kind = move |tests| edited(NodeKind::If { tests, any });
            let mut rows = vec![line(Some(Pin::In), space(), None)];
            for (at, test) in tests.iter().enumerate() {
                if at > 0 {
                    let word = if any { "or" } else { "and" };
                    let flip = NodeKind::If { tests: tests.clone(), any: !any };
                    rows.push(line(None, small_button(word, edited(flip)), None));
                }
                let left_type = choices.type_of_value(here, &test.left);
                let left = value_editor(
                    &test.left,
                    choices.type_of_value(here, &test.right),
                    place.nth(2 * at),
                    choices,
                    move |left| kind(with(tests, at, |test| test.left = left)),
                );
                rows.push(line(None, left, None));

                let options: Vec<_> = Is::ALL.iter().map(|is| choice(is.to_string(), *is)).collect();
                let is = pick(
                    Some(choice(test.is.to_string(), test.is)),
                    options,
                    "is",
                    move |is| kind(with(tests, at, |test| test.is = is)),
                );
                let gone = small_button("\u{2715}", kind(without(tests, at)));
                rows.push(line(None, row![is, gone].align_y(Alignment::Center), None));

                if test.is.compares() {
                    // A list is asked about one of its items.
                    let wanted = match left_type {
                        Some(FieldType::Vec(item)) if test.is == Is::Containing => Some(*item),
                        ty => ty,
                    };
                    let right = value_editor(&test.right, wanted, place.nth(2 * at + 1), choices, move |right| {
                        kind(with(tests, at, |test| test.right = right))
                    });
                    rows.push(line(None, right, None));
                }
            }
            rows.push(line(None, small_button("+ Condition", kind(more::<Test>(tests))), None));
            rows.push(way("then", Pin::Way(0)));
            rows.push(way("otherwise", Pin::Way(1)));
            rows
        }
        NodeKind::Match { on, arms } => {
            let subject = value_editor(on, None, place, choices, move |on| {
                let ty = choices.type_of_value(here, &on);
                // Every variant gets a way of its own.
                match choices.variants(ty.as_ref()).filter(|_| ty != None) {
                    Some(variants) => Message::Rearmed(
                        id,
                        NodeKind::Match {
                            on,
                            arms: variants.iter().map(|v| v.value.to_string()).collect(),
                        },
                    ),
                    None => edited(NodeKind::Match { on, arms: arms.clone() }),
                }
            });
            let mut rows = vec![line(Some(Pin::In), subject, None)];
            let ty = choices.type_of_value(here, on);
            let variants = choices.variants(ty.as_ref());
            for (at, arm) in arms.iter().enumerate() {
                let less = NodeKind::Match { on: on.clone(), arms: without(arms, at) };
                let gone = small_button("\u{2715}", Message::WayRemoved(id, at, less));
                let name: Element<'a, Message> = match &variants {
                    Some(variants) => {
                        let known = variants.iter().find(|v| v.value.to_string() == *arm);
                        let name = known.map_or("(gone)".to_string(), |v| v.label.clone());
                        container(label(name)).width(Length::Fill).align_x(Alignment::End).boxed()
                    }
                    None => typed("Value", arm, move |arm| {
                        let arms = with(arms, at, |old| *old = arm);
                        edited(NodeKind::Match { on: on.clone(), arms })
                    })
                    .boxed(),
                };
                let content = row![name, gone].align_y(Alignment::Center);
                rows.push(line(None, content, Some(Pin::Way(at))));
            }
            let mut adds = row![].spacing(4);
            match &variants {
                Some(variants) => {
                    let missing = variants.iter().find(|v| !arms.contains(&v.value.to_string()));
                    if let Some(missing) = missing {
                        let mut arms = arms.clone();
                        arms.push(missing.value.to_string());
                        let next = NodeKind::Match { on: on.clone(), arms };
                        adds = adds.push(small_button("+ Variant", Message::WayAdded(id, next)));
                    }
                }
                None => {
                    let next = NodeKind::Match { on: on.clone(), arms: more(arms) };
                    adds = adds.push(small_button("+ Value", Message::WayAdded(id, next)));
                }
            }
            rows.push(line(None, adds, None));
            if !covers_all(&choices.types, on, arms, |field| choices.find(field)) {
                rows.push(way("anything else", Pin::Way(arms.len())));
            }
            rows
        }
        NodeKind::GoTo(destination) => {
            let selected = destination.as_ref().map(|destination| {
                let known = choices.destinations.iter().find(|other| other.value == *destination);
                known.cloned().unwrap_or_else(|| choice("(gone)", destination.clone()))
            });
            let picker = pick(selected, choices.destinations.clone(), "Choose a page", move |to| {
                edited(NodeKind::GoTo(Some(to)))
            });
            let mut lines = vec![line(Some(Pin::In), picker, on)];
            if let Some(sets) = destination.as_ref().and_then(|it| choices.sets.iter().find(|(to, _)| to == it)) {
                lines.push(line(None, text(&sets.1).size(SMALL).style(text::secondary).boxed(), on));
            }
            lines
        }
        NodeKind::Run(called) => {
            let selected = called.map(|called| {
                let known = choices.called.iter().find(|other| other.value == called);
                known.cloned().unwrap_or_else(|| choice("(gone)", called))
            });
            let picker = pick(selected, choices.called.clone(), "Choose a flow", move |flow| {
                edited(NodeKind::Run(Some(flow)))
            });
            vec![line(Some(Pin::In), picker, on)]
        }
        NodeKind::Make { of, name, fields } => {
            let make = move |of, name, fields| edited(NodeKind::Make { of, name, fields });
            let options: Vec<_> =
                choices.types.all_structs().iter().map(|def| choice(&def.name, def.id)).collect();
            let selected = of.map(|of| {
                let known = options.iter().find(|option| option.value == of);
                known.cloned().unwrap_or_else(|| choice("(gone)", of))
            });
            let picker = pick(selected, options, "Choose a struct", move |of| {
                let def = choices.types.get_struct(of);
                // What tells one from another is new in each.
                let ids = def.into_iter().flat_map(|def| &def.fields);
                let ids = ids.filter(|field| field.field_type == FieldType::Uuid).map(|field| {
                    let value = Value::Formula("uuid::Uuid::new_v4()".to_string());
                    ItemChange { field: Some(field.id), value }
                });
                let name = def.map_or(name.clone(), |def| {
                    use crate::code_gen_version_two::builder::to_snake_case;
                    format!("new_{}", to_snake_case(&def.name))
                });
                make(Some(of), name, ids.collect())
            });
            let called = typed("new_item", name, move |name| make(*of, name, fields.clone()));
            let mut rows = vec![
                line(Some(Pin::In), picker, on),
                line(None, named("called", called.boxed()), None),
            ];
            let ty = of.map(FieldType::CustomStruct);
            rows.extend(item_changes(fields, ty, false, place, choices, move |fields| {
                make(*of, name.clone(), fields)
            }));
            rows
        }
        NodeKind::AddItem { list, value } => {
            let picker = list_picker(list.as_ref(), choices, move |list| {
                let value = value_for(choices.item_of(Some(&list)).as_ref(), here, choices);
                edited(NodeKind::AddItem { list: Some(list), value })
            });
            let item = choices.item_of(list.as_ref());
            let value = value_editor(value, item, place, choices, move |value| {
                edited(NodeKind::AddItem { list: list.clone(), value })
            });
            vec![line(Some(Pin::In), picker, on), line(None, value, None)]
        }
        NodeKind::ChangeItem { list, which, changes } => {
            let kind = move |list, which, changes| {
                edited(NodeKind::ChangeItem { list, which, changes })
            };
            let item = choices.item_of(list.as_ref());
            let old = item.clone();
            let picker = list_picker(list.as_ref(), choices, move |list| {
                match choices.item_of(Some(&list)) == old {
                    true => kind(Some(list), which.clone(), changes.clone()),
                    false => kind(Some(list), Which::default(), vec![ItemChange::default()]),
                }
            });
            let mut rows = vec![line(Some(Pin::In), picker, None)];
            rows.extend(which_rows(which, item.clone(), place, choices, move |which| {
                kind(list.clone(), which, changes.clone())
            }));
            rows.extend(item_changes(changes, item, true, place.nth(1), choices, move |changes| {
                kind(list.clone(), which.clone(), changes)
            }));
            rows.push(way("then", Pin::Way(0)));
            rows.push(way("if it is not there", Pin::Way(1)));
            rows
        }
        NodeKind::RemoveItem { list, which } => {
            let item = choices.item_of(list.as_ref());
            let old = item.clone();
            let picker = list_picker(list.as_ref(), choices, move |list| {
                let same = choices.item_of(Some(&list)) == old;
                let which = if same { which.clone() } else { Which::default() };
                edited(NodeKind::RemoveItem { list: Some(list), which })
            });
            let mut rows = vec![line(Some(Pin::In), picker, None)];
            rows.extend(which_rows(which, item, place, choices, move |which| {
                edited(NodeKind::RemoveItem { list: list.clone(), which })
            }));
            rows.push(way("then", Pin::Way(0)));
            rows.push(way("if it is not there", Pin::Way(1)));
            rows
        }
        NodeKind::ForEach { list, name } => {
            let picker = list_picker(list.as_ref(), choices, move |list| {
                edited(NodeKind::ForEach { list: Some(list), name: name.clone() })
            });
            let called = typed("item", name, move |name| {
                edited(NodeKind::ForEach { list: list.clone(), name })
            });
            vec![
                line(Some(Pin::In), picker, None),
                line(None, named("called", called.boxed()), None),
                way("with each", Pin::Way(0)),
                way("afterwards", Pin::Way(1)),
            ]
        }
        NodeKind::Rust(written) => {
            vec![line(Some(Pin::In), place.code("self.count += 1;", written), on)]
        }
        NodeKind::Clear(field) => {
            let picker = field_picker(field.as_ref(), choices, move |field| {
                edited(NodeKind::Clear(Some(field)))
            });
            vec![line(Some(Pin::In), picker, on)]
        }
        NodeKind::Read { from, to, name } => {
            let kind = move |from, to, name| edited(NodeKind::Read { from, to, name });
            let text = value_editor(from, Some(FieldType::String), place, choices, move |from| {
                kind(from, to.clone(), name.clone())
            });
            let options: Vec<_> = FieldType::PRIMITIVES
                .into_iter()
                .filter(|ty| {
                    !matches!(ty, FieldType::String | FieldType::Bool | FieldType::Uuid)
                })
                .map(|ty| choice(ty.label(&choices.types), ty))
                .collect();
            let selected = options.iter().find(|option| option.value == *to).cloned();
            let ty = pick(selected, options, "Choose", move |to| {
                kind(from.clone(), to, name.clone())
            });
            let called =
                typed("number", name, move |name| kind(from.clone(), to.clone(), name));
            vec![
                line(Some(Pin::In), text, None),
                line(None, named("as", ty), None),
                line(None, named("called", called.boxed()), None),
                way("then", Pin::Way(0)),
                way("if it cannot be read", Pin::Way(1)),
            ]
        }
    };
    column(rows).spacing(4).boxed()
}

/// A control with a word in front of it.
fn named<'a>(name: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
    row![container(label(name)).width(Length::Fixed(44.0)), control]
        .spacing(4)
        .align_y(Alignment::Center)
        .boxed()
}

/// The fields that are lists, to pick one of.
fn list_picker<'a>(
    selected: Option<&FieldRef>,
    choices: &'a Choices,
    on: impl Fn(FieldRef) -> Message + 'a,
) -> Element<'a, Message> {
    let is_list = |found: &Found| matches!(found.ty, Some(FieldType::Vec(_)));
    let options: Vec<_> = choices
        .fields
        .iter()
        .filter(|(_, found)| is_list(found))
        .map(|(field, _)| field.clone())
        .collect();
    let selected = selected.map(|field| {
        let known = options.iter().find(|option| option.value == *field);
        known.cloned().unwrap_or_else(|| choice("(gone)", field.clone()))
    });
    pick(selected, options, "Choose a list", on)
}

/// The likeliest value of a type.
fn value_for(ty: Option<&FieldType>, node: (Uuid, u64), choices: &Choices) -> Value {
    if let Some(variants) = choices.variants(ty) {
        return variants.first().map_or(Value::default(), |v| Value::Variant(v.value));
    }
    match ty {
        Some(FieldType::CustomStruct(_)) => {
            let names = choices.at_hand.get(&node).map_or(&[][..], Vec::as_slice);
            let name = names.iter().rev().find(|(_, other)| other.as_ref() == ty);
            let field = || choices.fields.iter().find(|(_, found)| found.ty.as_ref() == ty);
            name.map(|(name, _)| Value::Event(name.clone()))
                .or_else(|| field().map(|(field, _)| Value::Field(field.value.clone())))
                .unwrap_or_default()
        }
        _ => Value::default(),
    }
}

/// The fields of a struct that get new values, each with a value.
fn item_changes<'a>(
    changes: &'a [ItemChange],
    item: Option<FieldType>,
    or_all: bool,
    place: Place<'a>,
    choices: &'a Choices,
    on: impl Fn(Vec<ItemChange>) -> Message + Clone + 'a,
) -> Body<'a> {
    let mut options: Vec<Choice<Option<Uuid>>> = Vec::new();
    if or_all {
        options.push(choice("all of it", None));
    }
    let fields = choices.fields_in(item.as_ref());
    options.extend(fields.iter().map(|field| choice(&field.name, Some(field.id))));
    let type_of = move |id: Option<Uuid>| match id {
        None => item.clone().filter(|_| or_all),
        Some(id) => {
            fields.iter().find(|field| field.id == id).map(|field| field.field_type.clone())
        }
    };

    let mut rows = Vec::new();
    for (at, change) in changes.iter().enumerate() {
        let known = options.iter().find(|option| option.value == change.field).cloned();
        let selected = known.or_else(|| change.field.map(|id| choice("(gone)", Some(id))));
        let (set, types) = (on.clone(), type_of.clone());
        let field = pick(selected, options.clone(), "Choose a field", move |field| {
            let value = value_for(types(field).as_ref(), place.node, choices);
            set(with(changes, at, |change| *change = ItemChange { field, value }))
        });
        let gone = small_button("\u{2715}", on(without(changes, at)));
        rows.push(line(None, row![field, gone].align_y(Alignment::Center), None));
        let set = on.clone();
        // All of an item can be changed, and so has a value.
        let here = place.nth(at).with_value(or_all);
        let value = value_editor(&change.value, type_of(change.field), here, choices, move |value| {
            set(with(changes, at, |change| change.value = value))
        });
        rows.push(line(None, value, None));
    }
    rows.push(line(None, small_button("+ Field", on(more(changes))), None));
    rows
}

/// Which item of a list is meant.
fn which_rows<'a>(
    which: &'a Which,
    item: Option<FieldType>,
    place: Place<'a>,
    choices: &'a Choices,
    on: impl Fn(Which) -> Message + Clone + 'a,
) -> Body<'a> {
    let fields = choices.fields_in(item.as_ref());
    // At a place, or by a field, or by all of it.
    let mut options = vec![choice("the one at place", None)];
    options.extend(
        fields.iter().map(|field| choice(format!("the one whose {} is", field.name), Some(Some(field.id)))),
    );
    options.push(choice("the one that is", Some(None)));
    let (by, value, wanted) = match which {
        Which::At(value) => (None, value, Some(FieldType::Usize)),
        Which::With(None, value) => (Some(None), value, item),
        Which::With(Some(id), value) => {
            let field = fields.iter().find(|field| field.id == *id);
            (Some(Some(*id)), value, field.map(|field| field.field_type.clone()))
        }
    };
    let known = options.iter().find(|option| option.value == by).cloned();
    let make = |by, value| match by {
        None => Which::At(value),
        Some(field) => Which::With(field, value),
    };
    let set = on.clone();
    let how = pick(known.or(Some(choice("(gone)", by))), options, "Choose", move |by| {
        let field = by.flatten().and_then(|id| fields.iter().find(|field| field.id == id));
        set(make(by, value_for(field.map(|field| &field.field_type), place.node, choices)))
    });
    let value = value_editor(value, wanted, place, choices, move |value| on(make(by, value)));
    vec![line(None, how, None), line(None, value, None)]
}

/// A value to begin with for a field.
fn first_value(field: &FieldRef, choices: &Choices) -> Value {
    match choices.variants(choices.type_of(field)) {
        Some(variants) => variants.first().map_or(Value::default(), |v| Value::Variant(v.value)),
        None => Value::default(),
    }
}

/// A way out with its name.
fn way<'a>(name: &'a str, pin: Pin) -> Element<'a, Message> {
    line(None, container(label(name)).width(Length::Fill).align_x(Alignment::End), Some(pin))
}

/// What sets a flow off.
pub fn trigger_body<'a>(flow: &'a AppFlow, choices: &'a Choices) -> Element<'a, Message> {
    let kinds: Vec<_> =
        Trigger::all().into_iter().map(|kind| choice(kind.label(), kind)).collect();
    let selected = kinds
        .iter()
        .find(|kind| kind.value.label() == flow.trigger.label())
        .map(|kind| choice(&kind.label, kind.value.clone()));
    let one = (flow.trigger.ways() == 1 && !matches!(flow.trigger, Trigger::Events(_)))
        .then_some(Pin::Way(0));
    let mut rows = vec![line(None, pick(selected, kinds, "Choose", Message::TriggerSet), one)];

    match &flow.trigger {
        Trigger::Events(events) => {
            for (at, event) in events.iter().enumerate() {
                let set = move |change: EventRow| {
                    Message::TriggerSet(Trigger::Events(with(events, at, |row| *row = change)))
                };
                let known = choices.widgets.iter().find(|w| Some(w.value.place) == event.widget);
                let widget = pick(
                    known.cloned().or_else(|| {
                        let place = event.widget?;
                        Some(choice("(gone)", WidgetChoice { place, events: Vec::new() }))
                    }),
                    choices.widgets.clone(),
                    "Choose a widget",
                    move |widget| {
                        // The same event if the widget has it.
                        let keeps = widget.events.iter().any(|name| *name == event.event);
                        let first = widget.events.first().copied().unwrap_or("on_press");
                        set(EventRow {
                            widget: Some(widget.place),
                            event: if keeps { event.event.clone() } else { first.to_string() },
                        })
                    },
                );
                let words = |name: &str| name.trim_start_matches("on_").replace('_', " ");
                let options: Vec<_> = known
                    .map_or(&[][..], |widget| &widget.value.events)
                    .iter()
                    .map(|name| choice(words(name), name.to_string()))
                    .collect();
                let what = pick(
                    Some(choice(words(&event.event), event.event.clone())),
                    options,
                    "Choose",
                    move |name| set(EventRow { widget: event.widget, event: name }),
                );
                let less = Trigger::Events(without(events, at));
                let gone = small_button("\u{2715}", Message::TriggerWayRemoved(at, less));
                let content =
                    row![widget, container(what).width(Length::Fixed(108.0)), gone]
                        .spacing(4)
                        .align_y(Alignment::Center);
                rows.push(line(None, content, Some(Pin::Way(at))));
            }
            let next = Trigger::Events(more(events));
            rows.push(line(None, small_button("+ Event", Message::TriggerSet(next)), None));
        }
        Trigger::Timer { interval_ms } => {
            let shown = match interval_ms {
                0 => String::new(),
                ms => ms.to_string(),
            };
            let every = typed("1000", shown, |text| {
                let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                Message::TriggerSet(Trigger::Timer {
                    interval_ms: digits.parse().unwrap_or_default(),
                })
            });
            let content = row![label("every"), every, label("milliseconds")]
                .spacing(4)
                .align_y(Alignment::Center);
            rows.push(line(None, content, None));
        }
        Trigger::Keys(keys) => {
            let held = |name: &'static str, on: bool, set: fn(&mut Keys, bool)| {
                checkbox(on).label(name).size(ui::BODY).text_size(SMALL).on_toggle(move |on| {
                    let mut keys = keys.clone();
                    set(&mut keys, on);
                    Message::TriggerSet(Trigger::Keys(keys))
                })
            };
            let content = row![
                held("Ctrl", keys.ctrl, |keys, on| keys.ctrl = on),
                held("Shift", keys.shift, |keys, on| keys.shift = on),
                held("Alt", keys.alt, |keys, on| keys.alt = on),
                typed("S, Enter, F5", &keys.key, move |key| {
                    Message::TriggerSet(Trigger::Keys(Keys { key, ..keys.clone() }))
                }),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            rows.push(line(None, content, None));
        }
        Trigger::Start | Trigger::Called => {}
    }
    column(rows).spacing(4).boxed()
}

/// How many ways out a node shows, the trigger's included.
pub fn ways(flow: &AppFlow, id: u64, choices: &Choices) -> usize {
    if id == TRIGGER {
        return flow.trigger.ways();
    }
    match flow.node(id).map(|node| &node.kind) {
        Some(
            NodeKind::If { .. }
            | NodeKind::ChangeItem { .. }
            | NodeKind::RemoveItem { .. }
            | NodeKind::ForEach { .. }
            | NodeKind::Read { .. },
        ) => 2,
        Some(NodeKind::Match { on, arms }) => {
            let all = covers_all(&choices.types, on, arms, |field| choices.find(field));
            arms.len() + usize::from(!all)
        }
        Some(_) => 1,
        None => 0,
    }
}
