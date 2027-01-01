//! What a node graph gets wrong by itself: it keeps the right button for
//! dragging, and takes shortcuts from the text fields in its nodes.

use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::{Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced_nodegraph::{ComboKey, KeyAction, KeyCombo, Keymap};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// How far the cursor may stray for it to be a click still.
const STRAY: f32 = 5.0;

/// Keys that no keyboard has stand in for the shortcuts that text fields have
/// too, so that the graph hears of those only from here.
const SELECT_ALL: Named = Named::F34;
const CLONE: Named = Named::F35;

/// The shortcuts for a graph in a [`graph_canvas`].
pub fn graph_keys() -> Keymap {
    let only = |key| Some(KeyCombo::bare(ComboKey::Named(key)));
    Keymap { select_all: only(SELECT_ALL), clone_selection: only(CLONE), ..Keymap::default() }
}

/// Holds a graph that goes by [`graph_keys`], and says where it was
/// right-clicked: on the graph, and in the window.
pub fn graph_canvas<'a, Message: 'a>(
    graph: Element<'a, Message>,
    on_right_click: Option<fn(Point, Point) -> Message>,
) -> Element<'a, Message> {
    iced::Widget::boxed(GraphCanvas { content: graph, on_right_click })
}

/// Finds out whether something in the graph is being typed in.
struct Typing(bool);

impl Operation for Typing {
    fn focusable(&mut self, _: Option<&widget::Id>, _: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
}

/// What the graph is told of a shortcut that is meant for it.
fn meant_for_graph(event: &Event) -> Option<Event> {
    let usual = Keymap::default();
    let mut event = event.clone();
    let Event::Keyboard(keyboard::Event::KeyPressed { key, physical_key, modifiers, .. }) = &mut event
    else {
        return None;
    };
    let stands_in = match usual.key_action(key, *physical_key, *modifiers)? {
        KeyAction::SelectAll => SELECT_ALL,
        KeyAction::CloneSelection => CLONE,
        _ => return None,
    };
    *key = Key::Named(stands_in);
    *modifiers = keyboard::Modifiers::empty();
    Some(event)
}

struct GraphCanvas<'a, Message> {
    content: Element<'a, Message>,
    on_right_click: Option<fn(Point, Point) -> Message>,
}

/// Where the button went down.
#[derive(Default)]
struct State(Option<Point>);

impl<Message> widget::Meta for GraphCanvas<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for GraphCanvas<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut [&mut self.content]);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(&mut tree.children[0], renderer, limits);
        tree.size = tree.children[0].size;
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content.operate(&mut tree.children[0], layout, viewport, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                state.0 = cursor.position_over(bounds);
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let near = |from: &Point| cursor.position().is_some_and(|at| at.distance(*from) <= STRAY);
                state.0 = state.0.filter(near);
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)) => {
                if let Some(at) = state.0.take()
                    && let Some(on_right_click) = self.on_right_click
                {
                    shell.publish(on_right_click(Point::new(at.x - bounds.x, at.y - bounds.y), at));
                }
            }
            _ => {}
        }
        // A field outside of the graph may have used it already.
        if !shell.is_event_captured()
            && let Some(event) = meant_for_graph(event)
        {
            let mut typing = Typing(false);
            self.content.operate(&mut tree.children[0], layout, viewport, renderer, &mut typing);
            if !typing.0 {
                self.content.update(&mut tree.children[0], &event, layout, cursor, renderer, shell, viewport);
                return;
            }
        }
        // It has to hear of the release as well, or it would go on dragging.
        self.content.update(&mut tree.children[0], event, layout, cursor, renderer, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.overlay(&mut tree.children[0], layout, renderer, viewport, translation, window)
    }
}
