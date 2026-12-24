//! Updates Lizun in the background. A new version announced in `latest.json` on the website is
//! downloaded as soon as it is found and installed once the user has left the computer alone
//! for a while: the setup program runs without a window and starts Lizun again, so the island
//! is gone for a few seconds while nobody is looking. `autoUpdate` in the preferences turns
//! this off, including the checks. Settings > About shows how it stands and lets the user look
//! for a new version and install it right away, whatever the preference.
//!
//! Only copies installed by the setup program update themselves. The MSI is for managed
//! installs, where updates are the administrator's business, and the portable copy and
//! development builds have no setup program to run.

use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Sent to every window with a [`Status`] whenever it changes.
pub const EVENT_CHANGED: &str = "updater://changed";

/// The first check waits until the computer has settled after signing in.
const FIRST_CHECK: Duration = Duration::from_secs(2 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// A check that failed, offline for example, is tried again sooner.
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);
/// A downloaded update is installed once the mouse and keyboard have been left alone this long.
const IDLE_BEFORE_INSTALL: Duration = Duration::from_secs(5 * 60);
const TICK: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Stage {
    /// Nothing going on; `checked_at` and `error` tell how the last check went.
    #[default]
    Idle,
    Checking,
    Downloading,
    /// Downloaded and waiting for the computer to be idle or for the user.
    Ready,
    Installing,
}

/// How the updates stand, for the settings window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// False for copies that do not update themselves.
    supported: bool,
    stage: Stage,
    /// The newer version, once one is found.
    version: Option<String>,
    /// How much of it is downloaded, in percent, when the server says how large it is.
    percent: Option<u8>,
    /// When the last check that went through ended, in milliseconds since the Unix epoch.
    checked_at: Option<i64>,
    error: Option<String>,
}

enum Request {
    Check,
    Install,
}

pub struct Updater {
    status: Mutex<Status>,
    requests: Sender<Request>,
}

pub fn start(app: &AppHandle) {
    let (requests, received) = mpsc::channel();
    let supported = installed_by_setup();
    app.manage(Updater { status: Mutex::new(Status { supported, ..Status::default() }), requests });
    if !supported {
        log::info!("automatic updates are off: this copy was not installed by the setup program");
        return;
    }
    let app = app.clone();
    let started = std::thread::Builder::new().name("updater".into()).spawn(move || run(&app, &received));
    if let Err(err) = started {
        log::warn!("could not start the updater: {err}");
    }
}

/// The NSIS setup program leaves its uninstaller next to the program; the MSI and the portable
/// zip do not.
fn installed_by_setup() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("uninstall.exe").is_file()))
        .unwrap_or(false)
}

#[tauri::command]
pub fn update_status(updater: State<'_, Updater>) -> Status {
    updater.status.lock().unwrap().clone()
}

/// Looks for a new version now; the outcome comes through `updater://changed`.
#[tauri::command]
pub fn update_check(updater: State<'_, Updater>) {
    let _ = updater.requests.send(Request::Check);
}

/// Installs the downloaded version now, which starts Lizun again.
#[tauri::command]
pub fn update_install(updater: State<'_, Updater>) {
    let _ = updater.requests.send(Request::Install);
}

fn set_status(app: &AppHandle, change: impl FnOnce(&mut Status)) {
    let updater = app.state::<Updater>();
    let mut status = updater.status.lock().unwrap();
    let previous = status.clone();
    change(&mut status);
    if *status != previous
        && let Err(err) = app.emit(EVENT_CHANGED, &*status)
    {
        log::warn!("failed to announce the update status: {err}");
    }
}

fn run(app: &AppHandle, requests: &Receiver<Request>) {
    let mut next_check = Instant::now() + FIRST_CHECK;
    let mut downloaded: Option<(Update, Vec<u8>)> = None;
    loop {
        let request = match requests.recv_timeout(TICK) {
            Ok(request) => Some(request),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let automatic = crate::preferences::current(app).auto_update;
        if let Some((update, bytes)) = &downloaded {
            let idle = || crate::platform::idle_time().is_some_and(|idle| idle >= IDLE_BEFORE_INSTALL);
            if matches!(request, Some(Request::Install)) || (automatic && idle()) {
                log::info!("installing Lizun {}", update.version);
                set_status(app, |status| status.stage = Stage::Installing);
                // Runs the setup program and ends this process; it only returns on failure.
                if let Err(err) = update.install(bytes) {
                    log::warn!("could not install Lizun {}: {err}", update.version);
                    set_status(app, |status| {
                        *status = Status { supported: true, error: Some(err.to_string()), ..Status::default() }
                    });
                    downloaded = None;
                    next_check = Instant::now() + RETRY_AFTER;
                }
            }
            continue;
        }
        if !matches!(request, Some(Request::Check)) && !(automatic && Instant::now() >= next_check) {
            continue;
        }
        set_status(app, |status| (status.stage, status.error) = (Stage::Checking, None));
        let found = tauri::async_runtime::block_on(fetch(app));
        // Clicks made during the check asked for what it just did.
        while requests.try_recv().is_ok() {}
        let now = chrono::Utc::now().timestamp_millis();
        match found {
            Ok(update) => {
                set_status(app, |status| {
                    status.stage = if update.is_some() { Stage::Ready } else { Stage::Idle };
                    status.checked_at = Some(now);
                });
                downloaded = update;
                next_check = Instant::now() + CHECK_EVERY;
            }
            Err(err) => {
                log::warn!("could not check for updates: {err}");
                set_status(app, |status| {
                    let checked_at = status.checked_at;
                    *status = Status { supported: true, checked_at, error: Some(err.to_string()), ..Status::default() };
                });
                next_check = Instant::now() + RETRY_AFTER;
            }
        }
    }
}

/// Downloads the newer version, if there is one. The signature is checked on download.
async fn fetch(app: &AppHandle) -> tauri_plugin_updater::Result<Option<(Update, Vec<u8>)>> {
    let closing = app.clone();
    let updater = app
        .updater_builder()
        // In place of the plugin's own hook, which skips the RunEvent::Exit handler in lib.rs.
        .on_before_exit(move || {
            crate::widget_apps::close_background(&closing);
            closing.cleanup_before_exit();
        })
        .build()?;
    let Some(update) = updater.check().await? else {
        log::info!("Lizun is up to date");
        return Ok(None);
    };
    log::info!("downloading Lizun {}", update.version);
    set_status(app, |status| (status.stage, status.version) = (Stage::Downloading, Some(update.version.clone())));
    let mut received = 0u64;
    let on_chunk = |chunk: usize, total: Option<u64>| {
        received += chunk as u64;
        let percent = total.filter(|total| *total > 0).map(|total| (received * 100 / total).min(100) as u8);
        set_status(app, |status| status.percent = percent);
    };
    let bytes = update.download(on_chunk, || {}).await?;
    log::info!("Lizun {} is downloaded and waits for the computer to be idle", update.version);
    Ok(Some((update, bytes)))
}
