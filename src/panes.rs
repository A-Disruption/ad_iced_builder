//! How the panes of a pane grid are arranged when an application starts.

use iced::widget::pane_grid::{Axis, Configuration, State};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PaneLayout {
    /// The first on the left, the others below each other beside it.
    #[default]
    FirstLeft,
    /// The first at the top, the others beside each other below it.
    FirstTop,
    SideBySide,
    Stacked,
    Tiled,
}

impl PaneLayout {
    pub const ALL: [Self; 5] =
        [Self::FirstLeft, Self::FirstTop, Self::SideBySide, Self::Stacked, Self::Tiled];

    /// Whether the first pane has a size of its own.
    pub fn has_share(self) -> bool {
        matches!(self, Self::FirstLeft | Self::FirstTop)
    }

    /// The panes by their place among the children. There is always one.
    pub fn arrange(self, count: usize, first_share: f32) -> Configuration<usize> {
        let count = count.max(1);
        let panes = |from: usize, to: usize| (from..to).map(Configuration::Pane).collect::<Vec<_>>();
        let share = first_share.clamp(0.05, 0.95);

        match self {
            Self::SideBySide => line(Axis::Vertical, panes(0, count)),
            Self::Stacked => line(Axis::Horizontal, panes(0, count)),
            Self::FirstLeft | Self::FirstTop if count > 1 => {
                let (axis, across) = match self {
                    Self::FirstLeft => (Axis::Vertical, Axis::Horizontal),
                    _ => (Axis::Horizontal, Axis::Vertical),
                };
                split(axis, share, Configuration::Pane(0), line(across, panes(1, count)))
            }
            Self::FirstLeft | Self::FirstTop => Configuration::Pane(0),
            Self::Tiled => {
                let columns = (count as f32).sqrt().ceil() as usize;
                let rows = (0..count)
                    .step_by(columns)
                    .map(|from| line(Axis::Vertical, panes(from, (from + columns).min(count))));
                line(Axis::Horizontal, rows.collect())
            }
        }
    }
}

impl fmt::Display for PaneLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FirstLeft => "First on the left",
            Self::FirstTop => "First at the top",
            Self::SideBySide => "Side by side",
            Self::Stacked => "Below each other",
            Self::Tiled => "Tiled",
        })
    }
}

fn split(
    axis: Axis,
    ratio: f32,
    a: Configuration<usize>,
    b: Configuration<usize>,
) -> Configuration<usize> {
    Configuration::Split { axis, ratio, a: Box::new(a), b: Box::new(b) }
}

/// All of them at the same size.
fn line(axis: Axis, parts: Vec<Configuration<usize>>) -> Configuration<usize> {
    let mut parts = parts.into_iter().rev().zip(2..);
    let (last, _) = parts.next().expect("there is always a pane");
    parts.fold(last, |rest, (part, count)| split(axis, 1.0 / (count - 1) as f32, part, rest))
}

/// The same in Rust.
pub fn code(configuration: &Configuration<usize>) -> String {
    match configuration {
        Configuration::Pane(pane) => format!("pane_grid::Configuration::Pane({pane})"),
        Configuration::Split { axis, ratio, a, b } => format!(
            "pane_grid::Configuration::Split {{ axis: pane_grid::Axis::{axis:?}, ratio: {ratio:?}, \
             a: Box::new({}), b: Box::new({}) }}",
            code(a),
            code(b)
        ),
    }
}

/// The panes of a preview, where they were dragged to.
#[derive(Debug)]
pub struct Panes {
    made_from: (usize, PaneLayout, f32),
    pub state: State<usize>,
}

impl Panes {
    /// Starts over if there are other panes now, or they start elsewhere.
    pub fn follow(panes: &mut Option<Self>, count: usize, layout: PaneLayout, first_share: f32) {
        let made_from = (count, layout, first_share);
        if panes.as_ref().is_none_or(|panes| panes.made_from != made_from) {
            let state = State::with_configuration(layout.arrange(count, first_share));
            *panes = Some(Self { made_from, state });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Size;

    #[test]
    fn every_layout_has_every_pane_once() {
        for layout in PaneLayout::ALL {
            for count in 0..8 {
                let state = State::with_configuration(layout.arrange(count, 0.3));
                let mut panes: Vec<_> = state.iter().map(|(_, pane)| *pane).collect();
                panes.sort();
                assert_eq!(panes, (0..count.max(1)).collect::<Vec<_>>(), "{layout}");
            }
        }
    }

    #[test]
    fn panes_of_a_line_are_the_same_size() {
        let state = State::with_configuration(PaneLayout::SideBySide.arrange(4, 0.3));
        let regions = state.layout().pane_regions(0.0, 0.0, Size::new(400.0, 100.0));
        assert!(regions.values().all(|region| (region.width - 100.0).abs() < 1.5), "{regions:?}");
    }

    #[test]
    fn a_dragged_divider_stays_until_the_panes_change() {
        let mut panes = None;
        let layout = PaneLayout::FirstLeft;
        Panes::follow(&mut panes, 2, layout, 0.5);
        let state = &mut panes.as_mut().unwrap().state;
        let divider = *state.layout().splits().next().unwrap();
        state.resize(divider, 0.2);
        let width = |panes: &Option<Panes>| {
            let state = &panes.as_ref().unwrap().state;
            let regions = state.layout().pane_regions(0.0, 0.0, Size::new(100.0, 100.0));
            let first = state.iter().find(|(_, pane)| **pane == 0).unwrap().0;
            regions[first].width
        };

        Panes::follow(&mut panes, 2, layout, 0.5);
        assert!((width(&panes) - 20.0).abs() < 1.5);
        Panes::follow(&mut panes, 3, layout, 0.5);
        assert!((width(&panes) - 50.0).abs() < 1.5);
    }
}
