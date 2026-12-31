//! Keeps the builder and the project's file the same while someone else, such
//! as an AI, works in the file.

use crate::persistence::rows_beside;
use iced::futures::channel::mpsc;
use crate::{icon, ui};
use crate::ui::widget::{button, column, container, row, text};
use iced::{Center, Element, Fill, Subscription, Theme, Widget as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often the file is looked at. It is read once it has stayed the same
/// for as long, so that nobody is caught in the middle of writing it.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// What is in a project's files.
#[derive(Clone, PartialEq, Default)]
pub struct Files {
    pub text: String,
    /// The starting rows, from the file beside it.
    pub rows: Option<String>,
}

impl std::fmt::Debug for Files {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Files({} bytes)", self.text.len())
    }
}

impl Files {
    pub fn read(project: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(project).ok()?;
        Some(Self { text, rows: std::fs::read_to_string(rows_beside(project)).ok() })
    }
}

/// What the builder has to say about the file.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// Something was done, in words.
    Done(String),
    /// Something did not work, in words.
    Problem(String),
    /// The file has mistakes, so it is not what is on screen.
    Broken(String),
    /// The file and the builder both have changes the other does not. With
    /// what is wrong with the file, if it cannot be opened.
    Both(Files, Option<String>),
}

#[derive(Default)]
pub struct State {
    /// The files as the builder last read or wrote them.
    pub known: Files,
    /// The project as it was then, to know whether it changed since.
    pub then: Option<Files>,
    pub news: Option<News>,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The files are not what they were a moment ago.
    Changed(PathBuf, Files),
    TakeTheirs,
    KeepMine,
    Dismiss,
}

/// Says when the files of a project change, beginning with how they are.
pub fn watch(project: &Path) -> Subscription<Message> {
    Subscription::run_with(project.to_path_buf(), |project| {
        let (send, changes) = mpsc::unbounded();
        let project = project.clone();
        std::thread::spawn(move || look(&project, &send));
        changes
    })
}

type Stamp = Option<(SystemTime, u64)>;

fn look(project: &Path, send: &mpsc::UnboundedSender<Message>) {
    let rows = rows_beside(project);
    let stamp = |path: &Path| -> Stamp {
        let file = std::fs::metadata(path).ok()?;
        Some((file.modified().ok()?, file.len()))
    };
    let (mut before, mut read) = (None, None);
    while !send.is_closed() {
        let now = (stamp(project), stamp(&rows));
        // Without the file there is nothing to show. It may come back.
        if now.0.is_some() && Some(now) == before && Some(now) != read {
            // One that cannot be read just now is tried again.
            if let Some(files) = Files::read(project) {
                read = Some(now);
                let _ = send.unbounded_send(Message::Changed(project.to_path_buf(), files));
            }
        }
        before = Some(now);
        std::thread::sleep(LOOK_EVERY);
    }
}

/// Where a file goes that cannot be opened, when the project is saved over it.
pub fn beside_broken(project: &Path) -> PathBuf {
    project.with_extension("broken.adui")
}

const LINES: usize = 5;

/// What there is to say, above everything else.
pub fn view<'a>(news: &News, project: Option<&Path>) -> Element<'a, Message> {
    let small = |label: &'static str, message| {
        button(text(label).size(ui::BODY)).padding([4, 10]).on_press(message)
    };
    let lines = |problem: &str| {
        let all: Vec<&str> = problem.lines().collect();
        let more = all.len().saturating_sub(LINES);
        let mut shown = all[..all.len().min(LINES)].join("\n");
        if more > 0 {
            shown += &format!("\nand {more} more");
        }
        shown
    };
    let good = matches!(news, News::Done(_));
    let (title, more, buttons) = match news {
        News::Done(problem) | News::Problem(problem) => (
            lines(problem),
            None,
            row![small("Close", Message::Dismiss).style(button::text)],
        ),
        News::Broken(problem) => (
            "The project's file has a mistake. This is the project as it was before that."
                .to_string(),
            Some(lines(problem)),
            row![],
        ),
        News::Both(_, None) => (
            "You changed the project here, and it was changed in its file too. Which one do you want to keep?"
                .to_string(),
            Some("Undo brings back the other one.".to_string()),
            row![
                small("The one in the file", Message::TakeTheirs),
                small("Mine", Message::KeepMine).style(button::secondary),
            ],
        ),
        News::Both(_, Some(problem)) => {
            let copy = project.map(beside_broken);
            let copy = copy.as_deref().and_then(Path::file_name).unwrap_or_default();
            (
                "You changed the project here, and its file was changed too, but has a mistake."
                    .to_string(),
                Some(format!(
                    "{}\nSaving yours puts the file as it is now into {}.",
                    lines(problem),
                    copy.to_string_lossy()
                )),
                row![small("Save mine", Message::KeepMine)],
            )
        }
    };
    let words = column![text(title).size(ui::BODY)]
        .extend(more.map(|more| text(more).size(ui::SMALL).style(text::secondary).boxed()))
        .spacing(4)
        .width(Fill);
    let tone = move |theme: &Theme| {
        let palette = theme.palette();
        if good { palette.success.base.color } else { palette.warning.base.color }
    };
    let sign = if good { icon::check() } else { icon::info() };
    let sign = sign
        .size(ui::TITLE)
        .style(move |theme| text::Style { color: Some(tone(theme)), ..Default::default() });
    container(row![sign, words, buttons.spacing(8)].spacing(12).align_y(Center))
        .padding([8, 16])
        .width(Fill)
        .style(move |theme: &Theme| {
            container::Style::default().background(tone(theme).scale_alpha(0.14))
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_told_once() {
        let folder = std::env::temp_dir().join(format!("adui-watch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("shop.adui");
        std::fs::write(&file, "one").unwrap();
        let (send, mut changes) = mpsc::unbounded();
        let watched = file.clone();
        let thread = std::thread::spawn(move || look(&watched, &send));
        let mut next = || {
            for _ in 0..100 {
                if let Ok(Message::Changed(_, files)) = changes.try_recv() {
                    return Some(files);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            None
        };
        assert_eq!(next().unwrap().text, "one");
        // The way most editors save: another file takes its place.
        std::fs::write(folder.join("new"), "two, longer").unwrap();
        std::fs::rename(folder.join("new"), &file).unwrap();
        assert_eq!(next().unwrap().text, "two, longer");
        std::fs::write(rows_beside(&file), "null").unwrap();
        assert_eq!(next().unwrap().rows.as_deref(), Some("null"));
        assert_eq!(next(), None);
        drop(changes);
        thread.join().unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}
