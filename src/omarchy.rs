use crate::runtime::{
    ActiveWindow, Backend, BindingCatalog, Result, Snapshot, WorkspaceId, focus_expression,
};
use std::process::{Command, Output, Stdio};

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

    /// Filter only required fields via jq. Never output or store window titles,
    /// process metadata, compositor logs or full JSON.
    fn query(query: &str, filter: &str) -> Result<String> {
        let mut compositor = Self::bounded("5s", "hyprctl")
            .args(["-j", query])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| "cannot start bounded hyprctl query")?;
        let stream = compositor.stdout.take().ok_or("query pipe unavailable")?;
        let filtered = Self::bounded("6s", "jq")
            .args(["-er", filter])
            .stdin(Stdio::from(stream))
            .output();
        let status = compositor.wait().map_err(|_| "hyprctl query wait failed")?;
        if !status.success() {
            return Err("hyprctl query failed or timed out");
        }
        let output = filtered.map_err(|_| "cannot run jq")?;
        let result = Self::checked(output, "invalid compositor response or jq unavailable")?;
        Ok(result.trim_end_matches('\n').to_owned())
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
        let workspace = Self::query(
            "activeworkspace",
            r#"if type == "object" and (.id | type == "number") then .id else error("workspace") end"#,
        )?
        .parse()?;
        let window = Self::query(
            "activewindow",
            r#"if type != "object" then error("window") elif length == 0 then "none" elif (.address | type == "string") and (.workspace.id | type == "number") then [.address, .workspace.id] | @tsv else error("window") end"#,
        )?;
        let window = ActiveWindow::parse(&window)?;
        if window.as_ref().is_some_and(|window| window.workspace != workspace) {
            return Err("active workspace and window disagree; refusing an inconsistent snapshot");
        }
        Ok(Snapshot { workspace, window })
    }

    fn dispatch_focus(&self, target: WorkspaceId) -> Result<()> {
        let expression = focus_expression(target);
        let output = Self::bounded("5s", "omarchy-menu-keybindings")
            .args(["--dispatch", "lua", &expression])
            .output()
            .map_err(|_| "cannot start bounded native workspace dispatch")?;
        let result = Self::checked(output, "native workspace dispatch failed; outcome unverified")?;
        if result.trim() != "ok" {
            return Err("native dispatch did not acknowledge success; outcome unverified");
        }
        Ok(())
    }
}
