//! What somebody else builds in the project, such as an AI: what is new in it,
//! and the way back to before it began.

use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
use crate::ui::widget::{button, container, row, space, text, toggler};
use crate::{icon, ui};
use iced::{Center, Element, Fill, Widget as _};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Changes further apart than this are two builds, where nobody says when one
/// begins.
const PAUSE: Duration = Duration::from_secs(180);

/// How long what is new is outlined.
pub const OUTLINED: Duration = Duration::from_secs(4);

pub struct Live<Before> {
    /// Whether the window goes to the page that is worked on.
    pub follow: bool,
    pub build: Option<Build<Before>>,
}

pub struct Build<Before> {
    /// The project as it was before the first change.
    pub before: Before,
    pub steps: usize,
    last: Instant,
    /// What the last change was, in words.
    pub words: String,
    /// The person went to another page, so this build is not followed.
    away: bool,
    hidden: bool,
    /// What the last change brought, while it is outlined.
    pub fresh: HashMap<Uuid, HashSet<WidgetId>>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Follow(bool),
    /// Puts the project back to before the build.
    TakeBack,
    Dismiss,
    /// What was new after so many steps is new no more.
    Faded(usize),
}

impl<Before> Default for Live<Before> {
    fn default() -> Self {
        Self { follow: true, build: None }
    }
}

impl<Before> Live<Before> {
    /// Takes note of a change. `ongoing` if it is known to belong to the build
    /// before. Returns the page to go to.
    pub fn changed(&mut self, before: Before, changes: Changes, ongoing: bool) -> Option<Uuid> {
        if self.build.as_ref().is_some_and(|build| !ongoing && build.last.elapsed() > PAUSE) {
            self.build = None;
        }
        let build = self.build.get_or_insert_with(|| Build {
            before,
            steps: 0,
            last: Instant::now(),
            words: String::new(),
            away: false,
            hidden: false,
            fresh: HashMap::new(),
        });
        build.steps += 1;
        build.last = Instant::now();
        build.words = changes.words;
        build.fresh = changes.fresh;
        changes.page.filter(|_| self.follow && !build.away)
    }

    /// The person went to a page by themself.
    pub fn went_away(&mut self) {
        if let Some(build) = self.build.as_mut().filter(|build| build.last.elapsed() <= PAUSE) {
            build.away = true;
        }
    }

    pub fn follows(&self) -> bool {
        self.follow && self.build.as_ref().is_none_or(|build| !build.away)
    }

    /// Everything but taking back, which is the app's to do.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Follow(on) => {
                self.follow = on;
                if let Some(build) = &mut self.build {
                    build.away = false;
                }
            }
            Message::Dismiss => {
                if let Some(build) = &mut self.build {
                    build.hidden = true;
                }
            }
            Message::Faded(steps) => {
                if let Some(build) = self.build.as_mut().filter(|build| build.steps == steps) {
                    build.fresh.clear();
                }
            }
            Message::TakeBack => {}
        }
    }

    /// The line above the page while something is built. Nothing can be taken
    /// back while `busy`.
    pub fn view<'a>(&'a self, busy: bool) -> Option<Element<'a, Message>> {
        let build = self.build.as_ref().filter(|build| !build.hidden)?;
        let steps = match build.steps {
            1 => "1 change to the file".to_string(),
            steps => format!("{steps} changes to the file"),
        };
        let line = row![
            icon::bot().size(ui::TITLE),
            text(steps).size(ui::BODY),
            text(&build.words).size(ui::BODY).style(text::secondary),
            space::horizontal(),
            toggler(self.follows()).label("Follow").size(16).text_size(ui::BODY).on_toggle(Message::Follow),
            button(text("Undo all of it").size(ui::BODY))
                .padding([4, 10])
                .style(button::secondary)
                .on_press_maybe((!busy).then_some(Message::TakeBack)),
            button(icon::x().size(ui::SMALL)).padding(6).style(button::text).on_press(Message::Dismiss),
        ];
        Some(
            container(line.spacing(12).align_y(Center))
                .padding([4, 14])
                .width(Fill)
                .style(container::canvas)
                .boxed(),
        )
    }
}

/// What a change did.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// The page where most of it happened.
    pub page: Option<Uuid>,
    /// What is new or different, by page.
    pub fresh: HashMap<Uuid, HashSet<WidgetId>>,
    pub words: String,
}

/// A project as it was, to compare with.
pub struct Snapshot {
    pages: BTreeMap<Uuid, Page>,
    /// The parts of its file by name. The numbers of widgets change when one
    /// comes before them; the names in the file do not.
    parts: HashMap<String, Vec<(String, String)>>,
}

struct Page {
    name: String,
    order: usize,
    root: Print,
}

/// A widget without its number.
struct Print {
    id: WidgetId,
    kind: WidgetType,
    name: String,
    own: String,
    children: Vec<Print>,
}

impl Print {
    fn of(widget: &Widget) -> Self {
        let own = serde_json::to_string(&(&widget.properties, &widget.design)).unwrap_or_default();
        Self {
            id: widget.id,
            kind: widget.widget_type,
            name: widget.properties.widget_name.clone(),
            own,
            children: widget.children.iter().map(Self::of).collect(),
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.own == other.own
            && self.children.len() == other.children.len()
            && self.children.iter().zip(&other.children).all(|(a, b)| a.same(b))
    }

    /// Whether this may be the other one, changed.
    fn like(&self, other: &Self) -> bool {
        self.kind == other.kind && self.name == other.name
    }
}

/// How much is different on a page.
#[derive(Default)]
struct Count {
    new: Vec<WidgetId>,
    changed: Vec<WidgetId>,
    gone: usize,
}

fn compare(old: &Print, new: &Print, count: &mut Count) {
    if old.own != new.own {
        count.changed.push(new.id);
    }
    // What is the same stays with its like; between two of those, what is of
    // the same kind and name is the same one with a change.
    let same = pairs(&old.children, &new.children, Print::same);
    let (mut from, mut to) = (0, 0);
    for (a, b) in same.into_iter().chain([(old.children.len(), new.children.len())]) {
        let (olds, news) = (&old.children[from..a], &new.children[to..b]);
        let like = pairs(olds, news, Print::like);
        for (at, new) in news.iter().enumerate() {
            match like.iter().find(|(_, to)| *to == at) {
                Some((old, _)) => compare(&olds[*old], new, count),
                None => count.new.push(new.id),
            }
        }
        count.gone += olds.len() - like.len();
        (from, to) = (a + 1, b + 1);
    }
}

/// The most pairs there are that keep their order.
fn pairs(old: &[Print], new: &[Print], fits: impl Fn(&Print, &Print) -> bool) -> Vec<(usize, usize)> {
    let width = new.len() + 1;
    let mut best = vec![0usize; (old.len() + 1) * width];
    let fit: Vec<bool> = old.iter().flat_map(|a| new.iter().map(|b| fits(a, b)).collect::<Vec<_>>()).collect();
    let fit = |a: usize, b: usize| fit[a * new.len() + b];
    for a in (0..old.len()).rev() {
        for b in (0..new.len()).rev() {
            best[a * width + b] = match fit(a, b) {
                true => best[(a + 1) * width + b + 1] + 1,
                false => best[(a + 1) * width + b].max(best[a * width + b + 1]),
            };
        }
    }
    let (mut a, mut b, mut found) = (0, 0, Vec::new());
    while a < old.len() && b < new.len() {
        if fit(a, b) {
            found.push((a, b));
            (a, b) = (a + 1, b + 1);
        } else if best[(a + 1) * width + b] >= best[a * width + b + 1] {
            a += 1;
        } else {
            b += 1;
        }
    }
    found
}

/// The entries of each part of a project's file.
fn parts(text: &str) -> HashMap<String, Vec<(String, String)>> {
    let mut parts: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut part = String::new();
    for line in text.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('#')) {
        if !line.starts_with(' ') {
            let (name, rest) = line.split_once(':').unwrap_or((line, ""));
            part = name.to_string();
            parts.entry(part.clone()).or_default().push((String::new(), rest.to_string()));
        } else if let Some(entries) = parts.get_mut(&part) {
            let name = line.strip_prefix("  ").filter(|rest| !rest.starts_with(' '));
            match (name.and_then(|name| name.split_once(':')), entries.last_mut()) {
                (Some((name, rest)), _) => entries.push((name.to_string(), rest.to_string())),
                (None, Some((_, all))) => {
                    all.push('\n');
                    all.push_str(line);
                }
                (None, None) => {}
            }
        }
    }
    parts
}

impl Snapshot {
    /// `text` is the project's file.
    pub fn of(views: &BTreeMap<Uuid, AppView>, text: &str) -> Self {
        let page = |view: &AppView| Page {
            name: view.name.clone(),
            order: view.order,
            root: Print::of(view.hierarchy.root()),
        };
        Self { pages: views.iter().map(|(id, view)| (*id, page(view))).collect(), parts: parts(text) }
    }

    /// The names of the entries in a part that are not as they were.
    fn different<'a>(&'a self, before: &'a Self, part: &str) -> Vec<&'a str> {
        let entries = |it: &'a Self| it.parts.get(part).map(Vec::as_slice).unwrap_or_default();
        let (old, new) = (entries(before), entries(self));
        let changed = new.iter().filter(|entry| !old.contains(entry)).map(|(name, _)| name.as_str());
        let gone = old.iter().filter(|(name, _)| !new.iter().any(|(now, _)| now == name));
        changed.chain(gone.map(|(name, _)| name.as_str())).collect()
    }

    pub fn since(&self, before: &Self) -> Changes {
        let mut changes = Changes::default();
        let mut words = Vec::new();
        let mut most = 0;
        let mut pages: Vec<_> = self.pages.iter().collect();
        pages.sort_by_key(|(_, page)| page.order);
        for (id, page) in pages {
            let mut count = Count::default();
            let much = match before.pages.get(id) {
                None => {
                    words.push(format!("New page {}", page.name));
                    count.new.push(page.root.id);
                    usize::MAX
                }
                Some(old) => {
                    compare(&old.root, &page.root, &mut count);
                    let some = [(count.new.len(), "new"), (count.changed.len(), "changed"), (count.gone, "gone")];
                    let some: Vec<String> =
                        some.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
                    if !some.is_empty() {
                        words.push(format!("{}: {}", page.name, some.join(", ")));
                    }
                    count.new.len() * 10 + count.changed.len() + count.gone
                }
            };
            if much > most {
                (most, changes.page) = (much, Some(*id));
            }
            // What was only changed is outlined where nothing is new.
            let fresh = if count.new.is_empty() { count.changed } else { count.new };
            if !fresh.is_empty() {
                changes.fresh.insert(*id, fresh.into_iter().collect());
            }
        }
        let gone = before.pages.iter().filter(|(id, _)| !self.pages.contains_key(id));
        words.extend(gone.map(|(_, page)| format!("Page {} is gone", page.name)));

        match self.different(before, "flows")[..] {
            [] => {}
            [one] => words.push(format!("Flow {one}")),
            ref many => words.push(format!("{} flows", many.len())),
        }
        if !self.different(before, "types").is_empty() {
            words.push("Data".to_string());
        }
        if !self.different(before, "design").is_empty() {
            words.push("Design".to_string());
        }
        // The state, where nothing else on the page says that it changed.
        if words.is_empty() {
            let pages = self.different(before, "pages");
            words.extend(pages.first().map(|page| format!("State of {page}")));
        }
        changes.words = match words.is_empty() {
            true => "Settings".to_string(),
            false => words.join(" · "),
        };
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = "app: A\npages:\n  Main:\n    main: true\n    layout:\n      column:\n      children:\n        - text: One\n        - row:\n          name: buttons\n          children:\n            - button: Save\n              name: save\n        - text: Two\nflows:\n  Save it:\n    when: save.on_press\n    do: [ { go to: Main } ]\n";

    fn snapshot(text: &str, ids: Option<&str>) -> (Snapshot, BTreeMap<Uuid, AppView>) {
        // The page keeps its number, as it does in a file the builder wrote.
        let text = format!("{text}{}", ids.unwrap_or_default());
        let views = crate::project_file::read(&text).unwrap_or_else(|_| panic!("{text}")).data.views;
        (Snapshot::of(&views, &text), views)
    }

    const IDS: &str = "builder:\n  ids:\n    page Main: 63c2c9db-3466-45ef-afe5-d24c45cdaf76\n";

    #[test]
    fn what_is_new_is_found_wherever_it_is_put() {
        let (before, _) = snapshot(BEFORE, Some(IDS));
        assert_eq!(before.since(&before).fresh, HashMap::new());

        let after = BEFORE
            .replace("        - text: One\n", "        - text: Zero\n        - text: One\n")
            .replace("              name: save\n", "              name: save\n            - button: Cancel\n              name: cancel\n");
        let (after, views) = snapshot(&after, Some(IDS));
        let changes = after.since(&before);
        assert_eq!(changes.words, "Main: 2 new");
        let view = views.values().next().unwrap();
        assert_eq!(changes.page, Some(view.id));
        let mut said: Vec<String> = changes.fresh[&view.id]
            .iter()
            .map(|id| view.hierarchy.get_widget_by_id(*id).unwrap().properties.text_content.clone())
            .collect();
        said.sort();
        assert!(said.iter().any(|it| it == "Zero") && said.len() == 2, "{said:?}");
    }

    #[test]
    fn a_change_is_said_in_words() {
        let (before, _) = snapshot(BEFORE, Some(IDS));
        let since = |text: &str| snapshot(text, Some(IDS)).0.since(&before);
        assert_eq!(since(&BEFORE.replace("text: Two", "text: Three")).words, "Main: 1 changed");
        assert_eq!(since(&BEFORE.replace("        - text: Two\n", "")).words, "Main: 1 gone");
        let flow = since(&BEFORE.replace("when: save.on_press", "when: start"));
        assert_eq!((flow.words.as_str(), flow.page), ("Flow Save it", None));
        let more = BEFORE.replace("flows:\n", "  Other:\n    layout: { column: }\nflows:\n");
        let page = since(&more);
        assert!(page.words == "New page Other" && page.page.is_some(), "{page:?}");
    }

    #[test]
    fn going_elsewhere_ends_the_following() {
        let page = Uuid::new_v4();
        let change = || Changes { page: Some(page), ..Changes::default() };
        let mut live = Live::default();
        assert_eq!(live.changed(1, change(), false), Some(page));
        live.went_away();
        assert_eq!(live.changed(2, change(), false), None);
        assert!(!live.follows());
        live.update(Message::Follow(true));
        assert_eq!(live.changed(3, change(), false), Some(page));
        let build = live.build.as_ref().unwrap();
        assert_eq!((build.before, build.steps), (1, 3));
    }
}
