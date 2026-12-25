use std::sync::mpsc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tauri::WebviewWindow;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows::core::w;

/// A picture of a page that is not being drawn never comes, for example while the computer is
/// locked.
const TIMEOUT: Duration = Duration::from_secs(10);

/// A PNG of everything on the window's page, also of what the window's region clips off on the
/// screen. Must not be called on the main thread, which delivers the picture.
///
/// The picture is of the whole page on purpose: asked for a part of it, the browser moves the
/// page to that part while it takes the picture, which can be seen on the screen.
pub fn capture_page(window: &WebviewWindow) -> Result<Vec<u8>, String> {
    let (sender, receiver) = mpsc::channel::<Result<String, String>>();
    window
        .with_webview(move |webview| {
            let failed = sender.clone();
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                let _ = sender.send(result.map(|()| answer).map_err(|err| err.to_string()));
                Ok(())
            }));
            // SAFETY: called on the main thread, which owns the web view.
            let asked = unsafe {
                webview.controller().CoreWebView2().and_then(|page| {
                    let options = w!(r#"{"format":"png","optimizeForSpeed":true}"#);
                    page.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), options, &handler)
                })
            };
            if let Err(err) = asked {
                let _ = failed.send(Err(err.to_string()));
            }
        })
        .map_err(|err| err.to_string())?;
    let answer = receiver.recv_timeout(TIMEOUT).map_err(|_| "the page could not be drawn in time".to_string())??;
    let answer: serde_json::Value = serde_json::from_str(&answer).map_err(|err| err.to_string())?;
    let data = answer["data"].as_str().ok_or("the browser sent no picture")?;
    STANDARD.decode(data).map_err(|err| err.to_string())
}
