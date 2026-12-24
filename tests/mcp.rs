//! `green mcp`, driven as an agent's client would drive it.

use green::json::{parse, J};
use std::io::Write;
use std::process::{Command, Stdio};

/// Send the messages to a server started in an empty folder, and return its replies.
fn talk(folder: &str, messages: &[String]) -> (Vec<J>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("green-test-mcp-{}-{folder}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("other.json"), "{\"name\": \"not a model\"}").unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_green")).arg("mcp").current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    server.stdin.take().unwrap().write_all((messages.join("\n") + "\n").as_bytes()).unwrap();
    let out = server.wait_with_output().unwrap();
    assert!(out.status.success());
    (String::from_utf8(out.stdout).unwrap().lines().map(|l| parse(l).unwrap()).collect(), dir)
}

fn call(id: u32, name: &str, args: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#)
}

/// The text of a tool's reply, whether it failed, and how many pictures came with it.
fn result(reply: &J) -> (String, bool, usize) {
    let r = reply.get("result").expect("a result");
    let content = r.get("content").unwrap().arr().unwrap();
    let pictures = content.iter().filter(|c| c.get("type").unwrap().str() == Some("image")).count();
    (content[0].get("text").unwrap().str().unwrap().to_string(), r.get("isError") == Some(&J::Bool(true)), pictures)
}

#[test]
fn answers_the_handshake_and_lists_its_tools() {
    let (r, _) = talk(
        "hello",
        &[
            r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#.into(),
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.into(),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.into(),
            r#"{"jsonrpc":"2.0","id":3,"method":"nothing/here"}"#.into(),
            "not json".into(),
            call(4, "guide", "{}"),
        ],
    );
    assert_eq!(r.len(), 5, "a notification gets no reply");
    assert_eq!(r[0].get("id").unwrap().str(), Some("a"));
    assert_eq!(r[0].get("result").unwrap().get("protocolVersion").unwrap().str(), Some("2025-03-26"));
    let tools: Vec<&str> = r[1].get("result").unwrap().get("tools").unwrap().arr().unwrap().iter().map(|t| t.get("name").unwrap().str().unwrap()).collect();
    assert_eq!(tools, ["guide", "build", "edit"]);
    assert!(r[2].get("error").is_some() && r[3].get("error").is_some());
    assert!(result(&r[4]).0.contains("\"parts\""));
}

#[test]
fn builds_saves_and_edits_by_id() {
    let model = r#"{"parts":[{"id":"base","shape":"box","size":[20,20,4]},{"id":"set","shape":"group","parts":[{"id":"peg","shape":"cylinder","r":3,"h":8,"at":[0,0,5]}]}]}"#;
    let (r, dir) = talk(
        "edit",
        &[
            call(1, "build", &format!(r#"{{"file":"m.json","model":{model},"out":["m.stl"]}}"#)),
            call(2, "edit", r#"{"file":"m.json","set":[{"id":"set.peg","r":5}],"add":[{"id":"hole","shape":"cylinder","op":"cut","r":1,"h":40}],"picture":false}"#),
            call(3, "edit", r#"{"file":"m.json","remove":["hole"],"top":{"detail":"draft"},"view":["front"]}"#),
            call(4, "edit", r#"{"file":"m.json","set":[{"id":"nope","r":1}]}"#),
            call(5, "edit", r#"{"file":"m.json","set":[{"id":"base","size":"wide"}]}"#),
            call(6, "build", r#"{"file":"other.json","model":{"parts":[{"shape":"box","size":[1,1,1]}]}}"#),
            call(7, "build", r#"{"file":"m.txt"}"#),
            call(8, "build", r#"{"file":"m.json"}"#),
            call(9, "edit", r#"{"file":"m.json","set":[{"id":["base","set.peg"],"color":"red"}],"picture":false}"#),
        ],
    );
    let (text, wrong, pictures) = result(&r[0]);
    assert!(!wrong && pictures == 1, "{text}");
    assert!(text.contains("\"saved\":\"m.json\"") && !text.contains("green-mcp-"), "{text}");
    assert!(dir.join("m.stl").exists());
    let (text, wrong, pictures) = result(&r[1]);
    assert!(!wrong && pictures == 0, "{text}");
    assert_eq!(result(&r[2]).2, 1);
    let (text, wrong, _) = result(&r[3]);
    assert!(wrong && text.contains("base, set"), "{text}");
    let (text, wrong, _) = result(&r[4]);
    assert!(wrong && !text.contains("saved"), "{text}");
    assert!(result(&r[5]).1 && result(&r[6]).1);
    assert!(!result(&r[7]).1);
    let saved = parse(&std::fs::read_to_string(dir.join("m.json")).unwrap()).unwrap();
    let parts = saved.get("parts").unwrap().arr().unwrap();
    assert_eq!(parts.len(), 2, "the hole is gone");
    assert_eq!(parts[0].get("size").unwrap().arr().map(<[J]>::len), Some(3), "the bad change was not saved");
    assert_eq!(parts[1].get("parts").unwrap().arr().unwrap()[0].get("r").unwrap().num(), Some(5.0));
    assert_eq!(saved.get("detail").unwrap().str(), Some("draft"));
    assert!(!result(&r[8]).1);
    assert_eq!(parts[0].get("color").unwrap().str(), Some("red"));
    assert_eq!(parts[1].get("parts").unwrap().arr().unwrap()[0].get("color").unwrap().str(), Some("red"));
    assert_eq!(std::fs::read_to_string(dir.join("other.json")).unwrap(), "{\"name\": \"not a model\"}");
    std::fs::remove_dir_all(dir).unwrap();
}
