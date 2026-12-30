use iced::Widget as _;
use iced::advanced::graphics::core::length::Bounds;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    Pin, button, checkbox, column, combo_box, container, float, grid, image, markdown, mouse_area,
    pick_list, progress_bar, radio, responsive, row, rule, scrollable, sensor, slider, space,
    stack, svg, table, text, text_editor, text_input, themer, toggler, tooltip, vertical_slider,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Task, Theme, font};
use iced_split::{horizontal_split, vertical_split};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

use crate::action_system::node_kinds::ActionValue;
use crate::action_system::state_ref::{
    date_picker_open_state_key, overlay_open_state_key, view_reference_selection_state_key,
    view_selection_state_key,
};
use crate::data_structures::properties::messages::PropertyChange;
use crate::data_structures::types::type_implementations::*;
use crate::data_structures::types::types::*;
use crate::data_structures::widget_hierarchy::WidgetHierarchy;
use crate::design_system::moonveil;
use crate::enum_builder::TypeSystem;
use crate::preview_runtime::interpreter;
use crate::views::theme_and_stylefn_builder::{CustomThemes, ThemePaneEnum};
use widgets::collapsible::{self as collapsible_widget, CollapsibleGroup};
use widgets::date_picker as date_picker_widget;

#[derive(Debug, Clone)]
pub enum Message {
    // Widget Operations
    PropertyChanged(WidgetId, PropertyChange, Option<Uuid>),

    // Interactive widget messages
    TextEditorAction(WidgetId, text_editor::Action, Option<Uuid>),
    TextInputChanged(WidgetId, String, Option<Uuid>),
    Submitted(WidgetId, Option<Uuid>),
    TextPasted(WidgetId, String, Option<Uuid>),
    CheckboxToggled(WidgetId, bool, Option<Uuid>),
    RadioSelected(WidgetId, usize, Option<Uuid>),
    SliderChanged(WidgetId, f32, Option<Uuid>),
    SplitChanged(WidgetId, f32, Option<Uuid>),
    SensorShown(WidgetId, f32, f32, Option<Uuid>),
    SensorResized(WidgetId, f32, f32, Option<Uuid>),
    SensorHidden(WidgetId, Option<Uuid>),
    TogglerToggled(WidgetId, bool, Option<Uuid>),
    PickListSelected(WidgetId, String, Option<Uuid>),
    OverlayToggled(WidgetId, bool, Option<Uuid>),
    DatePickerOpenRequested(WidgetId, Option<Uuid>),
    DatePickerChanged(WidgetId, date_picker_widget::DateSelection, Option<Uuid>),
    DatePickerChangedWithTime(
        WidgetId,
        date_picker_widget::DateSelection,
        date_picker_widget::TimeSelection,
        Option<Uuid>,
    ),
    DatePickerClosed(WidgetId, Option<Uuid>),
    ComboBoxOnInput(WidgetId, String, Option<Uuid>),
    ComboBoxOnOptionHovered(WidgetId, String, Option<Uuid>),
    ComboBoxOnClose(WidgetId, Option<Uuid>),
    ComboBoxOnOpen(WidgetId, Option<Uuid>),
    /// Emitted when a NavigateToView action node fires during preview.
    NavigatedToView(Uuid),
    /// Button pressed — checked against action graph before defaulting to Noop.
    ButtonPressed(WidgetId, Option<Uuid>),
    Noop,
}

/// Folds an optional upper bound into a [`Length`].
///
/// iced master removed `max_width` / `max_height` from the widgets and made an
/// upper bound part of the length itself, as `Length::Bounded`. `None` leaves
/// the sizing strategy exactly as it was.
fn bound_max(length: Length, max: Option<f32>) -> Length {
    match max {
        Some(max) => length.max(max),
        None => length,
    }
}

/// Places an icon beside an input.
///
/// iced master removed `text_input`'s built-in icon along with
/// `text_input::Icon`, so the builder composes one instead: the Lucide glyph
/// in a row with the input, on the side the project asked for. It sits outside
/// the input's border rather than inside it, which is the one visible
/// difference from the widget iced used to draw.
/// Composes an input's icon beside it.
///
/// `style` is the input's own style, whose icon colour iced master has nowhere
/// to put — `text_input::Style` lost its `icon` field along with the built-in
/// input icon, so it is applied here instead. The colour is resolved in the
/// style closure rather than up front, so it tracks the live theme the same
/// way the generated code does.
fn with_input_icon<'a>(
    input: Element<'a, Message>,
    enabled: bool,
    family: &str,
    name: &str,
    size: f32,
    spacing: f32,
    side: TextInputIconSide,
    style: Option<crate::styles::style_enum::SavedStyleDefinition>,
) -> Element<'a, Message> {
    if !enabled {
        return input;
    }

    let mut icon = crate::icon::by_name(family, name);

    if size > 0.0 {
        icon = icon.size(size);
    }

    icon = icon.style(move |theme: &Theme| iced::widget::text::Style {
        color: Some(match &style {
            Some(definition) => definition.resolved_icon_color(theme),
            // iced 0.14's own default for the field it removed.
            None => theme.palette().background.weak.text,
        }),
        selection: None,
    });

    let row = match side {
        TextInputIconSide::Left => row![icon, input],
        TextInputIconSide::Right => row![input, icon],
    };

    row.spacing(spacing).align_y(Alignment::Center).boxed()
}

fn custom_style_definition(
    custom_themes: &CustomThemes,
    pane: ThemePaneEnum,
    style_name: &str,
) -> Option<crate::styles::style_enum::SavedStyleDefinition> {
    custom_themes
        .styles()
        .get(&pane)
        .and_then(|styles| styles.get(style_name))
        .cloned()
}

fn resolve_container_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    style_name: &str,
) -> Option<container::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Container, style_name)
    {
        return Some(style_definition.to_container_style(theme));
    }

    ContainerStyleType::get(style_name).map(|style| match style {
        ContainerStyleType::Transparent => container::transparent(theme),
        ContainerStyleType::Background => {
            container::background(theme.palette().background.base.color)
        }
        ContainerStyleType::RoundedBox => container::rounded_box(theme),
        ContainerStyleType::BorderedBox => container::bordered_box(theme),
        ContainerStyleType::Dark => container::dark(theme),
        ContainerStyleType::Primary => container::primary(theme),
        ContainerStyleType::Secondary => container::secondary(theme),
        ContainerStyleType::Success => container::success(theme),
        ContainerStyleType::Danger => container::danger(theme),
        ContainerStyleType::Warning => container::warning(theme),
    })
}

fn resolve_button_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: button::Status,
    style_name: &str,
) -> Option<button::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Button, style_name)
    {
        return Some(style_definition.to_button_style(theme, status));
    }

    ButtonStyleType::get(style_name).map(|style| match style {
        ButtonStyleType::Primary => button::primary(theme, status),
        ButtonStyleType::Secondary => button::secondary(theme, status),
        ButtonStyleType::Success => button::success(theme, status),
        ButtonStyleType::Danger => button::danger(theme, status),
        ButtonStyleType::Text => button::text(theme, status),
        ButtonStyleType::Background => button::background(theme, status),
        ButtonStyleType::Subtle => button::subtle(theme, status),
    })
}

/// The style a widget is drawn in: its section's or its own, or the alternate
/// one while its condition holds.
fn style_in_use(
    look: &crate::design_system::resolve::Look,
    widget: &Widget,
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
) -> Option<String> {
    should_use_alternate_style(widget, current_view_id, all_views)
        .then(|| widget.properties.active_style_name.clone())
        .flatten()
        .or_else(|| look.style.clone())
}

fn resolve_checkbox_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: checkbox::Status,
    style_name: &str,
) -> Option<checkbox::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Checkbox, style_name)
    {
        return Some(style_definition.to_checkbox_style(theme, status));
    }

    match style_name {
        "Primary" => Some(checkbox::primary(theme, status)),
        "Secondary" => Some(checkbox::secondary(theme, status)),
        "Success" => Some(checkbox::success(theme, status)),
        "Danger" => Some(checkbox::danger(theme, status)),
        _ => None,
    }
}

fn resolve_radio_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: radio::Status,
    style_name: &str,
) -> Option<radio::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Radio, style_name)
    {
        return Some(style_definition.to_radio_style(theme, status));
    }

    match style_name {
        "Default" => Some(radio::default(theme, status)),
        _ => None,
    }
}

fn resolve_slider_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: slider::Status,
    style_name: &str,
) -> Option<slider::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Slider, style_name)
    {
        return Some(style_definition.to_slider_style(theme, status));
    }

    match style_name {
        "Default" => Some(slider::default(theme, status)),
        _ => None,
    }
}

fn resolve_progress_bar_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    style_name: &str,
) -> Option<progress_bar::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Progressbar, style_name)
    {
        return Some(style_definition.to_progress_bar_style(theme));
    }

    match style_name {
        "Primary" => Some(progress_bar::primary(theme)),
        "Secondary" => Some(progress_bar::secondary(theme)),
        "Success" => Some(progress_bar::success(theme)),
        "Warning" => Some(progress_bar::warning(theme)),
        "Danger" => Some(progress_bar::danger(theme)),
        _ => None,
    }
}

fn resolve_toggler_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: toggler::Status,
    style_name: &str,
) -> Option<toggler::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Toggler, style_name)
    {
        return Some(style_definition.to_toggler_style(theme, status));
    }

    match style_name {
        "Default" => Some(toggler::default(theme, status)),
        _ => None,
    }
}

fn resolve_pick_list_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: pick_list::Status,
    style_name: &str,
) -> Option<pick_list::Style> {
    if let Some(style_definition) =
        custom_style_definition(custom_themes, ThemePaneEnum::Picklist, style_name)
    {
        return Some(style_definition.to_pick_list_style(theme, status));
    }

    match style_name {
        "Default" => Some(pick_list::default(theme, status)),
        _ => None,
    }
}

fn resolve_text_editor_style(
    custom_themes: &CustomThemes,
    theme: &Theme,
    status: text_editor::Status,
    style_name: &str,
) -> Option<text_editor::Style> {
    custom_style_definition(custom_themes, ThemePaneEnum::TextEditor, style_name)
        .map(|style_definition| style_definition.to_text_editor_style(theme, status))
}

fn resolve_collapsible_style(
    theme: &Theme,
    status: collapsible_widget::Status,
    style_name: &str,
) -> Option<collapsible_widget::Style> {
    match style_name {
        "Default" => Some(collapsible_widget::default(theme, status)),
        "Primary" => Some(collapsible_widget::primary(theme, status)),
        "Success" => Some(collapsible_widget::success(theme, status)),
        "Danger" => Some(collapsible_widget::danger(theme, status)),
        "Warning" => Some(collapsible_widget::warning(theme, status)),
        crate::controls::MATERIAL_STYLE => {
            Some(widgets::m3::collapsible::material(theme, status))
        }
        _ => None,
    }
}

fn should_use_alternate_style(
    widget: &Widget,
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
) -> bool {
    if widget.properties.active_style_name.is_none() {
        return false;
    }

    match widget.properties.style_condition_field.as_deref() {
        None => true,
        Some(field) if field.trim().is_empty() => false,
        Some(field) => {
            let Some(expected) = widget
                .properties
                .style_condition_value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                return false;
            };

            style_condition_matches(current_view_id, all_views, field.trim(), expected)
        }
    }
}

fn selected_widget_style_name<'a>(
    widget: &'a Widget,
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
) -> Option<&'a str> {
    let base_style_name = widget.properties.custom_style_name.as_deref();

    if should_use_alternate_style(widget, current_view_id, all_views) {
        widget
            .properties
            .active_style_name
            .as_deref()
            .or(base_style_name)
    } else {
        base_style_name
    }
}

fn overlay_is_open(
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
    widget_id: WidgetId,
) -> bool {
    let Some(view_id) = current_view_id else {
        return false;
    };
    let Some(view) = all_views.get(&view_id) else {
        return false;
    };

    let key = overlay_open_state_key(view_id, widget_id);
    if let Some(ActionValue::Bool(is_open)) = view.custom_state_values.get(&key) {
        return *is_open;
    }

    view.hierarchy
        .get_widget_by_id(widget_id)
        .map(|widget| widget.properties.overlay_initially_open)
        .unwrap_or(false)
}

fn date_picker_is_open(
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
    widget_id: WidgetId,
) -> bool {
    let Some(view_id) = current_view_id else {
        return false;
    };
    let Some(view) = all_views.get(&view_id) else {
        return false;
    };

    let key = date_picker_open_state_key(view_id, widget_id);
    if let Some(ActionValue::Bool(is_open)) = view.custom_state_values.get(&key) {
        return *is_open;
    }

    view.hierarchy
        .get_widget_by_id(widget_id)
        .map(|widget| widget.properties.date_picker_initially_open)
        .unwrap_or(false)
}

fn parse_date_picker_date(raw: &str) -> Option<date_picker_widget::Date> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        date_picker_widget::Date::parse_from_str(trimmed, "%Y-%m-%d").ok()
    }
}

fn date_picker_selection(widget: &Widget) -> date_picker_widget::DateSelection {
    let props = &widget.properties;
    match props.date_picker_mode {
        DatePickerSelectionMode::Single => date_picker_widget::DateSelection::Single(
            parse_date_picker_date(&props.date_picker_initial_single_date),
        ),
        DatePickerSelectionMode::Range => date_picker_widget::DateSelection::Range {
            start: parse_date_picker_date(&props.date_picker_initial_range_start),
            end: parse_date_picker_date(&props.date_picker_initial_range_end),
        },
    }
}

fn date_picker_time(widget: &Widget) -> date_picker_widget::TimeSelection {
    let props = &widget.properties;
    date_picker_widget::TimeSelection::new(
        props.date_picker_initial_hour,
        props.date_picker_initial_minute,
    )
}

fn format_date_picker_time(time: date_picker_widget::TimeSelection) -> String {
    let is_pm = time.hour >= 12;
    let hour = match time.hour % 12 {
        0 => 12,
        value => value,
    };
    format!(
        "{:02}:{:02} {}",
        hour,
        time.minute,
        if is_pm { "PM" } else { "AM" }
    )
}

fn format_date_picker_button_label(
    selection: &date_picker_widget::DateSelection,
    time: date_picker_widget::TimeSelection,
    placeholder: &str,
    show_time: bool,
) -> String {
    let append_time = |base: String| {
        if show_time {
            format!("{} {}", base, format_date_picker_time(time))
        } else {
            base
        }
    };

    match selection {
        date_picker_widget::DateSelection::Single(Some(date)) => {
            append_time(date.format("%m/%d/%Y").to_string())
        }
        date_picker_widget::DateSelection::Range {
            start: Some(start),
            end: Some(end),
        } => append_time(format!(
            "{} -> {}",
            start.format("%m/%d/%Y"),
            end.format("%m/%d/%Y")
        )),
        date_picker_widget::DateSelection::Range {
            start: Some(start),
            end: None,
        } => append_time(format!("{} -> ...", start.format("%m/%d/%Y"))),
        _ => placeholder.to_string(),
    }
}

fn apply_date_picker_selection(widget: &mut Widget, selection: &date_picker_widget::DateSelection) {
    match selection {
        date_picker_widget::DateSelection::Single(date) => {
            widget.properties.date_picker_mode = DatePickerSelectionMode::Single;
            widget.properties.date_picker_initial_single_date = date
                .map(|value| value.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            widget.properties.date_picker_initial_range_start.clear();
            widget.properties.date_picker_initial_range_end.clear();
        }
        date_picker_widget::DateSelection::Range { start, end } => {
            widget.properties.date_picker_mode = DatePickerSelectionMode::Range;
            widget.properties.date_picker_initial_single_date.clear();
            widget.properties.date_picker_initial_range_start = start
                .map(|value| value.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            widget.properties.date_picker_initial_range_end = end
                .map(|value| value.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
        }
    }
}

fn apply_date_picker_time(widget: &mut Widget, time: date_picker_widget::TimeSelection) {
    widget.properties.date_picker_initial_hour = time.hour.min(23);
    widget.properties.date_picker_initial_minute = time.minute.min(59);
}

fn style_condition_matches(
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
    field_name: &str,
    expected: &str,
) -> bool {
    let Some(view_id) = current_view_id else {
        return false;
    };
    let Some(view) = all_views.get(&view_id) else {
        return false;
    };

    if let Some(custom_field) = view
        .custom_state
        .iter()
        .find(|field| field.name == field_name)
    {
        if let Some(value) = view.custom_state_values.get(&custom_field.id) {
            return action_value_matches_expected(value, expected);
        }
    }

    let selection_key = view_selection_state_key(view_id, field_name);
    view.custom_state_values
        .get(&selection_key)
        .is_some_and(|value| action_value_matches_expected(value, expected))
}

fn action_value_matches_expected(value: &ActionValue, expected: &str) -> bool {
    let expected = expected.trim();
    let expected_unquoted = expected
        .strip_prefix('"')
        .and_then(|trimmed| trimmed.strip_suffix('"'))
        .unwrap_or(expected);

    match value {
        ActionValue::Bool(flag) => {
            (*flag && expected.eq_ignore_ascii_case("true"))
                || (!*flag && expected.eq_ignore_ascii_case("false"))
        }
        ActionValue::Number(number) => expected
            .parse::<f64>()
            .map(|parsed| (*number - parsed).abs() < 0.000_001)
            .unwrap_or(false),
        ActionValue::String(text) => {
            text == expected_unquoted || expected.ends_with(&format!("::{}", text))
        }
        ActionValue::EnumVariant { type_name, variant } => {
            expected == variant || expected == format!("{type_name}::{variant}")
        }
    }
}

pub fn update(
    flows: &[crate::action_system::flow::AppFlow],
    all_views: &mut BTreeMap<Uuid, AppView>,
    type_system: &mut TypeSystem,
    message: Message,
) -> Task<Message> {
    match message {
        Message::PropertyChanged(id, change, view_id) => {
            if let Some(view_id) = view_id {
                if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy
                        .apply_property_change(id, change.clone(), type_system);

                    match view.hierarchy.get_widget_by_id(id) {
                        Some(widget) => {
                            if widget.widget_type == WidgetType::Space {
                                match change {
                                    PropertyChange::Orientation(Orientation::Horizontal) => {
                                        view.hierarchy.apply_property_change(
                                            id,
                                            PropertyChange::Width(Length::Fill),
                                            type_system,
                                        );
                                        view.hierarchy.apply_property_change(
                                            id,
                                            PropertyChange::Height(Length::Shrink),
                                            type_system,
                                        );
                                    }
                                    PropertyChange::Orientation(Orientation::Vertical) => {
                                        view.hierarchy.apply_property_change(
                                            id,
                                            PropertyChange::Width(Length::Shrink),
                                            type_system,
                                        );
                                        view.hierarchy.apply_property_change(
                                            id,
                                            PropertyChange::Height(Length::Fill),
                                            type_system,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        Message::TextEditorAction(id, action, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = action.is_edit() && has_action_graph(flows, view_id, id, "on_edit");

                if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::TextEditorContent(action.clone()),
                        type_system,
                    );
                }

                if has_graph {
                    let text = all_views
                        .get(&view_id)
                        .and_then(|view| view.hierarchy.get_widget_by_id(id))
                        .map(|widget| widget.properties.text_editor_content.text())
                        .unwrap_or_default();
                    let mut payload = HashMap::new();
                    payload.insert("text".to_string(), ActionValue::String(text));
                    if let Some(nav) = interpreter::execute_event(
                        flows, all_views, view_id, id, "on_edit", payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                }
            }
        }

        Message::TextInputChanged(id, value, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_input");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("text".to_string(), ActionValue::String(value));
                    if let Some(nav) = interpreter::execute_event(
                        flows, all_views, view_id, id, "on_input", payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::TextInputValue(value),
                        type_system,
                    );
                }
            }
        }

        Message::Submitted(id, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_submit");
                if has_graph {
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_submit",
                        HashMap::new(),
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else {
                    println!("{:?}, text_input submitted.", id);
                }
            }
        }

        Message::TextPasted(id, value, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_paste");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("text".to_string(), ActionValue::String(value));
                    if let Some(nav) = interpreter::execute_event(
                        flows, all_views, view_id, id, "on_paste", payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::TextInputValue(value),
                        type_system,
                    );
                }
            }
        }

        Message::CheckboxToggled(id, checked, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_toggle");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("checked".to_string(), ActionValue::Bool(checked));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_toggle",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::CheckboxChecked(checked),
                        type_system,
                    );
                }
            }
        }

        Message::RadioSelected(id, index, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_select");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("selected".to_string(), ActionValue::Number(index as f64));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_select",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::RadioSelectedIndex(index),
                        type_system,
                    );
                }
            }
        }

        Message::SliderChanged(id, value, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_change");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("value".to_string(), ActionValue::Number(value as f64));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_change",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::SliderValue(value),
                        type_system,
                    );
                }
            }
        }

        Message::SplitChanged(id, value, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_change");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("value".to_string(), ActionValue::Number(value as f64));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_change",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::SplitAt(value),
                        type_system,
                    );
                }
            }
        }

        Message::SensorShown(id, width, height, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_show");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("width".to_string(), ActionValue::Number(width as f64));
                    payload.insert("height".to_string(), ActionValue::Number(height as f64));
                    if let Some(nav) = interpreter::execute_event(
                        flows, all_views, view_id, id, "on_show", payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                }
            }
        }

        Message::SensorResized(id, width, height, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_resize");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("width".to_string(), ActionValue::Number(width as f64));
                    payload.insert("height".to_string(), ActionValue::Number(height as f64));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_resize",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                }
            }
        }

        Message::SensorHidden(id, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_hide");
                if has_graph {
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_hide",
                        HashMap::new(),
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                }
            }
        }

        Message::TogglerToggled(id, active, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_toggle");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("checked".to_string(), ActionValue::Bool(active));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_toggle",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::TogglerActive(active),
                        type_system,
                    );
                }
            }
        }

        Message::PickListSelected(id, value, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_select");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("selected".to_string(), ActionValue::String(value));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_select",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                } else if let Some(view) = all_views.get_mut(&view_id) {
                    view.hierarchy.apply_property_change(
                        id,
                        PropertyChange::PickListSelected(Some(value)),
                        type_system,
                    );
                }
            }
        }

        Message::OverlayToggled(id, is_open, view_id) => {
            if let Some(view_id) = view_id {
                if let Some(view) = all_views.get_mut(&view_id) {
                    let key = overlay_open_state_key(view_id, id);
                    view.custom_state_values
                        .insert(key, ActionValue::Bool(is_open));
                }

                let has_graph = has_action_graph(flows, view_id, id, "on_toggle");
                if has_graph {
                    let mut payload = HashMap::new();
                    payload.insert("checked".to_string(), ActionValue::Bool(is_open));
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_toggle",
                        payload,
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                }
            }
        }

        Message::DatePickerOpenRequested(id, view_id) => {
            if let Some(view_id) = view_id
                && let Some(view) = all_views.get_mut(&view_id)
            {
                let key = date_picker_open_state_key(view_id, id);
                view.custom_state_values
                    .insert(key, ActionValue::Bool(true));
            }
        }

        Message::DatePickerChanged(id, selection, view_id) => {
            if let Some(view_id) = view_id
                && let Some(view) = all_views.get_mut(&view_id)
                && let Some(widget) = view.hierarchy.get_widget_by_id_mut(id)
            {
                apply_date_picker_selection(widget, &selection);
            }
        }

        Message::DatePickerChangedWithTime(id, selection, time, view_id) => {
            if let Some(view_id) = view_id
                && let Some(view) = all_views.get_mut(&view_id)
                && let Some(widget) = view.hierarchy.get_widget_by_id_mut(id)
            {
                apply_date_picker_selection(widget, &selection);
                apply_date_picker_time(widget, time);
            }
        }

        Message::DatePickerClosed(id, view_id) => {
            if let Some(view_id) = view_id
                && let Some(view) = all_views.get_mut(&view_id)
            {
                let key = date_picker_open_state_key(view_id, id);
                view.custom_state_values
                    .insert(key, ActionValue::Bool(false));
            }
        }

        Message::ComboBoxOnInput(id, value, view_id) => {
            if let Some(view_id) = view_id {
                if let Some(view) = all_views.get_mut(&view_id) {
                    let props = &view.hierarchy.get_widget_by_id(id).unwrap().properties;
                    if props.combobox_use_on_input {
                        println!("combobox {:?} input text: {}", id, value);
                    }
                }
            }
        }
        Message::ComboBoxOnOpen(id, view_id) => {
            if let Some(view_id) = view_id {
                if let Some(view) = all_views.get_mut(&view_id) {
                    let props = &view.hierarchy.get_widget_by_id(id).unwrap().properties;
                    if props.combobox_use_on_open {
                        println!("combobox {:?} opened!", id);
                    }
                }
            }
        }
        Message::ComboBoxOnClose(id, view_id) => {
            if let Some(view_id) = view_id {
                if let Some(view) = all_views.get_mut(&view_id) {
                    let props = &view.hierarchy.get_widget_by_id(id).unwrap().properties;
                    if props.combobox_use_on_close {
                        println!("combobox {:?} closed!", id);
                    }
                }
            }
        }
        Message::ComboBoxOnOptionHovered(id, options, view_id) => {
            if let Some(view_id) = view_id {
                if let Some(view) = all_views.get_mut(&view_id) {
                    let props = &view.hierarchy.get_widget_by_id(id).unwrap().properties;
                    if props.combobox_use_on_option_hovered {
                        println!("combobox option hovered: {:?}", options);
                    }
                }
            }
        }
        Message::ButtonPressed(id, view_id) => {
            if let Some(view_id) = view_id {
                let has_graph = has_action_graph(flows, view_id, id, "on_press");
                if has_graph {
                    if let Some(nav) = interpreter::execute_event(
                        flows,
                        all_views,
                        view_id,
                        id,
                        "on_press",
                        HashMap::new(),
                    ) {
                        return Task::done(Message::NavigatedToView(nav));
                    }
                }
                // No action graph or no nav result — nothing to do for on_press
            }
        }

        Message::NavigatedToView(_) => {
            // Handled upstream in main.rs — should not reach here
        }

        Message::Noop => {
            // Do nothing - for preview-only interactions
        }
    }

    Task::none()
}

/// Returns true if any app-level flow targets the widget+event in the given view.
fn has_action_graph(
    flows: &[crate::action_system::flow::AppFlow],
    view_id: Uuid,
    widget_id: WidgetId,
    event_name: &str,
) -> bool {
    use crate::action_system::flow::FlowTrigger;
    flows.iter().any(|f| {
        if !f.enabled {
            return false;
        }
        if let FlowTrigger::WidgetEvent { rows } = &f.trigger {
            rows.iter()
                .any(|r| r.event_type == event_name && r.target == Some((view_id, widget_id.0)))
        } else {
            false
        }
    })
}

pub fn view<'a>(
    hierarchy: &'a WidgetHierarchy,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let widget_preview = build_widget_preview(
        hierarchy,
        hierarchy.root(),
        theme,
        custom_themes,
        highlight_selected,
        all_views,
        current_view_id,
        type_system,
    );

    widget_preview

    /*
    let preview_scoped = themer(
        Some(theme.clone()),

        container(widget_preview)
            .width(Length::Fill)
            .height(Length::Fill)
            // Any style closures here will now see the scoped theme
            .style(|theme: &Theme| container::Style {
                background: Some(Background::Color(theme.seed().background)),
                border: Border {
                    color: theme.palette().background.strong.color,
                    width: 2.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }),
    );
    // Optional: set default text color / background for this scope:
     .text_color(|th| th.seed().text)
    .background(|th| Background::Color(th.seed().background));

    theme.palette().secondary.base.text;

    column![
        row![
            tooltip(
                text("Preview Layout").size(20),
                text("This represents your app's main content container")
                    .size(12)
                    .color(Color::from_rgb(0.6, 0.6, 0.6))
                    .center(),
                tooltip::Position::Right
            ),
        ]
        .align_y(Alignment::Center)
        .padding(
            Padding {
                top: 5.0,
                right: 10.0,
                bottom: 0.0,
                left: 10.0,
            }
        )
        .spacing(20),

        rule::horizontal(5),
        space::horizontal().height(10),

        container(preview_scoped)
        .padding(5)
        .style(|theme: &Theme| container::Style {
                background: Some(Background::Color(theme.palette().background.weak.color)),
                ..Default::default()
            }),
    ]
    .spacing(10)
    .padding(10)
    .into() */
}

fn build_widget_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let is_selected = hierarchy.selected_ids().contains(&widget.id);

    let content = match widget.widget_type {
        WidgetType::Container => build_container_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Row => build_row_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Column => build_column_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Button => build_button_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Text => build_text_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::TextEditor => build_text_editor_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::TextInput => build_text_input_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Checkbox => build_checkbox_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Radio => build_radio_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Slider => build_slider_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::VerticalSlider => build_vertical_slider_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::ProgressBar => build_progress_bar_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Toggler => build_toggler_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::PickList => build_pick_list_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::DatePicker => build_date_picker_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Split => build_split_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Float => build_float_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Responsive => build_responsive_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Sensor => build_sensor_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Scrollable => build_scrollable_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Space => build_space_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Rule => build_rule_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Image => build_image_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Svg => build_svg_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Tooltip => build_tooltip_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::ComboBox => build_combo_box_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Markdown => build_markdown_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::MouseArea => build_mouse_area_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::QRCode => build_qr_code_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Stack => build_stack_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Collapsible => build_collapsible_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::CollapsibleGroup => build_collapsible_group_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Popover => build_popover_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Menu => build_menu_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Layer => build_layer_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Toast => build_toast_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Themer => build_themer_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Grid => build_grid_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Pin => build_pin_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Table => build_table_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::DataTable => build_data_table_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::ViewReference => build_view_reference_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        WidgetType::Icon => build_icon_preview(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
    };

    if is_selected && highlight_selected {
        content
            .explain(theme.palette().success.strong.color)
            .boxed()
    } else {
        content
    }
}

fn build_container_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let mut container = container(if widget.children.is_empty() {
        text("Empty Container").boxed()
    } else {
        build_widget_preview(
            hierarchy,
            &widget.children[0],
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    });
    let base_style_name = look.style;
    let alternate_style_name = props.active_style_name.as_deref();
    let use_alternate_style = should_use_alternate_style(widget, current_view_id, all_views);

    // Apply all container properties
    container = match props.container_sizing_mode {
        ContainerSizingMode::Manual => {
            // The same rules the generated code follows: a bound is part of the
            // length, and `Shrink` leaves the size to iced.
            let width = bound_max(look.width, look.max_width);
            let height = bound_max(look.height, props.max_height);
            let mut c = container;
            if width != Length::Shrink {
                c = c.width(width);
            }
            if height != Length::Shrink {
                c = c.height(height);
            }
            if !matches!(props.align_x, ContainerAlignX::Left) {
                c = c.align_x(props.align_x);
            }
            if !matches!(props.align_y, ContainerAlignY::Top) {
                c = c.align_y(props.align_y);
            }
            c
        }
        ContainerSizingMode::CenterX => {
            container.center_x(bound_max(props.container_center_length, look.max_width))
        }
        ContainerSizingMode::CenterY => {
            container.center_y(bound_max(props.container_center_length, props.max_height))
        }
        ContainerSizingMode::Center => container.center(props.container_center_length),
    };

    container = container.padding(look.padding);

    // NEW: Apply clip
    if props.clip {
        container = container.clip(true);
    }

    // NEW: Apply widget ID
    if let Some(ref id) = props.widget_id {
        if !id.is_empty() {
            container = container.id(id.clone());
        }
    }

    let moon = hierarchy.looks().moon();
    container = container.style(move |theme: &Theme| {
        if let Some(moon) = moon {
            return moonveil::container_style(moon, base_style_name.as_deref());
        }

        let selected_style_name = if use_alternate_style {
            alternate_style_name.or(base_style_name.as_deref())
        } else {
            base_style_name.as_deref()
        };

        if let Some(style_name) = selected_style_name {
            if let Some(style) = resolve_container_style(custom_themes, theme, style_name) {
                return style;
            }
        }
        // No style assigned — return default (no border, no background)
        container::Style::default()
    });

    container.boxed()
}

/// Every child of a widget, previewed, in order.
///
/// One place, because there was a version of this written out by hand that
/// bound the child and then previewed `children[0]` regardless — so a row drew
/// its first child once per child it had, and a pasted sibling looked like a
/// second copy of the original.
fn preview_children<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Vec<Element<'a, Message>> {
    widget
        .children
        .iter()
        .map(|child| {
            build_widget_preview(
                hierarchy,
                child,
                theme,
                custom_themes,
                highlight_selected,
                all_views,
                current_view_id,
                type_system,
            )
        })
        .collect()
}

fn build_row_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);

    if props.is_wrapping_row {
        // A wrapping row has to be built from a `Vec`, where a plain one is
        // pushed into — so the children are built inside each branch rather
        // than above both, which built every child of a plain row twice and
        // dropped one set.
        let children = preview_children(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        );

        let mut wrapping = row(children)
            .spacing(look.spacing)
            .padding(props.padding)
            .width(props.width)
            .height(props.height)
            .wrap();

        // Apply vertical spacing if set
        if props.match_horizontal_spacing {
            wrapping = wrapping.vertical_spacing(props.wrapping_vertical_spacing);
        }

        // Apply horizontal alignment
        wrapping = wrapping.align_x(props.wrapping_align_x);

        wrapping.boxed()
    } else {
        // Non-wrapping rows: Use the old working pattern
        let mut content = row![]
            .spacing(look.spacing)
            .padding(props.padding)
            .width(props.width)
            .height(props.height)
            .align_y(match look.align_items {
                Alignment::Start => Vertical::Top,
                Alignment::Center => Vertical::Center,
                Alignment::End => Vertical::Bottom,
            });

        if widget.children.is_empty() {
            content = content.push(text("Row Item 1").boxed());
            content = content.push(text("Row Item 2").boxed());
        } else {
            for child in &widget.children {
                content = content.push(build_widget_preview(
                    hierarchy,
                    child,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                ));
            }
        }

        if props.clip {
            content = content.clip(true);
        }

        content.boxed()
    }
}

fn build_column_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let mut content = column![]
        .spacing(look.spacing)
        .padding(props.padding)
        .width(props.width)
        .height(props.height)
        .align_x(match look.align_items {
            Alignment::Start => Horizontal::Left,
            Alignment::Center => Horizontal::Center,
            Alignment::End => Horizontal::Right,
        });

    if widget.children.is_empty() {
        content = content.push(text("Column Item 1").boxed());
        content = content.push(text("Column Item 2").boxed());
    } else {
        for child in preview_children(
            hierarchy,
            widget,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ) {
            content = content.push(child);
        }
    }

    content = content.width(bound_max(props.width, props.max_width));

    if props.clip {
        content = content.clip(true);
    }

    content.boxed()
}

fn build_button_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);

    // Use child element as button content when one is present,
    // otherwise fall back to the text_content property.
    let button_content: Element<_> = if widget.children.is_empty() {
        text(&props.text_content).size(look.text_size).boxed()
    } else {
        build_widget_preview(
            hierarchy,
            &widget.children[0],
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    };

    let mut btn = button(button_content);
    let base_style_name = look.style;
    let alternate_style_name = props.active_style_name.as_deref();
    let use_alternate_style = should_use_alternate_style(widget, current_view_id, all_views);

    if props.button_on_press_enabled {
        btn = btn.on_press(Message::ButtonPressed(widget.id, current_view_id));
    }

    if props.button_on_press_with_enabled {
        let wid = widget.id;
        btn = btn.on_press_with(move || Message::ButtonPressed(wid, current_view_id));
    }

    if props.button_on_press_maybe_enabled {
        btn = btn.on_press_maybe(Some(Message::ButtonPressed(widget.id, current_view_id)));
    }

    let moon = hierarchy.looks().moon();
    btn = btn.style(move |theme: &Theme, status: button::Status| {
        if let Some(moon) = moon {
            return moonveil::button_style(moon, status, base_style_name.as_deref());
        }

        let selected_style_name = if use_alternate_style {
            alternate_style_name.or(base_style_name.as_deref())
        } else {
            base_style_name.as_deref()
        };

        if let Some(style_name) = selected_style_name {
            if let Some(style) = resolve_button_style(custom_themes, theme, status, style_name) {
                return style;
            }
        }

        button::primary(theme, status)
    });

    // Apply layout properties
    btn = btn.width(look.width);
    btn = btn.height(props.height);

    // Apply padding
    if look.padding_mode == PaddingMode::Uniform {
        btn = btn.padding(look.padding.top);
    } else {
        btn = btn.padding(look.padding);
    }

    // Apply clip
    if props.clip {
        btn = btn.clip(true);
    }

    btn.boxed()
}

fn build_text_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let mut t = text(&props.text_content)
        .width(props.width)
        .height(props.height)
        .size(look.text_size)
        .font(Font {
            weight: look.weight.into(),
            ..match props.font {
                FontType::Default => Font::default(),
                FontType::Monospace => Font::MONOSPACE,
            }
        });

    let user_color = look.text_color; // Only set the color if a color has been set :D
    let style_name = look.style;
    let moon = hierarchy.looks().moon();
    t = t.style(move |theme: &Theme| match style_name.as_deref() {
        Some(_) if let Some(moon) = moon => moonveil::text_style(moon, style_name.as_deref()),
        Some("Primary") => text::primary(theme),
        Some("Secondary") => text::secondary(theme),
        Some("Success") => text::success(theme),
        Some("Warning") => text::warning(theme),
        Some("Danger") => text::danger(theme),
        // Nothing chosen: take the color of whatever the text sits in.
        _ => text::Style {
            color: (user_color.a > 0.0).then_some(user_color),
            selection: None,
        },
    });
    t = t.line_height(props.line_height);
    t = t.wrapping(match props.wrap {
        text::Wrapping::None => text::Wrapping::None,
        text::Wrapping::Word => text::Wrapping::Word,
        text::Wrapping::Glyph => text::Wrapping::Glyph,
        text::Wrapping::WordOrGlyph => text::Wrapping::WordOrGlyph,
    });
    t = t.shaping(match props.shaping {
        text::Shaping::Basic => text::Shaping::Basic,
        text::Shaping::Advanced => text::Shaping::Advanced,
        text::Shaping::Auto => text::Shaping::Auto,
    });
    t = t.align_x(props.text_align_x).align_y(props.text_align_y);

    let _ = theme; // used via closure capture above
    t.boxed()
}

fn build_text_editor_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;

    let mut editor = text_editor(&props.text_editor_content)
        .placeholder(&props.text_editor_placeholder)
        .on_action(move |action| Message::TextEditorAction(widget.id, action, current_view_id))
        .height(props.height)
        .padding(props.text_editor_padding)
        .wrapping(props.text_editor_wrapping)
        .size(props.text_editor_size);

    if props.text_editor_font != FontType::Default {
        editor = editor.font(props.text_editor_font);
    }

    if props.text_editor_line_height != text::LineHeight::default() {
        editor = editor.line_height(props.text_editor_line_height);
    }

    if let Some(style_name) = props.custom_style_name.as_deref() {
        let style_name = style_name.to_string();
        editor = editor.style(move |theme, status| {
            resolve_text_editor_style(custom_themes, theme, status, &style_name)
                .unwrap_or_else(|| text_editor::default(theme, status))
        });
    }

    let mut wrapper = container(editor).width(props.width).height(props.height);

    wrapper = wrapper
        .width(bound_max(props.width, props.max_width))
        .height(bound_max(props.height, props.max_height));

    if props.clip {
        wrapper = wrapper.clip(true);
    }

    wrapper.boxed()
}

fn build_text_input_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let moon = hierarchy.looks().moon();

    // Create text_input with placeholder and value
    let mut input = text_input(&props.text_input_placeholder, &props.text_input_value);

    // Always add on_input in preview (using Noop since it's just preview)
    input = input.on_input(move |text| Message::TextInputChanged(widget.id, text, current_view_id));

    // Conditionally add on_submit
    if props.text_input_on_submit {
        input = input.on_submit(Message::Submitted(widget.id, current_view_id));
    }

    // Conditionally add on_paste
    if props.text_input_on_paste {
        input = input.on_paste(move |text| Message::TextPasted(widget.id, text, current_view_id));
    }

    // Apply secure mode
    if props.is_secure {
        input = input.secure(true);
    }

    // Apply size (font size)
    input = input.size(look.text_size);

    // Apply internal padding
    input = input.padding(look.padding);

    // Apply layout properties
    input = input.width(look.width);

    // Apply font if not default
    if props.text_input_font != FontType::Default {
        input = input.font(props.text_input_font.into());
    }

    // Apply line height if specified
    if props.text_input_line_height != text::LineHeight::default() {
        input = input.line_height(props.text_input_line_height);
    }

    // Apply alignment
    if props.text_input_alignment != ContainerAlignX::Left {
        input = input.align_x(props.text_input_alignment);
    }

    let style = look
        .style
        .as_deref()
        .filter(|_| moon.is_none())
        .and_then(|name| custom_style_definition(custom_themes, ThemePaneEnum::TextInput, name));

    if let Some(definition) = style.clone() {
        input =
            input.style(move |theme: &Theme, status| definition.to_text_input_style(theme, status));
    }

    if let Some(moon) = moon {
        let name = look.style.clone();
        input = input.style(move |_: &Theme, status| {
            moonveil::text_input_style(moon, status, name.as_deref())
        });
    }

    with_input_icon(
        input.boxed(),
        props.text_input_icon_enabled,
        &props.text_input_icon_family,
        &props.text_input_icon_name,
        props.text_input_icon_size,
        props.text_input_icon_spacing,
        props.text_input_icon_side,
        style,
    )
}

fn build_checkbox_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let moon = hierarchy.looks().moon();
    let mut cb = checkbox(props.checkbox_checked)
        .label(&props.checkbox_label)
        .size(props.checkbox_size)
        .spacing(props.checkbox_spacing)
        .text_size(look.text_size)
        .width(props.width)
        .on_toggle(move |_| {
            Message::CheckboxToggled(widget.id, !props.checkbox_checked, current_view_id)
        });

    if let Some(moon) = moon {
        cb = cb.style(move |_: &Theme, status| {
            moonveil::checkbox_style(moon, status, look.style.as_deref())
        });
    } else if let Some(style_name) = style_in_use(&look, widget, current_view_id, all_views) {
        cb = cb.style(move |theme: &Theme, status| {
            resolve_checkbox_style(custom_themes, theme, status, &style_name)
                .unwrap_or_else(|| checkbox::primary(theme, status))
        });
    }

    cb.boxed()
}

fn build_radio_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    if !props.radio_options.is_empty() {
        let style_name =
            selected_widget_style_name(widget, current_view_id, all_views).map(str::to_string);
        column(
            props
                .radio_options
                .iter()
                .enumerate()
                .map(|(i, option)| {
                    let mut radio_widget = radio(
                        option,
                        i,
                        Some(props.radio_selected_index),
                        move |selected_index| {
                            Message::RadioSelected(widget.id, selected_index, current_view_id)
                        },
                    );

                    radio_widget = radio_widget
                        .size(props.radio_size)
                        .spacing(props.radio_spacing);

                    if let Some(style_name) = style_name.clone() {
                        radio_widget = radio_widget.style(move |theme: &Theme, status| {
                            resolve_radio_style(custom_themes, theme, status, &style_name)
                                .unwrap_or_else(|| radio::default(theme, status))
                        });
                    }

                    radio_widget.boxed()
                })
                .collect::<Vec<Element<Message>>>(),
        )
        .boxed()
    } else {
        text("No radio options").boxed()
    }
}

fn build_slider_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let mut content = slider(
        props.slider_min..=props.slider_max,
        props.slider_value,
        move |value| Message::SliderChanged(widget.id, value, current_view_id),
    )
    .step(props.slider_step)
    .height(props.slider_height);

    if let Some(style_name) = selected_widget_style_name(widget, current_view_id, all_views) {
        let style_name = style_name.to_string();
        content = content.style(move |theme: &Theme, status| {
            resolve_slider_style(custom_themes, theme, status, &style_name)
                .unwrap_or_else(|| slider::default(theme, status))
        });
    }

    content.boxed()
}

fn build_vertical_slider_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let mut content = vertical_slider(
        props.slider_min..=props.slider_max,
        props.slider_value,
        move |value| Message::SliderChanged(widget.id, value, current_view_id),
    )
    .step(props.slider_step)
    .width(props.slider_width);

    if let Some(style_name) = selected_widget_style_name(widget, current_view_id, all_views) {
        let style_name = style_name.to_string();
        content = content.style(move |theme: &Theme, status| {
            resolve_slider_style(custom_themes, theme, status, &style_name)
                .unwrap_or_else(|| slider::default(theme, status))
        });
    }

    content.boxed()
}

fn build_progress_bar_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let mut content = progress_bar(
        props.progress_min..=props.progress_max,
        props.progress_value,
    )
    .length(props.progress_length)
    .girth(props.progress_girth);

    content = content.vertical(props.progress_vertical);

    if let Some(style_name) = selected_widget_style_name(widget, current_view_id, all_views) {
        let style_name = style_name.to_string();
        content = content.style(move |theme: &Theme| {
            resolve_progress_bar_style(custom_themes, theme, &style_name)
                .unwrap_or_else(|| progress_bar::primary(theme))
        });
    }

    content.boxed()
}

fn build_toggler_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let mut content = toggler(props.toggler_active)
        .on_toggle(move |_| {
            Message::TogglerToggled(widget.id, !props.toggler_active, current_view_id)
        })
        .label(&props.toggler_label)
        .size(props.toggler_size)
        .spacing(props.toggler_spacing)
        .width(props.width);

    if let Some(style_name) = selected_widget_style_name(widget, current_view_id, all_views) {
        let style_name = style_name.to_string();
        content = content.style(move |theme: &Theme, status| {
            resolve_toggler_style(custom_themes, theme, status, &style_name)
                .unwrap_or_else(|| toggler::default(theme, status))
        });
    }

    content.boxed()
}

fn build_pick_list_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let moon = hierarchy.looks().moon();
    let mut content = pick_list(
        props.picklist_selected.clone(),
        props.picklist_options.clone(),
        ToString::to_string,
    )
    .on_select(move |selected| Message::PickListSelected(widget.id, selected, current_view_id))
    .placeholder(&props.picklist_placeholder)
    .text_size(look.text_size)
    .padding(look.padding)
    .width(look.width);

    if let Some(moon) = moon {
        return content
            .style(move |_: &Theme, status| {
                moonveil::pick_list_style(moon, status, look.style.as_deref())
            })
            .menu_style(move |_: &Theme| moonveil::menu_style(moon))
            .boxed();
    }

    if let Some(style_name) = style_in_use(&look, widget, current_view_id, all_views) {
        content = content.style(move |theme: &Theme, status| {
            resolve_pick_list_style(custom_themes, theme, status, &style_name)
                .unwrap_or_else(|| pick_list::default(theme, status))
        });
    }

    if let Some(style_name) = &props.menu_style_name {
        if let Some(definition) =
            custom_style_definition(custom_themes, ThemePaneEnum::Menu, style_name)
        {
            content = content.menu_style(move |theme: &Theme| definition.to_menu_style(theme));
        }
    }

    content.boxed()
}

fn build_scrollable_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    // The child goes in as it is, as it does in the generated code: a
    // scrollable sizes its content, and a column in between would change how.
    let content = match widget.children.first() {
        Some(child) => build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        None => column((1..=10).map(|i| text(format!("Scrollable Item {i}")).boxed())).boxed(),
    };

    scrollable(content)
        .direction(props.scroll_dir)
        .anchor_x(props.anchor_x)
        .anchor_y(props.anchor_y)
        .width(props.width)
        .height(props.height)
        .boxed()
}

fn build_space_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let s = match props.orientation {
        Orientation::Horizontal => space::horizontal().width(props.width).height(props.height),
        Orientation::Vertical => space::vertical().width(props.width).height(props.height),
    };

    if props.show_widget_bounds {
        container(s)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.2, 0.6, 1.0, 0.18))),
                border: Border {
                    color: Color::from_rgb(0.2, 0.6, 1.0),
                    width: 1.0,
                    radius: 2.0.into(),
                },
                ..Default::default()
            })
            .boxed()
    } else {
        s.boxed()
    }
}

fn build_rule_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);
    let moon = hierarchy.looks().moon();
    let mut r = match props.orientation {
        Orientation::Horizontal => rule::horizontal(look.thickness),
        Orientation::Vertical => rule::vertical(look.thickness),
    };

    if let Some(moon) = moon {
        r = r.style(move |_: &Theme| moonveil::rule_style(moon, look.style.as_deref()));
    } else if let Some(style_name) = look.style.as_deref() {
        if let Some(definition) =
            custom_style_definition(custom_themes, ThemePaneEnum::Rule, style_name)
        {
            let style = definition.to_rule_style(theme);
            r = r.style(move |_: &Theme| style);
        } else if style_name == "Weak" {
            r = r.style(rule::weak);
        }
    }

    r.boxed()
}

fn build_image_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let el: Element<_> = if props.image_path.trim().is_empty() {
        // Placeholder box when no path provided
        container(text("🖼️ Image (no path)"))
            .width(props.width)
            .height(props.height)
            .style(|_| container::Style {
                border: Border {
                    color: Color::from_rgb(0.6, 0.6, 0.6),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                background: Some(Background::Color(Color::from_rgba(0.5, 0.5, 0.5, 0.05))),
                ..Default::default()
            })
            .boxed()
    } else {
        image(image::Handle::from_path(&props.image_path))
            .content_fit(props.image_fit.into())
            .width(props.width)
            .height(props.height)
            .boxed()
    };
    el
}

fn build_svg_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let el: Element<_> = if props.svg_path.trim().is_empty() {
        container(text("🧩 SVG (no path)"))
            .width(props.width)
            .height(props.height)
            .style(|_| container::Style {
                border: Border {
                    color: Color::from_rgb(0.6, 0.6, 0.6),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                background: Some(Background::Color(Color::from_rgba(0.5, 0.5, 0.5, 0.05))),
                ..Default::default()
            })
            .boxed()
    } else {
        svg(svg::Handle::from_path(&props.svg_path))
            .content_fit(props.svg_fit.into())
            .width(props.width)
            .height(props.height)
            .boxed()
    };
    el
}

fn build_tooltip_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    // child[0] = trigger (host), child[1] = popup content
    let host = {
        let element = widget
            .children
            .get(0)
            .map(|widget| {
                build_widget_preview(
                    hierarchy,
                    widget,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                )
            })
            .unwrap_or_else(|| text("Tooltip host").boxed());

        container(element)
            .padding(6)
            .style(|th: &Theme| container::Style {
                border: Border {
                    color: th.palette().primary.strong.color,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            })
    };

    let popup = {
        let element = widget
            .children
            .get(1)
            .map(|widget| {
                build_widget_preview(
                    hierarchy,
                    widget,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                )
            })
            .unwrap_or_else(|| text(&props.tooltip_text).size(14).boxed());

        container(element)
            .padding(6)
            .style(|th: &Theme| container::Style {
                background: Some(Background::Color(
                    th.palette().background.weak.color,
                )),
                border: Border {
                    color: th.palette().background.strong.color,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            })
    };

    // iced master's tooltip lost its own padding, which only ever added a
    // transparent margin around the popup; the gap absorbs it.
    tooltip(host, popup)
        .position(props.tooltip_position.into())
        .gap(6 + 8)
        .boxed()
}

fn build_combo_box_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let id = widget.id;
    let on_selected = move |selected| {
        Message::PropertyChanged(
            id,
            PropertyChange::ComboBoxSelected(Some(selected)),
            current_view_id,
        )
    };

    let mut cb = combo_box(
        &props.combobox_state,
        &props.combobox_placeholder,
        props.combobox_selected.as_ref(),
        on_selected,
    )
    .on_close(Message::ComboBoxOnClose(id, current_view_id))
    .on_input(move |search| Message::ComboBoxOnInput(id, search, current_view_id))
    .on_open(Message::ComboBoxOnOpen(id, current_view_id))
    .on_option_hovered(move |hovered| {
        Message::ComboBoxOnOptionHovered(id, hovered, current_view_id)
    })
    .width(props.width);

    let mut uses_split_styles = false;
    // Whichever style pane the input half ends up coming from is what colours
    // the composed icon.
    let mut icon_style = None;

    if let Some(style_name) = props.custom_style_name.as_deref() {
        if let Some(definition) =
            custom_style_definition(custom_themes, ThemePaneEnum::TextInput, style_name)
        {
            icon_style = Some(definition.clone());
            cb = cb.input_style(move |theme: &Theme, status| {
                definition.to_text_input_style(theme, status)
            });
            uses_split_styles = true;
        }
    }

    if let Some(style_name) = props.menu_style_name.as_deref() {
        if let Some(definition) =
            custom_style_definition(custom_themes, ThemePaneEnum::Menu, style_name)
        {
            cb = cb.menu_style(move |theme: &Theme| definition.to_menu_style(theme));
            uses_split_styles = true;
        }
    }

    if !uses_split_styles {
        if let Some(style_name) = props.custom_style_name.as_deref() {
            if let Some(definition) =
                custom_style_definition(custom_themes, ThemePaneEnum::Combobox, style_name)
            {
                icon_style = Some(definition.clone());

                let def_input = definition.clone();
                cb = cb.input_style(move |theme: &Theme, status| {
                    def_input.to_combo_box_input_style(theme, status)
                });
                let def_menu = definition.clone();
                cb = cb.menu_style(move |theme: &Theme| def_menu.to_combo_box_menu_style(theme));
            }
        }
    }

    with_input_icon(
        cb.boxed(),
        props.combobox_icon_enabled,
        &props.combobox_icon_family,
        &props.combobox_icon_name,
        props.combobox_icon_size,
        props.combobox_icon_spacing,
        props.combobox_icon_side,
        icon_style,
    )
}

fn build_markdown_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    markdown::view(
        &props.markdown_content,
        markdown::Settings::with_text_size(props.markdown_text_size),
        theme.clone(),
    )
    .map(|_| Message::Noop).boxed()
}

fn build_mouse_area_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;

    // Build the child content
    let content = if widget.children.is_empty() {
        // Show placeholder when no child exists
        container(text("Mouse Area Content"))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                border: Border {
                    color: Color::from_rgba(0.5, 0.5, 0.5, 0.3),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.05))),
                ..Default::default()
            })
            .boxed()
    } else {
        build_widget_preview(
            hierarchy,
            &widget.children[0],
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    };

    // Start building mouse_area with conditional handlers
    let mut area = mouse_area(content);

    // Conditionally add event handlers based on properties
    if props.mousearea_on_press {
        area = area.on_press(Message::Noop);
    }

    if props.mousearea_on_release {
        area = area.on_release(Message::Noop);
    }

    if props.mousearea_on_double_click {
        area = area.on_double_click(Message::Noop);
    }

    if props.mousearea_on_right_press {
        area = area.on_right_press(Message::Noop);
    }

    if props.mousearea_on_right_release {
        area = area.on_right_release(Message::Noop);
    }

    if props.mousearea_on_middle_press {
        area = area.on_middle_press(Message::Noop);
    }

    if props.mousearea_on_middle_release {
        area = area.on_middle_release(Message::Noop);
    }

    if props.mousearea_on_scroll {
        area = area.on_scroll(|_delta| Message::Noop);
    }

    if props.mousearea_on_enter {
        area = area.on_enter(Message::Noop);
    }

    if props.mousearea_on_move {
        area = area.on_move(|_point| Message::Noop);
    }

    if props.mousearea_on_exit {
        area = area.on_exit(Message::Noop);
    }

    // Set mouse interaction if specified
    if let Some(interaction) = props.mousearea_interaction {
        area = area.interaction(interaction.into());
    }

    // Apply common layout properties
    let mut element: Element<_> = area.boxed();

    if props.width != Length::Shrink {
        element = container(element).width(props.width).boxed();
    }
    if props.height != Length::Shrink {
        element = container(element).height(props.height).boxed();
    }

    element
}

fn build_qr_code_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    use iced::widget::qr_code;

    match &props.qrcode_data {
        Some(data) => qr_code::QRCode::new(data)
            .cell_size(props.qrcode_cell_size)
            .boxed(),
        _ => text("Invalid QR data").boxed(),
    }
}

fn build_stack_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let mut layers = Vec::new();

    if widget.children.is_empty() {
        layers.push(
            container(text("Stack Layer 1"))
                .width(Length::Fill)
                .height(Length::Fill)
                .center(Length::Fill)
                .boxed(),
        );
        layers.push(
            container(text("Stack Layer 2").color(Color::from_rgb(1.0, 0.0, 0.0)))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(20)
                .boxed(),
        );
    } else {
        for child in &widget.children {
            layers.push(build_widget_preview(
                hierarchy,
                child,
                theme,
                custom_themes,
                highlight_selected,
                all_views,
                current_view_id,
                type_system,
            ));
        }
    }

    // Stack defaults to Shrink in iced — only set width/height when NOT Fill,
    // matching codegen which skips Fill so the exported Stack is Shrink.
    let s = stack(layers);
    let s = if !matches!(props.width, Length::Fill) {
        s.width(props.width)
    } else {
        s
    };
    let s = if !matches!(props.height, Length::Fill) {
        s.height(props.height)
    } else {
        s
    };
    s.boxed()
}

fn build_collapsible_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let child_content: Element<'a, Message> = if let Some(child) = widget.children.get(0) {
        build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    } else {
        space::horizontal().height(Length::Shrink).boxed()
    };

    let mut collapsible = collapsible_widget::collapsible(&props.collapsible_title, child_content)
        .width(props.width)
        .height(props.height)
        .header_height(props.collapsible_header_height)
        .title_alignment(match props.align_x {
            ContainerAlignX::Left => Alignment::Start,
            ContainerAlignX::Center => Alignment::Center,
            ContainerAlignX::Right => Alignment::End,
        })
        .header_clickable(props.collapsible_header_clickable)
        .padding(props.padding)
        .expanded(props.collapsible_expanded)
        .text_size(props.text_size);

    if props.font != FontType::Default {
        collapsible = collapsible.font(Font::MONOSPACE);
    }

    if let Some(style_name) = selected_widget_style_name(widget, current_view_id, all_views) {
        let style_name = style_name.to_string();
        collapsible = collapsible.style(move |theme: &Theme, status| {
            resolve_collapsible_style(theme, status, &style_name)
                .unwrap_or_else(|| collapsible_widget::default(theme, status))
        });
    }

    collapsible.boxed()
}

fn build_collapsible_group_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let items: Vec<Element<'a, Message>> = widget
        .children
        .iter()
        .map(|child| {
            build_widget_preview(
                hierarchy,
                child,
                theme,
                custom_themes,
                highlight_selected,
                all_views,
                current_view_id,
                type_system,
            )
        })
        .collect();

    CollapsibleGroup::new(items)
        .width(props.width)
        .height(props.height)
        .spacing(props.spacing)
        .boxed()
}

fn build_date_picker_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let selection = date_picker_selection(widget);
    let time = date_picker_time(widget);
    let label = format_date_picker_button_label(
        &selection,
        time,
        &props.text_content,
        props.date_picker_show_time,
    );
    let base_style_name = props.custom_style_name.as_deref();
    let alternate_style_name = props.active_style_name.as_deref();
    let use_alternate_style = should_use_alternate_style(widget, current_view_id, all_views);

    let mut trigger =
        button(text(label)).on_press(Message::DatePickerOpenRequested(widget.id, current_view_id));

    trigger = trigger.style(move |theme: &Theme, status: button::Status| {
        let selected_style_name = if use_alternate_style {
            alternate_style_name.or(base_style_name)
        } else {
            base_style_name
        };

        if let Some(style_name) = selected_style_name {
            if let Some(style) = resolve_button_style(custom_themes, theme, status, style_name) {
                return style;
            }
        }

        button::primary(theme, status)
    });

    trigger = trigger.width(props.width);
    trigger = trigger.height(props.height);

    if props.padding_mode == PaddingMode::Uniform {
        trigger = trigger.padding(props.padding.top);
    } else {
        trigger = trigger.padding(props.padding);
    }

    if props.clip {
        trigger = trigger.clip(true);
    }

    let is_open = date_picker_is_open(current_view_id, all_views, widget.id);
    let picker: Element<'a, Message> = if props.date_picker_show_time {
        date_picker_widget::date_picker(is_open, selection)
            .show_time()
            .initial_time(time)
            .on_change_with_time(move |selection, time| {
                Message::DatePickerChangedWithTime(widget.id, selection, time, current_view_id)
            })
            .on_close(move || Message::DatePickerClosed(widget.id, current_view_id))
            .boxed()
    } else {
        date_picker_widget::date_picker(is_open, selection)
            .on_change(move |selection| {
                Message::DatePickerChanged(widget.id, selection, current_view_id)
            })
            .on_close(move || Message::DatePickerClosed(widget.id, current_view_id))
            .boxed()
    };

    stack![trigger, picker].boxed()
}

fn build_split_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;

    let start: Element<'a, Message> = if let Some(child) = widget.children.get(0) {
        build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    } else {
        container(text("Start Pane"))
            .center(Length::Fill)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    };

    let end: Element<'a, Message> = if let Some(child) = widget.children.get(1) {
        build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    } else {
        container(text("End Pane"))
            .center(Length::Fill)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    };

    let split = match props.orientation {
        Orientation::Vertical => vertical_split(start, end, props.split_at, move |value| {
            Message::SplitChanged(widget.id, value, current_view_id)
        }),
        Orientation::Horizontal => horizontal_split(start, end, props.split_at, move |value| {
            Message::SplitChanged(widget.id, value, current_view_id)
        }),
    }
    .strategy(props.split_strategy.into())
    .handle_width(props.split_handle_width);

    let mut wrapper = container(split).width(props.width).height(props.height);

    wrapper = wrapper
        .width(bound_max(props.width, props.max_width))
        .height(bound_max(props.height, props.max_height));
    if props.clip {
        wrapper = wrapper.clip(true);
    }

    wrapper.boxed()
}

fn build_float_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let content = if let Some(child) = widget.children.first() {
        build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    } else {
        container(text("Float Content"))
            .center(Length::Fill)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    };

    let mut floating = float(content);
    if (props.float_scale - 1.0).abs() > f32::EPSILON {
        floating = floating.scale(props.float_scale);
    }
    if props.float_translate_x != 0.0 || props.float_translate_y != 0.0 {
        let tx = props.float_translate_x;
        let ty = props.float_translate_y;
        floating = floating.translate(move |_, _| iced::Vector::new(tx, ty));
    }

    let mut wrapper = container(floating).width(props.width).height(props.height);
    wrapper = wrapper
        .width(bound_max(props.width, props.max_width))
        .height(bound_max(props.height, props.max_height));
    if props.clip {
        wrapper = wrapper.clip(true);
    }

    wrapper.boxed()
}

fn build_responsive_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let compact = widget.children.first();
    let expanded = widget.children.get(1);
    let breakpoint = props.responsive_breakpoint.max(0.0);

    let content = responsive(move |size| {
        let use_compact = size.width <= breakpoint;
        let selected = if use_compact {
            compact.or(expanded)
        } else {
            expanded.or(compact)
        };

        selected
            .map(|child| {
                build_widget_preview(
                    hierarchy,
                    child,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                )
            })
            .unwrap_or_else(|| {
                let label = if use_compact {
                    "Compact View"
                } else {
                    "Expanded View"
                };
                container(text(label))
                    .center(Length::Fill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .boxed()
            })
    })
    .width(props.width)
    .height(props.height);

    let mut wrapper = container(content)
        .width(bound_max(Length::Shrink, props.max_width))
        .height(bound_max(Length::Shrink, props.max_height));
    if props.clip {
        wrapper = wrapper.clip(true);
    }

    wrapper.boxed()
}

fn build_sensor_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let content = if let Some(child) = widget.children.first() {
        build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    } else {
        container(text("Sensor Content"))
            .center(Length::Fill)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    };

    let mut sensed = sensor(content).anticipate(props.sensor_anticipate.max(0.0));
    if props.sensor_on_show {
        let widget_id = widget.id;
        sensed = sensed.on_show(move |size| {
            Message::SensorShown(widget_id, size.width, size.height, current_view_id)
        });
    }
    if props.sensor_on_resize {
        let widget_id = widget.id;
        sensed = sensed.on_resize(move |size| {
            Message::SensorResized(widget_id, size.width, size.height, current_view_id)
        });
    }
    if props.sensor_on_hide {
        sensed = sensed.on_hide(Message::SensorHidden(widget.id, current_view_id));
    }
    if props.sensor_delay_ms > 0 {
        sensed = sensed.delay(std::time::Duration::from_millis(props.sensor_delay_ms));
    }

    let mut wrapper = container(sensed).width(props.width).height(props.height);
    wrapper = wrapper
        .width(bound_max(props.width, props.max_width))
        .height(bound_max(props.height, props.max_height));
    if props.clip {
        wrapper = wrapper.clip(true);
    }

    wrapper.boxed()
}

/// The child a trigger-driven overlay opens from, or a stand-in for it.
fn overlay_trigger_child<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    match widget.children.first() {
        Some(child) => build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        // With no trigger child the widget draws a plain button in its place,
        // and the widget's own size, padding and style properties are what
        // describe that button -- there is nothing else for them to mean.
        None => {
            let props = &widget.properties;

            let mut trigger = button(text(if props.text_content.is_empty() {
                "Trigger"
            } else {
                &props.text_content
            }))
            .width(props.width)
            .height(props.height)
            .padding(props.padding);

            if let Some(style_name) = selected_widget_style_name(widget, current_view_id, all_views)
            {
                let style_name = style_name.to_string();

                trigger = trigger.style(move |theme: &Theme, status| {
                    resolve_button_style(custom_themes, theme, status, &style_name)
                        .unwrap_or_else(|| button::secondary(theme, status))
                });
            } else {
                trigger = trigger.style(button::secondary);
            }

            trigger.boxed()
        }
    }
}

/// Applies a named preset over a widget's own default surface style.
///
/// The widgets crate dropped `generic_overlay`'s `primary` / `success` /
/// `danger` / `warning` / `blank` helpers when it split that widget in three,
/// so the builder derives the same five from the palette instead. `None` means
/// the preset name is not one of them, and the widget's default stands.
fn overlay_preset(theme: &Theme, style_name: &str) -> Option<(Background, Color)> {
    let palette = theme.palette();

    let pair = match style_name {
        "Primary" => (palette.primary.base.color, palette.primary.base.text),
        "Success" => (palette.success.base.color, palette.success.base.text),
        "Danger" => (palette.danger.base.color, palette.danger.base.text),
        "Warning" => (palette.warning.base.color, palette.warning.base.text),
        "Blank" => (palette.background.base.color, palette.background.base.text),
        _ => return None,
    };

    Some((Background::Color(pair.0), pair.1))
}

fn build_popover_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;

    let trigger = overlay_trigger_child(
        hierarchy,
        widget,
        theme,
        custom_themes,
        highlight_selected,
        all_views,
        current_view_id,
        type_system,
    );

    let content: Element<'a, Message> = match widget.children.get(1) {
        Some(child) => build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        None => text("Popover content").boxed(),
    };

    let mut popover = widgets::popover::popover(trigger, content)
        .open(overlay_is_open(current_view_id, all_views, widget.id))
        .side(props.overlay_hover_position.into())
        .align(props.overlay_hover_alignment.into())
        // `PositionMode::Inside` is a negative gap on the anchored widgets.
        .gap(
            props
                .overlay_hover_mode
                .signed_gap(props.overlay_hover_gap),
        )
        .flip(props.overlay_hover_snap)
        .padding(props.overlay_padding)
        .radius(props.overlay_radius)
        .safe_corridor(props.overlay_safe_triangle)
        .dismiss_on_outside_press(props.overlay_close_on_click_outside)
        .on_toggle(move |value| Message::OverlayToggled(widget.id, value, current_view_id));

    if props.overlay_on_hover {
        popover = popover.on_hover();
    }

    if props.overlay_min_width > 0.0 {
        popover = popover.min_width(props.overlay_min_width);
    }

    if let Some(max) = props.overlay_max_width {
        popover = popover.max_width(max);
    }

    popover = if props.overlay_animate {
        popover.motion(props.overlay_animation_preset.motion())
    } else {
        popover.no_animation()
    };

    if let Some(name) = props.overlay_style_name.as_deref() {
        let name = name.to_string();

        popover = popover.style(move |theme: &Theme| {
            // An M3 style maps every field of the widget's `Style` onto a
            // role, so it replaces the default rather than recolouring it.
            if name == crate::controls::MATERIAL_STYLE {
                return widgets::m3::popover::material(theme);
            }

            let base = widgets::popover::default(theme);

            match overlay_preset(theme, &name) {
                Some((background, text_color)) => widgets::popover::Style {
                    background,
                    text_color,
                    ..base
                },
                None => base,
            }
        });
    }

    popover.boxed()
}


/// Builds one menu row from a child of a Menu widget.
///
/// The child's own `menu_item_*` properties say what kind of row it is. A
/// `Submenu` row takes that child's children as its nested panel, which is the
/// only place the widget tree nests more than one level inside a menu.
fn menu_item_for<'a>(
    hierarchy: &'a WidgetHierarchy,
    child: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> widgets::menu::Item<'a, Message> {
    let props = &child.properties;

    if props.menu_item_kind == MenuItemKind::Separator {
        return widgets::menu::separator();
    }

    let content = build_widget_preview(
        hierarchy,
        child,
        theme,
        custom_themes,
        highlight_selected,
        all_views,
        current_view_id,
        type_system,
    );

    let item = match props.menu_item_kind {
        MenuItemKind::Submenu => {
            let nested = child
                .children
                .iter()
                .map(|grandchild| {
                    menu_item_for(
                        hierarchy,
                        grandchild,
                        theme,
                        custom_themes,
                        highlight_selected,
                        all_views,
                        current_view_id,
                        type_system,
                    )
                })
                .collect();

            widgets::menu::submenu(content, nested)
        }
        MenuItemKind::Toggle => widgets::menu::toggle(content, props.menu_item_checked),
        _ => widgets::menu::item(content),
    };

    let item = if props.menu_item_icon_enabled {
        let mut icon = crate::icon::by_name(&props.menu_item_icon_family, &props.menu_item_icon_name);

        if props.menu_item_icon_size > 0.0 {
            icon = icon.size(props.menu_item_icon_size);
        }

        item.icon(icon)
    } else {
        item
    };

    item.enabled(props.menu_item_enabled)
}
fn build_menu_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;

    let trigger = overlay_trigger_child(
        hierarchy,
        widget,
        theme,
        custom_themes,
        highlight_selected,
        all_views,
        current_view_id,
        type_system,
    );

    // Every child after the trigger is one row of the panel. A child's own
    // properties say what kind of row it is; a Submenu row takes that child's
    // children as its nested panel.
    let items: Vec<widgets::menu::Item<'a, Message>> = if widget.children.len() > 1 {
        widget.children[1..]
            .iter()
            .map(|child| {
                menu_item_for(
                    hierarchy,
                    child,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                )
            })
            .collect()
    } else {
        vec![
            widgets::menu::item(text("First item")),
            widgets::menu::item(text("Second item")),
        ]
    };

    let mut menu = widgets::menu::menu(trigger, items)
        .side(props.overlay_hover_position.into())
        .align(props.overlay_hover_alignment.into())
        .gap(props.overlay_hover_gap)
        .submenu_gap(props.menu_submenu_gap)
        .padding(props.overlay_padding)
        .item_padding(props.menu_item_padding)
        .trigger_padding(props.menu_trigger_padding)
        .check_side(props.menu_check_side.into())
        .gutter_spacing(props.menu_gutter_spacing)
        .radius(props.overlay_radius)
        .on_toggle(move |value| Message::OverlayToggled(widget.id, value, current_view_id));

    if props.menu_plain_trigger {
        menu = menu.plain_trigger();
    }

    if props.overlay_min_width > 0.0 {
        menu = menu.min_width(props.overlay_min_width);
    }

    if let Some(max) = props.overlay_max_width {
        menu = menu.max_width(max);
    }

    menu = if props.overlay_animate {
        menu.motion(props.overlay_animation_preset.motion())
    } else {
        menu.no_animation()
    };

    if let Some(name) = props.overlay_style_name.as_deref() {
        let name = name.to_string();

        menu = menu.style(move |theme: &Theme| {
            // An M3 style maps every field of the widget's `Style` onto a
            // role, so it replaces the default rather than recolouring it.
            if name == crate::controls::MATERIAL_STYLE {
                return widgets::m3::menu::material(theme);
            }

            let base = widgets::menu::default(theme);

            match overlay_preset(theme, &name) {
                Some((background, text_color)) => widgets::menu::Style {
                    background,
                    text_color,
                    ..base
                },
                None => base,
            }
        });
    }

    menu.boxed()
}

fn build_layer_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let is_open = overlay_is_open(current_view_id, all_views, widget.id);

    let content: Element<'a, Message> = match widget.children.first() {
        Some(child) => build_widget_preview(
            hierarchy,
            child,
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        ),
        None => text("Layer content").boxed(),
    };

    let mut layer = widgets::layer::layer(content)
        .open(is_open)
        .anchor(props.layer_anchor.into())
        .margin(props.overlay_hover_gap)
        .padding(props.overlay_padding)
        .radius(props.overlay_radius)
        .draggable(!props.overlay_block_dragging)
        .resizable(props.overlay_resizable.is_resizable())
        .close_button(!props.overlay_hide_close_button)
        .dismiss_on_backdrop(props.overlay_close_on_click_outside)
        .dismiss_on_escape(props.layer_dismiss_on_escape)
        .stretch(props.layer_stretch)
        .on_dismiss(Message::OverlayToggled(
            widget.id,
            false,
            current_view_id,
        ));

    if !props.overlay_hide_header {
        layer = layer.title(props.overlay_title.clone());
    }

    if props.overlay_opaque {
        layer = layer.backdrop(props.overlay_opaque_alpha);
    }

    if props.overlay_min_width > 0.0 {
        layer = layer.min_width(props.overlay_min_width);
    }

    if let Some(max) = props.overlay_max_width {
        layer = layer.max_width(max);
    }

    if props.layer_min_height > 0.0 {
        layer = layer.min_height(props.layer_min_height);
    }

    // An explicit point overrides the anchor entirely.
    if props.layer_position_enabled {
        layer = layer.at(iced::Point::new(
            props.layer_position_x,
            props.layer_position_y,
        ));
    }

    layer = if props.overlay_animate {
        layer.motion(props.overlay_animation_preset.motion())
    } else {
        layer.no_animation()
    };

    if let Some(name) = props.overlay_style_name.as_deref() {
        let name = name.to_string();

        layer = layer.style(move |theme: &Theme| {
            // An M3 style maps every field of the widget's `Style` onto a
            // role, so it replaces the default rather than recolouring it.
            if name == crate::controls::MATERIAL_STYLE {
                return widgets::m3::layer::material(theme);
            }

            let base = widgets::layer::default(theme);

            match overlay_preset(theme, &name) {
                Some((background, text_color)) => widgets::layer::Style {
                    background,
                    text_color,
                    ..base
                },
                None => base,
            }
        });
    }

    // A closed `Layer` draws nothing and occupies no space, which would leave
    // it unselectable on the canvas. The handle beside it is the builder's own
    // affordance and is not part of the generated code.
    row![
        button(text(if is_open { "Layer (open)" } else { "Layer" }))
            .style(button::secondary)
            .on_press(Message::OverlayToggled(
                widget.id,
                !is_open,
                current_view_id,
            )),
        layer,
    ]
    .boxed()
}

fn build_toast_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let is_open = overlay_is_open(current_view_id, all_views, widget.id);

    // Each child is one notification. Its own properties carry the variant, the
    // timeout and whether it draws a status icon.
    let items: Vec<widgets::toast::Toast<'a, Message>> = widget
        .children
        .iter()
        .enumerate()
        .map(|(index, child)| {
            let child_props = &child.properties;

            let mut item = widgets::toast::toast(
                child.id.0 as u64,
                build_widget_preview(
                    hierarchy,
                    child,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                ),
            )
            .variant(child_props.toast_variant.into());

            if child_props.toast_without_icon {
                item = item.without_icon();
            }

            if child_props.toast_timeout_secs > 0.0 {
                item = item.timeout(std::time::Duration::from_secs_f32(
                    child_props.toast_timeout_secs,
                ));
            }

            let _ = index;
            item
        })
        .collect();

    let mut toasts = widgets::toast::toasts(if is_open { items } else { Vec::new() })
        .anchor(props.toast_anchor.into())
        .margin(props.toast_margin)
        .spacing(props.toast_spacing)
        .padding(props.overlay_padding)
        .radius(props.overlay_radius)
        .width(props.toast_width);

    toasts = if props.overlay_animate {
        toasts.motion(props.overlay_animation_preset.motion())
    } else {
        toasts.no_animation()
    };

    // A toast's style is per-variant, which is why only the M3 style is
    // offered for it: one flat colour would make an error toast and a success
    // toast look the same.
    if props.overlay_style_name.as_deref() == Some(crate::controls::MATERIAL_STYLE) {
        toasts = toasts.style(widgets::m3::toast::material);
    }

    // A toast stack draws over the viewport and takes no space in the layout,
    // so on the canvas it needs a handle of its own to stay selectable. The
    // handle is the builder's, and is not part of the generated code.
    row![
        button(text(if is_open {
            "Toasts (showing)"
        } else {
            "Toasts"
        }))
        .style(button::secondary)
        .on_press(Message::OverlayToggled(
            widget.id,
            !is_open,
            current_view_id,
        )),
        toasts,
    ]
    .boxed()
}

fn build_grid_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let children: Vec<Element<'a, Message>> = if widget.children.is_empty() {
        (1..=6)
            .map(|i| {
                container(text(format!("Cell {i}")))
                    .center(Length::Fill)
                    .style(|th: &Theme| container::Style {
                        border: Border {
                            color: th.palette().background.strong.color,
                            width: 1.0,
                            radius: 2.0.into(),
                        },
                        ..Default::default()
                    })
                    .boxed()
            })
            .collect()
    } else {
        widget
            .children
            .iter()
            .map(|child| {
                build_widget_preview(
                    hierarchy,
                    child,
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    current_view_id,
                    type_system,
                )
            })
            .collect()
    };

    let g = grid(children);
    let g = if props.grid_use_fluid {
        g.fluid(props.grid_fluid_max_width)
    } else {
        g.columns(props.grid_columns)
    };
    let g = g.spacing(props.grid_spacing);
    let g = if let Some(w) = props.grid_fixed_width {
        g.width(w)
    } else {
        g
    };
    g.boxed()
}

fn build_themer_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let content = if widget.children.is_empty() {
        container(text("Themed Content")).padding(10).boxed()
    } else {
        let mut col = column![];
        for child in &widget.children {
            col = col.push(build_widget_preview(
                hierarchy,
                child,
                theme,
                custom_themes,
                highlight_selected,
                all_views,
                current_view_id,
                type_system,
            ));
        }
        col.boxed()
    };

    if let Some(theme) = &props.themer_theme {
        themer(Some(theme.clone()), content).boxed()
    } else {
        content
    }
}

fn build_pin_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let content = if widget.children.is_empty() {
        text("Pinned Content").boxed()
    } else {
        build_widget_preview(
            hierarchy,
            &widget.children[0],
            theme,
            custom_themes,
            highlight_selected,
            all_views,
            current_view_id,
            type_system,
        )
    };

    let mut p = Pin::new(content).width(props.width).height(props.height);

    if props.pin_point.x != 0.0 || props.pin_point.y != 0.0 {
        p = p.position(props.pin_point);
    }

    p.boxed()
}


/// The `advanced-table` data grid, drawn over sample rows.
///
/// The widget holds none of its own state, so the preview passes empty
/// selections and no sort and ignores what it reports back — on the canvas
/// there is nothing to store it in. What the preview is for is the *shape*:
/// the header tree, the column widths, and where the frozen boundary falls.
fn build_data_table_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let look = hierarchy.look(widget);

    let Some(struct_def) = props
        .data_table_referenced_struct
        .and_then(|id| type_system.get_struct(id))
    else {
        return container(
            text("Data Table: pick a struct")
                .size(14)
                .style(text::warning),
        )
        .padding(8)
        .style(container::bordered_box)
        .boxed();
    };

    if props.data_table_columns.is_empty() {
        return container(
            text(format!("Data Table: {} has no fields", struct_def.name))
                .size(14)
                .style(text::warning),
        )
        .padding(8)
        .style(container::bordered_box)
        .boxed();
    }

    const SAMPLE_ROWS: usize = 6;

    // One owned value per cell, so nothing borrowed from a local escapes into
    // the returned element.
    let sample: Vec<Vec<String>> = (0..SAMPLE_ROWS)
        .map(|row| {
            props
                .data_table_columns
                .iter()
                .map(|column| {
                    struct_def
                        .fields
                        .iter()
                        .find(|field| field.name == column.field)
                        .map(|field| sample_value_for_type(&field.field_type, type_system, row))
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect();

    let mut table = advanced_table::data_table(data_table_header(props, look.text_size))
        .spacing(props.data_table_spacing)
        .padding(look.padding)
        .overflow(props.data_table_overflow.into())
        .min_row_height(props.data_table_min_row_height)
        .scrollbar_width(props.data_table_scrollbar_width)
        .vertical_scroll(props.data_table_vertical_scroll.into())
        .horizontal_scroll(props.data_table_horizontal_scroll.into())
        .gutter(props.data_table_gutter)
        .resizable(props.data_table_resizable)
        .min_column_width(props.data_table_min_column_width)
        .width(props.width)
        .height(props.height);

    table = if props.data_table_measure_all {
        table.measure_all()
    } else {
        table.measure_sample(props.data_table_measure_sample.max(0.0) as usize)
    };

    // The sort control only draws on a sortable column when sorting is on at
    // all, so the preview has to turn it on to show it.
    if props.data_table_sorting {
        table = table.sorting(None, |_| Message::Noop);
    }

    for row in &sample {
        table.push(row.iter().map(|cell| text(cell.clone()).size(look.text_size).boxed()));
    }

    container(table).boxed()
}

/// The header tree: a leaf per column, wrapped in a group wherever a run of
/// columns names one.
///
/// Grouped columns are always adjacent — `Properties` keeps them that way —
/// so a run is just a stretch of equal group indices.
fn data_table_header<'a>(
    props: &'a crate::data_structures::properties::properties::Properties,
    text_size: f32,
) -> Vec<advanced_table::HeaderNode<'a, Message, Theme, iced::Renderer>> {
    let bold = props.data_table_bold_headers;

    let header_text = |label: &str| -> Element<'a, Message> {
        let label = label.to_string();

        if bold {
            text(label)
                .size(text_size)
                .font(Font {
                    weight: font::Weight::Bold,
                    ..Font::DEFAULT
                })
                .boxed()
        } else {
            text(label).size(text_size).boxed()
        }
    };

    let leaf_for = |column: &'a DataTableColumn| {
        let label = if column.header.trim().is_empty() {
            column.field.clone()
        } else {
            column.header.clone()
        };

        let mut leaf = advanced_table::leaf(header_text(&label))
            .sizing(data_table_sizing(column))
            .align(column.align.into());

        if column.sortable {
            leaf = leaf.sortable();
        }

        leaf
    };

    let mut nodes = Vec::new();
    let mut index = 0;

    while index < props.data_table_columns.len() {
        let column = &props.data_table_columns[index];

        let Some(group) = column.group else {
            let mut node = leaf_for(column);

            if column.sticky {
                node = node.sticky();
            }

            nodes.push(node);
            index += 1;
            continue;
        };

        // The whole run under this group becomes one group node.
        let end = props.data_table_columns[index..]
            .iter()
            .position(|candidate| candidate.group != Some(group))
            .map_or(props.data_table_columns.len(), |offset| index + offset);

        let children: Vec<_> = props.data_table_columns[index..end]
            .iter()
            .map(leaf_for)
            .collect();

        let definition = props.data_table_groups.get(group);

        let label = definition
            .map(|definition| definition.header.clone())
            .filter(|header| !header.trim().is_empty())
            .unwrap_or_else(|| format!("Group {}", group + 1));

        let mut node = advanced_table::group(header_text(&label), children);

        if definition.is_some_and(|definition| definition.sticky) {
            node = node.sticky();
        }

        nodes.push(node);
        index = end;
    }

    nodes
}

/// A column's width policy as the widget's own type.
fn data_table_sizing(column: &DataTableColumn) -> advanced_table::Sizing {
    match column.sizing {
        DataTableSizing::Fixed => advanced_table::Sizing::Fixed(column.width),
        DataTableSizing::Fit => advanced_table::Sizing::Fit {
            min: column.min_width,
            // No cap entered means no cap, not a zero-width column.
            max: if column.max_width > 0.0 {
                column.max_width
            } else {
                f32::INFINITY
            },
        },
        DataTableSizing::Fill => advanced_table::Sizing::Fill {
            weight: column.weight.max(1),
            min: column.min_width,
        },
    }
}
fn build_table_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let border_color = theme.palette().background.strong.color;

    if let Some(struct_id) = props.table_referenced_struct {
        if let Some(struct_def) = type_system.get_struct(struct_id) {
            let fields = &struct_def.fields;
            let bold_headers = props.table_bold_headers;

            // Pre-build per-column sample values so each closure can
            // capture owned data — this avoids lifetime issues with
            // local row data vs the 'a lifetime on the returned Element.
            let sample_data: Vec<Vec<String>> = (0..3)
                .map(|row_idx| {
                    fields
                        .iter()
                        .map(|f| sample_value_for_type(&f.field_type, type_system, row_idx))
                        .collect()
                })
                .collect();

            let bold = |header: String| {
                text(header).font(Font {
                    weight: font::Weight::Bold,
                    ..Font::DEFAULT
                })
            };

            // T = usize (row index). Each column closure captures its
            // values by move — no references to locals escape.
            let columns: Vec<_> = fields
                .iter()
                .enumerate()
                .map(|(col_idx, field)| {
                    let header_text = field.name.clone();
                    let header = if bold_headers {
                        bold(header_text)
                    } else {
                        text(header_text)
                    };
                    let col_values: Vec<String> = sample_data
                        .iter()
                        .map(|row| row.get(col_idx).cloned().unwrap_or_default())
                        .collect();
                    table::column(header, move |row_idx: usize| {
                        text(col_values.get(row_idx).cloned().unwrap_or_default())
                    })
                })
                .collect();

            let tbl = table(columns, 0..3_usize)
                .padding_x(props.table_padding_x)
                .padding_y(props.table_padding_y)
                .separator_x(props.table_separator_x)
                .separator_y(props.table_separator_y)
                .width(props.width);

            container(tbl)
                .width(props.width)
                .height(props.height)
                .boxed()
        } else {
            // Struct was deleted
            container(
                text("Table: struct not found")
                    .size(14)
                    .color(Color::from_rgb(0.8, 0.2, 0.2)),
            )
            .width(props.width)
            .height(props.height)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_theme: &Theme| container::Style {
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: 2.0.into(),
                },
                ..Default::default()
            })
            .boxed()
        }
    } else {
        container(
            text("Table: No struct selected")
                .size(14)
                .color(Color::from_rgb(0.5, 0.5, 0.5)),
        )
        .width(props.width)
        .height(props.height)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(move |_theme: &Theme| container::Style {
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 2.0.into(),
            },
            ..Default::default()
        })
        .boxed()
    }
}

fn build_icon_preview<'a>(
    _hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    _theme: &'a Theme,
    _custom_themes: &'a CustomThemes,
    _highlight_selected: bool,
    _all_views: &'a BTreeMap<Uuid, AppView>,
    _current_view_id: Option<Uuid>,
    _type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &widget.properties;

    crate::icon::by_name(&props.icon_family, &props.icon_name)
        .size(props.icon_size)
        .width(props.width)
        .height(props.height)
        .boxed()
}

fn build_view_reference_preview<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget: &'a Widget,
    theme: &'a Theme,
    custom_themes: &'a CustomThemes,
    highlight_selected: bool,
    all_views: &'a BTreeMap<Uuid, AppView>,
    current_view_id: Option<Uuid>,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    match resolve_view_reference_target_view_id(widget, current_view_id, all_views) {
        Some(view_id) => {
            match all_views.get(&view_id) {
                Some(referenced_view) => build_widget_preview(
                    &referenced_view.hierarchy,
                    referenced_view.hierarchy.root(),
                    theme,
                    custom_themes,
                    highlight_selected,
                    all_views,
                    Some(view_id),
                    type_system,
                ),
                None => {
                    // View doesn't exist (need to protect used views from being deleted)
                    container(
                        text(format!("View not found: {}", view_id))
                            .color(Color::from_rgb(1.0, 0.0, 0.0)),
                    )
                    .padding(10)
                    .style(|_| container::Style {
                        border: Border {
                            color: Color::from_rgb(1.0, 0.0, 0.0),
                            width: 2.0,
                            radius: 4.0.into(),
                        },
                        background: Some(Background::Color(Color::from_rgba(1.0, 0.0, 0.0, 0.1))),
                        ..Default::default()
                    })
                    .boxed()
                }
            }
        }
        None => {
            // No view selected yet
            container(text("Select a view to reference").color(Color::from_rgb(0.5, 0.5, 0.5)))
                .padding(20)
                .style(|_| container::Style {
                    border: Border {
                        color: Color::from_rgba(0.5, 0.5, 0.5, 0.5),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.05))),
                    ..Default::default()
                })
                .boxed()
        }
    }
}

fn resolve_view_reference_target_view_id(
    widget: &Widget,
    current_view_id: Option<Uuid>,
    all_views: &BTreeMap<Uuid, AppView>,
) -> Option<Uuid> {
    let primary_view_id = widget.properties.referenced_view_id?;
    if widget.properties.extra_view_ids.is_empty() {
        return Some(primary_view_id);
    }

    let Some(owner_view_id) = current_view_id else {
        return Some(primary_view_id);
    };
    let Some(owner_view) = all_views.get(&owner_view_id) else {
        return Some(primary_view_id);
    };
    let Some(primary_view) = all_views.get(&primary_view_id) else {
        return Some(primary_view_id);
    };

    let candidates =
        std::iter::once(primary_view_id).chain(widget.properties.extra_view_ids.iter().copied());
    let candidate_set: std::collections::HashSet<Uuid> = candidates.clone().collect();

    // Canonical path: owner + widget identity -> selected target view id.
    let canonical_key = view_reference_selection_state_key(owner_view_id, widget.id);
    if let Some(ActionValue::String(raw_id)) = owner_view.custom_state_values.get(&canonical_key) {
        if let Ok(target_view_id) = Uuid::parse_str(raw_id) {
            if candidate_set.contains(&target_view_id) {
                return Some(target_view_id);
            }
        }
    }

    // Legacy fallback: name-derived selection enum variant.
    let base_name = if !widget.properties.widget_name.trim().is_empty() {
        widget
            .properties
            .widget_name
            .trim()
            .to_lowercase()
            .replace(' ', "_")
    } else {
        primary_view.name.trim().to_lowercase().replace(' ', "_")
    };
    let field_name = format!("{}_selection", base_name);
    let selection_key = view_selection_state_key(owner_view_id, &field_name);
    let selected_variant = match owner_view.custom_state_values.get(&selection_key) {
        Some(ActionValue::EnumVariant { variant, .. }) => Some(variant.as_str()),
        Some(ActionValue::String(value)) => Some(value.as_str()),
        _ => None,
    };
    let Some(selected_variant) = selected_variant else {
        return Some(primary_view_id);
    };

    for candidate_id in candidates {
        let Some(candidate_view) = all_views.get(&candidate_id) else {
            continue;
        };
        if view_name_to_selection_variant(&candidate_view.name) == selected_variant {
            return Some(candidate_id);
        }
    }

    Some(primary_view_id)
}

fn view_name_to_selection_variant(view_name: &str) -> String {
    view_name
        .trim()
        .to_lowercase()
        .replace(' ', "_")
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Generate a sample value string for a given FieldType, for table preview
pub(crate) fn sample_value_for_type(
    field_type: &crate::enum_builder::FieldType,
    type_system: &TypeSystem,
    row_idx: usize,
) -> String {
    use crate::enum_builder::FieldType;
    match field_type {
        FieldType::String => {
            let samples = ["Hello", "World", "Sample"];
            samples[row_idx % samples.len()].to_string()
        }
        FieldType::F32 | FieldType::F64 => {
            let samples = [1.5, 3.14, 42.0];
            format!("{}", samples[row_idx % samples.len()])
        }
        FieldType::I32 | FieldType::I64 => {
            let samples = [1, -7, 42];
            format!("{}", samples[row_idx % samples.len()])
        }
        FieldType::U32 | FieldType::U64 | FieldType::Usize => {
            let samples = [0, 5, 100];
            format!("{}", samples[row_idx % samples.len()])
        }
        FieldType::Bool => {
            if row_idx % 2 == 0 {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        FieldType::CustomEnum(id) => type_system
            .get_enum(*id)
            .and_then(|e| e.variants.get(row_idx % e.variants.len()))
            .map(|v| v.name.clone())
            .unwrap_or_else(|| "?".to_string()),
        FieldType::CustomStruct(id) => type_system
            .get_struct(*id)
            .map(|s| format!("{}::new()", s.name))
            .unwrap_or_else(|| "?".to_string()),
        FieldType::Date => format!("2026-01-{:02}", row_idx % 28 + 1),
        FieldType::DateTime => format!("2026-01-{:02} 09:30:00", row_idx % 28 + 1),
        FieldType::Decimal => ["19.99", "4.50", "120.00"][row_idx % 3].to_string(),
        FieldType::Uuid => format!("{:08x}-…", row_idx + 1),
        // The generated table shows how many there are, not what they are.
        FieldType::Vec(_) => format!("{} items", row_idx % 3 + 1),
        FieldType::Option(inner) => match row_idx % 3 {
            2 => String::new(),
            _ => sample_value_for_type(inner, type_system, row_idx),
        },
        FieldType::Missing(_) => "?".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view_reference_widget(
        widget_id: WidgetId,
        widget_name: &str,
        primary_view_id: Uuid,
        extra_view_ids: Vec<Uuid>,
    ) -> Widget {
        let mut widget = Widget::new(WidgetType::ViewReference, widget_id);
        widget.properties.widget_name = widget_name.to_string();
        widget.properties.referenced_view_id = Some(primary_view_id);
        widget.properties.extra_view_ids = extra_view_ids;
        widget
    }

    #[test]
    fn resolve_view_reference_target_uses_selection_state_when_present() {
        let owner_id = Uuid::new_v4();
        let primary_id = Uuid::new_v4();
        let secondary_id = Uuid::new_v4();
        let mut owner = AppView::with_id(owner_id, "Owner".to_string(), 0);
        let primary = AppView::with_id(primary_id, "Primary".to_string(), 1);
        let secondary = AppView::with_id(secondary_id, "Secondary".to_string(), 2);
        let widget = view_reference_widget(WidgetId(9), "nav", primary_id, vec![secondary_id]);

        let selection_key = view_selection_state_key(owner_id, "nav_selection");
        owner.custom_state_values.insert(
            selection_key,
            ActionValue::EnumVariant {
                type_name: "NavSelection".to_string(),
                variant: "Secondary".to_string(),
            },
        );

        let views = BTreeMap::from([
            (owner_id, owner),
            (primary_id, primary),
            (secondary_id, secondary),
        ]);
        let resolved = resolve_view_reference_target_view_id(&widget, Some(owner_id), &views);
        assert_eq!(resolved, Some(secondary_id));
    }

    #[test]
    fn resolve_view_reference_target_defaults_to_primary_without_selection_state() {
        let owner_id = Uuid::new_v4();
        let primary_id = Uuid::new_v4();
        let secondary_id = Uuid::new_v4();
        let owner = AppView::with_id(owner_id, "Owner".to_string(), 0);
        let primary = AppView::with_id(primary_id, "Primary".to_string(), 1);
        let secondary = AppView::with_id(secondary_id, "Secondary".to_string(), 2);
        let widget = view_reference_widget(WidgetId(11), "nav", primary_id, vec![secondary_id]);

        let views = BTreeMap::from([
            (owner_id, owner),
            (primary_id, primary),
            (secondary_id, secondary),
        ]);
        let resolved = resolve_view_reference_target_view_id(&widget, Some(owner_id), &views);
        assert_eq!(resolved, Some(primary_id));
    }

    #[test]
    fn resolve_view_reference_target_prefers_canonical_widget_identity_state() {
        let owner_id = Uuid::new_v4();
        let primary_id = Uuid::new_v4();
        let secondary_id = Uuid::new_v4();
        let mut owner = AppView::with_id(owner_id, "Owner".to_string(), 0);
        let primary = AppView::with_id(primary_id, "Primary".to_string(), 1);
        let secondary = AppView::with_id(secondary_id, "Renamed Secondary".to_string(), 2);
        let widget = view_reference_widget(WidgetId(42), "nav", primary_id, vec![secondary_id]);

        // Legacy selection points to primary, but canonical target should win.
        let legacy_key = view_selection_state_key(owner_id, "nav_selection");
        owner.custom_state_values.insert(
            legacy_key,
            ActionValue::EnumVariant {
                type_name: "NavSelection".to_string(),
                variant: "Primary".to_string(),
            },
        );
        let canonical_key = view_reference_selection_state_key(owner_id, WidgetId(42));
        owner
            .custom_state_values
            .insert(canonical_key, ActionValue::String(secondary_id.to_string()));

        let views = BTreeMap::from([
            (owner_id, owner),
            (primary_id, primary),
            (secondary_id, secondary),
        ]);
        let resolved = resolve_view_reference_target_view_id(&widget, Some(owner_id), &views);
        assert_eq!(resolved, Some(secondary_id));
    }
}
