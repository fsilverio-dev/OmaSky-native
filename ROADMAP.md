# OmaSky roadmap

This independent Omarchy project begins from the comparative research of the earlier [Opensky fork](https://github.com/fsilverio-dev/OmaSky). No public release is available. Milestones are planned unless their acceptance criteria are verified.

| Milestone | Goal |
| --- | --- |
| [M0](https://github.com/fsilverio-dev/OmaSky-native/issues/1) | Native workspace action architecture — accepted on Hyprland 0.57.2 |
| [M1A](https://github.com/fsilverio-dev/OmaSky-native/issues/4) | Directional window navigation — synthetic implementation, real-session acceptance pending |
| M1B–M1C | Window movement, lifecycle and Universal copy/paste safeguards |
| M2 | Minimal Quickshell interface and theme matching |
| M3 | Native top bar, independent identity, reversible installation |
| M4 | Local AI, on-demand screen interpretation and performance |
| M5 | Progressive voice, annotations and wider Omarchy integration |

## M0 — Architecture and proof of concept

Maintainer-confirmed real-session acceptance on 19 December 2026 on the ThinkPad running Arch Linux, Omarchy and Hyprland 0.57.2 (issues [#1](https://github.com/fsilverio-dev/OmaSky-native/issues/1) and [#3](https://github.com/fsilverio-dev/OmaSky-native/issues/3)).

- Inspect installed Hyprland/Omarchy interfaces rather than assuming default chords.
- Build a dependency-light Rust CLI, a typed planner and controlled native workspace-focus execution. Discover and plan first; permit only explicit single-action dispatch with revalidation and outcome verification.
- Test unsafe or ambiguous records, missing support, changed focus/bindings, and unverified results using synthetic data.
- Demonstrate reviewed, explicitly authorized real Omarchy behavior in a disposable workspace. Record version/interface compatibility, failures and decisions. Keep M0 open until this succeeds or a revised architecture is approved.
- Define the runtime/CLI/Quickshell boundary and assess selective future reuse of reference model adapters. Do not import entire multi-platform applications.

## M1 — Native keybindings and actions

Implement verified workspace/window focus, window movement and live keybinding discovery; support remaps, Universal copy/paste and selected native app actions. Distinguish clipboard data access from invoking an app's copy/paste binding. Never execute arbitrary model-generated shell/Lua. Introduce robust runtime cancellation and Stop semantics before multi-step actions. Use typed commands, consent boundaries and validated outcomes; no inference for deterministic known actions.

M1A covers four typed directional native focus actions in a two-window tiled configuration. M1B introduces window-to-workspace movement and related refinements. M1C introduces runtime lifecycle, independent Stop and the focus-sensitive Universal copy/paste design. M1A requires reviewed real-session acceptance before it can be marked accepted.

## M2 — Omarchy appearance

Discover the installed Quickshell interfaces and current theme mechanism. Provide lightweight, themed text entry and control without a persistent always-on-top window. Terminal operation stays independent. Preserve permission/denial/review/Stop states and test theme changes, fractional scaling and focus.

## M3 — Native top bar and installation

Use supported Omarchy extension and binding mechanisms; do not claim official plugin support without verification. Show session state and independent Stop access in the top bar. Provide idempotent installation and removal that preserve existing user state, native app identity, configuration, release integrity and rollback.

## M4 — Local AI and performance

Discover/select local Ollama models and provide opt-in text and screen interpretation. Prefer compositor state to screenshots when sufficient. Benchmark cold and warm latency, memory, error rates and accuracy. Never fall back silently to a cloud provider, share clipboard contents or capture while idle. Keep all action requests structured and locally validated.

## M5 — Progressive assistance

Evaluate local microphone/speech compatibility, optional voice and visual annotation, and more native Omarchy actions. Add configuration only where real workflows justify it. These are progressive additions, not prerequisites for v1.

## v1 and release gates

Reliable native workspace/window navigation, live keybindings, copy/paste, a light themed UI, reversible installation, basic local Ollama support and documented real-session acceptance are the v1 core. Complete M0–M4 and security/release review before distribution. Existing historical issues and observations are mapped in [research notes](docs/research.md); no issue is solved merely by changing foundations.
