//! Dev-OS fork: with no game running, the screenshot button captures the
//! focused Hydra window (desktop or Big Picture). The file is only saved
//! locally, in a "Hydra" folder: it belongs to no game, so it is neither
//! listed in a game gallery nor uploaded. Port of 4.x
//! `hydra-window-capture.ts`.

const FOLDER_TITLE: &str = "Hydra";
const JPEG_QUALITY: u8 = 92;

/// Captures the focused Hydra window on a worker thread. False when no
/// Hydra window has the focus.
pub fn capture() -> bool {
    let Some(window) = hydra_capture::foreground::foreground_window()
        .filter(|w| w.process_id == Some(std::process::id()))
        .and_then(|w| w.window_key().map(str::to_string))
    else {
        return false;
    };
    std::thread::spawn(move || match save(&window) {
        Ok(path) => {
            log::info!("Hydra window screenshot saved: {}", path.display());
            super::feedback::show_toast("saved_locally", FOLDER_TITLE);
        }
        Err(error) => {
            log::error!("Failed to capture the Hydra window: {error}");
            super::feedback::play_failure_sound();
        }
    });
    true
}

fn save(window: &str) -> Result<std::path::PathBuf, String> {
    let frame = hydra_capture::window_capture::capture_window(window, true)
        .map_err(|e| format!("{e:?}"))?;
    super::feedback::play_capture_sound();
    let images = hydra_capture::encode_bgra_screenshot(
        &frame.pixels,
        frame.width,
        frame.height,
        JPEG_QUALITY,
        320,
        60,
    )?;
    super::capture::save_capture_file(FOLDER_TITLE, super::now_ms(), &images.jpeg)
        .map_err(|e| e.to_string())
}
