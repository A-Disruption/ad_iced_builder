//! Which settings a kind of widget has any use for.
//!
//! [`Properties`](crate::data_structures::properties::properties::Properties)
//! has every setting of every kind, and nothing in it says whose is whose. So
//! `used.txt` is found by trying: a setting is of use if changing it changes
//! the application.

use super::widgets::{KINDS, settings};
use crate::data_structures::types::types::WidgetType;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// By kind and setting: what has to be set as well for it to matter, or where
/// the widget has to be. Empty if nothing.
pub static USED: LazyLock<BTreeMap<String, BTreeMap<String, String>>> = LazyLock::new(|| {
    let mut all = BTreeMap::new();
    let mut now: &mut BTreeMap<String, String> = all.entry(String::new()).or_default();
    for line in include_str!("used.txt").lines() {
        match line.strip_prefix("  ") {
            None => now = all.entry(line.to_string()).or_default(),
            Some(line) => {
                let (key, when) = line.split_once(' ').unwrap_or((line, ""));
                now.insert(key.to_string(), when.to_string());
            }
        }
    }
    all
});

/// The settings of a kind by the words for them.
pub fn of(kind: &str) -> BTreeMap<String, (String, String)> {
    let Some((_, widget)) = KINDS.iter().find(|(word, _)| word == kind) else { return BTreeMap::new() };
    let words = &settings(*widget).words;
    let used = USED.get(kind).into_iter().flatten();
    used.filter_map(|(key, when)| Some((words.get(key)?.clone(), (key.clone(), when.clone())))).collect()
}

pub fn is_used(kind: WidgetType, key: &str) -> bool {
    USED.get(&super::widgets::word_for(kind)).is_none_or(|used| used.contains_key(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_system::custom_state::CustomStateField;
    use crate::code_gen_version_two::CodeGeneratorV2;
    use crate::data_structures::properties::properties::Properties;
    use crate::data_structures::types::types::{AppView, WidgetId};
    use crate::enum_builder::{FieldType, TypeSystem};
    use crate::project_file::widgets::options;
    use crate::enum_builder::TableDef;
    use crate::styles::style_enum::SavedStyleDefinition;
    use crate::views::theme_and_stylefn_builder::{CustomThemes, Message as StyleMessage, ThemePaneEnum};
    use serde_json::{Map, Value as Json, json};
    use std::fmt::Write as _;
    use uuid::Uuid;

    const MINE: &str = "My Brand";

    struct Try {
        types: TypeSystem,
        of: Uuid,
        choices: Uuid,
        page: Uuid,
        /// One style of the user's own for every kind that can have one.
        styles: BTreeMap<ThemePaneEnum, BTreeMap<String, SavedStyleDefinition>>,
    }

    /// Where a widget can be that makes a difference to its settings.
    const PLACES: [(WidgetType, bool, &str); 6] = [
        (WidgetType::Column, true, ""),
        (WidgetType::Column, false, "without children"),
        (WidgetType::Menu, true, "in a menu"),
        (WidgetType::Toast, true, "in a toast"),
        (WidgetType::PaneGrid, true, "in a pane grid"),
        (WidgetType::RichText, true, "in a rich text"),
    ];

    fn column(name: &str) -> Json {
        let column = crate::data_structures::types::type_implementations::DataTableColumn::default();
        let mut column = serde_json::to_value(column).unwrap();
        column["field"] = json!(name);
        column
    }

    impl Try {
        /// The whole application with one such widget in it.
        fn made(
            &self,
            kind: WidgetType,
            (place, children): (WidgetType, bool),
            props: &Map<String, Json>,
        ) -> Option<String> {
            let mut view = AppView::with_id(Uuid::nil(), "Main".to_string(), 0);
            let mut field = CustomStateField::new("list".to_string());
            field.id = Uuid::nil();
            field.kept = true;
            field.field_type = FieldType::Vec(Box::new(FieldType::CustomStruct(self.of)));
            view.custom_state.push(field);
            let tree = &mut view.hierarchy;
            let mut add = |parent: WidgetId, kind| tree.add_child(parent, kind);
            let root = WidgetId(0);
            let column = add(root, WidgetType::Column).ok()?;
            let parent = match place {
                WidgetType::Column => column,
                place => {
                    let parent = add(column, place).ok()?;
                    add(parent, WidgetType::Text).ok()?;
                    parent
                }
            };
            let widget = add(parent, kind).ok()?;
            for _ in 0..if children { 3 } else { 0 } {
                let kinds = [WidgetType::Text, WidgetType::Column, WidgetType::Collapsible];
                let _ = kinds.into_iter().find(|kind| add(widget, *kind).is_ok());
            }
            let found = tree.get_widget_by_id_mut(widget)?;
            if kind == WidgetType::RichText && let Some(first) = found.children.first_mut() {
                first.properties.link = "more".to_string();
            }
            if kind == WidgetType::Menu && let Some(last) = found.children.last_mut() {
                last.properties.menu_item_icon_enabled = true;
            }
            if kind == WidgetType::PaneGrid && let Some(first) = found.children.first_mut() {
                first.properties.pane_title = "Title".to_string();
            }
            *found.properties = serde_json::from_value::<Properties>(Json::Object(props.clone())).ok()?;
            tree.post_load();
            tree.refresh_looks(&crate::design_system::Design {
                system: match crate::logic::parts::only_moonveils(kind) {
                    true => crate::design_system::DesignSystem::Moonveil,
                    false => crate::design_system::DesignSystem::Iced,
                },
                ..Default::default()
            });
            let mut other = AppView::with_id(self.page, "Other".to_string(), 1);
            other.hierarchy.add_child(root, WidgetType::Column).ok()?;
            let views = BTreeMap::from([(view.id, view), (other.id, other)]);
            let windows = BTreeMap::new();
            let theme = iced::Theme::Dark;
            let files = CodeGeneratorV2::new(&views, &windows, &theme, &self.types, &[])
                .generate_project_structure(&{
                    let mut styles = CustomThemes::new(&theme);
                    styles.restore_styles(self.styles.clone());
                    styles
                });
            Some(files.into_iter().collect::<BTreeMap<_, _>>().into_values().collect())
        }

        /// Other values a setting could have.
        fn others(&self, start: &Map<String, Json>, key: &str) -> Vec<Json> {
            let trial = |value: Json| {
                let mut trial = start.clone();
                trial.insert(key.to_string(), value);
                serde_json::from_value::<Properties>(Json::Object(trial))
            };
            let error = trial(json!("\u{1}?")).err().map(|error| error.to_string()).unwrap_or_default();
            let mut all: Vec<Json> = match error.contains("unknown variant") {
                true => options(&error).into_iter().map(Json::from).collect(),
                false => Vec::new(),
            };
            all.extend([
                json!(self.of),
                json!(self.choices),
                json!(self.page),
                json!(["zz"]),
                json!([self.page]),
                json!([column("name"), column("name")]),
                json!([0.25, 0.5, 0.75, 1.0]),
                json!([3.0, 4.0]),
                json!({ "top": 21.0, "right": 22.0, "bottom": 23.0, "left": 24.0 }),
                json!({ "Relative": 3.0 }),
                json!({ "Fixed": { "value": 77.0 } }),
                json!("Secondary"),
                json!(MINE),
                json!("self.list"),
                json!("2026-02-03"),
                json!("Nord"),
                json!(true),
                json!(false),
                json!(3.0),
                json!(3),
                json!(4),
                json!(0.5),
            ]);
            all.retain(|value| *value != start[key] && trial(value.clone()).is_ok());
            all
        }

        fn used(&self, kind: WidgetType) -> BTreeMap<String, String> {
            let settings = settings(kind);
            let keys: Vec<&String> = settings.words.keys().filter(|key| *key != "widget_id").collect();
            let others: Vec<Vec<Json>> = keys.iter().map(|key| self.others(&settings.start, key)).collect();
            let mut used: BTreeMap<String, String> = BTreeMap::new();
            // With nothing else set, then with one more setting, then two.
            let mut starts = vec![(settings.start.clone(), String::new())];
            if kind == WidgetType::DataTable {
                let start = &mut starts[0].0;
                start.insert("data_table_referenced_struct".to_string(), json!(self.of));
                start.insert("data_table_columns".to_string(), json!([column("name")]));
            }
            for _ in 0..2 {
                let known = &used;
                let look = |(start, when): &(Map<String, Json>, String)| {
                    let mut used = known.clone();
                    let mut next: Vec<(Map<String, Json>, String)> = Vec::new();
                    for (place, children, says) in PLACES {
                        if !when.is_empty() && !says.is_empty() {
                            continue;
                        }
                        let place = (place, children);
                        let Some(before) = self.made(kind, place, start) else { continue };
                        let left: Vec<usize> =
                            (0..keys.len()).filter(|at| !used.contains_key(keys[*at])).collect();
                        let most = left.iter().map(|at| others[*at].len()).max().unwrap_or_default();
                        for turn in 0..most {
                            let with = |ats: &[usize]| {
                                let mut trial = start.clone();
                                for at in ats {
                                    if let Some(value) = others[*at].get(turn) {
                                        trial.insert(keys[*at].clone(), value.clone());
                                    }
                                }
                                trial
                            };
                            // Most do nothing, so ask about many at once.
                            let mut groups = vec![left.clone()];
                            while let Some(group) = groups.pop() {
                                let trial = with(&group);
                                if trial == *start {
                                    continue;
                                }
                                let after = self.made(kind, place, &trial);
                                if after.as_ref() == Some(&before) {
                                    continue;
                                }
                                let [at] = group[..] else {
                                    let (one, two) = group.split_at(group.len() / 2);
                                    groups.extend([one.to_vec(), two.to_vec()]);
                                    continue;
                                };
                                if after.is_none() {
                                    continue;
                                }
                                let (key, value) = (keys[at], &others[at][turn]);
                                used.entry(key.clone()).or_insert_with(|| [when.as_str(), says].join(""));
                                // One that switches something on may bring more.
                                // Any text is as good as the first.
                                let word = &settings.words[key];
                                let text = settings.start[key].is_string() || settings.start[key].is_null();
                                let chosen = text
                                    && others[at].contains(&json!("self.list"))
                                    && next.iter().any(|(_, when)| when.contains(&format!("{word}: ")));
                                let switch = value.is_boolean()
                                    || value.is_string() && !chosen
                                    || value.is_array() && key.ends_with("columns");
                                if switch {
                                    let value = match value {
                                        Json::String(text) if Uuid::parse_str(text).is_ok() => "…".to_string(),
                                        Json::Array(_) => "[…]".to_string(),
                                        Json::String(text) => text.clone(),
                                        value => value.to_string(),
                                    };
                                    let all = [when.as_str(), &format!("{word}: {value}")];
                                    let all: Vec<_> = all.into_iter().filter(|part| !part.is_empty()).collect();
                                    next.push((trial, all.join(", ")));
                                }
                            }
                        }
                    }
                    (used, next)
                };
                let count = std::sync::atomic::AtomicUsize::new(0);
                let (look, count, all) = (&look, &count, &starts);
                let mut found: Vec<_> = std::thread::scope(|scope| {
                    let threads = (0..8.min(all.len())).map(|_| {
                        let mine = std::iter::from_fn(|| {
                            let at = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            Some((at, all.get(at)?))
                        });
                        scope.spawn(move || mine.map(|(at, start)| (at, look(start))).collect::<Vec<_>>())
                    });
                    let threads: Vec<_> = threads.collect();
                    threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
                });
                found.sort_by_key(|(at, _)| *at);
                let mut next = Vec::new();
                for (_, (new, more)) in found {
                    new.into_iter().for_each(|(key, when)| {
                        used.entry(key).or_insert(when);
                    });
                    next.extend(more);
                }
                starts = next;
            }
            // It takes three others to see this one.
            if let Some(when) = used.get("style_condition_field").cloned() {
                used.insert("style_condition_value".to_string(), format!("{when}, style_condition_field: self.list"));
            }
            used
        }
    }

    #[test]
    fn what_is_listed_exists() {
        for (kind, widget) in KINDS.iter() {
            let used = USED.get(kind).unwrap_or_else(|| panic!("nothing is known of {kind}"));
            let words = &settings(*widget).words;
            assert!(used.keys().all(|key| words.contains_key(key)), "{kind}: {used:?}");
        }
    }

    /// Finds out anew with `WRITE_USED` set. Takes most of a minute.
    #[test]
    #[ignore = "slow, part of the full check"]
    fn the_settings_in_use_are_known() {
        let writes = std::env::var_os("WRITE_USED").is_some();
        let mut types = TypeSystem::new();
        let of = types.add_struct("Thing".to_string()).unwrap();
        types.add_struct_field(of, "name".to_string(), FieldType::String).unwrap();
        let key = types.add_struct_field(of, "id".to_string(), FieldType::I64).unwrap();
        types.structs.get_mut(&of).unwrap().table = Some(TableDef { key, shown: None });
        let other = types.add_struct("Other".to_string()).unwrap();
        types.add_struct_field(other, "thing".to_string(), FieldType::Link(of)).unwrap();
        let mut styles = CustomThemes::new(&iced::Theme::Dark);
        for pane in [
            ThemePaneEnum::Button,
            ThemePaneEnum::Checkbox,
            ThemePaneEnum::Combobox,
            ThemePaneEnum::Container,
            ThemePaneEnum::Panegrid,
            ThemePaneEnum::Picklist,
            ThemePaneEnum::Progressbar,
            ThemePaneEnum::Radio,
            ThemePaneEnum::Rule,
            ThemePaneEnum::Slider,
            ThemePaneEnum::TextEditor,
            ThemePaneEnum::TextInput,
            ThemePaneEnum::Toggler,
        ] {
            let _ = styles.update(StyleMessage::ChangeView(pane));
            let _ = styles.update(StyleMessage::UpdateStyleName(MINE.to_string()));
            let _ = styles.update(StyleMessage::SaveStyle);
        }
        let choices = types.add_enum("Choice".to_string(), vec!["One".to_string()]).unwrap();
        let it = Try {
            types,
            of,
            choices,
            page: Uuid::from_u128(1),
            styles: styles.styles().clone(),
        };
        let found: BTreeMap<String, BTreeMap<String, String>> = std::thread::scope(|scope| {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let next = std::sync::Arc::new(next);
            let it = &it;
            let threads = std::thread::available_parallelism().map_or(4, |count| count.get() / 3);
            let parts = (0..threads).map(|_| {
                let next = next.clone();
                let mine = std::iter::from_fn(move || {
                    KINDS.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                });
                scope.spawn(move || {
                    mine.map(|(word, kind)| (word.clone(), it.used(*kind))).collect::<Vec<_>>()
                })
            });
            parts.collect::<Vec<_>>().into_iter().flat_map(|part| part.join().unwrap()).collect()
        });
        let mut text = String::new();
        for (kind, used) in found {
            writeln!(text, "{kind}").unwrap();
            for (key, when) in used {
                writeln!(text, "{}", format!("  {key} {when}").trim_end()).unwrap();
            }
        }
        if writes {
            std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/project_file/used.txt"), &text).unwrap();
            return;
        }
        let known = include_str!("used.txt").replace('\r', "");
        assert!(text == known, "Run this with WRITE_USED set, and look at what changed in used.txt");
    }
}
