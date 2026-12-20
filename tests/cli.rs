#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "omasky-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self { root };
        fs::create_dir(fixture.path("runtime")).unwrap();
        fs::set_permissions(fixture.path("runtime"), fs::Permissions::from_mode(0o700)).unwrap();
        fixture.write("workspace", "1\n");
        fixture.write("monitor", "eDP-1\n");
        fs::create_dir_all(fixture.path("state/omarchy/monitors")).unwrap();
        fixture.script(
            "hyprctl",
            r#"#!/bin/sh
case "$1 $2" in
  "-j activeworkspace")
    printf '{"id":%s,"monitor":"%s"}\n' "$(cat "$FIXTURE/workspace")" "$(cat "$FIXTURE/monitor")"
    ;;
  "-j workspaces")
    if [ -f "$FIXTURE/workspaces" ]; then
      cat "$FIXTURE/workspaces"
    else
      printf '[{"id":%s,"monitor":"%s"}]\n' "$(cat "$FIXTURE/workspace")" "$(cat "$FIXTURE/monitor")"
    fi
    ;;
  "-j activewindow")
    printf '{"address":"0x10","workspace":{"id":%s},"title":"fixture-secret-title"}\n' "$(cat "$FIXTURE/workspace")"
    ;;
  *) exit 2 ;;
esac
"#,
        );
        fixture.script(
            "omarchy-menu-keybindings",
            r#"#!/bin/sh
case "$1" in
  --records)
    if [ -f "$FIXTURE/slot-mode" ]; then
      for slot in 1 2 3 4 5 6 7 8 9 10; do
        printf '%s\t%s\t%s\n' "SUPER + $((slot % 10)) → fixture label" lua "o.workspaces.focus($slot)"
      done
    else
      printf '%s\t%s\t%s\n' 'SUPER ALT + 9 → example' lua 'hl.dsp.focus({ workspace = "3" })'
      printf '%s\t%s\t%s\n' 'SUPER + 3 → fixture-private-label' exec 'fixture-command'
    fi
    ;;
  --dispatch)
    [ "$#" -eq 3 ] && [ "$2" = lua ] || exit 3
    if [ -f "$FIXTURE/slot-mode" ]; then
      [ "$3" = 'o.workspaces.focus(3)' ] || exit 3
      target=13
    else
      [ "$3" = 'hl.dsp.focus({ workspace = "3" })' ] || exit 3
      target=3
    fi
    printf '%s\n' "$3" >> "$FIXTURE/dispatches"
    if [ ! -f "$FIXTURE/no-change" ]; then
      printf '%s\n' "$target" > "$FIXTURE/workspace"
    fi
    printf 'ok\n'
    ;;
  *) exit 2 ;;
esac
"#,
        );
        fixture
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn write(&self, name: &str, content: &str) {
        fs::write(self.path(name), content).unwrap();
    }

    fn script(&self, name: &str, body: &str) {
        self.write(name, body);
        fs::set_permissions(self.path(name), fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut paths = vec![self.root.clone()];
        if let Some(path) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&path));
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_omasky"));
        command
            .args(args)
            .env("PATH", std::env::join_paths(paths).unwrap())
            .env("WAYLAND_DISPLAY", "fixture")
            .env("HYPRLAND_INSTANCE_SIGNATURE", "fixture")
            .env("FIXTURE", &self.root)
            .env("XDG_STATE_HOME", self.path("state"))
            .env("XDG_RUNTIME_DIR", self.path("runtime"));
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn spawn(&self, args: &[&str]) -> Child {
        self.command(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn dispatches(&self) -> String {
        fs::read_to_string(self.path("dispatches")).unwrap_or_default()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn fake_helpers_verify_argv_privacy_and_single_dispatch() {
    let fixture = Fixture::new();
    let discovery = fixture.run(&["doctor"]);
    assert!(discovery.status.success(), "{discovery:?}");
    assert!(!stdout(&discovery).contains("fixture-secret-title"));

    let bindings = fixture.run(&["bindings"]);
    assert!(bindings.status.success());
    assert!(stdout(&bindings).contains("Workspace 3: SUPER ALT + 9"));
    assert!(!stdout(&bindings).contains("fixture-private-label"));
    assert!(!stdout(&bindings).contains("fixture-command"));

    let plan = fixture.run(&["plan", "workspace", "3"]);
    assert!(plan.status.success());
    assert!(stdout(&plan).contains("No desktop action dispatched."));
    assert!(!fixture.path("dispatches").exists());

    let rejected = fixture.run(&["apply", "workspace", "3;bad"]);
    assert!(!rejected.status.success());
    assert_eq!(fixture.dispatches(), "");

    let applied = fixture.run(&["apply", "workspace", "3"]);
    assert!(applied.status.success(), "{applied:?}");
    assert!(stdout(&applied).contains("Verified active workspace: 3"));
    assert_eq!(fixture.dispatches(), "hl.dsp.focus({ workspace = \"3\" })\n");

    let no_op = fixture.run(&["apply", "workspace", "3"]);
    assert!(no_op.status.success());
    assert!(stdout(&no_op).contains("Already on workspace 3"));
    assert_eq!(fixture.dispatches().lines().count(), 1);
}

#[test]
fn fake_helper_does_not_retry_unverified_dispatch() {
    let fixture = Fixture::new();
    fixture.write("no-change", "");
    let output = fixture.run(&["apply", "workspace", "3"]);
    assert!(!output.status.success());
    assert_eq!(fixture.dispatches().lines().count(), 1);
    assert!(String::from_utf8(output.stderr).unwrap().contains("no retry"));
}

fn slot_fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.write("slot-mode", "");
    fixture.write("workspace", "11\n");
    fixture.write("monitor", "DP-1\n");
    fixture.write(
        "state/omarchy/monitors/workspaces",
        "0\teDP-1\tfixture-private-display\n1\tDP-1\tfixture-private-serial\n",
    );
    fixture
}

#[test]
fn native_slots_use_exact_wrapper_and_focused_monitor_block() {
    let fixture = slot_fixture();
    let discovery = fixture.run(&["doctor"]);
    assert!(discovery.status.success(), "{discovery:?}");
    assert!(stdout(&discovery).contains("Supported workspace targets: 10"));
    assert!(!stdout(&discovery).contains("fixture-private"));

    let bindings = fixture.run(&["bindings"]);
    assert!(bindings.status.success());
    assert!(stdout(&bindings).contains("Workspace slot 10: SUPER + 0"));

    let plan = fixture.run(&["plan", "workspace", "3"]);
    assert!(plan.status.success(), "{plan:?}");
    assert!(stdout(&plan).contains("Expected Hyprland workspace ID: 13"));
    assert_eq!(fixture.dispatches(), "");

    let applied = fixture.run(&["apply", "workspace", "3"]);
    assert!(applied.status.success(), "{applied:?}");
    assert!(stdout(&applied).contains("Verified active workspace: 13"));
    assert_eq!(fixture.dispatches(), "o.workspaces.focus(3)\n");

    let no_op = fixture.run(&["apply", "workspace", "3"]);
    assert!(no_op.status.success(), "{no_op:?}");
    assert!(stdout(&no_op).contains("Already on workspace 13"));
    assert_eq!(fixture.dispatches().lines().count(), 1);
}

#[test]
fn native_slot_never_reclaims_another_monitor_or_guesses_unknown_mapping() {
    let fixture = slot_fixture();
    fixture.write("workspaces", r#"[{"id":13,"monitor":"eDP-1"}]"#);
    let output = fixture.run(&["apply", "workspace", "3"]);
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains("implicit move"));
    assert_eq!(fixture.dispatches(), "");

    fs::remove_file(fixture.path("workspaces")).unwrap();
    fs::remove_file(fixture.path("state/omarchy/monitors/workspaces")).unwrap();
    let output = fixture.run(&["plan", "workspace", "3"]);
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains("block unavailable"));
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn native_slot_does_not_retry_when_absolute_postcondition_fails() {
    let fixture = slot_fixture();
    fixture.write("no-change", "");
    let output = fixture.run(&["apply", "workspace", "3"]);
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains("no retry"));
    assert_eq!(fixture.dispatches(), "o.workspaces.focus(3)\n");
}

fn window_json(address: &str, x: i32, y: i32) -> String {
    format!(
        r#"{{"address":"{address}","workspace":{{"id":1,"type":"normal"}},
        "monitor":0,"at":[{x},{y}],"size":[100,100],"mapped":true,
        "visible":true,"hidden":false,"acceptsInput":true,"floating":false,
        "pinned":false,"pinFullscreened":false,"fullscreen":0,"fullscreenClient":0,
        "grouped":[],"swallowing":"0x0","title":"fixture-secret-window-title",
        "class":"fixture-secret-class"}}"#
    )
}

fn window_fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.write("first", &window_json("0x11", 0, 0));
    fixture.write("second", &window_json("0x22", 110, 0));
    fixture.write("active", "first");
    fixture.write(
        "workspace-json",
        r#"{"id":1,"type":"normal","monitor":"fixture-monitor",
        "monitorID":0,"windows":2,"hasfullscreen":false,"tiledLayout":"dwindle"}"#,
    );
    fixture.write(
        "monitors-json",
        r#"[{"id":0,"name":"fixture-monitor","focused":true,
        "disabled":false,"dpmsStatus":true,"mirrorOf":"none",
        "activeWorkspace":{"id":1,"type":"normal"},
        "specialWorkspace":{"address":"","name":"","type":""},
        "serial":"fixture-secret-serial"}]"#,
    );
    fixture.write(
        "records",
        concat!(
            "ALT + H → fixture-private-label\tlua\thl.dsp.focus({ direction = \"l\" })\n",
            "ALT + L → fixture-private-label\tlua\thl.dsp.focus({ direction = \"r\" })\n",
            "ALT + K → fixture-private-label\tlua\thl.dsp.focus({ direction = \"u\" })\n",
            "ALT + J → fixture-private-label\tlua\thl.dsp.focus({ direction = \"d\" })\n",
        ),
    );
    fixture.script(
        "hyprctl",
        r#"#!/bin/sh
case "$1 $2" in
  "-j activeworkspace") cat "$FIXTURE/workspace-json" ;;
  "-j monitors") cat "$FIXTURE/monitors-json" ;;
  "-j clients")
    if [ -f "$FIXTURE/change-second" ]; then
      if [ -f "$FIXTURE/clients-read" ]; then
        cp "$FIXTURE/change-second" "$FIXTURE/second"
      fi
      touch "$FIXTURE/clients-read"
    fi
    if [ -f "$FIXTURE/clients-json" ]; then
      cat "$FIXTURE/clients-json"
    else
      printf '[%s,%s]\n' "$(cat "$FIXTURE/first")" "$(cat "$FIXTURE/second")"
    fi
    ;;
  "-j activewindow") cat "$FIXTURE/$(cat "$FIXTURE/active")" ;;
  *) exit 2 ;;
esac
"#,
    );
    fixture.script(
        "omarchy-menu-keybindings",
        r#"#!/bin/sh
case "$1" in
  --records)
    if [ -f "$FIXTURE/change-bindings" ] && [ -f "$FIXTURE/records-read" ]; then
      cat "$FIXTURE/change-bindings"
    else
      cat "$FIXTURE/records"
    fi
    touch "$FIXTURE/records-read"
    ;;
  --dispatch)
    [ "$#" -eq 3 ] && [ "$2" = lua ] || exit 3
    case "$3" in
      'hl.dsp.focus({ direction = "r" })'|'hl.dsp.focus({ direction = "d" })') target=second ;;
      'hl.dsp.focus({ direction = "l" })'|'hl.dsp.focus({ direction = "u" })') target=first ;;
      *) exit 3 ;;
    esac
    printf '%s\n' "$3" >> "$FIXTURE/dispatches"
    if [ ! -f "$FIXTURE/no-change" ]; then
      printf '%s' "$target" > "$FIXTURE/active"
    fi
    if [ -f "$FIXTURE/bad-ack" ]; then
      printf 'fixture-private-error\n'
    else
      printf 'ok\n'
    fi
    ;;
  *) exit 2 ;;
esac
"#,
    );
    fixture
}

#[test]
fn window_discovery_plan_and_apply_use_exact_native_argv_without_sensitive_output() {
    let fixture = window_fixture();
    let bindings = fixture.run(&["bindings"]);
    assert!(bindings.status.success(), "{bindings:?}");
    for (direction, chord) in [("left", "H"), ("right", "L"), ("up", "K"), ("down", "J")] {
        assert!(stdout(&bindings).contains(&format!("Window {direction}: ALT + {chord}")));
    }
    let plan = fixture.run(&["plan", "window", "right"]);
    assert!(plan.status.success(), "{plan:?}");
    assert!(stdout(&plan).contains("Matching binding: ALT + L"));
    assert!(stdout(&plan).contains("No desktop action dispatched."));
    assert_eq!(fixture.dispatches(), "");
    let output = fixture.run(&["apply", "window", "right"]);
    assert!(output.status.success(), "{output:?}");
    assert!(stdout(&output).contains("Verified active window: right tiled neighbour"));
    assert_eq!(
        fixture.dispatches(),
        "hl.dsp.focus({ direction = \"r\" })\n"
    );
    let left = fixture.run(&["apply", "window", "left"]);
    assert!(left.status.success(), "{left:?}");
    assert_eq!(fixture.dispatches().lines().count(), 2);
    assert!(
        fixture
            .dispatches()
            .ends_with("hl.dsp.focus({ direction = \"l\" })\n")
    );
    for output in [bindings, plan, output, left] {
        for secret in ["fixture-private", "fixture-secret", "0x11", "0x22"] {
            assert!(!stdout(&output).contains(secret));
            assert!(!String::from_utf8_lossy(&output.stderr).contains(secret));
        }
    }
}

#[test]
fn window_vertical_actions_and_invalid_directions() {
    let fixture = window_fixture();
    fixture.write("second", &window_json("0x22", 0, 110));
    for direction in ["right", "left", "up", "down;bad", "r", "UP"] {
        let output = fixture.run(&["apply", "window", direction]);
        assert!(!output.status.success(), "{output:?}");
        assert_eq!(fixture.dispatches(), "");
    }
    for direction in ["down", "up"] {
        let output = fixture.run(&["apply", "window", direction]);
        assert!(output.status.success(), "{output:?}");
    }
    assert_eq!(
        fixture.dispatches(),
        "hl.dsp.focus({ direction = \"d\" })\nhl.dsp.focus({ direction = \"u\" })\n"
    );
}

#[test]
fn window_rejects_unsupported_clients_and_workspace_topology() {
    let normal = window_json("0x22", 110, 0);
    for (needle, replacement) in [
        ("\"floating\":false", "\"floating\":true"),
        ("\"grouped\":[]", "\"grouped\":[\"0x11\"]"),
        ("\"fullscreen\":0", "\"fullscreen\":1"),
        ("\"fullscreenClient\":0", "\"fullscreenClient\":2"),
        ("\"mapped\":true", "\"mapped\":false"),
        ("\"visible\":true", "\"visible\":false"),
        ("\"hidden\":false", "\"hidden\":true"),
        ("\"acceptsInput\":true", "\"acceptsInput\":false"),
        ("\"pinned\":false", "\"pinned\":true"),
        ("\"pinFullscreened\":false", "\"pinFullscreened\":true"),
        ("\"swallowing\":\"0x0\"", "\"swallowing\":\"0x33\""),
        ("\"monitor\":0", "\"monitor\":1"),
        ("\"type\":\"normal\"", "\"type\":\"special\""),
        ("\"size\":[100,100]", "\"size\":[100.5,100]"),
        ("\"grouped\":[]", "\"grouped\":null"),
    ] {
        let fixture = window_fixture();
        fixture.write("second", &normal.replace(needle, replacement));
        let output = fixture.run(&["apply", "window", "right"]);
        assert!(!output.status.success(), "accepted {replacement}");
        assert_eq!(fixture.dispatches(), "");
    }
    let fixture = window_fixture();
    let workspace = fs::read_to_string(fixture.path("workspace-json")).unwrap();
    let monitors = fs::read_to_string(fixture.path("monitors-json")).unwrap();
    for (original, file, needle, replacement) in [
        (
            &workspace,
            "workspace-json",
            "\"windows\":2",
            "\"windows\":3",
        ),
        (
            &workspace,
            "workspace-json",
            "\"type\":\"normal\"",
            "\"type\":\"special\"",
        ),
        (
            &workspace,
            "workspace-json",
            "\"hasfullscreen\":false",
            "\"hasfullscreen\":true",
        ),
        (
            &workspace,
            "workspace-json",
            "\"tiledLayout\":\"dwindle\"",
            "\"tiledLayout\":\"scrolling\"",
        ),
        (
            &monitors,
            "monitors-json",
            "\"focused\":true",
            "\"focused\":false",
        ),
        (&monitors, "monitors-json", "\"id\":0", "\"id\":1"),
        (
            &monitors,
            "monitors-json",
            "\"type\":\"\"",
            "\"type\":\"special\"",
        ),
    ] {
        fixture.write(file, &original.replace(needle, replacement));
        let output = fixture.run(&["apply", "window", "right"]);
        assert!(!output.status.success(), "accepted {replacement}");
        assert_eq!(fixture.dispatches(), "");
        fixture.write(file, original);
    }
    let first = window_json("0x11", 0, 0);
    let third = window_json("0x33", 220, 0);
    for clients in [format!("[{first}]"), format!("[{first},{normal},{third}]")] {
        fixture.write("clients-json", &clients);
        assert!(!fixture.run(&["apply", "window", "right"]).status.success());
        assert_eq!(fixture.dispatches(), "");
    }
}

#[test]
fn window_rechecks_geometry_and_bindings_before_dispatch() {
    let fixture = window_fixture();
    fixture.write("change-second", &window_json("0x22", 120, 0));
    let output = fixture.run(&["apply", "window", "right"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("changed"));
    assert_eq!(fixture.dispatches(), "");

    let fixture = window_fixture();
    let records = fs::read_to_string(fixture.path("records")).unwrap();
    fixture.write("change-bindings", &records.replace("ALT + L", "ALT + F8"));
    let output = fixture.run(&["apply", "window", "right"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("changed"));
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn window_unverified_outcomes_are_never_retried() {
    for flag in ["no-change", "bad-ack"] {
        let fixture = window_fixture();
        fixture.write(flag, "");
        let output = fixture.run(&["apply", "window", "right"]);
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("no retry") || error.contains("unverified"));
        assert!(!error.contains("fixture-private-error"));
        assert_eq!(fixture.dispatches().lines().count(), 1);
    }
}

#[test]
fn window_uses_workspace_membership_for_visible_inactive_clients() {
    let fixture = window_fixture();
    let first = window_json("0x11", 0, 0);
    let second = window_json("0x22", 110, 0);
    // Hyprland 0.57.2 reports visible=true for unpinned ordinary clients on
    // an inactive regular workspace on the same monitor.
    let inactive = window_json("0x33", 0, 0).replace("\"id\":1", "\"id\":2");
    fixture.write("clients-json", &format!("[{first},{second},{inactive}]"));
    let plan = fixture.run(&["plan", "window", "right"]);
    assert!(plan.status.success(), "{plan:?}");
    assert!(stdout(&plan).contains("No desktop action dispatched."));
    assert_eq!(fixture.dispatches(), "");

    // Pinned clients and visible special/unknown-workspace clients can
    // affect the focused monitor and must still prevent a plan.
    for interfering in [
        inactive.replace("\"pinned\":false", "\"pinned\":true"),
        inactive
            .replace("\"pinned\":false", "\"pinned\":true")
            .replace("\"visible\":true", "\"visible\":false"),
        inactive.replace("\"pinned\":false", "\"pinned\":null"),
        inactive.replace("\"type\":\"normal\"", "\"type\":\"special\""),
        inactive.replace("\"id\":2", "\"id\":-1"),
    ] {
        fixture.write("clients-json", &format!("[{first},{second},{interfering}]"));
        let output = fixture.run(&["apply", "window", "right"]);
        assert!(!output.status.success(), "{output:?}");
        assert_eq!(fixture.dispatches(), "");
    }
}

#[test]
fn window_diagnostics_distinguish_unsupported_workspace_and_malformed_responses() {
    let fixture = window_fixture();
    let workspace = fs::read_to_string(fixture.path("workspace-json")).unwrap();
    for (needle, replacement, expected) in [
        ("\"windows\":2", "\"windows\":3", "exactly two windows"),
        (
            "\"windows\":2",
            "\"windows\":\"2\"",
            "malformed activeworkspace",
        ),
        (
            "\"hasfullscreen\":false",
            "\"hasfullscreen\":true",
            "fullscreen",
        ),
        (
            "\"tiledLayout\":\"dwindle\"",
            "\"tiledLayout\":\"scrolling\"",
            "layout",
        ),
    ] {
        fixture.write("workspace-json", &workspace.replace(needle, replacement));
        let output = fixture.run(&["plan", "window", "right"]);
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{output:?}"
        );
        assert_eq!(fixture.dispatches(), "");
    }
    fixture.write("workspace-json", &workspace);
    let monitors = fs::read_to_string(fixture.path("monitors-json")).unwrap();
    for (replacement, expected) in [
        ("\"focused\":false", "unsupported focused monitor"),
        ("\"focused\":null", "malformed monitors"),
    ] {
        fixture.write(
            "monitors-json",
            &monitors.replace("\"focused\":true", replacement),
        );
        let output = fixture.run(&["plan", "window", "right"]);
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{output:?}"
        );
    }
    fixture.write("monitors-json", &monitors);
    let second = fs::read_to_string(fixture.path("second")).unwrap();
    for (replacement, expected) in [
        ("\"floating\":true", "unsupported tiled window"),
        ("\"floating\":null", "malformed clients"),
    ] {
        fixture.write("second", &second.replace("\"floating\":false", replacement));
        let output = fixture.run(&["plan", "window", "right"]);
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{output:?}"
        );
    }
    fixture.write("second", &second);
    fixture.write("active", "empty-window");
    fixture.write("empty-window", "{}");
    let output = fixture.run(&["plan", "window", "right"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no window focused"),
        "{output:?}"
    );
    fixture.write("active", "first");
    fixture.write("clients-json", "fixture-secret-invalid-json");
    let output = fixture.run(&["plan", "window", "right"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("malformed clients"), "{output:?}");
    assert!(!error.contains("fixture-secret"));
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn window_diagnostics_distinguish_missing_helpers_without_leaking_stderr() {
    let fixture = window_fixture();
    fixture.script(
        "jq",
        "#!/bin/sh\nprintf 'fixture-secret-error\\n' >&2\nexit 127\n",
    );
    let output = fixture.run(&["plan", "window", "right"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("jq helper unavailable"), "{output:?}");
    assert!(!error.contains("fixture-secret"));
    assert_eq!(fixture.dispatches(), "");

    let fixture = window_fixture();
    fixture.script("hyprctl", "#!/bin/sh\nexit 127\n");
    let output = fixture.run(&["plan", "window", "right"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("hyprctl helper unavailable"),
        "{output:?}"
    );
    assert_eq!(fixture.dispatches(), "");
}

fn move_workspace(id: u32, count: u32, monitor: &str, monitor_id: u32) -> String {
    format!(
        r#"{{"address":"{id}","id":{id},"type":"normal","monitor":"{monitor}",
        "monitorID":{monitor_id},"windows":{count},"hasfullscreen":false,
        "tiledLayout":"dwindle"}}"#
    )
}

fn move_monitor(id: u32, monitor: &str, monitor_id: u32) -> String {
    format!(
        r#"[{{"id":{monitor_id},"name":"{monitor}","focused":true,"disabled":false,
        "dpmsStatus":true,"mirrorOf":"none","activeWorkspace":{{"id":{id},"type":"normal"}},
        "specialWorkspace":{{"address":"","name":"","type":""}}}}]"#
    )
}

fn move_client(address: &str, workspace: u32) -> String {
    window_json(address, 0, 0).replace("\"id\":1", &format!("\"id\":{workspace}"))
}

fn move_fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.write(
        "state/omarchy/monitors/workspaces",
        "1\tfixture-monitor\tfixture-private-display\n",
    );
    let before = move_workspace(11, 1, "fixture-monitor", 0);
    let after = move_workspace(13, 1, "fixture-monitor", 0);
    for (phase, workspace, id) in [("before", before, 11), ("after", after, 13)] {
        let window = move_client("0x11", id);
        fixture.write(&format!("{phase}-activeworkspace"), &workspace);
        fixture.write(&format!("{phase}-workspaces"), &format!("[{workspace}]"));
        fixture.write(
            &format!("{phase}-monitors"),
            &move_monitor(id, "fixture-monitor", 0),
        );
        fixture.write(&format!("{phase}-activewindow"), &window);
        fixture.write(&format!("{phase}-clients"), &format!("[{window}]"));
    }
    fixture.write(
        "records",
        concat!(
            "ALT + F3 → fixture-private-label\tlua\to.workspaces.move_window(3)\n",
            "ALT + F4 → fixture-private-label\tlua\to.workspaces.move_window(3, false)\n",
        ),
    );
    fixture.script("omarchy-version", "#!/bin/sh\nprintf '4.6.1-1\\n'\n");
    fixture.write(
        "version-json",
        r#"{"version":"0.57.2","commit":"11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947","dirty":false}"#,
    );
    fixture.script("hyprctl", r#"#!/bin/sh
[ "$1" = -j ] || exit 3
phase=before
if [ -f "$FIXTURE/applied" ]; then
  phase=after
elif [ "$2" = activeworkspace ]; then
  if [ -f "$FIXTURE/first-snapshot" ]; then
    touch "$FIXTURE/second-snapshot"
  else
    touch "$FIXTURE/first-snapshot"
  fi
fi
case "$2" in
  version) cat "$FIXTURE/version-json" ;;
  activeworkspace|monitors|clients|activewindow|workspaces)
    if [ "$phase" = before ] && [ -f "$FIXTURE/second-snapshot" ] && [ -f "$FIXTURE/changed-$2" ]; then
      cat "$FIXTURE/changed-$2"
    else
      cat "$FIXTURE/$phase-$2"
    fi
    ;;
  *) exit 3 ;;
esac
"#);
    fixture.script(
        "omarchy-menu-keybindings",
        r#"#!/bin/sh
case "$1" in
  --records)
    if [ -f "$FIXTURE/records-read" ] && [ -f "$FIXTURE/change-bindings" ]; then
      cat "$FIXTURE/change-bindings"
    else
      cat "$FIXTURE/records"
    fi
    touch "$FIXTURE/records-read"
    ;;
  --dispatch)
    [ "$#" -eq 3 ] && [ "$2" = lua ] && [ "$3" = 'o.workspaces.move_window(3)' ] || exit 3
    printf '%s\n' "$3" >> "$FIXTURE/dispatches"
    if [ ! -f "$FIXTURE/no-change" ]; then
      touch "$FIXTURE/applied"
    fi
    if [ -f "$FIXTURE/bad-ack" ]; then
      printf 'fixture-private-error\n'
    else
      printf 'ok\n'
    fi
    ;;
  *) exit 3 ;;
esac
"#,
    );
    fixture
}

const PLAN_MOVE: &[&str] = &["plan", "move", "window", "workspace", "3"];
const APPLY_MOVE: &[&str] = &["apply", "move", "window", "workspace", "3"];

#[test]
fn move_discovers_only_follow_variant_and_resolves_monitor_relative_slot() {
    let fixture = move_fixture();
    let bindings = fixture.run(&["bindings"]);
    assert!(bindings.status.success());
    assert!(stdout(&bindings).contains("Move window and follow to workspace slot 3: ALT + F3"));
    assert!(!stdout(&bindings).contains("ALT + F4"));
    let plan = fixture.run(PLAN_MOVE);
    assert!(plan.status.success(), "{plan:?}");
    assert!(stdout(&plan).contains("Expected Hyprland workspace ID: 13"));
    assert!(stdout(&plan).contains("Matching binding: ALT + F3"));
    assert_eq!(fixture.dispatches(), "");
    let applied = fixture.run(APPLY_MOVE);
    assert!(applied.status.success(), "{applied:?}");
    assert!(stdout(&applied).contains("Verified moved window active on workspace: 13"));
    assert_eq!(fixture.dispatches(), "o.workspaces.move_window(3)\n");
    for result in [bindings, plan, applied] {
        for secret in ["fixture-private", "fixture-secret", "0x11"] {
            assert!(!stdout(&result).contains(secret));
            assert!(!String::from_utf8_lossy(&result.stderr).contains(secret));
        }
    }
}

#[test]
fn move_accepts_empty_local_destination_and_empty_source_afterward() {
    let fixture = move_fixture();
    fixture.write(
        "before-workspaces",
        &format!(
            "[{},{}]",
            move_workspace(11, 1, "fixture-monitor", 0),
            move_workspace(13, 0, "fixture-monitor", 0)
        ),
    );
    fixture.write(
        "after-workspaces",
        &format!(
            "[{},{}]",
            move_workspace(11, 0, "fixture-monitor", 0),
            move_workspace(13, 1, "fixture-monitor", 0)
        ),
    );
    let result = fixture.run(APPLY_MOVE);
    assert!(result.status.success(), "{result:?}");
    assert_eq!(fixture.dispatches().lines().count(), 1);
}

#[test]
fn move_rejects_unsupported_or_changed_binding_records() {
    let fixture = move_fixture();
    for expression in [
        "o.workspaces.move_window(3, false)",
        "o.workspaces.move_window(3, true)",
        "o.workspaces.move_window(03)",
        "o.workspaces.move_window(11)",
        "o.workspaces.move_window(3); other()",
        "hl.dsp.window.move({workspace = \"13\"})",
    ] {
        fixture.write(
            "records",
            &format!("ALT + F3 → fixture\tlua\t{expression}\n"),
        );
        assert!(!fixture.run(APPLY_MOVE).status.success());
        assert_eq!(fixture.dispatches(), "");
    }
    for conflicting in [
        "ALT + F3 → fixture\tlua\to.workspaces.move_window(3, false)\n",
        "ALT + F3 → fixture\tlua\to.workspaces.focus(3)\n",
        "ALT + F3 / ALT + F4 → fixture\texec\tother\n",
    ] {
        fixture.write(
            "records",
            &format!("ALT + F3 → fixture\tlua\to.workspaces.move_window(3)\n{conflicting}"),
        );
        assert!(!fixture.run(APPLY_MOVE).status.success());
        assert_eq!(fixture.dispatches(), "");
    }
    let fixture = move_fixture();
    fixture.write(
        "change-bindings",
        "SUPER + F3 → fixture\tlua\to.workspaces.move_window(3)\n",
    );
    assert!(!fixture.run(APPLY_MOVE).status.success());
    assert_eq!(fixture.dispatches(), "");
    for slot in ["0", "11", "03", "3;bad", "3, false"] {
        assert!(
            !fixture
                .run(&["apply", "move", "window", "workspace", slot])
                .status
                .success()
        );
        assert_eq!(fixture.dispatches(), "");
    }
    let fixture = move_fixture();
    fixture.write(
        "records",
        "ALT + F1 → fixture\tlua\to.workspaces.move_window(1)\n",
    );
    let result = fixture.run(&["apply", "move", "window", "workspace", "1"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("same"));
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn move_rejects_unsafe_source_configuration_and_unknown_block() {
    for (needle, replacement) in [
        ("\"floating\":false", "\"floating\":true"),
        ("\"grouped\":[]", "\"grouped\":[\"0x22\"]"),
        ("\"fullscreen\":0", "\"fullscreen\":1"),
        ("\"fullscreenClient\":0", "\"fullscreenClient\":2"),
        ("\"pinned\":false", "\"pinned\":true"),
        ("\"mapped\":true", "\"mapped\":false"),
        ("\"visible\":true", "\"visible\":false"),
        ("\"hidden\":false", "\"hidden\":true"),
        ("\"acceptsInput\":true", "\"acceptsInput\":false"),
        ("\"swallowing\":\"0x0\"", "\"swallowing\":\"0x22\""),
        ("\"type\":\"normal\"", "\"type\":\"special\""),
        ("\"monitor\":0", "\"monitor\":1"),
    ] {
        let fixture = move_fixture();
        let client = move_client("0x11", 11).replace(needle, replacement);
        fixture.write("before-activewindow", &client);
        fixture.write("before-clients", &format!("[{client}]"));
        assert!(
            !fixture.run(APPLY_MOVE).status.success(),
            "accepted {replacement}"
        );
        assert_eq!(fixture.dispatches(), "");
    }
    let fixture = move_fixture();
    fixture.write(
        "before-activeworkspace",
        &move_workspace(11, 2, "fixture-monitor", 0),
    );
    assert!(!fixture.run(APPLY_MOVE).status.success());
    fixture.write(
        "before-activeworkspace",
        &move_workspace(11, 1, "fixture-monitor", 0),
    );
    for mapping in ["", "0\tfixture-monitor\tfixture-private-display\n"] {
        fixture.write("state/omarchy/monitors/workspaces", mapping);
        assert!(!fixture.run(APPLY_MOVE).status.success());
    }
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn move_rejects_nonempty_foreign_special_or_inconsistent_destinations() {
    let source = move_workspace(11, 1, "fixture-monitor", 0);
    for destination in [
        move_workspace(13, 0, "other-monitor", 1),
        move_workspace(13, 1, "fixture-monitor", 0),
        move_workspace(13, 0, "fixture-monitor", 0)
            .replace("\"type\":\"normal\"", "\"type\":\"special\""),
        move_workspace(13, 0, "fixture-monitor", 0)
            .replace("\"hasfullscreen\":false", "\"hasfullscreen\":true"),
        move_workspace(13, 0, "fixture-monitor", 0).replace(
            "\"tiledLayout\":\"dwindle\"",
            "\"tiledLayout\":\"scrolling\"",
        ),
        move_workspace(13, 0, "fixture-monitor", 0)
            .replace("\"address\":\"13\"", "\"address\":\"14\""),
    ] {
        let fixture = move_fixture();
        fixture.write("before-workspaces", &format!("[{source},{destination}]"));
        assert!(!fixture.run(APPLY_MOVE).status.success());
        assert_eq!(fixture.dispatches(), "");
    }
    for workspace_record in [
        source.clone(),
        format!("{source},{}", move_workspace(13, 0, "fixture-monitor", 0)),
    ] {
        let fixture = move_fixture();
        fixture.write("before-workspaces", &format!("[{workspace_record}]"));
        fixture.write(
            "before-clients",
            &format!("[{},{}]", move_client("0x11", 11), move_client("0x22", 13)),
        );
        assert!(!fixture.run(APPLY_MOVE).status.success());
        assert_eq!(fixture.dispatches(), "");
    }
}

#[test]
fn move_revalidates_source_and_destination_between_plans() {
    let fixture = move_fixture();
    let changed = move_client("0x22", 11);
    fixture.write("changed-activewindow", &changed);
    fixture.write("changed-clients", &format!("[{changed}]"));
    let result = fixture.run(APPLY_MOVE);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("changed"));
    assert_eq!(fixture.dispatches(), "");

    let fixture = move_fixture();
    let resized = move_client("0x11", 11).replace("\"size\":[100,100]", "\"size\":[120,100]");
    fixture.write("changed-activewindow", &resized);
    fixture.write("changed-clients", &format!("[{resized}]"));
    assert!(!fixture.run(APPLY_MOVE).status.success());
    assert_eq!(fixture.dispatches(), "");

    let fixture = move_fixture();
    fixture.write(
        "changed-workspaces",
        &format!(
            "[{},{}]",
            move_workspace(11, 1, "fixture-monitor", 0),
            move_workspace(13, 0, "fixture-monitor", 0)
        ),
    );
    let result = fixture.run(APPLY_MOVE);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("changed"));
    assert_eq!(fixture.dispatches(), "");

    let fixture = move_fixture();
    fixture.write(
        "changed-workspaces",
        &format!(
            "[{},{}]",
            move_workspace(11, 1, "fixture-monitor", 0),
            move_workspace(13, 1, "fixture-monitor", 0)
        ),
    );
    assert!(!fixture.run(APPLY_MOVE).status.success());
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn move_verifies_exact_source_focus_monitor_and_destination_without_retry() {
    for mode in [
        "no-change",
        "bad-ack",
        "wrong-window",
        "wrong-workspace",
        "wrong-monitor",
        "occupied-origin",
        "focus-mismatch",
    ] {
        let fixture = move_fixture();
        match mode {
            "no-change" | "bad-ack" => fixture.write(mode, ""),
            "wrong-window" => {
                let other = move_client("0x22", 13);
                fixture.write("after-activewindow", &other);
                fixture.write("after-clients", &format!("[{other}]"));
            }
            "wrong-workspace" => {
                fixture.write(
                    "after-activeworkspace",
                    &move_workspace(14, 1, "fixture-monitor", 0),
                );
                fixture.write("after-monitors", &move_monitor(14, "fixture-monitor", 0));
                let client = move_client("0x11", 14);
                fixture.write("after-activewindow", &client);
                fixture.write("after-clients", &format!("[{client}]"));
            }
            "wrong-monitor" => {
                fixture.write(
                    "after-activeworkspace",
                    &move_workspace(13, 1, "other-monitor", 1),
                );
                fixture.write("after-monitors", &move_monitor(13, "other-monitor", 1));
                let client = move_client("0x11", 13).replace("\"monitor\":0", "\"monitor\":1");
                fixture.write("after-activewindow", &client);
                fixture.write("after-clients", &format!("[{client}]"));
            }
            "occupied-origin" => fixture.write(
                "after-clients",
                &format!("[{},{}]", move_client("0x11", 13), move_client("0x22", 11)),
            ),
            "focus-mismatch" => fixture.write("after-activewindow", "{}"),
            _ => unreachable!(),
        }
        let result = fixture.run(APPLY_MOVE);
        assert!(!result.status.success(), "verified {mode}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("unverified")
                || String::from_utf8_lossy(&result.stderr).contains("no retry")
        );
        assert_eq!(fixture.dispatches().lines().count(), 1);
    }
    let fixture = move_fixture();
    fixture.write(
        "before-workspaces",
        &format!(
            "[{},{}]",
            move_workspace(11, 1, "fixture-monitor", 0),
            move_workspace(13, 0, "fixture-monitor", 0)
        ),
    );
    fixture.write(
        "after-activeworkspace",
        &move_workspace(13, 1, "fixture-monitor", 0)
            .replace("\"tiledLayout\":\"dwindle\"", "\"tiledLayout\":\"master\""),
    );
    let result = fixture.run(APPLY_MOVE);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("no retry"));
    assert_eq!(fixture.dispatches().lines().count(), 1);
}

#[test]
fn move_rejects_unreviewed_versions_and_destination_active_elsewhere() {
    let fixture = move_fixture();
    fixture.script("omarchy-version", "#!/bin/sh\nprintf '4.7.0-1\\n'\n");
    assert!(!fixture.run(APPLY_MOVE).status.success());
    assert_eq!(fixture.dispatches(), "");
    let fixture = move_fixture();
    fixture.write(
        "version-json",
        r#"{"version":"0.57.2","commit":"different","dirty":false}"#,
    );
    assert!(!fixture.run(APPLY_MOVE).status.success());
    assert_eq!(fixture.dispatches(), "");
    let fixture = move_fixture();
    let local = move_monitor(11, "fixture-monitor", 0);
    let remote = r#"{"id":1,"name":"other-monitor","focused":false,"activeWorkspace":{"id":13,"type":"normal"}}"#;
    fixture.write(
        "before-monitors",
        &format!("[{},{}]", &local[1..local.len() - 1], remote),
    );
    assert!(!fixture.run(APPLY_MOVE).status.success());
    assert_eq!(fixture.dispatches(), "");
}

const APPLY_LIFECYCLE: &[&str] = &["apply", "workspace", "3"];

fn lifecycle_fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.script(
        "omarchy-menu-keybindings",
        r#"#!/bin/sh
pause() {
  touch "$FIXTURE/$1"
  while [ ! -f "$FIXTURE/release" ]; do sleep 0.02; done
}
case "$1" in
  --records)
    if [ -f "$FIXTURE/pause-records" ]; then pause entered-records; fi
    printf '%s\t%s\t%s\n' 'ALT + F3 → fixture label' lua 'hl.dsp.focus({ workspace = "3" })'
    ;;
  --dispatch)
    [ "$#" -eq 3 ] && [ "$2" = lua ] && [ "$3" = 'hl.dsp.focus({ workspace = "3" })' ] || exit 3
    printf '%s\n' "$3" >> "$FIXTURE/dispatches"
    if [ -f "$FIXTURE/pause-dispatch" ]; then pause entered-dispatch; fi
    printf '3\n' > "$FIXTURE/workspace"
    printf 'ok\n'
    ;;
  *) exit 2 ;;
esac
"#,
    );
    fixture.script(
        "hyprctl",
        r#"#!/bin/sh
case "$1 $2" in
  "-j activeworkspace")
    printf '{"id":%s,"monitor":"eDP-1"}\n' "$(cat "$FIXTURE/workspace")"
    ;;
  "-j activewindow")
    if [ -f "$FIXTURE/pause-validation" ] && [ -f "$FIXTURE/first-window" ]; then
      touch "$FIXTURE/entered-validation"
      while [ ! -f "$FIXTURE/release" ]; do sleep 0.02; done
    fi
    touch "$FIXTURE/first-window"
    if [ -f "$FIXTURE/pause-verify" ] && [ -f "$FIXTURE/dispatches" ]; then
      touch "$FIXTURE/entered-verify"
      while [ ! -f "$FIXTURE/release" ]; do sleep 0.02; done
    fi
    printf '{"address":"0x10","workspace":{"id":%s}}\n' "$(cat "$FIXTURE/workspace")"
    ;;
  *) exit 2 ;;
esac
"#,
    );
    fixture
}

fn wait_marker(fixture: &Fixture, marker: &str, child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !fixture.path(marker).exists() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "action exited before {marker}"
        );
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("timed out waiting for {marker}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_action(mut child: Child, limit: Duration) -> Output {
    let deadline = Instant::now() + limit;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("action did not exit within test limit");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    child.wait_with_output().unwrap()
}

fn check_status(fixture: &Fixture, phase: &str, held: bool) {
    let output = fixture.run(&["status"]);
    assert!(output.status.success(), "{output:?}");
    let output = stdout(&output);
    assert!(
        output.contains(&format!("Execution: {phase}\n")),
        "{output}"
    );
    assert!(
        output.contains(if held {
            "Single-flight: held"
        } else {
            "Single-flight: available"
        }),
        "{output}"
    );
}

fn wait_available(fixture: &Fixture) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let output = fixture.run(&["status"]);
        assert!(output.status.success(), "{output:?}");
        if stdout(&output).contains("Single-flight: available") {
            return;
        }
        assert!(Instant::now() < deadline, "lease stayed held");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn lifecycle_single_flight_rejects_all_other_apply_routes_and_leaves_discovery_available() {
    let fixture = lifecycle_fixture();
    fixture.write("pause-records", "");
    let mut active = fixture.spawn(APPLY_LIFECYCLE);
    wait_marker(&fixture, "entered-records", &mut active);
    check_status(&fixture, "planning", true);
    for args in [
        APPLY_LIFECYCLE,
        &["apply", "window", "right"],
        &["apply", "move", "window", "workspace", "4"],
    ] {
        let output = fixture.run(args);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("another OmaSky action"));
    }
    assert!(fixture.run(&["state"]).status.success());
    let stop = fixture.run(&["stop"]);
    assert!(stop.status.success());
    assert!(stdout(&stop).contains("before dispatch"));
    let result = wait_action(active, Duration::from_secs(3));
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("stopped before dispatch"));
    assert_eq!(fixture.dispatches(), "");
    wait_available(&fixture);
    check_status(&fixture, "stopped-before-dispatch", false);
    fs::remove_file(fixture.path("pause-records")).unwrap();
    assert!(fixture.run(APPLY_LIFECYCLE).status.success());
    check_status(&fixture, "verified", false);
}

#[test]
fn lifecycle_stop_boundary_and_postcommit_measurements() {
    let mut observations = Vec::new();
    for (flag, marker, phase, committed) in [
        ("pause-records", "entered-records", "planning", false),
        ("pause-validation", "entered-validation", "planning", false),
        (
            "pause-dispatch",
            "entered-dispatch",
            "dispatch-committed",
            true,
        ),
        ("pause-verify", "entered-verify", "verifying", true),
    ] {
        for _ in 0..3 {
            let fixture = lifecycle_fixture();
            fixture.write(flag, "");
            let mut active = fixture.spawn(APPLY_LIFECYCLE);
            wait_marker(&fixture, marker, &mut active);
            check_status(&fixture, phase, true);
            let start = Instant::now();
            let ack = fixture.run(&["stop"]);
            let ack_time = start.elapsed();
            assert!(ack.status.success(), "{ack:?}");
            assert!(stdout(&ack).contains(if committed {
                "after dispatch commitment"
            } else {
                "before dispatch"
            }));
            let result = wait_action(active, Duration::from_secs(3));
            let exit_time = start.elapsed();
            assert!(!result.status.success());
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(if committed {
                    "unverified"
                } else {
                    "stopped before dispatch"
                })
            );
            assert_eq!(fixture.dispatches().lines().count(), usize::from(committed));
            wait_available(&fixture);
            check_status(
                &fixture,
                if committed {
                    "potentially-delivered-unverified"
                } else {
                    "stopped-before-dispatch"
                },
                false,
            );
            observations.push((flag, ack_time.as_micros(), exit_time.as_micros()));
        }
    }
    for (phase, ack, cancel) in observations {
        println!("lifecycle_measurement {phase} stop_ack_us={ack} action_exit_us={cancel}");
    }
}

#[test]
fn lifecycle_dispatch_boundary_race_has_one_linearized_outcome() {
    for _ in 0..5 {
        let fixture = lifecycle_fixture();
        fixture.write("pause-validation", "");
        fixture.write("pause-dispatch", "");
        let mut active = fixture.spawn(APPLY_LIFECYCLE);
        wait_marker(&fixture, "entered-validation", &mut active);
        // Release final validation while an independent process requests Stop.
        // Either gate ordering is valid. A precommit acknowledgement must
        // prohibit dispatch; a postcommit acknowledgement must never claim it.
        let stop = fixture.spawn(&["stop"]);
        fixture.write("release", "");
        let ack = wait_action(stop, Duration::from_secs(3));
        assert!(ack.status.success(), "{ack:?}");
        let action = wait_action(active, Duration::from_secs(3));
        let count = fixture.dispatches().lines().count();
        assert!(count <= 1);
        if stdout(&ack).contains("before dispatch") {
            assert_eq!(count, 0);
            assert!(!action.status.success());
        } else if stdout(&ack).contains("after dispatch commitment") {
            assert!(count <= 1);
        } else {
            assert!(stdout(&ack).contains("No cancellable action"));
        }
        wait_available(&fixture);
    }
}

#[test]
fn lifecycle_crash_keeps_lease_until_bounded_child_exits_and_recovers_stale_state() {
    for (flag, marker, phase, recovered) in [
        (
            "pause-records",
            "entered-records",
            "planning",
            "interrupted-before-dispatch",
        ),
        (
            "pause-dispatch",
            "entered-dispatch",
            "dispatch-committed",
            "potentially-delivered-unverified",
        ),
    ] {
        let fixture = lifecycle_fixture();
        fixture.write(flag, "");
        let mut active = fixture.spawn(APPLY_LIFECYCLE);
        wait_marker(&fixture, marker, &mut active);
        active.kill().unwrap();
        let _ = active.wait().unwrap();
        // Inherited lease stays held by the already-started bounded helper.
        check_status(&fixture, phase, true);
        let other = fixture.run(APPLY_LIFECYCLE);
        assert!(!other.status.success());
        assert!(String::from_utf8_lossy(&other.stderr).contains("another OmaSky action"));
        fixture.write("release", "");
        wait_available(&fixture);
        check_status(&fixture, recovered, false);
        assert_eq!(
            fixture.dispatches().lines().count(),
            usize::from(flag == "pause-dispatch")
        );
        fs::remove_file(fixture.path(flag)).unwrap();
        assert!(fixture.run(APPLY_LIFECYCLE).status.success());
    }
}

#[test]
fn lifecycle_malformed_state_and_session_isolation_fail_closed() {
    let fixture = lifecycle_fixture();
    fixture.write("pause-records", "");
    let mut active = fixture.spawn(APPLY_LIFECYCLE);
    wait_marker(&fixture, "entered-records", &mut active);

    let other = lifecycle_fixture();
    let output = other
        .command(&["stop"])
        .env("XDG_RUNTIME_DIR", fixture.path("runtime"))
        .env("HYPRLAND_INSTANCE_SIGNATURE", "other-session")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(stdout(&output).contains("No cancellable action"));
    check_status(&fixture, "planning", true);
    let output = other
        .command(APPLY_LIFECYCLE)
        .env("XDG_RUNTIME_DIR", fixture.path("runtime"))
        .env("HYPRLAND_INSTANCE_SIGNATURE", "other-session")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");

    assert!(fixture.run(&["stop"]).status.success());
    assert!(!wait_action(active, Duration::from_secs(3)).status.success());
    wait_available(&fixture);
    let state = fixture.path("runtime/omasky-fixture/state");
    fs::write(&state, "unrecognized sensitive fixture state\n").unwrap();
    for args in [APPLY_LIFECYCLE, &["status"], &["stop"]] {
        let output = fixture.run(args);
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("sensitive fixture"));
    }
    assert_eq!(fixture.dispatches(), "");
    fs::remove_file(&state).unwrap();
    let outside = fixture.path("outside");
    fs::write(&outside, "fixture other file").unwrap();
    std::os::unix::fs::symlink(&outside, &state).unwrap();
    assert!(!fixture.run(&["stop"]).status.success());
    assert_eq!(fs::read_to_string(outside).unwrap(), "fixture other file");
}

#[test]
fn lifecycle_hung_compositor_query_is_bounded_without_stop() {
    let fixture = lifecycle_fixture();
    fixture.script(
        "hyprctl",
        "#!/bin/sh\ntouch \"$FIXTURE/entered-hung\"\nwhile :; do sleep 1; done\n",
    );
    let start = Instant::now();
    let mut active = fixture.spawn(APPLY_LIFECYCLE);
    wait_marker(&fixture, "entered-hung", &mut active);
    let result = wait_action(active, Duration::from_secs(10));
    assert!(!result.status.success());
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(fixture.dispatches(), "");
    wait_available(&fixture);
    check_status(&fixture, "failed-before-dispatch", false);
}

#[test]
fn lifecycle_stop_remains_accessible_after_owner_crashes_with_committed_helper() {
    let fixture = lifecycle_fixture();
    fixture.write("pause-dispatch", "");
    let mut active = fixture.spawn(APPLY_LIFECYCLE);
    wait_marker(&fixture, "entered-dispatch", &mut active);
    active.kill().unwrap();
    active.wait().unwrap();

    let output = fixture.run(&["stop"]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("after dispatch commitment"));
    assert!(stdout(&output).contains("may have been delivered"));
    check_status(&fixture, "stop-requested-after-commit", true);
    assert!(!fixture.run(APPLY_LIFECYCLE).status.success());

    // With the original controller dead, the already-issued bounded helper
    // can still deliver its action. Stop must not claim to have prevented it.
    fixture.write("release", "");
    wait_available(&fixture);
    check_status(&fixture, "potentially-delivered-unverified", false);
    assert_eq!(fixture.dispatches().lines().count(), 1);
    assert_eq!(
        fs::read_to_string(fixture.path("workspace"))
            .unwrap()
            .trim(),
        "3"
    );
}

#[test]
fn lifecycle_hung_dispatch_is_bounded_and_never_retried() {
    let fixture = lifecycle_fixture();
    fixture.write("pause-dispatch", "");
    let start = Instant::now();
    let mut active = fixture.spawn(APPLY_LIFECYCLE);
    wait_marker(&fixture, "entered-dispatch", &mut active);
    let result = wait_action(active, Duration::from_secs(10));
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("unverified"));
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(fixture.dispatches().lines().count(), 1);
    wait_available(&fixture);
    check_status(&fixture, "potentially-delivered-unverified", false);
}

#[test]
fn lifecycle_idle_no_action_and_unsafe_runtime_directory() {
    let fixture = lifecycle_fixture();
    check_status(&fixture, "idle", false);
    let idle = fixture.run(&["stop"]);
    assert!(idle.status.success());
    assert!(stdout(&idle).contains("No cancellable action"));
    fixture.write("workspace", "3\n");
    assert!(fixture.run(APPLY_LIFECYCLE).status.success());
    check_status(&fixture, "complete-without-dispatch", false);
    assert_eq!(fixture.dispatches(), "");

    fs::set_permissions(fixture.path("runtime"), fs::Permissions::from_mode(0o755)).unwrap();
    for args in [APPLY_LIFECYCLE, &["status"], &["stop"]] {
        let result = fixture.run(args);
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("unsafe runtime directory"));
    }
    assert!(fixture.run(&["plan", "workspace", "3"]).status.success());
    assert_eq!(fixture.dispatches(), "");
}

#[test]
fn lifecycle_supervision_restores_wait_semantics_and_preserves_unrelated_processes() {
    let fixture = lifecycle_fixture();
    let original = fixture.command(APPLY_LIFECYCLE);
    let mut wrapped = Command::new("sh");
    wrapped
        .args(["-c", "trap '' CHLD; exec \"$@\"", "fixture"])
        .arg(original.get_program())
        .args(original.get_args())
        .envs(
            original
                .get_envs()
                .filter_map(|(key, value)| value.map(|value| (key, value))),
        );
    let result = wrapped.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    check_status(&fixture, "verified", false);

    let fixture = lifecycle_fixture();
    fixture.write("pause-dispatch", "");
    let mut unrelated = Command::new("sleep").arg("10").spawn().unwrap();
    let mut active = fixture.spawn(APPLY_LIFECYCLE);
    wait_marker(&fixture, "entered-dispatch", &mut active);
    let stop = fixture.run(&["stop"]);
    let action = wait_action(active, Duration::from_secs(3));
    let still_running = unrelated.try_wait().unwrap().is_none();
    if still_running {
        unrelated.kill().unwrap();
        unrelated.wait().unwrap();
    }
    assert!(stop.status.success());
    assert!(!action.status.success());
    assert!(still_running, "Stop terminated an unrelated process");
}

#[test]
fn screenshot_cli_apply_is_disabled_before_any_helper_or_file_write() {
    let fixture = Fixture::new();
    let path = fixture.path("blocked.png");
    let output = fixture.run(&[
        "apply", "screenshot", "monitor", "eDP-1", "--save", path.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("live screenshot capture is disabled"));
    assert!(!path.exists());
    assert_eq!(fixture.dispatches(), "");
}
