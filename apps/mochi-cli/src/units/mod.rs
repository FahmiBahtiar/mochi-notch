use std::process::ExitCode;

mod activities;

pub fn dispatch(command: &str, args: &[String]) -> Option<ExitCode> {
    match command {
        "mochi-cli" | "activity" | "help" | "hook" | "skill" => {
            Some(activities::run(command, args))
        }
        _ => None,
    }
}
