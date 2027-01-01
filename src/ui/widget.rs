//! iced's widgets as the builder draws them.
//!
//! Everything here goes by the name it has in `iced::widget`, so a screen
//! takes its widgets from this module and is dressed. What the project itself
//! is made of comes from iced, and stays the project's.

use std::borrow::Borrow;

use iced::Theme;
use iced::advanced::text::IntoFragment;
pub use iced::widget::*;
use moonveil::token::Intent;

use super::{BODY, moon};

pub mod button {
    use super::{Intent, Theme, moon};
    pub use iced::widget::button::*;
    use moonveil::widget::button::{SemanticStyle, Variant, appearance};

    fn semantic(theme: &Theme, status: Status, intent: Intent, style: SemanticStyle) -> Style {
        appearance(moon(theme), status, Variant::Semantic { intent, style })
    }

    /// The one thing to do in a place.
    pub fn primary(theme: &Theme, status: Status) -> Style {
        appearance(moon(theme), status, Variant::Primary)
    }

    pub fn secondary(theme: &Theme, status: Status) -> Style {
        appearance(moon(theme), status, Variant::Secondary)
    }

    /// Text or an icon to press, without a shape until it is pointed at.
    pub fn text(theme: &Theme, status: Status) -> Style {
        let style = appearance(moon(theme), status, Variant::Ghost);
        match status {
            Status::Disabled => Style { background: None, border: Default::default(), ..style },
            _ => style,
        }
    }

    pub fn danger(theme: &Theme, status: Status) -> Style {
        semantic(theme, status, Intent::Danger, SemanticStyle::Soft)
    }

    pub fn danger_text(theme: &Theme, status: Status) -> Style {
        semantic(theme, status, Intent::Danger, SemanticStyle::Ghost)
    }

    /// One of several of which one is chosen: a tab, a page, an entry.
    pub fn choice(is_chosen: bool) -> impl Fn(&Theme, Status) -> Style + Copy {
        move |theme, status| {
            let plain = text(theme, status);
            match is_chosen {
                true => Style {
                    background: Some(
                        iced::Color::from(moon(theme).colors().interaction.selected).into(),
                    ),
                    text_color: moon(theme).colors().content.primary.into(),
                    border: iced::border::rounded(moon(theme).appearance().radius.sm),
                    ..plain
                },
                false => plain,
            }
        }
    }
}

pub fn button<'a, Message, W>(content: W) -> Button<'a, Message, W, Theme> {
    iced::widget::button(content).style(button::primary)
}

pub mod text {
    use super::{Intent, Theme, moon};
    pub use iced::widget::text::*;
    use moonveil::widget::text::{Variant, appearance};

    /// What explains the rest: labels, captions and hints.
    pub fn secondary(theme: &Theme) -> Style {
        appearance(moon(theme), Variant::Muted)
    }

    pub fn warning(theme: &Theme) -> Style {
        appearance(moon(theme), Variant::Semantic(Intent::Warning))
    }

    pub fn danger(theme: &Theme) -> Style {
        appearance(moon(theme), Variant::Semantic(Intent::Danger))
    }
}

pub fn text<'a>(content: impl IntoFragment<'a>) -> Text<'a, Theme> {
    iced::widget::text(content).size(BODY)
}

pub mod container {
    use super::{Theme, moon};
    pub use iced::widget::container::*;
    use moonveil::widget::container::{Variant, appearance, floating_appearance};

    /// One pane of the editor's grid.
    pub fn pane(theme: &Theme) -> Style {
        appearance(moon(theme), Variant::Surface)
    }

    /// What lies underneath the panes, and the bars around them.
    pub fn canvas(theme: &Theme) -> Style {
        appearance(moon(theme), Variant::Canvas)
    }

    /// A group of things that belong together.
    pub fn card(theme: &Theme) -> Style {
        let moon = moon(theme);
        let subtle: iced::Color = moon.colors().borders.subtle.into();
        Style {
            border: iced::border::rounded(moon.appearance().radius.md).color(subtle).width(1),
            ..appearance(moon, Variant::Raised)
        }
    }

    /// Something that lies over the rest for as long as it is needed.
    pub fn floating(theme: &Theme) -> Style {
        floating_appearance(moon(theme), Variant::Popover)
    }

    /// Around a word on the side about what it is next to, in its color.
    pub fn maker(theme: &Theme) -> Style {
        let moon = moon(theme);
        let standard: iced::Color = moon.colors().borders.standard.into();
        Style {
            border: iced::border::rounded(moon.appearance().radius.sm).color(standard).width(1),
            ..Style::default()
        }
    }
}

pub mod rule {
    use super::{Rule, Theme, moon};
    use iced::Pixels;
    pub use iced::widget::rule::*;
    use moonveil::widget::rule::{Variant, appearance};

    fn subtle(theme: &Theme) -> Style {
        appearance(moon(theme), Variant::Subtle)
    }

    pub fn horizontal<'a>(height: impl Into<Pixels>) -> Rule<'a, Theme> {
        iced::widget::rule::horizontal(height).style(subtle)
    }

    pub fn vertical<'a>(width: impl Into<Pixels>) -> Rule<'a, Theme> {
        iced::widget::rule::vertical(width).style(subtle)
    }
}

pub mod text_input {
    use super::{Theme, moon};
    pub use iced::widget::text_input::*;
    use moonveil::widget::text_input::{Variant, appearance};

    pub fn default(theme: &Theme, status: Status) -> Style {
        appearance(moon(theme), status, Variant::Subtle)
    }

    /// A name that can be changed where it stands.
    pub fn in_place(theme: &Theme, status: Status) -> Style {
        let mut style = appearance(moon(theme), status, Variant::Subtle);
        if matches!(status, Status::Active | Status::Disabled) {
            style.background = iced::Color::TRANSPARENT.into();
            style.border.color = iced::Color::TRANSPARENT;
            // What stands there until it is named says what it is.
            style.placeholder = style.value;
        }
        style
    }
}

pub fn text_input<'a, Message: Clone>(
    placeholder: impl IntoFragment<'a>,
    value: impl IntoFragment<'a>,
) -> TextInput<'a, Message, Theme> {
    iced::widget::text_input(placeholder, value)
        .size(BODY)
        .padding([5, 10])
        .style(text_input::default)
}

pub mod text_editor {
    use super::{Theme, moon};
    pub use iced::widget::text_editor::*;
    use moonveil::widget::text_editor::{Variant, appearance};

    pub fn default(theme: &Theme, status: Status) -> Style {
        appearance(moon(theme), status, Variant::Standard)
    }

    /// Code to be read, on a page of its own.
    pub fn code(theme: &Theme, status: Status) -> Style {
        let mut style = appearance(moon(theme), status, Variant::Code);
        style.border.color = moon(theme).colors().borders.subtle.into();
        style
    }
}

pub fn text_editor<'a, Message: Clone>(
    content: &'a text_editor::Content,
) -> TextEditor<'a, iced::advanced::text::parser::PlainText, Message, Theme> {
    iced::widget::text_editor(content).size(BODY).style(text_editor::default)
}

mod outlined;
pub use outlined::outlined;
mod graph_canvas;
pub use graph_canvas::{graph_canvas, graph_keys};
mod wide_list;
pub use wide_list::wide_list;
mod filter_list;
pub use filter_list::filter_list;
mod let_go;
pub use let_go::let_go;
mod number_input;
pub use number_input::number_input;

pub mod pick_list {
    use super::{Theme, moon};
    pub use iced::widget::pick_list::*;
    use moonveil::widget::pick_list::{Variant, appearance};

    pub fn default(theme: &Theme, status: Status) -> Style {
        appearance(moon(theme), status, Variant::Subtle)
    }
}

pub fn pick_list<'a, T, L, V, Message>(
    selected: Option<V>,
    options: L,
    to_string: impl Fn(&T) -> String + 'a,
) -> PickList<'a, T, L, V, Message, Theme>
where
    T: PartialEq + Clone + 'a,
    L: Borrow<[T]> + 'a,
    V: Borrow<T> + 'a,
    Message: Clone,
{
    iced::widget::pick_list(selected, options, to_string)
        .text_size(BODY)
        .style(pick_list::default)
        .menu_style(|theme: &Theme| crate::design_system::moonveil::menu_style(moon(theme)))
}

pub fn checkbox<'a, Message>(is_checked: bool) -> Checkbox<'a, Message, Theme> {
    use moonveil::widget::checkbox::{Variant, appearance};

    iced::widget::checkbox(is_checked)
        .size(16)
        .text_size(BODY)
        .style(|theme: &Theme, status| appearance(moon(theme), status, Variant::Standard))
}

pub fn radio<'a, Message, V>(
    label: impl Into<String>,
    value: V,
    selected: Option<V>,
    on_click: impl FnOnce(V) -> Message,
) -> Radio<'a, Message, Theme>
where
    Message: Clone,
    V: Copy + Eq,
{
    use moonveil::widget::radio::{Variant, appearance};

    iced::widget::radio(label, value, selected, on_click)
        .size(16)
        .text_size(BODY)
        .style(|theme: &Theme, status| appearance(moon(theme), status, Variant::Standard))
}

pub fn toggler<'a, Message>(is_toggled: bool) -> Toggler<'a, Message, Theme> {
    use iced::widget::toggler::{Status, Style};
    use moonveil::widget::toggle::{self, Variant};

    iced::widget::toggler(is_toggled).text_size(BODY).style(|theme: &Theme, status| {
        let status = match status {
            Status::Active { is_toggled } => toggle::Status::Active { is_toggled },
            Status::Hovered { is_toggled } => toggle::Status::Hovered { is_toggled },
            Status::Disabled { is_toggled } => toggle::Status::Disabled { is_toggled },
        };
        let style = toggle::appearance(moon(theme), status, Variant::Standard);
        Style {
            background: style.background,
            background_border_width: style.background_border_width,
            background_border_color: style.background_border_color,
            foreground: style.foreground,
            foreground_border_width: style.foreground_border_width,
            foreground_border_color: style.foreground_border_color,
            text_color: style.text_color,
            border_radius: style.border_radius,
            padding_ratio: style.padding_ratio,
        }
    })
}

pub fn slider<'a, T, Message>(
    range: std::ops::RangeInclusive<T>,
    value: T,
    on_change: impl Fn(T) -> Message + 'a,
) -> Slider<'a, T, Message, Theme>
where
    T: Copy + PartialOrd,
    Message: Clone,
{
    use iced::widget::slider::{Handle, HandleShape, Rail, Status, Style};

    iced::widget::slider(range, value, on_change).style(|theme: &Theme, status| {
        let moon = moon(theme);
        let colors = moon.colors();
        Style {
            rail: Rail {
                backgrounds: (
                    iced::Color::from(colors.accent.indicator).into(),
                    iced::Color::from(colors.interaction.pressed).into(),
                ),
                width: 4.0,
                border: iced::border::rounded(2),
            },
            handle: Handle {
                shape: HandleShape::Circle {
                    radius: if status == Status::Dragged { 8.0 } else { 7.0 },
                },
                background: iced::Color::from(colors.content.primary).into(),
                border_width: 0.0,
                border_color: iced::Color::TRANSPARENT,
            },
        }
    })
}

pub mod scrollable {
    use super::{Theme, moon};
    pub use iced::widget::scrollable::*;
    use moonveil::widget::scrollable::{Variant, appearance};

    pub fn default(theme: &Theme, status: Status) -> Style {
        let mut style = appearance(moon(theme), status, Variant::Subtle);
        // At rest it only has to be found, not read.
        if matches!(status, Status::Active { .. }) {
            let quiet: iced::Color = moon(theme).colors().borders.standard.into();
            for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
                rail.scroller.background = quiet.into();
                rail.scroller.border = iced::border::rounded(3);
            }
        }
        style
    }

    /// The builder's scrollbar, which is a thin one.
    pub fn bar() -> Scrollbar {
        Scrollbar::new().width(6).scroller_width(6).margin(1)
    }
}

pub fn scrollable<'a, Message, W>(content: W) -> Scrollable<'a, Message, W, Theme> {
    iced::widget::scrollable(content)
        .direction(scrollable::Direction::Vertical(scrollable::bar()))
        .style(scrollable::default)
}

/// Says what something is when it is pointed at.
pub fn hint<'a, W>(
    content: W,
    about: impl IntoFragment<'a>,
) -> Tooltip<W, Container<'a, Text<'a, Theme>, Theme>> {
    iced::widget::tooltip(
        content,
        iced::widget::container(text(about).size(super::SMALL))
            .padding([5, 8])
            .width(iced::Fit.max(320))
            .style(container::floating),
    )
    .gap(4)
}
