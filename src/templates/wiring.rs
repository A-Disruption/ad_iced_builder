//! What makes the pages of a struct work together: ordinary flows, made along
//! with the pages, that open, add, change, save and remove what they show.

use std::collections::BTreeMap;

use uuid::Uuid;

use super::from_struct::{MadeFrom, Shape, in_words, is_id};
use crate::action_system::flow::{
    AppFlow, Change, Destination, EventRow, FieldRef, FieldSource, Is, ItemChange, NodeKind,
    TRIGGER, Test, Trigger, Value, Which, Wire,
};
use crate::data_structures::types::types::{AppView, WidgetId, WidgetType};
use crate::enum_builder::{FieldDef, FieldType, TypeSystem};
use crate::logic::project::Project;

/// Where a page's flows use the struct's fields: a flow, and the node in it
/// that sets them.
pub type Spot = (Uuid, u64);

/// One of the pages, with the state it was made with.
struct Page<'v> {
    view: &'v AppView,
    made: &'v MadeFrom,
}

impl<'v> Page<'v> {
    fn new(view: &'v AppView) -> Option<Self> {
        Some(Self { view, made: view.made_from.as_ref()? })
    }

    /// Some state it was made with, unless that is gone.
    fn state(&self, id: Option<Uuid>, path: Vec<Uuid>) -> Option<FieldRef> {
        let field = self.view.custom_state.iter().find(|field| Some(field.id) == id)?;
        Some(FieldRef { view: self.view.id, source: FieldSource::Own(field.id), path })
    }

    /// The struct, or the list of them.
    fn item(&self) -> Option<FieldRef> {
        self.state(self.made.item, Vec::new())
    }

    fn place(&self) -> Option<FieldRef> {
        self.state(self.made.place, Vec::new())
    }

    fn problem(&self) -> Option<FieldRef> {
        self.state(self.made.problem, Vec::new())
    }

    fn button(&self, name: &str) -> Option<EventRow> {
        let mut found = None;
        crate::schema::each_widget(self.view.hierarchy.root(), &mut |widget| {
            if widget.widget_type == WidgetType::Button && widget.properties.widget_name == name {
                found = Some(widget.id);
            }
        });
        Some(EventRow { widget: Some((self.view.id, found?)), event: "on_press".to_string() })
    }
}

fn change(field: FieldRef, value: Value) -> Change {
    Change { field: Some(field), value }
}

/// Shows a page: in the page switcher it is in, or in the whole window.
pub(super) fn go_to(views: &BTreeMap<Uuid, AppView>, page: Uuid) -> NodeKind {
    let mut shows = Destination::Page(page);
    for view in views.values() {
        crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
            let props = &widget.properties;
            let held = props.referenced_view_id.iter().chain(&props.extra_view_ids);
            if !props.extra_view_ids.is_empty() && held.into_iter().any(|held| *held == page) {
                shows = Destination::Switcher { view: view.id, widget: widget.id, page };
            }
        });
    }
    NodeKind::GoTo(Some(shows))
}

/// The state of the widget a form has for a field.
fn input(project: &Project<'_>, form: Uuid, widget: WidgetId) -> Option<(FieldRef, String)> {
    let state = project.state(form).iter().find(|state| {
        matches!(&state.source, FieldSource::Widget(id, suffix) if *id == widget && suffix != "_open")
    })?;
    let field = FieldRef { view: form, source: state.source.clone(), path: Vec::new() };
    Some((field, format!("self.{}", state.field.name)))
}

/// The widget a form has for a field, which goes by its name.
fn input_for(project: &Project<'_>, page: &Page<'_>, field: &FieldDef) -> Option<(FieldRef, String)> {
    let place = page.view.hierarchy.get_widget_by_id(page.made.fields)?;
    let mut found = None;
    crate::schema::each_widget(place, &mut |widget| {
        if widget.properties.widget_name == field.name {
            found = found.or(Some(widget.id));
        }
    });
    input(project, page.view.id, found?)
}

/// Has a flow put what the form is about into the widget for a field.
fn show_field(
    project: &Project<'_>,
    page: &Page<'_>,
    flow: &mut AppFlow,
    node: u64,
    field: &FieldDef,
) -> Option<()> {
    let (input, _) = input_for(project, page, field)?;
    let value = Value::Field(page.state(page.made.item, vec![field.id])?);
    let NodeKind::Set(changes) = &mut flow.node_mut(node)?.kind else {
        return None;
    };
    changes.push(change(input, value));
    Some(())
}

/// Has a flow take a field from its widget, after making sure that there is
/// something to take. The checks come before the node that sets the fields.
fn save_field(
    project: &Project<'_>,
    page: &Page<'_>,
    flow: &mut AppFlow,
    node: u64,
    field: &FieldDef,
) -> Option<()> {
    use FieldType as T;

    let (input, code) = input_for(project, page, field)?;
    let into = page.state(page.made.item, vec![field.id])?;
    let label = in_words(&field.name);
    let ty = &field.field_type;
    let formula = |code: String| Value::Formula(code);
    let wrong = |ty: &T| match ty {
        T::F32 | T::F64 | T::Decimal => format!("{label} is not a number"),
        T::DateTime => format!("{label} is not a time like 2026-01-31 09:30"),
        T::Uuid => format!("{label} is not an ID"),
        _ => format!("{label} is not a whole number"),
    };
    let is_read = |ty: &T| {
        !matches!(
            ty,
            T::String | T::Bool | T::Date | T::CustomEnum(_) | T::CustomStruct(_) | T::Link(_) | T::Vec(_)
                | T::Option(_) | T::Missing(_)
        )
    };

    // What to check first, the way on if all is well, and what to say if not.
    let mut check = None;
    let value = match ty {
        T::Option(inner) if **inner == T::String => {
            formula(format!("Some({code}.clone()).filter(|text| !text.is_empty())"))
        }
        T::Option(inner) if is_read(inner) => {
            let read = crate::logic::flows::reading(&code, inner, project.types);
            let test = |left, is| Test { left, is, right: Value::default() };
            let tests = vec![
                test(Value::Field(input), Is::Filled),
                test(formula(format!("{read}.is_err()")), Is::Yes),
            ];
            check = Some((NodeKind::If { tests, any: false }, 1, wrong(inner)));
            formula(format!("{read}.ok()"))
        }
        T::Date => {
            let left = formula(format!("{code}.date().is_none()"));
            let tests = vec![Test { left, is: Is::Yes, right: Value::default() }];
            let says = format!("Choose a date for {}", label.to_lowercase());
            check = Some((NodeKind::If { tests, any: false }, 1, says));
            Value::Field(input)
        }
        T::Link(_) => {
            let left = formula(format!("{code}.is_none()"));
            let tests = vec![Test { left, is: Is::Yes, right: Value::default() }];
            let says = format!("Choose a {}", label.to_lowercase());
            check = Some((NodeKind::If { tests, any: false }, 1, says));
            Value::Field(input)
        }
        T::CustomEnum(_) => {
            let draft = project.find(&into)?.name;
            formula(format!("{code}.clone().unwrap_or(self.{draft}.clone())"))
        }
        ty if is_read(ty) => {
            let name = format!("new_{}", field.name);
            let read = NodeKind::Read { from: Value::Field(input), to: ty.clone(), name };
            check = Some((read, 0, wrong(ty)));
            Value::Event(format!("new_{}", field.name))
        }
        _ => Value::Field(input),
    };

    if let Some((kind, on, says)) = check {
        // It takes the place of the node, which moves over.
        let at = flow.node(node)?.position;
        let checking = flow.add(kind, at);
        for wire in flow.wires.iter_mut().filter(|wire| wire.to == node) {
            wire.to = checking;
        }
        flow.connect(Wire { from: checking, way: on, to: node });
        let mut after = vec![node];
        while let Some(id) = after.pop() {
            flow.node_mut(id)?.position.x += 380.0;
            after.extend(flow.wires.iter().filter(|wire| wire.from == id).map(|wire| wire.to));
        }
        let stop = NodeKind::Set(vec![change(page.problem()?, Value::Typed(says))]);
        let stop = flow.then(checking, 1 - on, stop);
        flow.node_mut(stop)?.position.y = at.y + 420.0;
    }
    let NodeKind::Set(changes) = &mut flow.node_mut(node)?.kind else {
        return None;
    };
    changes.push(change(into, value));
    // What is under it makes room.
    let grown = flow.node(node)?;
    let (at, below) = (grown.position, grown.position.y + grown.kind.height() + 30.0);
    for other in flow.nodes.iter_mut().filter(|other| other.id != node) {
        if other.position.x == at.x && other.position.y > at.y {
            other.position.y = other.position.y.max(below);
        }
    }
    Some(())
}

/// The flows a new page needs, with the pages of its struct that are there.
/// A button that does something already is left alone.
pub fn connect(
    views: &mut BTreeMap<Uuid, AppView>,
    types: &TypeSystem,
    flows: &[AppFlow],
    new: Uuid,
) -> Vec<AppFlow> {
    let mut spots = Vec::new();
    let made = made_flows(views, types, flows, new, &mut spots).unwrap_or_default();
    for (view, save, spot) in spots {
        if let Some(made) = views.get_mut(&view).and_then(|view| view.made_from.as_mut()) {
            match save {
                true => made.save = Some(spot),
                false => made.load = Some(spot),
            }
        }
    }
    made
}

fn made_flows(
    views: &BTreeMap<Uuid, AppView>,
    types: &TypeSystem,
    flows: &[AppFlow],
    new: Uuid,
    spots: &mut Vec<(Uuid, bool, Spot)>,
) -> Option<Vec<AppFlow>> {
    let project = Project::new(views, types, flows, None);
    let struct_id = views.get(&new)?.made_from.as_ref()?.struct_id;
    let def = types.get_struct(struct_id)?;
    let one = in_words(&def.name).to_lowercase();
    let page = |shape: Shape| {
        let mut pages: Vec<_> = views
            .values()
            .filter_map(Page::new)
            .filter(|page| page.made.struct_id == struct_id && page.made.shape == shape)
            .collect();
        pages.sort_by_key(|page| (page.view.id != new, page.view.order));
        pages.into_iter().next()
    };
    let (list, detail, form) = (page(Shape::List), page(Shape::Detail), page(Shape::Form));

    let mut made: Vec<AppFlow> = Vec::new();
    let free = |row: &EventRow| {
        !flows.iter().any(|flow| match &flow.trigger {
            Trigger::Events(rows) => rows.contains(row),
            _ => false,
        })
    };
    let begin = |name: String, row: Option<EventRow>| {
        let row = row.filter(|row| free(row))?;
        Some(AppFlow::new(name, Trigger::Events(vec![row])))
    };
    let field = |field: Option<FieldRef>| field.map(Value::Field);

    // The form shows what it is about, for whoever opens it.
    let mut load = form.as_ref().and_then(|form| form.made.load).map(|(flow, _)| flow);
    if let Some(form) = &form
        && load.is_none()
    {
        let mut flow = AppFlow::new(format!("Fill in the {one} form"), Trigger::Called);
        let node = flow.then(TRIGGER, 0, NodeKind::Set(Vec::new()));
        for field in &def.fields {
            show_field(&project, form, &mut flow, node, field);
        }
        load = Some(flow.id);
        spots.push((form.view.id, false, (flow.id, node)));
        made.push(flow);
    }

    if let (Some(list), Some(detail)) = (&list, &detail) {
        let table = list.made.fields;
        let row = EventRow {
            widget: Some((list.view.id, table)),
            event: "on_rows_selected".to_string(),
        };
        if let (Some(item), Some(place), Some(mut flow)) =
            (detail.item(), detail.place(), begin(format!("Open {one}"), Some(row)))
        {
            let source = FieldSource::Widget(table, "_selected_rows".to_string());
            let selected = FieldRef { view: list.view.id, source, path: Vec::new() };
            let set = flow.then(TRIGGER, 0, NodeKind::Set(vec![
                change(item, Value::Event("row".to_string())),
                change(place, Value::Event("index".to_string())),
                // So that the same one can be chosen again.
                change(selected, Value::Formula("std::collections::BTreeSet::new()".to_string())),
            ]));
            flow.then(set, 0, go_to(views, detail.view.id));
            made.push(flow);
        }
        if let Some(mut flow) = begin(format!("Close {one}"), detail.button("back")) {
            flow.then(TRIGGER, 0, go_to(views, list.view.id));
            made.push(flow);
        }
        if let (Some(place), Some(mut flow)) =
            (field(detail.place()), begin(format!("Delete {one}"), detail.button("delete")))
        {
            let remove = NodeKind::RemoveItem { list: list.item(), which: Which::At(place) };
            let removed = flow.then(TRIGGER, 0, remove);
            let back = flow.then(removed, 0, go_to(views, list.view.id));
            flow.connect(Wire { from: removed, way: 1, to: back });
            made.push(flow);
        }
    }

    // Has the form be about something, and shows it.
    let open_form = |flow: &mut AppFlow, form: &Page<'_>, item: Vec<Change>, place: Value| {
        let mut changes = item;
        changes.push(change(form.place()?, place));
        changes.push(change(form.problem()?, Value::default()));
        let set = flow.then(TRIGGER, 0, NodeKind::Set(changes));
        let filled = flow.then(set, 0, NodeKind::Run(load));
        flow.then(filled, 0, go_to(views, form.view.id));
        Some(())
    };

    if let (Some(detail), Some(form)) = (&detail, &form)
        && let (Some(shown), Some(place), Some(draft)) =
            (field(detail.item()), field(detail.place()), form.item())
        && let Some(mut flow) = begin(format!("Edit {one}"), detail.button("edit"))
        && open_form(&mut flow, form, vec![change(draft, shown)], place).is_some()
    {
        made.push(flow);
    }

    if let (Some(list), Some(form)) = (&list, &form)
        && let Some(draft) = form.item()
    {
        if let Some(mut flow) = begin(format!("New {one}"), list.button("new item")) {
            let blank = Value::Formula(format!("{}::new()", def.name));
            let mut item = vec![change(draft.clone(), blank)];
            for id in def.fields.iter().filter(|field| is_id(def, field) && field.field_type == FieldType::Uuid) {
                let id = form.state(form.made.item, vec![id.id])?;
                item.push(change(id, Value::Formula("uuid::Uuid::new_v4()".to_string())));
            }
            if open_form(&mut flow, form, item, Value::default()).is_some() {
                made.push(flow);
            }
        }
        if let Some(mut flow) = begin(format!("Cancel {one}"), form.button("cancel")) {
            flow.then(TRIGGER, 0, go_to(views, list.view.id));
            made.push(flow);
        }
        if let (Some(place), Some(mut flow)) =
            (field(form.place()), begin(format!("Save {one}"), form.button("save")))
        {
            let node = flow.then(TRIGGER, 0, NodeKind::Set(Vec::new()));
            for field in &def.fields {
                save_field(&project, form, &mut flow, node, field);
            }
            let saved = NodeKind::ChangeItem {
                list: list.item(),
                which: Which::At(place),
                changes: vec![ItemChange { field: None, value: Value::Field(draft.clone()) }],
            };
            let saved = flow.then(node, 0, saved);
            let add = NodeKind::AddItem { list: list.item(), value: Value::Field(draft) };
            let added = flow.then(saved, 1, add);
            let back = flow.then(added, 0, go_to(views, list.view.id));
            flow.connect(Wire { from: saved, way: 0, to: back });
            spots.push((form.view.id, true, (flow.id, node)));
            made.push(flow);
        }
    }
    Some(made)
}

/// Has a form's flows show and save the fields it gained. Returns the flows
/// this changed, as they were.
pub fn extend(
    views: &BTreeMap<Uuid, AppView>,
    types: &TypeSystem,
    flows: &mut [AppFlow],
    view: Uuid,
    fields: &[FieldDef],
) -> Vec<AppFlow> {
    let mut before = Vec::new();
    let Some(page) = views.get(&view).and_then(Page::new) else {
        return before;
    };
    let project = Project::new(views, types, flows, None);
    for (spot, saves) in [(page.made.load, false), (page.made.save, true)] {
        let Some((id, node)) = spot else { continue };
        let Some(flow) = flows.iter_mut().find(|flow| flow.id == id) else { continue };
        if flow.node(node).is_none() {
            continue;
        }
        before.push(flow.clone());
        for field in fields {
            match saves {
                true => save_field(&project, &page, flow, node, field),
                false => show_field(&project, &page, flow, node, field),
            };
        }
    }
    before
}
