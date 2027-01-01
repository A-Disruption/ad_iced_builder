//! What is saved is what is opened again.

use super::*;
use crate::code_gen_version_two::CodeGeneratorV2;
use crate::data_structures::types::types::WidgetType;
use crate::persistence::{SerializableThemesRef, deserialize_project};
use crate::views::theme_and_stylefn_builder::CustomThemes;
use std::collections::HashMap;

type Files = HashMap<String, String>;

/// Toasts are told apart by the number of their widget, and nothing depends
/// on which one that is.
fn masked(files: Files) -> BTreeMap<String, String> {
    let mask = |text: String| {
        let lines = text.lines().map(|line| match line.contains("u64") {
            true => {
                let words = line.split_inclusive(|c: char| !c.is_alphanumeric());
                words
                    .map(|word| {
                        let number = word.trim_end_matches(|c: char| !c.is_alphanumeric());
                        let digits = number.strip_suffix("u64").unwrap_or("x");
                        match !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                            true => word.replace(digits, "#"),
                            false => word.to_string(),
                        }
                    })
                    .collect::<String>()
            }
            false => line.to_string(),
        });
        lines.collect::<Vec<_>>().join("\n")
    };
    files.into_iter().map(|(name, text)| (name, mask(text))).collect()
}

fn files(data: &ProjectDataRef<'_>) -> BTreeMap<String, String> {
    let windows = BTreeMap::new();
    let theme = iced::Theme::Dark;
    let mut styles = CustomThemes::new(&theme);
    styles.restore_styles(data.custom_styles.styles.clone());
    let mut generator =
        CodeGeneratorV2::new(data.views, &windows, &theme, data.type_system, data.flows);
    generator.set_design(data.design);
    masked(generator.generate_project_structure(&styles))
}

pub fn borrowed(data: &ProjectData) -> ProjectDataRef<'_> {
    ProjectDataRef {
        format_version: FORMAT_VERSION,
        app_name: &data.app_name,
        flows: &data.flows,
        views: &data.views,
        selected_view_id: data.selected_view_id,
        custom_styles: SerializableThemesRef { theme_name: "", styles: &data.custom_styles.styles },
        type_system: &data.type_system,
        theme_name: &data.theme_name,
        window: data.window.as_ref(),
        design: data.design.as_ref().expect("a project that was read has one"),
        schema_layout: &data.schema_layout,
        exports_starting: data.exports_starting,
        exported: &data.exported,
        starting: None,
    }
}

fn numbered(text: &str) -> String {
    text.lines().enumerate().map(|(at, line)| format!("{:4} {line}\n", at + 1)).collect()
}

/// Saves a project, opens it again, and has both make the same application.
pub fn check(data: &ProjectDataRef<'_>) -> String {
    let text = write(data);
    if let Some(folder) = std::env::var_os("WRITE_SAMPLES") {
        // By what is in it, as they have no names here.
        let name = format!("{}.adui", Ids::derived(&text, 0).simple());
        std::fs::write(std::path::Path::new(&folder).join(name), &text).unwrap();
    }
    let read = read(&text).unwrap_or_else(|troubles| {
        panic!("what was written cannot be read: {troubles:#?}\n{}", numbered(&text))
    });
    let read = read.data;
    let again = borrowed(&read);
    let (before, after) = (files(data), files(&again));
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>(),
        "other files\n{text}"
    );
    for (name, before) in &before {
        let after = &after[name];
        if let Some((at, (one, two))) = before.lines().zip(after.lines()).enumerate().find(|(_, (a, b))| a != b) {
            let around = before.lines().skip(at.saturating_sub(8)).take(12).collect::<Vec<_>>().join("\n");
            panic!("{name}:{} is another\n  was {one}\n  now {two}\n{around}\n{}", at + 1, numbered(&text));
        }
        assert_eq!(before.lines().count(), after.lines().count(), "{name} has more or fewer lines");
    }
    let twice = write(&again);
    if let Some((one, two)) = text.lines().zip(twice.lines()).find(|(a, b)| a != b) {
        panic!("saved again it is another text\n  was {one}\n  now {two}\n{}", numbered(&text));
    }
    text
}

/// Checks a project of the compile check on its way.
pub fn check_parts(
    views: &BTreeMap<Uuid, AppView>,
    types: &TypeSystem,
    flows: &[AppFlow],
    design: &Design,
    styles: &CustomThemes,
) -> String {
    let data = ProjectDataRef {
        format_version: FORMAT_VERSION,
        app_name: "Sample",
        flows,
        views,
        selected_view_id: Uuid::nil(),
        custom_styles: SerializableThemesRef { theme_name: "", styles: styles.styles() },
        type_system: types,
        theme_name: "Dark",
        window: None,
        design,
        schema_layout: &Default::default(),
        exports_starting: true,
        exported: &Default::default(),
        starting: None,
    };
    check(&data)
}

/// Opens any project, so that one made by hand can be tried:
/// `PROJECT=path cargo test a_project_of_choice -- --ignored --nocapture`.
#[test]
#[ignore = "needs a PROJECT"]
fn a_project_of_choice() {
    let text = std::fs::read_to_string(std::env::var("PROJECT").unwrap()).unwrap();
    let mut data = match text.starts_with('{') {
        true => deserialize_project(&text).unwrap(),
        false => match read(&text) {
            Ok(read) => {
                println!("notes: {:#?}", read.notes);
                read.data
            }
            Err(troubles) => panic!("{troubles:#?}"),
        },
    };
    let design = data.design.get_or_insert_default().clone();
    for view in data.views.values_mut() {
        view.hierarchy.post_load();
        view.hierarchy.refresh_looks(&design);
    }
    println!("{}", check(&borrowed(&data)));
}

/// Setting a bool to what it is not is written in words of its own.
#[test]
fn a_toggle_stays_one() {
    use crate::action_system::flow::{NodeKind, Value};
    let text = include_str!("sample.adui")
        .replace("      note: String", "      checked: bool\n      note: String")
        .replace("note: Too many urgent tickets", "checked: =not itself");
    let toggles = |text: &str| {
        let data = read(text).unwrap_or_else(|troubles| panic!("{troubles:#?}")).data;
        let nodes = data.flows.iter().flat_map(|flow| &flow.nodes);
        let all = nodes.filter(|node| matches!(&node.kind, NodeKind::Set(all) if all[0].value == Value::Opposite));
        (all.count(), write(&borrowed(&data)))
    };
    let (count, written) = toggles(&text);
    assert_eq!(count, 1);
    assert!(written.contains("=not itself"), "{written}");
    assert_eq!(toggles(&written).0, 1);
}

/// A file leaves out what is as it is anyway, so what that is may only change
/// together with the version of the format.
#[test]
fn defaults_change_with_the_version() {
    let mut all = format!("{}{}", as_json(Design::default()), as_json(WindowConfig::visualizer()));
    for (_, kind) in widgets::KINDS.iter() {
        all.push_str(&as_json(&widgets::settings(*kind).start).to_string());
    }
    let now = Ids::derived(&all, 0).to_string();
    let then = include_str!("defaults.txt");
    let line = format!("{FORMAT_VERSION} {now}");
    if std::env::var_os("WRITE_DEFAULTS").is_some() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/project_file/defaults.txt"), &line).unwrap();
        return;
    }
    assert_eq!(
        then.trim(),
        line,
        "A default changed. Files that rely on the old one would look different: raise FORMAT_VERSION, \
         have older files say what they relied on, and run this test with WRITE_DEFAULTS set"
    );
}

/// What an AI wrote without any of the builder's part.
#[test]
fn a_file_without_ids_opens_the_same_every_time() {
    let text = include_str!("sample.adui");
    let ids = |text: &str| {
        let data = read(text).unwrap_or_else(|troubles| panic!("{troubles:#?}")).data;
        (data.views.keys().copied().collect::<Vec<_>>(), data.type_system, data.flows[0].id)
    };
    assert!(ids(text) == ids(text));

    // What was renamed keeps its ID, and has no need of the note any more.
    let (_, types, _) = ids(text);
    let renamed = text.replace("title: String", "name: { type: String, was: title }").replace("title: =", "name: =");
    let read = read(&renamed).unwrap_or_else(|troubles| panic!("{troubles:#?}")).data;
    let id = |types: &TypeSystem, name: &str| {
        types.structs.values().flat_map(|def| &def.fields).find(|field| field.name == name).map(|field| field.id)
    };
    assert_eq!(id(&types, "title"), id(&read.type_system, "name"));
    let again = check(&borrowed(&read));
    assert!(!again.contains("was:") && again.contains("Ticket.name: "), "{again}");
    let again = super::read(&again).unwrap().data;
    assert_eq!(id(&types, "title"), id(&again.type_system, "name"));
}

#[test]
fn what_is_wrong_is_said_with_its_line() {
    let text = include_str!("sample.adui");
    let line = |part: &str| text.lines().position(|line| line.contains(part)).unwrap() + 1;
    for (from, to, says) in [
        ("level: Level", "level: Levle", "Did you mean `Level`?"),
        ("name: close_all", "nam: close_all", "nam"),
        ("- button: Add", "- buton: Add", "Did you mean `button`?"),
        ("when: close_all.on_press", "when: close.on_press", "close"),
        ("- go to: Help", "- go to: Hlep", "There is no page `Hlep`"),
        ("- clear: level", "- cler: level", "Did you mean `clear`?"),
        ("set: { note: Added }", "set: { nte: Added }", "Did you mean `note`?"),
        ("Urgent:", "Urgnt:", "Urgent"),
    ] {
        assert!(text.contains(from), "{from}");
        let troubles = read(&text.replacen(from, to, 1)).err().unwrap_or_else(|| panic!("{to} is taken"));
        assert!(
            troubles.iter().any(|trouble| trouble.line == line(from) && trouble.text.contains(says)),
            "{to} on line {}: {troubles:#?}",
            line(from)
        );
    }
}
#[test]
#[ignore]
fn scratch() {
    let s = widgets::settings(crate::data_structures::types::types::WidgetType::Button);
    for (k, v) in &s.start { println!("{k} = {v}"); }
}

/// Every example of a step works, in a project that has what it is about.
#[test]
fn the_steps_that_are_shown_work() {
    let state = "types:
  Ticket:
    key: id
    fields: { id: i64, title: String, open: bool, price: Decimal }
  Status:
    variants: [Unpaid, Paid]
  Order:
    fields: { customer: String, status: Status }
pages:
  Main:
    state:
      note: String
      count: i64
      chosen: Option<usize>
      order: Order
      tickets: Vec<Ticket>
      items: Vec<Ticket>
      total: Decimal
    layout:
      column:
      children:
        - text_input: \"\"
          name: customer
        - text_input: \"\"
          name: title
        - text_input: \"\"
          name: name
        - text_input: \"\"
          name: count
  Help:
    layout:
      column:
flows:
  Add up:
    when: called
    do:
      - stop
";
    for (step, _, example) in flows::ABOUT {
        let mut lines = example.lines().map(|line| format!("      {line}\n")).collect::<String>();
        // What some of them are about comes from the step before.
        lines = match step {
            "add" => format!("      - make: Ticket\n        as: new_ticket\n{lines}"),
            "change" => {
                let inside = lines.lines().map(|line| format!("    {line}\n")).collect::<String>();
                format!("      - for each: tickets\n        as: ticket\n        do:\n{inside}")
            }
            "continue at" => {
                let end = "      - set: { note: \"\" }\n        label: clean up\n";
                format!("      - if: =count is 1\n        then:\n    {lines}{end}")
            }
            _ => lines,
        };
        let text = format!("{state}  Test:\n    when: called\n    do:\n{lines}");
        let read = read(&text).unwrap_or_else(|troubles| panic!("{step}: {troubles:?}\n{}", numbered(&text)));
        let it = crate::command::Headless::new(read);
        assert_eq!(it.problems(), [], "{step}\n{}", numbered(&text));
        assert_eq!(it.read.hints, [], "{step}");
        assert!(flows::about(step).is_some());
    }
}

#[test]
fn a_page_is_not_called_like_a_type() {
    let text = include_str!("sample.adui").replace("  Help:\n", "  Ticket:\n").replace("go to: Help", "go to: Ticket");
    let text = text.replace("  Help:\r\n", "  Ticket:\r\n");
    let notes = read(&text).unwrap().notes;
    assert!(notes.iter().any(|note| note.line > 0 && note.text.contains("is a type already")), "{notes:?}");
}

#[test]
fn line_endings_make_no_difference() {
    let text = include_str!("../../examples/order_screen.adui").replace("\r\n", "\n");
    let as_json = |text: &str| {
        let data = read(text).unwrap().data;
        (serde_json::to_string(&data.views).unwrap(), serde_json::to_string(&data.flows).unwrap())
    };
    assert_eq!(as_json(&text), as_json(&text.replace('\n', "\r\n")));
}

#[test]
fn a_broken_formula_is_on_its_line() {
    let text = include_str!("sample.adui").replace("[add.on_press, title.on_submit]", "add.on_press");
    let problems = |text: &str| {
        crate::command::Headless::new(read(text).unwrap_or_else(|troubles| panic!("{troubles:#?}"))).problems()
    };
    assert_eq!(problems(&text), []);
    for (from, to) in [
        ("{self.note}", "{self.note.lenn()}"),
        ("=self.urgent + 1", "=self.urgnt + 1"),
        ("set: { note: Added }", "set: { urgent: Added }"),
        ("note: String", "note: { type: String, starts: \"5 +\" }"),
    ] {
        let line = text.lines().position(|line| line.contains(from)).unwrap() + 1;
        let found = problems(&text.replacen(from, to, 1));
        assert!(found.iter().any(|(at, _)| *at == line), "{to} on line {line}: {found:#?}");
    }
}

#[test]
fn everything_can_be_described() {
    for (word, kind) in widgets::KINDS.iter() {
        let text = describe::about(word, None).unwrap();
        assert!(text.starts_with(word.as_str()), "{text}");
        for (event, _) in describe::events(*kind) {
            assert!(text.contains(&format!("name.{}", event.name)), "{text}");
        }
        // A setting nobody can say anything about is of no help.
        for line in text.lines().filter(|line| line.starts_with("  ") && line.contains("  # ")) {
            assert!(!line.trim_end().ends_with('#') && !line.contains("  #  ("), "{word}: {line}");
        }
    }
    let submit = describe::about("text_input", None).unwrap();
    assert!(submit.contains("name.on_submit, with the setting `on_submit: true`"), "{submit}");
}

/// What an AI wrote the first time one built something in the window.
#[test]
fn nothing_is_passed_over_without_a_word() {
    let text = include_str!("sample.adui").replace("\r\n", "\n");
    for design in ["design: Moonveil", "design: moonveil", "design:\n  system: Moonveil"] {
        let read = read(&format!("{design}\n\n{text}")).unwrap();
        assert_eq!(read.data.design.unwrap().system, DesignSystem::Moonveil, "{design}");
    }
    let wrong = |text: String| match read(&text) {
        Err(troubles) => troubles,
        Ok(_) => panic!("this went through: {text}"),
    };
    let troubles = wrong(format!("design: Moonvale\n\n{text}"));
    assert!(troubles[0].line == 1 && troubles[0].text.contains("There are two"), "{troubles:?}");
    let troubles = wrong(format!("window: Moonveil\n\n{text}"));
    assert!(troubles[0].text.contains("names of its own"), "{troubles:?}");

    let page = |design: &str, widget: &str| {
        let text = format!("design: {design}\npages:\n  Main:\n    main: yes\n    layout: {{ column: , children: [ {widget} ] }}\n");
        read(&text).unwrap_or_else(|troubles| panic!("{troubles:?}"))
    };
    let hints = |design: &str, widget: &str| page(design, widget).hints;
    let button = "{ button: Go, style: Text, active_style_name: Background }";
    assert_eq!(hints("Iced", button), []);
    let found = hints("Moonveil", button);
    assert!(found.len() == 2 && found.iter().all(|hint| hint.text.contains("Moonveil has no style")), "{found:?}");
    assert_eq!(hints("Moonveil", "{ button: Go }"), []);
    assert_eq!(hints("Moonveil", "{ text_editor: , style: Default }"), []);
    // One of Moonveil's own, so iced's styles mean nothing on it.
    assert_eq!(hints("Moonveil", "{ slider: , style: Default }").len(), 1);
    assert_eq!(hints("Moonveil", "{ slider: , style: Danger }"), []);
}

#[test]
fn a_name_with_parts_is_reported() {
    let Err(troubles) = read("app:\n  name: Shop\npages:\n  Main:\n    layout: { text: Hi }\n") else {
        panic!("it was opened without a word");
    };
    assert!(format!("{troubles:?}").contains("`app` is one name"), "{troubles:?}");
}

#[test]
fn a_page_goes_in_the_title_bar() {
    let text = "app: Shop\nwindow:\n  width: 1100\n  height: 700\n  use_native_frame: true\n  \
                title_bar: Top bar\npages:\n  Main:\n    main: yes\n    layout: { text: Hi }\n  Top bar:\n    layout: { row: , children: [ { text: Search } ] }\n";
    let read = read(text).unwrap_or_else(|troubles| panic!("{troubles:?}"));
    let window = read.data.window.as_ref().expect("a window");
    assert!(window.use_native_frame);
    assert_eq!(window.draft_width, "1100");
    let page = window.title_bar_view_id.expect("a page");
    assert_eq!(read.data.views[&page].name, "Top bar");
}

#[test]
fn what_follows_from_a_file_is_there() {
    let text = "pages:\n  Main:\n    main: true\n    layout:\n      column:\n      children:\n        \
                - markdown: \"# Hello\"\n        - qr_code: https://a.b\n        - vertical_slider:\n        \
                - combo_box: Find\n          options: [One, Two]\n";
    let data = read(text).unwrap_or_else(|troubles| panic!("{troubles:?}")).data;
    let view = data.views.values().next().unwrap();
    let mut seen = 0;
    crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
        let props = &widget.properties;
        match widget.widget_type {
            WidgetType::Markdown => assert_eq!(props.markdown_content.len(), 1),
            WidgetType::QRCode => assert!(props.qrcode_data.is_some()),
            WidgetType::VerticalSlider => assert_eq!(props.height, iced::Length::Fixed(200.0)),
            WidgetType::ComboBox => assert_eq!(props.combobox_state.options(), ["One", "Two"]),
            _ => return,
        }
        seen += 1;
    });
    assert_eq!(seen, 4);
}

#[test]
fn several_are_described_at_once() {
    let all = describe::all_about(&["slider", "radio"]).unwrap();
    assert!(all.contains("name.on_change") && all.contains("radio: one of several"), "{all}");
    assert!(describe::all_about(&["for", "each"]).is_ok());
    let problem = describe::all_about(&["slider", "pick_lost"]).unwrap_err();
    assert!(problem.contains("pick_list"), "{problem}");
}
