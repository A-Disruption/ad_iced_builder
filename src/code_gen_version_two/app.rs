use super::builder::{CodeBuilder, to_pascal_case, to_snake_case};
use super::events::{CrossViewIntercept, ViewRefInfo};
use super::window_settings::{generate_window_settings, window_settings_are_default};
use super::{events, view};
use crate::action_system::custom_state::CustomStateField;
use crate::action_system::flow::{AppFlow, FlowTrigger};
use crate::action_system::semantic::{
    SemanticValidationContext, ViewReferenceIndex, callable_flow_ids, format_diagnostic,
    validate_and_lower_flow_graph_with_view_refs,
};
use crate::data_structures::types::type_implementations::DatePickerSelectionMode;
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType, WindowConfig};
use crate::enum_builder::TypeSystem;
use crate::views::theme_and_stylefn_builder::CustomThemes;
use iced::Theme;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

fn callable_method_name(flow_id: Uuid) -> String {
    format!("callable_flow_{}", flow_id.as_simple())
}

fn startup_method_name(flow_id: Uuid) -> String {
    format!("startup_flow_{}", flow_id.as_simple())
}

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

fn date_picker_selection_initializer(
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

pub fn generate_app_struct(
    b: &mut CodeBuilder,
    root: &Widget,
    names: &HashMap<WidgetId, String>,
    struct_name: &str,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
    is_main: bool,
    custom_state: &[CustomStateField],
    initial_view_variant: Option<&str>,
    uses_native_frame: bool,
    title_bar: Option<&events::TitleBarInfo>,
) {
    b.newline();
    if is_main {
        b.line(&format!("struct {} {{", struct_name));
    } else {
        b.line(&format!("pub struct {} {{", struct_name));
    }
    b.increase_indent();

    if uses_native_frame {
        b.line("/// The window's own title bar, drawn rather than asked of the platform.");
        b.line("frame: NativeFrame,");
    }

    if let Some(title_bar) = title_bar {
        b.line("/// The view drawn into the title bar's own row.");
        b.line(&format!("{}: {},", title_bar.field_name, title_bar.struct_name));
    }

    // current_view field comes first when view routing is active
    if initial_view_variant.is_some() {
        b.line("current_view: View,");
    }
    generate_state_fields(b, root, names, type_system, view_refs);
    for field in custom_state {
        b.line(&format!(
            "pub {}: {},",
            field.name,
            field.field_type.rust_type(type_system)
        ));
    }
    b.decrease_indent();
    b.line("}");
}

pub fn generate_impl(
    b: &mut CodeBuilder,
    root: &Widget,
    names: &HashMap<WidgetId, String>,
    struct_name: &str,
    current_view_id: Uuid,
    main_config: Option<(&WindowConfig, &Theme)>,
    type_system: &TypeSystem,
    custom_styles: &CustomThemes,
    view_refs: &[ViewRefInfo],
    view_names: &HashMap<Uuid, String>,
    all_view_widget_names: &HashMap<Uuid, HashMap<WidgetId, String>>,
    custom_state: &[CustomStateField],
    flows: &[AppFlow],
    all_flows: &[&AppFlow],
    view_reference_index: Option<&ViewReferenceIndex>,
    initial_view_variant: Option<&str>,
    emits_bubbled_navigation_message: bool,
    bubbled_navigation_subviews: &HashSet<Uuid>,
    sub_view_intercepts: &HashMap<Uuid, Vec<CrossViewIntercept>>,
    title_bar: Option<&events::TitleBarInfo>,
) {
    let is_main = main_config.is_some();

    // Only the main view is an application; a sub-view is a component inside
    // one, and has no window of its own to decorate.
    let native_frame_title = main_config
        .filter(|(config, _)| config.use_native_frame)
        .map(|(config, _)| config.title.as_str());
    let uses_native_frame = native_frame_title.is_some();

    let view_reference_selection_index =
        events::build_view_reference_selection_index(current_view_id, view_refs);
    let callable_method_names: HashMap<Uuid, String> = flows
        .iter()
        .filter(|f| f.enabled && matches!(f.trigger, FlowTrigger::Callable))
        .map(|f| (f.id, callable_method_name(f.id)))
        .collect();

    b.line(&format!("impl {} {{", struct_name));
    b.increase_indent();

    let startup_flow_names: Vec<String> = if is_main {
        flows
            .iter()
            .filter(|f| f.enabled && matches!(f.trigger, FlowTrigger::AppStartup))
            .map(|f| startup_method_name(f.id))
            .collect()
    } else {
        Vec::new()
    };
    generate_new_method(
        b,
        root,
        names,
        type_system,
        view_refs,
        custom_state,
        &startup_flow_names,
        initial_view_variant,
        uses_native_frame,
        title_bar,
    );
    b.newline();

    if widget_tree_contains_type(root, WidgetType::DatePicker) {
        generate_date_picker_button_label_method(b);
        b.newline();
    }

    // A reorderable data table's header is built from the order the app is
    // holding rather than written out in `view`, so it needs methods of its
    // own.
    for table in super::widgets::reorderable_data_tables(root) {
        super::widgets::generate_data_table_order_methods(b, table, names, type_system);
        b.newline();
    }

    // Only generate title, theme, and window settings if this is the Main App
    if let Some((window_config, theme)) = main_config {
        generate_title_method(b, &window_config.title);
        b.newline();
        generate_theme_method(b, theme);
        b.newline();

        if uses_native_frame {
            super::window_settings::generate_frame_config(b, window_config);
        }

        generate_window_settings(b, window_config);
    }

    events::generate_update(
        b,
        root,
        names,
        current_view_id,
        view_refs,
        view_names,
        flows,
        all_flows,
        view_reference_index,
        is_main,
        emits_bubbled_navigation_message,
        bubbled_navigation_subviews,
        sub_view_intercepts,
        &callable_method_names,
        uses_native_frame,
        title_bar,
    );
    b.newline();
    view::generate_view_method(
        b,
        root,
        names,
        custom_styles,
        type_system,
        view_refs,
        native_frame_title,
        title_bar,
    );

    let all_names: HashMap<(Uuid, WidgetId), String> = all_view_widget_names
        .iter()
        .flat_map(|(view_id, widget_names)| {
            widget_names
                .iter()
                .map(move |(widget_id, name)| ((*view_id, *widget_id), name.clone()))
        })
        .collect();

    let mut view_field_names: HashMap<Uuid, String> = HashMap::new();
    for vr in view_refs {
        view_field_names.insert(vr.referenced_view_id, vr.field_name.clone());
        for (i, &eid) in vr.extra_view_ids.iter().enumerate() {
            if let Some((ef, _, _)) = vr.extra_views.get(i) {
                view_field_names.insert(eid, ef.clone());
            }
        }
    }

    let known_view_ids: HashSet<Uuid> = view_names
        .keys()
        .copied()
        .chain(std::iter::once(current_view_id))
        .collect();
    let callable_ids = callable_flow_ids(all_flows);
    let validation_context = SemanticValidationContext {
        callable_flow_ids: &callable_ids,
        known_view_ids: Some(&known_view_ids),
    };

    // Callable flows → private methods
    let callable_flows: Vec<&AppFlow> = flows
        .iter()
        .filter(|f| f.enabled && matches!(f.trigger, FlowTrigger::Callable))
        .collect();
    if !callable_flows.is_empty() {
        for flow in &callable_flows {
            let method_name = callable_method_names
                .get(&flow.id)
                .cloned()
                .unwrap_or_else(|| callable_method_name(flow.id));
            b.newline();
            b.line(&format!("fn {}(&mut self) {{", method_name));
            b.increase_indent();
            match validate_and_lower_flow_graph_with_view_refs(
                flow,
                &validation_context,
                view_reference_index,
            ) {
                Ok(lowered) => super::action_codegen::generate_action_graph_body(
                    b,
                    &lowered,
                    current_view_id,
                    view_names,
                    &all_names,
                    &view_field_names,
                    &view_reference_selection_index,
                    is_main,
                    0,
                    &callable_method_names,
                ),
                Err(diags) => {
                    for diag in diags {
                        b.line(&format!(
                            "// Skipped invalid action flow during codegen: {}",
                            format_diagnostic(&diag)
                        ));
                    }
                }
            }
            b.decrease_indent();
            b.line("}");
        }
    }

    // AppStartup flows → private methods (called from new())
    if is_main {
        let startup_flows: Vec<&AppFlow> = flows
            .iter()
            .filter(|f| f.enabled && matches!(f.trigger, FlowTrigger::AppStartup))
            .collect();
        for flow in &startup_flows {
            b.newline();
            b.line(&format!(
                "fn {}(&mut self) {{",
                startup_method_name(flow.id)
            ));
            b.increase_indent();
            match validate_and_lower_flow_graph_with_view_refs(
                flow,
                &validation_context,
                view_reference_index,
            ) {
                Ok(lowered) => super::action_codegen::generate_action_graph_body(
                    b,
                    &lowered,
                    current_view_id,
                    view_names,
                    &all_names,
                    &view_field_names,
                    &view_reference_selection_index,
                    is_main,
                    0,
                    &callable_method_names,
                ),
                Err(diags) => {
                    for diag in diags {
                        b.line(&format!(
                            "// Skipped invalid action flow during codegen: {}",
                            format_diagnostic(&diag)
                        ));
                    }
                }
            }
            b.decrease_indent();
            b.line("}");
        }
    }

    // Timer/KeyCombo flows → subscription() method
    let timer_key_flows: Vec<&AppFlow> = flows
        .iter()
        .filter(|f| {
            f.enabled
                && matches!(
                    f.trigger,
                    FlowTrigger::Timer { .. } | FlowTrigger::KeyCombo { .. }
                )
        })
        .collect();
    if !timer_key_flows.is_empty() || uses_native_frame {
        b.newline();
        generate_subscription_method(b, &timer_key_flows, struct_name, uses_native_frame);
    }

    b.newline();
    b.decrease_indent();
    b.line("}");
}

fn generate_subscription_method(
    b: &mut CodeBuilder,
    flows: &[&AppFlow],
    struct_name: &str,
    uses_native_frame: bool,
) {
    // The frame needs its subscription forwarded, or it keeps per-window state
    // for windows that have closed.
    let frame = "self.frame.subscription().map(Message::Frame)";

    b.line("fn subscription(&self) -> iced::Subscription<Message> {");
    b.increase_indent();

    if flows.is_empty() && uses_native_frame {
        b.line(frame);
    } else if flows.len() == 1 && !uses_native_frame {
        emit_subscription_source(b, flows[0]);
    } else {
        b.line("iced::Subscription::batch([");
        b.increase_indent();
        if uses_native_frame {
            b.line(&format!("{frame},"));
        }
        for flow in flows {
            b.indent();
            emit_subscription_source(b, flow);
            b.push(",");
            b.newline();
        }
        b.decrease_indent();
        b.line("])");
    }

    b.decrease_indent();
    b.line("}");
    let _ = struct_name;
}

fn emit_subscription_source(b: &mut CodeBuilder, flow: &AppFlow) {
    let msg_variant = to_pascal_case(&flow.name.replace(' ', "_"));
    match &flow.trigger {
        FlowTrigger::Timer { interval_ms } => {
            b.line(&format!(
                "iced::time::every(std::time::Duration::from_millis({})).map(|_| Message::{})",
                interval_ms, msg_variant
            ));
        }
        FlowTrigger::KeyCombo {
            ctrl,
            shift,
            alt,
            key,
        } => {
            let mods_check = {
                let mut checks = Vec::new();
                if *ctrl {
                    checks.push("modifiers.control()");
                }
                if *shift {
                    checks.push("modifiers.shift()");
                }
                if *alt {
                    checks.push("modifiers.alt()");
                }
                if checks.is_empty() {
                    "true".to_string()
                } else {
                    checks.join(" && ")
                }
            };
            b.line("iced::keyboard::listen().filter_map(|event| match event {");
            b.increase_indent();
            b.line("iced::keyboard::Event::KeyPressed { key: iced::keyboard::Key::Character(key), modifiers, .. }");
            b.increase_indent();
            // Shift reports the capital letter, so case is not part of the match.
            b.line(&format!(
                "if key.eq_ignore_ascii_case(\"{}\") && {} => Some(Message::{}),",
                escape_rust_string_literal(key),
                mods_check,
                msg_variant
            ));
            b.decrease_indent();
            b.line("_ => None,");
            b.decrease_indent();
            b.line("})");
        }
        _ => {} // AppStartup / WidgetEvent / Callable handled elsewhere
    }
}

fn generate_state_fields(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    generate_own_state_fields(b, widget, names, type_system, view_refs);
    for child in &widget.children {
        generate_state_fields(b, child, names, type_system, view_refs);
    }
}

/// The state one widget brings along, as the name and type of each field.
pub(super) fn widget_state_fields(
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) -> Vec<(String, String)> {
    let mut b = CodeBuilder::new();
    generate_own_state_fields(&mut b, widget, names, type_system, view_refs);
    b.build()
        .lines()
        .filter_map(|line| {
            let (name, ty) = line.trim().trim_end_matches(',').split_once(": ")?;
            Some((name.trim_start_matches("pub ").to_string(), ty.to_string()))
        })
        .collect()
}

fn generate_own_state_fields(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let props = &widget.properties;

    match widget.widget_type {
        WidgetType::TextEditor => {
            b.line(&format!("pub {}_text: String,", to_snake_case(&name)));
            b.line(&format!(
                "{}_content: text_editor::Content,",
                to_snake_case(&name)
            ));
        }
        WidgetType::TextInput => {
            b.line(&format!("pub {}_value: String,", to_snake_case(&name)));
        }
        WidgetType::Checkbox => {
            b.line(&format!("pub {}_checked: bool,", to_snake_case(&name)));
        }
        WidgetType::Radio => {
            b.line(&format!("pub {}_selected: usize,", to_snake_case(&name)));
        }
        WidgetType::Slider | WidgetType::VerticalSlider => {
            b.line(&format!("pub {}_value: f32,", to_snake_case(&name)));
        }
        WidgetType::Split => {
            b.line(&format!("pub {}_split_at: f32,", to_snake_case(&name)));
        }
        WidgetType::Toggler => {
            b.line(&format!("pub {}_active: bool,", to_snake_case(&name)));
        }
        WidgetType::Popover | WidgetType::Menu | WidgetType::Layer => {
            b.line(&format!("pub {}_open: bool,", to_snake_case(&name)));
        }
        WidgetType::DatePicker => {
            b.line(&format!("pub {}_open: bool,", to_snake_case(&name)));
            b.line(&format!(
                "{}_selection: widgets::date_picker::DateSelection,",
                to_snake_case(&name)
            ));
            b.line(&format!(
                "{}_time: widgets::date_picker::TimeSelection,",
                to_snake_case(&name)
            ));
        }
        WidgetType::PickList => {
            b.line(&format!(
                "pub {}_selected: Option<String>,",
                to_snake_case(&name)
            ));
        }
        WidgetType::ComboBox => {
            if let Some(ref enum_id) = props.referenced_enum {
                if let Some(enum_def) = type_system.get_enum(enum_id.clone()) {
                    b.line(&format!(
                        "{}_value: {},",
                        to_snake_case(&name),
                        enum_def.name
                    ));
                    b.line(&format!(
                        "{}_state: combo_box::State<{}>,",
                        to_snake_case(&name),
                        enum_def.name
                    ));
                    return;
                }
            }
            b.line(&format!("{}_value: String,", to_snake_case(&name)));
            b.line(&format!(
                "{}_state: combo_box::State<String>,",
                to_snake_case(&name)
            ));
        }
        WidgetType::Markdown => {
            b.line(&format!(
                "{}_items: Vec<markdown::Item>,",
                to_snake_case(&name)
            ));
        }
        WidgetType::QRCode => {
            b.line("qr_data: qr_code::Data,");
        }
        WidgetType::Table => {
            if let Some(ref struct_id) = props.table_referenced_struct {
                if let Some(struct_def) = type_system.get_struct(*struct_id) {
                    b.line(&format!(
                        "{}_rows: Vec<{}>,",
                        to_snake_case(&name),
                        struct_def.name
                    ));
                }
            }
        }
        // The data grid keeps none of its own state: it renders the selection
        // and sort it is handed and reports what each should become. So each
        // of those it is asked to report gets a field to hold.
        WidgetType::DataTable => {
            if let Some(struct_def) = props
                .data_table_referenced_struct
                .and_then(|id| type_system.get_struct(id))
            {
                b.line(&format!(
                    "{}_rows: Vec<{}>,",
                    to_snake_case(&name),
                    struct_def.name
                ));
            }

            if props.data_table_row_selection.is_on() {
                b.line(&format!(
                    "{}_selected_rows: std::collections::BTreeSet<usize>,",
                    to_snake_case(&name)
                ));
            }

            if props.data_table_column_selection.is_on() {
                b.line(&format!(
                    "{}_selected_columns: std::collections::BTreeSet<usize>,",
                    to_snake_case(&name)
                ));
            }

            if props.data_table_cell_selection.is_on() {
                b.line(&format!(
                    "{}_selected_cells: std::collections::BTreeSet<advanced_table::CellPosition>,",
                    to_snake_case(&name)
                ));
            }

            if props.data_table_sorting {
                b.line(&format!(
                    "{}_sort: Option<advanced_table::Sort>,",
                    to_snake_case(&name)
                ));
            }

            // The live column order, as a permutation of the indices the
            // columns were authored at. The header and the cell lookup both
            // read it, which is why a reorderable table's header cannot be a
            // literal.
            if props.data_table_reorderable && !props.data_table_columns.is_empty() {
                b.line(&format!("{}_column_order: Vec<usize>,", to_snake_case(&name)));
            }
        }
        WidgetType::ViewReference => {
            if let Some(vr) = view_refs.iter().find(|vr| vr.widget_id == widget.id) {
                b.line(&format!("pub {}: {},", vr.field_name, vr.struct_name));
                for (ef, _, es) in &vr.extra_views {
                    b.line(&format!("pub {}: {},", ef, es));
                }
                if vr.is_multi() {
                    b.line(&format!(
                        "pub {}_selection: {},",
                        vr.field_name,
                        vr.selection_type()
                    ));
                }
            }
        }
        _ => {}
    }
}

fn generate_new_method(
    b: &mut CodeBuilder,
    root: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
    custom_state: &[CustomStateField],
    startup_sub_names: &[String],
    initial_view_variant: Option<&str>,
    uses_native_frame: bool,
    title_bar: Option<&events::TitleBarInfo>,
) {
    b.line("pub fn new() -> (Self, Task<Message>) {");
    b.increase_indent();

    if startup_sub_names.is_empty() && !uses_native_frame {
        b.line("(");
        b.increase_indent();
        b.line("Self {");
        b.increase_indent();
        emit_new_fields(
            b,
            root,
            names,
            type_system,
            view_refs,
            custom_state,
            initial_view_variant,
            uses_native_frame,
            title_bar,
        );
        b.decrease_indent();
        b.line("},");
        b.line("Task::none()");
        b.decrease_indent();
        b.line(")");
    } else {
        // Need a local variable to call startup methods on, or to reach the
        // frame with. Only the startup methods need it mutable.
        b.line(if startup_sub_names.is_empty() {
            "let app = Self {"
        } else {
            "let mut app = Self {"
        });
        b.increase_indent();
        emit_new_fields(
            b,
            root,
            names,
            type_system,
            view_refs,
            custom_state,
            initial_view_variant,
            uses_native_frame,
            title_bar,
        );
        b.decrease_indent();
        b.line("};");
        for name in startup_sub_names {
            b.line(&format!("app.{}();", name));
        }

        if uses_native_frame {
            // Bound before the tuple, because a tuple evaluates left to right
            // and `app` moves into its first element.
            //
            // `install_latest` folds in the `window::latest()` query, so a
            // single-window application never names a `window::Id`. It
            // resolves once the runtime has opened the first window.
            b.line("let installed = app.frame.install_latest().discard();");
            b.newline();
            b.line("(app, installed)");
        } else {
            b.line("(app, Task::none())");
        }
    }

    b.decrease_indent();
    b.line("}");
}

fn emit_new_fields(
    b: &mut CodeBuilder,
    root: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
    custom_state: &[CustomStateField],
    initial_view_variant: Option<&str>,
    uses_native_frame: bool,
    title_bar: Option<&events::TitleBarInfo>,
) {
    if uses_native_frame {
        b.line("frame: NativeFrame::new(Self::frame_config()),");
    }

    if let Some(title_bar) = title_bar {
        b.line(&format!(
            "{}: {}::new().0,",
            title_bar.field_name, title_bar.struct_name
        ));
    }

    if let Some(variant) = initial_view_variant {
        b.line(&format!("current_view: View::{},", variant));
    }
    generate_state_initializers(b, root, names, type_system, view_refs);
    for field in custom_state {
        b.line(&format!("{}: {},", field.name, field.initial(type_system)));
    }
}

fn generate_state_initializers(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();

    match widget.widget_type {
        WidgetType::TextEditor => {
            let source_text = props.text_editor_content.text();
            let escaped = escape_rust_string_literal(&source_text).replace('\n', "\\n");
            b.line(&format!(
                "{}_text: String::from(\"{}\"),",
                to_snake_case(&name),
                escaped
            ));
            b.line(&format!(
                "{}_content: text_editor::Content::with_text(\"{}\"),",
                to_snake_case(&name),
                escaped
            ));
        }
        WidgetType::TextInput => {
            b.line(&format!("{}_value: String::new(),", to_snake_case(&name)));
        }
        WidgetType::Checkbox => {
            b.line(&format!(
                "{}_checked: {},",
                to_snake_case(&name),
                if props.checkbox_checked {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        WidgetType::Radio => {
            b.line(&format!(
                "{}_selected: {},",
                to_snake_case(&name),
                props.radio_selected_index
            ));
        }
        WidgetType::Slider | WidgetType::VerticalSlider => {
            b.line(&format!(
                "{}_value: {:.1},",
                to_snake_case(&name),
                props.slider_value
            ));
        }
        WidgetType::Split => {
            b.line(&format!(
                "{}_split_at: {:.4},",
                to_snake_case(&name),
                props.split_at
            ));
        }
        WidgetType::Toggler => {
            b.line(&format!(
                "{}_active: {},",
                to_snake_case(&name),
                if props.toggler_active {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        WidgetType::Popover | WidgetType::Menu | WidgetType::Layer => {
            b.line(&format!(
                "{}_open: {},",
                to_snake_case(&name),
                if props.overlay_initially_open {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        WidgetType::DatePicker => {
            b.line(&format!(
                "{}_open: {},",
                to_snake_case(&name),
                if props.date_picker_initially_open {
                    "true"
                } else {
                    "false"
                }
            ));
            b.line(&format!(
                "{}_selection: {},",
                to_snake_case(&name),
                date_picker_selection_initializer(
                    props.date_picker_mode,
                    &props.date_picker_initial_single_date,
                    &props.date_picker_initial_range_start,
                    &props.date_picker_initial_range_end,
                )
            ));
            b.line(&format!(
                "{}_time: widgets::date_picker::TimeSelection::new({}, {}),",
                to_snake_case(&name),
                props.date_picker_initial_hour.min(23),
                props.date_picker_initial_minute.min(59)
            ));
        }
        WidgetType::PickList => {
            b.line(&format!("{}_selected: None,", to_snake_case(&name)));
        }
        WidgetType::ComboBox => {
            if let Some(ref enum_id) = props.referenced_enum {
                if let Some(enum_def) = type_system.get_enum(enum_id.clone()) {
                    let default_value = crate::enum_builder::FieldType::CustomEnum(*enum_id)
                        .default_value(type_system);
                    b.line(&format!(
                        "{}_value: {},",
                        to_snake_case(&name),
                        default_value
                    ));
                    b.line(&format!(
                        "{}_state: combo_box::State::new({}::all()),",
                        to_snake_case(&name),
                        enum_def.name
                    ));
                    return;
                }
            }
            // String-based combo box
            b.line(&format!("{}_value: String::new(),", to_snake_case(&name)));
            let options: Vec<String> = props
                .combobox_options
                .iter()
                .map(|o| format!("\"{}\".to_string()", o))
                .collect();
            b.line(&format!(
                "{}_state: combo_box::State::new(vec![{}]),",
                to_snake_case(&name),
                options.join(", ")
            ));
        }
        WidgetType::Markdown => {
            let source_text = props.markdown_source.text();
            let escaped = source_text
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n");
            b.line(&format!(
                "{}_items: markdown::parse(\"{}\").collect(),",
                to_snake_case(&name),
                escaped
            ));
        }
        WidgetType::QRCode => {
            b.line(&format!(
                "qr_data: qr_code::Data::new(\"{}\").unwrap(),",
                props.qrcode_link
            ));
        }
        WidgetType::Table => {
            if let Some(ref struct_id) = props.table_referenced_struct {
                if let Some(struct_def) = type_system.get_struct(*struct_id) {
                    b.line(&format!(
                        "{}_rows: vec![],  // Add {} data here",
                        to_snake_case(&name),
                        struct_def.name
                    ));
                }
            }
        }
        WidgetType::DataTable => {
            if let Some(struct_def) = props
                .data_table_referenced_struct
                .and_then(|id| type_system.get_struct(id))
            {
                b.line(&format!(
                    "{}_rows: vec![],  // Add {} data here",
                    to_snake_case(&name),
                    struct_def.name
                ));
            }

            if props.data_table_row_selection.is_on() {
                b.line(&format!(
                    "{}_selected_rows: std::collections::BTreeSet::new(),",
                    to_snake_case(&name)
                ));
            }

            if props.data_table_column_selection.is_on() {
                b.line(&format!(
                    "{}_selected_columns: std::collections::BTreeSet::new(),",
                    to_snake_case(&name)
                ));
            }

            if props.data_table_cell_selection.is_on() {
                b.line(&format!(
                    "{}_selected_cells: std::collections::BTreeSet::new(),",
                    to_snake_case(&name)
                ));
            }

            if props.data_table_sorting {
                b.line(&format!("{}_sort: None,", to_snake_case(&name)));
            }

            if props.data_table_reorderable && !props.data_table_columns.is_empty() {
                b.line(&format!(
                    "{}_column_order: (0..{}).collect(),",
                    to_snake_case(&name),
                    props.data_table_columns.len()
                ));
            }
        }
        WidgetType::ViewReference => {
            if let Some(vr) = view_refs.iter().find(|vr| vr.widget_id == widget.id) {
                b.line(&format!("{}: {}::new().0,", vr.field_name, vr.struct_name));
                for (ef, _, es) in &vr.extra_views {
                    b.line(&format!("{}: {}::new().0,", ef, es));
                }
                if vr.is_multi() {
                    b.line(&format!(
                        "{}_selection: {}::{},",
                        vr.field_name,
                        vr.selection_type(),
                        vr.primary_variant()
                    ));
                }
            }
        }
        _ => {}
    }

    for child in &widget.children {
        generate_state_initializers(b, child, names, type_system, view_refs);
    }
}

fn generate_title_method(b: &mut CodeBuilder, window_title: &str) {
    b.line("fn title(&self) -> String {");
    b.increase_indent();
    b.line(&format!("String::from(\"{}\")", window_title));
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
    flows: &[AppFlow],
) {
    let has_timer_key_subs = flows.iter().any(|f| {
        f.enabled
            && matches!(
                f.trigger,
                FlowTrigger::Timer { .. } | FlowTrigger::KeyCombo { .. }
            )
    });

    let uses_native_frame = window_config.is_some_and(|config| config.use_native_frame);

    b.line("pub fn main() -> iced::Result {");
    b.increase_indent();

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

    if has_timer_key_subs || uses_native_frame {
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

        b.line("app.run()");
        b.decrease_indent();
        b.line("}");

        return;
    }

    b.indent();
    b.push(".run()");
    b.newline();

    b.decrease_indent();
    b.decrease_indent();
    b.line("}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};

    #[test]
    fn generate_state_initializers_respects_overlay_initial_open() {
        let overlay_id = WidgetId(7);
        let mut overlay = Widget::new(WidgetType::Popover, overlay_id);
        overlay.properties.overlay_initially_open = true;

        let mut b = CodeBuilder::new();
        generate_state_initializers(
            &mut b,
            &overlay,
            &HashMap::from([(overlay_id, "login_overlay".to_string())]),
            &TypeSystem::new(),
            &[],
        );

        assert!(b.build().contains("login_overlay_open: true,"));
    }

    #[test]
    fn generate_state_initializers_include_text_editor_text_and_content() {
        let editor_id = WidgetId(6);
        let mut editor = Widget::new(WidgetType::TextEditor, editor_id);
        editor.properties.text_editor_content =
            iced::widget::text_editor::Content::with_text("hello\nworld");

        let mut b = CodeBuilder::new();
        generate_state_initializers(
            &mut b,
            &editor,
            &HashMap::from([(editor_id, "notes".to_string())]),
            &TypeSystem::new(),
            &[],
        );

        let generated = b.build();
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

        let mut b = CodeBuilder::new();
        generate_state_initializers(
            &mut b,
            &date_picker,
            &HashMap::from([(date_picker_id, "date_picker".to_string())]),
            &TypeSystem::new(),
            &[],
        );

        let generated = b.build();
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

        let mut b = CodeBuilder::new();
        generate_state_initializers(
            &mut b,
            &split,
            &HashMap::from([(split_id, "main_split".to_string())]),
            &TypeSystem::new(),
            &[],
        );

        assert!(b.build().contains("main_split_split_at: 0.3750,"));
    }

    #[test]
    fn generate_impl_skips_startup_methods_for_subviews() {
        let theme = Theme::Dark;
        let custom_styles = CustomThemes::new(&theme);
        let root = Widget::new(WidgetType::Container, WidgetId(0));
        let current_view_id = Uuid::new_v4();
        let view_names = HashMap::from([(current_view_id, "Subview".to_string())]);
        let all_view_widget_names = HashMap::from([(current_view_id, HashMap::new())]);
        let flows = vec![AppFlow::new("startup".to_string(), FlowTrigger::AppStartup)];
        let all_flows: Vec<&AppFlow> = flows.iter().collect();
        let mut b = CodeBuilder::new();

        generate_impl(
            &mut b,
            &root,
            &HashMap::new(),
            "Subview",
            current_view_id,
            None,
            &TypeSystem::new(),
            &custom_styles,
            &[],
            &view_names,
            &all_view_widget_names,
            &[],
            &flows,
            &all_flows,
            None,
            None,
            false,
            &HashSet::new(),
            &HashMap::new(),
            None,
        );

        let code = b.build();
        assert!(!code.contains("startup_flow_"));
        assert!(!code.contains("app.startup_flow_"));
    }
}
