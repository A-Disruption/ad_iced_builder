//! The Design page: what the project as a whole looks like.

use iced::Widget as _;
use iced::widget::{button, column, container, pick_list, row, space, text, text_input};
use iced::{Alignment, Element, Length};
use std::collections::BTreeMap;

use crate::controls::control_styling::*;
use crate::controls::{LABEL_COLUMN, field, field_grid, nothing, scroll_y, section};
use crate::design_system::moonveil::{Base, Hex, Seed};
use crate::design_system::{
    Design, DesignSystem, Prop, Role, RoleId, RoleKey, SpaceStep, TypeStep, Value,
};
use crate::views::design_controls::{describe, named_values};
use crate::views::theme_and_stylefn_builder::CustomThemes;

#[derive(Debug, Clone)]
pub enum Message {
    SetSystem(DesignSystem),
    SetMoonBase(Base),
    SetMoonColor(Seed, String),
    ResetMoonColors,
    /// Something was typed into one of the number entries.
    SetNumber(Number, String),
    /// Puts both scales back to what the system starts with.
    ResetSteps,
    SelectRole(RoleId),
    /// Adds a role that starts as a copy of this one.
    AddRole(RoleId),
    RenameRole(RoleId, String),
    RemoveRole(RoleId),
    ResetRole(RoleId),
    /// Decides one line of a role; `None` leaves it with no opinion.
    SetRoleValue(RoleId, RoleKey, Option<Value>),
}

/// Something on this page that is a number of pixels.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Number {
    Space(SpaceStep),
    Type(TypeStep),
    Role(RoleId, RoleKey),
}

impl Number {
    fn get(&self, design: &Design) -> Option<f32> {
        let system = design.current();

        match self {
            Self::Space(step) => system.spacing.get(step).copied(),
            Self::Type(step) => system.text.get(step).copied(),
            Self::Role(id, key) => match system.role(id)?.values.get(key)? {
                Value::Px(pixels) => Some(*pixels),
                _ => None,
            },
        }
    }

    fn set(&self, design: &mut Design, pixels: f32) {
        let system = design.current_mut();

        match self {
            Self::Space(step) => {
                system.spacing.insert(*step, pixels);
            }
            Self::Type(step) => {
                system.text.insert(*step, pixels);
            }
            Self::Role(id, key) => set_role_value(design, id, *key, Some(Value::Px(pixels))),
        }
    }

    /// Text of no size at all is not something iced can lay out.
    fn least(&self) -> f32 {
        match self {
            Self::Type(_) => 1.0,
            Self::Role(_, key) if key.target().1 == Prop::TextSize => 1.0,
            _ => 0.0,
        }
    }

    fn parse(&self, typed: &str) -> Option<f32> {
        typed
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|pixels| (self.least()..=10_000.0).contains(pixels))
    }
}

/// What is typed but not in the design: a number or color half written, or a
/// color Moonveil will not take.
#[derive(Debug, Default)]
pub struct State {
    colors: BTreeMap<Seed, String>,
    refused: Option<String>,
    numbers: BTreeMap<Number, String>,
    role: Option<RoleId>,
}

impl State {
    /// The role being edited: the one picked, while it still exists.
    fn role<'a>(&self, design: &'a Design) -> Option<&'a Role> {
        let system = design.current();

        self.role
            .as_ref()
            .and_then(|id| system.role(id))
            .or(system.roles.first())
    }

    /// What a number entry shows. What was typed stays as it was typed for as
    /// long as it means the number in the design, so `12.` can become `12.5`;
    /// after an undo it no longer does, and the design wins.
    fn number(&self, number: &Number, design: &Design) -> String {
        let pixels = number.get(design);

        self.numbers
            .get(number)
            .filter(|typed| match number.parse(typed) {
                Some(parsed) => Some(parsed) == pixels,
                None => true,
            })
            .cloned()
            .or(pixels.map(|pixels| pixels.to_string()))
            .unwrap_or_default()
    }
}

fn set_role_value(design: &mut Design, id: &RoleId, key: RoleKey, value: Option<Value>) {
    let system = design.current_mut();

    if let Some(role) = system.roles.iter_mut().find(|role| role.id == *id) {
        match value {
            Some(value) => role.values.insert(key, value),
            None => role.values.remove(&key),
        };
    }
}

/// The design after an edit, or `None` when the edit changes nothing yet.
///
/// Returned rather than written, so the caller can keep the one before for
/// undo.
pub fn update(state: &mut State, design: &Design, message: Message) -> Option<Design> {
    let mut next = design.clone();

    match message {
        Message::SetSystem(system) => {
            next.system = system;
            // Numbers typed belong to the other system's scales.
            state.numbers.clear();
        }
        Message::SetMoonBase(base) => {
            next.moon_theme.base = base;
            // Colors chosen for a dark theme are rarely readable on a light
            // one, and a base that is refused is no base at all.
            if next.moon_theme.build().is_err() {
                next.moon_theme.colors.clear();
            }
            state.colors.clear();
            state.refused = None;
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
            state.colors.clear();
            state.refused = None;
        }
        Message::SetNumber(number, typed) => {
            if let Some(pixels) = number.parse(&typed) {
                number.set(&mut next, pixels);
            }
            state.numbers.insert(number, typed);
        }
        Message::ResetSteps => {
            let preset = design.preset();
            next.current_mut().spacing = preset.spacing;
            next.current_mut().text = preset.text;
            state.numbers.clear();
        }
        Message::SelectRole(id) => state.role = Some(id),
        Message::AddRole(base) => state.role = Some(next.add_role(&base)),
        Message::RenameRole(id, name) => next.rename_role(&id, &name),
        Message::RemoveRole(id) => next.remove_role(&id),
        Message::ResetRole(id) => {
            if let Some(preset) = design.preset().role(&id) {
                for role in &mut next.current_mut().roles {
                    if role.id == id {
                        role.values = preset.values.clone();
                    }
                }
            }
            state.numbers.clear();
        }
        Message::SetRoleValue(id, key, value) => {
            state.numbers.remove(&Number::Role(id.clone(), key));
            set_role_value(&mut next, &id, key, value);
        }
    }

    (next != *design).then_some(next)
}

pub fn view<'a>(
    state: &'a State,
    design: &'a Design,
    custom_styles: &'a CustomThemes,
) -> Element<'a, Message> {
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
        container(column![
            system,
            theme,
            steps(state, design),
            roles(state, design, custom_styles)
        ]
        .spacing(MAIN_SPACING))
            .width(Length::Fill.max(720))
            .padding(10),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

fn number_input<'a>(state: &State, design: &Design, number: Number) -> Element<'a, Message> {
    let typed = state.number(&number, design);
    let is_applied = number.parse(&typed).is_some();

    row![
        text_input("0", typed)
            .on_input(move |typed| Message::SetNumber(number.clone(), typed))
            .width(80),
        text(if is_applied { "px" } else { "not applied" })
            .size(LABEL_SIZE)
            .style(if is_applied { text::secondary } else { text::warning }),
    ]
    .spacing(LABEL_SPACING)
    .align_y(Alignment::Center)
    .boxed()
}

fn labelled<'a>(label: String, control: Element<'a, Message>) -> Element<'a, Message> {
    row![
        container(text(label).size(LABEL_SIZE).style(text::secondary)).width(LABEL_COLUMN),
        control,
    ]
    .spacing(LABEL_SPACING)
    .align_y(Alignment::Center)
    .boxed()
}

fn steps<'a>(state: &State, design: &Design) -> Element<'a, Message> {
    let entry = |label: String, number| labelled(label, number_input(state, design, number));
    let spacing = SpaceStep::ALL
        .iter()
        .map(|step| entry(step.to_string(), Number::Space(*step)))
        .collect();
    let sizes = TypeStep::ALL
        .iter()
        .map(|step| entry(step.to_string(), Number::Type(*step)))
        .collect();

    let preset = design.preset();
    let current = design.current();
    let is_changed = current.spacing != preset.spacing || current.text != preset.text;

    section(
        "Steps",
        column![
            text("Changing a step changes everything that uses it.")
                .size(LABEL_SIZE)
                .style(text::secondary),
            row![
                column![text("Spacing").size(LABEL_SIZE), field_grid(spacing)]
                    .spacing(LABEL_SPACING),
                column![text("Text sizes").size(LABEL_SIZE), field_grid(sizes)]
                    .spacing(LABEL_SPACING),
            ]
            .spacing(MAIN_SPACING),
            button(text("Reset steps").size(LABEL_SIZE))
                .style(button::secondary)
                .on_press_maybe(is_changed.then_some(Message::ResetSteps)),
        ]
        .spacing(SECTION_SPACING),
    )
}

/// One entry of a role line's list. `None` is no opinion.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    label: String,
    value: Option<Value>,
}

fn roles<'a>(
    state: &State,
    design: &'a Design,
    custom_styles: &CustomThemes,
) -> Element<'a, Message> {
    let Some(role) = state.role(design) else {
        return section("Roles", text("This project has no roles.").size(LABEL_SIZE));
    };

    let tabs = design.current().roles.iter().map(|candidate| {
        button(text(&candidate.name).size(LABEL_SIZE))
            .style(if candidate.id == role.id {
                button::primary
            } else {
                button::secondary
            })
            .on_press(Message::SelectRole(candidate.id.clone()))
            .boxed()
    });

    let preset = design.preset();
    let preset = preset.role(&role.id);
    let is_changed = preset.is_some_and(|preset| preset.values != role.values);
    let id = role.id.clone();

    let mut body = column![
        row(tabs).spacing(LABEL_SPACING).wrap(),
        field(
            "Name",
            text_input("Name", &role.name)
                .on_input(move |name| Message::RenameRole(id.clone(), name))
                .width(Length::Fill),
        ),
    ]
    .spacing(SECTION_SPACING);

    for (title, keys) in RoleKey::SECTIONS {
        let fields = keys
            .iter()
            .map(|key| role_line(state, design, custom_styles, role, *key))
            .collect();

        body = body.push(
            column![text(title).size(LABEL_SIZE), field_grid(fields)]
                .spacing(LABEL_SPACING)
                .boxed(),
        );
    }

    body = body.push(
        row![
            button(text(format!("New role from {}", role.name)).size(LABEL_SIZE))
                .style(button::secondary)
                .on_press(Message::AddRole(role.id.clone())),
            button(text("Reset role").size(LABEL_SIZE))
                .style(button::secondary)
                .on_press_maybe(is_changed.then(|| Message::ResetRole(role.id.clone()))),
            // A built-in one cannot be made again by hand, so it stays.
            button(text("Remove role").size(LABEL_SIZE))
                .style(button::danger)
                .on_press_maybe(
                    preset
                        .is_none()
                        .then(|| Message::RemoveRole(role.id.clone()))
                ),
        ]
        .spacing(LABEL_SPACING)
        .boxed(),
    );

    section("Roles", body)
}

fn role_line<'a>(
    state: &State,
    design: &Design,
    custom_styles: &CustomThemes,
    role: &Role,
    key: RoleKey,
) -> Element<'a, Message> {
    let scales = design.current();
    let (kind, prop) = key.target();
    let current = role.values.get(&key).cloned();

    let choice = |value: Option<Value>| Choice {
        label: match &value {
            None => "Not set".to_string(),
            Some(Value::Px(_)) => "Pixels".to_string(),
            Some(value) => describe(value, scales),
        },
        value,
    };

    let mut options = vec![choice(None)];
    options.extend(
        named_values(prop, kind, design.system, custom_styles)
            .into_iter()
            .map(|value| choice(Some(value))),
    );

    let takes_pixels = !matches!(prop, Prop::Style | Prop::Weight | Prop::Align);
    if takes_pixels {
        // Starts from what the line measures now, so picking it moves nothing.
        let pixels = current
            .as_ref()
            .and_then(|value| scales.pixels(value))
            .unwrap_or(match prop {
                Prop::Width | Prop::MaxWidth | Prop::Height => 320.0,
                Prop::TextSize => 16.0,
                Prop::Thickness => 1.0,
                _ => 0.0,
            });
        options.push(choice(Some(Value::Px(pixels))));
    }

    let id = role.id.clone();
    let picker = pick_list(
        Some(choice(current.clone())),
        options,
        |choice: &Choice| choice.label.clone(),
    )
    .on_select(move |choice: Choice| Message::SetRoleValue(id.clone(), key, choice.value))
    .width(Length::Fill);

    let pixels = match current {
        Some(Value::Px(_)) => number_input(state, design, Number::Role(role.id.clone(), key)),
        _ => nothing(),
    };

    labelled(
        key.to_string(),
        row![picker, pixels]
            .spacing(LABEL_SPACING)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .boxed(),
    )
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
                    .width(LABEL_COLUMN),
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

    fn apply(state: &mut State, design: &mut Design, message: Message) {
        if let Some(next) = update(state, design, message) {
            *design = next;
        }
    }

    #[test]
    fn a_step_is_changed_by_typing_a_number() {
        let (mut state, mut design) = (State::default(), Design::default());
        let md = Number::Space(SpaceStep::Md);

        for (typed, pixels) in [("1", 1.0), ("16", 16.0), ("", 16.0), ("-4", 16.0), ("NaN", 16.0)] {
            let message = Message::SetNumber(md.clone(), typed.to_string());
            apply(&mut state, &mut design, message);

            assert_eq!(design.iced.spacing[&SpaceStep::Md], pixels, "{typed:?}");
            assert_eq!(state.number(&md, &design), typed);
        }

        // An undo puts another design underneath what was typed.
        apply(&mut state, &mut design, Message::SetNumber(md.clone(), "20".to_string()));
        assert_eq!(state.number(&md, &Design::default()), "15");
    }

    #[test]
    fn a_new_role_is_a_copy_in_both_systems() {
        let (mut state, mut design) = (State::default(), Design::default());
        let card = RoleId("card".to_string());

        apply(&mut state, &mut design, Message::AddRole(card.clone()));
        let id = state.role(&design).unwrap().id.clone();
        assert_ne!(id, card);
        apply(&mut state, &mut design, Message::RenameRole(id.clone(), "Panel".to_string()));

        for system in [&design.iced, &design.moonveil] {
            let role = system.role(&id).unwrap();
            assert_eq!(role.name, "Panel");
            assert_eq!(role.values, system.role(&card).unwrap().values);
        }

        // Its own from here on.
        let message = Message::SetRoleValue(id.clone(), RoleKey::PadY, None);
        apply(&mut state, &mut design, message);
        assert!(design.iced.role(&card).unwrap().values.contains_key(&RoleKey::PadY));

        apply(&mut state, &mut design, Message::RemoveRole(id.clone()));
        assert!(design.iced.role(&id).is_none() && design.moonveil.role(&id).is_none());
        assert!(state.role(&design).is_some());
    }

    #[test]
    fn resetting_a_role_puts_back_the_built_in_one() {
        let (mut state, mut design) = (State::default(), Design::default());
        let card = RoleId("card".to_string());

        let message = Message::SetRoleValue(card.clone(), RoleKey::Surface, None);
        apply(&mut state, &mut design, message);
        assert_ne!(design, Design::default());

        apply(&mut state, &mut design, Message::ResetRole(card));
        assert_eq!(design, Design::default());
    }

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
