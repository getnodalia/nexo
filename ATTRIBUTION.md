# Attribution

Every asset in this repository, with its author, source and licence. Code is `MIT OR Apache-2.0`
(`LICENSE-MIT`, `LICENSE-APACHE`); third-party Rust crates keep their own licences.

| Path | What | Author | Source | Licence |
|---|---|---|---|---|
| `assets/icons/nexo-1024.png`, `assets/icons/hicolor/*/apps/dev.danielmiguelt.Nexo.png` | Placeholder app icon: a traceability graph (a requirement, what satisfies it and what verifies it) in white on Nexo's olive. It stands in until the portrait icon of a historical figure replaces it | Nodalia | original work, drawn by `packaging/placeholder-icon.py` | `MIT OR Apache-2.0` |
| `assets/app-icon/nexo.ico`, `assets/app-icon/nexo.icns` | The same placeholder as a Windows icon and a macOS icon | Nodalia | made from `assets/icons/nexo-1024.png` | `MIT OR Apache-2.0` |
| `docs/images/nexo-*.png` | README screenshots of the running app on the original sample project | Nodalia contributors | Screenshots taken for this README | `MIT OR Apache-2.0`; no third-party content |

No other asset files are committed. Interface icons, colours and the window controls are drawn by
`nodalia-theme`, from [nodalia-design](https://github.com/getnodalia/nodalia-design) (MIT).
Interface text uses egui's default fonts (Ubuntu Light, Hack, Noto Emoji and emoji-icon-font,
under their own open licences, inside the `epaint` crate).
