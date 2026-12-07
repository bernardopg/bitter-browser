//! Pictures of pages, traces of a session, and what pages are told about
//! the device.

use super::Browser;
use super::automation::{failed, page_call, pause, within};
use crate::webview::agent_log::AgentLog;
use crate::webview::tab::{Tab, TabView};
use bitter_agent::base64;
use bitter_agent::protocol::{DEFAULT_TIMEOUT_MS, ErrorKind, ImageFormat, RpcError, Target};
use gtk4::gdk_pixbuf::{InterpType, Pixbuf};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use webkit6::prelude::*;

const EMULATE_SCRIPT: &str = include_str!("../automation/emulate.js");
/// The most steps a trace keeps.
pub(super) const MAX_TRACE_STEPS: usize = 300;
/// The width of a trace's pictures, in pixels.
const TRACE_WIDTH: i32 = 900;
/// The largest picture sent to a client, in bytes.
const MAX_PICTURE_BYTES: usize = 32 * 1024 * 1024;

/// What a client asked pages to be told about the device, and the trace
/// under way.
#[derive(Default)]
pub(super) struct CaptureState {
    scale_percent: Cell<Option<u32>>,
    touch: Cell<bool>,
    reduced_motion: Cell<bool>,
    geolocation: RefCell<Option<(String, String)>>,
    languages: RefCell<Vec<String>>,
    /// When the trace began, and its steps.
    trace: RefCell<Option<(Instant, Vec<Value>)>>,
}

/// The picture in a file format.
fn encode(picture: &Pixbuf, format: ImageFormat, quality: u8) -> Result<Vec<u8>, RpcError> {
    if format == ImageFormat::Webp
        && !Pixbuf::formats()
            .iter()
            .any(|known| known.name().as_deref() == Some("webp") && known.is_writable())
    {
        return Err(failed(
            ErrorKind::Internal,
            "This system cannot write WebP pictures: install webp-pixbuf-loader, or ask for png \
             or jpeg.",
        ));
    }
    let quality = quality.to_string();
    let options: &[(&str, &str)] = match format {
        ImageFormat::Png => &[],
        ImageFormat::Jpeg | ImageFormat::Webp => &[("quality", &quality)],
    };
    // JPEG has no transparency, and some systems' encoders refuse a picture
    // that has it (glycin on Ubuntu 26.04) instead of dropping it.
    let opaque;
    let picture = if format == ImageFormat::Jpeg && picture.has_alpha() {
        opaque = without_alpha(picture);
        &opaque
    } else {
        picture
    };
    picture
        .save_to_bufferv(format.name(), options)
        .map_err(|error| failed(ErrorKind::Internal, error.message().to_owned()))
}

/// The picture on a white background, without transparency.
fn without_alpha(picture: &Pixbuf) -> Pixbuf {
    let width = usize::try_from(picture.width()).unwrap_or(0);
    let height = usize::try_from(picture.height()).unwrap_or(0);
    let stride = usize::try_from(picture.rowstride()).unwrap_or(0);
    let pixels = picture.read_pixel_bytes();
    let mut opaque = Vec::with_capacity(width * height * 3);
    for row in 0..height {
        for column in 0..width {
            let at = row * stride + column * 4;
            let Some(pixel) = pixels.get(at..at + 4) else {
                opaque.extend_from_slice(&[255, 255, 255]);
                continue;
            };
            let alpha = u32::from(pixel[3]);
            for channel in &pixel[..3] {
                let mixed = (u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255;
                opaque.push(u8::try_from(mixed).unwrap_or(255));
            }
        }
    }
    Pixbuf::from_bytes(
        &gtk4::glib::Bytes::from_owned(opaque),
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        picture.width(),
        picture.height(),
        picture.width() * 3,
    )
}

impl Browser {
    /// Draws the page of a tab, which is put on screen first: only a page
    /// on screen is drawn.
    async fn draw(
        self: &Rc<Self>,
        tab: &Rc<Tab>,
        view: &TabView,
        full_page: bool,
    ) -> Result<Pixbuf, RpcError> {
        if !self.on_screen(tab) {
            self.select_id(&tab.id);
            pause(Duration::from_millis(150)).await;
        }
        let region = if full_page {
            webkit6::SnapshotRegion::FullDocument
        } else {
            webkit6::SnapshotRegion::Visible
        };
        let texture = within(
            DEFAULT_TIMEOUT_MS,
            "The screenshot",
            view.web
                .snapshot_future(region, webkit6::SnapshotOptions::NONE),
        )
        .await?
        .map_err(|error| {
            failed(
                ErrorKind::Internal,
                format!("The page could not be drawn: {}", error.message()),
            )
        })?;
        #[allow(deprecated)]
        gtk4::gdk::pixbuf_get_from_texture(&texture)
            .ok_or_else(|| failed(ErrorKind::Internal, "The picture could not be read."))
    }

    /// A picture of a page, of its whole document or of one element.
    pub(super) async fn screenshot(
        self: &Rc<Self>,
        tab: Option<String>,
        full_page: bool,
        target: Option<Target>,
        format: ImageFormat,
        quality: u8,
    ) -> Result<Value, RpcError> {
        let (tab, view) = self.agent_page(tab.as_deref()).await?;
        // An element is found first: that scrolls it into view.
        let part = match &target {
            Some(target) => Some(
                page_call(
                    &view,
                    "rect",
                    json!({ "target": target.to_json() }),
                    DEFAULT_TIMEOUT_MS,
                )
                .await?,
            ),
            None => None,
        };
        let mut picture = self.draw(&tab, &view, full_page).await?;
        if let Some(part) = part {
            let number = |name: &str| part[name].as_f64().unwrap_or(0.0);
            // The picture has device pixels, the page CSS pixels.
            let factor = f64::from(picture.width()) / number("viewport").max(1.0);
            let left = ((number("x") * factor).floor() as i32).clamp(0, picture.width() - 1);
            let top = ((number("y") * factor).floor() as i32).clamp(0, picture.height() - 1);
            let width = ((number("width") * factor).ceil() as i32).clamp(1, picture.width() - left);
            let height =
                ((number("height") * factor).ceil() as i32).clamp(1, picture.height() - top);
            picture = picture.new_subpixbuf(left, top, width, height);
        }
        let bytes = encode(&picture, format, quality)?;
        if bytes.len() > MAX_PICTURE_BYTES {
            return Err(failed(
                ErrorKind::TooLarge,
                "The picture is too large to send. Take one of the part on screen, or as jpeg.",
            ));
        }
        let encoded = base64::encode(&bytes);
        let mut result = json!({
            "image_base64": encoded,
            "mime": format.mime(),
            "width": picture.width(),
            "height": picture.height(),
        });
        if format == ImageFormat::Png {
            // The name clients of the first version read.
            result["png_base64"] = result["image_base64"].clone();
        }
        Ok(result)
    }

    /// Whether a trace is being recorded.
    pub(super) fn tracing(&self) -> bool {
        self.agent.capture.trace.borrow().is_some()
    }

    /// Starts or stops the trace.
    pub(super) fn trace(&self, start: bool) -> Result<Value, RpcError> {
        let trace = &self.agent.capture.trace;
        if start {
            trace.replace(Some((Instant::now(), Vec::new())));
            return Ok(json!({ "message": "Recording every call from now on." }));
        }
        let (_, steps) = trace.borrow_mut().take().ok_or_else(|| {
            failed(
                ErrorKind::InvalidRequest,
                "No trace is being recorded. Start one first.",
            )
        })?;
        Ok(json!({ "steps": steps }))
    }

    /// Adds a call and a picture of the page after it to the trace.
    pub(super) async fn trace_step(self: &Rc<Self>, call: &str, outcome: &Result<Value, RpcError>) {
        let full = self
            .agent
            .capture
            .trace
            .borrow()
            .as_ref()
            .is_none_or(|(_, steps)| steps.len() >= MAX_TRACE_STEPS);
        if full {
            return;
        }
        let tab = self.active();
        let mut step = json!({
            "call": call,
            "outcome": match outcome {
                Ok(_) => "ok".to_owned(),
                Err(error) => format!("{}: {}", error.kind.name(), error.message),
            },
            "url": tab.as_ref().map(|tab| tab.uri()).unwrap_or_default(),
        });
        // The browser's own pages are not for the client's eyes unless
        // the person granted them.
        let shown = tab.as_ref().filter(|tab| {
            !tab.uri().starts_with("bitter:")
                || self.granted(bitter_agent::protocol::Grant::BrowserPages)
        });
        if let Some(tab) = shown
            && let Some(view) = tab.view()
            && let Ok(picture) = self.draw(tab, &view, false).await
        {
            let small = if picture.width() > TRACE_WIDTH {
                let height = picture.height() * TRACE_WIDTH / picture.width();
                picture.scale_simple(TRACE_WIDTH, height.max(1), InterpType::Bilinear)
            } else {
                Some(picture)
            };
            if let Some(bytes) = small.and_then(|small| encode(&small, ImageFormat::Jpeg, 60).ok())
            {
                step["image_base64"] = json!(base64::encode(&bytes));
            }
        }
        if let Some((began, steps)) = self.agent.capture.trace.borrow_mut().as_mut() {
            step["at_ms"] = json!(began.elapsed().as_millis() as u64);
            steps.push(step);
        }
    }

    fn emulate_config(&self) -> Value {
        let capture = &self.agent.capture;
        json!({
            "scale": capture.scale_percent.get().map(|percent| f64::from(percent) / 100.0),
            "touch": capture.touch.get(),
            "reduced_motion": capture.reduced_motion.get(),
            "geolocation": capture.geolocation.borrow().as_ref().map(|(latitude, longitude)| {
                json!([
                    latitude.parse::<f64>().unwrap_or(0.0),
                    longitude.parse::<f64>().unwrap_or(0.0)
                ])
            }),
        })
    }

    fn emulates_by_script(&self) -> bool {
        let capture = &self.agent.capture;
        capture.scale_percent.get().is_some()
            || capture.touch.get()
            || capture.reduced_motion.get()
            || capture.geolocation.borrow().is_some()
    }

    /// Gives a page the script that answers its questions about the
    /// device, for its next loads and for the document it shows now.
    pub(super) fn agent_emulate_script(&self, view: &TabView, log: &AgentLog) {
        if let Some(old) = log.emulate_script.borrow_mut().take() {
            view.content.remove_script(&old);
        }
        if !self.emulates_by_script() {
            return;
        }
        let source = EMULATE_SCRIPT.replace("__CONFIG__", &self.emulate_config().to_string());
        let script = webkit6::UserScript::new(
            &source,
            webkit6::UserContentInjectedFrames::AllFrames,
            webkit6::UserScriptInjectionTime::Start,
            &[],
            &[],
        );
        view.content.add_script(&script);
        log.emulate_script.replace(Some(script));
        view.web
            .evaluate_javascript(&source, None, None, gtk4::gio::Cancellable::NONE, |_| {});
    }

    /// Changes what pages are told about the device, and says what they
    /// are told now.
    pub(super) fn emulate_device(
        self: &Rc<Self>,
        scale_percent: Option<u32>,
        touch: Option<bool>,
        reduced_motion: Option<bool>,
        geolocation: Option<Option<(String, String)>>,
        languages: Option<Vec<String>>,
    ) -> Value {
        let capture = &self.agent.capture;
        let scripted = scale_percent.is_some()
            || touch.is_some()
            || reduced_motion.is_some()
            || geolocation.is_some();
        if let Some(reduced) = reduced_motion {
            capture.reduced_motion.set(reduced);
        }
        if let Some(percent) = scale_percent {
            // 100 % is the display's own ratio: nothing to pretend.
            capture
                .scale_percent
                .set((percent != 100).then_some(percent));
        }
        if let Some(touch) = touch {
            capture.touch.set(touch);
        }
        if let Some(place) = geolocation {
            capture.geolocation.replace(place);
        }
        if scripted {
            for (_, tab) in self.all_tabs() {
                if let Some(view) = tab.view() {
                    let log = self.agent_watch(&view);
                    self.agent_emulate_script(&view, &log);
                }
            }
        }
        if let Some(reduced) = reduced_motion {
            // The engine tells pages the person prefers reduced motion
            // when the desktop's animations are off.
            if let Some(settings) = gtk4::Settings::default() {
                settings.set_gtk_enable_animations(!reduced);
            }
        }
        if let Some(languages) = languages {
            if let Some(context) = webkit6::WebContext::default() {
                let system: Vec<String> = gtk4::glib::language_names()
                    .iter()
                    .map(|name| name.to_string())
                    .collect();
                let wanted = if languages.is_empty() {
                    &system
                } else {
                    &languages
                };
                let wanted: Vec<&str> = wanted.iter().map(String::as_str).collect();
                context.set_preferred_languages(&wanted);
            }
            capture.languages.replace(languages);
        }
        json!({
            "scale": capture.scale_percent.get().map(|percent| f64::from(percent) / 100.0),
            "touch": capture.touch.get(),
            "reduced_motion": capture.reduced_motion.get(),
            "geolocation": capture
                .geolocation
                .borrow()
                .as_ref()
                .map(|(latitude, longitude)| format!("{latitude},{longitude}")),
            "languages": *capture.languages.borrow(),
        })
    }
}
