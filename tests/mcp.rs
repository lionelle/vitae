//! `vitae mcp` end to end: JSON-RPC over the binary's stdin and stdout. A
//! hook that writes to stdout must not corrupt the stream; its output comes
//! back inside the tool result instead.
#![cfg(feature = "mcp")]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

mod common;

/// A data folder with one noisy hook on every change.
fn folder() -> tempfile::TempDir {
    common::hooked("echo NOISY-STDOUT; echo NOISY-STDERR >&2")
}

/// The server, its stdin, and its stdout's lines arriving on a channel.
struct Server {
    /// The process.
    child: Child,
    /// Where requests go.
    stdin: ChildStdin,
    /// Every line it writes to stdout.
    lines: Receiver<String>,
}

impl Server {
    /// Starts `vitae [flags] mcp` on `dir`.
    fn start(dir: &std::path::Path, flags: &[&str]) -> Self {
        let mut child = common::vitae_in(dir, flags)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                let _ = send.send(line);
            }
        });
        Self {
            child,
            stdin,
            lines,
        }
    }

    /// Sends one JSON-RPC message.
    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Sends request `id` calling `method`, and returns its response. Every
    /// line read on the way must be JSON-RPC.
    fn call(&mut self, id: u64, method: &str, params: &Value) -> Value {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let line = self.lines.recv_timeout(Duration::from_secs(20)).unwrap();
            let message: Value = serde_json::from_str(&line)
                .unwrap_or_else(|err| panic!("not JSON-RPC on stdout: {line:?} ({err})"));
            assert_eq!(message["jsonrpc"], "2.0", "{line}");
            if message["id"] == id {
                return message;
            }
        }
    }

    /// Closes its stdin, which ends it, and waits for it to exit.
    fn stop(self) {
        drop(self.stdin);
        let mut child = self.child;
        child.wait().unwrap();
    }
}

/// A started, initialised `vitae [flags] mcp` on `dir`.
fn ready(dir: &std::path::Path, flags: &[&str]) -> Server {
    let mut server = Server::start(dir, flags);
    let client = json!({"name": "vitae-test", "version": "0"});
    let params = json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": client});
    let init = server.call(1, "initialize", &params);
    assert_eq!(init["result"]["serverInfo"]["name"], "vitae", "{init}");
    server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    server
}

#[test]
fn test_mcp_lists_its_tools() {
    let dir = folder();
    let mut server = ready(dir.path(), &[]);
    let listed = server.call(2, "tools/list", &json!({}));
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for tool in [
        "check",
        "query",
        "add_entry",
        "update_entry",
        "pubs_import",
        "export",
        "render",
        "render_options",
        "site_build",
        "site_pages",
    ] {
        assert!(names.contains(&tool), "{tool} missing from {names:?}");
    }
    server.stop();
}

#[test]
fn test_mcp_change_keeps_a_noisy_hook_off_stdout() {
    let dir = folder();
    let mut server = ready(dir.path(), &[]);
    let fields =
        json!({"type": "Panel", "title": "Over MCP", "eventtitle": "Expo", "date": "2026-04"});
    let params = json!({"name": "add_entry", "arguments": {"section": "talk", "fields": fields}});
    let response = server.call(2, "tools/call", &params);
    let result = &response["result"]["structuredContent"];
    assert_eq!(
        result["changed"]["ids"],
        json!(["panel2026over"]),
        "{response}"
    );
    assert_eq!(result["hooks"][0]["stdout"], "NOISY-STDOUT\n");
    assert_eq!(result["hooks"][0]["stderr"], "NOISY-STDERR\n");
    let bad = json!({"name": "get_entry", "arguments": {"section": "talks", "id": "nope"}});
    let error = server.call(3, "tools/call", &bad);
    assert_eq!(error["result"]["isError"], true, "{error}");
    server.stop();
}

/// The structured content of calling `tool` with `arguments`, which must be
/// a JSON object.
fn object(server: &mut Server, id: u64, tool: &str, arguments: &Value) -> Value {
    let params = json!({"name": tool, "arguments": arguments});
    let response = server.call(id, "tools/call", &params);
    let content = response["result"]["structuredContent"].clone();
    assert!(content.is_object(), "{tool}: {response}");
    content
}

#[test]
fn test_mcp_read_tools_answer_with_objects() {
    let dir = folder();
    let mut server = ready(dir.path(), &[]);
    let calls = [
        ("check", json!({})),
        ("list_sections", json!({})),
        ("describe_section", json!({"section": "talk"})),
        ("query", json!({"section": "talks"})),
        ("query", json!({"year": 2024})),
        (
            "query",
            json!({"section": "talks", "from": "Fall 2025", "to": 2026}),
        ),
        ("export", json!({})),
    ];
    for (id, (tool, arguments)) in (2..).zip(calls) {
        object(&mut server, id, tool, &arguments);
    }
    server.stop();
}

#[test]
fn test_mcp_render_returns_markdown_s_text() {
    let dir = folder();
    let mut server = ready(dir.path(), &["--no-hooks"]);
    let arguments = json!({"template": "long", "format": "markdown", "year": 2026});
    let rendered = object(&mut server, 2, "render", &arguments);
    let file = rendered["file"].as_str().unwrap();
    assert!(file.ends_with("-long-2026.md"), "{rendered}");
    let text = rendered["text"].as_str().unwrap();
    assert_eq!(text, std::fs::read_to_string(file).unwrap());
    assert!(
        text.starts_with("# ") && text.contains("\n\n2026\n"),
        "{text}"
    );
    server.stop();
}

#[test]
fn test_mcp_no_hooks_flag_runs_none_and_unknown_arguments_fail() {
    let dir = folder();
    let mut server = ready(dir.path(), &["--no-hooks"]);
    let fields = json!({"type": "Panel", "title": "Quiet", "eventtitle": "Expo", "date": 2026});
    let added = object(
        &mut server,
        2,
        "add_entry",
        &json!({"section": "talk", "fields": fields}),
    );
    assert_eq!(added["hooks"], json!([]));
    let params = json!({"name": "query", "arguments": {"section": "talks", "no_such_argument": 1}});
    let response = server.call(3, "tools/call", &params);
    let failed = response.get("error").is_some() || response["result"]["isError"] == true;
    assert!(failed, "an unknown argument should fail: {response}");
    server.stop();
}

/// Tool calls that must never show `private.yml`'s values, with their
/// arguments.
fn private_free_calls() -> [(&'static str, Value); 9] {
    [
        ("check", json!({})),
        ("list_sections", json!({})),
        ("query", json!({"section": "education"})),
        ("export", json!({})),
        ("render_options", json!({})),
        ("render", json!({"template": "long", "format": "tex"})),
        (
            "render",
            json!({"template": "resume", "format": "tex", "style": {"look": "fancy"}}),
        ),
        ("site_pages", json!({})),
        ("site_build", json!({"no_pdf": true})),
    ]
}

#[test]
fn test_mcp_tools_never_show_private_details() {
    let dir = folder();
    let sentinel = "PRIVATE-SENTINEL-77";
    let private =
        format!("phone: {sentinel}\nemail: {sentinel}@x.invalid\naddress: [{sentinel}]\n");
    std::fs::write(dir.path().join("private.yml"), private).unwrap();
    let mut server = ready(dir.path(), &[]);
    let calls = private_free_calls();
    for (id, (tool, arguments)) in (2..).zip(calls) {
        let params = json!({"name": tool, "arguments": arguments});
        let response = server.call(id, "tools/call", &params);
        // Bad arguments come back as a JSON-RPC error, a failed tool as
        // isError: either would make the check below vacuous.
        let failed = response.get("error").is_some() || response["result"]["isError"] == true;
        assert!(!failed, "{tool}: {response}");
        let response = response.to_string();
        assert!(
            !response.contains(sentinel),
            "{tool} showed private details: {response}"
        );
    }
    server.stop();
}
