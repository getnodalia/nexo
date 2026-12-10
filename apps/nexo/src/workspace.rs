// SPDX-License-Identifier: MIT OR Apache-2.0
//! The open projects and what the person selected in them, with their undo history and the
//! analyses computed from them. No drawing here: it is all testable without a display.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexo_analysis::{
    baseline, bom::Bom, check::check, coverage::coverage, coverage::Coverage, finding::Finding,
    fmea::fmea, fmea::Row as RiskRow, gate::Gate, trace::Trace,
};
use nexo_core::{Error, Id, Kind, LinkKind, Project, State};

/// How many snapshots the undo history keeps.
pub const MAX_HISTORY: usize = 60;
/// Edits to the same field within this many seconds are one undo step.
const COALESCE_SECONDS: f64 = 1.5;

/// What the centre of the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Items,
    Matrix,
    Trace,
    Bom,
    Fmea,
    Changes,
    Baselines,
    Artifacts,
}

impl View {
    pub const ALL: [View; 8] = [
        View::Items,
        View::Matrix,
        View::Trace,
        View::Bom,
        View::Fmea,
        View::Changes,
        View::Baselines,
        View::Artifacts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            View::Items => "Items",
            View::Matrix => "Matrix",
            View::Trace => "Traceability",
            View::Bom => "Bill of materials",
            View::Fmea => "Risks",
            View::Changes => "Changes",
            View::Baselines => "Baselines",
            View::Artifacts => "Files",
        }
    }
}

/// What the checks panel shows.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub findings: Vec<Finding>,
    pub gate_ready: bool,
    pub coverage: Coverage,
    pub risks: Vec<RiskRow>,
}

impl Analysis {
    pub fn of(project: &Project) -> Analysis {
        let findings = check(project);
        let gate = nexo_analysis::gate::gate(project);
        Analysis {
            gate_ready: gate.ready,
            findings,
            coverage: coverage(project),
            risks: fmea(project),
        }
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        use nexo_analysis::Severity::*;
        let n = |s| self.findings.iter().filter(|f| f.severity == s).count();
        (n(Error), n(Warning), n(Info))
    }
}

/// An open project.
pub struct Open {
    pub id: u64,
    pub project: Arc<Project>,
    pub path: Option<PathBuf>,
    /// Bumped by every change; analyses carry the revision they were made for.
    pub rev: u64,
    saved_rev: u64,
    undo: Vec<Arc<Project>>,
    redo: Vec<Arc<Project>>,
    last_edit: Option<(String, f64)>,
    pub view: View,
    pub selection: Option<String>,
    /// The text typed in the items list's filter.
    pub filter: String,
    pub kind_filter: Option<Kind>,
    pub analysis: Analysis,
    pub analysis_rev: Option<u64>,
    pub analysing: bool,
    /// The finding highlighted in the checks panel.
    pub finding: Option<usize>,
    /// The root of the bill of materials and the subject of the trace.
    pub bom_root: Option<String>,
    pub trace_subject: Option<String>,
    /// The baseline the Baselines view compares with (the latest when `None`).
    pub baseline_pick: Option<String>,
    /// The engineering change picked in the Changes view.
    pub change: Option<String>,
    /// The check of the linked files: the revision it was made for and what it found.
    pub artifacts: Option<(u64, Vec<nexo_analysis::artifacts::Report>)>,
    /// The check of the linked files is running on a thread.
    pub checking_files: bool,
    cache: Cache,
}

#[derive(Default)]
struct Cache {
    bom: Option<(u64, String, Option<Bom>)>,
    trace: Option<(u64, String, Option<Trace>)>,
    diff: Option<(u64, String, Option<baseline::Comparison>)>,
    list: Option<ListKey>,
}

/// The items the list showed for a revision, filter and kind.
type ListKey = (u64, String, Option<Kind>, Arc<Vec<usize>>);

impl Open {
    pub fn new(id: u64, project: Project, path: Option<PathBuf>) -> Open {
        Open {
            id,
            project: Arc::new(project),
            path,
            rev: 0,
            saved_rev: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            view: View::Items,
            selection: None,
            filter: String::new(),
            kind_filter: None,
            analysis: Analysis::default(),
            analysis_rev: None,
            analysing: false,
            finding: None,
            bom_root: None,
            trace_subject: None,
            baseline_pick: None,
            change: None,
            artifacts: None,
            checking_files: false,
            cache: Cache::default(),
        }
    }

    pub fn name(&self) -> String {
        match &self.path {
            Some(p) => file_name(p),
            None if self.project.name.trim().is_empty() => "Untitled".to_owned(),
            None => self.project.name.clone(),
        }
    }

    /// Changes the file does not have.
    pub fn dirty(&self) -> bool {
        self.rev != self.saved_rev
    }

    pub fn mark_saved(&mut self, rev: u64, path: PathBuf) {
        if rev == self.rev {
            self.saved_rev = rev;
        }
        self.path = Some(path);
    }

    /// Put a project read again from its file in place of this one: nothing is left to undo and
    /// nothing is unsaved.
    pub fn replace(&mut self, project: Project) {
        self.project = Arc::new(project);
        self.rev += 1;
        self.saved_rev = self.rev;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.artifacts = None;
        self.baseline_pick = None;
        self.bom_root = None;
        self.trace_subject = None;
        self.change = None;
        if self
            .selection
            .as_deref()
            .is_some_and(|s| self.project.item(s).is_none())
        {
            self.selection = None;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Change the project. `key` names what is being edited and `now` is the time in seconds:
    /// consecutive edits with the same key within a moment are one undo step, so typing a title
    /// is not forty steps. Pass an empty key for a change that always stands alone. A change that
    /// fails leaves the project as it was.
    pub fn edit<T>(
        &mut self,
        key: &str,
        now: f64,
        change: impl FnOnce(&mut Project) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let before = Arc::clone(&self.project);
        let mut next = (*before).clone();
        let out = change(&mut next)?;
        if next == *before {
            return Ok(out);
        }
        let join = !key.is_empty()
            && self
                .last_edit
                .as_ref()
                .is_some_and(|(k, at)| k == key && now - at < COALESCE_SECONDS)
            && !self.undo.is_empty();
        if !join {
            self.undo.push(before);
            if self.undo.len() > MAX_HISTORY {
                self.undo.remove(0);
            }
        }
        self.last_edit = (!key.is_empty()).then(|| (key.to_owned(), now));
        self.redo.clear();
        self.project = Arc::new(next);
        self.rev += 1;
        Ok(out)
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo
            .push(std::mem::replace(&mut self.project, previous));
        self.after_history();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.project, next));
        self.after_history();
        true
    }

    fn after_history(&mut self) {
        self.rev += 1;
        self.last_edit = None;
        if self
            .selection
            .as_deref()
            .is_some_and(|s| self.project.item(s).is_none())
        {
            self.selection = None;
        }
    }

    // --- Selection ---------------------------------------------------------------------------

    pub fn select(&mut self, id: Option<String>) {
        self.selection = id.filter(|i| self.project.item(i).is_some());
    }

    pub fn selected(&self) -> Option<&nexo_core::Item> {
        self.selection.as_deref().and_then(|s| self.project.item(s))
    }

    /// The items the list shows: the filter text matches the identifier, the title and the tags.
    pub fn visible_items(&self) -> Vec<&nexo_core::Item> {
        let needle = self.filter.trim().to_lowercase();
        self.project
            .items
            .iter()
            .filter(|i| self.kind_filter.is_none_or(|k| i.kind() == k))
            .filter(|i| {
                needle.is_empty()
                    || i.id.as_str().to_lowercase().contains(&needle)
                    || i.title.to_lowercase().contains(&needle)
                    || i.tags.iter().any(|t| t.to_lowercase().contains(&needle))
            })
            .collect()
    }

    /// Positions in the project's item list of the items the list shows, found again only when
    /// the project, the filter or the kind changed.
    pub fn visible_indices(&mut self) -> Arc<Vec<usize>> {
        if let Some((rev, text, kind, list)) = &self.cache.list {
            if *rev == self.rev && *text == self.filter && *kind == self.kind_filter {
                return Arc::clone(list);
            }
        }
        let needle = self.filter.trim().to_lowercase();
        let list: Vec<usize> = self
            .project
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| self.kind_filter.is_none_or(|k| i.kind() == k))
            .filter(|(_, i)| {
                needle.is_empty()
                    || i.id.as_str().to_lowercase().contains(&needle)
                    || i.title.to_lowercase().contains(&needle)
                    || i.tags.iter().any(|t| t.to_lowercase().contains(&needle))
            })
            .map(|(n, _)| n)
            .collect();
        let list = Arc::new(list);
        self.cache.list = Some((
            self.rev,
            self.filter.clone(),
            self.kind_filter,
            Arc::clone(&list),
        ));
        list
    }

    // --- Operations the commands and the inspector use ---------------------------------------

    /// Add an item of `kind`, select it, and return its identifier.
    pub fn add(&mut self, kind: Kind, title: &str, now: f64) -> Result<String, Error> {
        let id = self.edit("", now, |p| p.add_item(kind, title))?;
        self.selection = Some(id.as_str().to_owned());
        Ok(id.as_str().to_owned())
    }

    /// Delete the selected item and the links that touch it.
    pub fn delete_selected(&mut self, now: f64) -> Result<Option<String>, Error> {
        let Some(id) = self.selection.clone() else {
            return Ok(None);
        };
        self.edit("", now, |p| p.remove_item(&id).map(|_| ()))?;
        self.selection = None;
        Ok(Some(id))
    }

    /// Move the selected item to `to`.
    pub fn move_selected(&mut self, to: State, now: f64) -> Result<(), Error> {
        let Some(id) = self.selection.clone() else {
            return Ok(());
        };
        self.edit("", now, |p| p.transition(&id, to))
    }

    pub fn link(&mut self, from: &str, kind: LinkKind, to: &str, now: f64) -> Result<(), Error> {
        let (a, b) = (Id::parse(from)?, Id::parse(to)?);
        self.edit("", now, |p| p.add_link(nexo_core::Link::new(a, b, kind)))
    }

    pub fn unlink(&mut self, from: &str, kind: LinkKind, to: &str, now: f64) -> Result<(), Error> {
        self.edit("", now, |p| {
            p.remove_link(from, to, kind);
            Ok(())
        })
    }

    // --- Cached analyses ---------------------------------------------------------------------

    /// The bill of materials of the chosen root: the first assembly when none was chosen.
    pub fn bom(&mut self) -> Option<&Bom> {
        let root = self
            .bom_root
            .clone()
            .or_else(|| nexo_analysis::bom::roots(&self.project).into_iter().next())?;
        let fresh = matches!(&self.cache.bom, Some((rev, r, _)) if *rev == self.rev && *r == root);
        if !fresh {
            let bom = nexo_analysis::bom::bom(&self.project, &root).ok();
            self.cache.bom = Some((self.rev, root, bom));
        }
        self.cache.bom.as_ref().and_then(|(_, _, b)| b.as_ref())
    }

    pub fn trace(&mut self) -> Option<&Trace> {
        let subject = self
            .trace_subject
            .clone()
            .or_else(|| self.selection.clone())?;
        let fresh =
            matches!(&self.cache.trace, Some((rev, s, _)) if *rev == self.rev && *s == subject);
        if !fresh {
            let t = nexo_analysis::trace::trace(&self.project, &subject).ok();
            self.cache.trace = Some((self.rev, subject, t));
        }
        self.cache.trace.as_ref().and_then(|(_, _, t)| t.as_ref())
    }

    /// The comparison with the picked baseline, or the latest.
    pub fn diff(&mut self) -> Option<&baseline::Comparison> {
        let name = self
            .baseline_pick
            .clone()
            .or_else(|| self.project.baselines.last().map(|b| b.name.clone()))?;
        let fresh = matches!(&self.cache.diff, Some((rev, n, _)) if *rev == self.rev && *n == name);
        if !fresh {
            let d = baseline::compare(&self.project, &name).ok();
            self.cache.diff = Some((self.rev, name, d));
        }
        self.cache.diff.as_ref().and_then(|(_, _, d)| d.as_ref())
    }

    pub fn gate(&self) -> Gate {
        nexo_analysis::gate::gate(&self.project)
    }

    /// The next (`forward`) or previous finding with a subject, wrapping around.
    pub fn step_finding(&mut self, forward: bool) -> Option<String> {
        let n = self.analysis.findings.len();
        if n == 0 {
            return None;
        }
        let start = self.finding;
        for k in 1..=n {
            let i = match (start, forward) {
                (None, true) => k - 1,
                (None, false) => n - k,
                (Some(s), true) => (s + k) % n,
                (Some(s), false) => (s + n - (k % n)) % n,
            };
            if let Some(subject) = self
                .analysis
                .findings
                .get(i)
                .and_then(|f| f.subject())
                .filter(|s| self.project.item(s).is_some())
            {
                self.finding = Some(i);
                return Some(subject.to_owned());
            }
        }
        None
    }
}

/// The open projects.
#[derive(Default)]
pub struct Workspace {
    docs: Vec<Open>,
    active: usize,
    next_id: u64,
}

impl Workspace {
    pub fn docs(&self) -> &[Open] {
        &self.docs
    }

    pub fn docs_mut(&mut self) -> &mut [Open] {
        &mut self.docs
    }

    pub fn active(&self) -> Option<&Open> {
        self.docs.get(self.active)
    }

    pub fn active_mut(&mut self) -> Option<&mut Open> {
        self.docs.get_mut(self.active)
    }

    pub fn active_index(&self) -> Option<usize> {
        (!self.docs.is_empty()).then(|| self.active.min(self.docs.len() - 1))
    }

    pub fn open(&mut self, project: Project, path: Option<PathBuf>) -> u64 {
        // The same file opened twice shows the tab it already has.
        if let Some(p) = &path {
            if let Some(i) = self.docs.iter().position(|d| d.path.as_ref() == Some(p)) {
                self.active = i;
                return self.docs.get(i).map_or(0, |d| d.id);
            }
        }
        self.next_id += 1;
        let id = self.next_id;
        self.docs.push(Open::new(id, project, path));
        self.active = self.docs.len() - 1;
        id
    }

    pub fn activate(&mut self, index: usize) {
        if index < self.docs.len() {
            self.active = index;
        }
    }

    pub fn step(&mut self, forward: bool) {
        let n = self.docs.len();
        if n > 1 {
            self.active = if forward {
                (self.active + 1) % n
            } else {
                (self.active + n - 1) % n
            };
        }
    }

    pub fn close(&mut self, index: usize) {
        if index < self.docs.len() {
            self.docs.remove(index);
            if self.active > index || self.active >= self.docs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }
}

/// What went wrong, in the person's language and in words they can act on.
pub fn describe(error: &Error) -> String {
    use crate::i18n::{tr, trf};
    match error {
        Error::BadId(id) => trf(
            "“{}” is not a valid identifier: use letters, digits, - _ or .",
            &[id],
        ),
        Error::Duplicate(id) => trf("{} already exists.", &[id]),
        Error::NoItem(id) => trf("There is no item {}.", &[id]),
        Error::NoChange(id) => trf("There is no change {}.", &[id]),
        Error::NoBaseline(name) => trf("There is no baseline {}.", &[name]),
        Error::LinkNotAllowed { kind, from, to } => trf(
            "A “{}” link cannot go from a {} to a {}.",
            &[
                &tr(kind.label()).to_lowercase(),
                &tr(from.label()).to_lowercase(),
                &tr(to.label()).to_lowercase(),
            ],
        ),
        Error::SelfLink(id) => trf("{} cannot be linked to itself.", &[id]),
        Error::DuplicateLink { from, to } => {
            trf("{} is already linked to {} that way.", &[from, to])
        }
        Error::Cycle(id) => trf("That link would make {} depend on itself.", &[id]),
        Error::BadQuantity(q) => trf("A quantity must be above zero, not {}.", &[&q.to_string()]),
        Error::Transition { item, from, to } => trf(
            "{} cannot go from {} to {}.",
            &[
                item,
                &tr(from.label()).to_lowercase(),
                &tr(to.label()).to_lowercase(),
            ],
        ),
        Error::Blocked { item, blockers } => {
            let why: Vec<&str> = blockers.iter().map(|b| tr(b.label())).collect();
            trf("{} cannot be released yet: {}.", &[item, &why.join("; ")])
        }
        Error::TooMany { what, max } => trf(
            "The project is over the limit of {} ({}).",
            &[what, &max.to_string()],
        ),
        Error::TooBig { size, max } => trf(
            "The file is {} bytes, over the limit of {}.",
            &[&size.to_string(), &max.to_string()],
        ),
        Error::NotNexo => tr("This is not a Nexo file.").to_owned(),
        Error::Newer(v) => trf(
            "This file was saved by a newer Nexo (format {}). Update Nexo to open it.",
            &[&v.to_string()],
        ),
        Error::Parse(why) => trf("The file is not valid: {}", &[why]),
        Error::WrongKind { item, expected } => {
            trf("{} is not a {}.", &[item, tr(expected.label())])
        }
        Error::Io(why) => why.clone(),
    }
}

/// Today's date as `YYYY-MM-DD` (UTC), for baselines.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil(i64::try_from(secs / 86_400).unwrap_or(0))
}

/// The civil date of a day count since 1970-01-01 (Howard Hinnant's algorithm).
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// The file's name without its folder.
pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Open {
        Open::new(1, nexo_analysis::sample::sample(), None)
    }

    #[test]
    fn an_edit_is_undone_and_redone_and_marks_the_project_changed() {
        let mut o = open();
        assert!(!o.dirty());
        let id = o.add(Kind::Requirement, "New", 0.0).unwrap();
        assert!(o.dirty() && o.project.item(&id).is_some());
        assert!(o.undo());
        assert!(o.project.item(&id).is_none());
        assert!(
            o.selection.is_none(),
            "the selection followed the item away"
        );
        assert!(o.redo());
        assert!(o.project.item(&id).is_some());
        assert!(
            o.can_undo() && !o.can_redo(),
            "after redo only undo is left"
        );
    }

    #[test]
    fn typing_in_one_field_is_one_undo_step_and_another_field_starts_a_new_one() {
        let mut o = open();
        let t = |p: &mut Project, text: &str| {
            if let Some(i) = p.item_mut("REQ-001") {
                i.title = text.to_owned();
            }
            Ok(())
        };
        o.edit("REQ-001/title", 0.0, |p| t(p, "R")).unwrap();
        o.edit("REQ-001/title", 0.3, |p| t(p, "Ra")).unwrap();
        o.edit("REQ-001/title", 0.6, |p| t(p, "Ran")).unwrap();
        o.edit("REQ-001/title", 5.0, |p| t(p, "Range")).unwrap();
        assert!(o.undo());
        assert_eq!(
            o.project.item("REQ-001").map(|i| i.title.as_str()),
            Some("Ran")
        );
        assert!(o.undo());
        assert_eq!(
            o.project.item("REQ-001").map(|i| i.title.as_str()),
            Some("Range")
        );
    }

    #[test]
    fn a_failed_change_changes_nothing_and_a_no_op_is_not_a_step() {
        let mut o = open();
        let rev = o.rev;
        assert!(o
            .edit("", 0.0, |p| p.transition("REQ-001", State::Draft))
            .is_err());
        assert!(o.edit("", 0.0, |_| Ok(())).is_ok());
        assert_eq!(o.rev, rev);
        assert!(!o.can_undo());
    }

    #[test]
    fn history_is_capped() {
        let mut o = open();
        for i in 0..(MAX_HISTORY + 20) {
            o.add(Kind::Risk, &format!("r{i}"), i as f64).unwrap();
        }
        assert_eq!(o.undo.len(), MAX_HISTORY);
    }

    #[test]
    fn deleting_and_linking_go_through_the_model_rules() {
        let mut o = open();
        o.select(Some("PRT-007".into()));
        assert_eq!(o.delete_selected(0.0).unwrap().as_deref(), Some("PRT-007"));
        assert!(o.project.links.iter().all(|l| l.to.as_str() != "PRT-007"));
        assert!(
            o.link("REQ-001", LinkKind::Satisfies, "PRT-001", 1.0)
                .is_err(),
            "a requirement cannot satisfy a part"
        );
        assert!(o
            .link("PRT-001", LinkKind::Satisfies, "REQ-005", 1.0)
            .is_ok());
        assert!(o
            .unlink("PRT-001", LinkKind::Satisfies, "REQ-005", 2.0)
            .is_ok());
    }

    #[test]
    fn the_filter_matches_ids_titles_and_tags_and_the_kind() {
        let mut o = open();
        o.filter = "brak".into();
        let ids: Vec<_> = o
            .visible_items()
            .iter()
            .map(|i| i.id.as_str().to_owned())
            .collect();
        assert!(ids.contains(&"REQ-005".to_owned()) && ids.contains(&"RSK-003".to_owned()));
        o.kind_filter = Some(Kind::Risk);
        assert_eq!(o.visible_items().len(), 1);
        o.filter = "prt-00".into();
        o.kind_filter = None;
        assert!(o.visible_items().len() >= 8);
    }

    #[test]
    fn stepping_through_findings_wraps_and_selects_a_subject() {
        let mut o = open();
        o.analysis = Analysis::of(&o.project);
        assert!(!o.analysis.findings.is_empty());
        let first = o.step_finding(true);
        assert!(first.is_some());
        let n = o.analysis.findings.len();
        for _ in 0..n {
            assert!(o.step_finding(true).is_some());
        }
        assert!(o.step_finding(false).is_some());
    }

    #[test]
    fn cached_analyses_follow_the_revision() {
        let mut o = open();
        assert!(o.bom().is_some_and(|b| b.root == "PRT-001"));
        let before = o.bom().map(|b| b.lines.len());
        o.add(Kind::Part, "Extra", 0.0).unwrap();
        o.edit("", 1.0, |p| {
            p.add_link(nexo_core::Link::new(
                Id::parse("PRT-001").unwrap(),
                Id::parse("PRT-009").unwrap(),
                LinkKind::Contains,
            ))
        })
        .unwrap();
        assert_eq!(o.bom().map(|b| b.lines.len()), before.map(|n| n + 1));
        assert!(o.diff().is_some(), "the sample has a baseline");
        o.selection = Some("REQ-001".into());
        assert!(o.trace().is_some());
    }

    #[test]
    fn dates_are_civil_dates() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(19_723), "2024-01-01");
        assert_eq!(civil(11_016), "2000-02-29");
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn every_error_is_described_without_panicking() {
        use nexo_core::{Blocker, Kind, LinkKind};
        let errors = [
            Error::BadId("a b".into()),
            Error::Duplicate("REQ-1".into()),
            Error::NoItem("X".into()),
            Error::NoChange("ECO-1".into()),
            Error::NoBaseline("B".into()),
            Error::LinkNotAllowed {
                kind: LinkKind::Satisfies,
                from: Kind::Requirement,
                to: Kind::Part,
            },
            Error::SelfLink("A".into()),
            Error::DuplicateLink {
                from: "A".into(),
                to: "B".into(),
            },
            Error::Cycle("A".into()),
            Error::BadQuantity(-1.0),
            Error::Transition {
                item: "A".into(),
                from: State::Draft,
                to: State::Obsolete,
            },
            Error::Blocked {
                item: "A".into(),
                blockers: vec![Blocker::NoTitle],
            },
            Error::TooMany {
                what: "items",
                max: 3,
            },
            Error::TooBig { size: 5, max: 3 },
            Error::NotNexo,
            Error::Newer(9),
            Error::Parse("x".into()),
            Error::Io("disk".into()),
        ];
        for e in &errors {
            assert!(!describe(e).is_empty());
        }
    }

    #[test]
    fn the_workspace_keeps_one_tab_per_file_and_closes_sensibly() {
        let mut ws = Workspace::default();
        let p = PathBuf::from("/tmp/a.nexo");
        let a = ws.open(Project::new("a"), Some(p.clone()));
        let b = ws.open(Project::new("b"), None);
        assert_ne!(a, b);
        assert_eq!(ws.open(Project::new("a again"), Some(p)), a);
        assert_eq!(ws.active_index(), Some(0));
        ws.step(true);
        assert_eq!(ws.active_index(), Some(1));
        ws.close(1);
        assert_eq!(ws.docs().len(), 1);
        assert_eq!(ws.active_index(), Some(0));
        ws.close(0);
        assert_eq!(ws.active_index(), None);
        assert_eq!(file_name(Path::new("/x/y/z.nexo")), "z.nexo");
    }
}
