//! Uses a project the way a person would, and says or draws what comes of it.

use super::{Headless, Said, finished, pump};
use crate::action_system::flow::Trigger;
use crate::code_gen_version_two::builder::to_snake_case;
use crate::data_structures::types::types::{WidgetId, WidgetType};
use crate::database::test_db::TestDatabase;
use crate::design_system::{Design, DesignSystem};
use crate::logic::parts::{self, WidgetEvent};
use crate::logic::run::Arg;
use crate::data_structures::types::type_implementations::DatePickerSelectionMode;
use crate::project_file::tree::closest;
use crate::views::preview::shown_page;
use crate::views::theme_and_stylefn_builder::CustomThemes;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use uuid::Uuid;

struct Asked<'a> {
    project: &'a Path,
    page: Option<&'a str>,
    size: [f32; 2],
    what: Vec<&'a str>,
}

fn asked<'a>(rest: &'a [&'a str]) -> Result<Asked<'a>, String> {
    let (mut page, mut size, mut words) = (None, [1000.0, 800.0], Vec::new());
    let mut rest = rest.iter().copied();
    while let Some(word) = rest.next() {
        match word {
            "--page" => page = Some(rest.next().ok_or("--page needs the name of a page")?),
            "--size" => {
                let text = rest.next().unwrap_or_default();
                let sides = text.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
                size = sides
                    .filter(|sides: &[f32; 2]| sides.iter().all(|side| (50.0..=8000.0).contains(side)))
                    .ok_or("--size is a width and a height, such as 1000x700")?;
            }
            word if word.starts_with("--") => return Err(format!("There is no option `{word}`")),
            word => words.push(word),
        }
    }
    if words.is_empty() {
        return Err("This needs the path of a project".to_string());
    }
    Ok(Asked { project: Path::new(words.remove(0)), page, size, what: words })
}

/// A project that is open, with a database of its own.
struct Open {
    it: Headless,
    database: TestDatabase,
    names: HashMap<Uuid, HashMap<WidgetId, String>>,
    size: [f32; 2],
}

pub fn press(rest: &[&str]) -> Said {
    let asked = asked(rest)?;
    let (mut out, good) = use_it(&asked)?;
    // Only what was asked for, if that was pictures.
    if let Some(open) = good.1.filter(|_| asked.what.is_empty() || asked.what.iter().any(|what| !what.ends_with(".png"))) {
        writeln!(out, "\nThe state at the end, on the page {}:", open.page_name()).unwrap();
        for (name, value) in open.state() {
            writeln!(out, "  {name} = {value}").unwrap();
        }
        open.saved(&mut out);
    }
    Ok((out, good.0))
}

pub fn picture(rest: &[&str]) -> Said {
    let mut asked = asked(rest)?;
    if asked.what.first().is_none_or(|file| !file.ends_with(".png")) {
        return Err("Say where the picture goes: `picture shop.adui shop.png`".to_string());
    }
    // Drawn at the end, after everything else.
    let file = asked.what.remove(0);
    asked.what.push(file);
    use_it(&asked).map(|(out, (good, _))| (out, good))
}

/// What there is to say, whether all went well, and the project as it is then.
fn use_it(asked: &Asked<'_>) -> Result<(String, (bool, Option<Open>)), String> {
    let read = match super::read(asked.project)? {
        Ok(read) => read,
        Err(text) => return Ok((text, (false, None))),
    };
    let it = Headless::new(read);
    let mut out = String::new();
    let wrong = it.problems();
    for (line, text) in &wrong {
        out += &super::said(asked.project, *line, text);
    }
    if it.run.problems().next().is_some() {
        out += "It cannot be used until this is put right.\n";
        return Ok((out, (false, None)));
    }

    let mut open = Open::new(it, asked.size);
    if let Some(page) = asked.page {
        let found = open.it.read.data.views.values().find(|view| view.name == page).map(|view| view.id);
        open.it.run.page = Some(found.ok_or(format!("There is no page `{page}`"))?);
    }
    let mut good = open.said_wrong(&mut out);
    for what in &asked.what {
        writeln!(out, "> {what}").unwrap();
        let before = open.state();
        let page = open.it.run.page;
        match open.does(what) {
            Ok(note) => out += &note,
            Err(problem) => {
                writeln!(out, "  {problem}").unwrap();
                good = false;
                break;
            }
        }
        for (name, value) in open.state() {
            if before.get(&name) != Some(&value) {
                writeln!(out, "  {name} = {value}").unwrap();
            }
        }
        if open.it.run.page != page {
            writeln!(out, "  The page is now {}", open.page_name()).unwrap();
        }
        good &= open.said_wrong(&mut out);
    }
    Ok((out, (good, Some(open))))
}

impl Open {
    fn new(mut it: Headless, size: [f32; 2]) -> Self {
        let database = TestDatabase::default();
        database.start_with(it.read.data.starting.clone());
        let data = &it.read.data;
        let project =
            crate::logic::project::Project::new(&data.views, &data.type_system, &data.flows, None);
        let names = data.views.keys().map(|view| (*view, project.names[view].clone())).collect();
        let main = project.main;
        drop(project);
        if it.run.page.is_none() {
            it.run.page = main;
        }
        let mut open = Self { it, database, names, size };
        open.settle();
        open
    }

    /// Has the database do what it is asked, until nothing is asked any more.
    fn settle(&mut self) {
        pump(&mut self.it.run, &self.database);
        pump(&mut self.it.run, &self.database);
    }

    fn page_name(&self) -> &str {
        let page = self.it.run.page.and_then(|page| self.it.read.data.views.get(&page));
        page.map_or("?", |page| &page.name)
    }

    fn state(&self) -> BTreeMap<String, String> {
        let state = self.it.run.state();
        let many = state.len() > 1;
        let named = |view: &str, name: String| if many { format!("{view}/{name}") } else { name };
        let all = state.into_iter().flat_map(|(view, fields)| {
            fields.into_iter().map(move |field| (named(view, field.name), field.value))
        });
        all.collect()
    }

    /// Says what went wrong just now. Whether nothing did.
    fn said_wrong(&self, out: &mut String) -> bool {
        let mut good = true;
        for problem in self.it.run.problems() {
            let line = problem.origin.as_ref().map_or(0, |origin| self.it.line(origin));
            let at = if line > 0 { format!(" (line {line})") } else { String::new() };
            writeln!(out, "  Went wrong{at}: {}", problem.text).unwrap();
            good = false;
        }
        good
    }

    /// The pages that are to be seen: the open one, and those inside it.
    fn pages(&self) -> Vec<Uuid> {
        let mut all: Vec<Uuid> = self.it.run.page.into_iter().collect();
        let mut at = 0;
        while let Some(view) = all.get(at).and_then(|page| self.it.run.views.get(page)) {
            crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
                if widget.widget_type == WidgetType::ViewReference
                    && let Some(page) = shown_page(widget, Some(view.id), &self.it.run.views)
                    && !all.contains(&page)
                {
                    all.push(page);
                }
            });
            at += 1;
        }
        all
    }

    fn does(&mut self, what: &str) -> Result<String, String> {
        if what.ends_with(".png") {
            self.draw(Path::new(what))?;
            return Ok(format!("  Drawn: {what}\n"));
        }
        if what == "restart" {
            self.it.run.restart();
            self.settle();
            return Ok(String::new());
        }
        if let Some(name) = what.strip_prefix("flow:") {
            let flows = &self.it.read.data.flows;
            let flow = flows.iter().find(|flow| flow.name == name.trim());
            let flow = flow.ok_or_else(|| {
                let known: Vec<&str> = flows.iter().map(|flow| flow.name.as_str()).collect();
                format!("There is no flow `{name}`. There are: {}", known.join(", "))
            })?;
            let (id, on) = (flow.id, matches!(flow.trigger, Trigger::Timer { .. } | Trigger::Keys(_)));
            if !on {
                return Err(format!(
                    "`{name}` is not set off by time or a key. Use the widget that sets it off, \
                     or the flow that runs it"
                ));
            }
            self.it.run.signal(id);
            self.settle();
            return Ok(String::new());
        }
        self.uses(what)?;
        self.settle();
        Ok(String::new())
    }

    fn uses(&mut self, what: &str) -> Result<(), String> {
        let (target, value) = match what.split_once('=') {
            Some((target, value)) => (target.trim(), Some(value)),
            None => (what.trim(), None),
        };
        let (name, event) = match target.rsplit_once('.') {
            Some((name, event)) if event.starts_with("on_") => (name, Some(event)),
            _ => (target, None),
        };
        let (view, widget) = self.find(name)?;
        let found = &self.it.run.views[&view];
        let found = found.hierarchy.get_widget_by_id(widget).ok_or("That widget is gone")?;
        let types = &self.it.read.data.type_system;
        let events = parts::events(found, &self.names[&view], types);
        let known = events.iter().map(|event| event.name).collect::<Vec<_>>().join(", ");
        let brings = |event: &&WidgetEvent| event.carries.iter().any(|carried| !carried.maybe);
        let is_switch = matches!(
            found.widget_type,
            WidgetType::Checkbox
                | WidgetType::Toggler
                | WidgetType::Popover
                | WidgetType::Menu
                | WidgetType::Layer
                | WidgetType::Dialog
                | WidgetType::Drawer
        );
        let event = match (event, value) {
            (Some(name), _) => events.iter().find(|event| event.name == name),
            (None, Some(_)) => events.iter().find(brings),
            (None, None) if is_switch => events.first(),
            (None, None) => events.iter().find(|event| !brings(event)),
        };
        let Some(event) = event else {
            return Err(match (known.is_empty(), value) {
                (true, _) => format!("`{name}` does nothing when it is used"),
                (false, Some(_)) => format!("`{name}` takes no value. It reports: {known}"),
                (false, None) => format!("`{name}` needs a value, as in `{name}=…`. It reports: {known}"),
            });
        };

        let props = &found.properties;
        let mut args = Vec::new();
        for carried in event.carries.iter().filter(|carried| !carried.maybe) {
            let text = match value {
                Some(value) => value.to_string(),
                None if found.widget_type == WidgetType::Checkbox => (!props.checkbox_checked).to_string(),
                None if found.widget_type == WidgetType::Toggler => (!props.toggler_active).to_string(),
                None if is_switch => (!props.overlay_initially_open).to_string(),
                None => return Err(format!("`{}` brings a value: say `{target}=…`", event.name)),
            };
            let wants = |what: &str| format!("`{name}` takes {what}, and not `{text}`");
            args.push(match carried.ty.as_str() {
                "bool" => Arg::Bool(text.parse().map_err(|_| wants("true or false"))?),
                "f32" => Arg::Number(text.parse().map_err(|_| wants("a number"))?),
                "usize" => {
                    let at = props.radio_options.iter().position(|option| *option == text);
                    let at = at.map(|at| at as i64).or_else(|| text.parse().ok());
                    Arg::Whole(at.ok_or_else(|| wants("one of its options, or its place from 0"))?)
                }
                ty if ty.contains("BTreeSet<usize>") => {
                    let all = text.split(',').filter(|n| !n.trim().is_empty());
                    let all: Result<Vec<i64>, _> = all.map(|n| n.trim().parse::<u32>().map(i64::from)).collect();
                    let all = all.map_err(|_| wants("the places of rows from 0, such as 2 or 0,3"))?;
                    if let Some(rows) = props.live_rows.as_ref().filter(|_| event.name == "on_rows_selected")
                        && let Some(gone) = all.iter().find(|row| **row >= rows.len() as i64)
                    {
                        return Err(format!("`{name}` has no row {gone}: there are {}, from 0", rows.len()));
                    }
                    Arg::Wholes(all)
                }
                "String" if found.widget_type == WidgetType::Snackbar => {
                    let message = text.parse().ok().and_then(|at: usize| props.snackbar_messages.get(at));
                    Arg::Text(message.ok_or_else(|| wants("the place of a message from 0"))?.clone())
                }
                _ if matches!(found.widget_type, WidgetType::PickList | WidgetType::TabBar) => {
                    let linked = props.linked_table(types);
                    let options = props.picklist_options(types);
                    let shown = |option: &String| match &linked {
                        Some(table) => crate::database::store::name_of(table, option),
                        None => option.clone(),
                    };
                    let option = options.iter().find(|option| shown(option) == text || **option == text);
                    let option = option.ok_or_else(|| {
                        let known: Vec<String> = options.iter().map(shown).collect();
                        wants(&format!("one of: {}", known.join(", ")))
                    })?;
                    Arg::Text(option.clone())
                }
                "String" | "markdown::Uri" => Arg::Text(text),
                _ if types.enums.values().any(|def| def.name == carried.ty) => Arg::Text(text),
                "widgets::date_picker::DateSelection" => {
                    let days = text.split_whitespace().filter(|day| day.contains('-'));
                    let days: Result<Vec<chrono::NaiveDate>, _> = days.map(str::parse).collect();
                    let is_range = props.date_picker_mode == DatePickerSelectionMode::Range;
                    Arg::Text(match (&days.unwrap_or_default()[..], is_range) {
                        ([day], false) => format!("single|{day}"),
                        ([from, to], true) => format!("range|{from}|{to}"),
                        (_, false) => return Err(wants("a day, such as 2026-02-03")),
                        (_, true) => return Err(wants("two days, such as 2026-02-03 to 2026-02-05")),
                    })
                }
                "widgets::date_picker::TimeSelection" => {
                    let time = text.split_whitespace().find_map(|part| part.split_once(':'));
                    let time = time.and_then(|(hour, minute)| Some((hour.parse().ok()?, minute.parse().ok()?)));
                    let (hour, minute): (u32, u32) = match time {
                        Some(time) => time,
                        None => (props.date_picker_initial_hour, props.date_picker_initial_minute),
                    };
                    Arg::Whole(i64::from(hour.min(23) * 60 + minute.min(59)))
                }
                other => return Err(format!("`{name}` brings a {other}, which cannot be said here")),
            });
        }
        let event = event.name;
        if found.widget_type == WidgetType::TextEditor
            && let Some(Arg::Text(text)) = args.first()
        {
            let views = &mut self.it.run.views;
            let widget = views.get_mut(&view).and_then(|view| view.hierarchy.get_widget_by_id_mut(widget));
            if let Some(widget) = widget {
                widget.properties.text_editor_content = iced::widget::text_editor::Content::with_text(text);
            }
        }
        self.it.run.event((view, widget, event), args);
        Ok(())
    }

    /// The widget with this name, on a page that is in the window.
    fn find(&self, name: &str) -> Result<(Uuid, WidgetId), String> {
        let views = &self.it.read.data.views;
        let pages = self.pages();
        let (page, wanted) = match name.rsplit_once('/') {
            Some((page, name)) => (Some(page), name),
            None => (None, name),
        };
        let wanted = to_snake_case(wanted);
        let on = |view: &Uuid| {
            let mut found = self.names[view].iter().filter(|(_, known)| to_snake_case(known) == wanted);
            found.next().map(|(id, _)| (*view, *id))
        };
        // A page is also known by the widget it is in.
        let mut inside = Vec::new();
        for view in pages.iter().filter_map(|page| views.get(page)) {
            crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
                let props = &widget.properties;
                if widget.widget_type == WidgetType::ViewReference
                    && page.is_some_and(|page| to_snake_case(page) == to_snake_case(&props.widget_name))
                {
                    inside.extend(props.referenced_view_id.iter().chain(&props.extra_view_ids).copied());
                }
            });
        }
        let fits = |view: &&Uuid| page.is_none_or(|page| views[*view].name == page || inside.contains(view));
        if let Some(found) = pages.iter().filter(fits).find_map(on) {
            return Ok(found);
        }
        if let Some((view, _)) = views.keys().filter(fits).find_map(on) {
            return Err(format!(
                "`{name}` is on the page {}, and what is open is {}",
                views[&view].name,
                pages.iter().map(|page| views[page].name.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        let known: Vec<String> =
            pages.iter().flat_map(|page| self.names[page].values()).map(|name| to_snake_case(name)).collect();
        let hint = closest(&wanted, known.iter().map(String::as_str));
        let hint = hint.map_or_else(
            || "`describe` with the project says what there is".to_string(),
            |near| format!("Did you mean `{near}`?"),
        );
        Err(format!("There is no widget named `{name}`. {hint}"))
    }

    fn saved(&self, out: &mut String) {
        let schema = self.it.run.schema();
        if schema.tables.is_empty() {
            return;
        }
        writeln!(out, "Saved:").unwrap();
        for rows in finished(self.database.as_starting(schema.clone())) {
            let rows = match rows {
                Ok(rows) => rows,
                Err(problem) => {
                    writeln!(out, "  {problem}").unwrap();
                    continue;
                }
            };
            for (table, rows) in rows.schema.tables.iter().zip(&rows.rows) {
                writeln!(out, "  {}: {} rows", table.name, rows.len()).unwrap();
                for row in rows.iter().take(20) {
                    let cells = table.columns.iter().zip(row).map(|(column, cell)| match cell {
                        Some(cell) => format!("{}: {cell}", column.name),
                        None => format!("{}: nothing", column.name),
                    });
                    writeln!(out, "    {}", cells.collect::<Vec<_>>().join(", ")).unwrap();
                }
                if rows.len() > 20 {
                    writeln!(out, "    and {} more", rows.len() - 20).unwrap();
                }
            }
        }
    }

    fn draw(&mut self, to: &Path) -> Result<(), String> {
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        // Only the builder shows where there is nothing.
        for view in self.it.run.views.values_mut() {
            hide_bounds(view.hierarchy.root_mut());
        }
        let data = &self.it.read.data;
        let design = data.design.clone().unwrap_or_default();
        let theme = theme(&design, &data.theme_name);
        let mut styles = CustomThemes::new(&theme);
        styles.restore_styles(data.custom_styles.styles.clone());
        let run = &self.it.run;
        let page = run.page.ok_or("There is no page to draw")?;
        let preview = crate::views::preview::view(
            &run.views[&page].hierarchy,
            &theme,
            &styles,
            false,
            &run.views,
            Some(page),
            &data.type_system,
        );
        let settings = iced::Settings {
            fonts: crate::icon::FONTS.iter().map(|font| (*font).into()).collect(),
            ..Default::default()
        };
        // Its name gets what drew it at the end, and what is there already is
        // compared rather than written over.
        let folder = std::env::temp_dir().join(format!("adui-picture-{}", Uuid::new_v4()));
        #[cfg(test)]
        super::draw_without_graphics_card();
        let mut window = iced_test::Simulator::with_size(settings, self.size, preview);
        // What opens slowly is open by the second time.
        for later in [0, 10] {
            let now = iced::time::Instant::now() + std::time::Duration::from_secs(later);
            window.simulate([iced::Event::Window(iced::window::Event::RedrawRequested(now))]);
        }
        let drawn = window
            .snapshot(&theme)
            .map_err(|error| error.to_string())
            .and_then(|picture| {
                picture.matches_image(folder.join("page")).map_err(|error| error.to_string())
            });
        let file = std::fs::read_dir(&folder).ok().and_then(|mut files| files.next()?.ok());
        let moved = drawn.and_then(|_| {
            let file: PathBuf = file.ok_or("Nothing was drawn")?.path();
            std::fs::copy(file, to).map_err(|error| format!("{}: {error}", to.display()))
        });
        let _ = std::fs::remove_dir_all(folder);
        moved.map(drop)
    }
}

fn hide_bounds(widget: &mut crate::data_structures::types::types::Widget) {
    widget.properties.show_widget_bounds = false;
    widget.children.iter_mut().for_each(hide_bounds);
}

fn theme(design: &Design, name: &str) -> iced::Theme {
    use crate::persistence::serde_iced::iced_theme_opt::theme_from_key_str;
    match design.system {
        DesignSystem::Iced => theme_from_key_str(name).unwrap_or(iced::Theme::Dark),
        DesignSystem::Moonveil => crate::design_system::moonveil::host_theme(&design.moon_theme.theme()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project in a folder of its own, which is gone afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(text: &str) -> (Self, String) {
            let folder = std::env::temp_dir().join(format!("adui-press-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join("shop.adui");
            std::fs::write(&file, text).unwrap();
            (Self(folder), file.to_string_lossy().into_owned())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn said(project: &str, what: &[&str]) -> (String, bool) {
        press(&[&[project], what].concat()).unwrap()
    }

    #[test]
    fn a_project_is_used_and_nothing_is_left() {
        let (folder, file) = Folder::new(include_str!("../../examples/order_screen.adui"));
        let adds = ["customer=Ann", "item_name=Bolt", "price=2.5", "count=4", "add_item"];
        let (out, good) = said(&file, &[&adds[..], &["save order", "restart"]].concat());
        assert!(good, "{out}");
        assert!(out.contains("  total = 10.0\n"), "{out}");
        // It is there again after the restart, from the database.
        let end = out.split("The state at the end").nth(1).unwrap();
        assert!(end.contains("orders = [Order") && end.contains("orders: 1 rows"), "{out}");
        assert!(end.contains("name: Bolt, price: 2.5, count: 4"), "{out}");
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1, "only the project is there");

        for (what, says) in [
            ("custmer=Ann", "Did you mean `customer`?"),
            ("customer", "needs a value"),
            ("add_item=3", "takes no value"),
            ("items=first", "the places of rows"),
            ("flow:Add up", "not set off by time"),
            ("flow:Ad up", "There is no flow"),
        ] {
            let (out, good) = said(&file, &[what]);
            assert!(!good && out.contains(says), "{what}: {out}");
        }
    }

    /// The third example in the guide, with pages in a menu and days.
    #[test]
    fn hours_are_billed() {
        let (_folder, file) = Folder::new(include_str!("hours.adui"));
        let read = crate::command::read(Path::new(&file)).unwrap().unwrap();
        assert!(read.hints.is_empty() && read.notes.is_empty(), "{:?} {:?}", read.hints, read.notes);
        let (out, good) = said(&file, &["to_clients", "name=Ann", "rate=80.5", "add"]);
        assert!(good && out.contains("name: Ann, rate: 80.5"), "{out}");
        let all = ["to_clients", "name=Ann", "rate=80.5", "add", "to_entries", "add", "client=Ann"];
        let (out, good) = said(&file, &[&all[..], &["day=2026-02-03", "hours=2", "add"]].concat());
        assert!(good && out.contains("note = \"Choose a client"), "{out}");
        assert!(out.contains("client: 1, day: 2026-02-03, hours: 2, rate: 80.5"), "{out}");
        // On the page that is not to be seen.
        let (out, good) = said(&file, &["name=Ann"]);
        assert!(!good && out.contains("on the page Clients, and what is open is Main, Entries"), "{out}");
        let (out, _) = said(&file, &["day=tomorrow"]);
        assert!(out.contains("a day, such as"), "{out}");
    }

    /// The second example in the guide, which has a bit of everything.
    #[test]
    fn the_books_are_lent_and_deleted() {
        let (folder, file) = Folder::new(include_str!("books.adui"));
        let read = crate::command::read(Path::new(&file)).unwrap().unwrap();
        assert!(read.hints.is_empty() && read.notes.is_empty(), "{:?} {:?}", read.hints, read.notes);
        let picture = folder.0.join("page.png").to_string_lossy().into_owned();
        let begin = ["title=Momo", "add", "title=Dune", "title.on_submit", "list=1"];
        let lend = [&begin[..], &["lend", "borrower=Ann", "lending/lend", "back", "only_lent", &picture]].concat();
        let (out, good) = said(&file, &[&lend[..], &["restart"]].concat());
        assert!(good && out.contains("note = \"Who is it?\""), "{out}");
        assert!(out.contains("title: Dune, borrower: Ann, lent_on: 20"), "{out}");
        // The row is counted in what is shown.
        let (out, good) = said(&file, &[&lend[..], &["list=0", "returned", "ask", "delete"]].concat());
        assert!(good && out.contains("books: 1 rows\n    id: 1, title: Momo, borrower: , lent_on: nothing"), "{out}");
        let (out, good) = said(&file, &[&begin[..4], &["list=2"]].concat());
        assert!(!good && out.contains("has no row 2: there are 2"), "{out}");
    }

    #[test]
    fn a_picture_is_drawn() {
        let (folder, file) = Folder::new(include_str!("../../examples/order_screen.adui"));
        let to = folder.0.join("new").join("page.png");
        // First where there is no folder yet, then over something older.
        for _ in 0..2 {
            let (out, good) = picture(&[&file, &to.to_string_lossy(), "customer=Ann", "--size", "400x300"]).unwrap();
            assert!(good, "{out}");
            assert!(std::fs::read(&to).unwrap().starts_with(b"\x89PNG"));
            std::fs::write(&to, "something older").unwrap();
        }
    }

    #[test]
    fn a_project_that_does_not_work_says_where() {
        let text = include_str!("../../examples/order_screen.adui").replace("= sum - self", "= summ - self");
        let (_folder, file) = Folder::new(&text);
        let (out, good) = said(&file, &["pay"]);
        assert!(!good && out.contains("shop.adui:") && out.contains("put right"), "{out}");
    }
}
