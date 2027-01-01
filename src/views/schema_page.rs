//! The project's data as tables: each view's state, the structs and the enums,
//! with a line from every field to the type it holds.

use std::collections::BTreeMap;

use iced::Widget as _;
use crate::ui;
use crate::ui::widget::{
    hint,
    button, checkbox, column, container, pick_list, responsive, row, rule, space, stack, text, text_input,
    tooltip, wide_list,
};
use iced::{Alignment, Color, Element, Fill, Length, Point, Size, Theme, Vector};
use iced_nodegraph::prelude::*;
use uuid::Uuid;

use crate::data_structures::types::types::{AppView, WidgetId};
use crate::enum_builder::{FieldType, TypeChoice, TypeSystem};
use crate::icon;
use crate::schema::{self, Edit, Layout, Place, Row, RowId, Table, TableId, WidgetState};
use crate::views::rows_page;
use crate::templates::from_struct::{self, Missing, Shape};

const WIDTH: f32 = 300.0;
const HEADER: f32 = 34.0;
const ROW: f32 = 24.0;
/// The line between the user's state and the widgets'.
const DIVIDER: f32 = 9.0;
const FOOT: f32 = 8.0;

/// The vocabulary the page and `iced_nodegraph` share. A table's header is its
/// pin `None`, which is where lines arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SchemaIds;

impl Ids for SchemaIds {
    type NodeId = TableId;
    type PinId = Option<RowId>;
    type EdgeId = (TableId, RowId);
    type AnchorId = usize;
    type Payload = Pin;
}

/// What a pin is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// A struct or enum, for lines to arrive at.
    Type,
    /// A field that holds one of those.
    Linked,
    /// A field that holds something plain.
    Plain,
}

#[derive(Debug, Default)]
pub struct State {
    tables: Vec<Table>,
    /// Where each of `tables` is.
    at: Vec<Point>,
    selected: Vec<TableId>,
    /// Pages whose struct has gained fields since they were made.
    missing: Vec<Missing>,
    search: String,
    /// What is typed somewhere but refused, so the project still says
    /// something else.
    draft: Option<(Place, String)>,
    /// Why the last edit was refused, and where.
    problem: Option<(Place, String)>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Moved(Vector, Vec<TableId>),
    Selected(Vec<TableId>),
    Camera(Point, f32),
    Arrange,
    ShowAll,
    Search(String),
    /// Goes to the first table the search finds.
    Go,
    /// Handled by the app, which owns what is changed.
    Edit(Edit),
    Connect(PinRef<SchemaIds>, PinRef<SchemaIds>),
    Disconnect(PinRef<SchemaIds>, PinRef<SchemaIds>),
    Cut(Vec<(TableId, RowId)>),
    Delete(Vec<TableId>),
    /// Handled by the app: makes a page from a struct.
    MakePage(Uuid, Shape),
    /// Handled by the app: makes one of each.
    MakePages(Uuid),
    /// Handled by the app: gives a page the fields its struct has gained, or
    /// with `false` stops mentioning them.
    SettleMissing(Uuid, bool),
    /// Handled by the app: goes to the rows, and works with them.
    Rows(rows_page::Message),
    /// Handled by the app: shows the widget a piece of state comes from.
    OpenWidget(Uuid, WidgetId),
}

impl State {
    /// Reads the project again, after an edit.
    pub fn refresh(
        &mut self,
        types: &TypeSystem,
        views: &BTreeMap<Uuid, AppView>,
        widget_state: &BTreeMap<Uuid, Vec<WidgetState>>,
        layout: &mut Layout,
    ) {
        self.tables = schema::tables(types, views, widget_state);
        self.missing = from_struct::missing(views, types);
        self.selected
            .retain(|id| self.tables.iter().any(|table| table.id == *id));
        self.place(layout);
    }

    fn place(&mut self, layout: &mut Layout) {
        let at = layout.positions(&self.tables, size);
        // Once anything has been put somewhere by hand, a table stays where it
        // first turned up instead of moving with every edit.
        if !layout.is_automatic() {
            for (table, at) in self.tables.iter().zip(&at) {
                layout.place(table.id, *at);
            }
        }
        self.at = at.into_iter().map(Point::from).collect();
    }

    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    /// What a page lacks that its struct has.
    pub fn missing_from(&self, view: Uuid) -> Option<&Missing> {
        self.missing.iter().find(|missing| missing.view == view)
    }

    /// The change a message asks for, if it is one.
    pub fn edit_in(&self, message: &Message) -> Option<Edit> {
        let retype = |table: TableId, row: RowId, base: FieldType| {
            let rows = &self.tables.iter().find(|t| t.id == table)?.rows;
            let field_type = rows.iter().find(|r| r.id == row)?.field_type.as_ref()?;
            Some(Edit::SetType(table, row, field_type.with_base(&base)))
        };

        match message {
            Message::Edit(edit) => Some(edit.clone()),
            Message::Connect(a, b) => {
                let (from, to) = if a.pin_id.is_some() { (a, b) } else { (b, a) };
                retype(from.node_id, from.pin_id?, to.node_id.type_id()?.into())
            }
            // A field whose line is pulled off holds plain text.
            Message::Disconnect(a, b) => {
                let from = if a.pin_id.is_some() { a } else { b };
                retype(from.node_id, from.pin_id?, FieldType::String)
            }
            Message::Cut(lines) => {
                let (table, row) = *lines.first()?;
                retype(table, row, FieldType::String)
            }
            Message::Delete(ids) => match ids[..] {
                [id] if id.type_id().is_some() => Some(Edit::RemoveTable(id)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Keeps tables where they are, so that an edit does not rearrange them.
    pub fn hold(&self, layout: &mut Layout) {
        for (table, at) in self.tables.iter().zip(&self.at) {
            layout.place(table.id, (*at).into());
        }
    }

    /// Shows how an edit went. Call after [`refresh`](Self::refresh).
    pub fn edited(
        &mut self,
        edit: &Edit,
        result: Result<Option<TableId>, String>,
        layout: &mut Layout,
    ) {
        // A name that was refused stays, and why, until it is typed again.
        let refused = self.draft.as_ref().map(|(place, _)| *place);
        let again = edit.typed().is_some() && edit.place() == refused;
        if result.is_err() || refused.is_none() || again {
            self.settle();
        }
        match result {
            Ok(Some(made)) => {
                self.selected = vec![made];
                if layout.camera.is_some() {
                    self.go_to(made, layout);
                }
            }
            Ok(None) => {}
            Err(problem) => {
                if let Some(place) = edit.place() {
                    self.draft = edit.typed().map(|typed| (place, typed.to_string()));
                    self.problem = Some((place, problem));
                    // A line can be dropped without its table being selected,
                    // and the panel is where the reason is.
                    self.selected = vec![place.0];
                }
            }
        }
    }

    /// Forgets what was refused.
    pub fn settle(&mut self) {
        self.draft = None;
        self.problem = None;
    }

    fn go_to(&mut self, id: TableId, layout: &mut Layout) {
        if let Some(index) = self.tables.iter().position(|table| table.id == id) {
            let at = self.at[index];
            layout.camera = Some(([80.0 - at.x, 80.0 - at.y], 1.0));
            self.selected = vec![id];
        }
    }

    /// What is typed at a place, while the project does not take it.
    fn typed(&self, at: Place) -> Option<&str> {
        let (place, typed) = self.draft.as_ref()?;
        (*place == at).then_some(typed)
    }

    fn problem(&self, at: Place) -> Option<&str> {
        let (place, problem) = self.problem.as_ref()?;
        (*place == at).then_some(problem)
    }

    /// The name that is shown with why it was refused.
    #[cfg(test)]
    pub fn refused(&self) -> Option<&str> {
        self.problem.as_ref()?;
        self.draft.as_ref().map(|(_, typed)| typed.as_str())
    }

    #[cfg(test)]
    pub fn lines(&self) -> usize {
        let rows = self.tables.iter().flat_map(|table| &table.rows);
        rows.filter(|row| row.target().is_some()).count()
    }

    fn finds(&self, table: &Table) -> bool {
        let search = self.search.trim().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&search);
        has(&table.name) || table.rows.iter().any(|row| has(&row.name) || has(&row.type_label))
    }
}

/// Returns whether the layout changed, which is saved but is not an edit.
pub fn update(state: &mut State, layout: &mut Layout, message: Message) -> bool {
    match message {
        Message::Moved(by, ids) => {
            for (table, at) in state.tables.iter().zip(&mut state.at) {
                if ids.contains(&table.id) {
                    *at = *at + by;
                }
                layout.place(table.id, (*at).into());
            }
            true
        }
        Message::Selected(ids) => {
            state.selected = ids;
            false
        }
        Message::Camera(at, zoom) => {
            layout.camera = Some((at.into(), zoom));
            false
        }
        Message::Arrange => {
            layout.clear();
            state.place(layout);
            true
        }
        Message::ShowAll => {
            layout.camera = None;
            false
        }
        Message::Search(search) => {
            state.search = search;
            false
        }
        Message::Go => {
            // A table by that name, before one that only mentions it.
            let search = state.search.trim().to_lowercase();
            let named = |table: &Table| table.name.to_lowercase().contains(&search);
            let found = (state.tables.iter().position(named))
                .or_else(|| state.tables.iter().position(|table| state.finds(table)));
            if let Some(found) = found {
                state.go_to(state.tables[found].id, layout);
            }
            false
        }
        // Changes and jumps to a widget are the app's to make.
        Message::Edit(_)
        | Message::Connect(..)
        | Message::Disconnect(..)
        | Message::Cut(_)
        | Message::Delete(_)
        | Message::MakePage(..)
        | Message::MakePages(_)
        | Message::SettleMissing(..)
        | Message::Rows(_)
        | Message::OpenWidget(..) => false,
    }
}

/// How much room a table takes, which has to agree with [`table`].
fn size(table: &Table) -> [f32; 2] {
    let divider = if divided_at(table).is_some() { DIVIDER } else { 0.0 };
    [
        WIDTH,
        HEADER + FOOT + divider + ROW * table.rows.len().max(1) as f32,
    ]
}

/// The first row a widget made, where there are others above it.
fn divided_at(table: &Table) -> Option<usize> {
    table
        .rows
        .iter()
        .position(|row| matches!(row.id, RowId::Widget(..)))
        .filter(|first| *first > 0)
}

/// The camera that has every table in view.
fn fit(state: &State, view: Size) -> (Point, f32) {
    const MARGIN: f32 = 40.0;

    let boxes = || state.at.iter().zip(state.tables.iter().map(size));
    let left = boxes().map(|(at, _)| at.x).fold(f32::MAX, f32::min);
    let top = boxes().map(|(at, _)| at.y).fold(f32::MAX, f32::min);
    let right = boxes().map(|(at, size)| at.x + size[0]).fold(f32::MIN, f32::max);
    let bottom = boxes().map(|(at, size)| at.y + size[1]).fold(f32::MIN, f32::max);
    if state.at.is_empty() {
        return (Point::ORIGIN, 1.0);
    }

    let zoom = ((view.width - 2.0 * MARGIN) / (right - left))
        .min((view.height - 2.0 * MARGIN) / (bottom - top))
        .clamp(0.15, 1.0);
    let spare = |view: f32, from: f32, to: f32| (view / zoom - (to - from)) / 2.0 - from;
    (
        Point::new(
            spare(view.width, left, right),
            spare(view.height, top, bottom),
        ),
        zoom,
    )
}

pub fn view<'a>(
    state: &'a State,
    types: &'a TypeSystem,
    layout: &Layout,
) -> Element<'a, Message> {
    let bar = container(
        row![
            rows_page::switch(false).map(Message::Rows),
            text_input("Find a table, field or type", &state.search)
                .on_input(Message::Search)
                .on_submit(Message::Go)
                .size(ui::BODY)
                .width(260),
            button(text("New struct").size(ui::BODY))
                .style(button::secondary)
                .on_press(Message::Edit(Edit::AddStruct)),
            button(text("New enum").size(ui::BODY))
                .style(button::secondary)
                .on_press(Message::Edit(Edit::AddEnum)),
            space::horizontal(),
            button(text("Show all").size(ui::BODY))
                .style(button::text)
                .on_press(Message::ShowAll),
            button(text("Arrange").size(ui::BODY))
                .style(button::text)
                .on_press(Message::Arrange),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(8);

    let camera = layout.camera;
    let canvas = responsive(move |size| canvas(state, camera, size));

    // Over the canvas rather than beside it, so that selecting a table does
    // not move what is under the cursor.
    let panel = match state.selected[..] {
        [id] => state.tables.iter().find(|table| table.id == id),
        _ => None,
    }
    .map(|table| {
        container(panel(state, types, table))
            .padding(10)
            .align_right(Fill)
            .height(Fill)
            .boxed()
    });

    column![bar, stack![canvas].extend(panel)].boxed()
}

fn canvas<'a>(
    state: &'a State,
    camera: Option<([f32; 2], f32)>,
    view: Size,
) -> Element<'a, Message> {
    let (camera, zoom) = match camera {
        Some((at, zoom)) => (at.into(), zoom),
        None => fit(state, view),
    };

    let mut graph = NodeGraph::<'a, SchemaIds, Message>::new()
        .keymap(crate::ui::widget::graph_keys())
        .camera(camera, zoom)
        // From a field to a type, whichever end was picked up.
        .can_connect(|a, b| (*a.info() == Pin::Type) != (*b.info() == Pin::Type))
        .on_connect(Message::Connect)
        .on_disconnect(Message::Disconnect)
        .on_edge_delete(Message::Cut)
        .on_delete(Message::Delete)
        .on_move(Message::Moved)
        .on_select(Message::Selected)
        .on_camera(Message::Camera);

    let searching = !state.search.trim().is_empty();
    for (table, at) in state.tables.iter().zip(&state.at) {
        let faded = searching && !state.finds(table);
        graph = graph.push_node(
            node(table.id, *at, self::table(state, table))
                .selected(state.selected.contains(&table.id))
                .style(move |theme, status| {
                    let style = default_node_style(theme, status);
                    NodeStyle {
                        opacity: if faded { 0.35 } else { 1.0 },
                        ..style
                    }
                })
                .pin_style(|theme, pin, _, status| {
                    let style = default_pin_style(theme, status);
                    if *pin.info() == Pin::Plain {
                        // There to pull a line from, without looking like one
                        // is missing.
                        let color = theme.palette().background.strongest.color;
                        PinStyle {
                            color: color.into(),
                            radius: 2.5,
                            cutout_radius: 0.0,
                            ..style
                        }
                    } else {
                        style
                    }
                }),
        );
    }

    for from in &state.tables {
        for row in &from.rows {
            let Some(to) = row.target() else {
                continue;
            };
            if !state.tables.iter().any(|table| table.id == to) {
                continue;
            }

            let picked = state.selected.contains(&from.id) || state.selected.contains(&to);
            graph = graph.push_edge(
                edge(
                    (from.id, row.id),
                    PinRef::new(from.id, Some(row.id)),
                    PinRef::new(to, None),
                )
                .style(move |theme: &Theme, status, _, _| {
                    let style = default_edge_style(theme, status);
                    if picked {
                        EdgeStyle {
                            stroke_color: theme.palette().primary.base.color.into(),
                            ..style
                        }
                    } else {
                        style
                    }
                }),
            );
        }
    }

    crate::ui::widget::graph_canvas(graph.boxed(), None)
}

fn table<'a>(state: &'a State, table: &'a Table) -> Element<'a, Message> {
    let (glyph, kind) = match table.id {
        TableId::State(_) => (icon::database(), "state"),
        TableId::Struct(_) => (icon::table_2(), "struct"),
        TableId::Enum(_) => (icon::list(), "enum"),
    };

    let pin = table.id.type_id().map(|_| {
        node_pin(PinSide::Left, None::<RowId>, space().width(1).height(HEADER))
            .direction(PinDirection::Input)
            .info(Pin::Type)
            .boxed()
    });

    let id = table.id;
    let tint = move |theme: &Theme| -> Color {
        let palette = theme.palette();
        match id {
            TableId::State(_) => palette.primary.base.color,
            TableId::Struct(_) => palette.background.base.text,
            TableId::Enum(_) => palette.success.base.color,
        }
    };
    let header = row![
        glyph.size(ui::BODY).style(move |theme| text::Style {
            color: Some(tint(theme)),
            ..Default::default()
        }),
        text(&table.name).size(ui::BODY).font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..iced::Font::DEFAULT
        }),
        space::horizontal(),
        text(kind).size(ui::SMALL).style(text::secondary),
    ]
    .extend(pin)
    .spacing(8)
    .align_y(Alignment::Center);

    let header = container(header)
        .padding(iced::Padding::from([0, 10]).left(16))
        .center_y(HEADER)
        .width(Fill)
        .style(move |theme: &Theme| container::Style {
            background: Some(tint(theme).scale_alpha(0.1).into()),
            border: iced::border::rounded(iced::border::top(5)),
            ..container::Style::default()
        });

    let divided = divided_at(table);
    let search = state.search.trim().to_lowercase();
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (index, row) in table.rows.iter().enumerate() {
        if divided == Some(index) {
            rows.push(
                container(rule::horizontal(1))
                    .padding([0, 10])
                    .center_y(DIVIDER)
                    .boxed(),
            );
        }
        let found = !search.is_empty()
            && (row.name.to_lowercase().contains(&search)
                || row.type_label.to_lowercase().contains(&search));
        let problem = row.problem.is_some() || state.problem((table.id, Some(row.id))).is_some();
        rows.push(field(table.id, row, found, problem));
    }
    if table.rows.is_empty() {
        rows.push(
            container(text("Nothing yet").size(ui::SMALL).style(text::secondary))
                .padding([0, 10])
                .center_y(ROW)
                .boxed(),
        );
    }

    column![header, column(rows), space().height(FOOT)]
        .width(Length::Fixed(WIDTH))
        .boxed()
}

fn field<'a>(table: TableId, row: &'a Row, found: bool, problem: bool) -> Element<'a, Message> {
    let made = matches!(row.id, RowId::Widget(..));
    // What a variant carries sits under it.
    let inset = match row.id {
        RowId::VariantField(..) => 26.0,
        _ => 10.0,
    };

    let name = text(&row.name).size(ui::BODY).wrapping(text::Wrapping::None);
    let name = if made { name.style(text::secondary) } else { name };
    // A widget's types are Rust, where the path is the least of it.
    let label = match made {
        true => short(&row.type_label),
        false => row.type_label.clone(),
    };
    let ty = text(label)
        .size(ui::SMALL)
        .font(iced::Font::MONOSPACE)
        .wrapping(text::Wrapping::None)
        .style(text::secondary);

    let line = iced::widget::row![
        // The name gets what it needs, and its type the rest.
        name,
        container(ty).clip(true).align_right(Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let line = container(line)
        .padding(iced::Padding::from([0.0, 10.0]).left(inset))
        .center_y(ROW)
        .width(Fill)
        .style(move |theme: &Theme| container::Style {
            background: if problem {
                Some(theme.palette().danger.base.color.scale_alpha(0.35).into())
            } else {
                found.then(|| theme.palette().warning.base.color.scale_alpha(0.25).into())
            },
            ..container::Style::default()
        });

    if let (TableId::State(view), RowId::Widget(widget, _)) = (table, row.id) {
        return button(line)
            .padding(0)
            .style(button::text)
            .on_press(Message::OpenWidget(view, widget))
            .boxed();
    }

    if row.field_type.is_some() {
        let pin = match row.target() {
            Some(_) => Pin::Linked,
            None => Pin::Plain,
        };
        return node_pin(PinSide::Right, Some(row.id), line)
            .direction(PinDirection::Output)
            .info(pin)
            .boxed();
    }

    line.boxed()
}

/// Everything about one table, to change: the panel beside the canvas, and the
/// state part of a view's settings.
pub fn table_editor<'a>(
    state: &'a State,
    types: &'a TypeSystem,
    id: TableId,
) -> Element<'a, Message> {
    let Some(table) = state.tables.iter().find(|table| table.id == id) else {
        return space().boxed();
    };

    let (own, made): (Vec<&Row>, Vec<&Row>) = table
        .rows
        .iter()
        .partition(|row| !matches!(row.id, RowId::Widget(..)));

    let mut content = column![].spacing(10);
    for row in own {
        content = content.push(row_editor(state, types, table, row));
    }

    let add = match id {
        TableId::Enum(_) => "Add variant",
        _ => "Add field",
    };
    content = content.push(
        button(
            iced::widget::row![icon::plus().size(ui::SMALL), text(add).size(ui::SMALL)]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .style(button::secondary)
        .on_press(Message::Edit(Edit::AddRow(id)))
        .boxed(),
    );

    if let (TableId::State(view), false) = (id, made.is_empty()) {
        let rows = made.into_iter().filter_map(|row| {
            let RowId::Widget(widget, _) = row.id else {
                return None;
            };
            let line = iced::widget::row![
                text(&row.name).size(ui::SMALL).width(Fill),
                text(short(&row.type_label))
                    .size(ui::SMALL)
                    .font(iced::Font::MONOSPACE)
                    .style(text::secondary),
            ]
            .spacing(8);
            Some(
                button(line)
                    .padding([2, 4])
                    .style(button::text)
                    .on_press(Message::OpenWidget(view, widget))
                    .boxed(),
            )
        });
        content = content
            .push(rule::horizontal(1).boxed())
            .push(text("From widgets").size(ui::SMALL).style(text::secondary).boxed())
            .push(column(rows).boxed());
    }

    content.boxed()
}

fn row_editor<'a>(
    state: &'a State,
    types: &'a TypeSystem,
    table: &'a Table,
    row: &'a Row,
) -> Element<'a, Message> {
    let (table_id, id) = (table.id, row.id);
    let place = (table_id, Some(id));

    let small = |glyph: text::Text<'a>, edit: Edit| {
        button(glyph.size(ui::SMALL).style(text::secondary))
            .padding(3)
            .style(button::text)
            .on_press(Message::Edit(edit))
    };

    let mut name = iced::widget::row![
        text_input("name", state.typed(place).unwrap_or(&row.name))
            .on_input(move |name| Message::Edit(Edit::RenameRow(table_id, id, name)))
            .size(ui::SMALL)
            .padding([4, 8])
            .width(Fill),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    if let (TableId::Enum(of), RowId::Variant(variant)) = (table_id, id) {
        name = name.push(
            hint(
                small(icon::plus(), Edit::AddVariantField(of, variant)),
                "Give it a field",
            )
            .position(tooltip::Position::Bottom)
            .boxed(),
        );
    }
    name = name
        .push(small(icon::chevron_up(), Edit::MoveRow(table_id, id, false)).boxed())
        .push(small(icon::chevron_down(), Edit::MoveRow(table_id, id, true)).boxed())
        .push(small(icon::trash_2(), Edit::RemoveRow(table_id, id)).boxed());

    let mut content = column![name].spacing(4);

    if let Some(field_type) = &row.field_type {
        let base = field_type.base().clone();
        let selected = TypeChoice::new(base.clone(), types);
        let options = TypeChoice::all(types, &base);
        let names = options.iter().map(ToString::to_string).collect();
        let many = Many::of(field_type);
        let current = field_type.clone();

        let mut line = iced::widget::row![
            wide_list(
                pick_list(Some(selected), options, ToString::to_string)
                    .on_select(move |choice: TypeChoice| {
                        let field_type = current.with_base(&choice.field_type);
                        Message::Edit(Edit::SetType(table_id, id, field_type))
                    })
                    .text_size(ui::SMALL)
                    .padding([4, 8])
                    .width(Fill),
                names,
                ui::SMALL,
                8.0,
            ),
            pick_list(Some(many), Many::ALL, ToString::to_string)
                .on_select(move |many: Many| {
                    Message::Edit(Edit::SetType(table_id, id, many.of_base(base.clone())))
                })
                .text_size(ui::SMALL)
                .padding([4, 8])
                .width(112),
        ]
        .spacing(4);

        if let Some(initial) = &row.initial {
            line = line.push(
                text_input(&initial.of_type, &initial.own)
                    .on_input(move |value| Message::Edit(Edit::SetInitial(table_id, id, value)))
                    .size(ui::SMALL)
                    .padding([4, 8])
                    .width(110)
                    .boxed(),
            );
        }
        content = content.push(line.boxed());
    }

    if let Some(kept) = row.kept {
        content = content.push(
            checkbox(kept)
                .label("Keep in the database")
                .on_toggle(move |kept| Message::Edit(Edit::KeepList(table_id, id, kept)))
                .size(ui::BODY)
                .text_size(ui::SMALL)
                .boxed(),
        );
    }
    if let Some(problem) = state.problem(place).or(row.problem.as_deref()) {
        content = content.push(text(problem).size(ui::SMALL).style(text::danger).boxed());
    }

    let inset = match id {
        RowId::VariantField(..) => 20.0,
        _ => 0.0,
    };
    container(content)
        .padding(iced::Padding::ZERO.left(inset))
        .boxed()
}

/// The panel over the right of the canvas, for the one table that is selected.
fn panel<'a>(state: &'a State, types: &'a TypeSystem, table: &'a Table) -> Element<'a, Message> {
    let id = table.id;
    let place = (id, None);

    let title: Element<'a, Message> = match id {
        TableId::State(_) => text(&table.name).size(ui::TITLE).width(Fill).boxed(),
        _ => text_input("Name", state.typed(place).unwrap_or(&table.name))
            .on_input(move |name| Message::Edit(Edit::RenameTable(id, name)))
            .size(ui::BODY)
            .padding([5, 8])
            .boxed(),
    };
    let mut head = iced::widget::row![title].spacing(6).align_y(Alignment::Center);
    if id.type_id().is_some() {
        head = head.push(
            button(icon::trash_2().size(ui::BODY))
                .padding([5, 8])
                .style(button::text)
                .on_press(Message::Edit(Edit::RemoveTable(id)))
                .boxed(),
        );
    }

    let mut content = column![head].spacing(10);
    if let Some(problem) = state.problem(place) {
        content = content.push(text(problem).size(ui::SMALL).style(text::danger).boxed());
    }
    if let TableId::Struct(struct_id) = id {
        let kept = types.get_struct(struct_id).is_some_and(|def| def.table.is_some());
        content = content.push(
            checkbox(kept)
                .label("Keep in the database")
                .on_toggle(move |kept| Message::Edit(Edit::Keep(struct_id, kept)))
                .size(ui::BODY)
                .text_size(ui::SMALL)
                .boxed(),
        );
        if kept {
            let list = state.tables.iter().find_map(|other| {
                let is_it = |row: &&Row| {
                    row.kept == Some(true)
                        && row.field_type.as_ref().map(FieldType::base)
                            == Some(&FieldType::CustomStruct(struct_id))
                };
                Some((&other.name, &other.rows.iter().find(is_it)?.name))
            });
            let words = match list {
                Some((view, list)) => format!("Its rows are in {list}, on {view}"),
                None => "No list has its rows yet. Make a list page, or keep a list of it in a \
                         view's state"
                    .to_string(),
            };
            content = content.push(text(words).size(ui::SMALL).style(text::secondary).boxed());
            if types.linked().contains(&struct_id)
                && let Some(def) = types.get_struct(struct_id)
            {
                let can = |field: &&crate::enum_builder::FieldDef| {
                    crate::database::can_be_shown(&field.field_type)
                };
                let names: Vec<_> =
                    def.fields.iter().filter(can).map(|field| field.name.clone()).collect();
                let shown = crate::database::shown(def).map(|field| field.name.clone());
                let choose = pick_list(shown, names.clone(), String::clone)
                    .on_select(move |name| {
                        let field = def.fields.iter().find(|field| field.name == name);
                        let id = field.map(|field| field.id).unwrap_or_default();
                        Message::Edit(Edit::ShownAs(struct_id, id))
                    })
                    .text_size(ui::SMALL)
                    .width(Fill);
                content = content.push(
                    row![
                        text("A link to it shows").size(ui::SMALL),
                        wide_list(choose, names, ui::SMALL, 10.0),
                    ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .boxed(),
                );
            }
        }
        let shapes = Shape::ALL.map(|shape| {
            button(text(shape.label()).size(ui::SMALL))
                .padding([4, 10])
                .style(button::secondary)
                .on_press(Message::MakePage(struct_id, shape))
                .boxed()
        });
        let all = button(text("All").size(ui::SMALL))
            .padding([4, 10])
            .style(button::secondary)
            .on_press(Message::MakePages(struct_id))
            .boxed();
        content = content.push(
            row![text("Make a page").size(ui::SMALL).width(Fill), row(shapes).push(all).spacing(4)]
                .align_y(Alignment::Center)
                .boxed(),
        );
        content = content.extend(
            state
                .missing
                .iter()
                .filter(|missing| missing.struct_id == struct_id)
                .map(|missing| missing_note(missing, true)),
        );
    }
    content = content
        .push(rule::horizontal(1).boxed())
        .push(crate::controls::scroll_y(table_editor(state, types, id)).boxed());

    iced::widget::opaque(
        container(content)
            .padding(12)
            .width(360)
            .style(container::floating),
    )
    .boxed()
}

/// Says which fields a page lacks and offers to add them.
pub fn missing_note<'a>(missing: &'a Missing, name_page: bool) -> Element<'a, Message> {
    let choice = |label, add| {
        button(text(label).size(ui::SMALL))
            .padding([3, 8])
            .style(if add { button::primary } else { button::text })
            .on_press(Message::SettleMissing(missing.view, add))
    };
    let about = match name_page {
        true => format!("{} lacks: {}", missing.view_name, missing.fields.join(", ")),
        false => format!("{} gained: {}", missing.struct_name, missing.fields.join(", ")),
    };

    container(
        column![
            text(about).size(ui::SMALL),
            row![choice("Add", true), choice("Ignore", false)].spacing(4),
        ]
        .spacing(6),
    )
    .padding(8)
    .width(Fill)
    .style(container::floating)
    .boxed()
}

/// How many values a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Many {
    One,
    Maybe,
    List,
    MaybeList,
    /// Wrapped some other way, which only an older project could have.
    Other,
}

impl Many {
    const ALL: [Self; 4] = [Self::One, Self::Maybe, Self::List, Self::MaybeList];

    fn of(field_type: &FieldType) -> Self {
        let base = field_type.base().clone();
        Self::ALL
            .into_iter()
            .find(|many| many.of_base(base.clone()) == *field_type)
            .unwrap_or(Self::Other)
    }

    fn of_base(self, base: FieldType) -> FieldType {
        match self {
            Self::One | Self::Other => base,
            Self::Maybe => FieldType::Option(Box::new(base)),
            Self::List => FieldType::Vec(Box::new(base)),
            Self::MaybeList => FieldType::Option(Box::new(Self::List.of_base(base))),
        }
    }
}

impl std::fmt::Display for Many {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::One => "One",
            Self::Maybe => "Optional",
            Self::List => "List",
            Self::MaybeList => "Optional list",
            Self::Other => "Other",
        })
    }
}

/// Rust for a type without the modules it is in.
fn short(rust: &str) -> String {
    let mut out = String::new();
    for part in rust.split_inclusive(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')) {
        out.push_str(part.rsplit("::").next().unwrap_or(part));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_type_keeps_what_it_is_made_of() {
        assert_eq!(
            short("Option<widgets::date_picker::Selection>"),
            "Option<Selection>"
        );
        assert_eq!(short("(a::B, Vec<c::d::E>)"), "(B, Vec<E>)");
        assert_eq!(short("String"), "String");
    }
}
