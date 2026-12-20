# SigmaOS-dep3changelog

Category: system
Kind: binary + library
Language: Rust

`dep3changelog`-compatible DEP3 patch-header changelog updater
(devscripts). Parses DEP3 headers (`Description`, `Bugs`,
`Forwarded`, `Author`, `Last-Update`, etc.) from patch files and merges
them into the package changelog, with `dch`-compatible option passing
after `--`.

Part of the SigmaOS multi-repository component ecosystem. See
`STATUS.md` for current status and Debian-edition readiness.

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## See Also

- [STATUS.md](STATUS.md) — working status and readiness gates
- [AGENTS.md](AGENTS.md) — agent rules for this repository
