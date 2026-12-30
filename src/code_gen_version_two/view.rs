use super::builder::CodeBuilder;
use super::events::{TitleBarInfo, ViewRefInfo};
use super::widgets::generate_widget_code;
use crate::data_structures::types::types::{Widget, WidgetId};
use crate::enum_builder::TypeSystem;
use crate::views::theme_and_stylefn_builder::CustomThemes;
use std::collections::HashMap;

pub fn generate_view_method(
    b: &mut CodeBuilder,
    root: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
    native_frame_title: Option<&str>,
    title_bar: Option<&TitleBarInfo>,
) {
    let on_moonveil = b.looks.moon().is_some();
    // `Element` on its own is iced's, for the widgets that are drawn in it.
    let element = if on_moonveil { "moonveil::Element" } else { "Element" };

    b.line(&format!("pub fn view<'a>(&'a self) -> {element}<'a, Message> {{"));
    b.increase_indent();

    if native_frame_title.is_some() {
        b.line(&format!("let content: {element}<'a, Message> ="));
        b.increase_indent();
    }

    // The root is always a Container widget with user-configured properties (width, height, style, etc.)
    // Generate it directly so all its properties are applied.
    generate_widget_code(b, root, names, true, custom_styles, type_system, view_refs);

    b.push(".boxed()");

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

        match title_bar {
            // `decorate` is the single-window shorthand, but it passes no
            // title-bar content — so a project with content takes the long
            // form, looking the window up the same way `decorate` does.
            Some(title_bar) => {
                b.line(&format!(
                    "let title_bar = {native}self.{}.view().map(Message::{}){native_end};",
                    title_bar.field_name,
                    title_bar.message_variant()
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
