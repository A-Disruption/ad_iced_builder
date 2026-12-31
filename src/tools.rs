//! What an AI can do in the open window, as if it pressed what is there.
//!
//! The AI's program starts this one as `ad_iced_builder tools <file>`, which
//! is [`crate::command::tools`]. That one asks the window over a connection
//! that only programs on this computer reach, which needs the word from a
//! file in the person's own folder, and which is there only while the AI is
//! at work.

pub mod window;

use iced::futures::channel::mpsc;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// What this is called where an AI's program lists its tools.
pub const SERVER: &str = "builder";

/// How long the person may think about a question before the AI hears that
/// nothing came of it.
const PATIENCE: Duration = Duration::from_secs(15 * 60);

/// Longer than any project is.
const MOST: u64 = 16 << 20;

pub type Answer = Result<String, String>;

/// Something the AI wants done.
#[derive(Clone)]
pub struct Request {
    pub tool: String,
    pub input: Json,
    answer: Arc<Mutex<Option<SyncSender<Answer>>>>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Request({})", self.tool)
    }
}

impl Request {
    pub fn answer(&self, answer: Answer) {
        let to = self.answer.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(to) = to {
            let _ = to.send(answer);
        }
    }
}

/// What the other side has to know to get in.
#[derive(Clone, Serialize, Deserialize)]
pub struct Address {
    port: u16,
    word: String,
    pub project: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Call {
    word: String,
    tool: String,
    input: Json,
}

/// The way into the window. It closes when this is dropped.
#[derive(Debug)]
pub struct Door {
    /// Where the address is written down.
    pub file: PathBuf,
    port: u16,
    closed: Arc<AtomicBool>,
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        // It is waiting for somebody to come.
        let _ = TcpStream::connect_timeout(&here(self.port), Duration::from_millis(200));
        let _ = std::fs::remove_file(&self.file);
    }
}

fn here(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

/// Lets an AI in that works on this project. What it wants comes from the
/// receiver.
pub fn open(project: &Path) -> Result<(Door, mpsc::UnboundedReceiver<Request>), String> {
    // Tests stay out of the person's folder.
    let folder = crate::templates::own::path().and_then(|path| path.parent().map(Path::to_path_buf));
    let folder = folder.unwrap_or_else(std::env::temp_dir);
    let wrong = |error: std::io::Error| format!("The AI cannot reach this window: {error}");
    std::fs::create_dir_all(&folder).map_err(wrong)?;
    let listener = TcpListener::bind(here(0)).map_err(wrong)?;
    let port = listener.local_addr().map_err(wrong)?.port();
    let word = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let file = folder.join(format!("window-{}-{port}.json", std::process::id()));
    let address = Address { port, word: word.clone(), project: project.to_path_buf() };
    std::fs::write(&file, json!(address).to_string()).map_err(wrong)?;

    let closed = Arc::new(AtomicBool::new(false));
    let door = Door { file, port, closed: closed.clone() };
    let (send, requests) = mpsc::unbounded();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if closed.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            let (send, word) = (send.clone(), word.clone());
            std::thread::spawn(move || hear(stream, &word, &send));
        }
    });
    Ok((door, requests))
}

/// One question and its answer.
fn hear(mut stream: TcpStream, word: &str, send: &mpsc::UnboundedSender<Request>) -> Option<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut line = String::new();
    BufReader::new(stream.try_clone().ok()?).take(MOST).read_line(&mut line).ok()?;
    let call: Call = serde_json::from_str(&line).ok()?;
    if call.word != word {
        return None;
    }
    let (answer, answered) = sync_channel(1);
    let request = Request { tool: call.tool, input: call.input, answer: Arc::new(Mutex::new(Some(answer))) };
    let said = match send.unbounded_send(request) {
        Ok(()) => answered.recv_timeout(PATIENCE).unwrap_or(Err("The window did not answer".to_string())),
        Err(_) => Err("The window does not listen any more".to_string()),
    };
    writeln!(stream, "{}", json!(said)).ok()
}

impl Address {
    pub fn read(file: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(file).map_err(|_| "The builder's window is closed, or the person stopped this")?;
        serde_json::from_str(&text).map_err(|error| format!("The window's address cannot be read: {error}"))
    }

    /// Asks the window for something, and waits until it is done.
    pub fn ask(&self, tool: &str, input: &Json) -> Answer {
        let gone = |_| "The builder's window is closed, or the person stopped this".to_string();
        let mut stream = TcpStream::connect_timeout(&here(self.port), Duration::from_secs(5)).map_err(gone)?;
        let call = Call { word: self.word.clone(), tool: tool.to_string(), input: input.clone() };
        writeln!(stream, "{}", json!(call)).map_err(gone)?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).map_err(gone)?;
        serde_json::from_str(&line).unwrap_or(Err("The builder's window did not answer".to_string()))
    }
}

/// All there is, as an AI's program wants it listed.
pub fn list() -> Json {
    let tool = |name: &str, about: &str, only_reads: bool, properties: Json, required: &[&str]| {
        json!({
            "name": name,
            "description": about,
            "inputSchema": { "type": "object", "properties": properties, "required": required },
            "annotations": { "readOnlyHint": only_reads, "destructiveHint": false, "openWorldHint": false },
        })
    };
    let text = |about: &str| json!({ "type": "string", "description": about });
    let texts = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "description": about });
    json!([
        tool(
            "guide",
            "How projects are written: the notation, examples, flows, widgets. Read it once before the first \
             change, unless it is in the conversation already.",
            true,
            json!({}),
            &[],
        ),
        tool(
            "look_up",
            "All settings and events of kinds of widgets, or of steps of flows. Ask for everything the next \
             step needs in one call.",
            true,
            json!({ "words": texts("Such as [\"slider\", \"data_table\", \"for each\", \"design\", \"icons arrow\"]") }),
            &["words"],
        ),
        tool(
            "read_project",
            "The project as it is in the window now, or one part of it.",
            true,
            json!({ "at": text("A part, such as pages/Orders, pages/Orders/#save or flows/Add. All of it if left out") }),
            &[],
        ),
        tool(
            "change_project",
            "Changes parts of the project in the window, all at once or none. Says at once what is wrong with \
             the result. Put everything that belongs to one step into one call: a whole section, or a page with \
             its state and flows.",
            false,
            json!({ "changes": {
                "type": "array",
                "description": "Done one after the other. Each has `at`, with `yaml` or `how: remove`; or `find` with `replace`.",
                "items": { "type": "object", "properties": {
                    "at": text(
                        "The part: app, design, types/Order, pages/Orders, pages/Orders/state/note, \
                         pages/Orders/layout, flows/Add. A widget with a name is pages/Orders/#save."
                    ),
                    "how": { "type": "string", "enum": ["put", "into", "before", "after", "remove"], "description":
                        "put (if left out): in place of what is there, or new. into: as the last inside this page or \
                         widget. before, after: beside this widget." },
                    "yaml": text("What goes there, without the name in `at`. For widgets, one or a list."),
                    "find": text("For a small change: a text that is in the project once, as read_project writes it"),
                    "replace": text("What to write in its place"),
                } },
            } }),
            &["changes"],
        ),
        tool(
            "set_design",
            "Chooses the design system and theme, as on the Design page. Do this before building.",
            false,
            json!({
                "system": { "type": "string", "enum": ["Iced", "Moonveil"] },
                "theme": text("For Moonveil: Dark, Light or High contrast. For Iced: a theme of iced's, such as Dark, Light, Nord or Dracula"),
            }),
            &[],
        ),
        tool(
            "list_templates",
            "The templates there are: ready sections, pages and frames with a menu, and those the person saved. \
             Look here before you build something by hand.",
            true,
            json!({}),
            &[],
        ),
        tool(
            "add_template",
            "Puts a template into the project and returns what it became, to change from there.",
            false,
            json!({
                "template": text("Its name"),
                "type": text("With List, Detail or Form: one of the project's types, whose fields and flows the page gets"),
                "name": text("What to call the new page"),
                "at": text("For a section: where it goes, such as pages/Orders or pages/Orders/#list. On a new page if left out"),
            }),
            &["template"],
        ),
        tool(
            "save_template",
            "Saves a page or a widget, with its state and flows, as a template for all of the person's projects. \
             Only when they ask for it.",
            false,
            json!({
                "at": text("Such as pages/Orders or pages/Orders/#card"),
                "name": text("What to call it"),
                "alone": { "type": "boolean", "description": "Without the other pages it leads to" },
            }),
            &["at", "name"],
        ),
        tool(
            "try_out",
            "Uses the application the way a person would, says what changed and what was saved, and shows a \
             picture. It has a database of its own, so nothing of the person's is touched.",
            true,
            json!({
                "do": texts("What to use, one after the other, such as [\"customer=Ann\", \"add\", \"items=0\"]"),
                "page": text("A page to open first"),
                "picture": { "type": "boolean", "description": "Whether to show it at the end; true if left out" },
                "size": text("Of the window, such as 1000x800"),
            }),
            &[],
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;

    #[test]
    fn only_who_knows_the_word_gets_in() {
        let (door, mut requests) = open(Path::new("shop.adui")).unwrap();
        let address = Address::read(&door.file).unwrap();
        let window = std::thread::spawn(move || {
            while let Some(request) = iced::futures::executor::block_on(requests.next()) {
                request.answer(match request.tool.as_str() {
                    "wrong" => Err("no".to_string()),
                    tool => Ok(format!("{tool} {}", request.input["n"])),
                });
            }
        });
        assert_eq!(address.ask("read", &json!({ "n": "ä\n1" })), Ok("read \"ä\\n1\"".to_string()));
        assert_eq!(address.ask("wrong", &json!({})), Err("no".to_string()));
        let stranger = Address { word: "guess".to_string(), ..address.clone() };
        assert!(stranger.ask("read", &json!({})).is_err());

        let file = door.file.clone();
        drop(door);
        assert!(!file.exists());
        window.join().unwrap();
        assert!(address.ask("read", &json!({})).is_err());
    }
}
