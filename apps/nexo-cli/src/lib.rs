// SPDX-License-Identifier: MIT OR Apache-2.0
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
//! The `nexo` command line. Every command reads a `.nexo` file, does one thing and exits with
//! a code a script can use: 0 for success, 1 when the project fails the check asked for, 2 for
//! a wrong command line or a file that cannot be read.

use std::io::Write;
use std::path::{Path, PathBuf};

use nexo_analysis as analysis;
use nexo_core::{ChangeState, Id, Kind, LinkKind, Project, State};

pub const USAGE: &str = "\
nexo: engineering life-cycle management from the command line

usage: nexo <command> <file.nexo> [arguments]

reading
  check <file> [--strict] [--json]   what is wrong or missing (exit 1 on errors; with --strict, on warnings too)
  gate <file> [--json]               whether the project is ready to release (exit 1 if not)
  coverage <file> [--csv|--json]     the verification matrix
  trace <file> <ID> [--json]         what an item depends on and what depends on it
  bom <file> <ID> [--csv|--json]     the bill of materials under a part
  fmea <file> [--csv|--json]         the risk table, highest priority number first
  diff <file> [--baseline NAME] [--json]   what changed since a baseline
  artifacts <file> [--record]        files made in other apps: missing, changed (--record stores their checksums)
  list <file> [kind]                 the items, optionally of one kind

changing
  new <file> [--name NAME] [--sample]
  add <file> <kind> <title>          kinds: requirement part verification risk artifact
  link <file> <FROM> <kind> <TO> [--quantity N]
  state <file> <ID> <draft|in_review|released|obsolete>
  change <file> <title> <reason> <ID>...
  change-state <file> <CHANGE-ID> <proposed|approved|implemented|rejected>
  baseline <file> <name> [--at DATE]
  target <file> <REQ-ID> --quantity NAME (--at-most|--at-least) LIMIT [--unit UNIT]   set the measurable limit (--clear removes it)
  evidence add <file> <VER-ID> --trace trace.json --quantity SYMBOL [--app abaco] [--at DATE] [--apply]
                                     record an output of a calculation trace as evidence; --apply sets the outcome
  evidence list <file> [VER-ID] [--json]   the recorded results and what each says about its target
  evidence check <file> [--json]     results whose file changed or vanished since they were recorded (exit 1)

Files are only written by the commands under \"changing\", atomically.
";

/// Run the command line `args` (without the program name). Output goes to `out`, problems to
/// `err`. Returns the exit code.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match dispatch(args, out) {
        Ok(code) => code,
        Err(Fail::Usage(msg)) => {
            let _ = writeln!(err, "nexo: {msg}\n\n{USAGE}");
            2
        }
        Err(Fail::Other(msg)) => {
            let _ = writeln!(err, "nexo: {msg}");
            2
        }
    }
}

enum Fail {
    Usage(String),
    Other(String),
}

impl<E: std::fmt::Display> From<E> for Fail {
    fn from(e: E) -> Fail {
        Fail::Other(e.to_string())
    }
}

type Done = Result<i32, Fail>;

fn usage<T>(msg: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Usage(msg.into()))
}

/// Arguments split into positionals and flags (`--name value`, `--flag`).
struct Args {
    pos: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(args: &[String], with_value: &[&str]) -> Args {
        let mut pos = Vec::new();
        let mut flags = Vec::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                let value = if with_value.contains(&name) {
                    it.next().cloned()
                } else {
                    None
                };
                flags.push((name.to_owned(), value));
            } else {
                pos.push(a.clone());
            }
        }
        Args { pos, flags }
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }

    fn unknown(&self, known: &[&str]) -> Result<(), Fail> {
        match self
            .flags
            .iter()
            .find(|(n, _)| !known.contains(&n.as_str()))
        {
            Some((n, _)) => usage(format!("unknown option --{n}")),
            None => Ok(()),
        }
    }
}

fn dispatch(args: &[String], out: &mut dyn Write) -> Done {
    let Some((command, rest)) = args.split_first() else {
        return usage("no command given");
    };
    match command.as_str() {
        "help" | "--help" | "-h" => {
            write!(out, "{USAGE}")?;
            Ok(0)
        }
        "--version" | "-V" | "version" => {
            writeln!(out, "nexo {}", env!("CARGO_PKG_VERSION"))?;
            Ok(0)
        }
        "new" => new(rest, out),
        "check" => check(rest, out),
        "gate" => gate(rest, out),
        "coverage" => coverage(rest, out),
        "trace" => trace(rest, out),
        "bom" => bom(rest, out),
        "fmea" => fmea(rest, out),
        "diff" => diff(rest, out),
        "artifacts" => artifacts(rest, out),
        "list" => list(rest, out),
        "add" => add(rest, out),
        "link" => link(rest, out),
        "state" => state(rest, out),
        "change" => change(rest, out),
        "change-state" => change_state(rest, out),
        "baseline" => baseline(rest, out),
        "target" => target(rest, out),
        "evidence" => evidence(rest, out),
        other => usage(format!("unknown command `{other}`")),
    }
}

fn file(a: &Args, at: usize) -> Result<PathBuf, Fail> {
    a.pos
        .get(at)
        .map(PathBuf::from)
        .ok_or_else(|| Fail::Usage("the .nexo file is missing".to_owned()))
}

fn load(path: &Path) -> Result<Project, Fail> {
    Project::read(path).map_err(|e| Fail::Other(format!("{}: {e}", path.display())))
}

fn json(out: &mut dyn Write, value: &impl serde::Serialize) -> Result<(), Fail> {
    writeln!(out, "{}", serde_json::to_string_pretty(value)?)?;
    Ok(())
}

fn finding_lines(out: &mut dyn Write, findings: &[analysis::Finding]) -> Result<(), Fail> {
    for f in findings {
        writeln!(out, "{:7} {}", f.severity.label(), f.text())?;
    }
    Ok(())
}

fn check(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["strict", "json"])?;
    let project = load(&file(&a, 0)?)?;
    let findings = analysis::check::check(&project);
    if a.flag("json") {
        json(out, &findings)?;
    } else {
        finding_lines(out, &findings)?;
        if findings.is_empty() {
            writeln!(out, "No findings.")?;
        }
    }
    let errors = findings
        .iter()
        .any(|f| f.severity == analysis::Severity::Error);
    let warnings = findings
        .iter()
        .any(|f| f.severity == analysis::Severity::Warning);
    Ok(i32::from(errors || (a.flag("strict") && warnings)))
}

fn gate(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["json"])?;
    let g = analysis::gate::gate(&load(&file(&a, 0)?)?);
    if a.flag("json") {
        json(out, &g)?;
    } else {
        writeln!(
            out,
            "{}: {} errors, {} warnings, {} notes; {:.0}% of requirements verified",
            if g.ready { "READY" } else { "NOT READY" },
            g.errors,
            g.warnings,
            g.notes,
            g.summary.verified_percent()
        )?;
        finding_lines(out, &g.findings)?;
    }
    Ok(i32::from(!g.ready))
}

fn coverage(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["csv", "json"])?;
    let cov = analysis::coverage::coverage(&load(&file(&a, 0)?)?);
    if a.flag("csv") {
        write!(out, "{}", analysis::export::matrix_csv(&cov))?;
    } else if a.flag("json") {
        json(out, &cov)?;
    } else {
        for r in &cov.rows {
            writeln!(
                out,
                "{:12} {:13} satisfied by [{}] verified by [{}]  {}",
                r.id,
                r.status.label(),
                r.satisfied_by.join(" "),
                r.verified_by.join(" "),
                r.title
            )?;
        }
        let s = &cov.summary;
        writeln!(
            out,
            "{} requirements: {} satisfied, {} verified, {} failed, {} pending, {} not verified",
            s.requirements, s.satisfied, s.verified, s.failed, s.pending, s.not_verified
        )?;
    }
    Ok(0)
}

fn trace(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["json"])?;
    let project = load(&file(&a, 0)?)?;
    let id = a
        .pos
        .get(1)
        .ok_or_else(|| Fail::Usage("the item identifier is missing".to_owned()))?;
    let t = analysis::trace::trace(&project, id)?;
    if a.flag("json") {
        json(out, &t)?;
    } else {
        writeln!(out, "{} depends on:", t.root)?;
        for r in &t.upstream {
            writeln!(
                out,
                "  {}{} ({})",
                "  ".repeat(r.depth.saturating_sub(1)),
                r.id,
                r.via
            )?;
        }
        writeln!(out, "Depending on {}:", t.root)?;
        for r in &t.downstream {
            writeln!(
                out,
                "  {}{} ({})",
                "  ".repeat(r.depth.saturating_sub(1)),
                r.id,
                r.via
            )?;
        }
    }
    Ok(0)
}

fn bom(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["csv", "json"])?;
    let project = load(&file(&a, 0)?)?;
    let id = a
        .pos
        .get(1)
        .ok_or_else(|| Fail::Usage("the part identifier is missing".to_owned()))?;
    let b = analysis::bom::bom(&project, id)?;
    if a.flag("csv") {
        write!(out, "{}", analysis::export::bom_csv(&b))?;
    } else if a.flag("json") {
        json(out, &b)?;
    } else {
        for l in &b.lines {
            writeln!(
                out,
                "{}{} {} ×{}  {}",
                "  ".repeat(l.depth),
                l.id,
                l.number,
                l.per_parent,
                l.title
            )?;
        }
        writeln!(
            out,
            "mass {:.3} kg ({} unknown), cost {:.2} {} ({} unknown)",
            b.totals.mass_kg,
            b.totals.unknown_mass,
            b.totals.cost,
            project.currency,
            b.totals.unknown_cost
        )?;
        for w in &b.warnings {
            writeln!(out, "warning: {w}")?;
        }
    }
    Ok(0)
}

fn fmea(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["csv", "json"])?;
    let rows = analysis::fmea::fmea(&load(&file(&a, 0)?)?);
    if a.flag("csv") {
        write!(out, "{}", analysis::export::fmea_csv(&rows))?;
    } else if a.flag("json") {
        json(out, &rows)?;
    } else {
        for r in &rows {
            writeln!(
                out,
                "{:8} RPN {:4}{} {}",
                r.id,
                r.rpn,
                r.residual_rpn
                    .map(|n| format!(" -> {n}"))
                    .unwrap_or_default(),
                r.failure_mode
            )?;
        }
    }
    Ok(0)
}

fn diff(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &["baseline"]);
    a.unknown(&["baseline", "json"])?;
    let project = load(&file(&a, 0)?)?;
    let cmp = match a.value("baseline") {
        Some(name) => analysis::baseline::compare(&project, name)?,
        None => analysis::baseline::compare_latest(&project)
            .ok_or_else(|| Fail::Other("the project has no baseline".to_owned()))?,
    };
    if a.flag("json") {
        json(out, &cmp)?;
    } else {
        writeln!(out, "Compared with the baseline {}:", cmp.baseline)?;
        for d in &cmp.items {
            writeln!(
                out,
                "  {:9} {:10} {}{}",
                d.delta.label(),
                d.id,
                d.fields.join(", "),
                if d.is_uncontrolled() {
                    "  <- UNCONTROLLED: released and no approved change"
                } else {
                    ""
                }
            )?;
        }
        for l in &cmp.links {
            writeln!(
                out,
                "  link {} {} {} {}",
                if l.added { "added  " } else { "removed" },
                l.from,
                l.kind,
                l.to
            )?;
        }
        if cmp.is_unchanged() {
            writeln!(out, "  no differences")?;
        }
    }
    let uncontrolled = cmp.uncontrolled().next().is_some();
    Ok(i32::from(uncontrolled))
}

fn artifacts(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["record", "json"])?;
    let path = file(&a, 0)?;
    let mut project = load(&path)?;
    let base = path.parent().unwrap_or(Path::new("."));
    let reports = analysis::artifacts::check_artifacts(&project, base);
    if a.flag("record") {
        for r in &reports {
            if let (Some(hash), Some(item)) = (&r.hash, project.item_mut(&r.id)) {
                if let nexo_core::Data::Artifact(art) = &mut item.data {
                    art.hash = hash.clone();
                }
            }
        }
        project.write(&path)?;
    }
    if a.flag("json") {
        json(out, &reports)?;
    } else {
        for r in &reports {
            writeln!(out, "{:10} {:11} {}", r.id, r.status.label(), r.path)?;
        }
    }
    use analysis::artifacts::Status;
    Ok(i32::from(reports.iter().any(|r| {
        matches!(
            r.status,
            Status::Missing | Status::Changed | Status::Unreadable
        )
    })))
}

fn list(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    let project = load(&file(&a, 0)?)?;
    let only = match a.pos.get(1) {
        Some(k) => Some(
            Kind::from_key(k).ok_or_else(|| Fail::Usage(format!("`{k}` is not a kind of item")))?,
        ),
        None => None,
    };
    for i in project
        .items
        .iter()
        .filter(|i| only.is_none_or(|k| i.kind() == k))
    {
        writeln!(
            out,
            "{:12} {:12} {:10} {}",
            i.id,
            i.kind(),
            i.state,
            i.title
        )?;
    }
    Ok(0)
}

fn new(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &["name"]);
    a.unknown(&["name", "sample"])?;
    let path = file(&a, 0)?;
    if path.exists() {
        return Err(Fail::Other(format!("{} already exists", path.display())));
    }
    let project = if a.flag("sample") {
        analysis::sample::sample()
    } else {
        Project::new(a.value("name").unwrap_or("Untitled project"))
    };
    project.write(&path)?;
    writeln!(out, "Created {}", path.display())?;
    Ok(0)
}

/// Load, change, check the limits and write back: one command, one atomic save.
fn edit(
    a: &Args,
    change: impl FnOnce(&mut Project) -> Result<String, nexo_core::Error>,
    out: &mut dyn Write,
) -> Done {
    let path = file(a, 0)?;
    let mut project = load(&path)?;
    let message = change(&mut project)?;
    project.write(&path)?;
    writeln!(out, "{message}")?;
    Ok(0)
}

fn add(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    let (Some(kind), Some(title)) = (a.pos.get(1), a.pos.get(2)) else {
        return usage("add needs a kind and a title");
    };
    let kind = Kind::from_key(kind)
        .ok_or_else(|| Fail::Usage(format!("`{kind}` is not a kind of item")))?;
    edit(
        &a,
        |p| p.add_item(kind, title).map(|id| format!("Added {id}")),
        out,
    )
}

fn link(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &["quantity"]);
    a.unknown(&["quantity"])?;
    let (Some(from), Some(kind), Some(to)) = (a.pos.get(1), a.pos.get(2), a.pos.get(3)) else {
        return usage("link needs FROM, a kind and TO");
    };
    let kind = LinkKind::from_key(kind)
        .ok_or_else(|| Fail::Usage(format!("`{kind}` is not a kind of link")))?;
    let quantity = match a.value("quantity") {
        Some(q) => Some(
            q.parse::<f64>()
                .map_err(|_| Fail::Usage(format!("`{q}` is not a number")))?,
        ),
        None => None,
    };
    let (from, to) = (Id::parse(from)?, Id::parse(to)?);
    edit(
        &a,
        |p| {
            let mut l = nexo_core::Link::new(from.clone(), to.clone(), kind);
            l.quantity = quantity;
            p.add_link(l).map(|()| format!("{from} {kind} {to}"))
        },
        out,
    )
}

fn state(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    let (Some(id), Some(to)) = (a.pos.get(1), a.pos.get(2)) else {
        return usage("state needs an identifier and a state");
    };
    let to = State::from_key(to).ok_or_else(|| Fail::Usage(format!("`{to}` is not a state")))?;
    edit(
        &a,
        |p| p.transition(id, to).map(|()| format!("{id} is now {to}")),
        out,
    )
}

fn target(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &["quantity", "at-most", "at-least", "unit"]);
    a.unknown(&["quantity", "at-most", "at-least", "unit", "clear"])?;
    let Some(id) = a.pos.get(1) else {
        return usage("target needs a requirement identifier");
    };
    if a.flag("clear") {
        return edit(
            &a,
            |p| {
                p.set_target(id, None)
                    .map(|()| format!("{id} has no target"))
            },
            out,
        );
    }
    let number = |name: &str| -> Result<Option<f64>, Fail> {
        a.value(name)
            .map(|v| {
                v.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| Fail::Usage(format!("`{v}` is not a number")))
            })
            .transpose()
    };
    let (cmp, limit) = match (number("at-most")?, number("at-least")?) {
        (Some(l), None) => (nexo_core::Cmp::AtMost, l),
        (None, Some(l)) => (nexo_core::Cmp::AtLeast, l),
        _ => return usage("give exactly one of --at-most and --at-least"),
    };
    let Some(quantity) = a.value("quantity").map(str::trim).filter(|q| !q.is_empty()) else {
        return usage("target needs --quantity");
    };
    let target = nexo_core::Target {
        quantity: quantity.to_owned(),
        cmp,
        limit,
        unit: a.value("unit").unwrap_or("").trim().to_owned(),
    };
    edit(
        &a,
        |p| {
            p.set_target(id, Some(target)).map(|()| {
                format!(
                    "{id}: {quantity} {} {limit} {}",
                    cmp.label(),
                    a.value("unit").unwrap_or("")
                )
            })
        },
        out,
    )
}

fn evidence(rest: &[String], out: &mut dyn Write) -> Done {
    let Some((sub, rest)) = rest.split_first() else {
        return usage("evidence needs add, list or check");
    };
    match sub.as_str() {
        "add" => evidence_add(rest, out),
        "list" => evidence_list(rest, out),
        "check" => evidence_check(rest, out),
        other => usage(format!("unknown evidence command `{other}`")),
    }
}

fn evidence_add(rest: &[String], out: &mut dyn Write) -> Done {
    let known = ["trace", "quantity", "app", "at", "apply"];
    let a = Args::parse(rest, &["trace", "quantity", "app", "at"]);
    a.unknown(&known)?;
    let path = file(&a, 0)?;
    let Some(ver) = a.pos.get(1) else {
        return usage("evidence add needs a verification identifier");
    };
    let (Some(trace), Some(symbol)) = (a.value("trace"), a.value("quantity")) else {
        return usage("evidence add needs --trace and --quantity");
    };
    let text = std::fs::read_to_string(trace).map_err(|e| Fail::Other(format!("{trace}: {e}")))?;
    let mut ev = analysis::evidence::from_trace(&text, symbol)?;
    ev.at = a.value("at").map_or_else(today, str::to_owned);
    ev.app = match a.value("app") {
        None => nexo_core::App::Abaco,
        Some(k) => nexo_core::App::ALL
            .iter()
            .copied()
            .find(|x| x.key() == k)
            .ok_or_else(|| Fail::Usage(format!("`{k}` is not an app")))?,
    };
    // The trace is stored relative to the project's folder when it lies under it.
    let base = path.parent().unwrap_or(Path::new("."));
    let trace_path = Path::new(trace);
    ev.hash = analysis::artifacts::hash_file(trace_path)
        .map_err(|e| Fail::Other(format!("{trace}: {e}")))?;
    ev.file = trace_path
        .canonicalize()
        .ok()
        .zip(base.canonicalize().ok())
        .and_then(|(t, b)| {
            t.strip_prefix(b)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| trace.to_owned());
    let mut project = load(&path)?;
    project.add_evidence(ver, ev.clone())?;
    let verdicts = analysis::evidence::verdicts(&project);
    let mut said = false;
    let mut conclusive: Option<bool> = None;
    for v in verdicts.iter().filter(|v| &v.verification == ver) {
        writeln!(
            out,
            "{}: {} {} {}{}",
            v.requirement,
            ev.quantity,
            ev.value,
            v.judgement.label(),
            if v.cautioned {
                " (the tool asks to verify it)"
            } else {
                ""
            }
        )?;
        said = true;
        let this = match v.judgement {
            analysis::evidence::Judgement::Meets => Some(true),
            analysis::evidence::Judgement::Violates => Some(false),
            _ => None,
        };
        conclusive = match (conclusive, this) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (_, None) => None,
            (_, Some(true)) => conclusive.or(Some(true)),
        };
    }
    if !said {
        writeln!(
            out,
            "Recorded {} {} {}; no requirement this verification verifies has a target, so nothing was judged.",
            ev.quantity, ev.value, ev.unit
        )?;
    }
    for c in &ev.caveats {
        writeln!(out, "caution: {c}")?;
    }
    if a.flag("apply") {
        match (conclusive, ev.caveats.is_empty()) {
            (Some(ok), true) => {
                if let Some(item) = project.item_mut(ver) {
                    if let nexo_core::Data::Verification(v) = &mut item.data {
                        v.outcome = if ok {
                            nexo_core::Outcome::Pass
                        } else {
                            nexo_core::Outcome::Fail
                        };
                        writeln!(out, "{ver} is now {}", v.outcome.label().to_lowercase())?;
                    }
                }
            }
            (_, false) => writeln!(
                out,
                "The outcome was left alone: the tool asks to verify the result first."
            )?,
            (None, _) => writeln!(
                out,
                "The outcome was left alone: the result cannot be compared with a target."
            )?,
        }
    }
    project.write(&path)?;
    Ok(0)
}

fn evidence_list(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["json"])?;
    let project = load(&file(&a, 0)?)?;
    let only = a.pos.get(1).map(String::as_str);
    let verdicts = analysis::evidence::verdicts(&project);
    if a.flag("json") {
        return json(out, &verdicts).map(|()| 0);
    }
    for item in &project.items {
        let Some(v) = item.verification() else {
            continue;
        };
        if only.is_some_and(|o| o != item.id.as_str()) {
            continue;
        }
        for (n, e) in v.runs.iter().enumerate() {
            let latest = n + 1 == v.runs.len();
            let verdict = verdicts
                .iter()
                .filter(|d| d.verification == item.id.as_str() && latest)
                .map(|d| format!(" -> {} {}", d.requirement, d.judgement.label()))
                .collect::<String>();
            writeln!(
                out,
                "{} #{}: {} = {} {} [{}; {}; {}]{}",
                item.id, n, e.quantity, e.value, e.unit, e.provenance, e.tool, e.at, verdict
            )?;
        }
    }
    Ok(0)
}

fn evidence_check(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    a.unknown(&["json"])?;
    let path = file(&a, 0)?;
    let project = load(&path)?;
    let base = path.parent().unwrap_or(Path::new("."));
    let reports = analysis::evidence::check_files(&project, base);
    let stale = |r: &analysis::evidence::RunReport| {
        r.latest
            && matches!(
                r.freshness,
                analysis::evidence::Freshness::Changed | analysis::evidence::Freshness::Missing
            )
    };
    if a.flag("json") {
        json(out, &reports)?;
    } else {
        for r in reports.iter().filter(|r| stale(r)) {
            writeln!(
                out,
                "{} #{}: {:?} ({})",
                r.verification, r.run, r.freshness, r.file
            )?;
        }
    }
    Ok(i32::from(reports.iter().any(stale)))
}

fn change(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    let (Some(title), Some(reason)) = (a.pos.get(1), a.pos.get(2)) else {
        return usage("change needs a title, a reason and the items it affects");
    };
    let ids = a
        .pos
        .iter()
        .skip(3)
        .map(|s| Id::parse(s))
        .collect::<Result<Vec<_>, _>>()?;
    edit(
        &a,
        |p| {
            p.add_change(title, reason, &ids)
                .map(|id| format!("Added {id}"))
        },
        out,
    )
}

fn change_state(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &[]);
    let (Some(id), Some(to)) = (a.pos.get(1), a.pos.get(2)) else {
        return usage("change-state needs a change and a state");
    };
    let to = ChangeState::from_key(to)
        .ok_or_else(|| Fail::Usage(format!("`{to}` is not a change state")))?;
    edit(
        &a,
        |p| {
            p.set_change_state(id, to)
                .map(|()| format!("{id} is now {}", to.key()))
        },
        out,
    )
}

fn baseline(rest: &[String], out: &mut dyn Write) -> Done {
    let a = Args::parse(rest, &["at"]);
    a.unknown(&["at"])?;
    let Some(name) = a.pos.get(1) else {
        return usage("baseline needs a name");
    };
    let at = a.value("at").map(str::to_owned).unwrap_or_else(today);
    edit(
        &a,
        |p| {
            p.capture_baseline(name, &at)
                .map(|()| format!("Captured the baseline {name} ({at})"))
        },
        out,
    )
}

/// Today's date in UTC as `YYYY-MM-DD`, from the system clock (days since 1970 turned into a
/// civil date, so no date library is needed).
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_args(args: &[&str]) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&args, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexo-cli-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir.join("p.nexo")
    }

    /// Requirement -> result from another tool -> evidence -> judged outcome, and what happens
    /// when the result file changes afterwards.
    #[test]
    fn a_result_from_another_tool_becomes_judged_evidence_and_goes_stale_when_it_changes() {
        use nodalia_trace::{Provenance, Quantity, Step, Trace};
        let f = temp("flow");
        let dir = f.parent().unwrap().to_path_buf();
        let p = f.to_string_lossy().into_owned();
        let trace_path = dir.join("bracket-stress.json");
        let write_trace = |sigma: f64| {
            let mut t = Trace::new("abaco", "0.24.0");
            t.record(
                Step::new("s1", Provenance::Analytic, "Bending stress")
                    .formula("mechanics.beam.bending_stress")
                    .output("sigma", Quantity::new(sigma, "Pa")),
            )
            .unwrap();
            std::fs::write(&trace_path, t.to_json().unwrap()).unwrap();
        };
        let tp = trace_path.to_string_lossy().into_owned();
        assert_eq!(run_args(&["new", &p]).0, 0);
        assert_eq!(run_args(&["add", &p, "requirement", "Bracket stress"]).0, 0);
        assert_eq!(
            run_args(&["add", &p, "verification", "Stress by hand calc"]).0,
            0
        );
        assert_eq!(
            run_args(&["link", &p, "VER-001", "verifies", "REQ-001"]).0,
            0
        );
        // A target needs exactly one direction and a number.
        assert_eq!(
            run_args(&["target", &p, "REQ-001", "--quantity", "sigma"]).0,
            2
        );
        assert_eq!(
            run_args(&[
                "target",
                &p,
                "REQ-001",
                "--quantity",
                "sigma",
                "--at-most",
                "nan"
            ])
            .0,
            2
        );
        let target = [
            "target",
            &p,
            "REQ-001",
            "--quantity",
            "sigma",
            "--at-most",
            "1e8",
            "--unit",
            "Pa",
        ];
        assert_eq!(run_args(&target).0, 0);

        write_trace(1.2e8);
        let add = [
            "evidence",
            "add",
            &p,
            "VER-001",
            "--trace",
            &tp,
            "--quantity",
            "sigma",
            "--apply",
            "--at",
            "2026-12-10",
        ];
        let (code, text, err) = run_args(&add);
        assert_eq!(code, 0, "{err}");
        assert!(text.contains("violates the target"), "{text}");
        assert!(text.contains("VER-001 is now fail"), "{text}");
        assert_eq!(
            run_args(&["check", &p]).0,
            1,
            "a violated target is an error"
        );

        write_trace(8.0e7);
        let (code, text, _) = run_args(&add);
        assert_eq!(code, 0);
        assert!(text.contains("meets the target"), "{text}");
        assert!(text.contains("VER-001 is now pass"), "{text}");
        let (_, text, _) = run_args(&["evidence", "list", &p]);
        assert!(text.contains("sigma = 80000000 Pa"), "{text}");
        assert_eq!(run_args(&["evidence", "check", &p]).0, 0);

        // The analysis is redone with other numbers: the recorded evidence is stale.
        write_trace(9.0e7);
        let (code, text, _) = run_args(&["evidence", "check", &p]);
        assert_eq!(code, 1);
        assert!(text.contains("Changed"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn evidence_without_a_target_is_recorded_but_never_judged_or_applied() {
        use nodalia_trace::{Provenance, Quantity, Step, Trace};
        let f = temp("notarget");
        let dir = f.parent().unwrap().to_path_buf();
        let p = f.to_string_lossy().into_owned();
        let mut t = Trace::new("abaco", "0.24.0");
        t.record(Step::new("s1", Provenance::Analytic, "m").output("m", Quantity::new(2.0, "kg")))
            .unwrap();
        let tp = dir.join("t.json");
        std::fs::write(&tp, t.to_json().unwrap()).unwrap();
        let tp = tp.to_string_lossy().into_owned();
        assert_eq!(run_args(&["new", &p]).0, 0);
        assert_eq!(run_args(&["add", &p, "verification", "v"]).0, 0);
        let (code, text, _) = run_args(&[
            "evidence",
            "add",
            &p,
            "VER-001",
            "--trace",
            &tp,
            "--quantity",
            "m",
            "--apply",
        ]);
        assert_eq!(code, 0);
        assert!(text.contains("nothing was judged"), "{text}");
        assert!(text.contains("left alone"), "{text}");
        let (_, text, _) = run_args(&["evidence", "list", &p, "VER-001"]);
        assert!(text.contains("m = 2 kg"), "{text}");
        assert_eq!(
            run_args(&[
                "evidence",
                "add",
                &p,
                "VER-001",
                "--trace",
                &tp,
                "--quantity",
                "nope"
            ])
            .0,
            2
        );
        assert_eq!(
            run_args(&[
                "evidence",
                "add",
                &p,
                "NOPE-9",
                "--trace",
                &tp,
                "--quantity",
                "m"
            ])
            .0,
            2
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_sample_can_be_created_checked_and_exported() {
        let f = temp("sample");
        let p = f.to_string_lossy().into_owned();
        assert_eq!(run_args(&["new", &p, "--sample"]).0, 0);
        assert_eq!(
            run_args(&["new", &p]).0,
            2,
            "an existing file is not overwritten"
        );
        let (code, text, _) = run_args(&["check", &p]);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("warning"));
        assert_eq!(run_args(&["check", &p, "--strict"]).0, 1);
        assert_eq!(run_args(&["gate", &p]).0, 1);
        let (code, csv, _) = run_args(&["bom", &p, "PRT-001", "--csv"]);
        assert_eq!(code, 0);
        assert!(csv.starts_with("Level,Item,"));
        let (_, json, _) = run_args(&["coverage", &p, "--json"]);
        assert!(json.contains("\"requirements\""));
        assert_eq!(run_args(&["trace", &p, "REQ-001"]).0, 0);
        assert_eq!(run_args(&["fmea", &p]).0, 0);
        assert_eq!(run_args(&["diff", &p]).0, 0);
        let _ = std::fs::remove_dir_all(f.parent().unwrap_or(Path::new(".")));
    }

    #[test]
    fn editing_commands_change_the_file_and_diff_flags_an_uncontrolled_edit() {
        let f = temp("edit");
        let p = f.to_string_lossy().into_owned();
        assert_eq!(run_args(&["new", &p, "--name", "T"]).0, 0);
        assert!(run_args(&["add", &p, "requirement", "Mass"])
            .1
            .contains("REQ-001"));
        assert_eq!(run_args(&["add", &p, "widget", "x"]).0, 2);
        assert_eq!(run_args(&["add", &p, "part", "Frame"]).0, 0);
        assert_eq!(
            run_args(&["link", &p, "PRT-001", "satisfies", "REQ-001"]).0,
            0
        );
        assert_eq!(
            run_args(&["link", &p, "REQ-001", "satisfies", "PRT-001"]).0,
            2,
            "a wrong link is refused"
        );
        assert_eq!(
            run_args(&["state", &p, "REQ-001", "released"]).0,
            2,
            "review comes first"
        );
        assert_eq!(run_args(&["state", &p, "REQ-001", "in_review"]).0, 0);
        assert_eq!(run_args(&["baseline", &p, "b1", "--at", "2026-12-09"]).0, 0);
        let (code, text, _) = run_args(&["list", &p, "requirement"]);
        assert_eq!(code, 0);
        assert!(text.contains("REQ-001"));
        let _ = std::fs::remove_dir_all(f.parent().unwrap_or(Path::new(".")));
    }

    #[test]
    fn a_bad_command_line_or_file_is_an_exit_code_2_with_a_message() {
        assert_eq!(run_args(&[]).0, 2);
        assert_eq!(run_args(&["frobnicate"]).0, 2);
        assert_eq!(run_args(&["check"]).0, 2);
        let (code, _, err) = run_args(&["check", "/nonexistent/x.nexo"]);
        assert_eq!(code, 2);
        assert!(err.contains("x.nexo"));
        assert_eq!(run_args(&["check", "x", "--wat"]).0, 2);
        assert_eq!(run_args(&["--version"]).0, 0);
        assert_eq!(run_args(&["help"]).0, 0);
    }

    #[test]
    fn the_date_is_a_civil_date() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert!(d.starts_with("20"));
    }
}
