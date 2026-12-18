//! Command line front end: one JSON request on stdin, JSON events on stdout.
use grab_engine::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{BufRead, Write, stdin, stdout},
    process::ExitCode,
    sync::atomic::Ordering,
};

const USAGE: &str = "Usage: grab-engine <download|info|tools|update|version> [--cancel-on-eof]
Send one JSON request on a single line to stdin. See README.md.";

#[derive(Deserialize)]
struct Download {
    #[serde(default)]
    tools: ToolPaths,
    #[serde(flatten)]
    options: serde_json::Map<String, Value>,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Info {
    url: String,
    tools: ToolPaths,
}

fn emit(v: &impl serde::Serialize) {
    let mut out = stdout().lock();
    // A closed pipe means that nobody listens anymore. Cancelling is up to --cancel-on-eof.
    let _ = serde_json::to_writer(&mut out, v);
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}
fn request<T: for<'a> Deserialize<'a>>() -> Result<T, Error> {
    let mut line = String::new();
    stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| Error::InvalidRequest(e.to_string()))?;
    serde_json::from_str(line.trim_start_matches('\u{feff}').trim())
        .map_err(|e| Error::InvalidRequest(e.to_string()))
}
// Runs after the request is read: the rest of stdin only carries "cancel".
fn listen(stop: &Stop, on_eof: bool) {
    let stop = stop.clone();
    std::thread::spawn(move || {
        let cancelled = stdin()
            .lock()
            .lines()
            .map_while(Result::ok)
            .any(|l| l.trim() == "cancel");
        if cancelled || on_eof {
            stop.store(true, Ordering::Relaxed);
        }
    });
}
fn execute(name: &str, on_eof: bool) -> Result<Value, Error> {
    let stop = Stop::default();
    match name {
        "download" => {
            let r: Download = request()?;
            let o: Options = serde_json::from_value(Value::Object(r.options))
                .map_err(|e| Error::InvalidRequest(e.to_string()))?;
            o.validate(None)?;
            let tools = Tools::find(&r.tools)?;
            listen(&stop, on_eof);
            let path = download(&o, &tools, &stop, &|e| emit(&e))?;
            Ok(json!({"event": "done", "path": path}))
        }
        "info" => {
            let r: Info = request()?;
            let yt_dlp =
                find_tool("yt-dlp", &r.tools.yt_dlp).ok_or(Error::MissingTools(vec!["yt-dlp"]))?;
            listen(&stop, on_eof);
            let i = info(&yt_dlp, &r.url, false, &stop)?;
            Ok(json!({"event": "info", "info": i}))
        }
        "tools" => {
            let tools = Tools::find(&ToolPaths::default())?;
            Ok(json!({"event": "tools", "tools": tools}))
        }
        "update" => {
            let none = std::path::Path::new("");
            let yt_dlp = find_tool("yt-dlp", none).ok_or(Error::MissingTools(vec!["yt-dlp"]))?;
            let message = update_yt_dlp(&yt_dlp, &stop)?;
            Ok(json!({"event": "updated", "message": message}))
        }
        "version" => Ok(json!({
            "event": "version",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL
        })),
        _ => Err(Error::InvalidRequest(USAGE.into())),
    }
}
fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_default();
    let on_eof = args.any(|a| a == "--cancel-on-eof");
    match execute(&name, on_eof) {
        Ok(v) => {
            emit(&v);
            ExitCode::SUCCESS
        }
        Err(e) => {
            emit(&json!({"event": "error", "code": e.code(), "message": e.to_string()}));
            ExitCode::FAILURE
        }
    }
}
