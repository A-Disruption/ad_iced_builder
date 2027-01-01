//! The strip under the preview that shows the running project's state.

use crate::icon;
use crate::logic::Run;
use crate::logic::run::Problem;
use crate::logic::script::Origin;
use crate::views::preview::Message;
use iced::Widget as _;
use crate::ui;
use crate::ui::widget::{button, column, container, row, rule, scrollable, space, text};
use iced::widget::text::Wrapping;
use iced::{Alignment, Element, Font, Length};

const HEIGHT: f32 = 190.0;

/// Where a problem is, in words.
fn place(run: &Run, problem: &Problem) -> Option<String> {
    let name = |view| run.views.get(view).map_or("a view", |view| view.name.as_str());
    Some(match problem.origin.as_ref()? {
        Origin::Field { view, name: field } => {
            format!("Starting value of {field}, {}", name(view))
        }
        Origin::Shown { view, code } => format!("{code}, {}", name(view)),
        Origin::Flow { flow, .. } => format!("Flow {}", run.flow_name(*flow)),
    })
}

pub fn view(run: &Run) -> Element<'_, Message> {
    let problems: Vec<_> = run.problems().collect();
    let note = match (problems.len(), run.restarted) {
        (0, true) => "Started over, because the state changed",
        (0, false) => "",
        _ if run.is_stuck() => "Nothing runs until this is put right",
        (1, _) => "1 problem",
        _ => "Several problems",
    };

    let bar = row![
        button(
            row![
                if run.panel_open { icon::chevron_down() } else { icon::chevron_up() }.size(ui::SMALL),
                text("State").size(ui::SMALL),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        )
        .style(button::text)
        .padding([4, 8])
        .on_press(Message::PanelToggled),
        text(note).size(ui::SMALL).style(match problems.is_empty() {
            true => text::secondary,
            false => text::danger,
        }),
        space::horizontal(),
        button(text("Restart").size(ui::SMALL))
            .style(button::subtle)
            .padding([4, 8])
            .on_press(Message::Restart),
    ]
    .spacing(8)
    .padding([2, 6])
    .align_y(Alignment::Center);

    if !run.panel_open {
        return container(bar).style(container::dark).width(Length::Fill).boxed();
    }

    let mut content = column![].spacing(4).padding([6, 14]).width(Length::Fill);
    for problem in problems {
        let words = match place(run, problem) {
            Some(place) => format!("{place}: {}", problem.text),
            None => problem.text.clone(),
        };
        content = content.push(text(words).size(ui::SMALL).style(text::danger).boxed());
    }

    let views = run.state();
    if views.is_empty() {
        content = content.push(
            text("Nothing to keep yet. Add an input, or a field to a page's state.")
                .size(ui::SMALL)
                .style(text::secondary)
                .boxed(),
        );
    }
    let several = views.len() > 1;
    for (view, fields) in views {
        if several {
            content = content.push(text(view.to_string()).size(ui::SMALL).style(text::secondary).boxed());
        }
        for field in fields {
            content = content.push(
                row![
                    text(field.name).size(ui::SMALL).font(Font::MONOSPACE).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(3)),
                    text(field.ty)
                        .size(ui::SMALL)
                        .font(Font::MONOSPACE)
                        .style(text::secondary)
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::FillPortion(2)),
                    text(field.value)
                        .size(ui::SMALL)
                        .font(Font::MONOSPACE)
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::FillPortion(5)),
                ]
                .spacing(10)
                .boxed(),
            );
        }
    }

    container(column![
        bar,
        rule::horizontal(1),
        scrollable(content).width(Length::Fill).height(Length::Fill),
    ])
    .style(container::dark)
    .width(Length::Fill)
    .height(HEIGHT)
    .boxed()
}
