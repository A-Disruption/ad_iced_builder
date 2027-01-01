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
    let mut style = b.looks.look(widget).style;
    if widget.widget_type == WidgetType::Drawer {
        style = moonveil::drawer_style(style.as_deref(), widget.properties.drawer_side).map(str::to_string);
    }

    match widget.widget_type {
        WidgetType::Toggler => toggle(b, widget, source),
        WidgetType::Slider | WidgetType::VerticalSlider => slider(b, widget, source),
        WidgetType::Collapsible | WidgetType::CollapsibleGroup => accordion(b, widget, source),
        WidgetType::Split => return split(b, widget, source, style.as_deref()),
        WidgetType::Popover => popover(b, widget, source),
        WidgetType::Badge => badge(b, widget),
        WidgetType::Alert => return alert(b, widget, source, style.as_deref()),
        WidgetType::Spinner => spinner(b, widget),
        WidgetType::Dialog | WidgetType::Drawer => over_page(b, widget, source),
        WidgetType::Snackbar if !source.use_self => return page(b, widget, source),
        // What it looks like went to its cards.
        WidgetType::Snackbar => return snackbar(b, widget, source),
        WidgetType::TabBar => tab_bar(b, widget, source),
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
        WidgetType::Dialog | WidgetType::Drawer => plain_over_page(b, widget, source),
        WidgetType::Snackbar => plain_snackbar(b, widget, source),
        WidgetType::TabBar => plain_tab_bar(b, widget, source),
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

/// The module of a generated project that the dialog, the drawer and the
/// snackbar need.
pub const STATE_MODULE: &str = include_str!("../../design_system/moonveil_state.rs");

/// Whether a view has any of them.
pub fn keeps_state(root: &Widget) -> bool {
    has(root, &[WidgetType::Dialog, WidgetType::Drawer, WidgetType::Snackbar])
}

pub fn has(root: &Widget, kinds: &[WidgetType]) -> bool {
    let mut any = false;
    crate::schema::each_widget(root, &mut |widget| any |= kinds.contains(&widget.widget_type));
    any
}

/// What a dialog, a drawer or a snackbar is drawn over. It fills the room
/// there is, so that they have that room too.
fn page(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    b.line("iced::widget::container(");
    b.increase_indent();
    source.child(b, widget, 0, "iced::widget::text(\"Page\")");
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    b.dot_method("width", "iced::Length::Fill");
    b.dot_method("height", "iced::Length::Fill");
    b.decrease_indent();
}

fn wants_close(widget: &Widget, source: Source<'_>) -> String {
    match source.use_self {
        true => format!("{}(false)", source.message(widget, "Toggled")),
        false => "Message::Noop".to_string(),
    }
}

fn over_page(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let (module, name) = match widget.widget_type {
        WidgetType::Dialog => ("dialog", "Dialog"),
        _ => ("drawer", "Drawer"),
    };
    let is_open = source.state(widget, "open", props.overlay_initially_open);

    b.line(&format!("moonveil::widget::{name}::new("));
    b.increase_indent();
    page(b, widget, source);
    b.push(",");
    b.newline();
    b.line(&format!("&crate::moonveil_state::{module}({is_open}, {}),", props.overlay_animate));
    b.line("Some(");
    b.increase_indent();
    b.line(&format!("moonveil::widget::{module}::Config::new("));
    b.increase_indent();
    source.child(b, widget, 1, &format!("iced::widget::text(\"{name} content\")"));
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    if !props.overlay_title.is_empty() {
        b.dot_method("title", &format!("\"{}\"", escape_string_literal(&props.overlay_title)));
    }
    if widget.widget_type == WidgetType::Drawer && props.overlay_hide_close_button {
        b.dot_method("show_close_button", "false");
    }
    match parts::is_wide(widget) {
        true => b.add_height(props.height),
        false => b.add_width(props.width),
    }
    for index in 2..widget.children.len() {
        b.newline();
        b.line(".push_action(");
        b.increase_indent();
        source.child(b, widget, index, "");
        b.newline();
        b.decrease_indent();
        b.indent();
        b.push(")");
    }
    b.newline();
    b.decrease_indent();
    b.decrease_indent();
    b.line("),");
    b.decrease_indent();
    b.indent();
    b.push(")");

    b.increase_indent();
    if widget.widget_type == WidgetType::Drawer && props.drawer_side != OverlayPosition::Right {
        let side = format!("moonveil::widget::drawer::Position::{:?}", props.drawer_side);
        b.dot_method("position", &side);
    }
    if !props.overlay_close_on_click_outside {
        b.dot_method("backdrop_close", "false");
    }
    if !props.layer_dismiss_on_escape {
        b.dot_method("esc_close", "false");
    }
    b.dot_method(
        "on_update",
        &format!(
            "|event| match event {{ moonveil::widget::{module}::Message::Close => {}, _ => Message::Noop }}",
            wants_close(widget, source)
        ),
    );
    b.decrease_indent();
}

fn snackbar(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let cards = source.state(widget, "cards", "");
    let dismissed = source.message(widget, "Dismissed");

    b.line("moonveil::widget::snackbar(");
    b.increase_indent();
    b.line(&format!("{cards}.state(),"));
    page(b, widget, source);
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    if props.snackbar_width != 380.0 {
        b.dot_method("max_width", &format!("{:?}", props.snackbar_width));
    }
    let pressed = match props.snackbar_action.is_empty() {
        true => String::new(),
        false => format!(
            "moonveil::widget::snackbar::Message::Action(_) => {}(index, text), ",
            snackbar_action(widget, source)
        ),
    };
    b.dot_method(
        "on_update",
        &format!(
            "move |event| {{ let (index, text) = {cards}.message(event); match event {{ {pressed}_ => {dismissed}(index, text) }} }}"
        ),
    );
    b.decrease_indent();
}

fn snackbar_action(widget: &Widget, source: Source<'_>) -> String {
    let name = source.names.get(&widget.id).map_or("widget", String::as_str);
    format!("Message::{}ActionPressed", to_pascal_case(name))
}

/// The statement that has a snackbar show its messages.
pub fn refresh_snackbar(widget: &Widget, name: &str, style: Option<&str>) -> String {
    let props = &widget.properties;
    let name = to_snake_case(name);
    let variant = moonveil::class_code(WidgetType::Snackbar, style)
        .unwrap_or("moonveil::widget::snackbar::Variant::default()".to_string());
    let action = match props.snackbar_action.is_empty() {
        true => "None".to_string(),
        false => format!(
            "Some((\"{}\", Message::{}ActionPressed(0, String::new())))",
            escape_string_literal(&props.snackbar_action),
            to_pascal_case(&name)
        ),
    };
    format!(
        "self.{name}_cards.show(&self.{name}_messages, moonveil::widget::snackbar::Position::{:?}, {variant}, {action});",
        props.snackbar_corner
    )
}

fn tab_bar(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let selected = match source.use_self {
        true => format!("Some({})", source.state(widget, "selected.clone()", "")),
        false => "None".to_string(),
    };

    b.indent();
    b.push(&format!(
        "moonveil::widget::tab_bar({}, {selected}, {})",
        tabs(widget, source),
        source.handler(widget, "Selected")
    ));
    b.increase_indent();
    if props.spacing != 4.0 {
        b.dot_method("spacing", &format!("{:?}", props.spacing));
    }
    if props.padding != Padding::from([4.0, 8.0]) {
        b.dot_method("padding", &format_padding(&props.padding));
    }
    add_width(b, props.width, Length::Shrink);
    b.decrease_indent();
}

/// Rust for the tabs there are.
fn tabs(widget: &Widget, source: Source<'_>) -> String {
    let props = &widget.properties;
    let def = props.referenced_enum.and_then(|id| source.type_system.get_enum(id));
    if let Some(def) = def.filter(|_| source.use_self) {
        return format!("{}::all()", def.name);
    }
    let names = props.picklist_options.iter();
    let names: Vec<_> =
        names.map(|name| format!("\"{}\".to_string()", escape_string_literal(name))).collect();
    match names.is_empty() {
        true => "Vec::<String>::new()".to_string(),
        false => format!("vec![{}]", names.join(", ")),
    }
}

// ── On iced ──────────────────────────────────────────────────────────────────

fn plain_over_page(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let is_dialog = widget.widget_type == WidgetType::Dialog;
    let is_open = source.state(widget, "open", props.overlay_initially_open);
    let close = wants_close(widget, source);

    b.line("iced::widget::stack![");
    b.increase_indent();
    page(b, widget, source);
    b.push(",");
    b.newline();
    b.line(&format!("{is_open}.then(|| iced::widget::opaque(iced::widget::container("));
    b.increase_indent();
    b.line("iced::widget::container(");
    b.increase_indent();
    b.line("iced::widget::column![");
    b.increase_indent();
    b.line(&format!("iced::widget::text(\"{}\").size(18),", escape_string_literal(&props.overlay_title)));
    source.child(b, widget, 1, "iced::widget::text(\"Content\")");
    b.push(",");
    b.newline();
    b.line("iced::widget::row![");
    b.increase_indent();
    for index in 2..widget.children.len() {
        source.child(b, widget, index, "");
        b.push(",");
        b.newline();
    }
    if is_dialog || !props.overlay_hide_close_button {
        b.line(&format!("iced::widget::button(\"Close\").on_press({close}),"));
    }
    b.decrease_indent();
    b.line("]");
    b.line(".spacing(8),");
    b.decrease_indent();
    b.line("]");
    b.line(".spacing(8),");
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    b.dot_method("padding", "16");
    match parts::is_wide(widget) {
        true => {
            b.add_width(Length::Fill);
            b.add_height(props.height);
        }
        false => {
            b.add_width(props.width);
            b.add_height(if is_dialog { Length::Shrink } else { Length::Fill });
        }
    }
    b.dot_method("style", "iced::widget::container::bordered_box");
    b.newline();
    b.decrease_indent();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.push(match (is_dialog, props.drawer_side) {
        (true, _) => ".center(iced::Length::Fill)))",
        (_, OverlayPosition::Top) => ".align_top(iced::Length::Fill)))",
        (_, OverlayPosition::Bottom) => ".align_bottom(iced::Length::Fill)))",
        (_, OverlayPosition::Left) => ".align_left(iced::Length::Fill)))",
        (_, OverlayPosition::Right) => ".align_right(iced::Length::Fill)))",
    });
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push("]");
}

fn plain_snackbar(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    if !source.use_self {
        return page(b, widget, source);
    }
    let dismissed = source.message(widget, "Dismissed");

    b.line("iced::widget::stack![");
    b.increase_indent();
    page(b, widget, source);
    b.push(",");
    b.newline();
    b.line("iced::widget::container(");
    b.increase_indent();
    b.line(&format!(
        "iced::widget::column({}.iter().enumerate().map(|(index, text)| {{",
        source.state(widget, "messages", "")
    ));
    b.increase_indent();
    b.line("iced::widget::container(iced::widget::row![");
    b.increase_indent();
    b.line("iced::widget::text(text).width(iced::Length::Fill),");
    if !props.snackbar_action.is_empty() {
        b.line(&format!(
            "iced::widget::button(\"{}\").on_press({}(index, text.clone())),",
            escape_string_literal(&props.snackbar_action),
            snackbar_action(widget, source)
        ));
    }
    b.line(&format!("iced::widget::button(\"Dismiss\").on_press({dismissed}(index, text.clone())),"));
    b.decrease_indent();
    b.line("].spacing(8))");
    b.line(&format!(
        ".padding(12).width({:?}).style(iced::widget::container::bordered_box).boxed()",
        props.snackbar_width
    ));
    b.decrease_indent();
    b.line("})).spacing(12)");
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    b.dot_method("padding", "20");
    let (is_top, is_left) = parts::corner(props.snackbar_corner);
    b.dot_method(if is_left { "align_left" } else { "align_right" }, "iced::Length::Fill");
    b.dot_method(if is_top { "align_top" } else { "align_bottom" }, "iced::Length::Fill");
    b.newline();
    b.decrease_indent();
    b.decrease_indent();
    b.indent();
    b.push("]");
}

fn plain_tab_bar(b: &mut CodeBuilder, widget: &Widget, source: Source<'_>) {
    let props = &widget.properties;
    let selected = source.state(widget, "selected", "String::new()");
    let select = match source.use_self {
        true => format!("{}(tab)", source.message(widget, "Selected")),
        false => "Message::Noop".to_string(),
    };

    b.line(&format!("iced::widget::row({}.into_iter().map(|tab| {{", tabs(widget, source)));
    b.increase_indent();
    b.line(&format!("let is_selected = tab == {selected};"));
    b.line("iced::widget::button(iced::widget::text(tab.to_string()))");
    b.increase_indent();
    b.line(&format!(".on_press({select})"));
    b.line(".style(if is_selected { iced::widget::button::primary } else { iced::widget::button::text })");
    b.line(".boxed()");
    b.decrease_indent();
    b.decrease_indent();
    b.indent();
    b.push("}))");
    b.increase_indent();
    b.dot_method("spacing", &format!("{:?}", props.spacing));
    add_width(b, props.width, Length::Shrink);
    b.decrease_indent();
}
