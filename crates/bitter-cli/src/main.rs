use std::process::ExitCode;

fn main() -> ExitCode {
    bitter_core::i18n::start();
    let code = bitter_cli::run(std::env::args_os());
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
