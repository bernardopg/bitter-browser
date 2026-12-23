//! What the tests of several modules share.

/// Writes `text` to `path` as a program that can be run at once.
///
/// Another process does the writing. A file that this process opens for
/// writing is inherited by a program that another test starts at the same
/// moment, and running it then fails with "Text file busy".
pub fn write_program(path: &std::path::Path, text: &str) {
    use std::io::Write;
    let mut writer = std::process::Command::new("sh")
        .args(["-c", r#"rm -f "$1" && cat > "$1" && chmod 755 "$1""#, "sh"])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = writer.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(writer.wait().unwrap().success(), "{}", path.display());
}
