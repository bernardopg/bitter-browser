//! Builds the web process extension of automation (a small C library) and
//! leaves it in the build directory, from where the browser embeds it.
//!
//! WebKit loads extensions from a directory at run time. Embedding the
//! library keeps the browser one executable: no packaging format has to
//! install another file.

use std::path::PathBuf;
use std::process::Command;

const SOURCE: &str = "src/automation/webext.c";
const PACKAGE: &str = "webkitgtk-web-process-extension-6.0";

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let library = out.join("libbitter-webext.so");

    let pkg_config = std::env::var("PKG_CONFIG").unwrap_or_else(|_| "pkg-config".to_owned());
    let flags = Command::new(&pkg_config)
        .args(["--cflags", "--libs", PACKAGE])
        .output()
        .unwrap_or_else(|error| panic!("{pkg_config} could not be run: {error}"));
    assert!(
        flags.status.success(),
        "pkg-config does not know {PACKAGE}; install the WebKitGTK 6.0 development files:\n{}",
        String::from_utf8_lossy(&flags.stderr)
    );
    let flags = String::from_utf8(flags.stdout).expect("pkg-config prints text");

    let compiler = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let status = Command::new(&compiler)
        .args([
            "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror", "-s",
        ])
        .arg(SOURCE)
        .args(flags.split_whitespace())
        .arg("-o")
        .arg(&library)
        .status()
        .unwrap_or_else(|error| panic!("the C compiler {compiler} could not be run: {error}"));
    assert!(status.success(), "{SOURCE} did not compile");
}
