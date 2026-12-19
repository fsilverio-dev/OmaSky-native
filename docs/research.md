# Research and provenance

The prior [OmaSky research fork](https://github.com/fsilverio-dev/OmaSky) documents the original Omarchy experiments with Opensky (0.9.2 baseline), DeskDive 0.4.0 and Dive Makeup 0.5.4 Linux preview. These findings motivated an independent native project, not a wholesale fork of any of the three.

| Reference | Evidence and lessons |
| --- | --- |
| Opensky | Native launch had Electron/GPU trouble; XWayland with GPU disabled worked in the test session. Synthetic Super+3 opened the system menu instead of switching workspace. The Omarchy native Lua focus dispatcher worked independently. Existing conversational and safety features are useful reference material. |
| DeskDive | Rust terminal/HUD and native Wayland capture worked. Native Wayland input was unavailable. Ollama Qwen3-VL 2B returned HTTP 500 after image decoding with incomplete tool-call JSON. Gemma 4 26B responded in about 120 seconds and E2B in about 15–20 seconds; these single observations are not controlled cold/warm benchmarks. |
| Dive Makeup | Go preview launched read-only Tutor UI with mock sandboxes. Offline diagnostics/evaluation passed; global shortcut registration failed on the unpackaged app ID. Ollama detection was visible, not verified live inference. Linux live capture/input were fail-closed stubs. Settings and consent ideas are useful; configuration complexity exceeds v1. |

M0 focuses on native actions first. Reassess model latency and visual accuracy later using reproducible warm/cold measurements and sample screens. No source code from these apps is copied into the initial native implementation.

## Historical tracking

These are reference links in the older research fork, not active implementation tickets in this repository. The current M0 issue is [#1](https://github.com/fsilverio-dev/OmaSky-native/issues/1).

| Historical issue | Relevant work |
| --- | --- |
| [#2](https://github.com/fsilverio-dev/OmaSky/issues/2) | Live binding discovery, native workspace/window dispatch, copy/paste |
| [#3](https://github.com/fsilverio-dev/OmaSky/issues/3) | Theme matching |
| [#4](https://github.com/fsilverio-dev/OmaSky/issues/4) | Native top bar |
| [#5](https://github.com/fsilverio-dev/OmaSky/issues/5) | GPU/startup troubleshooting for Electron reference |
| [#6](https://github.com/fsilverio-dev/OmaSky/issues/6) | Screen capture and workspace focus |
| [#7](https://github.com/fsilverio-dev/OmaSky/issues/7) | Local Ollama HTTP 500 |
| [#9](https://github.com/fsilverio-dev/OmaSky/issues/9) | Independent identity, updates and packaging |
| [#13](https://github.com/fsilverio-dev/OmaSky/issues/13) | Respect native tiling/window management |
| [#14](https://github.com/fsilverio-dev/OmaSky/issues/14) | Screen access and microphone onboarding |
| [#15](https://github.com/fsilverio-dev/OmaSky/issues/15) | Architecture comparison and native spike |

## Versioned references

- [Opensky v0.9.2](https://github.com/saadkamal/opensky/tree/v0.9.2) (MIT).
- [DeskDive v0.4.0](https://github.com/lymvista/DeskDive/tree/v0.4.0) (MIT OR Apache-2.0).
- [Dive Makeup v0.5.4](https://github.com/web-casa/divemakeup/tree/v0.5.4), including [Linux packaging limitations](https://github.com/web-casa/divemakeup/blob/v0.5.4/scripts/package_linux.sh) (Apache-2.0).

Any later code reuse requires source and license review, preservation of the appropriate notices, and explicit provenance. Report reproducible upstream findings separately after native development; do not publish personal logs, screenshots, credentials or private configuration.
