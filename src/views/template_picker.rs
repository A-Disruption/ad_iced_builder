//! The `+` above the views: a new view, blank or from a template.

use iced::widget::{button, column, container, rule, scrollable, text};
use iced::{Element, Length, Widget as _, padding};

use widgets::anchor::{Align, Side};
use widgets::popover::popover;

use crate::icon;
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
}

pub fn view<'a>(templates: &'a [Template], is_open: bool) -> Element<'a, Message> {
    let trigger = button(icon::plus())
        .style(button::text)
        .on_press(Message::TriggerPressed);

    popover(trigger, content(templates))
        .open(is_open)
        .side(Side::Bottom)
        .align(Align::End)
        .min_width(WIDTH)
        .max_width(WIDTH)
        .dismiss_on_outside_press(true)
        .on_toggle(Message::Toggled)
        .boxed()
}

fn content<'a>(templates: &'a [Template]) -> Element<'a, Message> {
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

        list = list.push(
            container(text(heading).size(10).style(text::secondary))
                .padding(padding::top(6).bottom(2))
                .boxed(),
        );
        list = list.extend(entries.map(|template| {
            entry(
                &template.name,
                &template.about,
                Message::Picked(template.id.clone()),
            )
        }));
    }

    // Short enough for most windows; the rest can scroll.
    container(scrollable(list))
        .height(Length::Fit.max(MAX_HEIGHT))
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
