use std::ffi::OsString;

/// The command `units::dispatch` gets when argv names no subcommand.
pub const ROOT: &str = "mochi-cli";

/// Lightweight zero-dependency argv router replacing full `clap` for 4 subcommands.
pub fn parse_argv(argv: &[OsString]) -> (&'static str, Vec<String>) {
    let Some(first) = argv.get(1) else {
        return (ROOT, Vec::new());
    };
    let sub = match first.to_str() {
        Some("activity") => "activity",
        Some("help") => "help",
        Some("hook") => "hook",
        Some("skill") => "skill",
        _ => {
            let rest = argv[1..]
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect();
            return (ROOT, rest);
        }
    };
    let rest = argv[2..]
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    (sub, rest)
}
