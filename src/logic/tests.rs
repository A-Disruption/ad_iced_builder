use super::parts;
use super::run::{Arg, Run};
use super::script::Origin;
use crate::action_system::custom_state::CustomStateField;
use crate::action_system::flow::{ItemChange, 
    AppFlow, Change, Destination, EventRow, FieldRef, FieldSource, Is, NodeKind, TRIGGER, Test,
    Trigger, Value,
};
use crate::code_gen_version_two::{CodeGeneratorV2, events_view, order_types, unique_names};
use crate::data_structures::types::types::{AppView, WidgetId, WidgetType};
use crate::enum_builder::{FieldType, TypeSystem};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Runs the project as the preview would after the user left it alone.
fn refresh(run: &mut Run, views: &BTreeMap<Uuid, AppView>, types: &TypeSystem) {
    refresh_with(run, views, types, &[]);
}

fn refresh_with(
    run: &mut Run,
    views: &BTreeMap<Uuid, AppView>,
    types: &TypeSystem,
    flows: &[AppFlow],
) {
    let windows = BTreeMap::new();
    let theme = iced::Theme::Dark;
    run.follow(views);
    run.refresh(&mut CodeGeneratorV2::new(views, &windows, &theme, types, flows));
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
            .filter(|carried| !carried.maybe)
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

/// A flow that starts with a button, and a field for it to change.
fn pressed(
    views: &mut BTreeMap<Uuid, AppView>,
    view: Uuid,
    nodes: impl FnOnce(&mut AppFlow),
) -> (WidgetId, AppFlow) {
    let button = add(views, view, WidgetType::Button);
    let row = EventRow { widget: Some((view, button)), event: "on_press".to_string() };
    let mut flow = AppFlow::new("Press", Trigger::Events(vec![row]));
    nodes(&mut flow);
    (button, flow)
}

fn own(views: &BTreeMap<Uuid, AppView>, view: Uuid, name: &str) -> FieldRef {
    let field = views[&view].custom_state.iter().find(|field| field.name == name).unwrap();
    FieldRef { view, source: FieldSource::Own(field.id), path: Vec::new() }
}

fn formula(code: &str) -> Value {
    Value::Formula(code.to_string())
}

fn set(field: &FieldRef, value: Value) -> NodeKind {
    NodeKind::Set(vec![Change { field: Some(field.clone()), value }])
}

#[test]
fn ways_that_part_and_meet_again_run_what_follows_once() {
    let (id, mut views) = page(&[("n", FieldType::I32, "0"), ("path", FieldType::String, "")]);
    let (n, path) = (own(&views, id, "n"), own(&views, id, "path"));
    let step = |text: &str| set(&path, formula(&format!("format!(\"{{}}{text}\", self.path)")));
    let (button, flow) = pressed(&mut views, id, |flow| {
        let more = flow.then(TRIGGER, 0, set(&n, formula("self.n + 1")));
        let test = |is, right: &str| Test {
            left: Value::Field(n.clone()),
            is,
            right: Value::Typed(right.to_string()),
        };
        let choose =
            flow.then(more, 0, NodeKind::If { tests: vec![test(Is::Less, "2")], any: false });
        let first = flow.then(choose, 0, step("a"));
        let arms = vec!["2".to_string(), "3".to_string()];
        let matched = flow.then(choose, 1, NodeKind::Match { on: Value::Field(n.clone()), arms });
        let (two, three) = (flow.then(matched, 0, step("b")), flow.then(matched, 1, step("c")));
        let last = flow.then(first, 0, step("."));
        for (from, way) in [(two, 0), (three, 0), (matched, 2)] {
            flow.connect(crate::action_system::flow::Wire { from, way, to: last });
        }
    });
    let mut run = Run::default();
    refresh_with(&mut run, &views, &TypeSystem::new(), &[flow]);
    for _ in 0..4 {
        run.event((id, button, "on_press"), Vec::new());
    }
    assert_eq!(problems(&run), Vec::<String>::new());
    assert_eq!(run.value(id, "path"), Some("a.b.c.."));
}

#[test]
fn a_bool_is_toggled_and_nothing_else_is() {
    let (id, mut views) = page(&[("n", FieldType::I32, "0"), ("ok", FieldType::Bool, "false")]);
    let (n, ok) = (own(&views, id, "n"), own(&views, id, "ok"));
    let (button, good) = pressed(&mut views, id, |flow| {
        flow.then(TRIGGER, 0, set(&ok, Value::Opposite));
    });
    let (_, wrong) = pressed(&mut views, id, |flow| {
        flow.then(TRIGGER, 0, set(&n, Value::Opposite));
    });

    let mut run = Run::default();
    refresh_with(&mut run, &views, &TypeSystem::new(), &[good, wrong]);
    for after in ["true", "false", "true"] {
        run.event((id, button, "on_press"), Vec::new());
        assert_eq!(run.value(id, "ok"), Some(after));
    }
    let problems = problems(&run);
    assert!(problems.len() == 1 && problems[0].contains("toggled"), "{problems:?}");
}

#[test]
fn what_is_not_finished_is_named_and_the_rest_runs() {
    let (id, mut views) = page(&[("n", FieldType::I32, "0"), ("ok", FieldType::Bool, "false")]);
    let (n, ok) = (own(&views, id, "n"), own(&views, id, "ok"));
    let (button, good) = pressed(&mut views, id, |flow| {
        let typed = flow.then(TRIGGER, 0, set(&n, Value::Typed("many".to_string())));
        flow.then(typed, 0, set(&ok, Value::Typed("true".to_string())));
    });
    let (_, round) = pressed(&mut views, id, |flow| {
        let one = flow.then(TRIGGER, 0, NodeKind::GoTo(None));
        flow.connect(crate::action_system::flow::Wire { from: one, way: 0, to: one });
    });
    let (_, wrong) = pressed(&mut views, id, |flow| {
        flow.then(TRIGGER, 0, set(&n, formula("self.nowhere")));
    });

    let mut run = Run::default();
    let flows = [good, round, wrong];
    refresh_with(&mut run, &views, &TypeSystem::new(), &flows);
    let named: Vec<_> = run
        .problems()
        .map(|problem| match problem.origin {
            Some(Origin::Flow { flow, node }) => {
                (flows.iter().position(|other| other.id == flow).unwrap(), node)
            }
            _ => panic!("{problem:?}"),
        })
        .collect();
    assert_eq!(named, [(2, 1), (0, 1), (1, 1), (1, 1)], "{:?}", problems(&run));

    run.event((id, button, "on_press"), Vec::new());
    assert_eq!(run.value(id, "ok"), Some("true"));
}

#[test]
fn going_to_a_page_shows_it_and_timers_run() {
    let (id, mut views) = page(&[("ticks", FieldType::U32, "0")]);
    let detail = AppView::with_id(Uuid::new_v4(), "Detail".to_string(), 1);
    let other = detail.id;
    views.insert(other, detail);
    let (there, go) = pressed(&mut views, id, |flow| {
        flow.then(TRIGGER, 0, NodeKind::GoTo(Some(Destination::Page(other))));
    });
    let (back, home) = pressed(&mut views, other, |flow| {
        flow.then(TRIGGER, 0, NodeKind::GoTo(Some(Destination::Page(id))));
    });
    let mut tick = AppFlow::new("Tick", Trigger::Timer { interval_ms: 1000 });
    tick.then(TRIGGER, 0, set(&own(&views, id, "ticks"), formula("self.ticks + 1")));
    let mut begin = AppFlow::new("Begin", Trigger::Start);
    begin.then(TRIGGER, 0, set(&own(&views, id, "ticks"), Value::Typed("5".to_string())));

    let mut run = Run::default();
    let timer = tick.id;
    refresh_with(&mut run, &views, &TypeSystem::new(), &[go, home, tick, begin]);
    assert_eq!(problems(&run), Vec::<String>::new());
    assert_eq!(run.signals.len(), 1);

    run.event((id, there, "on_press"), Vec::new());
    assert_eq!((run.page, run.value(id, "current_view")), (Some(other), Some("Detail")));
    run.event((other, back, "on_press"), Vec::new());
    assert_eq!(run.page, Some(id));
    // Looking at another page is going there, too.
    run.page = Some(other);
    run.event((other, back, "on_press"), Vec::new());
    assert_eq!(run.page, Some(id));

    run.signal(timer);
    assert_eq!(run.value(id, "ticks"), Some("6"));
}

#[test]
fn every_type_comes_back_from_the_database() {
    use crate::code_gen_version_two::compile_check::pump;
    use crate::database::test_db::TestDatabase;

    let mut types = TypeSystem::new();
    let kind = types.add_enum("Kind".into(), vec!["One".into(), "Two".into()]).unwrap();
    let inner = types.add_struct("Inner".into()).unwrap();
    types.add_struct_field(inner, "name".into(), FieldType::String).unwrap();
    let of = types.add_enum("Of".into(), vec!["None_".into(), "Some_".into()]).unwrap();
    let some = types.enums[&of].variants[1].id;
    types.add_variant_field(of, some, "to".into(), FieldType::CustomStruct(inner)).unwrap();
    let all = types.add_struct("All".into()).unwrap();
    let day = "chrono::NaiveDate::from_ymd_opt(2026, 2, 3).unwrap()";
    let given = [
        (FieldType::String, "\"O'Brien; \\\"ü\\\"\\n\".to_string()".to_string()),
        (FieldType::Bool, "true".into()),
        (FieldType::I32, "-3".into()),
        (FieldType::I64, "-4000000000".into()),
        (FieldType::U32, "5".into()),
        (FieldType::U64, "6".into()),
        (FieldType::Usize, "7".into()),
        (FieldType::F32, "0.5".into()),
        (FieldType::F64, "1.25".into()),
        (FieldType::Decimal, "\"10.10\".parse::<rust_decimal::Decimal>().unwrap()".into()),
        (FieldType::Date, day.into()),
        (FieldType::DateTime, format!("{day}.and_hms_opt(9, 30, 5).unwrap()")),
        (FieldType::CustomEnum(kind), "Kind::Two".into()),
        (FieldType::CustomEnum(of), "Of::Some_ { to: Inner { name: \"in\".to_string() } }".into()),
        (FieldType::CustomStruct(inner), "Inner { name: \"x\".to_string() }".into()),
        (
            FieldType::Vec(Box::new(FieldType::Option(Box::new(FieldType::String)))),
            "vec![Some(\"a\".to_string()), None]".into(),
        ),
    ];
    let mut made = Vec::new();
    for (at, (ty, value)) in given.into_iter().enumerate() {
        let maybe = FieldType::Option(Box::new(ty.clone()));
        for (name, ty, value) in [
            (format!("a{at}"), ty, value.clone()),
            (format!("b{at}"), maybe.clone(), format!("Some({value})")),
            (format!("c{at}"), maybe, "None".to_string()),
        ] {
            types.add_struct_field(all, name.clone(), ty).unwrap();
            made.push(format!("{name}: {value}"));
        }
    }
    types.keep(all, true).unwrap();

    let list = FieldType::Vec(Box::new(FieldType::CustomStruct(all)));
    let (view, mut views) = page(&[("list", list, "")]);
    views.get_mut(&view).unwrap().custom_state[0].kept = true;
    let mut flow = AppFlow::new("Add", Trigger::Timer { interval_ms: 1000 });
    let value = formula(&format!("All {{ id: uuid::Uuid::nil(), {} }}", made.join(", ")));
    flow.then(TRIGGER, 0, NodeKind::AddItem { list: Some(own(&views, view, "list")), value });
    let flows = [flow];

    let database = TestDatabase::default();
    let mut run = Run::with_database();
    refresh_with(&mut run, &views, &types, &flows);
    pump(&mut run, &database);
    for _ in 0..2 {
        run.signal(flows[0].id);
        pump(&mut run, &database);
    }
    assert_eq!(problems(&run), Vec::<String>::new());
    let before = run.value(view, "list").unwrap().to_string();
    assert!(before.matches("a0: \"O'Brien").count() == 2, "{before}");
    assert!(!before.contains("id: 00000000"), "{before}");
    run.restart();
    assert_eq!(run.value(view, "list"), Some("[]"));
    pump(&mut run, &database);
    assert_eq!(run.value(view, "list"), Some(before.as_str()));
}

#[test]
fn a_flow_that_is_off_does_nothing() {
    let (id, mut views) = page(&[("n", FieldType::I32, "0")]);
    let n = own(&views, id, "n");
    let (button, mut off) = pressed(&mut views, id, |flow| {
        flow.then(TRIGGER, 0, set(&n, formula("self.gone")));
    });
    off.enabled = false;
    let mut timer = AppFlow::new("Tick", Trigger::Timer { interval_ms: 10 });
    timer.enabled = false;

    let mut run = Run::default();
    refresh_with(&mut run, &views, &TypeSystem::new(), &[off, timer]);
    run.event((id, button, "on_press"), Vec::new());
    assert_eq!(problems(&run), Vec::<String>::new());
    assert!(run.signals.is_empty());
    assert_eq!(run.value(id, "n"), Some("0"));
}

#[test]
fn a_wrong_formula_says_why_on_its_node() {
    for (code, why) in [
        ("self.n + \"one\"", "cannot add `&str` to `i32`"),
        ("self.nn + 1", "no field `nn` on type `App`"),
        ("self.n +", "Something is missing at the end"),
        ("self.name", "expected `i32`, found `String`"),
        ("(self.n", "A ) is missing"),
        ("self.n // more", "no room for comments"),
        ("self.n / 0", "divide by zero"),
        ("self.list[3]", "out of bounds"),
        ("loop {}", "ran for too long"),
    ] {
        let list = FieldType::Vec(Box::new(FieldType::I32));
        let (id, mut views) =
            page(&[("n", FieldType::I32, "1"), ("name", FieldType::String, ""), ("list", list, "")]);
        let n = own(&views, id, "n");
        let (button, flow) = pressed(&mut views, id, |flow| {
            flow.then(TRIGGER, 0, set(&n, formula(code)));
        });
        // What is beside it goes on working.
        let (other, good) = pressed(&mut views, id, |flow| {
            flow.then(TRIGGER, 0, set(&n, formula("self.n + 1")));
        });
        let broken = flow.id;
        let mut run = Run::default();
        refresh_with(&mut run, &views, &TypeSystem::new(), &[flow, good]);
        run.event((id, other, "on_press"), Vec::new());
        assert_eq!(run.value(id, "n"), Some("2"), "{code}");
        run.event((id, button, "on_press"), Vec::new());

        let found: Vec<_> = run.problems().map(|problem| problem.text.clone()).collect();
        assert!(found.len() == 1 && found[0].contains(why), "{code}: {found:?}");
        if code != "loop {}" {
            assert_eq!(run.problems_in(broken).map(|(node, _)| node).collect::<Vec<_>>(), [1]);
        }
        assert_eq!(run.value(id, "n"), Some("2"), "{code}");
    }
}

#[test]
fn a_starting_value_that_is_not_closed_is_named() {
    let (id, views) = page(&[("n", FieldType::I32, "(3"), ("m", FieldType::I32, "4")]);
    let mut run = Run::default();
    refresh(&mut run, &views, &TypeSystem::new());
    assert_eq!(problems(&run), ["A ) is missing"]);
    assert_eq!((run.value(id, "n"), run.value(id, "m")), (Some("0"), Some("4")));
}

#[test]
fn a_text_shows_what_is_in_the_state() {
    let maybe = FieldType::Option(Box::new(FieldType::String));
    let (id, mut views) =
        page(&[("n", FieldType::I32, "2"), ("who", maybe, "Some(\"Ann\".to_string())")]);
    let label = add(&mut views, id, WidgetType::Text);
    let content = "{self.who} has {self.n * 2} {{x}} {self.gone}";
    let props = |views: &mut BTreeMap<Uuid, AppView>, change: &dyn Fn(&mut String)| {
        let hierarchy = &mut views.get_mut(&id).unwrap().hierarchy;
        change(&mut hierarchy.get_widget_by_id_mut(label).unwrap().properties.text_content);
    };
    props(&mut views, &|text| *text = content.to_string());
    let n = own(&views, id, "n");
    let (button, flow) = pressed(&mut views, id, |flow| {
        flow.then(TRIGGER, 0, set(&n, formula("self.n + 1")));
    });
    let mut run = Run::default();
    refresh_with(&mut run, &views, &TypeSystem::new(), std::slice::from_ref(&flow));
    let shown = |run: &Run| {
        let widget = run.views[&id].hierarchy.get_widget_by_id(label).unwrap();
        widget.properties.text_content.clone()
    };
    assert_eq!(shown(&run), "Ann has 4 {x} {self.gone}");
    assert_eq!(problems(&run), ["no field `gone` on type `App`"]);

    run.event((id, button, "on_press"), Vec::new());
    assert_eq!(shown(&run), "Ann has 6 {x} {self.gone}");

    // A new name for the field reaches the text.
    let types = TypeSystem::new();
    let names = crate::schema::Names::new(&types, &views);
    views.get_mut(&id).unwrap().custom_state[0].name = "count".to_string();
    names.follow(&types, &mut views, &mut []);
    props(&mut views, &|text| {
        assert_eq!(text, "{self.who} has {self.count * 2} {{x}} {self.gone}");
    });
}

#[test]
fn a_name_is_only_there_after_what_makes_it() {
    let (types, order, _) = order_types();
    let FieldType::CustomStruct(order_id) = order else { unreachable!() };
    let ids = types.get_struct(order_id).unwrap().fields[0].id;
    let (id, mut views) = page(&[
        ("orders", FieldType::Vec(Box::new(order)), "Vec::new()"),
        ("n", FieldType::I32, "0"),
    ]);
    let (orders, n) = (own(&views, id, "orders"), own(&views, id, "n"));
    let named = |name: &str| Value::Event(name.to_string());
    let value = formula("uuid::Uuid::new_v4()");
    let fields = vec![ItemChange { field: Some(ids), value }];
    let make = NodeKind::Make { of: Some(order_id), name: "new_order".to_string(), fields };
    let (button, good) = pressed(&mut views, id, |flow| {
        let made = flow.then(TRIGGER, 0, make.clone());
        let list = Some(orders.clone());
        flow.then(made, 0, NodeKind::AddItem { list, value: named("new_order") });
    });
    // The way for what cannot be read does not have the number.
    let (_, bad) = pressed(&mut views, id, |flow| {
        let read = NodeKind::Read {
            from: Value::Typed("4".to_string()),
            to: FieldType::I32,
            name: "read".to_string(),
        };
        let read = flow.then(TRIGGER, 0, read);
        flow.then(read, 0, set(&n, named("read")));
        flow.then(read, 1, set(&n, named("read")));
        flow.then(read, 0, NodeKind::Clear(None));
    });
    let (_, taken) = pressed(&mut views, id, |flow| {
        let mut make = make.clone();
        let NodeKind::Make { name, .. } = &mut make else { unreachable!() };
        *name = "self".to_string();
        flow.then(TRIGGER, 0, make);
    });
    let mut run = Run::default();
    refresh_with(&mut run, &views, &types, &[good, bad, taken]);
    assert_eq!(
        problems(&run),
        [
            "Choose a field to clear",
            "There is no \"read\" here",
            "'self' is a word Rust keeps for itself",
        ]
    );

    run.event((id, button, "on_press"), Vec::new());
    run.event((id, button, "on_press"), Vec::new());
    let made = run.value(id, "orders").unwrap();
    assert_eq!(made.matches("Order {").count(), 2, "{made}");
    assert_eq!(made.matches("00000000-0000").count(), 0, "{made}");
}
