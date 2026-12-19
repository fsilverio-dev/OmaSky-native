# Security and privacy

OmaSky is experimental. Use a reviewed build on disposable desktop targets; do not grant root access. The M0 executable can explicitly request a single native workspace focus change and is otherwise read-only with respect to desktop actions. It uses the installed user-level tools, which must be trusted.

The runtime accepts canonical numeric workspace IDs, monitor-relative slots 1–10 and exact known action metadata, reconstructs its own typed dispatch argument, rechecks relevant state/bindings, requires an acknowledgement and verifies the resulting active workspace. Relative slots additionally require a consistent persisted Omarchy monitor block, a target absent or on the focused monitor, and verification of both monitor and absolute workspace ID. The runtime does not log physical display identity or write the mapping. Checks and dispatch are not atomic; already delivered actions cannot be undone automatically. Rejection or an unverified result stops execution; no automatic retry. There is no general command execution or model integration in M0.

Do not include raw desktop data, credentials, input content or personalized screenshots in a public report. Contact the repository maintainer privately for vulnerability reports, or use GitHub private vulnerability reporting if it is enabled.

Future work must define explicit consent, cancellation, input authority, screen/clipboard/audio boundaries, local IPC and data lifecycle before adding those surfaces. CI is not a security certification or real-session acceptance.
