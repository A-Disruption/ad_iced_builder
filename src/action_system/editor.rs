//! The page flows are made on: the list of them, and the one that is open.
//!
//! `iced_nodegraph` draws the nodes and reports what the user asks for;
//! [`update`] is the only place that changes a flow.

use super::flow::{AppFlow, NodeKind, TRIGGER, Trigger, Value, Wire};
use super::node_body::{self, Choices, Codes, NODE_WIDTH};
use crate::logic::flows::{values_mut, values_of};
use crate::logic::Run;
use iced::Widget as _;
use crate::ui;
use crate::ui::widget::{button, checkbox, column, container, row, rule, scrollable, space, text, text_editor, text_input, graph_canvas, graph_keys};
use iced::{Alignment, Element, Length, Point, Vector};
use iced_nodegraph::prelude::*;
use uuid::Uuid;

/// Where a wire attaches to a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pin {
    In,
    Way(usize),
}

/// The names `iced_nodegraph` uses for things.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlowIds;

impl Ids for FlowIds {
    type NodeId = u64;
    type PinId = Pin;
    type EdgeId = Wire;
    type AnchorId = usize;
    type Payload = ();
}

#[derive(Debug, Clone)]
pub enum Message {
    // The list.
    Opened(Uuid),
    Added,
    Deleted(Uuid),
    Renamed(String),
    Enabled(bool),

    // The canvas.
    Connected(PinRef<FlowIds>, PinRef<FlowIds>),
    Disconnected(PinRef<FlowIds>, PinRef<FlowIds>),
    WiresDeleted(Vec<Wire>),
    Moved(Vector, Vec<u64>),
    NodesDeleted(Vec<u64>),
    NodesCloned(Vec<u64>),
    CameraMoved(Point, f32),

    // The palette.
    /// Somewhere on the canvas, and where that is in the window.
    PaletteOpened(Point, Point),
    /// Without a place: the node goes where there is room.
    AddNode,
    PaletteClosed,
    Filtered(String),
    Picked(NodeKind),

    // The nodes.
    /// A node as it should be.
    Edited(u64, NodeKind),
    /// The same, with one way out less.
    WayRemoved(u64, usize, NodeKind),
    /// The same, with one more before the last.
    WayAdded(u64, NodeKind),
    /// The same, with ways that have nothing to do with the old ones.
    Rearmed(u64, NodeKind),
    /// Something done to the Rust in a node, by its place there.
    Coded(u64, usize, text_editor::Action),
    TriggerSet(Trigger),
    TriggerWayRemoved(usize, Trigger),
}

/// What the page keeps for itself.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    open: Option<Uuid>,
    palette: Option<Palette>,
    /// The Rust in the nodes of the open flow, each with its cursor.
    code: Codes,
}

#[derive(Debug, Clone)]
struct Palette {
    /// Where it was asked for in the window, if that was somewhere.
    at: Option<Point>,
    /// Where the node goes.
    world: Point,
    filter: String,
}

impl Editor {
    /// Reads the Rust in the open flow again, where something else changed it.
    pub fn follow(&mut self, flows: &[AppFlow]) {
        let nodes = self.open(flows).into_iter().flat_map(|flow| {
            flow.nodes.iter().flat_map(|node| {
                let whole = match &node.kind {
                    NodeKind::Rust(code) => Some(((flow.id, node.id, 0), code)),
                    _ => None,
                };
                let values = values_of(&node.kind).into_iter().enumerate();
                whole.into_iter().chain(values.filter_map(|(at, value)| match value {
                    Value::Formula(code) => Some(((flow.id, node.id, at), code)),
                    _ => None,
                }))
            })
        });
        let nodes: Vec<_> = nodes.collect();
        self.code.retain(|id, _| nodes.iter().any(|(other, _)| other == id));
        for (id, code) in nodes {
            let same = |held: &text_editor::Content| held.text().trim_end() == code.trim_end();
            if !self.code.get(&id).is_some_and(same) {
                self.code.insert(id, text_editor::Content::with_text(code));
            }
        }
    }

    /// The flow that is open: the one that was chosen, or else the first.
    pub fn open<'f>(&self, flows: &'f [AppFlow]) -> Option<&'f AppFlow> {
        flows.iter().find(|flow| Some(flow.id) == self.open).or(flows.first())
    }
}

/// Makes a change. Returns whether the project is another one now.
pub fn update(
    flows: &mut Vec<AppFlow>,
    editor: &mut Editor,
    choices: &Choices,
    message: Message,
) -> bool {
    let changed = change(flows, editor, choices, message);
    editor.follow(flows);
    changed
}

fn change(
    flows: &mut Vec<AppFlow>,
    editor: &mut Editor,
    choices: &Choices,
    message: Message,
) -> bool {
    match message {
        Message::Opened(id) => {
            editor.open = Some(id);
            editor.palette = None;
            return false;
        }
        Message::Added => {
            let name = std::iter::once("New flow".to_string())
                .chain((2..).map(|number| format!("New flow {number}")))
                .find(|name| flows.iter().all(|flow| flow.name != *name))
                .expect("there is always another number");
            let trigger = Trigger::all().swap_remove(0);
            flows.push(AppFlow::new(name, trigger));
            editor.open = flows.last().map(|flow| flow.id);
            return true;
        }
        Message::Deleted(id) => {
            flows.retain(|flow| flow.id != id);
            return true;
        }
        _ => {}
    }

    let open = editor.open(flows).map(|flow| flow.id);
    let Some(flow) = flows.iter_mut().find(|flow| Some(flow.id) == open) else {
        return false;
    };
    match message {
        Message::Renamed(name) => flow.name = name,
        Message::Enabled(on) => flow.enabled = on,

        Message::Connected(from, to) => {
            let wire = match (from.pin_id, to.pin_id) {
                (Pin::Way(way), Pin::In) => Wire { from: from.node_id, way, to: to.node_id },
                (Pin::In, Pin::Way(way)) => Wire { from: to.node_id, way, to: from.node_id },
                _ => return false,
            };
            flow.connect(wire);
        }
        Message::Disconnected(from, to) => {
            let before = flow.wires.len();
            flow.wires.retain(|wire| {
                let ends = [(wire.from, Pin::Way(wire.way)), (wire.to, Pin::In)];
                !(ends.contains(&(from.node_id, from.pin_id))
                    && ends.contains(&(to.node_id, to.pin_id)))
            });
            return flow.wires.len() != before;
        }
        Message::WiresDeleted(wires) => flow.wires.retain(|wire| !wires.contains(wire)),
        Message::Moved(by, ids) => {
            if ids.contains(&TRIGGER) {
                flow.trigger_position = flow.trigger_position + by;
            }
            for node in flow.nodes.iter_mut().filter(|node| ids.contains(&node.id)) {
                node.position = node.position + by;
            }
        }
        Message::NodesDeleted(ids) => flow.remove(&ids),
        Message::NodesCloned(ids) => {
            for id in ids {
                // Set off, so that it can be seen to be another one.
                if let Some(node) = flow.node(id).cloned() {
                    flow.add(node.kind, node.position + Vector::new(24.0, 24.0));
                }
            }
        }
        Message::CameraMoved(position, zoom) => {
            flow.camera = position;
            flow.zoom = zoom;
            return false;
        }

        Message::PaletteOpened(at, in_window) => {
            let world = on_canvas(flow, at);
            editor.palette = Some(Palette { at: Some(in_window), world, filter: String::new() });
            return false;
        }
        Message::AddNode => {
            let at = Point::new(24.0, 24.0);
            let world = room(flow, on_canvas(flow, at));
            editor.palette = Some(Palette { at: None, world, filter: String::new() });
            return false;
        }
        Message::PaletteClosed => {
            editor.palette = None;
            return false;
        }
        Message::Filtered(filter) => {
            if let Some(palette) = &mut editor.palette {
                palette.filter = filter;
            }
            return false;
        }
        Message::Picked(kind) => {
            let Some(palette) = editor.palette.take() else {
                return false;
            };
            flow.add(kind, palette.world);
        }

        Message::Edited(id, kind) => {
            let Some(node) = flow.node_mut(id) else { return false };
            node.kind = kind;
            keep_ways(flow, id, choices);
        }
        Message::WayRemoved(id, way, kind) => {
            let Some(node) = flow.node_mut(id) else { return false };
            node.kind = kind;
            flow.without_way(id, way);
        }
        Message::WayAdded(id, kind) => {
            let last = node_body::ways(flow, id, choices).saturating_sub(1);
            let Some(node) = flow.node_mut(id) else { return false };
            node.kind = kind;
            for wire in &mut flow.wires {
                if wire.from == id && wire.way == last {
                    wire.way += 1;
                }
            }
            keep_ways(flow, id, choices);
        }
        Message::Rearmed(id, kind) => {
            let Some(node) = flow.node_mut(id) else { return false };
            node.kind = kind;
            flow.wires.retain(|wire| wire.from != id);
        }
        Message::Coded(id, at, action) => {
            let edits = action.is_edit();
            let Some(content) = editor.code.get_mut(&(flow.id, id, at)) else { return false };
            content.perform(action);
            let Some(node) = flow.node_mut(id).filter(|_| edits) else { return false };
            let written = content.text().trim_end().to_string();
            if let NodeKind::Rust(code) = &mut node.kind {
                *code = written;
            } else if let Some(Value::Formula(code)) = values_mut(&mut node.kind).into_iter().nth(at) {
                *code = written;
            }
            keep_ways(flow, id, choices);
        }
        Message::TriggerSet(trigger) => {
            flow.trigger = trigger;
            keep_ways(flow, TRIGGER, choices);
        }
        Message::TriggerWayRemoved(way, trigger) => {
            flow.trigger = trigger;
            flow.without_way(TRIGGER, way);
        }
        Message::Opened(_) | Message::Added | Message::Deleted(_) => {}
    }
    true
}

/// About as high as a small node.
const NODE_HEIGHT: f32 = 140.0;

/// The place on the canvas that is at a point on the screen.
fn on_canvas(flow: &AppFlow, at: Point) -> Point {
    Point::new(at.x / flow.zoom - flow.camera.x, at.y / flow.zoom - flow.camera.y)
}

/// The first place from one on, going down, that no node is close to.
fn room(flow: &AppFlow, mut at: Point) -> Point {
    let nodes = || flow.nodes.iter().map(|node| node.position).chain([flow.trigger_position]);
    while let Some(taken) = nodes()
        .filter(|node| (node.x - at.x).abs() < NODE_WIDTH && (node.y - at.y).abs() < NODE_HEIGHT)
        .max_by(|a, b| a.y.total_cmp(&b.y))
    {
        at.y = taken.y + NODE_HEIGHT;
    }
    at
}

/// Drops the wires of ways a node does not have any more.
fn keep_ways(flow: &mut AppFlow, id: u64, choices: &Choices) {
    let ways = node_body::ways(flow, id, choices);
    flow.wires.retain(|wire| wire.from != id || wire.way < ways);
}

/// `run` knows what does not work.
pub fn view<'a>(
    flows: &'a [AppFlow],
    editor: &'a Editor,
    choices: &'a Choices,
    run: &'a Run,
) -> Element<'a, Message> {
    let open = editor.open(flows);
    let list = flows.iter().map(|flow| {
        let selected = open.is_some_and(|open| open.id == flow.id);
        let what = match (flow.enabled, run.problems_in(flow.id).count()) {
            (false, _) => text("Off").style(text::secondary),
            (true, 0) => text(flow.trigger.label()).style(text::secondary),
            (true, 1) => text("1 problem").style(text::danger),
            (true, n) => text(format!("{n} problems")).style(text::danger),
        };
        button(column![text(&flow.name).size(ui::BODY), what.size(ui::SMALL)].spacing(2))
            .on_press(Message::Opened(flow.id))
            .style(button::choice(selected))
            .width(Length::Fill)
            .boxed()
    });
    let list = container(
        column![
            button(
                row![crate::icon::plus().size(ui::BODY), text("New flow")]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .style(button::secondary)
            .on_press(Message::Added)
            .width(Length::Fill),
            scrollable(column(list).spacing(2)).height(Length::Fill),
        ]
        .spacing(8),
    )
    .padding(8)
    .width(Length::Fixed(200.0))
    .height(Length::Fill);

    let page: Element<'a, Message> = match open {
        Some(flow) => column![bar(flow), canvas(flow, editor, choices, run)].boxed(),
        None => container(
            text("A flow says what happens when a button is pressed, when time passes, or when the application starts.")
                .size(ui::BODY),
        )
        .center(Length::Fill)
        .boxed(),
    };
    row![list, rule::vertical(1), page].boxed()
}

/// The open flow's name and switches.
fn bar<'a>(flow: &'a AppFlow) -> Element<'a, Message> {
    container(
        row![
            text_input("Name", &flow.name)
                .id("flow name")
                .on_input(Message::Renamed)
                .width(Length::Fixed(240.0)),
            checkbox(flow.enabled).label("On").on_toggle(Message::Enabled),
            space::horizontal(),
            button(text("Add node").size(ui::SMALL)).on_press(Message::AddNode).style(button::secondary),
            text("or right-click").size(ui::SMALL).style(text::secondary),
            button(text("Delete flow").size(ui::SMALL))
                .on_press(Message::Deleted(flow.id))
                .style(button::text),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(8)
    .boxed()
}

fn canvas<'a>(
    flow: &'a AppFlow,
    editor: &'a Editor,
    choices: &'a Choices,
    run: &'a Run,
) -> Element<'a, Message> {
    let mut graph = NodeGraph::<'a, FlowIds, Message>::new()
        .keymap(graph_keys())
        .camera(flow.camera, flow.zoom)
        .on_connect(Message::Connected)
        .on_disconnect(Message::Disconnected)
        .on_move(Message::Moved)
        .on_delete(Message::NodesDeleted)
        .on_clone(Message::NodesCloned)
        .on_edge_delete(Message::WiresDeleted)
        .on_camera(Message::CameraMoved)
        .can_connect(|from, to| from.direction() != to.direction());

    let body = node_body::trigger_body(flow, choices);
    let put = |id, at, title, body| {
        let mut wrong: Vec<_> = run.problems_in(flow.id).filter(|(node, _)| *node == id).collect();
        wrong.dedup();
        let is_wrong = !wrong.is_empty();
        node(id, at, card(title, body, wrong)).style(move |theme: &iced::Theme, status| {
            let mut style = iced_nodegraph::style::default_node_style(theme, status);
            if is_wrong {
                style.border_color = theme.palette().danger.base.color.into();
            }
            style
        })
    };
    graph = graph.push_node(put(TRIGGER, flow.trigger_position, "Trigger", body));
    for data in &flow.nodes {
        let body = node_body::body(data, flow, choices, &editor.code);
        graph = graph.push_node(put(data.id, data.position, data.kind.label(), body));
    }
    for wire in &flow.wires {
        let there = wire.to != TRIGGER && flow.node(wire.to).is_some();
        if there && wire.way < node_body::ways(flow, wire.from, choices) {
            graph = graph.push_edge(edge(
                *wire,
                PinRef::new(wire.from, Pin::Way(wire.way)),
                PinRef::new(wire.to, Pin::In),
            ));
        }
    }

    // The canvas keeps the right button to itself, for dragging it around.
    let canvas = graph_canvas(graph.boxed(), Some(Message::PaletteOpened));
    let Some(palette) = &editor.palette else {
        return canvas;
    };
    let list = widgets::layer::layer(palette_list(palette))
        .dismiss_on_outside_press(true)
        .dismiss_on_escape(true)
        .on_dismiss(Message::PaletteClosed)
        .padding(0.0);
    // Without a place it is in the middle of the window.
    let list = match palette.at {
        Some(at) => list.at(at),
        None => list,
    };
    iced::widget::stack![canvas, list].boxed()
}

fn card<'a>(
    title: &'a str,
    body: Element<'a, Message>,
    wrong: Vec<(u64, &'a str)>,
) -> Element<'a, Message> {
    let wrong = wrong.into_iter().map(|(_, why)| {
        container(text(why).size(ui::SMALL).style(text::danger)).padding([0, 18]).boxed()
    });
    // In line with what is under it, between the pins.
    let title = container(text(title).size(ui::BODY).font(iced::Font {
        weight: iced::font::Weight::Semibold,
        ..iced::Font::DEFAULT
    }))
    .padding([0.0, node_body::GUTTER + 4.0]);
    container(column![title, body].spacing(8).extend(wrong))
        .padding([10, 4])
        .width(Length::Fixed(NODE_WIDTH))
        .boxed()
}

fn palette_list<'a>(palette: &'a Palette) -> Element<'a, Message> {
    let wanted = palette.filter.to_lowercase();
    let kinds = NodeKind::all().into_iter().filter(|kind| {
        [kind.label(), kind.description()].iter().any(|text| text.to_lowercase().contains(&wanted))
    });
    let kinds = kinds.map(|kind| {
        button(column![text(kind.label()).size(ui::BODY), text(kind.description()).size(ui::SMALL).style(text::secondary)])
            .on_press(Message::Picked(kind))
            .style(button::text)
            .width(Length::Fill)
            .boxed()
    });
    container(
        column![
            text_input("Search", &palette.filter).on_input(Message::Filtered).size(ui::BODY),
            column(kinds).spacing(2),
        ]
        .spacing(6),
    )
    .padding(8)
    .width(Length::Fixed(240.0))
    .style(container::floating)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_system::flow::{Change, ItemChange, Test, Which};

    /// What is typed in each place ends up there, and nowhere else.
    #[test]
    fn a_formula_is_typed_where_it_belongs() {
        let formula = || Value::Formula("a".to_string());
        let item = || ItemChange { field: None, value: formula() };
        let kinds = [
            (NodeKind::Set(vec![Change { field: None, value: formula() }; 2]), 2),
            (NodeKind::If { tests: vec![Test { left: formula(), right: formula(), ..Test::default() }; 2], any: false }, 4),
            (NodeKind::Match { on: formula(), arms: Vec::new() }, 1),
            (NodeKind::Make { of: None, name: String::new(), fields: vec![item(), item()] }, 2),
            (NodeKind::AddItem { list: None, value: formula() }, 1),
            (NodeKind::ChangeItem { list: None, which: Which::At(formula()), changes: vec![item()] }, 2),
            (NodeKind::RemoveItem { list: None, which: Which::With(None, formula()) }, 1),
        ];
        for (kind, places) in kinds {
            let mut flow = AppFlow::new("a", Trigger::Start);
            let node = flow.then(TRIGGER, 0, kind);
            let (mut flows, mut editor) = (vec![flow], Editor::default());
            editor.follow(&flows);
            for at in 0..places {
                let code = |flows: &[AppFlow]| -> Vec<Value> {
                    values_of(&flows[0].nodes[0].kind).into_iter().cloned().collect()
                };
                let mut wanted = code(&flows);
                wanted[at] = Value::Formula("b\na".to_string());
                let typed = [text_editor::Edit::Insert('b'), text_editor::Edit::Enter];
                for edit in typed {
                    let action = text_editor::Action::Edit(edit);
                    assert!(update(&mut flows, &mut editor, &Choices::default(), Message::Coded(node, at, action)));
                }
                assert_eq!(code(&flows), wanted);
            }
            // Going along a formula does not change it.
            let along = text_editor::Action::Move(text_editor::Motion::Right);
            assert!(!update(&mut flows, &mut editor, &Choices::default(), Message::Coded(node, 0, along)));
        }
    }

    fn edited(flows: &mut Vec<AppFlow>, editor: &mut Editor, messages: Vec<Message>) {
        for message in messages {
            update(flows, editor, &Choices::default(), message);
        }
    }

    fn pin(node: u64, pin: Pin) -> PinRef<FlowIds> {
        PinRef::new(node, pin)
    }

    #[test]
    fn a_node_lands_where_the_canvas_was_pressed() {
        let (mut flows, mut editor) = (Vec::new(), Editor::default());
        edited(
            &mut flows,
            &mut editor,
            vec![
                Message::Added,
                Message::CameraMoved(Point::new(100.0, 50.0), 2.0),
                Message::PaletteOpened(Point::new(200.0, 100.0), Point::ORIGIN),
                Message::Picked(NodeKind::GoTo(None)),
            ],
        );
        assert_eq!(flows[0].nodes[0].position, Point::ORIGIN);
        assert!(editor.palette.is_none());
    }

    /// With a real press, as the canvas uses the right button, too.
    #[test]
    fn a_right_click_opens_the_palette_and_a_drag_does_not() {
        use iced::{Event, mouse};

        crate::command::draw_without_graphics_card();
        let (mut flows, mut editor) = (Vec::new(), Editor::default());
        edited(&mut flows, &mut editor, vec![Message::Added]);
        let sent = |editor: &Editor, to: Point| -> Vec<Message> {
            let (choices, run) = (Choices::default(), Run::default());
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                [1200.0, 800.0],
                view(&flows, editor, &choices, &run),
            );
            let from = Point::new(700.0, 600.0);
            ui.point_at(from);
            let press = mouse::Event::ButtonPressed(mouse::Button::Right);
            let _ = ui.simulate([mouse::Event::CursorMoved { position: from }, press].map(Event::Mouse));
            ui.point_at(to);
            let release = mouse::Event::ButtonReleased(mouse::Button::Right);
            let _ = ui.simulate([mouse::Event::CursorMoved { position: to }, release].map(Event::Mouse));
            ui.into_messages().collect()
        };
        let opens = |message: &Message| matches!(message, Message::PaletteOpened(at, _) if at.x < 700.0);
        assert!(sent(&editor, Point::new(702.0, 601.0)).iter().any(opens));
        let dragged = sent(&editor, Point::new(800.0, 650.0));
        assert!(!dragged.iter().any(opens));
        assert!(dragged.iter().any(|message| matches!(message, Message::CameraMoved(..))));
    }

    /// Ctrl+A and Ctrl+D are a field's while it is typed in, and the
    /// canvas's when not.
    #[test]
    fn shortcuts_typed_in_a_field_leave_the_nodes_alone() {
        use iced::{Event, keyboard, mouse};
        use keyboard::key::{Code, Physical};

        crate::command::draw_without_graphics_card();
        let (mut flows, mut editor) = (Vec::new(), Editor::default());
        edited(&mut flows, &mut editor, vec![Message::Added]);
        let rust = NodeKind::Rust("over there".to_string());
        let at = Message::PaletteOpened(Point::new(350.0, 60.0), Point::ORIGIN);
        edited(&mut flows, &mut editor, vec![at, Message::Picked(rust)]);
        let node = flows[0].nodes[0].id;
        // Deletes what is selected afterwards, to see what that is.
        let selected = |click: Option<Point>, name: bool| -> Vec<u64> {
            let (choices, run) = (Choices::default(), Run::default());
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                [1200.0, 800.0],
                view(&flows, &editor, &choices, &run),
            );
            if name {
                ui.click(iced_test::selector::id("flow name")).unwrap();
            }
            if let Some(at) = click {
                ui.point_at(at);
                let _ = ui.simulate(iced_test::simulator::click());
            }
            let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: Point::new(700.0, 700.0) })]);
            let press = |key: keyboard::Key, code, modifiers| {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    modified_key: key.clone(),
                    key,
                    physical_key: Physical::Code(code),
                    location: keyboard::Location::Standard,
                    modifiers,
                    text: None,
                    repeat: false,
                })
            };
            let _ = ui.simulate([press(keyboard::Key::Character("a".into()), Code::KeyA, keyboard::Modifiers::COMMAND)]);
            let _ = ui.simulate([press(keyboard::Key::Character("d".into()), Code::KeyD, keyboard::Modifiers::COMMAND)]);
            ui.into_messages()
                .find_map(|message| match message {
                    Message::NodesCloned(ids) => Some(ids),
                    _ => None,
                })
                .unwrap_or_default()
        };
        assert!(selected(None, false).contains(&node));
        assert!(selected(None, true).is_empty());
        // Down the node, past its title: the code is somewhere there.
        let down = |y: u16| Point::new(200.0 + 350.0 + 120.0, f32::from(y));
        let typed: Vec<u16> = (100..260).step_by(8).filter(|y| selected(Some(down(*y)), false).is_empty()).collect();
        assert!((2..15).contains(&typed.len()), "{typed:?}");
    }

    /// The canvas is not in the corner of the window.
    #[test]
    fn the_palette_opens_under_the_mouse() {
        crate::command::draw_without_graphics_card();
        let (mut flows, mut editor) = (Vec::new(), Editor::default());
        let at = Message::PaletteOpened(Point::new(300.0, 20.0), Point::new(520.0, 70.0));
        edited(&mut flows, &mut editor, vec![Message::Added, at]);
        let (choices, run) = (Choices::default(), Run::default());
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            [1200.0, 800.0],
            view(&flows, &editor, &choices, &run),
        );
        let first = iced_test::selector::Bounded::bounds(&ui.find("Set state").unwrap());
        assert!((520.0..560.0).contains(&first.x) && (70.0..140.0).contains(&first.y), "{first:?}");
    }

    #[test]
    fn the_button_puts_nodes_where_there_is_room() {
        let (mut flows, mut editor) = (Vec::new(), Editor::default());
        let add = || vec![Message::AddNode, Message::Picked(NodeKind::GoTo(None))];
        edited(&mut flows, &mut editor, [vec![Message::Added], add(), add()].concat());
        let mut at: Vec<f32> = flows[0].nodes.iter().map(|node| node.position.y).collect();
        at.push(flows[0].trigger_position.y);
        at.sort_by(f32::total_cmp);
        assert!(at.windows(2).all(|two| two[1] - two[0] >= NODE_HEIGHT), "{at:?}");
    }

    #[test]
    fn a_way_out_has_one_wire_and_a_node_takes_many() {
        let mut flow = AppFlow::new("a", Trigger::Start);
        let first = flow.then(TRIGGER, 0, NodeKind::If { tests: Vec::new(), any: false });
        let second = flow.add(NodeKind::Run(None), Point::ORIGIN);
        let (mut flows, mut editor) = (vec![flow], Editor::default());
        edited(
            &mut flows,
            &mut editor,
            vec![
                Message::Connected(pin(first, Pin::Way(0)), pin(second, Pin::In)),
                // Drawn the other way round.
                Message::Connected(pin(second, Pin::In), pin(first, Pin::Way(1))),
                Message::Connected(pin(TRIGGER, Pin::Way(0)), pin(second, Pin::In)),
            ],
        );
        let to: Vec<_> = flows[0].wires.iter().map(|wire| (wire.from, wire.way, wire.to)).collect();
        assert_eq!(to, [(first, 0, second), (first, 1, second), (TRIGGER, 0, second)]);

        edited(&mut flows, &mut editor, vec![Message::NodesDeleted(vec![TRIGGER, second])]);
        assert!(flows[0].wires.is_empty());
        assert_eq!(flows[0].nodes.len(), 1);
    }

    #[test]
    fn wires_stay_with_their_values_when_a_match_changes() {
        let matched = |arms: &[&str]| NodeKind::Match {
            on: Value::Typed(String::new()),
            arms: arms.iter().map(|arm| arm.to_string()).collect(),
        };
        let mut flow = AppFlow::new("a", Trigger::Start);
        let node = flow.then(TRIGGER, 0, matched(&["a", "b"]));
        let ends: Vec<_> = (0..3).map(|way| flow.then(node, way, NodeKind::Run(None))).collect();
        let (mut flows, mut editor) = (vec![flow], Editor::default());

        edited(&mut flows, &mut editor, vec![Message::WayAdded(node, matched(&["a", "b", "c"]))]);
        let next = |flows: &[AppFlow], way| flows[0].next(node, way);
        assert_eq!([0, 1, 2, 3].map(|way| next(&flows, way)), [
            Some(ends[0]),
            Some(ends[1]),
            None,
            Some(ends[2])
        ]);

        edited(&mut flows, &mut editor, vec![Message::WayRemoved(node, 0, matched(&["b", "c"]))]);
        assert_eq!([0, 1, 2].map(|way| next(&flows, way)), [Some(ends[1]), None, Some(ends[2])]);
    }
}
