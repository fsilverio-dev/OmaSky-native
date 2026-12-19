//! Explicit monitor-to-file capture. Live use remains disabled until reviewed
//! lock-transition protection or maintainer acceptance is recorded in code.
use crate::{lifecycle::Execution, omarchy::Omarchy, runtime::Result};
use std::path::Path;

mod destination;
mod png;
use destination::Destination;

// This is intentionally a compile-time policy. No environment, CLI, or
// configuration override can enable capture in the distributed executable.
const LIVE_CAPTURE_APPROVED: bool = false;
const MAX_PIXELS: u32 = 16_777_216;

struct MonitorName(String);

impl MonitorName {
    fn parse(name: &str) -> Result<Self> {
        if name.is_empty()
            || name.len() > 128
            || name.starts_with(['-', '.'])
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte))
        {
            return Err("invalid monitor connector");
        }
        Ok(Self(name.to_owned()))
    }
}

// Includes physical identifiers for comparison only. Never display or persist
// this row (it may contain a serial number).
#[derive(Eq, PartialEq)]
struct MonitorSnapshot {
    identity: String,
    width: u32,
    height: u32,
}

fn parse_monitor(row: String, name: &MonitorName) -> Result<MonitorSnapshot> {
    let fields: Vec<_> = row.split('\t').collect();
    let [id, connector, _, _, _, x, y, width, height, scale] = fields.as_slice() else {
        return Err("invalid capture monitor metadata");
    };
    if *connector != name.0
        || id.parse::<u32>().is_err()
        || x.parse::<i32>().is_err()
        || y.parse::<i32>().is_err()
    {
        return Err("invalid capture monitor identity or geometry");
    }
    let width: u32 = width.parse().map_err(|_| "invalid monitor width")?;
    let height: u32 = height.parse().map_err(|_| "invalid monitor height")?;
    let scale: f64 = scale.parse().map_err(|_| "invalid monitor scale")?;
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
        return Err("invalid capture geometry");
    }
    // Limit native buffer dimensions as well as the final logical image:
    // Grim can allocate a native-size Wayland buffer before rescaling.
    if width > 8192
        || height > 8192
        || width
            .checked_mul(height)
            .is_none_or(|pixels| pixels > MAX_PIXELS)
    {
        return Err("native monitor size exceeds capture limit");
    }
    // Capture at explicit scale 1, in logical output pixels. Non-integral
    // sizes and transformed outputs are deferred to avoid guessing geometry.
    let logical_width = f64::from(width) / scale;
    let logical_height = f64::from(height) / scale;
    if logical_width.fract() != 0.0
        || logical_height.fract() != 0.0
        || !(1.0..=4096.0).contains(&logical_width)
        || !(1.0..=4096.0).contains(&logical_height)
    {
        return Err("unsupported capture dimensions");
    }
    let width = logical_width as u32;
    let height = logical_height as u32;
    if width
        .checked_mul(height)
        .is_none_or(|pixels| pixels > MAX_PIXELS)
    {
        return Err("capture exceeds pixel limit");
    }
    Ok(MonitorSnapshot {
        identity: row,
        width,
        height,
    })
}

fn unlocked(backend: &Omarchy<'_>) -> Result<()> {
    let state = backend
        .query(
            "locked",
            r#"if type == "object" and .locked == false
        then "unlocked" else error("locked or unknown") end"#,
        )
        .map_err(|_| "session is locked or lock state could not be verified")?;
    if state != "unlocked" {
        return Err("session is locked or lock state could not be verified");
    }
    Ok(())
}

fn check_versions(backend: &Omarchy<'_>) -> Result<()> {
    // The source-reviewed narrow path is tied to the installed versions.
    let version = backend.query(
        "version",
        r#"if type == "object" and .version == "0.57.2"
        and .commit == "11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947" and .dirty == false
        then "supported" else "unsupported" end"#,
    )?;
    if version != "supported" {
        return Err("unsupported Hyprland version for screenshot");
    }
    let version = backend.output(
        Omarchy::bounded("5s", "pacman").args(["-Q", "grim"]),
        false,
        7,
    )?;
    if !version.status.success() || version.stdout != b"grim 1.5.0-2\n" {
        return Err("unsupported or unavailable Grim version");
    }
    Ok(())
}

fn snapshot(backend: &Omarchy<'_>, monitor: &MonitorName) -> Result<MonitorSnapshot> {
    unlocked(backend)?;
    // The connector has a closed ASCII grammar; interpolation is only into
    // this fixed jq filter, never shell or Lua.
    let row = backend.query(
        "monitors",
        &format!(
            r#"
        if type == "array" and all(.[]; (.name | type == "string")) then
          [.[] | select(.name == "{}")] |
          if length == 1 then .[0] |
            if ([.id,.x,.y,.width,.height,.scale] | all(.[]; type == "number"))
              and ([.make,.model,.serial] | all(.[]; type == "string"))
              and .disabled == false and .dpmsStatus == true and .mirrorOf == "none"
              and .transform == 0
            then [.id,.name,.make,.model,.serial,.x,.y,.width,.height,.scale] | @tsv
            else error("unsupported monitor") end
          else error("missing or ambiguous monitor") end
        else error("monitors") end
        "#,
            monitor.0
        ),
    )?;
    let state = parse_monitor(row, monitor)?;
    unlocked(backend)?;
    Ok(state)
}

struct Plan {
    monitor: MonitorSnapshot,
    destination: Destination,
}

fn plan(backend: &Omarchy<'_>, monitor: &MonitorName, path: &Path) -> Result<Plan> {
    check_versions(backend)?;
    let destination = Destination::inspect(path)?;
    let monitor = snapshot(backend, monitor)?;
    Ok(Plan {
        monitor,
        destination,
    })
}

pub fn plan_monitor(monitor: &str, path: &str) -> Result<()> {
    let monitor = MonitorName::parse(monitor)?;
    let plan = plan(&Omarchy::connect()?, &monitor, Path::new(path))?;
    println!(
        "Plan: capture monitor {} ({}x{} logical pixels) to a new PNG file.",
        monitor.0, plan.monitor.width, plan.monitor.height
    );
    if !LIVE_CAPTURE_APPROVED {
        println!("Live screenshot capture is disabled pending maintainer lock-transition review.");
    }
    println!("No capture or file write performed.");
    Ok(())
}

pub fn apply_monitor(monitor: &str, path: &str) -> Result<()> {
    let monitor = MonitorName::parse(monitor)?;
    // No user-accessible command can reach Grim while this policy is closed.
    if !LIVE_CAPTURE_APPROVED {
        return Err(
            "live screenshot capture is disabled pending maintainer lock-transition review",
        );
    }
    Execution::run(|execution| capture(execution, &monitor, Path::new(path), Path::new("grim")))
}

// Private implementation. The production caller uses the fixed installed
// helper only after the policy gate. Unit-test subprocesses inject a fake
// executable by absolute path, with an isolated compositor fixture.
fn capture(execution: &Execution, monitor: &MonitorName, path: &Path, grim: &Path) -> Result<()> {
    let backend = Omarchy::for_execution(execution)?;
    let proposed = plan(&backend, monitor, path)?;
    let current = plan(&backend, monitor, path)?;
    if proposed.monitor != current.monitor
        || !proposed.destination.same_parent(&current.destination)
    {
        return Err("capture monitor or destination changed; action cancelled");
    }

    let result = backend.output(
        Omarchy::bounded("10s", grim).args(["-o", &monitor.0, "-s", "1", "-t", "png", "-"]),
        true,
        12,
    )?;
    if !result.status.success() {
        return Err("screenshot helper failed");
    }
    execution.verifying()?;
    png::validate(
        &result.stdout,
        current.monitor.width,
        current.monitor.height,
    )?;
    if snapshot(&backend, monitor)? != current.monitor {
        return Err("capture monitor changed");
    }
    current.destination.revalidate()?;
    execution.checkpoint()?;
    let temporary = current.destination.stage(&result.stdout)?;
    // Check again after staging, before any pathname becomes visible.
    if snapshot(&backend, monitor)? != current.monitor {
        return Err("capture monitor changed before publication");
    }
    current.destination.revalidate()?;
    execution.publish(|| current.destination.publish(&temporary))
}

#[cfg(test)]
mod tests;
