//! The project's data as tables: each view's state, the structs and the enums,
//! with a line from every field to the type it holds.

use std::collections::BTreeMap;

use iced::Widget as _;
use iced::widget::{button, column, container, responsive, row, rule, space, text, text_input};
use iced::{Alignment, Color, Element, Fill, Length, Point, Size, Theme, Vector};
use iced_nodegraph::prelude::*;
use uuid::Uuid;

use crate::data_structures::types::types::{AppView, WidgetId};
use crate::enum_builder::TypeSystem;
use crate::icon;
use crate::schema::{self, Layout, Row, RowId, Table, TableId, WidgetState};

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
    type Payload = ();
}

#[derive(Debug, Default)]
pub struct State {
    tables: Vec<Table>,
    /// Where each of `tables` is.
    at: Vec<Point>,
    selected: Vec<TableId>,
    search: String,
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
                let at = state.at[found];
                layout.camera = Some(([80.0 - at.x, 80.0 - at.y], 1.0));
                state.selected = vec![state.tables[found].id];
            }
            false
        }
        Message::OpenWidget(..) => false,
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

pub fn view<'a>(state: &'a State, layout: &Layout) -> Element<'a, Message> {
    let bar = container(
        row![
            text_input("Find a table, field or type", &state.search)
                .on_input(Message::Search)
                .on_submit(Message::Go)
                .size(13)
                .width(260),
            space::horizontal(),
            button(text("Show all").size(13))
                .style(button::text)
                .on_press(Message::ShowAll),
            button(text("Arrange").size(13))
                .style(button::secondary)
                .on_press(Message::Arrange),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(8);

    let camera = layout.camera;
    column![bar, responsive(move |size| canvas(state, camera, size))].boxed()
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
        .camera(camera, zoom)
        .can_connect(|_, _| false)
        .on_move(Message::Moved)
        .on_select(Message::Selected)
        .on_camera(Message::Camera);

    let searching = !state.search.trim().is_empty();
    for (table, at) in state.tables.iter().zip(&state.at) {
        let faded = searching && !state.finds(table);
        graph = graph.push_node(
            node(table.id, *at, self::table(table, &state.search))
                .selected(state.selected.contains(&table.id))
                .style(move |theme, status| {
                    let style = default_node_style(theme, status);
                    NodeStyle {
                        opacity: if faded { 0.35 } else { 1.0 },
                        ..style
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

    graph.boxed()
}

fn table<'a>(table: &'a Table, search: &str) -> Element<'a, Message> {
    let (glyph, kind) = match table.id {
        TableId::State(_) => (icon::database(), "state"),
        TableId::Struct(_) => (icon::table_2(), "struct"),
        TableId::Enum(_) => (icon::list(), "enum"),
    };

    let header = row![
        node_pin(PinSide::Left, None::<RowId>, space().width(1).height(1))
            .direction(PinDirection::Input)
            .disable_interactions(),
        glyph.size(14),
        text(&table.name).size(14).font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..iced::Font::DEFAULT
        }),
        space::horizontal(),
        text(kind).size(11).style(text::secondary),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let id = table.id;
    let header = container(header)
        .padding([0, 10])
        .center_y(HEADER)
        .width(Fill)
        .style(move |theme: &Theme| {
            let palette = theme.palette();
            let tint: Color = match id {
                TableId::State(_) => palette.primary.base.color,
                TableId::Struct(_) => palette.secondary.base.color,
                TableId::Enum(_) => palette.success.base.color,
            };
            container::Style {
                background: Some(tint.scale_alpha(0.28).into()),
                border: iced::border::rounded(iced::border::top(5)),
                ..container::Style::default()
            }
        });

    let divided = divided_at(table);
    let search = search.trim().to_lowercase();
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
        rows.push(field(table.id, row, found));
    }
    if table.rows.is_empty() {
        rows.push(
            container(text("Nothing yet").size(12).style(text::secondary))
                .padding([0, 10])
                .center_y(ROW)
                .boxed(),
        );
    }

    column![header, column(rows), space().height(FOOT)]
        .width(Length::Fixed(WIDTH))
        .boxed()
}

fn field<'a>(table: TableId, row: &'a Row, found: bool) -> Element<'a, Message> {
    let made = matches!(row.id, RowId::Widget(..));
    // What a variant carries sits under it.
    let inset = match row.id {
        RowId::VariantField(..) => 26.0,
        _ => 10.0,
    };

    let name = text(&row.name).size(13).wrapping(text::Wrapping::None);
    let name = if made { name.style(text::secondary) } else { name };
    // A widget's types are Rust, where the path is the least of it.
    let label = match made {
        true => short(&row.type_label),
        false => row.type_label.clone(),
    };
    let ty = text(label)
        .size(12)
        .font(iced::Font::MONOSPACE)
        .wrapping(text::Wrapping::None)
        .style(text::secondary);

    let line = iced::widget::row![
        container(name).clip(true).width(Length::FillPortion(1)),
        container(ty)
            .clip(true)
            .align_right(Length::FillPortion(1)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let line = container(line)
        .padding(iced::Padding::from([0.0, 10.0]).left(inset))
        .center_y(ROW)
        .width(Fill)
        .style(move |theme: &Theme| container::Style {
            background: found.then(|| theme.palette().warning.base.color.scale_alpha(0.25).into()),
            ..container::Style::default()
        });

    if let (TableId::State(view), RowId::Widget(widget, _)) = (table, row.id) {
        return button(line)
            .padding(0)
            .style(button::text)
            .on_press(Message::OpenWidget(view, widget))
            .boxed();
    }

    if row.target().is_some() {
        return node_pin(PinSide::Right, Some(row.id), line)
            .direction(PinDirection::Output)
            .disable_interactions()
            .boxed();
    }

    line.boxed()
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
