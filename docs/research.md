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

## M1C.1 — Execution lifecycle reference review

Source review was performed against detached checkouts of the pinned tags. No reference application code was executed or imported. The independent implementation adapts behavioral patterns and retains the project's existing MIT license.

| Reference and exact revision | Inspected source paths | Verified pattern and reuse decision |
| --- | --- | --- |
| [DeskDive v0.4.0](https://github.com/lymvista/DeskDive/tree/7b64b1cfecfab1099b7c26b4c460e9f05c746307), MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`) | `src/control/owner/session.rs` (`cancel_work`, `interrupt_with`), `src/control/owner.rs` (`input`), `src/control/work.rs`, `src/daemon/server.rs` (`GrantGuard`), `src/daemon/server/jobs.rs` (`start_job`, `cancel_active`), `src/daemon/ipc.rs` (`LocalIpcClient`), `src/desktop/wayland.rs` (`output_within`) | Owner interruption cancels a token, revokes authority and retires generations. Job acquisition rejects overlapping grants; cancellation waits for an adapter terminal event and can depend on adapter responsiveness. IPC bounds request/response sizes and client time. Wayland helper collection drains pipes, polls children and kills/reaps on timeout; reader joins can still depend on inherited pipe closure. Adapt ownership, cancellation, bounded polling and fail-closed checks independently with local file locks and nonblocking pipes. Defer Tokio, model tokens, daemon transport, overlay and grant negotiation. Wayland capability tests explicitly disable physical input monitoring; do not assume takeover works on Hyprland. |
| [OpenSky v0.9.2](https://github.com/saadkamal/opensky/tree/2edeca4f0b0248a52079bfbd8d8dca235ce1af23), MIT (`LICENSE`) | `app/main.js` (`cancel`, `stop`, `requestSingleInstanceLock`, `second-instance`), `app/controls/guard.js`, `app/input-guard.js`, `app/headless/runner.js` | Electron single-instance handling forwards `--stop` to the original main process; stop resets the guard, advances the epoch, aborts work and closes active sharing. Target guard uses AbortController. The second-instance event requires a responsive Electron main process. Adapt the separate Stop entry point and cancellation-before-action concept; reject Electron, UI-dependent routing and sharing/input integration. |
| [Dive Makeup v0.5.4](https://github.com/web-casa/divemakeup/tree/4288736486c7173b5529cdb96480d49140be99dc), Apache-2.0 (`LICENSE`) | `internal/domain/epoch.go` (`Revoke`), `internal/broker/broker.go` (`HandleTakeover`, `CancelPrincipalAction`, dispatch mutex), `internal/broker/ledger.go`, `internal/launcher/reaper_unix.go`, `internal/launcher/reaper_unix_test.go`, `internal/platform/takeover/stub_watcher.go` | Broker revokes the epoch and cancels in-flight context before serialized execution/owned-input cleanup. The release ledger separates app-owned input from user input. Unix launcher reaper watches parent-pipe EOF and signals its own managed child group; tests exercise crash versus clean-disarm paths. Adapt the explicit commitment boundary, separate acknowledgment and cleanup, and scoped child ownership. Defer persistent broker, held-input ledger and reaper subprocess because current actions are one native dispatch and have no synthetic held inputs. Linux takeover uses the unsupported stub. |
| [Prior OmaSky research fork](https://github.com/fsilverio-dev/OmaSky/tree/eebc2fc8f7299e73c76ef1f1a51810569e54c8ae), MIT | `ROADMAP.md`, `SECURITY.md`, `docs/linux.md` | Prior roadmap requires independent emergency Stop and narrow UI/runtime interfaces. Linux notes document launching a second instance with `--stop` and unavailable global Escape on Wayland; security notes explicitly distinguish stopping pending work from undoing delivered input. Preserve that distinction and defer global input monitoring. |

M1C.1 takes the adaptive patterns above as design evidence, rather than adding reference code or third-party runtime dependencies. Upstream licenses and notices remain attached to their respective repositories; no upstream work is redistributed here. Automatic physical takeover and lock-state integration need separate, capability-verified design. They cannot be inferred from desktop focus revalidation or from Stop on another platform.


## M1C.3 targeted capture reuse review

The existing pinned reference checkouts were reviewed only for capture and privacy. DeskDive 7b64b1cf (`src/desktop/wayland.rs`, `TempShot`, `capture_targets`, bounded helper supervision) validates geometry and removes private temporary directories; OpenSky 2edeca4f (`app/headless/capture.js`, `guard`, `scratch`, Grim stdout; `app/headless/cli.js` pending captures) checks cancellation before launching and waits for capture cleanup. Those patterns inform the existing lease, private unnamed staging and bounded stdout design.

Dive Makeup 42887364 (`internal/platform/observe/lock_state.go`, `darwin_observe.go`, `windows_observe.go`, `observer.go`, `stub_observe.go`) rejects locked/unknown screen states, checks target consistency across capture, and uses platform-specific guards. These are separate observations, not an established atomic lock-transition guarantee; Linux capture is unsupported in the pinned version. Accordingly M1C.3's live gate remains closed. No reference code was imported or run.
