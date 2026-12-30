use super::store::{Change, Db, rename_inside, read_as};
use super::test_db::TestDatabase;
use super::updates::updates;
use super::*;
use crate::code_gen_version_two::compile_check::{finished, order_types};
use crate::enum_builder::FieldOwner;
use std::path::PathBuf;

/// Tables that change along with a project.
struct Changing {
    types: TypeSystem,
    now: Schema,
    db: Db,
}

impl Changing {
    fn new(types: TypeSystem) -> Self {
        let mut db = Db::default();
        db.open(None).unwrap();
        let mut it = Self { types, now: Schema::default(), db };
        it.follow();
        it
    }

    fn follow(&mut self) -> String {
        let (now, sql) = updates(&self.now, &Schema::of(&self.types));
        self.db.connection().unwrap().execute_batch(&sql).unwrap_or_else(|e| panic!("{e}\n{sql}"));
        self.now = now;
        let (again, nothing) = updates(&self.now, &Schema::of(&self.types));
        assert_eq!((&again, nothing.as_str()), (&self.now, ""), "after\n{sql}");
        sql
    }

    fn rows(&mut self, sql: &str) -> Vec<String> {
        let rows = self.db.rows(sql).unwrap();
        let cell = |cell: Option<String>| cell.unwrap_or("-".to_string());
        rows.into_iter()
            .map(|row| row.0.into_iter().map(cell).collect::<Vec<_>>().join("|"))
            .collect()
    }
}

/// Orders with a customer, a total, a status and what they were paid with.
fn orders() -> (Changing, Uuid, [Uuid; 5]) {
    let mut types = TypeSystem::new();
    let status = types.add_enum("Status".into(), vec!["Open".into(), "Paid".into()]).unwrap();
    let place = types.add_struct("Place".into()).unwrap();
    types.add_struct_field(place, "street".into(), FieldType::String).unwrap();
    let order = types.add_struct("Order".into()).unwrap();
    for (name, ty) in [
        ("customer", FieldType::String),
        ("total", FieldType::String),
        ("status", FieldType::CustomEnum(status)),
        ("place", FieldType::CustomStruct(place)),
    ] {
        types.add_struct_field(order, name.into(), ty).unwrap();
    }
    types.keep(order, true).unwrap();
    let ids: Vec<Uuid> = types.structs[&order].fields.iter().map(|field| field.id).collect();
    let mut all = Changing::new(types);
    let insert = Schema::of(&all.types).table(order).unwrap().insert();
    let row = |values: [&str; 5]| Change {
        sql: insert.clone(),
        values: values.map(|value| Some(value.to_string())).to_vec(),
    };
    all.db
        .save(&[
            row(["a", "Ann", "12.50", "Paid", r#"{"value":"","value.street":"Hill"}"#]),
            row(["b", "O'Brien", "soon", "Open", r#"{"value":"","value.street":"Dale"}"#]),
        ])
        .unwrap();
    (all, order, ids.try_into().unwrap())
}

#[test]
fn a_new_name_keeps_the_rows() {
    let (mut all, order, [_, customer, total, ..]) = orders();
    let owner = FieldOwner::Struct(order);
    // Two that trade names, which SQL reserves on top of it.
    for (field, name) in [(customer, "group"), (total, "customer"), (customer, "total")] {
        all.types.rename_field(owner, field, name.into()).unwrap();
    }
    all.types.rename(TypeId::Struct(order), "Purchase".into()).unwrap();
    all.follow();
    assert_eq!(
        all.rows("SELECT total, customer FROM purchases"),
        ["Ann|12.50", "O'Brien|soon"]
    );
}

#[test]
fn names_inside_the_cells_follow_too() {
    let (mut all, _, _) = orders();
    let status = all.types.get_enum_by_name("Status").unwrap().clone();
    let [open, paid] = [0, 1].map(|at| status.variants[at].id);
    all.types.update_variant(status.id, open, "Waiting".into()).unwrap();
    all.types.update_variant(status.id, paid, "Open".into()).unwrap();
    let place = all.types.get_struct_by_name("Place").unwrap().clone();
    let owner = FieldOwner::Struct(place.id);
    all.types.rename_field(owner, place.fields[0].id, "road".into()).unwrap();
    all.follow();
    assert_eq!(
        all.rows("SELECT status, place FROM orders"),
        [
            r#"Open|{"value":"","value.road":"Hill"}"#,
            r#"Waiting|{"value":"","value.road":"Dale"}"#
        ]
    );
}

#[test]
fn what_is_removed_stays_behind_and_can_come_back() {
    let (mut all, order, [_, customer, ..]) = orders();
    let before = all.types.clone();
    let owner = FieldOwner::Struct(order);
    all.types.remove_field(owner, customer).unwrap();
    all.follow();
    // Another by the same name is not the one that is gone.
    all.types.add_struct_field(order, "customer".into(), FieldType::I64).unwrap();
    all.follow();
    assert_eq!(all.rows("SELECT customer, old_customer FROM orders"), ["0|Ann", "0|O'Brien"]);

    all.types = before.clone();
    all.follow();
    assert_eq!(all.rows("SELECT customer FROM orders"), ["Ann", "O'Brien"]);

    all.types.keep(order, false).unwrap();
    all.follow();
    all.types = before;
    all.follow();
    assert_eq!(all.rows("SELECT customer FROM orders"), ["Ann", "O'Brien"]);
}

#[test]
fn another_type_takes_what_it_can_read() {
    let (mut all, order, [_, customer, total, status, _]) = orders();
    let owner = FieldOwner::Struct(order);
    let maybe = |ty| FieldType::Option(Box::new(ty));
    all.types.set_field_type(owner, total, maybe(FieldType::Decimal)).unwrap();
    all.types.set_field_type(owner, customer, maybe(FieldType::String)).unwrap();
    // One of its variants gets a field, which makes it another kind of cell.
    let id = all.types.get_enum_by_name("Status").unwrap().id;
    let paid = all.types.enums[&id].variants[1].id;
    all.types.update_variant(id, paid, "Settled".into()).unwrap();
    all.types.add_variant_field(id, paid, "on".into(), FieldType::Date).unwrap();
    all.follow();
    assert_eq!(
        all.rows("SELECT customer, total, old_total, status FROM orders"),
        [r#"Ann|12.50|12.50|{"value":"Settled"}"#, r#"O'Brien|-|soon|{"value":"Open"}"#]
    );
    all.types.update_variant(id, paid, "Done".into()).unwrap();
    all.follow();
    assert_eq!(all.rows("SELECT status FROM orders")[0], r#"{"value":"Done"}"#);
    all.types.update_variant(id, paid, "Paid".into()).unwrap();
    all.types.enums.get_mut(&id).unwrap().variants[1].fields.clear();
    all.types.set_field_type(owner, total, FieldType::Decimal).unwrap();
    all.follow();
    assert_eq!(all.rows("SELECT total, status FROM orders"), ["12.50|Paid", "0|Open"]);
    let _ = status;
}

#[test]
fn another_key_makes_the_table_again() {
    let (mut all, order, [id, ..]) = orders();
    all.types.set_field_type(FieldOwner::Struct(order), id, FieldType::I64).unwrap();
    all.follow();
    let rows = all.rows("SELECT id, customer FROM orders");
    let number = |row: &String| row.split('|').next().unwrap().parse::<u32>().unwrap();
    assert!(rows.len() == 2 && number(&rows[0]) != number(&rows[1]), "{rows:?}");
    assert_eq!(all.rows("SELECT id, customer FROM old_orders"), ["a|Ann", "b|O'Brien"]);
    all.types.set_field_type(FieldOwner::Struct(order), id, FieldType::Uuid).unwrap();
    all.follow();
    let ids = all.rows("SELECT id FROM orders");
    assert!(ids.len() == 2 && ids.iter().all(|id| Uuid::parse_str(id).is_ok()), "{ids:?}");
}

#[test]
fn text_is_only_read_as_what_it_is() {
    for (text, kind, read) in [
        (" 12 ", "whole", Some("12")),
        ("12.0", "whole", Some("12")),
        ("12.5", "whole", None),
        ("-0.10", "decimal", Some("-0.10")),
        ("1e5", "decimal", None),
        ("yes", "yes_no", Some("1")),
        ("2026-02-03T10:00:00", "date", Some("2026-02-03")),
        ("2026-13-03", "date", None),
        ("2026-02-03 09:30:00", "date_time", Some("2026-02-03T09:30:00")),
        ("2026-02-03", "date_time", Some("2026-02-03T00:00:00")),
        ("Paid", "one of Open Paid", Some("Paid")),
        ("Gone", "one of Open Paid", None),
        ("nonsense", "uuid", None),
    ] {
        assert_eq!(read_as(text, kind).as_deref(), read, "{text} as {kind}");
    }
    assert_eq!(
        rename_inside(
            r#"{"value":"2","value.0.a.b":"x","value.1.c":"x"}"#,
            r#"[["value.*.a","value.*.c"],["value.*.c","value.*.a"],["value.*.c","x","y"]]"#
        ),
        r#"{"value":"2","value.0.c.b":"x","value.1.a":"y"}"#
    );
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("adui-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_file_of_someone_else_is_left_alone() {
    let folder = folder("others");
    let project = folder.join("shop.adui");
    let file = folder.join("shop.test.db");
    rusqlite::Connection::open(&file).unwrap().execute_batch("CREATE TABLE mine (a)").unwrap();
    let before = std::fs::read(&file).unwrap();

    let (types, _, _) = order_types();
    let database = TestDatabase::default();
    database.goes_to(&project);
    let loaded = finished(database.load(Schema::of(&types), Vec::new()));
    assert!(loaded[0].as_ref().unwrap_err().contains("not made by the builder"), "{loaded:?}");
    assert!(finished(database.moves_to(&project))[0].is_ok(), "it is there already");
    let other = TestDatabase::default();
    assert!(finished(other.moves_to(&project))[0].is_err());
    assert_eq!(std::fs::read(&file).unwrap(), before);
    drop((database, other));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_rows_go_along_when_a_project_is_saved_elsewhere() {
    let folder = folder("moves");
    let (mut types, order, _) = order_types();
    let FieldType::CustomStruct(id) = order else { unreachable!() };
    types.keep(id, true).unwrap();
    let schema = Schema::of(&types);
    let table = schema.table(id).unwrap();
    let load = |database: &TestDatabase| {
        finished(database.load(schema.clone(), vec![table.select()])).remove(0).unwrap()[0].len()
    };

    // In memory first, then in a file, then in another.
    let database = TestDatabase::default();
    assert_eq!(load(&database), 0);
    let mut values = vec![Some("a".to_string())];
    values.extend(table.columns[1..].iter().map(|column| Some(column.kind.blank())));
    let insert = Change { sql: table.insert(), values };
    assert_eq!(finished(database.save(vec![insert])), [Ok(())]);
    for name in ["one.adui", "two.adui"] {
        assert_eq!(finished(database.moves_to(&folder.join(name))), [Ok(())]);
        assert_eq!(load(&database), 1);
    }
    // What was at a place before is not lost.
    let fresh = TestDatabase::default();
    assert_eq!(load(&fresh), 0);
    assert_eq!(finished(fresh.moves_to(&folder.join("one.adui"))), [Ok(())]);
    assert_eq!(load(&fresh), 0);
    assert!(folder.join("one.test.db.old").exists());
    drop((database, fresh));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_database_from_elsewhere_is_copied_in() {
    let folder = folder("copied");
    let file = folder.join("their shop.db");
    let theirs = rusqlite::Connection::open(&file).unwrap();
    theirs
        .execute_batch(
            "CREATE TABLE Customers (CustomerId INTEGER PRIMARY KEY, \"Full Name\" VARCHAR(40), \
                 type TEXT, vip BOOLEAN, born DATE, photo BLOB);
             INSERT INTO Customers VALUES (3, 'Ann', 'a', 1, '1990-05-04', x'00'), \
                 (5, 'O''Brien', NULL, 0, '1991-01-02', NULL);
             CREATE TABLE order_lines (order_no INT, line INT, price NUMERIC, at TEXT, code TEXT, \
                 whose INT REFERENCES customers, PRIMARY KEY (order_no, line));
             INSERT INTO order_lines VALUES \
                 (1, 1, 2.5, '2026-01-02 10:00:00', '6f1c2a34-0000-4000-8000-000000000001', 5), \
                 (1, 2, 3, '2026-01-03 11:30:00', '6f1c2a34-0000-4000-8000-000000000002', NULL);
             CREATE TABLE empty_ones (id TEXT PRIMARY KEY, n INT);",
        )
        .unwrap();
    drop(theirs);
    let before = std::fs::read(&file).unwrap();
    let found = other::read(&file).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing is left next to it");

    let mut types = TypeSystem::new();
    types.add_struct("EmptyOne".into()).unwrap();
    let made = other::add(&mut types, &found).unwrap();
    let says: Vec<String> = made
        .iter()
        .map(|id| {
            let def = &types.structs[id];
            let fields = def.fields.iter().map(|f| format!("{}: {}", f.name, f.field_type.label(&types)));
            format!("{} by {}: {}", def.name, key(def).unwrap().name, fields.collect::<Vec<_>>().join(", "))
        })
        .collect();
    assert_eq!(
        says,
        [
            "Customer by customer_id: customer_id: i64, full_name: Text, type_value: Text, optional, \
             vip: Yes/no, born: Date",
            "OrderLine by id: id: i64, order_no: i64, line: i64, price: Decimal, at: Date and time, \
             code: UUID, whose: Link to Customer, optional",
            "EmptyOne2 by id: id: Text, n: i64",
        ]
    );
    assert_eq!(found.notes, ["Customers.photo was left out, as it is not text"]);

    let database = TestDatabase::default();
    let schema = Schema::of(&types);
    let rows = made.iter().zip(&found.tables).flat_map(|(id, table)| {
        let sql = schema.table(*id).unwrap().insert();
        table.rows.iter().map(move |row| Change { sql: sql.clone(), values: row.clone() })
    });
    assert_eq!(finished(database.change(schema.clone(), rows.collect())), [Ok(())]);
    let shown = finished(database.show(schema.clone(), Some(made[1]), 7)).remove(0).unwrap();
    assert_eq!(shown.count(Some(made[0])), 2);
    assert_eq!(shown.rows[1].text(4), "2026-01-03T11:30:00");
    drop(database);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn what_belongs_to_a_row_goes_along_with_its_key() {
    let mut types = TypeSystem::new();
    let line = types.add_struct("Line".into()).unwrap();
    types.add_struct_field(line, "what".into(), FieldType::String).unwrap();
    let order = types.add_struct("BigOrder".into()).unwrap();
    let id = types.add_struct_field(order, "id".into(), FieldType::Uuid).unwrap();
    let list = FieldType::Vec(Box::new(FieldType::CustomStruct(line)));
    let lines = types.add_struct_field(order, "lines".into(), list).unwrap();
    types.keep(order, true).unwrap();
    let bill = types.add_struct("Bill".into()).unwrap();
    let of = types.add_struct_field(bill, "of".into(), FieldType::Link(order)).unwrap();
    types.keep(bill, true).unwrap();
    let mut all = Changing::new(types);
    let put = "INSERT INTO big_orders VALUES ('a'), ('b'); \
               INSERT INTO big_order_lines VALUES ('a', 0, 'x'), ('b', 1, 'z'), ('b', 0, 'y'); \
               INSERT INTO bills VALUES ('one', 'b')";
    all.db.connection().unwrap().execute_batch(put).unwrap();

    let look = |all: &mut Changing| {
        let schema = Schema::of(&all.types);
        let (orders, bills) = (schema.table(order).unwrap(), schema.table(bill).unwrap());
        let whole = all.rows(&schema.read(orders));
        let lines: Vec<_> = whole.iter().map(|row| row.split_once('|').unwrap().1).collect();
        assert_eq!(
            lines,
            [
                r#"{"value":"1","value.0":"","value.0.what":"x"}"#,
                r#"{"value":"2","value.0":"","value.0.what":"y","value.1":"","value.1.what":"z"}"#
            ]
        );
        // The bill is still for the second order.
        let key = whole[1].split_once('|').unwrap().0.to_string();
        assert_eq!(all.rows(&bills.select())[0].split_once('|').unwrap().1, key);
        key
    };
    look(&mut all);
    for ty in [FieldType::I64, FieldType::String, FieldType::Uuid] {
        all.types.set_field_type(FieldOwner::Struct(order), id, ty.clone()).unwrap();
        all.follow();
        let key = look(&mut all);
        assert_eq!(ty == FieldType::Uuid, Uuid::parse_str(&key).is_ok(), "{key}");
    }
    let owner = FieldOwner::Struct(order);
    all.types.rename(TypeId::Struct(order), "Purchase".into()).unwrap();
    all.types.rename_field(owner, lines, "rows".into()).unwrap();
    all.follow();
    look(&mut all);
    let before = all.types.clone();
    all.types.remove_field(owner, lines).unwrap();
    all.follow();
    all.types = before;
    all.follow();
    look(&mut all);
    let _ = of;
}

#[test]
fn an_application_in_use_takes_over_its_rows() {
    use super::exported::{Exported, starting_text};
    use super::test_db::Starting;

    let (mut all, order, [_, customer, total, ..]) = orders();
    let schema = Schema::of(&all.types);
    let first = Exported::default().with(&schema);
    assert_eq!(first.with(&schema), first, "nothing changed");
    let cells = |db: &mut Db, sql: &str| -> Vec<Vec<Option<String>>> {
        db.rows(sql).unwrap().into_iter().map(|row| row.0).collect()
    };
    let rows = schema.tables.iter().map(|table| cells(&mut all.db, &table.select())).collect();
    let starting = Starting { schema, rows };

    let owner = FieldOwner::Struct(order);
    all.types.rename_field(owner, customer, "buyer".into()).unwrap();
    all.types.set_field_type(owner, total, FieldType::Decimal).unwrap();
    let schema = Schema::of(&all.types);
    let second = first.with(&schema);
    assert_eq!((second.updates.len(), second.goes_on_from(&first)), (2, true));
    assert_eq!(&second.updates[..1], &first.updates[..]);

    let text = starting_text(&starting, &schema).unwrap();
    let run = |db: &mut Db, exported: &Exported, text: &str| {
        db.update(&exported.updates.iter().map(String::as_str).collect::<Vec<_>>(), text)
    };
    let look = "SELECT id, buyer, total FROM orders";
    let mut new = Db::default();
    new.open(None).unwrap();
    run(&mut new, &second, &text).unwrap();
    let row = |cells: [&str; 3]| cells.map(|cell| Some(cell.to_string())).to_vec();
    assert_eq!(cells(&mut new, look), [row(["a", "Ann", "12.50"]), row(["b", "O'Brien", "0"])]);

    // One that is in use has its own rows, and gets no others.
    let mut used = Db::default();
    used.open(None).unwrap();
    run(&mut used, &first, "").unwrap();
    let mine = "INSERT INTO orders (id, customer, total) VALUES ('c', 'Mine', '3')";
    used.connection().unwrap().execute_batch(mine).unwrap();
    for _ in 0..2 {
        run(&mut used, &second, &text).unwrap();
        assert_eq!(cells(&mut used, look), [row(["c", "Mine", "3"])]);
    }
    assert!(run(&mut used, &first, "").unwrap_err().contains("newer version"));
}
