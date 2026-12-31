//! What the builder itself looks like, as opposed to the project made in it.
//!
//! The builder wears Moonveil. Its widgets still run on iced's theme, because
//! the tree, the node graphs and the window frame know no other, so each asks
//! Moonveil for the finished appearance.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use iced::Theme;
use iced::advanced::text::highlighter;
use serde::{Deserialize, Serialize};

use crate::design_system::moonveil::host_theme;

pub mod widget;

/// Captions, labels and hints.
pub const SMALL: f32 = 12.0;
/// What is read and typed.
pub const BODY: f32 = 14.0;
/// The name of a group or of what is selected.
pub const TITLE: f32 = 16.0;
/// The name of a page.
pub const HEADING: f32 = 22.0;

/// Which of Moonveil's themes the builder is in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    Dark,
    Light,
    HighContrast,
}

struct Dressed {
    moon: moonveil::Theme,
    host: Theme,
}

static LOOKS: LazyLock<[Dressed; 3]> = LazyLock::new(|| {
    [
        moonveil::Theme::default_dark(),
        moonveil::Theme::default_light(),
        moonveil::Theme::default_high_contrast(),
    ]
    .map(|moon| Dressed { host: host_theme(&moon), moon })
});

impl Look {
    pub const ALL: [Look; 3] = [Look::Dark, Look::Light, Look::HighContrast];

    pub fn theme(self) -> &'static Theme {
        &LOOKS[self as usize].host
    }
}

/// The Moonveil theme that goes with the iced one a widget is drawn in. What
/// is not one of the builder's own is drawn as in the dark.
pub fn moon(theme: &Theme) -> &'static moonveil::Theme {
    let surface = |theme: &Theme| theme.palette().background.base.color;
    let dressed = LOOKS.iter().find(|look| surface(&look.host) == surface(theme));
    &dressed.unwrap_or(&LOOKS[0]).moon
}

/// The color of a piece of code.
pub fn code(kind: tree_sitter_highlighter::TokenKind, theme: &Theme) -> highlighter::Style {
    use tree_sitter_highlighter::TokenKind::*;

    let colors = moon(theme).colors();
    let syntax = colors.syntax;
    let color = match kind {
        Comment => syntax.comment,
        String => syntax.string,
        Number => syntax.constant,
        Keyword | SelfKeyword | Lifetime => syntax.keyword,
        Type => syntax.type_name,
        Function | Macro => syntax.function,
        Error => colors.danger.foreground,
        Namespace | ModulePath | Operator | Arrow | Reference | Punctuation => colors.content.secondary,
        Rainbow1 | Rainbow2 | Rainbow3 | Rainbow4 | Rainbow5 | Rainbow6 => colors.content.secondary,
        Constructor | Variable | Parameter | Field | Default => colors.content.primary,
    };
    highlighter::Style { color: Some(color.into()), style: None }
}

/// The header and content of something that folds.
pub fn fold(theme: &Theme, status: widgets::collapsible::Status) -> widgets::collapsible::Style {
    let moon = moon(theme);
    let colors = moon.colors();
    let header = match status {
        widgets::collapsible::Status::Active => colors.surfaces.raised,
        _ => colors.surfaces.overlay,
    };
    widgets::collapsible::Style {
        title_text_color: Some(colors.content.primary.into()),
        header_background: Some(iced::Color::from(header).into()),
        content_text_color: Some(colors.content.primary.into()),
        content_background: None,
        border: iced::border::rounded(moon.appearance().radius.md),
        shadow: Default::default(),
        header_shadow: Default::default(),
    }
}

impl std::fmt::Display for Look {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Look::Dark => "Dark",
            Look::Light => "Light",
            Look::HighContrast => "High contrast",
        })
    }
}

/// Code is read in columns.
pub const CODE: iced::Font = iced::Font {
    family: iced::font::Family::Name("Consolas"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

/// What is remembered on this computer, whatever project is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    pub panes: crate::views::editor_panes::Shown,
}

/// Beside the user's templates. Tests have none.
fn path() -> Option<PathBuf> {
    crate::templates::own::path().map(|path| path.with_file_name("settings.json"))
}

impl Settings {
    /// The settings, or the defaults where there are none to be read.
    pub fn load() -> Self {
        path().map(|path| Self::read(&path)).unwrap_or_default()
    }

    fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn save(self) -> Result<(), String> {
        path().map_or(Ok(()), |path| self.write(&path))
    }

    fn write(self, path: &Path) -> Result<(), String> {
        let write = || {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(path, serde_json::to_string_pretty(&self)?)
        };
        write().map_err(|error| format!("{} can't be saved: {error}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_look_finds_its_moonveil() {
        for (look, dressed) in Look::ALL.into_iter().zip(LOOKS.iter()) {
            assert!(std::ptr::eq(moon(look.theme()), &dressed.moon), "{look}");
        }
    }

    #[test]
    fn settings_are_remembered() {
        let folder = std::env::temp_dir().join(format!("ad-ui-{}", uuid::Uuid::new_v4()));
        let path = folder.join("settings.json");
        assert_eq!(Settings::read(&path), Settings::default());

        let mut settings = Settings { look: Look::HighContrast, ..Settings::default() };
        settings.panes.toggle(crate::views::editor_panes::PaneKind::Code);
        settings.write(&path).unwrap();
        assert_eq!(Settings::read(&path), settings);

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::read(&path), Settings::default());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
