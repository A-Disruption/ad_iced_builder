//! A project as text that people and AIs can read and write.
//!
//! It says only what is not as it would be anyway, and calls everything by
//! its name. The IDs behind the names, which let a renamed field keep its
//! rows, are at the end under `builder`, with the rest of what only the
//! editor needs. A name without one there gets an ID that follows from it.

pub mod describe;
pub mod flows;
pub mod tree;
pub mod used;
pub mod widgets;

#[cfg(test)]
pub mod tests;

use crate::action_system::custom_state::CustomStateField;
use crate::action_system::flow::AppFlow;
use crate::code_gen_version_two::builder::to_snake_case;
use crate::data_structures::types::types::{AppView, WidgetId, WindowConfig};
use crate::design_system::{Design, DesignSystem};
use crate::enum_builder::{
    EnumDef, EnumVariant, FieldDef, FieldType, StructDef, TableDef, TypeId, TypeSystem, validate_field_name,
    validate_type_name,
};
use crate::logic::flows::ways_out;
use crate::logic::project::Project;
use crate::persistence::{FORMAT_VERSION, ProjectData, ProjectDataRef};
use crate::views::theme_and_stylefn_builder::CustomThemes;
use iced::Point;
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tree::{Kind, Node, Trouble, closest};
use uuid::Uuid;
use widgets::{from_node, to_node};

/// What is wrong with a file, as it is being read.
#[derive(Default)]
pub struct Troubles {
    /// What keeps it from being opened.
    errors: Vec<Trouble>,
    /// What opens all the same, because the editor can leave it like that.
    notes: Vec<Trouble>,
    /// What may not be as it was meant.
    hints: Vec<Trouble>,
}

impl Troubles {
    pub fn add(&mut self, line: usize, text: impl Into<String>) {
        self.errors.push(Trouble { line, text: text.into() });
    }

    pub fn note(&mut self, line: usize, text: impl Into<String>) {
        self.notes.push(Trouble { line, text: text.into() });
    }

    pub fn hint(&mut self, line: usize, text: impl Into<String>) {
        self.hints.push(Trouble { line, text: text.into() });
    }

    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

/// The names of what widgets and flows refer to.
pub struct Book<'a> {
    pub types: &'a TypeSystem,
    pub pages: &'a [(Uuid, String)],
    pub design: &'a Design,
    /// The styles the person made.
    pub styles: &'a CustomThemes,
}

impl Book<'_> {
    pub fn page_word(&self, id: Uuid) -> String {
        self.pages.iter().find(|(page, _)| *page == id).map_or("?".to_string(), |(_, name)| name.clone())
    }

    pub fn page(&self, name: &str) -> Option<Uuid> {
        self.pages.iter().find(|(_, page)| page == name).map(|(id, _)| *id)
    }

    pub fn no_page(&self, name: &str) -> String {
        let names = self.pages.iter().map(|(_, name)| name.as_str());
        format!("There is no page `{name}`. There are: {}", names.collect::<Vec<_>>().join(", "))
    }

    /// A setting that refers to something, by name. `None` if it does not.
    fn refer(&self, key: &str, value: &Json) -> Option<Node> {
        let id = |value: &Json| Uuid::parse_str(value.as_str()?).ok();
        let of = |value: &Json| {
            let id = id(value)?;
            let def = self.types.get_enum(id).map(|def| &def.name);
            def.or(self.types.get_struct(id).map(|def| &def.name)).cloned()
        };
        let node = |word: Option<String>| word.map_or(Node::plain("none"), Node::text);
        let page = |value: &Json| id(value).filter(|id| self.pages.iter().any(|(page, _)| page == id));
        Some(match key {
            "referenced_view_id" => {
                page(value).map_or(Node::nothing(), |id| Node::text(self.page_word(id)))
            }
            "extra_view_ids" => {
                let pages = value.as_array()?.iter().filter_map(page);
                Node::list(pages.map(|id| Node::text(self.page_word(id))).collect())
            }
            "referenced_enum" | "picklist_linked" | "table_referenced_struct"
            | "data_table_referenced_struct" => node(of(value)),
            _ => return None,
        })
    }

    fn find(&self, key: &str, node: &Node) -> Option<Result<Json, String>> {
        let text = node.as_text();
        let page = |text: &str| self.page(text).map(|id| json!(id)).ok_or_else(|| self.no_page(text));
        let none = matches!(text, Some("" | "none"));
        Some(match key {
            "referenced_view_id" if none => Ok(Json::Null),
            "referenced_view_id" => page(text.unwrap_or_default()),
            "extra_view_ids" => match &node.kind {
                Kind::List(pages) => pages.iter().map(|item| page(item.as_text().unwrap_or_default())).collect(),
                _ => Err("This is a list of pages".to_string()),
            },
            "referenced_enum" if none => Ok(Json::Null),
            "referenced_enum" => {
                let def = self.types.enums.values().find(|def| Some(def.name.as_str()) == text);
                let word = text.unwrap_or_default();
                def.map(|def| json!(def.id)).ok_or(format!("There is no type `{word}` with variants"))
            }
            "picklist_linked" | "table_referenced_struct" | "data_table_referenced_struct" => {
                let word = text.unwrap_or_default();
                match self.types.get_struct_by_name(word) {
                    _ if none => Ok(Json::Null),
                    Some(def) => Ok(json!(def.id)),
                    None => Err(format!("There is no type `{word}` with fields")),
                }
            }
            _ => return None,
        })
    }
}

/// The IDs behind the names.
#[derive(Default)]
struct Ids {
    listed: BTreeMap<String, Uuid>,
    taken: BTreeSet<Uuid>,
}

impl Ids {
    /// The ID that follows from a name.
    fn derived(path: &str, again: u64) -> Uuid {
        // FNV-1a, which will be the same tomorrow and on any computer.
        let hash = |seed: u64| {
            path.bytes().fold(0xcbf2_9ce4_8422_2325 ^ seed, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
        };
        let (high, low) = (hash(again.wrapping_mul(2)), hash(again.wrapping_mul(2) + 1).rotate_left(32));
        let bytes = (u128::from(high) << 64 | u128::from(low)).to_be_bytes();
        uuid::Builder::from_random_bytes(bytes).into_uuid()
    }

    /// The ID of what is called this, and was called something else before.
    fn of(&mut self, path: &str, before: Option<&str>) -> Uuid {
        let listed = before.and_then(|before| self.listed.get(before)).or(self.listed.get(path)).copied();
        let reserved: BTreeSet<Uuid> = self.listed.values().copied().collect();
        let first = Self::derived(before.unwrap_or(path), 0);
        let id = listed.unwrap_or(first);
        let free = |id: &Uuid, taken: &BTreeSet<Uuid>| !taken.contains(id);
        let id = match free(&id, &self.taken) && (listed.is_some() || !reserved.contains(&id)) {
            true => id,
            false => (1..)
                .map(|again| Self::derived(path, again))
                .find(|id| free(id, &self.taken) && !reserved.contains(id))
                .expect("there is always another"),
        };
        self.taken.insert(id);
        id
    }

    /// Notes an ID that does not follow from its name.
    fn note(&mut self, path: String, id: Uuid) {
        let plain = Self::derived(&path, 0) == id && !self.taken.contains(&id);
        self.taken.insert(id);
        if !plain {
            self.listed.insert(path, id);
        }
    }
}

/// Where in the file the parts of a project are.
#[derive(Debug, Default)]
pub struct Lines {
    pub pages: HashMap<Uuid, usize>,
    pub flows: HashMap<Uuid, usize>,
    pub steps: HashMap<(Uuid, u64), usize>,
    pub widgets: HashMap<(Uuid, WidgetId), usize>,
    pub state: HashMap<(Uuid, String), usize>,
    /// Every text on a page.
    pub texts: Vec<(Uuid, String, usize)>,
}

pub struct Read {
    pub data: ProjectData,
    pub lines: Lines,
    /// What is wrong with it, though it opens.
    pub notes: Vec<Trouble>,
    pub hints: Vec<Trouble>,
}

/// Names of which none is there twice.
fn apart<'n>(names: impl Iterator<Item = (Uuid, &'n str)>, between: &str) -> Vec<(Uuid, String)> {
    let mut all: Vec<(Uuid, String)> = Vec::new();
    for (id, name) in names {
        let name = std::iter::once(name.to_string())
            .chain((2..).map(|number| format!("{name}{between}{number}")))
            .find(|name| !all.iter().any(|(_, other)| other == name))
            .expect("there is always another number");
        all.push((id, name));
    }
    all
}

// ─── Writing ─────────────────────────────────────────────────────────────────

fn as_json(value: impl serde::Serialize) -> Json {
    serde_json::to_value(value).unwrap_or_default()
}

/// What one value has that another does not.
fn beyond(value: &Json, start: &Json) -> Option<Json> {
    if value == start {
        return None;
    }
    match (value, start) {
        (Json::Object(value), Json::Object(start)) => {
            let changed = value.iter().filter_map(|(key, value)| {
                let start = start.get(key).unwrap_or(&Json::Null);
                Some((key.clone(), beyond(value, start)?))
            });
            Some(Json::Object(changed.collect()))
        }
        _ => Some(value.clone()),
    }
}

/// Puts back what [`beyond`] left out.
fn onto(start: &Json, node: &Node) -> Json {
    match (start, &node.kind) {
        (Json::Object(start), Kind::Map(entries)) => {
            let mut all = start.clone();
            for entry in entries {
                let there = start.get(&entry.key).unwrap_or(&Json::Null);
                all.insert(entry.key.clone(), onto(there, &entry.value));
            }
            Json::Object(all)
        }
        _ => from_node(node, start),
    }
}

const SYSTEMS: [&str; 2] = ["iced", "moonveil"];

fn write_design(design: &Design) -> Option<Node> {
    let (now, start) = (as_json(design), as_json(Design::default()));
    let mut out = Node::map();
    if design.system != DesignSystem::default() {
        out.put("system", Node::text(design.system));
    }
    for system in SYSTEMS {
        let (now, start) = (&now[system], &start[system]);
        let mut changed = Node::map();
        for part in ["spacing", "text"] {
            if now[part] != start[part] {
                changed.put(part, to_node(&now[part]));
            }
        }
        if now["roles"] != start["roles"] {
            // One that is as it always was needs only its name.
            let known = start["roles"].as_array().cloned().unwrap_or_default();
            let roles = now["roles"].as_array().into_iter().flatten().map(|role| match known.contains(role) {
                true => to_node(&role["id"]),
                false => to_node(role),
            });
            changed.put("roles", Node::list(roles.collect()));
        }
        if !changed.is_empty() {
            out.put(system, changed);
        }
    }
    if let Some(theme) = beyond(&now["moon_theme"], &start["moon_theme"]) {
        out.put("moon_theme", to_node(&theme));
    }
    (!out.is_empty()).then_some(out)
}

fn read_design(node: Option<&Node>, troubles: &mut Troubles) -> Design {
    let Some(node) = node.filter(|node| !node.is_empty()) else { return Design::default() };
    let start = as_json(Design::default());
    let mut now = start.clone();
    // `design: Moonveil` can only mean one thing.
    let short = node.as_text().map(|_| Node::map().with("system", node.clone()));
    for entry in short.as_ref().unwrap_or(node).entries() {
        let value = &entry.value;
        match entry.key.as_str() {
            "system" => {
                let word = value.as_text().unwrap_or_default();
                match DesignSystem::ALL.iter().find(|system| system.to_string().eq_ignore_ascii_case(word)) {
                    Some(system) => now["system"] = as_json(system),
                    None => troubles.add(value.line, format!("There is no design system `{word}`. There are two: Iced and Moonveil")),
                }
            }
            "moon_theme" => now["moon_theme"] = onto(&start["moon_theme"], value),
            system if SYSTEMS.contains(&system) => {
                for part in value.entries() {
                    let start = &start[system][&part.key];
                    match part.key.as_str() {
                        "spacing" | "text" => {
                            // A step that is not there any more is not added back.
                            now[system][&part.key] = from_node(&part.value, start);
                        }
                        "roles" => {
                            let known = start.as_array().cloned().unwrap_or_default();
                            let Kind::List(roles) = &part.value.kind else {
                                troubles.add(part.line, "`roles` is a list");
                                continue;
                            };
                            let roles = roles.iter().map(|role| match role.as_text() {
                                Some(id) => known.iter().find(|role| role["id"] == id).cloned().unwrap_or_else(|| {
                                    troubles.add(role.line, format!("There is no role `{id}` to begin with"));
                                    Json::Null
                                }),
                                None => {
                                    let mut role = from_node(role, &Json::Null);
                                    if role.get("values").is_none() {
                                        role["values"] = json!({});
                                    }
                                    role
                                }
                            });
                            let roles: Vec<Json> = roles.filter(|role| !role.is_null()).collect();
                            now[system]["roles"] = json!(roles);
                        }
                        other => troubles.add(part.line, format!("A design system has no `{other}`. It has: spacing, text, roles")),
                    }
                }
            }
            other => troubles.add(entry.line, format!("The design has no `{other}`. It has: system, iced, moonveil, moon_theme")),
        }
    }
    serde_json::from_value(now).unwrap_or_else(|error| {
        troubles.add(node.line, format!("This design does not work: {error}"));
        Design::default()
    })
}

/// A window's settings by the names they have in the text.
const WINDOW_PAGES: [(&str, &str); 2] = [("title_bar_view_id", "title_bar"), ("assigned_view_id", "shows")];

fn write_window(window: &WindowConfig, book: &Book<'_>) -> Option<Node> {
    let beyond = beyond(&as_json(window), &as_json(WindowConfig::visualizer()))?;
    let mut out = Node::map();
    for (key, value) in beyond.as_object()? {
        match WINDOW_PAGES.iter().find(|(long, _)| long == key) {
            Some((_, word)) => {
                if let Some(id) = value.as_str().and_then(|id| Uuid::parse_str(id).ok()) {
                    out.put(*word, Node::text(book.page_word(id)));
                }
            }
            None => out.put(key.strip_prefix("draft_").unwrap_or(key), to_node(value)),
        }
    }
    (!out.is_empty()).then_some(out)
}

fn read_window(node: &Node, book: &Book<'_>, troubles: &mut Troubles) -> Option<WindowConfig> {
    let mut now = as_json(WindowConfig::visualizer());
    for entry in node.entries() {
        let key = entry.key.as_str();
        let draft = format!("draft_{key}");
        if let Some((long, _)) = WINDOW_PAGES.iter().find(|(_, word)| *word == key) {
            let name = entry.value.as_text().unwrap_or_default();
            match book.page(name) {
                Some(page) => now[*long] = json!(page),
                None => troubles.add(entry.line, book.no_page(name)),
            }
        } else if now.get(&draft).is_some() {
            now[&draft] = json!(entry.value.as_text().unwrap_or_default());
        } else if let Some(start) = now.get(key).cloned() {
            now[key] = onto(&start, &entry.value);
        } else {
            let known = now.as_object().into_iter().flat_map(|all| all.keys());
            let known: Vec<_> = known.map(|key| key.trim_start_matches("draft_")).collect();
            troubles.add(entry.line, format!("A window has no `{key}`. It has: {}", known.join(", ")));
        }
    }
    serde_json::from_value(now)
        .map_err(|error| troubles.add(node.line, format!("This window does not work: {error}")))
        .ok()
}

fn write_fields(fields: &[FieldDef], types: &TypeSystem) -> Node {
    fields.iter().fold(Node::map(), |out, field| {
        out.with(&field.name, Node::text(flows::type_word(&field.field_type, types)))
    })
}

fn write_types(types: &TypeSystem, ids: &mut Ids) -> Node {
    let mut out = Node::map();
    for def in types.all_structs() {
        ids.note(def.name.clone(), def.id);
        let mut node = Node::map();
        if let Some(table) = &def.table {
            let name = |id: Uuid| def.fields.iter().find(|field| field.id == id).map(|field| &field.name);
            if let Some(key) = name(table.key) {
                node.put("key", Node::text(key));
            }
            if let Some(shown) = table.shown.and_then(name) {
                node.put("shown", Node::text(shown));
            }
        }
        def.fields.iter().for_each(|field| ids.note(format!("{}.{}", def.name, field.name), field.id));
        node.put("fields", write_fields(&def.fields, types));
        out.put(&def.name, node);
    }
    for def in types.all_enums() {
        ids.note(def.name.clone(), def.id);
        let variants = def.variants.iter().map(|variant| {
            let path = format!("{}.{}", def.name, variant.name);
            for field in &variant.fields {
                ids.note(format!("{path}.{}", field.name), field.id);
            }
            ids.note(path, variant.id);
            match variant.fields.is_empty() {
                true => Node::text(&variant.name),
                false => Node::map().with(&variant.name, write_fields(&variant.fields, types)),
            }
        });
        let variants = Node::list(variants.collect());
        out.put(&def.name, Node::map().with("variants", variants));
    }
    out
}

/// Writes a project down.
pub fn write(data: &ProjectDataRef<'_>) -> String {
    let mut ids = Ids::default();
    let mut out = Node::map().with("app", Node::text(data.app_name));
    if data.theme_name != "Dark" {
        out.put("theme", Node::text(data.theme_name));
    }
    if let Some(design) = write_design(data.design) {
        out.put("design", design);
    }
    let styles = as_json(data.custom_styles.styles);
    let styles: Map<String, Json> = styles
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, styles)| styles.as_object().is_some_and(|styles| !styles.is_empty()))
        .map(|(kind, styles)| (kind.clone(), styles.clone()))
        .collect();
    if !styles.is_empty() {
        out.put("styles", to_node(&Json::Object(styles)));
    }

    let mut views: Vec<&AppView> = data.views.values().collect();
    views.sort_by_key(|view| view.order);
    let pages = apart(views.iter().map(|view| (view.id, view.name.as_str())), " ");
    let flow_names = apart(data.flows.iter().map(|flow| (flow.id, flow.name.as_str())), " ");
    let styles = CustomThemes::new(&iced::Theme::Dark);
    let book = Book { types: data.type_system, pages: &pages, design: data.design, styles: &styles };
    let project = Project::new(data.views, data.type_system, data.flows, None);

    if let Some(window) = data.window.and_then(|window| write_window(window, &book)) {
        out.put("window", window);
    }
    if !data.exports_starting {
        out.put("export_starting_rows", Node::plain(false));
    }
    let types = write_types(data.type_system, &mut ids);
    if !types.is_empty() {
        out.put("types", types);
    }

    let mut all = Node::map();
    let mut made = Map::new();
    for (view, (_, name)) in views.iter().zip(&pages) {
        ids.note(format!("page {name}"), view.id);
        let mut page = Node::map();
        if view.is_main {
            page.put("main", Node::plain(true));
        }
        if view._is_component {
            page.put("component", Node::plain(true));
        }
        let state = write_state(view, name, data.type_system, &mut ids);
        if !state.is_empty() {
            page.put("state", state);
        }
        let fields = view.made_from.as_ref().and_then(|from| {
            let mut json = as_json(from);
            let widget = serde_json::from_value(json.as_object_mut()?.remove("fields")?).ok()?;
            let of = data.type_system.get_struct(from.struct_id)?.name.clone();
            made.insert(name.clone(), json);
            Some((widget, of))
        });
        // A name given on the state page counts like one given to the widget.
        let named = with_names(view);
        page.put("layout", widgets::write_tree(named.as_ref().unwrap_or(view.hierarchy.root()), &book, fields));
        all.put(name, page);
    }
    out.put("pages", all);

    let mut all = Node::map();
    let (mut positions, mut cameras) = (Node::map(), Node::map());
    for (flow, (_, name)) in data.flows.iter().zip(&flow_names) {
        ids.note(format!("flow {name}"), flow.id);
        let (mut node, order) = flows::write(flow, &project, &book, &flow_names);
        if let Kind::Map(entries) = &mut node.kind {
            entries.retain(|entry| entry.key != "do" || !entry.value.is_empty());
        }
        all.put(name, node);

        let mut usual: AppFlow = flow.clone();
        usual.trigger_position = AppFlow::new("", flow.trigger.clone()).trigger_position;
        flows::arrange(&mut usual, |step| ways_out(&project, step));
        if usual != *flow {
            let at = |point: Point| format!("{} {}", point.x, point.y);
            let steps = order.iter().filter_map(|id| flow.node(*id)).map(|step| at(step.position));
            let all: Vec<_> = std::iter::once(at(flow.trigger_position)).chain(steps).collect();
            positions.put(name, Node::text(all.join(", ")));
        }
        if flow.camera != Point::ORIGIN || flow.zoom != 1.0 {
            cameras.put(name, Node::text(format!("{} {} {}", flow.camera.x, flow.camera.y, flow.zoom)));
        }
    }
    if !all.is_empty() {
        out.put("flows", all);
    }

    let mut builder = Node::map().with("format", Node::plain(FORMAT_VERSION));
    if data.views.contains_key(&data.selected_view_id) && project.main != Some(data.selected_view_id) {
        builder.put("open", Node::text(book.page_word(data.selected_view_id)));
    }
    let listed = ids.listed.iter().fold(Node::map(), |out, (path, id)| out.with(path, Node::text(id)));
    let layout = as_json(data.schema_layout);
    let exported = as_json(data.exported);
    for (key, node) in [
        ("ids", listed),
        ("positions", positions),
        ("cameras", cameras),
        ("made_from", to_node(&Json::Object(made))),
        (
            "tables",
            beyond(&layout, &as_json(crate::schema::Layout::default())).map_or(Node::nothing(), |new| to_node(&new)),
        ),
        (
            "exported",
            match data.exported.updates.is_empty() {
                true => Node::nothing(),
                false => to_node(&exported),
            },
        ),
    ] {
        if !node.is_empty() {
            builder.put(key, node);
        }
    }
    out.put("builder", builder);

    let text = tree::write(&out);
    // What follows is not for reading.
    text.replacen("\nbuilder:\n", "\n# Kept by the builder: leave this part as it is.\nbuilder:\n", 1)
}

/// The tree with the names given to its state, if any were.
fn with_names(view: &AppView) -> Option<crate::data_structures::types::types::Widget> {
    if view.widget_state_names.values().all(|name| name.trim().is_empty()) {
        return None;
    }
    fn rename(widget: &mut crate::data_structures::types::types::Widget, names: &HashMap<u64, String>) {
        if let Some(name) = names.get(&(widget.id.0 as u64)).filter(|name| !name.trim().is_empty()) {
            widget.properties.widget_name = name.clone();
        }
        widget.children.iter_mut().for_each(|child| rename(child, names));
    }
    let mut copy = serde_json::from_value(as_json(view.hierarchy.root())).ok()?;
    rename(&mut copy, &view.widget_state_names);
    Some(copy)
}

fn write_state(view: &AppView, page: &str, types: &TypeSystem, ids: &mut Ids) -> Node {
    let names = apart(view.custom_state.iter().map(|field| (field.id, field.name.as_str())), "_");
    let mut out = Node::map();
    for (field, (_, name)) in view.custom_state.iter().zip(names) {
        ids.note(format!("page {page}.{name}"), field.id);
        let ty = Node::text(flows::type_word(&field.field_type, types));
        let starts = field.default_expr.trim();
        let mut more = Node::map();
        if !starts.is_empty() && starts != field.field_type.default_value(types) {
            more.put("starts", Node::text(starts));
        }
        if field.kept {
            more.put("kept", Node::plain(true));
        }
        if field.display_name != field.name && field.display_name != field.name.replace('_', " ") {
            more.put("label", Node::text(&field.display_name));
        }
        out.put(name, match more.is_empty() {
            true => ty,
            false => more.entries().iter().fold(Node::map().with("type", ty), |out, entry| {
                out.with(&entry.key, entry.value.clone())
            }),
        });
    }
    out
}

// ─── Reading ─────────────────────────────────────────────────────────────────

/// Reads a project, or says everything that is wrong with it.
pub fn read(text: &str) -> Result<Read, Vec<Trouble>> {
    let root = tree::parse(text).map_err(|trouble| vec![trouble])?;
    let mut troubles = Troubles::default();
    let mut read = read_root(&root, &mut troubles);
    let Troubles { mut errors, mut notes, mut hints } = troubles;
    if errors.is_empty() {
        notes.sort();
        notes.dedup();
        hints.sort();
        hints.dedup();
        (read.notes, read.hints) = (notes, hints);
        return Ok(read);
    }
    errors.append(&mut notes);
    errors.sort();
    errors.dedup();
    Err(errors)
}

const PARTS: [&str; 10] = [
    "app", "theme", "design", "styles", "window", "export_starting_rows", "types", "pages", "flows",
    "builder",
];

/// Whether something was said to be so, in either of YAML's words for it.
fn is_yes(node: Option<&Node>) -> bool {
    matches!(node.and_then(Node::as_text), Some("true" | "yes"))
}

/// What has parts of its own is not a text or a list, which would be passed
/// over without a word.
fn has_parts(root: &Node, troubles: &mut Troubles) {
    for key in ["window", "types", "pages", "flows", "builder"] {
        if let Some(node) = root.get(key).filter(|node| !matches!(node.kind, Kind::Map(_) | Kind::Nothing)) {
            let text = format!("`{key}:` has names of its own below it, and this is {}", node.kind.what());
            troubles.add(node.line, text);
        }
    }
}

fn unknown(node: &Node, known: &[&str], what: &str, troubles: &mut Troubles) {
    for entry in node.entries() {
        if !known.contains(&entry.key.as_str()) {
            let hint = match closest(&entry.key, known.iter().copied()) {
                Some(near) => format!("Did you mean `{near}`?"),
                None => format!("It has: {}", known.join(", ")),
            };
            troubles.add(entry.line, format!("{what} has no `{}`. {hint}", entry.key));
        }
    }
}

fn read_root(root: &Node, troubles: &mut Troubles) -> Read {
    unknown(root, &PARTS, "A project", troubles);
    has_parts(root, troubles);
    let text = |key: &str| root.get(key).and_then(Node::as_text);
    for key in ["app", "theme"] {
        if let Some(node) = root.get(key).filter(|node| node.as_text().is_none()) {
            troubles.add(node.line, format!("`{key}` is one name, as in `{key}: Dark`. Nothing goes inside it"));
        }
    }
    let mut data = ProjectData::new(text("app").unwrap_or("My app"));
    let mut lines = Lines::default();
    let nothing = Node::nothing();
    let builder = root.get("builder").unwrap_or(&nothing);

    let format = builder.get("format").and_then(Node::as_text).and_then(|n| n.parse::<u32>().ok());
    if format.is_some_and(|format| format > FORMAT_VERSION) {
        troubles.add(builder.line, "This project was saved by a newer version of the builder");
        return Read { data, lines, notes: Vec::new(), hints: Vec::new() };
    }
    if let Some(theme) = text("theme") {
        use crate::persistence::serde_iced::iced_theme_opt::theme_from_key_str;
        if theme_from_key_str(theme).is_none() {
            let line = root.get("theme").map_or(0, |node| node.line);
            troubles.note(line, format!("There is no theme `{theme}`. Dark, Light, Nord and Dracula are some"));
        }
        data.theme_name = theme.to_string();
    }
    let design = read_design(root.get("design"), troubles);
    if let Some(styles) = root.get("styles") {
        match serde_json::from_value(from_node(styles, &Json::Null)) {
            Ok(styles) => data.custom_styles.styles = styles,
            Err(error) => troubles.add(styles.line, format!("These styles do not work: {error}")),
        }
    }
    data.exports_starting = text("export_starting_rows") != Some("false");

    let mut ids = Ids::default();
    for entry in builder.get("ids").map(Node::entries).unwrap_or_default() {
        match entry.value.as_text().and_then(|id| Uuid::parse_str(id).ok()) {
            Some(id) => {
                ids.listed.insert(entry.key.clone(), id);
            }
            None => troubles.add(entry.line, "This is no ID. Leave this part as the builder wrote it"),
        }
    }
    data.type_system = read_types(root.get("types").unwrap_or(&nothing), &mut ids, troubles);
    let types = &data.type_system;
    let gone = ids.listed.iter().filter(|(path, id)| {
        !path.starts_with("page ") && !path.starts_with("flow ") && !ids.taken.contains(*id)
    });
    for (path, _) in gone {
        let name = path.rsplit('.').next().unwrap_or_default();
        let line = root.get("types").map_or(root.line, |types| types.line);
        let text = format!(
            "`{path}` is not there any more. If it was only renamed, give the new one `was: {name}`, \
             or what is saved in it is lost"
        );
        troubles.hint(line, text);
    }

    // Names first: anything may refer to any page or flow.
    let was = |node: &Node, what: &str| {
        node.get("was").and_then(Node::as_text).map(|name| format!("{what} {name}"))
    };
    let page_nodes = root.get("pages").map(Node::entries).unwrap_or_default();
    if page_nodes.is_empty() {
        troubles.add(root.line, "A project needs `pages:` with at least one page");
    }
    let mut pages = Vec::new();
    let mut snakes = BTreeSet::new();
    for entry in page_nodes {
        let id = ids.of(&format!("page {}", entry.key), was(&entry.value, "page").as_deref());
        if !snakes.insert(to_snake_case(&entry.key)) {
            troubles.note(entry.line, format!("Another page is called `{}` in the code as well", to_snake_case(&entry.key)));
        }
        if !entry.key.contains(char::is_alphanumeric) {
            troubles.note(entry.line, "A page's name needs a letter or a digit");
        }
        // Both become a struct, but the main page's is called App.
        let names = types.structs.values().map(|def| &def.name);
        let mut names = names.chain(types.enums.values().map(|def| &def.name));
        let is_main = is_yes(entry.value.get("main"));
        if !is_main && names.any(|name| to_snake_case(name) == to_snake_case(&entry.key)) {
            let text = format!("`{0}` is a type already. Give the page another name, such as `{0} details`", entry.key);
            troubles.note(entry.line, text);
        }
        pages.push((id, entry.key.clone()));
    }
    let flow_nodes = root.get("flows").map(Node::entries).unwrap_or_default();
    let flow_names: Vec<(Uuid, String)> = flow_nodes
        .iter()
        .map(|entry| {
            let id = ids.of(&format!("flow {}", entry.key), was(&entry.value, "flow").as_deref());
            (id, entry.key.clone())
        })
        .collect();
    let mut own_styles = CustomThemes::new(&iced::Theme::Dark);
    own_styles.restore_styles(data.custom_styles.styles.clone());
    let book = Book { types, pages: &pages, design: &design, styles: &own_styles };

    let mains = page_nodes.iter().filter(|entry| is_yes(entry.value.get("main")));
    let mains: Vec<&str> = mains.map(|entry| entry.key.as_str()).collect();
    if mains.len() > 1 {
        troubles.add(root.line, format!("Only one page is the main one, and not {}", mains.join(" and ")));
    }
    for (order, (entry, (id, name))) in page_nodes.iter().zip(&pages).enumerate() {
        let node = &entry.value;
        lines.pages.insert(*id, entry.line);
        unknown(node, &["main", "component", "state", "layout", "was"], "A page", troubles);
        let mut view = AppView::with_id(*id, name.clone(), order);
        view.is_main = mains.first().map_or(order == 0, |main| *main == name);
        view._is_component = is_yes(node.get("component"));
        let before = was(node, "page").unwrap_or_else(|| format!("page {name}"));
        for entry in node.get("state").map(Node::entries).unwrap_or_default() {
            lines.state.insert((*id, entry.key.clone()), entry.line);
            let field = read_state(entry, &format!("page {name}"), &before, types, &mut ids, troubles);
            view.custom_state.push(field);
        }
        match node.get("layout") {
            None => troubles.add(entry.line, "A page needs a `layout:` with a widget"),
            Some(layout) => {
                texts(layout, *id, &mut lines.texts);
                if let Some(tree) = widgets::read_tree(&rooted(layout), &book, troubles) {
                    *view.hierarchy.root_mut() = tree.root;
                    lines.widgets.extend(tree.lines.into_iter().map(|(widget, line)| ((*id, widget), line)));
                    let made = builder.get("made_from").and_then(|made| made.get(name));
                    view.made_from = made.zip(tree.fields).and_then(|(made, fields)| {
                        let mut json = from_node(made, &Json::Null);
                        json["fields"] = as_json(fields);
                        serde_json::from_value(json).ok()
                    });
                }
            }
        }
        view.hierarchy.post_load();
        nests(&view, &lines, troubles);
        data.views.insert(*id, view);
    }

    // Before anything goes through what is shown where.
    for id in data.views.keys() {
        crate::schema::each_widget(data.views[id].hierarchy.root(), &mut |widget| {
            for shown in crate::schema::shows(widget) {
                if crate::schema::is_in(&data.views, shown, *id) {
                    let line = lines.widgets.get(&(*id, widget.id)).copied().unwrap_or_default();
                    let (page, shown) = (book.page_word(*id), book.page_word(shown));
                    troubles.add(line, match page == shown {
                        true => format!("The page `{page}` cannot show itself"),
                        false => format!("`{shown}` shows `{page}` already, so `{page}` cannot show `{shown}`"),
                    });
                }
            }
        });
    }
    crate::schema::break_loops(&mut data.views);

    let project = Project::new(&data.views, types, &[], None);
    let mut all = Vec::new();
    for (entry, (id, name)) in flow_nodes.iter().zip(&flow_names) {
        lines.flows.insert(*id, entry.line);
        let read = flows::read(name, &entry.value, &project, &book, &flow_names, troubles);
        let mut flow = read.flow;
        flow.id = *id;
        lines.steps.extend(read.lines.iter().map(|(step, line)| ((*id, *step), *line)));
        flows::arrange(&mut flow, |step| ways_out(&project, step));
        let numbers = |part: &str| -> Option<Vec<f32>> {
            let text = builder.get(part)?.get(name)?.as_text()?;
            text.split([',', ' ']).filter(|n| !n.is_empty()).map(|n| n.parse().ok()).collect()
        };
        // Someone may have added a step since; then they are laid out anew.
        if let Some(at) = numbers("positions").filter(|at| at.len() == 2 * (flow.nodes.len() + 1)) {
            let mut at = at.chunks(2).map(|at| Point::new(at[0], at[1]));
            flow.trigger_position = at.next().unwrap_or(flow.trigger_position);
            for (id, position) in flows::in_order(&read.lines).into_iter().zip(at) {
                if let Some(step) = flow.node_mut(id) {
                    step.position = position;
                }
            }
        }
        if let Some([x, y, zoom]) = numbers("cameras").as_deref() {
            (flow.camera, flow.zoom) = (Point::new(*x, *y), *zoom);
        }
        all.push(flow);
    }
    data.flows = all;

    data.window = root.get("window").and_then(|window| read_window(window, &book, troubles));
    let open = builder.get("open").and_then(Node::as_text).and_then(|name| book.page(name));
    data.selected_view_id = open.or(project.main).unwrap_or_default();
    drop(project);
    if let Some(old) = data.views.values().find(|view| view.is_main).map(|view| view.id)
        && crate::schema::put_main_outside(&mut data.views, &mut data.flows)
    {
        let new = data.views.values().find(|view| view.is_main).expect("just made");
        let text = format!(
            "`{}` shows the main page, so it has to be the main one. Move `main: true` there",
            new.name
        );
        troubles.note(lines.pages.get(&old).copied().unwrap_or_default(), text);
    }
    if let Some(tables) = builder.get("tables") {
        data.schema_layout = serde_json::from_value(from_node(tables, &Json::Null)).unwrap_or_default();
    }
    if let Some(exported) = builder.get("exported") {
        match serde_json::from_value(from_node(exported, &Json::Null)) {
            Ok(exported) => data.exported = exported,
            Err(error) => troubles.add(
                exported.line,
                format!("What was exported cannot be read. Leave this part as the builder wrote it ({error})"),
            ),
        }
    }
    for view in data.views.values_mut() {
        view.hierarchy.refresh_looks(&design);
    }
    data.design = Some(design);
    Read { data, lines, notes: Vec::new(), hints: Vec::new() }
}

/// A page is a container with a layout in it. Whatever else it begins with is
/// put into one.
fn rooted(layout: &Node) -> std::borrow::Cow<'_, Node> {
    use std::borrow::Cow;

    let first = layout.entries().first().map(|entry| entry.key.as_str()).or(layout.as_text());
    let inside = |kind: &str, child: Node| {
        let mut node = Node::map()
            .with(kind, Node::nothing())
            .with("children", Node { line: layout.line, kind: Kind::List(vec![child]) });
        node.line = layout.line;
        if let Kind::Map(entries) = &mut node.kind {
            entries.iter_mut().for_each(|entry| entry.line = layout.line);
        }
        node
    };
    match first {
        Some("container") | None => Cow::Borrowed(layout),
        Some("column" | "row" | "stack" | "split" | "responsive") => {
            Cow::Owned(inside("container", layout.clone()))
        }
        Some(_) => Cow::Owned(inside("container", inside("column", layout.clone()))),
    }
}

/// Which widgets may be inside which, as when they are dragged there.
fn nests(view: &AppView, lines: &Lines, troubles: &mut Troubles) {
    let mut all = Vec::new();
    crate::schema::each_widget(view.hierarchy.root(), &mut |widget| all.push(widget));
    for widget in all {
        for (at, child) in widget.children.iter().enumerate() {
            if let Err(problem) = view.hierarchy.takes_child(widget, child.widget_type, at) {
                let line = lines.widgets.get(&(view.id, child.id)).copied().unwrap_or_default();
                troubles.note(line, problem);
            }
        }
    }
}

fn texts(node: &Node, page: Uuid, into: &mut Vec<(Uuid, String, usize)>) {
    match &node.kind {
        Kind::Text(text, _) => into.push((page, text.clone(), node.line)),
        Kind::List(items) => items.iter().for_each(|item| texts(item, page, into)),
        Kind::Map(entries) => entries.iter().for_each(|entry| texts(&entry.value, page, into)),
        Kind::Nothing => {}
    }
}

fn read_state(
    entry: &tree::Entry,
    page: &str,
    page_before: &str,
    types: &TypeSystem,
    ids: &mut Ids,
    troubles: &mut Troubles,
) -> CustomStateField {
    let (name, node) = (&entry.key, &entry.value);
    unknown(node, &["type", "starts", "kept", "label", "was"], "State", troubles);
    let was = node.get("was").and_then(Node::as_text).unwrap_or(name);
    let mut field = CustomStateField::new(name.clone());
    field.id = ids.of(&format!("{page}.{name}"), Some(&format!("{page_before}.{was}")));
    if let Err(problem) = validate_field_name(name) {
        troubles.note(entry.line, problem);
    }
    let ty = node.get("type").unwrap_or(node);
    match flows::read_type(ty.as_text().unwrap_or_default(), types) {
        Ok(ty) => field.field_type = ty,
        Err(problem) => troubles.add(entry.line, problem),
    }
    if let Some(starts) = node.get("starts").and_then(Node::as_text) {
        field.default_expr = starts.strip_prefix('=').unwrap_or(starts).to_string();
    }
    if let Some(label) = node.get("label").and_then(Node::as_text) {
        field.display_name = label.to_string();
    }
    field.kept = is_yes(node.get("kept"));
    if field.kept && crate::logic::project::could_keep(&field.field_type, types).is_none() {
        let text = "Only a list of a type that has a `key` can be kept, as in `Vec<Order>`";
        troubles.note(entry.line, text);
    }
    field
}

fn read_types(node: &Node, ids: &mut Ids, troubles: &mut Troubles) -> TypeSystem {
    let mut types = TypeSystem::new();
    let old = |node: &Node, name: &str| {
        node.get("was").and_then(Node::as_text).unwrap_or(name).to_string()
    };
    // Names first, as any of them may be in any other.
    let mut found = Vec::new();
    for entry in node.entries() {
        let (name, node) = (entry.key.clone(), &entry.value);
        unknown(node, &["key", "shown", "fields", "variants", "was"], "A type", troubles);
        if let Err(problem) = validate_type_name(&name) {
            troubles.note(entry.line, problem);
        }
        let before = old(node, &name);
        let id = ids.of(&name, Some(&before));
        if node.get("variants").is_some() {
            types.enums.insert(id, EnumDef { id, name: name.clone(), variants: Vec::new() });
            found.push((TypeId::Enum(id), name, before, entry));
        } else {
            let table = node.get("key").map(|_| TableDef { key: Uuid::nil(), shown: None });
            types.structs.insert(id, StructDef { id, name: name.clone(), fields: Vec::new(), table });
            found.push((TypeId::Struct(id), name, before, entry));
        }
    }
    for (type_id, name, before, entry) in found {
        let node = &entry.value;
        let fields = |node: Option<&Node>,
                      path: &str,
                      before: &str,
                      types: &TypeSystem,
                      ids: &mut Ids,
                      troubles: &mut Troubles| {
            let entries = node.map(Node::entries).unwrap_or_default();
            let mut all = Vec::new();
            for entry in entries {
                if let Err(problem) = validate_field_name(&entry.key) {
                    troubles.note(entry.line, problem);
                }
                let was = old(&entry.value, &entry.key);
                let id = ids.of(&format!("{path}.{}", entry.key), Some(&format!("{before}.{was}")));
                let ty = entry.value.get("type").unwrap_or(&entry.value);
                match flows::read_type(ty.as_text().unwrap_or_default(), types) {
                    Ok(field_type) => match types.check_holds(type_id, &field_type) {
                        Ok(()) => all.push(FieldDef { id, name: entry.key.clone(), field_type }),
                        Err(problem) => troubles.add(entry.line, problem),
                    },
                    Err(problem) => troubles.add(entry.line, problem),
                }
            }
            all
        };
        match type_id {
            TypeId::Struct(id) => {
                let made = fields(node.get("fields"), &name, &before, &types, ids, troubles);
                if made.is_empty() && troubles.is_empty() {
                    troubles.note(entry.line, "A type needs `fields:` or `variants:`");
                }
                let named = |word: &str| made.iter().find(|field| field.name == word);
                let table = node.get("key").map(|key| {
                    let word = key.as_text().unwrap_or_default();
                    let found = named(word);
                    if !found.is_some_and(|field| crate::database::can_be_key(&field.field_type)) {
                        let text = format!("`key` names a field that tells the rows apart, such as `id: i64`, and `{word}` is none");
                        troubles.note(key.line, text);
                    }
                    let shown = node.get("shown").and_then(Node::as_text);
                    TableDef {
                        key: found.map_or(Uuid::nil(), |field| field.id),
                        shown: shown.and_then(named).map(|field| field.id),
                    }
                });
                if let Some(def) = types.structs.get_mut(&id) {
                    (def.fields, def.table) = (made, table);
                }
            }
            TypeId::Enum(id) => {
                let Some(Kind::List(items)) = node.get("variants").map(|node| &node.kind) else {
                    troubles.add(entry.line, "`variants` is a list, as in `variants: [Low, High]`");
                    continue;
                };
                let mut variants: Vec<EnumVariant> = Vec::new();
                for item in items {
                    let (variant, inside) = match item.entries().first() {
                        Some(entry) => (entry.key.clone(), Some(&entry.value)),
                        None => (item.as_text().unwrap_or_default().to_string(), None),
                    };
                    if let Err(problem) = validate_type_name(&variant) {
                        troubles.note(item.line, problem);
                    }
                    if variants.iter().any(|other| other.name == variant) {
                        troubles.add(item.line, format!("`{variant}` is here twice"));
                    }
                    let was = item.get("was").and_then(Node::as_text).unwrap_or(&variant);
                    let path = format!("{name}.{variant}");
                    let before = format!("{before}.{was}");
                    let made = fields(inside, &path, &before, &types, ids, troubles);
                    // The fields come first, so its own path is still free.
                    variants.push(EnumVariant { id: Uuid::nil(), name: variant, fields: made });
                    let last = variants.last_mut().expect("just added");
                    last.id = ids.of(&path, Some(&before));
                }
                if variants.is_empty() {
                    troubles.note(entry.line, "A type with variants needs at least one");
                }
                if let Some(def) = types.enums.get_mut(&id) {
                    def.variants = variants;
                }
            }
        }
    }
    // A link needs something to tell the rows apart by.
    for entry in node.entries() {
        let fields = types.get_struct_by_name(&entry.key).map(|def| &def.fields[..]).unwrap_or_default();
        for field in fields {
            if let FieldType::Link(id) = field.field_type.base()
                && let Some(def) = types.get_struct(*id).filter(|def| def.table.is_none())
            {
                let text = format!("`{}` links to {}, which needs a `key` for that", field.name, def.name);
                let line = entry.value.get("fields").and_then(|fields| fields.get(&field.name));
                troubles.note(line.map_or(entry.line, |node| node.line), text);
            }
        }
    }
    types
}
