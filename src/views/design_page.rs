//! The Design page: what the project as a whole looks like.

use iced::Widget as _;
use iced::widget::{button, column, container, pick_list, row, space, text, text_input};
use iced::{Alignment, Element, Length};
use std::collections::BTreeMap;

use crate::controls::control_styling::*;
use crate::controls::{field, field_grid, nothing, scroll_y, section};
use crate::design_system::moonveil::{Base, Hex, Seed};
use crate::design_system::{Design, DesignSystem};

#[derive(Debug, Clone)]
pub enum Message {
    SetSystem(DesignSystem),
    SetMoonBase(Base),
    SetMoonColor(Seed, String),
    ResetMoonColors,
}

/// What is typed but not in the design: a color half written, or one Moonveil
/// will not take.
#[derive(Debug, Default)]
pub struct State {
    colors: BTreeMap<Seed, String>,
    refused: Option<String>,
}

/// The design after an edit, or `None` when the edit changes nothing yet.
///
/// Returned rather than written, so the caller can keep the one before for
/// undo.
pub fn update(state: &mut State, design: &Design, message: Message) -> Option<Design> {
    let mut next = design.clone();

    match message {
        Message::SetSystem(system) => next.system = system,
        Message::SetMoonBase(base) => {
            next.moon_theme.base = base;
            // Colors chosen for a dark theme are rarely readable on a light
            // one, and a base that is refused is no base at all.
            if next.moon_theme.build().is_err() {
                next.moon_theme.colors.clear();
            }
            *state = State::default();
        }
        Message::SetMoonColor(seed, typed) => {
            state.refused = None;

            let Ok(hex) = typed.parse::<Hex>() else {
                state.colors.insert(seed, typed);
                return None;
            };
            next.moon_theme.colors.insert(seed, hex);

            if let Err(reason) = next.moon_theme.build() {
                state.colors.insert(seed, typed);
                state.refused = Some(reason);
                return None;
            }

            state.colors.remove(&seed);
        }
        Message::ResetMoonColors => {
            next.moon_theme.colors.clear();
            *state = State::default();
        }
    }

    (next != *design).then_some(next)
}

pub fn view<'a>(state: &'a State, design: &'a Design) -> Element<'a, Message> {
    let system = section(
        "Design system",
        column![
            field_grid(vec![field(
                "System",
                pick_list(Some(design.system), DesignSystem::ALL, ToString::to_string)
                    .on_select(Message::SetSystem)
                    .width(Length::Fill),
            )]),
            text(match design.system {
                DesignSystem::Iced => "iced's own styles, and any made in the theme builder.",
                DesignSystem::Moonveil =>
                    "Styles made in the theme builder do not apply here. Containers, text and \
                     buttons use Moonveil's; other widgets take its colors.",
            })
            .size(LABEL_SIZE)
            .style(text::secondary),
        ]
        .spacing(LABEL_SPACING),
    );

    let theme = match design.system {
        DesignSystem::Iced => nothing(),
        DesignSystem::Moonveil => moon_theme(state, design),
    };

    scroll_y(
        container(column![system, theme].spacing(MAIN_SPACING))
            .width(Length::Fill.max(720))
            .padding(10),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

fn moon_theme<'a>(state: &'a State, design: &'a Design) -> Element<'a, Message> {
    let theme = &design.moon_theme;

    let mut fields = vec![field(
        "Theme",
        pick_list(Some(theme.base), Base::ALL, ToString::to_string)
            .on_select(Message::SetMoonBase)
            .width(Length::Fill),
    )];

    for seed in Seed::ALL {
        let color = theme.color(seed);
        let typed = state
            .colors
            .get(&seed)
            .cloned()
            .unwrap_or_else(|| color.to_string());
        let [r, g, b] = color.0;

        fields.push(
            row![
                container(text(seed.to_string()).size(LABEL_SIZE).style(text::secondary))
                    .width(crate::controls::LABEL_COLUMN),
                container(space::horizontal())
                    .width(24)
                    .height(24)
                    .style(move |_| {
                        container::Style::default()
                            .background(iced::Color::from_rgb8(r, g, b))
                            .border(iced::border::rounded(4))
                    }),
                text_input("#rrggbb", typed)
                    .on_input(move |typed| Message::SetMoonColor(seed, typed))
                    .width(120),
                if state.colors.contains_key(&seed) {
                    text("not applied").size(LABEL_SIZE).style(text::warning)
                } else {
                    text("")
                },
            ]
            .spacing(LABEL_SPACING)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }

    let mut body = column![field_grid(fields)].spacing(SECTION_SPACING);

    if let Some(reason) = &state.refused {
        body = body.push(
            container(
                text(format!("Moonveil refused that color: {reason}"))
                    .size(LABEL_SIZE)
                    .style(text::danger),
            )
            .boxed(),
        );
    }

    if !theme.colors.is_empty() || !state.colors.is_empty() {
        body = body.push(
            button(text("Reset colors").size(LABEL_SIZE))
                .style(button::secondary)
                .on_press(Message::ResetMoonColors)
                .boxed(),
        );
    }

    section("Moonveil theme", body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_color_leaves_the_design_alone_and_says_why() {
        let (mut state, design) = (State::default(), Design::default());
        let background = design.moon_theme.color(Seed::Background).to_string();

        let next = update(
            &mut state,
            &design,
            Message::SetMoonColor(Seed::Tint, background),
        );

        assert!(next.is_none());
        assert!(state.refused.is_some());

        let next = update(
            &mut state,
            &design,
            Message::SetMoonColor(Seed::Accent, "#33aa77".to_string()),
        );
        assert!(next.unwrap().moon_theme.colors.contains_key(&Seed::Accent));
        assert!(state.refused.is_none());
    }
}
