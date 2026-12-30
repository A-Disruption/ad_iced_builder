/// Every row in a SQLite file, in words. An ID is another one each time, so
/// they all look the same here.
#[cfg(test)]
pub fn rows_in(path: &std::path::Path) -> Vec<String> {
    let file = rusqlite::Connection::open(path).unwrap();
    let read = |sql: &str| -> Vec<Vec<rusqlite::types::Value>> {
        let mut query = file.prepare(sql).unwrap();
        let count = query.column_count();
        let rows = query.query_map([], |row| (0..count).map(|at| row.get(at)).collect()).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let mut all = Vec::new();
    let tables = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite%' \
                  AND name <> '_builder' ORDER BY name";
    for table in read(tables) {
        let rusqlite::types::Value::Text(table) = &table[0] else { unreachable!() };
        for row in read(&format!("SELECT * FROM {table} ORDER BY rowid")) {
            all.push(same_ids(&format!("{table}: {row:?}")));
        }
    }
    all
}

#[cfg(test)]
pub fn same_ids(text: &str) -> String {
    let is_id = |text: &str| {
        text.len() == 36
            && !text.starts_with("00000000-")
            && text.char_indices().all(|(at, c)| match [8, 13, 18, 23].contains(&at) {
                true => c == '-',
                false => c.is_ascii_hexdigit(),
            })
    };
    let (mut out, mut rest) = (String::new(), text);
    while let Some(c) = rest.chars().next() {
        let id = rest.get(..36).filter(|id| is_id(id));
        out.push_str(if id.is_some() { "an-id" } else { &rest[..c.len_utf8()] });
        rest = &rest[if id.is_some() { 36 } else { c.len_utf8() }..];
    }
    out
}
