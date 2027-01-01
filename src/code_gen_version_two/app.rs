use super::builder::CodeBuilder;
use super::events::ViewCode;
use super::window_settings::{generate_window_settings, window_settings_are_default};
use super::{events, view};
use crate::action_system::flow::{AppFlow, Trigger};
use crate::data_structures::types::type_implementations::DatePickerSelectionMode;
use crate::data_structures::types::types::{Widget, WidgetType, WindowConfig};
use crate::views::theme_and_stylefn_builder::CustomThemes;
use iced::Theme;

pub(crate) fn escape_rust_string_literal(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

fn widget_tree_contains_type(widget: &Widget, target: WidgetType) -> bool {
    widget.widget_type == target
        || widget
            .children
            .iter()
            .any(|child| widget_tree_contains_type(child, target))
}

fn date_picker_parse_expr(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "None".to_string()
    } else {
        format!(
            "widgets::date_picker::Date::parse_from_str(\"{}\", \"%Y-%m-%d\").ok()",
            escape_rust_string_literal(trimmed)
        )
    }
}

pub(crate) fn date_picker_selection_initializer(
    mode: DatePickerSelectionMode,
    single: &str,
    range_start: &str,
    range_end: &str,
) -> String {
    match mode {
        DatePickerSelectionMode::Single => {
            let trimmed = single.trim();
            if trimmed.is_empty() {
                "widgets::date_picker::DateSelection::single()".to_string()
            } else {
                format!(
                    "widgets::date_picker::Date::parse_from_str(\"{}\", \"%Y-%m-%d\").ok().map(widgets::date_picker::DateSelection::with_date).unwrap_or_else(widgets::date_picker::DateSelection::single)",
                    escape_rust_string_literal(trimmed)
                )
            }
        }
        DatePickerSelectionMode::Range => format!(
            "match ({}, {}) {{ (Some(start), Some(end)) => widgets::date_picker::DateSelection::with_range(start, end), (start, end) => widgets::date_picker::DateSelection::Range {{ start, end }}, }}",
            date_picker_parse_expr(range_start),
            date_picker_parse_expr(range_end)
        ),
    }
}

fn generate_date_picker_button_label_method(b: &mut CodeBuilder) {
    b.line("fn date_picker_button_label(");
    b.increase_indent();
    b.line("selection: &widgets::date_picker::DateSelection,");
    b.line("time: widgets::date_picker::TimeSelection,");
    b.line("placeholder: &str,");
    b.line("show_time: bool,");
    b.decrease_indent();
    b.line(") -> String {");
    b.increase_indent();
    b.line("let format_time = |time: widgets::date_picker::TimeSelection| {");
    b.increase_indent();
    b.line("let is_pm = time.hour >= 12;");
    b.line("let hour = match time.hour % 12 {");
    b.increase_indent();
    b.line("0 => 12,");
    b.line("value => value,");
    b.decrease_indent();
    b.line("};");
    b.line("format!(\"{:02}:{:02} {}\", hour, time.minute, if is_pm { \"PM\" } else { \"AM\" })");
    b.decrease_indent();
    b.line("};");
    b.line("let append_time = |base: String| {");
    b.increase_indent();
    b.line("if show_time {");
    b.increase_indent();
    b.line("format!(\"{} {}\", base, format_time(time))");
    b.decrease_indent();
    b.line("} else {");
    b.increase_indent();
    b.line("base");
    b.decrease_indent();
    b.line("}");
    b.decrease_indent();
    b.line("};");
    b.line("match selection {");
    b.increase_indent();
    b.line("widgets::date_picker::DateSelection::Single(Some(date)) => {");
    b.increase_indent();
    b.line("append_time(date.format(\"%m/%d/%Y\").to_string())");
    b.decrease_indent();
    b.line("}");
    b.line("widgets::date_picker::DateSelection::Range {");
    b.increase_indent();
    b.line("start: Some(start),");
    b.line("end: Some(end),");
    b.decrease_indent();
    b.line("} => append_time(format!(\"{} -> {}\", start.format(\"%m/%d/%Y\"), end.format(\"%m/%d/%Y\"))),");
    b.line("widgets::date_picker::DateSelection::Range {");
    b.increase_indent();
    b.line("start: Some(start),");
    b.line("end: None,");
    b.decrease_indent();
    b.line("} => append_time(format!(\"{} -> ...\", start.format(\"%m/%d/%Y\"))),");
    b.line("_ => placeholder.to_string(),");
    b.decrease_indent();
    b.line("}");
    b.decrease_indent();
    b.line("}");
}

pub fn generate_app_struct(b: &mut CodeBuilder, code: &ViewCode<'_>, struct_name: &str) {
    b.newline();
    let visible = if code.view.is_main { "" } else { "pub " };
    b.line(&format!("{visible}struct {struct_name} {{"));
    b.increase_indent();

    if code.uses_native_frame {
        b.line("/// The window's own title bar, drawn rather than asked of the platform.");
        b.line("frame: NativeFrame,");
    }
    for held in code.held() {
        b.line(&format!("{}: {},", held.field_name, held.struct_name));
    }
    if starts_on(code).is_some() {
        b.line("/// The page in the window.");
        b.line("current_view: View,");
    }
    if code.has_database() {
        b.line("/// What went wrong the last time something was loaded or saved.");
        b.line("database_problem: Option<String>,");
    }
    for state in code.project.state(code.view.id) {
        b.line(&state.field.declaration());
    }
    for widget in code.snackbars() {
        let name = super::builder::to_snake_case(&code.names()[&widget.id]);
        b.line(&format!("{name}_cards: crate::moonveil_state::Cards<Message>,"));
    }
    b.decrease_indent();
    b.line("}");
}

/// The page the application opens on, if it has several.
fn starts_on(code: &ViewCode<'_>) -> Option<String> {
    code.view.is_main.then(|| code.project.route(code.view.id)).flatten()
}

pub fn generate_impl(
    b: &mut CodeBuilder,
    code: &ViewCode<'_>,
    struct_name: &str,
    main_config: Option<(&WindowConfig, &Theme)>,
    custom_styles: &CustomThemes,
) {
    let root = code.root();

    b.line(&format!("impl {} {{", struct_name));
    b.increase_indent();

    generate_new_method(b, code);
    b.newline();

    if widget_tree_contains_type(root, WidgetType::DatePicker) {
        generate_date_picker_button_label_method(b);
        b.newline();
    }

    // A reorderable data table's header is built from the order the app is
    // holding rather than written out in `view`, so it needs methods of its
    // own.
    for table in super::widgets::reorderable_data_tables(root) {
        super::widgets::generate_data_table_order_methods(b, table, code.names(), code.types());
        b.newline();
    }

    // Only generate title, theme, and window settings if this is the Main App
    if let Some((window_config, theme)) = main_config {
        generate_title_method(b, &window_config.title);
        b.newline();
        generate_theme_method(b, theme);
        b.newline();

        if code.uses_native_frame {
            super::window_settings::generate_frame_config(b, window_config);
        }

        generate_window_settings(b, window_config);
    }

    events::generate_update(b, code);
    events::generate_snackbars(b, code);
    b.newline();
    let title = main_config.map(|(config, _)| config.title.as_str());
    view::generate_view_method(b, code, custom_styles, title.filter(|_| code.uses_native_frame));

    for method in code.logic.owned_by(code.view.id) {
        let called = code
            .flows
            .iter()
            .any(|flow| flow.id == method.flow && flow.trigger == Trigger::Called);
        if method.is_empty() && !called {
            continue;
        }
        b.newline();
        b.line(&method.signature());
        b.increase_indent();
        for line in &method.lines {
            b.line(&line.text);
        }
        b.decrease_indent();
        b.line("}");
    }

    if listens(code) {
        b.newline();
        generate_subscription_method(b, code);
    }

    b.newline();
    b.decrease_indent();
    b.line("}");
}

/// Whether anything outside the interface reaches the application.
fn listens(code: &ViewCode<'_>) -> bool {
    code.uses_native_frame || code.signals().iter().any(|(flow, _)| listens_to(flow).is_some())
}

fn generate_subscription_method(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    let mut sources = Vec::new();
    if code.uses_native_frame {
        // The frame needs its subscription forwarded, or it keeps per-window
        // state for windows that have closed.
        sources.push("self.frame.subscription().map(Message::Frame)".to_string());
    }
    for (flow, message) in code.signals() {
        sources.extend(listens_to(flow).map(|source| source.replace("{message}", &message)));
    }

    b.line("fn subscription(&self) -> iced::Subscription<Message> {");
    b.increase_indent();
    match &sources[..] {
        [source] => source.lines().for_each(|line| b.line(line)),
        sources => {
            b.line("iced::Subscription::batch([");
            b.increase_indent();
            for source in sources {
                format!("{source},").lines().for_each(|line| b.line(line));
            }
            b.decrease_indent();
            b.line("])");
        }
    }
    b.decrease_indent();
    b.line("}");
}

/// The subscription behind a flow, sending `Message::{message}`.
fn listens_to(flow: &AppFlow) -> Option<String> {
    match &flow.trigger {
        Trigger::Timer { interval_ms } => Some(format!(
            "iced::time::every(std::time::Duration::from_millis({})).map(|_| Message::{{message}})",
            interval_ms.max(&10)
        )),
        Trigger::Keys(keys) => {
            // Shift reports the capital letter, so case is not part of the
            // match.
            let (key, is_it) = match keys.named() {
                Some(name) => (
                    format!("Named(iced::keyboard::key::Named::{name})"),
                    String::new(),
                ),
                None if keys.key.trim().is_empty() => return None,
                None => (
                    "Character(key)".to_string(),
                    format!(
                        "key.eq_ignore_ascii_case(\"{}\") && ",
                        escape_rust_string_literal(keys.key.trim())
                    ),
                ),
            };
            let held: Vec<_> =
                [("control", keys.ctrl), ("shift", keys.shift), ("alt", keys.alt)]
                    .into_iter()
                    .map(|(name, held)| match held {
                        true => format!("modifiers.{name}()"),
                        false => format!("!modifiers.{name}()"),
                    })
                    .collect();
            Some(format!(
                "iced::keyboard::listen().filter_map(|event| match event {{\n    \
                 iced::keyboard::Event::KeyPressed {{ key: iced::keyboard::Key::{key}, modifiers, .. }}\n        \
                 if {is_it}{} => Some(Message::{{message}}),\n    \
                 _ => None,\n}})",
                held.join(" && ")
            ))
        }
        Trigger::Events(_) | Trigger::Start | Trigger::Called => None,
    }
}

fn generate_new_method(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    // With a database these wait for what is in it.
    let starts = if code.has_database() { Vec::new() } else { code.starts() };
    let load = "database::load().map(Message::DatabaseLoaded)";
    b.line("pub fn new() -> (Self, Task<Message>) {");
    b.increase_indent();

    let has_snackbars = code.view.is_main && code.has_snackbars();

    if starts.is_empty() && !code.uses_native_frame && !has_snackbars {
        b.line("(");
        b.increase_indent();
        b.line("Self {");
        b.increase_indent();
        emit_new_fields(b, code);
        b.decrease_indent();
        b.line("},");
        b.line(if code.has_database() { load } else { "Task::none()" });
        b.decrease_indent();
        b.line(")");
    } else {
        // Need a local variable to call startup methods on, or to reach the
        // frame with. Only the startup methods need it mutable.
        let changes = !starts.is_empty() || has_snackbars;
        b.line(if changes { "let mut app = Self {" } else { "let app = Self {" });
        b.increase_indent();
        emit_new_fields(b, code);
        b.decrease_indent();
        b.line("};");
        for method in starts {
            b.line(&format!("app.{}", method.call()));
        }
        if has_snackbars {
            b.line("app.refresh_snackbars();");
        }

        if code.uses_native_frame {
            // Bound before the tuple, because a tuple evaluates left to right
            // and `app` moves into its first element.
            //
            // `install_latest` folds in the `window::latest()` query, so a
            // single-window application never names a `window::Id`. It
            // resolves once the runtime has opened the first window.
            b.line("let installed = app.frame.install_latest().discard();");
            b.newline();
            match code.has_database() {
                true => b.line(&format!("(app, Task::batch([installed, {load}]))")),
                false => b.line("(app, installed)"),
            }
        } else if code.has_database() {
            b.line(&format!("(app, {load})"));
        } else {
            b.line("(app, Task::none())");
        }
    }

    b.decrease_indent();
    b.line("}");
}

fn emit_new_fields(b: &mut CodeBuilder, code: &ViewCode<'_>) {
    if code.uses_native_frame {
        b.line("frame: NativeFrame::new(Self::frame_config()),");
    }
    for held in code.held() {
        b.line(&format!("{}: {}::new().0,", held.field_name, held.struct_name));
    }
    if let Some(page) = starts_on(code) {
        b.line(&format!("current_view: View::{page},"));
    }
    if code.has_database() {
        b.line("database_problem: None,");
    }
    for state in code.project.state(code.view.id) {
        b.line(&state.field.initializer());
    }
    for widget in code.snackbars() {
        let name = super::builder::to_snake_case(&code.names()[&widget.id]);
        b.line(&format!("{name}_cards: Default::default(),"));
    }
}

fn generate_title_method(b: &mut CodeBuilder, window_title: &str) {
    b.line("fn title(&self) -> String {");
    b.increase_indent();
    b.line(&format!("String::from({window_title:?})"));
    b.decrease_indent();
    b.line("}");
}

/// The theme as generated code spells it.
pub(crate) fn theme_code(theme: &Theme) -> String {
    let variant = match theme {
        Theme::Light => "Light",
        Theme::Dark => "Dark",
        Theme::Dracula => "Dracula",
        Theme::Nord => "Nord",
        Theme::SolarizedLight => "SolarizedLight",
        Theme::SolarizedDark => "SolarizedDark",
        Theme::GruvboxLight => "GruvboxLight",
        Theme::GruvboxDark => "GruvboxDark",
        Theme::CatppuccinLatte => "CatppuccinLatte",
        Theme::CatppuccinFrappe => "CatppuccinFrappe",
        Theme::CatppuccinMacchiato => "CatppuccinMacchiato",
        Theme::CatppuccinMocha => "CatppuccinMocha",
        Theme::TokyoNight => "TokyoNight",
        Theme::TokyoNightStorm => "TokyoNightStorm",
        Theme::TokyoNightLight => "TokyoNightLight",
        Theme::KanagawaWave => "KanagawaWave",
        Theme::KanagawaDragon => "KanagawaDragon",
        Theme::KanagawaLotus => "KanagawaLotus",
        Theme::Moonfly => "Moonfly",
        Theme::Nightfly => "Nightfly",
        Theme::Oxocarbon => "Oxocarbon",
        Theme::Ferra => "Ferra",
        _ => "Dark",
    };

    format!("Theme::{variant}")
}

fn generate_theme_method(b: &mut CodeBuilder, theme: &Theme) {
    if b.looks.moon().is_some() {
        b.line("fn theme(&self) -> moonveil::Theme {");
        b.increase_indent();
        b.line("crate::moonveil_theme::theme()");
        b.decrease_indent();
        b.line("}");
        return;
    }

    b.line("fn theme(&self) -> Theme {");
    b.increase_indent();
    b.line(&theme_code(theme));
    b.decrease_indent();
    b.line("}");
}

pub fn generate_main_function(
    b: &mut CodeBuilder,
    struct_name: &str,
    window_config: Option<&WindowConfig>,
    uses_icon: bool,
    code: &ViewCode<'_>,
) {
    let uses_native_frame = window_config.is_some_and(|config| config.use_native_frame);

    b.line("pub fn main() -> iced::Result {");
    b.increase_indent();

    if code.has_database() && !uses_icon {
        b.line("let ended =");
        b.increase_indent();
    }
    b.indent();

    // Registering a font is a `self`-consuming builder call and there is one
    // per icon family, so a project with icons binds the builder and loops
    // rather than closing the chain with `.run()`.
    if uses_icon {
        b.push("let app = ");
    }

    b.push(&format!(
        "iced::application({}::new, {}::update, {}::view)",
        struct_name, struct_name, struct_name
    ));
    b.newline();

    b.increase_indent();
    if let Some(window_config) = window_config {
        // A custom frame always needs `window_settings`: that is where the
        // platform decorations are turned off and the corner preference set.
        if uses_native_frame || !window_settings_are_default(&window_config.settings) {
            b.indent();
            b.push(&format!(".window({}::window_settings())", struct_name));
            b.newline();
        }
    }

    if listens(code) {
        b.indent();
        b.push(&format!(".subscription({}::subscription)", struct_name));
        b.newline();
    }

    b.indent();
    b.push(&format!(".theme({}::theme)", struct_name));
    b.newline();

    b.indent();
    b.push(&format!(".title({}::title)", struct_name));
    b.newline();

    if uses_icon {
        b.end_statement();
        b.decrease_indent();

        // `FONTS` carries one subset font per family the project draws from,
        // so this is right whether that is one family or six.
        b.newline();
        b.line("let app = app.fonts(icon::FONTS.iter().copied());");
        b.newline();

        match code.has_database() {
            true => {
                b.line("// The last change has to be saved before the process ends.");
                b.line("let ended = app.run();");
                b.line("database::finish();");
                b.line("ended");
            }
            false => b.line("app.run()"),
        }
        b.decrease_indent();
        b.line("}");

        return;
    }

    b.indent();
    b.push(if code.has_database() { ".run();" } else { ".run()" });
    b.newline();
    if code.has_database() {
        b.decrease_indent();
        b.decrease_indent();
        b.line("// The last change has to be saved before the process ends.");
        b.line("database::finish();");
        b.line("ended");
        b.increase_indent();
    }

    b.decrease_indent();
    b.decrease_indent();
    b.line("}");
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
    use crate::enum_builder::TypeSystem;

    /// What the fields a widget brings along start as.
    fn initializers(widget: &Widget, names: &HashMap<WidgetId, String>) -> String {
        crate::logic::parts::fields(widget, names, &TypeSystem::new(), &[])
            .iter()
            .map(|field| field.initializer())
            .collect()
    }

    #[test]
    fn generate_state_initializers_respects_overlay_initial_open() {
        let overlay_id = WidgetId(7);
        let mut overlay = Widget::new(WidgetType::Popover, overlay_id);
        overlay.properties.overlay_initially_open = true;

        let generated = initializers(&overlay, &HashMap::from([(overlay_id, "login_overlay".to_string())]));

        assert!(generated.contains("login_overlay_open: true,"));
    }

    #[test]
    fn generate_state_initializers_include_text_editor_text_and_content() {
        let editor_id = WidgetId(6);
        let mut editor = Widget::new(WidgetType::TextEditor, editor_id);
        editor.properties.text_editor_content =
            iced::widget::text_editor::Content::with_text("hello\nworld");

        let generated = initializers(&editor, &HashMap::from([(editor_id, "notes".to_string())]));

        assert!(generated.contains("notes_text: String::from(\"hello\\nworld\"),"));
        assert!(
            generated
                .contains("notes_content: text_editor::Content::with_text(\"hello\\nworld\"),")
        );
    }

    #[test]
    fn generate_state_initializers_respects_date_picker_initial_open() {
        let date_picker_id = WidgetId(8);
        let mut date_picker = Widget::new(WidgetType::DatePicker, date_picker_id);
        date_picker.properties.date_picker_initially_open = true;

        let generated = initializers(&date_picker, &HashMap::from([(date_picker_id, "date_picker".to_string())]));

        assert!(generated.contains("date_picker_open: true,"));
        assert!(generated.contains("date_picker_selection:"));
        assert!(
            generated.contains("date_picker_time: widgets::date_picker::TimeSelection::new(0, 0),")
        );
    }

    #[test]
    fn generate_state_initializers_include_split_position() {
        let split_id = WidgetId(9);
        let mut split = Widget::new(WidgetType::Split, split_id);
        split.properties.split_at = 0.375;

        let generated = initializers(&split, &HashMap::from([(split_id, "main_split".to_string())]));

        assert!(generated.contains("main_split_split_at: 0.375,"));
    }
}
