//! WebKit bug 280885. On older x86-64 CPUs both the optimizing JIT and
//! compiled WebAssembly rounding can execute an unsupported instruction.
use std::sync::atomic::{AtomicBool, Ordering};

static NOTICE: AtomicBool = AtomicBool::new(false);

fn defaults(affected: bool, present: impl Fn(&str) -> bool) -> Vec<&'static str> {
    ["JSC_useDFGJIT", "JSC_useWasm"]
        .into_iter()
        .filter(|key| affected && !present(key))
        .collect()
}

/// # Safety
/// Call once at startup, before any threads or engine processes exist.
pub unsafe fn prepare() {
    #[cfg(target_arch = "x86_64")]
    let affected = !std::arch::is_x86_feature_detected!("sse4.1");
    #[cfg(not(target_arch = "x86_64"))]
    let affected = false;

    for key in defaults(affected, |key| std::env::var_os(key).is_some()) {
        // SAFETY: the caller guarantees single-threaded startup.
        unsafe { std::env::set_var(key, "0") };
        if key == "JSC_useWasm" {
            NOTICE.store(true, Ordering::Relaxed);
        }
    }
}

pub fn take_notice() -> bool {
    NOTICE.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_only_on_affected_cpus_and_never_overrides_user_settings() {
        assert_eq!(defaults(false, |_| false), Vec::<&str>::new());
        assert_eq!(defaults(true, |_| false), ["JSC_useDFGJIT", "JSC_useWasm"]);
        assert_eq!(defaults(true, |k| k == "JSC_useWasm"), ["JSC_useDFGJIT"]);
        assert_eq!(defaults(true, |k| k == "JSC_useDFGJIT"), ["JSC_useWasm"]);
        assert!(defaults(true, |_| true).is_empty());
    }
}
