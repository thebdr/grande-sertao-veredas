//! Which component reads each file format of the suite (or, for a suite release's files, the tool
//! that cuts them), so the tree can say whose a file is.
//!
//! Each format belongs to the reader that states it (`docs/*-schema.md`, the plans). This table
//! repeats what those readers say for the tree's labels only: it decides nothing about a file,
//! which is still read and refused by its own reader. A format missing here is shown by its stamp
//! with no component.
//!
//! TOML formats only: comissionador's test and function files open with a stamp too
//! (`veredas-test`, `veredas-functions`, docs/test-schema.md) but are written in a grammar of their
//! own, read by their own reader, and the tree shows them as plain files until their names say
//! what they are.

/// A component of the suite as the tree names it: its ASCII `nome` and the name screens show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    pub nome: &'static str,
    pub display: &'static str,
}

const CORE: Component = Component { nome: "core", display: "Core" };
const PORTAL: Component = Component { nome: "portal", display: "Portal" };
const MAQUINAR: Component = Component { nome: "maquinar", display: "Maquinar" };
const SUPERVISAO: Component = Component { nome: "supervisao", display: "Supervisão" };
const ABACO: Component = Component { nome: "abaco", display: "Ábaco" };
const COMISSIONADOR: Component = Component { nome: "comissionador", display: "Comissionador" };
const ARANHA: Component = Component { nome: "aranha", display: "Aranha" };
/// Suite releases: no component, but the tool that cuts them reads these files
/// (`tools/alforge`, docs/alforge-plan.md), and the tree names it.
const ALFORGE: Component = Component { nome: "alforge", display: "Alforge" };

/// Every TOML format the suite's documents state today, with its reader's component.
pub const FORMATS: &[(&str, Component)] = &[
    ("veredas-project", PORTAL),
    ("veredas-secrets", PORTAL),
    // A shared instance's rendezvous file (C-099, docs/portal-plan.md).
    ("veredas-portal-instance", PORTAL),
    ("veredas-channel", CORE),
    ("veredas-catalog", CORE),
    ("veredas-bench", MAQUINAR),
    ("veredas-controller", MAQUINAR),
    ("veredas-cena", MAQUINAR),
    ("veredas-supervisao", SUPERVISAO),
    ("veredas-binding", SUPERVISAO),
    // A host's rendezvous file (docs/supervisao-plan.md, "A host found, not started twice").
    ("veredas-supervisao-host", SUPERVISAO),
    ("veredas-abaco-oracle-baseline", ABACO),
    // The parts of an `.abaco` file (docs/abaco-file.md).
    ("veredas-abaco", ABACO),
    ("veredas-abaco-sheet", ABACO),
    ("veredas-abaco-references", ABACO),
    ("veredas-abaco-records", ABACO),
    ("veredas-abaco-state", ABACO),
    // The workbook's part (docs/abaco-file.md, its parts' table), which no stamped TOML block of the
    // reference shows yet: marked awaited until one does.
    ("veredas-abaco-workbook", ABACO),
    ("veredas-report", COMISSIONADOR),
    // A scan's record beside its capture (C-146, docs/aranha-plan.md).
    ("veredas-scan", ARANHA),
    ("veredas-release", ALFORGE),
    ("veredas-machine", ALFORGE),
];

/// Formats whose row stands while no TOML text of the suite states them (C-251): one its owner has
/// announced, its row pushed before its first text so that `main` stays green at every push, or one
/// whose last text is to be removed, marked before the text goes and its row removed after. The
/// mark is taken off once the text has landed or the row has gone; a mark left on a format a text
/// states is harmless until then.
pub const AWAITED: &[&str] = &[
    // Stated by Ábaco's reader and its reference's parts' table, and by no stamped TOML text of the
    // suite until the reference gives the part an example block (asked of Ábaco with its next
    // brief, 2026-12-10); a file of that part is shown with its component meanwhile.
    "veredas-abaco-workbook",
];

/// What the table of formats owes the suite's TOML texts (C-251), each a sentence: every format a
/// stamped text of the suite states has its row; a row whose format no text states stands only
/// while the format is marked awaited; a mark names a row. `stated` are the formats the texts
/// state, `table` the formats with a row, `awaited` the marks. Empty when the table is as it owes;
/// else by kind (a text with no row, a row with no text and no mark, a mark with no row), each
/// kind in name order (byte order: every format's name is lowercase ASCII), each failure once.
pub fn unmatched(stated: &[&str], table: &[&str], awaited: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let sorted = |list: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        v.sort();
        v.dedup();
        v
    };
    for f in sorted(stated) {
        if !table.contains(&f.as_str()) {
            out.push(format!("`{f}` is stated by a text of the suite and has no row"));
        }
    }
    for f in sorted(table) {
        if !stated.contains(&f.as_str()) && !awaited.contains(&f.as_str()) {
            out.push(format!("`{f}` has a row, no text of the suite states it, and it is not marked awaited"));
        }
    }
    for f in sorted(awaited) {
        if !table.contains(&f.as_str()) {
            out.push(format!("`{f}` is marked awaited and has no row"));
        }
    }
    out
}

/// The component whose reader states `format`, if the table knows it.
pub fn component_of(format: &str) -> Option<Component> {
    FORMATS.iter().find(|(f, _)| *f == format).map(|(_, c)| *c)
}
