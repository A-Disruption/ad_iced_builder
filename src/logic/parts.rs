//! What each widget keeps in the application's state and what it reports, in
//! one place for the message enum, `update`, the preview and the action
//! editor.

use super::project::Project;
use crate::action_system::flow::{AppFlow, Trigger};
use crate::code_gen_version_two::app::{date_picker_selection_initializer, escape_rust_string_literal};
use crate::code_gen_version_two::builder::{CodeBuilder, to_pascal_case, to_snake_case};
use crate::code_gen_version_two::events::ViewRefInfo;
use crate::code_gen_version_two::types::enum_variant_constructor;
use crate::data_structures::properties::properties::Properties;
use crate::data_structures::types::type_implementations::{
    ContainerAlignX, MenuItemKind, OverlayPosition, SnackbarCorner,
};
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
use crate::enum_builder::{FieldType, TypeSystem};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// A field of a view's struct.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    /// Its Rust type.
    pub ty: String,
    /// Rust for what it starts as.
    pub initial: String,
    /// Whether another view's flows may reach it.
    pub public: bool,
}

impl Field {
    /// Whether it is plain data. What only the interface understands, such as
    /// a text editor's cursor, stays out of the preview's state.
    pub fn is_plain(&self) -> bool {
        let of_the_interface =
            ["text_editor::", "combo_box::", "markdown::", "qr_code::", "advanced_table::", "pane_grid::"];
        !of_the_interface.iter().any(|path| self.ty.contains(path))
    }

    /// How the exported project declares it.
    pub fn declaration(&self) -> String {
        let visible = if self.public { "pub " } else { "" };
        format!("{visible}{}: {},", self.name, self.ty)
    }

    pub fn initializer(&self) -> String {
        format!("{}: {},", self.name, self.initial)
    }
}

/// A value that comes with an event.
#[derive(Debug, Clone, PartialEq)]
pub struct Carried {
    pub name: &'static str,
    pub ty: String,
    /// Rust for it inside the message's arm.
    pub from: String,
    /// Whether that is an `Option`. A flow that uses it only runs if there is
    /// something in it.
    pub maybe: bool,
}

/// Something a widget shows that is worked out from the state.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// What the preview finds it by.
    pub key: String,
    /// What the user wrote or chose.
    pub code: String,
    /// Rust for it as text.
    pub text: String,
}

/// Between the cells of a row, and after each row.
pub const CELL_ENDS: char = '\u{1f}';
pub const ROW_ENDS: char = '\u{1e}';

/// What one widget shows of the state of its view.
pub fn shown(widget: &Widget, project: &Project<'_>, view: uuid::Uuid) -> Vec<Shown> {
    let props = &widget.properties;
    let types = project.types;
    let name = &project.names[&view].get(&widget.id).map_or(String::new(), |name| to_snake_case(name));
    let mut all: Vec<_> = values_in(widget)
        .into_iter()
        .map(|code| Shown {
            key: code.clone(),
            text: project.text_of(view, &code),
            code,
        })
        .collect();

    // An enum's text is not what it is written out as.
    let choice = match widget.widget_type {
        WidgetType::PickList | WidgetType::TabBar => format!("self.{name}_selected"),
        WidgetType::ComboBox => format!("self.{name}_value"),
        _ => String::new(),
    };
    if !choice.is_empty()
        && let Some(def) = options_enum(props.referenced_enum, types)
    {
        let ty = FieldType::CustomEnum(def.id);
        let text = match widget.widget_type {
            WidgetType::PickList => FieldType::Option(Box::new(ty)).text_expr(&choice, types),
            _ => ty.text_expr(&choice, types),
        };
        all.push(Shown { key: format!("choice {}", widget.id.0), code: choice, text });
    }

    if widget.widget_type == WidgetType::Snackbar {
        let code = format!("self.{name}_messages");
        all.push(Shown {
            key: format!("messages {}", widget.id.0),
            text: format!(
                "{code}.iter().map(|text| format!(\"{{}}{}\", text)).collect::<Vec<String>>().concat()",
                ROW_ENDS.escape_unicode()
            ),
            code,
        });
    }

    if let Some(def) = item(widget, types) {
        let columns: Vec<_> = match widget.widget_type {
            WidgetType::Table => def.fields.iter().map(Some).collect(),
            _ => props
                .data_table_columns
                .iter()
                .map(|column| def.fields.iter().find(|field| field.name == column.field))
                .collect(),
        };
        let cells: Vec<_> = columns
            .iter()
            .map(|field| match field {
                Some(field) => field.field_type.text_expr(&format!("row.{}", field.name), types),
                // The struct lost the field, and the cell is empty.
                None => "\"\"".to_string(),
            })
            .collect();
        if !cells.is_empty() {
            let rows = rows(widget, name);
            let places = vec!["{}"; cells.len()].join(&CELL_ENDS.escape_unicode().to_string());
            all.push(Shown {
                key: format!("rows {}", widget.id.0),
                text: format!(
                    "{rows}.iter().map(|row| format!(\"{places}{}\", {})).collect::<Vec<String>>().concat()",
                    ROW_ENDS.escape_unicode(),
                    cells.join(", ")
                ),
                code: rows,
            });
        }
    }
    all
}

/// The struct a table's rows are.
fn item<'t>(widget: &Widget, types: &'t TypeSystem) -> Option<&'t crate::enum_builder::StructDef> {
    let props = &widget.properties;
    let id = match widget.widget_type {
        WidgetType::Table => props.table_referenced_struct,
        WidgetType::DataTable => props.data_table_referenced_struct,
        _ => None,
    };
    types.get_struct(id?)
}

/// Rust for the list a table shows, given its name.
pub fn rows(widget: &Widget, name: &str) -> String {
    match widget.properties.rows_from.trim() {
        "" => format!("self.{name}_rows"),
        code => code.to_string(),
    }
}

/// Whether that Rust makes a list while drawing, rather than naming one that
/// is in the state. Nothing can borrow from such a list for long.
pub fn makes_rows(widget: &Widget) -> bool {
    let code = widget.properties.rows_from.trim();
    !code.chars().all(|c| c.is_alphanumeric() || "_.".contains(c))
}

/// A piece of a text that has values in it, as in `Total: {self.total}`.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    /// Rust for the value.
    Value(String),
}

/// Takes such a text apart. `{{` and `}}` stand for the braces themselves,
/// and so does one that is never closed.
pub fn pieces(content: &str) -> Vec<Piece> {
    use super::check::{Token, tokens};

    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut rest = content;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("}}") {
            text.push(c);
            rest = &rest[2..];
            continue;
        }
        let end = (c == '{').then(|| {
            let mut deep = 0;
            let mut at = 0;
            tokens(rest).find_map(|(token, piece)| {
                match (token, piece) {
                    (Token::Mark, "{") => deep += 1,
                    (Token::Mark, "}") => deep -= 1,
                    _ => {}
                }
                at += piece.len();
                (deep == 0).then_some(at)
            })
        });
        match end.flatten().map(|end| (end, rest[1..end - 1].trim())) {
            Some((end, code)) if !code.is_empty() => {
                if !text.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut text)));
                }
                pieces.push(Piece::Value(code.to_string()));
                rest = &rest[end..];
            }
            _ => {
                text.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    pieces
}

/// The same text with other values in it.
pub fn with_values(content: &str, change: impl Fn(&str) -> String) -> String {
    pieces(content)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => text.replace('{', "{{").replace('}', "}}"),
            Piece::Value(code) => format!("{{{}}}", change(&code)),
        })
        .collect()
}

/// Whether a widget draws its text content, rather than what is inside it.
pub fn shows_text(widget: &Widget) -> bool {
    match widget.widget_type {
        WidgetType::Text | WidgetType::Badge | WidgetType::Alert => true,
        // What is in a submenu's row is the menu it opens.
        WidgetType::Button if widget.properties.menu_item_kind == MenuItemKind::Submenu => true,
        WidgetType::Button | WidgetType::Popover | WidgetType::Menu | WidgetType::Layer => {
            widget.children.is_empty()
        }
        _ => false,
    }
}

/// Whether a widget in a menu becomes a row of it, rather than something
/// drawn on one: the menu shows its label and does its part when pressed.
pub fn is_menu_row(widget: &Widget) -> bool {
    matches!(
        widget.widget_type,
        WidgetType::Button | WidgetType::Checkbox | WidgetType::Toggler | WidgetType::Radio
    )
}

/// What kind of row a widget in a menu is. A rule is the line between rows
/// whatever else it was set to, and a radio is a row to check for each option.
pub fn row_kind(widget: &Widget) -> MenuItemKind {
    match widget.widget_type {
        WidgetType::Rule => MenuItemKind::Separator,
        WidgetType::Radio => MenuItemKind::Toggle,
        _ => widget.properties.menu_item_kind,
    }
}

/// Whether what opens a popover or a menu is a button, which draws all that a
/// button has by itself.
pub fn has_button_trigger(widget: &Widget) -> bool {
    widget.children.first().is_none_or(|first| first.widget_type == WidgetType::Button)
}

/// Whether a widget is Moonveil's own in a project on Moonveil, rather than
/// ours or iced's in its colors.
///
/// `pressed` are the buttons with a flow of their own. Moonveil's popover is
/// opened by the press itself, which would leave none for the flow, and it
/// cannot open on hover.
pub fn is_moonveils(widget: &Widget, pressed: &HashSet<WidgetId>) -> bool {
    match widget.widget_type {
        WidgetType::Toggler
        | WidgetType::Slider
        | WidgetType::VerticalSlider
        | WidgetType::Collapsible
        | WidgetType::CollapsibleGroup
        | WidgetType::Split => true,
        kind if only_moonveils(kind) => true,
        WidgetType::Popover => {
            !widget.properties.overlay_on_hover
                && widget.children.first().is_none_or(|first| {
                    first.widget_type == WidgetType::Button
                        && first.properties.button_on_press_enabled
                        && !pressed.contains(&first.id)
                })
        }
        _ => false,
    }
}

/// Whether only Moonveil has such a widget. A project on iced is not offered
/// one, and shows a plain stand-in for one it has from before.
pub fn only_moonveils(kind: WidgetType) -> bool {
    matches!(
        kind,
        WidgetType::Badge
            | WidgetType::Alert
            | WidgetType::Spinner
            | WidgetType::Dialog
            | WidgetType::Drawer
            | WidgetType::Snackbar
            | WidgetType::TabBar
    )
}

/// Whether a drawer goes along the top or the bottom, and has a height to set
/// rather than a width.
pub fn is_wide(widget: &Widget) -> bool {
    widget.widget_type == WidgetType::Drawer
        && matches!(widget.properties.drawer_side, OverlayPosition::Top | OverlayPosition::Bottom)
}

/// Whether a corner is at the top, and whether it is on the left.
pub fn corner(corner: SnackbarCorner) -> (bool, bool) {
    use SnackbarCorner::{BottomLeft, TopLeft, TopRight};
    (matches!(corner, TopLeft | TopRight), matches!(corner, TopLeft | BottomLeft))
}

/// Where Moonveil's popover opens.
pub fn moon_position(props: &Properties) -> moonveil::widget::popover::Position {
    use ContainerAlignX::{Center, Left, Right};
    use OverlayPosition as Side;
    use moonveil::widget::popover::Position;

    match (props.overlay_hover_position, props.overlay_hover_alignment) {
        (Side::Top, Left) => Position::TopStart,
        (Side::Top, Center) => Position::Top,
        (Side::Top, Right) => Position::TopEnd,
        (Side::Bottom, Left) => Position::BottomStart,
        (Side::Bottom, Center) => Position::Bottom,
        (Side::Bottom, Right) => Position::BottomEnd,
        (Side::Left, Left) => Position::LeftStart,
        (Side::Left, Center) => Position::Left,
        (Side::Left, Right) => Position::LeftEnd,
        (Side::Right, Left) => Position::RightStart,
        (Side::Right, Center) => Position::Right,
        (Side::Right, Right) => Position::RightEnd,
    }
}

/// The widgets of a view whose press sets off a flow.
pub fn pressed_in(view: Uuid, flows: &[AppFlow]) -> HashSet<WidgetId> {
    let rows = flows.iter().filter(|flow| flow.enabled).filter_map(|flow| match &flow.trigger {
        Trigger::Events(rows) => Some(rows),
        _ => None,
    });
    rows.flatten()
        .filter(|row| row.event == "on_press")
        .filter_map(|row| row.widget.filter(|(of, _)| *of == view))
        .map(|(_, widget)| widget)
        .collect()
}

/// Whether the exported code has something to report that means nothing: a
/// button that only opens something, or a dialog that is done moving.
pub fn needs_noop(root: &Widget) -> bool {
    let mut needs = false;
    crate::schema::each_widget(root, &mut |widget| {
        needs |= matches!(widget.widget_type, WidgetType::Popover | WidgetType::Menu)
            && widget.children.is_empty();
        needs |= matches!(widget.widget_type, WidgetType::Dialog | WidgetType::Drawer);
    });
    needs
}

/// Rust for the values in a widget's text.
pub fn values_in(widget: &Widget) -> Vec<String> {
    if !shows_text(widget) {
        return Vec::new();
    }
    let description = match widget.widget_type {
        WidgetType::Alert => widget.properties.alert_description.as_str(),
        _ => "",
    };
    [widget.properties.text_content.as_str(), description]
        .into_iter()
        .flat_map(pieces)
        .filter_map(|piece| match piece {
            Piece::Value(code) => Some(code),
            Piece::Text(_) => None,
        })
        .collect()
}

/// Something a widget reports.
#[derive(Debug, Clone, PartialEq)]
pub struct WidgetEvent {
    /// What flows know it by.
    pub name: &'static str,
    /// Its variant of `Message`.
    pub variant: String,
    /// What the variant holds, as names and types.
    pub params: Vec<(&'static str, String)>,
    /// What a flow gets to use.
    pub carries: Vec<Carried>,
    /// What always happens first, so that a flow sees the new state.
    pub store: Vec<String>,
    /// The same for the preview's state, which only has plain data.
    pub store_plain: Vec<String>,
    /// Flows only run while this holds.
    pub guard: Option<String>,
}

impl WidgetEvent {
    fn new(name: &'static str, variant: String) -> Self {
        Self {
            name,
            variant,
            params: Vec::new(),
            carries: Vec::new(),
            store: Vec::new(),
            store_plain: Vec::new(),
            guard: None,
        }
    }

    /// Reports a value that flows get as it is.
    fn with(mut self, name: &'static str, ty: impl Into<String>) -> Self {
        let ty = ty.into();
        self.params.push((name, ty.clone()));
        self.carries.push(Carried { name, ty, from: name.to_string(), maybe: false });
        self
    }

    /// Has a value that comes from what is reported, if there is one.
    fn with_maybe(mut self, name: &'static str, ty: &str, from: String) -> Self {
        self.carries.push(Carried { name, ty: ty.to_string(), from, maybe: true });
        self
    }

    /// Reports a value flows have no use for.
    fn with_hidden(mut self, name: &'static str, ty: &str) -> Self {
        self.params.push((name, ty.to_string()));
        self
    }

    fn stores(mut self, statement: String) -> Self {
        self.store.push(statement.clone());
        self.store_plain.push(statement);
        self
    }

    /// Stores something the preview's state does not have.
    fn stores_interface(mut self, statement: String) -> Self {
        self.store.push(statement);
        self
    }

    /// The variant as `enum Message` declares it.
    pub fn declaration(&self) -> String {
        let types: Vec<_> = self.params.iter().map(|(_, ty)| ty.as_str()).collect();
        match types.is_empty() {
            true => format!("{},", self.variant),
            false => format!("{}({}),", self.variant, types.join(", ")),
        }
    }

    /// The pattern that takes the variant apart, given the code that follows.
    pub fn pattern(&self, body: &str) -> String {
        let names: Vec<_> = self
            .params
            .iter()
            .map(|(name, _)| if mentions(body, name) { name } else { "_" })
            .collect();
        match names.is_empty() {
            true => self.variant.clone(),
            false => format!("{}({})", self.variant, names.join(", ")),
        }
    }
}

/// Whether code uses a name, rather than one that merely contains it.
pub fn mentions(code: &str, name: &str) -> bool {
    let part_of_name = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(name).any(|(at, _)| {
        !code[..at].ends_with(|c| part_of_name(c) || c == '.')
            && !code[at + name.len()..].starts_with(part_of_name)
    })
}

fn text(value: &str) -> String {
    match value {
        "" => "String::new()".to_string(),
        value => format!("String::from(\"{}\")", escape_rust_string_literal(value)),
    }
}

/// A float the way Rust writes it, which reads back as the same one.
fn float(value: f32) -> String {
    format!("{value:?}")
}

/// The enum a list of options comes from, by its name in Rust.
fn options_enum<'t>(
    id: Option<uuid::Uuid>,
    types: &'t TypeSystem,
) -> Option<&'t crate::enum_builder::EnumDef> {
    types.get_enum(id?)
}

/// The state one widget brings along.
pub fn fields(
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    types: &TypeSystem,
    refs: &[ViewRefInfo],
) -> Vec<Field> {
    let props = &widget.properties;
    let name = names.get(&widget.id).map_or("widget".to_string(), |name| to_snake_case(name));
    let mut fields = Vec::new();
    let mut add = |public: bool, suffix: &str, ty: &str, initial: String| {
        fields.push(Field {
            name: format!("{name}{suffix}"),
            ty: ty.to_string(),
            initial,
            public,
        });
    };

    match widget.widget_type {
        WidgetType::TextEditor => {
            let source = props.text_editor_content.text();
            let content = format!(
                "text_editor::Content::with_text(\"{}\")",
                escape_rust_string_literal(&source)
            );
            add(true, "_text", "String", text(&source));
            add(false, "_content", "text_editor::Content", content);
        }
        WidgetType::TextInput => add(true, "_value", "String", text(&props.text_input_value)),
        WidgetType::Checkbox => {
            add(true, "_checked", "bool", props.checkbox_checked.to_string());
        }
        WidgetType::Radio => {
            add(true, "_selected", "usize", props.radio_selected_index.to_string());
        }
        WidgetType::Slider | WidgetType::VerticalSlider => {
            add(true, "_value", "f32", float(props.slider_value));
        }
        WidgetType::Split => add(true, "_split_at", "f32", float(props.split_at)),
        WidgetType::PaneGrid => {
            let panes = props.pane_layout.arrange(widget.children.len(), props.pane_first_share);
            let state =
                format!("pane_grid::State::with_configuration({})", crate::panes::code(&panes));
            add(false, "_panes", "pane_grid::State<usize>", state);
        }
        WidgetType::Toggler => add(true, "_active", "bool", props.toggler_active.to_string()),
        WidgetType::Alert => add(true, "_shown", "bool", props.alert_shown.to_string()),
        WidgetType::Snackbar => {
            let messages: Vec<_> = props.snackbar_messages.iter().map(|message| text(message)).collect();
            add(true, "_messages", "Vec<String>", format!("vec![{}]", messages.join(", ")));
        }
        WidgetType::TabBar => match options_enum(props.referenced_enum, types) {
            Some(def) => {
                let chosen = def.variants.iter().find(|variant| Some(&variant.name) == props.picklist_selected.as_ref());
                let selected = match chosen {
                    Some(variant) => enum_variant_constructor(variant, &def.name, types),
                    None => FieldType::CustomEnum(def.id).default_value(types),
                };
                add(true, "_selected", &def.name, selected);
            }
            None => {
                let selected = props.picklist_selected.as_ref().or(props.picklist_options.first());
                add(true, "_selected", "String", text(selected.map_or("", String::as_str)));
            }
        },
        WidgetType::Popover
        | WidgetType::Menu
        | WidgetType::Layer
        | WidgetType::Dialog
        | WidgetType::Drawer => {
            add(true, "_open", "bool", props.overlay_initially_open.to_string());
        }
        WidgetType::DatePicker => {
            add(true, "_open", "bool", props.date_picker_initially_open.to_string());
            add(
                true,
                "_selection",
                "widgets::date_picker::DateSelection",
                date_picker_selection_initializer(
                    props.date_picker_mode,
                    &props.date_picker_initial_single_date,
                    &props.date_picker_initial_range_start,
                    &props.date_picker_initial_range_end,
                ),
            );
            add(
                true,
                "_time",
                "widgets::date_picker::TimeSelection",
                format!(
                    "widgets::date_picker::TimeSelection::new({}, {})",
                    props.date_picker_initial_hour.min(23),
                    props.date_picker_initial_minute.min(59)
                ),
            );
        }
        WidgetType::PickList if options_enum(props.referenced_enum, types).is_some() => {
            let def = options_enum(props.referenced_enum, types).expect("it was just there");
            let chosen = def
                .variants
                .iter()
                .find(|variant| Some(&variant.name) == props.picklist_selected.as_ref());
            let selected = match chosen {
                Some(variant) => {
                    format!("Some({})", enum_variant_constructor(variant, &def.name, types))
                }
                None => "None".to_string(),
            };
            add(true, "_selected", &format!("Option<{}>", def.name), selected);
        }
        WidgetType::PickList => {
            let selected = match &props.picklist_selected {
                Some(selected) => format!("Some({})", text(selected)),
                None => "None".to_string(),
            };
            add(true, "_selected", "Option<String>", selected);
        }
        WidgetType::ComboBox => match options_enum(props.referenced_enum, types) {
            Some(def) => {
                let first = FieldType::CustomEnum(def.id).default_value(types);
                add(true, "_value", &def.name, first);
                add(
                    false,
                    "_state",
                    &format!("combo_box::State<{}>", def.name),
                    format!("combo_box::State::new({}::all())", def.name),
                );
            }
            None => {
                let options: Vec<_> = props
                    .combobox_options
                    .iter()
                    .map(|option| {
                        format!("\"{}\".to_string()", escape_rust_string_literal(option))
                    })
                    .collect();
                add(
                    true,
                    "_value",
                    "String",
                    text(props.combobox_selected.as_deref().unwrap_or_default()),
                );
                add(
                    false,
                    "_state",
                    "combo_box::State<String>",
                    format!("combo_box::State::new(vec![{}])", options.join(", ")),
                );
            }
        },
        WidgetType::Markdown => {
            let source = escape_rust_string_literal(&props.markdown_source.text());
            add(
                false,
                "_items",
                "Vec<markdown::Item>",
                format!("markdown::parse(\"{source}\").collect()"),
            );
        }
        WidgetType::QRCode => fields.push(Field {
            name: "qr_data".to_string(),
            ty: "qr_code::Data".to_string(),
            initial: format!(
                "qr_code::Data::new(\"{}\").unwrap()",
                escape_rust_string_literal(&props.qrcode_link)
            ),
            public: false,
        }),
        WidgetType::Table => {
            if let Some(def) = item(widget, types).filter(|_| props.rows_from.is_empty()) {
                add(true, "_rows", &format!("Vec<{}>", def.name), "vec![]".to_string());
            }
        }
        // The data grid keeps none of its own state: it renders the selection
        // and sort it is handed and reports what each should become. So each
        // of those it is asked to report gets a field to hold.
        WidgetType::DataTable => {
            let set = "std::collections::BTreeSet";
            if let Some(def) = item(widget, types).filter(|_| props.rows_from.is_empty()) {
                add(true, "_rows", &format!("Vec<{}>", def.name), "vec![]".to_string());
            }
            if props.data_table_row_selection.is_on() {
                add(true, "_selected_rows", &format!("{set}<usize>"), format!("{set}::new()"));
            }
            if props.data_table_column_selection.is_on() {
                add(true, "_selected_columns", &format!("{set}<usize>"), format!("{set}::new()"));
            }
            if props.data_table_cell_selection.is_on() {
                let ty = format!("{set}<advanced_table::CellPosition>");
                add(false, "_selected_cells", &ty, format!("{set}::new()"));
            }
            if props.data_table_sorting {
                add(false, "_sort", "Option<advanced_table::Sort>", "None".to_string());
            }
            // The live column order, as a permutation of the indices the
            // columns were authored at. The header and the cell lookup both
            // read it, which is why a reorderable table's header cannot be a
            // literal.
            let columns = props.data_table_columns.len();
            if props.data_table_reorderable && columns > 0 {
                add(false, "_column_order", "Vec<usize>", format!("(0..{columns}).collect()"));
            }
        }
        WidgetType::ViewReference => {
            if let Some(vr) = refs.iter().find(|vr| vr.widget_id == widget.id) {
                fields.extend(vr.views().map(|(field, name, _)| Field {
                    initial: format!("{name}::new().0"),
                    name: field,
                    ty: name,
                    public: true,
                }));
                if vr.is_multi() {
                    fields.push(Field {
                        name: format!("{}_selection", vr.field_name),
                        ty: vr.selection_type(),
                        initial: format!("{}::{}", vr.selection_type(), vr.primary_variant()),
                        public: true,
                    });
                }
            }
        }
        _ => {}
    }
    fields
}

/// What one widget reports, given how it is set up.
pub fn events(
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    types: &TypeSystem,
) -> Vec<WidgetEvent> {
    let props = &widget.properties;
    let name = names.get(&widget.id).map_or("widget".to_string(), |name| to_snake_case(name));
    let named = !props.widget_name.trim().is_empty();

    // A widget with a name of its own leaves out the suffix of its main event.
    let main = |suffix: &str| CodeBuilder::msg_variant(&name, suffix, named);
    let other = |suffix: &str| format!("{}{suffix}", to_pascal_case(&name));
    let event = WidgetEvent::new;
    let set = |suffix: &str, value: &str| format!("self.{name}{suffix} = {value};");

    match widget.widget_type {
        WidgetType::Button => {
            let on = props.button_on_press_enabled
                || props.button_on_press_maybe_enabled
                || props.button_on_press_with_enabled;
            on.then(|| event("on_press", main("Pressed"))).into_iter().collect()
        }
        WidgetType::TextEditor => vec![WidgetEvent {
            params: vec![("action", "text_editor::Action".to_string())],
            carries: vec![Carried {
                name: "text",
                ty: "String".to_string(),
                from: format!("self.{name}_text.clone()"),
                maybe: false,
            }],
            store: vec![
                "let edited = action.is_edit();".to_string(),
                format!("self.{name}_content.perform(action);"),
                format!("self.{name}_text = self.{name}_content.text();"),
            ],
            store_plain: vec![set("_text", "text")],
            guard: Some("edited".to_string()),
            ..event("on_edit", main("Edited"))
        }],
        WidgetType::TextInput => {
            let mut events = vec![
                event("on_input", main("OnInput"))
                    .with("text", "String")
                    .stores(set("_value", "text")),
            ];
            if props.text_input_on_submit {
                events.push(event("on_submit", other("Submitted")));
            }
            // What the field holds afterwards arrives as `on_input`.
            if props.text_input_on_paste {
                events.push(event("on_paste", other("Pasted")).with("text", "String"));
            }
            events
        }
        WidgetType::Checkbox => vec![
            event("on_toggle", main("Toggled"))
                .with("checked", "bool")
                .stores(set("_checked", "checked")),
        ],
        WidgetType::Toggler => vec![
            event("on_toggle", main("Toggled"))
                .with("checked", "bool")
                .stores(set("_active", "checked")),
        ],
        WidgetType::Alert if props.alert_dismissible => {
            vec![event("on_dismiss", main("Dismissed")).stores(set("_shown", "false"))]
        }
        WidgetType::Radio => vec![
            event("on_select", main("Selected"))
                .with("selected", "usize")
                .stores(set("_selected", "selected")),
        ],
        WidgetType::Slider | WidgetType::VerticalSlider => vec![
            event("on_change", main("Changed")).with("value", "f32").stores(set("_value", "value")),
        ],
        WidgetType::Split => vec![
            event("on_change", main("Changed"))
                .with("value", "f32")
                .stores(set("_split_at", "value")),
        ],
        WidgetType::PaneGrid => {
            let resized = event("on_resize", other("Resized"))
                .with_hidden("event", "pane_grid::ResizeEvent")
                .stores_interface(format!("self.{name}_panes.resize(event.split, event.ratio);"));
            let dragged = event("on_drop", other("Dragged"))
                .with_hidden("event", "pane_grid::DragEvent")
                .stores_interface(
                    "let dropped = matches!(event, pane_grid::DragEvent::Dropped { .. });".to_string(),
                )
                .stores_interface(format!(
                    "if let pane_grid::DragEvent::Dropped {{ pane, target }} = event {{ self.{name}_panes.drop(pane, target); }}"
                ));
            let dragged = WidgetEvent { guard: Some("dropped".to_string()), ..dragged };
            [(props.pane_resizable, resized), (props.pane_draggable, dragged)]
                .into_iter()
                .filter_map(|(on, event)| on.then_some(event))
                .collect()
        }
        // Toast is not here: a toast stack has no `open()` and no
        // `on_toggle()` — it shows whatever toasts are in it. The builder's
        // canvas gives it a toggle of its own to stay selectable, and that
        // handle is not part of the generated code.
        WidgetType::Snackbar => {
            let gone = format!(
                "if index < self.{name}_messages.len() {{ self.{name}_messages.remove(index); }}"
            );
            let about_one =
                |event: WidgetEvent| event.with("index", "usize").with("text", "String").stores(gone.clone());
            let mut events = vec![about_one(event("on_dismiss", main("Dismissed")))];
            if !props.snackbar_action.is_empty() {
                events.push(about_one(event("on_action", other("ActionPressed"))));
            }
            events
        }
        WidgetType::TabBar => {
            let tab = options_enum(props.referenced_enum, types)
                .map_or("String".to_string(), |def| def.name.clone());
            vec![
                event("on_select", main("Selected"))
                    .with("selected", tab)
                    .stores(set("_selected", "selected")),
            ]
        }
        WidgetType::Popover
        | WidgetType::Menu
        | WidgetType::Layer
        | WidgetType::Dialog
        | WidgetType::Drawer => vec![
            event("on_toggle", main("Toggled")).with("open", "bool").stores(set("_open", "open")),
        ],
        WidgetType::DatePicker => {
            let selection = "widgets::date_picker::DateSelection";
            let changed = match props.date_picker_show_time {
                true => event("on_change", other("ChangedWithTime"))
                    .with("selection", selection)
                    .with("time", "widgets::date_picker::TimeSelection")
                    .stores(set("_selection", "selection"))
                    .stores(set("_time", "time")),
                false => event("on_change", other("Changed"))
                    .with("selection", selection)
                    .stores(set("_selection", "selection")),
            };
            vec![
                event("on_open", other("OpenRequested")).stores(set("_open", "true")),
                changed,
                event("on_close", other("Closed")).stores(set("_open", "false")),
            ]
        }
        WidgetType::PickList => {
            let option = options_enum(props.referenced_enum, types)
                .map_or("String".to_string(), |def| def.name.clone());
            vec![
                event("on_select", main("Selected"))
                    .with("selected", option)
                    .stores(set("_selected", "Some(selected)")),
            ]
        }
        WidgetType::ComboBox => {
            let option = options_enum(props.referenced_enum, types)
                .map_or("String".to_string(), |def| def.name.clone());
            let mut events = vec![
                event("on_select", main("Selected"))
                    .with("selected", option.clone())
                    .stores(set("_value", "selected")),
            ];
            if props.combobox_use_on_input {
                events.push(event("on_input", other("OnInput")).with("text", "String"));
            }
            if props.combobox_use_on_option_hovered {
                events.push(
                    event("on_option_hovered", other("OnOptionHovered")).with("selected", option),
                );
            }
            if props.combobox_use_on_open {
                events.push(event("on_open", other("OnOpen")));
            }
            if props.combobox_use_on_close {
                events.push(event("on_close", other("OnClose")));
            }
            events
        }
        WidgetType::RichText if widget.children.iter().any(|piece| !piece.properties.link.is_empty()) => {
            vec![event("on_link", other("LinkClicked")).with("link", "String")]
        }
        WidgetType::Markdown => {
            vec![event("on_link", other("LinkClicked")).with("url", "markdown::Uri")]
        }
        WidgetType::Sensor => [
            (props.sensor_on_show, "on_show", "Shown", true),
            (props.sensor_on_resize, "on_resize", "Resized", true),
            (props.sensor_on_hide, "on_hide", "Hidden", false),
        ]
        .into_iter()
        .filter(|(on, ..)| *on)
        .map(|(_, name, suffix, sized)| match sized {
            true => event(name, other(suffix)).with("width", "f32").with("height", "f32"),
            false => event(name, other(suffix)),
        })
        .collect(),
        WidgetType::MouseArea => {
            let mut events: Vec<_> = [
                (props.mousearea_on_press, "on_press", "Pressed"),
                (props.mousearea_on_release, "on_release", "Released"),
                (props.mousearea_on_double_click, "on_double_click", "DoubleClicked"),
                (props.mousearea_on_right_press, "on_right_press", "RightPressed"),
                (props.mousearea_on_right_release, "on_right_release", "RightReleased"),
                (props.mousearea_on_middle_press, "on_middle_press", "MiddlePressed"),
                (props.mousearea_on_middle_release, "on_middle_release", "MiddleReleased"),
                (props.mousearea_on_enter, "on_enter", "Entered"),
                (props.mousearea_on_exit, "on_exit", "Exited"),
            ]
            .into_iter()
            .filter(|(on, ..)| *on)
            .map(|(_, name, suffix)| event(name, other(suffix)))
            .collect();
            if props.mousearea_on_scroll {
                let scrolled = event("on_scroll", other("Scrolled"));
                events.push(scrolled.with_hidden("delta", "ScrollDelta"));
            }
            if props.mousearea_on_move {
                let carried = |name, from: &str| Carried {
                    name,
                    ty: "f32".to_string(),
                    from: from.to_string(),
                    maybe: false,
                };
                events.push(WidgetEvent {
                    params: vec![("point", "Point".to_string())],
                    carries: vec![carried("x", "point.x"), carried("y", "point.y")],
                    ..event("on_move", other("Moved"))
                });
            }
            events
        }
        // Storing what the table reported is the whole of these: the widget
        // renders the state and says what it should become, so the app holds
        // it and hands it back on the next `view`. They all keep their
        // suffix, since a table emits several and a named widget's variant
        // would otherwise collapse them into one another.
        WidgetType::DataTable => {
            let set_of = "std::collections::BTreeSet";
            let mut events = Vec::new();
            if props.data_table_row_selection.is_on() {
                let mut chosen = event("on_rows_selected", other("RowsSelected"))
                    .with("rows", format!("{set_of}<usize>"))
                    .stores(set("_selected_rows", "rows"));
                // By now it is stored.
                let first = format!("self.{name}_selected_rows.iter().next()");
                if let Some(def) = item(widget, types) {
                    let list = rows(widget, &name);
                    let from = format!("{first}.and_then(|at| {list}.get(*at).cloned())");
                    chosen = chosen.with_maybe("row", &def.name, from);
                }
                let from = format!("{first}.copied()");
                events.push(chosen.with_maybe("index", "usize", from));
            }
            if props.data_table_column_selection.is_on() {
                events.push(
                    event("on_columns_selected", other("ColumnsSelected"))
                        .with("columns", format!("{set_of}<usize>"))
                        .stores(set("_selected_columns", "columns")),
                );
            }
            if props.data_table_cell_selection.is_on() {
                events.push(
                    event("on_cells_selected", other("CellsSelected"))
                        .with_hidden("cells", &format!("{set_of}<advanced_table::CellPosition>"))
                        .stores_interface(set("_selected_cells", "cells")),
                );
            }
            if props.data_table_sorting {
                // The table draws the control and reports the click; it does
                // not touch the rows, which only the app ever sees.
                events.push(
                    event("on_sort", other("Sorted"))
                        .with_hidden("sort", "Option<advanced_table::Sort>")
                        .stores_interface(set("_sort", "sort"))
                        .stores_interface(format!("// TODO: sort `self.{name}_rows` to match.")),
                );
            }
            if props.data_table_on_copy {
                // The table only ever saw the `Element` built from a value,
                // never the value, so it cannot do the copying itself.
                events.push(event("on_copy", other("Copied")));
            }
            if props.data_table_on_right_click {
                events.push(
                    event("on_right_click", other("RightClicked"))
                        .with_hidden("click", "advanced_table::Click"),
                );
            }
            if props.data_table_reorderable && !props.data_table_columns.is_empty() {
                events.push(
                    event("on_reorder", other("Reordered"))
                        .with("from", "usize")
                        .with("to", "usize")
                        .stores_interface(format!(
                            "advanced_table::reorder(&mut self.{name}_column_order, from, to);"
                        )),
                );
            }
            events
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_comes_apart_and_together() {
        let text = |text: &str| Piece::Text(text.to_string());
        let value = |code: &str| Piece::Value(code.to_string());
        for (content, wanted) in [
            ("Total", vec![text("Total")]),
            ("Total: { self.total } €", vec![text("Total: "), value("self.total"), text(" €")]),
            (
                "{if self.n > 1 { \"}\" } else { \"a\" }}",
                vec![value("if self.n > 1 { \"}\" } else { \"a\" }")],
            ),
            ("{{self.n}} {}", vec![text("{self.n} {}")]),
            ("{self.n", vec![text("{self.n")]),
        ] {
            assert_eq!(pieces(content), wanted, "{content}");
            assert_eq!(pieces(&with_values(content, str::to_string)), wanted, "{content}");
        }
        assert_eq!(with_values("a {self.n} {{b}}", |_| "self.m".into()), "a {self.m} {{b}}");
    }
}
