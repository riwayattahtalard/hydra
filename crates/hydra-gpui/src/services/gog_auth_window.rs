//! Dev-OS fork: GOG's sign-in page in its own window, with a private profile
//! that goes away with it. Only https pages open. When GOG sends the player
//! back to its "signed in" address, the code in that address is taken and the
//! page itself never loads.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::App;

use super::gog::{code_in, login_url};
use super::webview_host::{self, Host, Spec};
use crate::ui_thread;

/// How the sign-in ended.
pub enum Outcome {
    Code(String),
    Closed,
    /// the window couldn't be shown
    Failed,
}

type Callback = Rc<dyn Fn(Outcome, &mut App)>;

thread_local! {
    static OPEN: RefCell<Option<Host>> = const { RefCell::new(None) };
    /// The sign-in under way; taken by the first outcome.
    static WAITING: RefCell<Option<(u64, Callback)>> = const { RefCell::new(None) };
}

static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn active(turn: u64) -> bool {
    WAITING.with(|w| w.borrow().as_ref().is_some_and(|(t, _)| *t == turn))
}

fn finish(turn: u64, outcome: Outcome, cx: &mut App) {
    if !active(turn) {
        return;
    }
    let callback = WAITING.with(|w| w.borrow_mut().take());
    if let Some(host) = OPEN.with(|o| o.borrow_mut().take()) {
        host.close(cx);
    }
    if let Some((_, callback)) = callback {
        callback(outcome, cx);
    }
}

fn https(url: &str) -> bool {
    url == "about:blank" || url.starts_with("https://")
}

pub fn open(on_outcome: impl Fn(Outcome, &mut App) + 'static, cx: &mut App) {
    // one at a time: asking again brings the window that is open
    if OPEN.with(|o| o.borrow().as_ref().map(|h| h.webview.focus().is_ok())) == Some(true) {
        return;
    }
    let turn = TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    WAITING.with(|w| *w.borrow_mut() = Some((turn, Rc::new(on_outcome))));
    let spec = Spec {
        title: "GOG".into(),
        size: (480.0, 720.0),
        hidden: false,
        overlay: false,
        screen: None,
        surface: "gog_sign_in",
        #[cfg(not(target_os = "linux"))]
        profile: hydra_db::paths::native_user_data().map(|d| d.join("WebView2")),
        #[cfg(target_os = "linux")]
        profile: None,
        on_closed: Some(Box::new(move |cx| {
            OPEN.with(|o| o.borrow_mut().take());
            finish(turn, Outcome::Closed, cx);
        })),
    };
    webview_host::create(
        spec,
        Box::new(move |builder| {
            builder
                .with_url(login_url())
                .with_incognito(true)
                .with_navigation_handler(move |url: String| {
                    if let Some(code) = code_in(&url) {
                        ui_thread::invoke(move |cx| finish(turn, Outcome::Code(code), cx));
                        return false;
                    }
                    https(&url)
                })
                .with_new_window_req_handler(move |url: String, _| {
                    // GOG's help pages open outside
                    if url.starts_with("https://") {
                        super::checkout::open_external(&url);
                    }
                    wry::NewWindowResponse::Deny
                })
                .with_download_started_handler(|_, _| false)
        }),
        cx,
        move |result, cx| match result {
            Ok(host) if active(turn) => {
                let _ = host.webview.focus();
                OPEN.with(|o| *o.borrow_mut() = Some(host));
            }
            Ok(host) => host.close(cx),
            Err(error) => {
                log::error!("[gog] the sign-in window: {error}");
                finish(turn, Outcome::Failed, cx);
            }
        },
    );
}

/// The player gave up from the settings.
pub fn close(cx: &mut App) {
    if let Some(turn) = WAITING.with(|w| w.borrow().as_ref().map(|(t, _)| *t)) {
        finish(turn, Outcome::Closed, cx);
    }
}
