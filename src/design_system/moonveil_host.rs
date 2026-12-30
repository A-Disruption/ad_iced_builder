//! Moonveil's colors, as the iced theme its guests are drawn in.
//!
//! Widgets that only know `iced::Theme` are drawn in this one, so everything
//! on screen takes its colors from the same place.

/// The iced theme that goes with a Moonveil one.
pub fn host_theme(theme: &moonveil::Theme) -> iced::Theme {
    use iced::theme::palette::{Background, Pair, Palette, Seed};

    let colors = theme.colors();
    let text = colors.content.primary;
    let pair = |color: moonveil::Color, text: moonveil::Color| Pair {
        color: color.into(),
        text: text.into(),
    };

    let seed = Seed {
        background: colors.surfaces.surface.into(),
        text: text.into(),
        primary: colors.accent.indicator.into(),
        success: colors.success.indicator.into(),
        warning: colors.warning.indicator.into(),
        danger: colors.danger.indicator.into(),
    };
    let background = Background {
        base: pair(colors.surfaces.surface, text),
        weakest: pair(colors.surfaces.canvas, text),
        weaker: pair(colors.surfaces.inset, text),
        weak: pair(colors.surfaces.overlay, colors.content.muted),
        neutral: pair(colors.surfaces.overlay, text),
        strong: pair(colors.borders.standard, text),
        stronger: pair(colors.borders.standard, text),
        strongest: pair(colors.borders.strong, text),
    };

    iced::Theme::custom_with_fn(theme.to_string(), seed, |seed| Palette {
        background,
        ..Palette::generate(seed)
    })
}
