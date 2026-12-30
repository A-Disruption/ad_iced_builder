use super::parts;
use super::run::{Arg, Run};
use super::script::Origin;
use crate::action_system::custom_state::CustomStateField;
use crate::code_gen_version_two::{CodeGeneratorV2, events_view, order_types, unique_names};
use crate::data_structures::types::types::{AppView, WidgetId, WidgetType};
use crate::enum_builder::{FieldType, TypeSystem};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Runs the project as the preview would after the user left it alone.
fn refresh(run: &mut Run, views: &BTreeMap<Uuid, AppView>, types: &TypeSystem) {
    let windows = BTreeMap::new();
    let theme = iced::Theme::Dark;
    run.follow(views);
    run.refresh(&mut CodeGeneratorV2::new(views, &windows, &theme, types, &[]));
}

fn started(views: &BTreeMap<Uuid, AppView>, types: &TypeSystem) -> Run {
    let mut run = Run::default();
    refresh(&mut run, views, types);
    run
}

/// A page with these fields, each with what it starts as.
fn page(fields: &[(&str, FieldType, &str)]) -> (Uuid, BTreeMap<Uuid, AppView>) {
    let mut view = AppView::with_id(Uuid::new_v4(), "Main View".to_string(), 0);
    for (name, ty, initial) in fields {
        let mut field = CustomStateField::new(name.to_string());
        field.field_type = ty.clone();
        field.default_expr = initial.to_string();
        view.custom_state.push(field);
    }
    (view.id, BTreeMap::from([(view.id, view)]))
}

fn add(views: &mut BTreeMap<Uuid, AppView>, view: Uuid, kind: WidgetType) -> WidgetId {
    let view = views.get_mut(&view).unwrap();
    let root = view.hierarchy.root().id;
    let parent = view.hierarchy.root().children.first().map(|child| child.id);
    let parent =
        parent.unwrap_or_else(|| view.hierarchy.add_child(root, WidgetType::Column).unwrap());
    view.hierarchy.add_child(parent, kind).unwrap()
}

fn problems(run: &Run) -> Vec<String> {
    run.problems().map(|problem| problem.text.clone()).collect()
}

#[test]
fn everything_a_widget_reports_reaches_the_state() {
    let (types, order, status) = order_types();
    let view = events_view(&types, &order, &status);
    let id = view.id;
    let names = unique_names(view.hierarchy.root(), &view.widget_state_names);
    let mut events = Vec::new();
    crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
        for event in parts::events(widget, &names, &types) {
            events.push((widget.id, event));
        }
    });
    assert!(events.len() > 60);
    let mut run = started(&BTreeMap::from([(id, view)]), &types);
    assert_eq!(problems(&run), Vec::<String>::new());

    for (widget, event) in events {
        let args = event
            .carries
            .iter()
            .map(|carried| match carried.ty.as_str() {
                "bool" => Arg::Bool(true),
                "f32" => Arg::Number(0.5),
                "usize" => Arg::Whole(1),
                "std::collections::BTreeSet<usize>" => Arg::Wholes(vec![2, 1]),
                "Status" => Arg::Text("Open".to_string()),
                "widgets::date_picker::DateSelection" => {
                    Arg::Text("range|2026-02-03|2026-02-05".to_string())
                }
                "widgets::date_picker::TimeSelection" => Arg::Whole(615),
                _ => Arg::Text("typed \"it\"".to_string()),
            })
            .collect();
        run.event((id, widget, event.name), args);
        assert_eq!(problems(&run), Vec::<String>::new(), "{}", event.variant);
    }

    for (field, value) in [
        ("text_input_value", "typed \"it\""),
        ("my_texteditor_text", "typed \"it\""),
        ("checkbox_checked", "true"),
        ("radio_selected", "1"),
        ("slider_value", "0.5"),
        ("split_split_at", "0.5"),
        ("pick_list_selected", "Some(\"typed \\\"it\\\"\")"),
        ("popover_open", "true"),
        ("date_picker_selection", "range|2026-02-03|2026-02-05"),
        ("my_datepicker_time", "615"),
        ("data_table_selected_rows", "{1, 2}"),
    ] {
        assert_eq!(run.value(id, field), Some(value), "{field}: {:?}", run.state());
    }
}

#[test]
fn values_show_in_the_copy_and_the_design_stays_as_it_was() {
    let (id, mut views) = page(&[]);
    let input = add(&mut views, id, WidgetType::TextInput);
    let list = add(&mut views, id, WidgetType::PickList);
    let mut run = started(&views, &TypeSystem::new());

    run.event((id, input, "on_input"), vec![Arg::Text("Ann \\ \"é\"".to_string())]);
    run.event((id, list, "on_select"), vec![Arg::Text("Option 2".to_string())]);

    let copy = |run: &Run, widget| {
        let props = &run.views[&id].hierarchy.get_widget_by_id(widget).unwrap().properties;
        (props.text_input_value.clone(), props.picklist_selected.clone())
    };
    assert_eq!(copy(&run, input).0, "Ann \\ \"é\"");
    assert_eq!(copy(&run, list).1.as_deref(), Some("Option 2"));
    let design = &views[&id].hierarchy;
    assert_eq!(design.get_widget_by_id(input).unwrap().properties.text_input_value, "");

    run.restart();
    assert_eq!(copy(&run, input).0, "");
}

#[test]
fn state_lasts_until_its_shape_changes() {
    let (id, mut views) = page(&[]);
    let types = TypeSystem::new();
    let input = add(&mut views, id, WidgetType::TextInput);
    let mut run = started(&views, &types);
    run.event((id, input, "on_input"), vec![Arg::Text("kept".to_string())]);

    add(&mut views, id, WidgetType::Text);
    refresh(&mut run, &views, &types);
    assert_eq!(run.value(id, "text_input_value"), Some("kept"));
    assert!(!run.restarted);

    add(&mut views, id, WidgetType::Checkbox);
    refresh(&mut run, &views, &types);
    assert_eq!(run.value(id, "text_input_value"), Some(""));
    assert!(run.restarted);
}

#[test]
fn a_starting_value_that_does_not_work_is_named_and_the_rest_runs() {
    let (id, views) = page(&[
        ("count", FieldType::I32, "7"),
        ("wrong", FieldType::I32, "\"seven\""),
        ("missing", FieldType::Bool, "nowhere"),
        ("after", FieldType::String, "String::from(\"here\")"),
    ]);
    let run = started(&views, &TypeSystem::new());

    let mut named: Vec<_> = run.problems().map(|problem| problem.origin.clone()).collect();
    named.sort();
    let field = |name: &str| Some(Origin::Field { view: id, name: name.to_string() });
    assert_eq!(named, [field("missing"), field("wrong")], "{:?}", problems(&run));
    assert_eq!(run.value(id, "count"), Some("7"));
    assert_eq!(run.value(id, "wrong"), Some("0"));
    assert_eq!(run.value(id, "after"), Some("here"));
}

/// What a piece of Rust comes to in the preview.
fn evaluated(code: &str) -> String {
    let (id, views) = page(&[("answer", FieldType::String, code)]);
    let run = started(&views, &TypeSystem::new());
    match run.problems().next() {
        Some(problem) => problem.text.clone(),
        None => run.value(id, "answer").unwrap().to_string(),
    }
}

/// Checks that a piece of Rust comes to the same in the preview as with the
/// real crates.
macro_rules! same {
    ($($code:expr;)*) => {
        $(assert_eq!(evaluated(stringify!($code)), $code, "{}", stringify!($code));)*
    };
}

#[test]
fn the_stand_ins_do_what_the_crates_do() {
    same! {
        rust_decimal::Decimal::ONE.to_string();
        (rust_decimal::Decimal::ONE / rust_decimal::Decimal::from(3)).to_string();
        rust_decimal::Decimal::new(1250, 2).to_string();
        format!("{:.2}", rust_decimal::Decimal::from(5));
        format!("{:8.2}|{:6}|", rust_decimal::Decimal::from(5), rust_decimal::Decimal::ONE);
        format!("{:?}", rust_decimal::Decimal::new(-15, 1).abs());
        (rust_decimal::Decimal::new(2, 1) * rust_decimal::Decimal::from(3) - rust_decimal::Decimal::ONE).to_string();
        (rust_decimal::Decimal::new(20, 1) == rust_decimal::Decimal::from(2)).to_string();
        (rust_decimal::Decimal::new(-1, 0) < rust_decimal::Decimal::ZERO).to_string();
        rust_decimal::Decimal::new(25, 1).round_dp(0).to_string();
        format!("{:?}", "12.50".parse::<rust_decimal::Decimal>().ok());
        "twelve".parse::<rust_decimal::Decimal>().is_err().to_string();
        chrono::NaiveDate::default().to_string();
        format!("{:?}", chrono::NaiveDate::from_ymd_opt(2026, 2, 30));
        (chrono::NaiveDate::from_ymd_opt(2026, 1, 31).unwrap() + chrono::Duration::days(1)).to_string();
        chrono::NaiveDate::from_ymd_opt(2026, 3, 9).unwrap().format("%d %b %Y").to_string();
        chrono::NaiveDate::parse_from_str("03/09/2026", "%m/%d/%Y").unwrap().to_string();
        "2026-13-01".parse::<chrono::NaiveDate>().is_err().to_string();
        chrono::NaiveDateTime::default().to_string();
        format!("{:?}", chrono::NaiveDateTime::default());
        chrono::NaiveDate::from_ymd_opt(1965, 5, 4).unwrap().and_hms_opt(7, 8, 9).unwrap().date().to_string();
        uuid::Uuid::nil().to_string();
        uuid::Uuid::new_v4().is_nil().to_string();
        format!("{:?}", uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").ok());
    }
    let day = evaluated("chrono::Local::now().date_naive().to_string()");
    assert_eq!(day, chrono::Local::now().date_naive().to_string());
    assert_eq!(evaluated("chrono::NaiveDate::default().format(\"%Q\").to_string()"), "(unknown format)");
}

#[test]
fn every_type_starts_and_reads_back() {
    let (types, order, status) = order_types();
    let (id, mut views) = page(&[]);
    for (name, ty) in [
        ("order", order.clone()),
        ("orders", FieldType::Vec(Box::new(order))),
        ("status", status),
    ]
    .into_iter()
    .chain(FieldType::PRIMITIVES.iter().map(|ty| ("", ty.clone())))
    {
        let view = views.get_mut(&id).unwrap();
        let name = match name {
            "" => format!("field_{}", view.custom_state.len()),
            name => name.to_string(),
        };
        let mut field = CustomStateField::new(name);
        field.field_type = ty;
        field.default_expr = String::new();
        view.custom_state.push(field);
    }
    let run = started(&views, &types);
    assert_eq!(problems(&run), Vec::<String>::new());
    assert_eq!(run.value(id, "orders"), Some("[]"));
    let order = run.value(id, "order").unwrap();
    assert!(order.starts_with("Order { id: 00000000-") && order.contains("total: 0, "), "{order}");
}
