#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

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

    fn run(&self, args: &[&str]) -> Output {
        let mut paths = vec![self.root.clone()];
        if let Some(path) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&path));
        }
        Command::new(env!("CARGO_BIN_EXE_omasky"))
            .args(args)
            .env("PATH", std::env::join_paths(paths).unwrap())
            .env("WAYLAND_DISPLAY", "fixture")
            .env("HYPRLAND_INSTANCE_SIGNATURE", "fixture")
            .env("FIXTURE", &self.root)
            .env("XDG_STATE_HOME", self.path("state"))
            .output()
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
