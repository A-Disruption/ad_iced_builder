//! What there is to write in a project, for whoever cannot see the builder.
//!
//! All of it is asked of the code that reads a project, so that nothing is
//! promised here that does not work there.

use super::tree::{Kind, Node, closest};
use super::widgets::{KINDS, PARTS, head, options, settings, to_node, word_for};
use super::{Read, flows, used};
use crate::code_gen_version_two::builder::to_snake_case;
use crate::data_structures::properties::properties::Properties;
use crate::data_structures::types::type_implementations::DataTableColumn;
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
use crate::design_system::{Design, DesignSystem, Prop, RoleKey};
use crate::enum_builder::TypeSystem;
use crate::logic::parts::{self, WidgetEvent};
use crate::project_file::widgets::{is_padding_like, prop_word};
use crate::views::theme_and_stylefn_builder::CustomThemes;
use serde_json::{Value as Json, json};
use std::collections::HashMap;
use std::fmt::Write as _;

pub const SYSTEMS: [DesignSystem; 2] = [DesignSystem::Iced, DesignSystem::Moonveil];

fn one_line(node: &Node) -> String {
    match &node.kind {
        Kind::Map(entries) if !entries.is_empty() => {
            let inside = entries.iter().map(|entry| format!("{}: {}", entry.key, one_line(&entry.value)));
            format!("{{ {} }}", inside.collect::<Vec<_>>().join(", "))
        }
        _ => {
            let text = super::tree::write(&Node::map().with("x", node.clone()));
            text.trim().trim_start_matches("x:").trim().to_string()
        }
    }
}

// ─── Widgets ─────────────────────────────────────────────────────────────────

fn styles_of(kind: WidgetType) -> String {
    let styles = CustomThemes::new(&iced::Theme::Dark);
    let all = SYSTEMS.map(|system| {
        let names = crate::views::design_controls::style_names(kind, system, &styles);
        (!names.is_empty()).then(|| format!("on {system}: {}", names.join(", ")))
    });
    all.into_iter().flatten().collect::<Vec<_>>().join("; ")
}

/// What a setting can be, in words.
fn takes(kind: WidgetType, key: &str) -> String {
    let start = &settings(kind).start;
    match key {
        "referenced_view_id" => return "a page".to_string(),
        "extra_view_ids" => return "a list of pages".to_string(),
        "referenced_enum" => return "a type with variants".to_string(),
        "picklist_linked" => return "a type with a `key`, whose rows are the choices".to_string(),
        "table_referenced_struct" | "data_table_referenced_struct" => {
            return "a type with fields; what a row is".to_string();
        }
        "rows_from" => return "Rust for the list with the rows, such as self.orders".to_string(),
        "data_table_columns" => {
            let column = serde_json::to_value(DataTableColumn::default()).unwrap_or_default();
            let start = one_line(&to_node(&column));
            return format!(
                "a list of fields, or for more of columns such as {start}. sizing: Fit (as wide as what is in it, \
                 from min_width to max_width), Fixed (width) or Fill (a share of what is left, by weight, but not \
                 under min_width). align: Left, Center, Right"
            );
        }
        "custom_style_name" => {
            return match styles_of(kind) {
                none if none.is_empty() => "a style, of your own only".to_string(),
                styles => format!("a style; {styles}"),
            };
        }
        "style_condition_field" => return "what decides about active_style_name: state, such as is_open".to_string(),
        "style_condition_value" => {
            return "Rust the state has to be equal to, such as Level::High; not needed for a yes or no".to_string();
        }
        "active_style_name" => return "the style while style_condition_field is true, or is style_condition_value".to_string(),
        key if key.ends_with("icon_name") => {
            return "an icon; `describe icons word` finds one".to_string();
        }
        key if key.ends_with("_family") => {
            return crate::icon::families().map(str::to_string).collect::<Vec<_>>().join(", ");
        }
        _ => {}
    }
    let like = &start[key];
    let trial = |value: Json| {
        let mut trial = start.clone();
        trial.insert(key.to_string(), value);
        serde_json::from_value::<Properties>(Json::Object(trial)).map_err(|error| error.to_string())
    };
    let error = trial(json!("\u{1}")).err().unwrap_or_default();
    let is_length = super::widgets::is_length_like(like);
    if error.contains("unknown variant") && !is_length && !like.is_object() {
        return options(&error).join(", ");
    }
    match like {
        Json::Bool(_) => "true or false",
        Json::Number(_) if trial(json!(0.5)).is_ok() => "a number",
        Json::Number(_) => "a whole number",
        Json::String(_) if error.is_empty() => "text",
        _ if is_length || trial(json!("Fill")).is_ok() && !error.is_empty() => {
            "fill, fit, shrink, a number, or `fill 2` for a share"
        }
        like if is_padding_like(like) => "`8`, `8 16` for above and beside, or four numbers from the top clockwise",
        Json::Array(parts) if parts.len() == 4 && parts[0].is_number() => "a color, such as \"#33aa77\"",
        Json::Array(parts) if parts.first().is_some_and(Json::is_string) => "a list of texts",
        Json::Array(parts) => match parts.len() {
            2 => "two numbers in a list",
            _ => "a list",
        },
        Json::Object(_) if like.get("Relative").is_some() => "a number of times the text size, or `20px`",
        Json::Null if trial(json!(1.5)).is_ok() => "a number, or none",
        Json::Null if trial(json!(1)).is_ok() => "a whole number, or none",
        Json::Null if error.is_empty() => "text, or none",
        Json::Null if trial(json!([0.5, 0.5, 0.5, 1.0])).is_ok() => "a color, or none",
        _ => "",
    }
    .to_string()
}

fn value(value: &Json) -> String {
    match value.as_str() {
        Some("None") => "None".to_string(),
        _ => one_line(&to_node(value)).replace(": Fit", ": fit"),
    }
}

fn sample(kind: WidgetType) -> Widget {
    Widget::new(kind, WidgetId(1))
}

/// What a kind of widget reports, and the settings that make it.
pub fn events(kind: WidgetType) -> Vec<(WidgetEvent, Option<String>)> {
    let names = HashMap::from([(WidgetId(1), "it".to_string())]);
    let mut types = TypeSystem::new();
    let row = types.add_struct("TypeOfTheRows".to_string()).ok();
    let of = |mut widget: Widget| {
        widget.properties.data_table_referenced_struct = row;
        parts::events(&widget, &names, &types)
    };
    let mut all: Vec<_> = of(sample(kind)).into_iter().map(|event| (event, None)).collect();
    let settings = settings(kind);
    for (word, (key, _)) in used::of(&word_for(kind)) {
        let choices: Vec<Json> = match &settings.start[&key] {
            Json::Bool(on) => vec![json!(!on)],
            Json::String(_) => {
                let mut trial = settings.start.clone();
                trial.insert(key.clone(), json!("\u{1}"));
                let error = serde_json::from_value::<Properties>(Json::Object(trial)).err();
                let error = error.map(|error| error.to_string()).unwrap_or_default();
                options(&error).into_iter().map(Json::from).collect()
            }
            _ => continue,
        };
        for choice in choices {
            let mut now = settings.start.clone();
            now.insert(key.clone(), choice.clone());
            let Ok(props) = serde_json::from_value::<Properties>(Json::Object(now)) else { continue };
            let mut widget = sample(kind);
            *widget.properties = props;
            for event in of(widget) {
                if !all.iter().any(|(known, _)| known.name == event.name) {
                    let with = format!("{word}: {}", one_line(&to_node(&choice)));
                    all.push((event, Some(with)));
                }
            }
        }
    }
    all
}

fn meaning(kind: WidgetType) -> &'static str {
    use WidgetType as W;
    match kind {
        W::Container => "a box around one widget",
        W::Column => "its children below each other",
        W::Row => "its children beside each other",
        W::Stack => "its children on top of each other",
        W::Scrollable => "scrolls one row, column or box",
        W::Text => "text; {…} in it is Rust, as in \"Hello {self.name}\"",
        W::Button => "a button with this text, or with one child in place of it",
        W::TextInput => "a field for one line; keeps what is typed in the state `name_value`",
        W::TextEditor => "a field for many lines; its text is in the state `name_text`",
        W::Checkbox => "a box to check; the state `name_checked`",
        W::Toggler => "a switch; the state `name_active`",
        W::Radio => "one of several, all shown; the state `name_selected`",
        W::PickList => "one of several, in a menu; the state `name_selected`",
        W::ComboBox => "one of several, found by typing; the state `name_value`",
        W::Slider => "a number between two others; the state `name_value`",
        W::VerticalSlider => "the same, upright",
        W::ProgressBar => "how far something is",
        W::Space => "room between things",
        W::Rule => "a line",
        W::Icon => "an icon",
        W::Image => "a picture from a file",
        W::Svg => "a drawing from a file",
        W::Tooltip => "its child, and a text that shows over it",
        W::Markdown => "formatted text",
        W::MouseArea => "reports what the mouse does over its child",
        W::QRCode => "a QR code",
        W::DataTable => "rows from a list in columns, to select, sort and size; the state `name_selected_rows`",
        W::Table => "rows from a list in plain columns",
        W::ViewReference => "another page inside this one; with `more_pages` it switches between them, by `go to` with `in: name`",
        W::Popover => "a button with its text, or its first child instead, and the second in a small window when it is pressed; the state `name_open`",
        W::Menu => "a button with its text, or its first child instead, and the others as the rows of a menu when it is pressed: a button is a row whose `on_press` is the row's, a checkbox or toggler is a row to tick, a radio is a row for each option with one of them ticked, a rule is a line between rows, and a button with `menu_item_kind: Submenu` holds the rows of a menu of its own; the state `name_open`",
        W::Layer => "its child over everything else, as for a dialog, while the state `name_open` is true; not there otherwise",
        W::Toast => "its children as notifications in a corner",
        W::DatePicker => "a button for a day or a range of days; the state `name_selection`",
        W::Collapsible => "a title that folds its child away",
        W::CollapsibleGroup => "collapsibles of which one is open",
        W::Split => "two children with a handle between them",
        W::PaneGrid => "its children as panes to resize, and to drag by their titles; not in something that scrolls",
        W::Grid => "its children in a grid",
        W::Responsive => "its first child in a wide window, the second in a narrow one",
        W::Float => "its child, moved or scaled",
        W::Hover => "its first child, with the second over it while the mouse is there",
        W::Sticky => "its child, which stays in sight when what it is in scrolls",
        W::Opaque => "its child, which lets no press through to what is below, as in a stack",
        W::RichText => "one text of several pieces, which are its children and can each have a look of their own; mind the spaces, as in `text: \"Read \"`. A press on a piece with a `link` is `name.on_link`, and brings =event.link (String)",
        W::ImageViewer => "a picture from a file, to zoom and to move around in",
        W::Badge => "a word or a number on a small colored patch, as for a status; only on Moonveil",
        W::Alert => "a message in a colored box, with this title and a `description`, while the state `name_shown` is true; `on_dismiss` is its cross, which hides it; only on Moonveil",
        W::Spinner => "turns for as long as something takes; only on Moonveil",
        W::Dialog => "a page, which is its first child, with a box over the middle of it while the state `name_open` is true: this title, the second child, and any others as the buttons below. It takes all the room there is, so put it around a whole page, as the first thing in it; a flow opens and closes it; only on Moonveil",
        W::Drawer => "the same as a `dialog`, with a panel that slides in from a side; only on Moonveil",
        W::Snackbar => "a page, which is its child, with messages in a corner of it: the state `name_messages` (Vec<String>). A flow shows one with `add to`; its first line is the title. `on_dismiss` is the cross and `on_action` the button, if there is an `action`; either takes the message away and brings =event.text (String). They stay until then; only on Moonveil",
        W::TabBar => "tabs of which one is chosen, in the state `name_selected`: the text, or one of `choices_from`. It only reports `on_select`; a flow shows what goes with it; only on Moonveil",
        W::Pin => "its child at a certain point",
        W::Sensor => "reports when its child comes into sight",
        W::Themer => "its child in another theme",
    }
}

fn children(kind: WidgetType) -> String {
    let mut view = crate::data_structures::types::types::AppView::with_id(uuid::Uuid::nil(), String::new(), 0);
    let tree = &mut view.hierarchy;
    let column = tree.add_child(WidgetId(0), WidgetType::Column).expect("a page takes a column");
    let Ok(id) = tree.add_child(column, kind) else { return String::new() };
    let Some(widget) = tree.get_widget_by_id(id) else { return String::new() };
    let taken: Vec<String> = KINDS
        .iter()
        .filter(|(_, child)| tree.takes_child(widget, *child, 0).is_ok())
        .map(|(word, _)| word.clone())
        .collect();
    let Some(first) = taken.first().and_then(|word| KINDS.iter().find(|(known, _)| known == word)) else {
        return "No children.".to_string();
    };
    let most = (1..4).find(|count| tree.takes_child(widget, first.1, *count).is_err());
    let count = most.map_or("Children: any number".to_string(), |most| format!("Children: up to {most}"));
    match taken.len() == KINDS.len() {
        true => format!("{count}."),
        false => format!("{count}, of {}.", taken.join(", ")),
    }
}

pub fn widget(kind: WidgetType) -> String {
    let word = word_for(kind);
    let settings = settings(kind);
    let mut out = String::new();
    let main = head(kind).map(|key| &settings.start[key]);
    let main = main.map(|value| one_line(&to_node(value))).unwrap_or_default();
    writeln!(out, "{word}: {}", meaning(kind)).unwrap();
    writeln!(out, "Written as `- {}`. {}", format!("{word}: {main}").trim_end(), children(kind)).unwrap();

    let used = used::of(&word);
    let mut lines = Vec::new();
    for (word, (key, when)) in &used {
        if Some(key.as_str()) == head(kind) || key == "widget_name" {
            continue;
        }
        // What an entry of a menu or a notification has is the same for all.
        let is_of_the_parent = ["in a menu", "in a toast", "in a pane grid", "in a rich text"].contains(&when.as_str());
        if is_of_the_parent || key.starts_with("menu_item_icon") {
            continue;
        }
        let start = value(&settings.start[key]);
        let when = match when.as_str() {
            "" => String::new(),
            when if when.contains(':') => format!(" (with {when})"),
            when => format!(" ({when})"),
        };
        lines.push(format!("  {word}: {start}  # {}{when}", takes(kind, key)));
    }
    if !lines.is_empty() {
        writeln!(out, "\nSettings and what they are if left out:\n{}", lines.join("\n")).unwrap();
    }
    if matches!(kind, WidgetType::Menu | WidgetType::Toast | WidgetType::PaneGrid) {
        let mine = match kind {
            WidgetType::Menu => "menu",
            WidgetType::Toast => "toast",
            _ => "pane",
        };
        writeln!(out, "\nWhat is in it also takes:").unwrap();
        // They go by the same words in every other kind.
        for (word, (key, _)) in used::of("text").iter().filter(|(word, _)| word.starts_with(mine)) {
            writeln!(out, "  {word}: {}  # {}", value(&settings.start[key]), takes(kind, key)).unwrap();
        }
    } else if kind == WidgetType::RichText {
        writeln!(out, "\nWhat is in it also takes:").unwrap();
        for (word, (key, _)) in used::of("text").iter().filter(|(_, (_, when))| when == "in a rich text") {
            writeln!(out, "  {word}: {}  # {}", value(&settings.start[key]), takes(kind, key)).unwrap();
        }
    } else {
        writeln!(out, "\nIn a menu, toast, pane grid or rich text it takes more: see `describe menu toast pane_grid rich_text`.").unwrap();
    }

    let mut governed: Vec<Prop> = Vec::new();
    for system in SYSTEMS {
        governed.extend(Prop::governed(kind, system));
    }
    if !governed.is_empty() {
        let mut words: Vec<&str> = governed.iter().map(|prop| prop_word(*prop, DesignSystem::Iced)).collect();
        words.retain(|word| *word != "other_style");
        words.dedup();
        let mut once: Vec<&str> = Vec::new();
        words.into_iter().for_each(|word| if !once.contains(&word) { once.push(word) });
        writeln!(
            out,
            "\nThe role of the box it is in decides these unless you set them: {}. They also take the \
             steps of the design, as in `spacing: MD` or `text_size: Title`. Styles: {}.",
            once.join(", "),
            match styles_of(kind).as_str() {
                "" => "none",
                styles => styles,
            }
        )
        .unwrap();
    }

    let events = events(kind);
    if !events.is_empty() {
        writeln!(out, "\nReports, for `when:` of a flow:").unwrap();
        for (event, with) in events {
            let brings: Vec<String> =
                event.carries.iter().map(|it| format!("=event.{} ({})", it.name, it.ty)).collect();
            let brings = if brings.is_empty() { String::new() } else { format!(", brings {}", brings.join(", ")) };
            let with = with.map(|with| format!(", with the setting `{with}`")).unwrap_or_default();
            writeln!(out, "  name.{}{brings}{with}", event.name).unwrap();
        }
    }
    out
}

pub fn widgets() -> String {
    let mut out = String::from("Widgets. `describe` with one of these words says all about it.\n");
    for (word, kind) in KINDS.iter() {
        writeln!(out, "  {word}: {}", meaning(*kind)).unwrap();
    }
    let parts: Vec<&str> = PARTS.into_iter().filter(|part| *part != "tree_name" && *part != "fields_of").collect();
    writeln!(out, "Every widget also takes: {}", parts.join(", ")).unwrap();
    out
}

// ─── The rest ────────────────────────────────────────────────────────────────

pub fn design(design: &Design) -> String {
    let mut out = format!("Design systems: {}. This one: {}\n", SYSTEMS.map(|it| it.to_string()).join(", "), design.system);
    let steps = |steps: &std::collections::BTreeMap<_, f32>| {
        steps.iter().map(|(step, size): (&crate::design_system::SpaceStep, _)| format!("{step} {size}")).collect::<Vec<_>>().join(", ")
    };
    let system = design.current();
    writeln!(out, "Steps for spacing and padding: {}", steps(&system.spacing)).unwrap();
    let text: Vec<String> = system.text.iter().map(|(step, size)| format!("{step} {size}")).collect();
    writeln!(out, "Steps for text: {}", text.join(", ")).unwrap();
    writeln!(
        out,
        "Roles. Give a container or a scrollable one with `role:`, and what is in it follows, until one with \
         another role. `lead: true` marks the title and the main button."
    )
    .unwrap();
    for role in &system.roles {
        let id = if uuid::Uuid::parse_str(&role.id.0).is_ok() { &role.name } else { &role.id.0 };
        let values: Vec<String> = role
            .values
            .iter()
            .map(|(key, value): (&RoleKey, _)| format!("{} {}", words(&format!("{key:?}")), super::widgets::value_text(value)))
            .collect();
        writeln!(out, "  {id}: {}", values.join(", ")).unwrap();
    }
    out
}

/// `MainButton` as `main button`.
fn words(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

pub fn icons(part: &str) -> String {
    let part = part.to_lowercase();
    let mut out = String::new();
    for family in crate::icon::families() {
        let found: Vec<&str> =
            crate::icon::in_family(family).map(|icon| icon.name).filter(|name| name.contains(&part)).collect();
        if !found.is_empty() {
            let more = found.len().saturating_sub(80);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            let shown = found.iter().take(80).copied().collect::<Vec<_>>().join(", ");
            writeln!(out, "{family}: {shown}{more}").unwrap();
        }
    }
    match out.is_empty() {
        true => format!("No icon has `{part}` in its name.\n"),
        false => out + "Lucide is the family that goes without saying; for another add `family:`.\n",
    }
}

/// What the parts of a project are called, and what flows can use.
pub fn project(read: &Read) -> String {
    let data = &read.data;
    let project = crate::logic::project::Project::new(&data.views, &data.type_system, &data.flows, None);
    let mut out = String::new();
    let mut views: Vec<_> = data.views.values().collect();
    views.sort_by_key(|view| view.order);
    for view in views {
        let main = if view.is_main { " (the main one)" } else { "" };
        writeln!(out, "Page {}{main}\n  State:", view.name).unwrap();
        for state in project.state(view.id) {
            writeln!(out, "    {}: {}", state.field.name, state.field.ty).unwrap();
        }
        writeln!(out, "  Widgets that report something:").unwrap();
        let names = &project.names[&view.id];
        crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
            let events = parts::events(widget, names, &data.type_system);
            if events.is_empty() {
                return;
            }
            let events: Vec<String> = events
                .iter()
                .map(|event| match event.carries.is_empty() {
                    true => event.name.to_string(),
                    false => {
                        let brings = event.carries.iter().map(|it| format!("{}: {}", it.name, it.ty));
                        format!("{} ({})", event.name, brings.collect::<Vec<_>>().join(", "))
                    }
                })
                .collect();
            let name = names.get(&widget.id).map(|name| to_snake_case(name)).unwrap_or_default();
            writeln!(out, "    {name}: {}", events.join(", ")).unwrap();
        });
    }
    let flows: Vec<&str> = data.flows.iter().map(|flow| flow.name.as_str()).collect();
    writeln!(out, "Flows: {}", flows.join(", ")).unwrap();
    out
}

pub fn overview() -> String {
    "describe <widget>...        all about one kind or several, such as `describe text_input slider`\n\
     describe widgets            the kinds there are\n\
     describe steps              what the steps of a flow are\n\
     describe <step>             one of them, such as `describe \"for each\"`\n\
     describe types              the types of fields\n\
     describe design [project]   roles, spacing and text sizes\n\
     describe icons <word>       icons with that in their name\n\
     describe <project.adui>     its pages, state, widgets and what they report\n"
        .to_string()
}

pub const TYPES: &str = "Types of fields and state: String, bool, i32, i64, u32, u64, usize, f32, f64, Decimal (for money), \
Date, DateTime, Uuid, your own types by name, Vec<…>, Option<…>, and Link<Order> for a field that names \
one of the rows of Order.
Left out, state starts empty, at 0, at false or with the first variant; with `starts:` it is any Rust.
In Rust, Decimal is rust_decimal::Decimal, Date is chrono::NaiveDate and DateTime is chrono::NaiveDateTime.
";

/// Says what is known about each word, or about all of them as one, such as
/// `for each`.
pub fn all_about(words: &[&str]) -> Result<String, String> {
    if let [_, _, ..] = words
        && let Ok(all) = words.iter().map(|word| about(word, None)).collect::<Result<Vec<_>, _>>()
    {
        return Ok(all.join("\n"));
    }
    match about(&words.join(" "), None) {
        // Which one of them it is.
        Err(problem) => Err(words.iter().find_map(|word| about(word, None).err()).unwrap_or(problem)),
        known => known,
    }
}

/// Says what is known about a word.
pub fn about(word: &str, more: Option<&str>) -> Result<String, String> {
    let small = word.to_lowercase().replace(['-', ' '], "_");
    if let Some((_, kind)) = KINDS.iter().find(|(known, _)| *known == small) {
        return Ok(widget(*kind));
    }
    let step = small.replace('_', " ");
    if let Some(about) = flows::about(&step) {
        return Ok(about);
    }
    match small.as_str() {
        "widgets" | "widget" => Ok(widgets()),
        "steps" | "step" | "flows" | "flow" | "when" | "nodes" => Ok(flows::help()),
        "types" | "type" => Ok(TYPES.to_string()),
        "roles" | "role" | "design" => Ok(design(&Design::default())),
        "icons" => Ok(icons(more.unwrap_or_default())),
        _ => {
            let known = KINDS.iter().map(|(word, _)| word.as_str());
            let near = closest(&small, known.chain(["widgets", "steps", "types", "design", "icons"]));
            let near = near.map(|near| format!("Did you mean `{near}`?\n")).unwrap_or_default();
            Err(format!("Nothing is known about `{word}`. {near}\n{}", overview()))
        }
    }
}

