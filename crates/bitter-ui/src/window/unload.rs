//! Unloading tabs to save memory.
//!
//! An unloaded tab gives up its engine view, and with it the web process
//! and the memory of its page. The tab keeps its row, address, title, icon,
//! folder and back and forward list, and loads again when it is shown. A
//! page that holds text the person typed is never unloaded.

use super::{Browser, upgrade};
use crate::preferences;
use crate::webview::tab::{Tab, TabView};
use gtk4::{gio, glib};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webkit6::prelude::*;

/// How often idle tabs are looked for.
const CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// The script world of the typed-text check, apart from the page's own
/// scripts so the page cannot see or change it.
const WORLD: &str = "bitter-unload";

/// Whether the page holds input the person changed: text in a field, a
/// different choice in a list, box or button, or text in the focused
/// editable area. Only the main frame is visible to this check.
const TYPED_TEXT: &str = r#"(() => {
  for (const field of document.querySelectorAll("input, textarea, select")) {
    if (field.type === "checkbox" || field.type === "radio") {
      if (field.checked !== field.defaultChecked) return true;
    } else if (field.tagName === "SELECT") {
      for (const option of field.options) {
        if (option.selected !== option.defaultSelected) return true;
      }
    } else if (field.type !== "hidden" && field.value !== field.defaultValue) {
      return true;
    }
  }
  const active = document.activeElement;
  return !!(active && active.isContentEditable && active.textContent.trim());
})()"#;

/// Why the browser unloads a tab: the idle timer, or the person.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    Idle,
    Asked,
}

impl Browser {
    /// Looks for idle tabs every minute while the window is open.
    pub(super) fn watch_idle_tabs(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(CHECK_INTERVAL, move || {
            let Some(browser) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            browser.unload_idle_tabs(Instant::now());
            glib::ControlFlow::Continue
        });
    }

    /// Unloads the tabs nobody has looked at for longer than the delay in
    /// the preferences.
    pub(super) fn unload_idle_tabs(self: &Rc<Self>, now: Instant) {
        let Some(delay) = preferences::current(&self.preferences)
            .unload_tabs
            .duration()
        else {
            return;
        };
        for tab in self.loaded_tabs() {
            if tab.idle_for(now) >= delay {
                self.unload_unless_typed(&tab, Reason::Idle, |_| {});
            }
        }
    }

    /// The "Unload Inactive Tabs" command: unloads every tab the idle timer
    /// could, now, and says how many it unloaded.
    pub(super) fn unload_inactive_tabs(self: &Rc<Self>) {
        let candidates: Vec<_> = self
            .loaded_tabs()
            .into_iter()
            .filter(|tab| {
                tab.view()
                    .is_some_and(|view| self.may_unload(tab, &view, Reason::Idle))
            })
            .collect();
        if candidates.is_empty() {
            self.toast(crate::i18n::tr("No other tabs can be unloaded now."));
            return;
        }
        // (checks still running, tabs unloaded)
        let count = Rc::new(Cell::new((candidates.len(), 0usize)));
        for tab in candidates {
            let weak = Rc::downgrade(self);
            let count = count.clone();
            self.unload_unless_typed(&tab, Reason::Idle, move |unloaded| {
                let (pending, done) = count.get();
                count.set((pending - 1, done + usize::from(unloaded)));
                if pending == 1
                    && let Some(browser) = weak.upgrade()
                {
                    browser.toast(&match done + usize::from(unloaded) {
                        0 => "No other tabs can be unloaded now.".to_owned(),
                        1 => crate::i18n::tr("Unloaded 1 tab").to_owned(),
                        tabs => crate::i18n::tr("Unloaded {tabs} tabs")
                            .replace("{tabs}", &tabs.to_string()),
                    });
                }
            });
        }
    }

    /// The tab menu's "Unload Tab".
    pub(super) fn unload_tab(self: &Rc<Self>, tab: &Rc<Tab>) {
        if self.on_screen(tab) {
            self.toast(crate::i18n::tr("Switch to another tab to unload this one."));
            return;
        }
        if !tab.has_view() {
            self.toast(crate::i18n::tr("This tab is not loaded."));
            return;
        }
        let weak = Rc::downgrade(self);
        self.unload_unless_typed(tab, Reason::Asked, move |unloaded| {
            if let Some(browser) = weak.upgrade() {
                browser.toast(if unloaded {
                    crate::i18n::tr("Tab unloaded. It loads again when you open it.")
                } else {
                    crate::i18n::tr("This tab has text you typed, so it stays loaded.")
                });
            }
        });
    }

    /// Whether a tab may be unloaded. A tab on screen never is, alone or in
    /// the split view. The idle timer also keeps pages that play sound, use
    /// the camera, microphone or screen, are loading, or are joined to
    /// another open page through `window.opener`, such as a sign-in pop-up;
    /// the person can still unload those by hand.
    fn may_unload(&self, tab: &Tab, view: &TabView, reason: Reason) -> bool {
        if self.on_screen(tab) {
            return false;
        }
        if reason == Reason::Asked {
            return true;
        }
        let web = &view.web;
        let off = webkit6::MediaCaptureState::None;
        !web.is_playing_audio()
            && !web.is_loading()
            && web.camera_capture_state() == off
            && web.microphone_capture_state() == off
            && web.display_capture_state() == off
            && !self.joined_by_opener(tab)
            && !super::inspector::inspector_open(view)
    }

    /// Whether the tab opened another open page with `window.open`, or was
    /// opened by one. Unloading either side would break the link.
    fn joined_by_opener(&self, tab: &Tab) -> bool {
        let opener = tab.view().and_then(|view| view.opener.borrow().clone());
        self.workspaces
            .borrow()
            .iter()
            .flat_map(|group| group.tabs.iter())
            .filter(|other| other.id != tab.id)
            .any(|other| {
                let Some(view) = other.view() else {
                    return false;
                };
                opener.as_deref() == Some(other.id.as_str())
                    || view.opener.borrow().as_deref() == Some(tab.id.as_str())
            })
    }

    /// Asks the page whether it holds typed text and unloads it if not.
    /// `done` learns whether the tab was unloaded. A page that cannot answer
    /// keeps its tab loaded.
    fn unload_unless_typed(
        self: &Rc<Self>,
        tab: &Rc<Tab>,
        reason: Reason,
        done: impl FnOnce(bool) + 'static,
    ) {
        let Some(view) = tab.view().filter(|view| self.may_unload(tab, view, reason)) else {
            done(false);
            return;
        };
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        let web = view.web.clone();
        view.web.evaluate_javascript(
            TYPED_TEXT,
            Some(WORLD),
            None,
            gio::Cancellable::NONE,
            move |result| {
                let typed = result.map_or(true, |value| value.to_boolean());
                let unloaded = !typed
                    && upgrade(&weak, &weak_tab).is_some_and(|(browser, tab)| {
                        // The tab may have been shown or reloaded meanwhile.
                        tab.view_for(&web)
                            .is_some_and(|view| browser.may_unload(&tab, &view, reason))
                            && browser.unload(&tab)
                    });
                done(unloaded);
            },
        );
    }

    /// Takes the page away from a tab that is not on screen.
    pub(super) fn unload(&self, tab: &Tab) -> bool {
        if self.on_screen(tab) {
            return false;
        }
        let Some(view) = tab.detach() else {
            return false;
        };
        view.permissions.dismiss();
        view.web.stop_loading();
        self.remove_page(&view);
        let tabs = self.sidebar.tab_list();
        tabs.update(&tab.id, &tab.title(), false);
        tabs.set_audio(&tab.id, false, tab.unloaded_muted());
        tabs.set_unloaded(&tab.id, true);
        tracing::debug!("Unloaded an idle tab");
        true
    }

    /// Loads an unloaded tab again where it was, with its back and forward
    /// list.
    pub(super) fn reload_unloaded(
        &self,
        tab: &Tab,
        view: &TabView,
        history: Option<&webkit6::WebViewSessionState>,
        uri: &str,
    ) {
        if let Some(history) = history {
            view.web.restore_session_state(history);
        }
        // Internal pages are built by the browser, not kept by the engine.
        let current = view
            .web
            .back_forward_list()
            .and_then(|list| list.current_item())
            .filter(|item| !uri.starts_with("bitter:") && item.uri().as_deref() == Some(uri));
        match current {
            Some(item) => {
                *view.requested.borrow_mut() = uri.to_owned();
                view.web.go_to_back_forward_list_item(&item);
            }
            None => self.navigate(tab, view, uri),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::browser_tests::{Fixture, WAIT};
    use super::*;
    use crate::test_support::{Server, page, settle, wait_until};
    use crate::window::WorkspaceId;
    use bitter_core::config::UnloadDelay;

    /// Pages named by their path; `/form` has a text field.
    fn site() -> Server {
        Server::start(|head| {
            let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
            let body = if path == "/form" {
                "<input id=field>"
            } else {
                "<p>hello</p>"
            };
            page(&format!("Page {path}"), &[], body)
        })
    }

    fn set_delay(f: &Fixture, delay: UnloadDelay) {
        let mut preferences = preferences::current(&f.browser.preferences);
        preferences.unload_tabs = delay;
        f.browser
            .preferences
            .borrow_mut()
            .as_mut()
            .unwrap()
            .save(preferences)
            .unwrap();
    }

    /// Waits until the toasts include `message`; returns all of them.
    fn wait_for_toast(f: &Fixture, message: &str) -> Vec<String> {
        let mut seen = Vec::new();
        assert!(
            wait_until(WAIT, || {
                seen.extend(f.toasts());
                seen.iter().any(|toast| toast == message)
            }),
            "no {message:?} in {seen:?}"
        );
        seen
    }

    #[gtk4::test]
    fn idle_tabs_unload_free_their_page_and_come_back_with_their_history() {
        let server = site();
        let one = format!("{}/one", server.base);
        let two = format!("{}/two", server.base);
        let f = Fixture::new();
        let main = WorkspaceId::Main;
        f.load(&one, "Page /one");
        let tab = f.load(&two, "Page /two");
        let web = tab.view().unwrap().web.downgrade();
        assert!(f.browser.new_tab(main, crate::window::HOME_URI, true));
        let start = Instant::now();

        // Tabs stay loaded unless the person chose a delay.
        f.browser
            .unload_idle_tabs(start + Duration::from_secs(5 * 3600));
        settle();
        assert!(tab.has_view());

        set_delay(&f, UnloadDelay::Minutes15);
        f.browser
            .unload_idle_tabs(start + Duration::from_secs(10 * 60));
        settle();
        assert!(tab.has_view(), "a tab idle for less than the delay stays");

        f.browser
            .unload_idle_tabs(start + Duration::from_secs(16 * 60));
        assert!(wait_until(WAIT, || !tab.has_view()));
        assert!(tab.is_unloaded());
        // The engine view and its page are gone, not kept somewhere.
        assert!(wait_until(WAIT, || web.upgrade().is_none()));
        // The tab keeps its place, address and title, in the saved session too.
        assert_eq!(tab.uri(), two);
        assert_eq!(tab.title(), "Page /two");
        f.browser.save_snapshot();
        assert!(wait_until(WAIT, || f
            .saved_session()
            .is_some_and(|session| session.contains(&two))));

        // Shown again, it loads where it was, with Back to the first page.
        let requests = server.requests_for("/two").len();
        f.browser.select_id(&tab.id);
        let view = tab.view().expect("the tab loads when shown");
        assert!(!tab.is_unloaded());
        assert!(wait_until(WAIT, || {
            view.web.uri().as_deref() == Some(two.as_str()) && !view.web.is_loading()
        }));
        assert!(server.requests_for("/two").len() > requests);
        assert!(view.web.can_go_back());
        view.web.go_back();
        assert!(wait_until(WAIT, || {
            tab.uri() == one && !view.web.is_loading()
        }));
    }

    /// Runs a script in the page and waits for it.
    fn run(view: &TabView, script: &str) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        view.web
            .evaluate_javascript(script, None, None, gio::Cancellable::NONE, move |result| {
                result.expect("the script ran");
                flag.set(true);
            });
        assert!(wait_until(WAIT, || done.get()));
    }

    #[gtk4::test]
    fn typed_text_and_the_shown_tab_keep_their_page() {
        let server = site();
        let form = format!("{}/form", server.base);
        let other = format!("{}/other", server.base);
        let f = Fixture::new();
        let main = WorkspaceId::Main;
        let tab = f.load(&form, "Page /form");
        let view = tab.view().unwrap();

        // The tab on screen is never unloaded.
        f.browser.tab_command("tab_unload", &tab.id);
        assert_eq!(f.toasts(), ["Switch to another tab to unload this one."]);

        run(
            &view,
            "document.getElementById('field').value = 'draft'; true",
        );
        assert!(f.browser.new_tab(main, crate::window::HOME_URI, true));

        // Neither the person nor the timer unloads a page with typed text.
        f.browser.tab_command("tab_unload", &tab.id);
        wait_for_toast(&f, "This tab has text you typed, so it stays loaded.");
        set_delay(&f, UnloadDelay::Minutes15);
        f.browser.command("unload_tabs");
        wait_for_toast(&f, "No other tabs can be unloaded now.");
        f.browser
            .unload_idle_tabs(Instant::now() + Duration::from_secs(3600));
        // Give the check time to answer before looking.
        wait_until(Duration::from_millis(500), || false);
        assert!(tab.has_view());

        // Without the text, "Unload Inactive Tabs" takes every other tab.
        run(&view, "document.getElementById('field').value = ''; true");
        f.load(&other, "Page /other");
        assert!(f.browser.new_tab(main, crate::window::HOME_URI, true));
        f.browser.command("unload_tabs");
        wait_for_toast(&f, "Unloaded 2 tabs");
        assert!(!tab.has_view());
        assert!(f.active().has_view());
        f.browser.tab_command("tab_unload", &tab.id);
        assert_eq!(f.toasts(), ["This tab is not loaded."]);
        f.browser.command("unload_tabs");
        assert_eq!(f.toasts(), ["No other tabs can be unloaded now."]);
    }

    #[gtk4::test]
    fn the_tab_menu_unloads_a_tab_and_keeps_it_muted() {
        let server = site();
        let page = format!("{}/quiet", server.base);
        let f = Fixture::new();
        let main = WorkspaceId::Main;
        let tab = f.load(&page, "Page /quiet");
        f.browser.tab_command("tab_toggle_mute", &tab.id);
        assert!(f.browser.new_tab(main, crate::window::HOME_URI, true));
        f.browser.tab_command("tab_unload", &tab.id);
        wait_for_toast(&f, "Tab unloaded. It loads again when you open it.");
        assert!(tab.unloaded_muted());
        // The speaker button still works while the tab is unloaded.
        f.browser.tab_command("tab_toggle_mute", &tab.id);
        assert!(!tab.unloaded_muted());
        f.browser.tab_command("tab_toggle_mute", &tab.id);
        assert!(tab.unloaded_muted());
        assert!(f.toasts().is_empty());
        f.browser.select_id(&tab.id);
        let view = tab.view().unwrap();
        assert!(view.web.is_muted(), "the tab comes back muted");
        assert!(wait_until(WAIT, || tab.title() == "Page /quiet"
            && !view.web.is_loading()));
    }
}
