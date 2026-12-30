use iced::Widget as _;
use iced::widget::{button, column, container, row, rule, space, tooltip};
use iced::{Element, Length, Theme};

use crate::icon;
use crate::styles;

#[derive(Debug, Clone)]
pub enum Message {
    ActiveView(ViewSelection),
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
}

pub fn navigation_bar<'a>(
    selected_view: &'a ViewSelection,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let background = theme
        .palette()
        .background
        .weakest
        .color
        .scale_alpha(0.5);

    container(column![
        row![
            //button(icon::house().center())
            button(icon::house().center())
                .width(35)
                .style(if *selected_view == ViewSelection::Main {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::Main)),
            button(icon::workflow().center())
                .width(35)
                .style(if *selected_view == ViewSelection::Actions {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::Actions)),
            button(icon::database().center())
                .width(35)
                .style(if *selected_view == ViewSelection::Schema {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::Schema)),
            button(icon::blocks().center())
                .width(35)
                .style(if *selected_view == ViewSelection::EnumBuilder {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::EnumBuilder)),
            button(icon::swatch_book().center())
                .width(35)
                .style(if *selected_view == ViewSelection::Design {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::Design)),
            button(icon::palette().center())
                .width(35)
                .style(if *selected_view == ViewSelection::ThemeBuilder {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::ThemeBuilder)),
            button(icon::code().center())
                .width(35)
                .style(if *selected_view == ViewSelection::Code {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::Code)),
            space::horizontal(),
            tooltip(
                button(icon::file_plus().center())
                    .width(35)
                    .style(button::text)
                    .on_press(Message::NewProject),
                "New project",
            )
            .position(tooltip::Position::Bottom),
            tooltip(
                button(icon::folder_open().center())
                    .width(35)
                    .style(button::text)
                    .on_press(Message::OpenProject),
                "Open project",
            )
            .position(tooltip::Position::Bottom),
            tooltip(
                button(icon::save().center())
                    .width(35)
                    .style(button::text)
                    .on_press(Message::SaveProject),
                "Save (Ctrl+S)",
            )
            .position(tooltip::Position::Bottom),
            tooltip(
                button(icon::save_all().center())
                    .width(35)
                    .style(button::text)
                    .on_press(Message::SaveProjectAs),
                "Save As… (Ctrl+Shift+S)",
            )
            .position(tooltip::Position::Bottom),
            //button(icon::settings().center())
            button(icon::settings().center())
                .width(35)
                .style(if *selected_view == ViewSelection::Settings {
                    styles::button::selected_text
                } else {
                    button::text
                })
                .on_press(Message::ActiveView(ViewSelection::Settings)),
        ]
        .spacing(2.5),
        rule::horizontal(1).style(styles::rule::rule_strong),
        rule::horizontal(1).style(styles::rule::rule_weak),
    ])
    .style(move |_| container::Style {
        background: Some(iced::Background::from(background)),
        ..container::Style::default()
    })
    .center_y(Length::Fixed(35.0))
    .width(Length::Fill)
    .boxed()
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum ViewSelection {
    #[default]
    Main,
    Actions,
    Code,
    /// Which design system the project is on, and its settings.
    Design,
    ThemeBuilder,
    /// State, structs and enums as tables.
    Schema,
    EnumBuilder,
    Settings,
}
