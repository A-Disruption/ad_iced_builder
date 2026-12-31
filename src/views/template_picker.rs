//! The `+` above the views: a new view, blank or from a template.

use crate::ui;
use crate::ui::widget::{button, checkbox, column, container, row, rule, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Widget as _, padding};

use uuid::Uuid;
use widgets::anchor::{Align, Side};
use widgets::popover::popover;

use crate::icon;
use crate::enum_builder::TypeSystem;
use crate::templates::from_struct::Shape;
use crate::templates::whole::Brings;
use crate::templates::{Place, Template, TemplateId};

pub const SAVE_INPUT_ID: &str = "template-name";
const WIDTH: f32 = 300.0;
const MAX_HEIGHT: f32 = 460.0;

#[derive(Debug, Default)]
pub struct State {
    open: bool,
    /// The user's template that would go for good on the next press.
    removing: Option<TemplateId>,
    /// What the selected widget would be saved as, while that is being asked.
    pub saving: Option<String>,
    /// What comes along with it.
    pub brings: Brings,
    /// The names of the pages it leads to, whether they come along or not.
    pub leads_to: Vec<String>,
    /// Whether those stay behind.
    pub alone: bool,
    /// Why the user's templates could not be read or saved.
    pub problem: Option<String>,
}

impl State {
    pub fn toggle(&mut self, open: bool) {
        self.open = open;
        self.removing = None;
    }

    pub fn ask_to_remove(&mut self, id: TemplateId) {
        self.removing = Some(id);
    }
}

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
    /// Asks before removing one of the user's templates.
    AskToRemove(TemplateId),
    Remove(TemplateId),
    /// Opens or closes the question what to save the selected widget as.
    SaveToggled(bool),
    SaveAs(String),
    /// Whether the pages it leads to come along.
    WithPages(bool),
    Save,
}

pub fn view<'a>(
    templates: &'a [Template],
    types: &'a TypeSystem,
    state: &'a State,
) -> Element<'a, Message> {
    let trigger = button(icon::plus())
        .style(button::text)
        .on_press(Message::TriggerPressed);

    popover(trigger, content(templates, types, state))
        .open(state.open)
        .side(Side::Bottom)
        .align(Align::End)
        .min_width(WIDTH)
        .max_width(WIDTH)
        .dismiss_on_outside_press(true)
        .on_toggle(Message::Toggled)
        .boxed()
}

fn content<'a>(templates: &'a [Template], types: &'a TypeSystem, state: &'a State) -> Element<'a, Message> {
    let mut list = column![
        entry("Blank", "An empty view", Message::Blank),
        rule::horizontal(1).boxed(),
    ]
    .spacing(2);

    // What belongs to this user comes before what everyone has.
    let mut structs: Vec<_> = types.structs.values().collect();
    structs.sort_by(|a, b| a.name.cmp(&b.name));
    if !structs.is_empty() {
        list = list.push(title("Pages from your data"));
    }
    list = list.extend(structs.into_iter().map(|def| {
        let shapes = Shape::ALL.map(|shape| {
            button(text(shape.label()).size(ui::SMALL))
                .style(button::secondary)
                .padding([3, 6])
                .on_press(Message::FromStruct(def.id, shape))
                .boxed()
        });
        row![text(&def.name).size(ui::BODY).width(Length::Fill), row(shapes).spacing(3)]
            .align_y(Alignment::Center)
            .padding([3, 6])
            .boxed()
    }));

    let mut own = templates.iter().filter(|template| template.is_own()).peekable();
    if own.peek().is_some() {
        list = list.push(title("Your templates"));
    }
    list = list.extend(own.map(|template| {
        let id = template.id.clone();
        let remove = if state.removing.as_ref() == Some(&id) {
            button(text("Remove for good").size(ui::SMALL))
                .style(button::danger)
                .padding([3, 6])
                .on_press(Message::Remove(id))
        } else {
            button(icon::trash_2().size(ui::BODY))
                .style(button::text)
                .padding(4)
                .on_press(Message::AskToRemove(id))
        };
        row![
            entry(&template.name, &template.about, Message::Picked(template.id.clone())),
            remove.boxed(),
        ]
        .align_y(Alignment::Center)
        .boxed()
    }));
    if let Some(problem) = &state.problem {
        list = list.push(text(problem).size(ui::SMALL).style(text::danger).boxed());
    }

    for (heading, places) in [
        ("Pages", &[Place::Shell, Place::Page][..]),
        ("Sections, on a page of their own", &[Place::Section]),
    ] {
        let mut entries = templates
            .iter()
            .filter(|template| !template.is_own() && places.contains(&template.place))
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

    // Short enough for most windows; the rest can scroll.
    container(scrollable(list).spacing(4))
        .height(Length::Fit.max(MAX_HEIGHT))
        .boxed()
}

/// The button that saves the selected widget as a template.
pub fn save<'a>(state: &'a State) -> Element<'a, Message> {
    let trigger = button(icon::layout_template().size(ui::BODY))
        .style(button::text)
        .padding(4)
        .on_press(Message::TriggerPressed);

    let name = state.saving.as_deref().unwrap_or_default();
    let can_save = !name.trim().is_empty();
    let mut question = column![
        text("Save as a template").size(ui::BODY).boxed(),
        text(brings(&state.brings)).size(ui::SMALL).style(text::secondary).boxed(),
        row![
            text_input("Name", name)
                .id(SAVE_INPUT_ID)
                .on_input(Message::SaveAs)
                .on_submit_maybe(can_save.then_some(Message::Save))
                .size(ui::BODY)
                .padding(5),
            button(text("Save").size(ui::BODY))
                .padding([5, 10])
                .on_press_maybe(can_save.then_some(Message::Save)),
        ]
        .spacing(4)
        .boxed(),
    ]
    .spacing(6);
    if !state.leads_to.is_empty() {
        let label = format!("With the pages it leads to: {}", state.leads_to.join(", "));
        question = question.push(
            checkbox(!state.alone).label(label).text_size(ui::SMALL).on_toggle(Message::WithPages).boxed(),
        );
    }
    if let Some(problem) = &state.problem {
        question = question.push(text(problem).size(ui::SMALL).style(text::danger).boxed());
    }

    popover(trigger, question)
        .open(state.saving.is_some())
        .side(Side::Bottom)
        .align(Align::End)
        .min_width(260.0)
        .max_width(260.0)
        .dismiss_on_outside_press(true)
        .on_toggle(Message::SaveToggled)
        .boxed()
}

/// What a template takes along, in words.
fn brings(brings: &Brings) -> String {
    let count = |number: usize, one: &str| match number {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{number} {one}s")),
    };
    let all: Vec<String> = [
        count(brings.flows, "flow"),
        count(brings.state, "field of state").map(|text| text.replace("states", "state").replace("field ", if brings.state == 1 { "field " } else { "fields " })),
        count(brings.types, "type"),
    ]
    .into_iter()
    .flatten()
    .collect();
    match &all[..] {
        [] => "With everything in it, for any project.".to_string(),
        [one] => format!("With everything in it and {one}."),
        [first @ .., last] => format!("With everything in it, {} and {last}.", first.join(", ")),
    }
}

fn title<'a>(heading: &'a str) -> Element<'a, Message> {
    container(text(heading).size(ui::SMALL).style(text::secondary))
        .padding(padding::top(6).bottom(2))
        .boxed()
}

fn entry<'a>(name: &'a str, about: &'a str, message: Message) -> Element<'a, Message> {
    button(
        column![text(name).size(ui::BODY), text(about).size(ui::SMALL).style(text::secondary)].spacing(1),
    )
    .style(button::text)
    .padding([4, 6])
    .width(Length::Fill)
    .on_press(message)
    .boxed()
}
