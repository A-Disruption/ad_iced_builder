use iced::Widget as _;
use crate::ui::widget::{button, column, container, hint, row, rule, text, text_editor, tooltip};
use iced::{Element, Length, Subscription, Task, Theme, event, keyboard, window};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

mod action_system;
mod code_gen_version_two;
mod controls;
mod data_structures;
mod database;
mod design_system;
mod enum_builder;
mod export;
mod follow;
mod icon;
mod icon_lucide;
mod live;
mod logic;
mod command;
mod panes;
mod persistence;
mod project_file;
mod schema;
mod styles;
mod templates;
mod ui;
mod views;

use design_system::Design;

use iced_native_frame::{FrameAction, NativeFrame, NativeFrameConfig};

use action_system::flow::AppFlow;
use data_structures::types::types::{AppView, NativeFrameSettings, WidgetId, WindowConfig};
use views::theme_and_stylefn_builder;
use views::theme_and_stylefn_builder::CustomThemes;
use views::*;

fn main() -> std::process::ExitCode {
    if let Some(code) = command::run() {
        return code;
    }
    let app = iced::daemon(AdUiBuilder::new, AdUiBuilder::update, AdUiBuilder::view)
        .title(AdUiBuilder::title)
        .theme(AdUiBuilder::theme)
        .subscription(AdUiBuilder::subscription);

    // One font per icon family, so the pickers can draw all of them.
    let ended = app.fonts(icon::FONTS.iter().copied()).run();
    database::test_db::finish();
    ended.unwrap();
    std::process::ExitCode::SUCCESS
}

/// How many edits Ctrl+Z can walk back through.
const UNDO_DEPTH: usize = 100;

/// How long the project has to be left alone before the preview compiles its
/// logic again.
const REFRESH_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

/// A whole project, with its starting rows.
type Whole = (Arc<str>, Option<database::test_db::Starting>);

/// The project as it stood before an edit.
///
/// Views are serialized, because `WidgetHierarchy` is no more `Clone` than the
/// widgets in it. One an edit did not touch shares its text with the step
/// before, so a step costs one view rather than all of them.
///
/// Flows are not in here: the action editor's edits cannot be undone, and
/// putting back old flows would drop them.
struct UndoStep {
    selected_view_id: Uuid,
    views: BTreeMap<Uuid, Arc<str>>,
    design: Design,
    type_system: enum_builder::TypeSystem,
    /// Flows made along with this step's widgets. They go when it is undone
    /// and come back when it is redone. No other flow is touched: those are
    /// edited on a page of their own, which undo does not cover.
    flows: Vec<action_system::flow::AppFlow>,
    /// Flows this step changed, as they were before it.
    changed: Vec<action_system::flow::AppFlow>,
    /// The whole project, for a step that came from its file and may have
    /// changed anything.
    whole: Option<Whole>,
}

struct AdUiBuilder {
    /// The builder's own title bar, drawn rather than asked of the platform.
    ///
    /// This decorates the Editor window only. State is keyed by `window::Id`,
    /// so it and `preview_frame` do not collide.
    frame: NativeFrame,

    /// The title bar the *project* asks for, previewed on the Visualizer.
    ///
    /// The Visualizer stands in for the generated application, so it gets that
    /// application's frame — which means no custom frame at all until the
    /// project turns one on. Rebuilt by `sync_preview_frame` whenever the
    /// settings change.
    preview_frame: NativeFrame,

    windows: BTreeMap<window::Id, Window>,
    selected_view: navigation_bar::ViewSelection,
    /// The project's, which the builder does not wear.
    theme: Theme,
    settings: ui::Settings,

    views: BTreeMap<Uuid, AppView>,
    selected_view_id: Uuid,
    selected_window: Option<window::Id>,
    active_code_tab: String,

    app_name: String,
    custom_styles: CustomThemes,
    type_system: enum_builder::TypeSystem,

    generated_files: std::collections::HashMap<String, String>,
    code_view_content: text_editor::Content,
    widget_preview_content: text_editor::Content,

    /// Which branch's `+` is showing the add-widget picker, and what has been
    /// typed into its search box.
    widget_picker: views::widget_picker::PickerState,
    /// What a new view or section can start from.
    templates: Vec<templates::Template>,
    template_state: views::template_picker::State,

    /// The tree row under the cursor, which is the only row that shows its
    /// actions.
    hovered_row: Option<(Uuid, WidgetId)>,

    /// Where the inspector's two dividers sit.
    inspector_splits: views::inspector::Splits,

    /// A copied widget subtree, as JSON.
    ///
    /// JSON rather than a `Widget`, because `Widget` is not `Clone` and
    /// pasting twice has to produce two independent trees.
    widget_clipboard: Option<String>,

    /// The project as it was before each edit, for Ctrl+Z. Oldest entries are
    /// dropped past [`UNDO_DEPTH`].
    undo_stack: Vec<UndoStep>,
    /// What Ctrl+Z took back, until the next edit.
    redo_stack: Vec<UndoStep>,
    /// The name being typed since the last step to undo.
    typing: Option<schema::Place>,

    /// The project's design system, roles and named steps.
    design: Design,
    /// What is typed on the Design page but not in the design yet.
    design_page: design_page::State,
    schema_page: views::schema_page::State,
    rows_page: views::rows_page::State,
    /// Where the tables are on the schema page.
    schema_layout: schema::Layout,
    /// What the applications exported so far have in their databases.
    exported: database::exported::Exported,
    /// Whether the exported application starts with the starting rows.
    exports_starting: bool,
    export: export::State,
    /// The iced theme the project is drawn in while it is on Moonveil.
    moon_host: Option<Theme>,

    /// The tree row the keyboard is on, reported by the tree.
    ///
    /// What the keyboard shortcuts act on: the cursor may be anywhere, or
    /// nowhere, while you are working from the keyboard.
    focused_row: Option<WidgetId>,

    /// The Main view's pane layout — tree, inspector and code, resizable and
    /// rearrangeable. The live preview takes a pane here once it moves in from
    /// the Visualizer window.
    panes: iced::widget::pane_grid::State<views::editor_panes::PaneKind>,


    /// App-level flows (moved out of AppView — flows are not view-specific).
    flows: Vec<AppFlow>,

    /// Which flow the action editor shows, and its right-click palette.
    flow_editor: action_system::editor::Editor,

    /// The choices the node bodies offer -- state fields, views, flows.
    ///
    /// Held rather than built in `view` because the editor borrows it, and a
    /// local would not outlive the frame. Refreshed by `regenerate_code`,
    /// which already runs on every change that can move these.
    flow_choices: action_system::node_body::Choices,

    /// The project while it is being used in the preview.
    run: logic::Run,
    /// What the preview keeps its lists in.
    database: database::test_db::TestDatabase,

    save_path: Option<PathBuf>,
    unsaved_changes: bool,
    pending_new_project: bool,
    /// What is known of the project's file, which others may change.
    file: follow::State,
    /// What somebody else builds in it.
    live: live::Live<Whole>,
}

#[derive(Clone, Debug)]
enum Message {
    // View Messages
    ViewMessages(ViewMessage),

    //window handles
    WindowClosed(iced::window::Id),
    RequestOpenWindow(WindowEnum),
    WindowOpened(iced::window::Id, WindowEnum),
    /// Something the custom title bar did — a drag, a caption button, a focus
    /// change. Forwarded to [`NativeFrame::update`].
    Frame(FrameAction),
    /// The project was left alone for a moment, so the preview can catch up.
    RefreshRun,
    /// About the project's file, and what others do to it.
    File(follow::Message),
    /// About what somebody else builds.
    Live(live::Message),
    /// The thread with the test database has done something.
    Database(DatabaseAnswer),

    // Persistence
    NewProject,
    NewProjectDiscard,
    SaveAndNewProject,
    SaveProject,
    SaveProjectAs,
    LoadProject,
    ProjectSaveReady(PathBuf),
    /// Carries the raw JSON string from disk (avoids Clone requirement on ProjectData).
    ProjectLoaded(PathBuf, String),
    PersistenceError(String),

    /// Ctrl+Shift+A — open the add-widget picker on the focused tree row.
    AddToFocusedRow,
    /// Ctrl+E — put the focused tree row in the inspector.
    EditFocusedRow,
    /// Ctrl+C — take a copy of the focused row and everything under it.
    CopyFocusedRow,
    /// Ctrl+V — paste that copy.
    PasteIntoFocusedRow,
    /// Delete — remove the focused row.
    DeleteFocusedRow,
    /// Ctrl+Z — put the project back the way it was before the last edit.
    Undo,
    /// Ctrl+Y or Ctrl+Shift+Z — make the edit after all.
    Redo,
    /// Up or Down while the add-widget picker is open.
    PickerHighlight(i32),
}

#[derive(Clone)]
enum DatabaseAnswer {
    /// The rows somebody asked for, by the number of the asking.
    Rows(u64, Arc<Result<Vec<Vec<database::store::Row>>, String>>),
    Saved(Result<(), String>),
    /// What the page with the rows asked for.
    Shown(Result<database::test_db::Shown, String>),
    /// Something else than the preview changed the rows.
    Changed(Result<(), String>),
    Starting(Result<database::test_db::Starting, String>),
    Found(Result<database::other::Found, String>),
}

impl std::fmt::Debug for DatabaseAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rows(asked, rows) => {
                let counts = (**rows).as_ref().map(|rows| rows.iter().map(Vec::len).collect::<Vec<_>>());
                write!(f, "Rows({asked}, {counts:?})")
            }
            Self::Saved(saved) => write!(f, "Saved({saved:?})"),
            Self::Shown(shown) => {
                write!(f, "Shown({:?})", shown.as_ref().map(|shown| shown.rows.len()))
            }
            Self::Changed(changed) => write!(f, "Changed({changed:?})"),
            Self::Starting(starting) => write!(f, "{starting:?}"),
            Self::Found(found) => write!(f, "Found({found:?})"),
        }
    }
}

#[derive(Clone, Debug)]
enum ViewMessage {
    NavigationBar(navigation_bar::Message),
    WidgetTree(widget_tree::Message),
    ThemeBuilder(theme_and_stylefn_builder::Message),
    AddWidgets(add_widgets::Message),
    AddViews(add_views::Message),
    /// A pane was resized, dragged or maximised.
    EditorPanes(editor_panes::Message),
    /// One of the inspector's dividers was dragged.
    InspectorSplit(inspector::Divider, f32),
    /// What a widget follows, or decides for itself.
    Design(design_controls::Message),
    /// The project's design as a whole.
    DesignPage(design_page::Message),
    SchemaPage(views::schema_page::Message),
    Preview(preview::Message),
    WindowSettings(settings_views::window_settings::Message),
    /// The action editor reported an edit.
    Flows(action_system::editor::Message),
}

impl AdUiBuilder {
    fn new() -> (Self, Task<Message>) {
        let view_id = Uuid::new_v4();
        let initial_view = AppView::with_id(view_id, "Main View".to_string(), 0);
        let (templates, template_state) = load_templates();

        let mut editor = Self {
            frame: NativeFrame::new(NativeFrameConfig::platform_default()),
            preview_frame: NativeFrame::new(
                NativeFrameSettings::default().to_config(false),
            ),
            windows: BTreeMap::new(),
            selected_window: None,
            selected_view: navigation_bar::ViewSelection::Main,
            theme: iced::theme::Theme::Dark,
            settings: ui::Settings::load(),

            views: BTreeMap::from([(view_id, initial_view)]),
            selected_view_id: view_id,
            active_code_tab: "main.rs".to_string(),

            app_name: "App".to_string(),
            custom_styles: CustomThemes::new(&Theme::Dark),
            type_system: enum_builder::TypeSystem::new(),

            generated_files: std::collections::HashMap::new(),
            code_view_content: text_editor::Content::new(),
            widget_preview_content: text_editor::Content::new(),

            widget_picker: views::widget_picker::PickerState::new(&templates),
            templates,
            template_state,
            hovered_row: None,
            focused_row: None,
            inspector_splits: views::inspector::Splits::default(),
            widget_clipboard: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            typing: None,
            design: Design::default(),
            design_page: Default::default(),
            schema_page: Default::default(),
            rows_page: Default::default(),
            schema_layout: Default::default(),
            exported: Default::default(),
            exports_starting: true,
            export: Default::default(),
            moon_host: None,
            panes: views::editor_panes::new_state(ui::Settings::load().panes),
            flows: Vec::new(),
            flow_editor: Default::default(),
            flow_choices: Default::default(),

            run: logic::Run::with_database(),
            database: Default::default(),
            save_path: None,
            unsaved_changes: false,
            pending_new_project: false,
            file: Default::default(),
            live: Default::default(),
        };

        editor.regenerate_code();
        let open = match command::project_to_open() {
            Some(path) => match persistence::load_project(&path) {
                Ok(text) => Task::done(Message::ProjectLoaded(path, text)),
                Err(error) => Task::done(Message::PersistenceError(error)),
            },
            None => Task::none(),
        };

        (
            editor,
            Task::done(Message::RequestOpenWindow(WindowEnum::Editor)).chain(Task::done(
                Message::RequestOpenWindow(WindowEnum::Visualizer),
            ))
            .chain(open),
        )
    }

    fn theme(&self, window_id: window::Id) -> Theme {
        match self.windows.get(&window_id) {
            Some(window) if window.windowtype != WindowEnum::Editor => {
                self.project_theme().clone()
            }
            _ => self.settings.look.theme().clone(),
        }
    }

    /// The theme the project is drawn in, as opposed to the builder.
    fn project_theme(&self) -> &Theme {
        self.moon_host.as_ref().unwrap_or(&self.theme)
    }

    /// What the project goes by: its file's name, once it has one.
    fn project_name(&self) -> String {
        let file = self.save_path.as_ref().and_then(|path| path.file_stem());
        file.map_or_else(|| self.app_name.clone(), |name| name.to_string_lossy().into_owned())
    }

    fn saved(&self) -> navigation_bar::Saved {
        match (&self.save_path, self.unsaved_changes) {
            (None, _) => navigation_bar::Saved::Never,
            (_, true) => navigation_bar::Saved::Changed,
            (_, false) => navigation_bar::Saved::Yes,
        }
    }

    fn title(&self, window_id: window::Id) -> String {
        let base = self
            .windows
            .get(&window_id)
            .map(|w| w.config.title.clone())
            .unwrap_or_default();
        if let Some(path) = &self.save_path {
            let filename = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project");
            let modified = if self.unsaved_changes { "* " } else { "" };
            format!("{modified}{filename} — {base}")
        } else {
            base
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let selected = self.selected_view_id;
        let by_itself = matches!(
            message,
            Message::File(_) | Message::Live(_) | Message::Undo | Message::Redo | Message::ProjectLoaded(..)
        );
        let task = self.handle(message);
        if !by_itself && self.selected_view_id != selected {
            self.live.went_away();
        }
        if self.run.page.is_none() || self.selected_view_id != selected {
            self.run.page = Some(self.selected_view_id);
        }
        // A page can come or go without its code being written again.
        match self.run.views.keys().eq(self.views.keys()) {
            true => self.run.follow_selection(&self.views),
            false => self.follow(),
        }
        Task::batch([task, self.follow_database()])
    }

    /// Has the test database do what the preview is waiting for.
    fn follow_database(&mut self) -> Task<Message> {
        let unsaved = self.run.unsaved();
        let save = match unsaved.is_empty() {
            true => Task::none(),
            false => self
                .database
                .save(unsaved)
                .map(|saved| Message::Database(DatabaseAnswer::Saved(saved))),
        };
        let load = match self.run.wanted_rows() {
            None => Task::none(),
            Some(wanted) => {
                let asked = self.run.asked;
                self.database
                    .load(self.run.schema().clone(), wanted)
                    .map(move |rows| Message::Database(DatabaseAnswer::Rows(asked, Arc::new(rows))))
            }
        };
        // The tables may have changed under the page that shows them.
        let show = match self.sees_rows()
            && self.rows_page.schema != database::Schema::of(&self.type_system)
        {
            true => self.show_rows(),
            false => Task::none(),
        };
        Task::batch([save, load, show])
    }

    /// Whether the rows of a table are on screen.
    fn sees_rows(&self) -> bool {
        self.rows_page.open && self.selected_view == navigation_bar::ViewSelection::Schema
    }

    /// Reads the rows that are looked at again.
    fn show_rows(&mut self) -> Task<Message> {
        let schema = database::Schema::of(&self.type_system);
        self.rows_page.follow(schema.clone());
        self.database
            .show(schema, self.rows_page.table, self.rows_page.page)
            .map(|shown| Message::Database(DatabaseAnswer::Shown(shown)))
    }

    fn update_rows(&mut self, message: views::rows_page::Message) -> Task<Message> {
        use views::rows_page::Action;

        let changed = |done| Message::Database(DatabaseAnswer::Changed(done));
        let schema = database::Schema::of(&self.type_system);
        match self.rows_page.update(message) {
            None => Task::none(),
            Some(Action::Show) => self.show_rows(),
            Some(Action::Change(changes)) => self.database.change(schema, changes).map(changed),
            Some(Action::DeleteLeft(left)) => {
                self.database.delete_left(schema, left).map(changed)
            }
            Some(Action::Reset) => self.database.reset(schema).map(changed),
            Some(Action::StartWith(true)) => self
                .database
                .as_starting(schema)
                .map(|starting| Message::Database(DatabaseAnswer::Starting(starting))),
            Some(Action::StartWith(false)) => {
                self.database.start_with(None);
                self.regenerate_code();
                Task::none()
            }
            Some(Action::OpenFile) => Task::future(async {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Copy in a database")
                    .add_filter("SQLite", &["db", "sqlite", "sqlite3", "db3"])
                    .add_filter("Any file", &["*"])
                    .pick_file()
                    .await;
                match handle {
                    Some(file) => {
                        Message::Database(DatabaseAnswer::Found(database::other::read(file.path())))
                    }
                    None => Message::PersistenceError("Open cancelled".to_string()),
                }
            }),
        }
    }

    /// Makes a struct for every table of another database, and puts its rows
    /// into the test database.
    fn copy_in(&mut self, found: database::other::Found) -> Task<Message> {
        let (made, _) = self.edit_types(|app| database::other::add(&mut app.type_system, &found));
        let made = match made {
            Ok(made) => made,
            Err(problem) => {
                self.rows_page.note = Some((true, problem));
                return Task::none();
            }
        };
        let schema = database::Schema::of(&self.type_system);
        let rows = made.iter().zip(found.tables).flat_map(|(id, table)| {
            let sql = schema.table(*id).expect("it is kept").insert();
            let insert = move |values| database::store::Change { sql: sql.clone(), values };
            table.rows.into_iter().map(insert)
        });
        let rows: Vec<_> = rows.collect();
        let words = format!(
            "Copied {} rows in {} tables. The file itself was not changed. For a page that shows \
             them, pick a struct under Tables and make a list",
            rows.len(),
            made.len()
        );
        self.rows_page.table = made.first().copied();
        self.rows_page.page = 0;
        self.rows_page.note =
            Some((false, std::iter::once(words).chain(found.notes).collect::<Vec<_>>().join(". ")));
        self.database
            .change(schema, rows)
            .map(|done| Message::Database(DatabaseAnswer::Changed(done)))
    }

    fn export_bar(&self) -> full_code_view::ExportBar<'_> {
        let rows = self.database.starting().map(|starting| starting.rows.iter().map(Vec::len).sum());
        full_code_view::ExportBar {
            state: &self.export,
            name: &self.app_name,
            rows: rows.filter(|_| self.generated_files.contains_key("database.rs")),
            with_rows: self.exports_starting,
        }
    }

    fn update_export(&mut self, message: export::Message) -> Task<Message> {
        use export::Message as Export;

        let say = |message| {
            Message::ViewMessages(ViewMessage::WidgetTree(widget_tree::Message::Export(message)))
        };
        let changed = std::mem::take(&mut self.export.changed);
        self.export.note = None;
        match message {
            Export::Name(name) => {
                self.app_name = name;
                self.regenerate_code();
            }
            Export::WithRows(with) => {
                self.exports_starting = with;
                self.regenerate_code();
            }
            Export::Choose => {
                let last = self.export.folder.clone();
                return Task::future(async move {
                    let mut dialog = rfd::AsyncFileDialog::new().set_title("Export the project to");
                    if let Some(last) = last {
                        dialog = dialog.set_directory(last);
                    }
                    match dialog.pick_folder().await {
                        Some(folder) => say(Export::To(folder.path().to_path_buf())),
                        None => say(Export::Cancel),
                    }
                });
            }
            Export::To(chosen) => {
                let package = code_gen_version_two::package_name(&self.app_name);
                self.export.folder = Some(export::place(&chosen, &package));
                self.export_project(false);
            }
            Export::Replace if !changed.is_empty() => self.export_project(true),
            Export::Replace | Export::Cancel => {}
        }
        Task::none()
    }

    /// Writes the generated project to the chosen folder.
    fn export_project(&mut self, replace: bool) {
        let Some(folder) = self.export.folder.clone() else { return };
        match self.write_project(&folder, replace) {
            Ok(rows) => {
                let rows = match rows {
                    0 => String::new(),
                    1 => ". It comes with 1 starting row, which anybody who has it can read".to_string(),
                    rows => format!(
                        ". It comes with {rows} starting rows, which anybody who has it can read"
                    ),
                };
                let words = format!("Exported to {}{rows}", folder.display());
                self.export.note = Some((false, words));
            }
            Err(export::Refused::Changed(files)) => self.export.changed = files,
            Err(export::Refused::Because(why)) => self.export.note = Some((true, why)),
        }
    }

    /// Gives how many rows go with it.
    fn write_project(
        &mut self,
        folder: &std::path::Path,
        replace: bool,
    ) -> Result<usize, export::Refused> {
        let views: Vec<Uuid> = self.views.keys().copied().collect();
        let before = export::exported(folder, &views, &self.exported)?;
        if before != self.exported {
            self.exported = before;
            self.regenerate_code();
        }
        let mut files = self.generated_files.clone();
        let mut now = self.exported.clone();
        let mut rows = 0;
        if files.contains_key("database.rs") {
            let schema = database::Schema::of(&self.type_system);
            now = now.with(&schema);
            if let Some(starting) = self.database.starting().filter(|_| self.exports_starting) {
                let text = database::exported::starting_text(&starting, &schema)?;
                files.insert("starting.json".to_string(), text);
                rows = starting.rows.iter().map(Vec::len).sum();
            }
        }
        export::write(folder, &files, views, now.clone(), replace)?;
        if now != self.exported {
            self.exported = now;
            self.unsaved_changes = true;
        }
        Ok(rows)
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        println!("Message: {:?}", message);
        match message {
            Message::ViewMessages(view) => {
                match view {
                    ViewMessage::NavigationBar(msg) => match msg {
                        navigation_bar::Message::ActiveView(selection) => {
                            self.selected_view = selection;
                        }
                        navigation_bar::Message::NewProject => {
                            return Task::done(Message::NewProject);
                        }
                        navigation_bar::Message::OpenProject => {
                            return Task::done(Message::LoadProject);
                        }
                        navigation_bar::Message::SaveProject => {
                            return Task::done(Message::SaveProject);
                        }
                        navigation_bar::Message::SaveProjectAs => {
                            return Task::done(Message::SaveProjectAs);
                        }
                        navigation_bar::Message::Pane(kind) => {
                            return self.update(Message::ViewMessages(ViewMessage::EditorPanes(
                                editor_panes::Message::Toggle(kind),
                            )));
                        }
                        navigation_bar::Message::ForAnAi => {
                            let said = match &self.save_path {
                                Some(path) => command::guide::write_beside(path),
                                None => Err("Save the project first, so that an AI can find it.".to_string()),
                            };
                            self.file.news = Some(match said {
                                Ok(said) => follow::News::Done(said),
                                Err(problem) => follow::News::Problem(problem),
                            });
                        }
                    },
                    ViewMessage::WidgetTree(msg) => {
                        // The picker's open state belongs to the application,
                        // not the hierarchy, so it never reaches
                        // `widget_tree::update`.
                        let msg = match msg {
                            widget_tree::Message::Picker(picker_msg) => {
                                return self.handle_picker(picker_msg);
                            }
                            other => other,
                        };

                        if let widget_tree::Message::CodeTabSelected(file) = msg {
                            if self.active_code_tab != file {
                                self.active_code_tab = file;
                                self.update_code_view_content();
                            }
                            return Task::none();
                        }
                        if let widget_tree::Message::Export(msg) = msg {
                            return self.update_export(msg);
                        }
                        if let widget_tree::Message::CodeViewEdit(action) = msg {
                            match action {
                                text_editor::Action::Edit(_edit) => return Task::none(),
                                _ => {
                                    self.code_view_content.perform(action);
                                }
                            }
                            return Task::none();
                        }
                        if let widget_tree::Message::WidgetPreviewEdit(action) = msg {
                            match action {
                                text_editor::Action::Edit(_edit) => return Task::none(),
                                _ => {
                                    self.widget_preview_content.perform(action);
                                }
                            }
                            return Task::none();
                        }

                        if matches!(msg, widget_tree::Message::OpenEnumEditor) {
                            self.selected_view = navigation_bar::ViewSelection::Schema;
                            return Task::none();
                        }

                        let should_regenerate = matches!(
                            msg,
                            widget_tree::Message::TreeMove(_)
                                | widget_tree::Message::DeleteWidget(_)
                                | widget_tree::Message::AddPiece(_)
                                | widget_tree::Message::AddRow(..)
                                | widget_tree::Message::PropertyChanged(_, _)
                                | widget_tree::Message::SwapKind(_)
                        );

                        if should_regenerate {
                            self.push_undo();
                        }

                        let view = self
                            .views
                            .get_mut(&self.selected_view_id)
                            .expect("Selected view must exist");
                        let result = widget_tree::update(
                            msg,
                            &mut view.hierarchy,
                            &mut self.type_system,
                        );

                        if should_regenerate {
                            self.regenerate_code();
                        }
                        return result.map(|m| Message::ViewMessages(ViewMessage::WidgetTree(m)));
                    }
                    ViewMessage::ThemeBuilder(msg) => {
                        return self
                            .custom_styles
                            .update(msg)
                            .map(|m| Message::ViewMessages(ViewMessage::ThemeBuilder(m)));
                    }
                    ViewMessage::AddWidgets(msg) => {
                        self.push_undo();

                        let view = self
                            .views
                            .get_mut(&self.selected_view_id)
                            .expect("Selected view must exist");

                        let result =
                            add_widgets::update(&mut view.hierarchy, &mut self.type_system, msg);

                        self.regenerate_code();
                        return result.map(|m| Message::ViewMessages(ViewMessage::AddWidgets(m)));
                    }
                    ViewMessage::AddViews(msg) => {
                        // Every widget tree is drawn inside this panel, so a
                        // tree message arrives wrapped here rather than on
                        // `ViewMessage::WidgetTree` — the add-widget picker's
                        // included.
                        let msg = match msg {
                            // Hover is only ever about which row draws its
                            // actions, so it stops here rather than travelling
                            // down into the hierarchy.
                            add_views::Message::InTree(
                                view,
                                widget_tree::Message::RowEntered(row),
                            ) => {
                                self.hovered_row = Some((view, row));
                                return Task::none();
                            }
                            add_views::Message::InTree(view, widget_tree::Message::RowLeft(row)) => {
                                // Leaving A and entering B publish in no
                                // guaranteed order, so a late exit must not
                                // clear the hover B has already claimed.
                                if self.hovered_row == Some((view, row)) {
                                    self.hovered_row = None;
                                }
                                return Task::none();
                            }
                            // The picker of a view that was just left, which
                            // is closed already.
                            add_views::Message::InTree(
                                view,
                                widget_tree::Message::Picker(
                                    views::widget_picker::Message::Toggled(_, false),
                                ),
                            ) if view != self.selected_view_id => {
                                return Task::none();
                            }
                            // Rows go by a number that other views have, too, so
                            // the view has to be the selected one first.
                            add_views::Message::InTree(view, msg) => {
                                self.select_view(view);
                                add_views::Message::TreeMessage(msg)
                            }
                            add_views::Message::ViewSelected(view) => {
                                self.select_view(view);
                                return Task::none();
                            }
                            other => other,
                        };
                        let msg = match msg {
                            add_views::Message::Schema(msg) => {
                                return self
                                    .update(Message::ViewMessages(ViewMessage::SchemaPage(msg)));
                            }
                            add_views::Message::Template(msg) => {
                                return self.add_view_from(msg);
                            }
                            add_views::Message::TreeMessage(widget_tree::Message::Picker(
                                picker_msg,
                            )) => {
                                return self.handle_picker(picker_msg);
                            }
                            add_views::Message::TreeMessage(widget_tree::Message::RowFocused(
                                row,
                            )) => {
                                self.focused_row = row;
                                return Task::none();
                            }
                            add_views::Message::TreeMessage(
                                widget_tree::Message::IconGridScrolled(widget_id, start, snap),
                            ) => {
                                return self.slide_icon_grid(widget_id, start, snap);
                            }
                            other => other,
                        };

                        // Selection drives the inspector, and the inspector
                        // shows a widget's generated code beside its
                        // properties. That code used to be regenerated when the
                        // modal opened; now it follows the selection.
                        if let add_views::Message::TreeMessage(
                            widget_tree::Message::SelectWidgets(ids),
                        ) = &msg
                        {
                            if let (1, Some(&id)) = (ids.len(), ids.iter().next()) {
                                // A tree says nothing of a focus that is where
                                // it was before another view had it.
                                self.focused_row = Some(WidgetId(id));
                                self.update_widget_preview_content_for(WidgetId(id));
                            }
                        }

                        let should_regenerate = matches!(
                            &msg,
                            add_views::Message::AddView
                                | add_views::Message::RemoveView(_)
                                | add_views::Message::RenameView(_, _)
                                | add_views::Message::TreeMessage(
                                    widget_tree::Message::TreeMove(_)
                                        | widget_tree::Message::DeleteWidget(_)
                                        | widget_tree::Message::AddPiece(_)
                                        | widget_tree::Message::AddRow(..)
                                        | widget_tree::Message::PropertyChanged(_, _)
                                        | widget_tree::Message::SwapKind(_)
                                )
                        );

                        if should_regenerate {
                            self.push_undo();
                        }
                        if let add_views::Message::TreeMessage(widget_tree::Message::PropertyChanged(
                            widget,
                            data_structures::properties::messages::PropertyChange::BringPages,
                        )) = &msg
                        {
                            let view = self.selected_view_id;
                            let (changed, came) =
                                schema::bring_pages(&mut self.views, &mut self.flows, view, *widget);
                            if came || !changed.is_empty() {
                                self.undo_stack.last_mut().expect("just pushed").changed = changed;
                                self.regenerate_code();
                            } else {
                                self.undo_stack.pop();
                            }
                            return Task::none();
                        }
                        let names = schema::Names::new(&self.type_system, &self.views);

                        let result = add_views::update(
                            &mut self.views,
                            &mut self.selected_view_id,
                            &mut self.type_system,
                            msg,
                        );

                        if should_regenerate {
                            names.follow(&self.type_system, &mut self.views, &mut self.flows);
                            self.regenerate_code();
                        }
                        return result.map(|m| Message::ViewMessages(ViewMessage::AddViews(m)));
                    }
                    ViewMessage::EditorPanes(msg) => {
                        let before = self.settings.panes;
                        editor_panes::update(&mut self.panes, &mut self.settings.panes, msg);
                        return match before == self.settings.panes {
                            true => Task::none(),
                            false => self.save_settings(),
                        };
                    }
                    ViewMessage::InspectorSplit(divider, ratio) => {
                        self.inspector_splits.set(divider, ratio);
                        return Task::none();
                    }
                    ViewMessage::Design(msg) => {
                        self.push_undo();
                        if let Some(view) = self.views.get_mut(&self.selected_view_id) {
                            design_controls::update(msg, &mut view.hierarchy);
                        }
                        self.regenerate_code();
                        return Task::none();
                    }
                    ViewMessage::SchemaPage(views::schema_page::Message::OpenWidget(view_id, widget)) => {
                        if let Some(view) = self.views.get_mut(&view_id) {
                            view.hierarchy.set_selected_ids([widget].into());
                            self.selected_view_id = view_id;
                            self.selected_view = navigation_bar::ViewSelection::Main;
                            self.update_widget_preview_content();
                        }
                        return Task::none();
                    }
                    ViewMessage::SchemaPage(views::schema_page::Message::MakePage(id, shape)) => {
                        self.make_pages(id, &[shape]);
                        return Task::none();
                    }
                    ViewMessage::SchemaPage(views::schema_page::Message::Rows(msg)) => {
                        return self.update_rows(msg);
                    }
                    ViewMessage::SchemaPage(views::schema_page::Message::MakePages(id)) => {
                        self.make_pages(id, &templates::from_struct::Shape::ALL);
                        return Task::none();
                    }
                    ViewMessage::SchemaPage(views::schema_page::Message::SettleMissing(
                        view,
                        add,
                    )) => {
                        self.push_undo();
                        let settled = templates::from_struct::settle(
                            &mut self.views,
                            &self.type_system,
                            &mut self.flows,
                            view,
                            add,
                        );
                        if let Some(changed) = settled {
                            self.undo_stack.last_mut().expect("just pushed").changed = changed;
                            self.regenerate_code();
                        } else {
                            self.undo_stack.pop();
                        }
                        return Task::none();
                    }
                    ViewMessage::SchemaPage(msg) => {
                        if let Some(edit) = self.schema_page.edit_in(&msg) {
                            self.edit_schema(edit);
                            return Task::none();
                        }
                        self.unsaved_changes |= views::schema_page::update(
                            &mut self.schema_page,
                            &mut self.schema_layout,
                            msg,
                        );
                        return Task::none();
                    }
                    ViewMessage::DesignPage(msg) => {
                        if let Some(design) =
                            design_page::update(&mut self.design_page, &self.design, msg)
                        {
                            self.push_undo();
                            self.design = design;
                            self.regenerate_code();
                        }
                        return Task::none();
                    }
                    ViewMessage::Preview(msg) => {
                        self.refresh_run();
                        return preview::update(&mut self.run, msg)
                        .map(|m| Message::ViewMessages(ViewMessage::Preview(m)));
                    }
                    ViewMessage::Flows(msg) => {
                        let (flows, choices) = (&mut self.flows, &self.flow_choices);
                        if action_system::editor::update(flows, &mut self.flow_editor, choices, msg)
                        {
                            self.regenerate_code();
                        }
                        return Task::none();
                    }
                    ViewMessage::WindowSettings(msg) => {
                        if let settings_views::window_settings::Message::UpdateTheme(theme) = msg {
                            self.theme = theme;
                            self.custom_styles.theme(&self.theme);
                            self.regenerate_code();
                            return Task::none();
                        }

                        if let settings_views::window_settings::Message::UpdateLook(look) = msg {
                            self.settings.look = look;
                            return self.save_settings();
                        }

                        let touches_frame = settings_views::window_settings::touches_frame(&msg);

                        let result =
                            settings_views::window_settings::update(&mut self.windows, msg)
                                .map(|m| Message::ViewMessages(ViewMessage::WindowSettings(m)));

                        self.regenerate_code();

                        // The Visualizer previews the project's title bar, so
                        // its frame has to be rebuilt when those settings move.
                        if touches_frame {
                            return result.chain(self.sync_preview_frame());
                        }

                        return result;
                    }
                }
            }

            //window handles
            Message::WindowClosed(window_id) => {
                println!("Close window request, requested.");
                self.windows.remove(&window_id);

                // Both frames keep per-window state of their own; without this
                // they would hold hover and maximization for a window that is
                // gone. Neither knows which windows are the other's, and
                // releasing an id they never had is a no-op.
                let released = Task::batch([
                    self.frame
                        .update(FrameAction::WindowClosed(window_id), Message::Frame),
                    self.preview_frame
                        .update(FrameAction::WindowClosed(window_id), Message::Frame),
                ]);

                if self.windows.is_empty() {
                    return released.chain(iced::exit());
                }

                return released;
            }
            // Actions carry the window they came from, and each frame ignores
            // ids it does not know, so both get a look.
            Message::Frame(action) => {
                return Task::batch([
                    self.frame.update(action.clone(), Message::Frame),
                    self.preview_frame.update(action, Message::Frame),
                ]);
            }
            Message::RefreshRun => self.refresh_run(),
            Message::RequestOpenWindow(window_type) => {
                match window_type {
                    WindowEnum::Editor => {
                        let config = WindowConfig::editor();
                        let (_id, open) =
                            iced::window::open(self.frame.window_settings(config.settings));

                        return open.map(|id| Message::WindowOpened(id, WindowEnum::Editor));
                    }
                    WindowEnum::Visualizer => {
                        // Check if already exists
                        if let Some(window_id) = self
                            .windows
                            .iter()
                            .find(|(_, w)| w.windowtype == WindowEnum::Visualizer)
                            .map(|(id, _)| *id)
                        {
                            self.selected_window = Some(window_id);
                            return iced::Task::batch([
                                window::minimize(window_id, false),
                                window::gain_focus(window_id),
                            ]);
                        }

                        // Create new visualizer. It shows the project's frame,
                        // not the builder's, so its settings come from there.
                        let config = WindowConfig::visualizer();
                        let (_id, open) = iced::window::open(
                            self.preview_frame.window_settings(config.settings.clone()),
                        );

                        return open
                            .map(move |id| Message::WindowOpened(id, WindowEnum::Visualizer));
                    }
                }
            }
            Message::WindowOpened(window_id, window_type) => {
                let new_window = Window::new(window_id, window_type.clone());
                let uses_preview_frame = new_window.config.use_native_frame;
                self.windows.insert(window_id, new_window);

                // Once per window, on the frame that decorates it: on Windows
                // this installs the `WM_NCHITTEST` subclass the Snap Layout
                // flyout needs.
                return match window_type {
                    WindowEnum::Editor => self.frame.install(window_id).discard(),
                    WindowEnum::Visualizer if uses_preview_frame => {
                        self.preview_frame.install(window_id).discard()
                    }
                    WindowEnum::Visualizer => Task::none(),
                };
            }

            Message::NewProject => {
                let has_project = self.unsaved_changes || self.save_path.is_some();
                if !has_project {
                    let windows = std::mem::take(&mut self.windows);
                    let selected_window = self.selected_window;
                    // The windows survive the reset, so the frame that knows
                    // about them has to as well.
                    let frame = self.frame.clone();
                    let preview_frame = self.preview_frame.clone();
                    let (mut new_state, _) = Self::new();
                    new_state.windows = windows;
                    new_state.frame = frame;
                    new_state.preview_frame = preview_frame;
                    new_state.selected_window = selected_window;
                    *self = new_state;
                    return Task::none();
                }
                return Task::future(async {
                    let save = rfd::AsyncMessageDialog::new()
                        .set_title("New Project")
                        .set_description("Save changes before creating a new project?")
                        .set_buttons(rfd::MessageButtons::YesNoCancel)
                        .show()
                        .await;
                    match save {
                        rfd::MessageDialogResult::Yes => Message::SaveAndNewProject,
                        rfd::MessageDialogResult::No => Message::NewProjectDiscard,
                        _ => Message::PersistenceError("new project cancelled".to_string()),
                    }
                });
            }

            Message::Database(DatabaseAnswer::Rows(asked, rows)) => {
                self.run.loaded(asked, Arc::unwrap_or_clone(rows));
            }
            Message::Database(DatabaseAnswer::Saved(saved)) => {
                self.run.saved(saved);
                if self.sees_rows() {
                    return self.show_rows();
                }
            }
            Message::Database(DatabaseAnswer::Shown(shown)) => self.rows_page.shown(shown),
            Message::Database(DatabaseAnswer::Changed(changed)) => {
                self.rows_page.changed(&changed);
                // The preview has the rows from before.
                self.run.reload();
                return self.show_rows();
            }
            Message::Database(DatabaseAnswer::Starting(starting)) => {
                self.rows_page.note = Some(match starting {
                    Ok(starting) => {
                        self.database.start_with(Some(starting));
                        self.regenerate_code();
                        let words = "A reset puts these rows back, and the exported application \
                                     comes with them. They are saved in the project";
                        (false, words.to_string())
                    }
                    Err(problem) => (true, problem),
                });
            }
            Message::Database(DatabaseAnswer::Found(found)) => match found {
                Ok(found) => return self.copy_in(found),
                Err(problem) => self.rows_page.note = Some((true, problem)),
            },

            Message::NewProjectDiscard => {
                let windows = std::mem::take(&mut self.windows);
                let selected_window = self.selected_window;
                let frame = self.frame.clone();
                let preview_frame = self.preview_frame.clone();
                let (mut new_state, _) = Self::new();
                new_state.windows = windows;
                new_state.frame = frame;
                new_state.preview_frame = preview_frame;
                new_state.selected_window = selected_window;
                *self = new_state;
                return Task::none();
            }

            Message::SaveAndNewProject => {
                self.pending_new_project = true;
                return Task::done(Message::SaveProject);
            }

            Message::SaveProject => {
                if let Some(path) = self.save_path.clone() {
                    // Not over what somebody else did in the meantime.
                    if let Some(files) = follow::Files::read(&path)
                        && files != self.file.known
                    {
                        self.file_changed(files, true);
                        if self.file.news.is_some() {
                            self.pending_new_project = false;
                            return Task::none();
                        }
                    }
                    if let Err(e) = self.save_to_path(&path) {
                        // Starting over now would lose the project.
                        self.pending_new_project = false;
                        return Task::done(Message::PersistenceError(format!("Not saved: {e}")));
                    }
                    if self.pending_new_project {
                        return Task::done(Message::NewProjectDiscard);
                    }
                } else {
                    return Task::done(Message::SaveProjectAs);
                }
            }

            Message::SaveProjectAs => {
                return Task::future(async {
                    let handle = rfd::AsyncFileDialog::new()
                        .set_title("Save Project As")
                        .add_filter("Ad UI Project", &["adui"])
                        .save_file()
                        .await;
                    match handle {
                        Some(h) => Message::ProjectSaveReady(h.path().to_path_buf()),
                        None => Message::PersistenceError("Save cancelled".to_string()),
                    }
                });
            }

            Message::ProjectSaveReady(path) => {
                match self.save_to_path(&path) {
                    Ok(()) => {
                        let moved = self.database.moves_to(&path);
                        self.save_path = Some(path);
                        let moved =
                            moved.map(|moved| Message::Database(DatabaseAnswer::Saved(moved)));
                        return match self.pending_new_project {
                            true => moved.chain(Task::done(Message::NewProjectDiscard)),
                            false => moved,
                        };
                    }
                    Err(e) => {
                        self.pending_new_project = false;
                        return Task::done(Message::PersistenceError(format!("Not saved: {e}")));
                    }
                }
                if self.pending_new_project {
                    return Task::done(Message::NewProjectDiscard);
                }
            }

            Message::AddToFocusedRow => {
                let Some(row) = self.keyboard_row() else {
                    return Task::none();
                };

                // Ctrl+A is select-all inside a text field, and this listener
                // sees keys wherever they were typed — so it stands aside while
                // the picker's own search box is up.
                if self.widget_picker.is_open_for(row) {
                    return Task::none();
                }

                let view = self
                    .views
                    .get(&self.selected_view_id)
                    .expect("Selected view must exist");

                if add_widgets::get_available_types(&view.hierarchy, &row).is_empty() {
                    return Task::none();
                }

                return self.handle_picker(views::widget_picker::Message::Toggled(row, true));
            }

            Message::EditFocusedRow => {
                let Some(row) = self.keyboard_row() else {
                    return Task::none();
                };

                let view = self
                    .views
                    .get_mut(&self.selected_view_id)
                    .expect("Selected view must exist");

                view.hierarchy
                    .set_selected_ids(std::collections::HashSet::from([row]));

                self.update_widget_preview_content_for(row);

                return Task::none();
            }

            Message::PickerHighlight(delta) => {
                let Some(parent) = self.widget_picker.open_for() else {
                    return Task::none();
                };

                let count = self.picker_matches(parent).len();
                self.widget_picker.move_highlight(delta, count);

                // The highlight is no use off the bottom of the list.
                return iced::widget::operation::scrollable::snap_to(
                    views::widget_picker::LIST_ID,
                    iced::widget::operation::scrollable::RelativeOffset {
                        x: Some(0.0),
                        y: Some(self.widget_picker.scroll_offset(count)),
                    },
                    iced::widget::operation::Animation::Instant,
                );
            }

            Message::DeleteFocusedRow => {
                let Some(row) = self.keyboard_row() else {
                    return Task::none();
                };

                // Delete is a plain key, so it arrives from wherever it was
                // pressed — including a text field the user is editing. Only
                // act when nothing is asking for typed input.
                if self.widget_picker.open_for().is_some() {
                    return Task::none();
                }

                self.push_undo();

                let view = self
                    .views
                    .get_mut(&self.selected_view_id)
                    .expect("Selected view must exist");

                if view.hierarchy.delete_widget(row).is_ok() {
                    self.focused_row = None;
                    self.regenerate_code();
                } else {
                    // Nothing happened, so nothing to undo.
                    self.undo_stack.pop();
                }

                return Task::none();
            }

            Message::Undo => {
                if let Some(step) = self.undo_stack.pop() {
                    let mut now = self.undo_step();
                    if let Some(whole) = &step.whole {
                        now.whole = self.whole();
                        let task = self.restore_whole(whole);
                        self.redo_stack.push(now);
                        return task;
                    }
                    now.flows = self
                        .flows
                        .extract_if(.., |flow| step.flows.iter().any(|made| made.id == flow.id))
                        .collect();
                    now.changed = self.swap_flows(&step.changed);
                    self.restore(step);
                    self.redo_stack.push(now);
                }
                return Task::none();
            }

            Message::Redo => {
                if let Some(mut step) = self.redo_stack.pop() {
                    let mut now = self.undo_step();
                    if let Some(whole) = &step.whole {
                        now.whole = self.whole();
                        let task = self.restore_whole(whole);
                        self.undo_stack.push(now);
                        return task;
                    }
                    now.flows = step.flows.clone();
                    now.changed = self.swap_flows(&step.changed);
                    self.flows.append(&mut step.flows);
                    self.restore(step);
                    self.undo_stack.push(now);
                }
                return Task::none();
            }

            Message::CopyFocusedRow => {
                let Some(row) = self.keyboard_row() else {
                    return Task::none();
                };

                let view = self
                    .views
                    .get(&self.selected_view_id)
                    .expect("Selected view must exist");

                let Some(widget) = view.hierarchy.get_widget_by_id(row) else {
                    return Task::none();
                };

                // A `Widget` is not `Clone` — `Properties` carries a pile of
                // iced types that have no business growing that bound — but the
                // whole tree is `Serialize`, for saving. So the copy is JSON,
                // through the same `serde_iced` helpers a project file uses.
                match serde_json::to_string(widget) {
                    Ok(json) => self.widget_clipboard = Some(json),
                    Err(error) => {
                        return Task::done(Message::PersistenceError(format!(
                            "Could not copy widget: {error}"
                        )));
                    }
                }

                return Task::none();
            }

            Message::PasteIntoFocusedRow => {
                let (Some(row), Some(json)) = (self.keyboard_row(), self.widget_clipboard.clone())
                else {
                    return Task::none();
                };

                let subtree: data_structures::types::types::Widget =
                    match serde_json::from_str(&json) {
                        Ok(widget) => widget,
                        Err(error) => {
                            return Task::done(Message::PersistenceError(format!(
                                "Could not paste widget: {error}"
                            )));
                        }
                    };

                // Taken before the tree changes. A refused paste takes it off
                // again, so it leaves no step to undo.
                self.push_undo();

                let view = self
                    .views
                    .get_mut(&self.selected_view_id)
                    .expect("Selected view must exist");

                // Into the focused row if it will take it, otherwise beside it.
                // Copying a button to paste three more of them means aiming at
                // one of the buttons, not at the row above them.
                let target = if view.hierarchy.can_add_child(row, subtree.widget_type) {
                    let index = view
                        .hierarchy
                        .get_widget_by_id(row)
                        .map_or(0, |widget| widget.children.len());

                    Some((row, index))
                } else {
                    view.hierarchy.find_parent_id(row).map(|parent| {
                        let index = view
                            .hierarchy
                            .get_widget_by_id(parent)
                            .and_then(|widget| {
                                widget.children.iter().position(|child| child.id == row)
                            })
                            .map_or(0, |position| position + 1);

                        (parent, index)
                    })
                };

                let Some((parent, index)) = target else {
                    self.undo_stack.pop();
                    return Task::none();
                };

                match view.hierarchy.insert_subtree(parent, subtree, index) {
                    Ok(_) => self.regenerate_code(),
                    Err(error) => {
                        self.undo_stack.pop();
                        return Task::done(Message::PersistenceError(error));
                    }
                }

                return Task::none();
            }

            Message::LoadProject => {
                return Task::future(async {
                    let handle = rfd::AsyncFileDialog::new()
                        .set_title("Open Project")
                        .add_filter("Ad UI Project", &["adui"])
                        .pick_file()
                        .await;
                    match handle {
                        Some(h) => {
                            let path = h.path().to_path_buf();
                            match persistence::load_project(&path) {
                                Ok(json) => Message::ProjectLoaded(path, json),
                                Err(e) => Message::PersistenceError(e),
                            }
                        }
                        None => Message::PersistenceError("Open cancelled".to_string()),
                    }
                });
            }

            Message::ProjectLoaded(path, json) => match persistence::open_project(&path, &json) {
                Ok(data) => {
                    let windows = std::mem::take(&mut self.windows);
                    let frame = self.frame.clone();
                    let preview_frame = self.preview_frame.clone();
                    let loaded_window = data.window.clone();

                    *self = Self::from_project_data(data);
                    self.windows = windows;
                    self.frame = frame;
                    self.preview_frame = preview_frame;
                    self.database.goes_to(&path);

                    if let Some(config) = loaded_window {
                        self.apply_generated_window_config(config);
                    }
                    let rows = follow::Files::read(&path).and_then(|files| files.rows);
                    self.save_path = Some(path);
                    self.is_as_in(follow::Files { text: json, rows });

                    // The loaded project may want a different title bar than
                    // the one on screen.
                    return self.sync_preview_frame();
                }
                Err(e) => {
                    self.file.news = Some(follow::News::Problem(format!(
                        "{} does not open.\n{e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )));
                }
            },

            Message::File(message) => return self.update_file(message),
            Message::Live(live::Message::TakeBack) => return self.take_back(),
            Message::Live(message) => {
                self.live.update(message);
                self.mark_fresh();
            }

            Message::PersistenceError(msg) => {
                if !msg.ends_with("cancelled") {
                    self.file.news = Some(follow::News::Problem(msg));
                }
            }
        }

        Task::none()
    }

    fn view<'a>(&'a self, window_id: window::Id) -> Element<'a, Message> {
        let _selected_window = match self.selected_window {
            Some(selected_window) => self.windows.get(&selected_window),
            None => None,
        };
        let view = match self.selected_view {
            navigation_bar::ViewSelection::Main => self.main_panes(),
            navigation_bar::ViewSelection::Code => full_code_view::view(
                Some(self.export_bar()),
                &self.generated_files,
                &self.active_code_tab,
                &self.code_view_content,
            )
            .map(|msg| Message::ViewMessages(ViewMessage::WidgetTree(msg)))
            .boxed(),
            navigation_bar::ViewSelection::Schema if self.rows_page.open => {
                views::rows_page::view(&self.rows_page, self.database.starting().is_some())
                    .map(|msg| {
                        let msg = views::schema_page::Message::Rows(msg);
                        Message::ViewMessages(ViewMessage::SchemaPage(msg))
                    })
                    .boxed()
            }
            navigation_bar::ViewSelection::Schema => {
                views::schema_page::view(
                    &self.schema_page,
                    &self.type_system,
                    &self.schema_layout,
                )
                    .map(|msg| Message::ViewMessages(ViewMessage::SchemaPage(msg)))
                    .boxed()
            }
            navigation_bar::ViewSelection::Design => {
                design_page::view(&self.design_page, &self.design, &self.custom_styles)
                    .map(|msg| Message::ViewMessages(ViewMessage::DesignPage(msg)))
                    .boxed()
            }
            navigation_bar::ViewSelection::ThemeBuilder => self
                .custom_styles
                .view(&self.theme)
                .map(|msg| Message::ViewMessages(ViewMessage::ThemeBuilder(msg))).boxed(),
            navigation_bar::ViewSelection::Settings => {
                settings_views::window_settings::view(
                    &self.windows,
                    &self.views,
                    &self.theme,
                    self.settings.look,
                )
                .map(|msg| Message::ViewMessages(ViewMessage::WindowSettings(msg)))
                .boxed()
            }
            navigation_bar::ViewSelection::Actions => {
                action_system::editor::view(
                    &self.flows,
                    &self.flow_editor,
                    &self.flow_choices,
                    &self.run,
                )
                    .map(|msg| Message::ViewMessages(ViewMessage::Flows(msg)))
                    .boxed()
            }

        };

        let Some(window) = self.windows.get(&window_id) else {
            // No frame here: a window the builder does not know about has no
            // title to draw, and this is the one place that says so.
            return container(column![text(format!(
                "Something has gone terribly wrong. Window Id: {:?}",
                window_id
            ))])
            .boxed();
        };

        let content: Element<'a, Message> = match window.windowtype {
            WindowEnum::Editor => {
                use navigation_bar::ViewSelection as Page;

                // The graphs go to the edge; everything else keeps off it.
                let room = match self.selected_view {
                    Page::Actions | Page::Schema => 0,
                    Page::Main => 6,
                    _ => 12,
                };
                let content =
                    container(view).padding(room).height(Length::Fill).width(Length::Fill);
                let around = |it: Element<'a, navigation_bar::Message>| {
                    it.map(|message| Message::ViewMessages(ViewMessage::NavigationBar(message)))
                };

                let page = column![around(navigation_bar::project(
                    self.project_name(),
                    self.saved(),
                    (self.selected_view == Page::Main).then_some(self.settings.panes),
                ))]
                .extend(self.file.news.as_ref().map(|news| {
                    follow::view(news, self.save_path.as_deref()).map(Message::File).boxed()
                }))
                .extend(self.live.view().map(|line| line.map(Message::Live).boxed()))
                .push(content.boxed());

                row![around(navigation_bar::pages(&self.selected_view)), rule::vertical(1), page]
                    .boxed()
            }
            WindowEnum::Visualizer => {
                self.project_window(window.view_to_display(self.selected_view_id))
            }
        };

        match window.windowtype {
            // The builder's own chrome.
            WindowEnum::Editor => {
                self.frame
                    .view(window_id, window.title(), None, None, content, Message::Frame)
            }

            // The project's chrome, or the platform's when the project has not
            // asked for one — the Visualizer is standing in for the generated
            // application, so it shows what that application would show.
            WindowEnum::Visualizer => {
                if !window.config.use_native_frame {
                    return content;
                }

                let title_bar = window
                    .config
                    .title_bar_view_id
                    .and_then(|view_id| self.run.views.get(&view_id))
                    .map(|title_view| {
                        preview::view(
                            &title_view.hierarchy,
                            self.project_theme(),
                            &self.custom_styles,
                            false,
                            &self.run.views,
                            Some(title_view.id),
                            &self.type_system,
                        )
                        .map(|msg| Message::ViewMessages(ViewMessage::Preview(msg)))
                        .boxed()
                    });

                self.preview_frame.view(
                    window_id,
                    &self.app_name,
                    None,
                    title_bar,
                    content,
                    Message::Frame,
                )
            }
        }
    }

    /// Rebuilds the Visualizer's frame from the project's settings.
    ///
    /// Returns the tasks that make the window agree with them: the platform
    /// decorations may have to be flipped, and on Windows the `WM_NCHITTEST`
    /// subclass pointed at the new frame.
    fn sync_preview_frame(&mut self) -> Task<Message> {
        let Some((window_id, window)) = self
            .windows
            .iter()
            .find(|(_, window)| window.windowtype == WindowEnum::Visualizer)
        else {
            return Task::none();
        };

        let window_id = *window_id;
        let custom = window.config.use_native_frame;
        let was_custom = self.preview_frame.decoration_mode().uses_custom_frame();
        let config = window.config.native_frame.to_config(custom);

        if self.preview_frame.config() == config {
            return Task::none();
        }
        self.preview_frame = NativeFrame::new(config);

        // The window tells the frame installed on it where the mouse is, and
        // asks it where its buttons are: that has to be the one drawn now.
        let installed = match custom {
            true => self.preview_frame.install(window_id).discard(),
            false => Task::none(),
        };
        match custom == was_custom {
            true => installed,
            false => installed.chain(window::toggle_decorations(window_id)),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch(vec![
            event::listen_with(handle_event),
            self.frame.subscription().map(Message::Frame),
            self.preview_frame.subscription().map(Message::Frame),
            self.signals(),
            match &self.save_path {
                Some(path) => follow::watch(path).map(Message::File),
                None => Subscription::none(),
            },
            match self.live.build.as_ref().filter(|build| !build.fresh.is_empty()) {
                Some(build) => iced::time::every(live::OUTLINED)
                    .with(build.steps)
                    .map(|(steps, _)| Message::Live(live::Message::Faded(steps))),
                None => Subscription::none(),
            },
            match self.run.is_stale() {
                true => iced::time::every(REFRESH_AFTER).map(|_| Message::RefreshRun),
                false => Subscription::none(),
            },
        ])
    }

    /// The project's own timers and shortcuts. The shortcuts work in the
    /// project's window, where they cannot be meant for the builder.
    fn signals(&self) -> Subscription<Message> {
        use action_system::flow::Trigger;

        fn pressed(
            (window, flow, keys): (window::Id, Uuid, action_system::flow::Keys),
            event: (window::Id, keyboard::Key, keyboard::Modifiers),
        ) -> Option<Message> {
            (event.0 == window && keys.are(&event.1, event.2)).then(|| signal(flow))
        }
        fn signal(flow: Uuid) -> Message {
            Message::ViewMessages(ViewMessage::Preview(preview::Message::Signal(flow)))
        }

        let window = self
            .windows
            .iter()
            .find(|(_, window)| window.windowtype == WindowEnum::Visualizer)
            .map(|(id, _)| *id);
        let Some(window) = window else {
            return Subscription::none();
        };
        Subscription::batch(self.run.signals.iter().map(|(flow, trigger)| match trigger {
            Trigger::Timer { interval_ms } => {
                iced::time::every(std::time::Duration::from_millis((*interval_ms).max(10)))
                    .with(*flow)
                    .map(|(flow, _)| signal(flow))
            }
            Trigger::Keys(keys) => event::listen_with(|event, _, window| match event {
                event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    Some((window, key, modifiers))
                }
                _ => None,
            })
            .with((window, *flow, keys.clone()))
            .filter_map(|(wanted, event)| pressed(wanted, event)),
            _ => Subscription::none(),
        }))
    }

    fn regenerate_code(&mut self) {
        self.unsaved_changes = true;
        // Pasting can make one.
        schema::break_loops(&mut self.views);
        schema::put_main_outside(&mut self.views, &mut self.flows);

        for (id, view) in &mut self.views {
            view.hierarchy.refresh_looks(&self.design);
            view.hierarchy.pressed = logic::parts::pressed_in(*id, &self.flows);
        }
        self.moon_host = (self.design.system == design_system::DesignSystem::Moonveil)
            .then(|| design_system::moonveil::host_theme(&self.design.moon_theme.theme()));

        use crate::code_gen_version_two::CodeGeneratorV2;

        let mut generator = CodeGeneratorV2::new(
            &self.views,
            &self.windows,
            &self.theme,
            &self.type_system,
            &self.flows,
        );

        generator.set_app_name(self.app_name.clone());
        generator.set_design(&self.design);
        generator.set_database(&self.exported, self.exports_starting && self.database.starting().is_some());

        if let Some(project) = generator.project() {
            self.flow_choices = action_system::node_body::Choices::gather(&project, &self.flows);
        }
        let widget_state = generator.widget_state();
        self.flow_editor.follow(&self.flows);
        let lists: Vec<_> =
            self.views.keys().map(|view| (*view, self.flow_choices.lists(*view))).collect();
        self.generated_files = generator.generate_project_structure(&self.custom_styles);
        self.schema_page.refresh(
            &self.type_system,
            &self.views,
            &widget_state,
            &mut self.schema_layout,
        );
        for (view, lists) in lists {
            if let Some(view) = self.views.get_mut(&view) {
                view.hierarchy.lists = lists;
            }
        }
        self.update_code_view_content();
        self.update_widget_preview_content();

        self.follow();
    }

    /// Shows the project as it is now in the preview.
    fn follow(&mut self) {
        self.run.follow(&self.views);
        self.mark_fresh();
        for (id, view) in &mut self.run.views {
            view.hierarchy.refresh_looks(&self.design);
            view.hierarchy.pressed = logic::parts::pressed_in(*id, &self.flows);
        }
    }

    /// The project in use, with what it keeps underneath.
    fn project_window(&self, view_id: Uuid) -> Element<'_, Message> {
        // The project may have gone to another page by itself.
        let view_id = match view_id == self.selected_view_id {
            true => self.run.page.filter(|id| self.views.contains_key(id)).unwrap_or(view_id),
            false => view_id,
        };
        let page = match self.run.views.get(&view_id) {
            Some(view) => preview::view(
                &view.hierarchy,
                self.project_theme(),
                &self.custom_styles,
                self.views.get(&view_id).is_some_and(|view| view.show_widget_bounds),
                &self.run.views,
                Some(view.id),
                &self.type_system,
            )
            .boxed(),
            None => iced::widget::space().boxed(),
        };
        column![
            container(page).width(Length::Fill).height(Length::Fill),
            state_panel::view(&self.run),
        ]
        .map(|msg| Message::ViewMessages(ViewMessage::Preview(msg)))
        .boxed()
    }

    /// Gives the preview the project's logic as it is now.
    fn refresh_run(&mut self) {
        if !self.run.is_stale() {
            return;
        }
        let mut generator = code_gen_version_two::CodeGeneratorV2::new(
            &self.views,
            &self.windows,
            &self.theme,
            &self.type_system,
            &self.flows,
        );
        self.run.refresh(&mut generator);
    }

    fn update_code_view_content(&mut self) {
        let code = self
            .generated_files
            .get(&self.active_code_tab)
            .or_else(|| self.generated_files.get("main.rs"))
            .cloned()
            .unwrap_or_default();
        self.code_view_content = text_editor::Content::with_text(&code);
    }

    /// Keeps what is remembered on this computer.
    fn save_settings(&self) -> Task<Message> {
        match self.settings.save() {
            Ok(()) => Task::none(),
            Err(error) => Task::done(Message::PersistenceError(error)),
        }
    }

    fn update_widget_preview_content(&mut self) {
        use crate::code_gen_version_two::CodeGeneratorV2;

        let view = match self.views.get(&self.selected_view_id) {
            Some(v) => v,
            None => return,
        };
        let selected = view
            .hierarchy
            .get_single_selected()
            .unwrap_or(view.hierarchy.root());
        let mut generator =
            CodeGeneratorV2::new_single(&view.hierarchy, &self.theme, &self.type_system);
        let code = generator.generate_widget_code_rewrite(selected.id, &self.custom_styles);
        self.widget_preview_content = text_editor::Content::with_text(&code);
    }

    /// The Main view: tree, inspector and code as resizable panes.
    ///
    /// Each pane's body is built inside the closure rather than passed in,
    /// because `PaneGrid::new` takes an `Fn` and calls it once per pane — an
    /// element built outside could only be handed to one of them.
    fn main_panes<'a>(&'a self) -> Element<'a, Message> {
        use iced::widget::pane_grid::{self, PaneGrid};
        use views::editor_panes::PaneKind;

        let selected_view = self
            .views
            .get(&self.selected_view_id)
            .expect("Selected view must exist");

        let grid = PaneGrid::new(&self.panes, move |pane, kind, is_maximized| {
            let body: Element<'a, Message> = match kind {
                PaneKind::Tree => add_views::view(
                    &self.views,
                    &self.type_system,
                    &self.schema_page,
                    &self.widget_picker,
                    self.hovered_row,
                )
                .map(|msg| Message::ViewMessages(ViewMessage::AddViews(msg)))
                .boxed(),

                // The inspector scrolls its own properties region, between its
                // own dividers — a scrollable out here would be a second one
                // around the first.
                PaneKind::Inspector => inspector::view(
                    &selected_view.hierarchy,
                    &self.type_system,
                    self.settings.look.theme(),
                    &self.views,
                    &self.custom_styles,
                    &self.widget_preview_content,
                    selected_view.id,
                    self.inspector_splits,
                    self.settings.panes.widget_code,
                    &self.design,
                    &self.template_state,
                )
                .map(|msg| match msg {
                    // A single widget's controls are the same `PropertyChanged`
                    // messages the modal used to send, and they reach the
                    // hierarchy through the tree.
                    inspector::Message::Single(msg) => Message::ViewMessages(
                        ViewMessage::AddViews(add_views::Message::TreeMessage(msg)),
                    ),
                    inspector::Message::Batch(msg) => {
                        Message::ViewMessages(ViewMessage::AddWidgets(msg))
                    }
                    inspector::Message::Design(msg) => {
                        Message::ViewMessages(ViewMessage::Design(msg))
                    }
                    inspector::Message::Template(msg) => {
                        Message::ViewMessages(ViewMessage::AddViews(add_views::Message::Template(msg)))
                    }
                    inspector::Message::ToggleCode => Message::ViewMessages(
                        ViewMessage::EditorPanes(editor_panes::Message::ToggleWidgetCode),
                    ),
                    inspector::Message::SplitMoved(divider, ratio) => Message::ViewMessages(
                        ViewMessage::InspectorSplit(divider, ratio),
                    ),
                }).boxed(),

                PaneKind::Code => full_code_view::view(
                    None,
                    &self.generated_files,
                    &self.active_code_tab,
                    &self.code_view_content,
                )
                .map(|msg| Message::ViewMessages(ViewMessage::WidgetTree(msg))).boxed(),
            };

            // The title bar is also the drag handle: a pane can only be
            // rearranged by something the cursor can grab.
            let new_view = matches!(kind, PaneKind::Tree).then(|| {
                let picker = views::template_picker::view(
                    &self.templates,
                    &self.type_system,
                    &self.template_state,
                );
                picker.map(|msg| {
                    Message::ViewMessages(ViewMessage::AddViews(add_views::Message::Template(msg)))
                })
            });
            let resize = match is_maximized {
                true => icon::minimize_2(),
                false => icon::maximize_2(),
            };
            let resize = button(resize.size(ui::SMALL)).style(button::text).padding(6).on_press(
                Message::ViewMessages(ViewMessage::EditorPanes(
                    editor_panes::Message::ToggleMaximize(pane),
                )),
            );
            let hide = (self.settings.panes.panes().count() > 1).then(|| {
                let hide = button(icon::x().size(ui::SMALL)).style(button::text).padding(6).on_press(
                    Message::ViewMessages(ViewMessage::EditorPanes(
                        editor_panes::Message::Toggle(*kind),
                    )),
                );
                hint(hide, "Hide. The buttons at the top show it again.")
                    .position(tooltip::Position::Bottom)
            });
            // As tall as the buttons beside it, so that they are on one line.
            let title = container(text(kind.title()).size(ui::BODY)).center_y(28);
            let title_bar = pane_grid::TitleBar::new(title)
                .controls(pane_grid::Controls::new(
                    container(row![new_view, resize, hide].spacing(2).align_y(iced::Alignment::Center))
                        .center_y(28),
                ))
                .always_show_controls()
                .padding(iced::padding::left(10).right(6).top(4).bottom(2));

            pane_grid::Content::new(body)
                .title_bar(title_bar)
                .style(container::pane)
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .spacing(6)
        .min_size(140.0)
        .on_resize(8.0, |event| {
            Message::ViewMessages(ViewMessage::EditorPanes(
                editor_panes::Message::Resized(event),
            ))
        })
        .on_drag(|event| {
            Message::ViewMessages(ViewMessage::EditorPanes(
                editor_panes::Message::Dragged(event),
            ))
        });

        grid.boxed()
    }

    /// Everything the add-widget picker can report.
    ///
    /// Lives here rather than in `widget_tree::update` because the open flag is
    /// application state, and because adding a child has to regenerate code.
    /// Reachable from two arms — the tree is drawn inside the views panel, so
    /// its messages usually arrive wrapped in `AddViews`.
    fn handle_picker(&mut self, message: views::widget_picker::Message) -> Task<Message> {
        use views::widget_picker::Message as Picker;

        match message {
            // The `+` only needs to look pressable; the popover reports the
            // toggle itself. See `widget_picker::Message::TriggerPressed`.
            Picker::TriggerPressed => {}
            Picker::Toggled(widget_id, true) => {
                self.widget_picker.open(widget_id);

                // Opening on the keyboard is the point: the search box takes
                // the next keystroke.
                return iced::widget::operation::focus(views::widget_picker::SEARCH_INPUT_ID);
            }
            Picker::Toggled(widget_id, false) => {
                self.widget_picker.close(widget_id);
            }
            Picker::QueryChanged(query) => {
                self.widget_picker.set_query(query);
            }
            Picker::Picked(parent_id, pick) => {
                return self.add_from_picker(parent_id, pick);
            }
            Picker::SubmitHighlighted(parent_id) => {
                // Resolved now rather than when the box was drawn: adding a
                // child can change what the branch will accept next.
                let matches = self.picker_matches(parent_id);

                let Some(pick) = matches.get(self.widget_picker.highlight()) else {
                    return Task::none();
                };

                return self.add_from_picker(parent_id, pick.clone());
            }
        }

        Task::none()
    }

    /// Goes to another view. What is known of rows is about the one before.
    fn select_view(&mut self, view: Uuid) {
        if self.selected_view_id != view && self.views.contains_key(&view) {
            self.selected_view_id = view;
            self.focused_row = None;
            self.widget_picker.dismiss();
            self.update_widget_preview_content();
        }
    }

    /// The one widget the inspector is showing.
    fn selected_widget(&self) -> Option<&data_structures::types::types::Widget> {
        let hierarchy = &self.views.get(&self.selected_view_id)?.hierarchy;
        let mut ids = hierarchy.selected_ids().iter();
        match (ids.next(), ids.next()) {
            (Some(id), None) => hierarchy.get_widget_by_id(*id),
            _ => None,
        }
    }

    /// A widget of the selected view with what makes it work.
    fn template_of(&self, widget: WidgetId, others: bool) -> Result<templates::whole::Whole, String> {
        let from = templates::whole::From {
            views: &self.views,
            types: &self.type_system,
            flows: &self.flows,
            design: &self.design,
        };
        templates::whole::Whole::take(from, self.selected_view_id, widget, others)
    }

    /// What to suggest calling a template made from a widget.
    fn template_name(&self, widget: &data_structures::types::types::Widget) -> String {
        let page = &self.views[&self.selected_view_id];
        title_of(widget).unwrap_or_else(|| match page.hierarchy.root().id == widget.id {
            true => page.name.clone(),
            false => widget.widget_type.label().to_string(),
        })
    }

    /// Looks up what the selected widget would take along as a template.
    fn look_what_comes_along(&mut self) {
        let Some(id) = self.selected_widget().map(|widget| widget.id) else {
            return;
        };
        let is_page = self.views[&self.selected_view_id].hierarchy.root().id == id;
        let all = self.template_of(id, is_page).map(|whole| whole.brings()).unwrap_or_default();
        let alone = self.template_of(id, false).map(|whole| whole.brings()).unwrap_or_default();
        self.template_state.leads_to = all.pages.clone();
        self.template_state.brings = if self.template_state.alone { alone } else { all };
    }

    /// Saves the selected widget as a template, for every project.
    fn save_template(&mut self) {
        let Some(name) = self.template_state.saving.clone() else {
            return;
        };
        let Some(widget) = self.selected_widget() else {
            return;
        };

        let whole = match self.template_of(widget.id, !self.template_state.alone) {
            Ok(whole) => whole,
            Err(problem) => {
                self.template_state.problem = Some(problem);
                return;
            }
        };
        let saved = templates::own::from_widget(&name, widget, Some(whole)).and_then(|template| {
            if let Some(path) = templates::own::path() {
                templates::own::add(&path, &template)?;
            }
            Ok(template)
        });
        match saved {
            Ok(template) => {
                self.templates.push(template);
                self.widget_picker.offer(&self.templates);
                self.template_state.saving = None;
                self.template_state.problem = None;
            }
            Err(problem) => self.template_state.problem = Some(problem),
        }
    }

    /// Makes a page from a struct and shows it.
    fn make_pages(&mut self, struct_id: Uuid, shapes: &[templates::from_struct::Shape]) {
        self.push_undo();
        let mut first = None;
        for shape in shapes {
            let made = templates::from_struct::insert(
                &mut self.views,
                &mut self.selected_view_id,
                &self.type_system,
                &self.flows,
                struct_id,
                *shape,
            );
            let Some(flows) = made else {
                self.undo_stack.pop();
                return;
            };
            first = first.or(Some(self.selected_view_id));
            self.undo_stack.last_mut().expect("just pushed").flows.extend(flows.clone());
            self.flows.extend(flows);
        }
        self.selected_view_id = first.unwrap_or(self.selected_view_id);

        self.focused_row = None;
        self.selected_view = navigation_bar::ViewSelection::Main;
        self.regenerate_code();
    }

    /// Adds a view, blank or from a template, as one step to undo.
    fn add_view_from(&mut self, message: views::template_picker::Message) -> Task<Message> {
        use templates::Place;
        use views::template_picker::Message as Picker;

        let id = match message {
            Picker::TriggerPressed => return Task::none(),
            Picker::Toggled(open) => {
                self.template_state.toggle(open);
                return Task::none();
            }
            Picker::AskToRemove(id) => {
                self.template_state.ask_to_remove(id);
                return Task::none();
            }
            Picker::Remove(id) => {
                let removed = match templates::own::path() {
                    Some(path) => templates::own::remove(&path, &id),
                    None => Ok(()),
                };
                if removed.is_ok() {
                    self.templates.retain(|template| template.id != id);
                    self.widget_picker.offer(&self.templates);
                }
                self.template_state.problem = removed.err();
                return Task::none();
            }
            Picker::SaveToggled(open) => {
                self.template_state.saving =
                    open.then(|| self.selected_widget().map(|widget| self.template_name(widget))).flatten();
                if self.template_state.saving.is_some() {
                    self.template_state.alone = false;
                    self.look_what_comes_along();
                    return iced::widget::operation::focus(views::template_picker::SAVE_INPUT_ID);
                }
                return Task::none();
            }
            Picker::SaveAs(name) => {
                self.template_state.saving = Some(name);
                return Task::none();
            }
            Picker::WithPages(with) => {
                self.template_state.alone = !with;
                self.look_what_comes_along();
                return Task::none();
            }
            Picker::Save => {
                self.save_template();
                return Task::none();
            }
            Picker::Blank => {
                self.template_state.toggle(false);
                return self.update(Message::ViewMessages(ViewMessage::AddViews(
                    add_views::Message::AddView,
                )));
            }
            Picker::FromStruct(struct_id, shape) => {
                self.template_state.toggle(false);
                self.make_pages(struct_id, &[shape]);
                return Task::none();
            }
            Picker::Picked(id) => id,
        };

        self.template_state.toggle(false);
        let Some(template) = self.templates.iter().find(|it| it.id == id).cloned() else {
            return Task::none();
        };

        if let Some(whole) = template.whole() {
            self.push_undo();
            let into = templates::whole::Into {
                views: &mut self.views,
                types: &mut self.type_system,
                design: &mut self.design,
                flows: &self.flows,
            };
            let selected = &mut self.selected_view_id;
            let made = match template.place {
                templates::Place::Section => {
                    let page = templates::page_with_nothing();
                    let name = templates::page_name(into.views, &[&*into.types, &whole.types], &template.name);
                    templates::insert_page(into.views, selected, &name, page);
                    let place = into.views[selected].hierarchy.root().children[0].id;
                    whole.insert_section(into, *selected, place)
                }
                _ => whole.insert_pages(into, selected, &template.name),
            };
            self.finish_template(made);
            return Task::none();
        }

        let widget = match template.widget(&self.type_system, &self.design) {
            Ok(widget) => widget,
            Err(problem) => {
                self.template_state.problem = Some(problem);
                return Task::none();
            }
        };

        self.push_undo();
        let (views, selected) = (&mut self.views, &mut self.selected_view_id);

        match (template.place, &template.content) {
            (Place::Shell, templates::Content::Built(shell)) => {
                let title_bar = self
                    .windows
                    .values()
                    .find(|window| window.windowtype == WindowEnum::Visualizer)
                    .and_then(|window| window.config.title_bar_view_id);
                let was_main = views.values().find(|view| view.is_main).map(|view| view.id);
                let flow = templates::insert_shell(views, selected, shell, title_bar);

                self.undo_stack
                    .last_mut()
                    .expect("just pushed")
                    .flows
                    .extend(flow.clone());
                self.flows.extend(flow);
                let changed = templates::into_switchers(&self.views, &mut self.flows, was_main);
                self.undo_stack.last_mut().expect("just pushed").changed = changed;
            }
            (Place::Section, _) => {
                let page = templates::page_with(widget);
                templates::insert_page(views, selected, &template.name, page);
            }
            (Place::Page | Place::Shell, _) => {
                templates::insert_page(views, selected, &template.name, widget);
            }
        }

        self.focused_row = None;
        self.regenerate_code();
        Task::none()
    }

    /// Adds the flows of a template that was put in, or takes back the step
    /// if it could not be.
    fn finish_template(&mut self, made: Result<Vec<action_system::flow::AppFlow>, String>) -> bool {
        self.focused_row = None;
        match made {
            Ok(flows) => {
                self.undo_stack.last_mut().expect("just pushed").flows.extend(flows.clone());
                self.flows.extend(flows);
                self.regenerate_code();
                true
            }
            Err(problem) => {
                if let Some(step) = self.undo_stack.pop() {
                    self.restore(step);
                }
                self.template_state.problem = Some(problem);
                false
            }
        }
    }

    /// Moves the icon grid's window of results, and puts the view back.
    ///
    /// Sliding the window moves every icon on screen, so the scrollable is
    /// nudged back by as much as it shifted — without that the grid jumps, and
    /// a jump at the moment you reach the bottom reads as the list fighting
    /// you. No snap means the window did not move.
    fn slide_icon_grid(
        &mut self,
        widget_id: WidgetId,
        start: usize,
        snap: Option<f32>,
    ) -> Task<Message> {
        let Some(view) = self.views.get_mut(&self.selected_view_id) else {
            return Task::none();
        };

        view.hierarchy.apply_property_change(
            widget_id,
            data_structures::properties::messages::PropertyChange::IconPickerWindow(start),
            &self.type_system,
        );

        let Some(y) = snap else {
            return Task::none();
        };

        iced::widget::operation::scrollable::snap_to(
            iced::advanced::widget::Id::new(controls::ICON_GRID_ID),
            iced::widget::operation::scrollable::RelativeOffset {
                x: Some(0.0),
                y: Some(y),
            },
            iced::widget::operation::Animation::Instant,
        )
    }

    /// Records the project as it stands, before something changes it.
    ///
    /// Called on the way *in* to an edit rather than after it, so the top of
    /// the stack is always the state to go back to. An edit that turns out to
    /// be a no-op pops its own entry again, so Ctrl+Z never appears to do
    /// nothing.
    fn push_undo(&mut self) {
        self.typing = None;
        let step = self.undo_step();
        self.undo_stack.push(step);
        self.redo_stack.clear();

        if self.undo_stack.len() > UNDO_DEPTH {
            self.undo_stack.remove(0);
        }
    }

    fn undo_step(&self) -> UndoStep {
        let before = self.undo_stack.last().map(|step| &step.views);

        UndoStep {
            selected_view_id: self.selected_view_id,
            views: self
                .views
                .iter()
                .filter_map(|(id, view)| {
                    let json = serde_json::to_string(view).ok()?;
                    let same = before
                        .and_then(|views| views.get(id))
                        .filter(|before| ***before == *json);
                    Some((*id, same.cloned().unwrap_or_else(|| json.into())))
                })
                .collect(),
            design: self.design.clone(),
            type_system: self.type_system.clone(),
            flows: Vec::new(),
            changed: Vec::new(),
            whole: None,
        }
    }

    /// The whole project, for Undo.
    fn whole(&self) -> Option<Whole> {
        let mut data = self.project_data();
        let starting = data.starting.take();
        Some((serde_json::to_string(&data).ok()?.into(), starting))
    }

    /// Puts flows back as they were, and returns how they are now.
    fn swap_flows(&mut self, before: &[AppFlow]) -> Vec<AppFlow> {
        let mut now = Vec::new();
        for before in before {
            if let Some(flow) = self.flows.iter_mut().find(|flow| flow.id == before.id) {
                now.push(std::mem::replace(flow, before.clone()));
            }
        }
        now
    }

    fn restore(&mut self, step: UndoStep) {
        self.typing = None;
        self.schema_page.settle();
        let names = schema::Names::new(&self.type_system, &self.views);
        let now = self.undo_step().views;

        self.views.retain(|id, _| step.views.contains_key(id));
        for (id, json) in &step.views {
            if now.get(id) == Some(json) {
                continue;
            }
            let Ok(mut view) = serde_json::from_str::<AppView>(json) else {
                continue;
            };
            // The transient fields — next id, selection — are `serde(skip)`, so
            // a restored tree needs the same repair a loaded one does.
            view.hierarchy.post_load();
            self.views.insert(*id, view);
        }

        self.design = step.design;
        self.type_system = step.type_system;
        if self.views.contains_key(&step.selected_view_id) {
            self.selected_view_id = step.selected_view_id;
        }
        names.follow(&self.type_system, &mut self.views, &mut self.flows);
        self.focused_row = None;
        self.regenerate_code();
    }

    /// Why a type cannot be deleted, if something still uses it.
    /// The row the keyboard acts on. The tree keeps its focus while another
    /// page is up, but Delete pressed there is not about the tree.
    fn keyboard_row(&self) -> Option<WidgetId> {
        self.focused_row
            .filter(|_| self.selected_view == navigation_bar::ViewSelection::Main)
    }

    /// Makes a change to types or state, and shows why where it is refused.
    fn edit_schema(&mut self, edit: schema::Edit) {
        // A name arrives a letter at a time, and is one step to undo.
        let typing = edit.typed().and_then(|_| edit.place());
        let going_on = typing.is_some() && self.typing == typing;

        self.schema_page.hold(&mut self.schema_layout);
        let wanted = edit.clone();
        let (result, changed) = self.edit_types(|app| {
            let tables = app.schema_page.tables();
            schema::edit(&mut app.type_system, &mut app.views, &app.flows, tables, wanted)
        });

        if changed && going_on {
            self.undo_stack.pop();
        }
        if changed || going_on {
            self.typing = typing;
        }
        self.schema_page.edited(&edit, result, &mut self.schema_layout);
    }

    /// Makes an edit to types or state: one undo step, or none if nothing
    /// changed, with whatever goes by name told about the new ones. Also says
    /// whether something did.
    fn edit_types<T>(&mut self, edit: impl FnOnce(&mut Self) -> T) -> (T, bool) {
        self.push_undo();
        let names = schema::Names::new(&self.type_system, &self.views);
        let result = edit(self);

        let step = self.undo_stack.last().expect("just pushed");
        let changed =
            step.type_system != self.type_system || step.views != self.undo_step().views;
        if !changed {
            self.undo_stack.pop();
        } else {
            names.follow(&self.type_system, &mut self.views, &mut self.flows);
            self.regenerate_code();
        }
        (result, changed)
    }

    /// What the open picker is currently offering, in the order it draws them.
    fn picker_matches(
        &self,
        parent_id: WidgetId,
    ) -> Vec<views::widget_picker::Pick> {
        let Some(view) = self.views.get(&self.selected_view_id) else {
            return Vec::new();
        };

        let available = add_widgets::get_available_types(&view.hierarchy, &parent_id);

        views::widget_picker::first_matches(&available, &self.widget_picker)
    }

    /// Adds one child from the picker, leaving the picker open.
    ///
    /// Staying open is the point: adding four buttons to a row should be four
    /// keystrokes, not four trips through the `+`. The search text is kept too,
    /// so typing "button" once and pressing Return three times adds three.
    ///
    /// It closes itself only when the branch is full — a `Container` takes one
    /// child — because the `+` it is anchored to is about to disappear.
    fn add_from_picker(
        &mut self,
        parent_id: WidgetId,
        pick: views::widget_picker::Pick,
    ) -> Task<Message> {
        use views::widget_picker::Pick;

        self.push_undo();

        let whole = match &pick {
            Pick::Template(id) => {
                let template = self.templates.iter().find(|it| it.id == *id);
                template.and_then(|template| template.whole()).cloned()
            }
            Pick::Widget(_) => None,
        };
        if let Some(whole) = whole {
            let into = templates::whole::Into {
                views: &mut self.views,
                types: &mut self.type_system,
                design: &mut self.design,
                flows: &self.flows,
            };
            let made = whole.insert_section(into, self.selected_view_id, parent_id);
            if !self.finish_template(made) {
                return Task::none();
            }
            return self.after_adding(parent_id);
        }

        let view = self
            .views
            .get_mut(&self.selected_view_id)
            .expect("Selected view must exist");

        let added = match pick {
            Pick::Widget(widget_type) => view.hierarchy.add_child(parent_id, widget_type),
            Pick::Template(id) => match self.templates.iter().find(|it| it.id == id) {
                Some(template) => template
                    .widget(&self.type_system, &self.design)
                    .and_then(|widget| {
                        view.hierarchy.insert_subtree(parent_id, widget, usize::MAX)
                    }),
                None => Err("No such template".to_string()),
            },
        };

        if added.is_err() {
            self.undo_stack.pop();
            return Task::none();
        }

        self.regenerate_code();
        self.after_adding(parent_id)
    }

    /// Leaves the picker open for more, if there can be more.
    fn after_adding(&mut self, parent_id: WidgetId) -> Task<Message> {
        let view = self
            .views
            .get(&self.selected_view_id)
            .expect("Selected view must exist");

        if add_widgets::get_available_types(&view.hierarchy, &parent_id).is_empty() {
            self.widget_picker.dismiss();
            return Task::none();
        }

        // A click on a type button took focus out of the search box; put it
        // back so Return keeps adding.
        iced::widget::operation::focus(views::widget_picker::SEARCH_INPUT_ID)
    }

    fn update_widget_preview_content_for(&mut self, widget_id: WidgetId) {
        use crate::code_gen_version_two::CodeGeneratorV2;

        let view = match self.views.get(&self.selected_view_id) {
            Some(v) => v,
            None => return,
        };
        let mut generator =
            CodeGeneratorV2::new_single(&view.hierarchy, &self.theme, &self.type_system);
        let code = generator.generate_widget_code_rewrite(widget_id, &self.custom_styles);
        self.widget_preview_content = text_editor::Content::with_text(&code);
    }

    fn save_to_path(&mut self, path: &std::path::Path) -> Result<(), String> {
        let text = persistence::save_project_ref(&self.project_data(), path)?;
        let rows = std::fs::read_to_string(persistence::rows_beside(path)).ok();
        self.is_as_in(follow::Files { text, rows });
        Ok(())
    }

    /// Remembers that the project is now what is in its files.
    fn is_as_in(&mut self, files: follow::Files) {
        self.unsaved_changes = false;
        let then = Some(self.as_files());
        self.file = follow::State { known: files, then, news: None };
    }

    /// The project as files, to tell whether two are the same. What is only
    /// looked at differently, such as the open page, makes no difference.
    fn as_files(&self) -> follow::Files {
        let mut flows = self.flows.clone();
        for flow in &mut flows {
            (flow.camera, flow.zoom) = (iced::Point::ORIGIN, 1.0);
        }
        let mut data = self.project_data();
        data.flows = &flows;
        data.selected_view_id = Uuid::nil();
        let rows = data.starting.as_ref().and_then(|rows| serde_json::to_string(rows).ok());
        follow::Files { text: project_file::write(&data), rows }
    }

    fn update_file(&mut self, message: follow::Message) -> Task<Message> {
        use follow::{Message as File, News};

        match message {
            File::Changed(path, files) if self.save_path.as_ref() == Some(&path) => {
                self.file_changed(files, false)
            }
            File::Changed(..) => Task::none(),
            File::Dismiss => {
                self.file.news = None;
                Task::none()
            }
            File::TakeTheirs => match self.file.news.take() {
                Some(News::Both(files, _)) => self.take_in(files),
                _ => Task::none(),
            },
            File::KeepMine => {
                let (Some(News::Both(files, problem)), Some(path)) =
                    (self.file.news.take(), self.save_path.clone())
                else {
                    return Task::none();
                };
                let kept = match problem {
                    Some(_) => std::fs::write(follow::beside_broken(&path), &files.text)
                        .map_err(|error| error.to_string()),
                    // Undo gets theirs.
                    None => persistence::project_of(&files.text, files.rows.as_deref()).map(|data| {
                        let theirs = Self::from_project_data(data).whole();
                        self.push_undo();
                        self.undo_stack.last_mut().expect("just pushed").whole = theirs;
                    }),
                };
                match kept.and_then(|()| self.save_to_path(&path)) {
                    Ok(()) => Task::none(),
                    Err(error) => {
                        Task::done(Message::PersistenceError(format!("Not saved: {error}")))
                    }
                }
            }
        }
    }

    /// Goes along with what somebody did to the file, or asks. While saving,
    /// only asks.
    fn file_changed(&mut self, files: follow::Files, saving: bool) -> Task<Message> {
        use follow::News;

        let about_file = matches!(self.file.news, Some(News::Broken(_) | News::Both(..)));
        if files == self.file.known {
            // Somebody took back what they did.
            if about_file {
                self.file.news = None;
            }
            return Task::none();
        }
        let problem = persistence::project_of(&files.text, files.rows.as_deref()).err();
        let changed_here = saving || self.file.then.as_ref() != Some(&self.as_files());
        match (changed_here, problem) {
            (false, None) => return self.take_in(files),
            (false, Some(problem)) => self.file.news = Some(News::Broken(problem)),
            (true, None) if !self.differs(&files) => self.file.known = files,
            (true, problem) => self.file.news = Some(News::Both(files, problem)),
        }
        Task::none()
    }

    /// Whether a file has another project in it than the one on screen.
    fn differs(&self, files: &follow::Files) -> bool {
        let Ok(data) = persistence::project_of(&files.text, files.rows.as_deref()) else {
            return true;
        };
        Self::from_project_data(data).as_files() != self.as_files()
    }

    /// Makes the project what is in its file now, as one step to undo.
    fn take_in(&mut self, files: follow::Files) -> Task<Message> {
        let data = match persistence::project_of(&files.text, files.rows.as_deref()) {
            Ok(data) => data,
            Err(problem) => {
                self.file.news = Some(follow::News::Broken(problem));
                return Task::none();
            }
        };
        self.push_undo();
        let whole = self.whole();
        let start = whole.clone();
        self.undo_stack.last_mut().expect("just pushed").whole = whole;
        let before = self.as_files();
        let then = live::Snapshot::of(&self.views, &before.text);
        let task = self.become_project(data);
        let after = self.as_files();
        if after == before {
            // Only written in another way.
            self.undo_stack.pop();
        } else if let Some(start) = start {
            let changes = live::Snapshot::of(&self.views, &after.text).since(&then);
            if let Some(page) = self.live.changed(start, changes, false) {
                self.select_view(page);
            }
            self.mark_fresh();
        }
        self.is_as_in(files);
        task
    }

    /// Has the preview outline what somebody else just changed.
    fn mark_fresh(&mut self) {
        let fresh = self.live.build.as_ref().map(|build| &build.fresh);
        for (id, view) in &mut self.run.views {
            let on_page = fresh.and_then(|fresh| fresh.get(id));
            view.hierarchy.fresh = on_page.cloned().unwrap_or_default();
        }
    }

    /// Puts the project back to before somebody else began to build. This can
    /// be undone as well.
    fn take_back(&mut self) -> Task<Message> {
        let Some(build) = self.live.build.take() else {
            return Task::none();
        };
        self.push_undo();
        let whole = self.whole();
        self.undo_stack.last_mut().expect("just pushed").whole = whole;
        self.restore_whole(&build.before)
    }

    fn restore_whole(
        &mut self,
        (json, starting): &(Arc<str>, Option<database::test_db::Starting>),
    ) -> Task<Message> {
        match persistence::deserialize_project(json) {
            Ok(data) => self.become_project(persistence::ProjectData {
                starting: starting.clone(),
                ..data
            }),
            Err(problem) => Task::done(Message::PersistenceError(problem)),
        }
    }

    /// Puts another version of the project in the place of this one. How the
    /// builder looks, and what goes on in the preview, stays.
    fn become_project(&mut self, data: persistence::ProjectData) -> Task<Message> {
        let window = data.window.clone();
        let mut new = Self::from_project_data(data);

        self.typing = None;
        self.schema_page.settle();
        self.focused_row = None;
        self.hovered_row = None;
        for (id, view) in &mut new.views {
            // What was selected stays so, if it is still in the same place.
            let Some(old) = self.views.get(id) else { continue };
            view.show_widget_bounds = old.show_widget_bounds;
            let same = |id: &&WidgetId| {
                let kind = |view: &AppView| {
                    let widget = view.hierarchy.get_widget_by_id(**id)?;
                    Some((widget.widget_type, widget.properties.widget_name.clone()))
                };
                kind(view).is_some() && kind(view) == kind(old)
            };
            let selected = old.hierarchy.selected_ids().iter().filter(same).copied().collect();
            view.hierarchy.set_selected_ids(selected);
        }
        for flow in &mut new.flows {
            if let Some(old) = self.flows.iter().find(|old| old.id == flow.id) {
                (flow.camera, flow.zoom) = (old.camera, old.zoom);
            }
        }
        if !new.views.contains_key(&self.selected_view_id) {
            self.selected_view_id = new.selected_view_id;
        }
        std::mem::swap(&mut self.views, &mut new.views);
        std::mem::swap(&mut self.flows, &mut new.flows);
        self.theme = new.theme.clone();
        self.app_name = std::mem::take(&mut new.app_name);
        self.type_system = std::mem::take(&mut new.type_system);
        self.design = new.design.clone();
        self.schema_layout = std::mem::take(&mut new.schema_layout);
        self.exported = std::mem::take(&mut new.exported);
        self.exports_starting = new.exports_starting;
        self.custom_styles.restore_styles(new.custom_styles.styles().clone());
        self.database.start_with(new.database.starting());
        if let Some(window) = window {
            self.apply_generated_window_config(window);
        }
        self.regenerate_code();
        let frame = self.sync_preview_frame();
        match self.rows_page.open {
            true => Task::batch([frame, self.show_rows()]),
            false => frame,
        }
    }

    fn project_data(&self) -> persistence::ProjectDataRef<'_> {
        use persistence::serde_iced::iced_theme_opt::theme_key_str;
        use persistence::{FORMAT_VERSION, ProjectDataRef, SerializableThemesRef};

        ProjectDataRef {
            format_version: FORMAT_VERSION,
            app_name: &self.app_name,
            flows: &self.flows,
            views: &self.views,
            selected_view_id: self.selected_view_id,
            custom_styles: SerializableThemesRef {
                theme_name: "",
                styles: self.custom_styles.styles(),
            },
            type_system: &self.type_system,
            theme_name: theme_key_str(&self.theme),
            window: self.generated_window_config(),
            design: &self.design,
            schema_layout: &self.schema_layout,
            exports_starting: self.exports_starting,
            exported: &self.exported,
            starting: self.database.starting(),
        }
    }

    /// The config describing the window the generated application opens.
    ///
    /// The Visualizer stands in for that application, so its config is the
    /// project's.
    fn generated_window_config(&self) -> Option<&WindowConfig> {
        self.windows
            .values()
            .find(|window| window.windowtype == WindowEnum::Visualizer)
            .map(|window| &window.config)
    }

    /// Puts a loaded project's window config onto the live Visualizer.
    ///
    /// `window::Settings` is not serialized, so the one already on screen is
    /// kept; everything serde carried — the title, the custom title bar and
    /// its settings — comes from the file.
    fn apply_generated_window_config(&mut self, config: WindowConfig) {
        let Some(window) = self
            .windows
            .values_mut()
            .find(|window| window.windowtype == WindowEnum::Visualizer)
        else {
            return;
        };

        let settings = window.config.settings.clone();
        window.config = WindowConfig { settings, ..config };
    }

    fn from_project_data(data: persistence::ProjectData) -> Self {
        use persistence::serde_iced::iced_theme_opt::theme_from_key_str;

        let theme = theme_from_key_str(&data.theme_name).unwrap_or(Theme::Dark);

        // Rebuild transient state in all views.
        let mut views = data.views;
        for view in views.values_mut() {
            view.hierarchy.post_load();
        }

        let design = data.design.unwrap_or_else(|| {
            for view in views.values_mut() {
                design_system::adopt(view.hierarchy.root_mut());
            }
            Design::default()
        });

        let flows = data.flows;

        // Validate selected_view_id or pick the first view.
        let selected_view_id = if views.contains_key(&data.selected_view_id) {
            data.selected_view_id
        } else {
            views.keys().next().copied().unwrap_or_else(Uuid::nil)
        };

        let mut custom_styles = CustomThemes::new(&theme);
        custom_styles.restore_styles(data.custom_styles.styles);
        let (templates, template_state) = load_templates();

        let database = database::test_db::TestDatabase::default();
        database.start_with(data.starting);

        let mut builder = Self {
            frame: NativeFrame::new(NativeFrameConfig::platform_default()),
            preview_frame: NativeFrame::new(
                NativeFrameSettings::default().to_config(false),
            ),
            windows: BTreeMap::new(),
            selected_window: None,
            selected_view: navigation_bar::ViewSelection::Main,
            theme,
            settings: ui::Settings::load(),
            views,
            selected_view_id,
            active_code_tab: "main.rs".to_string(),
            app_name: data.app_name,
            custom_styles,
            type_system: data.type_system,
            generated_files: std::collections::HashMap::new(),
            code_view_content: text_editor::Content::new(),
            widget_preview_content: text_editor::Content::new(),
            widget_picker: views::widget_picker::PickerState::new(&templates),
            templates,
            template_state,
            hovered_row: None,
            focused_row: None,
            inspector_splits: views::inspector::Splits::default(),
            widget_clipboard: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            typing: None,
            design,
            design_page: Default::default(),
            schema_page: Default::default(),
            rows_page: Default::default(),
            schema_layout: data.schema_layout,
            exported: data.exported,
            exports_starting: data.exports_starting,
            export: Default::default(),
            moon_host: None,
            panes: views::editor_panes::new_state(ui::Settings::load().panes),
            flows,
            flow_editor: Default::default(),
            flow_choices: Default::default(),
            run: logic::Run::with_database(),
            database,
            save_path: None,
            unsaved_changes: false,
            pending_new_project: false,
            file: Default::default(),
            live: Default::default(),
        };
        builder.regenerate_code();
        builder
    }
}

#[derive(Default, Debug, Clone, PartialEq)]
pub enum WindowEnum {
    #[default]
    Editor,
    Visualizer,
}

#[derive(Debug, Clone)]
pub struct Window {
    pub windowtype: WindowEnum,
    pub config: WindowConfig,
}

impl Window {
    pub fn new(_id: window::Id, window_type: WindowEnum) -> Self {
        let config = match window_type {
            WindowEnum::Editor => WindowConfig::editor(),
            WindowEnum::Visualizer => WindowConfig::visualizer(),
        };

        Self {
            windowtype: window_type,
            config: config,
        }
    }

    // Helper accessor
    pub fn title(&self) -> &str {
        &self.config.title
    }

    /// Helper to get the view to display (with fallback)
    pub fn view_to_display(&self, fallback_view_id: Uuid) -> Uuid {
        self.config.assigned_view_id.unwrap_or(fallback_view_id)
    }
}

fn handle_event(
    event: event::Event,
    status: event::Status,
    id: iced::window::Id,
) -> Option<Message> {
    // What a text field did with a key is all that key does.
    if status == event::Status::Captured
        && let event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = &event
        && match key.as_ref() {
            keyboard::Key::Named(keyboard::key::Named::Delete) => true,
            keyboard::Key::Character(c) => {
                modifiers.command() && ["c", "v", "x", "y", "z"].contains(&c.to_lowercase().as_str())
            }
            _ => false,
        }
    {
        return None;
    }
    match event {
        event::Event::Window(window::Event::Closed) => Some(Message::WindowClosed(id)),
        event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            if modifiers.command() {
                match key {
                    keyboard::Key::Character(c) if c.as_str() == "s" => {
                        if modifiers.shift() {
                            Some(Message::SaveProjectAs)
                        } else {
                            Some(Message::SaveProject)
                        }
                    }
                    keyboard::Key::Character(c) if c.as_str() == "o" => Some(Message::LoadProject),
                    // Shifted, because plain Ctrl+A is select-all inside every
                    // text field in the editor and this listener sees keys
                    // wherever they were typed.
                    keyboard::Key::Character(c)
                        if c.as_str().eq_ignore_ascii_case("a") && modifiers.shift() =>
                    {
                        Some(Message::AddToFocusedRow)
                    }
                    keyboard::Key::Character(c) if c.as_str() == "e" => {
                        Some(Message::EditFocusedRow)
                    }
                    keyboard::Key::Character(c) if c.as_str() == "c" => {
                        Some(Message::CopyFocusedRow)
                    }
                    keyboard::Key::Character(c) if c.as_str() == "v" => {
                        Some(Message::PasteIntoFocusedRow)
                    }
                    keyboard::Key::Character(c)
                        if c.as_str() == "y"
                            || (c.as_str().eq_ignore_ascii_case("z") && modifiers.shift()) =>
                    {
                        Some(Message::Redo)
                    }
                    keyboard::Key::Character(c) if c.as_str() == "z" => Some(Message::Undo),
                    _ => None,
                }
            } else {
                match key {
                    keyboard::Key::Named(keyboard::key::Named::Delete) => {
                        Some(Message::DeleteFocusedRow)
                    }
                    // Only acted on while the picker is open — `update` checks,
                    // because a listener cannot see the application's state.
                    keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                        Some(Message::PickerHighlight(1))
                    }
                    keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                        Some(Message::PickerHighlight(-1))
                    }
                    _ => None,
                }
            }
        }
        _ => None,
    }
}

/// The builder's templates, then the user's.
fn load_templates() -> (Vec<templates::Template>, views::template_picker::State) {
    let mut all = templates::builtin::all();
    let mut state = views::template_picker::State::default();

    if let Some(path) = templates::own::path() {
        match templates::own::load(&path) {
            Ok(own) => all.extend(own),
            Err(problem) => state.problem = Some(problem),
        }
    }
    (all, state)
}

/// What a widget is called, or what it says at the top.
fn title_of(widget: &data_structures::types::types::Widget) -> Option<String> {
    fn title(widget: &data_structures::types::types::Widget) -> Option<&str> {
        let is_text = widget.widget_type == data_structures::types::types::WidgetType::Text;
        // A title that is worked out is no name.
        if is_text && widget.design.lead && !widget.properties.text_content.contains('{') {
            return Some(&widget.properties.text_content);
        }
        widget.children.iter().find_map(title)
    }

    match widget.properties.widget_name.trim() {
        "" => title(widget).map(str::to_string),
        name => Some(templates::from_struct::in_words(name)),
    }
}

#[cfg(test)]
fn saved_before_the_schema_page() -> AdUiBuilder {
    let json = include_str!("persistence/saves/before_schema.adui");
    AdUiBuilder::from_project_data(persistence::deserialize_project(json).unwrap())
}

#[cfg(test)]
mod showcase;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_structures::properties::messages::PropertyChange;
    use crate::data_structures::types::types::WidgetType;

    #[test]
    fn undo_covers_roles() {
        let (mut app, _) = AdUiBuilder::new();
        let before = app.design.clone();

        app.push_undo();
        app.design.iced.roles.clear();
        app.design.iced.spacing.clear();

        let _ = app.update(Message::Undo);
        assert_eq!(app.design, before);
    }

    /// Written by the builder as it was before types and state shared one
    /// language, and before roles reached fields.
    #[test]
    fn a_project_saved_before_the_schema_page_still_loads() {
        use enum_builder::FieldType;

        let app = saved_before_the_schema_page();
        let types = &app.type_system;
        let order = types.get_struct_by_name("Order").unwrap();
        let status = types.enums.values().find(|def| def.name == "Status").unwrap();
        let view = &app.views[&app.selected_view_id];

        let state: Vec<_> = view
            .custom_state
            .iter()
            .map(|field| (field.name.as_str(), field.field_type.clone()))
            .collect();
        assert_eq!(
            state,
            [
                ("search", FieldType::String),
                ("page_size", FieldType::Usize),
                (
                    "filter",
                    FieldType::Option(Box::new(FieldType::CustomEnum(status.id)))
                ),
                ("orders", FieldType::Vec(Box::new(FieldType::CustomStruct(order.id)))),
            ]
        );

        let card = &view.hierarchy.root().children[0].children[0].children[0];
        let looks = view.hierarchy.looks();
        let [plain, typed, table] = [1, 2, 7].map(|index| looks.look(&card.children[index]));

        // What was set by hand stays, and so does everything nobody touched.
        assert_eq!((typed.text_size, typed.padding), (20.0, iced::Padding::new(9.0)));
        assert_eq!((plain.text_size, plain.padding), (16.0, iced::Padding::new(5.0)));
        assert_eq!(table.padding, iced::Padding::from([6.0, 14.0]));
    }

    /// Everything a user set by hand in a project from before roles has to
    /// survive giving its section one.
    #[test]
    fn an_old_project_keeps_what_was_set_by_hand() {
        let (mut app, _) = AdUiBuilder::new();
        let view = app.views.get_mut(&app.selected_view_id).unwrap();
        let root = view.hierarchy.root().id;
        let column = view.hierarchy.add_child(root, WidgetType::Column).unwrap();
        let button = view.hierarchy.add_child(column, WidgetType::Button).unwrap();
        let text = view.hierarchy.add_child(column, WidgetType::Text).unwrap();
        view.hierarchy
            .get_widget_by_id_mut(button)
            .unwrap()
            .properties
            .width = iced::Length::Fill;

        // What the same project looks like when an older builder saved it.
        let mut old = serde_json::to_value(app.project_data()).unwrap();
        old.as_object_mut().unwrap().remove("design").unwrap();

        let app = AdUiBuilder::from_project_data(
            persistence::deserialize_project(&old.to_string()).unwrap(),
        );
        let hierarchy = &app.views[&app.selected_view_id].hierarchy;
        let overrides = |id| {
            hierarchy.get_widget_by_id(id).unwrap().design.overrides.keys().copied().collect::<Vec<_>>()
        };

        assert_eq!(overrides(button), [design_system::Prop::Width]);
        assert_eq!(overrides(text), []);
        assert_eq!(app.design, Design::default());
    }

    #[test]
    fn a_mass_edit_can_be_undone() {
        let (mut app, _) = AdUiBuilder::new();
        let view = app.views.get_mut(&app.selected_view_id).unwrap();
        let root = view.hierarchy.root().id;
        let column = view.hierarchy.add_child(root, WidgetType::Column).unwrap();
        let texts = [(); 2].map(|_| view.hierarchy.add_child(column, WidgetType::Text).unwrap());
        view.hierarchy.set_selected_ids(texts.into_iter().collect());

        let sizes = |app: &AdUiBuilder| {
            texts.map(|id| {
                app.views[&app.selected_view_id]
                    .hierarchy
                    .get_widget_by_id(id)
                    .unwrap()
                    .properties
                    .text_size
            })
        };
        let before = sizes(&app);

        let _ = app.update(Message::ViewMessages(ViewMessage::AddWidgets(
            add_widgets::Message::BatchPropertyChanged(PropertyChange::TextSize(40.0)),
        )));
        assert_eq!(sizes(&app), [40.0; 2]);

        let _ = app.update(Message::Undo);
        assert_eq!(sizes(&app), before);
    }

    /// How long a frame of the schema page takes with 60 tables on it. Run with
    /// `--ignored --nocapture`.
    #[test]
    #[ignore = "measures, checks nothing"]
    fn schema_page_speed() {
        use enum_builder::FieldType;
        let tables: usize = std::env::var("TABLES").map_or(60, |count| count.parse().unwrap());

        let (mut app, _) = AdUiBuilder::new();
        let mut made = Vec::new();
        for index in 0..tables {
            let id = app.type_system.add_struct(format!("Table{index}")).unwrap();
            for field in 0..9_usize {
                let field_type = match made.get((index * 7 + field * 3) % 61) {
                    Some(other) if field % 4 == 0 => FieldType::Vec(Box::new(FieldType::CustomStruct(*other))),
                    _ => FieldType::PRIMITIVES[field % FieldType::PRIMITIVES.len()].clone(),
                };
                app.type_system.add_struct_field(id, format!("field_{field}"), field_type).unwrap();
            }
            made.push(id);
        }
        app.regenerate_code();
        println!("lines: {}", app.schema_page.lines());

        let settings = iced::Settings {
            fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
            ..Default::default()
        };
        let mut camera = |zoom: f32, label: &str| {
            app.schema_layout.camera = Some(([0.0, 0.0], zoom));
            let page = views::schema_page::view(&app.schema_page, &app.type_system, &app.schema_layout).boxed();
            let mut ui = iced_test::Simulator::with_size(settings.clone(), [1600.0, 1000.0], page);
            let _ = ui.snapshot(app.settings.look.theme());
            // Moving the camera is an event and a redraw of the same page.
            let mut times: Vec<f32> = (0..15)
                .map(|step| {
                    let start = std::time::Instant::now();
                    app.schema_layout.camera = Some(([-20.0 * step as f32, 0.0], zoom));
                    let page: Element<'_, _> = views::schema_page::view(&app.schema_page, &app.type_system, &app.schema_layout).boxed();
                    drop(page);
                    ui.point_at(iced::Point::new(800.0, 500.0 + step as f32));
                    let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                        delta: iced::mouse::ScrollDelta::Lines { x: 0.0, y: 0.1 },
                    })]);
                    let _ = ui.snapshot(app.settings.look.theme());
                    start.elapsed().as_secs_f32() * 1000.0
                })
                .collect();
            times.sort_by(f32::total_cmp);
            println!("{label}: median {:.1} ms, worst {:.1} ms", times[7], times[14]);
        };
        let zoom = std::env::var("ZOOM").map_or(1.0, |zoom| zoom.parse().unwrap());
        camera(zoom, &format!("{tables} tables at {zoom}"));
    }

    /// Types are found by ID, but columns, conditions and flows go by name.
    #[test]
    fn a_new_name_reaches_everything_that_uses_the_old_one() {
        use enum_builder::{FieldOwner, FieldType, TypeId};

        let (mut app, _) = AdUiBuilder::new();
        let (types, order, status) = code_gen_version_two::order_types();
        app.type_system = types;
        let (FieldType::CustomStruct(order_id), FieldType::CustomEnum(status_id)) = (order.clone(), status)
        else {
            unreachable!()
        };

        let view = app.views.get_mut(&app.selected_view_id).unwrap();
        let mut state = action_system::custom_state::CustomStateField::new("draft".to_string());
        state.field_type = order;
        view.custom_state.push(state);
        let root = view.hierarchy.root().id;
        let column = view
            .hierarchy
            .add_child(root, data_structures::types::types::WidgetType::Column)
            .unwrap();
        let grid = view
            .hierarchy
            .add_child(column, data_structures::types::types::WidgetType::DataTable)
            .unwrap();
        let props = &mut view.hierarchy.get_widget_by_id_mut(grid).unwrap().properties;
        props.data_table_referenced_struct = Some(order_id);
        props.data_table_columns =
            vec![data_structures::types::type_implementations::DataTableColumn::new("total".to_string())];
        props.style_condition_value = Some("Status::Paid".to_string());

        app.flows.push(AppFlow::new("Pay".to_string(), action_system::flow::Trigger::Called));
        let formula = "match Status::Open { Status::Paid => \"Paid\", _ => self.draft.note }";
        app.flows[0].then(
            action_system::flow::TRIGGER,
            0,
            action_system::flow::NodeKind::Match {
                on: action_system::flow::Value::Formula(formula.to_string()),
                arms: Vec::new(),
            },
        );

        let used = |app: &AdUiBuilder, id| {
            schema::uses(id, &app.type_system, &app.views, &app.flows).join(", ")
        };
        assert!(used(&app, TypeId::Struct(order_id)).contains("draft"));
        assert!(used(&app, TypeId::Enum(status_id)).contains("Pay"));

        let total = app.type_system.structs[&order_id].fields[2].id;
        let paid = app.type_system.enums[&status_id].variants[1].id;
        let look = |app: &AdUiBuilder| {
            let view = &app.views[&app.selected_view_id];
            let props = &view.hierarchy.get_widget_by_id(grid).unwrap().properties;
            (
                props.data_table_columns[0].field.clone(),
                props.style_condition_value.clone().unwrap(),
                format!("{:?}", app.flows[0].nodes[0].kind),
                app.generated_files["main.rs"].contains("pub draft: Purchase"),
            )
        };
        app.regenerate_code();
        let before = look(&app);

        app.edit_types(|app| {
            let types = &mut app.type_system;
            types.rename(TypeId::Struct(order_id), "Purchase".to_string()).unwrap();
            types.rename(TypeId::Enum(status_id), "Stage".to_string()).unwrap();
            types.update_variant(status_id, paid, "Settled".to_string()).unwrap();
            types
                .rename_field(FieldOwner::Struct(order_id), total, "sum".to_string())
                .unwrap();
        });

        let (column, condition, node, renamed) = look(&app);
        assert_eq!((column.as_str(), condition.as_str()), ("sum", "Stage::Settled"));
        assert!(node.contains(r#"match Stage::Open { Stage::Settled => \"Paid\""#), "{node}");
        assert!(renamed);

        let _ = app.update(Message::Undo);
        assert_eq!(look(&app), before);
        let _ = app.update(Message::Redo);
        assert_eq!(look(&app).0, "sum");

        // Nothing happened, so there is nothing to undo.
        let steps = app.undo_stack.len();
        app.edit_types(|_| ());
        assert_eq!(app.undo_stack.len(), steps);
    }

    /// The whole way through: an edit on the Design page reaches the generated
    /// code, and undo takes it back out.
    #[test]
    fn a_changed_step_reaches_the_generated_code_and_can_be_undone() {
        let (mut app, _) = AdUiBuilder::new();
        let view = code_gen_version_two::roles_view(&app.design);
        app.selected_view_id = view.id;
        app.views = BTreeMap::from([(view.id, view)]);
        app.regenerate_code();
        let before = app.generated_files["main.rs"].clone();
        assert!(!before.contains(".padding(37.0)"));

        let number = design_page::Number::Space(design_system::SpaceStep::Md);
        let _ = app.update(Message::ViewMessages(ViewMessage::DesignPage(
            design_page::Message::SetNumber(number, 37.0),
        )));
        // The card, on every side.
        assert!(app.generated_files["main.rs"].contains(".padding(37.0)"));

        let _ = app.update(Message::Undo);
        assert_eq!(app.generated_files["main.rs"], before);
    }

    /// Saves a picture of a part of the builder.
    fn shoot(name: &str, size: [f32; 2], element: Element<'_, Message>, app: &AdUiBuilder) {
        shoot_in(app.settings.look.theme(), name, size, element);
    }

    /// Saves a picture of the project.
    fn shoot_project(name: &str, size: [f32; 2], element: Element<'_, Message>, app: &AdUiBuilder) {
        shoot_in(app.project_theme(), name, size, element);
    }

    /// Saves a picture of `element` in the build folder's `pictures`.
    fn shoot_in(theme: &Theme, name: &str, size: [f32; 2], element: Element<'_, Message>) {
        let settings = iced::Settings {
            fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
            ..Default::default()
        };
        let folder = code_gen_version_two::build_dir().join("pictures");
        let _ = std::fs::remove_file(folder.join(format!("{name}-wgpu.png")));

        let mut ui = iced_test::Simulator::with_size(settings, size, element);
        // Images are read from the first time they are drawn on.
        if name == "mixed" {
            ui.snapshot(theme).expect("drawn");
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        ui.snapshot(theme)
            .expect("drawn")
            .matches_image(folder.join(name))
            .expect("saved");
    }

    /// A project with the order screen's types, and state of both kinds.
    fn orders_app() -> AdUiBuilder {
        use action_system::custom_state::CustomStateField;
        use data_structures::types::types::WidgetType;
        use enum_builder::FieldType;

        let (mut app, _) = AdUiBuilder::new();
        let (types, order, status) = code_gen_version_two::order_types();
        app.type_system = types;
        let view = app.views.get_mut(&app.selected_view_id).unwrap();
        for (name, field_type) in [("orders", FieldType::Vec(Box::new(order))), ("filter", status)] {
            let mut field = CustomStateField::new(name.to_string());
            field.field_type = field_type;
            view.custom_state.push(field);
        }
        let root = view.hierarchy.root().id;
        let column = view.hierarchy.add_child(root, WidgetType::Column).unwrap();
        for kind in [WidgetType::TextInput, WidgetType::Checkbox, WidgetType::DatePicker] {
            view.hierarchy.add_child(column, kind).unwrap();
        }
        app.regenerate_code();
        app
    }

    /// Pages made from a struct keep working through what is done to the
    /// project afterwards.
    #[test]
    fn made_pages_follow_the_project() {
        use action_system::flow::{Destination, NodeKind};
        use logic::run::Arg;
        use templates::from_struct::{Shape, settle};

        fn works(app: &mut AdUiBuilder) {
            app.refresh_run();
            assert_eq!(app.run.problems().next(), None);
        }
        fn press(app: &mut AdUiBuilder, page: Uuid, name: &str, event: &'static str, arg: Vec<Arg>) {
            let mut found = None;
            schema::each_widget(app.views[&page].hierarchy.root(), &mut |widget| {
                if widget.properties.widget_name == name {
                    found = Some(widget.id);
                }
            });
            app.run.event((page, found.expect(name), event), arg);
            assert_eq!(app.run.problems().next(), None, "{name}");
        }

        let (mut app, _) = AdUiBuilder::new();
        app.type_system = code_gen_version_two::order_types().0;
        let order = app.type_system.get_struct_by_name("Order").unwrap().id;
        app.make_pages(order, &Shape::ALL);
        assert_eq!((app.views.len(), app.flows.len()), (3, 8));
        works(&mut app);
        let page = |app: &AdUiBuilder, name: &str| {
            app.views.values().find(|view| view.name == name).unwrap().id
        };
        let (list, form) = (page(&app, "Orders"), page(&app, "Order form"));

        // One step to undo, flows and all.
        let _ = app.update(Message::Undo);
        assert_eq!((app.views.len(), app.flows.len()), (1, 0));
        let _ = app.update(Message::Redo);
        assert_eq!((app.views.len(), app.flows.len()), (3, 8));
        works(&mut app);

        // A field the struct gains is saved, too.
        let (_, _) = app.edit_types(|app| {
            let number = enum_builder::FieldType::I32;
            app.type_system.add_struct_field(order, "boxes".to_string(), number).unwrap();
        });
        let before = app.flows.clone();
        app.push_undo();
        let changed = settle(&mut app.views, &app.type_system, &mut app.flows, form, true);
        assert_eq!(changed.as_ref().map(Vec::len), Some(2));
        app.undo_stack.last_mut().unwrap().changed = changed.unwrap();
        app.regenerate_code();
        works(&mut app);
        let _ = app.update(Message::Undo);
        assert_eq!(app.flows, before);
        works(&mut app);
        let _ = app.update(Message::Redo);
        assert_ne!(app.flows, before);
        works(&mut app);

        // New names reach the texts and formulas.
        app.edit_types(|app| {
            let def = app.type_system.structs.get_mut(&order).unwrap();
            for (from, to) in [("due", "due_on"), ("status", "stage"), ("rush", "hurry")] {
                def.fields.iter_mut().find(|field| field.name == from).unwrap().name = to.into();
            }
            let view = app.views.get_mut(&form).unwrap();
            view.custom_state[0].name = "filled_in".to_string();
        });
        works(&mut app);

        press(&mut app, list, "new item", "on_press", vec![]);
        press(&mut app, form, "customer", "on_input", vec![Arg::Text("Ann".to_string())]);
        press(&mut app, form, "boxes", "on_input", vec![Arg::Text("many".to_string())]);
        press(&mut app, form, "save", "on_press", vec![]);
        assert_eq!(app.run.value(form, "problem"), Some("Boxes is not a whole number"));
        press(&mut app, form, "boxes", "on_input", vec![Arg::Text("4".to_string())]);
        press(&mut app, form, "save", "on_press", vec![]);
        let orders = app.run.value(list, "orders").unwrap();
        assert!(orders.contains("customer: \"Ann\"") && orders.contains("boxes: 4"), "{orders}");
        assert!(!orders.contains("00000000-0000"), "{orders}");

        // In a shell, they stay beside its buttons.
        let shell = app.templates.iter().find(|it| it.name == "App shell").unwrap().id.clone();
        let _ = app.add_view_from(views::template_picker::Message::Picked(shell));
        works(&mut app);
        let whole = app.flows.iter().flat_map(|flow| &flow.nodes).any(|node| {
            matches!(node.kind, NodeKind::GoTo(Some(Destination::Page(_))))
        });
        assert!(!whole);
        let _ = app.update(Message::Undo);
        works(&mut app);
    }

    /// The order screen as a project to open. Writes it again with
    /// `WRITE_EXAMPLES` set.
    #[test]
    fn the_order_screen_opens() {
        // The old kind of file still does, too.
        assert_eq!(saved_before_the_schema_page().views.len(), 1);

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/order_screen.adui");
        let path = path.as_path();
        if std::env::var_os("WRITE_EXAMPLES").is_some() {
            let (mut app, _) = AdUiBuilder::new();
            (app.views, app.flows, app.type_system) = code_gen_version_two::order_screen_project();
            app.selected_view_id = app.views.values().find(|view| view.is_main).unwrap().id;
            app.app_name = "Order screen".to_string();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            app.save_to_path(path).unwrap();
        }
        let json = std::fs::read_to_string(path).unwrap();
        let mut app =
            AdUiBuilder::from_project_data(persistence::deserialize_project(&json).unwrap());
        app.refresh_run();
        assert_eq!(app.flows.len(), 8);
        assert_eq!(app.run.problems().next(), None);
    }

    /// A picture of one flow in the editor. A run of its own, for the same
    /// reason as below.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn flow_picture() {
        use action_system::editor::Message as Edit;

        let name = std::env::var("PICTURE").unwrap_or_else(|_| "Sort".to_string());
        let (mut app, _) = AdUiBuilder::new();
        let actions = code_gen_version_two::actions_project();
        let others = [
            code_gen_version_two::lists_project(),
            code_gen_version_two::order_app_project(),
            code_gen_version_two::order_screen_project(),
        ];
        let has = |project: &(_, Vec<AppFlow>, _)| project.1.iter().any(|flow| flow.name == name);
        let other = others.into_iter().find(has).filter(|_| !has(&actions));
        (app.views, app.flows, app.type_system) = other.unwrap_or(actions);
        app.selected_view_id = app.views.values().find(|view| view.is_main).unwrap().id;
        app.regenerate_code();
        if name == "Broken" {
            use action_system::flow::{NodeKind, Value};

            let flow = app.flows.iter_mut().find(|flow| flow.name == "Count").unwrap();
            flow.name = name.clone();
            let NodeKind::Set(changes) = &mut flow.nodes[0].kind else { unreachable!() };
            changes.truncate(1);
            changes[0].value = Value::Formula("self.count + \"one\"".to_string());
            flow.then(1, 0, NodeKind::GoTo(None));
            app.regenerate_code();
            app.refresh_run();
        }
        let id = app.flows.iter().find(|flow| flow.name == name).unwrap().id;
        let _ = app.update(Message::ViewMessages(ViewMessage::Flows(Edit::Opened(id))));

        let page =
            action_system::editor::view(&app.flows, &app.flow_editor, &app.flow_choices, &app.run)
                .map(|msg| Message::ViewMessages(ViewMessage::Flows(msg)))
                .boxed();
        shoot(&format!("flow_{name}"), [1800.0, 1000.0], page, &app);
    }

    /// It used to go back to the last name that was taken, without a word.
    #[test]
    fn a_refused_name_stays_until_it_is_put_right() {
        let mut app = orders_app();
        let order = struct_id(&app, "Order");
        let named = |name: &str| schema::Edit::RenameTable(order, name.to_string());

        app.edit_schema(named("Task"));
        app.edit_schema(schema::Edit::AddRow(order));
        assert_eq!(app.schema_page.refused(), Some("Task"));
        app.edit_schema(named("Tasks"));
        assert_eq!(app.schema_page.refused(), None);
    }

    /// One picture of the schema page, named by `PICTURE`. The graph can only
    /// be drawn by one simulator in a process, so each picture is its own run.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn schema_picture() {
        use views::schema_page::Message as Page;

        let name = std::env::var("PICTURE").unwrap_or_else(|_| "schema_page".to_string());
        let mut app = orders_app();
        let messages = match name.as_str() {
            "schema_page" => vec![],
            "schema_search" => vec![Page::Search("status".to_string()), Page::Go],
            "schema_edit" => vec![Page::Selected(vec![struct_id(&app, "Order")])],
            "schema_kept" => {
                let order = struct_id(&app, "Order");
                vec![
                    Page::Edit(schema::Edit::Keep(order.type_id().unwrap().uuid(), true)),
                    Page::Selected(vec![order]),
                ]
            }
            "schema_kept_list" => {
                let order = struct_id(&app, "Order");
                vec![
                    Page::Edit(schema::Edit::Keep(order.type_id().unwrap().uuid(), true)),
                    Page::Selected(vec![schema::TableId::State(app.selected_view_id)]),
                ]
            }
            "schema_missing" => vec![
                Page::MakePage(
                    struct_id(&app, "Order").type_id().unwrap().uuid(),
                    templates::from_struct::Shape::Form,
                ),
                Page::Edit(schema::Edit::AddRow(struct_id(&app, "Order"))),
                Page::Selected(vec![struct_id(&app, "Order")]),
            ],
            "schema_enum" => vec![Page::Selected(vec![schema::TableId::Enum(
                app.type_system.get_enum_by_name("Status").unwrap().id,
            )])],
            "schema_problem" => {
                let view = schema::TableId::State(app.selected_view_id);
                let row = app.schema_page.tables()[0].rows[1].id;
                let taken = "checkbox_checked".to_string();
                vec![Page::Edit(schema::Edit::RenameRow(view, row, taken))]
            }
            other => panic!("no picture called {other}"),
        };
        for msg in messages {
            let _ = app.update(Message::ViewMessages(ViewMessage::SchemaPage(msg)));
        }
        let page = views::schema_page::view(&app.schema_page, &app.type_system, &app.schema_layout)
            .map(|msg| Message::ViewMessages(ViewMessage::SchemaPage(msg)))
            .boxed();
        shoot(&name, [1400.0, 900.0], page, &app);
    }

    fn struct_id(app: &AdUiBuilder, name: &str) -> schema::TableId {
        schema::TableId::Struct(app.type_system.get_struct_by_name(name).unwrap().id)
    }

    fn add_template(app: &mut AdUiBuilder, name: &str) {
        let id = templates::TemplateId(name.to_string());
        let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(
            add_views::Message::Template(views::template_picker::Message::Picked(id)),
        )));
    }

    #[test]
    fn an_app_shell_makes_three_pages_and_undoes_in_one_step() {
        let (mut app, _) = AdUiBuilder::new();
        let before = app.undo_step();
        app.flows.push(action_system::flow::AppFlow::new(
            "Mine".to_string(),
            action_system::flow::Trigger::Called,
        ));

        add_template(&mut app, "App shell");
        assert_eq!((app.views.len(), app.flows.len()), (4, 2));
        let main = app.generated_files["main.rs"].clone();
        assert!(main.contains("PageSelection::Settings"), "{main}");

        // The pages are not told apart by anything but their role, so they
        // all follow it.
        for name in ["items.rs", "details.rs", "settings.rs"] {
            assert!(app.generated_files.contains_key(name), "{name}");
        }

        let _ = app.update(Message::Undo);
        assert!(app.undo_step().views == before.views);
        assert_eq!(app.flows.len(), 1);
        let _ = app.update(Message::Redo);
        assert_eq!((app.views.len(), app.flows.len()), (4, 2));
        assert_eq!(app.generated_files["main.rs"], main);
        let _ = app.update(Message::Undo);
        assert_eq!((app.views.len(), app.flows.len()), (1, 1));
    }

    #[test]
    fn a_tree_that_is_not_of_the_selected_view_selects_there() {
        use add_views::Message as Views;
        use widget_tree::Message as Tree;

        fn send(app: &mut AdUiBuilder, msg: Views) {
            let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(msg)));
        }

        let mut app = orders_app();
        let orders = app.selected_view_id;
        let column = app.views[&orders].hierarchy.root().children[0].id;
        send(&mut app, Views::Template(views::template_picker::Message::Blank));
        let blank = app.selected_view_id;
        assert_ne!(orders, blank);

        // The pointer alone changes nothing.
        send(&mut app, Views::InTree(orders, Tree::RowEntered(column)));
        assert_eq!((app.selected_view_id, app.hovered_row), (blank, Some((orders, column))));

        send(&mut app, Views::InTree(orders, Tree::SelectWidgets([column.0].into())));
        assert_eq!(app.selected_view_id, orders);
        let selected = app.selected_widget().map(|widget| (widget.id, widget.widget_type));
        assert_eq!(selected, Some((column, WidgetType::Column)));
        assert_eq!(app.focused_row, Some(column));

        // A picker that closes because something else was pressed.
        let closed = views::widget_picker::Message::Toggled(column, false);
        send(&mut app, Views::InTree(blank, Tree::Picker(closed)));
        assert_eq!(app.selected_view_id, orders);

        // The row that had the focus is of another view now.
        send(&mut app, Views::ViewSelected(blank));
        assert_eq!((app.selected_view_id, app.focused_row), (blank, None));
    }

    #[test]
    fn a_view_is_not_shown_inside_itself() {
        let mut app = orders_app();
        let outer = app.selected_view_id;
        let blank = add_views::Message::Template(views::template_picker::Message::Blank);
        let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(blank)));
        let inner = app.selected_view_id;
        let show = |app: &mut AdUiBuilder, page: Uuid, shown: &[Uuid]| {
            let hierarchy = &mut app.views.get_mut(&page).unwrap().hierarchy;
            let root = hierarchy.root().id;
            let column = match hierarchy.root().children.first() {
                Some(column) => column.id,
                None => hierarchy.add_child(root, WidgetType::Column).unwrap(),
            };
            let id = hierarchy.add_child(column, WidgetType::ViewReference).unwrap();
            let widget = hierarchy.get_widget_by_id_mut(id).unwrap();
            widget.properties.referenced_view_id = Some(shown[0]);
            widget.properties.extra_view_ids = shown[1..].to_vec();
        };
        show(&mut app, outer, &[inner]);
        app.regenerate_code();
        assert!(schema::is_in(&app.views, outer, inner) && !schema::is_in(&app.views, inner, outer));

        // Itself, and what shows it: both go, and the outer one stays.
        show(&mut app, inner, &[inner, outer]);
        app.regenerate_code();
        assert!(schema::is_in(&app.views, outer, inner) && !schema::is_in(&app.views, inner, outer));
        assert!(schema::break_loops(&mut app.views).is_empty());
    }

    fn opened(text: &str) -> AdUiBuilder {
        AdUiBuilder::from_project_data(persistence::deserialize_project(text).unwrap())
    }

    /// The selected view, or a widget of it, saved as a template.
    fn saved(app: &mut AdUiBuilder, name: &str, widget: Option<WidgetId>) -> templates::Template {
        use views::template_picker::Message as Picker;

        let hierarchy = &mut app.views.get_mut(&app.selected_view_id).unwrap().hierarchy;
        let widget = widget.unwrap_or(hierarchy.root().id);
        hierarchy.set_selected_ids([widget].into());
        for msg in [Picker::SaveToggled(true), Picker::SaveAs(name.to_string()), Picker::Save] {
            let msg = add_views::Message::Template(msg);
            let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(msg)));
        }
        assert_eq!(app.template_state.problem, None);
        app.templates.last().unwrap().clone()
    }

    fn put_in(app: &mut AdUiBuilder, template: &templates::Template) {
        if !app.templates.iter().any(|other| other.id == template.id) {
            app.templates.push(template.clone());
        }
        add_template(app, &template.id.0);
        assert_eq!(app.template_state.problem, None);
    }

    /// What the project says as a file, once it is known to work.
    fn working(app: &mut AdUiBuilder) -> String {
        app.refresh_run();
        assert_eq!(app.run.problems().map(|it| it.text.clone()).collect::<Vec<_>>(), [""; 0]);
        let text = project_file::write(&app.project_data());
        if let Err(troubles) = project_file::read(&text) {
            panic!("{troubles:#?}\n{text}");
        }
        text
    }

    #[test]
    fn pages_saved_as_templates_bring_what_makes_them_work() {
        let mut app = opened(include_str!("command/books.adui"));
        let books = saved(&mut app, "Library", None);
        let brings = books.whole().unwrap().brings();
        assert_eq!(brings.flows, app.flows.len());
        assert_eq!(brings.pages, ["Book details", "On the shelf", "Lent out"]);
        let mut app = opened(include_str!("command/hours.adui"));
        let hours = saved(&mut app, "Timesheet", None);
        assert_eq!(hours.whole().unwrap().brings().flows, app.flows.len());

        let (mut app, _) = AdUiBuilder::new();
        let first = app.selected_view_id;
        put_in(&mut app, &books);
        assert_eq!((app.selected_view_id, app.views.len(), app.flows.len()), (first, 4, 10));
        assert!(app.views[&first].is_main);
        working(&mut app);
        put_in(&mut app, &hours);
        assert_eq!((app.views.len(), app.flows.len(), app.type_system.structs.len()), (7, 15, 4));
        let once = working(&mut app);

        // Again: pages and flows of its own, but the same types.
        put_in(&mut app, &books);
        assert_eq!((app.views.len(), app.flows.len(), app.type_system.structs.len()), (11, 25, 4));
        working(&mut app);
        let _ = app.update(Message::Undo);
        assert_eq!(working(&mut app), once);
    }

    #[test]
    fn a_type_of_the_same_name_that_differs_gets_another_name() {
        let mut app = opened(include_str!("command/books.adui"));
        let books = saved(&mut app, "Library", None);
        let changed = include_str!("command/books.adui").replace("lent_on: Option<Date>", "lent_on: Option<Date>\n      shelf: String");
        let mut app = opened(&changed);
        put_in(&mut app, &books);
        let names: Vec<&str> = app.type_system.structs.values().map(|def| def.name.as_str()).collect();
        assert!(names.contains(&"Book") && names.contains(&"Book2"), "{names:?}");
        assert!(working(&mut app).contains("make: Book2"));
    }

    #[test]
    fn a_section_brings_its_flows_and_state() {
        let mut app = opened(include_str!("../examples/order_screen.adui"));
        let page = app.selected_view_id;
        let inside = app.views[&page].hierarchy.root().children[0].id;
        let (flows, state) = (app.flows.len(), app.views[&page].custom_state.len());
        let button = {
            let mut found = None;
            schema::each_widget(app.views[&page].hierarchy.root(), &mut |widget| {
                found = found.or((widget.widget_type == WidgetType::Button).then_some(widget.id));
            });
            found.unwrap()
        };
        let section = saved(&mut app, "Order", Some(inside));
        let small = saved(&mut app, "One button", Some(button)).whole().unwrap().brings();
        assert!(small.flows < flows && small.pages.is_empty(), "{small:?}");
        let brings = section.whole().unwrap().brings();
        assert!(brings.flows > 0 && brings.state > 0, "{brings:?}");

        let (mut other, _) = AdUiBuilder::new();
        put_in(&mut other, &section);
        assert_eq!(other.flows.len(), brings.flows);
        assert_eq!(other.views[&other.selected_view_id].name, "Order page");
        working(&mut other);

        // Beside the first one, on the page that has the state already.
        let root = app.views[&page].hierarchy.root().children[0].id;
        let pick = views::widget_picker::Pick::Template(section.id.clone());
        let _ = app.add_from_picker(root, pick);
        assert_eq!(app.views[&page].custom_state.len(), state);
        assert_eq!(app.flows.len(), flows + brings.flows);
        working(&mut app);
    }

    /// Presses what says something in the preview, as with the mouse.
    fn press_in_preview(app: &mut AdUiBuilder, says: &str) {
        let settings = iced::Settings {
            fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
            ..Default::default()
        };
        let messages: Vec<Message> = {
            let window = app.project_window(app.selected_view_id);
            let mut ui = iced_test::Simulator::with_size(settings, [1200.0, 800.0], window);
            ui.click(says).unwrap_or_else(|error| panic!("{says}: {error}"));
            ui.into_messages().collect()
        };
        assert!(!messages.is_empty(), "{says} does nothing");
        for message in messages {
            let _ = app.update(message);
        }
    }

    fn shows_text(app: &AdUiBuilder, says: &str) -> bool {
        let settings = iced::Settings {
            fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
            ..Default::default()
        };
        let window = app.project_window(app.selected_view_id);
        iced_test::Simulator::with_size(settings, [1200.0, 800.0], window).find(says).is_ok()
    }

    const MENU: &str = r#"
app: Menu
pages:
  Items:
    main: true
    state: { count: i64 }
    layout:
      column:
      children:
        - text: The real list
        - button: New item
          name: new
  Item form:
    layout:
      column:
      children:
        - text: Fill this in
        - button: Back
          name: back
  Frame:
    layout:
      column:
      children:
        - button: To items
          name: to_items
          style_condition_field: shown_selection
          style_condition_value: ShownSelection::StandIn
          active_style_name: Primary
        - button: To home
          name: to_home
        - view_reference: Home
          name: shown
          more_pages: [Stand in]
  Home:
    layout: { column: , children: [ { text: This is home } ] }
  Stand in:
    layout: { column: , children: [ { text: Put a page here } ] }
flows:
  Begin:
    when: start
    do: [ { set: { count: "=self.count + 1" } } ]
  New:
    when: new.on_press
    do: [ { go to: Item form } ]
  Back:
    page: Item form
    when: back.on_press
    do: [ { go to: Items } ]
  Show items:
    page: Frame
    when: to_items.on_press
    do: [ { go to: Stand in, in: shown } ]
  Show home:
    page: Frame
    when: to_home.on_press
    do: [ { go to: Home, in: shown } ]
"#;

    /// A name that is no name in Rust, as a file's often is, does not stop
    /// the project, and neither does a flow that is only begun.
    #[test]
    fn a_page_can_have_any_name() {
        let menu = MENU.replace("Stand in", "stand-in");
        let menu = menu.replace("Home", "2nd home!") + r#"
  New flow:
    when: "?.on_press"
    do: [ { set: { "?": "" } } ]
    loose: [ [ { rust: Sadasd asd } ] ]
"#;
        let mut app = opened(&menu);
        app.refresh_run();
        assert!(!app.run.is_stuck(), "{:?}", app.run.problems().map(|it| &it.text).collect::<Vec<_>>());
        app.selected_view_id = app.views.values().find(|view| view.name == "Frame").unwrap().id;
        assert!(shows_text(&app, "This is home"));
        press_in_preview(&mut app, "To items");
        assert!(shows_text(&app, "Put a page here"));
        press_in_preview(&mut app, "To home");
        assert!(shows_text(&app, "This is home"));
    }

    /// What a template's placeholder is there for: a menu goes on working
    /// when another page takes the place of one of its pages.
    #[test]
    fn a_page_that_takes_the_place_of_another_is_switched_to() {
        let mut app = opened(MENU);
        let id = |app: &AdUiBuilder, name: &str| {
            app.views.values().find(|view| view.name == name).unwrap().id
        };
        let (frame, items) = (id(&app, "Frame"), id(&app, "Items"));
        let send = |app: &mut AdUiBuilder, msg| {
            let msg = add_views::Message::InTree(frame, msg);
            let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(msg)));
        };
        let mut switcher = None;
        schema::each_widget(app.views[&frame].hierarchy.root(), &mut |widget| {
            switcher = switcher.or((widget.widget_type == WidgetType::ViewReference).then_some(widget.id));
        });
        let switcher = switcher.unwrap();
        let change = |change| widget_tree::Message::PropertyChanged(switcher, change);

        send(&mut app, change(PropertyChange::SetExtraViewRef(0, items)));
        let text = working(&mut app);
        assert!(text.contains("ShownSelection::Items") && !text.contains("StandIn"), "{text}");
        // What shows the others is what the application begins with.
        assert!(app.views[&frame].is_main && !app.views[&items].is_main);
        assert_eq!(app.run.value(items, "count"), Some("1"));

        assert!(shows_text(&app, "This is home"));
        press_in_preview(&mut app, "To items");
        assert!(shows_text(&app, "The real list") && !shows_text(&app, "This is home"));
        press_in_preview(&mut app, "To home");
        assert!(shows_text(&app, "This is home"));

        // The form comes into the frame, too, where it was in its place.
        send(&mut app, change(PropertyChange::BringPages));
        working(&mut app);
        for (press, shown) in [("To items", "The real list"), ("New item", "Fill this in"), ("Back", "The real list")] {
            press_in_preview(&mut app, press);
            assert!(shows_text(&app, shown) && shows_text(&app, "To home"), "{press}");
        }

        let _ = app.update(Message::Undo);
        working(&mut app);
        let _ = app.update(Message::Undo);
        app.refresh_run();
        assert_eq!(app.run.problems().next(), None);
        assert!(app.views[&items].is_main);
        let stand_in = id(&app, "Stand in");
        let goes = |flow: &AppFlow| {
            use action_system::flow::{Destination, NodeKind};
            flow.nodes.iter().any(|node| {
                matches!(node.kind, NodeKind::GoTo(Some(Destination::Switcher { page, .. })) if page == stand_in)
            })
        };
        assert!(app.flows.iter().any(goes));
    }

    /// An open list in a flow, and what is asked when a template is saved.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn popup_pictures() {
        use action_system::editor::Message as Edit;
        use iced::keyboard::key::Named;

        let mut app = match std::env::var("PROJECT") {
            Ok(path) => opened(&std::fs::read_to_string(path).unwrap()),
            Err(_) => opened(include_str!("command/books.adui")),
        };
        let page = app.selected_view_id;
        let root = app.views[&page].hierarchy.root().id;
        app.views.get_mut(&page).unwrap().hierarchy.set_selected_ids([root].into());
        let msg = add_views::Message::Template(views::template_picker::Message::SaveToggled(true));
        let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(msg)));
        let editor = window::Id::unique();
        for (id, kind) in [(editor, WindowEnum::Editor), (window::Id::unique(), WindowEnum::Visualizer)] {
            app.windows.insert(id, Window::new(id, kind));
        }
        shoot("save_template", [1500.0, 950.0], app.view(editor), &app);

        let id = app.flows.iter().find(|flow| ["Add book", "Create project"].contains(&&*flow.name)).unwrap().id;
        let _ = app.update(Message::ViewMessages(ViewMessage::Flows(Edit::Opened(id))));
        let settings = iced::Settings {
            fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
            ..Default::default()
        };
        let folder = code_gen_version_two::build_dir().join("pictures");
        let at = std::env::var("AT").unwrap_or_default();
        let at: Vec<f32> = at.split(',').filter_map(|n| n.parse().ok()).collect();
        let page =
            action_system::editor::view(&app.flows, &app.flow_editor, &app.flow_choices, &app.run)
                .map(|msg| Message::ViewMessages(ViewMessage::Flows(msg)))
                .boxed();
        let mut ui = iced_test::Simulator::with_size(settings, [1500.0, 900.0], page);
        let theme = app.settings.look.theme();
        let _ = ui.tap_key(Named::Shift);
        let _ = ui.snapshot(theme).expect("drawn");
        if let [x, y] = at[..] {
            ui.point_at(iced::Point::new(x, y));
            let _ = ui.simulate(iced_test::simulator::click());
        }
        let _ = std::fs::remove_file(folder.join("open_list-wgpu.png"));
        ui.snapshot(theme).expect("drawn").matches_image(folder.join("open_list")).expect("saved");
    }

    /// Every one of FILES as a template, all of them in one new project that
    /// is written to OUT.
    #[test]
    #[ignore = "needs FILES and OUT"]
    fn templates_of_choice() {
        let (mut all, _) = AdUiBuilder::new();
        for file in std::env::var("FILES").unwrap().split(';') {
            let mut app = opened(&std::fs::read_to_string(file).unwrap());
            let main = app.views.values().find(|view| view.is_main).unwrap();
            app.selected_view_id = main.id;
            let name = main.name.clone();
            let template = saved(&mut app, &name, None);
            println!("{name}: {:?} of {} flows", template.whole().unwrap().brings(), app.flows.len());
            put_in(&mut all, &template);
            working(&mut all);
        }
        let out = std::env::var("OUT").unwrap();
        std::fs::write(&out, working(&mut all)).unwrap();
        add_template(&mut all, "App shell");
        std::fs::write(out.replace(".adui", "-shell.adui"), working(&mut all)).unwrap();
    }

    #[test]
    fn a_selection_becomes_a_template_and_goes_again() {
        use views::template_picker::Message as Picker;

        fn send(app: &mut AdUiBuilder, msg: Picker) {
            let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(
                add_views::Message::Template(msg),
            )));
        }

        let mut app = orders_app();
        let view = app.views.get_mut(&app.selected_view_id).unwrap();
        let column = view.hierarchy.root().children[0].id;
        view.hierarchy.set_selected_ids([column].into());
        let built_in = app.templates.len();

        send(&mut app, Picker::SaveToggled(true));
        assert_eq!(app.template_state.saving.as_deref(), Some("Column"));
        send(&mut app, Picker::SaveAs("Order fields".to_string()));
        send(&mut app, Picker::Save);
        assert!(app.template_state.saving.is_none());
        let id = app.templates[built_in].id.clone();

        // On a page of its own, and inside another widget.
        send(&mut app, Picker::Picked(id.clone()));
        let page = &app.views[&app.selected_view_id];
        assert_eq!(page.name, "Order fields");
        assert_eq!(page.hierarchy.root().children[0].children[0].children.len(), 3);
        let inside = page.hierarchy.root().children[0].id;
        let pick = views::widget_picker::Pick::Template(id.clone());
        assert!(app.picker_matches(inside).contains(&pick));

        send(&mut app, Picker::AskToRemove(id.clone()));
        assert_eq!(app.templates.len(), built_in + 1);
        send(&mut app, Picker::Remove(id));
        assert_eq!(app.templates.len(), built_in);
        assert!(!app.picker_matches(inside).contains(&pick));
    }

    #[test]
    fn a_page_is_made_from_a_table_and_keeps_up_with_it() {
        use schema::Edit;
        use templates::from_struct::Shape;
        use views::schema_page::Message as Page;

        fn send(app: &mut AdUiBuilder, page: Page) {
            let _ = app.update(Message::ViewMessages(ViewMessage::SchemaPage(page)));
        }

        let mut app = orders_app();
        let order = struct_id(&app, "Order");
        let id = order.type_id().unwrap().uuid();
        app.selected_view = navigation_bar::ViewSelection::Schema;
        send(&mut app, Page::MakePage(id, Shape::Form));
        assert_eq!(app.selected_view, navigation_bar::ViewSelection::Main);
        let page = app.selected_view_id;
        assert_eq!(app.views[&page].name, "Order form");
        assert!(app.schema_page.missing_from(page).is_none());

        send(&mut app, Page::Edit(Edit::AddRow(order)));
        assert_eq!(app.schema_page.missing_from(page).unwrap().fields.len(), 1);
        let widgets = |app: &AdUiBuilder| {
            let mut count = 0;
            schema::each_widget(app.views[&page].hierarchy.root(), &mut |_| count += 1);
            count
        };
        let before = widgets(&app);
        send(&mut app, Page::SettleMissing(page, true));
        assert_eq!(widgets(&app), before + 3);
        assert!(app.schema_page.missing_from(page).is_none());

        let _ = app.update(Message::Undo);
        assert_eq!(widgets(&app), before);
        assert!(app.schema_page.missing_from(page).is_some());

        // It is still so after saving and loading.
        let json = serde_json::to_string(&app.views[&page]).unwrap();
        let loaded: AppView = serde_json::from_str(&json).unwrap();
        assert!(loaded.made_from == app.views[&page].made_from);
    }

    /// Sends a message and everything that comes of it.
    fn settle(app: &mut AdUiBuilder, message: Message) {
        let task = app.update(message);
        for message in code_gen_version_two::compile_check::finished(task) {
            settle(app, message);
        }
        if app.run.is_stale() {
            settle(app, Message::RefreshRun);
        }
    }

    fn rows_message(app: &mut AdUiBuilder, message: views::rows_page::Message) {
        let message = views::schema_page::Message::Rows(message);
        settle(app, Message::ViewMessages(ViewMessage::SchemaPage(message)));
    }

    /// Orders that are kept, with the rows on screen.
    fn kept_orders_app() -> AdUiBuilder {
        let mut app = orders_app();
        app.selected_view = navigation_bar::ViewSelection::Schema;
        let order = struct_id(&app, "Order").type_id().unwrap().uuid();
        let keep = views::schema_page::Message::Edit(schema::Edit::Keep(order, true));
        settle(&mut app, Message::ViewMessages(ViewMessage::SchemaPage(keep)));
        rows_message(&mut app, views::rows_page::Message::Open(true));
        app
    }

    #[test]
    fn rows_are_added_changed_and_deleted_by_hand() {
        use views::rows_page::Message as Rows;

        let mut app = kept_orders_app();
        let view = app.selected_view_id;
        let list = |app: &AdUiBuilder| app.run.value(view, "orders").unwrap().to_string();
        let cell = |app: &AdUiBuilder, name: &str| {
            let table = app.rows_page.table().unwrap();
            table.columns.iter().position(|column| column.name == name).unwrap()
        };
        let (customer, total, due) =
            (cell(&app, "customer"), cell(&app, "total"), cell(&app, "due"));
        let mut send = |message| rows_message(&mut app, message);
        send(Rows::New);
        send(Rows::Cell(customer, Some("Ann".into())));
        send(Rows::Cell(total, Some("a lot".into())));
        send(Rows::Save);
        // Refused, and still there to be put right.
        send(Rows::Cell(total, Some("12.50".into())));
        send(Rows::Cell(due, Some("2026-02-28".into())));
        send(Rows::Save);
        send(Rows::New);
        send(Rows::Cell(customer, Some("Bo".into())));
        send(Rows::Save);
        assert_eq!(app.rows_page.note, None);
        let both = list(&app);
        assert!(both.contains("Ann") && both.contains("total: 12.50") && both.contains("Bo"), "{both}");
        assert!(both.contains("due: Some(2026-02-28)"), "{both}");

        rows_message(&mut app, Rows::StartWith(true));
        rows_message(&mut app, Rows::Pick(0));
        rows_message(&mut app, Rows::Cell(customer, Some("Cy".into())));
        rows_message(&mut app, Rows::Save);
        rows_message(&mut app, Rows::Pick(1));
        rows_message(&mut app, Rows::Delete);
        let one = list(&app);
        assert!(one.contains("Cy") && !one.contains("Ann") && !one.contains("Bo"), "{one}");

        // A field that is new since then does not get in the way.
        let order = struct_id(&app, "Order");
        let add = views::schema_page::Message::Edit(schema::Edit::AddRow(order));
        settle(&mut app, Message::ViewMessages(ViewMessage::SchemaPage(add)));
        rows_message(&mut app, Rows::Reset);
        let again = list(&app);
        assert!(again.contains("Ann") && again.contains("Bo") && !again.contains("Cy"), "{again}");
        assert_eq!(app.run.problems().count(), 0);

        rows_message(&mut app, Rows::StartWith(false));
        rows_message(&mut app, Rows::Reset);
        assert_eq!(list(&app), "[]");
    }

    #[test]
    fn a_renamed_field_keeps_its_rows_and_a_removed_one_can_come_back() {
        use schema::Edit;
        use views::rows_page::Message as Rows;

        let mut app = kept_orders_app();
        for message in [Rows::New, Rows::Cell(1, Some("Ann".into())), Rows::Save] {
            rows_message(&mut app, message);
        }
        let order = struct_id(&app, "Order");
        let id = order.type_id().unwrap().uuid();
        let customer = app.type_system.structs[&id].fields[1].id;
        let edit = |app: &mut AdUiBuilder, edit| {
            let edit = views::schema_page::Message::Edit(edit);
            settle(app, Message::ViewMessages(ViewMessage::SchemaPage(edit)));
            rows_message(app, Rows::Open(true));
        };
        let view = app.selected_view_id;
        let list = |app: &AdUiBuilder| app.run.value(view, "orders").unwrap().to_string();
        edit(&mut app, Edit::RenameRow(order, schema::RowId::Field(customer), "buyer".into()));
        assert!(list(&app).contains("buyer: \"Ann\""), "{}", list(&app));

        edit(&mut app, Edit::RemoveRow(order, schema::RowId::Field(customer)));
        assert!(!list(&app).contains("Ann"));
        assert_eq!(app.rows_page.left(), ["orders.buyer: 1"]);
        settle(&mut app, Message::Undo);
        rows_message(&mut app, Rows::Open(true));
        assert!(list(&app).contains("buyer: \"Ann\""));
        assert!(app.rows_page.left().is_empty());

        edit(&mut app, Edit::RemoveRow(order, schema::RowId::Field(customer)));
        rows_message(&mut app, Rows::DeleteLeft(0));
        assert_eq!(app.rows_page.note, None);
        assert!(app.rows_page.left().is_empty());
        edit(&mut app, Edit::Keep(id, false));
        assert_eq!(app.rows_page.left(), ["orders: 1"]);
        rows_message(&mut app, Rows::DeleteLeft(0));
        assert!(app.rows_page.left().is_empty() && app.rows_page.note.is_none());
    }

    #[test]
    fn a_project_is_exported_with_its_rows() {
        use export::Message as Export;
        use views::rows_page::Message as Rows;

        let folder = std::env::temp_dir().join(format!("adui-exported-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut app = kept_orders_app();
        for message in [Rows::New, Rows::Cell(1, Some("Ann".into())), Rows::Save] {
            rows_message(&mut app, message);
        }
        rows_message(&mut app, Rows::StartWith(true));
        let send = |app: &mut AdUiBuilder, message| {
            let message = widget_tree::Message::Export(message);
            settle(app, Message::ViewMessages(ViewMessage::WidgetTree(message)));
        };
        send(&mut app, Export::Name("Ann's shop".into()));
        send(&mut app, Export::To(folder.clone()));
        assert_eq!(app.export.note.as_ref().map(|(bad, _)| *bad), Some(false), "{:?}", app.export);
        let read = |file: &str| std::fs::read_to_string(folder.join("ann_s_shop").join(file)).unwrap();
        assert!(read("Cargo.toml").contains("name = \"ann_s_shop\""));
        let main = read("src/main.rs");
        let title = main.split("fn title").nth(1).unwrap().lines().nth(1).unwrap().trim();
        assert_eq!(title, "String::from(\"Ann's shop\")");
        assert!(read("src/starting.json").contains("Ann"));
        assert!(read("src/database.rs").contains("include_str!(\"starting.json\")"));
        assert_eq!(app.exported.updates.len(), 1);

        // A second version, from a project that forgot about the first.
        app.exported = Default::default();
        send(&mut app, Export::WithRows(false));
        let order = struct_id(&app, "Order");
        let add = views::schema_page::Message::Edit(schema::Edit::AddRow(order));
        settle(&mut app, Message::ViewMessages(ViewMessage::SchemaPage(add)));
        std::fs::write(folder.join("ann_s_shop/src/main.rs"), "mine").unwrap();
        send(&mut app, Export::To(folder.clone()));
        assert_eq!(app.export.changed, ["src/main.rs"]);
        assert_eq!(read("src/main.rs"), "mine");
        send(&mut app, Export::Replace);
        assert_eq!(app.export.note.as_ref().map(|(bad, _)| *bad), Some(false), "{:?}", app.export);
        assert_ne!(read("src/main.rs"), "mine");
        assert_eq!(app.exported.updates.len(), 2);
        assert!(read("src/database.rs").contains("ALTER TABLE"));
        assert!(!folder.join("ann_s_shop/src/starting.json").exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The order screen, opened from a folder of its own.
    fn order_screen(name: &str) -> (AdUiBuilder, PathBuf) {
        let folder = std::env::temp_dir().join(format!("adui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("shop.adui");
        std::fs::write(&file, include_str!("../examples/order_screen.adui")).unwrap();
        let mut app = AdUiBuilder::new().0;
        let text = persistence::load_project(&file).unwrap();
        settle(&mut app, Message::ProjectLoaded(file.clone(), text));
        (app, file)
    }

    /// Somebody else changes the file, and the builder hears of it.
    fn from_outside(app: &mut AdUiBuilder, file: &std::path::Path, from: &str, to: &str) {
        let text = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
        assert!(text.contains(from), "{from}");
        std::fs::write(file, text.replacen(from, to, 1)).unwrap();
        heard(app, file);
    }

    fn heard(app: &mut AdUiBuilder, file: &std::path::Path) {
        let files = follow::Files::read(file).unwrap();
        settle(app, Message::File(follow::Message::Changed(file.to_path_buf(), files)));
    }

    #[test]
    fn a_change_to_the_file_is_followed() {
        let (mut app, file) = order_screen("followed");
        heard(&mut app, &file);
        assert!(app.undo_stack.is_empty() && !app.unsaved_changes);

        // The preview goes on where it was.
        let view = app.selected_view_id;
        let project = |app: &AdUiBuilder| serde_json::to_string(&app.project_data()).unwrap();
        let customer = {
            let generator = code_gen_version_two::CodeGeneratorV2::new(
                &app.views, &app.windows, &app.theme, &app.type_system, &app.flows,
            );
            let names = &generator.project().unwrap().names[&view];
            *names.iter().find(|(_, name)| *name == "customer").unwrap().0
        };
        app.run.event((view, customer, "on_input"), vec![logic::run::Arg::Text("Ann".into())]);
        let ann = |app: &AdUiBuilder| {
            let state = app.run.state();
            state.iter().flat_map(|(_, fields)| fields).any(|field| {
                field.name == "customer_value" && field.value == "\"Ann\""
            })
        };
        assert!(ann(&app));
        let before = project(&app);
        from_outside(&mut app, &file, "Start over", "Begin again");
        assert!(project(&app).contains("Begin again") && ann(&app));
        assert!(app.file.news.is_none() && !app.unsaved_changes);
        assert_eq!(app.undo_stack.len(), 1);
        let after = project(&app);
        settle(&mut app, Message::Undo);
        assert_eq!(project(&app), before);
        settle(&mut app, Message::Redo);
        assert_eq!(project(&app), after);

        // A mistake changes nothing, and says where it is.
        from_outside(&mut app, &file, "Begin again", "Begin again\n        color: [");
        let Some(follow::News::Broken(problem)) = &app.file.news else { panic!("{:?}", app.file.news) };
        assert!(problem.starts_with("line "), "{problem}");
        assert_eq!(project(&app), after);
        from_outside(&mut app, &file, "\n        color: [", "");
        assert!(app.file.news.is_none());
        assert_eq!(app.undo_stack.len(), 1);
        drop(app);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    /// The window goes where an AI is at work, unless the person went
    /// elsewhere, and all of it can be taken back at once.
    #[test]
    fn a_build_is_followed_and_taken_back() {
        let (mut app, file) = order_screen("build");
        heard(&mut app, &file);
        let first = app.selected_view_id;
        let project = |app: &AdUiBuilder| serde_json::to_string(&app.project_data()).unwrap();
        let before = project(&app);

        let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        let page = |name: &str| format!("  {name}:\n    layout: {{ column: , children: [ {{ text: Hello from {name} }} ] }}\n");
        assert!(text.contains("\nflows:\n"));
        let write = |app: &mut AdUiBuilder, more: &str| {
            std::fs::write(&file, text.replacen("\nflows:\n", &format!("\n{more}\nflows:\n"), 1)).unwrap();
            heard(app, &file);
        };
        write(&mut app, &page("Help"));
        assert_eq!(app.views[&app.selected_view_id].name, "Help");
        assert_eq!(app.live.build.as_ref().unwrap().words, "New page Help");
        assert!(shows_text(&app, "Hello from Help"));
        let lit = |app: &AdUiBuilder| app.run.views.values().any(|view| !view.hierarchy.fresh.is_empty());
        assert!(lit(&app));
        settle(&mut app, Message::Live(live::Message::Faded(1)));
        assert!(!lit(&app));

        let _ = app.update(Message::ViewMessages(ViewMessage::AddViews(add_views::Message::ViewSelected(first))));
        assert!(!app.live.follows());
        write(&mut app, &format!("{}{}", page("Help"), page("About")));
        assert_eq!(app.selected_view_id, first);
        assert_eq!((app.views.len(), app.live.build.as_ref().unwrap().steps), (3, 2));

        settle(&mut app, Message::Live(live::Message::TakeBack));
        assert_eq!(project(&app), before);
        assert!(app.live.build.is_none() && app.unsaved_changes);
        settle(&mut app, Message::Undo);
        assert_eq!(app.views.len(), 3);
        drop(app);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    /// What a text field did with a key is not done to the project as well.
    #[test]
    fn keys_belong_to_the_field_they_are_typed_in() {
        let press = |key: keyboard::Key, modifiers, status| {
            let event = event::Event::Keyboard(keyboard::Event::KeyPressed {
                modified_key: key.clone(),
                physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                text: None,
                repeat: false,
                key,
                modifiers,
            });
            handle_event(event, status, window::Id::unique())
        };
        let delete = keyboard::Key::Named(keyboard::key::Named::Delete);
        let undo = keyboard::Key::Character("z".into());
        let (none, ctrl) = (keyboard::Modifiers::empty(), keyboard::Modifiers::CTRL);
        assert!(press(delete.clone(), none, event::Status::Captured).is_none());
        assert!(press(undo.clone(), ctrl, event::Status::Captured).is_none());
        assert!(matches!(press(delete, none, event::Status::Ignored), Some(Message::DeleteFocusedRow)));
        assert!(matches!(press(undo, ctrl, event::Status::Ignored), Some(Message::Undo)));
        let save = keyboard::Key::Character("s".into());
        assert!(matches!(press(save, ctrl, event::Status::Captured), Some(Message::SaveProject)));
    }

    #[test]
    fn nobody_loses_what_they_changed() {
        use follow::{Message as File, News};

        let (mut app, file) = order_screen("both");
        let on_disk = || std::fs::read_to_string(&file).unwrap();
        let mine = |app: &mut AdUiBuilder, name: &str| {
            app.push_undo();
            app.app_name = name.to_string();
            app.regenerate_code();
        };
        // Only looking at something is no change.
        app.flows[0].zoom = 0.5;
        from_outside(&mut app, &file, "Start over", "Begin");
        assert!(app.file.news.is_none());
        assert_eq!(app.flows[0].zoom, 0.5);

        mine(&mut app, "Mine");
        from_outside(&mut app, &file, "Begin", "Theirs");
        assert!(matches!(app.file.news, Some(News::Both(_, None))));
        assert_eq!(app.app_name, "Mine");
        settle(&mut app, Message::File(File::TakeTheirs));
        assert_ne!(app.app_name, "Mine");
        assert!(app.file.news.is_none() && !app.unsaved_changes);
        settle(&mut app, Message::Undo);
        assert_eq!(app.app_name, "Mine");

        // Saving before the builder heard of it asks too.
        let theirs = on_disk().replace("Theirs", "Others");
        std::fs::write(&file, &theirs).unwrap();
        settle(&mut app, Message::SaveProject);
        assert_eq!(on_disk(), theirs);
        assert!(matches!(app.file.news, Some(News::Both(_, None))));
        settle(&mut app, Message::File(File::KeepMine));
        assert!(on_disk().contains("Mine") && !app.unsaved_changes);
        settle(&mut app, Message::Undo);
        assert!(serde_json::to_string(&app.project_data()).unwrap().contains("Others"));
        settle(&mut app, Message::Redo);
        settle(&mut app, Message::SaveProject);
        assert!(app.file.news.is_none() && on_disk().contains("Mine"));

        // One with a mistake is kept beside it.
        mine(&mut app, "Mine too");
        std::fs::write(&file, "app: [").unwrap();
        heard(&mut app, &file);
        assert!(matches!(app.file.news, Some(News::Both(_, Some(_)))));
        settle(&mut app, Message::File(File::KeepMine));
        assert!(on_disk().contains("Mine too"));
        assert_eq!(std::fs::read_to_string(follow::beside_broken(&file)).unwrap(), "app: [");
        drop(app);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn the_starting_rows_are_in_the_project() {
        use views::rows_page::Message as Rows;

        let folder = std::env::temp_dir().join(format!("adui-starting-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("shop.adui");
        let mut app = kept_orders_app();
        for message in [Rows::New, Rows::Cell(1, Some("Ann".into())), Rows::Save] {
            rows_message(&mut app, message);
        }
        rows_message(&mut app, Rows::StartWith(true));
        app.save_to_path(&file).unwrap();
        // Somebody else has the project, but not the test database.
        let json = persistence::load_project(&file).unwrap();
        settle(&mut app, Message::ProjectLoaded(file.clone(), json));
        let view = app.selected_view_id;
        assert!(app.run.value(view, "orders").unwrap().contains("Ann"));
        assert!(folder.join("shop.test.db").exists());
        drop(app);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// One picture of the page with the rows, named by `PICTURE`.
    #[test]
    #[ignore = "draws a picture to look at"]
    fn rows_picture() {
        use views::rows_page::Message as Rows;

        let name = std::env::var("PICTURE").unwrap_or("rows".to_string());
        let mut app = kept_orders_app();
        for (at, customer) in ["Ann", "Bo", "Cy Twombly", "Dee"].into_iter().enumerate() {
            rows_message(&mut app, Rows::New);
            rows_message(&mut app, Rows::Cell(1, Some(customer.into())));
            rows_message(&mut app, Rows::Cell(2, Some(format!("{}.50", at * 7))));
            rows_message(&mut app, Rows::Save);
        }
        match name.as_str() {
            "rows_edit" => {
                rows_message(&mut app, Rows::Pick(1));
                rows_message(&mut app, Rows::Cell(2, Some("a lot".into())));
                rows_message(&mut app, Rows::Save);
            }
            "rows_both" => {
                app.file.news = Some(follow::News::Both(Default::default(), None));
            }
            "rows_broken" => {
                let problem = "line 12: There is no type `Strin`. Did you mean `String`?".to_string();
                app.file.news = Some(follow::News::Broken(problem));
            }
            "rows_link" => {
                let order = struct_id(&app, "Order").type_id().unwrap().uuid();
                let types = &mut app.type_system;
                let customer = types.add_struct("Customer".into()).unwrap();
                types.add_struct_field(customer, "name".into(), enum_builder::FieldType::String).unwrap();
                types.keep(customer, true).unwrap();
                let link = enum_builder::FieldType::Link(customer);
                types.add_struct_field(order, "buyer".into(), link).unwrap();
                app.regenerate_code();
                rows_message(&mut app, Rows::Table(customer));
                rows_message(&mut app, Rows::New);
                rows_message(&mut app, Rows::Cell(1, Some("Bee Ltd".into())));
                rows_message(&mut app, Rows::Save);
                rows_message(&mut app, Rows::Table(order));
                rows_message(&mut app, Rows::Pick(1));
                let table = app.rows_page.table().unwrap();
                let at = table.columns.iter().position(|column| column.name == "buyer").unwrap();
                let key = app.rows_page.first_key(customer);
                rows_message(&mut app, Rows::Cell(at, Some(key)));
                rows_message(&mut app, Rows::Save);
                rows_message(&mut app, Rows::Pick(1));
            }
            "rows_export" => {
                rows_message(&mut app, Rows::StartWith(true));
                app.export.note = Some((false, "Exported to D:\\apps\\shop".into()));
                app.export.changed = vec!["src/main.rs".into(), "Cargo.toml".into()];
                app.active_code_tab = "database.rs".into();
                app.update_code_view_content();
                app.selected_view = navigation_bar::ViewSelection::Code;
            }
            "rows_left" => {
                let order = struct_id(&app, "Order");
                let id = order.type_id().unwrap().uuid();
                let total = app.type_system.structs[&id].fields[2].id;
                let remove = schema::Edit::RemoveRow(order, schema::RowId::Field(total));
                let remove = views::schema_page::Message::Edit(remove);
                settle(&mut app, Message::ViewMessages(ViewMessage::SchemaPage(remove)));
                rows_message(&mut app, Rows::Open(true));
                rows_message(&mut app, Rows::Ask(Some(views::rows_page::Ask::Left(0))));
            }
            "rows_reset" => {
                rows_message(&mut app, Rows::Ask(Some(views::rows_page::Ask::Reset)));
            }
            _ => {}
        }
        let page = match name.as_str() {
            "rows_export" => full_code_view::view(
                Some(app.export_bar()),
                &app.generated_files,
                &app.active_code_tab,
                &app.code_view_content,
            )
            .map(|msg| Message::ViewMessages(ViewMessage::WidgetTree(msg)))
            .boxed(),
            _ => views::rows_page::view(&app.rows_page, false)
                .map(|msg| Message::ViewMessages(ViewMessage::SchemaPage(views::schema_page::Message::Rows(msg))))
                .boxed(),
        };
        let news = app.file.news.as_ref().map(|news| {
            follow::view(news, Some("shop.adui".as_ref())).map(Message::File).boxed()
        });
        let page = iced::widget::Column::new().extend(news).push(page).boxed();
        shoot(&name, [1400.0, 900.0], page, &app);
    }

    #[test]
    fn a_section_goes_into_the_picked_row() {
        use views::widget_picker::Pick;

        let mut app = orders_app();
        let column = app.views[&app.selected_view_id].hierarchy.root().children[0].id;
        let dialog = Pick::Template(templates::TemplateId("Dialog".to_string()));
        assert!(app.picker_matches(column).contains(&dialog));

        let _ = app.add_from_picker(column, dialog);
        let column = &app.views[&app.selected_view_id].hierarchy.root().children[0];
        let added = column.children.last().unwrap();
        assert_eq!(added.design.role.as_ref().unwrap().0, "dialog");
        let _ = app.update(Message::Undo);
        let column = &app.views[&app.selected_view_id].hierarchy.root().children[0];
        assert_eq!(column.children.len(), 3);
    }

    #[test]
    fn data_is_edited_on_the_schema_page() {
        use enum_builder::FieldType;
        use iced_nodegraph::PinRef;
        use schema::{Edit, RowId, TableId};
        use views::schema_page::Message as Page;

        fn send(app: &mut AdUiBuilder, page: Page) {
            let _ = app.update(Message::ViewMessages(ViewMessage::SchemaPage(page)));
        }
        fn row(app: &AdUiBuilder, table: TableId, name: &str) -> schema::Row {
            let table = app.schema_page.tables().iter().find(|t| t.id == table).unwrap();
            table.rows.iter().find(|row| row.name == name).unwrap().clone()
        }
        let has = |app: &AdUiBuilder, text: &str| app.generated_files["types.rs"].contains(text);

        let mut app = orders_app();
        let order = struct_id(&app, "Order");
        let item = struct_id(&app, "Item");
        let status = TableId::Enum(app.type_system.get_enum_by_name("Status").unwrap().id);
        let view = TableId::State(app.selected_view_id);

        // A name typed a letter at a time is one step to undo, and passes over
        // the ones that will not do.
        let steps = app.undo_stack.len();
        for name in ["Orde", "Ord", "", "B", "Bi", "Bill"] {
            send(&mut app, Page::Edit(Edit::RenameTable(order, name.to_string())));
        }
        assert!(has(&app, "pub struct Bill "));
        assert_eq!(app.undo_stack.len(), steps + 1);
        let _ = app.update(Message::Undo);
        assert!(has(&app, "pub struct Order "));

        // A line dropped on another type keeps the list around it, from either
        // end; one pulled off leaves text.
        let items = row(&app, order, "items").id;
        let ends = (PinRef::new(order, Some(items)), PinRef::new(status, None));
        send(&mut app, Page::Connect(ends.1.clone(), ends.0.clone()));
        assert!(has(&app, "pub items: Vec<Status>"));
        send(&mut app, Page::Disconnect(ends.0, ends.1));
        assert!(has(&app, "pub items: Vec<String>"));

        // A type cannot hold itself, but it can hold a list of itself.
        let parts = row(&app, item, "parts").id;
        let own = FieldType::from(item.type_id().unwrap());
        send(&mut app, Page::Edit(Edit::SetType(item, parts, own)));
        assert!(has(&app, "pub parts: Vec<Item>"));

        // What is in use stays.
        send(&mut app, Page::Delete(vec![order]));
        assert!(has(&app, "pub struct Order "));

        // State cannot take a name a widget already has.
        let filter = row(&app, view, "filter").id;
        send(&mut app, Page::Edit(Edit::RenameRow(view, filter, "checkbox_checked".to_string())));
        assert_eq!(row(&app, view, "filter").id, filter);
        send(&mut app, Page::Edit(Edit::RenameRow(view, filter, "shown".to_string())));
        assert!(app.generated_files["main.rs"].contains("pub shown: Status"));
        send(&mut app, Page::Edit(Edit::RemoveRow(view, filter)));
        assert!(!app.generated_files["main.rs"].contains("shown"));

        // Moving, adding and taking out.
        let paid = row(&app, status, "Paid").id;
        send(&mut app, Page::Edit(Edit::MoveRow(status, paid, false)));
        let rows = &app.schema_page.tables().iter().find(|t| t.id == status).unwrap().rows;
        assert_eq!(rows[0].name, "Paid");
        let RowId::Variant(variant) = paid else { unreachable!() };
        send(&mut app, Page::Edit(Edit::AddVariantField(status.type_id().unwrap().uuid(), variant)));
        assert_eq!(row(&app, status, "field").type_label, "Text");
        send(&mut app, Page::Edit(Edit::AddStruct));
        send(&mut app, Page::Edit(Edit::AddStruct));
        assert!(has(&app, "pub struct NewStruct2 "));
        let made = struct_id(&app, "NewStruct2");
        send(&mut app, Page::Delete(vec![made]));
        assert!(!has(&app, "NewStruct2"));

        // Delete means the table here, not the widget last looked at.
        let root = app.views[&app.selected_view_id].hierarchy.root().children[0].id;
        app.focused_row = Some(root);
        app.selected_view = navigation_bar::ViewSelection::Schema;
        let _ = app.update(Message::DeleteFocusedRow);
        assert_eq!(app.views[&app.selected_view_id].hierarchy.root().children[0].id, root);
    }

    #[test]
    fn a_table_that_was_moved_stays_there() {
        use views::schema_page::Message as Page;

        let mut app = orders_app();
        let id = schema::TableId::State(app.selected_view_id);
        let _ = app.update(Message::ViewMessages(ViewMessage::SchemaPage(Page::Moved(
            iced::Vector::new(-500.0, 40.0),
            vec![id],
        ))));
        let layout = app.schema_layout.clone();

        let json = serde_json::to_string(&layout).unwrap();
        assert_eq!(serde_json::from_str::<schema::Layout>(&json).unwrap(), layout);

        // A new table finds room, and moves nothing.
        let _ = app.type_system.add_struct("Another".to_string());
        app.regenerate_code();
        app.type_system.remove(enum_builder::TypeId::Struct(
            app.type_system.get_struct_by_name("Another").unwrap().id,
        ));
        app.regenerate_code();
        for table in [id] {
            assert_eq!(app.schema_layout.at(table), layout.at(table));
        }

        // A widget's state leads to the widget.
        let widget = app.views[&app.selected_view_id].hierarchy.root().children[0].children[1].id;
        app.selected_view = navigation_bar::ViewSelection::Schema;
        let _ = app.update(Message::ViewMessages(ViewMessage::SchemaPage(Page::OpenWidget(
            app.selected_view_id,
            widget,
        ))));
        assert_eq!(app.selected_view, navigation_bar::ViewSelection::Main);
        assert!(app.views[&app.selected_view_id].hierarchy.selected_ids().contains(&widget));
    }

    /// A project of three panes, the first with the style `Mine`.
    fn panes_app() -> (AdUiBuilder, WidgetId) {
        use theme_and_stylefn_builder::{Message as Style, ThemePaneEnum};

        let (mut app, _) = AdUiBuilder::new();
        for message in [
            Style::ChangeView(ThemePaneEnum::Panegrid),
            Style::UpdateStyleName("Mine".to_string()),
            Style::SaveStyle,
        ] {
            let _ = app.custom_styles.update(message);
        }
        let tree = &mut app.views.get_mut(&app.selected_view_id).unwrap().hierarchy;
        let root = tree.root().id;
        let grid = tree.add_child(root, WidgetType::PaneGrid).unwrap();
        for (kind, title) in [
            (WidgetType::Column, "Folders"),
            (WidgetType::Text, "Messages"),
            (WidgetType::Button, "Reply"),
        ] {
            let pane = tree.add_child(grid, kind).unwrap();
            let widget = tree.get_widget_by_id_mut(pane).unwrap();
            widget.properties.pane_title = title.to_string();
        }
        let widget = tree.get_widget_by_id_mut(grid).unwrap();
        widget.properties.custom_style_name = Some("Mine".to_string());
        widget.properties.pane_first_share = 0.3;
        tree.set_selected_ids([grid].into_iter().collect());
        app.regenerate_code();
        (app, grid)
    }

    /// A page with the widgets that go around others or show more than one look.
    fn mixed_app(picture: &std::path::Path) -> (AdUiBuilder, WidgetId) {
        let (mut app, _) = AdUiBuilder::new();
        let tree = &mut app.views.get_mut(&app.selected_view_id).unwrap().hierarchy;
        let mut add = |parent, kind, change: &dyn Fn(&mut data_structures::properties::properties::Properties)| {
            let id = tree.add_child(parent, kind).unwrap();
            change(&mut tree.get_widget_by_id_mut(id).unwrap().properties);
            id
        };
        let column = add(WidgetId(0), WidgetType::Column, &|props| {
            props.spacing = 16.0;
            props.width = iced::Length::Fill;
        });
        let text = add(column, WidgetType::RichText, &|_| {});
        for at in 0..5 {
            add(text, WidgetType::Text, &|props| {
                props.text_content = ["Read the ", "guide", " first, it is ", "short", "."][at].to_string();
                props.italic = at == 3;
                props.underline = at == 1;
                props.strikethrough = at == 2;
                if at == 1 {
                    props.link = "guide".to_string();
                    props.text_color = iced::Color::from_rgb(0.4, 0.6, 1.0);
                }
            });
        }
        let list = add(column, WidgetType::Scrollable, &|props| {
            props.width = iced::Length::Fill;
            props.height = iced::Length::Fixed(120.0);
        });
        let rows = add(list, WidgetType::Column, &|_| {});
        let head = add(rows, WidgetType::Sticky, &|_| {});
        add(head, WidgetType::Button, &|props| props.text_content = "Head of the list".to_string());
        for at in 1..12 {
            add(rows, WidgetType::Text, &|props| props.text_content = format!("Row {at}"));
        }
        let hover = add(column, WidgetType::Hover, &|_| {});
        add(hover, WidgetType::Text, &|props| props.text_content = "Hover me".to_string());
        add(hover, WidgetType::Button, &|props| props.text_content = "Hidden button".to_string());
        let stack = add(column, WidgetType::Stack, &|_| {});
        add(stack, WidgetType::Button, &|props| props.text_content = "Under the cover".to_string());
        let cover = add(stack, WidgetType::Opaque, &|_| {});
        add(cover, WidgetType::Text, &|props| props.text_content = "Cover text".to_string());
        add(column, WidgetType::ImageViewer, &|props| {
            props.image_path = picture.display().to_string();
        });
        tree.set_selected_ids([text].into_iter().collect());
        app.regenerate_code();
        (app, text)
    }

    /// A popover and a menu as they are added, the same with a button for a
    /// trigger and something in them, and a layer.
    fn overlays_app(open: bool) -> (AdUiBuilder, Vec<WidgetId>) {
        let (mut app, _) = AdUiBuilder::new();
        let tree = &mut app.views.get_mut(&app.selected_view_id).unwrap().hierarchy;
        let mut add = |parent, kind, label: &str| {
            let id = tree.add_child(parent, kind).unwrap();
            let props = &mut tree.get_widget_by_id_mut(id).unwrap().properties;
            match kind {
                WidgetType::Checkbox => props.checkbox_label = label.to_string(),
                _ if !label.is_empty() => props.text_content = label.to_string(),
                _ => {}
            }
            props.overlay_initially_open = open && kind != WidgetType::Menu;
            props.overlay_animate = false;
            id
        };
        let row = add(WidgetId(0), WidgetType::Row, "");
        let bare_popover = add(row, WidgetType::Popover, "");
        let popover = add(row, WidgetType::Popover, "");
        add(popover, WidgetType::Button, "Filters");
        add(popover, WidgetType::Text, "What to show");
        let bare_menu = add(row, WidgetType::Menu, "");
        let menu = add(row, WidgetType::Menu, "");
        add(menu, WidgetType::Button, "File");
        let entry = add(menu, WidgetType::Button, "Open a file");
        let check = add(menu, WidgetType::Checkbox, "Word wrap");
        let line = add(menu, WidgetType::Text, "");
        let more = add(menu, WidgetType::Text, "Just a text");
        let layer = add(row, WidgetType::Layer, "");
        tree.get_widget_by_id_mut(line).unwrap().properties.menu_item_kind =
            data_structures::types::type_implementations::MenuItemKind::Separator;
        tree.get_widget_by_id_mut(row).unwrap().properties.spacing = 90.0;
        app.regenerate_code();
        (app, vec![row, bare_popover, popover, bare_menu, menu, entry, check, more, layer])
    }

    #[test]
    fn rows_of_a_menu_do_something() {
        let (mut app, ids) = overlays_app(false);
        let page = app.selected_view_id;
        let [.., menu, entry, check, _, _] = ids[..] else { unreachable!() };
        let reported = |app: &AdUiBuilder, row: usize| -> Vec<(WidgetId, &'static str)> {
            use iced::keyboard::key::Named;

            let mut ui = iced_test::simulator(app.project_window(page));
            ui.click("File").unwrap();
            for _ in 0..row {
                let _ = ui.tap_key(Named::ArrowDown);
            }
            let _ = ui.tap_key(Named::Enter);
            ui.into_messages()
                .filter_map(|message| match message {
                    Message::ViewMessages(ViewMessage::Preview(preview::Message::Event(event))) => {
                        (event.name != "on_toggle" || event.widget != menu).then_some((event.widget, event.name))
                    }
                    _ => None,
                })
                .collect()
        };
        assert_eq!(reported(&app, 1), [(entry, "on_press")]);
        assert_eq!(reported(&app, 2), [(check, "on_toggle")]);
        assert_eq!(reported(&app, 3), []);

        let code = &app.generated_files["main.rs"];
        for part in [
            ".on_press(Message::ButtonPressed)",
            "iced::widget::text(\"Word wrap\")",
            "(!self.checkbox",
            ".plain_trigger()",
            "Message::Noop => {}",
        ] {
            assert!(code.contains(part), "no {part} in {code}");
        }

        // A row added to a menu that has none brings what opens it.
        use crate::data_structures::types::type_implementations::{MenuCheckSide, MenuRow};
        let bare = ids[3];
        let rows = |app: &AdUiBuilder, id| -> Vec<(WidgetType, String)> {
            let children = &app.views[&page].hierarchy.get_widget_by_id(id).unwrap().children;
            children.iter().map(|child| (child.widget_type, child.properties.text_content.clone())).collect()
        };
        let button = |label: &str| (WidgetType::Button, label.to_string());
        for kind in [MenuRow::Button, MenuRow::Submenu, MenuRow::Toggle, MenuRow::Separator, MenuRow::Radio] {
            let add = widget_tree::Message::AddRow(bare, kind);
            let _ = app.update(Message::ViewMessages(ViewMessage::WidgetTree(add)));
        }
        let added = rows(&app, bare);
        assert_eq!(added[..3], [button("Menu"), button("New row"), button("New submenu")]);
        assert_eq!((added[3].0, added[4].0), (WidgetType::Checkbox, WidgetType::Rule));

        // A radio is a row for each option. Choosing one unchecks the others.
        let code = &app.generated_files["main.rs"];
        for at in 0..3 {
            assert!(code.contains(&format!("self.radio_selected == {at},")), "{code}");
            assert!(code.contains(&format!("Message::RadioSelected({at})")), "{code}");
        }
        assert!(!code.contains("radio("), "{code}");

        // A submenu starts with a row, and takes another submenu.
        let id_of = |app: &AdUiBuilder, menu, at: usize| {
            app.views[&page].hierarchy.get_widget_by_id(menu).unwrap().children[at].id
        };
        let submenu = id_of(&app, bare, 2);
        let add = widget_tree::Message::AddRow(submenu, MenuRow::Submenu);
        let _ = app.update(Message::ViewMessages(ViewMessage::WidgetTree(add)));
        assert_eq!(rows(&app, submenu), [button("New row"), button("New submenu")]);
        let deepest = id_of(&app, id_of(&app, submenu, 1), 0);
        let role = controls::overlay_child_role(&app.views[&page].hierarchy, deepest);
        assert_eq!(role, Some(WidgetType::Menu));

        // A rule is the line between rows, not something on a row of its own.
        let code = &app.generated_files["main.rs"];
        let lines = |code: &str| code.matches("widgets::menu::separator()").count();
        assert_eq!(lines(code), 2, "{code}");
        assert!(!code.contains("rule::horizontal"), "{code}");
        assert!(!code.contains("iced::widget::space::horizontal(),"));

        // An icon on the right is part of what is on the row.
        for (id, change) in [
            (bare, PropertyChange::MenuIconSide(MenuCheckSide::Trailing)),
            (id_of(&app, bare, 1), PropertyChange::MenuItemIconEnabled(true)),
        ] {
            let change = widget_tree::Message::PropertyChanged(id, change);
            let _ = app.update(Message::ViewMessages(ViewMessage::WidgetTree(change)));
        }
        let code = &app.generated_files["main.rs"];
        assert!(code.contains("iced::widget::space::horizontal(),"), "{code}");
        assert!(!code.contains(".icon("), "{code}");
    }

    /// The overlays closed, and open.
    #[test]
    #[ignore = "draws pictures"]
    fn overlay_pictures() {
        let folder = code_gen_version_two::build_dir().join("pictures");
        for moon in [false, true] {
            for (name, press) in [("closed", ""), ("menu", "Menu"), ("file", "File")] {
                let (mut app, _) = overlays_app(!press.is_empty());
                if moon {
                    app.design.system = design_system::DesignSystem::Moonveil;
                    app.regenerate_code();
                }
                let name = format!("overlays_{name}{}", if moon { "_moon" } else { "" });
                let _ = std::fs::remove_file(folder.join(format!("{name}-wgpu.png")));
                let settings = iced::Settings {
                    fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
                    ..Default::default()
                };
                let window = app.project_window(app.selected_view_id);
                let mut ui = iced_test::Simulator::with_size(settings, [900.0, 330.0], window);
                if !press.is_empty() {
                    ui.click(press).unwrap();
                }
                let theme = app.project_theme();
                ui.snapshot(theme).unwrap();
                ui.snapshot(theme).unwrap().matches_image(folder.join(name)).unwrap();
            }
        }
    }

    #[test]
    fn what_goes_around_others_works() {
        use iced_test::simulator;

        let (app, text) = mixed_app(std::path::Path::new(""));
        let page = app.selected_view_id;
        let reported = |target: &str| -> Vec<(WidgetId, &'static str)> {
            let window = app.project_window(page);
            let mut ui = simulator(window);
            let _ = ui.click(target);
            ui.into_messages()
                .filter_map(|message| match message {
                    Message::ViewMessages(ViewMessage::Preview(preview::Message::Event(event))) => {
                        Some((event.widget, event.name))
                    }
                    _ => None,
                })
                .collect()
        };
        assert_eq!(reported("Cover text"), [], "a press went through the opaque widget");
        let hidden = reported("Hidden button");
        assert!(matches!(&hidden[..], [(_, "on_press")]), "{hidden:?}");

        let code = &app.views[&page].hierarchy.get_widget_by_id(text).unwrap().children;
        assert_eq!(code.len(), 5);
    }

    #[test]
    fn only_what_fits_is_offered() {
        let (app, text) = mixed_app(std::path::Path::new(""));
        let tree = &app.views[&app.selected_view_id].hierarchy;
        assert_eq!(add_widgets::get_available_types(tree, &text), [WidgetType::Text]);
        // The list of the picker has every kind there is.
        for (word, kind) in project_file::widgets::KINDS.iter() {
            assert!(add_widgets::KINDS.contains(kind), "{word} cannot be added");
        }
    }

    #[test]
    fn panes_can_be_moved_in_the_preview() {
        use iced::widget::pane_grid::{DragEvent, Edge, ResizeEvent, Target};

        let (mut app, grid) = panes_app();
        let page = app.selected_view_id;
        let regions = |app: &AdUiBuilder| {
            let widget = app.run.views[&page].hierarchy.get_widget_by_id(grid).unwrap();
            let state = &widget.properties.panes.as_ref().unwrap().state;
            let all = state.layout().pane_regions(0.0, 0.0, iced::Size::new(1000.0, 1000.0));
            let mut all: Vec<_> = state.iter().map(|(pane, at)| (*at, all[pane], *pane)).collect();
            all.sort_by_key(|(at, ..)| *at);
            all
        };
        let state = |app: &AdUiBuilder| {
            let widget = app.run.views[&page].hierarchy.get_widget_by_id(grid).unwrap();
            widget.properties.panes.as_ref().unwrap().state.clone()
        };
        let send = |app: &mut AdUiBuilder, message| {
            let _ = app.update(Message::ViewMessages(ViewMessage::Preview(message)));
        };
        assert_eq!(regions(&app)[0].1.width.round(), 300.0);

        let splits = state(&app).layout().split_regions(0.0, 0.0, iced::Size::new(1000.0, 1000.0));
        let (split, _) = splits
            .iter()
            .find(|(_, (axis, ..))| *axis == iced::widget::pane_grid::Axis::Vertical)
            .unwrap();
        let event = ResizeEvent { split: *split, ratio: 0.6 };
        send(&mut app, preview::Message::PanesResized(grid, event, Some(page)));
        assert_eq!(regions(&app)[0].1.width.round(), 600.0);

        let pane = regions(&app)[0].2;
        let event = DragEvent::Dropped { pane, target: Target::Edge(Edge::Right) };
        send(&mut app, preview::Message::PanesDragged(grid, event, Some(page)));
        assert!(regions(&app)[0].1.x > 0.0);
        assert_eq!(regions(&app)[1].1.x, 0.0);
    }

    /// Draws the editor and the preview to `pictures` in the build folder, to be looked at.
    /// `cargo test pictures -- --ignored`
    #[test]
    #[ignore = "draws pictures for a person to look at"]
    fn pictures() {
        let (mut app, _) = AdUiBuilder::new();
        let view = code_gen_version_two::roles_view(&app.design);
        app.selected_view_id = view.id;
        app.views = BTreeMap::from([(view.id, view)]);
        app.regenerate_code();

        let of_kind = |app: &AdUiBuilder, kind| {
            let mut found = Vec::new();
            let mut left = vec![app.views[&app.selected_view_id].hierarchy.root()];
            while let Some(widget) = left.pop() {
                if widget.widget_type == kind {
                    found.push(widget.id);
                }
                left.extend(widget.children.iter().rev());
            }
            found
        };
        let select = |app: &mut AdUiBuilder, ids: &[WidgetId]| {
            app.views
                .get_mut(&app.selected_view_id)
                .unwrap()
                .hierarchy
                .set_selected_ids(ids.iter().copied().collect());
        };

        let containers = of_kind(&app, WidgetType::Container);
        let buttons = of_kind(&app, WidgetType::Button);
        let texts = of_kind(&app, WidgetType::Text);

        for (name, ids) in [
            ("inspector_container", &containers[4..5]),
            ("inspector_button", &buttons[2..3]),
            ("inspector_text", &texts[0..1]),
            ("inspector_several", &buttons[..]),
        ] {
            select(&mut app, ids);
            shoot(name, [1400.0, 900.0], app.main_panes(), &app);
        }

        app.design.system = design_system::DesignSystem::Moonveil;
        app.regenerate_code();
        select(&mut app, &buttons[2..3]);
        shoot("inspector_moonveil", [1400.0, 900.0], app.main_panes(), &app);
        let page = design_page::view(&app.design_page, &app.design, &app.custom_styles)
            .map(|msg| Message::ViewMessages(ViewMessage::DesignPage(msg)))
            .boxed();
        shoot("design_page", [900.0, 2000.0], page, &app);
        app.design.system = design_system::DesignSystem::Iced;
        app.regenerate_code();

        app.template_state.saving = Some("Three buttons".to_string());
        shoot("template_save", [1400.0, 900.0], app.main_panes(), &app);
        app.save_template();
        app.template_state.toggle(true);
        shoot("template_picker", [1400.0, 900.0], app.main_panes(), &app);

        let (mut shell, _) = AdUiBuilder::new();
        add_template(&mut shell, "App shell");
        shoot("template_shell", [1400.0, 900.0], shell.main_panes(), &shell);

        // One of the pictures drawn above.
        let sample = code_gen_version_two::build_dir().join("pictures/template_shell-wgpu.png");
        let (mixed, _) = mixed_app(&sample);
        shoot("mixed_editor", [1400.0, 900.0], mixed.main_panes(), &mixed);
        shoot_project("mixed", [900.0, 700.0], mixed.project_window(mixed.selected_view_id), &mixed);

        let (panes, _) = panes_app();
        shoot("panes_editor", [1400.0, 900.0], panes.main_panes(), &panes);
        let page = panes.selected_view_id;
        shoot_project("panes", [900.0, 600.0], panes.project_window(page), &panes);

        let mut used = orders_app();
        let page = used.selected_view_id;
        let mut wrong = action_system::custom_state::CustomStateField::new("limit".to_string());
        wrong.field_type = enum_builder::FieldType::I32;
        wrong.default_expr = "\"ten\"".to_string();
        used.views.get_mut(&page).unwrap().custom_state.push(wrong);
        used.regenerate_code();
        let input = used.views[&page].hierarchy.root().children[0].children[0].id;
        let _ = used.update(Message::ViewMessages(ViewMessage::Preview(preview::Message::Event(
            preview::Event {
                view: page,
                widget: input,
                name: "on_input",
                args: vec![logic::run::Arg::Text("Ann".to_string())],
            },
        ))));
        assert_eq!(used.run.value(page, "text_input_value"), Some("Ann"));
        shoot_project("preview_state", [900.0, 700.0], used.project_window(page), &used);

        for shape in templates::from_struct::Shape::ALL {
            let mut orders = orders_app();
            let id = struct_id(&orders, "Order");
            orders.make_pages(id.type_id().unwrap().uuid(), &[shape]);
            let page = orders.selected_view_id;
            if shape == templates::from_struct::Shape::List {
                orders.template_state.toggle(true);
                shoot("page_from_struct", [1400.0, 900.0], orders.main_panes(), &orders);
            }
            let view = preview::view(
                &orders.views[&page].hierarchy,
                &orders.theme,
                &orders.custom_styles,
                false,
                &orders.views,
                Some(page),
                &orders.type_system,
            )
            .map(|msg| Message::ViewMessages(ViewMessage::Preview(msg)))
            .boxed();
            let name = format!("order_{}", shape.label().to_lowercase());
            shoot_project(&name, [900.0, 900.0], view, &orders);
        }

        let view = &app.views[&app.selected_view_id];
        shoot_project(
            "preview",
            [900.0, 900.0],
            preview::view(
                &view.hierarchy,
                &app.theme,
                &app.custom_styles,
                false,
                &app.views,
                Some(view.id),
                &app.type_system,
            )
            .map(|msg| Message::ViewMessages(ViewMessage::Preview(msg)))
            .boxed(),
            &app,
        );
    }

    /// Draws the builder's window with the pages that `PAGES` names, in the
    /// look that `LOOK` counts to (0 to 2). The node graph can only be drawn
    /// once in a process, so `schema` and `actions` don't go together. Run
    /// with `--ignored`.
    #[test]
    #[ignore = "makes pictures, checks nothing"]
    fn screens() {
        use navigation_bar::ViewSelection as Page;

        let pages = std::env::var("PAGES").unwrap_or("main,design,styles,settings,code".to_string());
        let look = std::env::var("LOOK").map_or(0, |look| look.parse().unwrap());
        let mut app = orders_app();
        let types = app.type_system.structs.keys().copied().collect::<Vec<_>>();
        app.make_pages(types[0], &templates::from_struct::Shape::ALL);
        app.settings.look = ui::Look::ALL[look];
        let editor = window::Id::unique();
        for (id, kind) in [(editor, WindowEnum::Editor), (window::Id::unique(), WindowEnum::Visualizer)] {
            app.windows.insert(id, Window::new(id, kind));
        }

        for (name, page) in [
            ("main", Page::Main),
            ("schema", Page::Schema),
            ("actions", Page::Actions),
            ("design", Page::Design),
            ("styles", Page::ThemeBuilder),
            ("settings", Page::Settings),
            ("code", Page::Code),
        ] {
            if !pages.split(',').any(|it| it == name) {
                continue;
            }
            app.selected_view = page;
            shoot(&format!("screen_{name}_{look}"), [1500.0, 950.0], app.view(editor), &app);
        }
        if !pages.contains("styles") {
            return;
        }
        let _ = app.custom_styles.update(theme_and_stylefn_builder::Message::ChangeView(
            theme_and_stylefn_builder::ThemePaneEnum::ExtendedPalette,
        ));
        app.selected_view = Page::ThemeBuilder;
        shoot(&format!("screen_palette_{look}"), [1500.0, 950.0], app.view(editor), &app);

        let news = [
            follow::News::Done("Exported to C:/projects/shop".to_string()),
            follow::News::Broken("line 12: a view needs a name".to_string()),
            follow::News::Both(follow::Files::default(), None),
        ];
        let bars = column(news.iter().map(|news| {
            follow::view(news, None).map(Message::File).boxed()
        }));
        shoot(&format!("news_{look}"), [1200.0, 180.0], bars.boxed(), &app);
        for (name, pane) in [
            ("button", theme_and_stylefn_builder::ThemePaneEnum::Button),
            ("rule", theme_and_stylefn_builder::ThemePaneEnum::Rule),
            ("input", theme_and_stylefn_builder::ThemePaneEnum::TextInput),
            ("combo", theme_and_stylefn_builder::ThemePaneEnum::Combobox),
            ("picklist", theme_and_stylefn_builder::ThemePaneEnum::Picklist),
            ("panes", theme_and_stylefn_builder::ThemePaneEnum::Panegrid),
            ("collapsible", theme_and_stylefn_builder::ThemePaneEnum::Collapsible),
            ("popover", theme_and_stylefn_builder::ThemePaneEnum::Popover),
            ("menu", theme_and_stylefn_builder::ThemePaneEnum::MenuWidget),
            ("layer", theme_and_stylefn_builder::ThemePaneEnum::Layer),
            ("toast", theme_and_stylefn_builder::ThemePaneEnum::Toast),
        ] {
            let _ = app
                .custom_styles
                .update(theme_and_stylefn_builder::Message::ChangeView(pane));
            let _ = app
                .custom_styles
                .update(theme_and_stylefn_builder::Message::PreviewOpened(true));
            shoot(&format!("style_{name}_{look}"), [1500.0, 950.0], app.view(editor), &app);
        }
    }

    /// Moonveil's animations run in the preview: a change is drawn over
    /// several frames, and is over after a while.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn moonveils_widgets_move() {
        let folder = code_gen_version_two::build_dir().join("pictures");
        // The same project before and after something changed in it.
        let app = |kind: WidgetType, changed: bool| {
            let (mut app, _) = AdUiBuilder::new();
            app.design.system = design_system::DesignSystem::Moonveil;
            app.regenerate_code();
            let tree = &mut app.views.get_mut(&app.selected_view_id).unwrap().hierarchy;
            let column = tree.add_child(WidgetId(0), WidgetType::Column).unwrap();
            let id = tree.add_child(column, kind).unwrap();
            let props = &mut tree.get_widget_by_id_mut(id).unwrap().properties;
            props.toggler_active = changed;
            props.overlay_initially_open = changed;
            if kind == WidgetType::Snackbar {
                props.snackbar_messages = if changed { vec!["Saved".to_string(), "Sent\nTo everyone".to_string()] } else { Vec::new() };
            }
            if kind == WidgetType::Collapsible {
                tree.add_child(id, WidgetType::Button).unwrap();
            }
            app.regenerate_code();
            app
        };
        let kinds = [
            WidgetType::Toggler,
            WidgetType::Collapsible,
            WidgetType::Dialog,
            WidgetType::Drawer,
            WidgetType::Snackbar,
        ];
        for kind in kinds {
            let (before, after) = (app(kind, false), app(kind, true));
            let settings = iced::Settings {
                fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),
                ..Default::default()
            };
            let page = |app: &AdUiBuilder| app.selected_view_id;
            let mut ui = iced_test::Simulator::with_size(settings, [420.0, 420.0], before.project_window(page(&before)));
            let theme = before.project_theme();
            let picture = |at: &str| {
                let file = folder.join(format!("moves_{kind:?}_{at}"));
                let _ = std::fs::remove_file(format!("{}-wgpu.png", file.display()));
                file
            };
            let [first, middle, last] = ["first", "middle", "last"].map(picture);
            ui.snapshot(theme).unwrap().matches_image(&first).unwrap();
            if kind == WidgetType::Collapsible {
                // Its title is not a widget to look for.
                ui.point_at([100.0, 20.0]);
                ui.simulate(iced_test::simulator::click());
            }
            let mut ui = ui.rebuild(after.project_window(page(&after)));
            let wait = |time| std::thread::sleep(std::time::Duration::from_millis(time));
            ui.snapshot(theme).unwrap();
            wait(50);
            ui.snapshot(theme).unwrap().matches_image(&middle).unwrap();
            wait(1000);
            ui.snapshot(theme).unwrap();
            let still = ui.snapshot(theme).unwrap();
            still.matches_image(&last).unwrap();
            assert!(!still.matches_image(&first).unwrap(), "{kind:?} did not change");
            assert!(!still.matches_image(&middle).unwrap(), "{kind:?} was there at once");
            wait(200);
            assert!(ui.snapshot(theme).unwrap().matches_image(&last).unwrap(), "{kind:?} goes on");
        }
    }

    #[test]
    fn an_alert_is_gone_once_dismissed() {
        for system in [design_system::DesignSystem::Moonveil, design_system::DesignSystem::Iced] {
            let (mut app, _) = AdUiBuilder::new();
            app.design.system = system;
            app.regenerate_code();
            let page = app.selected_view_id;
            let tree = &mut app.views.get_mut(&page).unwrap().hierarchy;
            let column = tree.add_child(WidgetId(0), WidgetType::Column).unwrap();
            assert_eq!(
                add_widgets::get_available_types(tree, &column).contains(&WidgetType::Alert),
                system == design_system::DesignSystem::Moonveil
            );
            let id = tree.add_child(column, WidgetType::Alert).unwrap();
            app.regenerate_code();

            let shown = |app: &AdUiBuilder| {
                let widget = app.run.views[&page].hierarchy.get_widget_by_id(id).unwrap();
                widget.properties.alert_shown
            };
            assert!(shown(&app));
            let messages: Vec<Message> = {
                let window = app.project_window(page);
                let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), [420.0, 420.0], window);
                match system {
                    // Its cross is a drawing, at the end of the first line.
                    design_system::DesignSystem::Moonveil => {
                        ui.point_at([398.0, 20.0]);
                        ui.simulate(iced_test::simulator::click());
                    }
                    design_system::DesignSystem::Iced => {
                        ui.click("Dismiss").unwrap();
                    }
                }
                ui.into_messages().collect()
            };
            for message in messages {
                let _ = app.update(message);
            }
            assert!(!shown(&app), "{system:?}");
        }
    }

    /// What closes each of them without a flow: its cross, or Escape.
    #[test]
    fn what_is_over_a_page_can_be_closed() {
        use design_system::DesignSystem::{Iced, Moonveil};

        for (system, kind) in [Moonveil, Iced]
            .into_iter()
            .flat_map(|system| [WidgetType::Dialog, WidgetType::Drawer, WidgetType::Snackbar].map(|kind| (system, kind)))
        {
            let (mut app, _) = AdUiBuilder::new();
            app.design.system = system;
            app.regenerate_code();
            let page = app.selected_view_id;
            let tree = &mut app.views.get_mut(&page).unwrap().hierarchy;
            assert_eq!(add_widgets::get_available_types(tree, &WidgetId(0)).contains(&kind), system == Moonveil);
            let id = tree.add_child(WidgetId(0), kind).unwrap();
            let props = &mut tree.get_widget_by_id_mut(id).unwrap().properties;
            props.overlay_initially_open = true;
            props.overlay_animate = false;
            if kind == WidgetType::Snackbar {
                assert!(props.snackbar_messages.is_empty(), "it has nothing to say yet");
                props.snackbar_messages = vec!["Something happened".to_string()];
            }
            app.regenerate_code();

            let is_there = |app: &AdUiBuilder| {
                let props = &app.run.views[&page].hierarchy.get_widget_by_id(id).unwrap().properties;
                match kind {
                    WidgetType::Snackbar => !props.snackbar_messages.is_empty(),
                    _ => props.overlay_initially_open,
                }
            };
            assert!(is_there(&app));
            let messages: Vec<Message> = {
                let window = app.project_window(page);
                let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), [500.0, 420.0], window);
                match (system, kind) {
                    (Iced, WidgetType::Snackbar) => _ = ui.click("Dismiss").unwrap(),
                    (Iced, _) => _ = ui.click("Close").unwrap(),
                    (Moonveil, WidgetType::Snackbar) => {
                        // Its cross is a drawing, at the end of the card.
                        let title = ui.find("Something happened").unwrap();
                        let at = iced_test::selector::Bounded::bounds(&title).center_y();
                        ui.point_at([500.0 - 20.0 - 14.0 - 13.0, at]);
                        ui.simulate(iced_test::simulator::click());
                    }
                    (Moonveil, _) => _ = ui.tap_key(iced::keyboard::key::Named::Escape),
                }
                ui.into_messages().collect()
            };
            for message in messages {
                let _ = app.update(message);
            }
            assert!(!is_there(&app), "{system:?} {kind:?}");
        }
    }

    /// Every shape of the progress spinner goes on by itself in the preview.
    #[test]
    #[ignore = "draws pictures"]
    fn spinners_turn() {
        use data_structures::types::type_implementations::{MoonSize, SpinnerShape};

        let folder = code_gen_version_two::build_dir().join("pictures");
        for shape in SpinnerShape::ALL {
            let (mut app, _) = AdUiBuilder::new();
            app.design.system = design_system::DesignSystem::Moonveil;
            app.regenerate_code();
            let tree = &mut app.views.get_mut(&app.selected_view_id).unwrap().hierarchy;
            let column = tree.add_child(WidgetId(0), WidgetType::Column).unwrap();
            let id = tree.add_child(column, WidgetType::Spinner).unwrap();
            let props = &mut tree.get_widget_by_id_mut(id).unwrap().properties;
            props.spinner_shape = *shape;
            props.spinner_size = MoonSize::Large;
            app.regenerate_code();

            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                [220.0, 260.0],
                app.project_window(app.selected_view_id),
            );
            let theme = app.project_theme();
            ui.snapshot(theme).unwrap();
            let mut files = Vec::new();
            for at in 0..3 {
                std::thread::sleep(std::time::Duration::from_millis(170));
                // What a picture draws, the one before it worked out.
                ui.snapshot(theme).unwrap();
                let picture = ui.snapshot(theme).unwrap();
                let file = folder.join(format!("spins_{shape}_{at}"));
                let _ = std::fs::remove_file(format!("{}-wgpu.png", file.display()));
                assert!(picture.matches_image(&file).unwrap());
                for before in &files {
                    assert!(!picture.matches_image(before).unwrap(), "{shape} stands still");
                }
                files.push(file);
            }
        }
    }

    /// The inspector of every kind of widget there is, side by side.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn every_inspector() {
        use WidgetType::*;

        let kinds = [
            Container, Scrollable, Row, Column, Button, Text, TextEditor, TextInput, Checkbox,
            Radio, Slider, VerticalSlider, ProgressBar, Toggler, PickList, Space, Rule, Image, Svg,
            Tooltip, ComboBox, Markdown, MouseArea, QRCode, Stack, Collapsible, CollapsibleGroup,
            Popover, Menu, Layer, Toast, DatePicker, Split, PaneGrid, Float, Responsive, Sensor, Themer,
            Grid, Pin, Table, DataTable, ViewReference, Icon, RichText, ImageViewer, Hover, Sticky,
            Opaque, Badge, Alert, Spinner, Dialog, Drawer, Snackbar, TabBar,
        ];
        let mut app = orders_app();
        let trees = kinds.map(data_structures::widget_hierarchy::WidgetHierarchy::new);
        let moon = design_system::Design {
            system: design_system::DesignSystem::Moonveil,
            ..Default::default()
        };
        // Those that are another widget on Moonveil.
        let others = [
            Toggler, Slider, VerticalSlider, Collapsible, CollapsibleGroup, Split, Popover, Badge, Alert,
            Spinner, Dialog, Drawer, Snackbar, TabBar,
        ]
        .map(|kind| {
            let mut tree = data_structures::widget_hierarchy::WidgetHierarchy::new(kind);
            tree.refresh_looks(&moon);
            tree
        });
        let sheets = trees.chunks(7).chain(others.chunks(7)).enumerate();
        for (at, some) in sheets {
            if at == trees.len().div_ceil(7) {
                app.design = moon.clone();
            }
            let sheet = row(some.iter().map(|tree| {
                let one = inspector::view(
                    tree,
                    &app.type_system,
                    app.settings.look.theme(),
                    &app.views,
                    &app.custom_styles,
                    &app.widget_preview_content,
                    app.selected_view_id,
                    inspector::Splits { body: 0.92 },
                    true,
                    &app.design,
                    &app.template_state,
                );
                container(one.map(|_| Message::PersistenceError(String::new()))).width(380).height(1300).boxed()
            }));
            shoot(&format!("inspectors_{at}"), [2660.0, 1300.0], sheet.boxed(), &app);
        }
    }
}
