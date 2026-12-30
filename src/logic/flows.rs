//! The Rust a project's flows stand for.
//!
//! A flow becomes a method on the view whose state it works with, or on the
//! application if it reaches further than that. The exported project and the
//! preview both call these methods, so there is only one of everything a
//! project does.

use super::parts::{self, Carried, mentions};
use super::project::{Found, Project};
use super::script::Origin;
use crate::action_system::flow::{
    AppFlow, Destination, FieldRef, FieldSource, Is, Node, NodeKind, TRIGGER, Test, Trigger, Value,
};
use crate::code_gen_version_two::builder::{sanitize_name, to_pascal_case};
use crate::code_gen_version_two::types::enum_variant_constructor;
use crate::data_structures::types::types::WidgetId;
use crate::enum_builder::FieldType;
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
const TAKEN: [&str; 14] = [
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

struct Writer<'p> {
    project: &'p Project<'p>,
    flow: &'p AppFlow,
    called: &'p HashMap<Uuid, String>,
    /// The view the method belongs to.
    owner: Uuid,
    /// The view the flow is about, which is what `self` in a formula means.
    home: Uuid,
    carried: Vec<Carried>,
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
            Some(first) if views.all(|view| view == first) => first,
            _ => main,
        };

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

        let mut writer = Self {
            project,
            flow,
            called,
            owner: home,
            home,
            carried: carried.unwrap_or_default(),
            lines: Vec::new(),
            notes: Vec::new(),
            trail: Vec::new(),
            at: TRIGGER,
        };
        if writer.reaches_further() && project.is_shown(home) {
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
    }

    /// Writes one node, and returns the one that follows.
    fn node(&mut self, node: &Node, depth: usize) -> Option<u64> {
        let flow = self.flow;
        let id = node.id;
        match &node.kind {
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
                for way in 0..self.ways(node) {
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
        if found.ty.is_none() && !matches!(value, Value::Formula(_) | Value::Field(_) | Value::Event(_))
        {
            return Err(format!("{} takes a formula", found.name));
        }
        let value = self.value(value, found.ty.as_ref())?;
        let mut lines = vec![(format!("{place} = {value};"), false)];
        // The editor keeps its text with its cursor.
        if let FieldSource::Widget(_, suffix) = &field.source
            && suffix == "_text"
            && let Some(name) = place.strip_suffix("_text")
        {
            lines.push((
                format!(
                    "{name}_content = iced::widget::text_editor::Content::with_text(&{place});"
                ),
                true,
            ));
        }
        Ok(lines)
    }

    /// The type of a value, where it has one of its own.
    fn type_of(&self, value: &Value) -> Option<FieldType> {
        match value {
            Value::Typed(_) | Value::Formula(_) => None,
            Value::Variant(id) => self
                .project
                .types
                .all_enums()
                .into_iter()
                .find(|def| def.variants.iter().any(|variant| variant.id == *id))
                .map(|def| FieldType::CustomEnum(def.id)),
            Value::Field(field) => self.project.find(field)?.ty,
            Value::Event(name) => {
                let carried = self.carried.iter().find(|carried| carried.name == name)?;
                FieldType::choices(self.project.types)
                    .into_iter()
                    .find(|ty| ty.rust_type(self.project.types) == carried.ty)
            }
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
            Value::Variant(_) => self.value(value, like),
            Value::Field(field) => Ok(self.field(field)?.1),
            Value::Event(name) => match self.carried.iter().any(|carried| carried.name == name) {
                true => Ok(name.clone()),
                false => Err(format!("The event does not bring \"{name}\"")),
            },
            Value::Formula(code) => match code.trim() {
                "" => Err("The formula is empty".to_string()),
                code => Ok(format!("({})", self.formula(code)?)),
            },
        }
    }

    /// Rust for a value, as the type that is called for.
    fn value(&self, value: &Value, wanted: Option<&FieldType>) -> Result<String, String> {
        match value {
            Value::Typed(text) => literal(text, wanted, self.project),
            Value::Formula(code) if !code.trim().is_empty() => self.formula(code.trim()),
            Value::Formula(_) => Err("The formula is empty".to_string()),
            Value::Variant(id) => {
                let made = self.variant(*id).ok_or("The variant it uses is gone")?.0;
                Ok(match wanted {
                    Some(FieldType::Option(_)) => format!("Some({made})"),
                    _ => made,
                })
            }
            Value::Field(_) | Value::Event(_) => {
                let place = self.place(value, wanted)?;
                Ok(converted(&place, self.type_of(value).as_ref(), wanted, self.project))
            }
        }
    }

    /// A formula, which says `self` and means the view the flow is about.
    fn formula(&self, code: &str) -> Result<String, String> {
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

/// Every value on a node.
fn values_of(node: &Node) -> Vec<&Value> {
    match &node.kind {
        NodeKind::Set(changes) => changes.iter().map(|change| &change.value).collect(),
        NodeKind::If { tests, .. } => {
            tests.iter().flat_map(|test| [&test.left, &test.right]).collect()
        }
        NodeKind::Match { on, .. } => vec![on],
        NodeKind::GoTo(_) | NodeKind::Run(_) => Vec::new(),
    }
}

/// Every field a node uses.
pub fn fields_of(node: &Node) -> Vec<&FieldRef> {
    let mut fields: Vec<&FieldRef> = values_of(node)
        .into_iter()
        .filter_map(|value| match value {
            Value::Field(field) => Some(field),
            _ => None,
        })
        .collect();
    if let NodeKind::Set(changes) = &node.kind {
        fields.extend(changes.iter().filter_map(|change| change.field.as_ref()));
    }
    fields
}

/// Every formula in a flow, to change what it says.
pub fn formulas_mut(node: &mut Node) -> Vec<&mut String> {
    let values: Vec<&mut Value> = match &mut node.kind {
        NodeKind::Set(changes) => changes.iter_mut().map(|change| &mut change.value).collect(),
        NodeKind::If { tests, .. } => {
            tests.iter_mut().flat_map(|test| [&mut test.left, &mut test.right]).collect()
        }
        NodeKind::Match { on, .. } => vec![on],
        NodeKind::GoTo(_) | NodeKind::Run(_) => Vec::new(),
    };
    values
        .into_iter()
        .filter_map(|value| match value {
            Value::Formula(code) => Some(code),
            _ => None,
        })
        .collect()
}

/// Turns a value of one type into another, where there is no doubt how.
fn converted(
    place: &str,
    have: Option<&FieldType>,
    wanted: Option<&FieldType>,
    project: &Project<'_>,
) -> String {
    use FieldType as T;
    let whole = |ty: &T| matches!(ty, T::I32 | T::I64 | T::U32 | T::U64 | T::Usize);
    let number = |ty: &T| whole(ty) || matches!(ty, T::F32 | T::F64);
    let taken = match have.is_some_and(|ty| is_copied(&ty.rust_type(project.types))) {
        true => place.to_string(),
        false => format!("{place}.clone()"),
    };
    match (have, wanted) {
        (Some(have), Some(wanted)) if have == wanted => taken,
        (Some(have), Some(T::Option(inner))) if !matches!(have, T::Option(_)) => {
            format!("Some({})", converted(place, Some(have), Some(inner), project))
        }
        (Some(have), Some(T::String)) => have.text_expr(place),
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
/// one its widgets are in, or the main one.
pub fn home(flow: &AppFlow, main: Option<Uuid>) -> Uuid {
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
    let mut out = String::new();
    let mut rest = code;
    while let Some(first) = rest.chars().next() {
        if first == '"' {
            let mut escaped = false;
            let end = rest[1..]
                .char_indices()
                .find(|(_, c)| {
                    let ends = *c == '"' && !escaped;
                    escaped = *c == '\\' && !escaped;
                    ends
                })
                .map_or(rest.len(), |(at, _)| at + 2);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        } else if first.is_alphanumeric() || first == '_' {
            let end =
                rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            let name = &rest[..end];
            out.push_str(&replace(name).unwrap_or_else(|| name.to_string()));
            rest = &rest[end..];
        } else {
            out.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    out
}
