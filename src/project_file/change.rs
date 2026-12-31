//! Changes to parts of a project's text, by the names of the parts, for
//! whoever has no cursor to put somewhere.

use super::tree::{self, Entry, Kind, Node, Trouble, closest};
use crate::code_gen_version_two::builder::to_snake_case;
use serde::Deserialize;

/// Where the part begins that is the builder's own.
const OWN: &str = "\n# Kept by the builder";

/// What to do with one part.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Change {
    /// The part, as in `pages/Orders/#list`.
    pub at: Option<String>,
    pub how: How,
    pub yaml: Option<String>,
    /// A text that is there once, and what to write in its place.
    pub find: Option<String>,
    pub replace: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// In place of what is there, or new.
    #[default]
    Put,
    /// As the last widgets inside this one.
    Into,
    Before,
    After,
    Remove,
}

/// The text without what is only the builder's.
pub fn readable(text: &str) -> &str {
    text.split_once(OWN).map_or(text, |(text, _)| text)
}

pub fn apply(text: &str, changes: &[Change]) -> Result<String, String> {
    let mut text = text.replace("\r\n", "\n");
    for (number, change) in changes.iter().enumerate() {
        let which = |problem: String| match changes.len() {
            1 => problem,
            _ => format!("Change {}: {problem}", number + 1),
        };
        text = one(&text, change).map_err(which)?;
    }
    Ok(text)
}

fn one(text: &str, change: &Change) -> Result<String, String> {
    match (&change.at, &change.find) {
        (None, Some(find)) => {
            let find = find.replace("\r\n", "\n");
            let with = change.replace.as_ref().ok_or("`find` needs `replace`, which may be empty")?;
            let mine = readable(text);
            match mine.matches(&find).count() {
                _ if find.is_empty() => Err("`find` is empty".to_string()),
                1 => Ok(mine.replacen(&find, &with.replace("\r\n", "\n"), 1) + &text[mine.len()..]),
                0 => Err("What `find` says is not in the project. Read that part again: it is written the \
                          builder's way, which may differ from yours"
                    .to_string()),
                count => Err(format!("What `find` says is there {count} times. Take more of what is around it")),
            }
        }
        (Some(at), None) => {
            let mut root = tree::parse(text).map_err(|trouble| trouble.text)?;
            let new = match (&change.yaml, change.how) {
                (_, How::Remove) => Node::nothing(),
                (Some(yaml), _) => {
                    tree::parse(yaml).map_err(|trouble| format!("line {} of `yaml`: {}", trouble.line, trouble.text))?
                }
                (None, _) => return Err(format!("`{at}` needs `yaml`, or `how: remove`")),
            };
            let at = at.trim().trim_matches('/');
            if at.is_empty() || at == "builder" || at.starts_with("builder/") {
                return Err("`at` names a part, as in `design`, `types/Order`, `pages/Orders` or `flows/Add`".to_string());
            }
            put(&mut root, at, change.how, new)?;
            Ok(tree::write(&root))
        }
        _ => Err("A change has either `at`, or `find` with `replace`".to_string()),
    }
}

/// One part as text.
pub fn part(text: &str, at: &str) -> Result<String, String> {
    let mut root = tree::parse(text).map_err(|trouble| trouble.text)?;
    let (path, widget) = split(at);
    let node = find(&mut root, path, false)?;
    let node = match widget {
        Some(name) => {
            let missing = no_widget(node, name);
            let (list, at) = named(node, name).ok_or(missing)?;
            list.swap_remove(at)
        }
        None => node.clone(),
    };
    Ok(match &node.kind {
        Kind::Map(_) => tree::write(&node),
        _ => tree::write(&Node::map().with(path.rsplit('/').next().unwrap_or(path), node)),
    })
}

/// The parts that are new, different or gone, by name.
pub fn differing(before: &str, after: &str) -> Vec<String> {
    let parts = |text: &str| -> Vec<(String, String)> {
        let root = tree::parse(readable(text)).unwrap_or_else(|_| Node::map());
        let mut all = Vec::new();
        for entry in root.entries() {
            match entry.key.as_str() {
                group @ ("types" | "pages" | "flows") => {
                    let inside = entry.value.entries().iter();
                    all.extend(inside.map(|it| (format!("{group}/{}", it.key), text_of(&it.value))));
                }
                key => all.push((key.to_string(), text_of(&entry.value))),
            }
        }
        all
    };
    fn text_of(node: &Node) -> String {
        tree::write(&Node::map().with("it", node.clone()))
    }
    let (before, after) = (parts(before), parts(after));
    let new = after.iter().filter(|part| !before.contains(part)).map(|(name, _)| name.clone());
    let gone = before.iter().filter(|(name, _)| after.iter().all(|(other, _)| other != name));
    new.chain(gone.map(|(name, _)| format!("{name} is gone"))).collect()
}

/// A path, and the widget it ends with.
fn split(at: &str) -> (&str, Option<&str>) {
    let at = at.trim().trim_matches('/');
    at.split_once("/#").map_or((at, None), |(path, name)| (path, Some(name)))
}

fn known(node: &Node) -> String {
    let names: Vec<&str> = node.entries().iter().map(|entry| entry.key.as_str()).filter(|key| *key != "builder").collect();
    match names.is_empty() {
        true => "It has no parts".to_string(),
        false => format!("There are: {}", names.join(", ")),
    }
}

/// Goes down a path. A name may have a `/` in it, so the longest that fits is
/// taken. With `make`, the last one can be new.
fn find<'n>(node: &'n mut Node, path: &str, make: bool) -> Result<&'n mut Node, String> {
    if path.is_empty() {
        return Ok(node);
    }
    let fits = |key: &str| path == key || path.strip_prefix(key).is_some_and(|rest| rest.starts_with('/'));
    let found = node.entries().iter().map(|entry| entry.key.clone()).filter(|key| fits(key)).max_by_key(String::len);
    let (key, rest) = match found {
        Some(key) => {
            let rest = path[key.len()..].trim_start_matches('/').to_string();
            (key, rest)
        }
        None => {
            // These need not be there.
            let group = path.split_once('/').filter(|(group, _)| ["types", "flows", "pages", "state"].contains(group));
            let (key, rest) = group.unwrap_or((path, ""));
            let is_new = make && (group.is_some() || !path.contains('/'));
            if !is_new {
                let word = path.split('/').next().unwrap_or(path);
                let near = closest(path, node.entries().iter().map(|entry| entry.key.as_str()))
                    .or_else(|| closest(word, node.entries().iter().map(|entry| entry.key.as_str())));
                let near = near.map(|near| format!("Did you mean `{near}`? ")).unwrap_or_default();
                return Err(format!("There is no `{path}` there. {near}{}", known(node)));
            }
            if node.is_empty() {
                node.kind = Kind::Map(Vec::new());
            }
            // What the builder keeps stays last.
            if let Kind::Map(entries) = &mut node.kind {
                let end = entries.iter().position(|entry| entry.key == "builder").unwrap_or(entries.len());
                entries.insert(end, Entry { key: key.to_string(), line: 0, value: Node::nothing() });
            }
            (key.to_string(), rest.to_string())
        }
    };
    let what = node.kind.what();
    let Kind::Map(entries) = &mut node.kind else {
        return Err(format!("`{path}` cannot be inside {what}"));
    };
    let entry = entries.iter_mut().find(|entry| entry.key == key).expect("found or made above");
    find(&mut entry.value, &rest, make)
}

fn children(node: &Node) -> &[Node] {
    match node.get("children").map(|node| &node.kind) {
        Some(Kind::List(children)) => children,
        _ => &[],
    }
}

fn children_mut(node: &mut Node) -> Option<&mut Vec<Node>> {
    let Kind::Map(entries) = &mut node.kind else { return None };
    match &mut entries.iter_mut().find(|entry| entry.key == "children")?.value.kind {
        Kind::List(children) => Some(children),
        _ => None,
    }
}

fn is_named(node: &Node, name: &str) -> bool {
    let is = node.get("name").and_then(Node::as_text);
    is.is_some_and(|is| to_snake_case(is) == to_snake_case(name))
}

/// The list a widget is in, and its place there.
fn named<'n>(node: &'n mut Node, name: &str) -> Option<(&'n mut Vec<Node>, usize)> {
    if !holds(node, name) {
        return None;
    }
    let inside = match node.get("layout").is_some() {
        true => find(node, "layout", false).ok()?,
        false => node,
    };
    let list = children_mut(inside)?;
    match list.iter().position(|child| is_named(child, name)) {
        Some(at) => Some((list, at)),
        None => {
            let at = list.iter().position(|child| holds(child, name))?;
            named(&mut list[at], name)
        }
    }
}

fn holds(node: &Node, name: &str) -> bool {
    let inside = node.get("layout").unwrap_or(node);
    children(inside).iter().any(|child| is_named(child, name) || holds(child, name))
}

fn no_widget(node: &Node, name: &str) -> String {
    fn names<'n>(node: &'n Node, into: &mut Vec<&'n str>) {
        for child in children(node.get("layout").unwrap_or(node)) {
            into.extend(child.get("name").and_then(Node::as_text));
            names(child, into);
        }
    }
    let mut all = Vec::new();
    names(node, &mut all);
    let all = if all.is_empty() { "None in it has a name".to_string() } else { format!("There are: {}", all.join(", ")) };
    format!("There is no widget named `{name}` there. {all}")
}

fn put(root: &mut Node, at: &str, how: How, new: Node) -> Result<(), String> {
    let (path, widget) = split(at);
    let Some(name) = widget else {
        return match how {
            How::Put => {
                find(root, path, true)?.kind = new.kind;
                Ok(())
            }
            How::Remove => {
                find(root, path, false)?;
                remove(root, path)
            }
            How::Into => {
                let node = find(root, path, false)?;
                let node = match node.get("layout").is_some() {
                    true => find(node, "layout", false)?,
                    false => node,
                };
                into(node, widgets(new)?);
                Ok(())
            }
            How::Before | How::After => Err(format!("`how: before` and `after` are about a widget, as in `{at}/#save`")),
        };
    };
    let node = find(root, path, false)?;
    let missing = no_widget(node, name);
    let (list, at) = named(node, name).ok_or(missing)?;
    match how {
        How::Remove => {
            list.remove(at);
        }
        How::Put => {
            list.splice(at..=at, widgets(new)?);
        }
        How::Before => {
            list.splice(at..at, widgets(new)?);
        }
        How::After => {
            list.splice(at + 1..at + 1, widgets(new)?);
        }
        How::Into => into(&mut list[at], widgets(new)?),
    }
    Ok(())
}

/// Takes out what [`find`] finds.
fn remove(node: &mut Node, path: &str) -> Result<(), String> {
    let Kind::Map(entries) = &mut node.kind else { return Ok(()) };
    if let Some(at) = entries.iter().position(|entry| entry.key == path) {
        entries.remove(at);
        return Ok(());
    }
    let fits = |key: &str| path.strip_prefix(key).is_some_and(|rest| rest.starts_with('/'));
    let next = entries.iter_mut().filter(|entry| fits(&entry.key)).max_by_key(|entry| entry.key.len());
    match next {
        Some(entry) => {
            let rest = path[entry.key.len() + 1..].to_string();
            remove(&mut entry.value, &rest)
        }
        None => Err(format!("There is no `{path}`")),
    }
}

/// One widget or a list of them.
fn widgets(new: Node) -> Result<Vec<Node>, String> {
    match new.kind {
        Kind::List(all) => Ok(all),
        Kind::Map(_) => Ok(vec![new]),
        // `rule`, without anything about it.
        Kind::Text(..) => Ok(vec![new]),
        Kind::Nothing => Err("`yaml` has no widget in it".to_string()),
    }
}

/// Puts widgets inside another. A box has room for one, so they go into the
/// column or row that it has or gets.
fn into(node: &mut Node, new: Vec<Node>) {
    let kind = |node: &Node| node.entries().first().map(|entry| entry.key.clone()).or(node.as_text().map(str::to_string));
    let holds_one = |node: &Node| matches!(kind(node).as_deref(), Some("container" | "scrollable" | "mouse_area" | "collapsible"));
    let holds_many = |node: &Node| matches!(kind(node).as_deref(), Some("column" | "row" | "stack" | "grid"));
    if !matches!(node.kind, Kind::Map(_)) {
        // `- column`, or a layout with nothing in it.
        let word = kind(node).filter(|word| !word.is_empty()).unwrap_or("container".to_string());
        node.kind = Node::map().with(word, Node::nothing()).kind;
    }
    if children_mut(node).is_none() {
        if let Kind::Map(entries) = &mut node.kind {
            entries.retain(|entry| entry.key != "children");
        }
        node.put("children", Node::list(Vec::new()));
    }
    let one = holds_one(node);
    let list = children_mut(node).expect("made above");
    if !one {
        return list.extend(new);
    }
    if let [only] = &mut list[..] && (holds_many(only) || holds_one(only)) {
        return into(only, new);
    }
    let all: Vec<Node> = list.drain(..).chain(new).collect();
    list.push(Node::map().with("column", Node::nothing()).with("children", Node::list(all)));
}

/// What is wrong, by where it is, for whoever does not see the numbers of the
/// lines.
pub fn placed(text: &str, trouble: &Trouble) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let Some(there) = trouble.line.checked_sub(1).and_then(|at| lines.get(at)) else {
        return trouble.text.clone();
    };
    let above = |indent: usize| {
        let deep = |line: &&&str| line.len() - line.trim_start().len() == indent && !line.trim().is_empty() && !line.starts_with('#');
        lines[..trouble.line].iter().rev().find(deep).map(|line| line.trim().split(':').next().unwrap_or_default())
    };
    let part = match (above(0), above(2)) {
        (Some(part @ ("pages" | "flows" | "types")), Some(name)) => format!("{part}/{}", name.trim_matches('"')),
        (Some(part), _) => part.to_string(),
        _ => String::new(),
    };
    format!("in {part}, at `{}`: {}", there.trim(), trouble.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> String {
        include_str!("sample.adui").replace("\r\n", "\n")
    }

    fn changed(text: &str, changes: serde_json::Value) -> Result<String, String> {
        let changes: Vec<Change> = serde_json::from_value(changes).unwrap();
        let text = apply(text, &changes)?;
        super::super::read(&text).map_err(|troubles| {
            troubles.iter().map(|trouble| placed(&text, trouble)).collect::<Vec<_>>().join("\n")
        })?;
        Ok(text)
    }

    #[test]
    fn parts_are_put_in_by_name() {
        let text = changed(
            &sample(),
            json!([
                { "at": "design", "yaml": "Moonveil" },
                { "at": "types/Person", "yaml": "fields: { name: String }" },
                { "at": "pages/More", "yaml": "layout: { container: , role: page }" },
                { "at": "pages/More/state/count", "yaml": "i64" },
                { "at": "pages/More", "how": "into", "yaml": "- text: One\n- button: Two\n  name: two" },
                { "at": "pages/More/#two", "how": "before", "yaml": "text: Between" },
                { "at": "pages/More/#two", "how": "after", "yaml": "container:\nname: box" },
                { "at": "pages/More/#box", "how": "into", "yaml": "text: Inside" },
                { "find": "text: Between", "replace": "text: In between" },
                { "at": "flows/Count", "yaml": "page: More\nwhen: two.on_press\ndo: [ { set: { count: =self.count + 1 } } ]" },
            ]),
        )
        .unwrap();
        let read = super::super::read(&text).unwrap();
        assert_eq!(read.data.design.unwrap().system.to_string(), "Moonveil");
        assert!(read.data.flows.iter().any(|flow| flow.name == "Count"));
        let page = part(&text, "pages/More").unwrap();
        let order = ["One", "In between", "Two", "box", "Inside"].map(|word| page.find(word).unwrap());
        assert!(order.is_sorted(), "{page}");
        assert!(part(&text, "pages/More/#box").unwrap().starts_with("container:"), "{page}");

        let text = changed(&text, json!([
            { "at": "flows/Count", "how": "remove" },
            { "at": "pages/More/#two", "how": "remove" },
            { "at": "pages/More/state/count", "how": "remove" },
        ]))
        .unwrap();
        assert!(!text.contains("Count:") && !text.contains("name: two") && !text.contains("count: i64"), "{text}");
    }

    #[test]
    fn what_does_not_fit_says_what_there_is() {
        for (change, says) in [
            (json!({ "at": "pages/Hepl/layout", "yaml": "column" }), "There is no"),
            (json!({ "at": "pages/Help/#nothing", "how": "remove" }), "no widget named `nothing`"),
            (json!({ "at": "pagse/Help", "yaml": "layout: column" }), "Did you mean"),
            (json!({ "at": "builder/ids", "yaml": "x" }), "`at` names a part"),
            (json!({ "find": "not to be found", "replace": "" }), "not in the project"),
            (json!({ "find": "text", "replace": "" }), "times"),
            (json!({ "at": "pages/Help" }), "needs `yaml`"),
            (json!({ "at": "pages/Help/layout", "yaml": "column: [" }), "of `yaml`: This is not YAML"),
            (json!({ "at": "pages/Help/layout", "yaml": "buton: Go" }), "in pages/Help, at `layout: { buton: Go }`"),
        ] {
            let problem = changed(&sample(), json!([change])).unwrap_err();
            assert!(problem.contains(says), "{change}: {problem}");
        }
    }
}
