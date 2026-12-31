//! The widgets that are Moonveil's own in a project on Moonveil, animations
//! included. `parts::is_moonveils` says which; the preview's counterpart is
//! `views/preview/moon.rs`.

use super::*;
use crate::logic::parts;

/// What all of these are written from.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub names: &'a HashMap<WidgetId, String>,
    pub use_self: bool,
    pub custom_styles: &'a CustomThemes,
    pub type_system: &'a TypeSystem,
    pub view_refs: &'a [ViewRefInfo],
}

impl Source<'_> {
    /// Rust for a value the widget keeps in the state.
    fn state(&self, widget: &Widget, suffix: &str, otherwise: impl ToString) -> String {
        match (self.use_self, self.names.get(&widget.id)) {
            (true, Some(name)) => format!("self.{}_{suffix}", to_snake_case(name)),
            _ => otherwise.to_string(),
        }
    }

    /// The variant for what it reports.
    fn message(&self, widget: &Widget, suffix: &str) -> String {
        let name = self.names.get(&widget.id).map_or("widget", String::as_str);
        let has_custom_name = !widget.properties.widget_name.trim().is_empty();
        format!("Message::{}", CodeBuilder::msg_variant(name, suffix, has_custom_name))
    }

    fn handler(&self, widget: &Widget, suffix: &str) -> String {
        match self.use_self {
            true => self.message(widget, suffix),
            false => "|_| Message::Noop".to_string(),
        }
    }

    /// The child at `index`, or `otherwise` when there is none.
    fn child(&self, b: &mut CodeBuilder, widget: &Widget, index: usize, otherwise: &str) {
        match widget.children.get(index).filter(|_| self.use_self) {
            Some(child) => generate_widget_code(
                b,
                child,
                self.names,
                self.use_self,
                self.custom_styles,
                self.type_system,
                self.view_refs,
            ),
            None => {
                b.indent();
                b.push(otherwise);
            }
        }
    }
}

pub fn generate(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let style = b.looks.look(widget).style;

    match widget.widget_type {
        WidgetType::Toggler => toggle(b, widget, source),
        WidgetType::Slider | WidgetType::VerticalSlider => slider(b, widget, source),
        WidgetType::Collapsible | WidgetType::CollapsibleGroup => accordion(b, widget, source),
        WidgetType::Split => return split(b, widget, source, style.as_deref()),
        WidgetType::Popover => popover(b, widget, source),
        WidgetType::Badge => badge(b, widget),
        WidgetType::Alert => return alert(b, widget, source, style.as_deref()),
        WidgetType::Spinner => spinner(b, widget),
        _ => return,
    }

    b.increase_indent();
    moon_class(b, widget, style.as_deref());
    b.decrease_indent();
}

/// What stands in for one that only Moonveil has, in a project on iced.
pub fn plain(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let content = text_argument(b, &props.text_content);

    match widget.widget_type {
        WidgetType::Badge => {
            b.indent();
            b.push(&format!("iced::widget::container(iced::widget::text({content}).size(12))"));
            b.increase_indent();
            b.dot_method("padding", "[2, 8]");
            add_width(b, props.width, Length::Shrink);
            b.dot_method("style", "iced::widget::container::rounded_box");
            b.decrease_indent();
        }
        WidgetType::Alert => while_shown(b, widget, source, |b| {
            b.line("iced::widget::container(");
            b.increase_indent();
            b.line("iced::widget::column![");
            b.increase_indent();
            b.line(&format!("iced::widget::text({content}),"));
            if !props.alert_description.is_empty() {
                let description = text_argument(b, &props.alert_description);
                b.line(&format!("iced::widget::text({description}).size(14),"));
            }
            if props.alert_dismissible {
                let message = dismissed(widget, source);
                b.line(&format!("iced::widget::button(\"Dismiss\").on_press({message}),"));
            }
            b.decrease_indent();
            b.line("]");
            b.line(".spacing(8),");
            b.decrease_indent();
            b.indent();
            b.push(")");
            b.increase_indent();
            b.dot_method("padding", "12");
            b.add_width(props.width);
            b.dot_method("style", "iced::widget::container::bordered_box");
            b.decrease_indent();
        }),
        WidgetType::Spinner => {
            b.indent();
            b.push("iced::widget::text(\"Loading…\")");
        }
        _ => {}
    }
}

/// Sets the width, unless it is what the widget has anyway.
fn add_width(b: &mut CodeBuilder, width: Length, usual: Length) {
    if width != usual && width != Length::Fit {
        b.add_width(width);
    }
}

/// Something that is only there while the state says so. It takes up no room
/// otherwise.
fn while_shown(
    b: &mut CodeBuilder,
    widget: &Widget,
    source: Source<'_>,
    content: impl FnOnce(&mut CodeBuilder),
) {
    b.indent();
    let shown = source.state(widget, "shown", widget.properties.alert_shown);
    b.push(&format!("{shown}.then(|| {{"));
    b.newline();
    b.increase_indent();
    content(b);
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push("})");
}

fn dismissed(widget: &Widget, source: Source<'_>) -> String {
    match source.use_self {
        true => source.message(widget, "Dismissed"),
        false => "Message::Noop".to_string(),
    }
}

fn badge(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;
    let content = text_argument(b, &props.text_content);

    b.indent();
    b.push(&format!("moonveil::widget::badge({content})"));
    b.increase_indent();
    if props.badge_size != MoonSize::default() {
        b.dot_method("size", &format!("moonveil::widget::badge::Size::{:?}", props.badge_size));
    }
    if props.badge_pill {
        b.dot_method("shape", "moonveil::widget::badge::Shape::Pill");
    }
    add_width(b, props.width, Length::Shrink);
    b.decrease_indent();
}

fn alert(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>, style: Option<&str>) {
    let props = &widget.properties;
    let title = text_argument(b, &props.text_content);
    let intent = moonveil::alert_intent(style);

    while_shown(b, widget, source, |b| {
        b.indent();
        b.push(&format!("moonveil::widget::alert({title})"));
        b.increase_indent();
        if intent != ::moonveil::token::Intent::Accent {
            b.dot_method("intent", &format!("moonveil::token::Intent::{intent:?}"));
        }
        if !props.alert_description.is_empty() {
            let description = text_argument(b, &props.alert_description);
            b.dot_method("description", &description);
        }
        if props.alert_dismissible {
            b.dot_method("on_dismiss", &dismissed(widget, source));
        }
        add_width(b, props.width, Length::Fill);
        b.decrease_indent();
    });
}

fn spinner(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;

    b.indent();
    b.push("moonveil::widget::progress()");
    b.increase_indent();
    if props.spinner_shape != SpinnerShape::default() {
        b.dot_method("shape", &format!("moonveil::widget::progress::Shape::{:?}", props.spinner_shape));
    }
    if props.spinner_size != MoonSize::default() {
        b.dot_method("size", &format!("moonveil::widget::progress::Size::{:?}", props.spinner_size));
    }
    add_width(b, props.width, Length::Shrink);
    b.decrease_indent();
}

fn toggle(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;

    b.indent();
    b.push(&format!(
        "moonveil::widget::toggle({})",
        source.state(widget, "active", props.toggler_active)
    ));
    b.increase_indent();
    b.dot_method("on_toggle", &source.handler(widget, "Toggled"));
    if !props.toggler_label.is_empty() {
        b.dot_method("label", &format!("\"{}\"", escape_string_literal(&props.toggler_label)));
    }
    if props.toggler_size != ::moonveil::widget::toggle::size::DEFAULT {
        b.dot_method("size", &format!("{:?}", props.toggler_size));
    }
    if props.toggler_spacing != ::moonveil::widget::toggle::size::DEFAULT / 2.0 {
        b.dot_method("spacing", &format!("{:?}", props.toggler_spacing));
    }
    if !matches!(props.width, Length::Fit | Length::Shrink) {
        b.add_width(props.width);
    }
    b.decrease_indent();
}

fn slider(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    type Slider<'a> = ::moonveil::widget::slider::Slider<'a, f32, ()>;

    let props = &widget.properties;
    let is_vertical = widget.widget_type == WidgetType::VerticalSlider;

    b.indent();
    b.push(&format!(
        "moonveil::widget::{}({:?}..={:?}, {}, {})",
        if is_vertical { "vertical_slider" } else { "slider" },
        props.slider_min,
        props.slider_max,
        source.state(widget, "value", format!("{:?}", props.slider_value)),
        source.handler(widget, "Changed"),
    ));
    b.increase_indent();
    if props.slider_step != 1.0 {
        b.dot_method("step", &format!("{:?}_f32", props.slider_step));
    }
    let (thickness, method) = match is_vertical {
        true => (props.slider_width, "width"),
        false => (props.slider_height, "height"),
    };
    if thickness != Slider::DEFAULT_HEIGHT {
        b.dot_method(method, &format!("{thickness:?}"));
    }
    match is_vertical {
        true if props.height != Length::Fill => b.add_height(props.height),
        false if props.width != Length::Fill => b.add_width(props.width),
        _ => {}
    }
    b.decrease_indent();
}

fn accordion(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let is_group = widget.widget_type == WidgetType::CollapsibleGroup;
    // One by itself is an accordion with one section.
    let sections = match is_group {
        true => &widget.children[..],
        false => std::slice::from_ref(widget),
    };

    b.indent();
    b.push("moonveil::widget::accordion([");
    b.newline();
    b.increase_indent();
    for section in sections {
        let title = escape_string_literal(&section.properties.collapsible_title);
        b.line("moonveil::widget::accordion::item(");
        b.increase_indent();
        b.line(&format!("\"{title}\","));
        source.child(b, section, 0, "iced::widget::space()");
        b.push(",");
        b.newline();
        b.decrease_indent();
        b.indent();
        b.push(")");
        if section.properties.collapsible_expanded {
            b.push(".default_expanded(true)");
        }
        b.push(",");
        b.newline();
    }
    b.decrease_indent();
    b.indent();
    b.push("])");

    b.increase_indent();
    if props.width != Length::Fill {
        b.add_width(props.width);
    }
    if is_group && props.spacing != 0.0 {
        b.dot_method("spacing", &format!("{:?}", props.spacing));
    }
    b.decrease_indent();
}

fn split(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>, style: Option<&str>) {
    let props = &widget.properties;

    b.indent();
    b.push("iced::widget::container(");
    b.newline();
    b.increase_indent();
    b.line("moonveil::widget::split(");
    b.increase_indent();
    for (index, pane) in ["Start Pane", "End Pane"].into_iter().enumerate() {
        source.child(
            b,
            widget,
            index,
            &format!("iced::widget::container(iced::widget::text(\"{pane}\")).center(iced::Length::Fill)"),
        );
        b.push(",");
        b.newline();
    }
    b.decrease_indent();
    b.indent();
    b.push(")");

    b.increase_indent();
    if props.orientation == Orientation::Horizontal {
        b.dot_method("axis", "moonveil::widget::split::Axis::Vertical");
    }
    match props.split_strategy {
        SplitStrategy::Relative => {}
        SplitStrategy::Start => b.dot_method("strategy", "moonveil::widget::split::Strategy::Start"),
        SplitStrategy::End => b.dot_method("strategy", "moonveil::widget::split::Strategy::End"),
    }
    let at = source.state(widget, "split_at", format!("{:?}", props.split_at));
    b.dot_method("split_at", &at);
    b.dot_method("on_drag", &source.handler(widget, "Changed"));
    b.dot_method("width", "iced::Length::Fill");
    b.dot_method("height", "iced::Length::Fill");
    moon_class(b, widget, style);
    b.newline();
    b.decrease_indent();
    b.decrease_indent();
    b.indent();
    b.push(")");

    b.increase_indent();
    add_bounded_size(b, props, Length::Shrink, Length::Shrink);
    if props.clip {
        b.add_clip();
    }
    b.decrease_indent();
}

fn popover(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let is_open = source.state(widget, "open", false);
    let toggled = |to: &str| match source.use_self {
        true => format!("{}({to})", source.message(widget, "Toggled")),
        false => "Message::Noop".to_string(),
    };
    let press = toggled(&format!("!{is_open}"));

    b.indent();
    b.push("moonveil::widget::popover::anchored(");
    b.newline();
    b.increase_indent();

    match widget.children.first() {
        Some(button) => {
            // It opens the panel instead of reporting its own press.
            b.press = Some((button.id, press));
            source.child(b, widget, 0, "iced::widget::text(\"Trigger\")");
            b.press = None;
        }
        None => {
            b.indent();
            let label = match props.text_content.is_empty() {
                true => "Trigger",
                false => &props.text_content,
            };
            let label = text_argument(b, label);
            b.push(&format!(
                "moonveil::widget::button(moonveil::widget::text({label}).size(14))"
            ));
            b.increase_indent();
            b.dot_method("on_press", &press);
            if !matches!(props.width, Length::Fit) {
                b.add_width(props.width);
            }
            if !matches!(props.height, Length::Fit) {
                b.add_height(props.height);
            }
            b.dot_method("padding", &format_padding(&props.padding));
            b.dot_method("class", "moonveil::widget::button::Variant::Secondary");
            b.decrease_indent();
        }
    }
    b.push(",");
    b.newline();
    source.child(b, widget, 1, "iced::widget::text(\"Popover content\")");
    b.push(",");
    b.newline();
    b.line(&format!("{is_open},"));
    b.decrease_indent();
    b.indent();
    b.push(")");

    b.increase_indent();
    let position = parts::moon_position(props);
    b.dot_method("position", &format!("moonveil::widget::popover::Position::{position:?}"));
    b.dot_method("gap", &format!("{:?}", props.overlay_hover_gap.max(0.0)));
    b.dot_method("padding", &format!("{:?}", props.overlay_padding));
    b.dot_method(
        "max_width",
        &match props.overlay_max_width {
            Some(width) => format!("{width:?}"),
            None => "f32::INFINITY".to_string(),
        },
    );
    b.dot_method("on_close", &toggled("false"));
    b.decrease_indent();
}
