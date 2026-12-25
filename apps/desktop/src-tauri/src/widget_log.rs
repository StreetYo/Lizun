//! What the widgets made on this computer report while they run: errors, `console` messages,
//! refused SDK calls and files that are missing. It is kept in memory, for the AI agent that
//! writes the widget (see `agents`); other people's widgets report nothing.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

use chrono::{DateTime, Local};
use serde::Deserialize;
use tauri::{AppHandle, Manager, Runtime};

/// Entries kept for a widget. The oldest go first, but errors only when there is nothing else.
const MAX_ENTRIES: usize = 100;
/// Longest text of an entry, in characters.
const MAX_TEXT: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Info,
    /// The widget's page has loaded.
    Start,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    level: Level,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Clone)]
pub struct Entry {
    at: DateTime<Local>,
    pub level: Level,
    text: String,
    /// How many times in a row it came.
    count: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Log {
    pub entries: VecDeque<Entry>,
    /// Entries pushed out by newer ones.
    dropped: usize,
}

impl Log {
    fn add(&mut self, at: DateTime<Local>, level: Level, text: &str) {
        let mut kept: String = text.chars().take(MAX_TEXT).collect();
        if kept.len() < text.len() {
            kept.push('…');
        }
        if let Some(last) = self.entries.back_mut().filter(|last| last.level == level && last.text == kept) {
            last.count = last.count.saturating_add(1);
            last.at = at;
            return;
        }
        self.entries.push_back(Entry { at, level, text: kept, count: 1 });
        if self.entries.len() > MAX_ENTRIES {
            let expendable = |level: Level| self.entries.iter().position(|entry| entry.level == level);
            let index = expendable(Level::Info).or_else(|| expendable(Level::Warn)).unwrap_or(0);
            self.entries.remove(index);
            self.dropped += 1;
        }
    }

    pub fn started(&self) -> bool {
        self.entries.iter().any(|entry| entry.level == Level::Start)
    }

    /// The entries as lines of text, oldest first.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        if self.dropped > 0 {
            lines.push(format!("({} older messages were left out)", self.dropped));
        }
        for entry in &self.entries {
            let level = match entry.level {
                Level::Error => "error",
                Level::Warn => "warn",
                Level::Info | Level::Start => "info",
            };
            let times = if entry.count > 1 { format!(" (×{})", entry.count) } else { String::new() };
            lines.push(format!("{} {level}: {}{times}", entry.at.format("%H:%M:%S"), entry.text));
        }
        lines.join("\n")
    }
}

/// The logs by widget id.
#[derive(Default)]
pub struct Logs(Mutex<BTreeMap<String, Log>>);

fn add<R: Runtime>(app: &AppHandle<R>, id: &str, level: Level, text: &str) {
    if crate::widgets::lookup(app, id).is_some_and(|widget| widget.local) {
        app.state::<Logs>().0.lock().unwrap().entry(id.to_string()).or_default().add(Local::now(), level, text);
    }
}

pub fn read<R: Runtime>(app: &AppHandle<R>, id: &str) -> Log {
    app.state::<Logs>().0.lock().unwrap().get(id).cloned().unwrap_or_default()
}

/// Starts the widget's log over, before a new version of it comes in.
pub fn clear<R: Runtime>(app: &AppHandle<R>, id: &str) {
    app.state::<Logs>().0.lock().unwrap().remove(id);
}

/// A widget's page asked for a file that is not there; `path` is `/<id>/<file>`.
pub fn missing_file<R: Runtime>(app: &AppHandle<R>, path: &str) {
    if let Some((id, file)) = path.trim_start_matches('/').split_once('/') {
        add(app, id, Level::Error, &format!("no such file in the widget's folder: {file}"));
    }
}

/// Messages of a widget that the island page passes on.
#[tauri::command]
pub fn widget_log(app: AppHandle, widget_id: String, messages: Vec<Message>) {
    for message in messages.iter().take(MAX_ENTRIES) {
        add(&app, &widget_id, message.level, &message.text);
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn keeps_the_latest_messages() {
        let at = Local.with_ymd_and_hms(2026, 12, 25, 9, 5, 7).unwrap();
        let mut log = Log::default();
        assert!(!log.started() && log.text().is_empty());
        log.add(at, Level::Start, "the page has loaded");
        for _ in 0..3 {
            log.add(at, Level::Error, "TypeError: x is null");
        }
        log.add(at, Level::Warn, &"я".repeat(MAX_TEXT + 5));
        assert!(log.started());
        let text = log.text();
        assert!(text.starts_with("09:05:07 info: the page has loaded\n09:05:07 error: TypeError: x is null (×3)\n"), "{text}");
        assert!(text.ends_with("я…"));

        for index in 0..MAX_ENTRIES {
            log.add(at, Level::Info, &index.to_string());
        }
        assert_eq!(log.entries.len(), MAX_ENTRIES);
        let text = log.text();
        assert!(text.starts_with("(3 older messages were left out)\n09:05:07 info: the page has loaded\n"), "{text}");
        assert!(text.contains("x is null") && !text.contains("info: 2\n") && text.contains("info: 3\n"), "{text}");
    }
}
