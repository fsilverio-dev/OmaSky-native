use omasky::lifecycle::{self, Execution};
use omasky::omarchy::Omarchy;
use omasky::screenshot;
use omasky::runtime::{
    Backend, Direction, Outcome, Result, Snapshot, WorkspaceId, WorkspaceSlot, apply, apply_move,
    apply_window, plan, plan_move, plan_window,
};
use std::process::ExitCode;

const HELP: &str = "OmaSky — native action runtime (experimental)

Usage:
  omasky doctor
  omasky status
  omasky stop
  omasky bindings
  omasky state
  omasky plan workspace ID
  omasky apply workspace ID
  omasky plan window DIRECTION
  omasky apply window DIRECTION
  omasky plan move window workspace SLOT
  omasky apply move window workspace SLOT
  omasky plan screenshot monitor CONNECTOR --save ABSOLUTE.png
  omasky apply screenshot monitor CONNECTOR --save ABSOLUTE.png
  omasky --help
  omasky --version

Directions: left, right, up, down. Discovery and plan do not dispatch actions.
Apply explicitly requests one native action. Live screenshot capture is disabled pending review.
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
            println!(
                "Supported workspace targets: {}",
                bindings.supported().len()
            );
            println!(
                "Supported window directions: {}",
                bindings.directions().len()
            );
            println!(
                "Discovered move-and-follow slots: {}",
                bindings.moves().len()
            );
            if bindings.supported().is_empty()
                && bindings.directions().is_empty()
                && bindings.moves().is_empty()
            {
                return Err("no supported native action bindings found");
            }
            println!("Discovery ready (no desktop action dispatched).");
        }
        [command] if command == "status" => lifecycle::status()?,
        [command] if command == "stop" => lifecycle::stop()?,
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
            for (direction, chords) in catalog.directions() {
                for chord in chords {
                    println!("Window {direction}: {chord}");
                }
            }
            for (slot, chords) in catalog.moves() {
                for chord in chords {
                    println!("Move window and follow to workspace slot {slot}: {chord}");
                }
            }
            if catalog.supported().is_empty()
                && catalog.directions().is_empty()
                && catalog.moves().is_empty()
            {
                return Err("no supported native action bindings found");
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
            match Execution::run(|execution| apply(&Omarchy::for_execution(execution)?, id))? {
                Outcome::AlreadyFocused(actual) => {
                    println!("Already on workspace {actual}; no action sent.")
                }
                Outcome::Verified(actual) => println!("Verified active workspace: {actual}"),
            }
        }
        [command, action, target] if command == "plan" && action == "window" => {
            let direction: Direction = target.parse()?;
            let proposed = plan_window(&Omarchy::connect()?, direction)?;
            println!("Plan: focus window {}", proposed.direction);
            println!("Expected: unique tiled neighbour on the focused workspace and monitor");
            for chord in proposed.chords {
                println!("Matching binding: {chord}");
            }
            println!("No desktop action dispatched.");
        }
        [command, action, target] if command == "apply" && action == "window" => {
            let direction: Direction = target.parse()?;
            Execution::run(|execution| {
                apply_window(&Omarchy::for_execution(execution)?, direction)
            })?;
            println!("Verified active window: {direction} tiled neighbour");
        }
        [command, action, window, workspace, target]
            if command == "plan"
                && action == "move"
                && window == "window"
                && workspace == "workspace" =>
        {
            let slot: WorkspaceSlot = target.parse()?;
            let proposed = plan_move(&Omarchy::connect()?, slot)?;
            println!(
                "Plan: move focused window and follow to workspace slot {}",
                proposed.slot
            );
            println!(
                "Expected Hyprland workspace ID: {}",
                proposed.expected_workspace
            );
            for chord in proposed.chords {
                println!("Matching binding: {chord}");
            }
            println!("No desktop action dispatched.");
        }
        [command, action, window, workspace, target]
            if command == "apply"
                && action == "move"
                && window == "window"
                && workspace == "workspace" =>
        {
            let slot: WorkspaceSlot = target.parse()?;
            let actual =
                Execution::run(|execution| apply_move(&Omarchy::for_execution(execution)?, slot))?;
            println!("Verified moved window active on workspace: {actual}");
        }
        [command, action, target, monitor, save, path]
            if command == "plan"
                && action == "screenshot"
                && target == "monitor"
                && save == "--save" =>
        {
            screenshot::plan_monitor(monitor, path)?;
        }
        [command, action, target, monitor, save, path]
            if command == "apply"
                && action == "screenshot"
                && target == "monitor"
                && save == "--save" =>
        {
            screenshot::apply_monitor(monitor, path)?;
            println!("PNG published to the authorized new file; structure verified.");
        }
        _ => return Err("unsupported command; see --help"),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match lifecycle::prepare_supervision().and_then(|()| run(&args)) {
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
