//! Writing the generated project to a folder.
//!
//! A list of what was written stays in the folder. Only files on it are ever
//! replaced, and not without asking if somebody changed them since.

use crate::database::exported::Exported;
use crate::database::store::as_key;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

/// The list of what was written.
const LIST: &str = ".adui-export.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Written {
    /// The project's views, to know it by.
    views: Vec<Uuid>,
    /// What the database has had so far.
    #[serde(default)]
    exported: Exported,
    /// The files, with a print of what was in them.
    files: BTreeMap<String, String>,
}

/// What the bar above the code has to say.
#[derive(Debug, Default)]
pub struct State {
    /// Where the project went the last time.
    pub folder: Option<PathBuf>,
    /// Whether it went wrong, and what there is to say.
    pub note: Option<(bool, String)>,
    /// The files somebody changed, which are only replaced when asked to.
    pub changed: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Name(String),
    /// Whether the exported application starts with the starting rows.
    WithRows(bool),
    Choose,
    /// The folder that was chosen.
    To(PathBuf),
    /// Exports again, over what was changed by hand.
    Replace,
    Cancel,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    /// These files were changed since they were written.
    Changed(Vec<String>),
    Because(String),
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self::Because(why)
    }
}

/// Where a generated file goes in the project.
pub fn path_of(name: &str) -> String {
    match name {
        "Cargo.toml" | "build.rs" => name.to_string(),
        "icons.toml" => format!("fonts/{name}"),
        _ => format!("src/{name}"),
    }
}

/// What tells two texts apart. Git may have changed the line endings.
fn print(text: &str) -> String {
    as_key(&format!("text {}", text.replace("\r\n", "\n")), "uuid")
}

/// The folder for the project: the chosen one if it was exported there
/// before, or else a new one inside it.
pub fn place(chosen: &Path, package: &str) -> PathBuf {
    match chosen.join(LIST).exists() {
        true => chosen.to_path_buf(),
        false => chosen.join(package),
    }
}

fn written(folder: &Path) -> Result<Option<Written>, String> {
    let list = folder.join(LIST);
    if list.exists() {
        let text = std::fs::read_to_string(&list).map_err(|error| error.to_string())?;
        let written = serde_json::from_str(&text);
        return written.map(Some).map_err(|error| format!("{} cannot be read: {error}", list.display()));
    }
    let is_empty = || std::fs::read_dir(folder).is_ok_and(|mut all| all.next().is_none());
    match !folder.exists() || is_empty() {
        true => Ok(None),
        false => Err(format!(
            "{} already has something else in it, so nothing was written",
            folder.display()
        )),
    }
}

/// What the database of the application in a folder has had so far, going by
/// the project and by the folder, whichever knows more.
pub fn exported(folder: &Path, views: &[Uuid], known: &Exported) -> Result<Exported, String> {
    let Some(before) = written(folder)? else { return Ok(known.clone()) };
    if !before.views.iter().any(|view| views.contains(view)) {
        return Err(format!(
            "{} has another project in it. Choose another folder, or give this one another name",
            folder.display()
        ));
    }
    if known.goes_on_from(&before.exported) {
        return Ok(known.clone());
    }
    if before.exported.goes_on_from(known) {
        // The project was not saved after that export.
        return Ok(before.exported);
    }
    Err(format!(
        "The application in {} has other tables than this project ever had, so its rows could \
         not be taken over. Choose another folder",
        folder.display()
    ))
}

/// Writes the files, and removes those from last time that are not needed.
pub fn write(
    folder: &Path,
    files: &HashMap<String, String>,
    views: Vec<Uuid>,
    exported: Exported,
    replace: bool,
) -> Result<(), Refused> {
    let before = written(folder)?.unwrap_or_default().files;
    let files: BTreeMap<_, _> = files.iter().map(|(name, text)| (path_of(name), text)).collect();
    // The list could say anything by now.
    let is_inside =
        |path: &str| Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
    let old: Vec<_> = before
        .keys()
        .filter(|path| !files.contains_key(*path) && is_inside(path))
        .cloned()
        .collect();

    let mut changed = Vec::new();
    for path in files.keys().chain(&old) {
        let at = folder.join(path);
        if !at.exists() {
            continue;
        }
        let print = std::fs::read_to_string(&at).ok().map(|text| print(&text));
        if print.is_none() || print.as_ref() != before.get(path) {
            changed.push(path.clone());
        }
    }
    if !changed.is_empty() && !replace {
        return Err(Refused::Changed(changed));
    }

    let said = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
    for (path, text) in &files {
        let at = folder.join(path);
        let parent = at.parent().expect("it is in the folder");
        std::fs::create_dir_all(parent).map_err(|error| said(parent, error))?;
        std::fs::write(&at, text).map_err(|error| said(&at, error))?;
    }
    for path in &old {
        let at = folder.join(path);
        if at.exists() {
            std::fs::remove_file(&at).map_err(|error| said(&at, error))?;
        }
    }
    let files = files.into_iter().map(|(path, text)| (path, print(text))).collect();
    let list = serde_json::to_string_pretty(&Written { views, exported, files })
        .map_err(|error| error.to_string())?;
    let at = folder.join(LIST);
    std::fs::write(&at, list).map_err(|error| said(&at, error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_files_are_replaced() {
        let folder = std::env::temp_dir().join(format!("adui-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let views = vec![Uuid::new_v4()];
        let files = |names: &[&str]| -> HashMap<String, String> {
            names.iter().map(|name| (name.to_string(), format!("// {name}\n"))).collect()
        };
        let put = |names: &[&str], replace| {
            write(&folder, &files(names), views.clone(), Exported::default(), replace)
        };
        put(&["Cargo.toml", "build.rs", "main.rs", "old.rs"], false).unwrap();
        assert_eq!(place(&folder, "app"), folder);
        std::fs::write(folder.join("src/mine.rs"), "mine").unwrap();
        // Another end to its lines is not another text.
        std::fs::write(folder.join("src/main.rs"), "// main.rs\r\n").unwrap();
        put(&["Cargo.toml", "main.rs", "old.rs"], false).unwrap();
        assert!(!folder.join("build.rs").exists(), "it would still be run");

        std::fs::write(folder.join("src/main.rs"), "changed").unwrap();
        std::fs::write(folder.join("src/old.rs"), "changed").unwrap();
        let refused = put(&["Cargo.toml", "main.rs"], false);
        let both = ["src/main.rs", "src/old.rs"].map(String::from).to_vec();
        assert_eq!(refused, Err(Refused::Changed(both)));
        assert_eq!(std::fs::read_to_string(folder.join("src/main.rs")).unwrap(), "changed");
        put(&["Cargo.toml", "main.rs"], true).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("src/main.rs")).unwrap(), "// main.rs\n");
        // One that somebody else made is in the way.
        assert_eq!(
            put(&["mine.rs"], false),
            Err(Refused::Changed(vec!["src/mine.rs".to_string()]))
        );
        assert_eq!(std::fs::read_to_string(folder.join("src/mine.rs")).unwrap(), "mine");

        assert!(exported(&folder, &[Uuid::new_v4()], &Exported::default()).is_err());
        assert!(exported(&folder, &views, &Exported::default()).is_ok());
        assert_eq!(place(&folder.join("src"), "app"), folder.join("src/app"));
        assert!(exported(&folder.join("src"), &views, &Exported::default()).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }
}
