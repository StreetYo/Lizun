//! What the eyes in the mini island react to and their page cannot see for itself: whether the
//! user is there, where the mouse is, whether something is being dragged, a busy processor and
//! a battery running out. A thread looks while the page asks for it and tells it what changed;
//! what the eyes make of it is up to the page (src/lib/eyes.svelte.ts). Nothing is stored.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

/// Sent to the island page with [`Senses`] whenever they change.
const EVENT_SENSED: &str = "eyes://sensed";

/// With the mouse and keyboard left alone this long, the user has gone.
const AWAY_AFTER: Duration = Duration::from_secs(3 * 60);
const TICK: Duration = Duration::from_millis(250);
/// Often enough for the eyes to follow the mouse smoothly.
const FOLLOW_TICK: Duration = Duration::from_millis(50);
const MEASURE_EVERY: Duration = Duration::from_secs(10);
/// The processor is busy from this load, averaged over `MEASURE_EVERY`, until it falls below
/// the second one, so a load around the limit does not count as busy again and again.
const BUSY_PERCENT: f64 = 90.0;
const CALM_PERCENT: f64 = 70.0;
const LOW_BATTERY_PERCENT: f64 = 15.0;

/// What the page wants to know right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Watch {
    /// The eyes have no moods or are never shown.
    #[default]
    Off,
    /// Everything but the mouse.
    Moods,
    /// The mouse too, while the eyes follow it.
    Mouse,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Senses {
    away: bool,
    /// Something is being dragged with its picture under the mouse, as files are.
    dragging: bool,
    /// Where the mouse is from the island window's corner, in logical pixels; only while the
    /// eyes follow it or something is dragged.
    mouse: Option<(f64, f64)>,
    busy: bool,
    low_battery: bool,
}

#[derive(Default)]
struct Order {
    watch: Watch,
    /// Set by every request, so a page that has just loaded gets the present state.
    fresh: bool,
}

#[derive(Default)]
pub struct Eyes {
    order: Mutex<Order>,
    changed: Condvar,
}

#[tauri::command]
pub fn eyes_watch(eyes: State<'_, Eyes>, watch: Watch) {
    *eyes.order.lock().unwrap() = Order { watch, fresh: true };
    eyes.changed.notify_all();
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    let started = std::thread::Builder::new().name("eyes".into()).spawn(move || run(&app));
    if let Err(err) = started {
        log::warn!("the eyes will not react to anything: {err}");
    }
}

fn run(app: &AppHandle) {
    let eyes = app.state::<Eyes>();
    let mut machine = Machine::default();
    let mut told = Senses::default();
    loop {
        let (watch, fresh) = {
            let mut order = eyes.order.lock().unwrap();
            while order.watch == Watch::Off {
                order = eyes.changed.wait(order).unwrap();
            }
            (order.watch, std::mem::take(&mut order.fresh))
        };
        machine.measure();
        let dragging = crate::platform::dragging();
        let senses = Senses {
            away: crate::platform::idle_time().is_some_and(|idle| idle >= AWAY_AFTER),
            dragging,
            mouse: if dragging || watch == Watch::Mouse { crate::platform::mouse_in_island() } else { None },
            busy: machine.busy,
            low_battery: machine.low_battery,
        };
        let tick = if senses.mouse.is_some() { FOLLOW_TICK } else { TICK };
        if fresh || senses != told {
            if let Err(err) = app.emit_to(crate::island::ISLAND_LABEL, EVENT_SENSED, &senses) {
                log::warn!("could not tell the eyes what is going on: {err}");
            }
            told = senses;
        }
        // A new request is taken at once.
        let order = eyes.order.lock().unwrap();
        if !order.fresh {
            drop(eyes.changed.wait_timeout(order, tick).unwrap());
        }
    }
}

/// The processor and the battery, measured now and then.
#[derive(Default)]
struct Machine {
    measured: Option<Instant>,
    /// Idle and total processor time at the last measurement.
    cpu: Option<(u64, u64)>,
    busy: bool,
    low_battery: bool,
}

impl Machine {
    fn measure(&mut self) {
        if self.measured.is_some_and(|at| at.elapsed() < MEASURE_EVERY) {
            return;
        }
        // After a pause, such as the computer's sleep, the times cover too long to mean anything.
        let recent = self.measured.is_some_and(|at| at.elapsed() < 2 * MEASURE_EVERY);
        self.measured = Some(Instant::now());
        let cpu = crate::platform::cpu_times();
        self.busy = match (self.cpu, cpu) {
            (Some(before), Some(now)) if recent => is_busy(self.busy, load(before, now)),
            _ => false,
        };
        self.cpu = cpu;
        self.low_battery =
            crate::platform::battery().is_some_and(|it| !it.plugged_in && it.percent <= LOW_BATTERY_PERCENT);
    }
}

/// Processor load in percent between two measurements of idle and total time.
fn load((idle_before, total_before): (u64, u64), (idle, total): (u64, u64)) -> f64 {
    let passed = total.saturating_sub(total_before);
    if passed == 0 {
        return 0.0;
    }
    let idle = idle.saturating_sub(idle_before).min(passed);
    (passed - idle) as f64 / passed as f64 * 100.0
}

fn is_busy(was_busy: bool, load: f64) -> bool {
    load >= if was_busy { CALM_PERCENT } else { BUSY_PERCENT }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_load_between_measurements() {
        assert_eq!(load((100, 1000), (150, 1200)), 75.0);
        assert_eq!(load((100, 1000), (100, 1200)), 100.0);
        assert_eq!(load((100, 1000), (300, 1200)), 0.0);
        // Nothing passed, or the counters disagree.
        assert_eq!(load((100, 1000), (100, 1000)), 0.0);
        assert_eq!(load((100, 1000), (900, 1200)), 0.0);
    }

    #[test]
    fn a_load_around_the_limit_is_busy_once() {
        let mut busy = false;
        let states: Vec<bool> = [50.0, 89.0, 91.0, 85.0, 72.0, 69.0, 85.0, 95.0]
            .into_iter()
            .map(|load| {
                busy = is_busy(busy, load);
                busy
            })
            .collect();
        assert_eq!(states, [false, false, true, true, true, false, false, true]);
    }

    #[test]
    fn speaks_the_page_s_language() {
        assert_eq!(serde_json::from_str::<Watch>(r#""mouse""#).unwrap(), Watch::Mouse);
        let senses = Senses { mouse: Some((10.5, -3.0)), low_battery: true, ..Senses::default() };
        assert_eq!(
            serde_json::to_string(&senses).unwrap(),
            r#"{"away":false,"dragging":false,"mouse":[10.5,-3.0],"busy":false,"lowBattery":true}"#
        );
    }
}
