//! A number to type, which can be emptied on the way to another one.
//!
//! What is typed stays in the field until it is left. Only a number is passed
//! on; an empty field stands for the number that was there before, and shows
//! it as its placeholder.

use super::text_input;
use iced::advanced::widget::{self, Meta, Tree, operation, tree};
use iced::advanced::{Layout, Shell, Widget, layout, mouse, renderer, shell};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};
use std::fmt::Display;
use std::str::FromStr;

pub fn number_input<'a, T, Message>(
    value: T,
    on_change: impl Fn(T) -> Message + 'a,
) -> NumberInput<'a, T, Message>
where
    T: FromStr + Display + PartialOrd,
{
    let value = value.to_string();
    NumberInput {
        input: typed_in(&value, &value, Length::Fill),
        shown: value.clone(),
        placeholder: value.clone(),
        value,
        least: None,
        width: Length::Fill,
        on_change: Box::new(on_change),
    }
}

pub struct NumberInput<'a, T, Message> {
    value: String,
    least: Option<T>,
    width: Length,
    on_change: Box<dyn Fn(T) -> Message + 'a>,
    input: Element<'a, String>,
    /// What `input` was made with.
    shown: String,
    placeholder: String,
}

fn typed_in<'a>(placeholder: &str, shown: &str, width: Length) -> Element<'a, String> {
    let input = text_input(placeholder.to_string(), shown.to_string());
    iced::Widget::boxed(input.on_input(|typed| typed).width(width))
}

#[derive(Default)]
struct State {
    draft: Option<Draft>,
    /// The value the last time.
    value: String,
}

struct Draft {
    typed: String,
    /// The value when the typing began.
    before: String,
    /// The one last passed on.
    wanted: String,
}

impl<T: FromStr + Display + PartialOrd, Message> NumberInput<'_, T, Message> {
    /// Anything below it is not passed on.
    pub fn least(mut self, least: T) -> Self {
        self.least = Some(least);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self.input = typed_in(&self.placeholder, &self.shown, self.width);
        self
    }

    fn parse(&self, typed: &str) -> Option<T> {
        // `inf` and `nan` are numbers to Rust.
        let typed = Some(typed.trim()).filter(|typed| !typed.contains(char::is_alphabetic));
        let number = typed?.parse::<T>().ok()?;
        self.least.as_ref().is_none_or(|least| number >= *least).then_some(number)
    }

    /// Has the field show what it should by now.
    fn refresh(&mut self, state: &mut State) {
        if state.value != self.value {
            state.value = self.value.clone();
            // Something else changed it, such as an undo.
            if state.draft.as_ref().is_some_and(|draft| draft.wanted != self.value) {
                state.draft = None;
            }
        }
        let (shown, placeholder) = match &state.draft {
            Some(draft) if draft.typed.trim().is_empty() => (&draft.typed, &draft.before),
            Some(draft) => (&draft.typed, &self.value),
            None => (&self.value, &self.value),
        };
        if *shown != self.shown || *placeholder != self.placeholder {
            self.input = typed_in(placeholder, shown, self.width);
            self.shown = shown.clone();
            self.placeholder = placeholder.clone();
        }
    }

    /// Takes what is typed now, and gives the number to pass on.
    fn take(&self, state: &mut State, typed: String) -> Option<T> {
        let draft = state.draft.get_or_insert_with(|| Draft {
            typed: String::new(),
            before: self.value.clone(),
            wanted: self.value.clone(),
        });
        let number = match typed.trim().is_empty() {
            true => draft.before.parse().ok(),
            false => self.parse(&typed),
        };
        draft.typed = typed;
        let number = number.filter(|number| number.to_string() != draft.wanted)?;
        draft.wanted = number.to_string();
        Some(number)
    }
}

/// Whether the text in it is being edited.
#[derive(Default)]
struct IsFocused(bool);

impl widget::Operation for IsFocused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation)) {
        operate(self);
    }

    fn focusable(
        &mut self,
        _id: Option<&widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn operation::Focusable,
    ) {
        self.0 |= state.is_focused();
    }
}

impl<T, Message> Meta for NumberInput<'_, T, Message> {}

impl<T, Message> Widget<Message, Theme, Renderer> for NumberInput<'_, T, Message>
where
    T: FromStr + Display + PartialOrd,
{
    fn size(&self) -> Size<Length> {
        self.input.size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State { draft: None, value: self.value.clone() })
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut [&mut self.input]);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.refresh(tree.state.downcast_mut());
        self.input.layout(&mut tree.children[0], renderer, limits);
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
        self.input.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.input.operate(&mut tree.children[0], layout, viewport, renderer, operation);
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
        let mut heard = shell::Bus::new();
        let mut inner = shell.local(&mut heard);
        // It has to know what others made of the event.
        if shell.is_event_captured() {
            inner.capture_event();
        }
        self.input.update(&mut tree.children[0], event, layout, cursor, renderer, &mut inner, viewport);
        if inner.is_event_captured() {
            shell.capture_event();
        }
        shell.invalidate(inner.invalidation());
        shell.request_redraw_at(inner.redraw_request());
        shell.input_method_mut().merge(inner.input_method());
        shell.clipboard_mut().merge(inner.clipboard_mut());

        for typed in heard {
            let state = tree.state.downcast_mut::<State>();
            if let Some(number) = self.take(state, typed) {
                shell.publish((self.on_change)(number));
            }
            shell.invalidate_layout();
        }

        if tree.state.downcast_ref::<State>().draft.is_some() {
            let mut focus = IsFocused::default();
            self.input.operate(&mut tree.children[0], layout, viewport, renderer, &mut focus);
            if !focus.0 {
                tree.state.downcast_mut::<State>().draft = None;
                shell.invalidate_layout();
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.input.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Named;
    use iced_test::Simulator;

    fn passed_on(value: f32, steps: &[&str]) -> Vec<f32> {
        crate::command::draw_without_graphics_card();
        let input = iced::Widget::boxed(number_input(value, |number| number).least(-5.0));
        let mut ui: Simulator<'_, f32> = Simulator::with_size(iced::Settings::default(), [200.0, 40.0], input);
        let _ = ui.click(iced::Point::new(100.0, 15.0));
        for step in steps {
            match *step {
                "back" => drop(ui.tap_key(Named::Backspace)),
                typed => drop(ui.typewrite(typed)),
            }
        }
        ui.into_messages().collect()
    }

    #[test]
    fn an_emptied_field_stands_for_the_number_that_was_there() {
        assert_eq!(passed_on(12.0, &["back", "back"]), [1.0, 12.0]);
        // And has nothing in it to type after.
        assert_eq!(passed_on(12.0, &["back", "back", "7"]), [1.0, 12.0, 7.0]);
    }

    #[test]
    fn only_numbers_are_passed_on() {
        assert!(passed_on(3.0, &["back", "-"]).is_empty());
        assert!(passed_on(3.0, &["back", "nan"]).is_empty());
        assert_eq!(passed_on(3.0, &["back", "-", "4"]), [-4.0]);
        assert!(passed_on(3.0, &["back", "-", "9"]).is_empty());
        assert_eq!(passed_on(3.0, &[".", "5"]), [3.5]);
    }

    /// What is typed stays as it is, until something else changes the number.
    #[test]
    fn what_is_typed_stays_until_the_number_changes_elsewhere() {
        let mut state = State { draft: None, value: "3".to_string() };
        let _ = number_input(3.0_f32, |_| ()).take(&mut state, "4.".to_string()).unwrap();

        let mut input = number_input::<f32, ()>(4.0, |_| ());
        input.refresh(&mut state);
        assert_eq!(input.shown, "4.");

        let mut undone = number_input::<f32, ()>(3.0, |_| ());
        undone.refresh(&mut state);
        assert_eq!(undone.shown, "3");

        let _ = undone.take(&mut state, String::new());
        undone.refresh(&mut state);
        assert_eq!((undone.shown.as_str(), undone.placeholder.as_str()), ("", "3"));
    }
}
