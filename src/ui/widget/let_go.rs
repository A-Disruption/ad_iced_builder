//! Tells a widget that the mouse button is up again, when a list that opened
//! under the cursor is the only one that hears of it.

use iced::advanced::widget::{self, Meta, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

/// Ends a press on `content` once `is_open`, so that a tree does not go on to
/// drag the row whose button opened a list.
pub fn let_go<'a, Message: 'a>(content: Element<'a, Message>, is_open: bool) -> Element<'a, Message> {
    iced::Widget::boxed(LetGo { content, is_open })
}

struct LetGo<'a, Message> {
    content: Element<'a, Message>,
    is_open: bool,
}

/// Whether it was open before.
#[derive(Default)]
struct State(bool);

impl<Message> Meta for LetGo<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for LetGo<'_, Message> {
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
        let was_open = std::mem::replace(&mut tree.state.downcast_mut::<State>().0, self.is_open);
        let content = &mut tree.children[0];
        if self.is_open && !was_open {
            let up = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
            self.content.update(content, &up, layout, cursor, renderer, shell, viewport);
        }
        self.content.update(content, event, layout, cursor, renderer, shell, viewport);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_ends_when_a_list_opens() {
        crate::command::draw_without_graphics_card();
        let heard = |is_open| {
            let area = iced::widget::mouse_area(iced::widget::space().width(100).height(100)).on_release(());
            let mut ui = iced_test::Simulator::new(let_go(iced::Widget::boxed(area), is_open));
            ui.point_at(iced::Point::new(10.0, 10.0));
            let moved = || Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(10.0, 10.0) });
            let _ = ui.simulate([moved(), moved()]);
            ui.into_messages().count()
        };
        assert_eq!(heard(true), 1);
        assert_eq!(heard(false), 0);
    }
}
