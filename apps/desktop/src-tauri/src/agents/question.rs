//! Asking the user whether an agent may install a widget.
//!
//! The question is shown in the island. The agent's call waits for the answer for a while, but
//! not for as long as the question stays: clients give up on a call after about a minute, and
//! the user may be away. The agent then calls again and goes on waiting for the same question.

use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::island::ISLAND_LABEL;
use crate::widget_install::{self, PendingInstall, Staged};

/// Tells the island about a new question, or with `null` that there is none any more.
const EVENT_QUESTION: &str = "agents://question";
/// How long a call waits; Codex gives up on one after 60 seconds.
const WAIT: Duration = Duration::from_secs(50);
/// How long the question stays.
const OPEN_FOR: Duration = Duration::from_secs(10 * 60);
/// After a "no" the same widget is not asked about again for this long, so an agent that
/// keeps trying cannot keep opening the island.
const PAUSE_AFTER_NO: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Installed,
    Declined,
    Failed(String),
    /// Nobody answered while the question was open, or it was taken back.
    Unanswered,
    /// The question is still open.
    NotYet,
}

/// What the island shows.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    /// The agent's name; empty when it did not say.
    agent: String,
    #[serde(flatten)]
    install: PendingInstall,
}

/// The widget of an open question.
pub struct Waiting {
    staged: Staged,
    question: Question,
}

pub type Desk = OneQuestion<Waiting>;

struct Open<W> {
    token: u64,
    id: String,
    /// `None` while the user's "yes" is being carried out.
    widget: Option<W>,
}

struct Closed {
    token: u64,
    id: String,
    answer: Answer,
    at: Instant,
    /// Whether a call has passed the answer on to the agent.
    told: bool,
}

struct State<W> {
    open: Option<Open<W>>,
    last: Option<Closed>,
}

/// One question at a time, about a widget by its id.
pub struct OneQuestion<W> {
    state: Mutex<State<W>>,
    changed: Condvar,
}

impl<W> Default for OneQuestion<W> {
    fn default() -> Self {
        Self { state: Mutex::new(State { open: None, last: None }), changed: Condvar::new() }
    }
}

/// Why a question was not asked.
#[derive(Debug, PartialEq)]
enum NotAsked {
    /// The user is being asked about another widget, or this one is just being installed.
    Busy,
    /// The user answered while no call was waiting, or has just said no.
    Answered(Answer),
}

impl<W> OneQuestion<W> {
    /// Opens a question, or puts a newer version of the widget into the one that is open.
    /// Gives back the widget that is no longer needed: the older version, or the new one when
    /// the question was not asked.
    fn ask(&self, token: u64, id: &str, widget: W) -> (Result<(), NotAsked>, Option<W>) {
        let mut state = self.state.lock().unwrap();
        if let Some(last) = state.last.as_mut().filter(|last| last.id == id) {
            let news = !last.told && last.at.elapsed() < OPEN_FOR && last.answer != Answer::Unanswered;
            let just_declined = last.answer == Answer::Declined && last.at.elapsed() < PAUSE_AFTER_NO;
            if (news && last.answer != Answer::Installed) || just_declined {
                last.told = true;
                return (Err(NotAsked::Answered(last.answer.clone())), Some(widget));
            }
        }
        if state.open.as_ref().is_some_and(|open| open.id != id || open.widget.is_none()) {
            return (Err(NotAsked::Busy), Some(widget));
        }
        let older = state.open.replace(Open { token, id: id.to_string(), widget: Some(widget) });
        // A call that waits for the older version ends.
        self.changed.notify_all();
        (Ok(()), older.and_then(|open| open.widget))
    }

    /// Waits for the answer to the question, for at most `timeout`.
    fn wait(&self, token: u64, timeout: Duration) -> Answer {
        let state = self.state.lock().unwrap();
        let open = |state: &mut State<W>| state.open.as_ref().is_some_and(|open| open.token == token);
        let (mut state, _) = self.changed.wait_timeout_while(state, timeout, open).unwrap();
        match state.last.as_mut().filter(|last| last.token == token) {
            Some(last) => {
                last.told = true;
                last.answer.clone()
            }
            None => Answer::NotYet,
        }
    }

    /// Hands over the widget of the open question, to be installed; `close` has to follow.
    fn take(&self, token: u64) -> Option<W> {
        let mut state = self.state.lock().unwrap();
        state.open.as_mut().filter(|open| open.token == token)?.widget.take()
    }

    /// Ends the question with an answer. Gives back the widget if it is still there.
    fn close(&self, token: u64, answer: Answer) -> Option<W> {
        let mut state = self.state.lock().unwrap();
        let open = state.open.take_if(|open| open.token == token)?;
        state.last = Some(Closed { token, id: open.id, answer, at: Instant::now(), told: false });
        self.changed.notify_all();
        open.widget
    }

    /// The token of the open question, unless its answer is being carried out.
    fn open(&self) -> Option<u64> {
        let state = self.state.lock().unwrap();
        state.open.as_ref().filter(|open| open.widget.is_some()).map(|open| open.token)
    }
}

/// Asks the user whether `agent` may install the widget and waits for the answer. `Err` when
/// the user is being asked about another widget.
pub fn ask(app: &AppHandle, agent: &str, staged: Staged, install: PendingInstall) -> Result<Answer, ()> {
    let desk = app.state::<Desk>();
    let (token, id) = (install.token, install.manifest.id.clone());
    let widget = Waiting { staged, question: Question { agent: agent.to_string(), install } };
    let (asked, unneeded) = desk.ask(token, &id, widget);
    if let Some(unneeded) = unneeded {
        unneeded.staged.discard();
    }
    match asked {
        Ok(()) => {}
        Err(NotAsked::Busy) => return Err(()),
        Err(NotAsked::Answered(answer)) => return Ok(answer),
    }
    announce(app);

    let handle = app.clone();
    let expire = move || {
        if handle.state::<Desk>().wait_until_closed(token, OPEN_FOR) {
            return;
        }
        end(&handle, token, Answer::Unanswered);
    };
    if let Err(err) = thread::Builder::new().name("lizun-agent-question".into()).spawn(expire) {
        log::warn!("could not watch over an agent's question: {err}");
    }
    Ok(desk.wait(token, WAIT))
}

impl<W> OneQuestion<W> {
    /// Whether the question was closed or replaced within `timeout`. Unlike `wait`, it leaves
    /// the answer for the agent.
    fn wait_until_closed(&self, token: u64, timeout: Duration) -> bool {
        let state = self.state.lock().unwrap();
        let open = |state: &mut State<W>| state.open.as_ref().is_some_and(|open| open.token == token);
        !self.changed.wait_timeout_while(state, timeout, open).unwrap().1.timed_out()
    }
}

/// Takes the open question back, because the agents were turned off or locked out.
pub fn withdraw(app: &AppHandle) {
    if let Some(token) = app.state::<Desk>().open() {
        end(app, token, Answer::Unanswered);
    }
}

fn end(app: &AppHandle, token: u64, answer: Answer) {
    if let Some(widget) = app.state::<Desk>().close(token, answer) {
        widget.staged.discard();
    }
    announce(app);
}

fn announce(app: &AppHandle) {
    if let Err(err) = app.emit_to(ISLAND_LABEL, EVENT_QUESTION, current(app)) {
        log::warn!("failed to pass on an agent's question: {err}");
    }
}

fn current(app: &AppHandle) -> Option<Question> {
    let desk = app.state::<Desk>();
    let state = desk.state.lock().unwrap();
    state.open.as_ref().and_then(|open| open.widget.as_ref()).map(|widget| widget.question.clone())
}

#[tauri::command]
pub fn agents_question(app: AppHandle) -> Option<Question> {
    current(&app)
}

/// The user's answer to the question with this token.
#[tauri::command]
pub async fn agents_answer(app: AppHandle, token: u64, install: bool) -> Result<(), String> {
    if !install {
        end(&app, token, Answer::Declined);
        return Ok(());
    }
    let Some(widget) = app.state::<Desk>().take(token) else {
        return Err(crate::i18n::t("install.notWaiting"));
    };
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::widget_log::clear(&handle, &widget.question.install.manifest.id);
        widget_install::confirm(&handle, widget.staged)
    })
    .await
    .map_err(|err| err.to_string())
    .and_then(|installed| installed.map(|_| ()));
    let answer = match &result {
        Ok(()) => Answer::Installed,
        Err(err) => Answer::Failed(err.clone()),
    };
    end(&app, token, answer);
    result
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const SOON: Duration = Duration::from_millis(20);

    #[test]
    fn asks_about_one_widget_at_a_time() {
        let desk = OneQuestion::default();
        assert_eq!(desk.ask(1, "clock", "clock 1"), (Ok(()), None));
        assert_eq!(desk.ask(2, "timer", "timer 1"), (Err(NotAsked::Busy), Some("timer 1")));
        assert_eq!(desk.wait(1, SOON), Answer::NotYet);
        // The agent changed the widget and called again: the user is asked about the new one.
        assert_eq!(desk.ask(3, "clock", "clock 2"), (Ok(()), Some("clock 1")));
        assert_eq!(desk.wait(1, SOON), Answer::NotYet);
        assert_eq!(desk.take(1), None, "the older version cannot be agreed to any more");
        assert_eq!(desk.open(), Some(3));

        assert_eq!(desk.take(3), Some("clock 2"));
        assert_eq!(desk.open(), None);
        assert_eq!(desk.ask(4, "clock", "clock 3"), (Err(NotAsked::Busy), Some("clock 3")), "being installed");
        assert_eq!(desk.close(3, Answer::Installed), None);
        assert_eq!(desk.wait(3, SOON), Answer::Installed);
        assert_eq!(desk.ask(5, "timer", "timer 1"), (Ok(()), None));
    }

    #[test]
    fn wakes_the_waiting_call() {
        let desk = Arc::new(OneQuestion::default());
        let _ = desk.ask(1, "clock", ());
        let waiting = desk.clone();
        let call = thread::spawn(move || waiting.wait(1, Duration::from_secs(30)));
        thread::sleep(SOON);
        assert_eq!(desk.close(1, Answer::Declined), Some(()));
        assert_eq!(call.join().unwrap(), Answer::Declined);
        assert!(desk.wait_until_closed(1, SOON));
    }

    #[test]
    fn passes_on_an_answer_nobody_waited_for() {
        let desk = OneQuestion::default();
        let _ = desk.ask(1, "clock", 1);
        desk.close(1, Answer::Failed("disk full".into()));
        assert_eq!(desk.ask(2, "clock", 2), (Err(NotAsked::Answered(Answer::Failed("disk full".into()))), Some(2)));
        assert_eq!(desk.ask(3, "clock", 3), (Ok(()), None), "told once");

        // After a "no" the agent has to leave the user alone for a while.
        desk.close(3, Answer::Declined);
        for token in 4..6 {
            assert_eq!(desk.ask(token, "clock", 4).0, Err(NotAsked::Answered(Answer::Declined)));
        }
        assert_eq!(desk.ask(7, "timer", 5).0, Ok(()));
        // Nobody answered, so asking again is fine.
        desk.close(7, Answer::Unanswered);
        assert_eq!(desk.ask(8, "timer", 6).0, Ok(()));
    }
}
