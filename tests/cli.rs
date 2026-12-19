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
        fixture.script(
            "hyprctl",
            r#"#!/bin/sh
case "$1 $2" in
  "-j activeworkspace")
    printf '{"id":%s}\n' "$(cat "$FIXTURE/workspace")"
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
    printf '%s\t%s\t%s\n' 'SUPER ALT + 9 → example' lua 'hl.dsp.focus({ workspace = "3" })'
    printf '%s\t%s\t%s\n' 'SUPER + 3 → fixture-private-label' exec 'fixture-command'
    ;;
  --dispatch)
    [ "$#" -eq 3 ] && [ "$2" = lua ] && [ "$3" = 'hl.dsp.focus({ workspace = "3" })' ] || exit 3
    printf '%s\n' "$3" >> "$FIXTURE/dispatches"
    if [ ! -f "$FIXTURE/no-change" ]; then
      printf '3\n' > "$FIXTURE/workspace"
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
