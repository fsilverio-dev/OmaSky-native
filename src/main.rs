use omasky::omarchy::Omarchy;
use omasky::runtime::{Backend, Outcome, Result, Snapshot, WorkspaceId, apply, plan};
use std::process::ExitCode;

const HELP: &str = "OmaSky — native action runtime (experimental)

Usage:
  omasky doctor
  omasky bindings
  omasky state
  omasky plan workspace ID
  omasky apply workspace ID
  omasky --help
  omasky --version

The first four commands do not dispatch an action. Apply explicitly requests
one native workspace focus change; review the source before real-session use.
";

fn print_state(state: &Snapshot) {
    println!("Active workspace: {}", state.workspace);
    println!("Active monitor: {}", state.monitor);
    match state.monitor_block {
        Some(block) => println!("Omarchy monitor block: {block}"),
        None => println!("Omarchy monitor block: unavailable"),
    }
    match &state.window {
        Some(window) => println!("Active window: present (workspace {})", window.workspace),
        None => println!("Active window: none"),
    }
}

fn run(args: &[String]) -> Result<()> {
    match args {
        [] => print!("{HELP}"),
        [flag] if flag == "--help" || flag == "-h" => print!("{HELP}"),
        [flag] if flag == "--version" => println!("omasky {}", env!("CARGO_PKG_VERSION")),
        [command] if command == "doctor" => {
            let backend = Omarchy::connect()?;
            let state = backend.snapshot()?;
            let bindings = backend.bindings()?;
            print_state(&state);
            println!("Binding records: {}", bindings.record_count());
            println!("Supported workspace targets: {}", bindings.supported().len());
            if bindings.supported().is_empty() {
                return Err("no supported native workspace bindings found");
            }
            println!("Discovery ready (no desktop action dispatched).");
        }
        [command] if command == "state" => {
            print_state(&Omarchy::connect()?.snapshot()?);
        }
        [command] if command == "bindings" => {
            let catalog = Omarchy::connect()?.bindings()?;
            println!("Binding records: {}", catalog.record_count());
            for (target, chords) in catalog.supported() {
                for chord in chords {
                    println!("{target}: {chord}");
                }
            }
            if catalog.supported().is_empty() {
                return Err("no supported native workspace bindings found");
            }
        }
        [command, action, target] if command == "plan" && action == "workspace" => {
            let id: WorkspaceId = target.parse()?;
            let proposed = plan(&Omarchy::connect()?, id)?;
            print_state(&proposed.before);
            println!("Plan: focus {}", proposed.target);
            println!("Expected Hyprland workspace ID: {}", proposed.expected_workspace);
            for chord in proposed.chords {
                println!("Matching binding: {chord}");
            }
            println!("No desktop action dispatched.");
        }
        [command, action, target] if command == "apply" && action == "workspace" => {
            let id: WorkspaceId = target.parse()?;
            match apply(&Omarchy::connect()?, id)? {
                Outcome::AlreadyFocused(actual) => println!("Already on workspace {actual}; no action sent."),
                Outcome::Verified(actual) => println!("Verified active workspace: {actual}"),
            }
        }
        _ => return Err("unsupported command; see --help"),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("OmaSky: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_and_injected_commands_before_session_access() {
        for args in [
            vec!["exec", "anything"],
            vec!["apply", "workspace", "3;anything"],
            vec!["apply", "window", "123"],
        ] {
            let args: Vec<_> = args.into_iter().map(str::to_owned).collect();
            assert!(run(&args).is_err());
        }
    }
}
