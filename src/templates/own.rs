//! The user's own templates, saved from something they built.
//!
//! They are kept in a file of their own rather than in a project, so every
//! project can use them.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::whole::Whole;
use super::{Content, Place, Template, TemplateId};
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
use crate::design_system::Design;
use crate::enum_builder::TypeSystem;

const ABOUT: &str = "Saved by you";

/// What a template of the user's is made of.
#[derive(Debug, Clone)]
pub struct Saved {
    pub kind: WidgetType,
    /// The widget as it is in a project file.
    pub widget: serde_json::Value,
    /// Missing in one that was saved before flows came along.
    pub whole: Option<Whole>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    id: String,
    name: String,
    /// A whole page, rather than something that goes on one.
    page: bool,
    widget: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    whole: Option<Whole>,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    templates: Vec<Entry>,
}

/// The file, in the folder the system keeps settings in. Tests have none, so
/// that they stay out of the user's.
pub fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }

    let folder = |name: &str| std::env::var_os(name).filter(|it| !it.is_empty()).map(PathBuf::from);
    folder("APPDATA")
        .or_else(|| folder("XDG_CONFIG_HOME"))
        .or_else(|| folder("HOME").map(|home| home.join(".config")))
        .map(|folder| folder.join("ad_iced_builder").join("templates.json"))
}

fn read(path: &Path) -> Result<File, String> {
    match std::fs::read_to_string(path) {
        Ok(json) => serde_json::from_str(&json)
            .map_err(|error| format!("{} can't be read: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(File::default()),
        Err(error) => Err(format!("{} can't be opened: {error}", path.display())),
    }
}

/// Changes the file as it is now, which another window of the builder may have
/// changed since. One that cannot be read is left as it is.
fn change(path: &Path, change: impl FnOnce(&mut File)) -> Result<(), String> {
    let mut file = read(path)?;
    change(&mut file);

    let write = || {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // Written beside it first, so that a crash halfway leaves the old one.
        let beside = path.with_extension("json.new");
        std::fs::write(&beside, serde_json::to_string_pretty(&file)?)?;
        std::fs::rename(&beside, path)
    };
    write().map_err(|error| format!("{} can't be saved: {error}", path.display()))
}

fn about(whole: Option<&Whole>) -> String {
    let brings = whole.map(Whole::brings).unwrap_or_default();
    let count = |number: usize, one: &str| match number {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{number} {one}s")),
    };
    let more: Vec<String> =
        count(brings.pages.len(), "more page").into_iter().chain(count(brings.flows, "flow")).collect();
    match more.is_empty() {
        true => ABOUT.to_string(),
        false => format!("{ABOUT}, with {}", more.join(" and ")),
    }
}

pub fn load(path: &Path) -> Result<Vec<Template>, String> {
    let file = read(path)?;
    Ok(file
        .templates
        .into_iter()
        .filter_map(|saved| {
            let kind = serde_json::from_value::<Widget>(saved.widget.clone()).ok()?.widget_type;
            Some(Template {
                id: TemplateId(saved.id),
                name: saved.name,
                about: about(saved.whole.as_ref()),
                place: if saved.page { Place::Page } else { Place::Section },
                content: Content::Saved(Box::new(Saved { kind, widget: saved.widget, whole: saved.whole })),
            })
        })
        .collect())
}

/// Makes a template of a widget and everything in it. A view's root is a page.
pub fn from_widget(name: &str, widget: &Widget, whole: Option<Whole>) -> Result<Template, String> {
    Ok(Template {
        id: TemplateId(uuid::Uuid::new_v4().to_string()),
        name: name.trim().to_string(),
        about: about(whole.as_ref()),
        place: if widget.id == WidgetId(0) { Place::Page } else { Place::Section },
        content: Content::Saved(Box::new(Saved {
            kind: widget.widget_type,
            widget: serde_json::to_value(widget).map_err(|error| error.to_string())?,
            whole,
        })),
    })
}

pub fn add(path: &Path, template: &Template) -> Result<(), String> {
    let Content::Saved(content) = &template.content else {
        return Err("The builder's own templates are not saved".to_string());
    };
    let saved = Entry {
        id: template.id.0.clone(),
        name: template.name.clone(),
        page: template.place == Place::Page,
        widget: content.widget.clone(),
        whole: content.whole.clone(),
    };
    change(path, |file| file.templates.push(saved))
}

pub fn remove(path: &Path, id: &TemplateId) -> Result<(), String> {
    change(path, |file| file.templates.retain(|saved| saved.id != id.0))
}

/// Lets go of what only the project a template came from has. A style by a
/// name this project does not know is passed over where styles are looked up.
pub fn settle_in(widget: &mut Widget, types: &TypeSystem, design: &Design) {
    let props = &mut widget.properties;
    let known_struct = |id: &uuid::Uuid| types.structs.contains_key(id);

    props.referenced_enum = props.referenced_enum.filter(|id| types.enums.contains_key(id));
    // The list is in the state of the page it was on.
    props.rows_from.clear();
    props.table_referenced_struct = props.table_referenced_struct.filter(known_struct);
    if !props.data_table_referenced_struct.as_ref().is_some_and(known_struct) {
        props.data_table_referenced_struct = None;
        props.data_table_columns.clear();
    }
    props.style_condition_field = None;
    props.style_condition_value = None;
    // Which view to show is the project's to say, and the view it goes into
    // may be the very one it showed.
    if widget.widget_type == WidgetType::ViewReference {
        props.referenced_view_id = None;
        props.extra_view_ids.clear();
    }

    widget.design.role = widget
        .design
        .role
        .take()
        .filter(|id| design.iced.role(id).is_some() || design.moonveil.role(id).is_some());

    for child in &mut widget.children {
        settle_in(child, types, design);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::builtin;

    fn sample() -> Widget {
        let mut widget = builtin::page([builtin::text("Mine")]).widget();
        widget.children[0].children[0].id = WidgetId(7);
        widget
    }

    #[test]
    fn templates_are_kept_in_a_file_of_their_own() {
        let folder = std::env::temp_dir().join(format!("templates-{}", uuid::Uuid::new_v4()));
        let path = folder.join("deeper").join("templates.json");
        assert!(load(&path).unwrap().is_empty());

        let widget = sample();
        let page = from_widget(" My page ", &widget, None).unwrap();
        let section = from_widget("Words", &widget.children[0].children[0], None).unwrap();
        add(&path, &page).unwrap();
        add(&path, &section).unwrap();

        let loaded = load(&path).unwrap();
        assert_eq!((loaded[0].name.as_str(), loaded[0].place), ("My page", Place::Page));
        assert_eq!((loaded[1].name.as_str(), loaded[1].place), ("Words", Place::Section));
        let types = TypeSystem::new();
        let again = loaded[0].widget(&types, &Design::default()).unwrap();
        assert_eq!(
            serde_json::to_value(&again).unwrap(),
            serde_json::to_value(&widget).unwrap()
        );

        remove(&path, &page.id).unwrap();
        assert_eq!(load(&path).unwrap().len(), 1);

        // A file that makes no sense is somebody's work all the same.
        std::fs::write(&path, "not a file of templates").unwrap();
        assert!(load(&path).is_err());
        assert!(add(&path, &page).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not a file of templates");

        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_template_lets_go_of_the_project_it_came_from() {
        let (types, order, _) = crate::code_gen_version_two::order_types();
        let crate::enum_builder::FieldType::CustomStruct(order) = order else { unreachable!() };
        let mut table = Widget::new(WidgetType::DataTable, WidgetId(3));
        table.properties.data_table_referenced_struct = Some(order);
        table.properties.sync_data_table_columns(&["id".to_string()]);
        table.design.role = Some(crate::design_system::RoleId("theirs".to_string()));
        let template = from_widget("Orders", &table, None).unwrap();

        let design = Design::default();
        let here = template.widget(&types, &design).unwrap();
        assert_eq!(here.properties.data_table_referenced_struct, Some(order));
        let there = template.widget(&TypeSystem::new(), &design).unwrap();
        assert_eq!(there.properties.data_table_referenced_struct, None);
        assert!(there.properties.data_table_columns.is_empty());
        assert!(there.design.role.is_none());
    }
}
