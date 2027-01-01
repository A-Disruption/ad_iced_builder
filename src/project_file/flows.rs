//! Flows as steps, one after the other.
//!
//! A flow is a graph, and most of them are steps with a detour here and
//! there. What is not can still be written: a step can have a label, and
//! another can say where to go on.
//!
//! In a value, `=` begins a field or Rust, as in a spreadsheet, and anything
//! else is text.

use super::tree::{Entry, Kind, Node, closest};
use super::{Book, Troubles};
use crate::action_system::flow::{
    AppFlow, Change, Destination, EventRow, FieldRef, FieldSource, Is, ItemChange, Keys,
    Node as Step, NodeKind, TRIGGER, Test, Trigger, Value, Which, Wire,
};
use crate::code_gen_version_two::builder::to_snake_case;
use crate::enum_builder::{FieldType, TypeSystem};
use crate::logic::flows::{brought, home, ways_out};
use crate::logic::project::Project;
use iced::Point;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

/// What the values of one flow are written and read against.
struct Words<'p> {
    project: &'p Project<'p>,
    book: &'p Book<'p>,
    flows: &'p [(Uuid, String)],
    home: Uuid,
    /// The names its steps make, which come before fields of the same name.
    locals: BTreeSet<String>,
    /// What sets it off brings these.
    carried: BTreeSet<String>,
}

fn is_name(text: &str) -> bool {
    text.split('.').all(|part| {
        part.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

/// What stands for something that is not chosen yet.
const OPEN: &str = "?";
/// What a field is set to that is switched to what it is not.
const OPPOSITE: &str = "=not itself";

impl Words<'_> {
    fn types(&self) -> &TypeSystem {
        self.book.types
    }

    // ─── Fields ──────────────────────────────────────────────────────────────

    fn field_word(&self, field: &FieldRef) -> String {
        match self.project.find(field) {
            Some(found) if field.view == self.home => found.name,
            Some(found) => format!("{}/{}", self.book.page_word(field.view), found.name),
            None => OPEN.to_string(),
        }
    }

    fn field_or_open(&self, field: &Option<FieldRef>) -> Node {
        Node::text(field.as_ref().map_or(OPEN.to_string(), |field| self.field_word(field)))
    }

    /// Splits off the page a name is on.
    fn on_page<'t>(&self, text: &'t str) -> (Uuid, &'t str) {
        let page = text.rsplit_once('/').and_then(|(page, rest)| Some((self.book.page(page.trim())?, rest)));
        page.map_or((self.home, text), |(page, rest)| (page, rest.trim()))
    }

    fn field(&self, text: &str) -> Result<FieldRef, String> {
        let (view, path) = self.on_page(text);
        let path = path.strip_prefix("self.").unwrap_or(path);
        let mut parts = path.split('.');
        let first = parts.next().unwrap_or_default();
        let state = self.project.state(view);
        let Some(found) = state.iter().find(|state| state.field.name == first) else {
            let known = state.iter().map(|state| state.field.name.as_str());
            let page = self.book.page_word(view);
            return Err(match closest(first, known.clone()) {
                Some(near) => format!("The page {page} has no state `{first}`. Did you mean `{near}`?"),
                None => format!(
                    "The page {page} has no state `{first}`. It has: {}",
                    known.collect::<Vec<_>>().join(", ")
                ),
            });
        };
        let mut field = FieldRef { view, source: found.source.clone(), path: Vec::new() };
        let mut ty = found.ty.clone();
        for part in parts {
            let inside = match &ty {
                Some(FieldType::CustomStruct(id)) => self.inside(*id, part)?,
                _ => return Err(format!("There is nothing called `{part}` in `{first}`")),
            };
            field.path.push(inside.0);
            ty = Some(inside.1);
        }
        Ok(field)
    }

    /// A field of a type.
    fn inside(&self, id: Uuid, name: &str) -> Result<(Uuid, FieldType), String> {
        let def = self.types().get_struct(id).ok_or("That type is gone")?;
        let found = def.fields.iter().find(|field| field.name == name);
        found.map(|field| (field.id, field.field_type.clone())).ok_or_else(|| {
            let known = def.fields.iter().map(|field| field.name.as_str()).collect::<Vec<_>>();
            format!("{} has no field `{name}`. It has: {}", def.name, known.join(", "))
        })
    }

    fn name_inside(&self, of: Option<Uuid>, id: Uuid) -> String {
        let fields = of.and_then(|of| self.types().get_struct(of)).map(|def| &def.fields[..]);
        fields.unwrap_or_default().iter().find(|field| field.id == id).map_or(OPEN.to_string(), |field| field.name.clone())
    }

    /// The struct in a list.
    fn item_of(&self, list: &Option<FieldRef>) -> Option<Uuid> {
        match self.project.find(list.as_ref()?)?.ty? {
            FieldType::Vec(item) => match *item {
                FieldType::CustomStruct(id) => Some(id),
                _ => None,
            },
            _ => None,
        }
    }

    // ─── Values ──────────────────────────────────────────────────────────────

    fn variant_word(&self, id: Uuid) -> Option<String> {
        self.types().enums.values().find_map(|def| {
            let variant = def.variants.iter().find(|variant| variant.id == id)?;
            Some(format!("{}::{}", def.name, variant.name))
        })
    }

    fn variant(&self, text: &str) -> Option<Uuid> {
        let (of, name) = text.split_once("::")?;
        let def = self.types().enums.values().find(|def| def.name == of)?;
        def.variants.iter().find(|variant| variant.name == name).map(|variant| variant.id)
    }

    fn value_text(&self, value: &Value) -> String {
        let text = match value {
            Value::Typed(text) => text.clone(),
            Value::Variant(id) => {
                self.variant_word(*id).map_or("=".to_string(), |word| format!("={word}"))
            }
            Value::Field(field) if self.project.find(field).is_none() => return "=".to_string(),
            Value::Field(field) => format!("={}", self.field_word(field)),
            Value::Event(name) => {
                let first = name.split('.').next().unwrap_or_default();
                match self.locals.contains(first) {
                    true => format!("={name}"),
                    false => format!("=event.{name}"),
                }
            }
            Value::Formula(code) => format!("={code}"),
            Value::Opposite => return OPPOSITE.to_string(),
        };
        if self.value(&text).as_ref() == Ok(value) {
            return text;
        }
        // It would be taken for something else.
        match value {
            Value::Typed(text) => format!("'{text}"),
            Value::Field(field) => format!("=state {}", self.field_word(field)),
            Value::Formula(code) => format!("=rust {code}"),
            Value::Event(name) => format!("=event {name}"),
            Value::Variant(_) | Value::Opposite => text,
        }
    }

    fn value(&self, text: &str) -> Result<Value, String> {
        if text.trim() == OPPOSITE {
            return Ok(Value::Opposite);
        }
        let Some(code) = text.strip_prefix('=') else {
            if let Some(variant) = self.variant(text) {
                return Ok(Value::Variant(variant));
            }
            return Ok(Value::Typed(text.strip_prefix('\'').unwrap_or(text).to_string()));
        };
        for (word, make) in [
            ("rust ", (|code| Value::Formula(code)) as fn(String) -> Value),
            ("event ", |name| Value::Event(name)),
        ] {
            if let Some(rest) = code.strip_prefix(word) {
                return Ok(make(rest.to_string()));
            }
        }
        if let Some(field) = code.strip_prefix("state ") {
            return self.field(field).map(Value::Field);
        }
        let trimmed = code.trim();
        let first = trimmed.split('.').next().unwrap_or_default();
        if trimmed.is_empty() || trimmed == OPEN {
            return Ok(Value::Formula(String::new()));
        }
        if let Some(name) = trimmed.strip_prefix("event.") {
            if is_name(name) {
                return Ok(Value::Event(name.to_string()));
            }
            // Rust knows what the event brought by its name alone.
            return Ok(Value::Formula(without_event(code)));
        }
        if is_name(trimmed) && self.locals.contains(first) {
            return Ok(Value::Event(trimmed.to_string()));
        }
        if let Some(variant) = self.variant(trimmed) {
            return Ok(Value::Variant(variant));
        }
        let on_page = trimmed
            .rsplit_once('/')
            .is_some_and(|(page, name)| self.book.page(page.trim()).is_some() && is_name(name.trim()));
        if (is_name(trimmed) || on_page) && first != "self" {
            return match self.field(trimmed) {
                Ok(field) => Ok(Value::Field(field)),
                Err(_) if self.carried.contains(first) => Ok(Value::Event(trimmed.to_string())),
                // It may be a method's worth of path, or a word of Rust's.
                Err(_) if ["true", "false", "None"].contains(&trimmed) => {
                    Ok(Value::Formula(code.to_string()))
                }
                Err(problem) => Err(problem),
            };
        }
        Ok(Value::Formula(without_event(code)))
    }

    // ─── Conditions ──────────────────────────────────────────────────────────

    fn test_text(&self, test: &Test) -> Option<String> {
        let left = self.value_text(&test.left);
        let text = match test.is {
            Is::Yes => left,
            is if !is.compares() => format!("{left} {is}"),
            is => {
                let right = self.value_text(&test.right);
                let quoted = right.is_empty() || right.starts_with('"') || right != right.trim();
                let right = if quoted { format!("\"{right}\"") } else { right };
                format!("{left} {is} {right}")
            }
        };
        let read = self.test(&text).ok()?;
        let same = read.left == test.left
            && read.is == test.is
            && (!test.is.compares() || read.right == test.right);
        same.then_some(text)
    }

    fn test(&self, text: &str) -> Result<Test, String> {
        let text = text.trim();
        let Some((at, is, len)) = comparison(text) else {
            return match text.starts_with('=') {
                true => Ok(Test { left: self.value(text)?, is: Is::Yes, right: Value::default() }),
                false => Err(format!(
                    "`{text}` is no condition. One is a field or Rust after a =, as in \
                     `=count is more than 5` or `=self.items.is_empty()`"
                )),
            };
        };
        let right = text[at + len..].trim();
        let right = match right.strip_prefix('"').and_then(|right| right.strip_suffix('"')) {
            Some(inside) => inside,
            None => right,
        };
        Ok(Test {
            left: self.value(text[..at].trim())?,
            is,
            right: if is.compares() { self.value(right)? } else { Value::default() },
        })
    }

    // ─── Widgets ─────────────────────────────────────────────────────────────

    fn widget_word(&self, view: Uuid, widget: crate::data_structures::types::types::WidgetId) -> String {
        let name = self.project.names.get(&view).and_then(|names| names.get(&widget));
        match name {
            Some(name) if view == self.home => to_snake_case(name),
            Some(name) => format!("{}/{}", self.book.page_word(view), to_snake_case(name)),
            None => OPEN.to_string(),
        }
    }
}

/// `event.text.trim()` as Rust has it: `text.trim()`.
fn without_event(code: &str) -> String {
    let mut out = String::new();
    let mut rest = code;
    while let Some(at) = rest.find("event.") {
        let before = rest[..at].chars().next_back().or(out.chars().next_back());
        out.push_str(&rest[..at]);
        if before.is_some_and(|c| c.is_alphanumeric() || "_.".contains(c)) {
            out.push_str("event.");
        }
        rest = &rest[at + "event.".len()..];
    }
    out + rest
}

/// The comparison in a condition: where it is, which one, and how long the
/// words are. What is in brackets or quotes is Rust's.
fn comparison(text: &str) -> Option<(usize, Is, usize)> {
    let mut words: Vec<(String, Is)> = Is::ALL.iter().map(|is| (format!(" {is}"), *is)).collect();
    words.sort_by_key(|(word, _)| std::cmp::Reverse(word.len()));
    let (mut depth, mut quoted) = (0i32, false);
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        match c {
            '"' if before != '\\' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth -= 1,
            ' ' if !quoted && depth == 0 => {
                for (word, is) in &words {
                    let Some(rest) = text[at..].strip_prefix(word.as_str()) else { continue };
                    if if is.compares() { rest.starts_with(' ') } else { rest.is_empty() } {
                        return Some((at, *is, word.len()));
                    }
                }
            }
            _ => {}
        }
        before = c;
    }
    None
}

pub fn type_word(ty: &FieldType, types: &TypeSystem) -> String {
    let name = |id: &Uuid| types.get_struct(*id).map_or(OPEN.to_string(), |def| def.name.clone());
    match ty {
        FieldType::CustomEnum(id) if types.get_enum(*id).is_none() => "Missing<gone>".to_string(),
        FieldType::CustomStruct(id) | FieldType::Link(id) if types.get_struct(*id).is_none() => {
            "Missing<gone>".to_string()
        }
        FieldType::Date => "Date".to_string(),
        FieldType::DateTime => "DateTime".to_string(),
        FieldType::Decimal => "Decimal".to_string(),
        FieldType::Uuid => "Uuid".to_string(),
        FieldType::Link(id) => format!("Link<{}>", name(id)),
        FieldType::Option(inner) => format!("Option<{}>", type_word(inner, types)),
        FieldType::Vec(inner) => format!("Vec<{}>", type_word(inner, types)),
        FieldType::Missing(name) => format!("Missing<{name}>"),
        ty => ty.rust_type(types),
    }
}

pub fn read_type(text: &str, types: &TypeSystem) -> Result<FieldType, String> {
    let text = text.trim();
    let inside = |word: &str| {
        text.strip_prefix(word)?.trim_start().strip_prefix('<')?.strip_suffix('>').map(str::trim)
    };
    if let Some(inner) = inside("Option") {
        return Ok(FieldType::Option(Box::new(read_type(inner, types)?)));
    }
    if let Some(inner) = inside("Vec") {
        return Ok(FieldType::Vec(Box::new(read_type(inner, types)?)));
    }
    if let Some(inner) = inside("Link") {
        let def = types.get_struct_by_name(inner).ok_or(format!("There is no type `{inner}` to link to"))?;
        return Ok(FieldType::Link(def.id));
    }
    if let Some(name) = inside("Missing") {
        return Ok(FieldType::Missing(name.to_string()));
    }
    let simple = match text.rsplit("::").next().unwrap_or_default() {
        "String" | "str" | "Text" => FieldType::String,
        "f32" => FieldType::F32,
        "f64" => FieldType::F64,
        "i32" => FieldType::I32,
        "i64" => FieldType::I64,
        "u32" => FieldType::U32,
        "u64" => FieldType::U64,
        "usize" => FieldType::Usize,
        "bool" => FieldType::Bool,
        "Date" | "NaiveDate" => FieldType::Date,
        "DateTime" | "NaiveDateTime" => FieldType::DateTime,
        "Decimal" => FieldType::Decimal,
        "Uuid" => FieldType::Uuid,
        _ => {
            if let Some(def) = types.enums.values().find(|def| def.name == text) {
                return Ok(FieldType::CustomEnum(def.id));
            }
            if let Some(def) = types.get_struct_by_name(text) {
                return Ok(FieldType::CustomStruct(def.id));
            }
            let own = types.enums.values().map(|def| &def.name).chain(types.structs.values().map(|def| &def.name));
            let known = ["String", "i64", "i32", "u32", "u64", "usize", "f64", "f32", "bool", "Date", "DateTime", "Decimal", "Uuid"];
            let known: Vec<&str> = known.into_iter().chain(own.map(String::as_str)).collect();
            let hint = closest(text, known.iter().copied()).map_or_else(
                || format!("There are: {}, and Option<…>, Vec<…> and Link<…> of them", known.join(", ")),
                |near| format!("Did you mean `{near}`?"),
            );
            return Err(format!("There is no type `{text}`. {hint}"));
        }
    };
    Ok(simple)
}

// ─── Writing ─────────────────────────────────────────────────────────────────

struct Writer<'p> {
    words: Words<'p>,
    flow: &'p AppFlow,
    /// The steps in the order they are written.
    order: Vec<u64>,
    labels: HashMap<u64, String>,
}

/// The names the steps of a flow make.
fn made(flow: &AppFlow) -> BTreeSet<String> {
    let names = flow.nodes.iter().flat_map(|node| match &node.kind {
        NodeKind::Make { name, .. } | NodeKind::Read { name, .. } => vec![name.clone()],
        NodeKind::ForEach { name, .. } => vec![name.clone(), format!("{name}_index")],
        _ => Vec::new(),
    });
    names.collect()
}

fn carried(project: &Project<'_>, flow: &AppFlow) -> BTreeSet<String> {
    brought(project, flow).into_iter().map(|carried| carried.name.to_string()).collect()
}

/// A flow, and its steps in the order they are in the text.
pub fn write(
    flow: &AppFlow,
    project: &Project<'_>,
    book: &Book<'_>,
    flows: &[(Uuid, String)],
) -> (Node, Vec<u64>) {
    let home = home(flow, project.main);
    let words = Words {
        project,
        book,
        flows,
        home,
        locals: made(flow),
        carried: carried(project, flow),
    };
    let mut writer = Writer { words, flow, order: Vec::new(), labels: HashMap::new() };
    let mut out = Node::map();
    if Some(home) != project.main && project.views.contains_key(&home) {
        out.put("page", Node::text(book.page_word(home)));
    }
    if !flow.enabled {
        out.put("enabled", Node::plain(false));
    }
    let rows = match &flow.trigger {
        Trigger::Events(rows) => rows
            .iter()
            .map(|row| {
                let widget = row.widget.map_or(OPEN.to_string(), |(view, id)| writer.words.widget_word(view, id));
                format!("{widget}.{}", row.event)
            })
            .collect(),
        Trigger::Timer { interval_ms } => vec![match interval_ms {
            ms if ms % 60_000 == 0 && *ms > 60_000 => format!("every {} minutes", ms / 60_000),
            ms if ms % 1000 == 0 && *ms > 0 => format!("every {} seconds", ms / 1000),
            ms => format!("every {ms} ms"),
        }],
        Trigger::Keys(keys) => {
            let held = [(keys.ctrl, "ctrl+"), (keys.shift, "shift+"), (keys.alt, "alt+")];
            let held: String = held.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
            vec![format!("keys {held}{}", keys.key)]
        }
        Trigger::Start => vec!["start".to_string()],
        Trigger::Called => vec!["called".to_string()],
    };
    let starts: Vec<Option<u64>> = (0..flow.trigger.ways()).map(|way| flow.next(TRIGGER, way)).collect();
    let same = starts.windows(2).all(|pair| pair[0] == pair[1]);
    let after = match same {
        true => starts.first().copied().flatten(),
        false => writer.meet(&starts),
    };
    match (same, &rows[..]) {
        (true, [only]) => out.put("when", Node::text(only)),
        (true, _) => out.put("when", Node::list(rows.iter().map(Node::text).collect())),
        // Each thing that sets it off begins somewhere else.
        (false, _) => {
            let mut when = Node::map();
            for (row, start) in rows.iter().zip(&starts) {
                when.put(row.clone(), Node::list(writer.way(*start, after)));
            }
            out.put("when", when);
        }
    }
    out.put("do", Node::list(writer.steps(after, None)));
    // Steps that nothing leads to yet.
    let mut loose = Vec::new();
    for node in &flow.nodes {
        let is_first = !flow.wires.iter().any(|wire| wire.to == node.id);
        if is_first && !writer.order.contains(&node.id) {
            loose.push(Node::list(writer.steps(Some(node.id), None)));
        }
    }
    for node in &flow.nodes {
        if !writer.order.contains(&node.id) {
            loose.push(Node::list(writer.steps(Some(node.id), None)));
        }
    }
    if !loose.is_empty() {
        out.put("loose", Node::list(loose));
    }
    writer.label(&mut out);
    (out, writer.order)
}

impl Writer<'_> {
    fn ways(&self, id: u64) -> Vec<Option<u64>> {
        let count = self.flow.node(id).map_or(0, |node| ways_out(self.words.project, node));
        (0..count).map(|way| self.flow.next(id, way)).collect()
    }

    fn reach(&self, from: u64) -> Vec<u64> {
        let (mut seen, mut left) = (vec![from], std::collections::VecDeque::from([from]));
        while let Some(at) = left.pop_front() {
            for next in self.ways(at).into_iter().flatten() {
                if !seen.contains(&next) {
                    seen.push(next);
                    left.push_back(next);
                }
            }
        }
        seen
    }

    /// The nearest step that more than one of these ways comes to.
    fn meet(&self, ways: &[Option<u64>]) -> Option<u64> {
        let reached: Vec<Vec<u64>> = ways.iter().flatten().map(|way| self.reach(*way)).collect();
        let count = |id: &u64| reached.iter().filter(|way| way.contains(id)).count();
        let most = reached.iter().flatten().map(count).max().filter(|most| *most > 1)?;
        let far = |id: &u64| reached.iter().filter_map(|way| way.iter().position(|at| at == id)).max();
        reached.iter().flatten().filter(|id| count(id) == most).min_by_key(|id| far(id)).copied()
    }

    /// The steps from here until what comes after them anyway.
    fn way(&mut self, from: Option<u64>, after: Option<u64>) -> Vec<Node> {
        self.steps(from, after)
    }

    fn steps(&mut self, mut next: Option<u64>, after: Option<u64>) -> Vec<Node> {
        let mut out = Vec::new();
        loop {
            if next == after {
                return out;
            }
            let Some(id) = next else {
                out.push(Node::text("stop"));
                return out;
            };
            if self.order.contains(&id) {
                let count = self.labels.len() + 1;
                let label = self.labels.entry(id).or_insert_with(|| format!("step {count}"));
                out.push(Node::map().with("continue at", Node::text(&*label)));
                return out;
            }
            let Some(step) = self.flow.node(id) else { return out };
            self.order.push(id);
            let ways = self.ways(id);
            let (node, then) = self.step(step, &ways, after);
            out.push(node.with("#", Node::plain(id)));
            next = then;
            // A step that goes on nowhere although something would follow.
            if !matches!(step.kind, NodeKind::If { .. } | NodeKind::Match { .. }) && next.is_none() && after.is_some() {
                out.push(Node::text("stop"));
                return out;
            }
        }
    }

    /// One step, and the one after it.
    fn step(&mut self, step: &Step, ways: &[Option<u64>], after: Option<u64>) -> (Node, Option<u64>) {
        let first = ways.first().copied().flatten();
        let second = ways.get(1).copied().flatten();
        let words = &self.words;
        let value = |value: &Value| Node::text(words.value_text(value));
        let map = Node::map;
        // Values by field, if every field is there once.
        let by_field = |names: Vec<String>, values: Vec<Node>| {
            let once = names.iter().collect::<BTreeSet<_>>().len() == names.len();
            match once && !names.is_empty() {
                true => names.into_iter().zip(values).fold(map(), |map, (name, value)| map.with(name, value)),
                false => Node::list(names.into_iter().zip(values).map(|(name, value)| map().with(name, value)).collect()),
            }
        };
        let changes = |of: Option<Uuid>, changes: &[ItemChange]| {
            let name = |change: &ItemChange| {
                change.field.map_or(OPEN.to_string(), |id| words.name_inside(of, id))
            };
            by_field(changes.iter().map(name).collect(), changes.iter().map(|change| value(&change.value)).collect())
        };
        let which = |node: Node, list: &Option<FieldRef>, which: &Which| match which {
            Which::At(at) => node.with("at", value(at)),
            Which::With(None, is) => node.with("where", value(is)),
            Which::With(Some(field), is) => {
                node.with("where", map().with(words.name_inside(words.item_of(list), *field), value(is)))
            }
        };
        let node = match &step.kind {
            NodeKind::Set(all) => {
                let names = all.iter().map(|change| match &change.field {
                    Some(field) => words.field_word(field),
                    None => OPEN.to_string(),
                });
                map().with("set", by_field(names.collect(), all.iter().map(|change| value(&change.value)).collect()))
            }
            NodeKind::If { tests, any } => {
                let texts: Vec<Node> = tests
                    .iter()
                    .map(|test| match words.test_text(test) {
                        Some(text) => Node::text(text),
                        None => map()
                            .with("left", value(&test.left))
                            .with("is", Node::text(test.is))
                            .with("right", value(&test.right)),
                    })
                    .collect();
                let node = match (&texts[..], any) {
                    ([only], false) => map().with("if", only.clone()),
                    (_, true) => map().with("if any", Node::list(texts)),
                    (_, false) => map().with("if all", Node::list(texts)),
                };
                // A detour that leads nowhere, beside the way that goes on.
                let meet = self.meet(ways).or_else(|| {
                    let long = second.filter(|second| self.reach(*second).len() > 2);
                    first.and(long)
                });
                let ends = meet.or(after);
                let then = self.way(first, ends);
                let otherwise = self.way(second, ends);
                let node = if then.is_empty() { node } else { node.with("then", Node::list(then)) };
                let node = if otherwise.is_empty() { node } else { node.with("else", Node::list(otherwise)) };
                return (node, ends);
            }
            NodeKind::Match { on, arms } => {
                let node = map().with("match", value(on));
                let names: Vec<String> = arms
                    .iter()
                    .map(|arm| {
                        let word = Uuid::parse_str(arm).ok().and_then(|id| words.variant_word(id));
                        word.map_or(arm.clone(), |word| word.rsplit("::").next().unwrap_or_default().to_string())
                    })
                    .collect();
                let ends = self.meet(ways).or(after);
                let mut cases = map();
                for (at, way) in ways.iter().enumerate() {
                    let steps = self.way(*way, ends);
                    match names.get(at) {
                        Some(name) => cases.put(name.clone(), Node::list(steps)),
                        None if steps.is_empty() => {}
                        None => cases.put("otherwise", Node::list(steps)),
                    }
                }
                return (node.with("cases", cases), ends);
            }
            NodeKind::GoTo(None) => map().with("go to", Node::text(OPEN)),
            NodeKind::GoTo(Some(Destination::Page(page))) => {
                map().with("go to", Node::text(words.book.page_word(*page)))
            }
            NodeKind::GoTo(Some(Destination::Switcher { view, widget, page })) => map()
                .with("go to", Node::text(words.book.page_word(*page)))
                .with("in", Node::text(words.widget_word(*view, *widget))),
            NodeKind::Run(flow) => {
                let name = flow.and_then(|id| words.flows.iter().find(|(flow, _)| *flow == id));
                map().with("run", Node::text(name.map_or(OPEN, |(_, name)| name)))
            }
            NodeKind::Make { of, name, fields } => {
                let id = *of;
                let of = of.and_then(|id| words.types().get_struct(id)).map_or(OPEN, |def| &def.name);
                let node = map().with("make", Node::text(of)).with("as", Node::text(name));
                if fields.is_empty() { node } else { node.with("with", changes(id, fields)) }
            }
            NodeKind::AddItem { list, value: item } => {
                map().with("add", value(item)).with("to", words.field_or_open(list))
            }
            NodeKind::ChangeItem { list, which: item, changes: all } => {
                let node = map().with("change", words.field_or_open(list));
                which(node, list, item).with("set", changes(words.item_of(list), all))
            }
            NodeKind::RemoveItem { list, which: item } => {
                which(map().with("remove", words.field_or_open(list)), list, item)
            }
            NodeKind::ForEach { list, name } => {
                let node = map().with("for each", words.field_or_open(list)).with("as", Node::text(name));
                let body = self.way(first, None);
                return (node.with("do", Node::list(body)), second);
            }
            NodeKind::Clear(field) => map().with("clear", words.field_or_open(field)),
            NodeKind::Read { from, to, name } => map()
                .with("read", value(from))
                .with("type", Node::text(type_word(to, words.types())))
                .with("as", Node::text(name)),
            NodeKind::Rust(code) => map().with("rust", Node::text(code)),
        };
        if ways.len() > 1 && second.is_some() {
            let otherwise = self.way(second, first);
            return (node.with("otherwise", Node::list(otherwise)), first);
        }
        (node, first)
    }

    /// Puts the labels where the steps are, and takes the numbers out.
    fn label(&self, node: &mut Node) {
        match &mut node.kind {
            Kind::Map(entries) => {
                if let Some(at) = entries.iter().position(|entry| entry.key == "#") {
                    let id = entries.remove(at).value.as_text().and_then(|id| id.parse::<u64>().ok());
                    if let Some(label) = id.and_then(|id| self.labels.get(&id)) {
                        entries.push(Entry { key: "label".to_string(), line: 0, value: Node::text(label) });
                    }
                }
                entries.iter_mut().for_each(|entry| self.label(&mut entry.value));
            }
            Kind::List(items) => items.iter_mut().for_each(|item| self.label(item)),
            _ => {}
        }
    }
}

// ─── Reading ─────────────────────────────────────────────────────────────────

/// Where a step goes on.
#[derive(Clone, PartialEq)]
enum Goes {
    Nowhere,
    To(u64),
    Label(String, usize),
}

struct Reader<'p, 't> {
    words: Words<'p>,
    troubles: &'t mut Troubles,
    nodes: BTreeMap<u64, (NodeKind, usize)>,
    wires: Vec<(u64, usize, Goes)>,
    labels: HashMap<String, u64>,
    next: u64,
}

const STEPS: [&str; 15] = [
    "set", "if", "if any", "if all", "match", "go to", "run", "make", "add", "change", "remove",
    "for each", "clear", "read", "rust",
];

/// What the steps are for, with one of each to copy.
pub const ABOUT: [(&str, &str, &str); 17] = [
    ("set", "puts values into state", "- set: { note: Saved, order.customer: =customer_value }"),
    ("if", "goes one way or the other", "- if: =count is more than 5
  then:
    - set: { note: Too many }
    - stop
  else:
    - set: { note: \"\" }"),
    ("if all", "goes on if all of these hold; `if any` if one does", "- if all: [=name_value is not empty, =count is at least 1]
  then:
    - set: { note: Good }"),
    ("match", "goes a way for each variant; what a case leaves out is under `otherwise`", "- match: =order.status
  cases:
    Unpaid:
      - set: { note: Please pay }
    otherwise:
      - set: { note: Thank you }"),
    ("go to", "shows another page; `in: name` for a widget that switches between pages", "- go to: Help"),
    ("run", "runs another flow, then goes on", "- run: Add up"),
    ("make", "makes one of your types, to use in the steps after it", "- make: Ticket
  as: new_ticket
  with: { title: =title_value, open: \"true\" }"),
    ("add", "adds to the end of a list", "- add: =new_ticket
  to: tickets"),
    ("change", "changes one item of a list, by a field or by its place (`at: =chosen`). With `otherwise` it says what to do if there is none", "- change: tickets
  where: { id: =ticket.id }
  set: { open: \"false\" }
  otherwise:
    - set: { note: It is gone }
    - stop"),
    ("remove", "takes one item out of a list, found in the same ways", "- remove: tickets
  at: =chosen
  otherwise:
    - stop"),
    ("for each", "does the same for every item; `=ticket` is a copy, and its place is `=ticket_index`", "- for each: tickets
  as: ticket
  do:
    - change: tickets
      at: =ticket_index
      set: { open: \"false\" }"),
    ("clear", "puts state back to nothing", "- clear: note"),
    ("read", "turns text into a number, day or variant, and says what to do if it is none", "- read: =count_value
  type: u32
  as: count
  otherwise:
    - set: { note: That is no number }
    - stop"),
    ("rust", "any statements of Rust, with `self` as the state of the page. The preview runs them without compiling, and \
knows most but not all of the standard library: `check` says what it cannot do, such as `sum()` of Decimals", "- rust: |
    self.total = self.items.iter().fold(rust_decimal::Decimal::ZERO, |sum, item| sum + item.price);"),
    ("stop", "ends the flow here", "- stop"),
    ("label", "a name for a step, so that others can go on there", "- set: { note: \"\" }
  label: clean up"),
    ("continue at", "goes on at the step with that label, for ways that meet again", "- continue at: clean up"),
];

pub fn about(step: &str) -> Option<String> {
    let step = if step == "if any" { "if all" } else { step };
    let (step, about, example) = ABOUT.iter().find(|(known, ..)| *known == step)?;
    Some(format!("{step}: {about}\n{example}\n"))
}

pub fn help() -> String {
    let compares: Vec<String> = Is::ALL.iter().map(Is::to_string).collect();
    let mut out = format!(
        "A flow has `when:`, what sets it off, and `do:`, a list of steps.
when: save.on_press, a list of such events, start (the application opens), called (another flow runs it), \
every 5 seconds, or keys ctrl+s
enabled: false switches it off. A flow about a page that is not the main one says `page: Help`, whether its widgets, the start, the time or another flow sets it off. A flow without `page` is about the main page.

Values: `=` begins a field (=order.total), what an event brought (=event.text), a name made with `as:`, \
a variant (=Status::Paid) or Rust (=self.items.len() > 3). Anything else is text, and is turned into a \
number or a bool where the field is one. Text that begins with = gets a ' before it. Quotes only group: \
\"=count\" is still the field. Where a bool is set, `=not itself` toggles it.
Fields are written bare where only a field can be: the names in `set`, and the lists in `add`, `change`, \
`remove` and `for each`. A field of another page is `Page name/field`.
Conditions: a value, one of ({}), and if it compares, another value.
A way that ends goes on with the step after the whole group, unless it ends with `stop`.

Steps:
",
        compares.join(", ")
    );
    for (step, about, example) in ABOUT {
        out += &format!("\n{step}: {about}\n{example}\n");
    }
    out
}

pub struct ReadFlow {
    pub flow: AppFlow,
    pub lines: Vec<(u64, usize)>,
}

/// Which page a flow is on, by what it says or what its widgets are called.
fn page_of(node: &Node, project: &Project<'_>, book: &Book<'_>, troubles: &mut Troubles) -> Uuid {
    let main = project.main.unwrap_or_default();
    let Some(page) = node.get("page") else { return main };
    let name = page.as_text().unwrap_or_default();
    book.page(name).unwrap_or_else(|| {
        troubles.add(page.line, book.no_page(name));
        main
    })
}

fn locals(node: &Node, into: &mut BTreeSet<String>) {
    for entry in node.entries() {
        if entry.key == "as" && let Some(name) = entry.value.as_text() {
            into.insert(name.to_string());
            if node.get("for each").is_some() {
                into.insert(format!("{name}_index"));
            }
        }
        locals(&entry.value, into);
    }
    if let Kind::List(items) = &node.kind {
        items.iter().for_each(|item| locals(item, into));
    }
}

pub fn read(
    name: &str,
    node: &Node,
    project: &Project<'_>,
    book: &Book<'_>,
    flows: &[(Uuid, String)],
    troubles: &mut Troubles,
) -> ReadFlow {
    let mut flow = AppFlow::new(name, Trigger::Called);
    let page = page_of(node, project, book, troubles);
    let mut names = BTreeSet::new();
    locals(node, &mut names);
    let words = Words { project, book, flows, home: page, locals: names, carried: BTreeSet::new() };
    let mut reader = Reader {
        words,
        troubles,
        nodes: BTreeMap::new(),
        wires: Vec::new(),
        labels: HashMap::new(),
        next: TRIGGER + 1,
    };
    for entry in node.entries() {
        if !["page", "enabled", "when", "do", "loose", "was"].contains(&entry.key.as_str()) {
            let text = format!("A flow has no `{}`. It has: page, enabled, when, do", entry.key);
            reader.troubles.add(entry.line, text);
        }
    }
    flow.enabled = node.get("enabled").and_then(Node::as_text) != Some("false");

    let when = node.get("when");
    let mut ways: Vec<Option<&Node>> = Vec::new();
    match when.map(|when| (&when.kind, when)) {
        None => reader.troubles.add(node.line, "A flow needs a `when`: what sets it off, or `called`"),
        Some((Kind::Map(entries), _)) => {
            let rows = entries.iter().map(|entry| {
                ways.push(Some(&entry.value));
                reader.row(&entry.key, entry.line)
            });
            flow.trigger = Trigger::Events(rows.collect());
        }
        Some((Kind::List(items), _)) => {
            let rows = items.iter().map(|item| reader.row(item.as_text().unwrap_or_default(), item.line));
            flow.trigger = Trigger::Events(rows.collect());
        }
        Some((_, when)) => flow.trigger = reader.trigger(when.as_text().unwrap_or_default(), when.line),
    }
    if Some(page) != project.main {
        flow.page = Some(page);
    }
    let seen = home(&flow, project.main);
    if seen == page && matches!(&flow.trigger, Trigger::Events(rows) if rows.iter().any(|row| row.widget.is_some())) {
        // Its widgets say so already, unless they are on several pages.
        let page = flow.page.take();
        if home(&flow, project.main) != seen {
            flow.page = page;
        }
    }
    if seen != page && reader.troubles.is_empty() {
        let text = format!("This flow is about the page {0}. Give it `page: {0}`", book.page_word(seen));
        reader.troubles.add(node.line, text);
    }
    reader.words.carried = carried(project, &flow);

    ways.resize(flow.trigger.ways(), None);
    let start = match node.get("do") {
        Some(steps) => reader.steps(steps, Goes::Nowhere),
        None => Goes::Nowhere,
    };
    for (way, steps) in ways.into_iter().enumerate() {
        let to = match steps {
            Some(steps) => reader.steps(steps, start.clone()),
            None => start.clone(),
        };
        reader.wires.push((TRIGGER, way, to));
    }
    if let Some(Kind::List(loose)) = node.get("loose").map(|loose| &loose.kind) {
        for steps in loose {
            reader.steps(steps, Goes::Nowhere);
        }
    }

    // The trigger's wires first, as if they had been drawn first.
    reader.wires.sort_by_key(|(from, way, _)| (*from, *way));
    for (from, way, to) in std::mem::take(&mut reader.wires) {
        let to = match to {
            Goes::Nowhere => continue,
            Goes::To(to) => to,
            Goes::Label(label, line) => match reader.labels.get(&label) {
                Some(to) => *to,
                None => {
                    reader.troubles.add(line, format!("No step of this flow has `label: {label}`"));
                    continue;
                }
            },
        };
        flow.wires.push(Wire { from, way, to });
    }
    let lines = reader.nodes.iter().map(|(id, (_, line))| (*id, *line)).collect();
    flow.nodes = reader
        .nodes
        .into_iter()
        .map(|(id, (kind, _))| Step { id, kind, position: Point::ORIGIN })
        .collect();
    ReadFlow { flow, lines }
}

/// The steps in the order the text has them. Reading goes from the end to the
/// beginning in places, so numbers alone do not say.
pub fn in_order(lines: &[(u64, usize)]) -> Vec<u64> {
    let mut lines = lines.to_vec();
    lines.sort_by_key(|(id, line)| (*line, *id));
    lines.into_iter().map(|(id, _)| id).collect()
}

/// Puts the steps beside each other, each way below the one before.
pub fn arrange(flow: &mut AppFlow, ways: impl Fn(&Step) -> usize) {
    fn place(
        flow: &mut AppFlow,
        from: u64,
        at: Point,
        ways: usize,
        placed: &mut BTreeSet<u64>,
        count: &impl Fn(&Step) -> usize,
    ) -> f32 {
        let mut bottom = at.y;
        for way in 0..ways {
            let Some(next) = flow.next(from, way) else { continue };
            if !placed.insert(next) {
                continue;
            }
            let to = Point::new(at.x + 380.0, bottom);
            let Some(node) = flow.node_mut(next) else { continue };
            node.position = to;
            let (height, ways) = (node.kind.height(), count(node));
            bottom = place(flow, next, to, ways, placed, count).max(to.y + height + 30.0);
        }
        bottom
    }
    let mut placed = BTreeSet::new();
    let start = flow.trigger_position;
    let mut bottom = place(flow, TRIGGER, start, flow.trigger.ways(), &mut placed, &ways);
    let loose: Vec<u64> = flow.nodes.iter().map(|node| node.id).collect();
    for id in loose {
        if placed.insert(id) {
            let at = Point::new(start.x, bottom.max(start.y + 200.0));
            let Some(node) = flow.node_mut(id) else { continue };
            node.position = at;
            let (height, count) = (node.kind.height(), ways(node));
            bottom = place(flow, id, at, count, &mut placed, &ways).max(at.y + height + 30.0);
        }
    }
}

impl Reader<'_, '_> {
    fn row(&mut self, text: &str, line: usize) -> EventRow {
        let (widget, event) = text.rsplit_once('.').unwrap_or((text, ""));
        let event = event.trim().to_string();
        if widget == OPEN {
            return EventRow { widget: None, event };
        }
        let project = self.words.project;
        let (view, name) = self.words.on_page(widget);
        let Some(names) = project.names.get(&view) else { return EventRow { widget: None, event } };
        let Some(id) = names.iter().find(|(_, known)| to_snake_case(known) == to_snake_case(name)).map(|(id, _)| *id)
        else {
            let elsewhere = project
                .names
                .iter()
                .find(|(_, names)| names.values().any(|known| to_snake_case(known) == to_snake_case(name)));
            let known: Vec<String> = names.values().map(|name| to_snake_case(name)).collect();
            let page = self.words.book.page_word(view);
            let text = match elsewhere {
                Some((page, _)) => {
                    let page = self.words.book.page_word(*page);
                    format!("`{name}` is on the page {page}. Give this flow `page: {page}`")
                }
                None => match closest(name, known.iter().map(String::as_str)) {
                    Some(near) => format!("The page {page} has no widget named `{name}`. Did you mean `{near}`?"),
                    None => format!(
                        "The page {page} has no widget named `{name}`. What sets a flow off is \
                         `name.on_press` and the like, `start`, `called`, `every 5 seconds` or `keys ctrl+s`"
                    ),
                },
            };
            self.troubles.add(line, text);
            return EventRow { widget: None, event };
        };
        let widget = project.views.get(&view).and_then(|view| view.hierarchy.get_widget_by_id(id));
        if widget.is_some_and(|widget| widget.properties.widget_name.trim().is_empty()) {
            let text = format!("Give this widget a `name`: `{name}` can become another one when widgets are added");
            self.troubles.hint(line, text);
        }
        let kind = widget.map(|widget| widget.widget_type);
        let events = widget.map(|widget| {
            crate::logic::parts::events(widget, names, project.types)
                .into_iter()
                .map(|event| event.name.to_string())
                .collect::<Vec<_>>()
        });
        if let Some(events) = events.filter(|events| !events.contains(&event)) {
            let all = kind.map(super::describe::events).unwrap_or_default();
            let with = all.iter().find(|(known, _)| known.name == event).and_then(|(_, with)| with.as_ref());
            let text = match with {
                Some(with) => format!("`{name}` only reports `{event}` with the setting `{with}`"),
                None if events.is_empty() => format!("`{name}` does not report `{event}`, or anything else"),
                None => format!("`{name}` does not report `{event}`. It reports: {}", events.join(", ")),
            };
            self.troubles.note(line, text);
        }
        EventRow { widget: Some((view, id)), event }
    }

    fn trigger(&mut self, text: &str, line: usize) -> Trigger {
        let small = text.trim().to_lowercase();
        match small.as_str() {
            "start" => return Trigger::Start,
            "called" => return Trigger::Called,
            _ => {}
        }
        if let Some(every) = small.strip_prefix("every ") {
            let split = every.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(every.len());
            let (count, unit) = every.split_at(split);
            // `every second` is one of them.
            let count = if count.is_empty() { Ok(1.0) } else { count.parse::<f64>() };
            let unit = match unit.trim() {
                "ms" | "millisecond" | "milliseconds" => 1.0,
                "s" | "second" | "seconds" => 1000.0,
                "min" | "minute" | "minutes" => 60_000.0,
                "h" | "hour" | "hours" => 3_600_000.0,
                _ => 0.0,
            };
            if let Ok(count) = count && unit > 0.0 {
                return Trigger::Timer { interval_ms: (count * unit) as u64 };
            }
            self.troubles.add(line, format!("`{text}` is no time. One is `every 5 seconds` or `every 200 ms`"));
            return Trigger::Called;
        }
        if let Some(rest) = text.trim_start().strip_prefix("keys") {
            let mut keys = Keys::default();
            let mut rest = rest.trim();
            while let Some((held, more)) = rest.split_once('+').filter(|(held, _)| !held.is_empty()) {
                match held.trim().to_lowercase().as_str() {
                    "ctrl" => keys.ctrl = true,
                    "shift" => keys.shift = true,
                    "alt" => keys.alt = true,
                    other => self.troubles.add(line, format!("`{other}` is not ctrl, shift or alt")),
                }
                rest = more;
            }
            keys.key = rest.trim().to_string();
            if keys.named().is_none() && keys.key.chars().count() != 1 {
                let text = format!("There is no key `{}`. There are characters, {}", keys.key, Keys::NAMED.join(", "));
                self.troubles.note(line, text);
            }
            return Trigger::Keys(keys);
        }
        Trigger::Events(vec![self.row(text, line)])
    }

    /// Reads steps, and says where the first of them is.
    fn steps(&mut self, list: &Node, after: Goes) -> Goes {
        let items: Vec<&Node> = match &list.kind {
            Kind::List(items) => items.iter().collect(),
            Kind::Nothing => Vec::new(),
            // One step that is not in a list.
            _ => vec![list],
        };
        let starts: Vec<Goes> = items
            .iter()
            .map(|item| match item.as_text() {
                Some("stop") => Goes::Nowhere,
                _ => match item.get("continue at") {
                    Some(label) => Goes::Label(label.as_text().unwrap_or_default().to_string(), item.line),
                    None => {
                        self.next += 1;
                        Goes::To(self.next - 1)
                    }
                },
            })
            .collect();
        for (at, item) in items.iter().enumerate() {
            let Goes::To(id) = starts[at] else {
                if at + 1 < items.len() {
                    self.troubles.add(items[at + 1].line, "Nothing leads here: the step before it goes elsewhere");
                }
                continue;
            };
            let next = starts.get(at + 1).unwrap_or(&after).clone();
            self.step(id, item, next);
        }
        starts.first().cloned().unwrap_or(after)
    }

    fn value(&mut self, node: &Node) -> Value {
        let Some(text) = node.as_text() else {
            self.troubles.add(node.line, format!("A value was expected here, not {}", node.kind.what()));
            return Value::default();
        };
        self.words.value(text).unwrap_or_else(|problem| {
            self.troubles.add(node.line, problem);
            Value::default()
        })
    }

    fn field(&mut self, node: &Node) -> Option<FieldRef> {
        self.field_named(node.as_text().unwrap_or_default(), node.line)
    }

    fn field_named(&mut self, text: &str, line: usize) -> Option<FieldRef> {
        let text = text.trim().trim_start_matches('=');
        if text == OPEN {
            return None;
        }
        match self.words.field(text) {
            Ok(field) => Some(field),
            Err(problem) => {
                self.troubles.add(line, problem);
                None
            }
        }
    }

    /// Names with values, as a group or as a list of small groups.
    fn pairs<'n>(&mut self, node: Option<&'n Node>) -> Vec<&'n Entry> {
        match node.map(|node| (&node.kind, node)) {
            Some((Kind::Map(entries), _)) => entries.iter().collect(),
            Some((Kind::List(items), _)) => items.iter().flat_map(|item| item.entries()).collect(),
            Some((Kind::Nothing, _)) | None => Vec::new(),
            Some((_, node)) => {
                self.troubles.add(node.line, "Fields with values were expected here, as in `name: Ann`");
                Vec::new()
            }
        }
    }

    fn changes(&mut self, node: Option<&Node>, of: Option<Uuid>) -> Vec<ItemChange> {
        let pairs = self.pairs(node);
        let changes = pairs.into_iter().map(|entry| {
            let field = match (entry.key.as_str(), of) {
                (OPEN, _) => None,
                (name, Some(id)) => match self.words.inside(id, name) {
                    Ok((id, _)) => Some(id),
                    Err(problem) => {
                        self.troubles.add(entry.line, problem);
                        None
                    }
                },
                (name, None) => {
                    self.troubles.note(entry.line, format!("What is in this list has no fields, and no `{name}`"));
                    None
                }
            };
            ItemChange { field, value: self.value(&entry.value) }
        });
        changes.collect()
    }

    fn which(&mut self, item: &Node, list: &Option<FieldRef>) -> Which {
        let of = self.words.item_of(list);
        match (item.get("at"), item.get("where")) {
            (Some(at), None) => Which::At(self.value(at)),
            (None, Some(is)) if is.entries().len() == 1 => {
                let change = self.changes(Some(is), of).remove(0);
                Which::With(change.field, change.value)
            }
            (None, Some(is)) if is.as_text().is_some() => Which::With(None, self.value(is)),
            _ => {
                let text = "Say which one: `at: 0` for a place in the list, or `where: { id: =event.id }`";
                self.troubles.add(item.line, text);
                Which::default()
            }
        }
    }

    fn test(&mut self, node: &Node) -> Test {
        if let Some(left) = node.get("left") {
            let is = node.get("is").and_then(Node::as_text).unwrap_or_default();
            let known = Is::ALL.into_iter().find(|known| known.to_string() == is);
            if known.is_none() {
                self.troubles.add(node.line, format!("`{is}` compares nothing"));
            }
            return Test {
                left: self.value(left),
                is: known.unwrap_or(Is::Equal),
                right: node.get("right").map(|right| self.value(right)).unwrap_or_default(),
            };
        }
        self.words.test(node.as_text().unwrap_or_default()).unwrap_or_else(|problem| {
            self.troubles.add(node.line, problem);
            Test::default()
        })
    }

    fn step(&mut self, id: u64, item: &Node, next: Goes) {
        let line = item.line;
        // `go_to` is as good as `go to`.
        let named = |entry: &&Entry| STEPS.contains(&entry.key.replace('_', " ").as_str());
        let Some(first) = item.entries().iter().find(named) else {
            let word = item.entries().first().map(|entry| entry.key.as_str());
            let word = word.or(item.as_text()).unwrap_or_default().to_string();
            let known = STEPS.join(", ");
            let hint = closest(&word, STEPS).map_or(format!("There are: {known}, stop, continue at"), |near| {
                format!("Did you mean `{near}`?")
            });
            self.troubles.add(line, format!("There is no step `{word}`. {hint}"));
            self.nodes.insert(id, (NodeKind::Set(Vec::new()), line));
            return;
        };
        let kind = first.key.replace('_', " ");
        let known: &[&str] = match kind.as_str() {
            "if" | "if any" | "if all" => &["then", "else"],
            "match" => &["cases"],
            "go to" => &["in"],
            "make" => &["as", "with"],
            "add" => &["to"],
            "change" => &["at", "where", "set", "otherwise"],
            "remove" => &["at", "where", "otherwise"],
            "for each" => &["as", "do"],
            "read" => &["type", "as", "otherwise"],
            _ => &[],
        };
        for entry in item.entries() {
            let word = entry.key.as_str();
            if entry != first && word != "label" && !known.contains(&word) {
                let known = known.iter().copied().chain(["label"]).collect::<Vec<_>>().join(", ");
                self.troubles.add(entry.line, format!("`{kind}` has no `{word}`. It has: {known}"));
            }
        }
        if let Some(label) = item.get("label").and_then(Node::as_text)
            && self.labels.insert(label.to_string(), id).is_some()
        {
            self.troubles.add(line, format!("Two steps have `label: {label}`"));
        }
        let value = &first.value;
        let name = |key: &str| item.get(key).and_then(Node::as_text).unwrap_or_default().to_string();
        let made = |reader: &mut Self, node: &str| {
            let name = name("as");
            if !is_name(&name) || name.contains('.') {
                reader.troubles.note(line, format!("`{node}` needs `as:` and a name for what comes of it"));
            }
            name
        };
        let mut ways = vec![next.clone()];
        let kind = match kind.as_str() {
            "set" => {
                let pairs = self.pairs(Some(value));
                NodeKind::Set(
                    pairs
                        .into_iter()
                        .map(|entry| Change {
                            field: self.field_named(&entry.key, entry.line),
                            value: self.value(&entry.value),
                        })
                        .collect(),
                )
            }
            "if" | "if any" | "if all" => {
                let tests = match &value.kind {
                    Kind::List(tests) => tests.iter().map(|test| self.test(test)).collect(),
                    _ => vec![self.test(value)],
                };
                ways = ["then", "else"]
                    .map(|way| match item.get(way) {
                        Some(steps) => self.steps(steps, next.clone()),
                        None => next.clone(),
                    })
                    .to_vec();
                NodeKind::If { tests, any: kind == "if any" }
            }
            "match" => {
                let on = self.value(value);
                let of = match &on {
                    Value::Field(field) => self.words.project.find(field).and_then(|found| found.ty),
                    _ => None,
                };
                ways.clear();
                let (mut arms, mut rest) = (Vec::new(), next.clone());
                for case in item.get("cases").map(Node::entries).unwrap_or_default() {
                    let steps = self.steps(&case.value, next.clone());
                    if case.key == "otherwise" {
                        rest = steps;
                        continue;
                    }
                    ways.push(steps);
                    arms.push(match &of {
                        Some(FieldType::CustomEnum(id)) => {
                            let def = self.words.types().get_enum(*id);
                            let word = case.key.rsplit("::").next().unwrap_or_default();
                            let variants = def.map(|def| &def.variants[..]).unwrap_or_default();
                            match variants.iter().find(|variant| variant.name == word) {
                                Some(variant) => variant.id.to_string(),
                                None => {
                                    let known: Vec<_> = variants.iter().map(|v| v.name.as_str()).collect();
                                    let text = format!("There is no `{word}` here. There are: {}", known.join(", "));
                                    self.troubles.add(case.line, text);
                                    case.key.clone()
                                }
                            }
                        }
                        _ => case.key.clone(),
                    });
                }
                if arms.is_empty() {
                    self.troubles.note(line, "`match` needs `cases:` with steps for at least one value beside `otherwise`");
                }
                ways.push(rest);
                NodeKind::Match { on, arms }
            }
            "go to" => {
                let page = value.as_text().unwrap_or_default();
                let destination = match self.words.book.page(page) {
                    _ if page == OPEN => None,
                    None => {
                        let text = self.words.book.no_page(page);
                        self.troubles.add(value.line, text);
                        None
                    }
                    Some(page) => match item.get("in") {
                        None => Some(Destination::Page(page)),
                        Some(switcher) => {
                            let (view, name) = self.words.on_page(switcher.as_text().unwrap_or_default());
                            let names = self.words.project.names.get(&view);
                            let widget = names.and_then(|names| {
                                names.iter().find(|(_, known)| to_snake_case(known) == to_snake_case(name))
                            });
                            if widget.is_none() && name != OPEN {
                                let text = format!("There is no page switcher named `{name}`");
                                self.troubles.add(switcher.line, text);
                            }
                            widget.map(|(widget, _)| Destination::Switcher { view, widget: *widget, page })
                        }
                    },
                };
                NodeKind::GoTo(destination)
            }
            "run" => {
                let name = value.as_text().unwrap_or_default();
                let flow = self.words.flows.iter().find(|(_, flow)| flow == name).map(|(id, _)| *id);
                if flow.is_none() && name != OPEN {
                    let near = closest(name, self.words.flows.iter().map(|(_, name)| name.as_str()));
                    let near = near.map(|near| format!(". Did you mean `{near}`?")).unwrap_or_default();
                    self.troubles.add(value.line, format!("There is no flow `{name}`{near}"));
                }
                NodeKind::Run(flow)
            }
            "make" => {
                let word = value.as_text().unwrap_or_default();
                let of = self.words.types().get_struct_by_name(word).map(|def| def.id);
                if of.is_none() && word != OPEN {
                    self.troubles.add(value.line, format!("There is no type `{word}` with fields"));
                }
                NodeKind::Make { of, name: made(self, "make"), fields: self.changes(item.get("with"), of) }
            }
            "add" => {
                let list = item.get("to").and_then(|list| self.field(list));
                if item.get("to").is_none() {
                    self.troubles.add(line, "`add` needs `to:` and a list");
                }
                NodeKind::AddItem { list, value: self.value(value) }
            }
            "change" | "remove" | "for each" => {
                let list = self.field(value);
                match kind.as_str() {
                    "for each" => {
                        let body = match item.get("do") {
                            Some(steps) => self.steps(steps, Goes::Nowhere),
                            None => Goes::Nowhere,
                        };
                        ways.insert(0, body);
                        NodeKind::ForEach { list, name: made(self, "for each") }
                    }
                    "remove" => NodeKind::RemoveItem { which: self.which(item, &list), list },
                    _ => {
                        let of = self.words.item_of(&list);
                        let changes = self.changes(item.get("set"), of);
                        NodeKind::ChangeItem { which: self.which(item, &list), list, changes }
                    }
                }
            }
            "clear" => NodeKind::Clear(self.field(value)),
            "read" => {
                let ty = item.get("type").unwrap_or(item);
                let to = read_type(ty.as_text().unwrap_or_default(), self.words.types());
                let to = to.unwrap_or_else(|problem| {
                    self.troubles.add(ty.line, problem);
                    FieldType::Decimal
                });
                NodeKind::Read { from: self.value(value), to, name: made(self, "read") }
            }
            _ => NodeKind::Rust(value.as_text().unwrap_or_default().to_string()),
        };
        if let Some(steps) = item.get("otherwise").filter(|_| known.contains(&"otherwise")) {
            ways.push(self.steps(steps, next));
        }
        let step = Step { id, kind, position: Point::ORIGIN };
        // A match that covers everything has no way for the rest.
        ways.truncate(ways_out(self.words.project, &step).max(1));
        self.wires.extend(ways.into_iter().enumerate().map(|(way, to)| (id, way, to)));
        self.nodes.insert(id, (step.kind, line));
    }
}

/// The fields of a view by where they come from, for the pages made of types.
pub fn own_field(project: &Project<'_>, view: Uuid, id: Uuid) -> Option<String> {
    let state = project.state(view).iter().find(|state| state.source == FieldSource::Own(id));
    state.map(|state| state.field.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_condition_comes_apart() {
        let at = |text| comparison(text).map(|(at, is, len)| (&text[..at], is, text[at + len..].trim()));
        assert_eq!(at("=a is b"), Some(("=a", Is::Equal, "b")));
        assert_eq!(at("=a is not b"), Some(("=a", Is::Different, "b")));
        assert_eq!(at("=a is more than 5"), Some(("=a", Is::More, "5")));
        assert_eq!(at("=a is empty"), Some(("=a", Is::Empty, "")));
        assert_eq!(at("=f(\"x is y\", b is c) is true"), Some(("=f(\"x is y\", b is c)", Is::Yes, "")));
        assert_eq!(at("=self.a > 5"), None);
        assert_eq!(without_event("event.text.trim() + my_event.x"), "text.trim() + my_event.x");
    }
}
