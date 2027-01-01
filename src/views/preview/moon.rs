//! The widgets that are Moonveil's own in a project on Moonveil, as the
//! canvas shows them. The exported code's counterpart is
//! `code_gen_version_two/widgets/moon.rs`.
//!
//! The canvas is drawn in iced's theme, so each of these brings Moonveil's
//! with it, and what is inside it goes back.

use super::*;
use crate::logic::parts;
use crate::design_system::moonveil_state;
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
    let Some(theme) = canvas.hierarchy.looks().moon() else { return plain(canvas, widget) };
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
        WidgetType::Badge => native(theme, badge(widget, style)),
        WidgetType::Alert => native(theme, alert(canvas, widget, style)),
        WidgetType::Spinner => native(theme, spinner(widget, style)),
        WidgetType::Dialog => native(theme, dialog(canvas, widget)),
        WidgetType::Drawer => native(theme, drawer(canvas, widget, style)),
        WidgetType::Snackbar => native(theme, snackbar(canvas, widget)),
        WidgetType::TabBar => native(theme, tab_bar(canvas, widget, style)),
        _ => return None,
    })
}

/// What stands in for one that only Moonveil has, in a project on iced.
fn plain<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Option<Element<'a, Message>> {
    let props = &widget.properties;

    Some(match widget.widget_type {
        WidgetType::Badge => container(text(&props.text_content).size(12))
            .padding([2, 8])
            .width(props.width)
            .style(container::rounded_box)
            .boxed(),
        WidgetType::Alert => props
            .alert_shown
            .then(|| {
                let description = (!props.alert_description.is_empty())
                    .then(|| text(&props.alert_description).size(14));
                let dismiss = props
                    .alert_dismissible
                    .then(|| button("Dismiss").on_press(dismissed(canvas, widget)));

                container(iced::widget::column![text(&props.text_content), description, dismiss].spacing(8))
                    .padding(12)
                    .width(props.width)
                    .style(container::bordered_box)
            })
            .boxed(),
        WidgetType::Spinner => text("Loading…").boxed(),
        WidgetType::Dialog | WidgetType::Drawer => plain_over_page(canvas, widget),
        WidgetType::Snackbar => plain_snackbar(canvas, widget),
        WidgetType::TabBar => plain_tab_bar(canvas, widget),
        _ => return None,
    })
}

fn dismissed<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Message {
    event(widget.id, canvas.view, "on_dismiss", [])
}

fn badge<'a>(widget: &'a Widget, style: Option<&str>) -> moon::Badge<'a> {
    let props = &widget.properties;
    moon::badge(&props.text_content)
        .size(props.badge_size.into())
        .shape(match props.badge_pill {
            true => moon::badge::Shape::Pill,
            false => moon::badge::Shape::Rounded,
        })
        .width(props.width)
        .class(moonveil::badge_variant(style))
}

fn alert<'a>(
    canvas: Canvas<'a>,
    widget: &'a Widget,
    style: Option<&str>,
) -> Option<moon::Alert<'a, Message, iced::Renderer>> {
    let props = &widget.properties;
    let mut alert = moon::alert(&props.text_content)
        .intent(moonveil::alert_intent(style))
        .width(props.width);
    if !props.alert_description.is_empty() {
        alert = alert.description(&props.alert_description);
    }
    if props.alert_dismissible {
        alert = alert.on_dismiss(dismissed(canvas, widget));
    }
    props.alert_shown.then_some(alert)
}

fn spinner<'a>(widget: &'a Widget, style: Option<&str>) -> moon::Progress<'a> {
    let props = &widget.properties;
    let spinner = moon::progress()
        .shape(props.spinner_shape.into())
        .size(props.spinner_size.into())
        .class(moonveil::spinner_variant(style));

    // Each shape has a width of its own.
    match props.width {
        Length::Shrink | Length::Fit => spinner,
        width => spinner.width(width),
    }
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

/// What a dialog, a drawer or a snackbar is drawn over.
fn page<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Element<'a, Message> {
    container(canvas.child(widget, 0).unwrap_or_else(|| text("Page").boxed()))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

fn closes<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Message {
    event(widget.id, canvas.view, "on_toggle", [Arg::Bool(false)])
}

fn dialog<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> moon::Dialog<'a, Message> {
    let props = &widget.properties;
    let content = canvas.child(widget, 1).unwrap_or_else(|| text("Dialog content").boxed());
    let mut config = moon::dialog::Config::new(canvas.hosted(content)).width(props.width);
    if !props.overlay_title.is_empty() {
        config = config.title(&props.overlay_title);
    }
    for button in (2..widget.children.len()).filter_map(|index| canvas.child(widget, index)) {
        config = config.push_action(canvas.hosted(button));
    }

    moon::Dialog::new(
        canvas.hosted(page(canvas, widget)),
        &moonveil_state::dialog(props.overlay_initially_open, props.overlay_animate),
        Some(config),
    )
    .backdrop_close(props.overlay_close_on_click_outside)
    .esc_close(props.layer_dismiss_on_escape)
    .on_update(move |event| match event {
        moon::dialog::Message::Close => closes(canvas, widget),
        _ => Message::Noop,
    })
}

fn drawer<'a>(
    canvas: Canvas<'a>,
    widget: &'a Widget,
    style: Option<&str>,
) -> moon::Drawer<'a, Message> {
    let props = &widget.properties;
    let content = canvas.child(widget, 1).unwrap_or_else(|| text("Drawer content").boxed());
    let mut config = moon::drawer::Config::new(canvas.hosted(content))
        .show_close_button(!props.overlay_hide_close_button);
    config = match parts::is_wide(widget) {
        true => config.height(props.height),
        false => config.width(props.width),
    };
    if !props.overlay_title.is_empty() {
        config = config.title(&props.overlay_title);
    }
    for button in (2..widget.children.len()).filter_map(|index| canvas.child(widget, index)) {
        config = config.push_action(canvas.hosted(button));
    }

    moon::Drawer::new(
        canvas.hosted(page(canvas, widget)),
        &moonveil_state::drawer(props.overlay_initially_open, props.overlay_animate),
        Some(config),
    )
    .position(props.drawer_side.into())
    .backdrop_close(props.overlay_close_on_click_outside)
    .esc_close(props.layer_dismiss_on_escape)
    .class(moonveil::drawer_variant(moonveil::drawer_style(style, props.drawer_side)))
    .on_update(move |event| match event {
        moon::drawer::Message::Close => closes(canvas, widget),
        _ => Message::Noop,
    })
}

/// Something a snackbar reports about one of its messages.
fn about<'a>(
    canvas: Canvas<'a>,
    widget: &'a Widget,
    name: &'static str,
    (index, text): (usize, String),
) -> Message {
    event(widget.id, canvas.view, name, [Arg::Whole(index as i64), Arg::Text(text)])
}

fn snackbar<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> moon::Snackbar<'a, Message> {
    let props = &widget.properties;
    let cards = &props.snackbar_cards;

    moon::snackbar(cards.state(), canvas.hosted(page(canvas, widget)))
        .max_width(props.snackbar_width)
        .on_update(move |event| {
            let name = match event {
                moon::snackbar::Message::Dismiss(_) => "on_dismiss",
                moon::snackbar::Message::Action(_) => "on_action",
            };
            about(canvas, widget, name, cards.message(event))
        })
}

fn tab_bar<'a>(
    canvas: Canvas<'a>,
    widget: &'a Widget,
    style: Option<&str>,
) -> moon::TabBar<'a, String, Message> {
    let props = &widget.properties;

    moon::tab_bar(
        props.picklist_options(canvas.type_system),
        chosen_tab(canvas, widget),
        move |tab| event(widget.id, canvas.view, "on_select", [Arg::Text(tab)]),
    )
    .spacing(props.spacing)
    .padding(props.padding)
    .width(props.width)
    .class(moonveil::tab_bar_variant(style))
}

/// The tab that is chosen, which at first is the first.
fn chosen_tab<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Option<String> {
    let props = &widget.properties;
    let first = || props.picklist_options(canvas.type_system).into_iter().next();
    props.picklist_selected.clone().or_else(first)
}

fn plain_over_page<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Element<'a, Message> {
    let props = &widget.properties;
    let is_dialog = widget.widget_type == WidgetType::Dialog;
    let panel = props.overlay_initially_open.then(|| {
        let content = canvas.child(widget, 1).unwrap_or_else(|| text("Content").boxed());
        let close = (is_dialog || !props.overlay_hide_close_button)
            .then(|| button("Close").on_press(closes(canvas, widget)).boxed());
        let buttons = (2..widget.children.len()).filter_map(|index| canvas.child(widget, index));
        let panel = container(
            iced::widget::column![
                text(&props.overlay_title).size(18),
                content,
                iced::widget::row(buttons.chain(close)).spacing(8),
            ]
            .spacing(8),
        )
        .padding(16)
        .style(container::bordered_box);
        let panel = match parts::is_wide(widget) {
            true => panel.width(Length::Fill).height(props.height),
            false => panel
                .width(props.width)
                .height(if is_dialog { Length::Shrink } else { Length::Fill }),
        };
        let around = container(panel);

        opaque(match (is_dialog, props.drawer_side) {
            (true, _) => around.center(Length::Fill),
            (_, OverlayPosition::Top) => around.align_top(Length::Fill),
            (_, OverlayPosition::Bottom) => around.align_bottom(Length::Fill),
            (_, OverlayPosition::Left) => around.align_left(Length::Fill),
            (_, OverlayPosition::Right) => around.align_right(Length::Fill),
        })
    });

    iced::widget::stack![page(canvas, widget), panel].boxed()
}

fn plain_snackbar<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Element<'a, Message> {
    let props = &widget.properties;
    let messages = props.snackbar_messages.iter().enumerate().map(|(index, message)| {
        let about = |name| about(canvas, widget, name, (index, message.clone()));
        let action = (!props.snackbar_action.is_empty())
            .then(|| button(text(&props.snackbar_action)).on_press(about("on_action")));

        container(
            row![
                text(message).width(Length::Fill),
                action,
                button("Dismiss").on_press(about("on_dismiss")),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(props.snackbar_width)
        .style(container::bordered_box)
        .boxed()
    });
    let messages = container(iced::widget::column(messages).spacing(12)).padding(20);
    let (is_top, is_left) = parts::corner(props.snackbar_corner);
    let messages = match is_left {
        true => messages.align_left(Length::Fill),
        false => messages.align_right(Length::Fill),
    };
    let messages = match is_top {
        true => messages.align_top(Length::Fill),
        false => messages.align_bottom(Length::Fill),
    };

    iced::widget::stack![page(canvas, widget), messages].boxed()
}

fn plain_tab_bar<'a>(canvas: Canvas<'a>, widget: &'a Widget) -> Element<'a, Message> {
    let props = &widget.properties;
    let chosen = chosen_tab(canvas, widget);
    let tabs = props.picklist_options(canvas.type_system).into_iter().map(|tab| {
        let style = match Some(&tab) == chosen.as_ref() {
            true => button::primary,
            false => button::text,
        };

        button(text(tab.clone()))
            .on_press(event(widget.id, canvas.view, "on_select", [Arg::Text(tab)]))
            .style(style)
            .boxed()
    });

    iced::widget::row(tabs).spacing(props.spacing).width(props.width).boxed()
}
