//! Runs the AI programs that are installed on this computer, the way a
//! terminal would, and reads what they say while they work.
//!
//! The programs have their own sign-in, which stays theirs: the builder only
//! asks them what kind it is, and keeps API keys away from them so that
//! nothing is paid for by accident.

use crate::tools::SERVER;
use iced::futures::channel::mpsc;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Program {
    #[default]
    Claude,
    Codex,
    OpenCode,
}

/// How a program is signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    Missing,
    None,
    /// With a plan, whose limits count.
    Plan(String),
    /// With something that is paid for by use.
    Paid(String),
    /// It does not say.
    Unknown,
}

/// What a program says while it works.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// What to call this conversation to go on with it.
    Session(String),
    /// A new answer begins.
    Reply,
    /// More of the answer.
    Text(String),
    /// Something it did, in words.
    Did(String),
    /// Something it wanted to do and may not.
    Refused(String),
    Failed(String),
    /// Nothing more comes.
    Ended,
}

/// What the programs must not get, so that they use the person's plan.
const KEYS: [&str; 10] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    // The builder may have been started from one of them itself.
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SSE_PORT",
];

impl Program {
    pub const ALL: [Program; 3] = [Program::Claude, Program::Codex, Program::OpenCode];

    fn file(self) -> &'static str {
        match self {
            Program::Claude => "claude",
            Program::Codex => "codex",
            Program::OpenCode => "opencode",
        }
    }

    /// Where it is installed.
    pub fn find(self) -> Option<PathBuf> {
        let file = format!("{}{}", self.file(), std::env::consts::EXE_SUFFIX);
        let in_path = std::env::var_os("PATH").and_then(|all| {
            std::env::split_paths(&all).map(|folder| folder.join(&file)).find(|file| file.is_file())
        });
        in_path.or_else(|| {
            let known = |name: &str, rest: &str| Some(PathBuf::from(std::env::var_os(name)?).join(rest));
            let folders = match self {
                Program::Claude => vec![
                    known("USERPROFILE", ".local/bin"),
                    known("HOME", ".local/bin"),
                    known("APPDATA", "npm/node_modules/@anthropic-ai/claude-code/bin"),
                ],
                // It comes with the ChatGPT app.
                Program::Codex => vec![known("LOCALAPPDATA", "OpenAI/Codex/bin")],
                Program::OpenCode => vec![
                    known("APPDATA", "npm/node_modules/@opencode/cli/bin"),
                    known("APPDATA", "npm/node_modules/opencode-ai/bin"),
                    known("USERPROFILE", ".opencode/bin"),
                    known("HOME", ".opencode/bin"),
                ],
            };
            folders.into_iter().flatten().find_map(|folder| newest(&folder, &file))
        })
    }

    /// Opens a window in which the person signs in.
    pub fn open_sign_in(self) -> Result<(), String> {
        if cfg!(test) {
            return Ok(());
        }
        let program = self.find().ok_or_else(|| format!("{self} is not installed"))?;
        let mut command = Command::new(program);
        command.args(match self {
            Program::Claude => &["auth", "login"][..],
            Program::Codex => &["login"],
            Program::OpenCode => &["auth", "login"],
        });
        in_window(&mut command, true);
        command.spawn().map(|_| ()).map_err(|error| format!("{self} does not start: {error}"))
    }

    /// Asks it how it is signed in. This takes a moment, and asks no AI.
    pub fn sign_in(self) -> SignIn {
        if cfg!(test) {
            return SignIn::Plan("Test".to_string());
        }
        let Some(program) = self.find() else {
            return SignIn::Missing;
        };
        let words: &[&str] = match self {
            Program::Claude => &["auth", "status"],
            Program::Codex => &["login", "status"],
            // It has a list of all it knows, and does not say which it uses.
            Program::OpenCode => return SignIn::Unknown,
        };
        let mut command = Command::new(program);
        command.args(words).stdin(Stdio::null());
        in_window(&mut command, false);
        without_keys(&mut command);
        match command.output() {
            Ok(said) => {
                let text = [said.stdout, said.stderr].map(|it| String::from_utf8_lossy(&it).into_owned());
                self.signed_in(&text[0], &text[1])
            }
            Err(_) => SignIn::Unknown,
        }
    }

    fn signed_in(self, out: &str, error: &str) -> SignIn {
        match self {
            Program::Claude => {
                let Ok(said) = serde_json::from_str::<Json>(out) else {
                    return SignIn::Unknown;
                };
                let word = |key: &str| said[key].as_str().filter(|it| !it.is_empty() && *it != "none");
                match (said["loggedIn"].as_bool(), word("subscriptionType"), word("authMethod")) {
                    (Some(false), ..) => SignIn::None,
                    (_, Some(plan), _) => SignIn::Plan(format!("Claude {plan}")),
                    (_, _, Some("claude.ai" | "oauth_token")) => SignIn::Plan("Claude".to_string()),
                    (_, _, Some(other)) => SignIn::Paid(other.replace('_', " ")),
                    _ => SignIn::Unknown,
                }
            }
            Program::Codex => {
                let said = format!("{out} {error}").to_lowercase();
                match () {
                    _ if said.contains("not logged in") => SignIn::None,
                    _ if said.contains("chatgpt") => SignIn::Plan("ChatGPT".to_string()),
                    _ if said.contains("api key") => SignIn::Paid("API key".to_string()),
                    _ => SignIn::Unknown,
                }
            }
            Program::OpenCode => SignIn::Unknown,
        }
    }
}

impl std::fmt::Display for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Program::Claude => "Claude Code",
            Program::Codex => "Codex",
            Program::OpenCode => "OpenCode",
        })
    }
}

/// The newest in a folder, or in a folder right inside it: an update of the
/// ChatGPT app puts Codex into a new one, and leaves the old one where it was.
fn newest(folder: &Path, file: &str) -> Option<PathBuf> {
    let inside = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    std::iter::once(folder.to_path_buf())
        .chain(inside)
        .map(|folder| folder.join(file))
        .filter(|file| file.is_file())
        .max_by_key(|file| std::fs::metadata(file).and_then(|file| file.modified()).ok())
}

/// With a window of its own, or with none at all.
fn in_window(command: &mut Command, yes: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NEW_CONSOLE: u32 = 0x10;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(if yes { NEW_CONSOLE } else { NO_WINDOW });
    }
    #[cfg(not(windows))]
    let _ = (command, yes);
}

fn without_keys(command: &mut Command) {
    for key in KEYS {
        command.env_remove(key);
    }
}

/// One message to an AI.
pub struct Ask {
    pub program: Program,
    /// The folder with the project, where it may read.
    pub folder: PathBuf,
    /// The conversation it belongs to.
    pub session: Option<String>,
    pub text: String,
    /// The file that says how to reach the window.
    pub window: PathBuf,
}

/// What this program is called in a terminal.
fn this_program() -> String {
    let path = std::env::current_exe().ok();
    let name = path.as_deref().and_then(Path::file_stem).map(|name| name.to_string_lossy().into_owned());
    name.unwrap_or_else(|| "ad_iced_builder".to_string())
}

/// What the first message of a conversation begins with.
pub fn introduction(program: Program) -> String {
    let guide = match program {
        // Its messages go along as an argument, which must not be long.
        Program::OpenCode => "Before anything else, read what the tool `guide` says, and follow it.\n\n".to_string(),
        _ => format!("Follow this guide. You need not read it again.\n\n{}\n\n---\n\n", crate::command::guide::for_tools()),
    };
    format!(
        "You build a desktop application together with a person, who watches it in the window of the builder while \
         you work. The project is open there, and you work on it with the tools of `{SERVER}`, such as \
         change_project, add_template and try_out. You cannot run commands or change files, so do not try. If a \
         file in this folder, such as AGENTS.md, says how to work in the project's file, that is for other occasions.\n\
         The person can change the project as well, between your messages and while you work. A tool tells you if so.\n\
         When you are done, answer in a few plain sentences, without code, and say what you could not do.\n\n{guide}"
    )
}

impl Ask {
    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        let words = |command: &mut Command, words: &[&str]| {
            command.args(words);
        };
        // This program again, as the one that has the tools.
        let me = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(this_program()));
        let (me, window) = (me.to_string_lossy().into_owned(), self.window.to_string_lossy().into_owned());
        match self.program {
            Program::Claude => {
                let servers = json!({ "mcpServers": { SERVER: { "command": me, "args": ["tools", window] } } });
                words(
                    &mut command,
                    &[
                        "-p",
                        "--verbose",
                        "--include-partial-messages",
                        "--strict-mcp-config",
                        "--mcp-config",
                        &servers.to_string(),
                        "--output-format",
                        "stream-json",
                        "--permission-mode",
                        "dontAsk",
                        "--setting-sources",
                        "project",
                        // Of its own ones only those that read.
                        "--tools",
                        "Read,Glob,Grep",
                        "--allowedTools",
                        &format!("mcp__{SERVER}"),
                    ],
                );
                // They are few, and all needed at once.
                command.env("ENABLE_TOOL_SEARCH", "false");
                if let Some(session) = &self.session {
                    words(&mut command, &["--resume", session]);
                }
            }
            Program::Codex => {
                words(&mut command, &["exec", "--json", "--skip-git-repo-check", "--sandbox", "read-only", "-C"]);
                command.arg(&self.folder);
                // TOML writes a text and a list as JSON does.
                for (key, value) in [
                    ("command", json!(me)),
                    ("args", json!(["tools", window])),
                    ("tool_timeout_sec", json!(600)),
                    ("default_tools_approval_mode", json!("approve")),
                ] {
                    words(&mut command, &["-c", &format!("mcp_servers.{SERVER}.{key}={value}")]);
                }
                if let Some(session) = &self.session {
                    words(&mut command, &["resume", session]);
                }
                words(&mut command, &["-"]);
            }
            Program::OpenCode => {
                words(&mut command, &["run", "--standalone", "--format", "json"]);
                if let Some(session) = &self.session {
                    words(&mut command, &["--session", session]);
                }
                command.arg(&self.text);
                // The last rule that fits counts.
                let rule = |action: &str, effect: &str| json!({ "action": action, "resource": "*", "effect": effect });
                let mut rules = vec![rule("*", "deny")];
                rules.extend(["read", "glob", "grep", "list"].map(|action| rule(action, "allow")));
                rules.push(rule("external_directory", "deny"));
                rules.push(rule(&format!("{SERVER}_*"), "allow"));
                let server = json!({ "type": "local", "command": [me, "tools", window], "codemode": false });
                let config = json!({ "permissions": rules, "mcp": { "servers": { SERVER: server } } });
                command.env("OPENCODE_CONFIG_CONTENT", config.to_string());
            }
        }
        without_keys(&mut command);
        command.current_dir(&self.folder);
        command
    }

    /// Sends it. What the program says comes from the receiver.
    pub fn send(self) -> Result<(Running, mpsc::UnboundedReceiver<Said>), String> {
        if cfg!(test) {
            // Tests say themselves what comes back.
            return Ok((Running(Arc::default()), mpsc::unbounded().1));
        }
        let program = self.program.find().ok_or_else(|| format!("{} is not installed", self.program))?;
        let input = (self.program != Program::OpenCode).then(|| self.text.clone());
        Ok(run(self.command(&program), input, self.program))
    }
}

/// A program at work. It is stopped when this is dropped.
#[derive(Debug)]
pub struct Running(Arc<Mutex<Process>>);

#[derive(Debug, Default)]
struct Process {
    /// Only while it runs: the number goes to another one afterwards.
    id: Option<u32>,
    stopped: bool,
}

impl Running {
    /// Ends the program and everything it started.
    pub fn stop(&self) {
        let mut process = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        process.stopped = true;
        if let Some(id) = process.id {
            end(id);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

fn end(id: u32) {
    let id = id.to_string();
    let mut command = if cfg!(windows) {
        let mut command = Command::new("taskkill");
        command.args(["/T", "/F", "/PID", &id]);
        command
    } else {
        let mut command = Command::new("kill");
        command.arg(&id);
        command
    };
    in_window(&mut command, false);
    let _ = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Where the last conversation is written down as the program said it, to
/// find out what went wrong. Tests have none.
pub fn log_path() -> Option<PathBuf> {
    crate::templates::own::path().map(|path| path.with_file_name("ai-log.txt"))
}

fn open_log() -> Option<std::fs::File> {
    const MOST: u64 = 4 << 20;
    let path = log_path()?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    let large = std::fs::metadata(&path).is_ok_and(|file| file.len() > MOST);
    std::fs::OpenOptions::new().create(true).append(!large).write(true).truncate(large).open(path).ok()
}

fn run(mut command: Command, input: Option<String>, program: Program) -> (Running, mpsc::UnboundedReceiver<Said>) {
    let (send, said) = mpsc::unbounded();
    let process = Arc::new(Mutex::new(Process::default()));
    let running = Running(process.clone());
    std::thread::spawn(move || {
        let say = |said: Said| {
            let _ = send.unbounded_send(said);
        };
        let mut log = open_log();
        let mut note = |line: &str| {
            if let Some(log) = &mut log {
                let _ = writeln!(log, "{line}");
            }
        };
        in_window(&mut command, false);
        command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        note(&format!("\n=== {program}: {:?}", command.get_args().collect::<Vec<_>>()));

        let child = {
            let mut process = process.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if process.stopped {
                say(Said::Ended);
                return;
            }
            let child = command.spawn();
            process.id = child.as_ref().ok().map(std::process::Child::id);
            child
        };
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                say(Said::Failed(format!("{program} does not start: {error}")));
                say(Said::Ended);
                return;
            }
        };
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            std::thread::spawn(move || {
                let _ = stdin.write_all(input.as_bytes());
            });
        }
        let errors = child.stderr.take().map(|stderr| {
            std::thread::spawn(move || {
                let mut last = VecDeque::new();
                for line in lines(stderr) {
                    last.push_back(line);
                    if last.len() > 20 {
                        last.pop_front();
                    }
                }
                Vec::from(last)
            })
        });
        let mut reader = Reader::new(program);
        for line in child.stdout.take().into_iter().flat_map(lines) {
            note(&line);
            reader.line(&line).into_iter().for_each(&say);
        }
        let ended = child.wait();
        let stopped = {
            let mut process = process.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            process.id = None;
            process.stopped
        };
        let errors = errors.and_then(|errors| errors.join().ok()).unwrap_or_default();
        errors.iter().for_each(|line| note(&format!("! {line}")));
        let well = ended.is_ok_and(|status| status.success());
        note(&format!("=== ended, {}", if stopped { "stopped" } else if well { "well" } else { "badly" }));
        if !stopped && !well {
            reader.ended_badly(&errors).into_iter().for_each(&say);
        }
        say(Said::Ended);
    });
    (running, said)
}

/// Lines as they come, whatever they are written in.
fn lines(from: impl Read) -> impl Iterator<Item = String> {
    BufReader::new(from)
        .split(b'\n')
        .map_while(Result::ok)
        .map(|line| String::from_utf8_lossy(&line).trim_end().to_string())
}

/// Reads what a program writes, a line at a time.
struct Reader {
    program: Program,
    session: Option<String>,
    /// Whether the answer that is coming was said letter by letter already.
    streamed: bool,
    failed: bool,
    /// The last thing that went wrong, which it may get over.
    trouble: Option<String>,
}

impl Reader {
    fn new(program: Program) -> Self {
        Self { program, session: None, streamed: false, failed: false, trouble: None }
    }

    fn line(&mut self, line: &str) -> Vec<Said> {
        // Now and then something else is written in between.
        let Ok(said) = serde_json::from_str::<Json>(line) else {
            return Vec::new();
        };
        let mut all = Vec::new();
        match self.program {
            Program::Claude => self.claude(&said, &mut all),
            Program::Codex => self.codex(&said, &mut all),
            Program::OpenCode => self.opencode(&said, &mut all),
        }
        self.failed |= all.iter().any(|said| matches!(said, Said::Failed(_)));
        all
    }

    fn in_session(&mut self, id: &Json, all: &mut Vec<Said>) {
        if let Some(id) = id.as_str().filter(|id| self.session.as_deref() != Some(id)) {
            self.session = Some(id.to_string());
            all.push(Said::Session(id.to_string()));
        }
    }

    fn claude(&mut self, said: &Json, all: &mut Vec<Said>) {
        if said["parent_tool_use_id"].is_string() {
            return;
        }
        match said["type"].as_str() {
            Some("system") if said["subtype"] == "init" => self.in_session(&said["session_id"], all),
            Some("stream_event") => {
                let event = &said["event"];
                if event["content_block"]["type"] == "text" {
                    self.streamed = true;
                    all.push(Said::Reply);
                }
                if event["delta"]["type"] == "text_delta" {
                    all.extend(event["delta"]["text"].as_str().map(|text| Said::Text(text.to_string())));
                }
            }
            Some("assistant") => {
                let parts = said["message"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
                for part in parts {
                    match part["type"].as_str() {
                        Some("text") if !self.streamed => answer(&part["text"], all),
                        Some("tool_use") => {
                            all.extend(tool(part["name"].as_str().unwrap_or_default(), &part["input"]).map(Said::Did));
                        }
                        _ => {}
                    }
                }
                self.streamed = false;
            }
            Some("result") => {
                let refused = said["permission_denials"].as_array().map(Vec::as_slice).unwrap_or_default();
                for it in refused {
                    let name = it["tool_name"].as_str().unwrap_or_default();
                    all.push(Said::Refused(wanted(name, &it["tool_input"])));
                }
                if said["is_error"] == true {
                    let error = said["result"].as_str().or(said["errors"][0].as_str());
                    all.push(Said::Failed(error.or(said["subtype"].as_str()).unwrap_or("It failed").to_string()));
                }
            }
            _ => {}
        }
    }

    fn codex(&mut self, said: &Json, all: &mut Vec<Said>) {
        let item = &said["item"];
        match said["type"].as_str() {
            Some("thread.started") => self.in_session(&said["thread_id"], all),
            Some("item.started") if item["type"] == "command_execution" => {
                all.push(Said::Did(command(item["command"].as_str().unwrap_or_default())));
            }
            Some("item.completed") => match item["type"].as_str() {
                Some("agent_message") => answer(&item["text"], all),
                Some("command_execution") if item["status"] == "declined" => {
                    all.push(Said::Refused(item["command"].as_str().unwrap_or_default().to_string()));
                }
                Some("mcp_tool_call") => {
                    let input = &item["arguments"];
                    // It may be JSON in a text.
                    let inside = input.as_str().and_then(|text| serde_json::from_str(text).ok());
                    all.extend(tool(item["tool"].as_str().unwrap_or_default(), &inside.unwrap_or(input.clone())).map(Said::Did));
                }
                Some("file_change") => {
                    let files = item["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
                    all.extend(files.iter().filter_map(|file| changed(file["path"].as_str()?)).map(Said::Did));
                }
                _ => {}
            },
            Some("turn.failed") => {
                let error = said["error"]["message"].as_str().unwrap_or("It failed");
                all.push(Said::Failed(readable(error)));
            }
            // It says so as well when it only tries again.
            Some("error") => self.trouble = said["message"].as_str().map(readable),
            _ => {}
        }
    }

    fn opencode(&mut self, said: &Json, all: &mut Vec<Said>) {
        self.in_session(&said["sessionID"], all);
        let part = &said["part"];
        match said["type"].as_str() {
            Some("text") => answer(&part["text"], all),
            Some("tool_use") => {
                let (name, state) = (part["tool"].as_str().unwrap_or_default(), &part["state"]);
                let error = state["error"].as_str().unwrap_or_default().to_lowercase();
                let refused = ["permission", "denied", "rejected", "not allowed"].iter().any(|it| error.contains(it));
                match state["status"] == "error" && refused {
                    true => all.push(Said::Refused(wanted(name, &state["input"]))),
                    false => all.extend(tool(name, &state["input"]).map(Said::Did)),
                }
            }
            Some("error") => {
                let error = &said["error"];
                let text = error["message"].as_str().or(error["data"]["message"].as_str());
                all.push(Said::Failed(text.or(error["name"].as_str()).unwrap_or("It failed").to_string()));
            }
            _ => {}
        }
    }

    /// What to say when it ended with an error and did not say so itself.
    fn ended_badly(&mut self, errors: &[String]) -> Option<Said> {
        if self.failed {
            return None;
        }
        let last = || errors.iter().rev().find(|line| !line.trim().is_empty()).map(|line| plain(line));
        let why = self.trouble.take().or_else(last);
        Some(Said::Failed(why.unwrap_or_else(|| format!("{} ended without saying why", self.program))))
    }
}

fn answer(text: &Json, all: &mut Vec<Said>) {
    if let Some(text) = text.as_str().filter(|text| !text.trim().is_empty()) {
        all.extend([Said::Reply, Said::Text(text.to_string())]);
    }
}

/// An error may be JSON in a text.
fn readable(error: &str) -> String {
    let inside = serde_json::from_str::<Json>(error).ok();
    let message = inside.as_ref().and_then(|it| it["error"]["message"].as_str().or(it["message"].as_str()));
    message.unwrap_or(error).to_string()
}

/// Without the colors of a terminal.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\u{1b}' => {
                letters.by_ref().find(char::is_ascii_alphabetic);
            }
            letter => plain.push(letter),
        }
    }
    plain
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// A change to a file. The window itself says what changed in a project.
fn changed(path: &str) -> Option<String> {
    (!path.ends_with(".adui")).then(|| format!("Changed {}", file_name(path)))
}

/// What a tool does, in words, if that is worth saying.
fn tool(name: &str, input: &Json) -> Option<String> {
    let path = ["file_path", "filePath", "path"].iter().find_map(|key| input[*key].as_str());
    let name = name.to_lowercase();
    let mine = name.trim_start_matches("mcp__").strip_prefix(SERVER).map_or(&*name, |name| name.trim_start_matches('_'));
    let word = |key: &str| input[key].as_str().unwrap_or_default();
    let words = |of: &Json, key: Option<&str>| {
        let all = of.as_array().map(Vec::as_slice).unwrap_or_default().iter();
        let mut all: Vec<_> = all.filter_map(|it| key.map_or(it, |key| &it[key]).as_str()).collect();
        all.dedup();
        short(&all.join(", "))
    };
    match mine {
        "guide" => Some("Read the guide".to_string()),
        "look_up" => Some(format!("Looked up {}", words(&input["words"], None))),
        "read_project" => Some(format!("Read {}", if word("at").is_empty() { "the project" } else { word("at") })),
        "change_project" => Some(match words(&input["changes"], Some("at")) {
            parts if parts.is_empty() => "Changed the project".to_string(),
            parts => format!("Changed {parts}"),
        }),
        "set_design" => Some(format!("Chose the design {} {}", word("system"), word("theme")).replace("  ", " ").trim_end().to_string()),
        "list_templates" => Some("Looked at the templates".to_string()),
        "add_template" => Some(match word("type") {
            "" => format!("Added the template {}", word("template")),
            of => format!("Added the template {} for {of}", word("template")),
        }),
        "save_template" => Some(format!("Saved the template {}", word("name"))),
        "try_out" => Some(match words(&input["do"], None) {
            what if what.is_empty() => "Looked at a picture of it".to_string(),
            what => format!("Tried out {what}"),
        }),
        "bash" | "powershell" | "shell" => input["command"].as_str().map(command),
        "edit" | "write" | "multiedit" | "patch" => changed(path?),
        "read" => Some(format!("Read {}", file_name(path?))),
        _ => None,
    }
}

/// What was asked for and refused.
fn wanted(name: &str, input: &Json) -> String {
    let what = ["command", "file_path", "filePath", "path", "url"].iter().find_map(|key| input[*key].as_str());
    match what {
        Some(what) => format!("{name}: {}", short(what)),
        None => name.to_string(),
    }
}

fn short(text: &str) -> String {
    const MOST: usize = 90;
    let line = text.lines().next().unwrap_or_default();
    match line.chars().count() > MOST || line.len() < text.trim_end().len() {
        true => format!("{}…", line.chars().take(MOST).collect::<String>()),
        false => line.to_string(),
    }
}

/// What a command does, in words, if it is one of the builder's.
fn command(line: &str) -> String {
    let name = this_program();
    let after = line.split_once(&name).map(|(_, rest)| rest.strip_prefix(".exe").unwrap_or(rest));
    let mut words = after.unwrap_or_default().split(|c: char| c.is_whitespace() || "\"'".contains(c)).filter(|it| !it.is_empty());
    match (words.next(), words.next()) {
        (Some("guide"), _) => "Read the guide".to_string(),
        (Some("check"), _) => "Checked the project".to_string(),
        (Some("describe"), Some(what)) => format!("Looked up {}", file_name(what)),
        (Some("press"), _) => "Tried it out".to_string(),
        (Some("picture"), _) => "Looked at a picture of it".to_string(),
        _ => format!("Ran {}", short(line)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;

    fn read(program: Program, lines: &[Json]) -> Vec<Said> {
        let mut reader = Reader::new(program);
        lines.iter().flat_map(|line| reader.line(&line.to_string())).collect()
    }

    fn text(text: &str) -> Said {
        Said::Text(text.to_string())
    }

    #[test]
    fn claude_is_understood() {
        let name = this_program();
        let said = read(
            Program::Claude,
            &[
                json!({"type":"system","subtype":"init","session_id":"s1","tools":[]}),
                json!({"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"text","text":""}}}),
                json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"First the "}}}),
                json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"frame."}}}),
                json!({"type":"assistant","message":{"content":[{"type":"text","text":"First the frame."}]}}),
                json!({"type":"assistant","message":{"content":[
                    {"type":"tool_use","name":"Edit","input":{"file_path":"C:\\x\\shop.adui"}},
                    {"type":"tool_use","name":"mcp__builder__change_project","input":{"changes":[{"at":"design"},{"at":"pages/Help"}]}},
                    {"type":"tool_use","name":"Bash","input":{"command":format!("{name} check shop.adui")}},
                ]}}),
                json!({"type":"result","subtype":"success","is_error":false,"result":"Done",
                    "permission_denials":[{"tool_name":"WebFetch","tool_input":{"url":"https://a.b"}}]}),
            ],
        );
        assert_eq!(
            said,
            [
                Said::Session("s1".into()),
                Said::Reply,
                text("First the "),
                text("frame."),
                Said::Did("Changed design, pages/Help".into()),
                Said::Did("Checked the project".into()),
                Said::Refused("WebFetch: https://a.b".into()),
            ]
        );
        let limit = json!({"type":"result","subtype":"success","is_error":true,"result":"Usage limit reached"});
        assert_eq!(read(Program::Claude, &[limit]), [Said::Failed("Usage limit reached".into())]);
    }

    #[test]
    fn codex_is_understood() {
        let name = this_program();
        let run = format!("\"C:\\\\Windows\\\\powershell.exe\" -Command '{name} picture shop.adui ai-pictures/a.png'");
        let said = read(
            Program::Codex,
            &[
                json!({"type":"thread.started","thread_id":"t1"}),
                json!({"type":"item.completed","item":{"id":"0","type":"mcp_tool_call","server":"builder","tool":"look_up","arguments":{"words":["slider","radio"]}}}),
                json!({"type":"item.started","item":{"id":"1","type":"command_execution","command":run,"status":"in_progress"}}),
                json!({"type":"item.completed","item":{"id":"2","type":"file_change","changes":[{"path":"notes.txt","kind":"add"},{"path":"shop.adui","kind":"update"}]}}),
                json!({"type":"item.completed","item":{"id":"3","type":"agent_message","text":"It is there."}}),
                json!({"type":"error","message":"Reconnecting"}),
                json!({"type":"turn.failed","error":{"message":"{\"error\":{\"message\":\"Limit\"}}"}}),
            ],
        );
        assert_eq!(
            said,
            [
                Said::Session("t1".into()),
                Said::Did("Looked up slider, radio".into()),
                Said::Did("Looked at a picture of it".into()),
                Said::Did("Changed notes.txt".into()),
                Said::Reply,
                text("It is there."),
                Said::Failed("Limit".into()),
            ]
        );
    }

    #[test]
    fn opencode_is_understood() {
        let said = read(
            Program::OpenCode,
            &[
                json!({"type":"step_start","sessionID":"o1","part":{}}),
                json!({"type":"tool_use","sessionID":"o1","part":{"tool":"shell","state":{"status":"error","input":{"command":"rm x"},"error":"Permission denied"}}}),
                json!({"type":"tool_use","sessionID":"o1","part":{"tool":"builder_try_out","state":{"status":"completed","input":{}}}}),
                json!({"type":"text","sessionID":"o1","part":{"text":"Hello"}}),
                json!({"type":"error","sessionID":"o1","error":{"message":"No model"}}),
            ],
        );
        assert_eq!(
            said,
            [
                Said::Session("o1".into()),
                Said::Refused("shell: rm x".into()),
                Said::Did("Looked at a picture of it".into()),
                Said::Reply,
                text("Hello"),
                Said::Failed("No model".into()),
            ]
        );
    }

    #[test]
    fn a_sign_in_that_costs_money_is_told_from_a_plan() {
        let claude = |said: &str| Program::Claude.signed_in(said, "");
        assert_eq!(claude(r#"{"loggedIn":false,"authMethod":"none"}"#), SignIn::None);
        assert_eq!(
            claude(r#"{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max"}"#),
            SignIn::Plan("Claude max".into())
        );
        assert_eq!(claude(r#"{"loggedIn":true,"authMethod":"api_key"}"#), SignIn::Paid("api key".into()));
        assert_eq!(claude("what?"), SignIn::Unknown);
        let codex = |said: &str| Program::Codex.signed_in("", said);
        assert_eq!(codex("Not logged in"), SignIn::None);
        assert_eq!(codex("Logged in using ChatGPT"), SignIn::Plan("ChatGPT".into()));
        assert_eq!(codex("Logged in using an API key - sk-***"), SignIn::Paid("API key".into()));
    }

    #[test]
    fn no_key_and_no_free_hand_goes_along() {
        for program in Program::ALL {
            let ask = Ask { program, folder: std::env::temp_dir(), session: Some("s".into()), text: "Hi".into(), window: "w.json".into() };
            let command = ask.command(Path::new("x"));
            let env: Vec<_> = command.get_envs().collect();
            for key in KEYS {
                assert!(env.contains(&(key.as_ref(), None)), "{program}: {key}");
            }
            let words: Vec<_> = command.get_args().map(|word| word.to_string_lossy().into_owned()).collect();
            assert!(words.contains(&"s".to_string()), "{words:?}");
            assert!(!words.iter().any(|word| word.contains("dangerous") || word == "--auto"));
        }
    }

    #[test]
    fn the_newest_is_taken() {
        let folder = std::env::temp_dir().join(format!("adui-newest-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("5449c1")).unwrap();
        assert_eq!(newest(&folder, "codex.exe"), None);
        let (old, new) = (folder.join("codex.exe"), folder.join("5449c1").join("codex.exe"));
        std::fs::write(&new, "").unwrap();
        std::fs::write(&old, "").unwrap();
        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(before).unwrap();
        assert_eq!(newest(&folder, "codex.exe"), Some(new));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// With programs that every Windows has, and no AI.
    #[cfg(windows)]
    #[test]
    fn a_program_is_read_and_stopped() {
        let folder = std::env::temp_dir().join(format!("adui-ai-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("said.txt");
        std::fs::write(&file, "not json\n{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n").unwrap();
        let mut command = Command::new("cmd");
        command.arg("/c").arg("type").arg(&file);
        let (running, said) = run(command, None, Program::Codex);
        let all: Vec<Said> = iced::futures::executor::block_on(said.collect());
        assert_eq!(all, [Said::Session("t".into()), Said::Ended]);
        drop(running);

        let mut command = Command::new("cmd");
        command.args(["/c", "echo {\"type\":\"error\",\"message\":\"Gone\"}& exit 3"]);
        let (_running, said) = run(command, None, Program::Codex);
        let all: Vec<Said> = iced::futures::executor::block_on(said.collect());
        assert_eq!(all.last(), Some(&Said::Ended));
        assert!(matches!(&all[0], Said::Failed(_)), "{all:?}");

        // One that another one started goes with it.
        let begun = std::time::Instant::now();
        let mut command = Command::new("cmd");
        command.args(["/c", "ping -n 30 127.0.0.1"]);
        let (running, said) = run(command, None, Program::Claude);
        std::thread::sleep(std::time::Duration::from_millis(500));
        running.stop();
        let all: Vec<Said> = iced::futures::executor::block_on(said.collect());
        assert_eq!(all, [Said::Ended]);
        assert!(begun.elapsed().as_secs() < 15);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
