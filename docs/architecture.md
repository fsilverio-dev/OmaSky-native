# Native runtime architecture — M0, M1A and M1B

## Decision

Start with an independent Rust CLI rather than migrating the original Electron application or importing all of DeskDive/Dive Makeup. M0 passed maintainer-confirmed real-session acceptance on Arch Linux, Omarchy and Hyprland 0.57.2. M1A extends the architecture while retaining M0 workspace semantics and has passed maintainer-approved real-session acceptance on the same platform. Rust has no third-party crate dependencies in this spike; Omarchy supplies compositor tools, with system `jq` used for JSON filtering. Revisit the dependency tradeoff only when larger structured interfaces are needed.

## Interfaces

- `src/runtime.rs`: canonical positive numeric workspace IDs and typed monitor-relative slots, exact metadata recognition, binding catalog, typed plan and explicit single-action execution. The `Backend` interface enables synthetic tests.
- `src/runtime/window.rs`: typed directional focus, strict geometry selection, ephemeral window snapshots and revalidated single-action execution through the window backend.
- `src/runtime/movement.rs`: typed monitor-relative move-and-follow plans, source and destination revalidation, exact moved-window postcondition.
- `src/omarchy.rs`: live helper adapter. It requires an existing Wayland/Hyprland session, calls only fixed helper commands without a shell, uses GNU `timeout` to bound each call, and queries JSON window/workspace state and reads the existing Omarchy monitor-block state file (no writes). No window title, full JSON, clipboard or screenshot is emitted or stored.
- `src/main.rs`: CLI with separate discovery/state/plan and explicit apply commands. Error messages are bounded static descriptions, not raw helper stderr.
- Future Quickshell module: local narrow state/action interface; no direct shell execution from the UI/model. Future provider adapters are optional and must return typed proposals, not command strings.

## Native dispatch

Omarchy's current keybinding menu exposes padded chord/description text and tab-separated dispatcher metadata with `--records`. Two exact canonical `lua` focus forms are recognized: `hl.dsp.focus({ workspace = "N" })` (absolute ID), and `o.workspaces.focus(N)` (slot 1–10 on the focused monitor). Labels are not authority; remapped chords are discovered. Ambiguous reported chords are excluded. Unknown and special/named workspace actions, old dispatcher formats, arbitrary Lua and exec bindings are unsupported intentionally.

A recognized record authorizes only a typed numeric workspace target, never the raw record argument. If both focus forms match the requested number, the planner refuses to guess. Omarchy's per-monitor slot helper resolves a persistent block of ten workspaces, not the Hyprland monitor ID. OmaSky reads the existing `${XDG_STATE_HOME:-$HOME/.local/state}/omarchy/monitors/workspaces` TSV, matches the active connector, and calculates the expected absolute ID as block × 10 + slot. The map must be present, well formed and consistent with the active workspace. Guest workspaces and targets already on another monitor are refused at M0 because the native helper can reclaim a workspace. The executor reconstructs the exact typed focus expression internally, calls the Omarchy helper directly with separate arguments, requires an `ok` acknowledgement and re-reads the active workspace. For slots the actual absolute ID, focused connector and block must agree with the plan. No shell, synthetic key or automatic retries. An already-focused target is a no-op. The plan and explicit apply command use fresh discovery; apply rechecks the complete relevant snapshot, matching chord set and target locality immediately before dispatch.

The block file is a local Omarchy implementation interface, not a stable public API; older installations without it cannot use the slot route. We do not call the Lua workspace-ID function as a probe because it can write the mapping file. The snapshot is not atomic, and compositor state can change in the interval between the final check and dispatch. The installed helper can cache results. An inconsistent snapshot, changed focus, missing helper, timeout or unverified outcome fails closed. A failed verification cannot undo an action already delivered. There are no queued jobs or automatic follow-on actions. Full event-based cancellation, physical takeover and independent Stop controls are M1 design gates before any multi-step or focus-sensitive input.

## M1A window focus

The installed Omarchy record interface on Hyprland 0.57.2 reports the four exact Lua dispatcher forms `hl.dsp.focus({ direction = "l" })`, `"r"`, `"u"` and `"d"` in the same expression. The runtime recognizes these exact strings, discovers the corresponding chords (including remaps), excludes compound display rows for directional actions and rejects conflicting chords across action kinds and alternative rows. The direction is a closed enum and reconstructs a static allowlisted expression. The shared dispatch helper requires separate arguments and an `ok` acknowledgment.

The adapter uses read-only `hyprctl -j activeworkspace`, `monitors`, `clients` and `activewindow` queries. The workspace must be normal, have two windows and no fullscreen window, and use dwindle or master. The focused monitor must own the active workspace, be enabled, non-mirrored and have no active special workspace. Relevant client metadata is filtered in jq: monitor/workspace membership, mapped/visible/input eligibility, hidden/floating/pinned/fullscreen flags, group membership, swallowing, integer position and size, and ephemeral address. All clients on the active workspace, pinned clients on the focused monitor, and visible clients of special or unknown workspaces on that monitor participate in the topology check. On the installed Hyprland 0.57.2 session, an ordinary unpinned client on a different, inactive regular workspace also reported `visible: true`. Workspace membership and the verified active workspace on the focused monitor establish scope. The `visible` flag is still required for both candidate windows. Unsupported states and malformed required fields reject the action with separate static diagnostics. Query failures and unavailable helpers have their own errors. Raw jq and compositor error text remains suppressed. The active-window row must match one client exactly. Only addresses, workspace IDs and rectangles of eligible clients leave the client jq filter. Titles, classes and raw JSON are discarded by the adapter.

The planner requires exactly two distinct eligible client identities. The target must be fully on the requested side of the source rectangle and overlap its perpendicular axis by a positive amount. Overlapping, corner-touching, diagonal or wrong-direction pairs are rejected. This intentionally covers a narrow geometric configuration without implementing compositor layout-selection heuristics.

`plan window DIRECTION` is read-only. Each explicit `apply window DIRECTION` independently creates a fresh plan, re-reads the matching binding chords, workspace, monitor, layout, active identity and both rectangles, and compares the complete relevant state. It issues one typed dispatch only if the revalidation matches. The postcondition is the exact expected window identity active in the same workspace, monitor and unchanged two-window topology. Failed dispatch, query or postcondition ends the invocation with an error. Verification may fail if animation or external focus changes happen between queries. No retries, undo, saved plan token or event subscription are present. As with M0, query/dispatch is non-atomic and a failed verification cannot undo a delivered action.

This uses the observed Hyprland 0.57.2 schema, including `workspace.type`, `monitorID`, `tiledLayout`, `visible`, `acceptsInput` and `specialWorkspace`'s empty fields. Missing required fields fail closed. Additional compositor versions and layouts require separate compatibility review. No additional dependency, filesystem write, privilege or data destination is introduced. Roll back by using the prior reviewed executable.

## M1B native window movement

Source inspection on the installed Omarchy package 4.6.1-1 and Hyprland 0.57.2 established the initial capability. Omarchy upstream [v4.6.1, revision 9cf54d3968224fa84cb3e8e8c326b62a0f6f4a6c](https://github.com/omacom/omarchy/tree/9cf54d3968224fa84cb3e8e8c326b62a0f6f4a6c) contains matching installed `default/hypr/monitor-workspaces.lua` and `default/hypr/bindings/tiling.lua` files (SHA-256 compared). Read-only effective binding discovery returned ten exact move-and-follow records and ten silent move records. The helper resolves the slot for the active monitor, reclaims an existing foreign workspace if necessary and dispatches a window move addressed to the current active window. The default `o.workspaces.move_window(N)` follows the window. The explicit `o.workspaces.move_window(N, false)` moves silently and can select another focus on the old workspace. Only the default follow expression is allowlisted in M1B. It is reconstructed from a canonical slot 1–10. Remaps are discovered dynamically; silent, compound, ambiguous, injected and unknown forms are excluded. The explicit silent variant is deferred.

The corresponding [Hyprland Lua dispatcher](https://github.com/hyprwm/Hyprland/blob/11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947/src/config/lua/bindings/LuaBindingsDispatchers.cpp) converts follow=false into silent movement. The [native action implementation](https://github.com/hyprwm/Hyprland/blob/11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947/src/config/shared/actions/ConfigActions.cpp) requests creation of an absent workspace on the focused monitor, moves the window, follows the destination monitor and workspace, focuses the moved window, and can warp the pointer. Silent movement skips the destination-follow path and can focus a remaining window or unfocus. These semantics were inspected in source. The maintainer subsequently verified the constrained move-and-follow round trip in a real session; see the acceptance record below.

The move capability checks the installed `omarchy-version` result and the Hyprland version, build revision and clean-tree flag from `hyprctl -j version`. A version or revision mismatch prevents movement planning/execution. The installed tools and stock Lua behavior remain trusted; exact matching records alone cannot establish the meaning of modified helpers. No configuration is evaluated or adapted by OmaSky.

The source must be the sole mapped, visible, input-accepting ordinary tiled window on the active normal workspace, in dwindle or master, with consistent workspace and focused monitor ownership and no special overlay or interfering clients. The M1A filtered client checks are reused. The monitor-relative block resolver is shared with M0. Same-slot moves, guest workspaces and missing/inconsistent monitor blocks fail closed. The destination must be absent or an empty normal dwindle/master workspace assigned to the same monitor, inactive on every monitor, with zero clients by an independent client-membership check. The installed regular workspace `address` is its decimal ID string; window addresses remain hexadecimal ephemeral identities. Destination existence and layout participate in plan comparison.

Two fresh plans compare the exact source identity and geometry, focused monitor/block, workspace context, destination state and matching chords. The destination check also revalidates the focused monitor and active workspace after querying the destination. A single typed native dispatch requires an acknowledgment. The postcondition requires the same window identity mapped and active as the sole eligible client on the expected absolute destination, with the original connector, monitor ID and block unchanged. It also checks the existing destination layout remains unchanged and the origin is empty or absent. Geometry may change because moving to an empty workspace can retile the window. Failed acknowledgment or postcondition stops execution without retry or undo.

The scope assumes stock workspace creation and movement behavior. Custom workspace rules or changed runtime behavior may alter placement or focus; the postcondition detects a divergent outcome after a dispatch. No cross-monitor movement, occupied destination, multiple source windows, silent moves, saved plan tokens, custom binding adaptation or automatic recovery are supported. The separate checks and dispatch remain non-atomic, and ephemeral identities cannot prove lifetime across compositor restarts. M0/M1A remain available through their established paths.

## Data and permissions

No privileged install, persistent process, OmaSky data writes, screen capture, microphone, clipboard reads, model connection, telemetry or network request is part of the executable. The adapter runs the user's installed tools with ordinary user privileges. Omarchy's own binding helper can inspect local Lua configuration and maintain its own cache. Do not run the CLI against unreviewed system helpers or untrusted user configuration.

## Acceptance

- Locked, offline Rust build and tests on hosted Linux; integration fixtures replace compositor commands through a per-process temporary PATH.
- Verified read-only discovery and plan on the actual supported Omarchy version.
- After source review and explicit user consent, one disposable workspace action with the postcondition verified and no unintended input. Capture timings separately rather than claiming a latency target.
- M0 real-session acceptance is maintainer-confirmed.

### M1A maintainer-approved real-session acceptance

The maintainer verified implementation commit [`2c80ceaa321d05f94f6839ea2d7b3cfe27699549`](https://github.com/fsilverio-dev/OmaSky-native/commit/2c80ceaa321d05f94f6839ea2d7b3cfe27699549) on a ThinkPad running Arch Linux, Omarchy and Hyprland 0.57.2 ([issue #4](https://github.com/fsilverio-dev/OmaSky-native/issues/4), [PR #5](https://github.com/fsilverio-dev/OmaSky-native/pull/5)).

| Check | Maintainer-observed result |
| --- | --- |
| Binding discovery | 259 native records, ten workspace slots, four directional bindings |
| Unsupported topology | Three-window configuration correctly rejected |
| Supported topology | Two disposable tiled terminals on workspace 3, dwindle layout |
| Read-only planning | Left, right, up and down all succeeded |
| Explicit execution | Left, right, up and down all verified successfully |

The acceptance confirms the constrained two-window dwindle path on this installation. Master remains unverified in a real session. Other compositor versions, additional layouts and larger window topologies require separate validation. Non-atomic state checks, fail-closed eligibility, explicit single-action consent, and stopping after any unverified result remain applicable. The acceptance authorizes M1A review; broader movement variants, lifecycle, clipboard and release milestones remain pending.

### M1B maintainer-approved real-session acceptance

The maintainer verified implementation commit [`c294c93856638cc3c1812d1d465fca638637efd4`](https://github.com/fsilverio-dev/OmaSky-native/commit/c294c93856638cc3c1812d1d465fca638637efd4) on Arch Linux, Omarchy 4.6.1-1 and Hyprland 0.57.2 ([issue #8](https://github.com/fsilverio-dev/OmaSky-native/issues/8), [PR #9](https://github.com/fsilverio-dev/OmaSky-native/pull/9)).

| Check | Maintainer-observed result |
| --- | --- |
| Read-only movement planning | Successful |
| Native binding recognition | SUPER SHIFT + 4 and SUPER SHIFT + 3 |
| Forward move-and-follow | Verified workspace 3 → workspace 4 |
| Return move-and-follow | Verified workspace 4 → workspace 3 |

During development, live read-only discovery recognized ten move-and-follow slots and the planner correctly refused the active three-window workspace. Synthetic tests cover empty and absent destinations, occupied and foreign-monitor destination rejection, unsupported configurations, changed state or bindings, and failed postconditions. The maintainer's live acceptance confirms the round-trip move-and-follow path; the specific empty-versus-absent destination cases were not separately recorded. Occupied-destination rejection has synthetic coverage only; multi-monitor movement and silent movement remain unsupported and were not live-tested. The existing version gate, explicit single-action consent, sole-source eligibility, same-monitor destination checks, and stopping on any unverified result remain applicable. M1C and release review remain pending.

## Interface references

- [Omarchy keybinding helper](https://github.com/omacom/omarchy/blob/main/bin/omarchy-menu-keybindings) — record/dispatch format inspected during M0.
- [Omarchy per-monitor workspace implementation](https://github.com/omacom/omarchy/blob/9623d416d69cca1d4c3429ab9a5e3a58e4eb9f17/default/hypr/monitor-workspaces.lua) — native slot focus, persistent blocks and reclaim behavior. Inspected after the Hyprland 0.57.2 real-session discovery failure; the installed M0 workspace route subsequently passed maintainer acceptance.
- [Hyprland 0.57 hyprctl documentation](https://wiki.hypr.land/0.57.0/configuring/core/advanced-configuration/using-hyprctl/) — compositor state queries and dispatch.
- [DeskDive v0.4.0 architecture](https://github.com/lymvista/DeskDive/blob/v0.4.0/docs/architecture.md) — independent model/runtime/desktop layer reference, not an imported dependency.
