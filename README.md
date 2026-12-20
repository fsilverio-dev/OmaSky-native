# OmaSky

**Lightweight native desktop assistance for Omarchy.**

OmaSky is an independent open-source project for Omarchy on Arch Linux with Hyprland. The goal is a small native runtime with terminal access, a Quickshell surface, live keybinding discovery and optional local AI. It is not an official Omarchy or OpenAI project.

[Roadmap](ROADMAP.md) · [Architecture](docs/architecture.md) · [Research](docs/research.md) · [M0 issue](https://github.com/fsilverio-dev/OmaSky-native/issues/1) · [Contributing](CONTRIBUTING.md)

## Status

**M0, M1A and M1B accepted on Arch Linux, Omarchy and Hyprland 0.57.2; no release.** M1A real-session acceptance on the maintainer’s ThinkPad confirmed 259 discovered binding records, ten workspace slots, four directional bindings, rejection of a three-window topology, and verified planning and execution in all four directions with two disposable tiled terminals on workspace 3 using dwindle. See [acceptance details](docs/architecture.md#acceptance). M1B real-session acceptance on Omarchy 4.6.1-1 confirmed read-only movement planning, recognition of the native SUPER SHIFT + 4 and SUPER SHIFT + 3 bindings, and verified move-and-follow from workspace 3 to 4 and back. Occupied-destination rejection has synthetic coverage; multi-monitor and silent movement remain outside live acceptance. M1C.1 passed maintainer real-session acceptance for workspace navigation, window movement 3 → 4 → 3, status reporting, idle Stop, independent pre-dispatch cancellation and lease release. See [M1C.1 acceptance details](docs/architecture.md#m1c1-maintainer-approved-real-session-acceptance). Postcommit Stop, contention, hung helpers and crash recovery remain synthetic coverage. M1C.3 provides a synthetic-tested monitor-to-file screenshot path; live capture remains disabled pending separate maintainer approval. There is no model integration, clipboard access, background daemon or microphone yet.

**M2A adds a simulation-only Omarchy panel.** Maintainer testing on Omarchy 4.6.1-1 confirmed that the panel loads, previews and runs the `workspace 4` simulation without switching workspaces, unloads on dismissal, and can be removed from the shell registry after rollback. The panel does not call the Rust CLI or dispatch desktop actions. See the [M2A guide and native acceptance record](docs/m2a-omarchy-panel.md) for the tested scope and remaining limits.

The runtime intentionally starts with no third-party Rust crates. On a live Omarchy desktop it expects the user-installed `omarchy-menu-keybindings`, `hyprctl`, `jq` and GNU `timeout` helpers. Rust 1.85 or newer and Cargo are needed for source builds. Run as a normal user; do not use sudo to launch OmaSky.

## Build and synthetic tests

From a reviewed checkout:

```sh
cargo test --locked --offline
cargo build --release --locked --offline
./target/release/omasky --help
```

Tests use fake desktop state or isolated mock helper programs, not a real compositor. CLI integration tests require Linux, `jq` and `timeout`. The build downloads no Rust crates. Hosted CI does not establish real Omarchy compatibility.

## Read-only discovery on Omarchy

After review, run in your existing Hyprland session:

```sh
./target/release/omasky doctor
./target/release/omasky state
./target/release/omasky bindings
./target/release/omasky plan workspace 3
./target/release/omasky plan window right
./target/release/omasky plan move window workspace 4
```

Discovery and plan do not dispatch a desktop action. The installed Omarchy helper may use its own local binding cache and inspect the user's configured Lua; OmaSky does not modify configuration or store binding metadata. Recognized numeric workspace-focus, exact directional window-focus and native move-and-follow actions are listed with their discovered chords. Other records are counted without exposing their arguments. Current Omarchy bindings use slots 1–10 on the focused monitor: slot 3 might mean Hyprland workspace 3 or 13, depending on its persisted block. The planner reports the expected absolute ID and refuses missing/inconsistent mappings, competing absolute/relative bindings, guest workspaces and targets on another monitor. The monitor-block file is only read; display identities are not printed.

For M1A, use `plan window left|right|up|down` with the direction appropriate to the current layout. It requires exactly two mapped, visible, input-accepting, ungrouped ordinary tiled windows on the same regular workspace and focused monitor, with non-overlapping rectangles separated in the requested direction and positive overlap on the perpendicular axis. Special overlays, fullscreen, hidden, floating, pinned and swallowed windows, unsupported layouts (only dwindle and master are supported; live acceptance covers dwindle only), and malformed or inconsistent state are rejected. The planner uses local filtered compositor metadata, and window identities and geometry never appear in CLI output. Unsupported configurations, malformed compositor responses and unavailable helpers have distinct diagnostics. Ordinary unpinned clients on inactive regular workspaces do not count towards the two-window limit, even if Hyprland reports them as visible.

M1B supports `plan move window workspace SLOT` and `apply move window workspace SLOT` for Omarchy 4.6.1-1 and the inspected Hyprland 0.57.2 revision. The native action follows the moved window to another slot of the focused monitor and may warp the pointer. The source must be the sole eligible ordinary tiled window on its regular workspace, and the destination must be empty or absent within the same monitor block. The planner refuses same-slot moves, guest workspaces, occupied or foreign-monitor destinations, and the silent/no-follow action. The installed `omarchy-version` helper is used to check the movement capability. Other versions and custom semantics require separate review.

The separately named `apply workspace ID`, `apply window DIRECTION` or `apply move window workspace SLOT` command is an explicit single-action mutation. Do not run it on a personal desktop until the code is reviewed and the real-session test is authorized; choose disposable targets. It is not a general shortcut or shell runner. Window apply creates a fresh plan, rechecks the matching bindings and both windows, dispatches once and verifies the exact expected active window and unchanged topology. Move apply rechecks the source, destination and matching binding, dispatches once and verifies the same source window focused at the expected absolute destination on the same monitor, with the origin now empty or absent. If the target is unsupported or state changes, it fails closed. Unverified outcomes are never retried automatically.

## Execution lifecycle

Every `apply` action acquires one session-scoped execution lease. Overlapping apply requests are rejected without a queue. Discovery, state and plan remain read-only with respect to desktop actions and are available while an apply is active.

From another terminal in the same Hyprland session:

```sh
./target/release/omasky status
./target/release/omasky stop
```

An acknowledgment before dispatch guarantees that the stopped operation cannot begin dispatch. An acknowledgment after dispatch commitment means the native action may already have been delivered. Stop never undoes movement or focus. An unverified outcome ends the operation; inspect actual desktop state before initiating another explicit action.

The controller requires a private `XDG_RUNTIME_DIR` and the compositor session signature. It stores only a bounded phase record and two lock files in a mode-0700 directory under the runtime directory. Private helper supervision is bounded and checks Stop while waiting. An inherited lease prevents a fresh action while an orphaned, already-issued bounded helper is still alive after a controller crash. Do not remove lock files while a lease is held.

M1C.1 does not monitor keyboard or pointer activity, global shortcuts or lock state. Stop must be invoked explicitly. See [execution lifecycle architecture](docs/architecture.md#m1c1-execution-lifecycle) for transitions, crash recovery and measured synthetic Stop latency.

## Monitor screenshots (live capture disabled)

```sh
./target/release/omasky plan screenshot monitor eDP-1 --save /absolute/path/new.png
```

Planning checks a named output, unlocked session and an explicit new destination without capturing or writing a file. The corresponding `apply screenshot monitor CONNECTOR --save ABSOLUTE.png` is gated off in the production executable until the non-atomic lock-transition limitation is accepted or compositor protection is verified. No environment or CLI flag enables it. See [M1C.3 scope](docs/architecture.md#m1c3-monitor-to-file-screenshot).

## Direction

The v1 core is reliable workspace/window navigation, current Omarchy keybindings, Universal copy/paste, a minimal theme-aware native interface, reversible installation and basic local Ollama support. Voice and visual guidance can follow.

The earlier [Opensky research fork](https://github.com/fsilverio-dev/OmaSky) and separate DeskDive and Dive Makeup reference projects remain useful sources of evidence and ideas. This repository is an independent implementation; it does not contain their application code. Any future reuse must preserve the relevant license and source attribution. See [research notes](docs/research.md).

Contributions are accepted under the [MIT license](LICENSE).
