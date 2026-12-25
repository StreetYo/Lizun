//! A server for programs on this computer: it listens on 127.0.0.1 at a port from the
//! preferences and hands every connection to a thread of its own. The browser extension
//! (`browser`) and AI agents (`agents`) connect to one each.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use crate::i18n::tf;

/// How often binding is retried while the port is taken.
const BIND_RETRY: Duration = Duration::from_secs(5);
const ACCEPT_POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Config {
    enabled: bool,
    port: u16,
    /// Bumped on every change; listeners and connections of older generations shut down.
    generation: u64,
}

#[derive(Default)]
struct Listener {
    listening: bool,
    error: Option<String>,
}

/// How the server is doing, for the settings window.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub enabled: bool,
    pub port: u16,
    pub listening: bool,
    /// Why the server is not listening, such as the port being used by another app.
    pub error: Option<String>,
}

pub struct LocalServer {
    /// Names the server in the log and its threads.
    name: &'static str,
    /// Most connections served at once: any local program can connect.
    max_connections: usize,
    config: Mutex<Config>,
    config_changed: Condvar,
    listener: Mutex<Listener>,
    /// Connections being served.
    open: Arc<AtomicUsize>,
}

/// Holds a place among the open connections until dropped.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    fn take(open: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        let taken = open.fetch_add(1, Ordering::SeqCst);
        let slot = Slot(open.clone());
        (taken < max).then_some(slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl LocalServer {
    pub fn new(name: &'static str, max_connections: usize, enabled: bool, port: u16) -> Self {
        Self {
            name,
            max_connections,
            config: Mutex::new(Config { enabled, port, generation: 0 }),
            config_changed: Condvar::new(),
            listener: Mutex::new(Listener::default()),
            open: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Applies changed preferences; a new port takes effect immediately. Returns whether
    /// anything changed.
    pub fn configure(&self, enabled: bool, port: u16) -> bool {
        {
            let mut config = self.config.lock().unwrap();
            if config.enabled == enabled && config.port == port {
                return false;
            }
            *config = Config { enabled, port, generation: config.generation + 1 };
        }
        self.config_changed.notify_all();
        true
    }

    /// Changes with every new configuration; a connection of an older one should end.
    pub fn generation(&self) -> u64 {
        self.config.lock().unwrap().generation
    }

    pub fn state(&self) -> State {
        let config = *self.config.lock().unwrap();
        let listener = self.listener.lock().unwrap();
        State {
            enabled: config.enabled,
            port: config.port,
            listening: config.enabled && listener.listening,
            error: listener.error.clone().filter(|_| config.enabled),
        }
    }

    /// Sleeps until the configuration changes or `timeout` passes.
    fn wait_for_change(&self, generation: u64, timeout: Option<Duration>) {
        let config = self.config.lock().unwrap();
        let unchanged = |config: &mut Config| config.generation == generation;
        match timeout {
            Some(timeout) => drop(self.config_changed.wait_timeout_while(config, timeout, unchanged)),
            None => drop(self.config_changed.wait_while(config, unchanged)),
        }
    }

    /// Runs for the life of the app. A port that cannot be bound is retried, so another app
    /// holding it only disables the server until the port is free or changed. `changed` is
    /// called whenever the state may be another one; `serve` gets each connection on its own
    /// thread, with the generation it was accepted in.
    pub fn run(&self, changed: impl Fn(), serve: impl Fn(TcpStream, u64) + Send + Sync + 'static) {
        let serve = Arc::new(serve);
        let set_listener = |listening, error| {
            *self.listener.lock().unwrap() = Listener { listening, error };
            changed();
        };
        loop {
            let config = *self.config.lock().unwrap();
            if !config.enabled {
                set_listener(false, None);
                self.wait_for_change(config.generation, None);
                continue;
            }

            let bound = TcpListener::bind((Ipv4Addr::LOCALHOST, config.port)).and_then(|listener| {
                listener.set_nonblocking(true)?;
                Ok(listener)
            });
            let listener = match bound {
                Ok(listener) => listener,
                Err(err) => {
                    log::warn!("{} cannot listen on port {}: {err}", self.name, config.port);
                    set_listener(false, Some(describe_bind_error(&err, config.port)));
                    self.wait_for_change(config.generation, Some(BIND_RETRY));
                    continue;
                }
            };
            log::info!("{} listening on 127.0.0.1:{}", self.name, config.port);
            set_listener(true, None);

            while self.generation() == config.generation {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let Some(slot) = Slot::take(&self.open, self.max_connections) else {
                            log::debug!("{} turned a connection away: {} are open", self.name, self.max_connections);
                            continue;
                        };
                        let serve = serve.clone();
                        let spawned = thread::Builder::new().name(format!("lizun-{}", self.name)).spawn(move || {
                            let _slot = slot;
                            serve(stream, config.generation);
                        });
                        if let Err(err) = spawned {
                            log::warn!("{} could not start a connection: {err}", self.name);
                        }
                    }
                    Err(err) => {
                        if err.kind() != ErrorKind::WouldBlock {
                            log::debug!("{} accept failed: {err}", self.name);
                        }
                        self.wait_for_change(config.generation, Some(ACCEPT_POLL));
                    }
                }
            }
        }
    }
}

fn describe_bind_error(err: &std::io::Error, port: u16) -> String {
    match err.kind() {
        ErrorKind::AddrInUse => tf("browser.portInUse", &[("port", &port)]),
        // Windows reserves port ranges for Hyper-V and WSL and refuses to bind them.
        ErrorKind::PermissionDenied => tf("browser.portReserved", &[("port", &port)]),
        _ => tf("browser.portUnavailable", &[("port", &port), ("error", err)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_open_connections() {
        const MAX: usize = 8;
        let open = Arc::new(AtomicUsize::new(0));
        let slots: Vec<Slot> = (0..MAX).map(|_| Slot::take(&open, MAX).unwrap()).collect();
        assert!(Slot::take(&open, MAX).is_none());
        assert_eq!(open.load(Ordering::SeqCst), MAX);
        drop(slots);
        assert_eq!(open.load(Ordering::SeqCst), 0);
        assert!(Slot::take(&open, MAX).is_some());
    }

    #[test]
    fn reports_a_change_of_the_configuration() {
        let server = LocalServer::new("test", 1, false, 7000);
        assert!(!server.configure(false, 7000));
        assert_eq!(server.generation(), 0);
        assert!(server.configure(true, 7000));
        assert!(server.configure(true, 7001));
        assert_eq!(server.generation(), 2);
        assert_eq!(server.state(), State { enabled: true, port: 7001, listening: false, error: None });
    }
}
