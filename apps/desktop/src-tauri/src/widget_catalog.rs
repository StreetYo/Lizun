//! The widget library: the widgets listed in `site/widgets/catalog.json`, which the settings
//! window offers to install and which update by themselves (see ADR 0013).
//!
//! The list is downloaded from the website, so new widgets and versions show up without a new
//! Lizun; the copy built into the program stands in for it until then and while offline. An
//! entry names a commit of the widget's repository and carries its manifest. Lizun installs that
//! very commit and only if its manifest is the listed one, so the access the user sees in the
//! library is what the widget gets.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::i18n::{t, tf};
use crate::widget_settings::SettingSpec;
use crate::widgets::{self, WidgetManifest};

const SITE: &str = "https://streetyo.github.io/Lizun/";
/// Debug builds take the website from the address in this variable, to try a list before it is
/// published: `http://127.0.0.1:8000/` while `site/` is served there.
const SITE_VARIABLE: &str = "LIZUN_SITE";
const PATH: &str = "widgets/catalog.json";
const BUILT_IN: &str = include_str!("../../../../site/widgets/catalog.json");
/// Sent to every window after the list changed or a widget updated by itself.
pub const EVENT_CHANGED: &str = "widget-catalog://changed";
const MAX_CATALOG_BYTES: u64 = 4 * 1024 * 1024;
/// The layout of the file this version reads; a list in another one is left alone.
const FORMAT: u64 = 1;

/// The list is downloaded again when the library is opened, but not more often than this.
const FRESH_FOR: Duration = Duration::from_secs(5 * 60);
/// Updates are looked for shortly after the start and then a few times a day, like Lizun's own.
const FIRST_CHECK: Duration = Duration::from_secs(3 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);
/// An update starts the widget over, so it waits until nobody is at the computer.
const IDLE_BEFORE_UPDATE: Duration = Duration::from_secs(5 * 60);
const TICK: Duration = Duration::from_secs(30);

/// A widget in the library.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `<owner>/<repo>` on GitHub.
    repository: String,
    /// The widget's folder in the repository, when it is not at the root.
    #[serde(default)]
    folder: Option<String>,
    commit: String,
    /// Picture of the widget, a path on the website.
    #[serde(default)]
    picture: Option<String>,
    pub manifest: WidgetManifest,
}

impl Entry {
    /// The GitHub link that installs the listed commit.
    pub fn link(&self) -> String {
        let folder = self.folder.as_ref().map(|folder| format!("/{folder}")).unwrap_or_default();
        format!("https://github.com/{}/tree/{}{folder}", self.repository, self.commit)
    }

    /// The source `widget_install` records for widgets from this repository.
    fn source(&self) -> String {
        format!("github.com/{}", self.repository).to_ascii_lowercase()
    }

    /// Whether a downloaded widget is the listed one.
    pub fn lists(&self, manifest: &WidgetManifest) -> bool {
        matches!((serde_json::to_value(&self.manifest), serde_json::to_value(manifest)), (Ok(a), Ok(b)) if a == b)
    }

    fn check(&self) -> Result<(), String> {
        let plain = |text: &str| {
            !matches!(text, "" | "." | "..") && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        };
        let repository_ok = self.repository.split_once('/').is_some_and(|(owner, repo)| plain(owner) && plain(repo));
        let folder_ok = self.folder.as_ref().is_none_or(|folder| folder.split('/').all(plain));
        let picture_ok = self.picture.as_ref().is_none_or(|picture| picture.split('/').all(plain));
        let commit_ok = self.commit.len() == 40 && self.commit.chars().all(|c| c.is_ascii_hexdigit());
        if !(repository_ok && folder_ok && picture_ok && commit_ok) {
            return Err("invalid repository, folder, commit or picture".into());
        }
        widgets::validate(&self.manifest)
    }
}

/// Reads the list. A widget this version cannot read, such as one with a permission added
/// later, is left out.
fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let file: Value = serde_json::from_str(text).map_err(|err| err.to_string())?;
    if file["format"].as_u64() != Some(FORMAT) {
        return Err("the list is in a format this version does not know".into());
    }
    let widgets = file["widgets"].as_array().ok_or("the list has no widgets")?;
    let mut ids = HashSet::new();
    Ok(widgets
        .iter()
        .filter_map(|widget| {
            let entry = Entry::deserialize(widget).map_err(|err| err.to_string());
            match entry.and_then(|entry| entry.check().map(|()| entry)) {
                Ok(entry) => ids.insert(entry.manifest.id.clone()).then_some(entry),
                Err(err) => {
                    log::warn!("leaving {} out of the library: {err}", widget["repository"]);
                    None
                }
            }
        })
        .collect())
}

fn site() -> String {
    let local = cfg!(debug_assertions).then(|| std::env::var(SITE_VARIABLE).ok()).flatten();
    local.unwrap_or_else(|| SITE.into())
}

struct Catalog {
    entries: Mutex<Vec<Entry>>,
    downloaded: Mutex<Option<Instant>>,
}

pub fn start(app: &AppHandle) {
    let entries = parse(BUILT_IN).unwrap_or_else(|err| {
        log::error!("the built-in widget list is broken: {err}");
        Vec::new()
    });
    app.manage(Catalog { entries: Mutex::new(entries), downloaded: Mutex::default() });
    let app = app.clone();
    if let Err(err) = std::thread::Builder::new().name("widget-updates".into()).spawn(move || run(&app)) {
        log::warn!("could not start the widget updates: {err}");
    }
}

/// The library's entry for a widget.
pub fn find(app: &AppHandle, id: &str) -> Option<Entry> {
    app.state::<Catalog>().entries.lock().unwrap().iter().find(|entry| entry.manifest.id == id).cloned()
}

fn download(app: &AppHandle) -> Result<(), String> {
    let agent = crate::http::agent(Duration::from_secs(30));
    let text = agent
        .get(format!("{}{PATH}", site()))
        .call()
        .and_then(|mut response| response.body_mut().with_config().limit(MAX_CATALOG_BYTES).read_to_string())
        .map_err(|err| err.to_string())?;
    let entries = parse(&text)?;
    let catalog = app.state::<Catalog>();
    *catalog.entries.lock().unwrap() = entries;
    *catalog.downloaded.lock().unwrap() = Some(Instant::now());
    Ok(())
}

fn announce(app: &AppHandle) {
    if let Err(err) = app.emit(EVENT_CHANGED, ()) {
        log::warn!("failed to announce the widget library: {err}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum State {
    Available,
    Installed,
    /// Installed, and the library has a newer version.
    Update,
    /// The id belongs to a widget that came with Lizun or from the repository.
    Taken,
}

/// A widget of the library as the settings window shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryWidget {
    manifest: WidgetManifest,
    /// `<owner>/<repo>` on GitHub.
    repository: String,
    picture: Option<String>,
    state: State,
    /// The newer version wants access the installed one does not have, so it waits for the user.
    asks_for_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    widgets: Vec<LibraryWidget>,
    /// Why the list could not be downloaded; the widgets are then the ones known before.
    error: Option<String>,
}

/// The library, downloaded anew when `refresh` is set and the last download is not recent.
#[tauri::command]
pub async fn widget_library(app: AppHandle, refresh: bool) -> Library {
    let recent = app.state::<Catalog>().downloaded.lock().unwrap().is_some_and(|at| at.elapsed() < FRESH_FOR);
    let mut error = None;
    if refresh && !recent {
        let handle = app.clone();
        let downloaded = tauri::async_runtime::spawn_blocking(move || download(&handle)).await;
        if let Err(err) = downloaded.map_err(|err| err.to_string()).and_then(|result| result) {
            log::warn!("could not download the widget library: {err}");
            error = Some(tf("library.offline", &[("error", &err)]));
        }
    }
    let entries = app.state::<Catalog>().entries.lock().unwrap().clone();
    let widgets = entries
        .into_iter()
        .map(|entry| {
            let installed = widgets::lookup(&app, &entry.manifest.id);
            let state = match &installed {
                None => State::Available,
                Some(widget) if widget.source != "user" => State::Taken,
                Some(widget) if is_newer(&entry.manifest.version, &widget.manifest.version) => State::Update,
                Some(_) => State::Installed,
            };
            LibraryWidget {
                picture: entry.picture.map(|picture| format!("{}{picture}", site())),
                repository: entry.repository,
                state,
                asks_for_more: installed.is_some_and(|widget| asks_for_more(&widget.manifest, &entry.manifest)),
                manifest: entry.manifest,
            }
        })
        .collect();
    Library { widgets, error }
}

/// Opens a library widget's repository in the browser.
#[tauri::command]
pub fn widget_library_open(app: AppHandle, id: String) -> Result<(), String> {
    let entry = find(&app, &id).ok_or_else(|| t("install.notInLibrary"))?;
    crate::platform::open_url(&format!("https://github.com/{}", entry.repository))
}

/// Looks for new versions of the installed widgets and installs them while the computer is
/// idle. The `autoUpdate` preference turns it off together with Lizun's own updates.
fn run(app: &AppHandle) {
    let mut next_check = Instant::now() + FIRST_CHECK;
    // Commits that could not be installed; they are tried again after the next check.
    let mut failed: HashSet<String> = HashSet::new();
    loop {
        std::thread::sleep(TICK);
        if !crate::preferences::current(app).auto_update {
            continue;
        }
        if Instant::now() >= next_check {
            failed.clear();
            next_check = Instant::now()
                + match download(app) {
                    Ok(()) => {
                        announce(app);
                        CHECK_EVERY
                    }
                    Err(err) => {
                        log::warn!("could not check for widget updates: {err}");
                        RETRY_AFTER
                    }
                };
        }
        // Only a downloaded list: the built-in one can be older than what was there before.
        if app.state::<Catalog>().downloaded.lock().unwrap().is_none()
            || crate::platform::idle_time().is_none_or(|idle| idle < IDLE_BEFORE_UPDATE)
        {
            continue;
        }
        for entry in updates(app) {
            if failed.contains(&entry.commit) {
                continue;
            }
            let (id, version) = (&entry.manifest.id, &entry.manifest.version);
            match crate::widget_install::install_update(app, &entry) {
                Ok(()) => {
                    log::info!("updated the widget {id} to {version}");
                    announce(app);
                }
                Err(err) => {
                    log::warn!("could not update the widget {id} to {version}: {err}");
                    failed.insert(entry.commit.clone());
                }
            }
        }
    }
}

/// The newer versions that may be installed without asking: the widget came from the listed
/// repository, and the new version gets no more access than the user agreed to.
fn updates(app: &AppHandle) -> Vec<Entry> {
    let entries = app.state::<Catalog>().entries.lock().unwrap().clone();
    entries
        .into_iter()
        .filter(|entry| {
            widgets::lookup(app, &entry.manifest.id).is_some_and(|widget| {
                widget.source == "user"
                    && is_newer(&entry.manifest.version, &widget.manifest.version)
                    && !asks_for_more(&widget.manifest, &entry.manifest)
                    && crate::widget_install::source_of(app, &entry.manifest.id).as_deref() == Some(&*entry.source())
            })
        })
        .collect()
}

/// Whether `next` gets anything `current` does not: a permission, a site, a program or an
/// address typed into its settings.
pub fn asks_for_more(current: &WidgetManifest, next: &WidgetManifest) -> bool {
    let takes_address = |manifest: &WidgetManifest| manifest.settings.iter().any(|s| matches!(s, SettingSpec::Url { .. }));
    next.permissions.iter().any(|permission| !current.permissions.contains(permission))
        || next.network.iter().any(|origin| !current.network.contains(origin))
        || next.apps.iter().any(|app| !current.apps.contains(app))
        || takes_address(next) && !takes_address(current)
}

/// Compares versions such as `1.10.0` number by number; `1.1.0-beta` comes before `1.1.0`.
fn is_newer(version: &str, than: &str) -> bool {
    fn read(version: &str) -> (Vec<u64>, Option<&str>) {
        let version = version.split('+').next().unwrap_or_default().trim_start_matches('v');
        let (numbers, stage) = version.split_once('-').map_or((version, None), |(numbers, stage)| (numbers, Some(stage)));
        let mut numbers: Vec<u64> = numbers.split('.').map(|number| number.parse().unwrap_or(0)).collect();
        while numbers.last() == Some(&0) {
            numbers.pop();
        }
        (numbers, stage)
    }
    let ((numbers, stage), (other_numbers, other_stage)) = (read(version), read(than));
    let by_stage = || match (stage, other_stage) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(stage), Some(other)) => stage.cmp(other),
    };
    numbers.cmp(&other_numbers).then_with(by_stage).is_gt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_list_is_valid() {
        let listed = serde_json::from_str::<Value>(BUILT_IN).unwrap()["widgets"].as_array().unwrap().len();
        let entries = parse(BUILT_IN).unwrap();
        assert_eq!(entries.len(), listed, "every widget of the list should be readable");
        // The page for people lists the same widgets.
        let page = std::fs::read_to_string(widgets::repo_path("docs/widget-catalog.md")).unwrap();
        for entry in &entries {
            assert!(page.contains(&format!("https://github.com/{})", entry.repository)), "{} is missing", entry.repository);
        }
    }

    fn entry(edit: impl Fn(&mut Value)) -> Vec<Entry> {
        let mut widget = serde_json::json!({
            "repository": "Someone/clock",
            "commit": "0123456789abcdef0123456789abcdef01234567",
            "manifest": { "id": "com.example.clock", "name": "Clock", "version": "1.0.0" }
        });
        edit(&mut widget);
        parse(&serde_json::json!({ "format": 1, "widgets": [widget] }).to_string()).unwrap()
    }

    #[test]
    fn reads_entries_and_leaves_out_bad_ones() {
        let clock = &entry(|_| {})[0];
        assert_eq!(clock.link(), "https://github.com/Someone/clock/tree/0123456789abcdef0123456789abcdef01234567");
        assert_eq!(clock.source(), "github.com/someone/clock");
        let folder = &entry(|widget| widget["folder"] = "widgets/clock".into())[0];
        assert!(folder.link().ends_with("01234567/widgets/clock"));

        let bad: [&dyn Fn(&mut Value); 7] = [
            &|widget| widget["commit"] = "main".into(),
            &|widget| widget["repository"] = "clock".into(),
            &|widget| widget["repository"] = "someone/clock/tree".into(),
            &|widget| widget["repository"] = "../clock".into(),
            &|widget| widget["folder"] = "../other".into(),
            &|widget| widget["picture"] = "https://example.com/x.jpg".into(),
            &|widget| widget["manifest"]["permissions"] = serde_json::json!(["something:new"]),
        ];
        for (index, edit) in bad.iter().enumerate() {
            assert!(entry(edit).is_empty(), "case {index} should be left out");
        }
        assert!(parse(r#"{"format":2,"widgets":[]}"#).is_err());
        assert!(parse("<html>").is_err());
    }

    #[test]
    fn installs_only_what_is_listed() {
        let clock = &entry(|_| {})[0];
        assert!(clock.lists(&clock.manifest));
        let mut other = clock.manifest.clone();
        other.network.push("https://example.com".into());
        assert!(!clock.lists(&other));
    }

    #[test]
    fn notices_when_an_update_wants_more_access() {
        let plain = entry(|_| {})[0].manifest.clone();
        let with = |key: &str, value: Value| entry(|widget| widget["manifest"][key] = value.clone())[0].manifest.clone();
        let app = |path: &str| serde_json::json!([{ "id": "anki", "name": "Anki", "paths": [path] }]);
        let address = serde_json::json!([{ "key": "server", "type": "url", "label": "Server" }]);
        let storage = with("permissions", serde_json::json!(["storage"]));
        let anki = with("apps", app("%LOCALAPPDATA%\\Anki\\anki.exe"));

        assert!(!asks_for_more(&plain, &plain));
        assert!(asks_for_more(&plain, &storage));
        assert!(!asks_for_more(&storage, &plain), "less access needs no question");
        assert!(asks_for_more(&plain, &with("network", serde_json::json!(["https://example.com"]))));
        assert!(asks_for_more(&plain, &with("settings", address)));
        assert!(asks_for_more(&plain, &anki));
        assert!(!asks_for_more(&anki, &anki));
        assert!(asks_for_more(&anki, &with("apps", app("%LOCALAPPDATA%\\Other\\anki.exe"))));
    }

    #[test]
    fn compares_versions() {
        for (newer, older) in
            [("1.0.1", "1.0.0"), ("1.10.0", "1.9.3"), ("2", "1.9"), ("1.1", "1.0.9"), ("1.1.0", "1.1.0-beta"), ("1.1-beta", "1.0")]
        {
            assert!(is_newer(newer, older), "{newer} > {older}");
            assert!(!is_newer(older, newer), "{older} < {newer}");
        }
        assert!(!is_newer("1.0", "1.0.0") && !is_newer("1.0.0", "1.0") && !is_newer("1.0.0+2", "1.0.0"));
    }
}
