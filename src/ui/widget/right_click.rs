//! Says where something was right-clicked, also where the right button does
//! something of its own when it is dragged, as a node graph does.

use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// How far the cursor may stray for it to be a click still.
const STRAY: f32 = 5.0;

pub fn right_click<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_click: impl Fn(Point) -> Message + 'a,
) -> Element<'a, Message> {
    iced::Widget::boxed(RightClick { content: content.into(), on_click: Box::new(on_click) })
}

struct RightClick<'a, Message> {
    content: Element<'a, Message>,
    on_click: Box<dyn Fn(Point) -> Message + 'a>,
}

/// Where the button went down.
#[derive(Default)]
struct State(Option<Point>);

impl<Message> widget::Meta for RightClick<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for RightClick<'_, Message> {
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
                if let Some(at) = state.0.take() {
                    shell.publish((self.on_click)(Point::new(at.x - bounds.x, at.y - bounds.y)));
                }
            }
            _ => {}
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
