use iced::Widget as _;
use crate::code_gen_version_two::{
    generate_button_style_code, generate_checkbox_style_code, generate_combo_box_style_code,
    generate_container_style_code, generate_menu_style_code, generate_pick_list_menu_code,
    generate_pick_list_style_code,
    generate_progress_bar_style_code, generate_radio_style_code, generate_rule_style_code,
    generate_slider_style_code, generate_text_editor_style_code, generate_text_input_style_code,
    generate_toggler_style_code, helpers::internal_overlay,
};
use crate::styles::more::{self, Slot};
use crate::styles::style_enum::{
    RuleFillMode, SavedStyleDefinition, StatusColorOverride, evaluate_theme_expression,
};
use crate::data_structures::types::types::WidgetType;
use crate::icon;
use iced::clipboard;
use iced::widget as plain;
use crate::ui;
use crate::controls::control_styling::MAIN_SPACING;
use crate::controls::{
    field, field_grid, note, pick_field, scroll_y, section, slider_field, text_field, toggle_field,
};
use crate::ui::widget::{
    Space, button, checkbox, column, combo_box, container, hint, pick_list, radio, row, rule,
    slider, text, text_editor, text_input, toggler, tooltip,
};
use iced::theme::palette::Pair;
use iced::{Background, Border, Color, Element, Length, Shadow, Task, Theme};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use tree_sitter_highlighter::{TreeSitterIcedHighlighter, TsSettings};
use widgets::color_picker_two::{SwatchGroup, color_picker_two};


/// Every palette slot a generated style can name, with the path to reach it.
///
/// The builder emits `palette.primary.base.color` rather than a literal RGBA
/// whenever the colour a user picked is one of the theme's own, which is what
/// keeps generated styles following the theme. The old `ColorButton` reported
/// that path itself; `color_picker_two` reports only a colour, so the path is
/// recovered by matching the colour back against the palette here.
fn palette_slots(theme: &Theme) -> Vec<(&'static str, Color)> {
    let palette = theme.palette();

    vec![
        ("background.base.color", palette.background.base.color),
        ("background.base.text", palette.background.base.text),
        ("background.weak.color", palette.background.weak.color),
        ("background.weak.text", palette.background.weak.text),
        ("background.strong.color", palette.background.strong.color),
        ("background.strong.text", palette.background.strong.text),
        ("primary.base.color", palette.primary.base.color),
        ("primary.base.text", palette.primary.base.text),
        ("primary.weak.color", palette.primary.weak.color),
        ("primary.strong.color", palette.primary.strong.color),
        ("secondary.base.color", palette.secondary.base.color),
        ("secondary.base.text", palette.secondary.base.text),
        ("success.base.color", palette.success.base.color),
        ("success.base.text", palette.success.base.text),
        ("warning.base.color", palette.warning.base.color),
        ("warning.base.text", palette.warning.base.text),
        ("danger.base.color", palette.danger.base.color),
        ("danger.base.text", palette.danger.base.text),
    ]
}

/// The palette path a colour came from, if it is one of the theme's own.
fn palette_source_of(theme: &Theme, color: Color) -> Option<String> {
    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.002
    }

    palette_slots(theme)
        .into_iter()
        .find(|(_, slot)| {
            close(slot.r, color.r)
                && close(slot.g, color.g)
                && close(slot.b, color.b)
                && close(slot.a, color.a)
        })
        .map(|(path, _)| format!("theme.palette().{path}"))
}

fn color_to_hex(color: Color) -> String {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;

    format!(
        "#{:02X}{:02X}{:02X}",
        channel(color.r),
        channel(color.g),
        channel(color.b)
    )
}

/// A colour with its name, on a swatch that opens a picker. It reports the
/// palette slot it hit.
///
/// This is the builder's replacement for the widgets crate's `ColorButton`,
/// which went away with `color_picker`. `color_picker_two` is a surface the
/// application opens rather than a self-contained button, so the swatch, the
/// open flag and the palette-source lookup live here.
fn color_field<'a>(
    label: &'a str,
    color: Color,
    theme: &Theme,
    open_slot: Option<&str>,
    on_change: impl Fn(Color, Option<String>) -> Message + 'a,
) -> Element<'a, Message> {
    let is_open = open_slot == Some(label);
    let key = label.to_string();
    let toggle_key = key.clone();

    // Enough contrast to read the caption against whatever was picked.
    let caption_color = if color.r * 0.299 + color.g * 0.587 + color.b * 0.114 > 0.55 {
        Color::BLACK
    } else {
        Color::WHITE
    };

    let swatch = button(
        container(
            text(color_to_hex(color)).size(ui::SMALL).font(ui::CODE).color(caption_color),
        )
        .center(Length::Fill)
        .width(Length::Fill)
        .height(Length::Fixed(28.0)),
    )
    .padding(0)
    .style(move |theme: &Theme, _status| button::Style {
        background: Some(Background::Color(color)),
        text_color: caption_color,
        border: Border {
            color: theme.palette().background.strong.color,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    })
    .on_press(Message::ToggleColorPicker(toggle_key, !is_open));

    let theme_for_source = theme.clone();

    let picker = color_picker_two(is_open, color)
        .swatches(vec![SwatchGroup::new(
            "Theme",
            palette_slots(theme)
                .into_iter()
                .map(|(_, color)| color)
                .collect::<Vec<_>>(),
        )])
        .on_change(move |color| on_change(color, palette_source_of(&theme_for_source, color)))
        .on_close(move || Message::ToggleColorPicker(key.clone(), false));

    // The picker renders a one-pixel anchor in place and hangs its surface off
    // that, so it sits beside the swatch rather than over it.
    field(label, row![swatch, picker])
}

/// Shows what belongs to the project on the project's own background, inside
/// a builder that has a theme of its own.
fn in_project_theme<'a>(theme: &Theme, content: Element<'a, Message>) -> Element<'a, Message> {
    let page = container(content).style(|theme: &Theme| {
        let base = theme.palette().background.base;
        container::Style {
            text_color: Some(base.text),
            background: Some(base.color.into()),
            border: iced::border::rounded(6),
            ..Default::default()
        }
    });
    iced::widget::themer(Some(theme.clone()), page).boxed()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ThemePaneEnum {
    ExtendedPalette,
    Button,
    Checkbox,
    Combobox,
    Container,
    Menu,
    Panegrid,
    Picklist,
    Progressbar,
    QRCode,
    Radio,
    Rule,
    Slider,
    Table,
    TextEditor,
    TextInput,
    Toggler,
    // Not iced's own.
    Collapsible,
    Popover,
    /// The menu that is a widget. `Menu` is what a pick list opens.
    MenuWidget,
    Layer,
    Toast,
}

impl ThemePaneEnum {
    /// What there is a page for.
    const TABS: [Self; 15] = [
        Self::ExtendedPalette,
        Self::Button,
        Self::Checkbox,
        Self::Combobox,
        Self::Container,
        Self::Menu,
        Self::Panegrid,
        Self::Picklist,
        Self::Progressbar,
        Self::Radio,
        Self::Rule,
        Self::Slider,
        Self::TextEditor,
        Self::TextInput,
        Self::Toggler,
    ];

    /// The same for widgets that are not iced's own.
    const OTHERS: [Self; 5] =
        [Self::Collapsible, Self::Layer, Self::MenuWidget, Self::Popover, Self::Toast];

    fn label(self) -> &'static str {
        match self {
            Self::ExtendedPalette => "Palette",
            Self::Button => "Button",
            Self::Checkbox => "Checkbox",
            Self::Combobox => "Combo box",
            Self::Container => "Container",
            Self::Menu => "List menu",
            Self::Panegrid => "Pane grid",
            Self::Picklist => "Pick list",
            Self::Progressbar => "Progress bar",
            Self::QRCode => "QR code",
            Self::Radio => "Radio",
            Self::Rule => "Rule",
            Self::Slider => "Slider",
            Self::Table => "Table",
            Self::TextEditor => "Text editor",
            Self::TextInput => "Text input",
            Self::Toggler => "Toggler",
            Self::Collapsible => "Collapsible",
            Self::Popover => "Popover",
            Self::MenuWidget => "Menu",
            Self::Layer => "Layer",
            Self::Toast => "Toast",
        }
    }

    /// The style pane a widget type takes its styles from.
    ///
    /// The single-widget panels each name their pane inline; this is for the
    /// places that only learn the type at runtime, such as batch editing.
    /// `None` means the widget has no styles of its own.
    pub fn for_widget(widget_type: WidgetType) -> Option<Self> {
        Some(match widget_type {
            WidgetType::Button | WidgetType::DatePicker => Self::Button,
            WidgetType::Checkbox => Self::Checkbox,
            WidgetType::ComboBox => Self::Combobox,
            WidgetType::Container | WidgetType::Scrollable => Self::Container,
            WidgetType::PaneGrid => Self::Panegrid,
            WidgetType::Collapsible => Self::Collapsible,
            WidgetType::PickList => Self::Picklist,
            WidgetType::ProgressBar => Self::Progressbar,
            WidgetType::QRCode => Self::QRCode,
            WidgetType::Radio => Self::Radio,
            WidgetType::Rule => Self::Rule,
            WidgetType::Slider | WidgetType::VerticalSlider => Self::Slider,
            WidgetType::Table => Self::Table,
            WidgetType::TextEditor => Self::TextEditor,
            WidgetType::TextInput => Self::TextInput,
            WidgetType::Toggler => Self::Toggler,
            _ => return None,
        })
    }
}

impl std::fmt::Display for ThemePaneEnum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                ThemePaneEnum::ExtendedPalette => "ExtendedPalette",
                ThemePaneEnum::Button => "Button",
                ThemePaneEnum::Checkbox => "Checkbox",
                ThemePaneEnum::Combobox => "Combobox",
                ThemePaneEnum::Container => "Container",
                ThemePaneEnum::Menu => "Menu",
                ThemePaneEnum::Panegrid => "Panegrid",
                ThemePaneEnum::Picklist => "Picklist",
                ThemePaneEnum::Progressbar => "Progressbar",
                ThemePaneEnum::QRCode => "QRCode",
                ThemePaneEnum::Radio => "Radio",
                ThemePaneEnum::Rule => "Rule",
                ThemePaneEnum::Slider => "Slider",
                ThemePaneEnum::Table => "Table",
                ThemePaneEnum::TextEditor => "TextEditor",
                ThemePaneEnum::TextInput => "TextInput",
                ThemePaneEnum::Toggler => "Toggler",
                ThemePaneEnum::Collapsible => "Collapsible",
                ThemePaneEnum::Popover => "Popover",
                ThemePaneEnum::MenuWidget => "MenuWidget",
                ThemePaneEnum::Layer => "Layer",
                ThemePaneEnum::Toast => "Toast",
            }
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditingStatus {
    #[default]
    Active,
    Hovered,
    Pressed,
    Disabled,
    Focused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusColorField {
    Text,
    Background,
    Border,
    Icon,
}

/// StyleFn Builders

pub struct CustomThemes {
    pub theme: Theme,
    selected_view: ThemePaneEnum,
    style_name: String,
    styles: BTreeMap<ThemePaneEnum, BTreeMap<String, SavedStyleDefinition>>,
    text_color: Color,
    border_color: Color,
    border_width: f32,
    border_radius_top_left: f32,
    border_radius_top_right: f32,
    border_radius_bottom_right: f32,
    border_radius_bottom_left: f32,
    background_color: Color,
    shadow_enabled: bool,
    shadow_color: Color,
    shadow_offset_x: f32,
    shadow_offset_y: f32,
    shadow_blur_radius: f32,
    snap: bool,
    rule_fill_mode: RuleFillMode,

    /// Which colour slot has its picker open, by the slot's label.
    ///
    /// `color_picker_two` is driven by the application rather than holding its
    /// own open state the way the old `ColorButton` did, so the panel has to
    /// remember which of its swatches was pressed.
    open_color_picker: Option<String>,

    // source tracking for palette reference in color_picker
    text_color_source: Option<String>,
    border_color_source: Option<String>,
    background_color_source: Option<String>,
    shadow_color_source: Option<String>,

    // checkbox/combobox-specific fields
    icon_color: Color,
    icon_color_source: Option<String>,

    // combobox-specific fields
    placeholder_color: Color,
    placeholder_color_source: Option<String>,
    selection_color: Color,
    selection_color_source: Option<String>,
    selected_text_color: Color,
    selected_text_color_source: Option<String>,
    selected_background_color: Color,
    selected_background_color_source: Option<String>,

    // per-status overrides
    editing_status: EditingStatus,
    status_hovered_override: Option<StatusColorOverride>,
    status_pressed_override: Option<StatusColorOverride>,
    status_disabled_override: Option<StatusColorOverride>,
    status_focused_override: Option<StatusColorOverride>,

    // tree_sitter text_editor content for style code preview (shared across widget types)
    style_code_content: text_editor::Content,
    text_editor_preview_content: text_editor::Content,

    preview_value: String,
    preview_on: bool,
    preview_number: f32,
    preview_open: bool,
    preview_panes: plain::pane_grid::State<&'static str>,
    combobox_state: combo_box::State<String>,
}

/// What the page of the pane grid tries its styles on.
fn three_panes() -> plain::pane_grid::Configuration<&'static str> {
    use plain::pane_grid::{Axis, Configuration};

    Configuration::Split {
        axis: Axis::Vertical,
        ratio: 0.4,
        a: Box::new(Configuration::Pane("First")),
        b: Box::new(Configuration::Split {
            axis: Axis::Horizontal,
            ratio: 0.5,
            a: Box::new(Configuration::Pane("Second")),
            b: Box::new(Configuration::Pane("Third")),
        }),
    }
}

impl CustomThemes {
    pub fn new(theme: &Theme) -> Self {
        let palette = theme.palette();
        let mut styles = BTreeMap::new();
        styles.insert(ThemePaneEnum::Container, BTreeMap::new());
        styles.insert(ThemePaneEnum::Button, BTreeMap::new());
        styles.insert(ThemePaneEnum::Checkbox, BTreeMap::new());
        styles.insert(ThemePaneEnum::TextInput, BTreeMap::new());
        styles.insert(ThemePaneEnum::TextEditor, BTreeMap::new());
        styles.insert(ThemePaneEnum::Menu, BTreeMap::new());
        styles.insert(ThemePaneEnum::Picklist, BTreeMap::new());
        styles.insert(ThemePaneEnum::Slider, BTreeMap::new());
        styles.insert(ThemePaneEnum::Progressbar, BTreeMap::new());
        styles.insert(ThemePaneEnum::Radio, BTreeMap::new());
        styles.insert(ThemePaneEnum::Toggler, BTreeMap::new());
        styles.insert(ThemePaneEnum::Combobox, BTreeMap::new());
        styles.insert(ThemePaneEnum::Rule, BTreeMap::new());

        let mut new_instance = Self {
            theme: theme.clone(),
            selected_view: ThemePaneEnum::Container,
            style_name: String::new(),
            styles,
            text_color: palette.background.base.text,
            border_color: palette.background.strong.color,
            border_width: 0.0,
            border_radius_top_left: 0.0,
            border_radius_top_right: 0.0,
            border_radius_bottom_right: 0.0,
            border_radius_bottom_left: 0.0,
            background_color: palette.background.base.color,
            shadow_enabled: false,
            shadow_color: palette.background.weak.color,
            shadow_offset_x: 0.0,
            shadow_offset_y: 0.0,
            shadow_blur_radius: 0.0,
            snap: true,
            rule_fill_mode: RuleFillMode::Full,
            open_color_picker: None,
            text_color_source: None,
            border_color_source: None,
            background_color_source: None,
            shadow_color_source: None,
            icon_color: palette.primary.base.text,
            icon_color_source: None,
            placeholder_color: palette.background.weak.text,
            placeholder_color_source: None,
            selection_color: palette.primary.weak.color,
            selection_color_source: None,
            selected_text_color: palette.primary.base.text,
            selected_text_color_source: None,
            selected_background_color: palette.primary.base.color,
            selected_background_color_source: None,
            editing_status: EditingStatus::Active,
            status_hovered_override: None,
            status_pressed_override: None,
            status_disabled_override: None,
            status_focused_override: None,
            style_code_content: text_editor::Content::new(),
            text_editor_preview_content: text_editor::Content::with_text(
                "Text editor preview\nSecond line of content",
            ),
            preview_value: String::new(),
            preview_on: true,
            preview_number: 42.0,
            preview_open: false,
            preview_panes: plain::pane_grid::State::with_configuration(three_panes()),
            combobox_state: combo_box::State::new(vec![
                "Option 1".to_string(),
                "Option 2".to_string(),
                "Option 3".to_string(),
            ]),
        };
        new_instance.regenerate_container_code();
        new_instance
    }

    pub fn theme(&mut self, theme: &Theme) {
        self.theme = theme.clone();
        self.reset_to_theme();
    }

    /// Restores saved style definitions after loading a project.
    pub fn restore_styles(
        &mut self,
        styles: BTreeMap<ThemePaneEnum, BTreeMap<String, SavedStyleDefinition>>,
    ) {
        self.styles = styles;
    }

    fn reset_to_theme(&mut self) {
        let palette = self.theme.palette();

        self.style_name = String::new();
        self.text_color = palette.background.base.text;
        self.border_color = palette.background.strong.color;
        self.border_width = 0.0;
        self.border_radius_top_left = 0.0;
        self.border_radius_top_right = 0.0;
        self.border_radius_bottom_right = 0.0;
        self.border_radius_bottom_left = 0.0;
        self.background_color = palette.background.base.color;
        self.shadow_enabled = false;
        self.shadow_color = palette.background.weak.color;
        self.shadow_offset_x = 0.0;
        self.shadow_offset_y = 0.0;
        self.shadow_blur_radius = 0.0;
        self.text_color_source = None;
        self.border_color_source = None;
        self.background_color_source = None;
        self.shadow_color_source = None;
        self.icon_color = palette.primary.base.text;
        self.icon_color_source = None;
        self.placeholder_color = palette.background.weak.text;
        self.placeholder_color_source = None;
        self.selection_color = palette.primary.weak.color;
        self.selection_color_source = None;
        self.selected_text_color = palette.primary.base.text;
        self.selected_text_color_source = None;
        self.selected_background_color = palette.primary.base.color;
        self.selected_background_color_source = None;
        self.editing_status = EditingStatus::Active;
        self.status_hovered_override = None;
        self.status_pressed_override = None;
        self.status_disabled_override = None;
        self.status_focused_override = None;
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ChangeView(view) => {
                if self.selected_view != view {
                    self.selected_view = view;
                    self.preview_open = false;
                    self.reset_style_editor(view);
                } else {
                    return Task::none();
                }
            }
            Message::Edit(action) => {
                match action {
                    text_editor::Action::Edit(_edit) => return Task::none(),
                    _ => {
                        self.style_code_content.perform(action);
                    }
                }
                return Task::none();
            }
            Message::CopyCode(code) => return clipboard::write(code).discard(),
            Message::ToggleColorPicker(slot, open) => {
                self.open_color_picker = open.then_some(slot);
                return Task::none();
            }
            Message::UpdateStyleName(name) => {
                self.style_name = name;
            }
            Message::UpdateTextColor { color, source } => {
                self.text_color = color;
                self.text_color_source = source;
            }
            Message::UpdateBorderColor { color, source } => {
                self.border_color = color;
                self.border_color_source = source;
            }
            Message::UpdateBorderWidth(width) => self.border_width = width,
            Message::UpdateBorderRadiusTopLeft(radius) => self.border_radius_top_left = radius,
            Message::UpdateBorderRadiusTopRight(radius) => self.border_radius_top_right = radius,
            Message::UpdateBorderRadiusBottomRight(radius) => {
                self.border_radius_bottom_right = radius
            }
            Message::UpdateBorderRadiusBottomLeft(radius) => {
                self.border_radius_bottom_left = radius
            }
            Message::UpdateBackgroundColor { color, source } => {
                self.background_color = color;
                self.background_color_source = source;
            }
            Message::UpdateShadowEnabled(enabled) => self.shadow_enabled = enabled,
            Message::UpdateShadowColor { color, source } => {
                self.shadow_color = color;
                self.shadow_color_source = source;
            }
            Message::UpdateShadowOffsetX(x) => self.shadow_offset_x = x,
            Message::UpdateShadowOffsetY(y) => self.shadow_offset_y = y,
            Message::UpdateShadowBlurRadius(blur_radius) => self.shadow_blur_radius = blur_radius,
            Message::UpdateSnap(enabled) => self.snap = enabled,
            Message::UpdateRuleFillMode(mode) => self.rule_fill_mode = mode,
            Message::UpdateIconColor { color, source } => {
                self.icon_color = color;
                self.icon_color_source = source;
            }
            Message::UpdatePlaceholderColor { color, source } => {
                self.placeholder_color = color;
                self.placeholder_color_source = source;
            }
            Message::UpdateSelectionColor { color, source } => {
                self.selection_color = color;
                self.selection_color_source = source;
            }
            Message::UpdateSelectedTextColor { color, source } => {
                self.selected_text_color = color;
                self.selected_text_color_source = source;
            }
            Message::UpdateSelectedBackgroundColor { color, source } => {
                self.selected_background_color = color;
                self.selected_background_color_source = source;
            }

            Message::SaveStyle => {
                if !self.style_name.is_empty() {
                    let definition = SavedStyleDefinition {
                        name: self.style_name.clone(),
                        widget_type: self.selected_view,
                        text_color: self.text_color,
                        text_color_source: self.text_color_source.clone(),
                        background_color: self.background_color,
                        background_color_source: self.background_color_source.clone(),
                        border_color: self.border_color,
                        border_color_source: self.border_color_source.clone(),
                        border_width: self.border_width,
                        border_radius_top_left: self.border_radius_top_left,
                        border_radius_top_right: self.border_radius_top_right,
                        border_radius_bottom_right: self.border_radius_bottom_right,
                        border_radius_bottom_left: self.border_radius_bottom_left,
                        shadow_enabled: self.shadow_enabled,
                        shadow_color: self.shadow_color,
                        shadow_color_source: self.shadow_color_source.clone(),
                        shadow_offset_x: self.shadow_offset_x,
                        shadow_offset_y: self.shadow_offset_y,
                        shadow_blur_radius: self.shadow_blur_radius,
                        snap: self.snap,
                        rule_fill_mode: self.rule_fill_mode.clone(),
                        icon_color: self.icon_color,
                        icon_color_source: self.icon_color_source.clone(),
                        placeholder_color: self.placeholder_color,
                        placeholder_color_source: self.placeholder_color_source.clone(),
                        selection_color: self.selection_color,
                        selection_color_source: self.selection_color_source.clone(),
                        selected_text_color: self.selected_text_color,
                        selected_text_color_source: self.selected_text_color_source.clone(),
                        selected_background_color: self.selected_background_color,
                        selected_background_color_source: self
                            .selected_background_color_source
                            .clone(),
                        status_hovered: self.status_hovered_override.clone(),
                        status_pressed: self.status_pressed_override.clone(),
                        status_disabled: self.status_disabled_override.clone(),
                        status_focused: self.status_focused_override.clone(),
                    };

                    self.styles
                        .entry(self.selected_view)
                        .or_default()
                        .insert(self.style_name.clone(), definition);

                    self.style_name.clear();
                }
            }

            Message::SelectStyle(name) => {
                if let Some(style_map) = self.styles.get(&self.selected_view) {
                    if let Some(definition) = style_map.get(&name) {
                        self.style_name = definition.name.clone();
                        self.border_width = definition.border_width;
                        self.border_radius_top_left = definition.border_radius_top_left;
                        self.border_radius_top_right = definition.border_radius_top_right;
                        self.border_radius_bottom_right = definition.border_radius_bottom_right;
                        self.border_radius_bottom_left = definition.border_radius_bottom_left;
                        self.shadow_enabled = definition.shadow_enabled;
                        self.shadow_offset_x = definition.shadow_offset_x;
                        self.shadow_offset_y = definition.shadow_offset_y;
                        self.shadow_blur_radius = definition.shadow_blur_radius;
                        self.snap = definition.snap;
                        self.rule_fill_mode = definition.rule_fill_mode.clone();

                        match &definition.text_color_source {
                            Some(expression) => {
                                self.text_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.text_color);
                                self.text_color_source = definition.text_color_source.clone();
                            }
                            None => {
                                self.text_color = definition.text_color;
                                self.text_color_source = None;
                            }
                        }
                        match &definition.background_color_source {
                            Some(expression) => {
                                self.background_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.background_color);
                                self.background_color_source =
                                    definition.background_color_source.clone();
                            }
                            None => {
                                self.background_color = definition.background_color;
                                self.background_color_source = None;
                            }
                        }
                        match &definition.border_color_source {
                            Some(expression) => {
                                self.border_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.border_color);
                                self.border_color_source = definition.border_color_source.clone();
                            }
                            None => {
                                self.border_color = definition.border_color;
                                self.border_color_source = None;
                            }
                        }
                        match &definition.shadow_color_source {
                            Some(expression) => {
                                self.shadow_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.shadow_color);
                                self.shadow_color_source = definition.shadow_color_source.clone();
                            }
                            None => {
                                self.shadow_color = definition.shadow_color;
                                self.shadow_color_source = None;
                            }
                        }
                        match &definition.icon_color_source {
                            Some(expression) => {
                                self.icon_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.icon_color);
                                self.icon_color_source = definition.icon_color_source.clone();
                            }
                            None => {
                                self.icon_color = definition.icon_color;
                                self.icon_color_source = None;
                            }
                        }
                        match &definition.placeholder_color_source {
                            Some(expression) => {
                                self.placeholder_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.placeholder_color);
                                self.placeholder_color_source =
                                    definition.placeholder_color_source.clone();
                            }
                            None => {
                                self.placeholder_color = definition.placeholder_color;
                                self.placeholder_color_source = None;
                            }
                        }
                        match &definition.selection_color_source {
                            Some(expression) => {
                                self.selection_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.selection_color);
                                self.selection_color_source =
                                    definition.selection_color_source.clone();
                            }
                            None => {
                                self.selection_color = definition.selection_color;
                                self.selection_color_source = None;
                            }
                        }
                        match &definition.selected_text_color_source {
                            Some(expression) => {
                                self.selected_text_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.selected_text_color);
                                self.selected_text_color_source =
                                    definition.selected_text_color_source.clone();
                            }
                            None => {
                                self.selected_text_color = definition.selected_text_color;
                                self.selected_text_color_source = None;
                            }
                        }
                        match &definition.selected_background_color_source {
                            Some(expression) => {
                                self.selected_background_color =
                                    evaluate_theme_expression(&self.theme, &expression)
                                        .unwrap_or(definition.selected_background_color);
                                self.selected_background_color_source =
                                    definition.selected_background_color_source.clone();
                            }
                            None => {
                                self.selected_background_color =
                                    definition.selected_background_color;
                                self.selected_background_color_source = None;
                            }
                        }
                        self.status_hovered_override = definition.status_hovered.clone();
                        self.status_pressed_override = definition.status_pressed.clone();
                        self.status_disabled_override = definition.status_disabled.clone();
                        self.status_focused_override = definition.status_focused.clone();
                        self.editing_status = EditingStatus::Active;
                    }
                }
            }

            Message::ResetToDefault => {
                //                self.reset_to_theme();
                self.reset_style_editor(self.selected_view);
                return Task::none();
            }

            Message::SetEditingStatus(status) => {
                self.editing_status = status;
                return Task::none();
            }
            Message::ResetStatusOverride(status) => match status {
                EditingStatus::Hovered => self.status_hovered_override = None,
                EditingStatus::Pressed => self.status_pressed_override = None,
                EditingStatus::Disabled => self.status_disabled_override = None,
                EditingStatus::Focused => self.status_focused_override = None,
                EditingStatus::Active => {}
            },
            Message::UpdateStatusColor {
                status,
                field,
                color,
                source,
            } => {
                let ov = match status {
                    EditingStatus::Hovered => self
                        .status_hovered_override
                        .get_or_insert_with(StatusColorOverride::default),
                    EditingStatus::Pressed => self
                        .status_pressed_override
                        .get_or_insert_with(StatusColorOverride::default),
                    EditingStatus::Disabled => self
                        .status_disabled_override
                        .get_or_insert_with(StatusColorOverride::default),
                    EditingStatus::Focused => self
                        .status_focused_override
                        .get_or_insert_with(StatusColorOverride::default),
                    EditingStatus::Active => {
                        return Task::none();
                    }
                };
                match field {
                    StatusColorField::Text => {
                        ov.text_color = Some(color);
                        ov.text_color_source = source;
                    }
                    StatusColorField::Background => {
                        ov.background_color = Some(color);
                        ov.background_color_source = source;
                    }
                    StatusColorField::Border => {
                        ov.border_color = Some(color);
                        ov.border_color_source = source;
                    }
                    StatusColorField::Icon => {
                        ov.icon_color = Some(color);
                        ov.icon_color_source = source;
                    }
                }
            }
            Message::Noop => {}
            Message::ComboboxSelected(value) => {
                self.preview_value = value;
                return Task::none();
            }
            Message::PreviewSwitched(on) => {
                self.preview_on = on;
                return Task::none();
            }
            Message::PreviewMoved(number) => {
                self.preview_number = number;
                return Task::none();
            }
            Message::PreviewOpened(open) => {
                self.preview_open = open;
                return Task::none();
            }
            Message::PreviewTyped(action) => {
                self.text_editor_preview_content.perform(action);
                return Task::none();
            }
            Message::PreviewResized(event) => {
                self.preview_panes.resize(event.split, event.ratio);
                return Task::none();
            }
            Message::PreviewDragged(event) => {
                if let plain::pane_grid::DragEvent::Dropped { pane, target } = event {
                    self.preview_panes.drop(pane, target);
                }
                return Task::none();
            }
        }
        match self.selected_view {
            ThemePaneEnum::Button => {
                self.regenerate_button_code();
            }
            ThemePaneEnum::Container => {
                self.regenerate_container_code();
            }
            ThemePaneEnum::Checkbox => {
                self.regenerate_checkbox_code();
            }
            ThemePaneEnum::TextInput => {
                self.regenerate_text_input_code();
            }
            ThemePaneEnum::TextEditor => {
                self.regenerate_text_editor_code();
            }
            ThemePaneEnum::Menu => {
                self.regenerate_menu_code();
            }
            ThemePaneEnum::Picklist => {
                self.regenerate_pick_list_code();
            }
            ThemePaneEnum::Slider => {
                self.regenerate_slider_code();
            }
            ThemePaneEnum::Progressbar => {
                self.regenerate_progress_bar_code();
            }
            ThemePaneEnum::Radio => {
                self.regenerate_radio_code();
            }
            ThemePaneEnum::Toggler => {
                self.regenerate_toggler_code();
            }
            ThemePaneEnum::Combobox => {
                self.regenerate_combo_box_code();
            }
            ThemePaneEnum::Rule => {
                self.regenerate_rule_code();
            }
            pane => {
                if let Some(code) = more::code(pane, &self.current_style_definition()) {
                    self.style_code_content = text_editor::Content::with_text(&code);
                }
            }
        }

        Task::none()
    }

    fn regenerate_button_code(&mut self) {
        let code = generate_button_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.shadow_enabled,
            self.shadow_color,
            &self.shadow_color_source,
            self.shadow_offset_x,
            self.shadow_offset_y,
            self.shadow_blur_radius,
            self.snap,
            self.status_hovered_override.as_ref(),
            self.status_pressed_override.as_ref(),
            self.status_disabled_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_container_code(&mut self) {
        let code = generate_container_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.shadow_enabled,
            self.shadow_color,
            &self.shadow_color_source,
            self.shadow_offset_x,
            self.shadow_offset_y,
            self.shadow_blur_radius,
            self.snap,
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_checkbox_code(&mut self) {
        let code = generate_checkbox_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.icon_color,
            &self.icon_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.status_hovered_override.as_ref(),
            self.status_disabled_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_text_input_code(&mut self) {
        let code = generate_text_input_style_code(
            &self.style_name,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.icon_color,
            &self.icon_color_source,
            self.placeholder_color,
            &self.placeholder_color_source,
            self.text_color,
            &self.text_color_source,
            self.selection_color,
            &self.selection_color_source,
            self.status_hovered_override.as_ref(),
            self.status_focused_override.as_ref(),
            self.status_disabled_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_text_editor_code(&mut self) {
        let code = generate_text_editor_style_code(
            &self.style_name,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.placeholder_color,
            &self.placeholder_color_source,
            self.text_color,
            &self.text_color_source,
            self.selection_color,
            &self.selection_color_source,
            self.status_hovered_override.as_ref(),
            self.status_focused_override.as_ref(),
            self.status_disabled_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_menu_code(&mut self) {
        let code = generate_menu_style_code(
            &self.style_name,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.text_color,
            &self.text_color_source,
            self.selected_text_color,
            &self.selected_text_color_source,
            self.selected_background_color,
            &self.selected_background_color_source,
            self.shadow_enabled,
            self.shadow_color,
            &self.shadow_color_source,
            self.shadow_offset_x,
            self.shadow_offset_y,
            self.shadow_blur_radius,
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_pick_list_code(&mut self) {
        let field = generate_pick_list_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.placeholder_color,
            &self.placeholder_color_source,
            self.icon_color,
            &self.icon_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.status_hovered_override.as_ref(),
            self.status_focused_override.as_ref(),
        );
        let menu = generate_pick_list_menu_code(&self.current_style_definition());
        let code = format!("{field}\n\n{menu}");
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_slider_code(&mut self) {
        let code = generate_slider_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.icon_color,
            &self.icon_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.status_hovered_override.as_ref(),
            self.status_pressed_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_progress_bar_code(&mut self) {
        let code = generate_progress_bar_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_radio_code(&mut self) {
        let code = generate_radio_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.icon_color,
            &self.icon_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.status_hovered_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_toggler_code(&mut self) {
        let code = generate_toggler_style_code(
            &self.style_name,
            self.text_color,
            &self.text_color_source,
            self.background_color,
            &self.background_color_source,
            self.icon_color,
            &self.icon_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.status_hovered_override.as_ref(),
            self.status_disabled_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_combo_box_code(&mut self) {
        let code = generate_combo_box_style_code(
            &self.style_name,
            self.background_color,
            &self.background_color_source,
            self.border_color,
            &self.border_color_source,
            self.border_width,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            self.icon_color,
            &self.icon_color_source,
            self.placeholder_color,
            &self.placeholder_color_source,
            self.text_color,
            &self.text_color_source,
            self.selection_color,
            &self.selection_color_source,
            self.selected_text_color,
            &self.selected_text_color_source,
            self.selected_background_color,
            &self.selected_background_color_source,
            self.shadow_enabled,
            self.shadow_color,
            &self.shadow_color_source,
            self.shadow_offset_x,
            self.shadow_offset_y,
            self.shadow_blur_radius,
            self.status_hovered_override.as_ref(),
            self.status_focused_override.as_ref(),
            self.status_disabled_override.as_ref(),
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    fn regenerate_rule_code(&mut self) {
        let code = generate_rule_style_code(
            &self.style_name,
            self.border_color,
            &self.border_color_source,
            self.border_radius_top_left,
            self.border_radius_top_right,
            self.border_radius_bottom_right,
            self.border_radius_bottom_left,
            &self.rule_fill_mode,
            self.snap,
        );
        self.style_code_content = text_editor::Content::with_text(&code);
    }

    pub fn view<'a>(&'a self, theme: &'a Theme) -> Element<'a, Message> {
        let content = match self.selected_view {
            ThemePaneEnum::ExtendedPalette => self.show_theme_colors(theme),
            ThemePaneEnum::Container => self.show_style_builder(theme),
            ThemePaneEnum::Button => self.show_style_builder(theme),
            _ => self.show_style_builder(theme),
        };

        let tab = |pane: ThemePaneEnum| {
            button(text(pane.label()).size(ui::BODY))
                .style(button::choice(self.selected_view == pane))
                .on_press(Message::ChangeView(pane))
                .boxed()
        };
        let others = std::iter::once(text("Not iced's own:").size(ui::BODY).boxed())
            .chain(ThemePaneEnum::OTHERS.into_iter().map(tab));
        column![
            row(ThemePaneEnum::TABS.map(tab)).spacing(4).wrap(),
            row(others).spacing(4).align_y(iced::Alignment::Center).wrap(),
            rule::horizontal(1),
            content
        ]
        .spacing(10)
        .boxed()
    }

    pub fn show_style_builder<'a>(&'a self, theme: &'a Theme) -> Element<'a, Message> {
        let is_active_status = self.editing_status == EditingStatus::Active;
        let status = self.editing_status;
        let status_override = match status {
            EditingStatus::Hovered => self.status_hovered_override.as_ref(),
            EditingStatus::Pressed => self.status_pressed_override.as_ref(),
            EditingStatus::Disabled => self.status_disabled_override.as_ref(),
            EditingStatus::Focused => self.status_focused_override.as_ref(),
            EditingStatus::Active => None,
        };
        let resolve_override_color =
            |color: Option<Color>, source: Option<&String>, fallback: Color| -> Color {
                source
                    .and_then(|expr| evaluate_theme_expression(theme, expr))
                    .or(color)
                    .unwrap_or(fallback)
            };
        let current_text_color = if is_active_status {
            self.text_color
        } else {
            resolve_override_color(
                status_override.and_then(|ov| ov.text_color),
                status_override.and_then(|ov| ov.text_color_source.as_ref()),
                self.text_color,
            )
        };
        let current_background_color = if is_active_status {
            self.background_color
        } else {
            resolve_override_color(
                status_override.and_then(|ov| ov.background_color),
                status_override.and_then(|ov| ov.background_color_source.as_ref()),
                self.background_color,
            )
        };
        let current_border_color = if is_active_status {
            self.border_color
        } else {
            resolve_override_color(
                status_override.and_then(|ov| ov.border_color),
                status_override.and_then(|ov| ov.border_color_source.as_ref()),
                self.border_color,
            )
        };
        let current_icon_color = if is_active_status {
            self.icon_color
        } else {
            resolve_override_color(
                status_override.and_then(|ov| ov.icon_color),
                status_override.and_then(|ov| ov.icon_color_source.as_ref()),
                self.icon_color,
            )
        };

        use ThemePaneEnum as Pane;
        let pane = self.selected_view;
        let open = self.open_color_picker.as_deref();
        let color = |label, color, on_change: fn(Color, Option<String>) -> Message| {
            color_field(label, color, &self.theme, open, on_change)
        };
        // One that each state can have for itself.
        let state_color = |label, which: StatusColorField, color| {
            color_field(label, color, &self.theme, open, move |color, source| {
                if !is_active_status {
                    return Message::UpdateStatusColor { status, field: which, color, source };
                }
                match which {
                    StatusColorField::Text => Message::UpdateTextColor { color, source },
                    StatusColorField::Background => {
                        Message::UpdateBackgroundColor { color, source }
                    }
                    StatusColorField::Border => Message::UpdateBorderColor { color, source },
                    StatusColorField::Icon => Message::UpdateIconColor { color, source },
                }
            })
        };

        let states: &[(&str, EditingStatus)] = match pane {
            Pane::Button => &[
                ("Active", EditingStatus::Active),
                ("Hovered", EditingStatus::Hovered),
                ("Pressed", EditingStatus::Pressed),
                ("Disabled", EditingStatus::Disabled),
            ],
            Pane::Checkbox | Pane::Toggler => &[
                ("Active", EditingStatus::Active),
                ("Hovered", EditingStatus::Hovered),
                ("Disabled", EditingStatus::Disabled),
            ],
            Pane::TextInput | Pane::TextEditor | Pane::Combobox => &[
                ("Active", EditingStatus::Active),
                ("Hovered", EditingStatus::Hovered),
                ("Focused", EditingStatus::Focused),
                ("Disabled", EditingStatus::Disabled),
            ],
            Pane::Picklist => &[
                ("Active", EditingStatus::Active),
                ("Hovered", EditingStatus::Hovered),
                ("Opened", EditingStatus::Focused),
            ],
            Pane::Slider => &[
                ("Active", EditingStatus::Active),
                ("Hovered", EditingStatus::Hovered),
                ("Dragged", EditingStatus::Pressed),
            ],
            Pane::Radio => &[
                ("Active", EditingStatus::Active),
                ("Hovered", EditingStatus::Hovered),
            ],
            _ => &[],
        };
        let state = (!states.is_empty()).then(|| {
            let tabs = states.iter().map(|(label, state)| {
                let changed = match state {
                    EditingStatus::Hovered => self.status_hovered_override.is_some(),
                    EditingStatus::Pressed => self.status_pressed_override.is_some(),
                    EditingStatus::Disabled => self.status_disabled_override.is_some(),
                    EditingStatus::Focused => self.status_focused_override.is_some(),
                    EditingStatus::Active => false,
                };
                let label = if changed { format!("{label}*") } else { label.to_string() };
                button(text(label).size(ui::SMALL))
                    .style(button::choice(status == *state))
                    .on_press(Message::SetEditingStatus(*state))
                    .boxed()
            });
            let reset = status_override.map(|_| {
                button(text("Follow Active again").size(ui::SMALL))
                    .style(button::secondary)
                    .on_press(Message::ResetStatusOverride(status))
                    .boxed()
            });
            let body = column![
                row(tabs).spacing(4),
                note("A state follows Active until you change a color of it."),
            ]
            .extend(reset)
            .spacing(8);
            section("State", body)
        });

        let has_icon = matches!(
            pane,
            Pane::Checkbox
                | Pane::TextInput
                | Pane::Picklist
                | Pane::Slider
                | Pane::Radio
                | Pane::Toggler
                | Pane::Combobox
        );
        let has_selection =
            is_active_status && matches!(pane, Pane::TextInput | Pane::TextEditor | Pane::Combobox);
        let has_placeholder = has_selection || is_active_status && pane == Pane::Picklist;
        let mut colors = Vec::new();
        let own = more::page(pane);
        if let Some(page) = &own {
            colors.extend(page.colors.iter().map(|(slot, label)| {
                let (now, change): (Color, fn(Color, Option<String>) -> Message) = match slot {
                    Slot::Text => (self.text_color, |color, source| {
                        Message::UpdateTextColor { color, source }
                    }),
                    Slot::Background => (self.background_color, |color, source| {
                        Message::UpdateBackgroundColor { color, source }
                    }),
                    Slot::Icon => (self.icon_color, |color, source| {
                        Message::UpdateIconColor { color, source }
                    }),
                    Slot::Selection => (self.selection_color, |color, source| {
                        Message::UpdateSelectionColor { color, source }
                    }),
                    Slot::PickedText => (self.selected_text_color, |color, source| {
                        Message::UpdateSelectedTextColor { color, source }
                    }),
                    Slot::PickedBackground => {
                        (self.selected_background_color, |color, source| {
                            Message::UpdateSelectedBackgroundColor { color, source }
                        })
                    }
                };
                color(label, now, change)
            }));
        } else if pane != Pane::Rule {
            colors.push(state_color("Text", StatusColorField::Text, current_text_color));
            colors.push(state_color(
                "Background",
                StatusColorField::Background,
                current_background_color,
            ));
        }
        if has_icon {
            colors.push(state_color("Icon", StatusColorField::Icon, current_icon_color));
        }
        if has_placeholder {
            colors.push(color("Placeholder", self.placeholder_color, |color, source| {
                Message::UpdatePlaceholderColor { color, source }
            }));
        }
        if has_selection {
            colors.push(color("Selection", self.selection_color, |color, source| {
                Message::UpdateSelectionColor { color, source }
            }));
        }
        let colors = (!colors.is_empty()).then(|| section("Colors", field_grid(colors)));

        let picked = (is_active_status && matches!(pane, Pane::Menu | Pane::Combobox | Pane::Picklist)).then(|| {
            section(
                if pane == Pane::Menu { "Selected item" } else { "Selected item in the menu" },
                field_grid(vec![
                    color("Item text", self.selected_text_color, |color, source| {
                        Message::UpdateSelectedTextColor { color, source }
                    }),
                    color("Item background", self.selected_background_color, |color, source| {
                        Message::UpdateSelectedBackgroundColor { color, source }
                    }),
                ]),
            )
        });

        let line = (pane == Pane::Rule).then(|| {
            const MODES: [&str; 4] = ["Full", "Percent", "Padded", "Asymmetric"];
            let slide = |label, range, value: f32, set: Box<dyn Fn(f32) -> RuleFillMode + 'a>| {
                slider_field(label, range, value, move |value| {
                    Message::UpdateRuleFillMode(set(value))
                })
            };
            let (mode, details) = match self.rule_fill_mode {
                RuleFillMode::Full => (0, vec![]),
                RuleFillMode::Percent(percent) => (
                    1,
                    vec![slide("Percent", 1.0..=100.0, percent, Box::new(RuleFillMode::Percent))],
                ),
                RuleFillMode::Padded(room) => (
                    2,
                    vec![slide(
                        "Padding",
                        0.0..=100.0,
                        room.into(),
                        Box::new(|room| RuleFillMode::Padded(room as u16)),
                    )],
                ),
                RuleFillMode::AsymmetricPadding(first, last) => (
                    3,
                    vec![
                        slide(
                            "Left",
                            0.0..=100.0,
                            first.into(),
                            Box::new(move |first| {
                                RuleFillMode::AsymmetricPadding(first as u16, last)
                            }),
                        ),
                        slide(
                            "Right",
                            0.0..=100.0,
                            last.into(),
                            Box::new(move |last| {
                                RuleFillMode::AsymmetricPadding(first, last as u16)
                            }),
                        ),
                    ],
                ),
            };
            let mut fields = vec![pick_field("Fill", MODES[mode], MODES, |mode| {
                Message::UpdateRuleFillMode(match mode {
                    "Percent" => RuleFillMode::Percent(80.0),
                    "Padded" => RuleFillMode::Padded(10),
                    "Asymmetric" => RuleFillMode::AsymmetricPadding(10, 20),
                    _ => RuleFillMode::Full,
                })
            })];
            fields.extend(details);
            section("Line", field_grid(fields))
        });

        let corner = |label, radius, set: fn(f32) -> Message| {
            slider_field(label, 0.0..=30.0, radius, set)
        };
        let mut border = vec![
            state_color("Border color", StatusColorField::Border, current_border_color),
            slider_field("Width", 0.0..=30.0, self.border_width, Message::UpdateBorderWidth),
        ];
        if own.as_ref().is_none_or(|page| page.corners) {
            border.extend([
            corner("Top left", self.border_radius_top_left, Message::UpdateBorderRadiusTopLeft),
            corner("Top right", self.border_radius_top_right, Message::UpdateBorderRadiusTopRight),
            corner(
                "Bottom left",
                self.border_radius_bottom_left,
                Message::UpdateBorderRadiusBottomLeft,
            ),
            corner(
                "Bottom right",
                self.border_radius_bottom_right,
                Message::UpdateBorderRadiusBottomRight,
            ),
            ]);
        } else {
            border.push(note("The corners are set on the widget itself.").boxed());
        }
        if matches!(pane, Pane::Container | Pane::Button | Pane::Rule) {
            border.push(toggle_field("Snap to pixels", self.snap, Message::UpdateSnap));
        }
        let border = section("Border", field_grid(border));

        let has_shadow =
            matches!(pane, Pane::Container | Pane::Button | Pane::Menu | Pane::Combobox | Pane::Picklist)
                || own.is_some_and(|page| page.shadow);
        let shadow = has_shadow.then(|| {
            let mut fields =
                vec![toggle_field("Shadow", self.shadow_enabled, Message::UpdateShadowEnabled)];
            if self.shadow_enabled {
                fields.extend([
                    color("Shadow color", self.shadow_color, |color, source| {
                        Message::UpdateShadowColor { color, source }
                    }),
                    slider_field(
                        "Across",
                        -20.0..=20.0,
                        self.shadow_offset_x,
                        Message::UpdateShadowOffsetX,
                    ),
                    slider_field(
                        "Down",
                        -20.0..=20.0,
                        self.shadow_offset_y,
                        Message::UpdateShadowOffsetY,
                    ),
                    slider_field(
                        "Blur",
                        0.0..=50.0,
                        self.shadow_blur_radius,
                        Message::UpdateShadowBlurRadius,
                    ),
                ]);
            }
            section("Shadow", field_grid(fields))
        });

        let saved = self.styles.get(&pane).into_iter().flatten().map(|(name, definition)| {
            let look = Self::preview_swatch_style(definition, theme);
            button(
                container(text(name).size(ui::SMALL))
                    .center(Length::Fill)
                    .height(Length::Fixed(30.0))
                    .style(move |_: &Theme| look),
            )
            .style(button::text)
            .padding(2)
            .width(Length::Fill)
            .on_press(Message::SelectStyle(name.clone()))
            .boxed()
        });
        let saved: Vec<_> = saved.collect();
        let saved = match saved.is_empty() {
            true => note("None for this widget yet. Give one a name and save it.").boxed(),
            false => column(saved).spacing(4).boxed(),
        };
        let can_save = (!self.style_name.is_empty()).then_some(Message::SaveStyle);
        let saved = section(
            "Saved styles",
            column![
                saved,
                text_field("Name", "", &self.style_name, Message::UpdateStyleName),
                row![
                    button(text("Save style").size(ui::SMALL)).on_press_maybe(can_save),
                    button(text("Start over").size(ui::SMALL))
                        .style(button::secondary)
                        .on_press(Message::ResetToDefault),
                ]
                .spacing(8),
            ]
            .spacing(8),
        );

        let settings = column![saved]
            .extend(state)
            .extend(colors)
            .extend(picked)
            .extend(line)
            .push(border)
            .extend(shadow)
            .spacing(MAIN_SPACING);

        let current_definition = self.current_style_definition();
        let preview_content: Element<'_, Message> = match self.selected_view {
            ThemePaneEnum::Button => {
                let definition = current_definition.clone();
                plain::button(plain::text("Button Style Preview"))
                    .style(move |theme, status| definition.to_button_style(theme, status))
                    .on_press(Message::Noop)
                    .boxed()
            }
            ThemePaneEnum::Checkbox => {
                let definition = current_definition.clone();
                plain::checkbox(self.preview_on)
                    .label("Checkbox Style Preview")
                    .on_toggle(Message::PreviewSwitched)
                    .style(move |theme, status| definition.to_checkbox_style(theme, status))
                    .boxed()
            }
            ThemePaneEnum::TextInput => {
                let definition = current_definition.clone();
                plain::text_input("Type to search...", &self.preview_value)
                    .on_input(Message::ComboboxSelected)
                    .style(move |theme, status| definition.to_text_input_style(theme, status))
                    .boxed()
            }
            ThemePaneEnum::TextEditor => {
                let definition = current_definition.clone();
                plain::text_editor(&self.text_editor_preview_content)
                    .placeholder("Text editor style preview")
                    .on_action(Message::PreviewTyped)
                    .height(180.0)
                    .width(260.0)
                    .padding(10)
                    .style(move |theme, status| definition.to_text_editor_style(theme, status))
                    .boxed()
            }
            ThemePaneEnum::Menu => {
                let menu_style = current_definition.to_menu_style(theme);
                let outer_style = container::Style {
                    text_color: Some(menu_style.text_color),
                    background: Some(menu_style.background),
                    border: menu_style.border,
                    shadow: menu_style.shadow,
                    snap: false,
                };
                let selected_text_color = menu_style.selected_text_color;
                let selected_background = menu_style.selected_background;
                plain::container(
                    plain::column![
                        plain::container(plain::text("Menu Item 1"))
                            .padding(8)
                            .width(Length::Fill),
                        plain::container(plain::text("Selected Item").color(selected_text_color))
                            .padding(8)
                            .width(Length::Fill)
                            .style(move |_| container::Style {
                                text_color: Some(selected_text_color),
                                background: Some(selected_background),
                                ..Default::default()
                            }),
                        plain::container(plain::text("Menu Item 3"))
                            .padding(8)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                )
                .width(Length::Fixed(220.0))
                .style(move |_| outer_style)
                .boxed()
            }
            ThemePaneEnum::Picklist => {
                let definition = current_definition.clone();
                let options = vec![
                    "Option 1".to_string(),
                    "Option 2".to_string(),
                    "Option 3".to_string(),
                ];
                let selected = options
                    .iter()
                    .find(|option| **option == self.preview_value)
                    .cloned();
                plain::pick_list(
                    selected,
                    options,
                    ToString::to_string,
                )
                .on_select(Message::ComboboxSelected)
                    .placeholder("Choose an option...")
                    .style(move |theme, status| definition.to_pick_list_style(theme, status))
                    .menu_style(move |theme| current_definition.to_menu_style(theme))
                    .boxed()
            }
            ThemePaneEnum::Slider => {
                let definition = current_definition.clone();
                plain::slider(0.0..=100.0, self.preview_number, Message::PreviewMoved)
                    .style(move |theme, status| definition.to_slider_style(theme, status))
                    .boxed()
            }
            ThemePaneEnum::Progressbar => {
                let definition = current_definition.clone();
                plain::progress_bar(0.0..=100.0, 62.0)
                    .style(move |theme| definition.to_progress_bar_style(theme))
                    .boxed()
            }
            ThemePaneEnum::Radio => {
                let definition = current_definition.clone();
                let one = |label, value: bool| {
                    let definition = definition.clone();
                    plain::radio(label, value, Some(self.preview_on), Message::PreviewSwitched)
                        .style(move |theme, status| definition.to_radio_style(theme, status))
                };
                plain::column![one("This one", true), one("Or this one", false)].spacing(8).boxed()
            }
            ThemePaneEnum::Rule => {
                let rule_style = current_definition.to_rule_style(theme);
                plain::column![
                    plain::text("Rule Preview").size(16),
                    plain::rule::horizontal(2).style(move |_| rule_style),
                ]
                .spacing(10)
                .boxed()
            }
            ThemePaneEnum::Container => {
                let preview_style = current_definition.to_container_style(theme);
                plain::container(
                    plain::column![
                        plain::text("Preview").size(16),
                        plain::text("This is how your custom style looks!")
                            .size(14)
                            .center(),
                        plain::text("Lorem ipsum dolor sit amet, consectetur adipiscing elit.")
                            .size(12)
                            .center(),
                        plain::row![
                            plain::text("Sample text").size(12),
                            Space::new().width(Length::Fill).height(Length::Fixed(1.0)),
                            plain::text("More text").size(12),
                        ]
                    ]
                    .spacing(5)
                    .padding(15),
                )
                .center_x(Length::Fill)
                .style(move |_| preview_style)
                .boxed()
            }
            ThemePaneEnum::Toggler => {
                let definition = current_definition.clone();
                plain::toggler(self.preview_on)
                    .on_toggle(Message::PreviewSwitched)
                    .label("Toggler Style Preview")
                    .style(move |theme, status| definition.to_toggler_style(theme, status))
                    .boxed()
            }
            ThemePaneEnum::Combobox => {
                let input_definition = current_definition.clone();
                let menu_definition = current_definition.clone();
                plain::combo_box(
                    &self.combobox_state,
                    "Type to search...",
                    if self.preview_value.is_empty() {
                        None
                    } else {
                        Some(&self.preview_value)
                    },
                    Message::ComboboxSelected,
                )
                .input_style(move |theme, status| {
                    input_definition.to_combo_box_input_style(theme, status)
                })
                .menu_style(move |theme| menu_definition.to_combo_box_menu_style(theme))
                .boxed()
            }
            ThemePaneEnum::Panegrid => {
                let [pane_style, title_style] = [(); 2].map(|()| current_definition.clone());
                plain::PaneGrid::new(&self.preview_panes, move |_, name, _| {
                    let [pane_style, title_style] = [pane_style.clone(), title_style.clone()];
                    let title = plain::pane_grid::TitleBar::new(plain::text(*name))
                        .padding(8)
                        .style(move |theme| title_style.to_pane_title_style(theme));
                    plain::pane_grid::Content::new(
                        plain::container(plain::text("Drag the title, or the space between.").size(12))
                            .padding(8),
                    )
                    .title_bar(title)
                    .style(move |theme| pane_style.to_pane_style(theme))
                })
                .height(260)
                .spacing(8)
                .on_resize(8, Message::PreviewResized)
                .on_drag(Message::PreviewDragged)
                .style(move |theme| current_definition.to_pane_grid_style(theme))
                .boxed()
            }
            ThemePaneEnum::Collapsible => widgets::collapsible::collapsible(
                "Press to fold",
                plain::text("What is inside").boxed(),
            )
            .expanded(true)
            .width(260)
            .style(move |theme, _| current_definition.to_collapsible_style(theme))
            .boxed(),
            ThemePaneEnum::Popover => widgets::popover::popover(
                plain::button("Open the popover"),
                plain::text("What is inside"),
            )
            .open(self.preview_open)
            .on_toggle(Message::PreviewOpened)
            .style(move |theme| current_definition.to_popover_style(theme))
            .boxed(),
            ThemePaneEnum::MenuWidget => {
                use widgets::menu::{item, submenu};

                let more = submenu(plain::text("More"), vec![item(plain::text("Nested"))]);
                let items = vec![
                    item(plain::text("Copy")),
                    item(plain::text("Paste")),
                    item(plain::text("Not now")).enabled(false),
                    more,
                ];
                widgets::menu::menu(plain::text("Open the menu"), items)
                    .on_toggle(|_| Message::Noop)
                    .style(move |theme| current_definition.to_menu_widget_style(theme))
                    .boxed()
            }
            ThemePaneEnum::Layer => plain::row![
                plain::button("Open the layer").on_press(Message::PreviewOpened(true)),
                widgets::layer::layer(plain::text("What is inside"))
                    .open(self.preview_open)
                    .title("Layer")
                    .close_button(true)
                    .backdrop(0.5)
                    .on_dismiss(Message::PreviewOpened(false))
                    .style(move |theme| current_definition.to_layer_style(theme)),
            ]
            .boxed(),
            ThemePaneEnum::Toast => {
                use widgets::toast::{Variant, toast, toasts};

                let all = [
                    (Variant::Info, "Something to know"),
                    (Variant::Success, "Saved"),
                    (Variant::Danger, "Not saved"),
                ];
                let shown = all.into_iter().enumerate().filter(|_| self.preview_open);
                let shown = shown
                    .map(|(at, (variant, label))| toast(at as u64, plain::text(label)).variant(variant));
                let label = if self.preview_open { "Hide the toasts" } else { "Show toasts" };
                plain::row![
                    plain::button(label).on_press(Message::PreviewOpened(!self.preview_open)),
                    toasts(shown.collect::<Vec<_>>())
                        .style(move |theme, variant| current_definition.to_toast_style(theme, variant)),
                ]
                .boxed()
            }
            _ => {
                let preview_style = Self::preview_swatch_style(&current_definition, theme);
                plain::container(plain::text("Preview"))
                    .center_x(Length::Fixed(220.0))
                    .padding(15)
                    .style(move |_| preview_style)
                    .boxed()
            }
        };

        let code_view = {
            // Generate code based on selected widget type
            let (code_element, code_string): (Element<'_, Message>, String) =
                match self.selected_view {
                    ThemePaneEnum::Button
                    | ThemePaneEnum::Container
                    | ThemePaneEnum::Checkbox
                    | ThemePaneEnum::TextEditor
                    | ThemePaneEnum::TextInput
                    | ThemePaneEnum::Menu
                    | ThemePaneEnum::Picklist
                    | ThemePaneEnum::Slider
                    | ThemePaneEnum::Progressbar
                    | ThemePaneEnum::Radio
                    | ThemePaneEnum::Toggler
                    | ThemePaneEnum::Combobox
                    | ThemePaneEnum::Panegrid
                    | ThemePaneEnum::Collapsible
                    | ThemePaneEnum::Popover
                    | ThemePaneEnum::MenuWidget
                    | ThemePaneEnum::Layer
                    | ThemePaneEnum::Toast
                    | ThemePaneEnum::Rule => {
                        let code_string = self.style_code_content.text();
                        let settings = TsSettings {
                            text: Arc::<str>::from(code_string.as_str()),
                        };
                        let element: Element<'_, Message> = text_editor(&self.style_code_content)
                            .highlight_with::<TreeSitterIcedHighlighter>(
                                settings,
                                ui::code,
                            )
                            .on_action(Message::Edit)
                            .height(Length::Fill)
                            .style(text_editor::code)
                            .font(ui::CODE)
                            .size(ui::BODY)
                            .boxed();
                        (element, code_string)
                    }
                    _ => {
                        let element = container(text("Not Ready")).boxed();
                        let code_str = "Code Generation not prepared".to_string();
                        (element, code_str)
                    }
                };

            column![
                note("Code"),
                internal_overlay(
                    code_element,
                    hint(
                        button(icon::copy())
                            .style(button::text)
                            .on_press(Message::CopyCode(code_string)),
                        "Copy the code",
                    )
                    .position(tooltip::Position::Left),
                )
            ]
            .spacing(6)
            .height(Length::Fill)
        };

        row![
            scroll_y(settings).width(Length::Fixed(400.0)).height(Length::Fill),
            column![
                note("Preview, in the project's theme"),
                in_project_theme(
                    theme,
                    container(preview_content).center_x(Length::Fill).padding(20).boxed(),
                ),
                code_view,
            ]
            .height(Length::Fill)
            .spacing(6),
        ]
        .spacing(16)
        .boxed()
    }

    fn current_style_definition(&self) -> SavedStyleDefinition {
        SavedStyleDefinition {
            name: self.style_name.clone(),
            widget_type: self.selected_view,
            text_color: self.text_color,
            text_color_source: self.text_color_source.clone(),
            background_color: self.background_color,
            background_color_source: self.background_color_source.clone(),
            border_color: self.border_color,
            border_color_source: self.border_color_source.clone(),
            border_width: self.border_width,
            border_radius_top_left: self.border_radius_top_left,
            border_radius_top_right: self.border_radius_top_right,
            border_radius_bottom_right: self.border_radius_bottom_right,
            border_radius_bottom_left: self.border_radius_bottom_left,
            shadow_enabled: self.shadow_enabled,
            shadow_color: self.shadow_color,
            shadow_color_source: self.shadow_color_source.clone(),
            shadow_offset_x: self.shadow_offset_x,
            shadow_offset_y: self.shadow_offset_y,
            shadow_blur_radius: self.shadow_blur_radius,
            snap: self.snap,
            rule_fill_mode: self.rule_fill_mode.clone(),
            icon_color: self.icon_color,
            icon_color_source: self.icon_color_source.clone(),
            placeholder_color: self.placeholder_color,
            placeholder_color_source: self.placeholder_color_source.clone(),
            selection_color: self.selection_color,
            selection_color_source: self.selection_color_source.clone(),
            selected_text_color: self.selected_text_color,
            selected_text_color_source: self.selected_text_color_source.clone(),
            selected_background_color: self.selected_background_color,
            selected_background_color_source: self.selected_background_color_source.clone(),
            status_hovered: self.status_hovered_override.clone(),
            status_pressed: self.status_pressed_override.clone(),
            status_disabled: self.status_disabled_override.clone(),
            status_focused: self.status_focused_override.clone(),
        }
    }

    fn preview_swatch_style(definition: &SavedStyleDefinition, theme: &Theme) -> container::Style {
        match definition.widget_type {
            ThemePaneEnum::Container => definition.to_container_style(theme),
            ThemePaneEnum::Button => {
                let button_style = definition.to_button_style(theme, button::Status::Active);
                container::Style {
                    text_color: Some(button_style.text_color),
                    background: button_style.background,
                    border: button_style.border,
                    shadow: button_style.shadow,
                    snap: button_style.snap,
                }
            }
            ThemePaneEnum::Checkbox => {
                let checkbox_style = definition
                    .to_checkbox_style(theme, checkbox::Status::Active { is_checked: true });
                container::Style {
                    text_color: checkbox_style.text_color,
                    background: Some(checkbox_style.background),
                    border: checkbox_style.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::TextInput => {
                let style = definition.to_text_input_style(theme, text_input::Status::Active);
                container::Style {
                    text_color: Some(style.value),
                    background: Some(style.background),
                    border: style.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::TextEditor => {
                let style = definition.to_text_editor_style(theme, text_editor::Status::Active);
                container::Style {
                    text_color: Some(style.value),
                    background: Some(style.background),
                    border: style.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::Menu => {
                let style = definition.to_menu_style(theme);
                container::Style {
                    text_color: Some(style.text_color),
                    background: Some(style.background),
                    border: style.border,
                    shadow: style.shadow,
                    snap: false,
                }
            }
            ThemePaneEnum::Picklist => {
                let style = definition.to_pick_list_style(theme, pick_list::Status::Active);
                container::Style {
                    text_color: Some(style.text_color),
                    background: Some(style.background),
                    border: style.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::Slider => {
                let style = definition.to_slider_style(theme, slider::Status::Active);
                container::Style {
                    text_color: None,
                    background: Some(style.rail.backgrounds.0),
                    border: style.rail.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::Progressbar => {
                let style = definition.to_progress_bar_style(theme);
                container::Style {
                    text_color: None,
                    background: Some(style.bar),
                    border: style.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::Radio => {
                let style =
                    definition.to_radio_style(theme, radio::Status::Active { is_selected: true });
                container::Style {
                    text_color: style.text_color,
                    background: Some(style.background),
                    border: Border {
                        color: style.border_color,
                        width: style.border_width,
                        radius: iced::border::Radius::from(999.0),
                    },
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::Rule => {
                let rule_style = definition.to_rule_style(theme);
                container::Style {
                    text_color: None,
                    background: Some(Background::Color(rule_style.color)),
                    border: Border {
                        color: rule_style.color,
                        width: 1.0,
                        radius: rule_style.radius,
                    },
                    shadow: Shadow::default(),
                    snap: rule_style.snap,
                }
            }
            ThemePaneEnum::Toggler => {
                let style = definition
                    .to_toggler_style(theme, toggler::Status::Active { is_toggled: true });
                container::Style {
                    text_color: style.text_color,
                    background: Some(style.background),
                    border: Border {
                        color: style.background_border_color,
                        width: style.background_border_width,
                        radius: style.border_radius.unwrap_or_else(|| 0.0.into()),
                    },
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            ThemePaneEnum::Combobox => {
                let style = definition.to_combo_box_input_style(theme, text_input::Status::Active);
                container::Style {
                    text_color: Some(style.value),
                    background: Some(style.background),
                    border: style.border,
                    shadow: Shadow::default(),
                    snap: false,
                }
            }
            _ => container::Style { snap: false, ..definition.to_container_style(theme) },
        }
    }

    fn _create_current_combobox_input_style(&self, theme: &Theme) -> text_input::Style {
        let background_color = if let Some(ref source) = self.background_color_source {
            evaluate_theme_expression(theme, source).unwrap_or(self.background_color)
        } else {
            self.background_color
        };
        let border_color = if let Some(ref source) = self.border_color_source {
            evaluate_theme_expression(theme, source).unwrap_or(self.border_color)
        } else {
            self.border_color
        };
        // See the note in `style_enum.rs`: the input no longer draws its own
        // icon, so this colour has nowhere to go in `text_input::Style`.
        let _icon_color = if let Some(ref source) = self.icon_color_source {
            evaluate_theme_expression(theme, source).unwrap_or(self.icon_color)
        } else {
            self.icon_color
        };
        let placeholder_color = if let Some(ref source) = self.placeholder_color_source {
            evaluate_theme_expression(theme, source).unwrap_or(self.placeholder_color)
        } else {
            self.placeholder_color
        };
        let text_color = if let Some(ref source) = self.text_color_source {
            evaluate_theme_expression(theme, source).unwrap_or(self.text_color)
        } else {
            self.text_color
        };
        let selection_color = if let Some(ref source) = self.selection_color_source {
            evaluate_theme_expression(theme, source).unwrap_or(self.selection_color)
        } else {
            self.selection_color
        };

        text_input::Style {
            background: Background::Color(background_color),
            border: Border {
                color: border_color,
                width: self.border_width,
                radius: iced::border::Radius {
                    top_left: self.border_radius_top_left,
                    top_right: self.border_radius_top_right,
                    bottom_right: self.border_radius_bottom_right,
                    bottom_left: self.border_radius_bottom_left,
                },
            },
            placeholder: placeholder_color,
            value: text_color,
            selection: selection_color,
        }
    }

    fn reset_style_editor(&mut self, view: ThemePaneEnum) {
        let palette = self.theme.palette();
        self.style_name = String::new();
        self.text_color = palette.background.base.text;
        self.text_color_source = None;
        self.background_color = palette.background.base.color;
        self.background_color_source = None;
        self.border_color = palette.background.strong.color;
        self.border_color_source = None;
        self.border_width = 0.0;
        self.border_radius_top_left = 0.0;
        self.border_radius_top_right = 0.0;
        self.border_radius_bottom_right = 0.0;
        self.border_radius_bottom_left = 0.0;
        self.shadow_enabled = false;
        self.shadow_color = palette.background.weak.color;
        self.shadow_color_source = None;
        self.shadow_offset_x = 0.0;
        self.shadow_offset_y = 0.0;
        self.shadow_blur_radius = 0.0;
        self.snap = true;
        self.rule_fill_mode = RuleFillMode::Full;
        self.icon_color = palette.primary.base.text;
        self.icon_color_source = None;
        self.placeholder_color = palette.background.weak.text;
        self.placeholder_color_source = None;
        self.selection_color = palette.primary.weak.color;
        self.selection_color_source = None;
        self.selected_text_color = palette.primary.base.text;
        self.selected_text_color_source = None;
        self.selected_background_color = palette.primary.base.color;
        self.selected_background_color_source = None;

        match view {
            ThemePaneEnum::Container => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 0.0;
                self.border_radius_top_left = 0.0;
                self.border_radius_top_right = 0.0;
                self.border_radius_bottom_right = 0.0;
                self.border_radius_bottom_left = 0.0;
                self.shadow_enabled = false;
                self.shadow_color = palette.background.weak.color;
                self.shadow_color_source = Some("palette.background.weak.color".to_string());
                self.shadow_offset_x = 0.0;
                self.shadow_offset_y = 0.0;
                self.shadow_blur_radius = 0.0;
                self.snap = true;
            }
            ThemePaneEnum::Button => {
                // Using primary button colors as a default
                self.text_color = palette.primary.base.text;
                self.text_color_source = Some("palette.primary.base.text".to_string());
                self.background_color = palette.primary.base.color;
                self.background_color_source = Some("palette.primary.base.color".to_string());
                self.border_color = palette.primary.strong.color;
                self.border_color_source = Some("palette.primary.strong.color".to_string());
                self.border_width = 1.0;
                // Buttons in iced typically have a single radius value
                let radius = 4.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.shadow_enabled = true;
                self.shadow_color = palette.background.weak.color;
                self.shadow_color_source = Some("palette.background.weak.color".to_string());
                self.shadow_offset_x = 0.0;
                self.shadow_offset_y = 2.0; // A subtle shadow is a nice default
                self.shadow_blur_radius = 4.0;
                self.snap = true;
            }
            ThemePaneEnum::Checkbox => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.icon_color = palette.primary.base.text;
                self.icon_color_source = Some("palette.primary.base.text".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 2.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.shadow_enabled = false;
                self.shadow_color = palette.background.weak.color;
                self.shadow_color_source = Some("palette.background.weak.color".to_string());
                self.shadow_offset_x = 0.0;
                self.shadow_offset_y = 0.0;
                self.shadow_blur_radius = 0.0;
                self.snap = true;
            }
            ThemePaneEnum::TextInput => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.icon_color = palette.background.weak.text;
                self.icon_color_source = Some("palette.background.weak.text".to_string());
                self.placeholder_color = palette.background.weak.text;
                self.placeholder_color_source = Some("palette.background.weak.text".to_string());
                self.selection_color = palette.primary.weak.color;
                self.selection_color_source = Some("palette.primary.weak.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 4.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.snap = false;
            }
            ThemePaneEnum::TextEditor => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.placeholder_color = palette.background.weak.text;
                self.placeholder_color_source = Some("palette.background.weak.text".to_string());
                self.selection_color = palette.primary.weak.color;
                self.selection_color_source = Some("palette.primary.weak.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 4.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.snap = false;
            }
            ThemePaneEnum::Menu => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 4.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.selected_text_color = palette.primary.base.text;
                self.selected_text_color_source = Some("palette.primary.base.text".to_string());
                self.selected_background_color = palette.primary.base.color;
                self.selected_background_color_source =
                    Some("palette.primary.base.color".to_string());
                self.shadow_enabled = true;
                self.shadow_color = palette.background.strong.color;
                self.shadow_color_source = Some("palette.background.strong.color".to_string());
                self.shadow_offset_x = 0.0;
                self.shadow_offset_y = 2.0;
                self.shadow_blur_radius = 8.0;
                self.snap = false;
            }
            ThemePaneEnum::Picklist => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.icon_color = palette.background.weak.text;
                self.icon_color_source = Some("palette.background.weak.text".to_string());
                self.placeholder_color = palette.background.weak.text;
                self.placeholder_color_source = Some("palette.background.weak.text".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 4.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.selected_text_color_source = Some("palette.primary.base.text".to_string());
                self.selected_background_color_source =
                    Some("palette.primary.base.color".to_string());
                self.shadow_enabled = true;
                self.shadow_color = palette.background.strong.color;
                self.shadow_color_source = Some("palette.background.strong.color".to_string());
                self.shadow_offset_y = 2.0;
                self.shadow_blur_radius = 8.0;
                self.snap = false;
            }
            ThemePaneEnum::Slider => {
                self.text_color = palette.primary.base.color;
                self.text_color_source = Some("palette.primary.base.color".to_string());
                self.background_color = palette.background.weak.color;
                self.background_color_source = Some("palette.background.weak.color".to_string());
                self.icon_color = palette.primary.base.color;
                self.icon_color_source = Some("palette.primary.base.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 2.0;
                let radius = 8.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.snap = false;
            }
            ThemePaneEnum::Progressbar => {
                self.text_color = palette.primary.base.color;
                self.text_color_source = Some("palette.primary.base.color".to_string());
                self.background_color = palette.background.weak.color;
                self.background_color_source = Some("palette.background.weak.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 6.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.snap = false;
            }
            ThemePaneEnum::Radio => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.icon_color = palette.primary.base.color;
                self.icon_color_source = Some("palette.primary.base.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 12.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.snap = false;
            }
            ThemePaneEnum::Toggler => {
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.weak.color;
                self.background_color_source = Some("palette.background.weak.color".to_string());
                self.icon_color = palette.primary.base.color;
                self.icon_color_source = Some("palette.primary.base.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 12.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.snap = false;
            }
            ThemePaneEnum::Combobox => {
                // text_input value color
                self.text_color = palette.background.base.text;
                self.text_color_source = Some("palette.background.base.text".to_string());
                self.background_color = palette.background.base.color;
                self.background_color_source = Some("palette.background.base.color".to_string());
                self.icon_color = palette.background.weak.text;
                self.icon_color_source = Some("palette.background.weak.text".to_string());
                self.placeholder_color = palette.background.weak.text;
                self.placeholder_color_source = Some("palette.background.weak.text".to_string());
                self.selection_color = palette.primary.weak.color;
                self.selection_color_source = Some("palette.primary.weak.color".to_string());
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                let radius = 4.0;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                // menu style defaults
                self.selected_text_color = palette.primary.base.text;
                self.selected_text_color_source = Some("palette.primary.base.text".to_string());
                self.selected_background_color = palette.primary.base.color;
                self.selected_background_color_source =
                    Some("palette.primary.base.color".to_string());
                self.shadow_enabled = true;
                self.shadow_color = palette.background.strong.color;
                self.shadow_color_source = Some("palette.background.strong.color".to_string());
                self.shadow_offset_x = 0.0;
                self.shadow_offset_y = 2.0;
                self.shadow_blur_radius = 8.0;
                self.snap = false;
            }
            ThemePaneEnum::Rule => {
                self.border_color = palette.background.strong.color;
                self.border_color_source = Some("palette.background.strong.color".to_string());
                self.border_width = 1.0;
                self.border_radius_top_left = 0.0;
                self.border_radius_top_right = 0.0;
                self.border_radius_bottom_right = 0.0;
                self.border_radius_bottom_left = 0.0;
                self.rule_fill_mode = RuleFillMode::Full;
                self.snap = true;
            }
            pane if more::page(pane).is_some() => {
                for (slot, path) in more::starts_with(pane) {
                    let (color, source) = match slot {
                        Slot::Text => (&mut self.text_color, &mut self.text_color_source),
                        Slot::Background => {
                            (&mut self.background_color, &mut self.background_color_source)
                        }
                        Slot::Icon => (&mut self.icon_color, &mut self.icon_color_source),
                        Slot::Selection => {
                            (&mut self.selection_color, &mut self.selection_color_source)
                        }
                        Slot::PickedText => {
                            (&mut self.selected_text_color, &mut self.selected_text_color_source)
                        }
                        Slot::PickedBackground => (
                            &mut self.selected_background_color,
                            &mut self.selected_background_color_source,
                        ),
                    };
                    *color = evaluate_theme_expression(&self.theme, path).unwrap_or(*color);
                    *source = Some(path.to_string());
                }
                let (line, width, radius) = match pane {
                    ThemePaneEnum::Panegrid => ("palette.background.strong.color", 1.0, 4.0),
                    ThemePaneEnum::Collapsible => ("palette.background.strong.color", 0.0, 4.0),
                    _ => ("palette.background.strong.color", 1.0, 0.0),
                };
                self.border_color =
                    evaluate_theme_expression(&self.theme, line).unwrap_or(self.border_color);
                self.border_color_source = Some(line.to_string());
                self.border_width = width;
                self.border_radius_top_left = radius;
                self.border_radius_top_right = radius;
                self.border_radius_bottom_right = radius;
                self.border_radius_bottom_left = radius;
                self.shadow_enabled =
                    !matches!(pane, ThemePaneEnum::Panegrid | ThemePaneEnum::Collapsible);
                self.shadow_color = Color { a: 0.35, ..Color::BLACK };
                self.shadow_offset_y = 4.0;
                self.shadow_blur_radius = 16.0;
                self.snap = false;
            }
            _ => {}
        }
        self.editing_status = EditingStatus::Active;
        self.status_hovered_override = None;
        self.status_pressed_override = None;
        self.status_disabled_override = None;
        self.status_focused_override = None;
    }

    /// View to see all colors of a theme
    pub fn show_theme_colors<'a>(&'a self, theme: &'a Theme) -> Element<'a, Message> {
        let palette = theme.palette();
        let seed = theme.seed();
        let line = palette.background.strong.color;
        let heading = palette.background.base.text;

        let group = |name: &'a str, swatches: Vec<(&'a str, Color, Color)>| {
            let swatches = swatches.into_iter().map(|(name, color, on)| {
                plain::container(plain::column![
                    plain::text(name).size(ui::BODY),
                    plain::text(color_to_hex(color)).size(ui::SMALL).font(ui::CODE),
                ])
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_: &Theme| container::Style {
                    text_color: Some(on),
                    background: Some(color.into()),
                    border: Border { color: line, width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                })
                .boxed()
            });
            plain::column![
                plain::text(name).size(ui::BODY).color(heading),
                plain::Row::with_children(swatches).spacing(8),
            ]
            .spacing(6)
            .boxed()
        };
        let shades = |name, base: Pair, weak: Pair, strong: Pair| {
            group(
                name,
                vec![
                    ("Base", base.color, base.text),
                    ("Weak", weak.color, weak.text),
                    ("Strong", strong.color, strong.text),
                ],
            )
        };

        let back = palette.background;
        let groups = plain::Column::with_children([
            group(
                "What the theme is made of",
                vec![
                    ("Background", seed.background, seed.text),
                    ("Text", seed.text, seed.background),
                    ("Primary", seed.primary, palette.primary.base.text),
                    ("Success", seed.success, palette.success.base.text),
                    ("Warning", seed.warning, palette.warning.base.text),
                    ("Danger", seed.danger, palette.danger.base.text),
                ],
            ),
            group(
                "Background",
                vec![
                    ("Base", back.base.color, back.base.text),
                    ("Weakest", back.weakest.color, back.weakest.text),
                    ("Weaker", back.weaker.color, back.weaker.text),
                    ("Weak", back.weak.color, back.weak.text),
                    ("Neutral", back.neutral.color, back.neutral.text),
                    ("Strong", back.strong.color, back.strong.text),
                    ("Stronger", back.stronger.color, back.stronger.text),
                    ("Strongest", back.strongest.color, back.strongest.text),
                ],
            ),
            shades("Primary", palette.primary.base, palette.primary.weak, palette.primary.strong),
            shades(
                "Secondary",
                palette.secondary.base,
                palette.secondary.weak,
                palette.secondary.strong,
            ),
            shades("Success", palette.success.base, palette.success.weak, palette.success.strong),
            shades("Warning", palette.warning.base, palette.warning.weak, palette.warning.strong),
            shades("Danger", palette.danger.base, palette.danger.weak, palette.danger.strong),
        ]);

        column![
            note("The project's theme, which is picked under Settings."),
            in_project_theme(
                theme,
                plain::scrollable(plain::container(groups.spacing(16)).padding(20))
                    .width(Length::Fill)
                    .boxed(),
            ),
        ]
        .spacing(6)
        .boxed()
    }

    pub fn styles(&self) -> &BTreeMap<ThemePaneEnum, BTreeMap<String, SavedStyleDefinition>> {
        &self.styles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_themes_includes_text_editor_style_bucket() {
        let themes = CustomThemes::new(&Theme::Light);

        assert!(themes.styles().contains_key(&ThemePaneEnum::TextEditor));
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    ChangeView(ThemePaneEnum),
    Edit(text_editor::Action),
    CopyCode(String),

    /// Opens or closes the picker for the colour slot with the given label.
    ToggleColorPicker(String, bool),

    // Generic Style properties
    UpdateTextColor {
        color: Color,
        source: Option<String>,
    },
    UpdateBorderColor {
        color: Color,
        source: Option<String>,
    },
    UpdateBorderWidth(f32),
    UpdateBorderRadiusTopLeft(f32),
    UpdateBorderRadiusTopRight(f32),
    UpdateBorderRadiusBottomRight(f32),
    UpdateBorderRadiusBottomLeft(f32),
    UpdateBackgroundColor {
        color: Color,
        source: Option<String>,
    },
    UpdateShadowEnabled(bool),
    UpdateShadowColor {
        color: Color,
        source: Option<String>,
    },
    UpdateShadowOffsetX(f32),
    UpdateShadowOffsetY(f32),
    UpdateShadowBlurRadius(f32),
    UpdateSnap(bool),
    UpdateRuleFillMode(RuleFillMode),
    UpdateIconColor {
        color: Color,
        source: Option<String>,
    },
    UpdatePlaceholderColor {
        color: Color,
        source: Option<String>,
    },
    UpdateSelectionColor {
        color: Color,
        source: Option<String>,
    },
    UpdateSelectedTextColor {
        color: Color,
        source: Option<String>,
    },
    UpdateSelectedBackgroundColor {
        color: Color,
        source: Option<String>,
    },

    // Style management
    UpdateStyleName(String),
    SaveStyle,
    SelectStyle(String),
    ResetToDefault,

    // Per-status style editing
    SetEditingStatus(EditingStatus),
    ResetStatusOverride(EditingStatus),
    UpdateStatusColor {
        status: EditingStatus,
        field: StatusColorField,
        color: Color,
        source: Option<String>,
    },

    // Messages to handle widget previews
    Noop,
    ComboboxSelected(String),
    PreviewSwitched(bool),
    PreviewMoved(f32),
    PreviewOpened(bool),
    PreviewTyped(text_editor::Action),
    PreviewResized(plain::pane_grid::ResizeEvent),
    PreviewDragged(plain::pane_grid::DragEvent),
}

