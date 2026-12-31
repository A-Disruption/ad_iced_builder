//! What is in the test database, a table at a time.

use crate::database::store::{Change, read_as};
use crate::database::test_db::{Left, PAGE, Shown};
use crate::database::{Column, Kind, Schema, Table};
use crate::icon;
use iced::Widget as _;
use crate::ui;
use crate::ui::widget::{
    button, checkbox, column, container, pick_list, row, rule, scrollable, space, text, text_input, wide_list,
};
use iced::{Alignment, Element, Fill, Font};
use uuid::Uuid;

/// What stands for nothing in a list to choose from.
const NOTHING: &str = "None";

#[derive(Debug, Default)]
pub struct State {
    /// Whether the rows are what the schema page shows.
    pub open: bool,
    /// The tables as they were when the rows were asked for.
    pub schema: Schema,
    pub table: Option<Uuid>,
    pub page: usize,
    shown: Shown,
    draft: Option<Draft>,
    /// What went wrong, or what there is to say about what was done.
    pub note: Option<(bool, String)>,
    /// What needs another press to happen.
    asking: Option<Ask>,
}

/// A row that is being changed.
#[derive(Debug, Clone)]
struct Draft {
    /// The key it has in the table, unless it is a new one.
    key: Option<String>,
    cells: Vec<Option<String>>,
    /// Which cell cannot be saved, and why.
    problem: Option<(usize, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    Reset,
    Delete,
    /// One of the things the project no longer has.
    Left(usize),
}

#[derive(Debug, Clone)]
pub enum Message {
    Open(bool),
    Table(Uuid),
    Page(usize),
    Pick(usize),
    New,
    Cell(usize, Option<String>),
    Save,
    Close,
    /// Asks before something that cannot be taken back.
    Ask(Option<Ask>),
    Delete,
    DeleteLeft(usize),
    Reset,
    /// Has a new test database, and the exported application, start with the
    /// rows there are now, or with none.
    StartWith(bool),
    OpenFile,
}

/// What the application has to do.
#[derive(Debug, PartialEq)]
pub enum Action {
    Show,
    Change(Vec<Change>),
    DeleteLeft(Left),
    Reset,
    StartWith(bool),
    OpenFile,
}

impl State {
    pub fn table(&self) -> Option<&Table> {
        self.schema.table(self.table?)
    }

    #[cfg(test)]
    pub fn left(&self) -> Vec<String> {
        let name = |left: &Left| match &left.column {
            Some(column) => format!("{}.{column}: {}", left.table, left.count),
            None => format!("{}: {}", left.table, left.count),
        };
        self.shown.left.iter().map(name).collect()
    }

    #[cfg(test)]
    pub fn first_key(&self, of: Uuid) -> String {
        self.shown.names.iter().find(|(other, _)| *other == of).unwrap().1[0].0.clone()
    }

    /// What stands for a row of a struct.
    fn name_of(&self, of: Uuid, key: &str) -> String {
        let names = self.shown.names.iter().find(|(other, _)| *other == of);
        let name = names.and_then(|(_, names)| names.iter().find(|(other, _)| other == key));
        name.map_or_else(|| format!("(missing) {key}"), |(_, name)| name.clone())
    }

    /// Takes the tables the project has now, and the rows of the one that is
    /// open.
    pub fn follow(&mut self, schema: Schema) {
        if self.schema != schema {
            self.schema = schema;
            self.draft = None;
            self.shown = Shown::default();
        }
        if self.table().is_none() {
            self.table = self.schema.tables.first().map(|table| table.id);
            self.page = 0;
        }
    }

    pub fn shown(&mut self, shown: Result<Shown, String>) {
        match shown {
            Ok(shown) => {
                // The last row of the last page may have been deleted.
                self.page = self.page.min(shown.count(self.table).saturating_sub(1) / PAGE);
                self.shown = shown;
            }
            Err(problem) => self.note = Some((true, problem)),
        }
    }

    /// Hears how a change went.
    pub fn changed(&mut self, done: &Result<(), String>) {
        match done {
            Ok(()) => self.draft = None,
            Err(problem) => {
                let known = problem.contains("UNIQUE");
                let problem = match known {
                    true => "There already is a row with this key".to_string(),
                    false => problem.clone(),
                };
                self.note = Some((true, problem));
            }
        }
    }

    pub fn update(&mut self, message: Message) -> Option<Action> {
        if !matches!(message, Message::Ask(_)) {
            self.asking = None;
        }
        if !matches!(message, Message::Open(true)) {
            self.note = None;
        }
        match message {
            Message::Open(open) => {
                self.open = open;
                return open.then_some(Action::Show);
            }
            Message::Table(table) => {
                self.table = Some(table);
                self.page = 0;
                self.draft = None;
                self.shown.rows.clear();
                return Some(Action::Show);
            }
            Message::Page(page) => {
                self.page = page;
                self.draft = None;
                return Some(Action::Show);
            }
            Message::Pick(at) => {
                // The rows of a list are changed with the row that has it.
                if self.table()?.owner.is_some() {
                    return None;
                }
                let row = self.shown.rows.get(at)?;
                let key = row.0.get(key_place(self.table()?)).cloned().flatten();
                self.draft = Some(Draft { key, cells: row.0.clone(), problem: None });
            }
            Message::New => {
                let table = self.table()?;
                let cells = table.columns.iter().map(|column| match column.id == table.key {
                    true if column.kind == Kind::Uuid => Some(Uuid::new_v4().to_string()),
                    true if column.kind == Kind::Whole => None,
                    _ => (!column.optional).then(|| column.kind.blank()),
                });
                let cells = cells.collect();
                self.draft = Some(Draft { key: None, cells, problem: None });
            }
            Message::Cell(at, value) => {
                let draft = self.draft.as_mut()?;
                *draft.cells.get_mut(at)? = value;
                draft.problem = None;
            }
            Message::Save => {
                let table = self.table()?.clone();
                let draft = self.draft.as_mut()?;
                return match checked(&table, draft) {
                    Ok(mut values) => Some(Action::Change(vec![match &draft.key {
                        Some(key) => {
                            values.push(Some(key.clone()));
                            Change { sql: table.update(), values }
                        }
                        None => Change { sql: table.insert(), values },
                    }])),
                    Err(problem) => {
                        draft.problem = Some(problem);
                        None
                    }
                };
            }
            Message::Close => self.draft = None,
            Message::Ask(asking) => self.asking = asking,
            Message::Delete => {
                let key = self.draft.as_ref()?.key.clone()?;
                let all = self.schema.delete(self.table()?).into_iter();
                let one = |sql| Change { sql, values: vec![Some(key.clone())] };
                return Some(Action::Change(all.map(one).collect()));
            }
            Message::DeleteLeft(at) => {
                let left = self.shown.left.get(at).cloned();
                return left.map(Action::DeleteLeft);
            }
            Message::Reset => {
                self.draft = None;
                return Some(Action::Reset);
            }
            Message::StartWith(rows) => return Some(Action::StartWith(rows)),
            Message::OpenFile => return Some(Action::OpenFile),
        }
        None
    }
}

fn key_place(table: &Table) -> usize {
    table.columns.iter().position(|column| column.id == table.key).unwrap_or(0)
}

/// The values as they go into the table, or which one cannot.
fn checked(table: &Table, draft: &Draft) -> Result<Vec<Option<String>>, (usize, String)> {
    let mut values = Vec::new();
    for (at, (column, cell)) in table.columns.iter().zip(&draft.cells).enumerate() {
        let empty = cell.as_deref().is_none_or(|text| text.trim().is_empty());
        let is_key = column.id == table.key;
        values.push(match cell {
            // The database counts on by itself.
            None if is_key && column.kind == Kind::Whole => None,
            _ if is_key && empty => return Err((at, "The rows are told apart by this".to_string())),
            _ if empty && column.optional => None,
            Some(text) if matches!(column.kind, Kind::Text | Kind::Packed { .. }) => {
                Some(text.clone())
            }
            Some(text) => match read_as(text, &column.kind.name()) {
                Some(value) => Some(value),
                None => return Err((at, format!("This has to be {}", wanted(&column.kind)))),
            },
            None => Some(column.kind.blank()),
        });
    }
    Ok(values)
}

fn wanted(kind: &Kind) -> &'static str {
    match kind {
        Kind::Text | Kind::Packed { .. } => "a text",
        Kind::Whole => "a whole number",
        Kind::Real | Kind::Decimal => "a number, like 12.50",
        Kind::YesNo => "yes or no",
        Kind::Date => "a date, like 2026-02-28",
        Kind::DateTime => "a date and time, like 2026-02-28 13:45:00",
        Kind::Uuid => "a UUID",
        Kind::Choice(_) => "one of the variants",
    }
}

/// A cell in words. What is inside a packed one comes with its name.
fn readable(cell: &Option<String>, kind: &Kind) -> String {
    let Some(text) = cell else { return String::new() };
    match kind {
        Kind::YesNo => if text == "1" { "Yes" } else { "No" }.to_string(),
        Kind::DateTime => text.replace('T', " "),
        Kind::Packed { .. } => {
            let inside: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(text).unwrap_or_default();
            // `items.0` only says that there is one.
            let is_place = |name: &str| name.rsplit('.').next().is_some_and(|n| n.parse::<u32>().is_ok());
            let words = inside.iter().filter_map(|(name, value)| {
                let value = value.as_str().filter(|value| !value.is_empty())?;
                match name.strip_prefix("value.") {
                    None => Some(value.to_string()),
                    Some(name) if is_place(name) => Some(value.to_string()),
                    Some(name) => Some(format!("{name}: {value}")),
                }
            });
            words.collect::<Vec<_>>().join(", ")
        }
        _ => text.clone(),
    }
}

/// The two halves of the schema page.
pub fn switch<'a>(rows: bool) -> Element<'a, Message> {
    let half = |label, on: bool, to| {
        button(text(label).size(ui::BODY))
            .style(button::choice(on))
            .on_press(Message::Open(to))
    };
    row![half("Tables", !rows, false), half("Rows", rows, true)].spacing(2).boxed()
}

pub fn view<'a>(state: &'a State, has_starting: bool) -> Element<'a, Message> {
    let plain = |label, message| {
        button(text(label).size(ui::BODY)).style(button::text).on_press_maybe(message)
    };
    let any = !state.schema.tables.is_empty();
    let bar = row![
        switch(true),
        text("The preview's test data").size(ui::SMALL).style(text::secondary),
        space::horizontal(),
        plain("Copy in a database…", Some(Message::OpenFile)),
        match has_starting {
            true => plain("Forget the starting rows", Some(Message::StartWith(false))),
            false => plain("Use as starting rows", any.then_some(Message::StartWith(true))),
        },
        plain("Reset…", any.then_some(Message::Ask(Some(Ask::Reset)))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut content = column![container(bar).padding(8)];
    if state.asking == Some(Ask::Reset) {
        let what = match has_starting {
            true => "This deletes every row in the test database and puts the starting rows back.",
            false => "This deletes every row in the test database.",
        };
        content = content.push(asks(what, "Reset", Message::Reset));
    }
    if let Some((bad, note)) = &state.note {
        let style = if *bad { text::danger } else { text::secondary };
        content = content.push(container(text(note).size(ui::SMALL).style(style)).padding([4, 12]).boxed());
    }
    if let Some(Ask::Left(at)) = state.asking
        && let Some(left) = state.shown.left.get(at)
    {
        let what = match &left.column {
            Some(column) => format!(
                "Delete column {column} of {} with its {}? If the field comes back, it will be empty.",
                left.table,
                many(left.count, "value")
            ),
            None => format!(
                "Delete table {} with its {}? If the struct comes back, it will have none.",
                left.table,
                many(left.count, "row")
            ),
        };
        content = content.push(asks(what, "Delete", Message::DeleteLeft(at)));
    }
    let Some(table) = state.table() else {
        let words = "No struct is kept in the database yet. Pick one under Tables and tick \
                     \"Keep in the database\", or copy in a database you have.";
        let words = container(text(words).size(ui::BODY).style(text::secondary)).center(Fill);
        let left = (!state.shown.left.is_empty())
            .then(|| container(column![].extend(left_behind(state)).spacing(2)).width(200).padding(8).boxed());
        return content.push(row![].extend(left).push(words.boxed()).boxed()).boxed();
    };

    let tables = state.schema.tables.iter().map(|other| {
        let style = button::choice(other.id == table.id);
        button(
            row![
                text(&other.name).size(ui::BODY).width(Fill),
                text(state.shown.count(Some(other.id))).size(ui::SMALL),
            ]
            .align_y(Alignment::Center),
        )
        .style(style)
        .width(Fill)
        .on_press(Message::Table(other.id))
        .boxed()
    });
    let tables = column(tables).extend(left_behind(state)).spacing(2).padding(8);
    let tables = crate::controls::scroll_y(tables);

    let draft = state.draft.iter().flat_map(|draft| {
        [rule::vertical(1).boxed(), editor(state, table, draft)]
    });
    let halves = row![
        container(tables).width(200).height(Fill),
        rule::vertical(1),
        grid(state, table),
    ];
    content.push(rule::horizontal(1).boxed()).push(halves.extend(draft).boxed()).boxed()
}

fn many(count: usize, what: &str) -> String {
    match count {
        1 => format!("1 {what}"),
        _ => format!("{count} {what}s"),
    }
}

/// What the project no longer has, but the test database does.
fn left_behind<'a>(state: &'a State) -> Vec<Element<'a, Message>> {
    if state.shown.left.is_empty() {
        return Vec::new();
    }
    let head = container(text("No longer used").size(ui::SMALL).style(text::secondary)).padding([8, 10]);
    let all = state.shown.left.iter().enumerate().map(|(at, left)| {
        let name = match &left.column {
            Some(column) => format!("{}.{column}", left.table),
            None => left.table.clone(),
        };
        row![
            text(name).size(ui::BODY).style(text::secondary).width(Fill),
            text(left.count).size(ui::SMALL).style(text::secondary),
            button(icon::x().size(ui::SMALL))
                .style(button::text)
                .padding(4)
                .on_press(Message::Ask(Some(Ask::Left(at)))),
        ]
        .spacing(6)
        .padding([0, 10])
        .align_y(Alignment::Center)
        .boxed()
    });
    std::iter::once(head.boxed()).chain(all).collect()
}

fn asks<'a>(what: impl text::IntoFragment<'a>, label: &'a str, yes: Message) -> Element<'a, Message> {
    container(
        row![
            text(what).size(ui::BODY).width(Fill),
            button(text(label).size(ui::BODY)).style(button::danger).on_press(yes),
            button(text("Cancel").size(ui::BODY)).style(button::text).on_press(Message::Ask(None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(10)
    .style(container::floating)
    .boxed()
}

fn width(column: &Column) -> f32 {
    let holds: f32 = match column.kind {
        Kind::Uuid => 90.0,
        Kind::Packed { .. } => 260.0,
        Kind::Text => 180.0,
        Kind::DateTime => 160.0,
        _ => 100.0,
    };
    holds.max(column.name.len() as f32 * 9.0)
}

fn grid<'a>(state: &'a State, table: &'a Table) -> Element<'a, Message> {
    let line = |cells: Vec<Element<'a, Message>>| {
        let cells = cells.into_iter().zip(&table.columns).map(|(cell, column)| {
            container(cell).width(width(column)).clip(true).boxed()
        });
        row(cells).spacing(12)
    };
    let names = table.columns.iter().map(|column| {
        text(&column.name).size(ui::SMALL).font(Font::MONOSPACE).style(text::secondary).boxed()
    });
    let mut all = column![container(line(names.collect())).padding([4, 10])];
    let key = key_place(table);
    for (at, one) in state.shown.rows.iter().enumerate() {
        let cells = one.0.iter().zip(&table.columns).map(|(cell, column)| {
            let mut words = match (cell, column.link) {
                (Some(key), Some(link)) => state.name_of(link, key),
                _ => readable(cell, &column.kind).replace('\n', " "),
            };
            if column.kind == Kind::Uuid && words.len() == 36 {
                words = format!("{}…", &words[..8]);
            }
            text(words).size(ui::BODY).wrapping(text::Wrapping::None).boxed()
        });
        let picked = state
            .draft
            .as_ref()
            .is_some_and(|draft| draft.key.is_some() && draft.key == one.0[key]);
        all = all.push(
            button(line(cells.collect()))
                .style(button::choice(picked))
                .padding([4, 10])
                .on_press(Message::Pick(at))
                .boxed(),
        );
    }

    let count = state.shown.count(Some(table.id));
    let first = state.page * PAGE;
    let words = match count {
        0 => "No rows yet".to_string(),
        _ => format!("{} to {} of {count}", first + 1, count.min(first + PAGE)),
    };
    let turn = |icon: iced::widget::Text<'a>, to: Option<usize>| {
        button(icon.size(ui::BODY)).style(button::text).on_press_maybe(to.map(Message::Page))
    };
    let add: Element<'a, Message> = match table.owner.and_then(|id| state.schema.table(id)) {
        None => button(row![icon::plus().size(ui::BODY), text("Add row").size(ui::BODY)].spacing(6))
            .style(button::secondary)
            .on_press(Message::New)
            .boxed(),
        Some(owner) => text(format!("These are part of the rows of {}, and are changed in the preview", owner.name))
            .size(ui::SMALL)
            .style(text::secondary)
            .boxed(),
    };
    let foot = row![
        add,
        space::horizontal(),
        text(words).size(ui::SMALL).style(text::secondary),
        turn(icon::chevron_left(), state.page.checked_sub(1)),
        turn(icon::chevron_right(), (first + PAGE < count).then_some(state.page + 1)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding(8);

    let bars = scrollable::Direction::Both {
        vertical: scrollable::Scrollbar::default(),
        horizontal: scrollable::Scrollbar::default(),
    };
    column![
        scrollable(all.padding([4, 0])).direction(bars).width(Fill).height(Fill),
        rule::horizontal(1),
        foot,
    ]
    .width(Fill)
    .boxed()
}

fn editor<'a>(state: &'a State, table: &'a Table, draft: &'a Draft) -> Element<'a, Message> {
    let asking = state.asking;
    let mut fields = column![].spacing(10);
    for (at, column) in table.columns.iter().enumerate() {
        let cell = &draft.cells[at];
        let is_key = column.id == table.key;
        // The rows it links to, by name. Two can have the same one.
        if let Some(link) = column.link {
            let names = state.shown.names.iter().find(|(of, _)| *of == link);
            let keys = names.into_iter().flat_map(|(_, names)| names).map(|(key, _)| key.clone());
            let nothing = column.optional.then(String::new);
            let chosen = cell.clone().or(nothing.clone());
            let keys: Vec<String> = nothing.into_iter().chain(keys).collect();
            let names = keys.iter().map(|key| state.name_of(link, key)).collect();
            let list = pick_list(
                chosen,
                keys,
                move |key: &String| match key.as_str() {
                    "" => NOTHING.to_string(),
                    key => state.name_of(link, key),
                },
            )
            .on_select(move |key| Message::Cell(at, Some(key)))
            .text_size(ui::BODY)
            .width(Fill);
            let list = wide_list(list, names, ui::BODY, 10.0);
            fields = fields.push(column![text(&column.name).size(ui::SMALL), list].spacing(4).boxed());
            continue;
        }
        let entry: Element<'a, Message> = match &column.kind {
            Kind::Uuid | Kind::Whole | Kind::Text if is_key && (draft.key.is_some() || column.kind != Kind::Text) => {
                let words = cell.as_deref().unwrap_or("The next number");
                text(words).size(ui::SMALL).font(Font::MONOSPACE).style(text::secondary).boxed()
            }
            Kind::Packed { .. } if column.kind.choices().is_empty() => {
                let words = match readable(cell, &column.kind) {
                    words if words.is_empty() => "Nothing in it".to_string(),
                    words => words,
                };
                text(words).size(ui::SMALL).style(text::secondary).boxed()
            }
            Kind::YesNo if !column.optional => checkbox(cell.as_deref() == Some("1"))
                .label("Yes")
                .size(ui::TITLE)
                .text_size(ui::BODY)
                .on_toggle(move |yes| {
                    Message::Cell(at, Some(if yes { "1" } else { "0" }.to_string()))
                })
                .boxed(),
            Kind::YesNo | Kind::Choice(_) | Kind::Packed { .. } => {
                let names: Vec<String> = match &column.kind {
                    Kind::YesNo => vec!["Yes".to_string(), "No".to_string()],
                    kind => kind.choices().into_iter().map(|(_, name)| name.to_string()).collect(),
                };
                let is_packed = matches!(column.kind, Kind::Packed { .. });
                let packed = move |name: String| match is_packed {
                    // What comes with a variant is only for the variant.
                    true => serde_json::json!({ "value": name }).to_string(),
                    false => name,
                };
                let nothing = column.optional.then(|| NOTHING.to_string());
                let chosen = match (cell, &column.kind) {
                    (None, _) => nothing.clone(),
                    (Some(cell), Kind::Packed { .. }) => {
                        Some(crate::database::store::Packed::read(cell.clone()).get("value"))
                            .filter(|name| !name.is_empty())
                            .or(names.first().cloned())
                    }
                    (Some(_), kind) => Some(readable(cell, kind)),
                };
                let with = match is_packed {
                    true => readable(cell, &column.kind).split_once(", ").map(|with| with.1.to_string()),
                    false => None,
                };
                let names: Vec<String> = nothing.into_iter().chain(names).collect();
                let list = pick_list(chosen, names.clone(), String::clone)
                    .on_select(move |name| Message::Cell(at, (name != NOTHING).then(|| packed(name))))
                    .text_size(ui::BODY)
                    .width(Fill);
                column![wide_list(list, names, ui::BODY, 10.0)]
                    .extend(with.map(|with| text(with).size(ui::SMALL).style(text::secondary).boxed()))
                    .spacing(4)
                    .boxed()
            }
            kind => {
                let hint = if column.optional { "Nothing" } else { wanted(kind) };
                text_input(hint, cell.as_deref().unwrap_or_default())
                    .on_input(move |text| Message::Cell(at, Some(text)))
                    .on_submit(Message::Save)
                    .size(ui::BODY)
                    .boxed()
            }
        };
        let problem = draft.problem.as_ref().filter(|(place, _)| *place == at);
        fields = fields.push(
            column![text(&column.name).size(ui::SMALL), entry]
                .extend(problem.map(|(_, words)| text(words).size(ui::SMALL).style(text::danger).boxed()))
                .spacing(4)
                .boxed(),
        );
    }

    let mut panel = column![
        row![
            text(if draft.key.is_some() { "Change a row" } else { "New row" }).size(ui::TITLE).width(Fill),
            button(icon::x().size(ui::BODY)).style(button::text).on_press(Message::Close),
        ]
        .align_y(Alignment::Center),
        crate::controls::scroll_y(fields),
        rule::horizontal(1),
    ]
    .spacing(10);
    panel = match asking {
        Some(Ask::Delete) => panel.push(asks("Delete this row?", "Delete", Message::Delete)),
        _ => panel.push(
            row![
                button(text("Save").size(ui::BODY)).on_press(Message::Save),
                space::horizontal(),
            ]
            .extend(draft.key.is_some().then(|| {
                button(text("Delete…").size(ui::BODY))
                    .style(button::text)
                    .on_press(Message::Ask(Some(Ask::Delete)))
                    .boxed()
            }))
            .boxed(),
        ),
    };
    container(panel).padding(12).width(320).height(Fill).boxed()
}
