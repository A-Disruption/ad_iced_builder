//! What an AI has to know to build a project, and where it finds that out.

use crate::design_system::Design;
use crate::project_file::{describe, flows};
use std::path::Path;

/// Everything on one page. What there is comes from the code.
pub fn text() -> String {
    include_str!("guide.md")
        .replace("\r\n", "\n")
        .replace("{program}", &program())
        .replace("{example}", &include_str!("../project_file/sample.adui").replace("\r\n", "\n"))
        .replace("{books}", &include_str!("books.adui").replace("\r\n", "\n"))
        .replace("{hours}", &include_str!("hours.adui").replace("\r\n", "\n"))
        .replace("{press}", crate::command::HOW_TO_PRESS)
        .replace("{types}", describe::TYPES)
        .replace("{design}", &describe::design(&Design::default()))
        .replace("{steps}", &flows::help())
        .replace("{widgets}", &describe::widgets())
}

/// The same for an AI that works in the open window, and not on a file.
pub fn for_tools() -> String {
    let text = text();
    let rest = text.find("## An example\n").expect("the guide has examples");
    let mine = include_str!("guide_tools.md").replace("\r\n", "\n");
    // What the builder keeps for itself is not shown there.
    let rest = text[rest..].replace("- Comments you write are lost when the person saves in the builder.\n", "- Comments are not kept.\n");
    mine + rest.as_str()
}

/// This program, the way it is started in a terminal.
fn program() -> String {
    let path = std::env::current_exe().map(|path| path.to_string_lossy().replace('\\', "/"));
    match path {
        Ok(path) if path.contains(' ') => format!("\"{path}\""),
        Ok(path) => path,
        Err(_) => "ad_iced_builder".to_string(),
    }
}

/// Writes what an AI looks for in a folder. Files that are there stay as they
/// are. Returns what there is to say about it.
pub fn write_beside(project: &Path) -> Result<String, String> {
    let project = std::path::absolute(project).map_err(|error| error.to_string())?;
    let folder = project.parent().ok_or("The project is in no folder")?;
    let program = program();
    let agents = format!(
        "# Working on the projects in this folder\n\n\
         The `.adui` files here are desktop applications, made with ad_iced_builder. \
         Each is one text file that you can change; do not write Rust for them.\n\n\
         Before you change or make one, read all of what this prints:\n\n    {program} guide\n\n\
         The person may be watching in the builder: work in the project they have open, in small steps that each work.\n\n\
         After every step:\n\n    {program} check <project>.adui\n\n\
         The program also uses (`press`) and draws (`picture`) an application, so you can try what you made.\n"
    );
    let files = [("AGENTS.md", agents.as_str()), ("CLAUDE.md", "@AGENTS.md\n")];
    let (mut made, mut there) = (Vec::new(), Vec::new());
    for (name, text) in files {
        use std::io::Write;
        match std::fs::File::create_new(folder.join(name)) {
            Ok(mut file) => {
                file.write_all(text.as_bytes()).map_err(|error| format!("{name}: {error}"))?;
                made.push(name);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => there.push(name),
            Err(error) => return Err(format!("{name}: {error}")),
        }
    }
    let mut said = String::new();
    if !made.is_empty() {
        said += &format!(
            "Made {} in {}. Start Claude or Codex in that folder and say what you want.",
            made.join(" and "),
            folder.display()
        );
    }
    if !there.is_empty() {
        said += &format!(
            "{}{} was there already and is unchanged. For an AI to know what to do, it needs this line: \
             Before changing an .adui file, read what `{program} guide` prints.",
            if made.is_empty() { "" } else { "\n" },
            there.join(" and ")
        );
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_is_complete() {
        let text = text();
        for left in ["{books}", "{hours}", "{press}", "{program}", "{example}", "{types}", "{design}", "{steps}", "{widgets}"] {
            assert!(!text.contains(left), "{left}");
        }
        assert!(text.contains("Build in small steps"));
        assert!(text.contains("pick_list: one of several") && text.contains("- for each: tickets"));
        let tools = for_tools();
        assert!(tools.contains("set_design") && tools.contains("## Flows") && !tools.contains("PROGRAM"), "{tools}");
        // The example in it is one that works.
        let example = text.split("```yaml\n").nth(1).unwrap().split("```").next().unwrap();
        let read = crate::project_file::read(example).unwrap();
        assert!(read.hints.is_empty() && read.notes.is_empty(), "{:?}", read.hints);
    }

    #[test]
    fn files_that_are_there_stay() {
        let folder = std::env::temp_dir().join(format!("adui-guide-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("CLAUDE.md"), "mine").unwrap();
        let said = write_beside(&folder.join("shop.adui")).unwrap();
        assert!(said.contains("Made AGENTS.md") && said.contains("CLAUDE.md was there"), "{said}");
        assert_eq!(std::fs::read_to_string(folder.join("CLAUDE.md")).unwrap(), "mine");
        assert!(std::fs::read_to_string(folder.join("AGENTS.md")).unwrap().contains(" guide\n"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
