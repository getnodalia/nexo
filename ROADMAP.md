# Roadmap

What runs today is in the README. This is what does not exist yet, in the order it is likely to
land. Nothing here is a promise of a date.

## Now (0.1)

Items, typed links, life cycle, engineering changes, baselines, the checks, the verification
matrix, traceability and impact, bills of materials with honest unknowns, the risk table, the
release gate, checksums of linked files, CSV export, the CLI and the egui app in English and
Spanish.

## Next

- **Opening the linked files' own data.** Today a file is a path and a checksum. Reading the
  parameters of a Circuito netlist, a Torno part's mass or a Forja drawing's title block, through
  each app's engine crate, would let a bill of materials fill its mass and cost itself.
- **Requirement import and export.** ReqIF and CSV round trips, so requirements written elsewhere
  can come in and leave.
- **Verification evidence, the rest.** Landed from the command line: a requirement can set a
  measurable target and a verification records runs taken from a calculation trace
  (`nexo evidence add --trace`), judged without converting units, with the tool's own cautions
  and a stale check on the result file. Still missing: reading Torno, Vortia and Forja results
  (they do not write traces yet), showing runs in the window, and evidence for non-numeric
  results (documents, inspections).
- **Change workflow.** Reviewers and sign-off on an engineering change, kept in the file.
- **Reports.** A printable traceability and verification report (PDF) from the same tables.
- **Packaging and release.** Linux, macOS and Windows packages and the automatic release
  (`NODALIA_MIGRATION.md`), the portrait icon, the website page and a Launcher entry.

## Not planned

- Anything that opens, edits or runs the files of the other apps. Nexo links to them.
- Certification claims. Nexo helps keep the evidence together; it certifies nothing.
- A server or an account.
