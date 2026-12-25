//! What agents have to set up on their side, and which agent has done it (see ADR 0016).
//!
//! An agent's tools and the guide come from the running Lizun, so an update reaches them by
//! itself. What sits in the agent's own configuration, such as hooks, stays the way the prompt
//! from the settings once made it. So Lizun keeps for every agent what it has, and tells the
//! agent and the user when a new version offers more. The tool `agent_setup` hands out the
//! steps, which are always those of the running version.
//!
//! To add something: put it into `FEATURES`, with its name and steps in the locales, and let
//! the prompt include the steps (`agents_copy_prompt`). If the steps of something change so that
//! agents have to do them again, give it a new id.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::i18n::t;
use crate::preferences::Preferences;

const FILE_NAME: &str = "agents.json";
/// Agents kept; the client says its name, so there is a limit.
const MAX_AGENTS: usize = 32;

/// Something that works only when the agent's own configuration has a part in it.
#[derive(Debug)]
pub struct Feature {
    /// Never changes: it is in the address agents have in their configuration.
    pub id: &'static str,
    /// Keys of its name and of the steps for the agent.
    name: &'static str,
    steps: &'static str,
    /// Whether the user wants it.
    wanted: fn(&Preferences) -> bool,
}

pub const NOTICES: &str = "notices";

const FEATURES: &[Feature] = &[Feature {
    id: NOTICES,
    name: "agents.features.notices",
    steps: "agents.promptNotices",
    wanted: |preferences| preferences.agent_notices,
}];

impl Feature {
    pub fn name(&self) -> String {
        t(self.name)
    }

    pub fn steps(&self) -> String {
        t(self.steps)
    }
}

/// What the user wants agents to have.
pub fn wanted(preferences: &Preferences) -> Vec<&'static Feature> {
    FEATURES.iter().filter(|feature| (feature.wanted)(preferences)).collect()
}

/// Names of the features for the user and the agent, separated by commas.
pub fn names(features: &[&Feature]) -> String {
    features.iter().map(|feature| feature.name()).collect::<Vec<_>>().join(", ")
}

/// The part of the server's address that says what the configuration it is in has.
pub fn query(features: &[&Feature]) -> String {
    let ids: Vec<&str> = features.iter().map(|feature| feature.id).collect();
    if ids.is_empty() { String::new() } else { format!("?has={}", ids.join(",")) }
}

/// Reads what `query` wrote.
pub fn from_query(query: &str) -> Vec<&str> {
    let has = query.split('&').find_map(|part| part.strip_prefix("has="));
    has.map(|ids| ids.split(',').collect()).unwrap_or_default()
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Set up, or turned down by the user.
    settled: BTreeSet<String>,
    /// The user has been told in the island that there is more.
    told: BTreeSet<String>,
}

/// The agents Lizun has met, by name, with what each has. Kept in a file, since agents do not
/// say it again.
pub struct Book {
    agents: Mutex<BTreeMap<String, Known>>,
    file: Option<PathBuf>,
}

impl Book {
    pub fn open(dir: Option<&Path>) -> Self {
        let file = dir.map(|dir| dir.join(FILE_NAME));
        let text = file.as_ref().and_then(|file| fs::read_to_string(file).ok());
        let agents = text.and_then(|text| {
            serde_json::from_str(&text).inspect_err(|err| log::warn!("cannot read {FILE_NAME}: {err}")).ok()
        });
        Self { agents: Mutex::new(agents.unwrap_or_default()), file }
    }

    /// An agent made itself known, with what its configuration says it has. An agent without a
    /// name cannot be told apart from others and is left alone.
    pub fn meet(&self, agent: &str, has: &[&str]) -> bool {
        !agent.is_empty() && self.change(agent, |known| add(&mut known.settled, has))
    }

    /// The agent has set these up, or the user does not want them. True when that is news.
    pub fn settle(&self, agent: &str, ids: &[&str]) -> bool {
        !agent.is_empty() && self.change(agent, |known| add(&mut known.settled, ids))
    }

    /// What the user wants and the agent does not have.
    pub fn missing(&self, agent: &str, preferences: &Preferences) -> Vec<&'static Feature> {
        let agents = self.agents.lock().unwrap();
        let Some(known) = agents.get(agent) else { return Vec::new() };
        wanted(preferences).into_iter().filter(|feature| !known.settled.contains(feature.id)).collect()
    }

    /// Whether the user still has to be told that these are missing; only the first time is.
    pub fn tell_once(&self, agent: &str, features: &[&Feature]) -> bool {
        let ids: Vec<&str> = features.iter().map(|feature| feature.id).collect();
        !ids.is_empty() && self.change(agent, |known| add(&mut known.told, &ids))
    }

    pub fn agents(&self) -> Vec<String> {
        self.agents.lock().unwrap().keys().cloned().collect()
    }

    /// Forgets all agents, when a new key locks them out.
    pub fn clear(&self) {
        let mut agents = self.agents.lock().unwrap();
        agents.clear();
        self.save(&agents);
    }

    /// Changes what is known about an agent and saves it if that made a difference.
    fn change(&self, agent: &str, change: impl FnOnce(&mut Known) -> bool) -> bool {
        let mut agents = self.agents.lock().unwrap();
        let is_new = !agents.contains_key(agent);
        if is_new && agents.len() >= MAX_AGENTS {
            return false;
        }
        let changed = change(agents.entry(agent.to_string()).or_default()) || is_new;
        if changed {
            self.save(&agents);
        }
        changed
    }

    fn save(&self, agents: &BTreeMap<String, Known>) {
        let Some(file) = &self.file else { return };
        let text = serde_json::to_string_pretty(agents).unwrap_or_default();
        if let Err(err) = fs::write(file, text) {
            log::warn!("cannot save {FILE_NAME}: {err}");
        }
    }
}

/// Adds the ids Lizun knows; true when one of them was not there yet.
fn add(set: &mut BTreeSet<String>, ids: &[&str]) -> bool {
    let before = set.len();
    set.extend(FEATURES.iter().filter(|feature| ids.contains(&feature.id)).map(|feature| feature.id.to_string()));
    set.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(features: Vec<&Feature>) -> Vec<&str> {
        features.into_iter().map(|feature| feature.id).collect()
    }

    #[test]
    fn knows_what_each_agent_lacks() {
        let (book, all) = (Book::open(None), Preferences::default());
        assert!(book.missing("Codex", &all).is_empty(), "nobody knows this agent");

        assert!(book.meet("Claude Code", &[]), "connected by an older Lizun");
        assert!(book.meet("Codex", &from_query("has=notices")));
        assert_eq!(ids(book.missing("Claude Code", &all)), [NOTICES]);
        assert!(book.missing("Codex", &all).is_empty());

        let quiet = Preferences { agent_notices: false, ..Default::default() };
        assert!(book.missing("Claude Code", &quiet).is_empty(), "the user does not want it");

        assert!(!book.settle("Claude Code", &["something else"]));
        assert!(book.settle("Claude Code", &[NOTICES]));
        assert!(!book.meet("Claude Code", &[]), "an address without it does not take it back");
        assert!(book.missing("Claude Code", &all).is_empty());
    }

    #[test]
    fn tells_the_user_once() {
        let (book, all) = (Book::open(None), Preferences::default());
        book.meet("Claude Code", &[]);
        assert!(book.tell_once("Claude Code", &book.missing("Claude Code", &all)));
        assert!(!book.tell_once("Claude Code", &book.missing("Claude Code", &all)));
        assert!(!book.tell_once("Claude Code", &[]));
    }

    #[test]
    fn leaves_agents_without_a_name_alone_and_keeps_only_so_many() {
        let book = Book::open(None);
        assert!(!book.meet("", &[]) && book.agents().is_empty());
        for agent in 0..100 {
            book.meet(&agent.to_string(), &[]);
        }
        assert_eq!(book.agents().len(), MAX_AGENTS);
    }

    #[test]
    fn remembers_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("lizun-agents-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let book = Book::open(Some(&dir));
        book.meet("Codex", &[NOTICES]);
        book.meet("Claude Code", &[]);
        let later = Book::open(Some(&dir));
        assert_eq!(later.agents(), ["Claude Code", "Codex"]);
        assert!(later.missing("Codex", &Preferences::default()).is_empty());
        later.clear();
        assert!(Book::open(Some(&dir)).agents().is_empty());

        fs::write(dir.join(FILE_NAME), "{").unwrap();
        assert!(Book::open(Some(&dir)).agents().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn puts_what_a_configuration_has_into_its_address() {
        assert_eq!(query(&wanted(&Preferences::default())), "?has=notices");
        assert_eq!(query(&[]), "");
        assert_eq!(from_query("x=1&has=notices,later"), ["notices", "later"]);
        assert!(from_query("").is_empty() && from_query("hash=notices").is_empty());
    }
}
