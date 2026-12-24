//! Download manager: saves files under safe, unique names in the download
//! directory, or where the user chooses, lists progress in a toolbar popover
//! and keeps finished downloads across restarts.

use crate::preferences::{self, PreferenceState};
use bitter_core::downloads::{safe_file_name, unique_destination};
use bitter_core::records::{DownloadList, DownloadOutcome, DownloadRecord};
use bitter_core::vault::Store;
use gtk4::{gio, glib, prelude::*};
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use webkit6::{Download, NetworkSession};

pub struct Downloads {
    button: gtk4::MenuButton,
    popover: gtk4::Popover,
    list: gtk4::ListBox,
    clear: gtk4::Button,
    directory: PathBuf,
    preferences: PreferenceState,
    history: RefCell<DownloadList>,
    reserved: RefCell<HashSet<PathBuf>>,
    /// Where an automation client has files saved instead, without a
    /// question to the person.
    redirected: RefCell<Option<PathBuf>>,
    rows: RefCell<Vec<Rc<Row>>>,
    active: Cell<usize>,
    feedback: adw::ToastOverlay,
    toast: RefCell<Option<adw::Toast>>,
}

struct Row {
    row: gtk4::ListBoxRow,
    icon: gtk4::Image,
    name: gtk4::Label,
    status: gtk4::Label,
    progress: gtk4::ProgressBar,
    cancel: gtk4::Button,
    folder: gtk4::Button,
    path: RefCell<Option<PathBuf>>,
    source: RefCell<String>,
    failed: Cell<bool>,
    finished: Cell<bool>,
    /// Whether the download is written to the saved list.
    remember: Cell<bool>,
}

/// The user's download directory: the XDG setting when present, otherwise
/// `~/Downloads`.
pub fn download_directory() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Downloads)
        .filter(|path| path.is_absolute() && path != &glib::home_dir())
        .unwrap_or_else(|| glib::home_dir().join("Downloads"))
}

impl Downloads {
    pub fn new(
        feedback: &adw::ToastOverlay,
        preferences: PreferenceState,
        saved: impl Into<Store>,
    ) -> Rc<Self> {
        Self::in_directory(feedback, preferences, saved.into(), download_directory())
    }

    /// Saves files to `directory` instead of the user's download directory.
    fn in_directory(
        feedback: &adw::ToastOverlay,
        preferences: PreferenceState,
        saved: Store,
        directory: PathBuf,
    ) -> Rc<Self> {
        let list = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .css_classes(["boxed-list", "download-list"])
            .build();
        crate::a11y::name(&list, crate::i18n::tr("Downloads"));
        let empty = adw::StatusPage::builder()
            .icon_name("folder-download-symbolic")
            .title(crate::i18n::tr("No downloads"))
            .description(crate::i18n::tr("Files you download appear here"))
            .css_classes(["compact", "downloads-empty"])
            .build();
        list.set_placeholder(Some(&empty));
        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(420)
            // The rows take the focus and scroll it.
            .focusable(false)
            .child(&list)
            .build();
        let heading = gtk4::Label::builder()
            .label(crate::i18n::tr("Downloads"))
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["heading"])
            .build();
        let header_button = |icon: &str, tooltip: &str| {
            let button = gtk4::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .css_classes(["flat", "circular"])
                .build();
            button.update_property(&[gtk4::accessible::Property::Label(tooltip)]);
            button
        };
        let clear = header_button(
            "edit-clear-all-symbolic",
            crate::i18n::tr("Clear finished downloads"),
        );
        let open_dir = header_button(
            "folder-open-symbolic",
            crate::i18n::tr("Open downloads folder"),
        );
        let header = gtk4::Box::builder().spacing(4).margin_start(6).build();
        header.append(&heading);
        header.append(&clear);
        header.append(&open_dir);
        let content = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(10)
            .width_request(380)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        content.append(&header);
        content.append(&scroll);
        let popover = gtk4::Popover::builder()
            .child(&content)
            .css_classes(["downloads-popover"])
            .build();
        let button = gtk4::MenuButton::builder()
            .icon_name("folder-download-symbolic")
            .tooltip_text(crate::commands::tooltip("Downloads", "downloads"))
            .popover(&popover)
            .visible(false)
            .css_classes(["flat"])
            .build();
        button.update_property(&[gtk4::accessible::Property::Label(crate::i18n::tr(
            "Downloads",
        ))]);

        let (history, error) = DownloadList::open(saved);
        if let Some(error) = error {
            tracing::warn!("Could not read the download list: {error}");
        }
        let downloads = Rc::new(Self {
            button,
            popover,
            list,
            clear,
            directory,
            preferences,
            history: RefCell::new(history),
            reserved: Default::default(),
            redirected: RefCell::new(None),
            rows: Default::default(),
            active: Cell::new(0),
            feedback: feedback.clone(),
            toast: Default::default(),
        });
        downloads.restore();
        let weak = Rc::downgrade(&downloads);
        downloads.list.connect_row_activated(move |_, activated| {
            if let Some(downloads) = weak.upgrade() {
                let row = downloads
                    .rows
                    .borrow()
                    .iter()
                    .find(|row| &row.row == activated)
                    .cloned();
                if let Some(row) = row {
                    downloads.open(&row, false);
                }
            }
        });

        let weak = Rc::downgrade(&downloads);
        open_dir.connect_clicked(move |_| {
            if let Some(downloads) = weak.upgrade() {
                downloads.popover.popdown();
                let _ = std::fs::create_dir_all(&downloads.directory);
                downloads.launch(&downloads.directory, false);
            }
        });
        let weak = Rc::downgrade(&downloads);
        downloads.clear.connect_clicked(move |_| {
            if let Some(downloads) = weak.upgrade() {
                downloads.clear_finished();
            }
        });
        downloads.refresh_button();
        downloads
    }

    /// Stops the downloads that are under way, as their Cancel buttons do.
    /// Returns how many there were.
    /// Has the next downloads saved to `directory`, or with nothing to
    /// the download directory again.
    pub fn save_to(&self, directory: Option<PathBuf>) {
        self.redirected.replace(directory);
    }

    /// Where the next download is saved.
    pub fn destination(&self) -> PathBuf {
        self.redirected
            .borrow()
            .clone()
            .unwrap_or_else(|| self.directory.clone())
    }

    pub fn cancel_all(&self) -> usize {
        let running: Vec<Rc<Row>> = self
            .rows
            .borrow()
            .iter()
            .filter(|row| !row.finished.get() && !row.failed.get())
            .cloned()
            .collect();
        for row in &running {
            row.cancel.emit_clicked();
        }
        running.len()
    }

    /// The downloads, newest first: file, source, state and what the
    /// list says about it.
    pub fn listing(&self) -> Vec<(Option<PathBuf>, String, &'static str, String)> {
        self.rows
            .borrow()
            .iter()
            .rev()
            .map(|row| {
                let state = match (row.failed.get(), row.finished.get()) {
                    (true, _) => "failed",
                    (false, true) => "finished",
                    (false, false) => "in progress",
                };
                (
                    row.path.borrow().clone(),
                    row.source.borrow().clone(),
                    state,
                    row.status.label().to_string(),
                )
            })
            .collect()
    }

    /// Shows the current shortcut in the tooltip.
    pub fn refresh_tooltip(&self) {
        self.button
            .set_tooltip_text(Some(&crate::commands::tooltip("Downloads", "downloads")));
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.button.upcast_ref()
    }

    pub fn show(&self) {
        self.button.set_visible(true);
        self.button.popup();
    }

    pub fn attach(self: &Rc<Self>, session: &NetworkSession) {
        self.attach_session(session, true);
    }

    /// Tracks the downloads of a private session. The files are kept, but
    /// the list saved in the profile does not name them or their source.
    pub fn attach_private(self: &Rc<Self>, session: &NetworkSession) {
        self.attach_session(session, false);
    }

    fn attach_session(self: &Rc<Self>, session: &NetworkSession, remember: bool) {
        let weak = Rc::downgrade(self);
        session.connect_download_started(move |_, download| {
            if let Some(downloads) = weak.upgrade() {
                downloads.track(download, remember);
            }
        });
    }

    /// Shows the downloads saved by earlier runs.
    fn restore(self: &Rc<Self>) {
        let records = self.history.borrow().records().to_vec();
        for record in records.iter().rev() {
            let row = self.add_row();
            row.set_name(&record.path);
            *row.path.borrow_mut() = Some(record.path.clone());
            *row.source.borrow_mut() = record.source.clone();
            row.finished.set(true);
            let when = glib::DateTime::from_unix_local(record.finished)
                .ok()
                .and_then(|time| time.format("%e %b").ok())
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            match record.outcome {
                DownloadOutcome::Completed if record.path.exists() => {
                    row.finish(format!("{} · {when}", glib::format_size(record.size)));
                    row.ready();
                }
                DownloadOutcome::Completed => row.finish(
                    crate::i18n::tr("Deleted · {when}").replace("{when}", &when.to_string()),
                ),
                DownloadOutcome::Failed => {
                    row.failed.set(true);
                    row.finish(
                        crate::i18n::tr("Failed · {when}").replace("{when}", &when.to_string()),
                    );
                }
                DownloadOutcome::Cancelled => {
                    row.failed.set(true);
                    row.finish(
                        crate::i18n::tr("Cancelled · {when}").replace("{when}", &when.to_string()),
                    );
                }
            }
        }
        if !records.is_empty() {
            self.button.set_visible(true);
        }
    }

    fn add_row(self: &Rc<Self>) -> Rc<Row> {
        let row = Rc::new(Row::new());
        self.list.prepend(&row.row);
        let weak = Rc::downgrade(self);
        let weak_row = Rc::downgrade(&row);
        row.folder.connect_clicked(move |_| {
            if let (Some(downloads), Some(row)) = (weak.upgrade(), weak_row.upgrade()) {
                downloads.open(&row, true);
            }
        });
        self.rows.borrow_mut().push(row.clone());
        row
    }

    /// Opens a finished download, or its folder.
    fn open(&self, row: &Row, folder: bool) {
        if !row.openable() {
            return;
        }
        if let Some(path) = row.path.borrow().as_ref() {
            self.popover.popdown();
            self.launch(path, folder);
        }
    }

    fn track(self: &Rc<Self>, download: &Download, remember: bool) {
        let row = self.add_row();
        row.remember.set(remember);
        if let Some(uri) = download.request().and_then(|request| request.uri()) {
            *row.source.borrow_mut() = uri.to_string();
        }
        self.active.set(self.active.get() + 1);
        // Reveal the button without opening the popover, which would take
        // keyboard focus away from the page.
        self.button.set_visible(true);
        self.refresh_button();

        let weak = Rc::downgrade(self);
        let weak_row = Rc::downgrade(&row);
        download.connect_decide_destination(move |download, suggested| {
            let (Some(downloads), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                return false;
            };
            let directory = downloads.destination();
            if let Err(error) = std::fs::create_dir_all(&directory) {
                tracing::warn!("Could not create the download directory: {error}");
            }
            // A client that named a directory gets no question: nobody
            // may be there to answer it.
            if downloads.redirected.borrow().is_none()
                && preferences::current(&downloads.preferences).ask_download_location
            {
                downloads.choose_destination(download, &row, suggested);
                return true;
            }
            let path = unique_destination(&directory, suggested, |path| {
                downloads.reserved.borrow().contains(path)
            });
            downloads.start(download, &row, path, false)
        });

        let weak_row = Rc::downgrade(&row);
        download.connect_received_data(move |download, _| {
            if let Some(row) = weak_row.upgrade() {
                row.progressed(download);
            }
        });

        let weak = Rc::downgrade(self);
        let weak_row = Rc::downgrade(&row);
        download.connect_failed(move |download, error| {
            if let (Some(downloads), Some(row)) = (weak.upgrade(), weak_row.upgrade()) {
                row.failed.set(true);
                let cancelled = error.matches(webkit6::DownloadError::CancelledByUser);
                row.finish(if cancelled {
                    crate::i18n::tr("Cancelled").to_owned()
                } else {
                    crate::i18n::tr("Failed: {error}").replace("{error}", error.message())
                });
                let outcome = if cancelled {
                    DownloadOutcome::Cancelled
                } else {
                    tracing::warn!("Download failed");
                    downloads.toast(
                        &crate::i18n::tr("Download failed: {file}")
                            .replace("{file}", row.name.label().as_ref()),
                        None,
                    );
                    DownloadOutcome::Failed
                };
                downloads.remember(&row, download, outcome);
            }
        });

        let weak = Rc::downgrade(self);
        let weak_row = Rc::downgrade(&row);
        download.connect_finished(move |download| {
            let (Some(downloads), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                return;
            };
            row.finished.set(true);
            downloads
                .active
                .set(downloads.active.get().saturating_sub(1));
            downloads.refresh_button();
            if let Some(path) = row.path.borrow().as_ref() {
                downloads.reserved.borrow_mut().remove(path);
            }
            if row.failed.get() {
                return;
            }
            let size = glib::format_size(download.received_data_length());
            row.finish(crate::i18n::tr("Completed · {size}").replace("{size}", size.as_ref()));
            row.ready();
            downloads.remember(&row, download, DownloadOutcome::Completed);
            let path = row.path.borrow().clone();
            if let Some(path) = path {
                tracing::info!("Download finished");
                downloads.toast(
                    &crate::i18n::tr("Downloaded {file}")
                        .replace("{file}", row.name.label().as_ref()),
                    Some(path),
                );
            }
        });

        let weak_download = download.downgrade();
        row.cancel.connect_clicked(move |_| {
            if let Some(download) = weak_download.upgrade() {
                download.cancel();
            }
        });
    }

    /// Asks for a destination. WebKit waits until one is set.
    fn choose_destination(self: &Rc<Self>, download: &Download, row: &Rc<Row>, suggested: &str) {
        let dialog = gtk4::FileDialog::builder()
            .title(crate::i18n::tr("Save File"))
            .accept_label(crate::i18n::tr("Save"))
            .modal(true)
            .initial_folder(&gio::File::for_path(&self.directory))
            .initial_name(safe_file_name(suggested))
            .build();
        let window = self.window();
        let weak = Rc::downgrade(self);
        let weak_row = Rc::downgrade(row);
        let download = download.clone();
        dialog.save(window.as_ref(), gio::Cancellable::NONE, move |result| {
            let (Some(downloads), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                download.cancel();
                return;
            };
            match result.ok().and_then(|file| file.path()) {
                // The dialog already confirmed replacing an existing file.
                Some(path) => {
                    if !downloads.start(&download, &row, path, true) {
                        download.cancel();
                    }
                }
                None => download.cancel(),
            }
        });
    }

    fn start(&self, download: &Download, row: &Row, path: PathBuf, overwrite: bool) -> bool {
        let Some(destination) = path.to_str() else {
            tracing::warn!("Download destination is not valid UTF-8");
            return false;
        };
        self.reserved.borrow_mut().insert(path.clone());
        row.set_name(&path);
        download.set_allow_overwrite(overwrite);
        download.set_destination(destination);
        *row.path.borrow_mut() = Some(path);
        true
    }

    fn remember(&self, row: &Row, download: &Download, outcome: DownloadOutcome) {
        if !row.remember.get() {
            return;
        }
        let Some(path) = row.path.borrow().clone() else {
            return;
        };
        let record = DownloadRecord {
            path,
            source: row.source.borrow().clone(),
            size: download.received_data_length(),
            finished: glib::real_time() / 1_000_000,
            outcome,
        };
        if let Err(error) = self.history.borrow_mut().push(record) {
            tracing::warn!("Could not save the download list: {error}");
        }
    }

    pub fn clear_finished(&self) {
        let mut rows = self.rows.borrow_mut();
        rows.retain(|row| {
            if row.finished.get() {
                self.list.remove(&row.row);
                false
            } else {
                true
            }
        });
        if let Err(error) = self.history.borrow_mut().clear() {
            tracing::warn!("Could not clear the download list: {error}");
        }
        drop(rows);
        self.refresh_button();
    }

    fn refresh_button(&self) {
        let active = self.active.get() > 0;
        if active {
            self.button.add_css_class("downloads-active");
        } else {
            self.button.remove_css_class("downloads-active");
        }
        self.clear
            .set_sensitive(self.rows.borrow().iter().any(|row| row.finished.get()));
    }

    fn toast(self: &Rc<Self>, title: &str, open: Option<PathBuf>) {
        let toast = adw::Toast::new(title);
        if let Some(path) = open {
            toast.set_button_label(Some(crate::i18n::tr("Open")));
            let weak = Rc::downgrade(self);
            toast.connect_button_clicked(move |_| {
                if let Some(downloads) = weak.upgrade() {
                    downloads.launch(&path, false);
                }
            });
        }
        // Replace the previous download toast so queued toasts never go stale.
        if let Some(previous) = self.toast.replace(Some(toast.clone())) {
            previous.dismiss();
        }
        self.feedback.add_toast(toast);
    }

    fn window(&self) -> Option<gtk4::Window> {
        self.feedback
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
    }

    fn launch(&self, path: &Path, containing_folder: bool) {
        let launcher = gtk4::FileLauncher::new(Some(&gio::File::for_path(path)));
        let window = self.window();
        let report = |result: Result<(), glib::Error>| {
            if let Err(error) = result
                && !error.matches(gtk4::DialogError::Dismissed)
            {
                tracing::warn!("Could not open the download");
            }
        };
        if containing_folder {
            launcher.open_containing_folder(window.as_ref(), gio::Cancellable::NONE, report);
        } else {
            launcher.launch(window.as_ref(), gio::Cancellable::NONE, report);
        }
    }
}

impl Row {
    fn new() -> Self {
        let name = gtk4::Label::builder()
            .label(crate::i18n::tr("Starting download…"))
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::Middle)
            .css_classes(["download-name"])
            .build();
        let status = gtk4::Label::builder()
            .xalign(0.0)
            .css_classes(["caption", "secondary-text", "numeric"])
            .build();
        let progress = gtk4::ProgressBar::builder()
            .css_classes(["download-progress"])
            .build();
        let text = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(3)
            .hexpand(true)
            .valign(gtk4::Align::Center)
            .build();
        text.append(&name);
        text.append(&status);
        text.append(&progress);
        let icon = gtk4::Image::builder()
            .icon_name("folder-download-symbolic")
            .pixel_size(24)
            .css_classes(["download-icon"])
            .build();
        let button = |icon: &str, tooltip: &str, visible: bool| {
            let button = gtk4::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .valign(gtk4::Align::Center)
                .css_classes(["flat", "circular"])
                .visible(visible)
                .build();
            button.update_property(&[gtk4::accessible::Property::Label(tooltip)]);
            button
        };
        let cancel = button(
            "process-stop-symbolic",
            crate::i18n::tr("Cancel download"),
            true,
        );
        let folder = button(
            "folder-open-symbolic",
            crate::i18n::tr("Show in folder"),
            false,
        );
        let layout = gtk4::Box::builder()
            .spacing(12)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(8)
            .build();
        layout.append(&icon);
        layout.append(&text);
        layout.append(&cancel);
        layout.append(&folder);
        let row = gtk4::ListBoxRow::builder()
            .activatable(false)
            .child(&layout)
            .css_classes(["download-row"])
            .build();
        Self {
            row,
            icon,
            name,
            status,
            progress,
            cancel,
            folder,
            path: Default::default(),
            source: Default::default(),
            failed: Cell::new(false),
            finished: Cell::new(false),
            remember: Cell::new(true),
        }
    }

    fn set_name(&self, path: &Path) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.name.set_label(&name);
        self.row.set_tooltip_text(Some(&path.display().to_string()));
        let (content_type, _) = gio::content_type_guess(Some(path), None);
        self.icon
            .set_from_gicon(&gio::content_type_get_symbolic_icon(&content_type));
    }

    fn progressed(&self, download: &Download) {
        let received = download.received_data_length();
        let total = download
            .response()
            .map_or(0, |response| response.content_length());
        let text = if total > 0 {
            format!(
                "{} {} {}",
                glib::format_size(received),
                crate::i18n::tr("of"),
                glib::format_size(total)
            )
        } else {
            glib::format_size(received).to_string()
        };
        self.status.set_label(&text);
        if total > 0 {
            self.progress.set_fraction(download.estimated_progress());
        } else {
            self.progress.pulse();
        }
    }

    /// A finished file on disk: the row opens it and shows its folder.
    fn ready(&self) {
        self.folder.set_visible(true);
        self.row.set_activatable(true);
        self.row.set_tooltip_text(
            self.path
                .borrow()
                .as_ref()
                .map(|path| {
                    crate::i18n::tr("Open {path}").replace("{path}", &path.display().to_string())
                })
                .as_deref(),
        );
    }

    fn openable(&self) -> bool {
        self.row.is_activatable()
    }

    fn finish(&self, status: String) {
        self.status.set_label(&status);
        self.progress.set_visible(false);
        self.cancel.set_visible(false);
        if self.failed.get() {
            self.row.add_css_class("download-failed");
            self.name.add_css_class("secondary-text");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitter_core::config::ConfigStore;

    #[test]
    fn download_directory_is_absolute() {
        let directory = download_directory();
        assert!(directory.is_absolute(), "{}", directory.display());
    }

    #[gtk4::test]
    fn the_status_and_a_failed_name_are_readable() {
        let _guard = crate::test_support::gtk_lock();
        // Colors do not depend on the display; popovers do not map on a
        // headless Weston without a seat, so the measure runs on X11.
        if crate::test_support::skipped_on_wayland("contrast is measured on X11") {
            return;
        }
        adw::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let list_path = dir.path().join("downloads.json");
        let existing = dir.path().join("report.pdf");
        std::fs::write(&existing, b"hello").unwrap();
        let (mut history, _) = DownloadList::open(list_path.clone());
        for (path, outcome) in [
            (existing, DownloadOutcome::Completed),
            (dir.path().join("failed.zip"), DownloadOutcome::Failed),
        ] {
            history
                .push(DownloadRecord {
                    path,
                    source: "https://example.test/file".into(),
                    size: 5,
                    finished: i64::MAX,
                    outcome,
                })
                .unwrap();
        }
        let preferences = Rc::new(RefCell::new(ConfigStore::open(
            dir.path().join("config.toml"),
        )));
        let downloads = Downloads::new(&adw::ToastOverlay::new(), preferences, list_path);
        let window = crate::contrast::in_window(downloads.widget());
        downloads.popover.popup();
        let shown = downloads.popover.clone();
        assert!(crate::test_support::wait_until(
            std::time::Duration::from_secs(5),
            || shown.is_mapped()
        ));
        crate::contrast::assert_secondary_text_readable("downloads", &downloads.list);
        downloads.popover.popdown();
        window.destroy();
    }

    #[gtk4::test]
    fn restores_outcomes_and_clears_only_finished_rows() {
        let _guard = crate::test_support::gtk_lock();
        adw::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let list_path = dir.path().join("downloads.json");
        let existing = dir.path().join("existing.txt");
        std::fs::write(&existing, b"hello").unwrap();
        let (mut history, error) = DownloadList::open(list_path.clone());
        assert!(error.is_none());
        for (path, outcome) in [
            (existing.clone(), DownloadOutcome::Completed),
            (dir.path().join("deleted.txt"), DownloadOutcome::Completed),
            (dir.path().join("failed.txt"), DownloadOutcome::Failed),
            (dir.path().join("cancelled.txt"), DownloadOutcome::Cancelled),
        ] {
            history
                .push(DownloadRecord {
                    path,
                    source: "https://example.test/file".into(),
                    size: 5,
                    finished: i64::MAX,
                    outcome,
                })
                .unwrap();
        }
        let preferences = Rc::new(RefCell::new(ConfigStore::open(
            dir.path().join("config.toml"),
        )));
        let downloads = Downloads::new(&adw::ToastOverlay::new(), preferences, list_path.clone());
        assert!(downloads.button.is_visible());
        assert!(downloads.clear.is_sensitive());
        let rows = downloads.rows.borrow();
        assert_eq!(rows.len(), 4);
        let completed = &rows[0];
        assert_eq!(completed.name.label(), "existing.txt");
        assert_eq!(
            completed.source.borrow().as_str(),
            "https://example.test/file"
        );
        assert!(completed.openable());
        assert!(completed.folder.property::<bool>("visible"));
        assert_eq!(
            completed.row.tooltip_text().as_deref(),
            Some(format!("Open {}", existing.display()).as_str())
        );
        assert!(rows[1].status.label().starts_with("Deleted"));
        assert!(!rows[1].openable());
        for (row, status) in [(&rows[2], "Failed"), (&rows[3], "Cancelled")] {
            assert!(row.status.label().starts_with(status));
            assert!(row.row.has_css_class("download-failed"));
            assert!(!row.openable());
            assert!(!row.folder.property::<bool>("visible"));
        }
        for row in rows.iter() {
            assert!(row.finished.get());
            assert!(!row.progress.property::<bool>("visible"));
            assert!(!row.cancel.property::<bool>("visible"));
        }
        drop(rows);

        let active = downloads.add_row();
        downloads.active.set(1);
        downloads.refresh_button();
        assert!(downloads.button.has_css_class("downloads-active"));
        downloads.clear_finished();
        assert_eq!(downloads.rows.borrow().len(), 1);
        assert!(Rc::ptr_eq(&downloads.rows.borrow()[0], &active));
        assert!(!downloads.clear.is_sensitive());
        assert!(downloads.button.has_css_class("downloads-active"));
        assert!(DownloadList::open(list_path).0.records().is_empty());
        downloads.active.set(0);
        downloads.refresh_button();
        assert!(!downloads.button.has_css_class("downloads-active"));
    }

    /// Answers every request on a loopback port with `response`. A stalled
    /// server then keeps the connection open without sending the rest.
    fn serve(response: Vec<u8>, stall: bool) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let response = response.clone();
                // One thread per connection: the engine may open several.
                std::thread::spawn(move || {
                    let mut request = [0u8; 2048];
                    if !matches!(stream.read(&mut request), Ok(read) if read > 0) {
                        return;
                    }
                    let _ = stream.write_all(&response);
                    if stall {
                        std::thread::sleep(std::time::Duration::from_secs(60));
                    }
                });
            }
        });
        format!("http://{address}")
    }

    #[gtk4::test]
    fn files_are_saved_with_safe_unique_names_and_failures_are_listed() {
        use crate::test_support::wait_until;
        use std::time::Duration;

        let _guard = crate::test_support::gtk_lock();
        adw::init().unwrap();
        let wait = Duration::from_secs(20);
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("saved");
        let list_path = dir.path().join("downloads.json");
        let preferences = Rc::new(RefCell::new(ConfigStore::open(
            dir.path().join("config.toml"),
        )));
        let downloads = Downloads::in_directory(
            &adw::ToastOverlay::new(),
            preferences,
            list_path.clone().into(),
            target.clone(),
        );
        assert!(!downloads.button.is_visible());
        assert!(!downloads.clear.is_sensitive());
        let session = NetworkSession::new_ephemeral();
        downloads.attach(&session);

        let server = serve(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
              Content-Disposition: attachment; filename=\"../../.report.txt\"\r\n\
              Content-Length: 5\r\nConnection: close\r\n\r\nhello"
                .to_vec(),
            false,
        );
        for expected in ["report.txt", "report (1).txt"] {
            let finished = downloads.rows.borrow().len();
            let _download = session.download_uri(&format!("{server}/file"));
            assert!(
                wait_until(wait, || {
                    let rows = downloads.rows.borrow();
                    rows.len() == finished + 1 && rows[finished].finished.get()
                }),
                "{expected} did not finish"
            );
            let rows = downloads.rows.borrow();
            let row = &rows[finished];
            assert!(!row.failed.get(), "{}", row.status.label());
            assert_eq!(row.name.label(), expected);
            assert_eq!(
                row.path.borrow().as_deref(),
                Some(target.join(expected).as_path())
            );
            assert!(
                row.status.label().starts_with("Completed"),
                "{}",
                row.status.label()
            );
            assert!(row.openable());
            assert_eq!(std::fs::read(target.join(expected)).unwrap(), b"hello");
        }
        assert!(downloads.button.is_visible());
        assert!(downloads.clear.is_sensitive());
        assert_eq!(downloads.active.get(), 0);
        assert!(downloads.reserved.borrow().is_empty());
        assert!(!downloads.button.has_css_class("downloads-active"));

        // A download that stalls can be cancelled from its row.
        let mut partial = b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
              Content-Disposition: attachment; filename=\"cut.bin\"\r\n\
              Content-Length: 4000000\r\n\r\n"
            .to_vec();
        partial.resize(partial.len() + 256 * 1024, b'x');
        let stalled = serve(partial, true);
        let _download = session.download_uri(&format!("{stalled}/cut"));
        assert!(wait_until(wait, || {
            let rows = downloads.rows.borrow();
            rows.len() == 3 && rows[2].path.borrow().is_some()
        }));
        assert_eq!(downloads.active.get(), 1);
        assert!(downloads.button.has_css_class("downloads-active"));
        let cancel = downloads.rows.borrow()[2].cancel.clone();
        cancel.emit_clicked();
        assert!(wait_until(wait, || downloads.rows.borrow()[2]
            .finished
            .get()));
        {
            let rows = downloads.rows.borrow();
            assert!(rows[2].failed.get());
            assert_eq!(rows[2].status.label(), "Cancelled");
            assert!(!rows[2].openable());
        }
        assert_eq!(downloads.active.get(), 0);

        let (stored, error) = DownloadList::open(list_path);
        assert!(error.is_none());
        let outcomes: Vec<_> = stored
            .records()
            .iter()
            .map(|record| {
                (
                    record
                        .path
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .to_owned(),
                    record.outcome,
                    record.size,
                )
            })
            .collect();
        // The list is stored newest first.
        assert_eq!(outcomes[0].0, "cut.bin");
        assert_eq!(outcomes[0].1, DownloadOutcome::Cancelled);
        assert_eq!(
            outcomes[1..],
            [
                ("report (1).txt".to_owned(), DownloadOutcome::Completed, 5),
                ("report.txt".to_owned(), DownloadOutcome::Completed, 5),
            ]
        );

        downloads.clear_finished();
        assert!(downloads.rows.borrow().is_empty());
        assert!(!downloads.clear.is_sensitive());
        // Clearing the list keeps the files.
        assert!(target.join("report.txt").exists());
    }
}
