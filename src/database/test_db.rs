//! The database the preview works with: a file beside the project, or one in
//! memory until the project has a place of its own.

use super::store::{Change, Db, Row, Worker};
use super::updates::updates;
use super::{Schema, quoted};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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

#[derive(Debug)]
pub struct TestDatabase {
    worker: Worker,
    /// The file, which is only made once there is something to keep.
    place: Arc<Mutex<Option<PathBuf>>>,
}

impl Default for TestDatabase {
    fn default() -> Self {
        let worker = Worker::start();
        WORKERS.lock().unwrap().push(worker.clone());
        Self { worker, place: Arc::default() }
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
        let place = self.place.clone();
        self.worker.ask(move |db| {
            if !db.is_open() {
                open(db, place.lock().unwrap().as_deref())?;
            }
            follow(db, &schema)?;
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

/// Makes the tables what the project says.
fn follow(db: &mut Db, schema: &Schema) -> Result<(), String> {
    let before = tables_in(db)?;
    let (now, sql) = updates(&before, schema);
    if now == before {
        return Ok(());
    }
    let step = db.connection()?.transaction().map_err(|error| error.to_string())?;
    let text = serde_json::to_string(&now).map_err(|error| error.to_string())?;
    step.execute_batch(&sql)
        .and_then(|()| step.execute("DELETE FROM _builder", []))
        .and_then(|_| step.execute("INSERT INTO _builder VALUES (?1)", [text]))
        .and_then(|_| step.commit())
        .map_err(|error| format!("The tables could not be changed: {error}"))
}

/// How many rows a table has.
pub fn count(db: &mut Db, table: &str) -> Result<usize, String> {
    let rows = db.rows(&format!("SELECT count(*) FROM {}", quoted(table)))?;
    Ok(rows.first().and_then(|row| row.text(0).parse().ok()).unwrap_or(0))
}
