//! The WebKit local inspector loads Main.html in a separate trusted view.
//! Give its resource loader our own frontend before WebKit starts helpers.
use crate::i18n::tr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static READY: AtomicBool = AtomicBool::new(false);
pub fn available() -> bool {
    #[cfg(test)]
    if std::env::var_os("BITTER_TEST_LOCAL_INSPECTOR").is_some() {
        return true;
    }
    READY.load(Ordering::Relaxed)
}

pub struct Resources(PathBuf);
impl Drop for Resources {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("Main.html"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// # Safety
/// Called by main on its only thread, before WebKit or GLib initialization.
pub unsafe fn prepare() -> std::io::Result<Resources> {
    use std::os::unix::fs::DirBuilderExt;
    let root = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = root.join(format!("bitter-inspector-{}", uuid::Uuid::new_v4()));
    if !path.is_absolute() || path.to_str().is_none_or(|p| p.contains(':')) {
        return Err(std::io::Error::other("Invalid runtime path"));
    }
    std::fs::DirBuilder::new().mode(0o700).create(&path)?;
    let resources = Resources(path);
    let mut html = include_str!("local_inspector.html").to_string();
    // Only escaped UI strings go into the executable inspector resource.
    let mut labels = serde_json::Map::new();
    for text in [
        "Running",
        "Paused",
        "Resume",
        "Pause",
        "Step into",
        "Step out",
        "Step over",
        "Line number",
        "Condition",
        "Toggle breakpoint",
        "Start profiling",
        "Stop profiling",
        "Heap snapshot",
        "JS heap · shallow bytes / objects",
        "Unsupported heap snapshot",
        "Mean",
        "Peak",
        "Memory",
        "Current",
        "samples",
        "JavaScript · self time",
        "Sources",
        "Breakpoint pending",
        "Breakpoint set",
        "Breakpoint removed",
        "Connecting…",
        "Recording…",
        "Debugger disconnected",
    ] {
        labels.insert(text.into(), tr(text).into());
    }
    html = html.replace(
        "/*LABELS*/ {}",
        &serde_json::Value::Object(labels)
            .to_string()
            .replace('<', "\\u003c"),
    );
    std::fs::write(resources.0.join("Main.html"), html)?;
    let mut value = format!(
        "/org/webkit/inspector/UserInterface={}",
        resources.0.display()
    );
    if let Ok(extra) = std::env::var("G_RESOURCE_OVERLAYS") {
        value.push(':');
        value.push_str(&extra);
    }
    // SAFETY: startup contract above.
    unsafe {
        std::env::set_var("G_RESOURCE_OVERLAYS", value);
    }
    READY.store(true, Ordering::Relaxed);
    Ok(resources)
}
