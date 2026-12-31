//! The builder without its window: what an AI, or anyone in a terminal, uses
//! to find out about a project and to try it.

pub mod guide;
pub mod press;
mod record;
pub mod tools;

use crate::code_gen_version_two::CodeGeneratorV2;
use crate::database::test_db::TestDatabase;
use crate::logic::Run;
use crate::logic::script::Origin;
use crate::project_file::{self, Read, describe};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "ad_iced_builder [project]            opens the builder
ad_iced_builder check <project>      says what is wrong with a project, line by line
ad_iced_builder guide                says all an AI has to know to build a project
ad_iced_builder guide <project>      writes an AGENTS.md and a CLAUDE.md beside a project, for an AI to find
ad_iced_builder describe [word]...   says what there is to write in one
ad_iced_builder press <project> <what>...
                                     uses its widgets, and says what changed and what was saved
ad_iced_builder picture <project> <file.png> [<what>...]
                                     draws a page, after using its widgets if you say so
ad_iced_builder record <project> <new folder>
                                     keeps every change to a project while somebody builds it, with a picture

";

pub const HOW_TO_PRESS: &str = "What to use is said by the names of the widgets:
  save               presses the button save, or switches the checkbox
  customer=Ann       types into a field, picks from a list, or moves a slider
  items=2            selects a row of a table, from 0
  day=2026-02-03     picks a day; two for a range, and a time after it if it has one
  title.on_submit    any event by its name, with =value if it brings one
  Help/back          a widget on the page Help, where another one that is shown has a widget of that name
  \"flow:Every day\"   runs a flow, as when its time has come
  restart            closes the application and opens it again
  after.png          draws the page at that point
Options: --page Help opens another page first, --size 1000x700 is the size of the window.
All of it happens in a database that only exists for that long. It begins with the starting rows.
";

/// Does what the words after the program's name ask for. `None` if there are
/// none, and the window should open.
pub fn run() -> Option<ExitCode> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (command, rest) = words.split_first()?;
    if project_to_open().is_some() {
        return None;
    }
    let result = match *command {
        "check" => one_project(rest).and_then(check),
        "describe" => describe_words(rest),
        "guide" => match rest {
            [] => Ok((guide::text(), true)),
            _ => one_project(rest).and_then(|path| {
                guide::write_beside(path).map(|said| (format!("{said}\n"), true))
            }),
        },
        "press" => press::press(rest),
        "picture" => press::picture(rest),
        "record" => record::record(rest),
        // For the program of an AI, and not for people.
        "tools" => match rest {
            [window] => {
                tools::serve(Path::new(window));
                Ok((String::new(), true))
            }
            _ => Err("This is started by the builder".to_string()),
        },
        "help" | "--help" | "-h" => Ok((format!("{HELP}{HOW_TO_PRESS}"), true)),
        other => Err(format!("There is no command `{other}`.\n\n{HELP}{HOW_TO_PRESS}")),
    };
    Some(match result {
        Ok((text, good)) => {
            print!("{text}");
            if good { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(text) => {
            eprintln!("{text}");
            ExitCode::from(2)
        }
    })
}

/// What is drawn without a window from now on needs no graphics card. Tests
/// draw several at once, which has crashed a driver. What is open above a page
/// has no background this way: iced clips it to an area without an end, and
/// this renderer cannot.
#[cfg(test)]
pub fn draw_without_graphics_card() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("ICED_TEST_BACKEND").is_none() {
            // SAFETY: Windows allows this at any time. Elsewhere it is called
            // before there are other threads, but for tests.
            #[allow(unsafe_code)]
            unsafe {
                std::env::set_var("ICED_TEST_BACKEND", "vello-cpu")
            };
        }
    });
}

/// The project that the builder should open with.
pub fn project_to_open() -> Option<std::path::PathBuf> {
    let mut words = std::env::args().skip(1);
    let path = std::path::PathBuf::from(words.next().filter(|word| word.ends_with(".adui"))?);
    let alone = words.next().is_none();
    std::path::absolute(path).ok().filter(|path| alone && path.exists())
}

/// Runs a task to its end, and returns what comes of it.
pub fn finished<T: 'static>(task: iced::Task<T>) -> Vec<T> {
    use iced::futures::StreamExt;

    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let done = iced::futures::executor::block_on(stream.collect::<Vec<_>>());
    done.into_iter()
        .filter_map(|action| match action {
            iced_runtime::Action::Output(output) => Some(output),
            _ => None,
        })
        .collect()
}

/// Has a database do all that a run is waiting for.
pub fn pump(run: &mut Run, database: &TestDatabase) {
    let changes = run.unsaved();
    if !changes.is_empty() {
        for saved in finished(database.save(changes)) {
            run.saved(saved);
        }
    }
    if let Some(wanted) = run.wanted_rows() {
        let asked = run.asked;
        for rows in finished(database.load(run.schema().clone(), wanted)) {
            run.loaded(asked, rows);
        }
    }
}

type Said = Result<(String, bool), String>;

fn one_project<'a>(rest: &'a [&'a str]) -> Result<&'a Path, String> {
    match rest {
        [path] => Ok(Path::new(path)),
        _ => Err("This needs the path of one project, such as `check shop.adui`".to_string()),
    }
}

/// Reads a project's file, or says what is wrong with it.
fn read(path: &Path) -> Result<Result<Read, String>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if text.trim_start().starts_with('{') {
        return Err(format!(
            "{} is in the format of before. Open it in the builder and save it once.",
            path.display()
        ));
    }
    let read = project_file::read(&text).and_then(|mut read| {
        match crate::persistence::rows_of(path) {
            Ok(rows) => read.data.starting = rows,
            Err(text) => return Err(vec![project_file::tree::Trouble { line: 0, text }]),
        }
        Ok(read)
    });
    Ok(read.map_err(|troubles| {
        let lines = troubles.iter().map(|it| said(path, it.line, &it.text));
        let count = troubles.len();
        let lines: String = lines.collect();
        format!("{lines}{}. There may be more, which only shows once this is put right.\n", problems(count))
    }))
}

fn said(path: &Path, line: usize, text: &str) -> String {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    match line {
        0 => format!("{file}: {text}\n"),
        line => format!("{file}:{line}: {text}\n"),
    }
}

fn problems(count: usize) -> String {
    match count {
        1 => "1 problem".to_string(),
        count => format!("{count} problems"),
    }
}

/// A project in use, without a window.
pub struct Headless {
    pub run: Run,
    pub read: Read,
}

impl Headless {
    pub fn new(mut read: Read) -> Self {
        let data = &mut read.data;
        let design = data.design.get_or_insert_default().clone();
        for view in data.views.values_mut() {
            view.hierarchy.refresh_looks(&design);
        }
        let mut run = Run::with_database();
        run.follow(&data.views);
        for view in run.views.values_mut() {
            view.hierarchy.refresh_looks(&design);
        }
        let (windows, theme) = (BTreeMap::new(), iced::Theme::Dark);
        run.refresh(&mut CodeGeneratorV2::new(
            &data.views,
            &windows,
            &theme,
            &data.type_system,
            &data.flows,
        ));
        Self { run, read }
    }

    /// The line something is on, or 0.
    fn line(&self, origin: &Origin) -> usize {
        let lines = &self.read.lines;
        let page = |view| lines.pages.get(view).copied();
        let found = match origin {
            Origin::Flow { flow, node } => {
                lines.steps.get(&(*flow, *node)).or(lines.flows.get(flow)).copied()
            }
            Origin::Field { view, name } => {
                lines.state.get(&(*view, name.clone())).copied().or(page(view))
            }
            Origin::Shown { view, code } => {
                let code = code.trim();
                let text = lines.texts.iter().find(|(page, text, _)| page == view && text.contains(code));
                text.map(|(.., line)| *line).or(page(view))
            }
        };
        found.unwrap_or_default()
    }

    /// Everything that is wrong, in the order of the file.
    pub fn problems(&self) -> Vec<(usize, String)> {
        let notes = self.read.notes.iter().map(|note| (note.line, note.text.clone()));
        let broken = self.run.problems().map(|problem| {
            let line = problem.origin.as_ref().map_or(0, |origin| self.line(origin));
            (line, problem.text.clone())
        });
        let mut all: Vec<_> = notes.chain(broken).collect();
        all.sort();
        all.dedup();
        all
    }
}

fn check(path: &Path) -> Said {
    let read = match read(path)? {
        Ok(read) => read,
        Err(text) => return Ok((text, false)),
    };
    let it = Headless::new(read);
    let all = it.problems();
    let mut out: String = all.iter().map(|(line, text)| said(path, *line, text)).collect();
    for hint in &it.read.hints {
        out += &said(path, hint.line, &format!("hint: {}", hint.text));
    }
    out += &match all.len() {
        0 => {
            let data = &it.read.data;
            format!("No problems. Pages: {}, flows: {}\n", data.views.len(), data.flows.len())
        }
        count => format!("{}\n", problems(count)),
    };
    Ok((out, all.is_empty()))
}

fn describe_words(rest: &[&str]) -> Said {
    let Some((word, more)) = rest.split_first() else { return Ok((describe::overview(), true)) };
    let project = |path: &str| -> Result<Read, String> { read(Path::new(path))?.map_err(|text| text) };
    let text = match (*word, more) {
        (path, []) if path.ends_with(".adui") => describe::project(&project(path)?),
        ("design" | "roles", [path]) => {
            describe::design(&project(path)?.data.design.unwrap_or_default())
        }
        ("icons", [part]) => describe::icons(part),
        // Several words at once, or `for each` without quotes.
        _ => describe::all_about(rest)?,
    };
    Ok((text, true))
}
