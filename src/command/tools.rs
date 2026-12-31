//! The tools an AI's program is given: `ad_iced_builder tools <file>`, which
//! speaks MCP over its input and output.
//!
//! What changes the project is done by the open window. The rest is done here,
//! with the project as the window saved it.

use super::{guide, press};
use crate::project_file::change::placed;
use crate::project_file::tree::Trouble;
use crate::tools::{Address, list};
use serde_json::{Value as Json, json};
use std::io::{BufRead, Write};
use std::path::Path;

/// Versions of MCP that differ in nothing used here.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Answers until the AI's program goes away.
pub fn serve(window: &Path) {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = answer(&line, window)
            && writeln!(out, "{answer}").and_then(|()| out.flush()).is_err()
        {
            break;
        }
    }
}

pub fn answer(line: &str, window: &Path) -> Option<Json> {
    let failed = |id: Json, code: i64, message: &str| {
        Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
    };
    let Ok(asked) = serde_json::from_str::<Json>(line) else {
        return failed(Json::Null, -32700, "This is not JSON");
    };
    // Without a number nothing is expected back.
    let id = asked.get("id").filter(|id| !id.is_null())?.clone();
    let params = &asked["params"];
    let result = match asked["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS.iter().find(|version| **version == wanted).unwrap_or(&VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "ad_iced_builder", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Builds the desktop application that is open in the builder's window, where a person watches.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": list() }),
        "tools/call" => {
            let input = match &params["arguments"] {
                Json::Null => json!({}),
                input => input.clone(),
            };
            match call(params["name"].as_str().unwrap_or_default(), &input, window) {
                Ok(content) => json!({ "content": content, "isError": false }),
                Err(problem) => json!({ "content": [{ "type": "text", "text": problem }], "isError": true }),
            }
        }
        _ => return failed(id, -32601, "There is no such method"),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn call(tool: &str, input: &Json, window: &Path) -> Result<Vec<Json>, String> {
    let text = |text: String| vec![json!({ "type": "text", "text": text })];
    let words = |key: &str| -> Vec<&str> {
        match &input[key] {
            Json::Array(all) => all.iter().filter_map(Json::as_str).collect(),
            // Some send one without the list.
            one => one.as_str().into_iter().collect(),
        }
    };
    match tool {
        "guide" => Ok(text(guide::for_tools())),
        "look_up" => look_up(&words("words"), window).map(text),
        "try_out" => {
            let window = Address::read(window)?;
            // With what the person did last.
            window.ask("save", &json!({}))?;
            try_out(&words("do"), input, &window.project)
        }
        "read_project" | "list_templates" | "save_template" => Address::read(window)?.ask(tool, input).map(text),
        "change_project" | "set_design" | "add_template" => {
            let window = Address::read(window)?;
            let said = window.ask(tool, input)?;
            Ok(text(format!("{}\n\n{}", said.trim_end(), checked(&window.project))))
        }
        _ => {
            let known = list();
            let known: Vec<_> = known.as_array().into_iter().flatten().filter_map(|tool| tool["name"].as_str()).collect();
            Err(format!("There is no tool `{tool}`. There are: {}", known.join(", ")))
        }
    }
}

fn look_up(words: &[&str], window: &Path) -> Result<String, String> {
    if words.is_empty() {
        return Err("`words` is a list of what to look up, such as [\"slider\", \"for each\"]".to_string());
    }
    let project = || Address::read(window).ok().map(|window| window.project.to_string_lossy().into_owned());
    let mut all = Vec::new();
    for word in words {
        let parts: Vec<&str> = word.split_whitespace().collect();
        let said = match parts[..] {
            // The one that is in use, with the roles the person made.
            ["design" | "roles"] => match project() {
                Some(path) => super::describe_words(&["design", &path]),
                None => super::describe_words(&parts),
            },
            _ => super::describe_words(&parts),
        };
        all.push(match said {
            Ok((said, _)) => said,
            Err(problem) => problem,
        });
    }
    Ok(all.join("\n"))
}

/// What is wrong with the project now.
fn checked(project: &Path) -> String {
    let text = std::fs::read_to_string(project).unwrap_or_default();
    let read = match super::read(project) {
        Ok(Ok(read)) => read,
        Ok(Err(problem)) | Err(problem) => return problem,
    };
    let it = super::Headless::new(read);
    let line = |(line, text): (usize, String)| Trouble { line, text };
    let problems: Vec<String> = it.problems().into_iter().map(line).map(|it| format!("- {}\n", placed(&text, &it))).collect();
    let hints: Vec<String> = it.read.hints.iter().map(|hint| format!("- {}\n", placed(&text, hint))).collect();
    let mut out = match problems.is_empty() {
        true => "No problems.\n".to_string(),
        false => format!("{}, to put right before you go on:\n{}", super::problems(problems.len()), problems.concat()),
    };
    if !hints.is_empty() {
        out += &format!("Probably not as you meant it:\n{}", hints.concat());
    }
    out
}

fn try_out(what: &[&str], input: &Json, project: &Path) -> Result<Vec<Json>, String> {
    let project_text = project.to_string_lossy();
    let mut words = vec![&*project_text];
    for (key, option) in [("page", "--page"), ("size", "--size")] {
        if let Some(value) = input[key].as_str().filter(|value| !value.is_empty()) {
            words.extend([option, value]);
        }
    }
    // Pictures are shown, not kept.
    words.extend(what.iter().filter(|what| !what.ends_with(".png")));
    let picture = std::env::temp_dir().join(format!("adui-shown-{}.png", uuid::Uuid::new_v4()));
    let picture_text = picture.to_string_lossy();
    if input["picture"] != json!(false) {
        words.push(&picture_text);
    }
    let said = press::press(&words);
    let drawn = std::fs::read(&picture);
    let _ = std::fs::remove_file(&picture);
    let (said, good) = said?;
    let lines = said.lines().filter(|line| !line.contains(&*picture_text));
    let mut said = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    if !good {
        said = format!("{said}\n\nThis did not go well; see above.").trim().to_string();
    } else if said.is_empty() {
        said = "This is how it looks.".to_string();
    }
    let mut content = vec![json!({ "type": "text", "text": said })];
    if let Ok(drawn) = drawn {
        content.push(json!({ "type": "image", "data": base64(&drawn), "mimeType": "image/png" }));
    }
    Ok(content)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = three.iter().fold(0u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for at in 0..4 {
            match at <= three.len() {
                true => out.push(char::from(LETTERS[(all >> (18 - 6 * at) & 63) as usize])),
                false => out.push('='),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: Json) -> Json {
        let line = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
        let answer = answer(&line, Path::new("no such file")).unwrap();
        assert_eq!(answer["id"], 7);
        answer
    }

    #[test]
    fn it_speaks_as_an_ai_expects() {
        let said = ask("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {} }));
        assert_eq!(said["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(ask("initialize", json!({ "protocolVersion": "2099-01-01" }))["result"]["protocolVersion"], VERSIONS[0]);
        assert!(answer(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, Path::new("")).is_none());
        assert_eq!(ask("server/discover", json!({}))["error"]["code"], -32601);
        for tool in ask("tools/list", json!({}))["result"]["tools"].as_array().unwrap() {
            assert!(tool["description"].is_string() && tool["inputSchema"]["type"] == "object", "{tool}");
        }
        let said = ask("tools/call", json!({ "name": "look_up", "arguments": { "words": ["slider", "for each", "slidr", "icons house"] } }));
        let text = said["result"]["content"][0]["text"].as_str().unwrap();
        for part in ["slider: a number", "for each", "Did you mean `slider`?", "lucide: "] {
            assert!(text.contains(part), "{part}: {text}");
        }
        // The window is not there.
        let said = ask("tools/call", json!({ "name": "read_project" }));
        assert_eq!(said["result"]["isError"], true);
    }

    #[test]
    fn a_picture_comes_along() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|it| base64(it.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        let folder = std::env::temp_dir().join(format!("adui-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("shop.adui");
        std::fs::write(&file, include_str!("../../examples/order_screen.adui")).unwrap();
        let said = try_out(&["customer=Ann"], &json!({ "size": "400x300" }), &file).unwrap();
        let text = said[0]["text"].as_str().unwrap();
        assert!(text.contains("customer_value = \"Ann\"") && !text.contains(".png"), "{text}");
        assert!(said[1]["data"].as_str().unwrap().starts_with("iVBORw0KGgo"));
        let said = try_out(&["custmer=Ann"], &json!({ "picture": false }), &file).unwrap();
        assert!(said.len() == 1 && said[0]["text"].as_str().unwrap().contains("Did you mean"), "{said:?}");
        assert_eq!(checked(&file), "No problems.\n");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
