//! The inspector's design section: which section a container is, and what each
//! governed property of a widget follows.
//!
//! The same section serves one widget and several of a kind. A property is
//! offered here once something decides it — a role, or an override — and its
//! ordinary control steps aside until it is set to `Custom`, so there is never
//! a slider on screen whose value something else overrules.

use iced::Widget as _;
use crate::ui::widget::{button, container, pick_list, row, text};
use iced::{Alignment, Element, Length};
use std::fmt;

use crate::controls::control_styling::*;
use crate::controls::{
    CONTROL_HEIGHT, LABEL_COLUMN, field, field_grid, section, style_options_for_widget_type,
    toggle_field,
};
use crate::data_structures::types::type_implementations::ContainerSizingMode;
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
use crate::data_structures::widget_hierarchy::WidgetHierarchy;
use crate::design_system::resolve::{Auto, Looks};
use crate::design_system::moonveil;
use crate::design_system::{
    Across, Design, DesignSystem, Prop, RoleId, SpaceStep, SystemDesign, TypeStep, Value, Weight,
};
use crate::icon;
use crate::views::theme_and_stylefn_builder::{CustomThemes, ThemePaneEnum};

#[derive(Debug, Clone)]
pub enum Message {
    SetRole(Vec<WidgetId>, Option<RoleId>),
    /// Marks a title or a main button.
    SetLead(Vec<WidgetId>, bool),
    /// Decides a property on the widgets themselves; `None` lets it follow
    /// the section again.
    Override(Vec<WidgetId>, Prop, Option<Value>),
    ResetAll(Vec<WidgetId>),
}

pub fn update(message: Message, hierarchy: &mut WidgetHierarchy) {
    match message {
        Message::SetRole(ids, role) => each(hierarchy, ids, |widget| {
            if widget.widget_type.takes_role() {
                widget.design.role = role.clone();
            }
        }),
        Message::SetLead(ids, lead) => each(hierarchy, ids, |widget| widget.design.lead = lead),
        Message::Override(ids, prop, Some(Value::Own)) => {
            for id in ids {
                hierarchy.pin(id, prop);
            }
        }
        Message::Override(ids, prop, value) => each(hierarchy, ids, |widget| {
            match value.clone() {
                Some(value) => widget.design.overrides.insert(prop, value),
                None => widget.design.overrides.remove(&prop),
            };
        }),
        Message::ResetAll(ids) => each(hierarchy, ids, |widget| widget.design.overrides.clear()),
    }
}

fn each(hierarchy: &mut WidgetHierarchy, ids: Vec<WidgetId>, edit: impl Fn(&mut Widget)) {
    for id in ids {
        if let Some(widget) = hierarchy.get_widget_by_id_mut(id) {
            edit(widget);
        }
    }
}

/// Whether the ordinary control for a property should be shown.
///
/// Not while a role or a named step decides it, and never for a property whose
/// row here already lists everything it can be.
pub fn shows_own_control(looks: &Looks, widget: &Widget, prop: Prop) -> bool {
    // iced's styles mean nothing on another system. A text's own color does,
    // as long as no style is chosen.
    if prop == Prop::Style && looks.system() != DesignSystem::Iced {
        return widget.widget_type == WidgetType::Text
            && !is_decided(looks, widget, Prop::MoonStyle);
    }

    !is_decided(looks, widget, prop)
        || (!is_a_list(prop) && widget.design.overrides.get(&prop) == Some(&Value::Own))
}

/// Whether something other than the widget's `Properties` has a say.
fn is_decided(looks: &Looks, widget: &Widget, prop: Prop) -> bool {
    Prop::governed(widget.widget_type, looks.system()).contains(&prop)
        && (looks.auto(widget.id, prop).is_some()
            || widget
                .design
                .overrides
                .get(&prop)
                .is_some_and(|value| *value != Value::Own))
}

/// Properties whose row lists every value there is, leaving nothing for a
/// custom one to add. A text's style is not one: it can be any color.
fn is_a_list(prop: Prop) -> bool {
    matches!(prop, Prop::MoonStyle | Prop::Align | Prop::Weight)
}

/// Whether a property does anything, given how the widget is set up.
fn applies(widget: &Widget, prop: Prop) -> bool {
    let props = &widget.properties;

    match (widget.widget_type, prop) {
        (WidgetType::Container, Prop::Width | Prop::Height) => {
            props.container_sizing_mode == ContainerSizingMode::Manual
        }
        (WidgetType::Container, Prop::MaxWidth) => matches!(
            props.container_sizing_mode,
            ContainerSizingMode::Manual | ContainerSizingMode::CenterX
        ),
        (WidgetType::Row, Prop::Align) => !props.is_wrapping_row,
        (WidgetType::Popover, Prop::MoonStyle) => !props.overlay_on_hover,
        _ => true,
    }
}

/// One entry of a property's list. `None` follows the section.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    label: String,
    value: Option<Value>,
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// A role in a pick list; `None` is no role.
#[derive(Debug, Clone, PartialEq)]
pub struct RoleChoice {
    name: String,
    id: Option<RoleId>,
}

impl fmt::Display for RoleChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// A value as a person would say it, with the pixels a step stands for.
pub fn describe(value: &Value, scales: &SystemDesign) -> String {
    let step = |name: &dyn fmt::Display| match scales.pixels(value) {
        Some(pixels) => format!("{name} ({pixels})"),
        None => name.to_string(),
    };

    match value {
        Value::Own => "Custom".to_string(),
        Value::Space(space) => step(space),
        Value::Type(size) => step(size),
        Value::Px(pixels) => format!("{pixels} px"),
        Value::Fit => "Fit".to_string(),
        Value::Fill => "Fill".to_string(),
        Value::Weight(weight) => weight.to_string(),
        Value::Across(across) => across.to_string(),
        Value::Style(name) => name.clone(),
    }
}

/// The styles a widget kind can be given by name.
pub fn style_names(
    kind: WidgetType,
    system: DesignSystem,
    custom_styles: &CustomThemes,
) -> Vec<String> {
    let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();

    match (system, kind) {
        (DesignSystem::Iced, WidgetType::Container | WidgetType::Scrollable) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::Container)
        }
        (DesignSystem::Iced, WidgetType::PaneGrid) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::Panegrid)
        }
        (DesignSystem::Iced, WidgetType::Button) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::Button)
        }
        (DesignSystem::Iced, WidgetType::TextInput) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::TextInput)
        }
        (DesignSystem::Iced, WidgetType::PickList) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::Picklist)
        }
        (DesignSystem::Iced, WidgetType::Checkbox) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::Checkbox)
        }
        (DesignSystem::Iced, WidgetType::Rule) => {
            style_options_for_widget_type(custom_styles, ThemePaneEnum::Rule)
        }
        (DesignSystem::Iced, WidgetType::Text) => names(&[
            "Default", "Primary", "Secondary", "Success", "Warning", "Danger",
        ]),
        (DesignSystem::Moonveil, _) => moonveil::style_names(kind),
        _ => Vec::new(),
    }
}

/// Everything a property can be set to by name.
pub fn named_values(
    prop: Prop,
    kind: WidgetType,
    system: DesignSystem,
    custom_styles: &CustomThemes,
) -> Vec<Value> {
    match prop {
        Prop::Style | Prop::MoonStyle => style_names(kind, system, custom_styles)
            .into_iter()
            .map(Value::Style)
            .collect(),
        Prop::PadY | Prop::PadX | Prop::Spacing => {
            SpaceStep::ALL.iter().copied().map(Value::Space).collect()
        }
        Prop::TextSize => TypeStep::ALL.iter().copied().map(Value::Type).collect(),
        Prop::Width | Prop::Height => vec![Value::Fit, Value::Fill],
        Prop::MaxWidth | Prop::Thickness => Vec::new(),
        Prop::Weight => Weight::ALL.iter().copied().map(Value::Weight).collect(),
        Prop::Align => Across::ALL.iter().copied().map(Value::Across).collect(),
    }
}

/// The design section for a selection, or nothing when none of it applies.
pub fn view<'a>(
    hierarchy: &'a WidgetHierarchy,
    design: &'a Design,
    custom_styles: &'a CustomThemes,
    widgets: &[&'a Widget],
) -> Option<Element<'a, Message>> {
    let looks = hierarchy.looks();
    let kind = widgets.first()?.widget_type;

    let ids: Vec<WidgetId> = widgets.iter().map(|widget| widget.id).collect();
    let set_here = overridden(looks, widgets);

    // Different kinds have no property in common to offer, but going back to
    // the section means the same thing for all of them.
    if widgets.iter().any(|widget| widget.widget_type != kind) {
        return (set_here > 0).then(|| section("Design", reset_all(ids, set_here)));
    }

    let mut fields = Vec::new();

    if kind.takes_role() {
        fields.push(role_field(design, widgets, ids.clone()));
    }

    let marks_lead = match kind {
        WidgetType::Text => Some("Section title"),
        WidgetType::Button => Some("Main button"),
        _ => None,
    };

    if let Some(label) = marks_lead
        && widgets.iter().all(|widget| looks.in_section(widget.id))
    {
        let ids = ids.clone();
        fields.push(toggle_field(
            label,
            widgets.iter().all(|widget| widget.design.lead),
            move |lead| Message::SetLead(ids.clone(), lead),
        ));
    }

    for prop in Prop::governed(kind, design.system) {
        let shown = widgets.iter().any(|widget| {
            // A section in a group looks like the group.
            let parent = hierarchy.find_parent_id(widget.id);
            let in_group = parent.and_then(|id| hierarchy.get_widget_by_id(id)).is_some_and(
                |parent| parent.widget_type == WidgetType::CollapsibleGroup,
            );
            applies(widget, prop)
                && !in_group
                && (matches!(prop, Prop::Weight | Prop::MoonStyle)
                    || is_decided(looks, widget, prop))
        });

        if shown {
            fields.push(prop_field(looks, design, custom_styles, widgets, prop));
        }
    }

    if fields.is_empty() {
        return None;
    }

    // Worth a button of its own only where it saves pressing several.
    if set_here > 1 {
        fields.push(reset_all(ids, set_here));
    }

    Some(section("Design", field_grid(fields)))
}

/// How many values these widgets decide that their sections would otherwise.
fn overridden(looks: &Looks, widgets: &[&Widget]) -> usize {
    widgets
        .iter()
        .flat_map(|widget| {
            widget
                .design
                .overrides
                .keys()
                .filter(|&&prop| looks.auto(widget.id, prop).is_some())
        })
        .count()
}

fn reset_all<'a>(ids: Vec<WidgetId>, count: usize) -> Element<'a, Message> {
    let label = match count {
        1 => "Reset 1 value set here".to_string(),
        _ => format!("Reset all {count} values set here"),
    };

    button(text(label).size(LABEL_SIZE))
        .style(button::secondary)
        .on_press(Message::ResetAll(ids))
        .boxed()
}

fn role_field<'a>(
    design: &'a Design,
    widgets: &[&'a Widget],
    ids: Vec<WidgetId>,
) -> Element<'a, Message> {
    let mut options = vec![RoleChoice {
        name: "None".to_string(),
        id: None,
    }];
    options.extend(design.current().roles.iter().map(|role| RoleChoice {
        name: role.name.clone(),
        id: Some(role.id.clone()),
    }));

    let selected = shared(widgets, |widget| {
        let id = widget.design.role.clone();

        options
            .iter()
            .find(|option| option.id == id)
            .cloned()
            // A role this project no longer has.
            .unwrap_or(RoleChoice {
                name: "Missing role".to_string(),
                id,
            })
    });

    field(
        "Role",
        pick_list(selected, options, ToString::to_string)
            .on_select(move |choice: RoleChoice| Message::SetRole(ids.clone(), choice.id))
            .placeholder("Mixed")
            .width(Length::Fill),
    )
}

fn prop_field<'a>(
    looks: &Looks,
    design: &'a Design,
    custom_styles: &'a CustomThemes,
    widgets: &[&'a Widget],
    prop: Prop,
) -> Element<'a, Message> {
    let scales = design.current();
    let kind = widgets[0].widget_type;
    let ids: Vec<WidgetId> = widgets.iter().map(|widget| widget.id).collect();

    let auto = |widget: &Widget| auto_choice(looks.auto(widget.id, prop), prop, scales);
    let first = shared(widgets, |widget| auto(widget)).unwrap_or(Choice {
        label: "Auto".to_string(),
        value: None,
    });
    let unset_is_normal = first.label == Weight::Normal.to_string();

    let mut options = vec![first];
    options.extend(
        named_values(prop, kind, design.system, custom_styles)
            .into_iter()
            .filter(|value| {
                // Nothing to fill inside something that scrolls.
                (*value != Value::Fill || widgets.iter().all(|w| looks.can_fill(w.id, prop)))
                    && !(unset_is_normal && *value == Value::Weight(Weight::Normal))
            })
            .map(|value| Choice {
                label: describe(&value, scales),
                value: Some(value),
            }),
    );

    if !is_a_list(prop) {
        options.push(Choice {
            label: describe(&Value::Own, scales),
            value: Some(Value::Own),
        });
    }

    let selected = shared(widgets, |widget| match widget.design.overrides.get(&prop) {
        None => auto(widget),
        // Its row lists everything, so say which one it is.
        Some(Value::Own) if prop == Prop::Align => {
            let value = Value::Across(match looks.look(widget).align_items {
                Alignment::Start => Across::Start,
                Alignment::Center => Across::Center,
                Alignment::End => Across::End,
            });
            Choice {
                label: describe(&value, scales),
                value: Some(value),
            }
        }
        Some(value) => Choice {
            label: describe(value, scales),
            value: Some(value.clone()),
        },
    });

    // Marked only where there is something to go back to.
    let is_override = widgets.iter().any(|widget| {
        widget.design.overrides.contains_key(&prop)
            && (looks.auto(widget.id, prop).is_some()
                || matches!(prop, Prop::Weight | Prop::MoonStyle))
    });

    let label = text(prop.to_string()).size(LABEL_SIZE).style(if is_override {
        text::primary
    } else {
        text::secondary
    });

    let picked = ids.clone();
    let picker = pick_list(selected, options, ToString::to_string)
        .on_select(move |choice: Choice| Message::Override(picked.clone(), prop, choice.value))
        .placeholder("Mixed")
        .width(Length::Fill);

    let mut control = row![picker]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center);

    if is_override {
        control = control.push(
            button(icon::rotate_ccw().size(LABEL_SIZE))
                .style(button::text)
                .padding(4)
                .on_press(Message::Override(ids, prop, None))
                .boxed(),
        );
    }

    row![
        container(label)
            .width(LABEL_COLUMN)
            .height(CONTROL_HEIGHT)
            .align_y(Alignment::Center),
        container(control)
            .width(Length::Fill)
            .height(CONTROL_HEIGHT)
            .align_y(Alignment::Center),
    ]
    .spacing(LABEL_SPACING)
    .boxed()
}

/// What leaving a property alone gives, as its list's first entry.
fn auto_choice(auto: Option<&Auto>, prop: Prop, scales: &SystemDesign) -> Choice {
    Choice {
        label: match auto {
            Some(auto) => format!("Auto: {}, from {}", describe(&auto.value, scales), auto.from),
            None if prop == Prop::Weight => Weight::Normal.to_string(),
            None => "Not set".to_string(),
        },
        value: None,
    }
}

/// What every widget agrees on, if they do.
fn shared<T: PartialEq>(widgets: &[&Widget], of: impl Fn(&Widget) -> T) -> Option<T> {
    let mut values = widgets.iter().map(|widget| of(widget));
    let first = values.next()?;

    values.all(|value| value == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card_with_button() -> (WidgetHierarchy, Design, WidgetId, WidgetId) {
        let design = Design::default();
        let mut view = WidgetHierarchy::new(WidgetType::Container);
        let column = view.add_child(WidgetId(0), WidgetType::Column).unwrap();
        let card = view.add_child(column, WidgetType::Container).unwrap();
        let row = view.add_child(card, WidgetType::Row).unwrap();
        let button = view.add_child(row, WidgetType::Button).unwrap();

        update(
            Message::SetRole(vec![card], Some(RoleId("card".to_string()))),
            &mut view,
        );
        view.refresh_looks(&design);

        (view, design, card, button)
    }

    #[test]
    fn an_override_stays_until_it_is_reset() {
        let (mut view, design, card, _) = card_with_button();
        let padding = |view: &WidgetHierarchy| view.look(view.get_widget_by_id(card).unwrap()).padding.top;

        assert_eq!(padding(&view), 15.0);

        let xl = Some(Value::Space(SpaceStep::Xl));
        update(Message::Override(vec![card], Prop::PadY, xl), &mut view);
        view.refresh_looks(&design);
        assert_eq!(padding(&view), 25.0);

        update(Message::Override(vec![card], Prop::PadY, None), &mut view);
        view.refresh_looks(&design);
        assert_eq!(padding(&view), 15.0);
    }

    #[test]
    fn custom_starts_from_what_was_on_screen() {
        let (mut view, design, card, _) = card_with_button();

        update(
            Message::Override(vec![card], Prop::PadY, Some(Value::Own)),
            &mut view,
        );
        view.refresh_looks(&design);

        let widget = view.get_widget_by_id(card).unwrap();
        assert_eq!(widget.properties.padding.top, 15.0);
        assert!(shows_own_control(view.looks(), widget, Prop::PadY));
        assert!(!shows_own_control(view.looks(), widget, Prop::PadX));
    }

    /// Several at once is the same operation as one.
    #[test]
    fn a_selection_is_reset_together() {
        let (mut view, design, card, button) = card_with_button();
        let style = Some(Value::style("Danger"));

        update(Message::Override(vec![button], Prop::Style, style), &mut view);
        update(
            Message::Override(vec![card], Prop::Width, Some(Value::Fit)),
            &mut view,
        );
        update(Message::ResetAll(vec![card, button]), &mut view);
        view.refresh_looks(&design);

        for id in [card, button] {
            assert!(view.get_widget_by_id(id).unwrap().design.overrides.is_empty());
        }
    }

    #[test]
    fn a_widget_outside_any_section_keeps_its_ordinary_controls() {
        let mut view = WidgetHierarchy::new(WidgetType::Container);
        let column = view.add_child(WidgetId(0), WidgetType::Column).unwrap();
        let button = view.add_child(column, WidgetType::Button).unwrap();
        view.refresh_looks(&Design::default());

        let widget = view.get_widget_by_id(button).unwrap();
        for prop in Prop::governed(WidgetType::Button, DesignSystem::Iced) {
            assert!(shows_own_control(view.looks(), widget, prop));
        }
    }
}
