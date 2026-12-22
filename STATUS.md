# SigmaOS-dep3changelog — Current Working & Connection Status

## Component

- **Name:** SigmaOS-dep3changelog
- **Description:** dep3changelog-compatible DEP3 patch-header changelog updater (devscripts)
- **Manifest:** `COMPONENT.toml`
- **Agent rules:** `AGENTS.md`

## Working status

- Implementation: Rust crate (`src/` + `tests/`), real working code — no stubs.
- Verification gates: `cargo build`, `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`.
- Where the component mirrors a Debian/devscripts tool, behavior is verified against the reference implementation.

## Contract

- Provides:  `dep3changelog`, `sigmaos-dep3changelog`
- Depends on:  
- Interconnect hook: `tools-sigmaos.sh`

## Connection status

- Part of the SigmaOS multi-repository component ecosystem; single `main` branch per repository.
- Cross-component wiring is declared in `COMPONENT.toml` ([contract] provides/depends_on) and exercised through `tools-sigmaos.sh`.
- Gaps and next milestones are tracked in `COMPONENT.toml` ([maturity]) and the project wiki.

## Debian-Edition Readiness

- [ ] DEP3 changelog updates are a Debian-packaging workflow tool: ensure output
      stays compatible with `dpkg-parsechangelog` and `dch` conventions so the
      Debian track (`SigmaOS-pkgs-deb`) can consume it for point-release notes.
- [ ] Document whether it runs inside `sbuild`/`pbuilder` chroots or only on the
      maintainer host; add a packaging-parity note if it is packaged as a `.deb`.

## AI agent rules for future development

See `AGENTS.md` — it is the authoritative rule set (build/test gates, no-unsafe, AAA tests,
GPL-3.0-or-later, SigmaOS identity, no upstream references, fail-fast, secure defaults).

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Implemented`
- **Next milestone:** none
- **Test evidence:** cargo test
- Declared next milestone: none
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
