//! The Model Context Protocol over HTTP (https://modelcontextprotocol.io), as far as a server
//! that only has tools needs it.
//!
//! Nothing is kept between requests, so a client goes on as before after Lizun restarts, for
//! example for an update. Two eras of the protocol are answered: since 2026-07-28 every request
//! says who sends it; before that a client introduces itself once, with `initialize`, and gets a
//! session id, which here simply carries the client's name.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};

use super::http::{Request, Response};

/// Versions whose requests carry their own metadata.
const MODERN: &[&str] = &["2026-07-28"];
/// Versions that start with `initialize`, newest first.
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;

/// The tools change only with a new version of Lizun.
const LIST_FRESH_MS: u64 = 60 * 60 * 1000;

const SESSION_HEADER: &str = "Mcp-Session-Id";
/// Longest client name kept, in characters.
const MAX_CLIENT_NAME: usize = 40;

/// What the server offers.
pub trait Server {
    /// Guidance for the model that uses the tools.
    fn instructions(&self) -> &str;
    /// The tool definitions.
    fn tools(&self) -> Value;
    /// Runs a tool for `client`; `None` when there is no such tool. The answer is a tool result
    /// with `content` and `isError`.
    fn call(&self, client: &str, tool: &str, arguments: &Value) -> Option<Value>;
    /// A client introduced itself or used a tool.
    fn seen(&self, client: &str);
}

/// A refusal: the HTTP status and the JSON-RPC error.
struct Refusal {
    status: u16,
    code: i64,
    message: String,
    data: Option<Value>,
}

impl Refusal {
    fn new(status: u16, code: i64, message: impl Into<String>) -> Self {
        Self { status, code, message: message.into(), data: None }
    }
}

/// Answers a request that was let in.
pub fn answer(server: &impl Server, request: &Request) -> Response {
    if request.method != "POST" {
        // Earlier versions may ask for a stream of messages with GET or end a session with
        // DELETE; there is neither here.
        return Response { headers: vec![("Allow", "POST".into())], ..Response::empty(405) };
    }
    let message: Value = match serde_json::from_slice(&request.body) {
        Ok(message) => message,
        Err(err) => return error(&Value::Null, Refusal::new(400, PARSE_ERROR, format!("invalid JSON: {err}"))),
    };
    let Some(fields) = message.as_object() else {
        return error(&Value::Null, Refusal::new(400, INVALID_REQUEST, "send one JSON-RPC message at a time"));
    };
    let id = fields.get("id").filter(|id| !id.is_null());
    // Notifications, and answers to requests this server never makes.
    let (Some(id), Some(method)) = (id, fields.get("method").and_then(Value::as_str)) else {
        return Response::empty(202);
    };
    let params = fields.get("params").unwrap_or(&Value::Null);

    let result = match modern_version(request, method, params) {
        Ok(true) => modern(server, method, params).map(|result| Response::json(200, &reply(id, result))),
        Ok(false) => legacy(server, request, id, method, params),
        Err(refusal) => Err(refusal),
    };
    result.unwrap_or_else(|refusal| error(id, refusal))
}

fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, refusal: Refusal) -> Response {
    let mut error = json!({ "code": refusal.code, "message": refusal.message });
    if let Some(data) = refusal.data {
        error["data"] = data;
    }
    Response::json(refusal.status, &json!({ "jsonrpc": "2.0", "id": id, "error": error }))
}

fn server_info() -> Value {
    json!({ "name": "lizun", "title": "Lizun", "version": env!("CARGO_PKG_VERSION") })
}

/// Whether the request carries its own metadata, as since 2026-07-28, and if so, whether that is
/// in order: the headers have to repeat what the message says.
fn modern_version(request: &Request, method: &str, params: &Value) -> Result<bool, Refusal> {
    let meta = &params["_meta"];
    let said = meta["io.modelcontextprotocol/protocolVersion"].as_str();
    let header = request.header("mcp-protocol-version");
    let modern = said.is_some() || method == "server/discover" || header.is_some_and(|version| !LEGACY.contains(&version));
    if !modern {
        return Ok(false);
    }

    let mismatch = |name: &str| {
        Refusal::new(400, HEADER_MISMATCH, format!("Header mismatch: {name} is missing or differs from the message"))
    };
    let Some(version) = said else {
        // Without the metadata the version can only be one that is not known here, or a mistake.
        return Err(match header {
            Some(version) if !MODERN.contains(&version) => unsupported(version),
            _ => Refusal::new(400, INVALID_PARAMS, "_meta has no io.modelcontextprotocol/protocolVersion"),
        });
    };
    if header != Some(version) {
        return Err(mismatch("MCP-Protocol-Version"));
    }
    if !MODERN.contains(&version) {
        return Err(unsupported(version));
    }
    if !meta["io.modelcontextprotocol/clientCapabilities"].is_object() {
        return Err(Refusal::new(400, INVALID_PARAMS, "_meta has no io.modelcontextprotocol/clientCapabilities"));
    }
    if request.header("mcp-method") != Some(method) {
        return Err(mismatch("Mcp-Method"));
    }
    if method == "tools/call" && request.header("mcp-name").map(plain_header).as_deref() != params["name"].as_str() {
        return Err(mismatch("Mcp-Name"));
    }
    Ok(true)
}

fn unsupported(version: &str) -> Refusal {
    let supported: Vec<&str> = MODERN.iter().chain(LEGACY).copied().collect();
    Refusal {
        data: Some(json!({ "supported": supported, "requested": version })),
        ..Refusal::new(400, UNSUPPORTED_VERSION, "Unsupported protocol version")
    }
}

/// A header's value; names that do not fit into a header come in Base64.
fn plain_header(value: &str) -> String {
    let encoded = value.strip_prefix("=?base64?").and_then(|rest| rest.strip_suffix("?="));
    encoded
        .and_then(|text| STANDARD.decode(text).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_else(|| value.to_string())
}

fn modern(server: &impl Server, method: &str, params: &Value) -> Result<Value, Refusal> {
    let client = client_name(&params["_meta"]["io.modelcontextprotocol/clientInfo"]);
    let mut result = match method {
        "server/discover" => {
            server.seen(&client);
            json!({
                "supportedVersions": MODERN.iter().chain(LEGACY).collect::<Vec<_>>(),
                "capabilities": { "tools": {} },
                "instructions": server.instructions(),
                "ttlMs": LIST_FRESH_MS,
                "cacheScope": "private",
            })
        }
        "tools/list" => {
            server.seen(&client);
            json!({ "tools": server.tools(), "ttlMs": LIST_FRESH_MS, "cacheScope": "private" })
        }
        "tools/call" => call(server, &client, params, 400)?,
        _ => return Err(Refusal::new(404, METHOD_NOT_FOUND, format!("Method not found: {method}"))),
    };
    result["resultType"] = "complete".into();
    result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": server_info() });
    Ok(result)
}

fn legacy(server: &impl Server, request: &Request, id: &Value, method: &str, params: &Value) -> Result<Response, Refusal> {
    let result = match method {
        "initialize" => {
            let client = client_name(&params["clientInfo"]);
            server.seen(&client);
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = LEGACY.iter().find(|version| **version == asked).unwrap_or(&LEGACY[0]);
            let mut response = Response::json(200, &reply(id, json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": server_info(),
                "instructions": server.instructions(),
            })));
            response.headers.push((SESSION_HEADER, URL_SAFE_NO_PAD.encode(client)));
            return Ok(response);
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": server.tools() }),
        "tools/call" => call(server, &session_client(request), params, 200)?,
        // Errors came with a successful HTTP status before 2026-07-28.
        _ => return Err(Refusal::new(200, METHOD_NOT_FOUND, format!("Method not found: {method}"))),
    };
    Ok(Response::json(200, &reply(id, result)))
}

fn call(server: &impl Server, client: &str, params: &Value, refused: u16) -> Result<Value, Refusal> {
    server.seen(client);
    let name = params["name"].as_str().unwrap_or_default();
    server
        .call(client, name, &params["arguments"])
        .ok_or_else(|| Refusal::new(refused, INVALID_PARAMS, format!("Unknown tool: {name}")))
}

/// The client's name for the user, as the client gives it.
fn client_name(info: &Value) -> String {
    let given = info["name"].as_str().unwrap_or_default();
    let known = [
        ("claude-code", "Claude Code"),
        ("claude-ai", "Claude"),
        ("codex", "Codex"),
        ("cursor", "Cursor"),
        ("gemini", "Gemini CLI"),
    ];
    if let Some((_, name)) = known.iter().find(|(start, _)| given.to_ascii_lowercase().starts_with(start)) {
        return name.to_string();
    }
    shown_name(info["title"].as_str().unwrap_or(given))
}

/// The name in the session id `initialize` gave out.
fn session_client(request: &Request) -> String {
    let name = request
        .header(&SESSION_HEADER.to_ascii_lowercase())
        .and_then(|session| URL_SAFE_NO_PAD.decode(session).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok());
    shown_name(&name.unwrap_or_default())
}

/// A name that is safe to show: short, on one line and without characters that hide or reorder
/// text. Empty when nothing is left.
fn shown_name(name: &str) -> String {
    let clean: String = name.chars().filter(|&c| !crate::widget_settings::is_hidden_control(c)).take(MAX_CLIENT_NAME).collect();
    clean.trim().to_string()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::super::http::request;
    use super::*;

    #[derive(Default)]
    struct Echo {
        seen: RefCell<Vec<String>>,
    }

    impl Server for Echo {
        fn instructions(&self) -> &str {
            "Be nice."
        }

        fn tools(&self) -> Value {
            json!([{ "name": "echo", "inputSchema": { "type": "object" } }])
        }

        fn call(&self, client: &str, tool: &str, arguments: &Value) -> Option<Value> {
            let text = format!("{client}: {}", arguments["text"].as_str().unwrap_or_default());
            (tool == "echo").then(|| json!({ "content": [{ "type": "text", "text": text }], "isError": false }))
        }

        fn seen(&self, client: &str) {
            self.seen.borrow_mut().push(client.into());
        }
    }

    fn body(response: &Response) -> Value {
        serde_json::from_str(&response.body).unwrap()
    }

    fn post(headers: &[(&str, &str)], message: Value) -> Response {
        answer(&Echo::default(), &request("POST", "/mcp", headers, &message.to_string()))
    }

    fn modern_call(version: &str, headers: &[(&str, &str)]) -> Response {
        post(headers, json!({
            "jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": { "name": "echo", "arguments": { "text": "hi" }, "_meta": {
                "io.modelcontextprotocol/protocolVersion": version,
                "io.modelcontextprotocol/clientInfo": { "name": "codex-mcp-client", "version": "1" },
                "io.modelcontextprotocol/clientCapabilities": {},
            } },
        }))
    }

    #[test]
    fn serves_clients_that_start_with_initialize() {
        let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-code", "version": "2.1.0" },
        } });
        let response = post(&[], hello.clone());
        assert_eq!(response.status, 200);
        let result = &body(&response)["result"];
        assert_eq!(result["protocolVersion"], "2025-06-18");
        assert_eq!(result["serverInfo"]["name"], "lizun");
        assert_eq!(result["instructions"], "Be nice.");
        let (_, session) = &response.headers[0];

        let ready = post(&[(SESSION_HEADER, session)], json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        assert_eq!((ready.status, ready.body.as_str()), (202, ""));

        let headers = [(SESSION_HEADER, session.as_str()), ("MCP-Protocol-Version", "2025-06-18")];
        let call = json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/call", "params": { "name": "echo", "arguments": { "text": "hi" } } });
        let called = body(&post(&headers, call.clone()));
        assert_eq!(called["id"], "a");
        assert_eq!(called["result"]["content"][0]["text"], "Claude Code: hi");
        assert!(called["result"].get("resultType").is_none());
        // A session from before a restart, or none at all, works too.
        assert_eq!(body(&post(&[], call))["result"]["content"][0]["text"], ": hi");

        let mut newer = hello;
        newer["params"]["protocolVersion"] = "2030-01-01".into();
        assert_eq!(body(&post(&[], newer))["result"]["protocolVersion"], LEGACY[0]);
        let unknown = post(&headers, json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" }));
        assert_eq!((unknown.status, &body(&unknown)["error"]["code"]), (200, &json!(METHOD_NOT_FOUND)));
    }

    #[test]
    fn serves_requests_that_carry_their_metadata() {
        let headers = [("MCP-Protocol-Version", "2026-07-28"), ("Mcp-Method", "tools/call"), ("Mcp-Name", "echo")];
        let response = modern_call("2026-07-28", &headers);
        let answer = body(&response);
        assert_eq!(response.status, 200, "{answer}");
        assert_eq!(answer["result"]["resultType"], "complete");
        assert_eq!(answer["result"]["content"][0]["text"], "Codex: hi");
        assert_eq!(answer["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "lizun");
        let encoded = [headers[0], headers[1], ("Mcp-Name", "=?base64?ZWNobw==?=")];
        assert_eq!(modern_call("2026-07-28", &encoded).status, 200);

        for wrong in [
            vec![headers[1], headers[2]],
            vec![headers[0], headers[2]],
            vec![headers[0], headers[1]],
            vec![headers[0], headers[1], ("Mcp-Name", "other")],
            vec![("MCP-Protocol-Version", "2025-11-25"), headers[1], headers[2]],
        ] {
            let response = modern_call("2026-07-28", &wrong);
            assert_eq!((response.status, &body(&response)["error"]["code"]), (400, &json!(HEADER_MISMATCH)), "{wrong:?}");
        }

        let future = modern_call("2031-01-01", &[("MCP-Protocol-Version", "2031-01-01"), headers[1], headers[2]]);
        let error = &body(&future)["error"];
        assert_eq!((future.status, &error["code"]), (400, &json!(UNSUPPORTED_VERSION)));
        assert_eq!(error["data"]["requested"], "2031-01-01");
        assert!(error["data"]["supported"].as_array().unwrap().contains(&json!("2026-07-28")));
    }

    #[test]
    fn describes_itself() {
        let meta = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        let ask = |method: &str| {
            post(
                &[("MCP-Protocol-Version", "2026-07-28"), ("Mcp-Method", method)],
                json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": { "_meta": meta.clone() } }),
            )
        };
        let discovered = &body(&ask("server/discover"))["result"];
        assert!(discovered["capabilities"]["tools"].is_object() && discovered["ttlMs"].is_u64());
        assert_eq!(body(&ask("tools/list"))["result"]["tools"][0]["name"], "echo");
        assert_eq!(ask("prompts/list").status, 404);
    }

    #[test]
    fn turns_down_what_is_not_a_request() {
        assert_eq!(answer(&Echo::default(), &request("GET", "/mcp", &[], "")).status, 405);
        assert_eq!(answer(&Echo::default(), &request("DELETE", "/mcp", &[], "")).status, 405);
        assert_eq!(answer(&Echo::default(), &request("POST", "/mcp", &[], "{")).status, 400);
        assert_eq!(post(&[], json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }])).status, 400);
        let unknown = post(&[], json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "x" } }));
        assert_eq!(body(&unknown)["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn cleans_the_names_of_clients() {
        let name = |name: &str| client_name(&json!({ "name": name }));
        assert_eq!(name("codex-mcp-client"), "Codex");
        assert_eq!(name("my-agent"), "my-agent");
        assert_eq!(name("Evil\u{202E}\n agent"), "Evil agent");
        assert_eq!(name(&"x".repeat(200)).len(), MAX_CLIENT_NAME);
        assert_eq!(client_name(&Value::Null), "");
        assert_eq!(client_name(&json!({ "name": "x", "title": "My Agent" })), "My Agent");
    }
}
