# Contributing

Start with the [roadmap](ROADMAP.md) and [open issues](https://github.com/fsilverio-dev/OmaSky-native/issues). The initial milestone is the native action-runtime proof of concept.

Use Rust 1.85+ and Cargo on a reviewed checkout. Test with:

```sh
cargo test --locked --offline
cargo build --release --locked --offline
```

Linux CLI integration tests use synthetic helper binaries and require jq and GNU timeout. Keep tests independent from a signed-in desktop or real model connection. For interface bugs, include sanitized fixture data, software versions, precise reproduction instructions and expected versus observed behavior; do not publish actual window titles, personal bindings, screenshots or logs. Real desktop changes require explicit consent and a disposable target.

Open a focused PR with design and rejection-path tests, dependency/provenance changes, verification results and remaining risks. Preserve safeguards and keep code consistent with [AGENTS.md](AGENTS.md) and [SECURITY.md](SECURITY.md). Contributors license original work under the [MIT license](LICENSE); disclose any imported code and its applicable notices.
