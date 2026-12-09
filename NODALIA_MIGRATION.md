# Nodalia migration: Nexo

Category: new app, built for Nodalia from the start (no upstream, no inherited code).
Status: first version on a pull request, 2026-12-09.

## Current state

See `README.md` for what runs. CI calls Foundation's `rust-gate`, `git-sources` and `agents-check`
workflows, pinned by commit, plus the release-notes check. The version is `0.1.0-dev`: nothing
has been released.

`nodalia-theme` is pinned to a commit of nodalia-design on the egui 0.37 line that carries the Nexo
accent, like the other engineering apps; it moves to egui 0.38 together with them.

## Desired state

Engineering suite look through `nodalia_theme::engineering`, shared with Forja, Torno, Vortia,
Circuito and Ábaco; release workflows (`release-auto`, `release-linux`, `release-macos` with a DMG
window in Nexo's colour, `release-windows`) through Foundation's `release-tag` and
`release-publish`, named `nexo-<version>-<os>-<arch>` for the Nodalia Launcher; the portrait app
icon; website page getnodalia.com/nexo; a Launcher catalog entry; the interface in the 29 core
languages.

## Pending

- **Icon.** The icon is a placeholder drawn in code (`packaging/placeholder-icon.py`). A portrait of
  a historical figure is proposed to Daniel before it is applied.
- **Packaging and release workflows.** Not written yet.
- **Languages.** English and Spanish only.
- **Sample content.** The sample project's text is in English whatever the interface language.

## Inherited dependencies still pending

None.
