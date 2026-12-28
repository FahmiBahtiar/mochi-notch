mod cli;
mod units;

use std::ffi::OsString;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let (command, args) = cli::parse_argv(&argv);
    units::dispatch(command, &args).unwrap_or(ExitCode::from(1))
}
