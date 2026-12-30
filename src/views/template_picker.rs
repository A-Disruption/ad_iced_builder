//! The `+` above the views: a new view, blank or from a template.

use iced::widget::{button, column, container, row, rule, scrollable, text};
use iced::{Alignment, Element, Length, Widget as _, padding};

use uuid::Uuid;
use widgets::anchor::{Align, Side};
use widgets::popover::popover;

use crate::icon;
use crate::enum_builder::TypeSystem;
use crate::templates::from_struct::Shape;
use crate::templates::{Place, Template, TemplateId};

const WIDTH: f32 = 300.0;
const MAX_HEIGHT: f32 = 460.0;

#[derive(Debug, Clone)]
pub enum Message {
    /// Ignored: the popover itself says when it opens. See
    /// [`widget_picker::Message::TriggerPressed`](super::widget_picker::Message::TriggerPressed).
    TriggerPressed,
    Toggled(bool),
    Blank,
    Picked(TemplateId),
    /// A page made from a struct.
    FromStruct(Uuid, Shape),
}

pub fn view<'a>(
    templates: &'a [Template],
    types: &'a TypeSystem,
    is_open: bool,
) -> Element<'a, Message> {
    let trigger = button(icon::plus())
        .style(button::text)
        .on_press(Message::TriggerPressed);

    popover(trigger, content(templates, types))
        .open(is_open)
        .side(Side::Bottom)
        .align(Align::End)
        .min_width(WIDTH)
        .max_width(WIDTH)
        .dismiss_on_outside_press(true)
        .on_toggle(Message::Toggled)
        .boxed()
}

fn content<'a>(templates: &'a [Template], types: &'a TypeSystem) -> Element<'a, Message> {
    let mut list = column![
        entry("Blank", "An empty view", Message::Blank),
        rule::horizontal(1).boxed(),
    ]
    .spacing(2);

    for (heading, places) in [
        ("Pages", &[Place::Shell, Place::Page][..]),
        ("Sections, on a page of their own", &[Place::Section]),
    ] {
        let mut entries = templates
            .iter()
            .filter(|template| places.contains(&template.place))
            .peekable();
        if entries.peek().is_none() {
            continue;
        }

        list = list.push(title(heading));
        list = list.extend(entries.map(|template| {
            entry(
                &template.name,
                &template.about,
                Message::Picked(template.id.clone()),
            )
        }));
    }

    let mut structs: Vec<_> = types.structs.values().collect();
    structs.sort_by(|a, b| a.name.cmp(&b.name));
    if !structs.is_empty() {
        list = list.push(title("Pages from your data"));
    }
    list = list.extend(structs.into_iter().map(|def| {
        let shapes = Shape::ALL.map(|shape| {
            button(text(shape.label()).size(11))
                .style(button::secondary)
                .padding([3, 6])
                .on_press(Message::FromStruct(def.id, shape))
                .boxed()
        });
        row![text(&def.name).size(13).width(Length::Fill), row(shapes).spacing(3)]
            .align_y(Alignment::Center)
            .padding([3, 6])
            .boxed()
    }));

    // Short enough for most windows; the rest can scroll.
    container(scrollable(list))
        .height(Length::Fit.max(MAX_HEIGHT))
        .boxed()
}

fn title<'a>(heading: &'a str) -> Element<'a, Message> {
    container(text(heading).size(10).style(text::secondary))
        .padding(padding::top(6).bottom(2))
        .boxed()
}

fn entry<'a>(name: &'a str, about: &'a str, message: Message) -> Element<'a, Message> {
    button(
        column![text(name).size(13), text(about).size(11).style(text::secondary)].spacing(1),
    )
    .style(button::text)
    .padding([4, 6])
    .width(Length::Fill)
    .on_press(message)
    .boxed()
}
