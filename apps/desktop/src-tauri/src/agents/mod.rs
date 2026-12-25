//! AI agents such as Claude Code and Codex, which make widgets for the user (see ADR 0014).
//!
//! An agent connects to an MCP server here on 127.0.0.1. It is off until the user turns it on
//! in the settings, and every request has to carry the key that the settings hand out inside a
//! prompt for the agent. The agent writes a widget in a folder of its own, installs it from
//! there after the user agreed in the island (`question`), reads what the widget reports
//! (`widget_log`) and looks at a picture of it (`picture`). It can also say that it is done or
//! needs the user (`notices`, see ADR 0015), and learns what a newer Lizun would have it set up
//! (`setup`, see ADR 0016). It cannot reach anything else: no settings, no
//! secrets, no clipboard, and of other people's widgets only their names.

mod http;
mod mcp;
pub mod notices;
pub mod picture;
pub mod question;
mod setup;
mod tools;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::i18n::{t, tf};
use crate::local_server::LocalServer;
use crate::preferences::Preferences;
use http::{Request, Response};
use setup::Book;

const EVENT_STATUS: &str = "agents://status";
pub const DEFAULT_PORT: u16 = 6870;
const ENDPOINT: &str = "/mcp";
const KEY_FILE: &str = "agent-key";
/// Installing waits for the user on its connection, so there may be several at once.
const MAX_CONNECTIONS: usize = 16;
/// Most agents listed in the settings.
const MAX_SEEN: usize = 8;
/// The settings hear at most this often, in milliseconds, that an agent is still at work.
const SEEN_EVERY_MS: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    /// Empty for an agent that does not say its name.
    name: String,
    /// When it last did something, in milliseconds since the Unix epoch; `null` when it has not
    /// since Lizun started.
    at: Option<u64>,
    /// What it has not set up yet, by the ids of `setup::Feature`.
    missing: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    port: u16,
    listening: bool,
    /// Why the server is not listening, such as the port being used by another app.
    error: Option<String>,
    /// The agents Lizun knows, the latest first.
    agents: Vec<Seen>,
}

pub struct Agents {
    app: AppHandle,
    server: LocalServer,
    key: Mutex<String>,
    seen: Mutex<BTreeMap<String, u64>>,
    book: Book,
}

pub fn start(app: &AppHandle, enabled: bool, port: u16) {
    app.manage(question::Desk::default());
    app.manage(picture::Studio::default());
    app.manage(notices::Board::default());
    let agents = Arc::new(Agents {
        app: app.clone(),
        server: LocalServer::new("agents", MAX_CONNECTIONS, enabled, port),
        key: Mutex::new(load_key(app)),
        seen: Mutex::new(BTreeMap::new()),
        book: Book::open(app.path().app_config_dir().ok().as_deref()),
    });
    app.manage(agents.clone());
    let listen = move || {
        let connected = agents.clone();
        agents.server.run(|| agents.publish_status(), move |stream, _| connected.serve(stream));
    };
    if let Err(err) = thread::Builder::new().name("lizun-agents".into()).spawn(listen) {
        log::warn!("could not start the thread for AI agents: {err}");
    }
}

/// Applies changed preferences; a new port takes effect immediately.
pub fn configure(app: &AppHandle, preferences: &Preferences) {
    let Some(agents) = app.try_state::<Arc<Agents>>() else { return };
    if !preferences.agents || !preferences.agent_notices {
        notices::clear(app);
    }
    if agents.server.configure(preferences.agents, preferences.agent_port) && !preferences.agents {
        question::withdraw(app);
    }
    // What agents have to set up depends on the preferences too.
    agents.publish_status();
}

#[tauri::command]
pub fn agents_status(agents: State<'_, Arc<Agents>>) -> Status {
    agents.status()
}

/// Puts the prompt that connects an agent on the clipboard. It holds the key, so it stays out
/// of clipboard histories and does not go to the settings page.
#[tauri::command]
pub fn agents_copy_prompt(app: AppHandle, window: WebviewWindow, agents: State<'_, Arc<Agents>>) -> Result<(), String> {
    let features = setup::wanted(&crate::preferences::current(&app));
    // The address tells Lizun later what the agent has set up with this prompt.
    let url = format!("http://127.0.0.1:{}{ENDPOINT}{}", agents.server.state().port, setup::query(&features));
    let key = agents.key.lock().unwrap().clone();
    let steps: String = features.iter().map(|feature| feature.steps()).collect();
    let prompt = tf("agents.prompt", &[("url", &url), ("key", &key), ("setup", &steps)]);
    crate::platform::write_clipboard_private(&window, &prompt)
}

/// Puts the short prompt on the clipboard that has a connected agent set up what is new.
#[tauri::command]
pub fn agents_copy_update(window: WebviewWindow) -> Result<(), String> {
    crate::platform::write_clipboard_text(&window, &t("agents.update"))
}

/// The user does not want an agent to set up what it is missing.
#[tauri::command]
pub fn agents_skip_update(app: AppHandle, agents: State<'_, Arc<Agents>>, agent: String) {
    let missing = agents.book.missing(&agent, &crate::preferences::current(&app));
    agents.settle(&agent, &missing.iter().map(|feature| feature.id).collect::<Vec<_>>());
}

/// Replaces the key, which locks out every agent connected so far.
#[tauri::command]
pub fn agents_new_key(app: AppHandle, agents: State<'_, Arc<Agents>>) -> Result<(), String> {
    let key = new_key()?;
    let path = app.path().app_config_dir().map_err(|e| e.to_string())?.join(KEY_FILE);
    save_key(&path, &key)?;
    *agents.key.lock().unwrap() = key;
    agents.seen.lock().unwrap().clear();
    agents.book.clear();
    question::withdraw(&app);
    agents.publish_status();
    Ok(())
}

impl Agents {
    fn serve(&self, mut stream: TcpStream) {
        let from = stream.peer_addr().map_or(0, |address| address.port());
        let response = match http::read(&mut stream) {
            None => return,
            Some(Err(refusal)) => refusal,
            Some(Ok(request)) => {
                let to = self.server.state().port;
                let admitted = admit(&request, to, &self.key.lock().unwrap());
                match admitted {
                    Ok(()) => mcp::answer(&Connection { agents: self, from, to, has: &request.query }, &request),
                    Err(refusal) => refusal,
                }
            }
        };
        http::write(&mut stream, &response);
    }

    fn status(&self) -> Status {
        let state = self.server.state();
        let preferences = crate::preferences::current(&self.app);
        let seen = self.seen.lock().unwrap().clone();
        let names: BTreeSet<String> = self.book.agents().into_iter().chain(seen.keys().cloned()).collect();
        let mut agents: Vec<Seen> = names
            .into_iter()
            .map(|name| Seen {
                at: seen.get(&name).copied(),
                missing: self.book.missing(&name, &preferences).iter().map(|feature| feature.id).collect(),
                name,
            })
            .collect();
        agents.sort_by_key(|agent| std::cmp::Reverse(agent.at));
        Status { enabled: state.enabled, port: state.port, listening: state.listening, error: state.error, agents }
    }

    fn publish_status(&self) {
        if let Err(err) = self.app.emit(EVENT_STATUS, self.status()) {
            log::warn!("failed to send the status of the AI agents: {err}");
        }
    }
}

/// An agent's request, with the ports it came from and to, which tell what program it is.
struct Connection<'a> {
    agents: &'a Agents,
    from: u16,
    to: u16,
    /// The query of the address, where the agent's configuration says what it has.
    has: &'a str,
}

impl mcp::Server for Connection<'_> {
    fn instructions(&self, client: &str) -> String {
        let app = &self.agents.app;
        let missing = self.agents.book.missing(client, &crate::preferences::current(app));
        // A session starts, so the agent can be asked to do something about it now.
        if self.agents.book.tell_once(client, &missing) {
            notices::tell_news(app, client, setup::names(&missing));
        }
        tools::instructions(&missing)
    }

    fn tools(&self) -> serde_json::Value {
        tools::definitions()
    }

    fn call(&self, client: &str, tool: &str, arguments: &serde_json::Value) -> Option<serde_json::Value> {
        let program = || crate::platform::program_behind(self.from, self.to);
        tools::call(self.agents, client, program, tool, arguments)
    }

    fn seen(&self, client: &str) {
        let is_news = self.agents.book.meet(client, &setup::from_query(self.has));
        self.agents.seen(client);
        if is_news {
            self.agents.publish_status();
        }
    }
}

impl Agents {
    /// The agent has set these features up, or the user does not want them.
    fn settle(&self, agent: &str, ids: &[&str]) {
        if self.book.settle(agent, ids) {
            if self.book.missing(agent, &crate::preferences::current(&self.app)).is_empty() {
                notices::withdraw_news(&self.app, agent);
            }
            self.publish_status();
        }
    }

    fn seen(&self, client: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64);
        {
            let mut seen = self.seen.lock().unwrap();
            if seen.get(client).is_some_and(|&at| now.saturating_sub(at) < SEEN_EVERY_MS) {
                return;
            }
            if seen.len() >= MAX_SEEN && !seen.contains_key(client) {
                let oldest = seen.iter().min_by_key(|(_, at)| **at).map(|(name, _)| name.clone());
                oldest.and_then(|name| seen.remove(&name));
            }
            seen.insert(client.to_string(), now);
        }
        self.publish_status();
    }
}

/// A name that is safe to show: short, on one line and without characters that hide or reorder
/// text. Empty when nothing is left.
fn shown_name(name: &str, max_chars: usize) -> String {
    let clean: String = name.chars().filter(|&c| !crate::widget_settings::is_hidden_control(c)).take(max_chars).collect();
    clean.trim().to_string()
}

/// Lets in only programs on this computer that know the key. A web page can send requests to
/// 127.0.0.1 too, also under a name of its own that points there: its browser says so in the
/// `Origin` or `Host` header, and neither fits.
fn admit(request: &Request, port: u16, key: &str) -> Result<(), Response> {
    let host = request.header("host").unwrap_or_default();
    if ![format!("127.0.0.1:{port}"), format!("localhost:{port}")].iter().any(|own| own == host)
        || request.header("origin").is_some()
    {
        return Err(Response::empty(403));
    }
    if request.path != ENDPOINT {
        return Err(Response::empty(404));
    }
    let given = request.header("authorization").and_then(|value| value.split_once(' '));
    match given {
        Some((scheme, given)) if scheme.eq_ignore_ascii_case("bearer") && same(given.trim(), key) => Ok(()),
        _ => Err(Response { headers: vec![("WWW-Authenticate", "Bearer".into())], ..Response::empty(401) }),
    }
}

/// Compares in the same time wherever the first difference is, so the time tells nothing
/// about the key.
fn same(given: &str, key: &str) -> bool {
    !key.is_empty()
        && given.len() == key.len()
        && given.bytes().zip(key.bytes()).fold(0, |difference, (a, b)| difference | (a ^ b)) == 0
}

/// The saved key, or a new one. Without a key nobody gets in.
fn load_key(app: &AppHandle) -> String {
    let result = app.path().app_config_dir().map_err(|e| e.to_string()).and_then(|dir| {
        let path = dir.join(KEY_FILE);
        match fs::read_to_string(&path) {
            Ok(key) if key.trim().len() >= 32 => Ok(key.trim().to_string()),
            _ => {
                let key = new_key()?;
                save_key(&path, &key)?;
                Ok(key)
            }
        }
    });
    result.unwrap_or_else(|err| {
        log::warn!("no key for AI agents: {err}");
        String::new()
    })
}

fn new_key() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The key is in the user's own folder in plain text, like the agent's copy of it in the
/// agent's configuration.
fn save_key(path: &Path, key: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(path, key).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lets_in_only_local_programs_with_the_key() {
        let status = |path: &str, headers: &[(&str, &str)]| {
            admit(&http::request("POST", path, headers, ""), 6870, "secret").map_or_else(|refusal| refusal.status, |()| 200)
        };
        let host = ("Host", "127.0.0.1:6870");
        let key = ("Authorization", "Bearer secret");
        assert_eq!(status("/mcp", &[host, key]), 200);
        assert_eq!(status("/mcp", &[("Host", "localhost:6870"), ("Authorization", "bearer secret")]), 200);

        assert_eq!(status("/mcp", &[host]), 401);
        for wrong in ["Bearer secres", "Bearer secret2", "Bearer ", "Basic secret", "secret"] {
            assert_eq!(status("/mcp", &[host, ("Authorization", wrong)]), 401, "{wrong}");
        }
        assert_eq!(status("/", &[host, key]), 404);
        assert_eq!(status("/mcp", &[key]), 403);
        for wrong in ["evil.example:6870", "127.0.0.1:6869", "127.0.0.1"] {
            assert_eq!(status("/mcp", &[("Host", wrong), key]), 403, "{wrong}");
        }
        for origin in ["https://evil.example", "null", "http://127.0.0.1:6870"] {
            assert_eq!(status("/mcp", &[host, key, ("Origin", origin)]), 403, "{origin}");
        }
    }

    #[test]
    fn the_prompt_has_the_address_and_the_key_for_every_agent() {
        for locale in [include_str!("../../../src/locales/en.json"), include_str!("../../../src/locales/ru.json")] {
            let texts: serde_json::Value = serde_json::from_str(locale).unwrap();
            let prompt = texts["agents"]["prompt"].as_str().unwrap();
            // Once for any agent, then for Claude Code (a command and a file) and for Codex.
            assert_eq!((prompt.matches("{url}").count(), prompt.matches("{key}").count()), (4, 4));
            assert!(prompt.contains("claude mcp add --transport http --scope user lizun \"{url}\""));
            assert!(prompt.contains("[mcp_servers.lizun]"));
            assert!(prompt.contains("\n\n{setup}"));
        }
    }

    #[test]
    fn the_prompt_has_a_hook_agents_can_copy() {
        for locale in [include_str!("../../../src/locales/en.json"), include_str!("../../../src/locales/ru.json")] {
            let texts: serde_json::Value = serde_json::from_str(locale).unwrap();
            let prompt = texts["agents"]["promptNotices"].as_str().unwrap();
            let line = prompt.lines().find(|line| line.trim_start().starts_with("{ \"type\"")).unwrap();
            let hook: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!((&hook["type"], &hook["server"], &hook["tool"]), (&"mcp_tool".into(), &"lizun".into(), &"agent_notice".into()));
            // The agents fill these in from the event.
            assert_eq!(hook["input"]["event"], "${hook_event_name}");
            assert_eq!(hook["input"]["folder"], "${cwd}");
            assert_eq!(hook["input"]["session"], "${session_id}");
            for event in ["Stop", "StopFailure", "Notification", "PermissionRequest"] {
                assert!(prompt.contains(event) && notices::Event::named(event).is_some(), "{event}");
            }
            assert!(prompt.ends_with("\n\n"));
        }
    }

    #[test]
    fn nobody_gets_in_without_a_key() {
        let request = http::request("POST", "/mcp", &[("Host", "127.0.0.1:1"), ("Authorization", "Bearer ")], "");
        assert!(admit(&request, 1, "").is_err());
        let (one, other) = (new_key().unwrap(), new_key().unwrap());
        assert_eq!(one.len(), 43);
        assert_ne!(one, other);
    }
}
