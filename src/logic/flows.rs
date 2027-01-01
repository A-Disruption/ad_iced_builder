//! The Rust a project's flows stand for.
//!
//! A flow becomes a method on the view whose state it works with, or on the
//! application if it reaches further than that. The exported project and the
//! preview both call these methods, so there is only one of everything a
//! project does.

use super::parts::{self, Carried, mentions};
use super::project::{Found, Project};
use super::script::Origin;
use crate::action_system::flow::{Which, 
    AppFlow, Destination, FieldRef, FieldSource, Is, Node, NodeKind, TRIGGER, Test, Trigger, Value,
};
use crate::code_gen_version_two::builder::{sanitize_name, to_pascal_case};
use crate::code_gen_version_two::types::enum_variant_constructor;
use crate::data_structures::types::types::WidgetId;
use crate::enum_builder::{FieldType, StructDef, TypeSystem};
use std::collections::{BTreeSet, HashMap, HashSet};
use uuid::Uuid;

/// A flow that has more lines than this has wires that meet again and again.
const MOST_LINES: usize = 3000;

/// What a flow does from one of its ways in.
#[derive(Debug, Clone, PartialEq)]
pub struct Method {
    pub flow: Uuid,
    /// The view it is a method of.
    pub owner: Uuid,
    pub name: String,
    /// What it is given, with its types.
    pub params: Vec<(String, String)>,
    pub lines: Vec<Line>,
    /// What the widgets report that sets it off.
    pub events: Vec<(Uuid, WidgetId, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub node: u64,
    /// Whether it is about something the preview takes care of itself.
    pub export_only: bool,
}

/// Something about a flow that is not finished or does not add up.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub flow: Uuid,
    pub node: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Logic {
    pub methods: Vec<Method>,
    pub notes: Vec<Note>,
}

impl Method {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The call, seen from its owner.
    pub fn call(&self) -> String {
        let params: Vec<_> = self
            .params
            .iter()
            .map(|(name, ty)| match is_copied(ty) {
                true => name.clone(),
                false => format!("{name}.clone()"),
            })
            .collect();
        format!("{}({});", self.name, params.join(", "))
    }

    /// Its first line.
    pub fn signature(&self) -> String {
        let params: Vec<_> =
            self.params.iter().map(|(name, ty)| format!(", {name}: {ty}")).collect();
        format!("pub fn {}(&mut self{}) {{", self.name, params.concat())
    }
}

/// Whether using a value of a type in Rust leaves it where it was.
fn is_copied(rust: &str) -> bool {
    [
        "bool",
        "f32",
        "f64",
        "i32",
        "i64",
        "u32",
        "u64",
        "usize",
        "chrono::NaiveDate",
        "chrono::NaiveDateTime",
        "rust_decimal::Decimal",
        "uuid::Uuid",
        "widgets::date_picker::TimeSelection",
    ]
    .contains(&rust)
}

/// Methods the generated project has already.
const TAKEN: [&str; 17] = [
    "handle",
    "refresh_snackbars",
    "page",
    "new",
    "update",
    "view",
    "title",
    "theme",
    "subscription",
    "window_settings",
    "frame_config",
    "date_picker_button_label",
    "read",
    "main",
    "start",
    "clone",
    "default",
];

impl Logic {
    /// Writes every flow, apart from those that turned out not to work.
    pub fn new(project: &Project<'_>, flows: &[AppFlow], without: &BTreeSet<Origin>) -> Self {
        let mut logic = Self::default();
        let mut taken: HashSet<String> = TAKEN.iter().map(|name| name.to_string()).collect();
        let flows: Vec<&AppFlow> = flows.iter().filter(|flow| flow.enabled).collect();

        // Flows that are run by others are known before any is written.
        let mut called = HashMap::new();
        let mut starts = Vec::new();
        for flow in &flows {
            let ways = ways_in(flow);
            let several = ways.len() > 1;
            for (at, (start, rows)) in ways.into_iter().enumerate() {
                let base = match flow.name.trim() {
                    "" => "flow".to_string(),
                    name => sanitize_name(name),
                };
                let base = match several {
                    true => format!("{base}_{}", at + 1),
                    false => base,
                };
                let name = std::iter::once(base.clone())
                    .chain(std::iter::once(format!("{base}_flow")))
                    .chain((2..).map(|number| format!("{base}_flow_{number}")))
                    .find(|name| {
                        let free = crate::enum_builder::validate_field_name(name).is_ok();
                        free && taken.insert(name.clone())
                    })
                    .expect("there is always another number");
                if flow.trigger == Trigger::Called {
                    called.insert(flow.id, name.clone());
                }
                starts.push((*flow, start, rows, name));
            }
        }

        for (flow, start, rows, name) in starts {
            let mut writer = Writer::new(project, flow, &called, &rows);
            let left_out = without
                .iter()
                .any(|origin| matches!(origin, Origin::Flow { flow: id, .. } if *id == flow.id));
            if !left_out {
                writer.follow(start, None, 0);
            }
            if writer.lines.len() > MOST_LINES {
                writer.lines.clear();
                writer.note(TRIGGER, "The wires meet too many times to follow");
            }
            let body: Vec<_> = writer.lines.iter().map(|line| line.text.as_str()).collect();
            let body = body.join("\n");
            let params = writer
                .carried
                .iter()
                .filter(|carried| mentions(&body, carried.name))
                .map(|carried| (carried.name.to_string(), carried.ty.replace("markdown::Uri", "String")))
                .collect();
            for note in writer.notes {
                if !logic.notes.contains(&note) {
                    logic.notes.push(note);
                }
            }
            logic.methods.push(Method {
                flow: flow.id,
                owner: writer.owner,
                name,
                params,
                lines: writer.lines,
                events: rows
                    .iter()
                    .filter_map(|row| {
                        let (view, widget) = row.widget?;
                        Some((view, widget, row.event.clone()))
                    })
                    .collect(),
            });
        }
        logic
    }

    /// What happens when a widget reports something, in the order of the
    /// flows.
    pub fn on_event<'l>(
        &'l self,
        view: Uuid,
        widget: WidgetId,
        event: &'l str,
    ) -> impl Iterator<Item = &'l Method> {
        self.methods.iter().filter(move |method| {
            method.events.iter().any(|(v, w, e)| (*v, *w, e.as_str()) == (view, widget, event))
                && !method.is_empty()
        })
    }

    pub fn of_flow(&self, flow: Uuid) -> Option<&Method> {
        self.methods.iter().find(|method| method.flow == flow)
    }

    /// The flows that run when the application starts.
    pub fn starts<'l>(&'l self, flows: &'l [AppFlow]) -> impl Iterator<Item = &'l Method> {
        flows
            .iter()
            .filter(|flow| flow.trigger == Trigger::Start)
            .filter_map(|flow| self.of_flow(flow.id))
            .filter(|method| !method.is_empty())
    }

    pub fn owned_by(&self, view: Uuid) -> impl Iterator<Item = &Method> {
        self.methods.iter().filter(move |method| method.owner == view)
    }

    /// The messages timers and shortcuts send. A widget's message may have
    /// the name already.
    pub fn messages(&self, flows: &[AppFlow], taken: &[String]) -> Vec<(Uuid, String)> {
        let mut messages: Vec<(Uuid, String)> = Vec::new();
        for flow in flows {
            let sends = matches!(flow.trigger, Trigger::Timer { .. } | Trigger::Keys(_));
            let Some(method) = self.of_flow(flow.id).filter(|_| sends) else {
                continue;
            };
            let name = to_pascal_case(&method.name);
            let is_free = |name: &String| {
                !taken.contains(name) && !messages.iter().any(|(_, other)| other == name)
            };
            let name = std::iter::once(name.clone())
                .chain((2..).map(|number| format!("{name}Flow{number}")))
                .find(is_free)
                .expect("there is always another number");
            messages.push((flow.id, name));
        }
        messages
    }
}

/// The nodes a flow starts at, with the events that lead there.
fn ways_in(flow: &AppFlow) -> Vec<(Option<u64>, Vec<crate::action_system::flow::EventRow>)> {
    let Trigger::Events(rows) = &flow.trigger else {
        return vec![(flow.next(TRIGGER, 0), Vec::new())];
    };
    let mut ways: Vec<(Option<u64>, Vec<_>)> = Vec::new();
    for (way, row) in rows.iter().enumerate() {
        let Some(start) = flow.next(TRIGGER, way) else {
            continue;
        };
        match ways.iter_mut().find(|(other, _)| *other == Some(start)) {
            Some((_, rows)) => rows.push(row.clone()),
            None => ways.push((Some(start), vec![row.clone()])),
        }
    }
    ways
}

/// Something a value can use by its name, with its type where that is known.
pub type Local = (String, Option<FieldType>);

const DATE_SELECTION: &str = "widgets::date_picker::DateSelection";

/// Names a flow's method uses for itself.
const KEPT: [&str; 7] = ["at", "old", "other", "number", "run", "key", "added"];

fn local(carried: &Carried, types: &TypeSystem) -> Local {
    let ty = FieldType::choices(types).into_iter().find(|ty| ty.rust_type(types) == carried.ty);
    (carried.name.to_string(), ty)
}

/// The fields inside the structs among some names, and the names.
fn with_fields(locals: Vec<Local>, types: &TypeSystem) -> Vec<Local> {
    let inside = |(name, ty): Local| {
        let fields = match &ty {
            Some(FieldType::CustomStruct(id)) => types.get_struct(*id).map(|def| &def.fields[..]),
            _ => None,
        };
        let fields = fields.unwrap_or_default().iter();
        let fields = fields
            .map(|field| (format!("{name}.{}", field.name), Some(field.field_type.clone())))
            .collect::<Vec<_>>();
        std::iter::once((name, ty)).chain(fields)
    };
    locals.into_iter().flat_map(inside).collect()
}

/// What a node has for those after one of its ways out.
fn leaves(project: &Project<'_>, node: &Node, way: usize) -> Vec<Local> {
    match (&node.kind, way) {
        (NodeKind::Make { of: Some(id), name, .. }, _) => {
            vec![(name.clone(), Some(FieldType::CustomStruct(*id)))]
        }
        (NodeKind::ForEach { list, name }, 0) => {
            let ty = list.as_ref().and_then(|list| project.find(list)?.ty);
            let item = match ty {
                Some(FieldType::Vec(item)) => Some(*item),
                _ => None,
            };
            vec![(name.clone(), item), (format!("{name}_index"), Some(FieldType::Usize))]
        }
        (NodeKind::Read { to, name, .. }, 0) => vec![(name.clone(), Some(to.clone()))],
        _ => Vec::new(),
    }
}

/// The names the values of a node can use, for the editor to offer: what the
/// event brings, and what the nodes before it leave.
pub fn at_hand(project: &Project<'_>, flow: &AppFlow, node: &Node) -> Vec<Local> {
    let mut all: Vec<Local> =
        brought(project, flow).iter().map(|carried| local(carried, project.types)).collect();
    let mut seen = BTreeSet::from([node.id]);
    let mut left = vec![node.id];
    while let Some(at) = left.pop() {
        for wire in flow.wires.iter().filter(|wire| wire.to == at) {
            let Some(before) = flow.node(wire.from) else { continue };
            for local in leaves(project, before, wire.way) {
                all.retain(|(name, _)| *name != local.0);
                all.push(local);
            }
            if seen.insert(before.id) {
                left.push(before.id);
            }
        }
    }
    if let NodeKind::ChangeItem { list: Some(list), .. } = &node.kind
        && let Some(FieldType::Vec(item)) = project.find(list).and_then(|found| found.ty)
    {
        all.push(("old".to_string(), Some(*item)));
    }
    with_fields(all, project.types)
}

/// Whether Rust the user wrote may change a list. It does not if all it does
/// with it is look.
fn changes(code: &str, list: &str) -> bool {
    const LOOKS: [&str; 9] = [
        ".iter()", ".len()", ".is_empty()", ".get(", ".first()", ".last()", ".contains(", ".clone()",
        ".to_vec()",
    ];
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(list).any(|(at, _)| {
        let (before, after) = (&code[..at], &code[at + list.len()..]);
        let whole = !before.ends_with(is_word) && !after.starts_with(is_word);
        whole && !LOOKS.iter().any(|look| after.trim_start().starts_with(look))
    })
}

struct Writer<'p> {
    project: &'p Project<'p>,
    flow: &'p AppFlow,
    called: &'p HashMap<Uuid, String>,
    /// The view the method belongs to.
    owner: Uuid,
    /// The view the flow is about, which is what `self` in a formula means.
    home: Uuid,
    carried: Vec<Carried>,
    /// What there is to use by name here.
    locals: Vec<Local>,
    /// The lines that make something, with its name.
    made: Vec<(usize, String)>,
    lines: Vec<Line>,
    notes: Vec<Note>,
    /// The nodes on the way here.
    trail: Vec<u64>,
    at: u64,
}

impl<'p> Writer<'p> {
    fn new(
        project: &'p Project<'p>,
        flow: &'p AppFlow,
        called: &'p HashMap<Uuid, String>,
        rows: &[crate::action_system::flow::EventRow],
    ) -> Self {
        let main = project.main.unwrap_or_default();
        let mut views = rows.iter().filter_map(|row| row.widget).map(|(view, _)| view);
        let home = match views.next() {
            Some(first) if views.all(|view| view == first) => Some(first),
            _ => None,
        };
        // What no widget sets off is called by the main view.
        let called_by_main = home.is_none();
        let home = home.or(flow.page).unwrap_or(main);

        // What every one of the events brings along.
        let mut carried: Option<Vec<Carried>> = None;
        for row in rows {
            let brings = carried_by(project, row);
            carried = Some(match carried {
                None => brings,
                Some(all) => all
                    .into_iter()
                    .filter(|one| brings.iter().any(|b| (b.name, &b.ty) == (one.name, &one.ty)))
                    .collect(),
            });
        }

        let carried = carried.unwrap_or_default();
        let locals = carried.iter().map(|carried| local(carried, project.types)).collect();
        let mut writer = Self {
            project,
            flow,
            called,
            owner: home,
            home,
            carried,
            locals,
            made: Vec::new(),
            lines: Vec::new(),
            notes: Vec::new(),
            trail: Vec::new(),
            at: TRIGGER,
        };
        if called_by_main || writer.reaches_further() && project.is_shown(home) {
            writer.owner = main;
        }
        writer
    }

    /// Whether the flow needs more than the view it is about.
    fn reaches_further(&self) -> bool {
        let outside = |view: Uuid| self.project.path(self.home, view).is_none();
        self.flow.nodes.iter().any(|node| {
            let goes = match &node.kind {
                NodeKind::GoTo(Some(Destination::Page(_))) | NodeKind::Run(_) => true,
                NodeKind::GoTo(Some(Destination::Switcher { view, .. })) => outside(*view),
                _ => false,
            };
            goes || fields_of(node).iter().any(|field| outside(field.view))
        })
    }

    fn note(&mut self, node: u64, text: impl Into<String>) {
        self.notes.push(Note { flow: self.flow.id, node, text: text.into() });
    }

    fn line(&mut self, depth: usize, text: impl Into<String>) {
        self.push(depth, text, false);
    }

    fn push(&mut self, depth: usize, text: impl Into<String>, export_only: bool) {
        self.lines.push(Line {
            text: format!("{}{}", "    ".repeat(depth), text.into()),
            node: self.at,
            export_only,
        });
    }

    /// Writes what happens from a node on, up to where ways meet again.
    fn follow(&mut self, mut next: Option<u64>, stop: Option<u64>, depth: usize) {
        let trail = self.trail.len();
        let (locals, made) = (self.locals.len(), self.made.len());
        while let Some(id) = next.filter(|id| Some(*id) != stop) {
            if self.lines.len() > MOST_LINES {
                break;
            }
            let flow = self.flow;
            let Some(node) = flow.node(id) else {
                break;
            };
            if self.trail.contains(&id) {
                self.note(id, "The wires go round in a circle");
                break;
            }
            self.trail.push(id);
            self.at = id;
            next = self.node(node, depth);
        }
        self.trail.truncate(trail);
        self.locals.truncate(locals);
        // Rust warns about what is made and not used.
        for (line, name) in self.made.split_off(made) {
            if !self.uses(line + 1, &name) {
                let text = &mut self.lines[line].text;
                *text = text.replacen("let ", "let _", 1);
            }
        }
    }

    /// Whether the lines from one on say a name.
    fn uses(&self, from: usize, name: &str) -> bool {
        self.lines[from..].iter().any(|line| mentions(&line.text, name))
    }

    /// Something there is to use, by its name.
    fn known(&self, name: &str) -> Option<Option<FieldType>> {
        let (base, inside) = name.split_once('.').map_or((name, None), |(a, b)| (a, Some(b)));
        let (_, ty) = self.locals.iter().rev().find(|(other, _)| other == base)?;
        let Some(inside) = inside else {
            return Some(ty.clone());
        };
        let Some(FieldType::CustomStruct(id)) = ty else {
            return None;
        };
        let fields = &self.project.types.get_struct(*id)?.fields;
        Some(Some(fields.iter().find(|field| field.name == inside)?.field_type.clone()))
    }

    /// Checks a name the user gives something.
    fn named<'n>(&self, name: &'n str) -> Result<&'n str, String> {
        crate::enum_builder::validate_field_name(name)?;
        match KEPT.contains(&name) {
            true => Err(format!("Flows use the name {name} themselves")),
            false => Ok(name),
        }
    }

    /// Rust for a list, and what is in it.
    fn list(&self, list: &Option<FieldRef>) -> Result<(String, FieldType), String> {
        let (found, place) = self.field(list.as_ref().ok_or("Choose a list")?)?;
        match found.ty {
            Some(FieldType::Vec(item)) => Ok((place, *item)),
            _ => Err(format!("{} is not a list", found.name)),
        }
    }

    /// The struct in a list that is kept in the database.
    fn kept(&self, list: &Option<FieldRef>) -> Option<&'p StructDef> {
        let list = list.as_ref().filter(|list| list.path.is_empty())?;
        let FieldSource::Own(id) = list.source else { return None };
        let kept = self.project.kept.iter().find(|kept| kept.field == id)?;
        self.project.types.get_struct(kept.of)
    }

    /// Saves all of a list that something else than an item changed in.
    fn keep_whole(&mut self, list: &Option<FieldRef>, depth: usize) {
        if let Some(def) = self.kept(list)
            && let Ok((_, place)) = self.field(list.as_ref().expect("it is kept"))
        {
            self.line(depth, format!("{}::replace_all(&{place});", def.name));
        }
    }

    /// Rust for the place of an item, if it is there.
    fn which(&self, which: &Which, list: &str, item: &FieldType) -> Result<String, String> {
        match which {
            Which::At(value) => {
                let optional = FieldType::Option(Box::new(FieldType::Usize));
                let ty = self.type_of(value);
                let place = match (value, &ty) {
                    (Value::Typed(text), _) if text.trim().is_empty() => {
                        return Err("Enter a place in the list, from 0".to_string());
                    }
                    (Value::Formula(_), _) => format!("Some({})", self.value(value, None)?),
                    (_, Some(ty)) if *ty == optional => self.place(value, None)?,
                    (_, Some(ty)) if !is_whole(ty) => {
                        return Err("A place in a list is a whole number".to_string());
                    }
                    _ => self.value(value, Some(&optional))?,
                };
                Ok(format!("{place}.filter(|at| *at < {list}.len())"))
            }
            Which::With(field, value) => {
                let (subject, ty) = match field {
                    None => ("*other".to_string(), item.clone()),
                    Some(id) => {
                        let field = self.inside(item, *id)?;
                        (format!("other.{}", field.0), field.1)
                    }
                };
                let test = match value {
                    Value::Variant(id) => {
                        let pattern = self.variant(*id).ok_or("The variant it uses is gone")?.1;
                        format!("matches!({subject}, {pattern})")
                    }
                    Value::Typed(text) if ty == FieldType::String => format!("{subject} == {text:?}"),
                    Value::Field(_) | Value::Event(_) if self.type_of(value) == Some(ty.clone()) => {
                        format!("{subject} == {}", self.place(value, None)?)
                    }
                    _ => format!("{subject} == {}", self.value(value, Some(&ty))?),
                };
                Ok(format!("{list}.iter().position(|other| {test})"))
            }
        }
    }

    /// A field of a struct, by its ID.
    fn inside(&self, ty: &FieldType, field: Uuid) -> Result<(String, FieldType), String> {
        let FieldType::CustomStruct(id) = ty else {
            return Err("A field it uses is gone".to_string());
        };
        let def = self.project.types.get_struct(*id).ok_or("The struct it uses is gone")?;
        let field = def.fields.iter().find(|other| other.id == field);
        let field = field.ok_or("A field it uses is gone")?;
        Ok((field.name.clone(), field.field_type.clone()))
    }

    /// Writes a node that goes on one way if there is something, and another
    /// if not. The opening is told what to call it.
    fn two_ways(
        &mut self,
        node: &Node,
        opening: impl Fn(&str) -> String,
        inside: Vec<String>,
        depth: usize,
    ) -> Option<u64> {
        let id = node.id;
        let join = self.join(id, 2);
        let empty = |way: Option<u64>| way.is_none() || way == join;
        let (yes, no) = (self.flow.next(id, 0), self.flow.next(id, 1));

        let first = self.lines.len();
        self.line(depth, "");
        for line in inside {
            self.line(depth + 1, line);
        }
        let before = self.locals.len();
        let brings = leaves(self.project, node, 0);
        let name = brings.first().map_or("at".to_string(), |(name, _)| name.clone());
        self.locals.extend(brings);
        if !empty(yes) {
            self.follow(yes, join, depth + 1);
            self.at = id;
        }
        self.locals.truncate(before);
        let name = if self.uses(first + 1, &name) { name.as_str() } else { "_" };
        self.lines[first].text.push_str(&opening(name));

        if !empty(no) {
            self.line(depth, "} else {");
            self.follow(no, join, depth + 1);
            self.at = id;
        }
        self.line(depth, "}");
        join
    }

    /// Writes one of the nodes that make things and work with lists.
    fn item_node(&mut self, node: &Node, depth: usize) -> Result<Option<u64>, String> {
        let flow = self.flow;
        let id = node.id;
        let types = self.project.types;
        match &node.kind {
            NodeKind::Make { of, name, fields } => {
                let of = of.ok_or("Choose what to make")?;
                let def = types.get_struct(of).ok_or("The struct it makes is gone")?;
                let name = self.named(name)?;
                let ty = FieldType::CustomStruct(of);
                let mut parts = Vec::new();
                for change in fields {
                    let field = change.field.ok_or("Choose a field to fill in")?;
                    let (field, wanted) = self.inside(&ty, field)?;
                    parts.push(format!("{field}: {}", self.value(&change.value, Some(&wanted))?));
                }
                let made = match (parts.is_empty(), parts.len() < def.fields.len()) {
                    (true, _) => format!("{}::new()", def.name),
                    (_, true) => format!("{0} {{ {1}, ..{0}::new() }}", def.name, parts.join(", ")),
                    (_, false) => format!("{} {{ {} }}", def.name, parts.join(", ")),
                };
                self.made.push((self.lines.len(), name.to_string()));
                self.line(depth, format!("let {name} = {made};"));
                self.locals.extend(leaves(self.project, node, 0));
                Ok(flow.next(id, 0))
            }
            NodeKind::AddItem { list, value } => {
                let kept = self.kept(list);
                let (list, item) = self.list(list)?;
                let value = self.value(value, Some(&item))?;
                let Some(key) = kept.and_then(crate::database::key) else {
                    self.line(depth, format!("{list}.push({value});"));
                    return Ok(flow.next(id, 0));
                };
                // One without a key gets one that is not taken.
                let name = &key.name;
                let (blank, new) = match key.field_type {
                    FieldType::String => ("", String::new()),
                    FieldType::Uuid => ("uuid::Uuid::nil()", "uuid::Uuid::new_v4()".to_string()),
                    _ => ("0", format!("{list}.iter().map(|other| other.{name}).max().unwrap_or(0) + 1")),
                };
                match blank {
                    "" => self.line(depth, format!("let added = {value};")),
                    blank => {
                        self.line(depth, format!("let mut added = {value};"));
                        self.line(depth, format!("if added.{name} == {blank} {{"));
                        self.line(depth + 1, format!("added.{name} = {new};"));
                        self.line(depth, "}");
                    }
                }
                self.line(depth, "added.insert();");
                self.line(depth, format!("{list}.push(added);"));
                Ok(flow.next(id, 0))
            }
            NodeKind::ChangeItem { list, which, changes } => {
                let kept = self.kept(list).is_some();
                let (list, item) = self.list(list)?;
                let which = self.which(which, &list, &item)?;
                if changes.is_empty() {
                    return Err("Choose what to change".to_string());
                }
                self.locals.push(("old".to_string(), Some(item.clone())));
                let written = changes.iter().map(|change| {
                    let (place, ty) = match change.field {
                        None => (format!("{list}[at]"), item.clone()),
                        Some(field) => {
                            let (field, ty) = self.inside(&item, field)?;
                            (format!("{list}[at].{field}"), ty)
                        }
                    };
                    Ok(format!("{place} = {};", self.new_value(&place, &change.value, Some(&ty))?))
                });
                let written: Result<Vec<_>, String> = written.collect();
                self.locals.pop();
                let mut written = written?;
                if written.iter().any(|line| mentions(line, "old")) {
                    written.insert(0, format!("let old = {list}[at].clone();"));
                }
                if kept {
                    written.insert(0, format!("let key = {list}[at].row_key();"));
                    written.push(format!("{list}[at].update(key);"));
                }
                let opening = |at: &str| format!("if let Some({at}) = {which} {{");
                Ok(self.two_ways(node, opening, written, depth))
            }
            NodeKind::RemoveItem { list, which } => {
                let delete = if self.kept(list).is_some() { ".delete()" } else { "" };
                let (list, item) = self.list(list)?;
                let which = self.which(which, &list, &item)?;
                let removed = vec![format!("{list}.remove(at){delete};")];
                let opening = |at: &str| format!("if let Some({at}) = {which} {{");
                Ok(self.two_ways(node, opening, removed, depth))
            }
            NodeKind::ForEach { list, name } => {
                let (list, _) = self.list(list)?;
                let name = self.named(name)?;
                let after = flow.next(id, 1);
                let start = flow.next(id, 0).filter(|start| Some(*start) != after);
                if start.is_none() {
                    return Ok(after);
                }
                let opening = self.lines.len();
                self.line(depth, "");
                let before = self.locals.len();
                self.locals.extend(leaves(self.project, node, 0));
                self.follow(start, after, depth + 1);
                self.locals.truncate(before);
                self.at = id;
                self.line(depth, "}");

                // The list may change on the way, so it is a copy that counts.
                let index = format!("{name}_index");
                let item = match self.uses(opening + 1, name) {
                    true => name.to_string(),
                    false => format!("_{name}"),
                };
                let text = match self.uses(opening + 1, &index) {
                    true => format!("for ({index}, {item}) in {list}.clone().into_iter().enumerate() {{"),
                    false => format!("for {item} in {list}.clone() {{"),
                };
                self.lines[opening].text.push_str(&text);
                Ok(after)
            }
            NodeKind::Clear(field) => {
                let field = field.as_ref().ok_or("Choose a field to clear")?;
                let (found, place) = self.field(field)?;
                let empty = match &found.ty {
                    Some(ty) => ty.default_value(types),
                    None if found.rust.contains("BTreeSet<") => "std::collections::BTreeSet::new()".to_string(),
                    None => return Err(format!("{} cannot be cleared", found.name)),
                };
                for (text, export_only) in assigned(field, &place, &empty) {
                    self.push(depth, text, export_only);
                }
                self.keep_whole(&Some(field.clone()), depth);
                Ok(flow.next(id, 0))
            }
            NodeKind::Read { from, to, name } => {
                self.named(name)?;
                let text = match (from, self.type_of(from)) {
                    (Value::Typed(text), _) => format!("{text:?}"),
                    (_, None | Some(FieldType::String)) => self.place(from, None)?,
                    (_, Some(FieldType::Option(inner))) if *inner == FieldType::String => {
                        format!("{}.as_deref().unwrap_or_default()", self.place(from, None)?)
                    }
                    _ => return Err("Only a text can be read".to_string()),
                };
                let read = reading(&text, to, types);
                let opening = |name: &str| format!("if let Ok({name}) = {read} {{");
                Ok(self.two_ways(node, opening, Vec::new(), depth))
            }
            NodeKind::Rust(code) => {
                let path = self
                    .project
                    .path(self.owner, self.home)
                    .ok_or("It uses a page that nothing shows yet")?;
                for line in in_view(&super::check::statements(code)?, &path).lines() {
                    self.line(depth, line);
                }
                let kept = self.project.kept.iter();
                for kept in kept.filter(|kept| changes(code, &kept.name)).collect::<Vec<_>>() {
                    let source = FieldSource::Own(kept.field);
                    let list = FieldRef { view: kept.view, source, path: Vec::new() };
                    self.keep_whole(&Some(list), depth);
                }
                Ok(flow.next(id, 0))
            }
            _ => unreachable!("node() writes the others"),
        }
    }

    /// Writes one node, and returns the one that follows.
    fn node(&mut self, node: &Node, depth: usize) -> Option<u64> {
        let flow = self.flow;
        let id = node.id;
        match &node.kind {
            NodeKind::Make { .. }
            | NodeKind::AddItem { .. }
            | NodeKind::ChangeItem { .. }
            | NodeKind::RemoveItem { .. }
            | NodeKind::ForEach { .. }
            | NodeKind::Clear(_)
            | NodeKind::Rust(_)
            | NodeKind::Read { .. } => match self.item_node(node, depth) {
                Ok(next) => next,
                Err(problem) => {
                    self.note(id, problem);
                    None
                }
            },
            NodeKind::Set(changes) => {
                for change in changes {
                    let Some(field) = &change.field else {
                        self.note(id, "Choose a field to set");
                        continue;
                    };
                    match self.set(field, &change.value) {
                        Ok(lines) => {
                            for (text, export_only) in lines {
                                self.push(depth, text, export_only);
                            }
                            self.keep_whole(&change.field, depth);
                        }
                        Err(problem) => self.note(id, problem),
                    }
                }
                flow.next(id, 0)
            }
            NodeKind::If { tests, any } => {
                let written: Result<Vec<_>, _> =
                    tests.iter().map(|test| self.test(test)).collect();
                let written = match written {
                    Ok(written) if !written.is_empty() => written,
                    Ok(_) => {
                        self.note(id, "Add something to check");
                        return None;
                    }
                    Err(problem) => {
                        self.note(id, problem);
                        return None;
                    }
                };
                let condition = written.join(if *any { " || " } else { " && " });
                let join = self.join(id, 2);
                let (yes, no) = (flow.next(id, 0), flow.next(id, 1));
                let empty = |way: Option<u64>| way.is_none() || way == join;
                match (empty(yes), empty(no)) {
                    (true, true) => {}
                    (true, false) => {
                        self.line(depth, format!("if !({condition}) {{"));
                        self.follow(no, join, depth + 1);
                        self.at = id;
                        self.line(depth, "}");
                    }
                    (false, no_else) => {
                        // A formula by itself needs no brackets, except
                        // around a struct that is written out.
                        let alone = match &tests[..] {
                            [Test { left: Value::Formula(code), is: Is::Yes, .. }]
                                if !code.contains('{') =>
                            {
                                self.formula(code).ok()
                            }
                            _ => None,
                        };
                        let condition = alone.unwrap_or(condition);
                        self.line(depth, format!("if {condition} {{"));
                        self.follow(yes, join, depth + 1);
                        self.at = id;
                        if !no_else {
                            self.line(depth, "} else {");
                            self.follow(no, join, depth + 1);
                            self.at = id;
                        }
                        self.line(depth, "}");
                    }
                }
                join
            }
            NodeKind::Match { on, arms } => {
                let (subject, patterns) = match self.patterns(on, arms) {
                    Ok(written) => written,
                    Err(problem) => {
                        self.note(id, problem);
                        return None;
                    }
                };
                let join = self.join(id, arms.len() + usize::from(!patterns.1));
                self.line(depth, format!("match {subject} {{"));
                for (way, pattern) in patterns.0.iter().enumerate() {
                    self.arm(id, way, pattern, join, depth + 1);
                }
                if !patterns.1 {
                    self.arm(id, arms.len(), "_", join, depth + 1);
                }
                self.line(depth, "}");
                join
            }
            NodeKind::GoTo(destination) => {
                match destination {
                    None => self.note(id, "Choose where to go"),
                    Some(destination) => match self.go_to(destination) {
                        Ok(text) => self.line(depth, text),
                        Err(problem) => self.note(id, problem),
                    },
                }
                flow.next(id, 0)
            }
            NodeKind::Run(called) => {
                match called.map(|flow| self.called.get(&flow)) {
                    None => self.note(id, "Choose a flow to run"),
                    Some(None) => self.note(id, "That flow is gone, or does not wait to be run"),
                    Some(Some(_)) if Some(self.owner) != self.project.main => {
                        self.note(id, "It is on a page that nothing shows yet");
                    }
                    Some(Some(name)) => self.line(depth, format!("self.{name}();")),
                }
                flow.next(id, 0)
            }
        }
    }

    fn arm(&mut self, id: u64, way: usize, pattern: &str, join: Option<u64>, depth: usize) {
        let next = self.flow.next(id, way);
        self.at = id;
        if next.is_none() || next == join {
            self.line(depth, format!("{pattern} => {{}}"));
            return;
        }
        self.line(depth, format!("{pattern} => {{"));
        self.follow(next, join, depth + 1);
        self.at = id;
        self.line(depth, "}");
    }

    /// Where all the ways out of a node come together again: the first node
    /// that none of them can end without passing.
    fn join(&self, id: u64, ways: usize) -> Option<u64> {
        let starts: Option<Vec<u64>> = (0..ways).map(|way| self.flow.next(id, way)).collect();
        let starts = starts?;
        let passes = |through: u64| {
            let mut seen = BTreeSet::new();
            let mut left = starts.clone();
            while let Some(at) = left.pop() {
                if at == through || !seen.insert(at) {
                    continue;
                }
                let Some(node) = self.flow.node(at) else { return false };
                // What is done with each item always comes back.
                let first = usize::from(matches!(node.kind, NodeKind::ForEach { .. }));
                for way in first..self.ways(node) {
                    match self.flow.next(at, way) {
                        Some(next) => left.push(next),
                        None => return false,
                    }
                }
            }
            true
        };
        // Breadth first, so that the nearest comes first.
        let mut order = std::collections::VecDeque::from(starts.clone());
        let mut seen = BTreeSet::from([id]);
        while let Some(at) = order.pop_front() {
            if !seen.insert(at) {
                continue;
            }
            if passes(at) {
                return Some(at);
            }
            let ways = self.flow.node(at).map_or(0, |node| self.ways(node));
            order.extend((0..ways).filter_map(|way| self.flow.next(at, way)));
        }
        None
    }

    fn ways(&self, node: &Node) -> usize {
        ways_out(self.project, node)
    }

    /// A field with how to get there, as in `self.side.count`.
    fn field(&self, field: &FieldRef) -> Result<(Found, String), String> {
        let found = self.project.find(field).ok_or("A field it uses is gone")?;
        let path = self
            .project
            .path(self.owner, found.view)
            .ok_or("It uses a page that nothing shows yet")?;
        let place = format!("self{path}.{}", found.name);
        Ok((found, place))
    }

    /// The statements that give a field a value, and whether the preview has
    /// no use for them.
    fn set(&self, field: &FieldRef, value: &Value) -> Result<Vec<(String, bool)>, String> {
        let (found, place) = self.field(field)?;
        if *value == Value::Opposite {
            let value = self.new_value(&place, value, found.ty.as_ref())?;
            return Ok(assigned(field, &place, &value));
        }
        if found.ty.is_none() && !matches!(value, Value::Formula(_) | Value::Field(_) | Value::Event(_))
        {
            return Err(format!("{} takes a formula", found.name));
        }
        let picked = self.type_of(value).filter(|_| found.rust == DATE_SELECTION);
        let value = match picked {
            Some(FieldType::Date) => {
                format!("{DATE_SELECTION}::Single(Some({}))", self.place(value, None)?)
            }
            Some(FieldType::Option(inner)) if *inner == FieldType::Date => {
                format!("{DATE_SELECTION}::Single({})", self.place(value, None)?)
            }
            _ => self.value(value, found.ty.as_ref())?,
        };
        Ok(assigned(field, &place, &value))
    }

    /// The type of a value, where it has one of its own.
    fn type_of(&self, value: &Value) -> Option<FieldType> {
        match value {
            Value::Typed(_) | Value::Formula(_) => None,
            Value::Opposite => Some(FieldType::Bool),
            Value::Variant(id) => self
                .project
                .types
                .all_enums()
                .into_iter()
                .find(|def| def.variants.iter().any(|variant| variant.id == *id))
                .map(|def| FieldType::CustomEnum(def.id)),
            Value::Field(field) => self.project.find(field)?.ty,
            Value::Event(name) => self.known(name)?,
        }
    }

    /// How a variant is made, and the pattern for it.
    fn variant(&self, id: Uuid) -> Option<(String, String)> {
        let types = self.project.types;
        types.all_enums().into_iter().find_map(|def| {
            let variant = def.variants.iter().find(|variant| variant.id == id)?;
            let made = enum_variant_constructor(variant, &def.name, types);
            let pattern = match variant.fields.is_empty() {
                true => format!("{}::{}", def.name, variant.name),
                false => format!("{}::{} {{ .. }}", def.name, variant.name),
            };
            Some((made, pattern))
        })
    }

    /// Rust for a place a value is in, to look at and not to take.
    fn place(&self, value: &Value, like: Option<&FieldType>) -> Result<String, String> {
        match value {
            Value::Typed(text) => literal(text, like, self.project),
            Value::Variant(_) | Value::Opposite => self.value(value, like),
            Value::Field(field) => Ok(self.field(field)?.1),
            Value::Event(name) => match self.known(name).is_some() {
                true => Ok(name.clone()),
                false => Err(format!("There is no \"{name}\" here")),
            },
            Value::Formula(code) => match code.trim() {
                "" => Err("The formula is empty".to_string()),
                code => Ok(format!("({})", self.formula(code)?)),
            },
        }
    }

    /// Rust for what a place is given, which can depend on what it has now.
    fn new_value(&self, place: &str, value: &Value, wanted: Option<&FieldType>) -> Result<String, String> {
        match (value, wanted) {
            (Value::Opposite, Some(FieldType::Bool)) => Ok(format!("!{place}")),
            (Value::Opposite, _) => Err("Only a bool can be toggled".to_string()),
            _ => self.value(value, wanted),
        }
    }

    /// Rust for a value, as the type that is called for.
    fn value(&self, value: &Value, wanted: Option<&FieldType>) -> Result<String, String> {
        match value {
            Value::Typed(text) => literal(text, wanted, self.project),
            Value::Formula(code) if !code.trim().is_empty() => self.formula(code.trim()),
            Value::Formula(_) => Err("The formula is empty".to_string()),
            Value::Opposite => Err("Only a field that is set can be toggled".to_string()),
            Value::Variant(id) => {
                let made = self.variant(*id).ok_or("The variant it uses is gone")?.0;
                Ok(match wanted {
                    Some(FieldType::Option(_)) => format!("Some({made})"),
                    _ => made,
                })
            }
            Value::Field(_) | Value::Event(_) => {
                let place = self.place(value, wanted)?;
                // A date picker keeps more than a date.
                let rust = match value {
                    Value::Field(field) => self.project.find(field).map(|found| found.rust),
                    Value::Event(name) => {
                        self.carried.iter().find(|c| c.name == name).map(|c| c.ty.clone())
                    }
                    _ => None,
                };
                if rust.is_some_and(|rust| rust == DATE_SELECTION) {
                    match wanted {
                        Some(FieldType::Date) => {
                            return Ok(format!("{place}.date().unwrap_or_default()"));
                        }
                        Some(FieldType::Option(inner)) if **inner == FieldType::Date => {
                            return Ok(format!("{place}.date()"));
                        }
                        _ => {}
                    }
                }
                Ok(converted(&place, self.type_of(value).as_ref(), wanted, self.project))
            }
        }
    }

    /// A formula, which says `self` and means the view the flow is about.
    fn formula(&self, code: &str) -> Result<String, String> {
        super::check::formula(code)?;
        let path = self
            .project
            .path(self.owner, self.home)
            .ok_or("It uses a page that nothing shows yet")?;
        Ok(in_view(code, &path))
    }

    fn test(&self, test: &Test) -> Result<String, String> {
        let kind = self.type_of(&test.left).or_else(|| self.type_of(&test.right));
        let left = self.place(&test.left, kind.as_ref())?;
        let base = match &kind {
            Some(FieldType::Option(_)) => "option",
            Some(FieldType::Vec(_)) => "list",
            Some(FieldType::String) => "text",
            Some(FieldType::Bool) => "bool",
            Some(_) => "other",
            None => "",
        };

        // Text is compared with text as it is written.
        let as_str = |value: &Value| -> Result<String, String> {
            Ok(match value {
                Value::Typed(text) => format!("{text:?}"),
                _ => format!("{}.as_str()", self.place(value, kind.as_ref())?),
            })
        };
        let compared = |sign: &str| -> Result<String, String> {
            let right = match (&test.right, &kind) {
                (Value::Typed(text), Some(FieldType::String)) if sign == "==" || sign == "!=" => {
                    format!("{text:?}")
                }
                (Value::Typed(_) | Value::Variant(_), _) => {
                    self.value(&test.right, kind.as_ref())?
                }
                _ => self.place(&test.right, kind.as_ref())?,
            };
            Ok(format!("{left} {sign} {right}"))
        };

        // Which variant it is, whatever that carries.
        if let (Value::Variant(id), Is::Equal | Is::Different) = (&test.right, test.is) {
            let pattern = self.variant(*id).ok_or("The variant it uses is gone")?.1;
            let pattern = match base {
                "option" => format!("Some({pattern})"),
                _ => pattern,
            };
            let not = if test.is == Is::Different { "!" } else { "" };
            return Ok(format!("{not}matches!({left}, {pattern})"));
        }

        match test.is {
            Is::Equal => compared("=="),
            Is::Different => compared("!="),
            Is::Less => compared("<"),
            Is::More => compared(">"),
            Is::AtMost => compared("<="),
            Is::AtLeast => compared(">="),
            Is::Containing if base == "list" => {
                let Some(FieldType::Vec(item)) = &kind else { unreachable!() };
                Ok(format!("{left}.contains(&{})", self.value(&test.right, Some(item))?))
            }
            Is::Containing => Ok(format!("{left}.contains({})", as_str(&test.right)?)),
            Is::StartingWith => Ok(format!("{left}.starts_with({})", as_str(&test.right)?)),
            Is::EndingWith => Ok(format!("{left}.ends_with({})", as_str(&test.right)?)),
            Is::Empty if base == "option" => Ok(format!("{left}.is_none()")),
            Is::Filled if base == "option" => Ok(format!("{left}.is_some()")),
            Is::Empty | Is::Filled if ["bool", "other"].contains(&base) => {
                Err("Only text, lists and optional values can be empty".to_string())
            }
            Is::Empty => Ok(format!("{left}.is_empty()")),
            Is::Filled => Ok(format!("!{left}.is_empty()")),
            Is::Yes => Ok(left),
            Is::No => Ok(format!("!{left}")),
            Is::Email => Ok(format!(
                "{left}.split_once('@').is_some_and(|(name, host)| !name.is_empty() \
                 && host.contains('.') && !host.starts_with('.') && !host.ends_with('.'))"
            )),
        }
    }

    /// What a match looks at, the pattern of each arm, and whether they cover
    /// everything there is.
    fn patterns(
        &self,
        on: &Value,
        arms: &[String],
    ) -> Result<(String, (Vec<String>, bool)), String> {
        let types = self.project.types;
        let kind = self.type_of(on);
        let place = self.place(on, kind.as_ref())?;
        let whole = |arms: &[String]| -> Result<Vec<String>, String> {
            arms.iter()
                .map(|arm| match arm.trim().parse::<i128>() {
                    Ok(number) => Ok(number.to_string()),
                    Err(_) => Err(format!("\"{arm}\" is not a whole number")),
                })
                .collect()
        };
        let quoted = |arms: &[String]| arms.iter().map(|arm| format!("{arm:?}")).collect();

        Ok(match &kind {
            Some(FieldType::CustomEnum(id)) => {
                let def = types.get_enum(*id).ok_or("The enum it uses is gone")?;
                let patterns = arms
                    .iter()
                    .map(|arm| {
                        let variant =
                            def.variants.iter().find(|variant| variant.id.to_string() == *arm)?;
                        Some(match variant.fields.is_empty() {
                            true => format!("{}::{}", def.name, variant.name),
                            false => format!("{}::{} {{ .. }}", def.name, variant.name),
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or("A variant it has a way for is gone")?;
                let all = patterns.len() == def.variants.len();
                (format!("&{place}"), (patterns, all))
            }
            Some(FieldType::String) => (format!("{place}.as_str()"), (quoted(arms), false)),
            Some(FieldType::Option(inner)) if **inner == FieldType::String => {
                let patterns = arms
                    .iter()
                    .map(|arm| match arm.is_empty() {
                        true => "None".to_string(),
                        false => format!("Some({arm:?})"),
                    })
                    .collect();
                (format!("{place}.as_deref()"), (patterns, false))
            }
            Some(
                FieldType::I32
                | FieldType::I64
                | FieldType::U32
                | FieldType::U64
                | FieldType::Usize,
            ) => (place, (whole(arms)?, false)),
            None if matches!(on, Value::Formula(_)) => match whole(arms) {
                Ok(patterns) if !arms.is_empty() => (place, (patterns, false)),
                _ => (format!("{place}.to_string().as_str()"), (quoted(arms), false)),
            },
            _ => return Err("Match works with enums, text and whole numbers".to_string()),
        })
    }

    fn go_to(&self, destination: &Destination) -> Result<String, String> {
        match destination {
            Destination::Page(page) => {
                if Some(self.owner) != self.project.main {
                    return Err("It is on a page that nothing shows yet".to_string());
                }
                let route = self.project.route(*page).ok_or("The page is gone")?;
                Ok(format!("self.current_view = View::{route};"))
            }
            Destination::Switcher { view, widget, page } => {
                let refs = self
                    .project
                    .refs
                    .get(view)
                    .into_iter()
                    .flatten()
                    .find(|refs| refs.widget_id == *widget)
                    .ok_or("The page switcher is gone")?;
                let variant = refs.selection(*page).ok_or("The switcher lost that page")?;
                if !refs.is_multi() {
                    return Err("The switcher has only one page".to_string());
                }
                let path = self
                    .project
                    .path(self.owner, *view)
                    .ok_or("It uses a page that nothing shows yet")?;
                let module = match *view == self.owner {
                    true => String::new(),
                    false => {
                        let name = &self.project.views[view].name;
                        format!(
                            "crate::{}::",
                            crate::code_gen_version_two::builder::to_snake_case(name)
                        )
                    }
                };
                Ok(format!(
                    "self{path}.{}_selection = {module}{}::{variant};",
                    refs.field_name,
                    refs.selection_type()
                ))
            }
        }
    }
}

/// How many ways out a node has.
pub fn ways_out(project: &Project<'_>, node: &Node) -> usize {
    match &node.kind {
        NodeKind::If { .. } => 2,
        NodeKind::Match { on, arms } => {
            arms.len() + usize::from(!covers_all(project.types, on, arms, |field| project.find(field)))
        }
        NodeKind::ChangeItem { .. }
        | NodeKind::RemoveItem { .. }
        | NodeKind::ForEach { .. }
        | NodeKind::Read { .. } => 2,
        _ => 1,
    }
}

/// Whether a match has a way for every variant there is.
pub fn covers_all(
    types: &crate::enum_builder::TypeSystem,
    on: &Value,
    arms: &[String],
    find: impl Fn(&FieldRef) -> Option<Found>,
) -> bool {
    let Value::Field(field) = on else { return false };
    let Some(FieldType::CustomEnum(id)) = find(field).and_then(|found| found.ty) else {
        return false;
    };
    types.get_enum(id).is_some_and(|def| {
        def.variants.iter().all(|variant| arms.contains(&variant.id.to_string()))
    })
}

fn carried_by(project: &Project<'_>, row: &crate::action_system::flow::EventRow) -> Vec<Carried> {
    let Some((view, widget)) = row.widget else {
        return Vec::new();
    };
    project
        .views
        .get(&view)
        .and_then(|view| view.hierarchy.get_widget_by_id(widget))
        .and_then(|widget| {
            parts::events(widget, &project.names[&view], project.types)
                .into_iter()
                .find(|event| event.name == row.event)
        })
        .map(|event| event.carries)
        .unwrap_or_default()
}

/// The values a flow's events bring along, for the editor to offer.
pub fn brought(project: &Project<'_>, flow: &AppFlow) -> Vec<Carried> {
    let Trigger::Events(rows) = &flow.trigger else {
        return Vec::new();
    };
    let mut all: Vec<Carried> = Vec::new();
    for carried in rows.iter().flat_map(|row| carried_by(project, row)) {
        if !all.iter().any(|other| other.name == carried.name) {
            all.push(carried);
        }
    }
    all
}

/// Every value on a node, to look at or to change.
macro_rules! values {
    ($kind:expr, $iter:ident $(, $mut:tt)?) => {
        match $kind {
            NodeKind::Set(changes) => {
                changes.$iter().map(|change| & $($mut)? change.value).collect()
            }
            NodeKind::If { tests, .. } => tests
                .$iter()
                .flat_map(|test| [& $($mut)? test.left, & $($mut)? test.right])
                .collect(),
            NodeKind::Match { on, .. } => vec![on],
            NodeKind::Make { fields, .. } => {
                fields.$iter().map(|change| & $($mut)? change.value).collect()
            }
            NodeKind::AddItem { value, .. } => vec![value],
            NodeKind::ChangeItem { which: Which::At(value) | Which::With(_, value), changes, .. } => {
                let changes = changes.$iter().map(|change| & $($mut)? change.value);
                std::iter::once(value).chain(changes).collect()
            }
            NodeKind::RemoveItem { which: Which::At(value) | Which::With(_, value), .. } => {
                vec![value]
            }
            NodeKind::Read { from, .. } => vec![from],
            NodeKind::GoTo(_)
            | NodeKind::Run(_)
            | NodeKind::Rust(_)
            | NodeKind::ForEach { .. }
            | NodeKind::Clear(_) => Vec::new(),
        }
    };
}

pub fn values_of(kind: &NodeKind) -> Vec<&Value> {
    values!(kind, iter)
}

/// The same ones in the same order, to change.
pub fn values_mut(kind: &mut NodeKind) -> Vec<&mut Value> {
    values!(kind, iter_mut, mut)
}

/// Every field a node uses.
pub fn fields_of(node: &Node) -> Vec<&FieldRef> {
    let mut fields: Vec<&FieldRef> = values_of(&node.kind)
        .into_iter()
        .filter_map(|value| match value {
            Value::Field(field) => Some(field),
            _ => None,
        })
        .collect();
    match &node.kind {
        NodeKind::Set(changes) => {
            fields.extend(changes.iter().filter_map(|change| change.field.as_ref()));
        }
        NodeKind::AddItem { list, .. }
        | NodeKind::ChangeItem { list, .. }
        | NodeKind::RemoveItem { list, .. }
        | NodeKind::ForEach { list, .. }
        | NodeKind::Clear(list) => fields.extend(list),
        _ => {}
    }
    fields
}

/// Every formula in a flow, to change what it says.
pub fn formulas_mut(node: &mut Node) -> Vec<&mut String> {
    let kind = &mut node.kind;
    if matches!(kind, NodeKind::Rust(_)) {
        let NodeKind::Rust(code) = kind else { unreachable!() };
        return vec![code];
    }
    values_mut(kind)
        .into_iter()
        .filter_map(|value| match value {
            Value::Formula(code) => Some(code),
            _ => None,
        })
        .collect()
}

/// Rust that reads a value in a text, as a `Result`.
pub fn reading(text: &str, to: &FieldType, types: &TypeSystem) -> String {
    let ty = to.rust_type(types);
    match to {
        // With seconds is how it is written out.
        FieldType::DateTime => format!(
            "{ty}::parse_from_str({text}.trim(), \"%Y-%m-%d %H:%M:%S\")\
             .or_else(|_| {ty}::parse_from_str({text}.trim(), \"%Y-%m-%d %H:%M\"))"
        ),
        // "nan" is a number to Rust.
        FieldType::F32 | FieldType::F64 => format!(
            "{text}.trim().parse::<{ty}>().ok().filter(|number| number.is_finite()).ok_or(())"
        ),
        _ => format!("{text}.trim().parse::<{ty}>()"),
    }
}

/// The statements that give a field a value, with whether the preview has no
/// use for them.
fn assigned(field: &FieldRef, place: &str, value: &str) -> Vec<(String, bool)> {
    let mut lines = vec![(format!("{place} = {value};"), false)];
    // The editor keeps its text with its cursor.
    if let FieldSource::Widget(_, suffix) = &field.source
        && suffix == "_text"
        && let Some(name) = place.strip_suffix("_text")
    {
        lines.push((
            format!("{name}_content = iced::widget::text_editor::Content::with_text(&{place});"),
            true,
        ));
    }
    lines
}

fn is_whole(ty: &FieldType) -> bool {
    use FieldType as T;
    matches!(ty, T::I32 | T::I64 | T::U32 | T::U64 | T::Usize)
}

/// Turns a value of one type into another, where there is no doubt how.
fn converted(
    place: &str,
    have: Option<&FieldType>,
    wanted: Option<&FieldType>,
    project: &Project<'_>,
) -> String {
    use FieldType as T;
    let whole = is_whole;
    let number = |ty: &T| is_whole(ty) || matches!(ty, T::F32 | T::F64);
    let taken = match have.is_some_and(|ty| is_copied(&ty.rust_type(project.types))) {
        true => place.to_string(),
        false => format!("{place}.clone()"),
    };
    match (have, wanted) {
        (Some(have), Some(wanted)) if have == wanted => taken,
        // A pick list has the key of the row that is chosen.
        (Some(T::Link(id)), Some(T::Option(inner))) if **inner == T::String => format!(
            "Some({place}.to_string()).filter(|key| crate::store::has_name({:?}, key))",
            crate::database::name_of_table(*id, project.types)
        ),
        (Some(T::Option(have)), Some(T::Option(inner)))
            if matches!(**have, T::Link(_)) && **inner == T::String =>
        {
            format!("{place}.as_ref().map(|key| key.to_string())")
        }
        (Some(T::Option(have)), Some(wanted))
            if **have == T::String && matches!(wanted.base(), T::Link(_)) =>
        {
            let T::Link(id) = wanted.base() else { unreachable!() };
            let key = project.types.key_type(*id);
            let read = match key {
                T::String => format!("{place}.clone()"),
                key => format!(
                    "{place}.clone().and_then(|key| key.parse::<{}>().ok())",
                    key.rust_type(project.types)
                ),
            };
            match wanted {
                T::Option(_) => read,
                _ => format!("{read}.unwrap_or({})", key.default_value(project.types)),
            }
        }
        (Some(have), Some(T::Option(inner))) if !matches!(have, T::Option(_)) => {
            format!("Some({})", converted(place, Some(have), Some(inner), project))
        }
        (Some(T::Option(inner)), Some(T::Bool)) if **inner == T::Bool => {
            format!("{place}.unwrap_or_default()")
        }
        (Some(have), Some(T::String)) => have.text_expr(place, project.types),
        (Some(have), Some(T::Decimal)) if whole(have) => {
            format!("rust_decimal::Decimal::from({place})")
        }
        (Some(have), Some(wanted)) if number(have) && number(wanted) => {
            format!("{place} as {}", wanted.rust_type(project.types))
        }
        _ => taken,
    }
}

/// Rust for a value as it was typed in.
fn literal(
    text: &str,
    wanted: Option<&FieldType>,
    project: &Project<'_>,
) -> Result<String, String> {
    use FieldType as T;
    let trimmed = text.trim();
    let string = || match text {
        "" => "String::new()".to_string(),
        text => format!("String::from({text:?})"),
    };
    let Some(wanted) = wanted else {
        return Ok(string());
    };
    if trimmed.is_empty() && *wanted != T::String {
        return match wanted {
            T::Option(_) | T::Vec(_) | T::CustomStruct(_) => {
                Ok(wanted.default_value(project.types))
            }
            _ => Err("Enter a value".to_string()),
        };
    }
    let whole = |least: i128, most: u128, name: &str| match trimmed.parse::<i128>() {
        Ok(number) if number >= least && (number < 0 || number as u128 <= most) => {
            Ok(number.to_string())
        }
        Ok(_) => Err(format!("{trimmed} does not fit in {name}")),
        Err(_) => Err(format!("\"{trimmed}\" is not a whole number")),
    };
    match wanted {
        T::String => Ok(string()),
        T::Bool => match trimmed {
            "true" | "false" => Ok(trimmed.to_string()),
            _ => Err(format!("\"{trimmed}\" is neither true nor false")),
        },
        T::I32 => whole(i32::MIN.into(), i32::MAX as u128, "i32"),
        T::I64 => whole(i64::MIN.into(), i64::MAX as u128, "i64"),
        T::U32 => whole(0, u32::MAX.into(), "u32"),
        T::U64 | T::Usize => whole(0, u64::MAX.into(), "u64"),
        T::F32 | T::F64 => match trimmed.parse::<f64>() {
            Ok(number) if number.is_finite() => Ok(format!("{number:?}")),
            _ => Err(format!("\"{trimmed}\" is not a number")),
        },
        T::Decimal => {
            let number: rust_decimal::Decimal =
                trimmed.parse().map_err(|_| format!("\"{trimmed}\" is not a number"))?;
            match i64::try_from(number.mantissa()) {
                Ok(whole) => {
                    Ok(format!("rust_decimal::Decimal::new({whole}, {})", number.scale()))
                }
                Err(_) => Err(format!("{trimmed} has too many digits")),
            }
        }
        T::Date => match trimmed.parse::<chrono::NaiveDate>() {
            Ok(date) => Ok(format!(
                "chrono::NaiveDate::from_ymd_opt({}).unwrap()",
                date.format("%Y, %-m, %-d")
            )),
            Err(_) => Err("Write a date as 2026-01-31".to_string()),
        },
        T::DateTime => match chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M") {
            Ok(time) => Ok(format!(
                "chrono::NaiveDate::from_ymd_opt({}).unwrap().and_hms_opt({}).unwrap()",
                time.format("%Y, %-m, %-d"),
                time.format("%-H, %-M, 0")
            )),
            Err(_) => Err("Write a time as 2026-01-31 14:30".to_string()),
        },
        T::Uuid => match uuid::Uuid::parse_str(trimmed) {
            Ok(id) => Ok(format!("uuid::Uuid::parse_str(\"{id}\").unwrap()")),
            Err(_) => Err("That is not a UUID. For a new one use uuid::Uuid::new_v4()".to_string()),
        },
        T::Link(id) => literal(text, Some(project.types.key_type(*id)), project),
        T::Option(inner) => Ok(format!("Some({})", literal(text, Some(inner), project)?)),
        T::CustomEnum(_) => Err("Choose a variant".to_string()),
        T::Vec(_) | T::CustomStruct(_) => Err("Use a formula for this".to_string()),
        T::Missing(name) => Err(format!("The type {name} is missing")),
    }
}

/// Code that says `self`, moved to where the view it means is `self` and a
/// path.
pub fn in_view(code: &str, path: &str) -> String {
    match path {
        "" => code.to_string(),
        path => each_name(code, |name| (name == "self").then(|| format!("self{path}"))),
    }
}

/// The view a flow is about, which is what `self` in its formulas means: the
/// one its widgets are in, or the one it says, or the main one.
pub fn home(flow: &AppFlow, main: Option<Uuid>) -> Uuid {
    let main = flow.page.or(main);
    let Trigger::Events(rows) = &flow.trigger else {
        return main.unwrap_or_default();
    };
    let mut views = rows.iter().filter_map(|row| row.widget).map(|(view, _)| view);
    match views.next() {
        Some(first) if views.all(|view| view == first) => first,
        _ => main.unwrap_or_default(),
    }
}

/// Code with other names in it. `rename` gets the name before each one, too.
pub fn with_names(code: &str, rename: impl Fn(&str, &str) -> Option<String>) -> String {
    let mut before = String::new();
    each_name(code, |name| {
        let new = rename(&before, name);
        before = name.to_string();
        new
    })
}

/// Code in which a view's field goes by another name.
pub fn renamed_field(code: &str, from: &str, to: &str) -> String {
    let mut after_self = false;
    each_name(code, |name| {
        let renamed = (after_self && name == from).then(|| to.to_string());
        after_self = name == "self";
        renamed
    })
}

/// Goes through the names in a piece of Rust, leaving text and characters
/// alone, and puts others in their place.
fn each_name(code: &str, mut replace: impl FnMut(&str) -> Option<String>) -> String {
    use super::check::{Token, tokens};

    tokens(code)
        .map(|(token, piece)| match token {
            Token::Name => replace(piece).unwrap_or_else(|| piece.to_string()),
            _ => piece.to_string(),
        })
        .collect()
}
