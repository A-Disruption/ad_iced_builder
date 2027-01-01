//! What Moonveil's dialog, drawer and snackbar keep beside the application's
//! own state.

#![allow(dead_code)]

use moonveil::widget::snackbar::{Entry, Id, Position, State, Variant};
use moonveil::widget::snackbar;

/// A dialog that is open or not. It finds out by itself when to move.
pub fn dialog(is_open: bool, animated: bool) -> moonveil::widget::dialog::State {
    let mut state = moonveil::widget::dialog::State::default().animated(animated);
    if is_open {
        state.open();
    }
    state
}

/// The same for a drawer.
pub fn drawer(is_open: bool, animated: bool) -> moonveil::widget::drawer::State {
    let mut state = moonveil::widget::drawer::State::default().animated(animated);
    if is_open {
        state.open();
    }
    state
}

/// The cards of a snackbar. The application has a list of messages, and this
/// has Moonveil's card for each of them.
#[derive(Debug, Clone)]
pub struct Cards<Message> {
    state: State<Message>,
    shown: Vec<(Id, String)>,
    looks: (Variant, Option<String>),
}

impl<Message> Default for Cards<Message> {
    fn default() -> Self {
        Self { state: State::default(), shown: Vec::new(), looks: (Variant::default(), None) }
    }
}

impl<Message> Cards<Message> {
    /// Makes the cards those of these messages. A card that was there before
    /// stays as it is. The first line of a message is its title.
    pub fn show(
        &mut self,
        messages: &[String],
        position: Position,
        variant: Variant,
        action: Option<(&str, Message)>,
    ) where
        Message: Clone,
    {
        self.state.set_position(position);
        let looks = (variant, action.as_ref().map(|(label, _)| label.to_string()));
        if self.looks != looks {
            self.clear();
            self.looks = looks;
        }

        let mut left = messages.iter();
        let state = &mut self.state;
        self.shown.retain(|(id, text)| {
            let stays = left.clone().any(|message| message == text);
            match stays {
                true => while left.next().is_some_and(|message| message != text) {},
                false => _ = state.remove(*id),
            }
            stays
        });
        // New ones come last. Where one came in between, all are new.
        if !self.shown.iter().map(|(_, text)| text).eq(messages.iter().take(self.shown.len())) {
            self.clear();
        }
        for message in &messages[self.shown.len()..] {
            let (title, description) = match message.split_once('\n') {
                Some((title, description)) => (title, Some(description)),
                None => (message.as_str(), None),
            };
            let mut entry = Entry::new(title).variant(variant);
            if let Some(description) = description {
                entry = entry.description(description);
            }
            if let Some((label, message)) = &action {
                entry = entry.action(*label, message.clone());
            }
            self.shown.push((self.state.push(entry), message.clone()));
        }
    }

    fn clear(&mut self) {
        self.state.clear();
        self.shown.clear();
    }

    pub fn state(&self) -> &State<Message> {
        &self.state
    }

    /// Which message a card is about, and its text.
    pub fn message(&self, event: snackbar::Message) -> (usize, String) {
        let (snackbar::Message::Dismiss(id) | snackbar::Message::Action(id)) = event;
        let at = self.shown.iter().position(|(shown, _)| *shown == id);
        at.map_or((usize::MAX, String::new()), |at| (at, self.shown[at].1.clone()))
    }
}
