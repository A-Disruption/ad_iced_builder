//! A flow: what sets it off, and the nodes that follow.
//!
//! Everything is named by its ID, so nothing here has to hear about a new
//! name. Wires say what comes next and nothing else; the values a node works
//! with are chosen on the node.

use crate::enum_builder::FieldType;
use crate::data_structures::types::types::WidgetId;
use iced::Point;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The number of the node that shows what sets the flow off.
pub const TRIGGER: u64 = 0;

/// About how many letters of a formula fit on a line of a node.
const FORMULA_WIDTH: usize = 34;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppFlow {
    pub id: Uuid,
    /// The method the flow becomes is called after this.
    pub name: String,
    pub enabled: bool,
    pub trigger: Trigger,
    /// The view it is about, where its trigger does not say and that is not
    /// the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Uuid>,
    #[serde(with = "crate::persistence::serde_iced::point")]
    pub trigger_position: Point,
    /// In the order they are drawn.
    pub nodes: Vec<Node>,
    pub wires: Vec<Wire>,
    #[serde(with = "crate::persistence::serde_iced::point")]
    pub camera: Point,
    pub zoom: f32,
}

/// What sets a flow off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Trigger {
    /// Something widgets report. Each has a way out of its own.
    Events(Vec<EventRow>),
    Timer { interval_ms: u64 },
    Keys(Keys),
    /// The application starts.
    Start,
    /// Another flow runs it.
    Called,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRow {
    pub widget: Option<(Uuid, WidgetId)>,
    /// By its name in `logic::parts`.
    pub event: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Keys {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u64,
    pub kind: NodeKind,
    #[serde(with = "crate::persistence::serde_iced::point")]
    pub position: Point,
}

/// What follows one of a node's ways out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Wire {
    pub from: u64,
    pub way: usize,
    pub to: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeKind {
    /// Gives fields new values, one after the other.
    Set(Vec<Change>),
    /// Goes one of two ways.
    If { tests: Vec<Test>, any: bool },
    /// Goes a way for each value something can have.
    Match { on: Value, arms: Vec<String> },
    GoTo(Option<Destination>),
    /// Runs another flow, then goes on.
    Run(Option<Uuid>),
    /// Makes a struct for the nodes after it to use by its name.
    Make { of: Option<Uuid>, name: String, fields: Vec<ItemChange> },
    AddItem { list: Option<FieldRef>, value: Value },
    /// Goes on one way if the item was there, and another if it was not. So
    /// does the next.
    ChangeItem { list: Option<FieldRef>, which: Which, changes: Vec<ItemChange> },
    RemoveItem { list: Option<FieldRef>, which: Which },
    /// Goes one way with each item, and the other afterwards.
    ForEach { list: Option<FieldRef>, name: String },
    Clear(Option<FieldRef>),
    /// Reads a number or a date in a text, and goes another way if it has
    /// none.
    Read { from: Value, to: FieldType, name: String },
    /// Rust, for what the others cannot do. `self` is the view the flow is
    /// about.
    Rust(String),
}

/// A new value for a field of a struct, or for all of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemChange {
    pub field: Option<Uuid>,
    pub value: Value,
}

/// Which item of a list is meant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Which {
    /// The one at this place, counted from 0.
    At(Value),
    /// The first one whose field, or all of which, is this.
    With(Option<Uuid>, Value),
}

impl Default for Which {
    fn default() -> Self {
        Self::At(Value::default())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub field: Option<FieldRef>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Test {
    pub left: Value,
    pub is: Is,
    pub right: Value,
}

impl Default for Test {
    fn default() -> Self {
        Self { left: Value::default(), is: Is::Equal, right: Value::default() }
    }
}

/// Where a value comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    /// Typed in, and read as whatever type is called for.
    Typed(String),
    /// What the field that is set is not now: true for false, and the other
    /// way round.
    Opposite,
    /// A variant of an enum.
    Variant(Uuid),
    Field(FieldRef),
    /// Something the event brought along.
    Event(String),
    /// Rust.
    Formula(String),
}

impl Default for Value {
    fn default() -> Self {
        Self::Typed(String::new())
    }
}

/// A field of a view's state, or one inside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FieldRef {
    pub view: Uuid,
    pub source: FieldSource,
    /// The fields of structs to go through from there.
    pub path: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FieldSource {
    /// One the user made.
    Own(Uuid),
    /// One a widget brings along, by what comes after the widget's name.
    Widget(WidgetId, String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Destination {
    /// The whole window shows this view.
    Page(Uuid),
    /// A page switcher shows one of its pages.
    Switcher { view: Uuid, widget: WidgetId, page: Uuid },
}

/// How two values are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Is {
    Equal,
    Different,
    Less,
    More,
    AtMost,
    AtLeast,
    Containing,
    StartingWith,
    EndingWith,
    Empty,
    Filled,
    Yes,
    No,
    Email,
}

impl Is {
    pub const ALL: [Self; 14] = [
        Self::Equal,
        Self::Different,
        Self::Less,
        Self::More,
        Self::AtMost,
        Self::AtLeast,
        Self::Containing,
        Self::StartingWith,
        Self::EndingWith,
        Self::Empty,
        Self::Filled,
        Self::Yes,
        Self::No,
        Self::Email,
    ];

    /// Whether it takes something to compare with.
    pub fn compares(self) -> bool {
        !matches!(self, Self::Empty | Self::Filled | Self::Yes | Self::No | Self::Email)
    }
}

impl std::fmt::Display for Is {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Equal => "is",
            Self::Different => "is not",
            Self::Less => "is less than",
            Self::More => "is more than",
            Self::AtMost => "is at most",
            Self::AtLeast => "is at least",
            Self::Containing => "contains",
            Self::StartingWith => "starts with",
            Self::EndingWith => "ends with",
            Self::Empty => "is empty",
            Self::Filled => "is not empty",
            Self::Yes => "is true",
            Self::No => "is false",
            Self::Email => "is an email address",
        })
    }
}

impl Keys {
    /// The keys that are not characters, by iced's names for them.
    pub const NAMED: [&str; 27] = [
        "Enter", "Escape", "Tab", "Space", "Backspace", "Delete", "Insert", "Home", "End",
        "PageUp", "PageDown", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "F1", "F2", "F3",
        "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];

    /// The key's name, if it is not a character.
    pub fn named(&self) -> Option<&'static str> {
        let key = self.key.trim();
        Self::NAMED.into_iter().find(|name| name.eq_ignore_ascii_case(key))
    }

    /// Whether these are the keys that were pressed.
    pub fn are(&self, key: &iced::keyboard::Key, modifiers: iced::keyboard::Modifiers) -> bool {
        let is_key = match key {
            iced::keyboard::Key::Named(named) => self.named() == Some(&format!("{named:?}")),
            iced::keyboard::Key::Character(character) => {
                !self.key.trim().is_empty() && character.eq_ignore_ascii_case(self.key.trim())
            }
            iced::keyboard::Key::Unidentified => false,
        };
        is_key
            && (modifiers.control(), modifiers.shift(), modifiers.alt())
                == (self.ctrl, self.shift, self.alt)
    }
}

impl NodeKind {
    /// One of each, as they are when they are added.
    pub fn all() -> Vec<Self> {
        vec![
            Self::Set(vec![Change::default()]),
            Self::If { tests: vec![Test::default()], any: false },
            Self::Match { on: Value::default(), arms: Vec::new() },
            Self::GoTo(None),
            Self::Run(None),
            Self::Make { of: None, name: "new_item".to_string(), fields: Vec::new() },
            Self::AddItem { list: None, value: Value::default() },
            Self::ChangeItem {
                list: None,
                which: Which::default(),
                changes: vec![ItemChange::default()],
            },
            Self::RemoveItem { list: None, which: Which::default() },
            Self::ForEach { list: None, name: "item".to_string() },
            Self::Clear(None),
            Self::Read {
                from: Value::default(),
                to: FieldType::Decimal,
                name: "value".to_string(),
            },
            Self::Rust(String::new()),
        ]
    }

    /// About how tall it is drawn.
    pub fn height(&self) -> f32 {
        let rows = match self {
            Self::Set(changes) => 2 + 2 * changes.len(),
            Self::If { tests, .. } => 3 + 4 * tests.len(),
            Self::Match { arms, .. } => 3 + arms.len(),
            Self::GoTo(_) | Self::Run(_) | Self::Clear(_) => 1,
            Self::Make { fields, .. } => 3 + 2 * fields.len(),
            Self::AddItem { .. } => 2,
            Self::ChangeItem { changes, .. } => 6 + 2 * changes.len(),
            Self::RemoveItem { .. } | Self::Read { .. } => 5,
            Self::ForEach { .. } => 4,
            Self::Rust(code) => 1 + code.lines().count().max(4),
        };
        // A formula has a place of its own under where it is chosen.
        let formulas = crate::logic::flows::values_of(self).into_iter().filter_map(|value| match value {
            Value::Formula(code) => Some(code),
            _ => None,
        });
        let lines = |code: &str| {
            code.lines().map(|line| line.chars().count().div_ceil(FORMULA_WIDTH).max(1)).sum::<usize>().max(1)
        };
        let formulas: f32 = formulas.map(|code| 12.0 + 17.0 * lines(code) as f32).sum();
        48.0 + 27.0 * rows as f32 + formulas
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Set(_) => "Set state",
            Self::If { .. } => "If",
            Self::Match { .. } => "Match",
            Self::GoTo(_) => "Go to page",
            Self::Run(_) => "Run flow",
            Self::Make { .. } => "Make",
            Self::AddItem { .. } => "Add to list",
            Self::ChangeItem { .. } => "Change item",
            Self::RemoveItem { .. } => "Remove item",
            Self::ForEach { .. } => "For each",
            Self::Clear(_) => "Clear",
            Self::Read { .. } => "Read text",
            Self::Rust(_) => "Rust",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::Set(_) => "Give fields new values",
            Self::If { .. } => "Choose between two ways on",
            Self::Match { .. } => "A way on for each value",
            Self::GoTo(_) => "Show another page",
            Self::Run(_) => "Do what another flow does",
            Self::Make { .. } => "Fill in a new struct",
            Self::AddItem { .. } => "Put something at the end of a list",
            Self::ChangeItem { .. } => "Give an item of a list new values",
            Self::RemoveItem { .. } => "Take an item out of a list",
            Self::ForEach { .. } => "Do something with every item of a list",
            Self::Clear(_) => "Empty a list, a text or another field",
            Self::Read { .. } => "Find the number or date in a text",
            Self::Rust(_) => "Write what the other nodes cannot do",
        }
    }
}

impl Trigger {
    pub fn all() -> Vec<Self> {
        vec![
            Self::Events(vec![EventRow::default()]),
            Self::Timer { interval_ms: 1000 },
            Self::Keys(Keys::default()),
            Self::Start,
            Self::Called,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Events(_) => "When a widget",
            Self::Timer { .. } => "Every so often",
            Self::Keys(_) => "On a shortcut",
            Self::Start => "When it starts",
            Self::Called => "When run by a flow",
        }
    }

    /// How many ways out it has.
    pub fn ways(&self) -> usize {
        match self {
            Self::Events(rows) => rows.len(),
            _ => 1,
        }
    }
}

impl std::fmt::Display for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl Default for EventRow {
    fn default() -> Self {
        Self { widget: None, event: "on_press".to_string() }
    }
}

impl AppFlow {
    pub fn new(name: impl Into<String>, trigger: Trigger) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            enabled: true,
            trigger,
            page: None,
            trigger_position: Point::new(60.0, 80.0),
            nodes: Vec::new(),
            wires: Vec::new(),
            camera: Point::ORIGIN,
            zoom: 1.0,
        }
    }

    pub fn node(&self, id: u64) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn node_mut(&mut self, id: u64) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|node| node.id == id)
    }

    /// Adds a node and returns its number.
    pub fn add(&mut self, kind: NodeKind, position: Point) -> u64 {
        let id = self.nodes.iter().map(|node| node.id).max().unwrap_or(TRIGGER) + 1;
        self.nodes.push(Node { id, kind, position });
        id
    }

    /// Adds a node after a way out of another, beside it.
    pub fn then(&mut self, from: u64, way: usize, kind: NodeKind) -> u64 {
        let beside = self.node(from).map_or(self.trigger_position, |node| node.position);
        // Below what follows the other ways.
        let others = self.wires.iter().filter(|wire| wire.from == from && wire.way != way);
        let above = others.filter_map(|wire| self.node(wire.to));
        let y = above
            .map(|node| node.position.y + node.kind.height() + 30.0)
            .fold(beside.y + way as f32 * 60.0, f32::max);
        let id = self.add(kind, Point::new(beside.x + 380.0, y));
        self.connect(Wire { from, way, to: id });
        id
    }

    /// Draws a wire. One way out leads to one place.
    pub fn connect(&mut self, wire: Wire) {
        self.wires.retain(|other| (other.from, other.way) != (wire.from, wire.way));
        self.wires.push(wire);
    }

    pub fn next(&self, from: u64, way: usize) -> Option<u64> {
        self.wires.iter().find(|wire| (wire.from, wire.way) == (from, way)).map(|wire| wire.to)
    }

    /// Closes the gap a way out leaves behind.
    pub fn without_way(&mut self, from: u64, way: usize) {
        self.wires.retain(|wire| (wire.from, wire.way) != (from, way));
        for wire in &mut self.wires {
            if wire.from == from && wire.way > way {
                wire.way -= 1;
            }
        }
    }

    pub fn remove(&mut self, ids: &[u64]) {
        self.nodes.retain(|node| !ids.contains(&node.id));
        self.wires.retain(|wire| {
            !ids.contains(&wire.to) && (wire.from == TRIGGER || !ids.contains(&wire.from))
        });
    }
}

/// Flows as they were saved. One from before they were rebuilt cannot be read
/// and is left out.
pub fn saved<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<AppFlow>, D::Error> {
    let saved = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(saved.into_iter().filter_map(|flow| serde_json::from_value(flow).ok()).collect())
}
