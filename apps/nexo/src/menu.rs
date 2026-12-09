// SPDX-License-Identifier: MIT OR Apache-2.0
//! The menus Nexo shows in the desktop's top bar (the Linux global menu), as (label, id) pairs
//! built from the command table. `-` is a separator. Every id is a command id.

use nexo_app::commands::Cmd;
use nexo_app::i18n::tr;

pub type Entry = (&'static str, &'static str);

const SEP: Entry = ("-", "");

fn items(cmds: &[Option<Cmd>]) -> Vec<Entry> {
    cmds.iter()
        .map(|c| match c {
            Some(c) => (c.translated(), c.id()),
            None => SEP,
        })
        .collect()
}

pub fn tree() -> Vec<(&'static str, Vec<Entry>)> {
    use Cmd::*;
    let some = Some;
    vec![
        (
            nexo_app::NAME,
            items(&[
                some(About),
                None,
                some(Preferences),
                some(KeyboardShortcuts),
                some(CheckForUpdates),
                None,
                some(Quit),
            ]),
        ),
        (
            tr("File"),
            items(&[
                some(New),
                some(Open),
                None,
                some(Save),
                some(SaveAs),
                some(ExportCsv),
                some(Reload),
                None,
                some(CloseDocument),
            ]),
        ),
        (
            tr("Edit"),
            items(&[
                some(Undo),
                some(Redo),
                None,
                some(AddRequirement),
                some(AddPart),
                some(AddVerification),
                some(AddRisk),
                some(AddArtifact),
                None,
                some(Delete),
            ]),
        ),
        (
            tr("Life cycle"),
            items(&[
                some(ToReview),
                some(Release),
                some(Reopen),
                some(MakeObsolete),
                None,
                some(NewChange),
                some(CaptureBaseline),
                some(RecordArtifacts),
            ]),
        ),
        (
            tr("View"),
            items(&[
                some(ShowItems),
                some(ShowMatrix),
                some(ShowTrace),
                some(ShowBom),
                some(ShowFmea),
                some(ShowChanges),
                some(ShowBaselines),
                some(ShowArtifacts),
                None,
                some(ToggleNavigator),
                some(ToggleProperties),
                some(ToggleBottomPanel),
            ]),
        ),
        (
            tr("Go"),
            items(&[
                some(Home),
                None,
                some(NextFinding),
                some(PreviousFinding),
                None,
                some(NextDocument),
                some(PreviousDocument),
                None,
                some(CommandSearch),
            ]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_id_is_a_command_and_every_command_is_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for (_, entries) in tree() {
            for (label, id) in entries {
                if label != "-" {
                    assert!(Cmd::from_id(id).is_some(), "{id}");
                    assert!(seen.insert(id), "{id} appears twice");
                }
            }
        }
        for cmd in Cmd::ALL {
            assert!(seen.contains(cmd.id()), "{} is in no menu", cmd.id());
        }
    }
}
