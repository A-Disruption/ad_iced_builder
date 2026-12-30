//! YAML as a tree that knows its lines.
//!
//! Every value is text here. What it means depends on where it stands, so
//! `no` is an answer to one setting and a word in the next.

use saphyr_parser::{Event, Parser, ScalarStyle};
use std::fmt::Write as _;

/// Something wrong with a file, and where.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Trouble {
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub line: usize,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Nothing,
    /// Whether it was in quotes, which is how a text that looks like a number
    /// says that it is one.
    Text(String, bool),
    List(Vec<Node>),
    Map(Vec<Entry>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: String,
    pub line: usize,
    pub value: Node,
}

impl Kind {
    pub fn what(&self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Text(..) => "a text",
            Self::List(_) => "a list",
            Self::Map(_) => "a group of settings",
        }
    }
}

impl From<Kind> for Node {
    fn from(kind: Kind) -> Self {
        Self { line: 0, kind }
    }
}

impl Node {
    pub fn nothing() -> Self {
        Kind::Nothing.into()
    }

    /// A word that needs no quotes for what it means, like a number.
    pub fn plain(text: impl ToString) -> Self {
        Kind::Text(text.to_string(), false).into()
    }

    /// A text, in quotes if it could be taken for something else.
    pub fn text(text: impl ToString) -> Self {
        Kind::Text(text.to_string(), true).into()
    }

    pub fn list(items: Vec<Node>) -> Self {
        Kind::List(items).into()
    }

    pub fn map() -> Self {
        Kind::Map(Vec::new()).into()
    }

    pub fn with(mut self, key: impl Into<String>, value: Node) -> Self {
        self.put(key, value);
        self
    }

    /// Adds to a map.
    pub fn put(&mut self, key: impl Into<String>, value: Node) {
        if let Kind::Map(entries) = &mut self.kind {
            entries.push(Entry { key: key.into(), line: 0, value });
        }
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        self.entries().iter().find(|entry| entry.key == key).map(|entry| &entry.value)
    }

    pub fn entries(&self) -> &[Entry] {
        match &self.kind {
            Kind::Map(entries) => entries,
            _ => &[],
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.kind {
            Kind::Text(text, _) => Some(text),
            Kind::Nothing => Some(""),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        match &self.kind {
            Kind::Nothing => true,
            Kind::Text(..) => false,
            Kind::List(items) => items.is_empty(),
            Kind::Map(entries) => entries.is_empty(),
        }
    }
}

// ─── Reading ─────────────────────────────────────────────────────────────────

pub fn parse(text: &str) -> Result<Node, Trouble> {
    let mut events = Parser::new_from_str(text.trim_start_matches('\u{feff}'));
    let mut next = || loop {
        match events.next() {
            None => return Ok(None),
            Some(Ok((Event::StreamStart | Event::DocumentStart(_) | Event::Nothing, _))) => {}
            Some(Ok((event, span))) => return Ok(Some((event, span.start.line()))),
            Some(Err(error)) => {
                let line = error.marker().line();
                return Err(Trouble { line, text: explained(text, line, error.info()) });
            }
        }
    };
    let root = match next()? {
        Some((event, line)) => node(event, line, &mut next)?,
        None => Node::nothing(),
    };
    Ok(root)
}

/// What the parser says, and what is behind it most of the time.
fn explained(text: &str, line: usize, said: &str) -> String {
    let there = text.lines().nth(line.saturating_sub(1)).unwrap_or_default();
    let hint = if said.contains("mapping values are not allowed") || there.matches(": ").count() > 1 {
        ". A text with \": \" in it has to be in quotes"
    } else if there.contains('\t') {
        ". Lines are indented with spaces, not with tabs"
    } else if there.contains(['\'', '"', '{', '[']) {
        ". A text that begins with a quote, { or [ has to be in quotes as a whole"
    } else {
        ""
    };
    format!("This is not YAML: {said}{hint}")
}

fn node<'t>(
    event: Event<'t>,
    line: usize,
    next: &mut impl FnMut() -> Result<Option<(Event<'t>, usize)>, Trouble>,
) -> Result<Node, Trouble> {
    let cut = |line| Trouble { line, text: "The file ends too early".to_string() };
    let kind = match event {
        Event::Scalar(text, ScalarStyle::Plain, ..) if ["", "~", "null"].contains(&&*text) => {
            Kind::Nothing
        }
        Event::Scalar(text, style, ..) => {
            Kind::Text(text.into_owned(), style != ScalarStyle::Plain)
        }
        Event::SequenceStart(..) => {
            let mut items = Vec::new();
            loop {
                match next()?.ok_or_else(|| cut(line))? {
                    (Event::SequenceEnd, _) => break Kind::List(items),
                    (event, line) => items.push(node(event, line, next)?),
                }
            }
        }
        Event::MappingStart(..) => {
            let mut entries: Vec<Entry> = Vec::new();
            loop {
                let (event, line) = match next()?.ok_or_else(|| cut(line))? {
                    (Event::MappingEnd, _) => break Kind::Map(entries),
                    other => other,
                };
                let Kind::Text(key, _) = node(event, line, next)?.kind else {
                    let text = "A name was expected here. A text that begins with { has to be in quotes";
                    return Err(Trouble { line, text: text.to_string() });
                };
                if entries.iter().any(|entry| entry.key == key) {
                    return Err(Trouble { line, text: format!("`{key}` is here twice") });
                }
                let (event, at) = next()?.ok_or_else(|| cut(line))?;
                entries.push(Entry { key, line, value: node(event, at, next)? });
            }
        }
        Event::Alias(_) => {
            let text = "A text that begins with * has to be in quotes".to_string();
            return Err(Trouble { line, text });
        }
        // An empty file.
        _ => Kind::Nothing,
    };
    Ok(Node { line, kind })
}

// ─── Writing ─────────────────────────────────────────────────────────────────

/// How long a line may be for a group to stay on it.
const WIDTH: usize = 90;

pub fn write(root: &Node) -> String {
    let mut out = String::new();
    for (at, entry) in root.entries().iter().enumerate() {
        // The parts of a file, and what is in the longer ones, stand apart.
        if at > 0 {
            out.push('\n');
        }
        write_entry(&mut out, entry, 0, "", ["pages", "flows", "types"].contains(&&*entry.key));
    }
    out
}

fn write_entry(out: &mut String, entry: &Entry, depth: usize, lead: &str, apart: bool) {
    let pad = "  ".repeat(depth);
    let key = scalar(&entry.key, true, false);
    let _ = write!(out, "{}{key}:", if lead.is_empty() { &pad } else { lead });
    match &entry.value.kind {
        Kind::Nothing => out.push('\n'),
        Kind::Text(text, quoted) => match block(text, depth + 1) {
            Some(block) => {
                let _ = writeln!(out, " {block}");
            }
            None => {
                let _ = writeln!(out, " {}", scalar(text, *quoted, false));
            }
        },
        _ => {
            if let Some(line) = on_a_line(&entry.value, WIDTH.saturating_sub(pad.len() + key.len())) {
                let _ = writeln!(out, " {line}");
                return;
            }
            out.push('\n');
            match &entry.value.kind {
                Kind::Map(entries) => {
                    for (at, entry) in entries.iter().enumerate() {
                        if apart && at > 0 {
                            out.push('\n');
                        }
                        write_entry(out, entry, depth + 1, "", false);
                    }
                }
                Kind::List(items) => {
                    items.iter().for_each(|item| write_item(out, item, depth + 1));
                }
                _ => {}
            }
        }
    }
}

fn write_item(out: &mut String, item: &Node, depth: usize) {
    let pad = "  ".repeat(depth);
    match &item.kind {
        Kind::Map(entries) if !entries.is_empty() => {
            for (at, entry) in entries.iter().enumerate() {
                let lead = if at == 0 { format!("{pad}- ") } else { String::new() };
                write_entry(out, entry, depth + 1, &lead, false);
            }
        }
        Kind::Text(text, quoted) => {
            let text = block(text, depth + 1).unwrap_or_else(|| scalar(text, *quoted, false));
            let _ = writeln!(out, "{pad}- {text}");
        }
        Kind::List(items) if !items.is_empty() && on_a_line(item, WIDTH).is_none() => {
            let _ = writeln!(out, "{pad}-");
            items.iter().for_each(|item| write_item(out, item, depth + 1));
        }
        _ => {
            let _ = writeln!(out, "{pad}- {}", on_a_line(item, usize::MAX).unwrap_or_default());
        }
    }
}

/// A small group as it is on one line.
fn on_a_line(node: &Node, room: usize) -> Option<String> {
    let line = match &node.kind {
        Kind::Nothing => "~".to_string(),
        Kind::Text(text, quoted) => scalar(text, *quoted, true),
        Kind::List(items) if room == usize::MAX || items.iter().all(|item| item.entries().is_empty()) => {
            let items: Option<Vec<_>> = items.iter().map(|item| on_a_line(item, room)).collect();
            format!("[{}]", items?.join(", "))
        }
        Kind::Map(entries) if entries.is_empty() => "{}".to_string(),
        Kind::Map(entries) if entries.len() <= 4 || room == usize::MAX => {
            let entries: Option<Vec<_>> = entries
                .iter()
                .map(|entry| {
                    // Only words and lists of words, or it is hard to read.
                    let deep = matches!(entry.value.kind, Kind::Map(_) | Kind::List(_));
                    if deep && room != usize::MAX && !entry.value.is_empty() {
                        return None;
                    }
                    let value = on_a_line(&entry.value, room)?;
                    Some(format!("{}: {value}", scalar(&entry.key, true, true)))
                })
                .collect();
            format!("{{ {} }}", entries?.join(", "))
        }
        _ => return None,
    };
    (line.chars().count() <= room).then_some(line)
}

/// A text of several lines, as it is.
fn block(text: &str, depth: usize) -> Option<String> {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let fits = body.contains('\n')
        && !body.starts_with([' ', '\n'])
        && !body.ends_with('\n')
        && !text.chars().any(|c| c.is_control() && c != '\n')
        && !text.contains(['\u{85}', '\u{2028}', '\u{2029}', '\u{feff}'])
        && body.lines().all(|line| line.is_empty() || !line.trim().is_empty());
    if !fits {
        return None;
    }
    let pad = "  ".repeat(depth);
    let mut out = if text.ends_with('\n') { "|".to_string() } else { "|-".to_string() };
    for line in body.split('\n') {
        match line {
            "" => out.push('\n'),
            line => {
                let _ = write!(out, "\n{pad}{line}");
            }
        }
    }
    Some(out)
}

/// Whether a word without quotes would be read as a number, a yes or a no.
pub fn is_literal(text: &str) -> bool {
    text.parse::<f64>().is_ok() || ["true", "false", "null", "none", "~", "yes", "no"].contains(&&*text.to_lowercase())
}

fn scalar(text: &str, quoted: bool, inline: bool) -> String {
    let begins = |c: char| c.is_alphanumeric() || "=(./_$\\<+".contains(c);
    let plain = text.chars().next().is_some_and(begins)
        && !text.ends_with([' ', ':'])
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.chars().any(|c| c.is_control() || "\u{85}\u{2028}\u{2029}\u{feff}".contains(c))
        && !(inline && text.contains([',', '[', ']', '{', '}', '"', ':']))
        && !["null", "~"].contains(&text)
        && !(quoted && is_literal(text));
    if plain {
        return text.to_string();
    }
    let printed = !text.chars().any(|c| c.is_control() || "\u{85}\u{2028}\u{2029}\u{feff}".contains(c));
    if printed && text.contains(['"', '\\']) {
        return format!("'{}'", text.replace('\'', "''"));
    }
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() || "\u{85}\u{2028}\u{2029}\u{feff}".contains(c) => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The word that was most likely meant.
pub fn closest<'w>(word: &str, words: impl IntoIterator<Item = &'w str>) -> Option<&'w str> {
    let norm = |text: &str| text.to_lowercase().replace([' ', '-', '_'], "");
    let word = norm(word);
    words
        .into_iter()
        .map(|other| {
            let norm = norm(other);
            let near = distance(&word, &norm);
            let inside = word.len() > 3 && (norm.contains(&word) || word.contains(&norm) && norm.len() > 3);
            (if inside { near.min(2) } else { near }, other)
        })
        .filter(|(far, other)| *far <= 2.min(other.chars().count() / 2).max(1))
        .min_by_key(|(far, _)| *far)
        .map(|(_, other)| other)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, a) in a.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, b) in b.iter().enumerate() {
            let cost = before + usize::from(a != *b);
            before = row[j + 1];
            row[j + 1] = cost.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_come_back_as_they_were() {
        let texts = [
            "", " ", "a", "no", "12", "1e5", "null", "~", "a: b", "a #b", "#a", "- a", "-4", "'a", "\"a\"",
            "a\\b", "=a.b()", "{a}", "[a", "a, b", "a\nb", "a\nb\n", "a\n\nb", "\na", " a\nb", "a\n b", "a\n \nb",
            "a\tb", "a\r\nb", "ä ö €", "a\u{2028}b", "*a", "&a", "!a", "%a", "@a", "`a", "?", "a:", ": a", "|", ">",
            "say \"it's\" \\", "a\n\n", "\u{7}", "---", "...", "=", "x \u{feff}y",
        ];
        for text in texts {
            for node in [
                Node::map().with("k", Node::text(text)),
                Node::map().with("k", Node::list(vec![Node::text(text), Node::text("z")])),
                Node::map().with("k", Node::map().with(text, Node::text(text))),
                Node::map().with("k", Node::list(vec![Node::map().with("a", Node::text(text)).with("b", Node::text(text))])),
            ] {
                let written = write(&node);
                let read = parse(&written).unwrap_or_else(|error| panic!("{text:?}: {error:?}\n{written}"));
                fn same(a: &Node, b: &Node) -> bool {
                    match (&a.kind, &b.kind) {
                        (Kind::Text(a, _), Kind::Text(b, _)) => a == b,
                        (Kind::List(a), Kind::List(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
                        (Kind::Map(a), Kind::Map(b)) => {
                            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.key == b.key && same(&a.value, &b.value))
                        }
                        (a, b) => a == b,
                    }
                }
                assert!(same(&node, &read), "{text:?}\n{written}\n{read:?}");
            }
        }
    }

    #[test]
    fn what_is_wrong_says_where() {
        let trouble = |text: &str| parse(text).unwrap_err();
        let colon = trouble("a:\n  b: Total: 5\n");
        assert_eq!(colon.line, 2);
        assert!(colon.text.contains("quotes"), "{colon:?}");
        assert_eq!(trouble("a: 1\nb: 2\na: 3\n"), Trouble { line: 3, text: "`a` is here twice".into() });
        assert_eq!(parse("").unwrap().kind, Kind::Nothing);
        assert_eq!(closest("colour", ["color", "width"]), Some("color"));
        assert_eq!(closest("xyz", ["color", "width"]), None);
    }
}
