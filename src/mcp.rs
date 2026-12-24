//! `green mcp`: build and edit for agents that speak the Model Context Protocol, one JSON-RPC
//! message per line. Every build runs `green build` in a process of its own, so a failed one
//! cannot take the server down.

use green::json::{parse, J};
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};

const TOOLS: &str = r#"[
{"name":"guide","description":"How to write a green model. Read this once before the first build.","inputSchema":{"type":"object","properties":{}}},
{"name":"build","description":"Build a green JSON model and return its report with a picture of it. Pass model to write it to file first, or leave model out to build the file as it is. Without view the picture shows six views.","inputSchema":{"type":"object","required":["file"],"properties":{
"file":{"type":"string","description":"the model's .json file"},
"model":{"type":"object","description":"the whole model, {\"parts\": [...]}"},
"out":{"type":"array","items":{"type":"string"},"description":".stl or .glb files to write"},
"view":{"type":"array","items":{"type":"string"},"description":"front, back, left, right, top, above, cut, \"30,15\", \"front on ID\" or \"front at x,y,z size 40\""},
"size":{"type":"integer","description":"picture height in pixels, 100 to 4000; default 600. A larger picture costs more to read"},
"detail":{"type":"string","enum":["draft","normal","fine"]},
"picture":{"type":"boolean","description":"false to leave the picture out"}}}},
{"name":"edit","description":"Change parts of a model by id without sending it all again, then build it and return the report and picture. Parts without an id are called part1, part2... by position, and parts in a group group.part1, so adding or removing shifts those names: give an id to any part you will change again. The file is left as it was if the result cannot be read as a model.","inputSchema":{"type":"object","required":["file"],"properties":{
"file":{"type":"string","description":"the model's .json file"},
"set":{"type":"array","items":{"type":"object","required":["id"]},"description":"for each, the id of a part, or a list of ids, and the keys to change; a value of null removes the key"},
"remove":{"type":"array","items":{"type":"string"},"description":"ids of parts to remove"},
"add":{"type":"array","items":{"type":"object"},"description":"new parts"},
"before":{"type":"string","description":"put the added parts before this id instead of at the end"},
"top":{"type":"object","description":"keys next to parts to change, such as vars, define, check or detail"},
"out":{"type":"array","items":{"type":"string"}},
"view":{"type":"array","items":{"type":"string"}},
"size":{"type":"integer"},
"detail":{"type":"string","enum":["draft","normal","fine"]},
"picture":{"type":"boolean"}}}}
]"#;

pub fn serve() {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(&line) {
            if writeln!(out, "{}", reply.write_exact()).and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

fn reply(id: &J, key: &str, v: J) -> J {
    J::obj(vec![("jsonrpc", J::s("2.0")), ("id", id.clone()), (key, v)])
}

fn fail(id: &J, code: i32, msg: &str) -> J {
    reply(id, "error", J::obj(vec![("code", J::n(code)), ("message", J::s(msg))]))
}

fn words(text: &str) -> J {
    J::obj(vec![("type", J::s("text")), ("text", J::s(text))])
}

fn answer(line: &str) -> Option<J> {
    let Ok(message) = parse(line) else { return Some(fail(&J::Null, -32700, "not valid JSON")) };
    // A message without an id is a notification, and gets no answer.
    let id = message.get("id")?;
    let method = message.get("method")?.str()?;
    let params = message.get("params");
    let text = |k: &str| params.and_then(|p| p.get(k)).and_then(|v| v.str());
    Some(match method {
        "initialize" => reply(id, "result", J::obj(vec![
            ("protocolVersion", J::s(text("protocolVersion").unwrap_or("2025-06-18"))),
            ("capabilities", J::obj(vec![("tools", J::obj(vec![]))])),
            ("serverInfo", J::obj(vec![("name", J::s("green")), ("version", J::s(env!("CARGO_PKG_VERSION")))])),
            ("instructions", J::s("Makes checked 3D models from JSON. Read the guide tool before the first model.")),
        ])),
        "ping" => reply(id, "result", J::obj(vec![])),
        "tools/list" => reply(id, "result", J::obj(vec![("tools", parse(TOOLS).unwrap_or(J::Null))])),
        "tools/call" => {
            let args = params.and_then(|p| p.get("arguments")).cloned().unwrap_or(J::Obj(vec![]));
            let done = match text("name") {
                Some("guide") => Ok((vec![words(include_str!("../GUIDE.md"))], false)),
                Some("build") => build(&args),
                Some("edit") => edit(&args),
                _ => return Some(fail(id, -32602, "unknown tool")),
            };
            let (content, wrong) = done.unwrap_or_else(|e| (vec![words(&e)], true));
            reply(id, "result", J::obj(vec![("content", J::Arr(content)), ("isError", J::Bool(wrong))]))
        }
        _ => fail(id, -32601, "unknown method"),
    })
}

/// What a tool returns, and whether it went wrong.
type Done = Result<(Vec<J>, bool), String>;

fn file_of(args: &J) -> Result<&str, String> {
    args.get("file").and_then(|f| f.str()).filter(|f| f.ends_with(".json")).ok_or("\"file\" must name a .json file".into())
}

fn read(file: &str) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))
}

/// A list of texts, or one text on its own.
fn list<'a>(args: &'a J, key: &str) -> Vec<&'a str> {
    match args.get(key) {
        Some(J::Arr(a)) => a.iter().filter_map(|x| x.str()).collect(),
        Some(one) => one.str().into_iter().collect(),
        None => vec![],
    }
}

/// One part to a line, so the file stays readable.
fn layout(model: &J) -> String {
    let J::Obj(items) = model else { return model.write_exact() };
    let lines: Vec<String> = items
        .iter()
        .map(|(k, v)| {
            let key = J::s(k.as_str()).write_exact();
            match v {
                J::Arr(a) if k == "parts" => format!("{key}: [\n{}\n]", a.iter().map(|p| format!("  {}", p.write_exact())).collect::<Vec<_>>().join(",\n")),
                _ => format!("{key}: {}", v.write_exact()),
            }
        })
        .collect();
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

fn build(args: &J) -> Done {
    let file = file_of(args)?;
    match args.get("model") {
        None => run(args, file, &read(file)?, false),
        Some(model) => {
            // Never write over a JSON file that is something else.
            if let Ok(old) = read(file) {
                if parse(&old).ok().is_none_or(|j| j.get("parts").is_none()) {
                    return Err(format!("{file} exists and is not a green model, so it was left alone; use another name"));
                }
            }
            let text = match model {
                J::Str(s) => s.clone(),
                _ => layout(model),
            };
            run(args, file, &text, true)
        }
    }
}

/// Run `green build` on the text, and save it to `file` if asked and it could be read as a model.
fn run(args: &J, file: &str, text: &str, save: bool) -> Done {
    let temp = |end: &str| std::env::temp_dir().join(format!("green-mcp-{}.{end}", std::process::id())).to_string_lossy().into_owned();
    let (model, png) = (temp("json"), temp("png"));
    std::fs::write(&model, text).map_err(|e| format!("cannot write a temporary file: {e}"))?;
    let _ = std::fs::remove_file(&png);
    let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    command.arg("build").arg(&model).stdin(Stdio::null());
    if let Some(d) = args.get("detail").and_then(|d| d.str()) {
        command.args(["--detail", d]);
    }
    for o in list(args, "out") {
        command.args(["-o", o]);
    }
    if args.get("picture") != Some(&J::Bool(false)) {
        command.args(["--png", &png]);
        for v in list(args, "view") {
            command.args(["--view", v]);
        }
        // Smaller than the command line's picture: an agent pays for every pixel it is sent.
        let size = args.get("size").and_then(|s| s.num()).unwrap_or(600.0);
        command.args(["--size", &size.to_string()]);
    }
    let output = command.output();
    let _ = std::fs::remove_file(&model);
    let picture = std::fs::read(&png);
    let _ = std::fs::remove_file(&png);
    let output = output.map_err(|e| format!("cannot start the build: {e}"))?;
    let code = output.status.code().filter(|c| *c < 4).ok_or_else(|| format!("the build stopped unexpectedly: {}", String::from_utf8_lossy(&output.stderr)))?;
    let mut report = parse(String::from_utf8_lossy(&output.stdout).trim()).map_err(|e| format!("the build gave no report: {e}"))?;
    if let J::Obj(items) = &mut report {
        // The picture comes back with the reply, so its temporary file is not news.
        for (k, v) in items.iter_mut() {
            if let (true, J::Arr(files)) = (k == "files", v) {
                files.retain(|f| f.get("path").and_then(|p| p.str()) != Some(&png));
            }
        }
        if save && code != 2 {
            std::fs::write(file, text).map_err(|e| format!("cannot write {file}: {e}"))?;
            items.push(("saved".into(), J::s(file)));
        }
    }
    let mut content = vec![words(&report.write())];
    if let Ok(data) = picture {
        content.push(J::obj(vec![("type", J::s("image")), ("data", J::s(base64(&data))), ("mimeType", J::s("image/png"))]));
    }
    Ok((content, code >= 2))
}

/// Where the part called `id` is: its place in "parts", then in each group inside.
fn find(model: &J, id: &str) -> Result<Vec<usize>, String> {
    let (mut at, mut here) = (vec![], model);
    for name in id.split('.') {
        let parts = here.get("parts").and_then(|p| p.arr()).ok_or_else(|| format!("there is no part \"{id}\""))?;
        let named = |(i, p): (usize, &J)| p.get("id").and_then(|v| v.str()).map_or_else(|| format!("part{}", i + 1), str::to_string);
        let ids: Vec<String> = parts.iter().enumerate().map(named).collect();
        let Some(i) = ids.iter().position(|x| x == name) else {
            let some = ids.iter().take(40).cloned().collect::<Vec<_>>().join(", ");
            return Err(format!("there is no part \"{id}\". The ids here are: {some}. Parts made by \"define\" are changed in top.define"));
        };
        at.push(i);
        here = &parts[i];
    }
    Ok(at)
}

fn value<'a>(object: &'a mut J, key: &str) -> Option<&'a mut J> {
    let J::Obj(items) = object else { return None };
    items.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The list that holds the part at `at`.
fn holder<'a>(model: &'a mut J, at: &[usize]) -> Option<&'a mut Vec<J>> {
    let J::Arr(parts) = value(model, "parts")? else { return None };
    match at {
        [_] => Some(parts),
        [first, rest @ ..] => holder(parts.get_mut(*first)?, rest),
        [] => None,
    }
}

/// Change keys of an object; null takes one away.
fn merge(object: &mut J, changes: &J, skip: &str) {
    let (J::Obj(items), J::Obj(changes)) = (object, changes) else { return };
    for (k, v) in changes.iter().filter(|(k, _)| k != skip) {
        match (items.iter().position(|(x, _)| x == k), v) {
            (Some(i), J::Null) => drop(items.remove(i)),
            (Some(i), v) => items[i].1 = v.clone(),
            (None, J::Null) => {}
            (None, v) => items.push((k.clone(), v.clone())),
        }
    }
}

fn edit(args: &J) -> Done {
    let file = file_of(args)?;
    let mut model = parse(&read(file)?).map_err(|e| format!("{file} is not valid JSON: {e}"))?;
    if model.get("parts").and_then(|p| p.arr()).is_none() {
        return Err(format!("{file} is not a green model: it has no \"parts\" list"));
    }
    // Every id is looked up before anything moves.
    let mut set = vec![];
    for change in args.get("set").and_then(|s| s.arr()).unwrap_or(&[]) {
        let ids = list(change, "id");
        if ids.is_empty() {
            return Err("each entry in \"set\" needs the \"id\" of a part".into());
        }
        for id in ids {
            set.push((find(&model, id)?, change));
        }
    }
    let remove = list(args, "remove").iter().map(|id| find(&model, id)).collect::<Result<Vec<_>, _>>()?;
    let before = args.get("before").and_then(|b| b.str()).map(|id| find(&model, id)).transpose()?;
    for (at, change) in set {
        if let Some(part) = holder(&mut model, &at).and_then(|list| list.get_mut(*at.last()?)) {
            merge(part, change, "id");
        }
    }
    for at in &remove {
        if let Some(part) = holder(&mut model, at).and_then(|list| list.get_mut(*at.last()?)) {
            *part = J::Null;
        }
    }
    if let Some(new) = args.get("add").and_then(|a| a.arr()) {
        let at = before.unwrap_or_else(|| vec![model.get("parts").and_then(|p| p.arr()).map_or(0, |p| p.len())]);
        if let (Some(list), Some(i)) = (holder(&mut model, &at), at.last()) {
            list.splice(*i..*i, new.iter().cloned());
        }
    }
    fn sweep(j: &mut J) {
        if let Some(J::Arr(parts)) = value(j, "parts") {
            parts.retain(|p| *p != J::Null);
            parts.iter_mut().for_each(sweep);
        }
    }
    sweep(&mut model);
    if let Some(top) = args.get("top") {
        merge(&mut model, top, "parts");
    }
    run(args, file, &layout(&model), true)
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
