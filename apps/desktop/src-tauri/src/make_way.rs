//! Tells the island page when the mouse is near the mini island, which then goes into the top
//! edge so that what is behind it can be clicked (see ADR 0017). The page cannot see this
//! itself: its window gets no input beside the mini island, and none in its place while it is
//! gone. A thread looks where the mouse is while the page asks for it; nothing is stored.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, State};

/// Sent to the island page with whether the mouse is near, when that changes and as the first
/// answer to every request.
const EVENT_NEAR: &str = "island://mouse-near";

/// How often to look. A mouse on its way to the mini island must not get there first...
const CLOSE_BY_TICK: Duration = Duration::from_millis(15);
const TICK: Duration = Duration::from_millis(40);
/// ...and one that has not moved for a while is nothing to hurry for.
const RESTING_TICK: Duration = Duration::from_millis(100);
const RESTING_AFTER: Duration = Duration::from_secs(1);
/// This far from the zone the mouse is close by, in logical pixels.
const CLOSE_BY: f64 = 400.0;

/// The mouse has gone when it has been at least this far from the zone for this long, so that the
/// mini island does not come out and go back while the mouse moves about at the border.
const GONE_DISTANCE: f64 = 12.0;
const GONE_AFTER: Duration = Duration::from_millis(250);

/// Where the mouse counts as near, in logical pixels from the window's corner: on the mini island
/// itself, `width` by `height` at the top edge, and in a half circle around its middle.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Zone {
    middle: f64,
    width: f64,
    height: f64,
    radius: f64,
}

impl Zone {
    /// How far a place is from the zone; 0 inside.
    fn distance(&self, (x, y): (f64, f64)) -> f64 {
        // On a monitor above this one.
        let above = (-y).max(0.0);
        let (aside, down) = ((x - self.middle).abs(), y.max(0.0));
        let from_circle = (aside.hypot(down) - self.radius).max(0.0);
        let from_island = (aside - self.width / 2.0).max(0.0).hypot((down - self.height).max(0.0));
        from_circle.min(from_island).hypot(above)
    }
}

#[derive(Default)]
struct Order {
    zone: Option<Zone>,
    /// Set by every request, which gets an answer in any case.
    fresh: bool,
}

#[derive(Default)]
pub struct Watcher {
    order: Mutex<Order>,
    changed: Condvar,
}

/// Starts watching the mouse for this zone, or stops with `None`.
#[tauri::command]
pub fn island_watch_mouse(watcher: State<'_, Watcher>, zone: Option<Zone>) {
    *watcher.order.lock().unwrap() = Order { zone, fresh: true };
    watcher.changed.notify_all();
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    let started = std::thread::Builder::new().name("make-way".into()).spawn(move || run(&app));
    if let Err(err) = started {
        log::warn!("the mini island will not make way for the mouse: {err}");
    }
}

fn run(app: &AppHandle) {
    let watcher = app.state::<Watcher>();
    let mut mouse = Mouse::default();
    loop {
        let (zone, fresh) = {
            let mut order = watcher.order.lock().unwrap();
            while order.zone.is_none() {
                mouse = Mouse::default();
                order = watcher.changed.wait(order).unwrap();
            }
            (order.zone, std::mem::take(&mut order.fresh))
        };
        let Some(zone) = zone else { continue };
        let now = Instant::now();
        let place = crate::platform::mouse_in_island();
        // A mouse that cannot be found, such as on the lock screen, is not near.
        let mut distance = place.map_or(f64::INFINITY, |place| zone.distance(place));
        // Something dragged here may be meant for the island.
        if distance <= GONE_DISTANCE && crate::platform::dragging() {
            distance = f64::INFINITY;
        }
        let was_near = mouse.near;
        mouse.look(place, distance, now);
        if (fresh || mouse.near != was_near)
            && let Err(err) = app.emit_to(crate::island::ISLAND_LABEL, EVENT_NEAR, mouse.near)
        {
            log::warn!("could not tell the island where the mouse is: {err}");
        }
        // A new request is taken at once.
        let order = watcher.order.lock().unwrap();
        if !order.fresh {
            drop(watcher.changed.wait_timeout(order, mouse.next_look(distance, now)).unwrap());
        }
    }
}

/// What is known about the mouse.
#[derive(Default)]
struct Mouse {
    near: bool,
    /// Since when it has been away while it still counts as near.
    away: Option<Instant>,
    /// Where it is and since when.
    rests: Option<((f64, f64), Instant)>,
}

impl Mouse {
    fn look(&mut self, place: Option<(f64, f64)>, distance: f64, now: Instant) {
        if self.rests.map(|(place, _)| place) != place {
            self.rests = place.map(|place| (place, now));
        }
        if distance <= 0.0 {
            self.near = true;
        }
        if !self.near || distance <= GONE_DISTANCE {
            self.away = None;
        } else if now - *self.away.get_or_insert(now) >= GONE_AFTER {
            self.near = false;
            self.away = None;
        }
    }

    fn next_look(&self, distance: f64, now: Instant) -> Duration {
        let resting = self.rests.is_none_or(|(_, since)| now - since >= RESTING_AFTER);
        if resting && self.away.is_none() {
            RESTING_TICK
        } else if distance < CLOSE_BY {
            CLOSE_BY_TICK
        } else {
            TICK
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Around x = 500, with a half circle that is wider and deeper than the mini island.
    const ZONE: Zone = Zone { middle: 500.0, width: 96.0, height: 36.0, radius: 80.0 };

    #[test]
    fn the_zone_is_a_half_circle_and_the_mini_island() {
        for inside in [(500.0, 0.0), (500.0, 80.0), (421.0, 0.0), (556.0, 56.0)] {
            assert_eq!(ZONE.distance(inside), 0.0, "{inside:?}");
        }
        assert_eq!(ZONE.distance((500.0, 100.0)), 20.0);
        assert_eq!(ZONE.distance((400.0, 0.0)), 20.0);
        assert!(ZONE.distance((560.0, 60.0)) > 0.0, "it is round");

        // Down to nothing only the mini island is left, and a wide one sticks out of the circle.
        let island = Zone { radius: 0.0, ..ZONE };
        assert_eq!((island.distance((452.0, 36.0)), island.distance((500.0, 46.0))), (0.0, 10.0));
        let wide = Zone { width: 360.0, ..ZONE };
        assert_eq!((wide.distance((330.0, 20.0)), wide.distance((310.0, 20.0))), (0.0, 10.0));
    }

    #[test]
    fn a_monitor_above_is_not_near() {
        assert_eq!(ZONE.distance((500.0, -1.0)), 1.0);
        assert_eq!(ZONE.distance((500.0, -700.0)), 700.0);
    }

    #[test]
    fn stays_near_until_the_mouse_has_been_away_for_a_moment() {
        let start = Instant::now();
        let mut mouse = Mouse::default();
        let mut look = |ms: u64, distance: f64| {
            mouse.look(Some((distance, 0.0)), distance, start + Duration::from_millis(ms));
            mouse.near
        };
        assert!(!look(0, 5.0), "beside the zone is not in it");
        assert!(look(15, 0.0));
        assert!(look(400, GONE_DISTANCE), "still at the border");
        assert!(look(500, 50.0) && look(700, 50.0));
        assert!(look(740, 0.0), "it came back");
        assert!(look(800, 50.0) && look(1040, 50.0));
        assert!(!look(1050, 50.0));
        assert!(!look(1100, 5.0), "and has to come in again");
    }

    #[test]
    fn looks_more_often_the_closer_the_mouse_is() {
        let start = Instant::now();
        let later = start + RESTING_AFTER;
        let mut mouse = Mouse::default();
        mouse.look(Some((0.0, 0.0)), 900.0, start);
        assert_eq!(mouse.next_look(900.0, start), TICK);
        assert_eq!(mouse.next_look(100.0, start), CLOSE_BY_TICK);
        mouse.look(Some((0.0, 0.0)), 900.0, later);
        assert_eq!(mouse.next_look(900.0, later), RESTING_TICK);
        mouse.look(None, f64::INFINITY, later);
        assert_eq!(mouse.next_look(f64::INFINITY, later), RESTING_TICK);
    }
}
