# M2A Omarchy panel

OmaSky is a third-party, on-demand panel inside the existing Omarchy Quickshell host. Its only command fixture is `workspace 4`. Enter opens a simulated plan. Confirm simulation starts a two-second local timer, Cancel discards a pending plan, and Stop ends the running simulation. Escape or Close dismisses the panel, clears the command, and discards any simulation. The panel does not run the Rust binary, dispatch desktop actions, or persist user input.

## Architecture and provenance

| Component | Responsibility |
| --- | --- |
| [Manifest](../ui/omarchy/manifest.json) | Schema 1, unique ID, only the `panel` kind, no `keepLoaded` opt-in or bar placement |
| [Native entry point](../ui/omarchy/Panel.qml) | Adapts the host's scoped lifecycle to the view and binds live pop-up colors, accent, typography and spacing from qualified `qs.Commons`. Uses the host's `qs.Ui.OverlayWindow` and a card-sized input region. |
| [Panel view](../ui/omarchy/PanelView.qml) | Shows contextual controls and feedback. Dismissal calls the scoped `shell.hide(id)` so the host can unload the entry point. |
| [Command field](../ui/omarchy/CommandInput.qml) | Bounded single-line ASCII input with caret movement and basic editing. Qt Quick's default text editor can read clipboard MIME data and write to the primary selection. This field uses display-only text and direct keystrokes. Selection, clipboard shortcuts, paste, and IME composition are outside this fixture's input model. |
| [Simulation](../ui/omarchy/Simulation.qml) | Owns idle, planning, preview, denied, busy, stopped and complete states. Confirmation consumes only the current preview. Editing invalidates it. One timer, canceled on reset or Stop, is the only asynchronous operation. |

`open(payloadJson)` ignores the payload. A repeated summon leaves an open session intact. The host calls `close()` as part of its hide/unload path. The optional read-only `state()` lifecycle probe reports only `open` or `closed`; it cannot read the command or change a simulation. Use the host's `summon`, `hide`, and `toggle` operations to manage the loader.

The Rust runtime remains independent and owns future action validation, dispatch, and real Stop. The UI has no CLI adapter, process helper, network, model, screenshot, microphone, or clipboard integration. Panel dismissal only disposes local simulation state and does not model cancellation of real desktop actions. The M1C.2 clipboard blocker and M1C.3 live screenshot gate remain in place.

| Reference | Source-level finding |
| --- | --- |
| [Omarchy v4.6.1 at `9cf54d3968224fa84cb3e8e8c326b62a0f6f4a6c`](https://github.com/omacom/omarchy/tree/9cf54d3968224fa84cb3e8e8c326b62a0f6f4a6c) | `docs/omarchy-shell.md`, `shell/shell.qml`, `shell/services/PluginRegistry.qml`, `shell/services/PluginShellApi.qml`, and the OSD manifest define schema, queued summons, enabled-state checks, third-party scoped hide and asynchronous loading. The OSD opts into persistent loading; OmaSky uses the default on-demand lifetime. |
| [Omarchy theme and window sources at the same pin](https://github.com/omacom/omarchy/tree/9cf54d3968224fa84cb3e8e8c326b62a0f6f4a6c/shell) | `Commons/Color.qml` exposes pop-up roles, `Commons/Style.qml` supplies typography and spacing, and `Ui/OverlayWindow.qml` handles compositor placement, scale and keyboard focus. Qualified `Commons.Color` avoids Qt 6.12's type-name collision. The overlay requests keyboard focus while visible. Focus effects and restoration require native acceptance. |
| [OmaPilot at `30474c9dacf11691bf289bd98fff3bf0d500121d`](https://github.com/spencerbull/omarchy-omapilot/tree/30474c9dacf11691bf289bd98fff3bf0d500121d) | Reviewed the manifest and `Panel.qml` for input-first presentation, deferred field focus, and Escape dismissal. Its bar/overlay structure, broker, persistent lifetime, context collection and history are outside this slice. |

The references above are MIT licensed under their respective pinned `LICENSE` files. The panel and tests are original project code under the repository's MIT license. They use the installed Omarchy module APIs at runtime without copying upstream code or assets.

## Verification

| Evidence | Result or limitation |
| --- | --- |
| Source and manifest | Compared against the issue's Omarchy pin above. The exact pinned `bin/omarchy-plugin-validate` accepted `ui/omarchy` using the cloud's Bash and jq. The installed Arch package and host have not been inspected. |
| Automated Rust | All 61 locked offline tests, release build and strict Clippy passed with stable Rust 1.100.1. The established strict Clippy diagnostic at `src/omarchy.rs:343` belongs to the 1.85.1 baseline. |
| Automated QML | Qt 6.8.2 lint and Qt Quick Test exercise the actual standard Qt view and controller, including preview, cancel, denial, keyboard traversal, Stop, completion, reset on close, and large typography. The native entry point imports Quickshell and Omarchy modules, which are unavailable in the cloud. |
| Isolated UI | The standalone Qt Quick fixture renders offscreen using the real view and a fixture palette. It has no Omarchy loader, theme service, or compositor focus behavior. |
| Native acceptance pending | Target reported as Omarchy 4.6.1-1 with Hyprland 0.57.2. Record its actual Qt and Quickshell versions, compare installed sources, and verify summon/dismiss/unload, theme, monitor scaling, keyboard focus and any effect on the original target. |

In the prepared cloud environment, run from the repository root:

```bash
export CARGO_HOME=/workspace/.omasky-rust/cargo
export RUSTUP_HOME=/workspace/.omasky-rust/rustup
export PATH="/workspace/.omasky-qt6/bin:$CARGO_HOME/bin:$PATH"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software

qmllint -E -W 0 ui/omarchy/{CommandInput,Simulation,PanelView}.qml tests/qml/*.qml
timeout 25 qmltestrunner -input tests/qml
timeout 12 qml tests/qml/Preview.qml -- --smoke

cargo +1.100.1 test --locked --offline
cargo +1.100.1 build --release --locked --offline
cargo +1.100.1 clippy --locked --offline --all-targets -- -D warnings
```

The preview smoke command exits after a rendered frame. On a local desktop, `qml tests/qml/Preview.qml` with the usual Qt platform environment opens the same isolated fixture interactively.

### CI and fixture review images

The **Qt 6 headless QML verification** job uses a digest-pinned Debian trixie image,
signed APT packages, and pinned Qt Declarative package versions. It runs strict
lint on the Qt-only components and fixtures, the lifecycle regression suite, and
the standalone offscreen rendering smoke test. The existing Rust job runs independently.

Download **m2a-fixture-previews** from the GitHub Actions run summary. It contains
12 PNGs across light and dark fixture palettes and is retained for 14 days.
Command preview and confirmation use the same plan screen, with focus on the
command field and confirmation button respectively. The other images show idle,
running, stopped, and denied states. These are renders of the actual panel view
with fixture colors. Native Omarchy theming, compositor placement, and focus
remain part of native acceptance.

To regenerate the PNGs locally after activating the Qt tools, use an empty
directory outside the checkout:

```bash
repo="$PWD"
output_dir=$(mktemp -d)
(
    cd "$output_dir"
    QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software         timeout 35 qmltestrunner -input "$repo/tests/qml-review"
)
```

## Native acceptance and rollback

Start with read-only inspection from a terminal on the intended Hyprland session in the reviewed repository checkout:

```bash
omarchy-version
pacman -Q omarchy hyprland quickshell qt6-base qt6-declarative
hyprctl version
quickshell --version
printf 'Shell source %s\nUser plugins %s\n'     "${OMARCHY_PATH:?}/shell" "$HOME/.config/omarchy/plugins"
omarchy-shell shell ping
omarchy plugin validate "$PWD/ui/omarchy"
```

Record package/version evidence and compare the installed loader, scoped API, theme modules, overlay and validator with the pinned paths above. Use the exact session socket when multiple sessions are running. Stop before enabling if the installed contract differs in a way that affects the panel.

Only after the maintainer separately approves temporary loading, stage this reviewed panel in the user plugin directory. Run in Bash from the reviewed checkout. Stop on unexpected output or failure. This copy contains a root manifest for local validation. The Rust repository itself has no root plugin manifest for `omarchy plugin add`; packaging is deferred.

```bash
(
    set -euo pipefail
    id=io.github.fsilverio-dev.omasky
    plugins="$HOME/.config/omarchy/plugins"
    target="$plugins/$id"
    test -d "$plugins"
    test ! -e "$target" && test ! -L "$target" || exit 1
    stage=$(mktemp -d "$plugins/.omasky-m2a.XXXXXX")
    cp -R -- ui/omarchy/. "$stage/"
    omarchy plugin validate "$stage"
    mv -T --no-clobber -- "$stage" "$target"
    test ! -e "$stage"
    omarchy-shell shell rescanPlugins
)
```

Rescan is asynchronous. Wait for the exact ID to appear with `enabled: false` in the filtered result, then enable it without any bar placement:

```bash
id=io.github.fsilverio-dev.omasky
omarchy-shell shell listPlugins | jq --arg id "$id" '.[] | select(.id == $id)'
omarchy plugin enable "$id"
omarchy-shell shell call "$id" state '{}'       # unknown while unloaded
omarchy-shell shell summon "$id" '{}'
omarchy-shell shell call "$id" state '{}'       # open once the loader settles
```

1. With two disposable tiled windows, note only whether the original target stays the same, changes, or is unknown on summon, while typing, and after dismissal. Note changes in window count. Avoid recording titles or payloads. Do not force focus restoration if the user has changed targets.
2. Type `workspace 4` and press Enter. Check that the plan is clearly simulated. Run `omarchy-shell shell summon "$id" '{"command":"workspace 9"}'` from the terminal and verify that the existing plan remains unchanged. Use Tab and Shift+Tab to reach Cancel and Confirm simulation, then exercise denial with another command, Cancel, Stop during busy, and normal completion. Confirm that no desktop action or file output occurs.
3. Verify Escape and Close dismiss the panel. After each, `omarchy-shell shell call "$id" state '{}'` should return `unknown` once unloaded. Exercise `omarchy-shell shell hide "$id"` and `omarchy-shell shell toggle "$id" '{}'` twice, checking unload and one fresh instance after reopen. Watch for stale state, orphan surfaces, and duplicate panels. Check the laptop's scale and native theme roles under an approved theme change. Record uncertain target behavior as a blocker for future focus-sensitive M2B apply.

To roll back, hide and disable the test plugin while it is still present, move the temporary copy out of the registry, and rescan. Keep the moved copy until cleanup is verified.

```bash
(
    set -euo pipefail
    id=io.github.fsilverio-dev.omasky
    target="$HOME/.config/omarchy/plugins/$id"
    omarchy-shell shell hide "$id"
    omarchy plugin disable "$id"
    backup=$(mktemp -d "$HOME/.config/omarchy/omasky-m2a-rollback.XXXXXX")
    mv -T -- "$target" "$backup/$id"
    omarchy-shell shell rescanPlugins
    printf 'Temporary copy moved to %s\n' "$backup/$id"
)
omarchy-shell shell listPlugins |
    jq -e --arg id io.github.fsilverio-dev.omasky 'all(.[]; .id != $id)'
```

Poll the last command after the asynchronous scan if needed. Confirm the surface is gone and the user bar layout and bindings remain intact. No shell restart or stock file change is part of the normal rollback.


## Maintainer native acceptance — 2026-12-20 (Ecuador local time)

The maintainer exercised implementation commit `4df0de69f404f41fe19157bcda6395c0f3a75825` on the ThinkPad. The following evidence was supplied in the local terminal transcript and panel screenshots; the cloud reviewer did not operate the physical session.

| Check | Native evidence |
| --- | --- |
| Installed host | Omarchy 4.6.1-1; Hyprland package 0.57.2-12.1, source revision `11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947`; Quickshell package 0.3.2.r7.g2b4501a-15, revision `2b4501a282689792b62e94f3fb30d8f512324fe6`; Qt base and declarative 6.12.1-1. |
| Source parity | All seven installed files matched Git blob hashes from the reviewed Omarchy pin: shell.qml, PluginRegistry.qml, PluginShellApi.qml, Color.qml, Style.qml, OverlayWindow.qml and omarchy-plugin-validate. |
| Regression | Clean checkout at the tested commit, 61 locked offline Rust tests passed (28 library, 1 binary, 32 CLI); locked offline release build passed. |
| Registration and launch | Initially absent; staged plugin validated and appeared disabled, inactive, third-party, panel-only. Enable and summon returned success. Screenshot demonstrated the native panel with themed colors and keyboard input. |
| Simulation | Capitalized `Workspace 4` refused; lowercase `workspace 4` preview and completion displayed. Maintainer confirmed no actual workspace switch. Maintainer subsequently reported the interactive checks worked; individual Stop, Cancel, toggle and theme-change results were not separately logged. |
| Focus | Maintainer could not paste a screenshot into the underlying chat while the overlay was open and could do so after dismissal. This is consistent with exclusive overlay keyboard focus, not proof of a stable underlying client address or a general clipboard guarantee. |
| Dismissal and rollback | The state call reported `unknown` after dismissal. Hide/disable followed by moving the temporary plugin out of the registry and rescan succeeded. Filtered registry absence returned `true`. The backup was preserved. |

The host integration, simulated command flow and rollback are demonstrated. Exact before/during/after client identity, window-count evidence, duplicate summon with a different payload, and a distinct scale-change result were not separately captured in the supplied native evidence. These must not be claimed as verified. The UI remains simulation-only.

For M2B, treat the overlay's exclusive keyboard focus as part of the action boundary. Establish the intended desktop target independently of the overlay, revalidate it before any confirmed execution, and refuse ambiguous or stale targets. Do not assume focus restoration or use clipboard delivery as a fallback. A case-insensitive user-facing command parser is a usability candidate for M2B; the M2A fixture intentionally uses an exact lowercase match.
