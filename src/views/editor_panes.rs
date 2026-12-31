//! The editor window's pane layout.
//!
//! The Main view used to be a fixed `row![column![views, palette], code]`, with
//! nothing resizable and no room for a properties panel — which is why editing
//! happened in a modal that covered everything.
//!
//! It is a [`pane_grid`] now: the panes can be resized, dragged into a
//! different arrangement, hidden and maximised, and there is a place for the inspector
//! to live. [`PaneKind::Preview`] is the seat the live preview will take when
//! it moves in from the Visualizer window; until then the Visualizer is still
//! where the project is rendered.

use iced::Size;
use iced::widget::pane_grid::{self, Axis, Configuration, DragEvent, Edge, Pane, ResizeEvent};
use serde::{Deserialize, Serialize};

/// What a pane is showing.
///
/// A kind appears at most once in the grid — these are the editor's fixed
/// surfaces rearranged, not a document workspace where you open many of the
/// same thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneKind {
    /// Views and their widget trees.
    Tree,
    /// Properties of whatever is selected.
    Inspector,
    /// The generated code.
    Code,
}

impl PaneKind {
    pub const ALL: [Self; 3] = [Self::Tree, Self::Inspector, Self::Code];

    /// How much of the width it gets when all of them are there.
    fn share(self) -> f32 {
        match self {
            PaneKind::Tree => 0.30,
            PaneKind::Inspector => 0.32,
            PaneKind::Code => 0.38,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            PaneKind::Tree => "Views",
            PaneKind::Inspector => "Inspector",
            PaneKind::Code => "Code",
        }
    }
}

/// Which panes are on screen. Remembered on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub tree: bool,
    pub inspector: bool,
    pub code: bool,
    /// The selected widget's code, at the bottom of the inspector.
    pub widget_code: bool,
}

impl Default for Shown {
    fn default() -> Self {
        // The whole code has a page of its own.
        Self { tree: true, inspector: true, code: false, widget_code: true }
    }
}

impl Shown {
    pub fn has(self, kind: PaneKind) -> bool {
        match kind {
            PaneKind::Tree => self.tree,
            PaneKind::Inspector => self.inspector,
            PaneKind::Code => self.code,
        }
    }

    pub fn panes(self) -> impl Iterator<Item = PaneKind> {
        PaneKind::ALL.into_iter().filter(move |kind| self.has(*kind))
    }

    /// Shows or hides a pane. One always stays.
    pub fn toggle(&mut self, kind: PaneKind) {
        if self.has(kind) && self.panes().count() == 1 {
            return;
        }
        let shown = match kind {
            PaneKind::Tree => &mut self.tree,
            PaneKind::Inspector => &mut self.inspector,
            PaneKind::Code => &mut self.code,
        };
        *shown = !*shown;
    }
}

/// Panes beside each other, each with its share of the width.
fn side_by_side(panes: &[(PaneKind, f32)]) -> Configuration<PaneKind> {
    match panes {
        [] => Configuration::Pane(PaneKind::Tree),
        [(only, _)] => Configuration::Pane(*only),
        [(first, share), rest @ ..] => Configuration::Split {
            axis: Axis::Vertical,
            ratio: share / panes.iter().map(|(_, share)| share).sum::<f32>(),
            a: Box::new(Configuration::Pane(*first)),
            b: Box::new(side_by_side(rest)),
        },
    }
}

/// How the grid is arranged before anyone drags anything.
///
/// Tree on the left because that is where selection starts, inspector next to
/// it because that is where selection lands, code on the right because it is
/// the thing you glance at rather than work in.
pub fn new_state(shown: Shown) -> pane_grid::State<PaneKind> {
    let panes: Vec<_> = shown.panes().map(|kind| (kind, kind.share())).collect();
    pane_grid::State::with_configuration(side_by_side(&panes))
}

const WIDE: f32 = 100_000.0;

/// Brings the grid in line with what is to be shown. What stays keeps its
/// place, and its size as compared to the others.
pub fn show(state: &mut pane_grid::State<PaneKind>, shown: Shown) {
    state.restore();
    // Widths come in whole pixels, so it has to be a wide one.
    let regions = state.layout().pane_regions(0.0, 0.0, Size::new(WIDE, WIDE));
    let in_a_row = regions.values().all(|region| region.height == WIDE);
    let mut panes: Vec<_> = regions
        .iter()
        .filter_map(|(pane, region)| Some((*pane, *state.get(*pane)?, *region)))
        .collect();
    panes.sort_by(|a, b| a.2.x.total_cmp(&b.2.x));
    let new = PaneKind::ALL
        .into_iter()
        .filter(|kind| shown.has(*kind) && panes.iter().all(|(_, there, _)| there != kind));

    if in_a_row {
        let mut row: Vec<_> = panes.iter().map(|(_, kind, region)| (*kind, region.width)).collect();
        for kind in new {
            let at = match kind {
                PaneKind::Tree => 0,
                PaneKind::Inspector => {
                    row.iter().position(|(kind, _)| *kind == PaneKind::Tree).map_or(0, |at| at + 1)
                }
                PaneKind::Code => row.len(),
            };
            let others: f32 = row.iter().map(|(_, share)| share).sum();
            row.insert(at, (kind, others * kind.share() / (1.0 - kind.share())));
        }
        row.retain(|(kind, _)| shown.has(*kind));
        *state = pane_grid::State::with_configuration(side_by_side(&row));
        return;
    }

    // Somebody stacked them, so only what has to change does.
    for kind in new {
        let edge = match kind {
            PaneKind::Code => Edge::Right,
            PaneKind::Tree | PaneKind::Inspector => Edge::Left,
        };
        if let Some((pane, _)) = state.split(Axis::Vertical, panes[0].0, kind) {
            state.move_to_edge(pane, edge);
        }
    }
    for (pane, kind, _) in panes {
        if !shown.has(kind) {
            state.close(pane);
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Resized(ResizeEvent),
    Dragged(DragEvent),
    /// The title bar's maximise/restore toggle.
    ToggleMaximize(Pane),
    /// Shows or hides a pane.
    Toggle(PaneKind),
    /// Shows or hides the code under the inspector.
    ToggleWidgetCode,
}

pub fn update(state: &mut pane_grid::State<PaneKind>, shown: &mut Shown, message: Message) {
    match message {
        Message::Resized(ResizeEvent { split, ratio }) => {
            state.resize(split, ratio);
        }
        Message::Dragged(DragEvent::Dropped { pane, target }) => {
            state.drop(pane, target);
        }
        // A drag that ends nowhere leaves the layout alone.
        Message::Dragged(_) => {}
        Message::Toggle(kind) => {
            shown.toggle(kind);
            show(state, *shown);
        }
        Message::ToggleWidgetCode => shown.widget_code = !shown.widget_code,
        Message::ToggleMaximize(pane) => {
            if state.maximized().is_some() {
                state.restore();
            } else {
                state.maximize(pane);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(state: &pane_grid::State<PaneKind>) -> Vec<(PaneKind, f32)> {
        let regions = state.layout().pane_regions(0.0, 0.0, Size::new(WIDE, WIDE));
        let mut all: Vec<_> = regions.iter().map(|(pane, at)| (at.x, *state.get(*pane).unwrap(), at.width)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, kind, width)| (kind, (width / WIDE * 100.0).round())).collect()
    }

    #[test]
    fn any_two_can_be_shown() {
        use PaneKind::{Code, Inspector, Tree};
        for hidden in PaneKind::ALL {
            let mut shown = Shown { code: true, ..Shown::default() };
            let mut state = new_state(shown);
            assert_eq!(row(&state), [(Tree, 30.0), (Inspector, 32.0), (Code, 38.0)]);
            update(&mut state, &mut shown, Message::Toggle(hidden));
            let left: Vec<_> = row(&state).into_iter().map(|(kind, _)| kind).collect();
            assert_eq!(left, PaneKind::ALL.into_iter().filter(|kind| *kind != hidden).collect::<Vec<_>>());
            update(&mut state, &mut shown, Message::Toggle(hidden));
            assert_eq!(row(&state), [(Tree, 30.0), (Inspector, 32.0), (Code, 38.0)]);
        }
    }

    #[test]
    fn one_stays_and_sizes_are_kept() {
        use PaneKind::{Code, Inspector, Tree};
        let mut shown = Shown::default();
        let mut state = new_state(shown);
        let split = *state.layout().splits().next().unwrap();
        update(&mut state, &mut shown, Message::Resized(ResizeEvent { split, ratio: 0.2 }));
        update(&mut state, &mut shown, Message::Toggle(Code));
        assert_eq!(row(&state), [(Tree, 12.0), (Inspector, 50.0), (Code, 38.0)]);
        for kind in [Code, Inspector, Tree, Tree] {
            update(&mut state, &mut shown, Message::Toggle(kind));
        }
        assert_eq!(row(&state), [(Tree, 100.0)]);
        assert_eq!(shown.panes().collect::<Vec<_>>(), [Tree]);
    }

    #[test]
    fn stacked_panes_stay_stacked() {
        let mut shown = Shown::default();
        let mut state = new_state(shown);
        let inspector = *state.iter().find(|(_, kind)| **kind == PaneKind::Inspector).unwrap().0;
        state.move_to_edge(inspector, Edge::Bottom);
        update(&mut state, &mut shown, Message::Toggle(PaneKind::Code));
        assert_eq!(state.len(), 3);
        update(&mut state, &mut shown, Message::Toggle(PaneKind::Code));
        let regions = state.layout().pane_regions(0.0, 0.0, Size::new(WIDE, WIDE));
        assert!(regions.len() == 2 && regions.values().all(|region| region.width == WIDE));
    }
}
