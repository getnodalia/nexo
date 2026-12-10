<div align="center">
  <a href="https://getnodalia.com">
    <img src="https://raw.githubusercontent.com/getnodalia/nodalia-web/main/assets/brand/nodalia-wordmark-badge.svg" width="150" alt="Nodalia">
  </a>
  <br><br>
  <img src="assets/icons/hicolor/512x512/apps/dev.danielmiguelt.Nexo.png" width="192" alt="Nexo">
  <h1>Nexo</h1>
  <p><strong>The life-cycle management application of the Nodalia engineering suite.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/status-early%20stage-orange" alt="Early stage">
    <img src="https://img.shields.io/badge/Rust-native-dea584?logo=rust&logoColor=black" alt="Native Rust">
    <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-2ea44f" alt="MIT OR Apache-2.0">
  </p>

  <p>
    <a href="#overview">Overview</a> ·
    <a href="#screenshots">Screenshots</a> ·
    <a href="#what-it-does">What it does</a> ·
    <a href="#download">Download</a> ·
    <a href="#build-and-run">Build</a> ·
    <a href="#command-line">Command line</a> ·
    <a href="#project-status">Status</a> ·
    <a href="#the-nodalia-suite">Suite</a> ·
    <a href="#license">License</a>
  </p>
</div>

<p align="center">
  <img src="docs/images/nexo-items-light.png" width="100%" alt="Nexo in the light theme with the sample electric scooter open: the views on the left, the list of items in the middle, the properties on the right and the checks of the project at the bottom">
</p>

---

## Overview

**Nexo** is the life-cycle management application of [Nodalia](https://getnodalia.com):
requirements, traceability, configuration and bills of materials, verification matrices, risk
tables, baselines and engineering changes, in one project file. It is a native app written in Rust
with engines of its own, with no account and no cloud, and it wears Nodalia Design: rounded
islands, the suite's line icons in Nexo's olive, and the suite's own window controls on Linux.

A Nexo project is a set of items (requirements, parts, verifications, risks and files made in
Forja, Torno, Vortia, Circuito or Ábaco) joined by typed links. Nexo answers the questions an
engineering review asks: what satisfies this requirement, what verifies it, what is affected if
this part changes, what the product weighs and costs, and whether it is ready to release.

> [!IMPORTANT]
> **Nexo is at an early stage.** It records and checks the evidence you give it; it does not
> open or change the files of the other apps (it keeps their path and checksum), and nothing here
> is certified or fit for safety-critical use. Keep a copy of projects that matter.

## Screenshots

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/nexo-items-dark-es.png" alt="The properties of a requirement in the dark theme, with the interface in Spanish" width="100%"><p align="center"><sub><b>Dark theme, in Spanish.</b> English and Spanish, light and dark.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/nexo-matrix-dark-es.png" alt="The verification matrix: each requirement with its method, what satisfies it, what verifies it and its status" width="100%"><p align="center"><sub><b>The verification matrix.</b> Each requirement, what satisfies it and what verifies it.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/nexo-bom-dark-es.png" alt="The bill of materials of the scooter with mass and cost per line and the unknowns marked with a question mark" width="100%"><p align="center"><sub><b>The bill of materials.</b> Unknown mass or cost is marked, never counted as zero.</sub></p></td>
<td width="50%" valign="top"></td>
</tr>
</table>

## What it does

- **Items and links.** Requirements, parts, verifications, risks and linked files, joined by
  *derives from*, *satisfies*, *verifies*, *mitigates*, *contains* (with a quantity) and
  *references*. The editor refuses a link that makes no sense, or one that makes an item depend on
  itself.
- **Life cycle.** Draft, in review, released, obsolete. Releasing is blocked, with the reasons
  listed, until an item is complete.
- **Controlled change.** Capture a baseline of the reviewed design. A released item that changes
  later without an approved engineering change is flagged against it.
- **Verification matrix and coverage.** Which requirements are satisfied, verified, failed,
  waiting for a result or not verified at all.
- **Traceability and impact.** Follow a chain upstream (where it comes from) and downstream (what
  depends on it).
- **Bill of materials.** Roll up mass and cost through the assemblies; what is unknown is counted
  and shown, never turned into zero.
- **Risk table.** Severity, occurrence and detection give the risk priority number; the highest
  come first, and a high one with no action or mitigation is flagged.
- **Files from the other apps.** A path and a SHA-256 checksum; Nexo tells you when one is missing
  or has changed.
- **Release gate.** One answer to "is this project ready to release", with the findings behind it.
- **Everything else.** Unlimited undo, tabs for several projects, a command palette, CSV export of
  the tables, drag and drop of `.nexo` files, English and Spanish, light and dark.

The `.nexo` file is plain JSON, written atomically, with capped sizes and validated identifiers.

## Download

Nexo has not been released yet; the first release will put packages for Linux, macOS and Windows
on the [releases page](https://github.com/getnodalia/nexo/releases) and in the
[Nodalia Launcher](https://getnodalia.com/launcher). Until then, build it from source.

## Build and run

You need a recent stable Rust toolchain. On Linux, the app also needs `libxkbcommon-x11-0` and
`libegl1` at run time.

```bash
git clone https://github.com/getnodalia/nexo.git
cd nexo
cargo run --release -p nexo-cli -- new scooter.nexo --sample
cargo run --release -p nexo-app -- scooter.nexo
```

The gate that CI runs:

```bash
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked
```

## Command line

`nexo` runs the same engines without the interface, for scripts and CI: `check`, `gate`,
`coverage`, `trace`, `bom`, `fmea`, `diff`, `artifacts` and `list` read a project; `new`, `add`,
`link`, `state`, `change`, `change-state`, `baseline` and `target` change one. `evidence add` records an
output of a calculation trace (the contract Ábaco writes) as the result of a verification and
judges it against the requirement's target; `evidence check` reports results whose file changed. Tables come as text, CSV or
JSON, and `check` and `gate` set the exit code.

```console
$ nexo new scooter.nexo --sample
$ nexo gate scooter.nexo
$ nexo trace scooter.nexo REQ-001
$ nexo bom scooter.nexo PRT-001 --csv
```

## Project status

| Area | State |
|---|---|
| Model, checks, matrix, traceability, bill of materials, risk table, gate, baselines | Working, covered by tests |
| Command line | Working |
| Desktop app (items, matrix, traceability, bill of materials, risks, changes, baselines, files) | Working, checked by hand on Linux |
| Linked files | Path and checksum only; Nexo does not read their contents |
| Interface languages | English and Spanish |
| App icon | Placeholder, drawn in code; a portrait icon is pending |
| Nodalia interface | Done: Nodalia theme and icons, rounded islands, main menu, Nodalia window controls on Linux |
| Installable packages | Not yet; see [`NODALIA_MIGRATION.md`](NODALIA_MIGRATION.md) |

What does not exist yet is in [`ROADMAP.md`](ROADMAP.md).

## The Nodalia suite

Nexo is one of the applications of [Nodalia](https://getnodalia.com), an independent software
project developed in public by [Daniel Miguel Tejedor](https://danielmigueltejedor.com). It belongs
to the Engineering suite, with Forja, Torno, Vortia, Circuito, Ábaco and Código.

Contributing and agent rules are in [`AGENTS.md`](AGENTS.md); security is in
[`SECURITY.md`](SECURITY.md).

## License

`MIT OR Apache-2.0`. See [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE).
