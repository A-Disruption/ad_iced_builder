//! What the applications that were exported so far have in their databases, so
//! that the next version can take over the rows of one that is in use.

use super::store::{Change, Db};
use super::test_db::Starting;
use super::updates::updates;
use super::{Schema, Table};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Exported {
    /// The tables after all the updates, with those left behind.
    tables: Schema,
    /// The SQL that made them, in the order it was exported.
    pub updates: Vec<String>,
}

impl Exported {
    /// The same with one more update, if the project has other tables now.
    pub fn with(&self, schema: &Schema) -> Self {
        let (tables, sql) = updates(&self.tables, schema);
        let mut updates = self.updates.clone();
        if !sql.is_empty() {
            updates.push(sql);
        }
        Self { tables, updates }
    }

    /// Whether this is the other one, with or without later updates.
    pub fn goes_on_from(&self, other: &Self) -> bool {
        self.updates.starts_with(&other.updates)
    }
}

/// The starting rows as an exported application reads them: the SQL that adds
/// a row to each table, and the rows. They may be from older tables.
pub fn starting_text(starting: &Starting, schema: &Schema) -> Result<String, String> {
    let mut db = Db::default();
    db.open(None)?;
    let mut run = |from: &Schema, to: &Schema, rows: &[Change]| -> Result<Schema, String> {
        let (now, sql) = updates(from, to);
        db.connection()?.execute_batch(&sql).map_err(|error| error.to_string())?;
        db.save(rows)?;
        Ok(now)
    };
    let then = run(&Schema::default(), &starting.schema, &starting.changes())?;
    run(&then, schema, &[])?;
    let mut all = Vec::new();
    for table in &schema.tables {
        let rows: Vec<_> = db.rows(&Table::select(table))?.into_iter().map(|row| row.0).collect();
        if !rows.is_empty() {
            all.push((table.insert(), rows));
        }
    }
    serde_json::to_string(&all).map_err(|error| error.to_string())
}
