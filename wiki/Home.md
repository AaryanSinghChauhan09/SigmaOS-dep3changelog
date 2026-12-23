# SigmaOS-dep3changelog

`SigmaOS-dep3changelog` is a faithful Rust port of the `dep3changelog`
Perl script from the Debian `devscripts` package: it updates the
`DEP3` patch headers inside `debian/patches/` series files.

## What it does

`dep3changelog patch [patch...] [options] [-- [dch options]]` edits
DEP3 patch headers — description, author, forward metadata — inside
patch files and the series index.

Supported surface:

- **DEP3 header parsing** — unanchored field regexes and Perl
  truthiness semantics replicated from the reference script.
- **Getopt::Long CLI** — bundling, `--opt=value`, unique-prefix
  abbreviation, and permutation quirks preserved.
- **Patch selection** — positional patch arguments; `--` terminates
  options and forwards the remainder to `dch`.
- **dch delegation** — `system('dch', ...)` semantics replicated via
  subprocess execution with inherited stdio.
- **Diagnostics** — byte-identical stdout/stderr and exit codes vs
  devscripts 2.23.7, including usage/version banners.

## Build & test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## See Also

- [SigmaOS-diff2patches](https://github.com/AaryanSinghChauhan09/SigmaOS-diff2patches) —
  sibling devscripts patch-archive tool
- [SigmaOS-dpkg-genbuilddeps](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-genbuilddeps) —
  sibling devscripts build-deps wrapper
- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet
  connector and registry

## Debian-Track Readiness (Debian/Mint-style stability)

DEP3 changelog updates are a Debian-packaging workflow tool: output stays
compatible with `dpkg-parsechangelog` and `dch` conventions so the
Debian track (`SigmaOS-pkgs-deb`) can consume it for point-release notes:

- [ ] DEP3 changelog updates stay compatible with `dpkg-parsechangelog` and `dch` conventions.
- [ ] Document whether it runs inside `sbuild`/`pbuilder` chroots or only on the maintainer host; add a packaging-parity note if packaged as a `.deb`.

## Maintenance & R&D (Debian-like stability)

- Track Debian `devscripts`/`dep3changelog` stable releases and backport safe header-parsing semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every DEP3 header field and CLI flag vs. the devscripts reference, with byte-identical stdout/stderr/exit-code fidelity notes.
- Regression watch: run differential tests against the reference devscripts implementation on every Debian point release in CI; record results in `wiki/Regression-matrix.md`.
- Research: reproducible patch-header output for deterministic `.deb` source packages across rebuilds.
