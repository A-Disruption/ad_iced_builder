//! What the window does when an AI asks for something. Each thing is one step
//! to undo, is outlined like any other change from outside, and is saved.

use super::Request;
use crate::code_gen_version_two::builder::to_snake_case;
use crate::data_structures::types::types::{Widget, WidgetId};
use crate::design_system::DesignSystem;
use crate::design_system::moonveil::Base;
use crate::follow;
use crate::project_file::{self, change};
use crate::templates::{self, Place, Template, from_struct::Shape};
use crate::views::{add_widgets, template_picker, widget_picker};
use crate::{AdUiBuilder, Message, live, persistence};
use iced::{Task, Theme};
use serde_json::Value as Json;
use uuid::Uuid;

/// The project as the AI last saw it.
pub struct Seen {
    files: follow::Files,
    parts: live::Snapshot,
}

type Done = Result<(String, Task<Message>), String>;

fn norm(text: &str) -> String {
    text.to_lowercase().replace([' ', '-', '_'], "")
}

fn list<T: ToString>(all: impl IntoIterator<Item = T>) -> String {
    all.into_iter().map(|it| it.to_string()).collect::<Vec<_>>().join(", ")
}

fn word<'j>(input: &'j Json, key: &str) -> Option<&'j str> {
    input[key].as_str().map(str::trim).filter(|word| !word.is_empty())
}

impl AdUiBuilder {
    /// Does what the AI wants and tells it what came of it. `turn` is the
    /// message it works on.
    pub(crate) fn use_tool(&mut self, turn: usize, request: &Request) -> Task<Message> {
        if !self.chat.is_at(turn) {
            request.answer(Err("The person stopped this".to_string()));
            return Task::none();
        }
        let (answer, task) = match self.do_tool(&request.tool, &request.input) {
            Ok((said, task)) => (Ok(said), task),
            Err(problem) => (Err(problem), Task::none()),
        };
        request.answer(answer);
        task
    }

    fn do_tool(&mut self, tool: &str, input: &Json) -> Done {
        let nothing = |said: String| Ok((said, Task::none()));
        match tool {
            "save" => {
                self.save_now()?;
                nothing(String::new())
            }
            "read_project" => {
                self.has_seen();
                let text = project_file::write(&self.project_data());
                nothing(match word(input, "at") {
                    Some(at) => change::part(&text, at)?,
                    None => change::readable(&text).trim_end().to_string(),
                })
            }
            "list_templates" => nothing(self.templates_in_words()),
            "save_template" => nothing(self.keep_as_template(input)?),
            "change_project" | "set_design" | "add_template" => {
                self.save_now()?;
                self.nothing_new()?;
                let done = self.built(|app| match tool {
                    "change_project" => app.change_parts(input),
                    "set_design" => app.choose_design(input),
                    _ => app.put_in_template(input),
                })?;
                self.has_seen();
                self.save_now()?;
                Ok(done)
            }
            _ => Err(format!("The window knows no tool `{tool}`")),
        }
    }

    fn save_now(&mut self) -> Result<(), String> {
        if self.unsaved_changes {
            let _ = self.handle(Message::SaveProject);
        }
        match self.unsaved_changes {
            true => Err("The project cannot be saved: somebody else changed its file, or it cannot be written. The \
                         person sees that in the window and has to decide. Tell them, and stop here"
                .to_string()),
            false => Ok(()),
        }
    }

    /// The AI knows the project as it is now.
    pub(crate) fn has_seen(&mut self) {
        let files = self.as_files();
        let parts = live::Snapshot::of(&self.views, &files.text);
        self.chat.seen = Some(Seen { files, parts });
    }

    /// The person can work on the project too. Before the AI writes over that,
    /// it hears of it, once.
    fn nothing_new(&mut self) -> Result<(), String> {
        let now = self.as_files();
        let Some(seen) = self.chat.seen.as_ref().filter(|seen| seen.files != now) else {
            return Ok(());
        };
        let words = live::Snapshot::of(&self.views, &now.text).since(&seen.parts).words;
        self.has_seen();
        Err(format!(
            "Nothing was done yet: the person changed the project since you last saw it ({words}). Read the parts \
             again that you are about to change, keep what the person did, and then do it"
        ))
    }

    /// Does something as part of what somebody else builds: it is outlined,
    /// and can be undone with the rest. What the person looks at stays, unless
    /// they follow.
    pub(crate) fn built<T>(&mut self, act: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        let before = self.as_files();
        let parts = live::Snapshot::of(&self.views, &before.text);
        let start = self.whole();
        let (page, tab) = (self.selected_view_id, self.selected_view.clone());
        let done = act(self);
        self.select_view(page);
        self.selected_view = tab;
        let done = done?;
        let after = self.as_files();
        if let Some(start) = start.filter(|_| after != before) {
            let changes = live::Snapshot::of(&self.views, &after.text).since(&parts);
            if let Some(page) = self.live.changed(start, changes, self.chat.is_busy()) {
                self.select_view(page);
            }
            self.mark_fresh();
        }
        Ok(done)
    }

    /// Records the whole project, for a change that is not only to its pages.
    pub(crate) fn push_whole_undo(&mut self) {
        self.push_undo();
        let whole = self.whole();
        self.undo_stack.last_mut().expect("just pushed").whole = whole;
    }

    fn change_parts(&mut self, input: &Json) -> Done {
        let changes: Vec<change::Change> = match &input["changes"] {
            Json::Null => return Err("`changes` is a list of what to change".to_string()),
            // Some send one without the list, or the list as a text.
            Json::String(text) => serde_json::from_str(text),
            one @ Json::Object(_) => serde_json::from_value(Json::Array(vec![one.clone()])),
            all => serde_json::from_value(all.clone()),
        }
        .map_err(|error| format!("`changes` is not as it should be: {error}"))?;
        if changes.is_empty() {
            return Err("There is nothing in `changes`".to_string());
        }
        let nothing_done = |problem: String| format!("Nothing was changed. {problem}");
        let before = project_file::write(&self.project_data());
        let text = change::apply(&before, &changes).map_err(nothing_done)?;
        if let Err(troubles) = project_file::read(&text) {
            let all: String = troubles.iter().map(|it| format!("\n- {}", change::placed(&text, it))).collect();
            return Err(nothing_done(format!("The project would not work:{all}")));
        }
        let data = persistence::project_of(&text, self.as_files().rows.as_deref()).map_err(nothing_done)?;
        self.push_whole_undo();
        let task = self.become_project(data);
        let after = project_file::write(&self.project_data());
        let parts = change::differing(&before, &after);
        if parts.is_empty() {
            self.undo_stack.pop();
            return Ok(("It is as it was: this is what the project says already.".to_string(), task));
        }
        Ok((format!("Done: {}", list(parts)), task))
    }

    fn choose_design(&mut self, input: &Json) -> Done {
        let mut design = self.design.clone();
        let mut theme = self.theme.clone();
        if let Some(wanted) = word(input, "system") {
            let system = DesignSystem::ALL.into_iter().find(|it| norm(&it.to_string()) == norm(wanted));
            design.system = system
                .ok_or_else(|| format!("There is no design system `{wanted}`. There are: {}", list(DesignSystem::ALL)))?;
        }
        if let Some(wanted) = word(input, "theme") {
            let none = |all: String| format!("{} has no theme `{wanted}`. It has: {all}", design.system);
            match design.system {
                DesignSystem::Moonveil => {
                    let base = Base::ALL.into_iter().find(|it| norm(&it.to_string()) == norm(wanted));
                    design.moon_theme.base = base.ok_or_else(|| none(list(Base::ALL)))?;
                }
                DesignSystem::Iced => {
                    let found = Theme::ALL.iter().find(|it| norm(&it.to_string()) == norm(wanted));
                    theme = found.cloned().ok_or_else(|| none(list(Theme::ALL)))?;
                }
            }
        }
        let same = design == self.design && theme == self.theme;
        if !same {
            self.push_whole_undo();
            self.design = design;
            self.theme = theme;
            self.custom_styles.theme(&self.theme);
            self.regenerate_code();
        }
        let theme = match self.design.system {
            DesignSystem::Moonveil => self.design.moon_theme.base.to_string(),
            DesignSystem::Iced => self.theme.to_string(),
        };
        Ok((format!("The project uses {}, with the theme {theme}.", self.design.system), Task::none()))
    }

    fn templates_in_words(&self) -> String {
        let mut out = String::new();
        let types: Vec<_> = self.type_system.structs.values().map(|def| def.name.as_str()).collect();
        out += &format!(
            "With `type`, pages made from the fields of a type, with the state and flows that go with them: {}\n",
            list(Shape::ALL.map(Shape::label))
        );
        out += &match types.is_empty() {
            true => "  The project has no types yet. Add one first, as in `types/Order`.\n".to_string(),
            false => format!("  Types there are: {}\n", list(types)),
        };
        let mut group = |title: &str, fits: &dyn Fn(&Template) -> bool| {
            let all: Vec<_> = self.templates.iter().filter(|it| fits(it)).collect();
            if !all.is_empty() {
                out += &format!("{title}\n");
                all.iter().for_each(|it| out += &format!("- {}: {}\n", it.name, it.about));
            }
        };
        group("Saved by the person:", &|it| it.is_own());
        group("Frames around the pages there are, with a menu:", &|it| !it.is_own() && it.place == Place::Shell);
        group("Pages, with sample text:", &|it| !it.is_own() && it.place == Place::Page);
        group("Sections, for `at`:", &|it| !it.is_own() && it.place == Place::Section);
        out
    }

    fn put_in_template(&mut self, input: &Json) -> Done {
        let wanted = word(input, "template").ok_or("`template` is the name of one. See list_templates")?;
        let before = project_file::write(&self.project_data());
        self.template_state.problem = None;

        let mut into = None;
        if let Some(name) = word(input, "type") {
            let shape = Shape::ALL.into_iter().find(|shape| norm(shape.label()) == norm(wanted));
            let shape = shape.ok_or_else(|| format!("`type` goes with {}", list(Shape::ALL.map(Shape::label))))?;
            let found = self.type_system.structs.values().find(|def| norm(&def.name) == norm(name)).map(|def| def.id);
            let found = found.ok_or_else(|| {
                let all = self.type_system.structs.values().map(|def| def.name.as_str());
                format!("There is no type `{name}` with fields. There are: {}", list(all))
            })?;
            self.make_pages(found, &[shape]);
        } else {
            let fits = |it: &&Template| norm(&it.name) == norm(wanted);
            let own = self.templates.iter().filter(|it| it.is_own()).find(fits);
            let template = own.or_else(|| self.templates.iter().find(fits)).cloned().ok_or_else(|| {
                format!("There is no template `{wanted}`. There are: {}", list(self.templates.iter().map(|it| &it.name)))
            })?;
            match word(input, "at") {
                Some(at) if template.place == Place::Section => {
                    let (page, widget) = self.place(at)?;
                    let widget = self.room_in(page, widget).ok_or_else(|| {
                        format!("There is no room in `{at}`. Name a column or a row, or put one there first")
                    })?;
                    self.select_view(page);
                    let _ = self.add_from_picker(widget, widget_picker::Pick::Template(template.id));
                    into = Some(page);
                }
                Some(_) => return Err(format!("{} is a page of its own, so leave out `at`", template.name)),
                None => {
                    let _ = self.add_view_from(template_picker::Message::Picked(template.id));
                }
            }
        }
        if let Some(problem) = self.template_state.problem.take() {
            return Err(problem);
        }
        let new = Some(self.selected_view_id).filter(|_| into.is_none());
        if let (Some(name), Some(page)) = (word(input, "name"), new) {
            let name = templates::page_name(&self.views, &[&self.type_system], name);
            if self.views[&page].name != name {
                self.views.get_mut(&page).expect("it is selected").name = name;
                self.regenerate_code();
            }
        }
        let after = project_file::write(&self.project_data());
        let parts = change::differing(&before, &after);
        if parts.is_empty() {
            return Err("It could not be put in there".to_string());
        }

        // What is new is what the AI goes on with.
        let mut said = format!("Done: {}. This is what is new:\n", list(&parts));
        for part in &parts {
            if into.is_none() && change::part(&before, part).is_ok() {
                continue;
            }
            if let Ok(text) = change::part(&after, part) {
                said += &format!("\n# {part}\n{text}");
            }
        }
        Ok((said, Task::none()))
    }

    fn keep_as_template(&mut self, input: &Json) -> Result<String, String> {
        let at = word(input, "at").ok_or("`at` is what to save, such as pages/Orders")?;
        let name = word(input, "name").ok_or("`name` is what to call it")?;
        if self.templates.iter().any(|it| norm(&it.name) == norm(name)) {
            return Err(format!("There is a template `{name}` already"));
        }
        let (page, widget) = self.place(at)?;
        let whole = self.template_of(page, widget, input["alone"] != Json::Bool(true))?;
        let widget = self.views[&page].hierarchy.get_widget_by_id(widget).ok_or("It is gone")?;
        let template = templates::own::from_widget(name, widget, Some(whole))?;
        self.add_own_template(template)?;
        Ok(format!("Saved as `{name}`. It is offered in all of the person's projects."))
    }

    /// The page and the widget of a path such as `pages/Orders/#save`.
    fn place(&self, at: &str) -> Result<(Uuid, WidgetId), String> {
        let path = at.trim_matches('/');
        let path = path.strip_prefix("pages/").unwrap_or(path);
        let (page, widget) = path.split_once("/#").map_or((path, None), |(page, name)| (page, Some(name)));
        let page = page.strip_suffix("/layout").unwrap_or(page);
        let view = self.views.values().find(|view| norm(&view.name) == norm(page)).ok_or_else(|| {
            format!("There is no page `{page}`. There are: {}", list(self.views.values().map(|view| &view.name)))
        })?;
        fn named(widget: &Widget, name: &str) -> Option<WidgetId> {
            let is = to_snake_case(&widget.properties.widget_name) == to_snake_case(name);
            is.then_some(widget.id).or_else(|| widget.children.iter().find_map(|child| named(child, name)))
        }
        let root = view.hierarchy.root();
        let widget = match widget {
            Some(name) => named(root, name).ok_or_else(|| format!("There is no widget named `{name}` on `{page}`"))?,
            None => root.id,
        };
        Ok((view.id, widget))
    }

    /// Where something can be added in a widget: in it, or in the only thing
    /// it holds.
    fn room_in(&self, page: Uuid, widget: WidgetId) -> Option<WidgetId> {
        let hierarchy = &self.views[&page].hierarchy;
        let mut at = widget;
        while add_widgets::get_available_types(hierarchy, &at).is_empty() {
            match &hierarchy.get_widget_by_id(at)?.children[..] {
                [only] => at = only.id,
                _ => return None,
            }
        }
        Some(at)
    }
}
