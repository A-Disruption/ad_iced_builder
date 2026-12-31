//! What the builder itself looks like, as opposed to the project made in it.
//!
//! The builder wears Moonveil. Its widgets still run on iced's theme, because
//! the tree, the node graphs and the window frame know no other, so each asks
//! Moonveil for the finished appearance.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use iced::Theme;
use serde::{Deserialize, Serialize};

use crate::design_system::moonveil::host_theme;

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

impl std::fmt::Display for Look {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Look::Dark => "Dark",
            Look::Light => "Light",
            Look::HighContrast => "High contrast",
        })
    }
}

/// What is remembered on this computer, whatever project is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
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
    fn settings_are_remembered() {
        let folder = std::env::temp_dir().join(format!("ad-ui-{}", uuid::Uuid::new_v4()));
        let path = folder.join("settings.json");
        assert_eq!(Settings::read(&path), Settings::default());

        let settings = Settings { look: Look::HighContrast };
        settings.write(&path).unwrap();
        assert_eq!(Settings::read(&path), settings);

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::read(&path), Settings::default());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
