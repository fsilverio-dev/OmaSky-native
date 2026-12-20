# OmaSky roadmap

This independent Omarchy project begins from the comparative research of the earlier [Opensky fork](https://github.com/fsilverio-dev/OmaSky). No public release is available. Milestones are planned unless their acceptance criteria are verified.

| Milestone | Goal |
| --- | --- |
| [M0](https://github.com/fsilverio-dev/OmaSky-native/issues/1) | Native workspace action architecture — accepted on Hyprland 0.57.2 |
| [M1A](https://github.com/fsilverio-dev/OmaSky-native/issues/4) | Directional window navigation — accepted on Hyprland 0.57.2 |
| [M1B](https://github.com/fsilverio-dev/OmaSky-native/issues/8) | Native window move-and-follow to empty or absent monitor-relative workspace slots; accepted on Omarchy 4.6.1-1 / Hyprland 0.57.2 |
| [M1C.1](https://github.com/fsilverio-dev/OmaSky-native/issues/10) | Execution lifecycle, single-flight and independent Stop — maintainer accepted |
| [M1C.2](https://github.com/fsilverio-dev/OmaSky-native/issues/12) | Focus-sensitive Universal copy/paste — blocked on native guard |
| [M1C.3](https://github.com/fsilverio-dev/OmaSky-native/issues/14) | Monitor-to-file screenshots — synthetic implementation and maintainer live gate acceptance; live capture disabled pending lock-transition review |
| M2 | Minimal Quickshell interface and theme matching |
| M3 | Native top bar, independent identity, reversible installation |
| M4 | Local AI, on-demand screen interpretation and performance |
| M5 | Progressive voice, annotations and wider Omarchy integration |
| M6 | Optional local gaze-aware assistance (deferred research) |

## M0 — Architecture and proof of concept

Maintainer-confirmed real-session acceptance on 19 December 2026 on the ThinkPad running Arch Linux, Omarchy and Hyprland 0.57.2 (issues [#1](https://github.com/fsilverio-dev/OmaSky-native/issues/1) and [#3](https://github.com/fsilverio-dev/OmaSky-native/issues/3)).

- Inspect installed Hyprland/Omarchy interfaces rather than assuming default chords.
- Build a dependency-light Rust CLI, a typed planner and controlled native workspace-focus execution. Discover and plan first; permit only explicit single-action dispatch with revalidation and outcome verification.
- Test unsafe or ambiguous records, missing support, changed focus/bindings, and unverified results using synthetic data.
- Demonstrate reviewed, explicitly authorized real Omarchy behavior in a disposable workspace. Record version/interface compatibility, failures and decisions. Keep M0 open until this succeeds or a revised architecture is approved.
- Define the runtime/CLI/Quickshell boundary and assess selective future reuse of reference model adapters. Do not import entire multi-platform applications.

## M1 — Native keybindings and actions

Implement verified workspace/window focus, window movement and live keybinding discovery; support remaps, Universal copy/paste and selected native app actions. Distinguish clipboard data access from invoking an app's copy/paste binding. Never execute arbitrary model-generated shell/Lua. Introduce robust runtime cancellation and Stop semantics before multi-step actions. Use typed commands, consent boundaries and validated outcomes; no inference for deterministic known actions.

M1A covers four typed directional native focus actions in a two-window tiled configuration. M1B introduces window-to-workspace movement and related refinements. M1C introduces runtime lifecycle, independent Stop and the focus-sensitive Universal copy/paste design. M1A passed maintainer-approved real-session acceptance on Arch Linux, Omarchy and Hyprland 0.57.2 at commit `2c80ceaa321d05f94f6839ea2d7b3cfe27699549`. The session confirmed 259 discovered records, ten workspace slots, four directional bindings, correct three-window rejection and verified planning and execution in all four directions with two disposable tiled terminals on workspace 3 using dwindle. See [acceptance details](docs/architecture.md#acceptance). M1B passed maintainer real-session acceptance at commit `c294c93856638cc3c1812d1d465fca638637efd4` on Arch Linux, Omarchy 4.6.1-1 and Hyprland 0.57.2. Read-only planning and native SUPER SHIFT + 4 / SUPER SHIFT + 3 binding recognition succeeded, with verified movement and follow from workspace 3 to 4 and back. Occupied-destination rejection remains synthetically verified; multi-monitor and silent movement remain outside the live acceptance scope. See [M1B acceptance details](docs/architecture.md#m1b-maintainer-approved-real-session-acceptance). M1C.1 passed maintainer live acceptance at commit `2176f217561a09fa3689894ce644370478f5a03f` for workspace navigation, window movement 3 → 4 → 3, status, idle Stop, independent pre-dispatch cancellation and lease release. Postcommit cancellation, overlapping actions, hung helpers and crash recovery remain synthetically verified. Clipboard and multi-step control remain deferred.

### M1C.3 — Maintainer live gate acceptance

On 19 December 2026, the maintainer built the release binary offline at `57a5d606383ce604ee01950330fed8fa2d8df7bf`, discovered `eDP-1`, and successfully planned monitor-to-file capture at 1200×750 logical pixels to a new disposable PNG path. The live apply command refused capture because the lock-transition review gate remained closed; the destination did not exist afterward. This confirms live planning and denial, not actual image capture. Capture, PNG validation, cancellation and safe publication remain synthetically verified. Keep live capture disabled and issue #14 open until the lock-transition limitation is resolved or separately reviewed and accepted by the maintainer.

### Native-first compatibility and progressive personalization

Prioritize the stock Omarchy experience on a clean installation. Build a versioned capability registry by action family (navigation, window movement, app launching, monitors, clipboard, media, capture, settings and restricted session/power actions). Discovery is not execution authorization: each supported action needs typed semantics, risk classification, validation and appropriate postconditions. Full catalogue coverage is not a prerequisite for voice or v1.

For each supported Omarchy release, pin upstream reference revisions, compare effective binding records against the native baseline, run offline regression tests and perform clean-session acceptance before claiming compatibility. Unknown or changed semantics remain unavailable to OmaSky until validated; do not assume a matching chord or description implies matching behavior.

Later, inspect personal overrides (including the installed version's bindings.lua and any included configuration) read-only at installation/startup and reconcile with effective bindings. Never disable, rewrite or independently evaluate user configuration. Exact semantic remaps may retain existing support; changed or unknown actions remain disabled within OmaSky only. Custom actions require typed supported semantics and appropriate consent; approval alone does not authorize arbitrary shell or Lua.

For application requests such as "open OpenCode", prefer the installed desktop application catalogue used by the launcher over simulated Super+Space typing. Resolve ambiguous matches with the user. Offer to remember an intent-to-application association locally after confirmation, optionally noting an existing verified shortcut. Store stable application identity and validated action rather than arbitrary command text. Revalidate on configuration/application changes, allow revocation and request renewed approval when semantics change. Keep preferences local and avoid unnecessary inference.

This is an approved architectural direction, not an implemented registry or personalization feature. Extend incrementally alongside native action milestones; defer custom adaptation until the stock baseline is reliable.

## M2 — Omarchy appearance

Discover the installed Quickshell interfaces and current theme mechanism. Provide lightweight, themed text entry and control without a persistent always-on-top window. Terminal operation stays independent. Preserve permission/denial/review/Stop states and test theme changes, fractional scaling and focus.

## M3 — Native top bar and installation

Use supported Omarchy extension and binding mechanisms; do not claim official plugin support without verification. Show session state and independent Stop access in the top bar. Provide idempotent installation and removal that preserve existing user state, native app identity, configuration, release integrity and rollback.

## M4 — Local AI and performance

Discover/select local Ollama models and provide opt-in text and screen interpretation. Prefer compositor state to screenshots when sufficient. Benchmark cold and warm latency, memory, error rates and accuracy. Never fall back silently to a cloud provider, share clipboard contents or capture while idle. Keep all action requests structured and locally validated.

## M5 — Progressive assistance

Evaluate local microphone/speech compatibility, optional voice and visual annotation, and more native Omarchy actions. Add configuration only where real workflows justify it. These are progressive additions, not prerequisites for v1.

## M6 — Gaze-aware assistance (deferred)

Goal: combine local webcam gaze estimation with voice, screen interpretation and native desktop state for hands-free spatial references such as "copy this code block and paste it over there". Prioritize responsiveness and reliable target identification over pixel-perfect eye-cursor accuracy.

- M6A: benchmark lightweight local engines (candidate leads: EyeTrax, OpenSeeFace with a gaze mapping layer, and simple calibrated head/eye landmark classifiers). Compare licensing, CPU load, power, latency, calibration and target accuracy on ordinary laptop webcams. No engine selected yet.
- M6B: begin with coarse 2×2 screen regions, evaluate 4×4 only if useful, and map gaze to actual visible window geometry using compositor state. Support an unknown/ambiguous target; do not force a selection.
- M6C: combine timestamped gaze context with explicit voice commands, source/destination selection, on-demand visual interpretation and visible target confirmation. Gaze alone never authorizes execution. Revalidate target and focus before any clipboard or desktop action.
- M6D: consider an optional eye cursor only if earlier experiments justify it; no automatic click from ordinary blinking or looking.

Privacy: opt-in, entirely on-device webcam processing, no cloud transmission, no retained frames or gaze history by default, no identity recognition or emotion inference. Visible camera status, independent Stop, suspend on lock and release the camera when disabled. Keep the optional perception engine separate from the native Rust action runtime; no continuous LLM inference for gaze.

Provisional research targets, not measured results: at least 95% correct window identification on supported layouts (report abstentions separately), 15 Hz updates, under 100 ms processing latency, under 10% total CPU capacity, under 60 seconds calibration, zero uncommanded actions. Measure lighting, glasses, head movement, battery impact and multi-monitor limitations; prioritize safe abstention and practical usability over grid resolution.

Start only after reliable native actions, cancellation, voice and visual targeting are established and the maintainer approves a research spike. Not a v1 requirement; no dependencies or implementation work authorized by this roadmap entry.

## v1 and release gates

Reliable native workspace/window navigation, live keybindings, copy/paste, a light themed UI, reversible installation, basic local Ollama support and documented real-session acceptance are the v1 core. Complete M0–M4 and security/release review before distribution. Existing historical issues and observations are mapped in [research notes](docs/research.md); no issue is solved merely by changing foundations.
