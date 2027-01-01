//! A project while it is being used in the preview.
//!
//! The state lives in rawr, in the project's own structs. What the preview
//! draws is a copy of the project's views with the state's values filled in,
//! so using the preview never changes the design.
//!
//! This and [`super::stand_ins`] are the only places that know about rawr.

use super::parts;
use crate::database::Schema;
use crate::database::store::{self, Change, Row};
use super::script::{EventKey, Origin, Program, Read};
use crate::action_system::flow::Trigger;
use crate::code_gen_version_two::CodeGeneratorV2;
use crate::data_structures::types::type_implementations::DatePickerSelectionMode;
use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
use rawr_package::Compiler;
use rawr_runtime::{AST, CallFnOptions, Dynamic, Engine, Scope};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use uuid::Uuid;

/// How much work one event may be. An endless loop stops here, in about a
/// twentieth of a second.
const STEPS: u64 = 2_000_000;
const DEPTH: usize = 200;

/// How many rows the preview takes from the database. It reads them one value
/// at a time, and this many take about half a second.
pub const MOST_ROWS: usize = 20_000;

/// How many pieces of a project may be broken before the run gives up on
/// finding them all.
const PROBLEMS: usize = 20;

/// Rows are asked for by number, and no two projects use the same.
static ASKED: AtomicU64 = AtomicU64::new(1);

/// A value on its way into the script.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Text(String),
    Bool(bool),
    Whole(i64),
    Number(f64),
    Wholes(Vec<i64>),
}

impl Arg {
    fn into_dynamic(self) -> Dynamic {
        match self {
            Self::Text(text) => text.into(),
            Self::Bool(yes) => yes.into(),
            Self::Whole(n) => n.into(),
            Self::Number(n) => n.into(),
            Self::Wholes(all) => all.into_iter().map(Dynamic::from).collect::<Vec<_>>().into(),
        }
    }
}

/// Something that does not work.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// What it is about, if that is known.
    pub origin: Option<Origin>,
    pub text: String,
}

/// A field of the state and what it holds, for the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub name: String,
    pub ty: String,
    pub value: String,
}

/// The project as rawr has it.
struct Live {
    script: AST,
    state: Dynamic,
}

pub struct Run {
    engine: Engine,
    /// The project's views, with the state's values in them.
    pub views: BTreeMap<Uuid, AppView>,
    /// What each view was copied from.
    copied: BTreeMap<Uuid, String>,
    program: Program,
    live: Option<Live>,
    /// What does not work and is left out.
    without: BTreeSet<Origin>,
    /// What the last compile found.
    broken: Vec<Problem>,
    /// What went wrong in the last event.
    failed: Option<Problem>,
    /// Whether the lists that are kept come from a database. Without one they
    /// start empty and are gone afterwards.
    pub database: bool,
    /// Whether the rows have been asked for, and which asking counts.
    wants_rows: bool,
    pub asked: u64,
    /// Whether there is something to save to.
    saves: bool,
    /// What the project changed in the database, to be sent off.
    unsaved: Vec<Change>,
    /// What went wrong with the database.
    database_problem: Option<Problem>,
    /// Whether the project changed since the script was compiled.
    stale: bool,
    /// Whether the last change to the project started the run over.
    pub restarted: bool,
    values: Vec<String>,
    pub panel_open: bool,
    /// The page that is being looked at.
    pub page: Option<Uuid>,
    /// The timers and shortcuts it answers to.
    pub signals: Vec<(Uuid, Trigger)>,
    flow_names: HashMap<Uuid, String>,
    /// The texts that have values in them, before those are filled in.
    texts: HashMap<(Uuid, WidgetId), [String; 2]>,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run").field("values", &self.values).finish_non_exhaustive()
    }
}

impl Default for Run {
    fn default() -> Self {
        let mut engine = Engine::new();
        engine.export(super::stand_ins::exports()).expect("the stand-ins' functions are sound");
        engine.set_max_operations(STEPS).set_max_call_levels(DEPTH);

        Self {
            engine,
            views: BTreeMap::new(),
            copied: BTreeMap::new(),
            program: Program::default(),
            live: None,
            without: BTreeSet::new(),
            broken: Vec::new(),
            failed: None,
            database: false,
            wants_rows: false,
            asked: 0,
            saves: false,
            unsaved: Vec::new(),
            database_problem: None,
            stale: false,
            restarted: false,
            values: Vec::new(),
            panel_open: true,
            page: None,
            signals: Vec::new(),
            flow_names: HashMap::new(),
            texts: HashMap::new(),
        }
    }
}

impl Run {
    /// A run whose lists come from a database.
    pub fn with_database() -> Self {
        Self { database: true, ..Self::default() }
    }

    /// Takes over the project as it is now. The views are there at once; the
    /// logic follows with [`Self::refresh`], so that typing in the editor
    /// does not wait for it.
    pub fn follow(&mut self, views: &BTreeMap<Uuid, AppView>) {
        self.views.retain(|id, _| views.contains_key(id));
        for (id, view) in views {
            let Ok(json) = serde_json::to_string(view) else {
                continue;
            };
            if self.copied.get(id) != Some(&json) {
                let Ok(mut copy) = serde_json::from_str::<AppView>(&json) else {
                    continue;
                };
                copy.hierarchy.post_load();
                if let Some(before) = self.views.get_mut(id) {
                    keep_cards(before, &mut copy);
                }
                self.texts.retain(|(view, _), _| view != id);
                crate::schema::each_widget(copy.hierarchy.root(), &mut |widget| {
                    if parts::shows_text(widget) {
                        let props = &widget.properties;
                        let texts = [&props.text_content, &props.alert_description].map(String::clone);
                        self.texts.insert((*id, widget.id), texts);
                    }
                });
                self.views.insert(*id, copy);
                self.copied.insert(*id, json);
            }
        }
        self.copied.retain(|id, _| views.contains_key(id));
        self.follow_selection(views);
        self.stale = true;
        self.show_values();
    }

    /// Highlights what is selected in the editor.
    pub fn follow_selection(&mut self, views: &BTreeMap<Uuid, AppView>) {
        for (id, copy) in &mut self.views {
            if let Some(view) = views.get(id)
                && view.hierarchy.selected_ids() != copy.hierarchy.selected_ids()
            {
                copy.hierarchy.set_selected_ids(view.hierarchy.selected_ids().clone());
            }
        }
    }

    pub fn is_stale(&self) -> bool {
        self.stale
    }

    /// Compiles the project's logic. A run goes on with its state if that
    /// still has the same shape, and starts over if not.
    pub fn refresh(&mut self, generator: &mut CodeGeneratorV2<'_>) {
        self.stale = false;
        self.without.clear();
        self.broken.clear();

        let mut program = generator.program(&self.without);
        if self.live.is_some() && program == self.program {
            return;
        }

        let mut state = match program.shape == self.program.shape {
            true => self.live.take().map(|live| live.state),
            false => None,
        };
        let goes_on = state.is_some();
        let had_state = self.live.take().is_some();
        self.restarted = had_state && state.is_none();
        self.failed = None;

        while self.broken.len() < PROBLEMS {
            let attempt = self.attempt(&program, state.clone());
            match attempt {
                Ok((live, values)) => {
                    self.live = Some(live);
                    self.values = values;
                    break;
                }
                Err(problem) => {
                    let origin = problem.origin.clone();
                    // What is left out in one place can be there in another.
                    if !self.broken.iter().any(|known| known.text == problem.text) {
                        self.broken.push(problem);
                    }
                    // Without knowing what to leave out there is no going on.
                    match origin {
                        Some(origin) if self.without.insert(origin.clone()) => {}
                        _ => break,
                    }
                    program = generator.program(&self.without);
                    state = state.filter(|_| program.shape == self.program.shape);
                }
            }
        }
        self.program = program;
        if !goes_on || state.is_none() {
            self.load();
        }
        self.flow_names =
            generator.flows.iter().map(|flow| (flow.id, flow.name.clone())).collect();
        self.signals = generator
            .flows
            .iter()
            .filter(|flow| self.program.flows.contains_key(&flow.id))
            .map(|flow| (flow.id, flow.trigger.clone()))
            .collect();
        let notes = self.program.notes.iter();
        let notes =
            notes.map(|(origin, text)| Problem { origin: Some(origin.clone()), text: text.clone() });
        self.broken.extend(notes);
        if self.live.is_none() {
            self.values.clear();
        }
        self.show_values();
    }

    fn attempt(
        &self,
        program: &Program,
        state: Option<Dynamic>,
    ) -> Result<(Live, Vec<String>), Problem> {
        let script = Compiler::new(&self.engine)
            .compile(&program.source)
            .map_err(|error| problem(program, &error.to_string()))?;
        let state = match state {
            Some(state) => state,
            None => self
                .engine
                .call_fn(&mut Scope::new(), &script, "start", ())
                .map_err(|error| problem(program, &error.to_string()))?,
        };
        let mut live = Live { script, state };
        let values =
            self.read(program, &mut live, None).map_err(|error| problem(program, &error))?;
        Ok((live, values))
    }

    fn call(&self, live: &mut Live, name: &str, args: Vec<Dynamic>) -> Result<Dynamic, String> {
        let options = CallFnOptions::new().bind_this_ptr(&mut live.state);
        self.engine
            .call_fn_with_options::<Dynamic>(options, &mut Scope::new(), &live.script, name, args)
            .map_err(|error| error.to_string())
    }

    /// Reads the state back. What is long is only read if the function that
    /// just ran may have changed it.
    fn read(
        &self,
        program: &Program,
        live: &mut Live,
        ran: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut read = |name: &str| {
            self.call(live, name, Vec::new())?
                .into_typed_array::<String>()
                .map_err(|found| format!("the values came back as {found}"))
        };
        let mut short = read("read")?.into_iter();
        let touched = ran.and_then(|ran| program.touches.get(ran));
        let mut values = Vec::with_capacity(program.reads.len());
        for (at, its) in program.reads.iter().enumerate() {
            values.push(match (&its.alone, touched) {
                (None, _) => short.next().ok_or("a value is missing")?,
                (Some(_), Some(touched)) if !touched.contains(&at) && at < self.values.len() => {
                    self.values[at].clone()
                }
                (Some(name), _) => read(name)?.pop().unwrap_or_default(),
            });
        }
        Ok(values)
    }

    /// Has the lists that are kept filled, by whoever has the database.
    fn load(&mut self) {
        self.saves = self.database;
        self.wants_rows = false;
        self.database_problem = None;
        if self.program.kept.is_empty() || self.live.is_none() {
            return;
        }
        self.asked = ASKED.fetch_add(1, Ordering::Relaxed);
        match self.database {
            true => self.wants_rows = true,
            false => self.loaded(self.asked, Ok(Vec::new())),
        }
    }

    /// What to ask the database for, once.
    pub fn wanted_rows(&mut self) -> Option<Vec<String>> {
        std::mem::take(&mut self.wants_rows).then(|| self.program.kept.clone())
    }

    /// The tables the project has a use for.
    pub fn schema(&self) -> &Schema {
        &self.program.schema
    }

    /// Asks for the rows again, after someone else changed them.
    pub fn reload(&mut self) {
        match self.program.kept.is_empty() {
            true => {}
            false => self.restart(),
        }
    }

    /// Fills the lists that are kept. An answer that something newer was
    /// asked for after is no use.
    pub fn loaded(&mut self, asked: u64, rows: Result<Vec<Vec<Row>>, String>) {
        if asked != self.asked {
            return;
        }
        let rows = match rows {
            Ok(mut rows) => {
                let lists = rows.len().saturating_sub(self.program.named.len());
                for (table, rows) in self.program.named.iter().zip(rows.split_off(lists)) {
                    store::forget(table);
                    rows.iter().for_each(|row| store::name(table, row.text(0), row.text(1)));
                }
                rows
            }
            Err(problem) => {
                // What is in the table is not in the list, and saving that
                // would make it so.
                self.saves = false;
                self.database_problem = Some(Problem { origin: None, text: problem });
                Vec::new()
            }
        };
        let Some(mut live) = self.live.take() else {
            return;
        };
        let count: usize = rows.iter().map(Vec::len).sum();
        self.engine.set_max_operations(STEPS + 1_000 * count as u64);
        super::stand_ins::hand_over(rows);
        let before = live.state.clone();
        if let Err(error) = self.call(&mut live, "loaded", Vec::new()) {
            live.state = before;
            self.failed = Some(problem(&self.program, &error));
            store::changes();
        }
        super::stand_ins::hand_over(Vec::new());
        self.note_changes();
        self.after(live, None);
    }

    /// Takes over what the project just did to its lists.
    fn note_changes(&mut self) {
        let changes = store::changes();
        if self.saves {
            self.unsaved.extend(changes);
        }
    }

    /// What there is to save, once.
    pub fn unsaved(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.unsaved)
    }

    /// How saving went.
    pub fn saved(&mut self, saved: Result<(), String>) {
        self.database_problem = saved
            .err()
            .map(|problem| Problem { origin: None, text: format!("Not saved: {problem}") });
    }

    /// Begins again with the starting values.
    pub fn restart(&mut self) {
        self.failed = None;
        self.restarted = false;
        let Some(mut live) = self.live.take() else {
            return;
        };
        match self.engine.call_fn::<Dynamic>(&mut Scope::new(), &live.script, "start", ()) {
            Ok(state) => {
                live.state = state;
                if !self.program.pages.is_empty() {
                    self.page = self.program.main;
                }
            }
            Err(error) => self.failed = Some(problem(&self.program, &error.to_string())),
        }
        self.after(live, None);
        self.load();
    }

    /// Lets the project handle something a widget reported. If that fails,
    /// everything is as it was before.
    pub fn event(&mut self, key: EventKey, args: Vec<Arg>) {
        if let Some(name) = self.program.events.get(&key).cloned() {
            self.perform(&name, args);
        }
    }

    /// Runs a flow that a timer or a shortcut sets off.
    pub fn signal(&mut self, flow: Uuid) {
        if let Some(name) = self.program.flows.get(&flow).cloned() {
            self.perform(&name, Vec::new());
        }
    }

    fn perform(&mut self, name: &str, args: Vec<Arg>) {
        let Some(mut live) = self.live.take() else {
            return;
        };
        self.failed = None;
        self.restarted = false;

        let before = live.state.clone();
        // The page that is looked at is the one the application is on.
        let viewed = self.program.pages.iter().find(|(id, _)| Some(*id) == self.page);
        let looked = match viewed {
            Some((_, page)) => self.call(&mut live, "look", vec![page.clone().into()]).map(|_| ()),
            None => Ok(()),
        };
        let was_on = viewed.map(|(_, page)| page.clone()).or_else(|| self.window_shows());
        let args = args.into_iter().map(Arg::into_dynamic).collect();
        let done = looked.and_then(|()| self.call(&mut live, name, args));
        if let Err(error) = done {
            live.state = before;
            self.failed = Some(problem(&self.program, &error));
            store::changes();
        }
        self.note_changes();
        self.after(live, Some(name));

        let shows = self.window_shows();
        if shows != was_on
            && let Some((id, _)) = self.program.pages.iter().find(|(_, page)| Some(page) == shows.as_ref())
        {
            self.page = Some(*id);
        }
    }

    /// The page the application has in its window, if it has several.
    fn window_shows(&self) -> Option<String> {
        self.read_back()
            .find(|(read, _)| read.key == "current_view" && Some(read.view) == self.program.main)
            .map(|(_, page)| page.to_string())
    }

    /// Reads the state back and puts it on screen.
    fn after(&mut self, mut live: Live, ran: Option<&str>) {
        match self.read(&self.program, &mut live, ran) {
            Ok(values) => self.values = values,
            Err(error) => self.failed = Some(problem(&self.program, &error)),
        }
        self.live = Some(live);
        self.show_values();
    }

    /// What is wrong with the project, and what went wrong just now.
    pub fn problems(&self) -> impl Iterator<Item = &Problem> {
        self.failed.iter().chain(&self.database_problem).chain(&self.broken)
    }

    /// Whether nothing of the project works, for what is wrong with it.
    pub fn is_stuck(&self) -> bool {
        self.live.is_none() && !self.broken.is_empty()
    }

    /// What is wrong in a flow, node by node.
    pub fn problems_in(&self, flow: Uuid) -> impl Iterator<Item = (u64, &str)> {
        self.problems().filter_map(move |problem| match problem.origin {
            Some(Origin::Flow { flow: id, node }) if id == flow => {
                Some((node, problem.text.as_str()))
            }
            _ => None,
        })
    }

    pub fn flow_name(&self, flow: Uuid) -> &str {
        self.flow_names.get(&flow).map_or("?", String::as_str)
    }

    /// The state of each view, for the panel.
    pub fn state(&self) -> Vec<(&str, Vec<Shown>)> {
        let mut views: Vec<_> = self.views.values().collect();
        views.sort_by_key(|view| view.order);
        views
            .into_iter()
            .map(|view| {
                let fields = self
                    .read_back()
                    .filter(|(read, _)| read.view == view.id)
                    .filter_map(|(read, value)| {
                        let ty = read.ty.clone()?;
                        let value = match ty.as_str() {
                            "String" => format!("{value:?}"),
                            "widgets::date_picker::DateSelection" => value
                                .split('|')
                                .skip(1)
                                .map(|day| if day.is_empty() { "none" } else { day })
                                .collect::<Vec<_>>()
                                .join(" to "),
                            "widgets::date_picker::TimeSelection" => {
                                let minutes: u32 = value.parse().unwrap_or_default();
                                format!("{:02}:{:02}", minutes / 60, minutes % 60)
                            }
                            _ => value.to_string(),
                        };
                        let ty = ty.replace("std::collections::", "").replace("chrono::", "");
                        let ty = ty.replace("rust_decimal::", "").replace("uuid::", "");
                        let ty = ty.replace("widgets::date_picker::", "");
                        Some(Shown { name: read.key.clone(), ty, value })
                    })
                    .collect::<Vec<_>>();
                (view.name.as_str(), fields)
            })
            .filter(|(_, fields)| !fields.is_empty())
            .collect()
    }

    fn read_back(&self) -> impl Iterator<Item = (&Read, &str)> {
        self.program.reads.iter().zip(self.values.iter().map(String::as_str))
    }

    /// Everything that is read back.
    #[cfg(test)]
    pub fn values(&self) -> Vec<(Read, String)> {
        self.read_back().map(|(read, value)| (read.clone(), value.to_string())).collect()
    }

    /// What a field or a piece of Rust in a view came to.
    #[cfg(test)]
    pub fn value(&self, view: Uuid, key: &str) -> Option<&str> {
        self.read_back()
            .find(|(read, _)| read.view == view && read.key == key)
            .map(|(_, value)| value)
    }

    /// Puts the values into the copied views.
    fn show_values(&mut self) {
        let mut live: HashMap<Uuid, HashMap<String, String>> = HashMap::new();
        for (read, value) in self.read_back() {
            live.entry(read.view).or_default().insert(read.key.clone(), value.to_string());
        }
        for (id, view) in &mut self.views {
            view.live = live.remove(id).unwrap_or_default();
            if view.live.is_empty() {
                continue;
            }
            let names = crate::code_gen_version_two::unique_names(
                view.hierarchy.root(),
                &view.widget_state_names,
            );
            let text = |widget| self.texts.get(&(*id, widget));
            fill(view.hierarchy.root_mut(), &names, &view.live, &text);
            view.hierarchy.refresh_snackbars();
        }
    }
}

/// Leaves the cards of snackbars where they are when the view around them was
/// edited, so that they do not all slide in again.
fn keep_cards(before: &mut AppView, copy: &mut AppView) {
    let mut cards = HashMap::new();
    crate::schema::each_widget_mut(before.hierarchy.root_mut(), &mut |widget| {
        if widget.widget_type == WidgetType::Snackbar {
            cards.insert(widget.id, std::mem::take(&mut widget.properties.snackbar_cards));
        }
    });
    crate::schema::each_widget_mut(copy.hierarchy.root_mut(), &mut |widget| {
        if let Some(cards) = cards.remove(&widget.id) {
            widget.properties.snackbar_cards = cards;
        }
    });
}

/// Puts a view's state into the widgets that show it.
fn fill<'t>(
    widget: &mut Widget,
    names: &HashMap<WidgetId, String>,
    live: &HashMap<String, String>,
    text: &impl Fn(WidgetId) -> Option<&'t [String; 2]>,
) {
    let name = names.get(&widget.id).map(|name| name.to_lowercase()).unwrap_or_default();
    let get = |suffix: &str| live.get(&format!("{name}{suffix}")).map(String::as_str);
    let choice = live.get(&format!("choice {}", widget.id.0)).filter(|text| !text.is_empty());
    let rows = live.get(&format!("rows {}", widget.id.0)).map(|rows| {
        rows.split_terminator(parts::ROW_ENDS)
            .map(|row| row.split(parts::CELL_ENDS).map(str::to_string).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    });
    if let Some([content, description]) = text(widget.id) {
        let shown = |text: &str| {
            let pieces = parts::pieces(text).into_iter().map(|piece| match piece {
                parts::Piece::Text(text) => text,
                parts::Piece::Value(code) => {
                    live.get(&code).cloned().unwrap_or_else(|| format!("{{{code}}}"))
                }
            });
            pieces.collect()
        };
        widget.properties.text_content = shown(content);
        widget.properties.alert_description = shown(description);
    }
    let props = &mut widget.properties;

    /// Leaves a value alone that is not there or cannot be read.
    fn set<T: std::str::FromStr>(place: &mut T, value: Option<&str>) {
        if let Some(value) = value.and_then(|value| value.parse().ok()) {
            *place = value;
        }
    }

    match widget.widget_type {
        WidgetType::TextInput => set(&mut props.text_input_value, get("_value")),
        WidgetType::TextEditor => {
            // Replacing the content loses the cursor.
            if let Some(text) = get("_text")
                && props.text_editor_content.text() != text
            {
                props.text_editor_content = iced::widget::text_editor::Content::with_text(text);
            }
        }
        WidgetType::Checkbox => set(&mut props.checkbox_checked, get("_checked")),
        WidgetType::Radio => set(&mut props.radio_selected_index, get("_selected")),
        WidgetType::Slider | WidgetType::VerticalSlider => {
            set(&mut props.slider_value, get("_value"));
        }
        WidgetType::Split => set(&mut props.split_at, get("_split_at")),
        WidgetType::Toggler => set(&mut props.toggler_active, get("_active")),
        WidgetType::Alert => set(&mut props.alert_shown, get("_shown")),
        WidgetType::Snackbar => {
            if let Some(all) = live.get(&format!("messages {}", widget.id.0)) {
                props.snackbar_messages = all.split_terminator(parts::ROW_ENDS).map(str::to_string).collect();
            }
        }
        WidgetType::TabBar => {
            if let Some(tab) = choice.map(String::as_str).or(get("_selected")) {
                props.picklist_selected = Some(tab.to_string());
            }
        }
        WidgetType::Popover
        | WidgetType::Menu
        | WidgetType::Layer
        | WidgetType::Dialog
        | WidgetType::Drawer => {
            set(&mut props.overlay_initially_open, get("_open"));
        }
        WidgetType::PickList => {
            if props.referenced_enum.is_some() {
                props.picklist_selected = choice.cloned();
            } else if let Some(value) = get("_selected") {
                props.picklist_selected = optional_text(value);
            }
        }
        WidgetType::ComboBox => {
            if let Some(value) = choice.map(String::as_str).or(get("_value")) {
                props.combobox_selected = (!value.is_empty()).then(|| value.to_string());
            }
        }
        WidgetType::Table | WidgetType::DataTable => {
            // A list of its own that nothing filled yet leaves the samples.
            let is_bound = !props.rows_from.is_empty();
            props.live_rows = rows.filter(|rows| is_bound || !rows.is_empty());
            let selected = get("_selected_rows").unwrap_or_default();
            let selected = selected.trim_matches(['{', '}']).split(", ");
            props.live_selected = selected.filter_map(|row| row.parse().ok()).collect();
        }
        WidgetType::DatePicker => {
            set(&mut props.date_picker_initially_open, get("_open"));
            if let Some(minutes) = get("_time").and_then(|time| time.parse::<u32>().ok()) {
                props.date_picker_initial_hour = minutes / 60;
                props.date_picker_initial_minute = minutes % 60;
            }
            let selection = get("_selection").unwrap_or_default();
            match selection.split('|').collect::<Vec<_>>()[..] {
                ["single", day] => {
                    props.date_picker_mode = DatePickerSelectionMode::Single;
                    props.date_picker_initial_single_date = day.to_string();
                }
                ["range", start, end] => {
                    props.date_picker_mode = DatePickerSelectionMode::Range;
                    props.date_picker_initial_range_start = start.to_string();
                    props.date_picker_initial_range_end = end.to_string();
                }
                _ => {}
            }
        }
        _ => {}
    }
    for child in &mut widget.children {
        fill(child, names, live, text);
    }
}

/// Reads `Some("text")` or `None` the way Rust writes them.
fn optional_text(value: &str) -> Option<String> {
    let quoted = value.strip_prefix("Some(")?.strip_suffix(')')?;
    // Rust escapes more than JSON does, but only for characters that are not
    // printed.
    Some(serde_json::from_str(quoted).unwrap_or_else(|_| quoted.trim_matches('"').to_string()))
}

/// Says what rawr said, about the piece of the project it is about.
fn problem(program: &Program, error: &str) -> Problem {
    let line = line_in(error);
    let origin = line.and_then(|line| program.origin(line)).cloned();
    Problem { origin, text: in_short(error) }
}

/// The line an error names: `--> <script>:3:70`, or `(line 1, position 54)`.
fn line_in(error: &str) -> Option<usize> {
    let after = |mark: &str| error.split(mark).nth(1);
    let digits = after("<script>:").or_else(|| after("(line "))?;
    digits.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// The sentence of a message, without its position and the code around it.
fn in_short(error: &str) -> String {
    let first = error.lines().next().unwrap_or(error);
    let first = first.split(" (line ").next().unwrap_or(first);
    let first = first.trim_start_matches("Runtime error: ").trim_start_matches("error: ");
    let first = match first.strip_prefix("error[") {
        Some(rest) => rest.split_once("]: ").map_or(first, |(_, text)| text),
        None => first,
    };
    match first {
        "Too many operations" => return "It ran for too long and was stopped".to_string(),
        "Stack overflow" => return "It keeps calling itself and was stopped".to_string(),
        // This is what comes after every line of the script.
        "expected expression, found `;`" => return "Something is missing at the end".to_string(),
        _ if first.contains("not supported") => {
            return format!("The preview cannot run this: {first}");
        }
        _ => {}
    }
    // What follows the arrow under the code says which type it was about.
    let detail = error
        .lines()
        .filter_map(|line| line.split_once('^'))
        .map(|(_, rest)| rest.trim_start_matches(['^', '.']).trim())
        .find(|detail| !detail.is_empty());
    match detail {
        Some(detail)
            if !first.contains(detail)
                && !["unknown field", "not found in this scope"].contains(&detail) =>
        {
            format!("{first}: {detail}")
        }
        _ => first.to_string(),
    }
}
