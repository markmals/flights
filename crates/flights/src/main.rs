//! The `flights` executable: a shell around [`flights::app::run`].

use std::process::ExitCode;

use flights::failure::Failure;

fn main() -> ExitCode {
    let status = match std::env::current_dir() {
        Ok(cwd) => flights::app::run(&std::env::args_os().collect::<Vec<_>>(), cwd),
        Err(error) => flights::app::fail_early(&Failure::precondition(format!(
            "cannot read the current directory: {error}"
        ))),
    };
    ExitCode::from(status)
}
