//! Desktop alerts: a notification on a Mac, a toast on Windows, when the page finds a new issue.
//! Clicking one shows the window and hands the page back the target it gave, so the page can
//! open that resource or server.
//!
//! The page decides what's new and writes the words. This side only tidies them, shows them,
//! and remembers which target a click is for. Nothing in an alert goes into Lamplighter's log.

use std::sync::{Mutex, OnceLock, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// What happened to an alert, so Settings can say why a test alert didn't appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// Handed to the system.
    Shown,
    /// The system has alerts turned off for Lamplighter.
    Blocked,
    /// No alerts here: a development build on a Mac (it isn't an app bundle), or the system refused.
    Unavailable,
}

/// Longest title and body shown, in characters. The system cuts them shorter anyway.
const TITLE_MAX: usize = 120;
const BODY_MAX: usize = 400;
/// Longest target accepted from the page, in bytes.
pub const TARGET_MAX: usize = 1000;

/// The event the page listens for: the target of the alert that was clicked.
const OPEN_EVENT: &str = "alert-open";

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Clicks waiting for the page. Until the page has asked (once it has loaded), a click is kept,
/// so an alert that brought Lamplighter up still opens its issue.
#[derive(Default)]
pub struct Clicks(Mutex<ClickState>);

#[derive(Default)]
struct ClickState {
    page_ready: bool,
    pending: Option<String>,
}

impl Clicks {
    /// The page has loaded: from now on clicks go straight to it. Returns a click that came first.
    pub fn take(&self) -> Option<String> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.page_ready = true;
        state.pending.take()
    }

    fn deliver(&self, app: &AppHandle, target: String) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.page_ready {
            let _ = app.emit(OPEN_EVENT, target);
        } else {
            state.pending = Some(target);
        }
    }
}

/// Called once at start-up, on the main thread.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    #[cfg(target_os = "macos")]
    mac::install();
}

/// An alert was clicked: show the window, and tell the page which issue it was about.
fn clicked(target: Option<String>) {
    let Some(app) = APP.get() else { return };
    crate::show_main(app);
    if let Some(target) = target {
        app.state::<Clicks>().deliver(app, target);
    }
}

/// Shows one alert. `target` comes back to the page, unchanged, if the alert is clicked.
pub async fn show(app: &AppHandle, title: &str, body: &str, target: &str) -> Outcome {
    platform_show(app, clean(title, TITLE_MAX, false), clean(body, BODY_MAX, true), target.to_string()).await
}

/// One line for a title, at most three for a body; control characters become spaces, and
/// anything too long is cut at a word with an ellipsis.
fn clean(text: &str, max: usize, multiline: bool) -> String {
    let squeeze = |line: &str| {
        line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let text = if multiline {
        text.lines().map(squeeze).filter(|l| !l.is_empty()).take(3).collect::<Vec<_>>().join("\n")
    } else {
        squeeze(text)
    };
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text;
    }
    // Room for the ellipsis. Mid-word, go back to the last space, unless that loses over half.
    let mut end = max - 1;
    if !chars[end].is_whitespace() {
        if let Some(space) = chars[..end].iter().rposition(|c| c.is_whitespace()).filter(|&at| at > max / 2) {
            end = space;
        }
    }
    let cut: String = chars[..end].iter().collect();
    format!("{}…", cut.trim_end_matches(|c: char| c.is_whitespace() || ",;:.-–—".contains(c)))
}

/// A Mac alert's identifier is a fresh UUID, a dot, then the page's target, so a click on an
/// alert from before a restart still finds its target. UUIDs have no dots.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn identifier(target: &str) -> String {
    format!("{}.{target}", uuid::Uuid::new_v4())
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn target_of(identifier: &str) -> Option<String> {
    identifier.split_once('.').map(|(_, target)| target.to_string()).filter(|t| !t.is_empty())
}

#[cfg(target_os = "macos")]
async fn platform_show(_app: &AppHandle, title: String, body: String, target: String) -> Outcome {
    if !mac::available() {
        return Outcome::Unavailable;
    }
    mac::show(&title, &body, &identifier(&target)).await.unwrap_or(Outcome::Unavailable)
}

#[cfg(windows)]
async fn platform_show(app: &AppHandle, title: String, body: String, target: String) -> Outcome {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || win::show(&app, &title, &body, target)).await.unwrap_or(Outcome::Unavailable)
}

#[cfg(not(any(target_os = "macos", windows)))]
async fn platform_show(_app: &AppHandle, _title: String, _body: String, _target: String) -> Outcome {
    Outcome::Unavailable
}

/// macOS: UNUserNotificationCenter. It only works for an app bundle (it crashes without one),
/// so a development build, which runs straight from `target/`, shows none.
#[cfg(target_os = "macos")]
mod mac {
    use std::sync::{Arc, Mutex, PoisonError};

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, ProtocolObject};
    use objc2::{define_class, msg_send, AnyThread};
    use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationDismissActionIdentifier,
        UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNNotificationSound,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };
    use tokio::sync::oneshot;

    use super::Outcome;

    /// Running as Lamplighter.app, not as a bare binary.
    pub fn available() -> bool {
        let bundle = NSBundle::mainBundle();
        bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "LamplighterAlertDelegate"]
        struct AlertDelegate;

        unsafe impl NSObjectProtocol for AlertDelegate {}

        unsafe impl UNUserNotificationCenterDelegate for AlertDelegate {
            /// Without this, macOS drops alerts while Lamplighter is the frontmost app.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                handler.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                handler: &block2::DynBlock<dyn Fn()>,
            ) {
                let dismissed = response.actionIdentifier().isEqualToString(unsafe { UNNotificationDismissActionIdentifier });
                if !dismissed {
                    super::clicked(super::target_of(&response.notification().request().identifier().to_string()));
                }
                handler.call(());
            }
        }
    );

    impl AlertDelegate {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Sets the delegate that reports clicks. The notification centre holds it weakly, so it's
    /// kept for the life of the app.
    pub fn install() {
        if !available() {
            return;
        }
        let delegate = AlertDelegate::new();
        UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        std::mem::forget(delegate);
    }

    type Reply = Arc<Mutex<Option<oneshot::Sender<Outcome>>>>;

    fn finish(reply: &Reply, outcome: Outcome) {
        if let Some(tx) = reply.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = tx.send(outcome);
        }
    }

    /// Asks for permission (macOS only asks the person the first time), then adds the alert.
    pub fn show(title: &str, body: &str, identifier: &str) -> oneshot::Receiver<Outcome> {
        let (tx, rx) = oneshot::channel();
        let reply: Reply = Arc::new(Mutex::new(Some(tx)));
        let (title, body, identifier) = (title.to_string(), body.to_string(), identifier.to_string());
        let authorised = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
            if !granted.as_bool() {
                finish(&reply, Outcome::Blocked);
                return;
            }
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(&title));
            content.setBody(&NSString::from_str(&body));
            content.setSound(Some(&UNNotificationSound::defaultSound()));
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&identifier), &content, None);
            let added_reply = reply.clone();
            let added = RcBlock::new(move |error: *mut NSError| {
                finish(&added_reply, if error.is_null() { Outcome::Shown } else { Outcome::Unavailable });
            });
            UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, Some(&added));
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &authorised);
        rx
    }
}

/// Windows: a toast under Lamplighter's own name and icon, which the installer's Start menu
/// shortcut registers. Clicks are reported while the toast is on screen; once it has moved to
/// the notification centre, Windows only starts the app, and the single-instance plugin shows
/// the copy that's running.
#[cfg(windows)]
mod win {
    use tauri::AppHandle;
    use tauri_winrt_notification::{Sound, Toast};
    use windows::core::HSTRING;
    use windows::UI::Notifications::{NotificationSetting, ToastNotificationManager};

    use super::Outcome;

    pub fn show(app: &AppHandle, title: &str, body: &str, target: String) -> Outcome {
        let app_id = app_id(app);
        let enabled = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&app_id)).and_then(|n| n.Setting());
        if matches!(enabled, Ok(setting) if setting != NotificationSetting::Enabled) {
            return Outcome::Blocked;
        }
        let shown = Toast::new(&app_id)
            .title(title)
            .text1(body)
            .sound(Some(Sound::Default))
            .on_activated(move |_| {
                super::clicked(Some(target.clone()));
                Ok(())
            })
            .show();
        match shown {
            Ok(()) => Outcome::Shown,
            Err(e) => {
                eprintln!("[lamplighter] the alert couldn't be shown: {e}");
                Outcome::Unavailable
            }
        }
    }

    /// The installed app's id is its bundle identifier. A build run from `target\` has no Start
    /// menu shortcut, so its toasts borrow PowerShell's, as Tauri's own notification plugin does.
    fn app_id(app: &AppHandle) -> String {
        let installed = tauri::utils::platform::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
            .is_some_and(|dir| !(dir.ends_with("target\\debug") || dir.ends_with("target\\release")));
        if installed {
            app.config().identifier.clone()
        } else {
            Toast::POWERSHELL_APP_ID.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_one_line_and_bodies_at_most_three() {
        assert_eq!(clean("  Tuition\tAPI\n: Down ", 120, false), "Tuition API : Down");
        assert_eq!(clean("one\n\ntwo\r\nthree\nfour", 400, true), "one\ntwo\nthree");
        assert_eq!(clean("bell\u{7}here", 120, false), "bell here");
    }

    #[test]
    fn long_text_is_cut_at_a_word() {
        let cut = clean("Certificate expires in 3 days for www.example.com and more", 30, false);
        assert!(cut.chars().count() <= 30, "{cut}");
        assert_eq!(cut, "Certificate expires in 3 days…");
        // No space to cut at: cut mid-word rather than lose most of it.
        assert_eq!(clean(&"x".repeat(50), 10, false), format!("{}…", "x".repeat(9)));
    }

    #[test]
    fn a_mac_alert_carries_its_target() {
        let target = r#"{"source":"azure","id":"/subscriptions/1/resourceGroups/rg/providers/Microsoft.Web/sites/a.b"}"#;
        assert_eq!(target_of(&identifier(target)).as_deref(), Some(target));
        assert_eq!(target_of("no-target"), None);
        assert_eq!(target_of("uuid."), None);
    }
}
