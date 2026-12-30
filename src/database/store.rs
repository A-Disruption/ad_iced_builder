//! Keeps lists of the application's state in a SQLite file.
//!
//! The lists are what the application works with. The file is only used to
//! fill them at the start and to keep what changed, and only by one thread,
//! so nothing on screen ever waits for the disk. What is asked of the thread
//! is done in the order it was asked.

#![allow(dead_code)]

use iced::Task;
use iced::futures::channel::oneshot;
use rusqlite::functions::{Aggregate, Context, FunctionFlags};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};
use serde_json::Map;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc;

/// Something to be done to the file, with the values for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub sql: String,
    pub values: Vec<Option<String>>,
}

thread_local! {
    /// What changed since the last time it was sent off.
    static CHANGES: RefCell<Vec<Change>> = const { RefCell::new(Vec::new()) };
}

/// Notes a change. It reaches the file with [`changes`].
pub fn change(sql: &str, values: Vec<Option<String>>) {
    CHANGES.with_borrow_mut(|all| all.push(Change { sql: sql.to_string(), values }));
}

/// Takes what changed.
pub fn changes() -> Vec<Change> {
    CHANGES.take()
}

thread_local! {
    /// What stands for the rows that something links to, by table and key.
    static NAMES: RefCell<BTreeMap<String, BTreeMap<String, String>>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// Notes what stands for a row.
pub fn name(table: &str, key: String, shown: String) {
    NAMES.with_borrow_mut(|all| all.entry(table.to_string()).or_default().insert(key, shown));
}

pub fn unname(table: &str, key: &str) {
    NAMES.with_borrow_mut(|all| all.get_mut(table).map(|names| names.remove(key)));
}

/// Forgets the names of all rows of a table.
pub fn forget(table: &str) {
    NAMES.with_borrow_mut(|all| all.remove(table));
}

pub fn has_name(table: &str, key: &str) -> bool {
    NAMES.with_borrow(|all| all.get(table).is_some_and(|names| names.contains_key(key)))
}

/// What stands for the row with this key. A link that nobody has chosen yet
/// has none.
pub fn name_of(table: &str, key: &str) -> String {
    let is_blank = key.chars().all(|c| c == '0' || c == '-');
    NAMES.with_borrow(|all| match all.get(table).and_then(|names| names.get(key)) {
        Some(name) => name.clone(),
        None if is_blank => String::new(),
        None => "(missing)".to_string(),
    })
}

/// The keys of the rows there are to link to, sorted by what stands for them.
pub fn keys(table: &str) -> Vec<String> {
    NAMES.with_borrow(|all| {
        let mut rows: Vec<_> = all.get(table).into_iter().flatten().collect();
        rows.sort_by_cached_key(|(key, name)| (name.to_lowercase(), (*key).clone()));
        rows.into_iter().map(|(key, _)| key.clone()).collect()
    })
}

/// One row of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct Row(pub Vec<Option<String>>);

impl Row {
    pub fn text(&self, at: usize) -> String {
        self.0.get(at).cloned().flatten().unwrap_or_default()
    }

    pub fn is_empty(&self, at: usize) -> bool {
        self.0.get(at).is_none_or(Option::is_none)
    }
}

/// A value with others inside it, for one cell. Each has a name that says
/// where it belongs, as in `value.address.street`.
#[derive(Debug, Clone, Default)]
pub struct Packed(Map<String, serde_json::Value>);

impl Packed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read(text: String) -> Self {
        Self(serde_json::from_str(&text).unwrap_or_default())
    }

    pub fn put(&mut self, name: &str, value: String) {
        self.0.insert(name.to_string(), value.into());
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn get(&self, name: &str) -> String {
        self.0.get(name).and_then(|value| value.as_str()).unwrap_or_default().to_string()
    }

    pub fn text(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }
}

type Job = Box<dyn FnOnce(&mut Db) + Send>;

/// The thread that has the file.
#[derive(Debug, Clone)]
pub struct Worker(mpsc::Sender<Job>);

impl Worker {
    pub fn start() -> Self {
        let (sender, jobs) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            let mut db = Db::default();
            for job in jobs {
                job(&mut db);
            }
        });
        Self(sender)
    }

    /// Has the thread do something, and says how that went once it is done.
    /// The thread knows about it at once, whenever the task is run.
    pub fn ask<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Db) -> Result<T, String> + Send + 'static,
    ) -> Task<Result<T, String>> {
        let (done, answer) = oneshot::channel();
        let sent = self.0.send(Box::new(move |db| {
            let _ = done.send(job(db));
        }));
        Task::future(async move {
            match sent {
                Ok(()) => answer.await.unwrap_or_else(|_| Err("The database stopped".to_string())),
                Err(_) => Err("The database stopped".to_string()),
            }
        })
    }

    /// Waits until everything asked so far is done, for when the application
    /// closes.
    pub fn wait(&self) {
        let (done, answer) = mpsc::channel();
        let sent = self.0.send(Box::new(move |_| {
            let _ = done.send(());
        }));
        if sent.is_ok() {
            let _ = answer.recv();
        }
    }
}

/// The file, once it is open.
#[derive(Default)]
pub struct Db {
    connection: Option<Connection>,
    /// Why it is not, if somebody tried.
    problem: Option<String>,
}

impl Db {
    /// Opens the file, and makes it if there is none. Without a path the
    /// tables are only there while the application runs.
    pub fn open(&mut self, path: Option<&Path>) -> Result<(), String> {
        self.close();
        let opened = self.try_open(path);
        self.problem = opened.clone().err();
        opened
    }

    fn try_open(&mut self, path: Option<&Path>) -> Result<(), String> {
        let connection = match path {
            Some(path) => {
                if let Some(folder) = path.parent() {
                    std::fs::create_dir_all(folder)
                        .map_err(|error| format!("Cannot make {}: {error}", folder.display()))?;
                }
                Connection::open(path)
            }
            None => Connection::open_in_memory(),
        };
        let connection = connection.map_err(said)?;
        connection.busy_timeout(std::time::Duration::from_secs(5)).map_err(said)?;
        // A save takes a tenth of a millisecond this way. A power cut can cost
        // the last few, but never the file.
        connection
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(said)?;
        add_functions(&connection).map_err(said)?;
        self.connection = Some(connection);
        Ok(())
    }

    pub fn close(&mut self) {
        self.connection = None;
        self.problem = None;
    }

    /// Closes the file for good, for a reason.
    pub fn give_up(&mut self, problem: String) {
        self.connection = None;
        self.problem = Some(problem);
    }

    pub fn is_open(&self) -> bool {
        self.connection.is_some()
    }

    pub fn connection(&mut self) -> Result<&mut Connection, String> {
        let problem = || self.problem.clone().unwrap_or("The database is not open".to_string());
        self.connection.as_mut().ok_or_else(problem)
    }

    /// Brings the tables up to date. The file knows how many of the updates
    /// it has had. A new one gets the rows to start with, which are never
    /// added again. All of it is done, or nothing.
    pub fn update(&mut self, updates: &[&str], starting: &str) -> Result<(), String> {
        let connection = self.connection()?;
        let had: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(said)?;
        if had as usize > updates.len() {
            return Err("The database was made by a newer version of this application".to_string());
        }
        if had as usize == updates.len() {
            return Ok(());
        }
        let step = connection.transaction().map_err(said)?;
        for update in updates.iter().skip(had as usize) {
            step.execute_batch(update).map_err(said)?;
        }
        if had == 0 && !starting.is_empty() {
            // The SQL for a row of each table, and the rows.
            let tables: Vec<(String, Vec<Vec<Option<String>>>)> = serde_json::from_str(starting)
                .map_err(|error| format!("The rows to start with cannot be read: {error}"))?;
            for (sql, rows) in tables {
                let mut statement = step.prepare(&sql).map_err(said)?;
                for row in rows {
                    statement.execute(params_from_iter(&row)).map_err(said)?;
                }
            }
        }
        step.pragma_update(None, "user_version", updates.len() as i64).map_err(said)?;
        step.commit().map_err(said)
    }

    pub fn rows(&mut self, sql: &str) -> Result<Vec<Row>, String> {
        let mut query = self.connection()?.prepare_cached(sql).map_err(said)?;
        let count = query.column_count();
        let rows = query
            .query_map([], |row| {
                (0..count).map(|at| Ok(written(row.get(at)?))).collect::<Result<_, _>>().map(Row)
            })
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)
    }

    /// Saves what changed: all of it, or nothing.
    pub fn save(&mut self, changes: &[Change]) -> Result<(), String> {
        let step = self.connection()?.transaction().map_err(said)?;
        for change in changes {
            let mut statement = step.prepare_cached(&change.sql).map_err(said)?;
            statement.execute(params_from_iter(&change.values)).map_err(said)?;
        }
        step.commit().map_err(said)
    }
}

fn said(error: rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(_, Some(text)) => text,
        error => error.to_string(),
    }
}

/// A cell as text, with nothing for an empty one.
pub fn written(value: Value) -> Option<String> {
    match value {
        Value::Text(text) => Some(text),
        Value::Integer(number) => Some(number.to_string()),
        Value::Real(number) => Some(number.to_string()),
        Value::Null | Value::Blob(_) => None,
    }
}

/// What the updates use to give a column another type or a value inside a
/// cell another name.
fn add_functions(connection: &Connection) -> rusqlite::Result<()> {
    let pure = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    connection.create_scalar_function("read_as", 3, pure, |given| {
        let (kind, instead) = (given.get::<String>(1)?, written(given.get(2)?));
        Ok(written(given.get::<Value>(0)?).and_then(|text| read_as(&text, &kind)).or(instead))
    })?;
    connection.create_scalar_function("as_key", 2, pure, |given| {
        let kind = given.get::<String>(1)?;
        Ok(written(given.get(0)?).map(|key| as_key(&key, &kind)))
    })?;
    connection.create_scalar_function("inside", 3, pure, |given| {
        let (cell, place) = (given.get::<String>(0)?, given.get::<String>(1)?);
        Ok(inside(&cell, &place, given.get(2)?))
    })?;
    connection.create_aggregate_function("pack_list", -1, pure, PackList)?;
    connection.create_scalar_function("rename_inside", 2, pure, |given| {
        let names = given.get::<String>(1)?;
        let text = given.get::<Option<String>>(0)?;
        Ok(text.map(|text| rename_inside(&text, &names)))
    })
}

/// A key as another kind of value. What cannot be read as one still becomes
/// the same one every time, so that whatever has it goes on belonging together.
pub fn as_key(key: &str, kind: &str) -> String {
    if let Some(key) = read_as(key, kind) {
        return key;
    }
    let (mut high, mut low) = (0xcbf2_9ce4_8422_2325_u64, 0x9e37_79b9_7f4a_7c15_u64);
    for byte in key.bytes() {
        high = (high ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        low = (low.rotate_left(5) ^ high).wrapping_mul(0x0000_0100_0000_01b3);
    }
    match kind {
        "whole" => (high >> 34).max(1).to_string(),
        "uuid" => format!(
            "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
            high >> 32,
            (high >> 16) & 0xffff,
            high & 0xfff,
            low >> 52,
            low & 0xffff_ffff_ffff
        ),
        _ => key.to_string(),
    }
}

/// A piece of a packed value: one of the values in it, or with `packed` all
/// that is under that name, as a packed value of its own.
fn inside(cell: &str, place: &str, packed: bool) -> Option<String> {
    let all = Packed::read(cell.to_string());
    if !all.has(place) {
        return None;
    }
    if !packed {
        return Some(all.get(place));
    }
    let its = all.0.into_iter().filter_map(|(name, value)| {
        let rest = name.strip_prefix(place)?;
        (rest.is_empty() || rest.starts_with('.')).then(|| (format!("value{rest}"), value))
    });
    Some(Packed(its.collect()).text())
}

/// Makes the rows of a list one packed value. It is given the names of the
/// columns, with a `*` before those that are packed, and then the cells.
struct PackList;

impl Aggregate<(usize, Packed), String> for PackList {
    fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<(usize, Packed)> {
        Ok((0, Packed::new()))
    }

    fn step(&self, row: &mut Context<'_>, all: &mut (usize, Packed)) -> rusqlite::Result<()> {
        let names = row.get::<String>(0)?;
        let item = format!("value.{}", all.0);
        all.0 += 1;
        all.1.put(&item, String::new());
        for (at, name) in names.split(',').enumerate().take(row.len() - 1) {
            let Some(cell) = written(row.get(at + 1)?) else { continue };
            match name.strip_prefix('*') {
                None => all.1.put(&format!("{item}.{name}"), cell),
                Some(name) => {
                    for (place, value) in Packed::read(cell).0 {
                        let rest = place.strip_prefix("value").unwrap_or_default();
                        all.1.0.insert(format!("{item}.{name}{rest}"), value);
                    }
                }
            }
        }
        Ok(())
    }

    fn finalize(
        &self,
        _: &mut Context<'_>,
        all: Option<(usize, Packed)>,
    ) -> rusqlite::Result<String> {
        let (count, mut all) = all.unwrap_or_default();
        all.put("value", count.to_string());
        Ok(all.text())
    }
}

/// A text as another kind of value, if it can be read as one.
pub fn read_as(text: &str, kind: &str) -> Option<String> {
    let text = text.trim();
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let is_date = |text: &str| {
        let parts: Vec<_> = text.split('-').collect();
        let [year, month, day] = parts[..] else { return false };
        let within = |part: &str, most: u8| {
            part.len() == 2 && digits(part) && (1..=most).contains(&part.parse().unwrap_or(0))
        };
        year.len() == 4 && digits(year) && within(month, 12) && within(day, 31)
    };
    let is_time = |text: &str| {
        let whole = text.split('.').next().unwrap_or_default();
        let parts: Vec<_> = whole.split(':').collect();
        let below = |part: &str, end: u8| {
            part.len() == 2 && digits(part) && part.parse::<u8>().is_ok_and(|n| n < end)
        };
        matches!(parts[..], [h, m, s] if below(h, 24) && below(m, 60) && below(s, 60))
    };
    match kind {
        "text" => Some(text.to_string()),
        "whole" => text
            .parse::<i64>()
            .ok()
            .or_else(|| text.parse::<f64>().ok().filter(|n| n.fract() == 0.0).map(|n| n as i64))
            .map(|n| n.to_string()),
        "real" => text.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| n.to_string()),
        "yes_no" => match text.to_lowercase().as_str() {
            "1" | "true" | "yes" => Some("1".to_string()),
            "0" | "false" | "no" => Some("0".to_string()),
            _ => None,
        },
        "decimal" => {
            let number = text.strip_prefix('-').unwrap_or(text);
            let (whole, part) = number.split_once('.').unwrap_or((number, "0"));
            (digits(whole) && digits(part) && number.len() < 29).then(|| text.to_string())
        }
        "date" => {
            let day = text.split(['T', ' ']).next().unwrap_or_default();
            is_date(day).then(|| day.to_string())
        }
        "date_time" => {
            let (day, time) = text.split_once(['T', ' ']).unwrap_or((text, "00:00:00"));
            (is_date(day) && is_time(time)).then(|| format!("{day}T{time}"))
        }
        "uuid" => {
            let hex = |part: &str| part.bytes().all(|b| b.is_ascii_hexdigit());
            let parts: Vec<_> = text.split('-').collect();
            let fits = parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12]);
            (fits && parts.into_iter().all(hex)).then(|| text.to_lowercase())
        }
        // The names there are to choose from.
        names => {
            let mut names = names.strip_prefix("one of ")?.split(' ');
            names.find(|name| *name == text).map(str::to_string)
        }
    }
}

/// Gives what is inside a cell other names. There is a list of them: the place
/// of a field and its new one, or the place of a value with what it was and is
/// called. A `*` in a place stands for the number of an item in a list.
pub fn rename_inside(text: &str, names: &str) -> String {
    let all = serde_json::from_str::<Map<String, serde_json::Value>>(text);
    let names = serde_json::from_str::<Vec<Vec<String>>>(names);
    let (Ok(all), Ok(names)) = (all, names) else {
        return text.to_string();
    };
    let is_at = |steps: &[&str], place: &str| {
        let place: Vec<_> = place.split('.').collect();
        steps.len() >= place.len()
            && steps.iter().zip(&place).all(|(step, place)| step == place || *place == "*")
    };
    let renamed = all.into_iter().map(|(name, value)| {
        let steps: Vec<_> = name.split('.').collect();
        // The one that is furthest in knows what everything around it is
        // called now.
        let field = names
            .iter()
            .filter(|field| field.len() == 2 && is_at(&steps, &field[0]))
            .max_by_key(|field| field[0].split('.').count());
        let value = names
            .iter()
            .filter(|one| one.len() == 3 && one[0].split('.').count() == steps.len())
            .find(|one| is_at(&steps, &one[0]) && value.as_str() == Some(&one[1]))
            .map_or(value.clone(), |one| one[2].clone().into());
        let name = match field {
            None => name.clone(),
            Some(field) => {
                let new = field[1].split('.').zip(&steps);
                let start = new.map(|(new, step)| if new == "*" { step } else { new });
                let rest = &steps[field[0].split('.').count()..];
                start.chain(rest.iter().copied()).collect::<Vec<_>>().join(".")
            }
        };
        (name, value)
    });
    serde_json::to_string(&renamed.collect::<Map<_, _>>()).unwrap_or_default()
}
