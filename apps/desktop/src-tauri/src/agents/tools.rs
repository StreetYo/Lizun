//! The tools an agent gets. Their texts are for a language model, so they are in English and
//! say what to do next.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tauri::AppHandle;

use super::notices::{self, Event};
use super::setup::{self, Feature};
use super::{Agents, picture, question};
use crate::widget_catalog::asks_for_more;
use crate::widget_install::{self, InstallSource};
use crate::widget_log::{self, Level, Log};
use crate::widgets::{self, InstalledWidget};

/// Handed to the agent when it connects, followed by what it has not set up yet.
const INSTRUCTIONS: &str = "Lizun is a \"dynamic island\" for the desktop: a black panel at the top of the user's screen \
that opens when the user points at the top edge and holds widgets. With these tools you make widgets for it: small web pages in a sandboxed frame.

When the user asks for a widget (or for something that should live in Lizun or the island):
1. Read widget_guide first. It has the manifest format, the SDK, a starter and the limits that surprise people.
2. Write the widget in a folder of its own, where the user keeps projects or where they say. Do not write into Lizun's own folders.
3. Install it with widget_install. The user confirms the first install in the island, so tell them to look at the top of the screen.
4. Check it: read the errors in the result, then look at widget_screenshot. Fix and install again until it works and looks right; \
updates that ask for no new access are installed without a question.

These tools cannot change Lizun's settings, read secrets or remove widgets; the user does that in Lizun.";

/// What an agent reads at the start of a session. An open session goes on with what it read then,
/// so anything that must reach one belongs into the answer of a tool.
pub fn instructions(missing: &[&Feature]) -> String {
    match offer(missing) {
        Some(offer) => format!("{INSTRUCTIONS}\n\n{offer}"),
        None => INSTRUCTIONS.to_string(),
    }
}

/// Has the agent offer the user what a newer Lizun can do with its help.
fn offer(missing: &[&Feature]) -> Option<String> {
    (!missing.is_empty()).then(|| {
        format!(
            "Lizun has learned something that you have not set up yet: {}. When the user next asks for something in Lizun, or about \
             Lizun, offer to set it up with agent_setup. Do not bring it up otherwise.",
            setup::names(missing)
        )
    })
}

/// What the guide starts with; the full documentation follows.
const GUIDE_FOR_AGENTS: &str = include_str!("../../../../../docs/widgets-for-agents.md");
const GUIDE: &str = include_str!("../../../../../docs/widgets.md");

/// How long a widget gets to load after it was installed, and then to run into its first errors.
const START_TIMEOUT: Duration = Duration::from_secs(5);
const FIRST_ERRORS: Duration = Duration::from_millis(1_500);
/// How long a widget gets to fill itself before its picture, unless the agent says otherwise.
const DEFAULT_WAIT_MS: u64 = 800;
const MAX_WAIT_MS: u64 = 10_000;

/// A tool's answer: texts and pictures, or the reason why it did not work.
type Answer = Result<Vec<Value>, String>;

pub fn definitions() -> Value {
    let no_arguments = json!({ "type": "object", "properties": {}, "additionalProperties": false });
    let id = json!({ "type": "string", "description": "The widget's id from its manifest.json, such as com.example.clock" });
    json!([
        {
            "name": "widget_guide",
            "title": "Read how to write a Lizun widget",
            "description": "How to write a Lizun widget: files, manifest.json, SDK, permissions, settings, look and limits, with a working \
                starter. Read it before writing or changing a widget.",
            "inputSchema": no_arguments,
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
        {
            "name": "widget_install",
            "title": "Install or update a widget",
            "description": "Installs the widget in a folder or .zip on this computer, or updates it when a widget with its id is \
                installed. Lizun checks the manifest, then asks the user in the island at the top of the screen; tell the user to look \
                there. An update of a widget installed this way that asks for no new access needs no question. The answer includes the \
                errors the widget runs into as it starts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute path of the folder with manifest.json, or of a .zip of it" },
                },
                "required": ["path"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
        },
        {
            "name": "widget_logs",
            "title": "Read a widget's messages",
            "description": "What a widget has reported since it was installed or Lizun started: errors, console messages, refused SDK \
                calls and missing files. Only for widgets installed from this computer.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"], "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
        {
            "name": "widget_screenshot",
            "title": "Look at a widget",
            "description": "A picture of the widget as it is in the open island, with its size, its visible text and whether anything is \
                cut off. The user does not notice it. Only for widgets installed from this computer.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": id,
                    "wait_ms": {
                        "type": "integer", "minimum": 0, "maximum": MAX_WAIT_MS, "default": DEFAULT_WAIT_MS,
                        "description": "How long to wait before the picture, for a widget that loads its data when the island opens",
                    },
                },
                "required": ["id"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
        {
            "name": "widget_list",
            "title": "List the installed widgets",
            "description": "The widgets in Lizun: id, name, version, whether the user has hidden the widget, and whether you can update \
                it and see its messages and picture (only widgets installed from this computer).",
            "inputSchema": no_arguments,
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
        {
            "name": "agent_setup",
            "title": "See what to set up for Lizun",
            "description": "What to add to your own configuration so that Lizun can do more for the user, such as hooks. This changes with \
                Lizun's updates. Call it when the user asks you to update your connection to Lizun, or agrees to it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "settled": {
                        "type": "array", "items": { "type": "string" },
                        "description": "Afterwards: the names of what you have set up, and of what the user does not want",
                    },
                },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
        },
        {
            "name": "agent_notice",
            "title": "Tell the user how you are getting on",
            "description": "Shows the user in the island that you are done, need them or were stopped by an error. Your hooks call it, so \
                do not call it yourself unless the user asks you to tell them in the island.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "event": { "type": "string", "description": "done, waiting or failed; a hook passes the name of its event" },
                    "folder": { "type": "string", "description": "The folder you work in; the user sees its name" },
                    "session": { "type": "string", "description": "Your session's id; a newer notice of a session replaces the earlier one" },
                },
                "required": ["event"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
        },
    ])
}

/// Runs a tool; `None` when there is no such tool. `program` finds the program the agent runs in.
pub fn call(
    agents: &Agents,
    agent: &str,
    program: impl FnOnce() -> Option<u32>,
    tool: &str,
    arguments: &Value,
) -> Option<Value> {
    let app = &agents.app;
    let missing = || agents.book.missing(agent, &crate::preferences::current(app));
    let answer = match tool {
        "widget_guide" => {
            let guide = text(format!("{GUIDE_FOR_AGENTS}\n\n---\n\n{GUIDE}"));
            Ok(offer(&missing()).map(text).into_iter().chain([guide]).collect())
        }
        "widget_list" => Ok(vec![text(list(app))]),
        "widget_install" => argument(arguments, "path").and_then(|path| install(app, agent, path)),
        "widget_logs" => argument(arguments, "id").and_then(|id| logs(app, id)),
        "widget_screenshot" => argument(arguments, "id").and_then(|id| {
            let wait = arguments["wait_ms"].as_u64().unwrap_or(DEFAULT_WAIT_MS).min(MAX_WAIT_MS);
            screenshot(app, id, Duration::from_millis(wait))
        }),
        "agent_setup" => {
            let settled: Vec<&str> = arguments["settled"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            agents.settle(agent, &settled);
            Ok(vec![text(steps(&missing()))])
        }
        "agent_notice" => argument(arguments, "event").and_then(|event| {
            if Event::is_hook(event) {
                agents.settle(agent, &[setup::NOTICES]);
            }
            let event = Event::named(event).ok_or_else(|| format!("\"{event}\" is not an event; use done, waiting or failed"))?;
            let said = |name: &str| arguments[name].as_str().unwrap_or_default();
            notices::tell(app, agent, event, said("folder"), said("session"), program);
            // Hooks read the answer as JSON that may tell the agent to go on; this says nothing.
            Ok(vec![text("{}")])
        }),
        _ => return None,
    };
    log::info!("{} used {tool}: {}", if agent.is_empty() { "an agent" } else { agent }, if answer.is_ok() { "ok" } else { "failed" });
    Some(match answer {
        Ok(content) => json!({ "content": content, "isError": false }),
        Err(err) => json!({ "content": [text(err)], "isError": true }),
    })
}

/// What the agent has to do to its configuration.
fn steps(missing: &[&Feature]) -> String {
    if missing.is_empty() {
        return "Everything is set up.".into();
    }
    let steps: String = missing.iter().map(|feature| format!("## {}\n\n{}", feature.id, feature.steps())).collect();
    let ids: Vec<&str> = missing.iter().map(|feature| feature.id).collect();
    format!(
        "This changes your own configuration, so do it only if the user has asked for it or agrees.\n\n{steps}When this is done, or if the \
         user does not want it, call agent_setup with {}, so that nobody asks about it again.",
        json!({ "settled": ids })
    )
}

fn text(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

fn argument<'a>(arguments: &'a Value, name: &str) -> Result<&'a str, String> {
    arguments[name].as_str().filter(|value| !value.is_empty()).ok_or_else(|| format!("the argument \"{name}\" is missing"))
}

/// Whether the user keeps the widget in the island; a hidden one does not run.
fn is_shown(app: &AppHandle, id: &str) -> bool {
    crate::preferences::current(app).widgets.iter().find(|slot| slot.id == id).is_none_or(|slot| slot.enabled)
}

fn list(app: &AppHandle) -> String {
    let widgets: Vec<Value> = widgets::all(app)
        .iter()
        .map(|widget| {
            let manifest = &widget.manifest;
            json!({
                "id": manifest.id, "name": manifest.name, "version": manifest.version,
                "hidden": !is_shown(app, &manifest.id), "yours": widget.local,
            })
        })
        .collect();
    serde_json::to_string_pretty(&widgets).unwrap_or_default()
}

fn install(app: &AppHandle, agent: &str, path: &str) -> Answer {
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err("path must be absolute, such as C:\\Users\\me\\widgets\\clock".into());
    }
    if !path.exists() {
        return Err(format!("there is nothing at {}", path.display()));
    }
    let (staged, shown) = widget_install::prepare(app, InstallSource::Path { path })?;
    let manifest = shown.manifest.clone();
    let (name, id) = (&manifest.name, &manifest.id);

    // A widget from this computer the user has agreed to before gets a new version without a
    // question, as long as it reaches nothing new.
    let installed = widgets::lookup(app, id).filter(|widget| widget.local && !shown.source_changed);
    let answer = if installed.is_some_and(|widget| !asks_for_more(&widget.manifest, &manifest)) {
        widget_log::clear(app, id);
        widget_install::confirm(app, staged)?;
        question::Answer::Installed
    } else {
        question::ask(app, agent, staged, shown).map_err(|()| {
            "The user is being asked about another widget right now. Wait for that answer, then try again.".to_string()
        })?
    };
    match answer {
        question::Answer::Installed => Ok(vec![text(after_install(app, id, name, &manifest.version))]),
        question::Answer::Declined => {
            Err(format!("The user declined to install \"{name}\". Do not try again unless they ask you to; ask what they would like changed."))
        }
        question::Answer::Failed(err) => Err(format!("\"{name}\" could not be installed: {err}")),
        question::Answer::Unanswered => {
            Err(format!("The user did not answer whether to install \"{name}\". Ask them whether they still want it before you try again."))
        }
        question::Answer::NotYet => Err(format!(
            "The user has not answered yet. The question about \"{name}\" is in the Lizun island at the top of the screen (pointing at \
             the very top edge shows the question again) and stays there for about ten minutes. Tell the user, then call widget_install again with the \
             same path to go on waiting."
        )),
    }
}

/// What happened after the install, including the widget's first errors.
fn after_install(app: &AppHandle, id: &str, name: &str, version: &str) -> String {
    let done = format!("\"{name}\" ({id}) {version} is installed.");
    if !is_shown(app, id) {
        return format!("{done} The user has hidden this widget, so it is not running; they can show it with the pencil button in the island.");
    }
    let since = Instant::now();
    while !widget_log::read(app, id).started() && since.elapsed() < START_TIMEOUT {
        thread::sleep(Duration::from_millis(100));
    }
    thread::sleep(FIRST_ERRORS);
    format!("{done} {}", first_impression(&widget_log::read(app, id)))
}

fn first_impression(log: &Log) -> String {
    let troubles = log.entries.iter().filter(|entry| matches!(entry.level, Level::Error | Level::Warn)).count();
    if !log.started() {
        let messages = if log.entries.is_empty() { String::new() } else { format!(" Its messages so far:\n{}", log.text()) };
        return format!(
            "Its page did not finish loading within {} seconds; it may keep reloading itself or wait for a file or a server.{messages}",
            START_TIMEOUT.as_secs()
        );
    }
    if troubles == 0 {
        return "It started without errors. Now look at it with widget_screenshot.".into();
    }
    format!("It started, but there are errors or warnings to look into:\n{}", log.text())
}

/// The widget, if an agent may look into it.
fn own_widget(app: &AppHandle, id: &str) -> Result<InstalledWidget, String> {
    let widget = widgets::lookup(app, id).ok_or_else(|| format!("no widget {id} is installed; widget_list shows the ones that are"))?;
    if !widget.local {
        return Err(format!(
            "{id} was not installed from this computer. Lizun shows agents only the messages and pictures of widgets that were, since \
             other widgets may show the user's private data."
        ));
    }
    Ok(widget)
}

fn logs(app: &AppHandle, id: &str) -> Answer {
    own_widget(app, id)?;
    let log = widget_log::read(app, id);
    let lines = match log.text() {
        lines if !lines.is_empty() => lines,
        _ if is_shown(app, id) => "No messages.".into(),
        _ => "No messages: the user has hidden this widget, so it is not running.".into(),
    };
    Ok(vec![text(lines)])
}

fn screenshot(app: &AppHandle, id: &str, wait: Duration) -> Answer {
    let widget = own_widget(app, id)?;
    if !is_shown(app, id) {
        return Err("The user has hidden this widget, so there is nothing to see; they can show it with the pencil button in the island.".into());
    }
    let shot = picture::take(app, id, wait)?;
    let troubles =
        widget_log::read(app, id).entries.iter().filter(|entry| matches!(entry.level, Level::Error | Level::Warn)).count();
    let about = describe(&widget.manifest.name, &shot, troubles);
    Ok(vec![json!({ "type": "image", "data": STANDARD.encode(&shot.png), "mimeType": "image/png" }), text(about)])
}

/// The picture in words, also for agents that cannot see it.
fn describe(name: &str, shot: &picture::Shot, troubles: usize) -> String {
    let mut lines = vec![format!("\"{name}\" is {}×{} CSS pixels.", shot.width.round(), shot.height.round())];
    match &shot.contents {
        Some(contents) => {
            // Fractions of a pixel are rounding, not content.
            let (over_x, over_y) = ((contents.width - shot.width).round(), (contents.height - shot.height).round());
            if over_x >= 1.0 || over_y >= 1.0 {
                lines.push(format!(
                    "The content is {}×{}, so part of it is cut off or has to be scrolled to.",
                    contents.width.round(),
                    contents.height.round()
                ));
            } else {
                lines.push("Everything fits.".into());
            }
            let words = contents.text.trim();
            lines.push(if words.is_empty() { "It shows no text.".into() } else { format!("Its visible text:\n{words}") });
        }
        None => lines.push("Its page did not answer, so it may still be loading or be stuck.".into()),
    }
    if troubles > 0 {
        lines.push(format!("It has reported {troubles} errors or warnings, see widget_logs."));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_tools_clients_accept() {
        let definitions = definitions();
        for tool in definitions.as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            assert!(name.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{name}");
            assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
            for required in tool["inputSchema"]["required"].as_array().into_iter().flatten() {
                assert!(tool["inputSchema"]["properties"][required.as_str().unwrap()].is_object(), "{name}: {required}");
            }
            assert!(!tool["description"].as_str().unwrap().contains("  "), "{name}: a line of the description lost its backslash");
        }
        // Claude Code cuts longer instructions, and hands the model a file instead of a longer result.
        assert!(instructions(&setup::wanted(&Default::default())).chars().count() < 4_096);
        assert!(GUIDE_FOR_AGENTS.chars().count() + GUIDE.chars().count() < 49_000);
    }

    /// Agents keep the hooks they once got, whatever Lizun they talk to later.
    #[test]
    fn hooks_set_up_by_earlier_versions_still_fit() {
        let definitions = definitions();
        let tool = definitions.as_array().unwrap().iter().find(|tool| tool["name"] == "agent_notice").unwrap();
        // Since 0.1.7: {"event": "${hook_event_name}", "folder": "${cwd}", "session": "${session_id}"}.
        for field in ["event", "folder", "session"] {
            assert_eq!(tool["inputSchema"]["properties"][field]["type"], "string", "{field}");
        }
        assert_eq!(tool["inputSchema"]["required"], json!(["event"]));
    }

    #[test]
    fn offers_only_what_is_missing() {
        assert_eq!(instructions(&[]), INSTRUCTIONS);
        assert_eq!(steps(&[]), "Everything is set up.");
        let missing = setup::wanted(&Default::default());
        assert!(instructions(&missing).contains("offer to set it up with agent_setup"));
        let steps = steps(&missing);
        assert!(steps.contains("\"tool\": \"agent_notice\"") && steps.contains(r#"agent_setup with {"settled":["notices"]}"#), "{steps}");
    }

    #[test]
    fn describes_a_picture_in_words() {
        let contents = |width, height, text: &str| picture::Contents { width, height, text: text.into() };
        let shot = |contents| picture::Shot { png: Vec::new(), width: 240.0, height: 164.0, contents };
        let fits = describe("Clock", &shot(Some(contents(240.0, 164.4, " 12:30 \n"))), 0);
        assert_eq!(fits, "\"Clock\" is 240×164 CSS pixels.\nEverything fits.\nIts visible text:\n12:30");
        let cut = describe("Clock", &shot(Some(contents(240.0, 300.0, ""))), 2);
        assert!(cut.contains("240×300, so part of it is cut off") && cut.contains("no text") && cut.contains("2 errors"), "{cut}");
        assert!(describe("Clock", &shot(None), 0).contains("did not answer"));
    }

    #[test]
    fn asks_for_missing_arguments() {
        assert_eq!(argument(&json!({ "id": "a" }), "id"), Ok("a"));
        for wrong in [json!({}), json!({ "id": "" }), json!({ "id": 5 }), Value::Null] {
            assert!(argument(&wrong, "id").unwrap_err().contains("\"id\""));
        }
    }
}
