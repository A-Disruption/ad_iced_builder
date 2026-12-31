//! The widgets that are Moonveil's own in a project on Moonveil, as the
//! canvas shows them. The exported code's counterpart is
//! `code_gen_version_two/widgets/moon.rs`.
//!
//! The canvas is drawn in iced's theme, so each of these brings Moonveil's
//! with it, and what is inside it goes back.

use super::*;
use crate::logic::parts;
use ::moonveil::widget as moon;

/// What drawing a child takes.
#[derive(Clone, Copy)]
pub struct Canvas<'a> {
    pub hierarchy: &'a WidgetHierarchy,
    pub theme: &'a Theme,
    pub custom_themes: &'a CustomThemes,
    pub highlight_selected: bool,
    pub all_views: &'a BTreeMap<Uuid, AppView>,
    pub view: Option<Uuid>,
    pub type_system: &'a TypeSystem,
}

impl<'a> Canvas<'a> {
    fn child(&self, widget: &'a Widget, index: usize) -> Option<Element<'a, Message>> {
        widget.children.get(index).map(|child| {
            build_widget_preview(
                self.hierarchy,
                child,
                self.theme,
                self.custom_themes,
                self.highlight_selected,
                self.all_views,
                self.view,
                self.type_system,
            )
        })
    }

    /// Goes back to the canvas's theme inside one of Moonveil's widgets.
    fn hosted(&self, content: Element<'a, Message>) -> ::moonveil::Element<'a, Message> {
        ::moonveil::Widget::boxed(themer(Some(self.theme.clone()), content))
    }
}

/// `widget` as Moonveil draws it, or nothing if it is not one of its own.
pub fn build<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Option<Element<'a, Message>> {
    let theme = canvas.hierarchy.looks().moon()?;
    if !parts::is_moonveils(widget, &canvas.hierarchy.pressed) {
        return None;
    }

    let style = canvas.hierarchy.look(widget).style;
    let style = style.as_deref();

    Some(match widget.widget_type {
        WidgetType::Toggler => native(theme, toggle(canvas, widget, style)),
        WidgetType::Slider => {
            let props = &widget.properties;
            let slider = moon::slider(
                props.slider_min..=props.slider_max,
                props.slider_value,
                changed(canvas, widget),
            );
            native(
                theme,
                slider
                    .step(props.slider_step)
                    .height(props.slider_height)
                    .width(props.width)
                    .class(moonveil::slider_variant(style)),
            )
        }
        WidgetType::VerticalSlider => {
            let props = &widget.properties;
            let slider = moon::vertical_slider(
                props.slider_min..=props.slider_max,
                props.slider_value,
                changed(canvas, widget),
            );
            native(
                theme,
                slider
                    .step(props.slider_step)
                    .width(props.slider_width)
                    .height(props.height)
                    .class(moonveil::slider_variant(style)),
            )
        }
        WidgetType::Collapsible | WidgetType::CollapsibleGroup => {
            native(theme, accordion(canvas, widget, style))
        }
        WidgetType::Split => split(canvas, theme, widget, style),
        WidgetType::Popover => native(theme, popover(canvas, theme, widget, style)),
        _ => return None,
    })
}

/// Places one of Moonveil's widgets on the canvas.
fn native<'a>(
    theme: &::moonveil::Theme,
    content: impl iced::advanced::Widget<Message, ::moonveil::Theme, iced::Renderer> + 'a,
) -> Element<'a, Message> {
    themer(Some(theme.clone()), content).boxed()
}

/// A number the widget reports as it is moved.
fn changed<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> impl Fn(f32) -> Message + 'a {
    move |value| event(widget.id, canvas.view, "on_change", [Arg::Number(value.into())])
}

fn toggle<'a>(
    canvas: Canvas<'a>,
    widget: &'a Widget,
    style: Option<&str>,
) -> moon::Toggle<'a, Message> {
    let props = &widget.properties;
    let toggle = moon::toggle(props.toggler_active)
        .on_toggle(move |on| event(widget.id, canvas.view, "on_toggle", [Arg::Bool(on)]))
        .size(props.toggler_size)
        .spacing(props.toggler_spacing)
        .width(props.width)
        .class(moonveil::toggle_variant(style));

    match props.toggler_label.is_empty() {
        true => toggle,
        false => toggle.label(&props.toggler_label),
    }
}

fn accordion<'a>(
    canvas: Canvas<'a>,
    widget: &'a Widget,
    style: Option<&str>,
) -> moon::Accordion<'a, Message> {
    let props = &widget.properties;
    let is_group = widget.widget_type == WidgetType::CollapsibleGroup;
    // One by itself is an accordion with one section.
    let sections = match is_group {
        true => &widget.children[..],
        false => std::slice::from_ref(widget),
    };
    let accordion = moon::accordion(sections.iter().map(|section| {
        let content = canvas.child(section, 0).unwrap_or_else(|| space().boxed());

        moon::accordion::item(&section.properties.collapsible_title, canvas.hosted(content))
            .default_expanded(section.properties.collapsible_expanded)
    }))
    .width(props.width)
    .class(moonveil::accordion_variant(style));

    match is_group && props.spacing != 0.0 {
        true => accordion.spacing(props.spacing),
        false => accordion,
    }
}

fn split<'a>(
    canvas: Canvas<'a>,
    theme: &::moonveil::Theme,
    widget: &'a Widget,
    style: Option<&str>,
) -> Element<'a, Message> {
    let props = &widget.properties;
    let pane = |index, name| {
        let empty = || container(text(name)).center(Length::Fill).boxed();
        canvas.hosted(canvas.child(widget, index).unwrap_or_else(empty))
    };
    let split = moon::split(pane(0, "Start Pane"), pane(1, "End Pane"))
        .axis(match props.orientation {
            Orientation::Vertical => moon::split::Axis::Horizontal,
            Orientation::Horizontal => moon::split::Axis::Vertical,
        })
        .strategy(match props.split_strategy {
            SplitStrategy::Relative => moon::split::Strategy::Relative,
            SplitStrategy::Start => moon::split::Strategy::Start,
            SplitStrategy::End => moon::split::Strategy::End,
        })
        .split_at(props.split_at)
        .on_drag(changed(canvas, widget))
        .width(Length::Fill)
        .height(Length::Fill)
        .class(moonveil::split_variant(style));

    container(native(theme, split))
        .width(bound_max(props.width, props.max_width))
        .height(bound_max(props.height, props.max_height))
        .clip(props.clip)
        .boxed()
}

fn popover<'a>(
    canvas: Canvas<'a>,
    theme: &::moonveil::Theme,
    widget: &'a Widget,
    style: Option<&str>,
) -> moon::popover::Anchored<'a, Message> {
    let props = &widget.properties;
    let is_open = props.overlay_initially_open;
    let view = canvas.view;
    let toggled = move |to| event(widget.id, view, "on_toggle", [Arg::Bool(to)]);

    let trigger = match (widget.children.first(), canvas.child(widget, 0)) {
        // It opens the panel instead of reporting its own press.
        (Some(button), Some(drawn)) => drawn
            .map(move |message| match message {
                Message::Event(event) if event.widget == button.id && event.name == "on_press" => {
                    toggled(!is_open)
                }
                message => message,
            })
            .boxed(),
        _ => {
            let label = match props.text_content.is_empty() {
                true => "Trigger",
                false => &props.text_content,
            };
            native(
                theme,
                moon::button(moon::text(label).size(14))
                    .on_press(toggled(!is_open))
                    .width(props.width)
                    .height(props.height)
                    .padding(props.padding)
                    .class(moon::button::Variant::Secondary),
            )
        }
    };
    let content = canvas.child(widget, 1).unwrap_or_else(|| text("Popover content").boxed());

    moon::popover::anchored(canvas.hosted(trigger), canvas.hosted(content), is_open)
        .position(parts::moon_position(props))
        .gap(props.overlay_hover_gap)
        .padding(props.overlay_padding)
        .max_width(props.overlay_max_width.unwrap_or(f32::INFINITY))
        .on_close(toggled(false))
        .class(moonveil::popover_variant(style))
}
