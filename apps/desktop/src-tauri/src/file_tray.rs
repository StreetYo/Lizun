//! The file tray keeps references to files dropped onto the island. The UI shows previews
//! through the asset protocol, which only serves files that were explicitly allowed here.

use std::path::Path;

use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn file_tray_allow(app: AppHandle, paths: Vec<String>) -> Result<(), String> {
    let scope = app.asset_protocol_scope();
    for path in paths {
        scope.allow_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Those of `paths` that are still there, in the same order. A drag of several files fails as a
/// whole when one of them was moved or deleted, so the tray leaves such files out. Async, so a
/// network drive that does not answer keeps only this call waiting.
#[tauri::command]
pub async fn file_tray_existing(paths: Vec<String>) -> Vec<String> {
    let all = paths.clone();
    tauri::async_runtime::spawn_blocking(move || existing(paths)).await.unwrap_or(all)
}

fn existing(paths: Vec<String>) -> Vec<String> {
    paths.into_iter().filter(|path| Path::new(path).exists()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_files_that_are_gone() {
        let here = env!("CARGO_MANIFEST_DIR").to_string();
        let file = format!("{here}/Cargo.toml");
        let gone = format!("{here}/no-such-file.txt");
        assert_eq!(existing(vec![file.clone(), gone, here.clone()]), [file, here]);
    }
}
