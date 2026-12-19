use crate::runtime::{
    ActiveWindow, Backend, BindingCatalog, Direction, FocusTarget, Result, Snapshot, WindowBackend,
    WindowSnapshot, WorkspaceId,
};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

// The Omarchy state file has one TSV row per known monitor: block, current
// connector (empty for disconnected monitors), and physical identity.
// Never emit the identity. Reject duplicate assignments and malformed rows.
fn monitor_block(records: &str, focused: &str) -> Option<u32> {
    let mut blocks = BTreeSet::new();
    let mut connectors = BTreeSet::new();
    let mut selected = None;
    for line in records.lines() {
        let mut row = line.splitn(3, '\t');
        let number = row.next()?;
        let connector = row.next()?;
        let identity = row.next()?;
        let block = number.parse::<u32>().ok()?;
        if block.to_string() != number
            || block > (i32::MAX as u32 - 10) / 10
            || identity.trim().is_empty()
            || !blocks.insert(block)
            || (!connector.is_empty()
                && (!valid_monitor(connector) || !connectors.insert(connector)))
        {
            return None;
        }
        if connector == focused {
            selected = Some(block);
        }
    }
    selected
}

fn valid_monitor(monitor: &str) -> bool {
    !monitor.is_empty()
        && monitor.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

fn focused_block(monitor: &str) -> Option<u32> {
    let home = std::env::var_os("XDG_STATE_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let home = std::env::var_os("HOME").filter(|path| !path.is_empty())?;
            Some(PathBuf::from(home).join(".local/state"))
        })?;
    if !home.is_absolute() {
        return None;
    }
    let path = home.join("omarchy/monitors/workspaces");
    let metadata = std::fs::metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > 64 * 1024 {
        return None;
    }
    let records = std::fs::read_to_string(path).ok()?;
    monitor_block(&records, monitor)
}

/// Only fixed helper commands are launched; no shell is involved.
/// All calls have a wall-clock bound supplied by GNU coreutils timeout.
pub struct Omarchy;

impl Omarchy {
    pub fn connect() -> Result<Self> {
        if std::env::var_os("WAYLAND_DISPLAY").is_none_or(|value| value.is_empty())
            || std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")
                .is_none_or(|value| value.is_empty())
        {
            return Err("a live Hyprland Wayland session is required");
        }
        Ok(Self)
    }

    fn bounded(seconds: &str, program: &str) -> Command {
        let mut command = Command::new("timeout");
        command
            .args(["--kill-after=1s", seconds, program])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn checked(output: Output, error: &'static str) -> Result<String> {
        if !output.status.success() {
            return Err(error);
        }
        String::from_utf8(output.stdout).map_err(|_| "helper output was not UTF-8")
    }

    // jq filters use explicit halt_error codes for recognized but unsupported
    // desktop states. Other jq errors are classified without echoing stderr.
    fn query_error(query: &str, code: Option<i32>) -> &'static str {
        match code {
            Some(20) => {
                "unsupported active workspace: window navigation requires exactly two windows"
            }
            Some(21) => "unsupported active workspace: expected a regular workspace",
            Some(22) => "unsupported active workspace: fullscreen window present",
            Some(23) => "unsupported active workspace layout: expected dwindle or master",
            Some(24) => {
                "unsupported focused monitor: expected one focused, enabled, powered-on, non-mirrored monitor without a special workspace"
            }
            Some(25) => {
                "unsupported client topology: expected two local windows and no interfering clients"
            }
            Some(26) => {
                "unsupported tiled window: check workspace and monitor membership, mapping, visibility, input, floating, pinning, fullscreen, grouping and swallowing"
            }
            Some(27) => "unsupported active window: no window focused",
            Some(3) => "invalid jq filter expression",
            Some(2) => "jq invocation or system error",
            _ => match query {
                "activeworkspace" => "malformed activeworkspace compositor response",
                "monitors" => "malformed monitors compositor response",
                "clients" => "malformed clients compositor response",
                "activewindow" => "malformed activewindow compositor response",
                "workspaces" => "malformed workspaces compositor response",
                _ => "malformed compositor response",
            },
        }
    }

    /// Filter only required fields via jq. Never output or store window titles,
    /// process metadata, compositor logs or full JSON.
    fn query(query: &str, filter: &str) -> Result<String> {
        let mut compositor = Self::bounded("5s", "hyprctl")
            .args(["-j", query])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    "GNU timeout helper unavailable"
                } else {
                    "cannot start bounded hyprctl query"
                }
            })?;
        let stream = compositor.stdout.take().ok_or("query pipe unavailable")?;
        let filtered = Self::bounded("6s", "jq")
            .args(["-er", filter])
            .stdin(Stdio::from(stream))
            .output();
        let status = compositor.wait().map_err(|_| "hyprctl query wait failed")?;
        let output = filtered.map_err(|_| "cannot start bounded jq query")?;
        // A missing jq may cause the upstream pipe to close prematurely.
        // Classify its launcher failure before interpreting hyprctl's status.
        match output.status.code() {
            Some(127) => return Err("jq helper unavailable"),
            Some(126) => return Err("jq helper could not be executed"),
            Some(125) => return Err("GNU timeout failed while running jq"),
            Some(124 | 137) => return Err("jq query timed out"),
            _ => {}
        }
        if !status.success() {
            return Err(match status.code() {
                Some(127) => "hyprctl helper unavailable",
                Some(126) => "hyprctl helper could not be executed",
                Some(125) => "GNU timeout failed while running hyprctl",
                Some(124 | 137) => "hyprctl query timed out",
                _ => "hyprctl query failed",
            });
        }
        if !output.status.success() {
            return Err(Self::query_error(query, output.status.code()));
        }
        let result =
            String::from_utf8(output.stdout).map_err(|_| Self::query_error(query, None))?;
        let result = result.trim_end_matches('\n');
        if result.is_empty() {
            return Err(Self::query_error(query, None));
        }
        Ok(result.to_owned())
    }
    // Called exclusively with a reconstructed typed focus expression.
    fn dispatch_expression(expression: &str) -> Result<()> {
        let output = Self::bounded("5s", "omarchy-menu-keybindings")
            .args(["--dispatch", "lua", expression])
            .output()
            .map_err(|_| "cannot start bounded native focus dispatch")?;
        let result = Self::checked(output, "native focus dispatch failed; outcome unverified")?;
        if result.trim() != "ok" {
            return Err("native dispatch did not acknowledge success; outcome unverified");
        }
        Ok(())
    }
}

impl Backend for Omarchy {
    fn bindings(&self) -> Result<BindingCatalog> {
        let output = Self::bounded("15s", "omarchy-menu-keybindings")
            .arg("--records")
            .output()
            .map_err(|_| "cannot start bounded Omarchy binding discovery")?;
        let records = Self::checked(output, "Omarchy binding discovery failed or timed out")?;
        BindingCatalog::parse(&records)
    }

    fn snapshot(&self) -> Result<Snapshot> {
        let active = Self::query(
            "activeworkspace",
            r#"if type == "object" and (.id | type == "number") and (.monitor | type == "string") then [.id, .monitor] | @tsv else error("workspace") end"#,
        )?;
        let (id, monitor) = active.split_once('\t').ok_or("invalid active workspace")?;
        let workspace = id.parse()?;
        if !valid_monitor(monitor) {
            return Err("invalid active monitor");
        }
        let monitor_block = focused_block(monitor);
        let window = Self::query(
            "activewindow",
            r#"if type != "object" then error("window") elif length == 0 then "none" elif (.address | type == "string") and (.workspace.id | type == "number") then [.address, .workspace.id] | @tsv else error("window") end"#,
        )?;
        let window = ActiveWindow::parse(&window)?;
        if window.as_ref().is_some_and(|window| window.workspace != workspace) {
            return Err("active workspace and window disagree; refusing an inconsistent snapshot");
        }
        Ok(Snapshot {
            workspace,
            window,
            monitor: monitor.to_owned(),
            monitor_block,
        })
    }

    fn slot_target_exists_locally(&self, target: WorkspaceId, monitor: &str) -> Result<bool> {
        // Only a validated numeric ID is interpolated into this fixed jq filter.
        let filter = format!(
            r#"if type != "array" then error("workspaces") else
              [ .[] | select(.id == {target}) | .monitor ] |
              if length == 0 then "absent"
              elif length == 1 and (.[0] | type == "string") then "present\t" + .[0]
              else error("workspace owner") end end"#
        );
        let result = Self::query("workspaces", &filter)?;
        if result == "absent" {
            return Ok(false);
        }
        if result.strip_prefix("present\t") == Some(monitor) {
            return Ok(true);
        }
        Err("target workspace is not on the focused monitor; refusing implicit move")
    }

    fn dispatch_focus(&self, target: FocusTarget) -> Result<()> {
        Self::dispatch_expression(&target.expression())
    }
}

// The supported 0.57.2 interface exposes these flags explicitly. Every
// required property must be present; jq comparisons reject missing values.
// Only the ephemeral identity and rectangle leave jq.
const TILED_WINDOW: &str = r#"
    def integer: type == "number" and floor == .;
    def valid_membership:
      type == "object" and (.workspace | type == "object")
      and (.workspace.id | integer) and (.workspace.type | type == "string")
      and (.monitor | integer) and (.visible | type == "boolean")
      and (.pinned | type == "boolean");
    def tiled_row($workspace; $monitor):
      if (valid_membership
        and (.address | type == "string")
        and ([.mapped, .hidden, .acceptsInput, .floating, .pinFullscreened]
          | all(.[]; type == "boolean"))
        and (.fullscreen | integer) and (.fullscreenClient | integer)
        and (.grouped | type == "array") and (.swallowing | type == "string")
        and (.at | type == "array" and length == 2 and all(.[]; integer))
        and (.size | type == "array" and length == 2 and all(.[]; integer))) | not
      then error("malformed client")
      elif .workspace.id == $workspace and .workspace.type == "normal"
        and .monitor == $monitor and .mapped == true and .visible == true
        and .hidden == false and .acceptsInput == true and .floating == false
        and .pinned == false and .pinFullscreened == false
        and .fullscreen == 0 and .fullscreenClient == 0
        and .grouped == [] and .swallowing == "0x0"
      then [.address, .workspace.id, .at[], .size[]] | @tsv
      else null | halt_error(26) end;
"#;

impl WindowBackend for Omarchy {
    fn window_snapshot(&self) -> Result<WindowSnapshot> {
        let workspace_context = Self::query(
            "activeworkspace",
            r#"
            if (type == "object" and (.type | type == "string")
              and (.id | type == "number") and (.monitor | type == "string")
              and (.monitorID | type == "number")
              and (.windows | type == "number" and floor == . and . >= 0)
              and (.hasfullscreen | type == "boolean")
              and (.tiledLayout | type == "string")) | not
            then error("workspace")
            elif .type != "normal" then null | halt_error(21)
            elif .windows != 2 then null | halt_error(20)
            elif .hasfullscreen then null | halt_error(22)
            elif .tiledLayout != "dwindle" and .tiledLayout != "master"
              then null | halt_error(23)
            else [.id, .monitor, .monitorID, .tiledLayout] | @tsv end
        "#,
        )?;
        let fields: Vec<_> = workspace_context.split('\t').collect();
        let [workspace, monitor, monitor_id, layout] = fields.as_slice() else {
            return Err("invalid active workspace context");
        };
        let workspace: WorkspaceId = workspace.parse()?;
        let monitor_id: u32 = monitor_id
            .parse()
            .map_err(|_| "invalid focused monitor ID")?;
        if !valid_monitor(monitor) {
            return Err("invalid focused monitor");
        }

        // Refuse special-workspace overlays and inconsistent monitor ownership.
        let monitor_row = Self::query(
            "monitors",
            r#"
            if type == "array" and all(.[]; (.focused | type == "boolean")) then
              [.[] | select(.focused)] |
              if length != 1 then null | halt_error(24)
              elif (.[0] |
                ([.disabled, .dpmsStatus] | all(.[]; type == "boolean"))
                and ([.mirrorOf, .activeWorkspace.type, .specialWorkspace.type,
                  .specialWorkspace.name, .specialWorkspace.address, .name]
                    | all(.[]; type == "string"))
                and ([.id, .activeWorkspace.id] | all(.[]; type == "number"))) | not
              then error("monitor")
              elif (.[0] |
                .disabled == false and .dpmsStatus == true and .mirrorOf == "none"
                and .activeWorkspace.type == "normal"
                and .specialWorkspace.type == "" and .specialWorkspace.name == ""
                and (.specialWorkspace.address == "" or .specialWorkspace.address == "0x0"))
              then .[0] | [.id, .name, .activeWorkspace.id] | @tsv
              else null | halt_error(24) end
            else error("monitors") end
        "#,
        )?;
        if monitor_row != format!("{monitor_id}\t{monitor}\t{workspace}") {
            return Err("active workspace and focused monitor disagree");
        }

        // Interpolate only validated numeric values into the fixed jq program.
        // Use lexical variables so both filters share exactly the same eligibility checks.
        let prefix = format!("{workspace} as $workspace | {monitor_id} as $monitor |");
        // Hyprland 0.57.2 may return visible=true for an ordinary unpinned
        // client on an inactive regular workspace. Active workspace ownership
        // was confirmed above; pinned clients and visible special/unknown
        // workspace clients on this monitor still participate in the check.
        let clients = Self::query(
            "clients",
            &format!(
                r#"{TILED_WINDOW}
            {prefix}
            if type == "array" and all(.[]; valid_membership)
            then [.[] | select(.workspace.id == $workspace
                or (.monitor == $monitor and (.pinned
                  or (.visible and (.workspace.type != "normal" or .workspace.id <= 0)))))]
              | if length == 2 then .[] | tiled_row($workspace; $monitor)
                else null | halt_error(25) end
            else error("clients") end
        "#
            ),
        )?;
        let active = Self::query(
            "activewindow",
            &format!(
                r#"{TILED_WINDOW} {prefix}
                if type == "object" and length == 0 then null | halt_error(27)
                else tiled_row($workspace; $monitor) end"#
            ),
        )?;
        WindowSnapshot::parse(
            workspace,
            (*monitor).to_owned(),
            monitor_id,
            (*layout).to_owned(),
            &active,
            &clients,
        )
    }

    fn dispatch_window(&self, direction: Direction) -> Result<()> {
        Self::dispatch_expression(direction.expression())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_persistent_monitor_block_without_using_monitor_ids_or_identities() {
        let rows = "0\teDP-1\tfixture laptop\n1\t\tfixture disconnected\n2\tDP-1\tfixture dock\n";
        assert_eq!(monitor_block(rows, "eDP-1"), Some(0));
        assert_eq!(monitor_block(rows, "DP-1"), Some(2));
        assert_eq!(monitor_block(rows, "DP-2"), None);
    }

    #[test]
    fn rejects_invalid_or_duplicate_monitor_mapping() {
        for rows in [
            "0\tDP-1\tfixture\n1\tDP-1\tother",
            "0\tDP-1\tfixture\n0\tDP-2\tother",
            "00\tDP-1\tfixture",
            "214748365\tDP-1\tfixture",
            "0\tDP-1",
            "0\tDP-1\t",
            "0\tDP-1\tfixture\nbad",
        ] {
            assert_eq!(monitor_block(rows, "DP-1"), None);
        }
    }
}
