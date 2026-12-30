//! The database the preview works with: a file beside the project, or one in
//! memory until the project has a place of its own.

use super::store::{Change, Db, Row, Worker};
use super::updates::updates;
use super::{Schema, quoted, text_literal};
use iced::Task;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// What says that a file is one of ours: ADUI.
const OURS: i64 = 0x4144_5549;

/// Every thread that may still have something to save.
static WORKERS: Mutex<Vec<Worker>> = Mutex::new(Vec::new());

/// Waits until everything is saved, for when the builder closes.
pub fn finish() {
    for worker in WORKERS.lock().unwrap().drain(..) {
        worker.wait();
    }
}

/// How many rows are shown at a time.
pub const PAGE: usize = 50;

/// Rows a new database starts with, and the tables they were in then.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Starting {
    pub schema: Schema,
    /// By table.
    pub rows: Vec<Vec<Vec<Option<String>>>>,
}

impl Starting {
    /// What puts the rows into their tables.
    pub fn changes(&self) -> Vec<Change> {
        let tables = self.schema.tables.iter().zip(&self.rows);
        tables
            .flat_map(|(table, rows)| {
                let sql = table.insert();
                rows.iter().map(move |row| Change { sql: sql.clone(), values: row.clone() })
            })
            .collect()
    }
}

impl std::fmt::Debug for Starting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Starting({:?})", self.rows.iter().map(Vec::len).collect::<Vec<_>>())
    }
}

/// A piece of one table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub rows: Vec<Row>,
    /// What stands for the rows it links to: by struct, the keys with their
    /// names.
    pub names: Vec<(Uuid, Vec<(String, String)>)>,
    counts: Vec<(Uuid, usize)>,
    /// What the project no longer has.
    pub left: Vec<Left>,
}

/// A table, or a column of one, that the project no longer has but that still
/// has something in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    pub table: String,
    pub column: Option<String>,
    pub count: usize,
}

impl Shown {
    /// How many rows a table has.
    pub fn count(&self, table: Option<Uuid>) -> usize {
        self.counts.iter().find(|(id, _)| Some(*id) == table).map_or(0, |(_, count)| *count)
    }
}

#[derive(Debug)]
pub struct TestDatabase {
    worker: Worker,
    /// The file, which is only made once there is something to keep.
    place: Arc<Mutex<Option<PathBuf>>>,
    starting: Arc<Mutex<Option<Starting>>>,
}

impl Default for TestDatabase {
    fn default() -> Self {
        let worker = Worker::start();
        WORKERS.lock().unwrap().push(worker.clone());
        Self { worker, place: Arc::default(), starting: Arc::default() }
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = self.worker.ask(|db| {
            db.close();
            Ok(())
        });
    }
}

/// The file that goes with a project.
pub fn beside(project: &Path) -> PathBuf {
    project.with_extension("test.db")
}

impl TestDatabase {
    /// Works with the file of a project that was opened.
    pub fn goes_to(&self, project: &Path) {
        let (path, place) = (beside(project), self.place.clone());
        let _ = self.worker.ask(move |db| {
            db.close();
            *place.lock().unwrap() = Some(path);
            Ok(())
        });
    }

    /// Goes on in the file of a project that was saved elsewhere. What was in
    /// that file before is kept under another name.
    pub fn moves_to(&self, project: &Path) -> Task<Result<(), String>> {
        let (path, place) = (beside(project), self.place.clone());
        self.worker.ask(move |db| {
            let here = place.lock().unwrap().replace(path.clone());
            if here.as_deref().is_some_and(|here| here == path || same_file(here, &path)) {
                return Ok(());
            }
            if path.exists() {
                check_ours(&path)?;
                let old = path.with_extension("db.old");
                std::fs::rename(&path, old).map_err(|error| error.to_string())?;
            }
            if !db.is_open() {
                // Nobody asked for a row yet. They may still be in the file
                // of the project this one was.
                let Some(here) = here.filter(|here| here.exists()) else { return Ok(()) };
                open(db, Some(&here))?;
            }
            let into = path.to_string_lossy().into_owned();
            let copied = db.connection()?.execute("VACUUM INTO ?1", [into]);
            copied.map_err(|error| error.to_string())?;
            open(db, Some(&path))
        })
    }

    /// Reads the rows the preview wants, once the tables are what the project
    /// says.
    pub fn load(
        &self,
        schema: Schema,
        wanted: Vec<String>,
    ) -> Task<Result<Vec<Vec<Row>>, String>> {
        self.with(schema, move |db, _| {
            let mut left = crate::logic::run::MOST_ROWS;
            let mut all = Vec::new();
            for select in wanted {
                // One more than will do, to know that there are more.
                let rows = db.rows(&format!("{select} LIMIT {}", left + 1))?;
                if rows.len() > left {
                    return Err(format!(
                        "There are too many rows for the preview, which takes {} at most. \
                         The exported application has no such limit",
                        crate::logic::run::MOST_ROWS
                    ));
                }
                left -= rows.len();
                all.push(rows);
            }
            Ok(all)
        })
    }

    /// Does something with the file once it is open, and its tables are what
    /// the project says.
    fn with<T: Send + 'static>(
        &self,
        schema: Schema,
        job: impl FnOnce(&mut Db, &Schema) -> Result<T, String> + Send + 'static,
    ) -> Task<Result<T, String>> {
        let (place, starting) = (self.place.clone(), self.starting.clone());
        self.worker.ask(move |db| {
            if !db.is_open() {
                open(db, place.lock().unwrap().as_deref())?;
            }
            follow(db, &schema, starting.lock().unwrap().as_ref())?;
            job(db, &schema)
        })
    }

    pub fn starting(&self) -> Option<Starting> {
        self.starting.lock().unwrap().clone()
    }

    /// Says what a new file starts with.
    pub fn start_with(&self, starting: Option<Starting>) {
        *self.starting.lock().unwrap() = starting;
    }

    /// The rows there are now, for new files to start with.
    pub fn as_starting(&self, schema: Schema) -> Task<Result<Starting, String>> {
        self.with(schema, |db, schema| {
            let rows = schema.tables.iter().map(|table| {
                Ok(db.rows(&table.select())?.into_iter().map(|row| row.0).collect())
            });
            Ok(Starting { rows: rows.collect::<Result<_, String>>()?, schema: schema.clone() })
        })
    }

    /// Reads a page of a table.
    pub fn show(
        &self,
        schema: Schema,
        table: Option<Uuid>,
        page: usize,
    ) -> Task<Result<Shown, String>> {
        self.with(schema, move |db, schema| {
            let mut shown = Shown::default();
            for table in &schema.tables {
                shown.counts.push((table.id, count(db, &table.name, "")?));
            }
            shown.left = left(db)?;
            if let Some(table) = table.and_then(|id| schema.table(id)) {
                // The last row of the last page may be gone.
                let page = page.min(shown.count(Some(table.id)).saturating_sub(1) / PAGE);
                let select = format!("{} LIMIT {PAGE} OFFSET {}", table.select(), page * PAGE);
                shown.rows = db.rows(&select)?;
                for link in table.columns.iter().filter_map(|column| column.link) {
                    let Some(other) = schema.table(link) else { continue };
                    let select = format!("{} ORDER BY 2 LIMIT 1000", other.select_names());
                    let names = db.rows(&select)?;
                    let names = names.iter().map(|row| (row.text(0), row.text(1)));
                    shown.names.push((link, names.collect()));
                }
            }
            Ok(shown)
        })
    }

    pub fn change(&self, schema: Schema, changes: Vec<Change>) -> Task<Result<(), String>> {
        self.with(schema, move |db, _| db.save(&changes))
    }

    /// Deletes something the project no longer has.
    pub fn delete_left(&self, schema: Schema, gone: Left) -> Task<Result<(), String>> {
        self.with(schema, move |db, _| {
            let mut now = tables_in(db)?;
            let known = "This is not there any more, or in use again".to_string();
            let at = now.tables.iter().position(|table| table.name == gone.table);
            let at = at.ok_or(known.clone())?;
            let sql = match &gone.column {
                None if now.tables[at].gone => {
                    now.tables.remove(at);
                    format!("DROP TABLE {}", quoted(&gone.table))
                }
                None => return Err(known),
                Some(name) => {
                    let columns = &mut now.tables[at].columns;
                    let its = columns.iter().position(|column| column.gone && column.name == *name);
                    columns.remove(its.ok_or(known)?);
                    format!("ALTER TABLE {} DROP COLUMN {}", quoted(&gone.table), quoted(name))
                }
            };
            change_tables(db, &sql, &now)
        })
    }

    /// Goes back to what a new file starts with.
    pub fn reset(&self, schema: Schema) -> Task<Result<(), String>> {
        let starting = self.starting.clone();
        self.with(schema, move |db, schema| {
            let tables = db.rows(
                "SELECT name FROM sqlite_master WHERE type = 'table' \
                 AND name NOT LIKE 'sqlite%' AND name <> '_builder'",
            )?;
            let drops = tables.iter().map(|table| format!("DROP TABLE {};", quoted(&table.text(0))));
            let step = db.connection()?.transaction().map_err(|error| error.to_string())?;
            step.execute_batch(&format!("{} DELETE FROM _builder;", drops.collect::<String>()))
                .and_then(|()| step.commit())
                .map_err(|error| error.to_string())?;
            follow(db, schema, starting.lock().unwrap().as_ref())
        })
    }

    pub fn save(&self, changes: Vec<Change>) -> Task<Result<(), String>> {
        self.worker.ask(move |db| db.save(&changes))
    }
}

fn same_file(one: &Path, other: &Path) -> bool {
    match (one.canonicalize(), other.canonicalize()) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}

/// Whether a file was made here. Nobody else's is ever touched.
fn check_ours(path: &Path) -> Result<(), String> {
    use rusqlite::{Connection, OpenFlags};

    let id = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|other| other.query_row("PRAGMA application_id", [], |row| row.get::<_, i64>(0)));
    match id {
        Ok(OURS) => Ok(()),
        _ => Err(format!(
            "{} was not made by the builder, so it is left alone",
            path.file_name().unwrap_or_default().to_string_lossy()
        )),
    }
}

fn open(db: &mut Db, path: Option<&Path>) -> Result<(), String> {
    db.close();
    if let Some(path) = path.filter(|path| path.exists())
        && let Err(problem) = check_ours(path)
    {
        db.give_up(problem.clone());
        return Err(problem);
    }
    db.open(path)?;
    let made = db.connection()?.execute_batch(&format!(
        "PRAGMA application_id = {OURS}; \
         CREATE TABLE IF NOT EXISTS _builder (schema TEXT NOT NULL);"
    ));
    made.map_err(|error| error.to_string())
}

/// The tables that are in the file, with those left behind.
pub fn tables_in(db: &mut Db) -> Result<Schema, String> {
    let saved = db.rows("SELECT schema FROM _builder")?;
    let Some(saved) = saved.first() else {
        return Ok(Schema::default());
    };
    serde_json::from_str(&saved.text(0))
        .map_err(|error| format!("The test database cannot be read: {error}"))
}

/// Makes the tables what the project says. A new file gets the rows it starts
/// with first, in the tables they came from, which then change like any other.
fn follow(db: &mut Db, schema: &Schema, starting: Option<&Starting>) -> Result<(), String> {
    if let Some(starting) = starting
        && db.rows("SELECT schema FROM _builder")?.is_empty()
    {
        follow(db, &starting.schema, None)?;
        db.save(&starting.changes())?;
    }
    let before = tables_in(db)?;
    let (now, sql) = updates(&before, schema);
    if now == before {
        return Ok(());
    }
    change_tables(db, &sql, &now)
}

/// What is left of tables and columns the project no longer has. Empty ones
/// are nobody's concern.
fn left(db: &mut Db) -> Result<Vec<Left>, String> {
    let mut all = Vec::new();
    for table in tables_in(db)?.tables {
        if table.gone {
            let count = count(db, &table.name, "")?;
            all.push(Left { table: table.name, column: None, count });
            continue;
        }
        for column in table.columns.iter().filter(|column| column.gone) {
            let count = count(
                db,
                &table.name,
                &format!(
                    "WHERE CAST({} AS TEXT) <> {}",
                    quoted(&column.name),
                    text_literal(&column.kind.blank())
                ),
            )?;
            let name = Some(column.name.clone());
            all.push(Left { table: table.name.clone(), column: name, count });
        }
    }
    all.retain(|left| left.count > 0);
    Ok(all)
}

/// Changes the tables, and notes what they are now.
fn change_tables(db: &mut Db, sql: &str, now: &Schema) -> Result<(), String> {
    let step = db.connection()?.transaction().map_err(|error| error.to_string())?;
    let text = serde_json::to_string(now).map_err(|error| error.to_string())?;
    step.execute_batch(sql)
        .and_then(|()| step.execute("DELETE FROM _builder", []))
        .and_then(|_| step.execute("INSERT INTO _builder VALUES (?1)", [text]))
        .and_then(|_| step.commit())
        .map_err(|error| format!("The tables could not be changed: {error}"))
}

/// How many rows a table has, or how many of some kind.
fn count(db: &mut Db, table: &str, which: &str) -> Result<usize, String> {
    let rows = db.rows(&format!("SELECT count(*) FROM {} {which}", quoted(table)))?;
    Ok(rows.first().and_then(|row| row.text(0).parse().ok()).unwrap_or(0))
}
