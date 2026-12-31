//! Notes how a project looks after every change to its file, to see how
//! somebody built it.

use super::Said;
use crate::live::Snapshot;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOOK_EVERY: Duration = Duration::from_millis(250);

pub fn record(rest: &[&str]) -> Said {
    let [project, folder] = rest else {
        return Err("This needs a project and a new folder: `record shop.adui steps`".to_string());
    };
    let mut record = Record::new(Path::new(project), Path::new(folder))?;
    println!("Recording {project} in {folder}. Ctrl+C ends it.");
    // Read once it stayed the same for a moment, as the builder does.
    let mut before = None;
    loop {
        let now = std::fs::read_to_string(project).ok();
        if now == before
            && let Some(text) = now.as_deref().filter(|text| *text != record.last)
        {
            print!("{}", record.step(text)?);
        }
        before = now;
        std::thread::sleep(LOOK_EVERY);
    }
}

struct Record {
    project: PathBuf,
    folder: PathBuf,
    begun: Instant,
    steps: usize,
    last: String,
    /// The last version without mistakes.
    good: Option<Snapshot>,
}

impl Record {
    fn new(project: &Path, folder: &Path) -> Result<Self, String> {
        std::fs::create_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        Ok(Self {
            project: project.to_path_buf(),
            folder: folder.to_path_buf(),
            begun: Instant::now(),
            steps: 0,
            last: String::new(),
            good: None,
        })
    }

    /// Keeps a version of the project with its picture, and returns the line
    /// that is written about it.
    fn step(&mut self, text: &str) -> Result<String, String> {
        let failed = |error: std::io::Error| error.to_string();
        let file = self.folder.join(format!("{:02}.adui", self.steps));
        std::fs::write(&file, text).map_err(failed)?;
        let what = match crate::project_file::read(text) {
            Err(troubles) => format!("{} mistakes, so nothing new was shown", troubles.len()),
            Ok(read) => {
                let now = Snapshot::of(&read.data.views, text);
                let changes = self.good.as_ref().map(|good| now.since(good));
                self.good = Some(now);
                let page = changes.as_ref().and_then(|changes| changes.page);
                let page = page.and_then(|page| read.data.views.get(&page)).map(|view| view.name.clone());
                let (file, picture) = (file.to_string_lossy(), file.with_extension("png"));
                let picture = picture.to_string_lossy();
                let mut words = vec![&*file, &*picture];
                words.extend(page.iter().flat_map(|page| ["--page", page.as_str()]));
                let drawn = matches!(super::press::picture(&words), Ok((_, true)));
                let what = changes.map_or("how it began".to_string(), |changes| changes.words);
                if drawn { what } else { format!("{what} (it opens, but cannot be used yet)") }
            }
        };
        let line = format!("{:02}  after {:>4} s  {what}\n", self.steps, self.begun.elapsed().as_secs());
        let log = self.folder.join("steps.txt");
        let mut log = std::fs::OpenOptions::new().create(true).append(true).open(log).map_err(failed)?;
        if self.steps == 0 {
            writeln!(log, "{}", self.project.display()).map_err(failed)?;
        }
        log.write_all(line.as_bytes()).map_err(failed)?;
        self.steps += 1;
        self.last = text.to_string();
        Ok(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_is_kept_with_a_picture() {
        crate::command::draw_without_graphics_card();
        let folder = std::env::temp_dir().join(format!("adui-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut record = Record::new(Path::new("books.adui"), &folder).unwrap();
        let books = include_str!("books.adui").replace("\r\n", "\n");
        assert!(record.step(&books).unwrap().contains("how it began"));
        assert!(record.step("app: [").unwrap().contains("mistakes"));
        let more = books.replacen("\nflows:\n", "\n  Help:\n    layout: { column: }\nflows:\n", 1);
        assert!(record.step(&more).unwrap().contains("New page Help"));
        assert!(folder.join("00.png").exists() && folder.join("02.png").exists());
        assert_eq!(std::fs::read_to_string(folder.join("steps.txt")).unwrap().lines().count(), 4);
        // Never into a folder that is there.
        assert!(Record::new(Path::new("books.adui"), &folder).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
