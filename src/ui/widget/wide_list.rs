//! A pick list whose open list is as wide as what is in it.
//!
//! iced opens a list as wide as the closed one, which in a node or a column
//! is too narrow for most of what there is to choose from.

use iced::advanced::widget::{self, Meta, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer, text};
use iced::{Event, Length, Pixels, Rectangle, Renderer, Size, Theme, Vector};

/// Space for the scrollbar of a long list.
pub(super) const SCROLLBAR: f32 = 14.0;
/// How close to the edge of the window a list may come.
const MARGIN: f32 = 8.0;
/// How many of the longest names are measured.
const MEASURED: usize = 4;

/// Opens `list` wide enough for the names in it.
pub fn wide_list<L>(list: L, names: Vec<String>, text_size: f32, padding: f32) -> WideList<L> {
    WideList { list, names: longest(names), text_size, padding }
}

/// Few are the widest, and measuring hundreds takes a while.
pub(super) fn longest(mut names: Vec<String>) -> Vec<String> {
    names.sort_by_key(|name| std::cmp::Reverse(name.chars().count()));
    names.truncate(MEASURED);
    names
}

pub struct WideList<L> {
    list: L,
    names: Vec<String>,
    text_size: f32,
    padding: f32,
}

#[derive(Default)]
struct State {
    names: Vec<String>,
    width: f32,
}

/// Where a list goes that is `wanted` wide: under the closed one, but inside
/// the window.
pub(super) fn place(x: f32, closed: f32, wanted: f32, window: f32) -> (f32, f32) {
    let width = closed.max(wanted.min(window - 2.0 * MARGIN));
    if width <= closed {
        return (x, closed);
    }
    (x.min(window - MARGIN - width).max(MARGIN.min(x)), width)
}

pub(super) fn measure(name: &str, size: f32, renderer: &Renderer) -> f32 {
    use text::{Paragraph as _, Renderer as _};

    type Paragraph = <Renderer as text::Renderer>::Paragraph;
    Paragraph::with_text(text::Text {
        content: name,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font: renderer.font(),
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
        ellipsis: text::Ellipsis::None,
        hint_factor: None,
    })
    .min_width()
}

impl<L: Meta> Meta for WideList<L> {
    fn is_void(&self) -> bool {
        self.list.is_void()
    }
}

impl<Message, L: Widget<Message, Theme, Renderer>> Widget<Message, Theme, Renderer> for WideList<L> {
    fn size(&self) -> Size<Length> {
        self.list.size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut [&mut self.list]);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.list.layout(&mut tree.children[0], renderer, limits);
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
        self.list.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.list.operate(&mut tree.children[0], layout, viewport, renderer, operation);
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
        self.list.update(&mut tree.children[0], event, layout, cursor, renderer, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.list.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'a, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        if state.names != self.names {
            let widths = self.names.iter().map(|name| measure(name, self.text_size, renderer));
            state.width = widths.fold(0.0, f32::max).ceil();
            state.names = self.names.clone();
        }

        // The list opens under what it takes to be itself, and as wide.
        let bounds = layout.bounds();
        let wanted = state.width + 2.0 * self.padding + SCROLLBAR;
        let (x, width) = place(bounds.x + translation.x, bounds.width, wanted, window.width);
        let wide = Layout::new(Size::new(width, bounds.height))
            .move_to(iced::Point::new(x - translation.x, bounds.y));
        self.list.overlay(&mut tree.children[0], wide, renderer, viewport, translation, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_as_wide_as_its_names_and_stays_in_the_window() {
        // Everything fits already.
        assert_eq!(place(100.0, 200.0, 150.0, 1000.0), (100.0, 200.0));
        assert_eq!(place(100.0, 200.0, 350.0, 1000.0), (100.0, 350.0));
        // Too close to the edge.
        assert_eq!(place(800.0, 150.0, 350.0, 1000.0), (642.0, 350.0));
        // Wider than the window.
        assert_eq!(place(100.0, 200.0, 5000.0, 1000.0), (8.0, 984.0));
    }
}
