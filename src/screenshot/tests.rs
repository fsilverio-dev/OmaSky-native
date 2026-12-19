use super::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 123, 64, 232, 221, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 16, 50, 9, 3, 34, 0, 3,
    195, 1, 57, 134, 11, 44, 62, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const MONITOR: &str = r#"[{"name":"eDP-1","id":0,"make":"fake","model":"fake",
    "serial":"fixture-private-serial","x":0,"y":0,"width":2,"height":1,"scale":1,
    "transform":0,"disabled":false,"dpmsStatus":true,"mirrorOf":"none"}]"#;
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "omasky-shot-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let this = Self(root);
        for dir in ["runtime", "out"] {
            fs::create_dir(this.path(dir)).unwrap();
            fs::set_permissions(this.path(dir), fs::Permissions::from_mode(0o700)).unwrap();
        }
        this.write("monitors", MONITOR);
        fs::write(this.path("image"), PNG).unwrap();
        this.script(
            "pacman",
            "#!/bin/sh\n[ \"$*\" = '-Q grim' ] || exit 1\nprintf 'grim 1.5.0-2\\n'\n",
        );
        this.script("hyprctl", r#"#!/bin/sh
case "$1 $2" in
  "-j version") printf '{"version":"0.57.2","commit":"11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947","dirty":false}\n' ;;
  "-j locked")
    if [ -f "$FIXTURE/locked" ]; then
      printf '{"locked":true}\n'
    elif [ -f "$FIXTURE/captures" ] && [ -f "$FIXTURE/lock-after" ]; then
      printf '{"locked":true}\n'
    else
      if [ -f "$FIXTURE/captures" ] && [ -f "$FIXTURE/pause-publish" ]; then
        count=0
        [ ! -f "$FIXTURE/lock-count" ] || count=$(cat "$FIXTURE/lock-count")
        count=$((count + 1))
        printf '%s' "$count" > "$FIXTURE/lock-count"
        if [ "$count" = 3 ]; then
          touch "$FIXTURE/entered-publish"
          while [ ! -f "$FIXTURE/release" ]; do sleep 0.02; done
        fi
      elif [ ! -f "$FIXTURE/captures" ] && [ -f "$FIXTURE/pause-before" ]; then
        touch "$FIXTURE/entered-before"
        while [ ! -f "$FIXTURE/release" ]; do sleep 0.02; done
      fi
      printf '{"locked":false}\n'
    fi ;;
  "-j monitors")
    if [ -f "$FIXTURE/change-before" ]; then
      if [ -f "$FIXTURE/monitor-read" ]; then
        cat "$FIXTURE/change-before"
      else
        touch "$FIXTURE/monitor-read"
        cat "$FIXTURE/monitors"
      fi
    elif [ -f "$FIXTURE/captures" ] && [ -f "$FIXTURE/changed-monitors" ]; then
      cat "$FIXTURE/changed-monitors"
    else
      cat "$FIXTURE/monitors"
    fi ;;
  *) exit 3 ;;
esac
"#);
        this.script(
            "grim",
            r#"#!/bin/sh
[ "$#" = 7 ] && [ "$*" = '-o eDP-1 -s 1 -t png -' ] || exit 7
printf 'capture\n' >> "$FIXTURE/captures"
if [ -f "$FIXTURE/pause-capture" ]; then
  touch "$FIXTURE/entered-capture"
  while [ ! -f "$FIXTURE/release" ]; do sleep 0.02; done
fi
if [ -f "$FIXTURE/collision" ]; then
  printf 'existing' > "$FIXTURE/out/shot.png"
fi
if [ -f "$FIXTURE/swap-parent" ]; then
  mv "$FIXTURE/out" "$FIXTURE/moved"
  ln -s "$FIXTURE/other" "$FIXTURE/out"
fi
cat "$FIXTURE/image"
[ ! -f "$FIXTURE/fail-capture" ]
"#,
        );
        this
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, name: &str, content: &str) {
        fs::write(self.path(name), content).unwrap();
    }

    fn script(&self, name: &str, content: &str) {
        self.write(name, content);
        fs::set_permissions(self.path(name), fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn command(&self, mode: &str, path: &Path) -> Command {
        let mut paths = vec![self.0.clone()];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "screenshot::tests::fake_helper_child",
                "--nocapture",
            ])
            .env("PATH", std::env::join_paths(paths).unwrap())
            .env("WAYLAND_DISPLAY", "fixture")
            .env("HYPRLAND_INSTANCE_SIGNATURE", "shot-fixture")
            .env("XDG_RUNTIME_DIR", self.path("runtime"))
            .env("FIXTURE", &self.0)
            .env("OMASKY_SHOT_TEST_MODE", mode)
            .env("OMASKY_SHOT_TEST_PATH", path);
        command
    }

    fn run(&self, mode: &str) -> Output {
        self.command(mode, &self.path("out/shot.png"))
            .output()
            .unwrap()
    }

    fn spawn(&self) -> Child {
        self.command("capture", &self.path("out/shot.png"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn count(&self) -> usize {
        fs::read_to_string(self.path("captures"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn no_output(&self) {
        assert!(!self.path("out/shot.png").exists());
        assert_eq!(fs::read_dir(self.path("out")).unwrap().count(), 0);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// This entry point exists only in the library test executable. There is no
// environment-controlled capture bypass in the production CLI.
#[test]
fn fake_helper_child() {
    let Ok(mode) = std::env::var("OMASKY_SHOT_TEST_MODE") else {
        return;
    };
    let fixture = PathBuf::from(std::env::var_os("FIXTURE").unwrap());
    let path = PathBuf::from(std::env::var_os("OMASKY_SHOT_TEST_PATH").unwrap());
    // The capture helper is always an explicit fixture path, never a real
    // Grim lookup. Also require the isolated Hyprland and package fixtures.
    assert!(
        fixture.join("grim").is_file()
            && fixture.join("hyprctl").is_file()
            && fixture.join("pacman").is_file()
    );
    crate::lifecycle::prepare_supervision().unwrap();
    let result = match mode.as_str() {
        "plan" => plan_monitor("eDP-1", path.to_str().unwrap()),
        "disabled" => apply_monitor("eDP-1", path.to_str().unwrap()),
        "capture" => Execution::run(|execution| {
            capture(
                execution,
                &MonitorName::parse("eDP-1")?,
                &path,
                &fixture.join("grim"),
            )
        }),
        "stop" => crate::lifecycle::stop(),
        "status" => crate::lifecycle::status(),
        _ => panic!("invalid test mode"),
    };
    if let Err(error) = result {
        eprintln!("OmaSky: {error}");
        std::process::exit(1);
    }
}

fn wait_marker(fixture: &Fixture, name: &str, child: &mut Child) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !fixture.path(name).exists() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "child exited before {name}"
        );
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("timed out waiting for {name}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_action(mut child: Child) -> Output {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("action did not exit");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn read_only_plan_and_live_gate_never_capture_or_write() {
    let fixture = Fixture::new();
    let plan = fixture.run("plan");
    assert!(plan.status.success(), "{plan:?}");
    assert!(String::from_utf8_lossy(&plan.stdout).contains("No capture or file write performed"));
    let disabled = fixture.run("disabled");
    assert!(!disabled.status.success());
    assert!(
        String::from_utf8_lossy(&disabled.stderr).contains("live screenshot capture is disabled")
    );
    assert_eq!(fixture.count(), 0);
    fixture.no_output();
}

#[test]
fn screenshot_success_publishes_exact_png_privately_once() {
    let fixture = Fixture::new();
    let output = fixture.run("capture");
    assert!(output.status.success(), "{output:?}");
    let file = fixture.path("out/shot.png");
    assert_eq!(fs::read(&file).unwrap(), PNG);
    assert_eq!(
        fs::metadata(file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(fs::read_dir(fixture.path("out")).unwrap().count(), 1);
    assert_eq!(fixture.count(), 1);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("fixture-private-serial"));
    assert!(!fixture.run("capture").status.success());
    assert_eq!(fixture.count(), 1);
    let status = fixture.run("status");
    assert!(String::from_utf8_lossy(&status.stdout).contains("Single-flight: available"));
}

#[test]
fn screenshot_rejects_locked_invalid_and_changed_monitor() {
    for invalid in [
        "[]".to_owned(),
        format!(
            "[{},{}]",
            &MONITOR[1..MONITOR.len() - 1],
            &MONITOR[1..MONITOR.len() - 1]
        ),
        MONITOR.replace("\"width\":2", "\"width\":0"),
        MONITOR.replace("\"width\":2", "\"width\":100000000"),
        MONITOR.replace("\"transform\":0", "\"transform\":1"),
        MONITOR.replace("\"mirrorOf\":\"none\"", "\"mirrorOf\":\"other\""),
        MONITOR.replace("\"dpmsStatus\":true", "\"dpmsStatus\":false"),
    ] {
        let fixture = Fixture::new();
        fixture.write("monitors", &invalid);
        assert!(!fixture.run("capture").status.success());
        assert_eq!(fixture.count(), 0);
        fixture.no_output();
    }
    let fixture = Fixture::new();
    fixture.write("locked", "");
    assert!(!fixture.run("capture").status.success());
    assert_eq!(fixture.count(), 0);
    fixture.no_output();
    for flag in ["lock-after", "changed-monitors"] {
        let fixture = Fixture::new();
        fixture.write(
            flag,
            &MONITOR.replace("fixture-private-serial", "other-serial"),
        );
        assert!(!fixture.run("capture").status.success());
        assert_eq!(fixture.count(), 1);
        fixture.no_output();
    }
    let fixture = Fixture::new();
    fixture.write(
        "change-before",
        &MONITOR.replace("fixture-private-serial", "changed-serial"),
    );
    assert!(!fixture.run("capture").status.success());
    assert_eq!(fixture.count(), 0);
    fixture.no_output();
    for name in ["", "--help", "bad name", "eDP-1;bad"] {
        assert!(MonitorName::parse(name).is_err());
    }
}

#[test]
fn screenshot_rejects_symlinks_and_does_not_overwrite_late_collisions() {
    let fixture = Fixture::new();
    for invalid in [
        "relative.png",
        "/tmp/../bad.png",
        "/tmp//bad.png",
        "/tmp/bad.png/",
        "/tmp/bad.jpg",
    ] {
        assert!(Destination::inspect(Path::new(invalid)).is_err());
    }
    fs::create_dir(fixture.path("other")).unwrap();
    symlink(fixture.path("other"), fixture.path("link")).unwrap();
    assert!(
        !fixture
            .command("capture", &fixture.path("link/shot.png"))
            .output()
            .unwrap()
            .status
            .success()
    );
    symlink(fixture.path("missing"), fixture.path("out/shot.png")).unwrap();
    assert!(!fixture.run("capture").status.success());
    assert_eq!(fixture.count(), 0);
    fs::remove_file(fixture.path("out/shot.png")).unwrap();

    fixture.write("collision", "");
    assert!(!fixture.run("capture").status.success());
    assert_eq!(fs::read(fixture.path("out/shot.png")).unwrap(), b"existing");
    assert_eq!(fixture.count(), 1);

    let fixture = Fixture::new();
    fs::create_dir(fixture.path("other")).unwrap();
    fixture.write("swap-parent", "");
    assert!(!fixture.run("capture").status.success());
    assert_eq!(fs::read_dir(fixture.path("other")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(fixture.path("moved")).unwrap().count(), 0);
}

#[test]
fn screenshot_invalid_incomplete_oversize_and_failed_output_never_publish() {
    let mut invalid_crc = PNG.to_vec();
    invalid_crc[45] ^= 1;
    for bytes in [
        PNG[..PNG.len() - 1].to_vec(),
        invalid_crc,
        b"not png".to_vec(),
        vec![0u8; 4 * 1024 * 1024 + 1],
    ] {
        let fixture = Fixture::new();
        fs::write(fixture.path("image"), bytes).unwrap();
        assert!(!fixture.run("capture").status.success());
        fixture.no_output();
    }
    let fixture = Fixture::new();
    fixture.write("fail-capture", "");
    assert!(!fixture.run("capture").status.success());
    fixture.no_output();
    assert!(png::validate(PNG, 1, 1).is_err());
}

#[test]
fn screenshot_stop_and_single_flight_prevent_publication() {
    for (flag, marker, count) in [
        ("pause-before", "entered-before", 0),
        ("pause-capture", "entered-capture", 1),
        ("pause-publish", "entered-publish", 1),
    ] {
        let fixture = Fixture::new();
        fixture.write(flag, "");
        let mut active = fixture.spawn();
        wait_marker(&fixture, marker, &mut active);
        if flag == "pause-publish" {
            // At this point staging has occurred but the temporary inode is unnamed.
            fixture.no_output();
        }
        let overlap = fixture.run("capture");
        assert!(!overlap.status.success());
        assert!(String::from_utf8_lossy(&overlap.stderr).contains("no action queued"));
        let stop = fixture.run("stop");
        assert!(stop.status.success(), "{stop:?}");
        assert!(
            String::from_utf8_lossy(&stop.stdout).contains(if count == 0 {
                "before dispatch"
            } else {
                "after dispatch commitment"
            })
        );
        let result = wait_action(active);
        assert!(!result.status.success());
        assert_eq!(fixture.count(), count);
        fixture.no_output();
        let status = fixture.run("status");
        assert!(String::from_utf8_lossy(&status.stdout).contains("Single-flight: available"));
    }
}
