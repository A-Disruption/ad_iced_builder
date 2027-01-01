use super::builder::{CodeBuilder, handle_whitespace, to_pascal_case, to_snake_case};
use crate::action_system::flow::AppFlow;
use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
use crate::enum_builder::TypeSystem;
use crate::logic::flows::{Logic, Method};
use crate::logic::parts::{self, WidgetEvent};
use crate::logic::project::{Kept, Project};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uuid::Uuid;

/// One view of the project, for whoever writes a part of its file.
pub struct ViewCode<'c> {
    pub project: &'c Project<'c>,
    pub logic: &'c Logic,
    pub flows: &'c [AppFlow],
    pub view: &'c AppView,
    pub uses_native_frame: bool,
}

impl<'c> ViewCode<'c> {
    pub fn root(&self) -> &'c Widget {
        self.view.hierarchy.root()
    }

    /// Rust for each value the view's texts have in them.
    pub fn shown(&self) -> HashMap<String, String> {
        let mut all = HashMap::new();
        crate::schema::each_widget(self.root(), &mut |widget| {
            for code in parts::values_in(widget) {
                let text = self.project.text_of(self.view.id, &code);
                all.insert(code, text);
            }
        });
        all
    }

    pub fn names(&self) -> &'c HashMap<WidgetId, String> {
        &self.project.names[&self.view.id]
    }

    pub fn types(&self) -> &'c TypeSystem {
        self.project.types
    }

    pub fn refs(&self) -> &'c [ViewRefInfo] {
        &self.project.refs[&self.view.id]
    }

    /// The views it holds without a page switcher.
    pub fn held(&self) -> impl Iterator<Item = &'c HeldView> {
        let project = self.project;
        let held = self.view.is_main.then(|| project.title_bar.iter().chain(&project.pages));
        held.into_iter().flatten()
    }

    /// Whether it is the application, and keeps lists in a database.
    pub fn has_database(&self) -> bool {
        self.view.is_main && self.project.has_database()
    }

    /// The snackbars of this view that are Moonveil's.
    pub fn snackbars(&self) -> Vec<&'c Widget> {
        let mut all = Vec::new();
        if self.view.hierarchy.looks().moon().is_some() {
            collect_snackbars(self.root(), &mut all);
        }
        all
    }

    /// The fields that hold a view with such a snackbar in it somewhere.
    pub fn with_snackbars(&self) -> Vec<String> {
        let held = self.refs().iter().flat_map(ViewRefInfo::held).map(|(_, held)| held);
        held.chain(self.held().cloned())
            .filter(|held| self.project.views.contains_key(&held.view_id))
            .filter(|held| ViewCode { view: &self.project.views[&held.view_id], ..*self }.has_snackbars())
            .map(|held| held.field_name)
            .collect()
    }

    pub fn has_snackbars(&self) -> bool {
        !self.snackbars().is_empty() || !self.with_snackbars().is_empty()
    }

    /// The lists in the database that the application shows somewhere.
    pub fn kept(&self) -> impl Iterator<Item = &'c Kept> {
        let project = self.project;
        project.kept.iter().filter(|kept| project.is_shown(kept.view))
    }

    /// The timers and shortcuts it listens to, with their messages.
    pub fn signals(&self) -> Vec<(&'c AppFlow, String)> {
        if !self.view.is_main {
            return Vec::new();
        }
        let mut taken: Vec<String> = 
            ["Frame", "ViewMessages", "Noop", "DatabaseLoaded", "DatabaseSaved"]
                .map(String::from)
                .to_vec();
        taken.extend(self.held().map(|held| held.variant.clone()));
        crate::schema::each_widget(self.root(), &mut |widget| {
            let events = parts::events(widget, self.names(), self.types());
            taken.extend(events.into_iter().map(|event| event.variant));
        });
        self.logic
            .messages(self.flows, &taken)
            .into_iter()
            .filter_map(|(id, name)| Some((self.flows.iter().find(|flow| flow.id == id)?, name)))
            .collect()
    }

    /// The flows that run when the application starts.
    pub fn starts(&self) -> Vec<&'c Method> {
        if !self.view.is_main {
            return Vec::new();
        }
        self.logic.starts(self.flows).collect()
    }
}

/// Metadata about a ViewReference widget resolved against the views map.
#[derive(Debug, Clone)]
pub struct ViewRefInfo {
    pub widget_id: WidgetId,
    /// The UUID of the primary referenced view.
    pub referenced_view_id: Uuid,
    /// snake_case field name used in the App struct (from widget_name or view name)
    pub field_name: String,
    /// The actual name of the primary view (used for Selection enum primary variant).
    pub primary_view_name: String,
    /// snake_case module name (same as generated file stem)
    pub module_name: String,
    /// PascalCase struct name
    pub struct_name: String,
    /// Additional views for multi-view selection: (field_name, module_name, struct_name).
    /// When non-empty, a `{PrimaryField}Selection` enum is generated and view() uses a match.
    pub extra_views: Vec<(String, String, String)>,
    /// UUIDs of extra referenced views, parallel to `extra_views`.
    pub extra_view_ids: Vec<Uuid>,
}

/// A view the main one holds without a page switcher: a page flows go to, or
/// the one drawn into the custom title bar's application-owned row.
///
/// The frame lays a title bar out as
/// `[icon][title][this row][caption controls]`, with this row taking all the
/// width between — so it is where a menu bar or a row of tool buttons goes.
/// It is an ordinary generated sub-view, held and routed like one a
/// `ViewReference` would embed.
#[derive(Debug, Clone)]
pub struct HeldView {
    pub view_id: Uuid,
    /// Field name in the main app struct.
    pub field_name: String,
    /// snake_case module name, matching the generated file stem.
    pub module_name: String,
    /// PascalCase struct name.
    pub struct_name: String,
    /// The `Message` variant its messages arrive in.
    pub variant: String,
}

impl HeldView {
    /// Derives the names for the view a project put in its title bar.
    pub fn for_view(view: &AppView) -> Self {
        Self {
            view_id: view.id,
            field_name: "title_bar".to_string(),
            module_name: to_snake_case(&view.name),
            struct_name: to_pascal_case(&handle_whitespace(&view.name)),
            variant: "TitleBar".to_string(),
        }
    }
}

impl ViewRefInfo {
    /// What a page switcher holds, if it holds anything.
    pub fn of(widget: &Widget, views: &BTreeMap<Uuid, AppView>) -> Option<Self> {
        let props = &widget.properties;
        let view_id =
            props.referenced_view_id.filter(|_| widget.widget_type == WidgetType::ViewReference)?;
        let view = views.get(&view_id)?;
        let field_name = match props.widget_name.trim() {
            "" => to_snake_case(&view.name),
            _ => to_snake_case(&props.widget_name),
        };
        let others = || props.extra_view_ids.iter().filter_map(|id| views.get(id));
        Some(Self {
            widget_id: widget.id,
            referenced_view_id: view_id,
            field_name,
            primary_view_name: view.name.clone(),
            module_name: to_snake_case(&view.name),
            struct_name: to_pascal_case(&handle_whitespace(&view.name)),
            extra_views: others()
                .map(|view| {
                    let module = to_snake_case(&view.name);
                    (module.clone(), module, to_pascal_case(&handle_whitespace(&view.name)))
                })
                .collect(),
            extra_view_ids: others().map(|view| view.id).collect(),
        })
    }

    /// The views it holds, each as a field, a struct and a module.
    pub fn views(&self) -> impl Iterator<Item = (String, String, String)> {
        let main = (self.field_name.clone(), self.struct_name.clone(), self.module_name.clone());
        let extra = self.extra_views.iter();
        std::iter::once(main).chain(
            extra.map(|(field, module, name)| (field.clone(), name.clone(), module.clone())),
        )
    }

    /// The same with their IDs and the `ViewMessages` variants they use.
    pub fn held(&self) -> impl Iterator<Item = (Uuid, HeldView)> {
        let ids = std::iter::once(self.referenced_view_id).chain(self.extra_view_ids.clone());
        let variants = std::iter::once(self.msg_variant())
            .chain(self.extra_views.iter().map(|(field, ..)| to_pascal_case(field)));
        ids.zip(self.views()).zip(variants).map(
            |((view_id, (field_name, struct_name, module_name)), variant)| {
                (view_id, HeldView { view_id, field_name, module_name, struct_name, variant })
            },
        )
    }

    /// The variant of the selection that shows a page.
    pub fn selection(&self, page: Uuid) -> Option<String> {
        if page == self.referenced_view_id {
            return Some(self.primary_variant());
        }
        let at = self.extra_view_ids.iter().position(|id| *id == page)?;
        self.extra_views.get(at).map(|(field, ..)| to_pascal_case(field))
    }

    pub fn is_multi(&self) -> bool {
        !self.extra_views.is_empty()
    }
    /// PascalCase name of the generated selection enum, e.g. `NavigationBarSelection`.
    pub fn selection_type(&self) -> String {
        format!("{}Selection", to_pascal_case(&self.field_name))
    }
    /// PascalCase name for the primary variant in the Selection enum (uses actual view name).
    pub fn primary_variant(&self) -> String {
        to_pascal_case(&handle_whitespace(&self.primary_view_name))
    }
    /// PascalCase name for use in ViewMessages enum variant (uses actual view name, not widget name).
    pub fn msg_variant(&self) -> String {
        to_pascal_case(&handle_whitespace(&self.primary_view_name))
    }
}

pub fn collect_view_refs(root: &Widget, views: &BTreeMap<Uuid, AppView>) -> Vec<ViewRefInfo> {
    let mut refs = Vec::new();
    crate::schema::each_widget(root, &mut |widget| refs.extend(ViewRefInfo::of(widget, views)));
    refs
}

pub struct ImportTracker {
    pub used_widgets: HashSet<&'static str>,

    pub uses_length: bool,
    /// Whether any length is a `Length::Fluid`, which names a `Constraint`.
    pub uses_length_constraint: bool,


    pub uses_mouse: bool,
    pub uses_mouse_interaction: bool,
    pub uses_mouse_scroll_delta: bool,

    pub uses_point: bool,
    pub uses_font: bool,
    pub uses_font_module: bool,
    pub uses_vector: bool,
    /// True if any icon widget, or text_input/combo_box with icon enabled, is present.
    pub uses_icon: bool,
    /// The buttons with a flow of their own, in a project on Moonveil.
    moon: Option<HashSet<WidgetId>>,
}

impl ImportTracker {
    pub fn new(moon: Option<HashSet<WidgetId>>) -> Self {
        Self {
            moon,
            used_widgets: HashSet::new(),
            uses_length: false,
            uses_length_constraint: false,
            uses_mouse: false,
            uses_mouse_interaction: false,
            uses_mouse_scroll_delta: false,
            uses_point: false,
            uses_font: false,
            uses_font_module: false,
            uses_vector: false,
            uses_icon: false,
        }
    }

    pub fn scan_widget(&mut self, widget: &Widget) {
        self.scan(widget, false);
    }

    fn scan(&mut self, widget: &Widget, in_menu: bool) {
        let props = &widget.properties;
        // Of a button that is a row, only the label is written.
        let is_row = in_menu && parts::is_menu_row(widget);
        let before = is_row.then(|| self.used_widgets.clone());

        match widget.widget_type {
            // Written with their whole paths.
            _ if self.moon.as_ref().is_some_and(|pressed| parts::is_moonveils(widget, pressed)) => {}
            WidgetType::Badge
            | WidgetType::Alert
            | WidgetType::Spinner
            | WidgetType::Dialog
            | WidgetType::Drawer
            | WidgetType::Snackbar
            | WidgetType::TabBar => {}
            WidgetType::Container => {
                self.used_widgets.insert("container");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Row => {
                self.used_widgets.insert("row");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Column => {
                self.used_widgets.insert("column");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Button => {
                self.used_widgets.insert("button");
                // button always generates text(...) for content, either as placeholder or through child scan
                self.used_widgets.insert("text");
            }
            WidgetType::Text => {
                self.used_widgets.insert("text");
            }
            WidgetType::TextEditor => {
                self.used_widgets.insert("container");
                self.used_widgets.insert("text_editor");
            }
            WidgetType::TextInput => {
                self.used_widgets.insert("text_input");
            }
            WidgetType::Checkbox => {
                self.used_widgets.insert("checkbox");
            }
            WidgetType::Collapsible => {
                if widget.children.is_empty() {
                    self.used_widgets.insert("space");
                }
            }
            WidgetType::CollapsibleGroup => {}
            WidgetType::Popover | WidgetType::Menu | WidgetType::Layer | WidgetType::Toast => {}
            WidgetType::DatePicker => {
                self.used_widgets.insert("button");
                self.used_widgets.insert("stack");
                self.used_widgets.insert("text");
            }
            WidgetType::Split => {
                self.used_widgets.insert("container");
                if widget.children.len() < 2 {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::PaneGrid => {
                self.used_widgets.extend(["container", "pane_grid"]);
                if widget.children.is_empty() || super::widgets::has_pane_titles(widget) {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Hover => {
                self.used_widgets.insert("hover");
                if widget.children.len() < 2 {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Sticky | WidgetType::Opaque => {
                let name = match widget.widget_type {
                    WidgetType::Sticky => "sticky",
                    _ => "opaque",
                };
                self.used_widgets.insert(name);
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::RichText => {
                self.used_widgets.extend(["rich_text", "span"]);
            }
            WidgetType::Float => {
                self.used_widgets.insert("container");
                self.used_widgets.insert("float");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Responsive => {
                self.used_widgets.insert("container");
                self.used_widgets.insert("responsive");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Sensor => {
                self.used_widgets.insert("container");
                self.used_widgets.insert("sensor");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Radio => {
                self.used_widgets.insert("radio");
            }
            WidgetType::Slider => {
                self.used_widgets.insert("slider");
            }
            WidgetType::VerticalSlider => {
                self.used_widgets.insert("vertical_slider");
            }
            WidgetType::ProgressBar => {
                self.used_widgets.insert("progress_bar");
            }
            WidgetType::Toggler => {
                self.used_widgets.insert("toggler");
            }
            WidgetType::PickList => {
                self.used_widgets.insert("pick_list");
            }
            WidgetType::Scrollable => {
                self.used_widgets.insert("scrollable");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Space => {
                self.used_widgets.insert("space");
            }
            WidgetType::Rule => {
                self.used_widgets.insert("rule");
            }
            WidgetType::Image | WidgetType::ImageViewer => {
                self.used_widgets.insert("image");
            }
            WidgetType::Svg => {
                self.used_widgets.insert("svg");
            }
            WidgetType::Tooltip => {
                self.used_widgets.insert("tooltip");
                // tooltip always generates text(...) fallbacks for host and/or content
                self.used_widgets.insert("text");
            }
            WidgetType::ComboBox => {
                self.used_widgets.insert("combo_box");
            }
            WidgetType::Markdown => {
                self.used_widgets.insert("markdown");
            }
            WidgetType::MouseArea => {
                self.used_widgets.insert("mouse_area");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
                self.uses_mouse = true;
            }
            WidgetType::QRCode => {
                self.used_widgets.insert("qr_code");
            }
            WidgetType::Stack => {
                self.used_widgets.insert("stack");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Themer => {
                self.used_widgets.insert("themer");
                if widget.children.is_empty() {
                    self.used_widgets.insert("container");
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Grid => {
                self.used_widgets.insert("grid");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Pin => {
                self.used_widgets.insert("pin");
                if widget.children.is_empty() {
                    self.used_widgets.insert("text");
                }
            }
            WidgetType::Table => {
                self.used_widgets.insert("table");
                self.used_widgets.insert("text"); // table columns always use text
                if widget.properties.table_bold_headers {
                    self.uses_font = true;
                    self.uses_font_module = true;
                }
            }
            // `advanced_table` is its own crate rather than an `iced::widget`,
            // so it is reached by path and needs no import — only the `text`
            // its cells and headers are built from.
            WidgetType::DataTable => {
                self.used_widgets.insert("text");
                if props.data_table_bold_headers {
                    self.uses_font = true;
                    self.uses_font_module = true;
                }
            }
            WidgetType::Icon => {
                // Icons use icon::name() - no text/Font imports needed at call site
                self.uses_icon = true;
            }
            WidgetType::ViewReference => {}
        }
        if let Some(before) = before {
            self.used_widgets = before;
        }

        self.uses_length = true;

        // `Constraint` has no short public path, so a fluid length needs its
        // own import line rather than riding along in the `iced::{..}` block.
        if matches!(props.width, iced::Length::Fluid(_))
            || matches!(props.height, iced::Length::Fluid(_))
        {
            self.uses_length_constraint = true;
        }

        // Alignment, padding, colors and fonts are spelled in full where they
        // are written. A role can bring any of them in, so nothing here could
        // tell from a widget's own properties whether a file needs the import.

        if widget.widget_type == WidgetType::TextInput {
            if props.text_input_icon_enabled {
                // The icon is composed into a `row` beside the field; iced
                // master has no `text_input::Icon` to put inside its border.
                self.uses_icon = true;
                self.used_widgets.insert("row");
            }
        }

        if widget.widget_type == WidgetType::ComboBox {
            if props.combobox_icon_enabled {
                self.uses_icon = true;
                self.used_widgets.insert("row");
            }
        }

        // A menu row's gutter icon belongs to the row, which is whatever the
        // user put in the menu — so there is no widget type to key it to.
        if props.menu_item_icon_enabled {
            self.uses_icon = true;
        }

        if widget.widget_type == WidgetType::Pin {
            if props.pin_point != iced::Point::ORIGIN {
                self.uses_point = true;
            }
        }

        if widget.widget_type == WidgetType::Float {
            if props.float_translate_x != 0.0 || props.float_translate_y != 0.0 {
                self.uses_vector = true;
            }
        }

        if widget.widget_type == WidgetType::MouseArea {
            if props.mousearea_on_scroll {
                self.uses_mouse_scroll_delta = true;
            }
            if props.mousearea_on_move {
                self.uses_point = true;
            }
            if props.mousearea_interaction.is_some() {
                self.uses_mouse_interaction = true;
            }
        }

        let is_submenu = is_row && props.menu_item_kind == crate::data_structures::types::type_implementations::MenuItemKind::Submenu;
        for (at, child) in widget.children.iter().enumerate() {
            self.scan(child, is_submenu || (widget.widget_type == WidgetType::Menu && at > 0));
        }
    }
}

pub fn generate_imports(
    b: &mut CodeBuilder,
    root: &Widget,
    is_main: bool,
    uses_native_frame: bool,
) -> ImportTracker {
    let mut tracker = ImportTracker::new(b.looks.moon().map(|_| b.pressed.clone()));
    tracker.scan_widget(root);
    crate::schema::each_widget(root, &mut |widget| {
        if widget.widget_type == WidgetType::Scrollable
            && super::widgets::scrollable_needs_container(&b.looks, widget)
        {
            tracker.used_widgets.insert("container");
        }
    });

    b.push("use iced::{");
    b.newline();
    b.increase_indent();

    let mut core_imports = Vec::new();
    if tracker.uses_length {
        core_imports.push("Length");
    }
    if tracker.uses_font {
        core_imports.push("Font");
    }
    if tracker.uses_font_module {
        core_imports.push("font");
    }
    if tracker.uses_vector {
        core_imports.push("Vector");
    }
    if tracker.uses_point {
        core_imports.push("Point");
    }
    core_imports.push("Element");
    core_imports.push("Theme");
    core_imports.push("Task");

    b.indent();
    b.push(&core_imports.join(", "));
    b.push(",");
    b.newline();

    if !tracker.used_widgets.is_empty() {
        b.indent();
        let mut widgets: Vec<_> = tracker.used_widgets.iter().copied().collect();
        widgets.sort();
        b.push(&format!("widget::{{{}}},", widgets.join(", ")));
        b.newline();
    }

    if tracker.uses_mouse {
        b.indent();
        let mut mouse_items = Vec::new();
        if tracker.uses_mouse_interaction {
            mouse_items.push("Interaction");
        }
        if tracker.uses_mouse_scroll_delta {
            mouse_items.push("ScrollDelta");
        }
        if !mouse_items.is_empty() {
            b.push(&format!("mouse::{{{}}},", mouse_items.join(", ")));
        } else {
            b.push("mouse,");
        }
        b.newline();
    }

    b.decrease_indent();
    b.line("};");

    // `boxed` and `map` are methods of this trait.
    b.line("use iced::Widget as _;");

    if tracker.uses_length_constraint {
        b.line("use iced::advanced::graphics::core::length::Constraint;");
    }

    if uses_native_frame {
        b.line(
            "use iced_native_frame::{DecorationMode, FrameAction, NativeFrame, NativeFrameConfig};",
        );
    }

    if tracker.uses_icon {
        if is_main {
            b.line("mod icon;");
        } else {
            b.line("use crate::icon;");
        }
    }

    tracker
}

/// Every icon this widget tree draws, as `(family, upstream name)`.
///
/// Covers icon widgets as well as the icons `text_input` and `combo_box` carry.
/// The family travels with the name because `iced_lucide` offers twenty-six of
/// them and the same name turns up in several — `github` is both a Font Awesome
/// brand and a Simple Icons one.
pub fn collect_all_icons(root: &Widget) -> BTreeSet<(String, String)> {
    let mut icons = BTreeSet::new();
    collect_icons_recursive(root, &mut icons);
    icons
}

fn collect_icons_recursive(widget: &Widget, icons: &mut BTreeSet<(String, String)>) {
    let props = &widget.properties;
    if widget.widget_type == WidgetType::Icon {
        icons.insert((props.icon_family.clone(), props.icon_name.clone()));
    }
    if widget.widget_type == WidgetType::TextInput && props.text_input_icon_enabled {
        icons.insert((
            props.text_input_icon_family.clone(),
            props.text_input_icon_name.clone(),
        ));
    }
    if widget.widget_type == WidgetType::ComboBox && props.combobox_icon_enabled {
        icons.insert((
            props.combobox_icon_family.clone(),
            props.combobox_icon_name.clone(),
        ));
    }
    // A menu row's gutter icon. It is not keyed to a widget type: the row is
    // whatever the user put in the menu.
    if props.menu_item_icon_enabled {
        icons.insert((
            props.menu_item_icon_family.clone(),
            props.menu_item_icon_name.clone(),
        ));
    }
    for child in &widget.children {
        collect_icons_recursive(child, icons);
    }
}

pub fn generate_message_enum(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    let mut variants = Vec::new();
    if code.uses_native_frame {
        variants.push("/// A drag, a caption button, or a focus change in the title bar.".to_string());
        variants.push("Frame(FrameAction),".to_string());
    }
    if code.has_database() {
        variants.push("/// The lists that are kept in the database.".to_string());
        variants.push("DatabaseLoaded(Result<database::Lists, String>),".to_string());
        variants.push("DatabaseSaved(Result<(), String>),".to_string());
    }
    for held in code.held() {
        variants.push(format!("{}({}::Message),", held.variant, held.module_name));
    }
    crate::schema::each_widget(code.root(), &mut |widget| {
        let events = parts::events(widget, code.names(), code.types());
        variants.extend(events.iter().map(WidgetEvent::declaration));
    });
    variants.extend(code.signals().into_iter().map(|(_, name)| format!("{name},")));
    if !code.refs().is_empty() {
        variants.push("ViewMessages(ViewMessages),".to_string());
    }
    if variants.is_empty() || parts::needs_noop(code.root()) {
        variants.push("Noop,".to_string());
    }

    b.newline();
    b.line("#[derive(Debug, Clone)]");
    b.line("pub enum Message {");
    b.increase_indent();
    for variant in variants {
        b.line(&variant);
    }
    b.decrease_indent();
    b.line("}");

    if !code.refs().is_empty() {
        b.newline();
        b.line("#[derive(Debug, Clone)]");
        b.line("pub enum ViewMessages {");
        b.increase_indent();
        for (_, held) in code.refs().iter().flat_map(ViewRefInfo::held) {
            b.line(&format!("{}({}::Message),", held.variant, held.module_name));
        }
        b.decrease_indent();
        b.line("}");
    }
}

/// Emit selection enum definitions for multi-view ViewReference widgets.
pub fn generate_view_selection_enums(b: &mut CodeBuilder, view_refs: &[ViewRefInfo]) {
    for vr in view_refs {
        if !vr.is_multi() {
            continue;
        }
        b.newline();
        b.line("#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        b.line(&format!("pub enum {} {{", vr.selection_type()));
        b.increase_indent();
        b.line(&format!("{},", vr.primary_variant()));
        for (ef, _, _) in &vr.extra_views {
            b.line(&format!("{},", to_pascal_case(ef)));
        }
        b.decrease_indent();
        b.line("}");
    }
}

fn collect_snackbars<'c>(widget: &'c Widget, all: &mut Vec<&'c Widget>) {
    if widget.widget_type == WidgetType::Snackbar {
        all.push(widget);
    }
    widget.children.iter().for_each(|child| collect_snackbars(child, all));
}

/// The method that has Moonveil's snackbars show the messages there are.
pub fn generate_snackbars(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    if !code.has_snackbars() {
        return;
    }
    b.newline();
    b.line("/// Has the snackbars show the messages there are now.");
    b.line("pub fn refresh_snackbars(&mut self) {");
    b.increase_indent();
    for widget in code.snackbars() {
        let style = b.looks.look(widget).style;
        b.line(&super::widgets::moon::refresh_snackbar(widget, &code.names()[&widget.id], style.as_deref()));
    }
    for field in code.with_snackbars() {
        b.line(&format!("self.{field}.refresh_snackbars();"));
    }
    b.decrease_indent();
    b.line("}");
}

pub fn generate_update(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    // The application has all snackbars follow, those of its other views too.
    let has_snackbars = code.view.is_main && code.has_snackbars();
    if code.has_database() || has_snackbars {
        b.line("pub fn update(&mut self, message: Message) -> Task<Message> {");
        b.increase_indent();
        b.line("let task = self.handle(message);");
        if has_snackbars {
            b.line("self.refresh_snackbars();");
        }
        if code.has_database() {
            b.line("// Whatever that changed is saved together, on a thread of its own.");
            b.line("Task::batch([task, database::save().map(Message::DatabaseSaved)])");
        } else {
            b.line("task");
        }
        b.decrease_indent();
        b.line("}");
        b.newline();
        b.line("fn handle(&mut self, message: Message) -> Task<Message> {");
    } else {
        b.line("pub fn update(&mut self, message: Message) -> Task<Message> {");
    }
    b.increase_indent();
    b.line("match message {");
    b.increase_indent();

    let mut any = code.uses_native_frame;
    if code.has_database() {
        any = true;
        generate_database_arms(b, code);
    }
    if code.uses_native_frame {
        b.line("Message::Frame(action) => {");
        b.increase_indent();
        b.line("return self.frame.update(action, Message::Frame);");
        b.decrease_indent();
        b.line("}");
    }
    for held in code.held() {
        any = true;
        let arrives = format!("Message::{}", held.variant);
        generate_held_arm(b, code, held, &arrives, &arrives);
    }

    crate::schema::each_widget(code.root(), &mut |widget| {
        for event in parts::events(widget, code.names(), code.types()) {
            any = true;
            let calls: Vec<_> = code
                .logic
                .on_event(code.view.id, widget.id, event.name)
                .filter(|method| method.owner == code.view.id)
                .map(Method::call)
                .collect();
            write_arm(b, &event, &calls.join("\n"));
        }
    });

    for (flow, name) in code.signals() {
        any = true;
        match code.logic.of_flow(flow.id).filter(|method| !method.is_empty()) {
            Some(method) => b.line(&format!("Message::{name} => self.{}", method.call().replace(';', ","))),
            None => b.line(&format!("Message::{name} => {{}}")),
        }
    }

    if !code.refs().is_empty() {
        any = true;
        b.line("Message::ViewMessages(message) => match message {");
        b.increase_indent();
        for (_, held) in code.refs().iter().flat_map(ViewRefInfo::held) {
            let sends = format!("|message| Message::ViewMessages(ViewMessages::{}(message))", held.variant);
            generate_held_arm(b, code, &held, &format!("ViewMessages::{}", held.variant), &sends);
        }
        b.decrease_indent();
        b.line("},");
    }
    if !any || parts::needs_noop(code.root()) {
        b.line("Message::Noop => {}");
    }

    b.decrease_indent();
    b.line("}");
    b.line("Task::none()");
    b.decrease_indent();
    b.line("}");
}

fn generate_database_arms(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    b.line("Message::DatabaseLoaded(Ok(lists)) => {");
    b.increase_indent();
    if !code.project.types.linked().is_empty() {
        b.line("database::know(lists.names);");
    }
    if code.kept().next().is_some() {
        b.line("// What was added in the meantime comes last.");
    }
    for kept in code.kept() {
        let place = format!("self{}.{}", code.project.places[&kept.view].path, kept.name);
        let list = database_list(code.project, kept);
        b.line(&format!("let added = std::mem::replace(&mut {place}, lists.{list});"));
        b.line(&format!("{place}.extend(added);"));
    }
    for method in code.starts() {
        b.line(&format!("self.{}", method.call()));
    }
    b.decrease_indent();
    b.line("}");
    b.line("Message::DatabaseLoaded(Err(problem)) => {");
    b.increase_indent();
    b.line("self.database_problem = Some(problem);");
    for method in code.starts() {
        b.line(&format!("self.{}", method.call()));
    }
    b.decrease_indent();
    b.line("}");
    b.line("Message::DatabaseSaved(saved) => {");
    b.increase_indent();
    b.line("self.database_problem = saved.err().map(|problem| format!(\"Not saved: {problem}\"));");
    b.decrease_indent();
    b.line("}");
}

/// What the lists that were loaded call one of them: the name of its table.
pub fn database_list(project: &Project<'_>, kept: &Kept) -> String {
    let schema = crate::database::Schema::of(project.types);
    schema.table(kept.of).map(|table| table.name.clone()).unwrap_or_default()
}

/// Hands a message to the view it is for, and then does what the flows here
/// have to say about it.
fn generate_held_arm(
    b: &mut CodeBuilder,
    code: &ViewCode<'_>,
    held: &HeldView,
    arrives: &str,
    sends: &str,
) {
    let arms = match code.view.is_main {
        true => reported_arms(code, &held.field_name),
        false => Vec::new(),
    };
    let update = format!("self.{}.update(message).map({sends})", held.field_name);

    b.line(&format!("{arrives}(message) => {{"));
    b.increase_indent();
    if arms.is_empty() {
        b.line(&format!("return {update};"));
    } else {
        b.line("let reported = message.clone();");
        b.line(&format!("let task = {update};"));
        b.line("match reported {");
        b.increase_indent();
        for line in arms.iter().flat_map(|arm| arm.lines()) {
            b.line(line);
        }
        // A view may report nothing else.
        b.line("#[allow(unreachable_patterns)]");
        b.line("_ => {}");
        b.decrease_indent();
        b.line("}");
        b.line("return task;");
    }
    b.decrease_indent();
    b.line("}");
}

/// What the application's own flows do about what is reported by the views in
/// one of its fields.
fn reported_arms(code: &ViewCode<'_>, field: &str) -> Vec<String> {
    let project = code.project;
    let mut arms = Vec::new();
    for view in project.views.values() {
        let inside = project.is_shown(view.id) && project.branch(view.id) == Some(field);
        if !inside {
            continue;
        }
        crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
            for event in parts::events(widget, &project.names[&view.id], project.types) {
                let calls: Vec<_> = code
                    .logic
                    .on_event(view.id, widget.id, event.name)
                    .filter(|method| method.owner == code.view.id)
                    .map(Method::call)
                    .collect();
                if calls.is_empty() {
                    continue;
                }
                let mut lines = Vec::new();
                let calls = calls.iter().map(|call| format!("self.{call}")).collect::<Vec<_>>();
                // What the flows ask about was found out by the view, for
                // itself.
                lines.extend(event.guard.iter().flat_map(|guard| {
                    let found = format!("let {guard} ");
                    event.store.iter().filter(move |line| line.starts_with(&found)).cloned()
                }));
                lines.extend(flow_lines(&event, &calls.join("\n"), &project.places[&view.id].path));
                let body = lines.join("\n    ");
                let pattern = project.reported(view.id, &event.pattern(&body));
                arms.push(format!("{pattern} => {{\n    {body}\n}}"));
            }
        });
    }
    arms
}

/// The calls to flows, once what they are given is at hand. `path` is where
/// the widget's view is.
fn flow_lines(event: &WidgetEvent, calls: &str, path: &str) -> Vec<String> {
    let taken = event
        .carries
        .iter()
        .filter(|carried| !carried.maybe && carried.from != carried.name)
        .filter(|carried| parts::mentions(calls, carried.name))
        .map(|carried| {
            let from = crate::logic::flows::in_view(&carried.from, path);
            format!("let {} = {from};", carried.name)
        });
    let calls = where_there_is_one(event, calls, path);
    let lines = taken.chain(calls.lines().map(str::to_string));
    match &event.guard {
        Some(guard) => std::iter::once(format!("if {guard} {{"))
            .chain(lines.map(|line| format!("    {line}")))
            .chain(std::iter::once("}".to_string()))
            .collect(),
        None => lines.collect(),
    }
}

/// What an event stores. What a flow uses afterwards cannot be moved into the
/// state.
pub fn stored(store: &[String], event: &WidgetEvent, calls: &str) -> Vec<String> {
    let kept = |statement: &String| {
        event
            .carries
            .iter()
            .filter(|carried| !["bool", "f32", "usize"].contains(&carried.ty.as_str()))
            .filter(|carried| parts::mentions(calls, carried.name))
            .fold(statement.clone(), |statement, carried| {
                let (name, end) = (carried.name, format!("= {};", carried.name));
                if carried.ty.contains("BTreeSet<") {
                    // The preview's sets cannot be cloned.
                    return statement.replace(&end, &format!("= {name}.iter().copied().collect();"));
                }
                let wrapped = format!("Some({name})");
                statement
                    .replace(&end, &format!("= {name}.clone();"))
                    .replace(&wrapped, &format!("Some({name}.clone())"))
            })
    };
    store.iter().map(kept).collect()
}

/// Has each call that uses something there may be none of wait for it. `path`
/// is where the widget's view is.
pub fn where_there_is_one(event: &WidgetEvent, calls: &str, path: &str) -> String {
    let wait = |call: &str| {
        event
            .carries
            .iter()
            .filter(|carried| carried.maybe && parts::mentions(call, carried.name))
            .fold(call.to_string(), |call, carried| {
                let from = match path.strip_prefix("run.") {
                    Some(_) => carried.from.replace("self.", &format!("{path}.")),
                    None => crate::logic::flows::in_view(&carried.from, path),
                };
                format!("if let Some({}) = {from} {{\n{call}\n}}", carried.name)
            })
    };
    calls.lines().map(wait).collect::<Vec<_>>().join("\n")
}

/// Writes the arm of one event: what it stores, then what the flows do.
fn write_arm(b: &mut CodeBuilder, event: &WidgetEvent, calls: &str) {
    let mut lines = stored(&event.store, event, &where_there_is_one(event, calls, ""));
    if calls.is_empty() {
        // Nothing asks whether the text changed.
        lines.retain(|line| {
            event.guard.as_ref().is_none_or(|guard| !line.starts_with(&format!("let {guard} ")))
        });
    } else {
        let calls: Vec<_> = calls.lines().map(|call| format!("self.{call}")).collect();
        lines.extend(flow_lines(event, &calls.join("\n"), ""));
    }

    let pattern = event.pattern(&lines.join("\n"));
    if lines.is_empty() {
        b.line(&format!("Message::{pattern} => {{}}"));
        return;
    }
    b.line(&format!("Message::{pattern} => {{"));
    b.increase_indent();
    for line in &lines {
        b.line(line);
    }
    b.decrease_indent();
    b.line("}");
}
