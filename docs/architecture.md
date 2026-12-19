# Native runtime architecture — M0

## Decision

Start with an independent Rust CLI rather than migrating the original Electron application or importing all of DeskDive/Dive Makeup. This is a provisional architecture until M0 real-session acceptance. Rust has no third-party crate dependencies in this spike; Omarchy supplies compositor tools, with system `jq` used for JSON filtering. Revisit the dependency tradeoff only when larger structured interfaces are needed.

## Interfaces

- `src/runtime.rs`: canonical positive numeric workspace IDs and typed monitor-relative slots, exact metadata recognition, binding catalog, typed plan and explicit single-action execution. The `Backend` interface enables synthetic tests.
- `src/omarchy.rs`: live helper adapter. It requires an existing Wayland/Hyprland session, calls only fixed helper commands without a shell, uses GNU `timeout` to bound each call, and queries JSON window/workspace state and reads the existing Omarchy monitor-block state file (no writes). No window title, full JSON, clipboard or screenshot is emitted or stored.
- `src/main.rs`: CLI with separate discovery/state/plan and explicit apply commands. Error messages are bounded static descriptions, not raw helper stderr.
- Future Quickshell module: local narrow state/action interface; no direct shell execution from the UI/model. Future provider adapters are optional and must return typed proposals, not command strings.

## Native dispatch

Omarchy's current keybinding menu exposes padded chord/description text and tab-separated dispatcher metadata with `--records`. Two exact canonical `lua` focus forms are recognized: `hl.dsp.focus({ workspace = "N" })` (absolute ID), and `o.workspaces.focus(N)` (slot 1–10 on the focused monitor). Labels are not authority; remapped chords are discovered. Ambiguous reported chords are excluded. Unknown and special/named workspace actions, old dispatcher formats, arbitrary Lua and exec bindings are unsupported intentionally.

A recognized record authorizes only a typed numeric workspace target, never the raw record argument. If both focus forms match the requested number, the planner refuses to guess. Omarchy's per-monitor slot helper resolves a persistent block of ten workspaces, not the Hyprland monitor ID. OmaSky reads the existing `${XDG_STATE_HOME:-$HOME/.local/state}/omarchy/monitors/workspaces` TSV, matches the active connector, and calculates the expected absolute ID as block × 10 + slot. The map must be present, well formed and consistent with the active workspace. Guest workspaces and targets already on another monitor are refused at M0 because the native helper can reclaim a workspace. The executor reconstructs the exact typed focus expression internally, calls the Omarchy helper directly with separate arguments, requires an `ok` acknowledgement and re-reads the active workspace. For slots the actual absolute ID, focused connector and block must agree with the plan. No shell, synthetic key or automatic retries. An already-focused target is a no-op. The plan and explicit apply command use fresh discovery; apply rechecks the complete relevant snapshot, matching chord set and target locality immediately before dispatch.

The block file is a local Omarchy implementation interface, not a stable public API; older installations without it cannot use the slot route. We do not call the Lua workspace-ID function as a probe because it can write the mapping file. The snapshot is not atomic, and compositor state can change in the interval between the final check and dispatch. The installed helper can cache results. An inconsistent snapshot, changed focus, missing helper, timeout or unverified outcome fails closed. A failed verification cannot undo an action already delivered. There are no queued jobs or automatic follow-on actions. Full event-based cancellation, physical takeover and independent Stop controls are M1 design gates before any multi-step or focus-sensitive input.

## Data and permissions

No privileged install, persistent process, OmaSky data writes, screen capture, microphone, clipboard reads, model connection, telemetry or network request is part of the executable. The adapter runs the user's installed tools with ordinary user privileges. Omarchy's own binding helper can inspect local Lua configuration and maintain its own cache. Do not run the CLI against unreviewed system helpers or untrusted user configuration.

## Acceptance

- Locked, offline Rust build and tests on hosted Linux; integration fixtures replace compositor commands through a per-process temporary PATH.
- Verified read-only discovery and plan on the actual supported Omarchy version.
- After source review and explicit user consent, one disposable workspace action with the postcondition verified and no unintended input. Capture timings separately rather than claiming a latency target.
- Review rollback, helper/format limitations and runtime lifecycle before M1. No release or plugin installation follows directly from this spike.

## Interface references

- [Omarchy keybinding helper](https://github.com/omacom/omarchy/blob/main/bin/omarchy-menu-keybindings) — record/dispatch format inspected during M0.
- [Omarchy per-monitor workspace implementation](https://github.com/omacom/omarchy/blob/9623d416d69cca1d4c3429ab9a5e3a58e4eb9f17/default/hypr/monitor-workspaces.lua) — native slot focus, persistent blocks and reclaim behavior. Inspected after the Hyprland 0.57.2 real-session discovery failure; actual installed mapping still needs acceptance.
- [Hyprland 0.57 hyprctl documentation](https://wiki.hypr.land/0.57.0/configuring/core/advanced-configuration/using-hyprctl/) — compositor state queries and dispatch.
- [DeskDive v0.4.0 architecture](https://github.com/lymvista/DeskDive/blob/v0.4.0/docs/architecture.md) — independent model/runtime/desktop layer reference, not an imported dependency.
