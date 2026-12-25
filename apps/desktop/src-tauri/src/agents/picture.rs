//! Pictures of a widget for the agent that writes it.
//!
//! The widget is drawn where it always is, in the island's panel. When the island is closed the
//! island page puts the panel, for the moment of the picture, below the part of its window that
//! shows on the screen, so the user does not see it (see `photograph` in Island.svelte). The
//! picture that comes out is of the widget alone.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::clipboard::{Picture, decode_png, encode_png};
use crate::island::ISLAND_LABEL;

const EVENT_PICTURE: &str = "agents://picture";
/// How long the page may take on top of the time the agent asked it to wait.
const TIMEOUT: Duration = Duration::from_secs(15);

/// Where the widget is on the island page, in CSS pixels.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// Width of the whole page, for the scale of the picture.
    page_width: f64,
}

/// What the widget's page says about itself, for agents that cannot look at pictures.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    /// Size of the content, which may be larger than the widget.
    pub width: f64,
    pub height: f64,
    pub text: String,
}

pub struct Shot {
    pub png: Vec<u8>,
    /// Size of the widget in CSS pixels.
    pub width: f64,
    pub height: f64,
    pub contents: Option<Contents>,
}

struct Waiting {
    token: u64,
    sender: mpsc::Sender<Result<Shot, String>>,
}

#[derive(Default)]
pub struct Studio {
    waiting: Mutex<Option<Waiting>>,
    next_token: AtomicU64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Order<'a> {
    token: u64,
    widget_id: &'a str,
    /// How long the widget gets to load its data once it believes the island is open.
    wait_ms: u64,
}

/// Takes a picture of a widget that is shown in the island.
pub fn take(app: &AppHandle, id: &str, wait: Duration) -> Result<Shot, String> {
    let studio = app.state::<Studio>();
    let token = studio.next_token.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = mpsc::channel();
    {
        let mut waiting = studio.waiting.lock().unwrap();
        if waiting.is_some() {
            return Err("another picture is being taken; try again in a moment".into());
        }
        *waiting = Some(Waiting { token, sender });
    }
    let order = Order { token, widget_id: id, wait_ms: wait.as_millis() as u64 };
    let shot = app
        .emit_to(ISLAND_LABEL, EVENT_PICTURE, order)
        .map_err(|err| err.to_string())
        .and_then(|()| receiver.recv_timeout(wait + TIMEOUT).unwrap_or_else(|_| Err("the island did not answer in time".into())));
    *studio.waiting.lock().unwrap() = None;
    shot
}

fn sender(studio: &Studio, token: u64) -> Result<mpsc::Sender<Result<Shot, String>>, String> {
    let waiting = studio.waiting.lock().unwrap();
    waiting.as_ref().filter(|waiting| waiting.token == token).map(|w| w.sender.clone()).ok_or("nobody waits for this picture".into())
}

/// The island page has the widget in place: takes the picture. The page puts everything back
/// once this returns.
#[tauri::command]
pub async fn agents_picture_take(
    app: AppHandle,
    window: WebviewWindow,
    token: u64,
    place: Place,
    contents: Option<Contents>,
) -> Result<(), String> {
    let sender = sender(&app.state::<Studio>(), token)?;
    tauri::async_runtime::spawn_blocking(move || {
        let shot = crate::platform::capture_page(&window).and_then(|page| {
            let page = decode_png(&page).ok_or("the picture of the island cannot be read")?;
            let widget = cut_out(&page, place).ok_or("the widget is outside the island")?;
            Ok(Shot { png: encode_png(&widget)?, width: place.width, height: place.height, contents })
        });
        let _ = sender.send(shot);
    })
    .await
    .map_err(|err| err.to_string())
}

/// The island page cannot show the widget right now.
#[tauri::command]
pub fn agents_picture_refuse(studio: State<'_, Studio>, token: u64, reason: String) -> Result<(), String> {
    let _ = sender(&studio, token)?.send(Err(reason));
    Ok(())
}

/// The part of the page at `place`, on the island's black.
fn cut_out(page: &Picture, place: Place) -> Option<Picture> {
    let scale = f64::from(page.width) / place.page_width;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    // Casting takes negative numbers and NaN to 0.
    let within = |at: f64, limit: u32| ((at * scale).round() as u32).min(limit);
    let (left, right) = (within(place.x, page.width), within(place.x + place.width, page.width));
    let (top, bottom) = (within(place.y, page.height), within(place.y + place.height, page.height));
    if right <= left || bottom <= top {
        return None;
    }
    let mut rgba = Vec::with_capacity((right - left) as usize * (bottom - top) as usize * 4);
    for row in top..bottom {
        let start = (row as usize * page.width as usize + left as usize) * 4;
        let line = &page.rgba[start..start + (right - left) as usize * 4];
        for pixel in line.as_chunks::<4>().0 {
            let over_black = |value: u8| (u16::from(value) * u16::from(pixel[3]) / 255) as u8;
            rgba.extend([over_black(pixel[0]), over_black(pixel[1]), over_black(pixel[2]), 255]);
        }
    }
    Some(Picture { width: right - left, height: bottom - top, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_the_widget_out_of_the_page() {
        // 4×2 pixels on a page 2 wide, so at a scale of 200%.
        let pixel = |index: u8| [index * 10, 100, 200, if index == 3 { 0 } else { 255 }];
        let page = Picture { width: 4, height: 2, rgba: (0..8).flat_map(pixel).collect() };
        let place = |x, y, width, height| Place { x, y, width, height, page_width: 2.0 };

        let right = cut_out(&page, place(1.0, 0.0, 1.0, 1.0)).unwrap();
        assert_eq!((right.width, right.height), (2, 2));
        assert_eq!(right.rgba, [[20, 100, 200, 255], [0, 0, 0, 255], [60, 100, 200, 255], [70, 100, 200, 255]].concat());

        // What sticks out of the page is left out.
        let corner = cut_out(&page, place(-1.0, -1.0, 1.5, 1.5)).unwrap();
        assert_eq!((corner.width, corner.height, corner.rgba.len()), (1, 1, 4));
        for outside in [place(5.0, 0.0, 1.0, 1.0), place(0.0, 0.0, 0.0, 1.0), place(f64::NAN, 0.0, f64::NAN, 1.0)] {
            assert!(cut_out(&page, outside).is_none(), "{outside:?}");
        }
        assert!(cut_out(&page, Place { page_width: 0.0, ..place(0.0, 0.0, 1.0, 1.0) }).is_none());
    }
}
