//! What agents say about their work: they are done, they need the user, or an error stopped
//! them. Lizun adds that it has something new for an agent (see `setup`). The island shows it with a look of the eyes (see lib/agents.svelte.ts).
//!
//! Agents do not have to think of it: hooks in their configuration call the tool `agent_notice`
//! at the end of a turn and when they wait for the user. While the user has the agent's own
//! window in front, there is nothing to tell them, and a notice is over once they go there.

use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::island::ISLAND_LABEL;
use crate::platform;

/// Tells the island which notices there are, and which one has just come.
const EVENT_NOTICES: &str = "agents://notices";
/// Most notices kept; each of an agent's sessions has one at most.
const MAX_NOTICES: usize = 20;
/// Longest folder name shown, in characters.
const MAX_FOLDER_NAME: usize = 40;
/// Session ids are compared, not shown; longer ones are cut.
const MAX_SESSION_ID: usize = 100;
/// In place of a session's id; agents' own ids have no spaces.
const NEWS_SESSION: &str = "news from Lizun";
/// How often it is checked whether the user went to the agent's window.
const LOOK_EVERY: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    /// The agent finished its turn.
    Done,
    /// The agent goes on only after the user answered or allowed something.
    Waiting,
    /// An error ended the agent's turn, such as a usage limit.
    Failed,
    /// Lizun has something for the agent that it has not set up yet. Agents cannot send this.
    News,
}

impl Event {
    /// From the tool's own names or from the names of the hooks in Claude Code and Codex, which
    /// can be passed on as they are.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "done" | "Stop" => Some(Self::Done),
            "waiting" | "Notification" | "PermissionRequest" => Some(Self::Waiting),
            "failed" | "StopFailure" => Some(Self::Failed),
            _ => None,
        }
    }

    /// Whether this is the name of a hook, so that the agent must have set one up.
    pub fn is_hook(name: &str) -> bool {
        Self::named(name).is_some() && name.starts_with(|c: char| c.is_ascii_uppercase())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    id: u64,
    /// The agent's name; empty when it did not say.
    agent: String,
    event: Event,
    /// Name of the folder the agent works in, or what is new for it; may be empty.
    detail: String,
    /// When it came, in milliseconds since the Unix epoch.
    at: u64,
}

/// What the island gets.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
    /// The notices the user has not seen yet, the latest first.
    notices: Vec<Notice>,
    /// The one that has just come. It is not among the others when the user sees the agent
    /// anyway.
    latest: Option<Notice>,
}

struct Entry {
    notice: Notice,
    session: String,
    /// The program the agent runs in, such as a terminal, by process id.
    program: Option<u32>,
}

#[derive(Default)]
struct Entries {
    last_id: u64,
    /// The latest first.
    list: Vec<Entry>,
    /// Whether a thread looks out for the user going to an agent's window.
    watched: bool,
}

#[derive(Default)]
pub struct Board(Mutex<Entries>);

impl Board {
    /// Adds a notice in place of the earlier one of the same session. With the agent's program
    /// in front it only counts as news.
    fn add(&self, mut notice: Notice, session: &str, program: Option<u32>, front: Option<u32>) -> News {
        let mut entries = self.0.lock().unwrap();
        entries.last_id += 1;
        notice.id = entries.last_id;
        entries.list.retain(|entry| entry.session != session || entry.notice.agent != notice.agent);
        if program.is_none() || program != front {
            let entry = Entry { notice: notice.clone(), session: session.to_string(), program };
            entries.list.insert(0, entry);
            entries.list.truncate(MAX_NOTICES);
        }
        News { latest: Some(notice), ..entries.news() }
    }

    /// Keeps the notices `keep` says yes to. Returns the rest of them if any went.
    fn retain(&self, keep: impl Fn(&Entry) -> bool) -> Option<News> {
        let mut entries = self.0.lock().unwrap();
        let before = entries.list.len();
        entries.list.retain(keep);
        (entries.list.len() != before).then(|| entries.news())
    }

    /// What the notice says and the program its agent runs in.
    fn find(&self, id: u64) -> Option<(Event, Option<u32>)> {
        let entries = self.0.lock().unwrap();
        entries.list.iter().find(|entry| entry.notice.id == id).map(|entry| (entry.notice.event, entry.program))
    }

    /// True when a thread has to be started to watch for the user going to an agent.
    fn start_watching(&self) -> bool {
        let mut entries = self.0.lock().unwrap();
        let start = !entries.watched && entries.has_programs();
        entries.watched |= start;
        start
    }

    /// Whether there is still something to watch for; if not, the thread ends.
    fn go_on_watching(&self) -> bool {
        let mut entries = self.0.lock().unwrap();
        entries.watched = entries.has_programs();
        entries.watched
    }
}

impl Entries {
    fn news(&self) -> News {
        News { notices: self.list.iter().map(|entry| entry.notice.clone()).collect(), latest: None }
    }

    fn has_programs(&self) -> bool {
        self.list.iter().any(|entry| entry.program.is_some())
    }
}

/// An agent says how it is getting on. `program` finds the program it runs in.
pub fn tell(app: &AppHandle, agent: &str, event: Event, folder: &str, session: &str, program: impl FnOnce() -> Option<u32>) {
    if !crate::preferences::current(app).agent_notices {
        return;
    }
    let notice = Notice { id: 0, agent: agent.to_string(), event, detail: folder_name(folder), at: now() };
    let session: String = session.chars().take(MAX_SESSION_ID).collect();
    let board = app.state::<Board>();
    publish(app, board.add(notice, &session, program(), platform::front_program()));

    if board.start_watching() {
        let watcher = app.clone();
        if let Err(err) = thread::Builder::new().name("lizun-notices".into()).spawn(move || watch(&watcher)) {
            log::warn!("could not start the thread that watches for agents' windows: {err}");
        }
    }
}

/// Lizun can do more for the user than the agent's configuration makes use of. The user sees
/// this also with the agent in front, which cannot know it.
pub fn tell_news(app: &AppHandle, agent: &str, what: String) {
    if crate::preferences::current(app).agent_notices {
        let notice = Notice { id: 0, agent: agent.to_string(), event: Event::News, detail: what, at: now() };
        publish(app, app.state::<Board>().add(notice, NEWS_SESSION, None, None));
    }
}

/// The agent has nothing new left to set up.
pub fn withdraw_news(app: &AppHandle, agent: &str) {
    if let Some(news) = app.state::<Board>().retain(|entry| entry.notice.event != Event::News || entry.notice.agent != agent) {
        publish(app, news);
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Takes notices back once the user has the agent in front of them.
fn watch(app: &AppHandle) {
    let board = app.state::<Board>();
    while board.go_on_watching() {
        thread::sleep(LOOK_EVERY);
        let Some(front) = platform::front_program() else { continue };
        if let Some(news) = board.retain(|entry| entry.program != Some(front)) {
            publish(app, news);
        }
    }
}

/// Takes all notices back, when the user turns them off.
pub fn clear(app: &AppHandle) {
    if let Some(news) = app.state::<Board>().retain(|_| false) {
        publish(app, news);
    }
}

fn publish(app: &AppHandle, news: News) {
    if let Err(err) = app.emit_to(ISLAND_LABEL, EVENT_NOTICES, news) {
        log::warn!("failed to pass an agent's notice to the island: {err}");
    }
}

/// The last part of a path, safe to show.
fn folder_name(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
    super::shown_name(&name, MAX_FOLDER_NAME)
}

#[tauri::command]
pub fn agents_notices(board: State<'_, Board>) -> News {
    board.0.lock().unwrap().news()
}

/// The user has seen these notices in the open island.
#[tauri::command]
pub fn agents_notices_seen(app: AppHandle, board: State<'_, Board>, ids: Vec<u64>) {
    if let Some(news) = board.retain(|entry| !ids.contains(&entry.notice.id)) {
        publish(&app, news);
    }
}

/// The user clicked a notice: brings the agent's window to the front, if it is known, or the
/// settings with what is new. Async, since a window cannot be created on the main thread.
#[tauri::command]
pub async fn agents_notice_open(app: AppHandle, id: u64) {
    let board = app.state::<Board>();
    match board.find(id) {
        Some((Event::News, _)) => {
            if let Err(err) = crate::settings::open(&app, Some("agents")) {
                log::warn!("could not open the settings: {err}");
            }
        }
        Some((_, Some(program))) if !platform::bring_to_front(program) => {
            log::info!("the window of the agent behind notice {id} is gone");
        }
        _ => {}
    }
    if let Some(news) = board.retain(|entry| entry.notice.id != id) {
        publish(&app, news);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERMINAL: Option<u32> = Some(7);
    const BROWSER: Option<u32> = Some(8);

    fn notice(agent: &str, event: Event) -> Notice {
        Notice { id: 0, agent: agent.into(), event, detail: "lizun".into(), at: 1 }
    }

    fn events(news: &News) -> Vec<(&str, Event)> {
        news.notices.iter().map(|notice| (notice.agent.as_str(), notice.event)).collect()
    }

    #[test]
    fn keeps_the_latest_notice_of_each_session() {
        let board = Board::default();
        board.add(notice("Claude Code", Event::Waiting), "a", TERMINAL, BROWSER);
        board.add(notice("Codex", Event::Done), "a", None, BROWSER);
        let news = board.add(notice("Claude Code", Event::Done), "a", TERMINAL, BROWSER);
        assert_eq!(events(&news), [("Claude Code", Event::Done), ("Codex", Event::Done)]);
        assert_eq!(news.latest.as_ref(), news.notices.first());
        let news = board.add(notice("Claude Code", Event::Failed), "b", TERMINAL, None);
        assert_eq!(news.notices.len(), 3);

        for session in 0..50 {
            board.add(notice("Codex", Event::Done), &session.to_string(), None, None);
        }
        assert_eq!(board.0.lock().unwrap().list.len(), MAX_NOTICES);
    }

    #[test]
    fn says_nothing_to_a_user_who_looks_at_the_agent() {
        let board = Board::default();
        board.add(notice("Codex", Event::Waiting), "a", TERMINAL, BROWSER);
        let news = board.add(notice("Codex", Event::Done), "a", TERMINAL, TERMINAL);
        assert!(news.notices.is_empty(), "the earlier one is over too");
        assert_eq!(news.latest.unwrap().event, Event::Done);
        // It is not known what is in front, or where the agent runs: better once too often.
        assert_eq!(board.add(notice("Codex", Event::Done), "a", None, None).notices.len(), 1);
    }

    #[test]
    fn watches_only_while_there_is_a_window_to_watch_for() {
        let board = Board::default();
        board.add(notice("Codex", Event::Done), "a", None, BROWSER);
        assert!(!board.start_watching());
        board.add(notice("Codex", Event::Done), "b", TERMINAL, BROWSER);
        assert!(board.start_watching());
        assert!(!board.start_watching(), "one thread is enough");

        assert_eq!(board.retain(|entry| entry.program != BROWSER), None);
        assert!(board.go_on_watching());
        assert_eq!(board.retain(|entry| entry.program != TERMINAL).unwrap().notices.len(), 1);
        assert!(!board.go_on_watching());
        board.add(notice("Codex", Event::Done), "b", TERMINAL, BROWSER);
        assert!(board.start_watching());
    }

    #[test]
    fn understands_the_names_of_hooks() {
        assert_eq!(Event::named("Stop"), Some(Event::Done));
        assert_eq!(Event::named("StopFailure"), Some(Event::Failed));
        assert_eq!(Event::named("Notification"), Some(Event::Waiting));
        assert_eq!(Event::named("PermissionRequest"), Some(Event::Waiting));
        for nothing in ["SessionEnd", "news", "News", ""] {
            assert_eq!(Event::named(nothing), None, "{nothing}");
        }
        assert!(Event::is_hook("Stop") && Event::is_hook("PermissionRequest"));
        assert!(!Event::is_hook("done") && !Event::is_hook("SessionEnd"));
    }

    #[test]
    fn shows_only_the_name_of_the_folder() {
        assert_eq!(folder_name("D:\\projects\\lizun"), "lizun");
        assert_eq!(folder_name("D:/projects/мой проект/"), "мой проект");
        assert_eq!(folder_name("D:\\a\u{202E}b\nc"), "abc");
        for nothing in ["", "D:\\", "${cwd}\\.."] {
            assert_eq!(folder_name(nothing), "", "{nothing}");
        }
        assert_eq!(folder_name(&"x".repeat(200)).len(), MAX_FOLDER_NAME);
    }
}
