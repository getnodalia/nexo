# Nexo: instructions for agents

Engineering rules for every Nodalia repository: [getnodalia/foundation](https://github.com/getnodalia/foundation)
([engineering](https://github.com/getnodalia/foundation/blob/main/standards/engineering.md),
[CI](https://github.com/getnodalia/foundation/blob/main/standards/ci.md),
[security](https://github.com/getnodalia/foundation/blob/main/standards/security.md),
[dependencies and licences](https://github.com/getnodalia/foundation/blob/main/standards/dependencies.md),
[release](https://github.com/getnodalia/foundation/blob/main/standards/release.md),
[NDL](https://github.com/getnodalia/foundation/blob/main/standards/ndl.md)).

## What this is

Nexo is Nodalia's engineering life-cycle management application: requirements, traceability,
configuration and bills of materials, verification matrices, risk tables (FMEA), baselines and
engineering changes, with links to the files made in Forja, Torno, Vortia, Circuito and Ábaco. It
belongs to the Engineering suite. Written in **Rust only**: the interface is egui/eframe with
`nodalia-theme`, and there is no Electron, Chromium or web view. The product name is **Nexo** in
prose and in the interface; machine names are `nexo`. App ID `dev.danielmiguelt.Nexo`, accent
`#6C8F2A`, licence `MIT OR Apache-2.0`. Nexo is its own app: never describe it as a fork or a
port. `README.md` says what runs today and `ROADMAP.md` what does not exist yet; planned features
are never described as existing.

## Architecture

| Path | Responsibility |
|---|---|
| `crates/nexo-core` | The model: items, typed links, engineering changes, baselines, the life-cycle states, edits that keep the rules, the `.nexo` file (plain JSON, capped and validated). No analysis, no UI |
| `crates/nexo-analysis` | What the model says: the checks, coverage and the verification matrix, traceability and impact, bills of materials, the risk table, the release gate, baseline comparison, checksums of linked files, CSV export, the sample project |
| `apps/nexo-cli` | Headless `nexo` command: `check`, `gate`, `coverage`, `trace`, `bom`, `fmea`, `diff`, `artifacts`, `list`, and the commands that change a project |
| `apps/nexo` | The egui app (`nexo-app`): a library of testable logic (workspace and documents, settings, i18n, commands) and the windows in the binary |

Dependencies point down: engines never use egui, eframe or winit, and no engine blocks on I/O it
was not asked to do. Anything a headless client (the CLI, a script, another Nodalia app) also needs
belongs in an engine crate, not in the app.

## Build and test

```bash
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked   # the CI gate
cargo run -p nexo-cli -- new /tmp/scooter.nexo --sample && cargo run -p nexo-cli -- check /tmp/scooter.nexo   # headless
cargo run -p nexo-app -- /tmp/scooter.nexo                                                                      # the app
```

Linux needs `libxkbcommon-x11-0` and `libegl1` at run time to run the app. Tests need no display,
fonts or network. To look at the UI with no display, run it under `Xvfb` and drive it with
`xdotool`.

## Rules

- **Never crash** (workspace clippy lints deny `unwrap`, `expect`, `panic`, `todo`,
  `unimplemented`, `unreachable`, and `unsafe_code` is forbidden). Project files, CSV fields,
  identifiers and every number from outside are hostile: return errors the person can act on, use
  `get()` and checked arithmetic, cap sizes, depth and iterations (`nexo_core::limits`).
- **Honest numbers.** A bill of materials never turns an unknown mass or cost into zero: it counts
  what is unknown and says so. A check never reports "verified" for what has no result. Nothing
  is called compliant, certified or fit for safety-critical use.
- **Controlled change.** A released item changes only under an approved engineering change;
  otherwise the checks flag it against the baseline. Edits go through `nexo_core::edit`, which
  keeps the rules, never around it.
- **Linked files are never touched.** Nexo records a file's path and checksum; it never opens,
  rewrites or runs what another app made.
- **No wrappers.** The engines are Rust and Nodalia's own.
- **Never block the UI thread** on files, analysis, hashing or export: they run on threads and
  answer through the `Msg` channel.
- **Every user-visible string** goes through `i18n::tr`/`trf` with its Spanish in the sorted table
  `spanish.rs` (tests enforce both, engine labels included). Colours come from `nodalia-theme`
  tokens, never from a literal.
- **Everything is a command.** User-visible behaviour is a `Cmd` in `commands.rs`, reachable from
  the ribbon, the menus, the palette and the shortcuts; every menu id is a command.
- **Assets** get a row in `ATTRIBUTION.md` in the same change. New source files carry
  `// SPDX-License-Identifier: MIT OR Apache-2.0`.
- Commits: conventional commits (`feat:`, `fix:`, `refactor:`, `chore:`, `docs:`).

## NDL

`nodalia-theme` from getnodalia/nodalia-design, pinned by `rev` with the `egui`, `engineering` and
`creator` features. It supplies the palette, islands, ribbon, panels, fields, window controls,
icons and About. Never copy NDL into this repository; a missing component goes to nodalia-design
through its own pull request first. New UI reuses NDL components and the structure the suite
already has: no sidebars or panels invented without a reason. NDL window controls are drawn on
Linux only (unless the person picks the system's own); macOS and Windows keep native controls. A
hamburger menu holds Preferences, Keyboard shortcuts and About; the light/dark choice lives only in
Preferences; on Linux the app menu is exported over D-Bus to the shell's global menu. About has no
Contributors or Models tabs. What is missing is in `NODALIA_MIGRATION.md`.

egui versions must match across `nodalia-theme`, `nodalia-update`, eframe and the foundation
`[patch]`; a mismatch shows up as "multiple versions of egui" compile errors. Keep the pins on the
same egui line as the other engineering apps.

## Release

A pull request that sets `[workspace.package] version` to a release version (no `-dev`) and adds
`docs/release-notes/vX.Y.Z.md` (format in that folder's README, checked by
`scripts/check-release-notes.sh`) releases it when it merges, once the release workflows exist
(see `NODALIA_MIGRATION.md`). Releases that add features bump the minor; fix-only releases the
patch. `main` carries a `-dev` version between releases. Nobody pushes a tag by hand.

## Pull requests

A change is ready when the gate passes, new behaviour has a test that fails without it, UI changes
come with a screenshot taken from the running app, and docs that describe the behaviour are
updated. `main` changes only through pull requests.
