//! A video of a tab. The engine records no video, so the browser draws the
//! page a number of times a second, as screenshots do, and GStreamer, which
//! the engine already uses for media, encodes the pictures as WebM (VP8).

use super::Browser;
use super::automation::{failed, pause, tempfile_dir};
use crate::webview::tab::{Tab, TabView};
use bitter_agent::base64;
use bitter_agent::protocol::{ErrorKind, Grant, MAX_VIDEO_BYTES, RpcError};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gtk4::gdk_pixbuf::{InterpType, Pixbuf};
use gtk4::glib;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use webkit6::prelude::*;

/// Pictures a second when the client names no number.
const DEFAULT_FPS: u32 = 10;
/// The longest video: what comes after is not recorded.
const MAX_DURATION: Duration = Duration::from_secs(600);
/// The GStreamer elements a video needs.
const ELEMENTS: [&str; 5] = ["appsrc", "videoconvert", "vp8enc", "webmmux", "filesink"];

/// A video being recorded.
pub(super) struct Recording {
    pipeline: gst::Pipeline,
    source: gst_app::AppSrc,
    folder: PathBuf,
    path: PathBuf,
    tab: Weak<Tab>,
    view: Weak<TabView>,
    fps: u32,
    began: Instant,
    /// The size of the pictures, from the first one on.
    size: Cell<Option<(i32, i32)>>,
    frames: Cell<u64>,
    /// The last picture, sent again while the page cannot be drawn.
    last: RefCell<Option<Vec<u8>>>,
    /// Whether a picture is being drawn.
    busy: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
    truncated: Cell<bool>,
}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.remove();
        }
        let _ = self.pipeline.set_state(gst::State::Null);
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The video under way, if any.
#[derive(Default)]
pub(super) struct VideoState {
    recording: RefCell<Option<Rc<Recording>>>,
}

fn engine(what: &str, error: impl std::fmt::Display) -> RpcError {
    failed(ErrorKind::Internal, format!("{what}: {error}"))
}

/// Builds appsrc ! videoconvert ! vp8enc ! webmmux ! filesink.
fn pipeline(path: &std::path::Path) -> Result<(gst::Pipeline, gst_app::AppSrc), RpcError> {
    gst::init().map_err(|error| engine("GStreamer could not start", error))?;
    let missing: Vec<&str> = ELEMENTS
        .iter()
        .copied()
        .filter(|name| gst::ElementFactory::find(name).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(failed(
            ErrorKind::Internal,
            format!(
                "A video needs the GStreamer elements {}, which are not installed. They are \
                 part of gst-plugins-base and gst-plugins-good.",
                missing.join(", ")
            ),
        ));
    }
    let make = |name: &str| {
        gst::ElementFactory::make(name)
            .build()
            .map_err(|error| engine(&format!("The GStreamer element {name} failed"), error))
    };
    let source = gst_app::AppSrc::builder()
        .is_live(true)
        .format(gst::Format::Time)
        .build();
    let convert = make("videoconvert")?;
    let encode = make("vp8enc")?;
    // Fast enough to keep up with the pictures as they come.
    encode.set_property_from_str("deadline", "1");
    encode.set_property("cpu-used", 8i32);
    let mux = make("webmmux")?;
    let sink = make("filesink")?;
    sink.set_property("location", path.to_string_lossy().as_ref());
    let pipeline = gst::Pipeline::new();
    pipeline
        .add_many([source.upcast_ref(), &convert, &encode, &mux, &sink])
        .map_err(|error| engine("The video could not be set up", error))?;
    gst::Element::link_many([source.upcast_ref(), &convert, &encode, &mux, &sink])
        .map_err(|error| engine("The video could not be set up", error))?;
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|error| engine("The video could not start", error))?;
    Ok((pipeline, source))
}

/// The pixels of a picture as RGBA rows without padding, at `size`.
fn rgba(picture: &Pixbuf, size: (i32, i32)) -> Option<Vec<u8>> {
    let picture = if (picture.width(), picture.height()) == size {
        picture.clone()
    } else {
        picture.scale_simple(size.0, size.1, InterpType::Bilinear)?
    };
    let picture = if picture.has_alpha() {
        picture
    } else {
        picture.add_alpha(false, 0, 0, 0).ok()?
    };
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let stride = picture.rowstride() as usize;
    let bytes = picture.read_pixel_bytes();
    let mut out = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        let start = row * stride;
        out.extend_from_slice(bytes.get(start..start + width * 4)?);
    }
    Some(out)
}

/// The shape of the pointer, its tip at 0,0, in CSS pixels.
const ARROW: [(f64, f64); 7] = [
    (0.0, 0.0),
    (0.0, 17.0),
    (4.0, 13.0),
    (7.0, 20.0),
    (9.5, 19.0),
    (6.5, 12.0),
    (12.0, 12.0),
];

fn inside(polygon: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut inside = false;
    let mut last = polygon[polygon.len() - 1];
    for &point in polygon {
        if (point.1 > y) != (last.1 > y)
            && x < (last.0 - point.0) * (y - point.1) / (last.1 - point.1) + point.0
        {
            inside = !inside;
        }
        last = point;
    }
    inside
}

/// Draws the pointer, black with a white edge, with its tip at `x`, `y`
/// device pixels of RGBA rows `width` pixels wide.
fn draw_pointer(pixels: &mut [u8], width: usize, x: f64, y: f64, scale: f64) {
    let height = pixels.len() / 4 / width.max(1);
    let shape = |grow: f64| -> Vec<(f64, f64)> {
        ARROW
            .iter()
            .map(|(px, py)| {
                (
                    x + (px * grow - 1.0 * (grow - 1.0)) * scale,
                    y + (py * grow - 1.0 * (grow - 1.0)) * scale,
                )
            })
            .collect()
    };
    for (polygon, color) in [(shape(1.2), [255, 255, 255]), (shape(1.0), [0, 0, 0])] {
        let right = polygon.iter().map(|point| point.0).fold(x, f64::max).ceil() as usize;
        let bottom = polygon.iter().map(|point| point.1).fold(y, f64::max).ceil() as usize;
        let left = polygon
            .iter()
            .map(|point| point.0)
            .fold(x, f64::min)
            .max(0.0) as usize;
        let top = polygon
            .iter()
            .map(|point| point.1)
            .fold(y, f64::min)
            .max(0.0) as usize;
        for row in top..bottom.min(height) {
            for column in left..right.min(width) {
                if inside(&polygon, column as f64 + 0.5, row as f64 + 0.5) {
                    let at = (row * width + column) * 4;
                    pixels[at..at + 3].copy_from_slice(&color);
                    pixels[at + 3] = 255;
                }
            }
        }
    }
}

impl Recording {
    /// Sends a picture, stamped with the time since the video began.
    fn push(&self, pixels: Vec<u8>) {
        let elapsed = self.began.elapsed();
        if elapsed > MAX_DURATION {
            self.truncated.set(true);
            return;
        }
        let mut buffer = gst::Buffer::from_mut_slice(pixels);
        if let Some(buffer) = buffer.get_mut() {
            buffer.set_pts(gst::ClockTime::from_nseconds(elapsed.as_nanos() as u64));
            buffer.set_duration(gst::ClockTime::from_nseconds(
                1_000_000_000 / u64::from(self.fps),
            ));
        }
        if self.source.push_buffer(buffer).is_ok() {
            self.frames.set(self.frames.get() + 1);
        }
    }

    /// Draws the page and sends it; while the page cannot be drawn (its tab
    /// is not on screen, or shows a page of the browser that the client
    /// may not see), the last picture again.
    async fn capture(self: &Rc<Self>, browser: &Rc<Browser>) {
        let (Some(tab), Some(view)) = (self.tab.upgrade(), self.view.upgrade()) else {
            return;
        };
        let shown = browser.on_screen(&tab)
            && (!tab.uri().starts_with("bitter:") || browser.granted(Grant::BrowserPages));
        let mut pixels = None;
        if shown
            && let Ok(texture) = view
                .web
                .snapshot_future(
                    webkit6::SnapshotRegion::Visible,
                    webkit6::SnapshotOptions::NONE,
                )
                .await
        {
            #[allow(deprecated)]
            let picture = gtk4::gdk::pixbuf_get_from_texture(&texture);
            if let Some(picture) = picture {
                let size = match self.size.get() {
                    Some(size) => size,
                    None => {
                        // VP8 takes even sizes.
                        let size = (picture.width() & !1, picture.height() & !1);
                        if size.0 < 2 || size.1 < 2 {
                            return;
                        }
                        let caps = gst::Caps::builder("video/x-raw")
                            .field("format", "RGBA")
                            .field("width", size.0)
                            .field("height", size.1)
                            .field("framerate", gst::Fraction::new(self.fps as i32, 1))
                            .build();
                        self.source.set_caps(Some(&caps));
                        self.size.set(Some(size));
                        size
                    }
                };
                pixels = rgba(&picture, size);
                // The pointer, where the last input put it in this tab.
                let pointer = browser.agent.input.pointer.borrow().clone();
                if let (Some(frame), Some((shown, x, y))) = (pixels.as_mut(), pointer)
                    && shown == tab.id
                {
                    let ratio = f64::from(size.0) / f64::from(view.web.width().max(1));
                    draw_pointer(frame, size.0 as usize, x * ratio, y * ratio, ratio);
                }
            }
        }
        match pixels {
            Some(pixels) => {
                self.last.replace(Some(pixels.clone()));
                self.push(pixels);
            }
            None => {
                let last = self.last.borrow().clone();
                if let Some(last) = last {
                    self.push(last);
                }
            }
        }
    }
}

impl Browser {
    /// Starts a video of a tab, or stops it and returns it.
    pub(super) async fn video(
        self: &Rc<Self>,
        start: bool,
        fps: Option<u32>,
        tab: Option<String>,
    ) -> Result<Value, RpcError> {
        if start {
            self.video_start(fps.unwrap_or(DEFAULT_FPS), tab).await
        } else {
            self.video_stop().await
        }
    }

    async fn video_start(
        self: &Rc<Self>,
        fps: u32,
        tab: Option<String>,
    ) -> Result<Value, RpcError> {
        if self.agent.video.recording.borrow().is_some() {
            return Err(failed(
                ErrorKind::InvalidParams,
                "A video is being recorded already. Stop it first.",
            ));
        }
        let (tab, view) = self.agent_page(tab.as_deref()).await?;
        if !self.on_screen(&tab) {
            self.select_id(&tab.id);
        }
        let folder = tempfile_dir().map_err(|error| engine("No folder for the video", error))?;
        let path = folder.join("video.webm");
        let (pipeline, source) = match pipeline(&path) {
            Ok(made) => made,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(error);
            }
        };
        let recording = Rc::new(Recording {
            pipeline,
            source,
            folder,
            path,
            tab: Rc::downgrade(&tab),
            view: Rc::downgrade(&view),
            fps,
            began: Instant::now(),
            size: Cell::new(None),
            frames: Cell::new(0),
            last: RefCell::new(None),
            busy: Cell::new(false),
            timer: RefCell::new(None),
            truncated: Cell::new(false),
        });
        let weak_browser = Rc::downgrade(self);
        let weak_recording = Rc::downgrade(&recording);
        let timer =
            glib::timeout_add_local(Duration::from_millis(1000 / u64::from(fps)), move || {
                let (Some(browser), Some(recording)) =
                    (weak_browser.upgrade(), weak_recording.upgrade())
                else {
                    return glib::ControlFlow::Break;
                };
                // A picture that takes longer than the time between two
                // is followed by the next one in time, not by a queue.
                if !recording.busy.replace(true) {
                    glib::spawn_future_local(async move {
                        recording.capture(&browser).await;
                        recording.busy.set(false);
                    });
                }
                glib::ControlFlow::Continue
            });
        recording.timer.replace(Some(timer));
        self.agent.video.recording.replace(Some(recording));
        let mut result = self.describe(&tab);
        result["message"] = json!(format!(
            "Recording a video of this tab, {fps} pictures a second. End it with `video stop`."
        ));
        Ok(result)
    }

    async fn video_stop(self: &Rc<Self>) -> Result<Value, RpcError> {
        let Some(recording) = self.agent.video.recording.borrow_mut().take() else {
            return Err(failed(
                ErrorKind::InvalidParams,
                "No video is being recorded. Start one with `video start`.",
            ));
        };
        if let Some(timer) = recording.timer.borrow_mut().take() {
            timer.remove();
        }
        let waited = Instant::now();
        while recording.busy.get() && waited.elapsed() < Duration::from_secs(5) {
            pause(Duration::from_millis(20)).await;
        }
        let duration = recording.began.elapsed().min(MAX_DURATION);
        if recording.frames.get() == 0 {
            return Err(failed(
                ErrorKind::Internal,
                "The video has no picture: the page could not be drawn.",
            ));
        }
        // The muxer writes the end of the file when the stream ends.
        let _ = recording.source.end_of_stream();
        let bus = recording
            .pipeline
            .bus()
            .ok_or_else(|| failed(ErrorKind::Internal, "The video has no bus."))?;
        let ended = Instant::now();
        loop {
            match bus.pop_filtered(&[gst::MessageType::Eos, gst::MessageType::Error]) {
                Some(message) => {
                    if let gst::MessageView::Error(error) = message.view() {
                        return Err(engine("The video could not be written", error.error()));
                    }
                    break;
                }
                None if ended.elapsed() > Duration::from_secs(30) => {
                    return Err(failed(
                        ErrorKind::Timeout,
                        "The video was not finished within 30 seconds.",
                    ));
                }
                None => pause(Duration::from_millis(20)).await,
            }
        }
        let _ = recording.pipeline.set_state(gst::State::Null);
        let bytes = std::fs::read(&recording.path)
            .map_err(|error| engine("The video could not be read", error))?;
        if bytes.len() > MAX_VIDEO_BYTES {
            return Err(failed(
                ErrorKind::TooLarge,
                format!(
                    "The video has {} MiB, more than the {} MiB that can be sent. Record a \
                     shorter one, or with fewer pictures a second.",
                    bytes.len() / (1024 * 1024),
                    MAX_VIDEO_BYTES / (1024 * 1024)
                ),
            ));
        }
        let (width, height) = recording.size.get().unwrap_or((0, 0));
        let mut result = json!({
            "video_base64": base64::encode(&bytes),
            "mime": "video/webm",
            "bytes": bytes.len(),
            "frames": recording.frames.get(),
            "fps": recording.fps,
            "duration_ms": duration.as_millis() as u64,
            "width": width,
            "height": height,
        });
        if recording.truncated.get() {
            result["truncated"] = json!(true);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::draw_pointer;

    #[test]
    fn the_pointer_is_drawn_with_its_tip_at_its_place() {
        let width = 40;
        let mut pixels = vec![128u8; width * 40 * 4];
        draw_pointer(&mut pixels, width, 10.0, 10.0, 1.0);
        let at = |x: usize, y: usize| pixels[(y * width + x) * 4..(y * width + x) * 4 + 3].to_vec();
        // Inside the arrow it is black, far from it unchanged.
        assert_eq!(at(11, 18), vec![0, 0, 0]);
        assert_eq!(at(35, 35), vec![128, 128, 128]);
        assert_eq!(at(5, 5), vec![128, 128, 128]);
    }
}
