//! A pick list that is typed in to find something in it.
//!
//! What is typed while the list is open goes to the list, whatever else has
//! the keyboard's attention: the letters filter it, the arrows move through
//! it, Enter picks and Escape closes.

use super::pick_list;
use super::wide_list::{SCROLLBAR, measure, place};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{self, Meta, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::overlay::menu::{self, Menu};
use iced::{Element, Event, Length, Padding, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector, alignment, touch};
use std::rc::Rc;

const PADDING: Padding = Padding { top: 3.0, right: 6.0, bottom: 3.0, left: 6.0 };
/// Shown in an open list, where there is room.
const HINT: &str = "Type to filter";
/// Room for the arrow at the right.
const ARROW: f32 = 12.0;

/// A list of `names`, as wide as there is room for. `selected` is the name to
/// show, and its place in them if it has one. `on_pick` is given the place of
/// the one picked.
pub fn filter_list<'a, Message: 'a>(
    selected: Option<(String, Option<usize>)>,
    names: Vec<String>,
    placeholder: &str,
    text_size: f32,
    on_pick: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message> {
    let names: Rc<[String]> = names.into();
    let named = names.clone();
    iced::Widget::boxed(FilterList {
        selected,
        names,
        placeholder: placeholder.to_string(),
        text_size,
        on_pick: Box::new(on_pick),
        to_string: Box::new(move |at| named[*at].clone()),
        menu_style: Box::new(|theme| crate::design_system::moonveil::menu_style(super::moon(theme))),
    })
}

/// The places of the names that have every word of `typed` in them, each
/// somewhere else: `books b` is not any of the books.
fn matching(names: &[String], typed: &str) -> Vec<usize> {
    let typed = typed.to_lowercase();
    let has_all = |name: &String| {
        let mut left = name.to_lowercase();
        typed.split_whitespace().all(|word| {
            let found = left.contains(word);
            left = left.replacen(word, " ", 1);
            found
        })
    };
    (0..names.len()).filter(|at| has_all(&names[*at])).collect()
}

struct FilterList<'a, Message> {
    selected: Option<(String, Option<usize>)>,
    names: Rc<[String]>,
    placeholder: String,
    text_size: f32,
    on_pick: Box<dyn Fn(usize) -> Message + 'a>,
    to_string: Box<dyn Fn(&usize) -> String + 'a>,
    menu_style: menu::StyleFn<'a, Theme>,
}

#[derive(Default)]
struct State {
    menu: menu::State,
    is_open: bool,
    was_over: bool,
    typed: String,
    /// What the open list shows, and which of those is lit up.
    found: Vec<usize>,
    lit: Option<usize>,
    /// What the width was measured for.
    measured: Option<Rc<[String]>>,
    width: f32,
}

impl State {
    fn close(&mut self) {
        self.is_open = false;
        self.typed.clear();
    }
}

impl<Message> FilterList<'_, Message> {
    /// Returns whether the key was for the open list.
    fn key(&self, state: &mut State, event: &keyboard::Event, shell: &mut Shell<'_, Message>) -> bool {
        let keyboard::Event::KeyPressed { key, modifiers, text, .. } = event else {
            return false;
        };
        let found = matching(&self.names, &state.typed);
        let last = found.len().saturating_sub(1);
        match key {
            Key::Named(Named::Escape) => state.close(),
            Key::Named(Named::Enter) => {
                if let Some(at) = state.lit.and_then(|lit| found.get(lit)) {
                    shell.publish((self.on_pick)(*at));
                    state.close();
                }
            }
            Key::Named(Named::ArrowDown) => state.lit = Some(state.lit.map_or(0, |lit| lit + 1).min(last)),
            Key::Named(Named::ArrowUp) => state.lit = Some(state.lit.unwrap_or(0).saturating_sub(1).min(last)),
            Key::Named(Named::Backspace) => {
                state.typed.pop();
                state.lit = Some(0);
            }
            // Not for the node that the list is in.
            Key::Named(Named::Delete) => {}
            _ => {
                let plain = !modifiers.command() && !modifiers.alt();
                let letters = text.iter().flat_map(|text| text.chars()).filter(|c| plain && !c.is_control());
                let letters: String = letters.collect();
                if letters.is_empty() {
                    return false;
                }
                state.typed.push_str(&letters);
                state.lit = Some(0);
            }
        }
        true
    }
}

impl<Message> Meta for FilterList<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for FilterList<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let line = f32::from(renderer.line_height().to_absolute(Pixels(self.text_size)));
        tree.size = limits.width(Length::Fill).shrink(PADDING).resolve(
            Length::Fill,
            Length::Shrink,
            Size::new(0.0, line),
        )
        .expand(PADDING);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let is_over = cursor.is_over(layout.bounds());
        if state.was_over != is_over {
            state.was_over = is_over;
            shell.request_redraw();
        }

        let used = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let was_open = state.is_open;
                if was_open {
                    // The list itself takes the presses that are on it.
                    state.close();
                } else if is_over {
                    state.is_open = true;
                    state.lit = self.selected.as_ref().and_then(|(_, at)| *at);
                }
                was_open || is_over
            }
            Event::Keyboard(event) if state.is_open && !shell.is_event_captured() => {
                self.key(state, event, shell)
            }
            _ => false,
        };
        if used {
            shell.capture_event();
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        match cursor.is_over(layout.bounds()) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let is_hovered = cursor.is_over(bounds);
        let style = pick_list::default(
            theme,
            match state.is_open {
                true => pick_list::Status::Opened { is_hovered },
                false if is_hovered => pick_list::Status::Hovered,
                false => pick_list::Status::Active,
            },
        );
        let quad = renderer::Quad { bounds, border: style.border, ..renderer::Quad::default() };
        renderer.fill_quad(quad, style.background);

        let size = Pixels(self.text_size);
        let room = Size::new(bounds.width - PADDING.left - PADDING.right - ARROW, bounds.height);
        let words = |content: String, font, align_x| text::Text {
            content,
            bounds: room,
            size,
            line_height: renderer.line_height(),
            font,
            align_x,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::None,
            ellipsis: text::Ellipsis::End,
            hint_factor: renderer.hint_factor(),
        };
        let hint = match measure(HINT, self.text_size, renderer) <= room.width {
            true => HINT,
            false => "Filter",
        };
        let (content, color) = match (&self.selected, state.is_open, state.typed.is_empty()) {
            (_, true, true) => (hint.to_string(), style.placeholder_color),
            (_, true, false) if matching(&self.names, &state.typed).is_empty() => {
                (format!("{}   no match", state.typed), style.placeholder_color)
            }
            (_, true, false) => (state.typed.clone(), style.text_color),
            (Some((name, _)), false, _) => (name.clone(), style.text_color),
            (None, false, _) => (self.placeholder.clone(), style.placeholder_color),
        };
        let arrow = words(Renderer::ARROW_DOWN_ICON.to_string(), Renderer::ICON_FONT, text::Alignment::Right);
        let content = words(content, renderer.font(), text::Alignment::Default);
        let right = Point::new(bounds.x + bounds.width - PADDING.right, bounds.center_y());
        renderer.fill_text(arrow, right, style.handle_color, *viewport);
        renderer.fill_text(content, Point::new(bounds.x + PADDING.left, bounds.center_y()), color, *viewport);

        if state.is_open {
            let typed = measure(&state.typed, self.text_size, renderer).min(room.width);
            let caret = Rectangle {
                x: bounds.x + PADDING.left + typed,
                y: bounds.y + PADDING.top,
                width: 1.0,
                height: bounds.height - PADDING.top - PADDING.bottom,
            };
            renderer.fill_quad(renderer::Quad { bounds: caret, ..renderer::Quad::default() }, style.text_color);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        _viewport: &Rectangle,
        _renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let mut shown = match state.is_open {
            true => state.typed.clone(),
            false => self.selected.as_ref().map_or(&self.placeholder, |(name, _)| name).clone(),
        };
        operation.text(None, layout.bounds(), &mut shown);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        _viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        if !state.is_open {
            return Vec::new();
        }
        if state.measured.as_ref() != Some(&self.names) {
            state.width = widest(&self.names, self.text_size, renderer);
            state.measured = Some(self.names.clone());
        }
        state.found = matching(&self.names, &state.typed);
        if state.found.is_empty() {
            return Vec::new();
        }

        // It opens as wide as what is in it, which in a node is too narrow.
        let bounds = layout.bounds();
        let wanted = state.width + PADDING.left + PADDING.right + SCROLLBAR;
        let (x, width) = place(bounds.x + translation.x, bounds.width, wanted, window.width);
        let State { menu, is_open, typed, found, lit, .. } = state;
        let on_pick = &self.on_pick;
        let menu = Menu::new(
            menu,
            found,
            lit,
            &self.to_string,
            move |at| {
                *is_open = false;
                typed.clear();
                on_pick(at)
            },
            None,
            &self.menu_style,
        )
        .width(width)
        .padding(PADDING)
        .text_size(self.text_size)
        .ellipsis(text::Ellipsis::End);
        vec![menu.overlay(renderer, Point::new(x, bounds.y + translation.y), window, bounds.height)]
    }
}

fn widest(names: &[String], text_size: f32, renderer: &Renderer) -> f32 {
    super::wide_list::longest(names.to_vec())
        .iter()
        .map(|name| measure(name, text_size, renderer))
        .fold(0.0, f32::max)
        .ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_finds_names_by_any_of_their_words() {
        let names = ["Books: button", "Books: new item", "Book form: Save"].map(String::from);
        assert_eq!(matching(&names, ""), [0, 1, 2]);
        assert_eq!(matching(&names, "SAVE"), [2]);
        assert_eq!(matching(&names, "item books"), [1]);
        assert_eq!(matching(&names, "books b"), [0]);
        assert!(matching(&names, "books save").is_empty());
    }

    #[test]
    fn an_open_list_is_typed_in_and_picked_from() {
        use iced_test::Simulator;

        crate::command::draw_without_graphics_card();
        let names = || ["Books: button", "Books: new item", "Book form: Save"].map(String::from).to_vec();
        let picked = |typed: &str, keys: &[Named]| -> Vec<usize> {
            let list = filter_list(None, names(), "Choose", 12.0, |at| at);
            let mut ui: Simulator<'_, usize> = Simulator::with_size(iced::Settings::default(), [300.0, 300.0], list);
            let _ = ui.click("Choose").expect("the closed list");
            let _ = ui.typewrite(typed);
            for key in keys {
                let _ = ui.tap_key(*key);
            }
            ui.into_messages().collect()
        };
        assert_eq!(picked("new it", &[Named::Enter]), [1]);
        assert_eq!(picked("book", &[Named::ArrowDown, Named::ArrowDown, Named::ArrowUp, Named::Enter]), [1]);
        assert_eq!(picked("savex", &[Named::Backspace, Named::Enter]), [2]);
        // Nothing to pick, and closed.
        assert!(picked("zz", &[Named::Enter]).is_empty());
        assert!(picked("save", &[Named::Escape, Named::Enter]).is_empty());
    }
}
