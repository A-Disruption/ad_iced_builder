use iced::Widget as _;
use crate::code_gen_version_two::helpers::internal_overlay;
use crate::icon;
use crate::views::widget_tree::Message;
use crate::ui;
use crate::ui::widget::{hint, 
    button, checkbox, column, row, rule, scrollable, space, text, text_editor, text_input, tooltip,
};
use iced::{Alignment, Element, Length, Padding};
use std::collections::HashMap;
use std::sync::Arc;
use tree_sitter_highlighter::{TreeSitterIcedHighlighter, TsSettings};

/// What the bar for exporting shows.
pub struct ExportBar<'a> {
    pub state: &'a crate::export::State,
    pub name: &'a str,
    /// How many starting rows there are, if the application has a database.
    pub rows: Option<usize>,
    pub with_rows: bool,
}

fn export_bar<'a>(bar: ExportBar<'a>) -> Element<'a, Message> {
    use crate::export::Message as Export;

    let send = Message::Export;
    let rows = bar.rows.map(|rows| {
        hint(
            checkbox(bar.with_rows)
                .label(format!("With the {rows} starting rows"))
                .size(ui::TITLE)
                .text_size(ui::BODY)
                .on_toggle(move |with| send(Export::WithRows(with))),
            "Copied once, when the application first starts. Anybody who has it can read them",
        )
        .position(tooltip::Position::Bottom)
        .boxed()
    });
    let main = row![
        text("Name").size(ui::BODY),
        text_input("App", bar.name).on_input(move |name| send(Export::Name(name))).size(ui::BODY).width(200),
    ]
    .extend(rows)
    .push(space::horizontal().boxed())
    .push(button(text("Export…").size(ui::BODY)).on_press(send(Export::Choose)).boxed())
    .spacing(10)
    .align_y(Alignment::Center);

    let note = bar.state.note.as_ref().map(|(bad, note)| {
        let style = if *bad { text::danger } else { text::secondary };
        text(note).size(ui::SMALL).style(style).boxed()
    });
    let changed = (!bar.state.changed.is_empty()).then(|| {
        let words = format!(
            "Changed by hand since the last export: {}. Exporting replaces them.",
            bar.state.changed.join(", ")
        );
        row![
            text(words).size(ui::BODY).width(Length::Fill),
            button(text("Replace").size(ui::BODY)).style(button::danger).on_press(send(Export::Replace)),
            button(text("Cancel").size(ui::BODY)).style(button::text).on_press(send(Export::Cancel)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .boxed()
    });
    column![main].extend(note).extend(changed).spacing(8).padding([0, 10]).boxed()
}

pub fn view<'a>(
    export: Option<ExportBar<'a>>,
    generated_files: &HashMap<String, String>,
    current_filename: &str,
    code_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    // Sort filenames for better UX (main.rs, types.rs, then alphabetical)
    let mut filenames: Vec<String> = generated_files.keys().cloned().collect();
    filenames.sort_by(|a, b| match (a.as_str(), b.as_str()) {
        ("main.rs", _) => std::cmp::Ordering::Less,
        (_, "main.rs") => std::cmp::Ordering::Greater,
        ("types.rs", _) => std::cmp::Ordering::Less,
        (_, "types.rs") => std::cmp::Ordering::Greater,
        (a, b) => a.cmp(b),
    });

    // Get code string for copy button
    let code_string = generated_files
        .get(current_filename)
        .or_else(|| generated_files.get("main.rs"))
        .cloned()
        .unwrap_or_default();

    let file_tabs = row(filenames.into_iter().map(|filename| {
        let is_selected = &filename == current_filename;

        button(text(filename.clone()).size(ui::BODY))
            .style(button::choice(is_selected))
            .padding(Padding::new(5.0).horizontal(10.0))
            .on_press(Message::CodeTabSelected(filename))
            .boxed()
    }))
    .spacing(5)
    .align_y(Alignment::Center);

    let settings = TsSettings {
        text: Arc::<str>::from(code_content.text().as_str()),
    };

    column![].extend(export.map(export_bar)).extend([
        row![
            scrollable(file_tabs)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new()
                ))
                .width(Length::Fill),
            space::horizontal().width(20),
        ]
        .align_y(Alignment::Center)
        .padding(Padding::new(0.0).horizontal(10.0))
        .height(Length::Shrink)
        .boxed(),
        rule::horizontal(1).boxed(),
        // Code Content
        internal_overlay(
            text_editor(code_content)
                .highlight_with::<TreeSitterIcedHighlighter>(
                    settings,
                    ui::code,
                )
                .on_action(Message::CodeViewEdit)
                .height(Length::Fill)
                .style(text_editor::code)
                .size(ui::BODY),
            tooltip(
                button(icon::copy())
                    .style(button::text)
                    .on_press(Message::CopyCode(code_string)),
            "Copy current file",
        )
            .position(tooltip::Position::Left),
        )
        .boxed(),
    ])
    .spacing(10)
    .padding(10)
    .boxed()
}
