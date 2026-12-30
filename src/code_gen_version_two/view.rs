use super::builder::CodeBuilder;
use super::events::{ViewCode, ViewRefInfo};
use super::widgets::generate_widget_code;
use crate::views::theme_and_stylefn_builder::CustomThemes;

pub fn generate_view_method(
    b: &mut CodeBuilder,
    code: &ViewCode<'_>,
    custom_styles: &CustomThemes,
    native_frame_title: Option<&str>,
) {
    b.shown = code.shown();
    let on_moonveil = b.looks.moon().is_some();
    // `Element` on its own is iced's, for the widgets that are drawn in it.
    let element = if on_moonveil { "moonveil::Element" } else { "Element" };

    if code.has_database() {
        // Under the page, whatever that is.
        let (hosted, native) = match on_moonveil {
            true => ("crate::moonveil_theme::hosted", "crate::moonveil_theme::native(page)"),
            false => ("iced::Widget::boxed", "page"),
        };
        b.line(&format!("pub fn view<'a>(&'a self) -> {element}<'a, Message> {{"));
        b.increase_indent();
        b.line("let page = self.page();");
        b.line("let Some(problem) = &self.database_problem else {");
        b.line("    return page;");
        b.line("};");
        b.line("let problem = iced::widget::container(iced::widget::text(problem.as_str()))");
        b.line("    .padding(8)");
        b.line("    .width(iced::Fill)");
        b.line("    .style(iced::widget::container::danger);");
        b.line(&format!("{hosted}(iced::widget::column![{native}, problem])"));
        b.decrease_indent();
        b.line("}");
        b.newline();
        b.line(&format!("fn page<'a>(&'a self) -> {element}<'a, Message> {{"));
    } else {
        b.line(&format!("pub fn view<'a>(&'a self) -> {element}<'a, Message> {{"));
    }
    b.increase_indent();

    if native_frame_title.is_some() {
        b.line(&format!("let content: {element}<'a, Message> ="));
        b.increase_indent();
    }

    let own_page = code.view.is_main.then(|| code.project.route(code.view.id)).flatten();
    if let Some(page) = &own_page {
        b.line("match self.current_view {");
        b.increase_indent();
        b.line(&format!("View::{page} => {{"));
        b.increase_indent();
    }

    // The root is always a Container widget with user-configured properties (width, height, style, etc.)
    // Generate it directly so all its properties are applied.
    generate_widget_code(
        b,
        code.root(),
        code.names(),
        true,
        custom_styles,
        code.types(),
        code.refs(),
    );

    b.push(".boxed()");

    if own_page.is_some() {
        b.newline();
        b.decrease_indent();
        b.line("}");
        generate_other_pages(b, code);
        b.decrease_indent();
        b.indent();
        b.push("}");
    }

    if let Some(title) = native_frame_title {
        b.push(";");
        b.newline();
        b.decrease_indent();
        b.newline();

        let title = super::app::escape_rust_string_literal(title);

        // The frame is drawn in iced's theme, and the project inside it.
        if on_moonveil {
            b.line("let content = crate::moonveil_theme::native(content);");
            b.line("crate::moonveil_theme::hosted({");
            b.increase_indent();
        }
        let (native, native_end) = match on_moonveil {
            true => ("crate::moonveil_theme::native(", ")"),
            false => ("", ".boxed()"),
        };

        match &code.project.title_bar {
            // `decorate` is the single-window shorthand, but it passes no
            // title-bar content — so a project with content takes the long
            // form, looking the window up the same way `decorate` does.
            Some(title_bar) => {
                b.line(&format!(
                    "let title_bar = {native}self.{}.view().map(Message::{}){native_end};",
                    title_bar.field_name,
                    title_bar.variant
                ));
                b.newline();
                b.line("match self.frame.primary_window() {");
                b.increase_indent();
                b.line("Some(window) => self.frame.view(");
                b.increase_indent();
                b.line("window,");
                b.line(&format!("\"{title}\","));
                b.line("None,");
                b.line("Some(title_bar),");
                b.line("content,");
                b.line("Message::Frame,");
                b.decrease_indent();
                b.line("),");
                b.line("None => content,");
                b.decrease_indent();
                b.line("}");
            }

            None => {
                b.line(&format!(
                    "self.frame.decorate(\"{title}\", content, Message::Frame)"
                ));
            }
        }

        if on_moonveil {
            b.decrease_indent();
            b.line("})");
        }
    } else {
        b.newline();
    }

    b.decrease_indent();
    b.line("}");
}

/// What the window shows on every page but the main view's own.
fn generate_other_pages(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    let project = code.project;
    for page in project.routes.iter().filter(|page| **page != code.view.id) {
        let route = project.route(*page).expect("it is one of the routes");
        let (field, sends) = match project.pages.iter().find(|held| held.view_id == *page) {
            Some(held) => (held.field_name.clone(), format!("Message::{}", held.variant)),
            None => {
                // One a page switcher holds already.
                let held = code
                    .refs()
                    .iter()
                    .flat_map(ViewRefInfo::held)
                    .find_map(|(id, held)| (id == *page).then_some(held))
                    .expect("a page is held one way or the other");
                let sends = format!(
                    "|message| Message::ViewMessages(ViewMessages::{}(message))",
                    held.variant
                );
                (held.field_name, sends)
            }
        };
        b.line(&format!("View::{route} => self.{field}.view().map({sends}).boxed(),"));
    }
}
