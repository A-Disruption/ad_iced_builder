//! What is around every page: the pages themselves down the left, and the
//! project across the top.

use iced::Widget as _;
use iced::{Alignment, Element, Length, Theme};

use crate::icon;
use crate::ui;
use crate::views::editor_panes::{PaneKind, Shown};
use crate::ui::widget::{Text, button, column, container, hint, row, rule, space, text, tooltip};

/// How wide the pages are down the left.
const WIDTH: f32 = 84.0;

#[derive(Debug, Clone)]
pub enum Message {
    ActiveView(ViewSelection),
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    ForAnAi,
    /// Shows or hides a pane of the editor.
    Pane(PaneKind),
}

/// How the project on screen stands to its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// It has no file yet.
    Never,
    Changed,
    Yes,
}

impl Saved {
    fn label(self) -> &'static str {
        match self {
            Saved::Never => "Not saved yet",
            Saved::Changed => "Unsaved changes",
            Saved::Yes => "Saved",
        }
    }
}

/// The pages, by name.
pub fn pages<'a>(current: &ViewSelection) -> Element<'a, Message> {
    let page = |icon: Text<'a, Theme>, name: &'static str, page: ViewSelection| {
        let is_open = *current == page;
        // The bar that marks the open page is there for every one, so that
        // nothing moves when another is opened.
        row![
            container(space()).width(3).height(24).style(move |theme: &Theme| {
                let style = container::Style { border: iced::border::rounded(2), ..Default::default() };
                match is_open {
                    true => style.background(theme.palette().primary.base.color),
                    false => style,
                }
            }),
            button(
                column![icon.size(18), text(name).size(ui::SMALL)]
                    .spacing(4)
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
            )
            .padding([8, 0])
            .width(Length::Fill)
            .style(button::choice(is_open))
            .on_press(Message::ActiveView(page)),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
    };

    container(
        column![
            page(icon::house(), "Editor", ViewSelection::Main),
            page(icon::workflow(), "Flows", ViewSelection::Actions),
            page(icon::database(), "Data", ViewSelection::Schema),
            page(icon::swatch_book(), "Design", ViewSelection::Design),
            page(icon::palette(), "Styles", ViewSelection::ThemeBuilder),
            page(icon::code(), "Code", ViewSelection::Code),
            space::vertical(),
            page(icon::settings(), "Settings", ViewSelection::Settings),
        ]
        .spacing(4),
    )
    .padding(iced::padding::vertical(8).left(2).right(6))
    .width(WIDTH)
    .height(Length::Fill)
    .style(container::canvas)
    .boxed()
}

/// The project: what it is called, whether it is saved, and its file. In the
/// editor, `panes` says which of its panes are on screen.
pub fn project<'a>(name: String, saved: Saved, panes: Option<Shown>) -> Element<'a, Message> {
    let action = |icon: Text<'a, Theme>, about: &'static str, message| {
        hint(
            button(icon.size(16).center()).width(32).padding(7).style(button::text).on_press(message),
            about,
        )
        .position(tooltip::Position::Bottom)
    };
    let state = text(saved.label()).size(ui::SMALL).style(match saved {
        Saved::Changed => text::warning,
        Saved::Never | Saved::Yes => text::secondary,
    });

    let panes = panes.map(|shown| {
        let all = PaneKind::ALL.map(|kind| {
            let on = shown.has(kind);
            let last = on && shown.panes().count() == 1;
            button(text(kind.title()).size(ui::BODY))
                .padding([4, 10])
                .style(button::choice(on))
                .on_press_maybe((!last).then_some(Message::Pane(kind)))
                .boxed()
        });
        row![text("Show").size(ui::SMALL).style(text::secondary).boxed(), row(all).spacing(2).boxed()]
            .push(container(rule::vertical(1)).height(18).boxed())
            .spacing(8)
            .align_y(Alignment::Center)
    });

    column![
        container(
            row![
                row![text(name).size(ui::BODY), state].spacing(12).align_y(Alignment::Center),
                space::horizontal(),
                panes,
                action(icon::file_plus(), "New project", Message::NewProject),
                action(icon::folder_open(), "Open project (Ctrl+O)", Message::OpenProject),
                action(icon::save(), "Save (Ctrl+S)", Message::SaveProject),
                action(icon::save_all(), "Save as… (Ctrl+Shift+S)", Message::SaveProjectAs),
                container(rule::vertical(1)).height(18),
                action(icon::bot(), "Let an AI work on this project", Message::ForAnAi),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(iced::padding::vertical(4).left(14).right(8))
        .style(container::canvas)
        .width(Length::Fill),
        rule::horizontal(1),
    ]
    .boxed()
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum ViewSelection {
    #[default]
    Main,
    Actions,
    /// The code that is generated, and where to export it.
    Code,
    /// Which design system the project is on, and its settings.
    Design,
    ThemeBuilder,
    /// State, structs and enums as tables.
    Schema,
    Settings,
}
