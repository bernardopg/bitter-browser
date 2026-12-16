//! Input from an automation client: clicks, keys, typing, dragging, forms
//! and uploads.
//!
//! In headless mode the browser has a display of its own, and input goes
//! through the display server as a person's would: pages see trusted
//! events, `:hover` applies, and a click counts as a user gesture. On a
//! display that a person uses, the pointer and the keyboard are theirs,
//! so input is made by a script in the page instead.

use super::Browser;
use super::automation::{ACTION_START, HANDLED_START, InputWatch, failed, page_call, pause};
use crate::automation::xinput::{XInput, x_key_name};
use crate::webview::tab::{Tab, TabView};
use bitter_agent::base64;
use bitter_agent::protocol::{
    Call, DEFAULT_TIMEOUT_MS, ErrorKind, MAX_UPLOAD_BYTES, RpcError, Target,
};
use gtk4::prelude::*;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use webkit6::prelude::*;

/// How long the page gets to handle one step of input.
const STEP: Duration = Duration::from_millis(40);
/// How long the page gets to react before the browser asks what happened.
const REACTION: Duration = Duration::from_millis(120);
/// How long the pointer rests where it moved before a button is pressed.
const POINTER_REST: Duration = Duration::from_millis(10);
/// How long the page gets to say whether the input led away.
const OUTCOME_TIMEOUT_MS: u64 = 2000;
/// How long real input gets to reach the page and be handled. It takes
/// milliseconds; a busy computer can need much longer, and the browser
/// does not look at the page before it was handled (see `page_handled`).
/// Only input that no event of the page follows, such as a click that a
/// disabled button swallows, waits this long.
const HANDLED_LIMIT: Duration = Duration::from_secs(2);
/// How often the browser looks whether the page reported the input.
const HANDLED_POLL: Duration = Duration::from_millis(4);

/// How input reaches pages, for the whole window.
#[derive(Default)]
pub(super) struct InputState {
    /// Whether the display is the browser's own, so real input may be
    /// sent.
    pub(super) real: Cell<bool>,
    /// The connection for real input, once it was needed.
    connection: RefCell<Option<Option<Rc<XInput>>>>,
    /// The folder whose files a client may give to pages.
    pub(super) uploads: RefCell<Option<PathBuf>>,
    /// Where the pointer was put last, in CSS pixels of a tab's page
    /// area, for videos to show it.
    pub(super) pointer: RefCell<Option<(String, f64, f64)>>,
    /// The files the next file chooser of a page gets, during an upload;
    /// set to None once it got them.
    pub(super) chooser_files: RefCell<Option<Vec<String>>>,
    /// When and where on the screen the last real click ended.
    last_click: Cell<Option<(std::time::Instant, i32, i32)>>,
}

impl InputState {
    /// How long to wait before a click at this place on the screen, so
    /// the display does not count it with the last one as a double click.
    fn double_click_wait(&self, x: i32, y: i32) -> Option<Duration> {
        let (when, last_x, last_y) = self.last_click.get()?;
        let settings = gtk4::Settings::default()?;
        let time = Duration::from_millis(settings.gtk_double_click_time().max(0) as u64);
        let distance = settings.gtk_double_click_distance().max(0);
        let near = (x - last_x).abs() <= distance && (y - last_y).abs() <= distance;
        // A little more than the display's time, which it measures from
        // the press.
        let wanted = time + Duration::from_millis(20);
        (near && when.elapsed() < wanted).then(|| wanted - when.elapsed())
    }
}

/// How long the engine may take to open the file chooser of a click.
const CHOOSER_WAIT: Duration = Duration::from_secs(3);

/// The MIME type of a file by its name, for the common ones.
fn mime_of(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension.to_ascii_lowercase().as_str() {
        "txt" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// A key such as `Control+a` as X key names: the key, then its modifiers.
fn x_keys(key: &str) -> Option<(String, Vec<String>)> {
    let mut parts: Vec<&str> = if key.chars().count() > 1 {
        key.split('+').collect()
    } else {
        vec![key]
    };
    let last = match parts.pop()? {
        // `Control++` ends in the plus key.
        "" => "+",
        last => last,
    };
    let alias = |name: &str| match name {
        "Space" => " ".to_owned(),
        "Esc" => "Escape".to_owned(),
        "Return" => "Enter".to_owned(),
        "Ctrl" => "Control".to_owned(),
        "Cmd" => "Meta".to_owned(),
        other => other.to_owned(),
    };
    let modifiers = parts
        .iter()
        .filter(|part| !part.is_empty())
        .map(|part| {
            let name = alias(part);
            ["Control", "Shift", "Alt", "Meta"]
                .contains(&name.as_str())
                .then(|| x_key_name(&name))
                .flatten()
        })
        .collect::<Option<Vec<_>>>()?;
    Some((x_key_name(&alias(last))?, modifiers))
}

impl Browser {
    /// The connection for real input, when this window may use it.
    fn real_input(&self) -> Option<Rc<XInput>> {
        if !self.agent.input.real.get() {
            return None;
        }
        self.agent
            .input
            .connection
            .borrow_mut()
            .get_or_insert_with(|| {
                let opened = XInput::open().map(Rc::new);
                if opened.is_none() {
                    tracing::warn!("Real input is not available: using page scripts");
                }
                opened
            })
            .clone()
    }

    /// Where a place of the page area is on the screen. The browser's own
    /// display has no window manager, so the window is at its origin.
    fn screen_point(&self, view: &TabView, x: f64, y: f64) -> Option<(i32, i32)> {
        let window = self.window.upgrade()?;
        let zoom = view.web.zoom_level();
        let place = gtk4::graphene::Point::new((x * zoom) as f32, (y * zoom) as f32);
        let place = view.web.compute_point(&window, &place)?;
        let (left, top) = window.surface_transform();
        let scale = f64::from(window.scale_factor());
        Some((
            ((f64::from(place.x()) + left) * scale) as i32,
            ((f64::from(place.y()) + top) * scale) as i32,
        ))
    }

    /// Finds a target for real input: its place on the screen and what it
    /// is.
    async fn locate(
        &self,
        view: &TabView,
        target: &Target,
        covered: bool,
    ) -> Result<((i32, i32), String), RpcError> {
        let found = page_call(
            view,
            "locate",
            json!({ "target": target.to_json(), "covered": covered }),
            DEFAULT_TIMEOUT_MS,
        )
        .await?;
        let (x, y) = (
            found["x"].as_f64().unwrap_or(0.0),
            found["y"].as_f64().unwrap_or(0.0),
        );
        let place = self
            .screen_point(view, x, y)
            .ok_or_else(|| failed(ErrorKind::Internal, "The window is gone."))?;
        if let Some(tab) = self.tab_of_view(view) {
            self.agent.input.pointer.replace(Some((tab, x, y)));
        }
        Ok((
            place,
            found["what"].as_str().unwrap_or("element").to_owned(),
        ))
    }

    /// The page for real input: on screen, with the connection.
    async fn real_page(
        self: &Rc<Self>,
        tab: Option<&str>,
    ) -> Result<(Rc<Tab>, Rc<TabView>, Option<Rc<XInput>>), RpcError> {
        let (tab, view) = self.agent_page(tab).await?;
        let input = self.real_input();
        if input.is_some() && !self.on_screen(&tab) {
            self.select_id(&tab.id);
            pause(REACTION).await;
        }
        Ok((tab, view, input))
    }

    /// Waits until the page has handled `count` real input events of
    /// `kind` (`mouseup` or `keyup`) since `watch` was made, for at most
    /// `limit`. Says whether it did: the page then also knows whether its
    /// listeners started a navigation, so the browser need not wait to
    /// see one begin. A button's release is followed at once by its
    /// click, whose listeners have run when the page reports the release.
    ///
    /// The page reports each event itself; the browser asks it nothing
    /// in the meantime. A script the browser runs in the page between
    /// the press and the click takes the click's user activation away,
    /// and the engine then refuses what the click's listener asks for
    /// that needs a person's gesture, such as a notification permission.
    /// Asking the page every few milliseconds did that whenever the
    /// input took longer than a moment to arrive, as on a busy computer.
    async fn page_handled(
        view: &TabView,
        watch: &InputWatch,
        kind: &str,
        count: usize,
        limit: Duration,
    ) -> bool {
        let began = std::time::Instant::now();
        let before = watch.input_seen(kind);
        loop {
            if watch.load_began() {
                // The input led away: the new page is what to wait for.
                return true;
            }
            let seen = view.agent.get().map_or(0, |log| log.input_seen(kind));
            if seen.saturating_sub(before) >= count as u64 {
                return true;
            }
            if began.elapsed() >= limit {
                return false;
            }
            pause(HANDLED_POLL).await;
        }
    }

    /// After real input: whether a click or a form led away, then the
    /// wait for the new page. `handled` says that the page handled the
    /// input (see `page_handled`); otherwise the caller waited a fixed
    /// time, and a navigation by script gets longer to begin.
    async fn finish_real(
        self: &Rc<Self>,
        tab: &Tab,
        view: &TabView,
        watch: InputWatch,
        result: Value,
        handled: bool,
    ) -> Value {
        let navigates = watch.load_began()
            // A page that is being replaced may never answer.
            || page_call(view, "outcome", json!({}), OUTCOME_TIMEOUT_MS)
                .await
                // The page that would answer is gone: a new one loads.
                .map_or(true, |outcome| outcome["navigates"] == true);
        let grace = if handled { HANDLED_START } else { ACTION_START };
        self.end_input(tab, watch, result, navigates, grace).await
    }

    /// Gives the keyboard to an element of the page, or keeps it where
    /// it is. Returns what has it.
    async fn real_focus(
        &self,
        view: &TabView,
        input: &XInput,
        target: Option<&Target>,
    ) -> Result<String, RpcError> {
        let focused = page_call(
            view,
            "focus",
            json!({ "target": target.map(Target::to_json) }),
            DEFAULT_TIMEOUT_MS,
        )
        .await?;
        if let Some((x, y)) = self.screen_point(view, 1.0, 1.0) {
            input.focus_at(x, y);
        }
        view.web.grab_focus();
        pause(STEP).await;
        Ok(focused["what"].as_str().unwrap_or("page").to_owned())
    }

    /// The real paths of the files of an upload, each in the granted
    /// folder, and their size together.
    fn upload_paths(&self, files: &[String]) -> Result<(Vec<PathBuf>, u64), RpcError> {
        // With the grant, any file the person can read may be given.
        let anywhere = self.granted(bitter_agent::protocol::Grant::Uploads);
        let root = match self.agent.input.uploads.borrow().clone() {
            Some(root) => root,
            None if anywhere => std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            None => {
                return Err(failed(
                    ErrorKind::ForbiddenAddress,
                    "No upload folder was granted. Start the browser with --uploads DIR; only \
                     files of that folder can be given to pages.",
                ));
            }
        };
        let mut total = 0;
        let mut read = Vec::new();
        for name in files {
            let asked = PathBuf::from(name);
            let path = if asked.is_absolute() {
                asked
            } else {
                root.join(asked)
            };
            // The real place of the file decides: a link out of the
            // folder does not count as inside it.
            let real = path.canonicalize().map_err(|error| {
                failed(
                    ErrorKind::InvalidParams,
                    format!("The file {name} cannot be read: {error}"),
                )
            })?;
            if !(anywhere || real.starts_with(&root)) || !real.is_file() {
                return Err(failed(
                    ErrorKind::ForbiddenAddress,
                    format!(
                        "{name} is not a file of the upload folder {}.",
                        root.display()
                    ),
                ));
            }
            total += real.metadata().map_or(0, |meta| meta.len());
            read.push(real);
        }
        Ok((read, total))
    }

    /// The files of an upload, read into memory for the page script: the
    /// way when the engine opens no file chooser.
    fn upload_files(paths: &[PathBuf], total: u64) -> Result<Vec<Value>, RpcError> {
        if total > MAX_UPLOAD_BYTES {
            return Err(failed(
                ErrorKind::TooLarge,
                format!(
                    "The files are larger than {} MiB together, and the field opens no file \
                     chooser that could take them from the disk.",
                    MAX_UPLOAD_BYTES / 1024 / 1024
                ),
            ));
        }
        paths
            .iter()
            .map(|path| {
                let bytes = std::fs::read(path).map_err(|error| {
                    failed(
                        ErrorKind::InvalidParams,
                        format!("The file {} cannot be read: {error}", path.display()),
                    )
                })?;
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok(json!({
                    "name": file_name,
                    "mime": mime_of(&file_name),
                    "base64": base64::encode(&bytes),
                }))
            })
            .collect()
    }

    /// Gives files to a file field through the engine's own file chooser:
    /// the field is clicked, and the chooser it opens gets the paths. The
    /// engine reads the files from the disk, whatever their size, and the
    /// page gets the events a person's choice makes. Falls back to the page
    /// script when the field opens no chooser.
    async fn upload(
        self: &Rc<Self>,
        tab: &Tab,
        view: &TabView,
        target: &Target,
        files: &[String],
    ) -> Result<Value, RpcError> {
        let (paths, total) = self.upload_paths(files)?;
        let opened = page_call(
            view,
            "open_chooser",
            json!({ "target": target.to_json(), "count": paths.len(), "check": true }),
            DEFAULT_TIMEOUT_MS,
        )
        .await?;
        let named: Vec<String> = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        self.agent.input.chooser_files.replace(Some(named));
        page_call(
            view,
            "open_chooser",
            json!({ "target": target.to_json(), "count": paths.len() }),
            DEFAULT_TIMEOUT_MS,
        )
        .await?;
        let began = std::time::Instant::now();
        while self.agent.input.chooser_files.borrow().is_some() && began.elapsed() < CHOOSER_WAIT {
            pause(Duration::from_millis(20)).await;
        }
        if self.agent.input.chooser_files.take().is_none() {
            // The engine gives the field its files, and the page its
            // events, a moment after the chooser closed.
            let began = std::time::Instant::now();
            while began.elapsed() < CHOOSER_WAIT {
                let now = page_call(
                    view,
                    "open_chooser",
                    json!({ "target": target.to_json(), "count": paths.len(), "check": true }),
                    DEFAULT_TIMEOUT_MS,
                )
                .await?;
                if now["files"].as_u64() == Some(paths.len() as u64) {
                    break;
                }
                pause(Duration::from_millis(20)).await;
            }
            // The page's own change handler runs in the next task.
            pause(Duration::from_millis(50)).await;
            let names: Vec<String> = paths
                .iter()
                .filter_map(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .collect();
            return Ok(json!({
                "message": format!(
                    "Gave {} to the {}.",
                    names.join(", "),
                    opened["what"].as_str().unwrap_or("file field")
                ),
                "bytes": total,
                "through": "file chooser",
            }));
        }
        let files = Self::upload_files(&paths, total)?;
        self.agent_input(
            tab,
            view,
            "upload",
            json!({ "target": target.to_json(), "files": files }),
        )
        .await
    }

    /// Runs a call that gives input to a page.
    pub(super) async fn automate_input(self: &Rc<Self>, call: Call) -> Result<Value, RpcError> {
        match call {
            Call::Click {
                tab,
                target,
                double,
            } => {
                let (tab, view, input) = self.real_page(tab.as_deref()).await?;
                let Some(input) = input else {
                    return self
                        .agent_input(
                            &tab,
                            &view,
                            "click",
                            json!({ "target": target.to_json(), "double": double }),
                        )
                        .await;
                };
                let ((x, y), what) = self.locate(&view, &target, true).await?;
                let watch = self.begin_input(&view);
                // A click soon after another at the same place would be
                // the second half of a double click.
                if let Some(wait) = self.agent.input.double_click_wait(x, y) {
                    pause(wait).await;
                }
                input.move_to(x, y);
                // A double click keeps the pace the display needs to see
                // two clicks and then a double one.
                pause(if double { STEP } else { POINTER_REST }).await;
                let clicks = if double { 2 } else { 1 };
                for _ in 0..clicks {
                    input.button(1, true);
                    input.button(1, false);
                    if double {
                        pause(STEP).await;
                    }
                }
                self.agent
                    .input
                    .last_click
                    .set(Some((std::time::Instant::now(), x, y)));
                let handled =
                    Self::page_handled(&view, &watch, "mouseup", clicks, HANDLED_LIMIT).await;
                let message = if double {
                    format!("Double-clicked the {what}.")
                } else {
                    format!("Clicked the {what}.")
                };
                Ok(self
                    .finish_real(&tab, &view, watch, json!({ "message": message }), handled)
                    .await)
            }
            Call::Hover { tab, target } => {
                let (tab, view, input) = self.real_page(tab.as_deref()).await?;
                let Some(input) = input else {
                    return self
                        .agent_input(&tab, &view, "hover", json!({ "target": target.to_json() }))
                        .await;
                };
                let ((x, y), what) = self.locate(&view, &target, false).await?;
                let watch = self.begin_input(&view);
                input.move_to(x, y);
                pause(REACTION).await;
                let message = format!("Moved the pointer over the {what}.");
                Ok(self
                    .finish_real(&tab, &view, watch, json!({ "message": message }), false)
                    .await)
            }
            Call::Drag { tab, from, to } => {
                let (tab, view, input) = self.real_page(tab.as_deref()).await?;
                let Some(input) = input else {
                    return self
                        .agent_input(
                            &tab,
                            &view,
                            "drag",
                            json!({ "from": from.to_json(), "to": to.to_json() }),
                        )
                        .await;
                };
                let (start, what) = self.locate(&view, &from, true).await?;
                let watch = self.begin_input(&view);
                input.move_to(start.0, start.1);
                pause(STEP).await;
                input.button(1, true);
                pause(STEP).await;
                // The pointer is released whatever happens next.
                let end = self.locate(&view, &to, false).await;
                if let Ok((end, _)) = &end {
                    // A drag begins after the pointer moved some way.
                    for step in 1..=8 {
                        input.move_to(
                            start.0 + (end.0 - start.0) * step / 8,
                            start.1 + (end.1 - start.1) * step / 8,
                        );
                        pause(STEP).await;
                    }
                }
                input.button(1, false);
                let (_, where_to) = end?;
                pause(REACTION).await;
                let message = format!("Dragged the {what} to the {where_to}.");
                Ok(self
                    .finish_real(&tab, &view, watch, json!({ "message": message }), false)
                    .await)
            }
            Call::Press { tab, key, target } => {
                let (tab, view, input) = self.real_page(tab.as_deref()).await?;
                let script = json!({ "key": key, "target": target.as_ref().map(Target::to_json) });
                let Some((input, (name, modifiers))) = input.zip(x_keys(&key)) else {
                    return self.agent_input(&tab, &view, "press", script).await;
                };
                if !input.has_key(&name) {
                    return self.agent_input(&tab, &view, "press", script).await;
                }
                let what = self.real_focus(&view, &input, target.as_ref()).await?;
                let watch = self.begin_input(&view);
                let modifiers: Vec<&str> = modifiers.iter().map(String::as_str).collect();
                input.key(&name, &modifiers);
                let handled = Self::page_handled(&view, &watch, "keyup", 1, HANDLED_LIMIT).await;
                let message = format!("Pressed {key} on the {what}.");
                Ok(self
                    .finish_real(&tab, &view, watch, json!({ "message": message }), handled)
                    .await)
            }
            Call::Type { tab, target, text } => {
                let (tab, view, input) = self.real_page(tab.as_deref()).await?;
                let script =
                    json!({ "text": text, "target": target.as_ref().map(Target::to_json) });
                let keys: Option<Vec<String>> = text
                    .chars()
                    .map(|character| match character {
                        '\n' => x_key_name("Enter"),
                        other => x_key_name(&other.to_string()),
                    })
                    .collect();
                // A character the display's keyboard has no key for gets a
                // free key code for its press; only where none is free, or
                // the character has no X symbol, is the text typed by the
                // page script.
                let Some((input, keys)) = input
                    .zip(keys)
                    .filter(|(input, keys)| keys.iter().all(|key| input.can_type(key)))
                else {
                    return self.agent_input(&tab, &view, "type", script).await;
                };
                let what = self.real_focus(&view, &input, target.as_ref()).await?;
                let watch = self.begin_input(&view);
                let mut mapped = false;
                for (index, key) in keys.iter().enumerate() {
                    if input.has_key(key) {
                        input.key(key, &[]);
                    } else {
                        // A free key code gets the character; the browser
                        // reads the new mapping before the key comes.
                        input.map_spare(Some(key));
                        mapped = true;
                        pause(SPARE_STEP).await;
                        input.press_spare();
                        pause(SPARE_STEP).await;
                    }
                    if index % 16 == 15 {
                        pause(Duration::from_millis(10)).await;
                    }
                }
                if mapped {
                    pause(SPARE_STEP).await;
                    input.map_spare(None);
                }
                let handled =
                    Self::page_handled(&view, &watch, "keyup", keys.len(), HANDLED_LIMIT).await;
                let message = format!("Typed {} characters into the {what}.", keys.len());
                Ok(self
                    .finish_real(&tab, &view, watch, json!({ "message": message }), handled)
                    .await)
            }
            Call::FillForm { tab, fields } => {
                let (tab, view) = self.agent_page(tab.as_deref()).await?;
                let fields: Vec<Value> = fields
                    .iter()
                    .map(|(target, value)| json!([target.to_json(), value]))
                    .collect();
                self.agent_input(&tab, &view, "fill_form", json!({ "fields": fields }))
                    .await
            }
            Call::Upload { tab, target, files } => {
                let (tab, view) = self.agent_page(tab.as_deref()).await?;
                self.upload(&tab, &view, &target, &files).await
            }
            _ => Err(failed(ErrorKind::Internal, "Not an input call.")),
        }
    }
}

/// How long the browser gets to read a new keyboard mapping.
const SPARE_STEP: Duration = Duration::from_millis(40);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_with_modifiers_become_x_key_names() {
        let keys = |key: &str| x_keys(key).map(|(key, modifiers)| (key, modifiers.join(" ")));
        let some = |key: &str, modifiers: &str| Some((key.to_owned(), modifiers.to_owned()));
        assert_eq!(keys("a"), some("a", ""));
        assert_eq!(keys("+"), some("0x2b", ""));
        assert_eq!(keys("Enter"), some("Return", ""));
        assert_eq!(keys("Space"), some("space", ""));
        assert_eq!(keys("Ctrl+a"), some("a", "Control_L"));
        assert_eq!(keys("Control+Shift+Tab"), some("Tab", "Control_L Shift_L"));
        assert_eq!(keys("Control++"), some("0x2b", "Control_L"));
        assert_eq!(keys("Hyper+a"), None);
        assert_eq!(keys("Launch"), None);
        assert_eq!(keys("Tab+a"), None);
    }

    #[test]
    fn files_get_a_type_by_their_name() {
        assert_eq!(mime_of("notes.TXT"), "text/plain");
        assert_eq!(mime_of("photo.jpeg"), "image/jpeg");
        assert_eq!(mime_of("archive.tar.zip"), "application/zip");
        assert_eq!(mime_of("README"), "application/octet-stream");
    }
}
