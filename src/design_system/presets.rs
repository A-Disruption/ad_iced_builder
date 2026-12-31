//! The roles and scales a new project starts with.
//!
//! These are opinion, and every one of them can be changed per project.

use super::{Across, Role, RoleId, RoleKey as K, SpaceStep::*, SystemDesign, TypeStep, Value};

fn role<const N: usize>(id: &str, name: &str, values: [(K, Value); N]) -> Role {
    Role {
        id: RoleId(id.to_string()),
        name: name.to_string(),
        values: values.into_iter().collect(),
    }
}

fn scale<S: Ord + Copy>(steps: &[S], pixels: &[f32]) -> std::collections::BTreeMap<S, f32> {
    debug_assert_eq!(steps.len(), pixels.len());
    steps.iter().copied().zip(pixels.iter().copied()).collect()
}

fn s(name: &str) -> Value {
    Value::style(name)
}

pub fn iced() -> SystemDesign {
    use TypeStep::*;
    use Value::{Fill, Px, Space, Type};

    SystemDesign {
        spacing: scale(
            super::SpaceStep::ALL,
            &[2.0, 5.0, 10.0, 15.0, 20.0, 25.0, 40.0],
        ),
        text: scale(TypeStep::ALL, &[14.0, 16.0, 18.0, 24.0, 28.0, 40.0]),
        roles: vec![
            role(
                "page",
                "Page",
                [
                    (K::Surface, s("Background")),
                    (K::PadY, Space(Lg)),
                    (K::PadX, Space(Lg)),
                    (K::Width, Fill),
                    (K::Height, Fill),
                    (K::Spacing, Space(Lg)),
                    (K::TitleSize, Type(Headline)),
                    (K::TextSize, Type(Body)),
                    (K::MainButton, s("Primary")),
                    (K::Button, s("Secondary")),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Body)),
                    (K::RuleStyle, s("Default")),
                    (K::RuleThickness, Px(1.0)),
                    (K::CellPadY, Space(Sm)),
                    (K::CellPadX, Space(Md)),
                    (K::CellTextSize, Type(Body)),
                    (K::PaneStyle, s("Bordered Box")),
                    (K::PanePadY, Space(Sm)),
                    (K::PanePadX, Space(Sm)),
                    (K::PaneSpacing, Space(Xs)),
                    (K::PaneTitleSize, Type(Label)),
                ],
            ),
            role(
                "sidebar",
                "Sidebar",
                [
                    (K::Surface, s("Bordered Box")),
                    (K::PadY, Space(Sm)),
                    (K::PadX, Space(Sm)),
                    (K::Width, Px(160.0)),
                    (K::Height, Fill),
                    (K::Spacing, Space(Xs)),
                    (K::TitleStyle, s("Secondary")),
                    (K::TitleSize, Type(Label)),
                    (K::TextSize, Type(Label)),
                    (K::MainButton, s("Subtle")),
                    (K::Button, s("Subtle")),
                    (K::ButtonWidth, Fill),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Label)),
                    (K::FieldWidth, Fill),
                    (K::RuleStyle, s("Weak")),
                    (K::RuleThickness, Px(1.0)),
                ],
            ),
            role(
                "toolbar",
                "Toolbar",
                [
                    (K::Surface, s("Rounded Box")),
                    (K::PadY, Space(Sm)),
                    (K::PadX, Space(Md)),
                    (K::Width, Fill),
                    (K::Align, Value::Across(Across::Center)),
                    (K::Spacing, Space(Sm)),
                    (K::TitleSize, Type(Title)),
                    (K::TextSize, Type(Label)),
                    (K::MainButton, s("Background")),
                    (K::Button, s("Background")),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Label)),
                    (K::RuleStyle, s("Default")),
                    (K::RuleThickness, Px(1.0)),
                ],
            ),
            role(
                "card",
                "Card",
                [
                    (K::Surface, s("Bordered Box")),
                    (K::PadY, Space(Md)),
                    (K::PadX, Space(Md)),
                    (K::Width, Fill),
                    (K::Spacing, Space(Sm)),
                    (K::TitleStyle, s("Default")),
                    (K::TitleSize, Type(Title)),
                    (K::TextStyle, s("Secondary")),
                    (K::TextSize, Type(Label)),
                    (K::MainButton, s("Primary")),
                    (K::Button, s("Secondary")),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Label)),
                    (K::FieldWidth, Fill),
                    (K::RuleStyle, s("Weak")),
                    (K::RuleThickness, Px(1.0)),
                    (K::CellPadY, Space(Xs)),
                    (K::CellPadX, Space(Sm)),
                    (K::CellTextSize, Type(Label)),
                ],
            ),
            role(
                "dialog",
                "Dialog",
                [
                    (K::Surface, s("Bordered Box")),
                    (K::PadY, Space(Xl)),
                    (K::PadX, Space(Xl)),
                    (K::Width, Fill),
                    (K::MaxWidth, Px(360.0)),
                    (K::Spacing, Space(Md)),
                    (K::TitleSize, Type(TitleLg)),
                    (K::TextSize, Type(Body)),
                    (K::MainButton, s("Primary")),
                    (K::Button, s("Subtle")),
                    (K::FieldPadY, Space(Sm)),
                    (K::FieldPadX, Space(Md)),
                    (K::FieldTextSize, Type(Body)),
                    (K::FieldWidth, Fill),
                    (K::RuleStyle, s("Weak")),
                    (K::RuleThickness, Px(1.0)),
                ],
            ),
        ],
    }
}

pub fn moonveil() -> SystemDesign {
    use TypeStep::*;
    use Value::{Fill, Px, Space, Type};

    SystemDesign {
        // Moonveil's own scales.
        spacing: scale(
            super::SpaceStep::ALL,
            &[2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0],
        ),
        text: scale(TypeStep::ALL, &[12.0, 14.0, 16.0, 22.0, 28.0, 45.0]),
        roles: vec![
            role(
                "page",
                "Page",
                [
                    (K::Surface, s("Surface")),
                    (K::PadY, Space(Xl)),
                    (K::PadX, Space(Xl)),
                    (K::Width, Fill),
                    (K::Height, Fill),
                    (K::Spacing, Space(Xl)),
                    (K::TitleStyle, s("Primary")),
                    (K::TitleSize, Type(Headline)),
                    (K::TextStyle, s("Secondary")),
                    (K::TextSize, Type(Body)),
                    (K::MainButton, s("Primary")),
                    (K::Button, s("Secondary")),
                    (K::FieldPadY, Space(Sm)),
                    (K::FieldPadX, Space(Md)),
                    (K::FieldTextSize, Type(Body)),
                    (K::RuleStyle, s("Standard")),
                    (K::CellPadY, Space(Sm)),
                    (K::CellPadX, Space(Md)),
                    (K::CellTextSize, Type(Body)),
                    (K::PaneStyle, s("Raised")),
                    (K::PanePadY, Space(Md)),
                    (K::PanePadX, Space(Md)),
                    (K::PaneSpacing, Space(Sm)),
                    (K::PaneTitleSize, Type(Label)),
                ],
            ),
            role(
                "sidebar",
                "Sidebar",
                [
                    (K::Surface, s("Canvas")),
                    (K::PadY, Space(Lg)),
                    (K::PadX, Space(Lg)),
                    (K::Width, Px(180.0)),
                    (K::Height, Fill),
                    (K::Spacing, Space(Xs)),
                    (K::TitleStyle, s("Muted")),
                    (K::TitleSize, Type(Label)),
                    (K::MainButton, s("Ghost")),
                    (K::Button, s("Ghost")),
                    (K::ButtonPadY, Space(Sm)),
                    (K::ButtonPadX, Space(Md)),
                    (K::ButtonWidth, Fill),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Label)),
                    (K::FieldWidth, Fill),
                    (K::RuleStyle, s("Subtle")),
                ],
            ),
            role(
                "toolbar",
                "Toolbar",
                [
                    (K::Surface, s("Raised")),
                    (K::PadY, Space(Md)),
                    (K::PadX, Space(Lg)),
                    (K::Width, Fill),
                    (K::Align, Value::Across(Across::Center)),
                    (K::Spacing, Space(Sm)),
                    (K::TitleStyle, s("Primary")),
                    (K::TitleSize, Type(Title)),
                    (K::TextStyle, s("Muted")),
                    (K::TextSize, Type(Label)),
                    (K::MainButton, s("Ghost")),
                    (K::Button, s("Ghost")),
                    (K::InputStyle, s("Subtle")),
                    (K::PickListStyle, s("Subtle")),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Label)),
                ],
            ),
            role(
                "card",
                "Card",
                [
                    (K::Surface, s("Raised, floating")),
                    (K::PadY, Space(Lg)),
                    (K::PadX, Space(Lg)),
                    (K::Width, Fill),
                    (K::Spacing, Space(Md)),
                    (K::TitleStyle, s("Primary")),
                    (K::TitleSize, Type(Title)),
                    (K::TextStyle, s("Secondary")),
                    (K::TextSize, Type(Body)),
                    (K::MainButton, s("Primary")),
                    (K::Button, s("Secondary")),
                    (K::FieldPadY, Space(Xs)),
                    (K::FieldPadX, Space(Sm)),
                    (K::FieldTextSize, Type(Label)),
                    (K::FieldWidth, Fill),
                    (K::RuleStyle, s("Subtle")),
                    (K::CellPadY, Space(Xs)),
                    (K::CellPadX, Space(Sm)),
                    (K::CellTextSize, Type(Label)),
                ],
            ),
            role(
                "dialog",
                "Dialog",
                [
                    (K::Surface, s("Modal")),
                    (K::PadY, Space(Xl)),
                    (K::PadX, Space(Xl)),
                    (K::Width, Fill),
                    (K::MaxWidth, Px(360.0)),
                    (K::Spacing, Space(Lg)),
                    (K::TitleStyle, s("Primary")),
                    (K::TitleSize, Type(TitleLg)),
                    (K::TextStyle, s("Secondary")),
                    (K::TextSize, Type(Body)),
                    (K::MainButton, s("Primary")),
                    (K::Button, s("Ghost")),
                    (K::FieldPadY, Space(Sm)),
                    (K::FieldPadX, Space(Md)),
                    (K::FieldTextSize, Type(Body)),
                    (K::FieldWidth, Fill),
                    (K::RuleStyle, s("Subtle")),
                ],
            ),
        ],
    }
}
