//! A kept run's record drawn as a document (C-259), driven through the window as a person drives
//! it, over the real executables: a test run live through comissionador's (its instance portal's,
//! its plant the bench's), its record signed, then drawn as PDF where the save dialog says; the PDF
//! read back with poppler's tools (`pdftotext`, `pdfinfo`, `pdffonts`, on the development machine).
//! And the record's reader held to comissionador's own over the same reports: what one refuses the
//! other refuses, in the same words.
//!
//! The executables must be built in the same build folder as Oficina's: `cargo build -p
//! veredas-comissionador -p veredas-portal -p veredas-maquinar --bins` (under the engine lock).
#![cfg(target_os = "linux")]

mod common;
mod plant;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use common::{Shell, X};
use plant::{Plant, WRITES, beside, test_of};
use sha2::Digest;

const PANE: &str = "oficina/runsPane";

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

/// Scroll the pane to the item named `name`, as a person does before pressing in it.
fn reveal(shell: &Shell, name: &str) {
    assert_eq!(shell.invoke(PANE, "reveal", &[X::Str(name.into())]), X::Bool(true), "{name}");
    std::thread::sleep(Duration::from_millis(100));
}

fn phase(shell: &Shell, expected: &str, within: Duration) {
    shell.wait_until(PANE, "phase", within, |p| p == expected, expected);
}

/// What a poppler tool prints for `pdf`.
fn poppler(tool: &str, args: &[&str], pdf: &Path) -> String {
    let out = Command::new(tool).args(args).arg(pdf).args(if tool == "pdftotext" { &["-"][..] } else { &[][..] }).output().unwrap_or_else(|e| panic!("{tool} (poppler-utils): {e}"));
    assert!(out.status.success(), "{tool}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// Draw the record shown at `url` through the dialog: Draw pressed, the dialog's answer given as a
/// person's; the status once the drawing has ended.
fn draw(shell: &Shell, url: &str) -> String {
    reveal(shell, "drawRecord");
    shell.click(&item("drawRecord"));
    shell.wait_for(PANE, "drawAsking", "true");
    shell.invoke(PANE, "chooseDrawing", &[X::Str(url.into())]);
    shell.wait_until(&item("drawStatus"), "text", Duration::from_secs(60), |s| s.starts_with("drawn in ") || s.starts_with("not drawn: "), "the drawing's end")
}

/// A text with its blanks and line ends taken out: a cell's words wrap where its column ends.
fn flat(text: &str) -> String {
    text.split_whitespace().collect()
}

/// The drawn document's page count from the pane's status (`drawn in <path>: <n> page(s)`), as
/// many as the system's fonts take, held to what `pdfinfo` reads in the file.
fn pages(status: &str, pdf: &Path) -> u32 {
    let n: u32 = status
        .strip_prefix(&format!("drawn in {}: ", pdf.display()))
        .and_then(|n| n.strip_suffix(" pages").or_else(|| n.strip_suffix(" page").filter(|n| *n == "1")))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{status}"));
    let info = poppler("pdfinfo", &[], pdf);
    assert!(info.contains(&format!("Pages:           {n}\n")), "{info}");
    n
}

/// Run the test named `name` (picked in the list by its place there) to its end: confirmed first
/// when it writes. Its record's folder.
fn run(shell: &Shell, name: &str, confirm: bool) -> String {
    let tests: Vec<String> = serde_json::from_str(&shell.property(PANE, "testsJson")).expect("the tests");
    let index = tests.iter().position(|t| t == name).unwrap_or_else(|| panic!("{name} in {tests:?}")).to_string();
    shell.set_property(&item("testPick"), "currentIndex", &index);
    shell.wait_for(&item("testPick"), "currentText", name);
    reveal(shell, "checkRun");
    shell.click(&item("checkRun"));
    phase(shell, if confirm { "confirm" } else { "ready" }, Duration::from_secs(30));
    let button = if confirm { "confirmRun" } else { "startRun" };
    reveal(shell, button);
    shell.click(&item(button));
    phase(shell, "ended", Duration::from_secs(90));
    let kept = shell.property(&item("runKept"), "text");
    kept.strip_prefix("kept in ").unwrap_or_else(|| panic!("{kept}")).to_string()
}

#[test]
fn a_kept_run_s_record_is_drawn_as_pdf_where_the_person_says() {
    let t = Plant::new();
    // A writing test that waits for the bench's answer (its speed set 100 ms after the write), so
    // its window holds rows of its table: a write, a wait, a criterion, a value and the rows.
    let slow = format!("  step w write plc_main.run := 1\n  step hold wait plc_main.speed > 1.9 timeout 5s\n{}", &WRITES[WRITES.find("  step c").expect("its check")..]);
    std::fs::write(t.dir.path().join("slow.test"), test_of("W", &slow)).expect("the waiting test");
    let shell = t.start();
    shell.wait_for(&item("runStatus"), "text", "7 test file(s)");
    let version = env!("CARGO_PKG_VERSION");

    let folder = run(&shell, "slow.test", true);
    assert_eq!(folder, "runs/w/0001");
    shell.wait_for(&item("recordStanding"), "text", "unsigned");
    assert!(!shell.visible(&item("drawStatus")), "nothing drawn yet");
    // Drawn where the dialog offers: the documents' folder (none in this home: the home itself)
    // and the test's id with the run's number.
    reveal(&shell, "drawRecord");
    shell.click(&item("drawRecord"));
    shell.wait_for(PANE, "drawAsking", "true");
    let offered = t.home.path().join("W-0001.pdf");
    assert_eq!(shell.property(PANE, "drawOffered"), format!("file://{}", offered.display()));
    shell.invoke(PANE, "acceptDrawing", &[]);
    let status = shell.wait_until(&item("drawStatus"), "text", Duration::from_secs(60), |s| s.starts_with("drawn in ") || s.starts_with("not drawn: "), "drawn");
    let n = pages(&status, &offered);
    // The PDF: A4, its title and maker, every font in it, PDF/A-1b by its own metadata.
    let info = poppler("pdfinfo", &[], &offered);
    assert!(info.contains("Title:           Acceptance report: W, run 1\n"), "{info}");
    assert!(info.contains(&format!("Creator:         Oficina {version}\n")), "{info}");
    assert!(info.contains("(A4)"), "{info}");
    let meta = poppler("pdfinfo", &["-meta"], &offered);
    // PDF/A-1b's identification, as attributes (Qt's way) or as elements.
    let says = |key: &str, value: &str| meta.contains(&format!("pdfaid:{key}=\"{value}\"")) || meta.contains(&format!("<pdfaid:{key}>{value}</pdfaid:{key}>"));
    assert!(says("part", "1") && says("conformance", "B"), "{meta}");
    let fonts = poppler("pdffonts", &[], &offered);
    let rows: Vec<&str> = fonts.lines().skip(2).collect();
    assert!(!rows.is_empty() && rows.iter().all(|r| r.split_whitespace().rev().nth(4) == Some("yes")), "every font embedded: {fonts}");
    // What it says, read back from its pages: the record as its folder holds it.
    let text = poppler("pdftotext", &["-raw"], &offered);
    let all = flat(&text);
    let dir = t.dir.path().join(&folder);
    let bytes = std::fs::read(dir.join("report.toml")).expect("the report");
    let sha = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let r = veredas_oficina::record::parse(&String::from_utf8(bytes).expect("UTF-8")).expect("the report");
    let mut said: Vec<String> = [
        "W · run 1",
        "passed · unsigned",
        "Acceptance report",
        "W: W",
        "Standing unsigned",
        "To sign anyone, once: the first signature signs it",
        "Mode live",
        "Session the press hall",
        "Record runs/w/0001/report.toml",
        "No signature.",
        "Step Attempt Write Sent Answer Done",
        "w 1 plc_main.run := 1 yes Good yes",
        "plc_main.level = 0.9 value",
        "The test that ran",
        "step w write plc_main.run := 1",
        "step hold wait plc_main.speed > 1.9 timeout 5s",
        &format!("Drawn from runs/w/0001/report.toml by Oficina {version}"),
        &format!("Its SHA-256 {sha}"),
        &format!("Verdict {}", r.run.verdict),
        &format!("Window {} to {}, on the plant's clock", r.run.from, r.run.to),
        &format!("page {n} of {n}"),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for s in &r.steps {
        said.push(format!("{} {} {} {} {} {}", s.step, s.attempt, s.outcome.as_deref().unwrap_or("stopped inside"), s.from, s.to, s.detail));
    }
    for c in &r.criteria {
        said.push(format!("{} {} {} {} {}", c.step, c.attempt, c.text, c.measured.join(" "), c.result));
    }
    // Its evidence: each table's head and every row its file holds (fewer than the 500 drawn).
    assert!(!r.evidence.is_empty());
    for e in &r.evidence {
        let csv = std::fs::read_to_string(dir.join(&e.file)).expect("the evidence");
        assert!(e.rows > 0 && e.rows < 500, "{e:?}");
        said.push(format!("{} {} {}", e.table, e.file, e.rows));
        said.extend(csv.lines().map(|l| l.replace(',', " ")));
    }
    for s in &said {
        assert!(all.contains(&flat(s)), "{s:?} not in:\n{text}");
    }
    assert!(!text.contains('\u{fb01}'), "no ligature: a word comes back as written");

    // The test naming its signers, run with no confirmation; signed as the tester by a name
    // holding markup, drawn as its characters; drawn where the person names another file.
    let folder = run(&shell, "none.test", false);
    assert_eq!(folder, "runs/n/0001");
    assert!(!shell.visible(&item("drawStatus")), "what was drawn of the record before is no longer said");
    shell.wait_for(&item("recordStanding"), "text", "awaiting tester, witness");
    reveal(&shell, "record");
    shell.set_property(&item("signName"), "text", "Zé <b>Ninguém</b> & Co");
    shell.click(&item("signRecord"));
    shell.wait_for(&item("recordStanding"), "text", "awaiting witness");
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder for the document");
    let pdf = out.path().join("the record of N.pdf");
    let status = draw(&shell, &format!("file://{}", pdf.display()));
    let n = pages(&status, &pdf);
    assert!(!std::fs::read_dir(out.path()).expect("the folder").any(|e| e.expect("an entry").path() != pdf), "the document alone, no file left beside it");
    let text = poppler("pdftotext", &["-raw"], &pdf);
    let all = flat(&text);
    for s in [
        "N · run 1",
        "passed · awaiting witness",
        "Standing awaiting witness",
        "To sign tester, witness",
        "tester Zé <b>Ninguém</b> & Co",
        "Awaiting: witness.",
        "No gated write was made.",
        "No criterion was judged.",
        &format!("page {n} of {n}"),
    ] {
        assert!(all.contains(&flat(s)), "{s:?} not in:\n{text}");
    }
    // Each heading on the page of what follows it, and each text on one page alone.
    for page in 1..=n {
        let p = poppler("pdftotext", &["-raw", "-f", &page.to_string(), "-l", &page.to_string()], &pdf);
        let body: Vec<&str> = p.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("Drawn from ")).collect();
        let last = body.last().copied().unwrap_or_default();
        assert!(!["Signatures", "The tester's note", "Steps", "Criteria", "Values reported", "Gated writes", "Evidence", "The test that ran", "test.test"].contains(&last), "page {page} ends on a heading: {p}");
    }
    let raw = poppler("pdftotext", &["-raw"], &pdf);
    assert_eq!(raw.matches("test.test").count(), 1, "the test's own heading once: {raw}");

    // Signed by the witness: what was drawn of the record before its signature is no longer said.
    shell.wait_until(&item("drawStatus"), "text", Duration::from_secs(5), |t| t.starts_with("drawn in "), "drawn");
    reveal(&shell, "record");
    shell.set_property(&item("signRole"), "currentIndex", "1");
    shell.set_property(&item("signName"), "text", "Rui");
    shell.click(&item("signRecord"));
    shell.wait_for(&item("recordStanding"), "text", "signed");
    shell.wait_for(&item("drawStatus"), "text", "");

    // Not drawn: a folder that does not exist, an address that is no file, a record whose evidence
    // has changed since it was kept; the document drawn before left as it was.
    let before = std::fs::read(&pdf).expect("the document");
    let missing = out.path().join("no such folder/x.pdf");
    let said = draw(&shell, &format!("file://{}", missing.display()));
    assert!(said.starts_with(&format!("not drawn: {} cannot be written: ", missing.display())), "{said}");
    shell.invoke(PANE, "drawAt", &[X::Str("http://example.invalid/x.pdf".into())]);
    shell.wait_for(&item("drawStatus"), "text", "not drawn: http://example.invalid/x.pdf is no file of this machine");
    let evidence = t.dir.path().join(&folder).join("evidence/plc_main.csv");
    let mut csv = std::fs::read_to_string(&evidence).expect("the evidence");
    let rows = csv.lines().count() - 1;
    let cells = csv.lines().next().expect("its header").split(',').count();
    csv += &(vec!["1"; cells].join(",") + "\n");
    std::fs::write(&evidence, csv).expect("a row added");
    assert_eq!(draw(&shell, &format!("file://{}", pdf.display())), format!("not drawn: evidence/plc_main.csv: {} rows, where its report says {rows}", rows + 1));
    assert_eq!(std::fs::read(&pdf).expect("the document"), before, "the document drawn before, untouched");
    // Another test checked: what was drawn of the record before is no longer said.
    shell.set_property(&item("testPick"), "currentIndex", "1");
    shell.wait_for(&item("testPick"), "currentText", "gone.test");
    reveal(&shell, "checkRun");
    shell.click(&item("checkRun"));
    shell.wait_for(&item("drawStatus"), "text", "");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// Each word of a text, and how many times it stands there.
fn words(text: &str) -> std::collections::HashMap<String, usize> {
    let mut out = std::collections::HashMap::new();
    for w in text.split_whitespace() {
        *out.entry(w.to_string()).or_insert(0) += 1;
    }
    out
}

/// Draw the record shown at `pdf` through the pane's own call (no dialog), and its status.
fn draw_to(shell: &Shell, pdf: &Path) -> String {
    shell.invoke(PANE, "drawAt", &[X::Str(format!("file://{}", pdf.display()))]);
    let mine = format!("drawn in {}: ", pdf.display());
    shell.wait_until(&item("drawStatus"), "text", Duration::from_secs(60), |s| s.starts_with(&mine) || s.starts_with("not drawn: "), "the drawing's end")
}

/// Each page's text, in the order the page draws it.
fn page_texts(pdf: &Path, pages: u32) -> Vec<String> {
    (1..=pages).map(|p| poppler("pdftotext", &["-raw", "-f", &p.to_string(), "-l", &p.to_string()], pdf)).collect()
}

/// Every word's box on every page (`pdftotext -bbox`): its top and bottom, in points.
fn boxes(pdf: &Path) -> Vec<Vec<(String, f64, f64)>> {
    let html = poppler("pdftotext", &["-bbox"], pdf);
    let mut pages = Vec::new();
    for page in html.split("<page ").skip(1) {
        let mut out = Vec::new();
        for w in page.split("<word ").skip(1) {
            let attr = |k: &str| -> f64 { w.split(&format!("{k}=\"")).nth(1).and_then(|r| r.split('"').next()).and_then(|v| v.parse().ok()).expect(k) };
            let text = w.split('>').nth(1).and_then(|r| r.split('<').next()).unwrap_or_default().to_string();
            out.push((text, attr("yMin"), attr("yMax")));
        }
        pages.push(out);
    }
    pages
}

/// What a page that holds the record's text shows: its head and foot whole, the body between
/// them, and the body ending on no heading and no table's head.
fn holds_its_band(pdf: &Path, pages: u32, head: &[String], foot: &str) {
    let ends = [
        "Signatures",
        "The tester's note",
        "Steps",
        "Criteria",
        "Values reported",
        "Gated writes",
        "Evidence",
        "The test that ran",
        "test.test",
        "Step Attempt Outcome From To Detail",
        "Step Attempt Criterion Measured Result",
        "Step Attempt Reported Kind",
        "Step Attempt Write Sent Answer Done",
        "Table File Rows",
        "Role Name At",
    ];
    for (i, text) in page_texts(pdf, pages).iter().enumerate() {
        let all = flat(text);
        for h in head {
            assert!(all.contains(&flat(h)), "page {}: the head {h:?} not whole in:\n{text}", i + 1);
        }
        let number = format!("page {} of {pages}", i + 1);
        assert!(all.contains(&flat(foot)) && all.contains(&flat(&number)), "page {}: the foot not whole in:\n{text}", i + 1);
        // The body: the text after the head and before the foot.
        let after_head = head.iter().fold(all.clone(), |t, h| t.replacen(&flat(h), "", 1));
        let body = after_head.split(&flat("Drawn from")).next().unwrap_or_default().to_string();
        assert!(!body.is_empty(), "page {} holds no text of the record:\n{text}", i + 1);
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let foot_at = lines.iter().position(|l| l.starts_with("Drawn from")).unwrap_or_else(|| panic!("page {}: no foot:\n{text}", i + 1));
        let last = flat(lines[..foot_at].last().copied().unwrap_or_default());
        assert!(!ends.iter().any(|e| flat(e) == last), "page {} ends on {last:?}:\n{text}", i + 1);
    }
    // Every word inside the band its page gives the record's text: below the head's last word
    // and above the foot's first, so none is drawn where the head or the foot hides it.
    let foot_words = words(&format!("{foot} page of"));
    for (i, page) in boxes(pdf).iter().enumerate() {
        let (heads, rest): (Vec<_>, Vec<_>) = page.iter().partition(|(_, top, _)| *top < 60.0);
        let head_bottom = heads.iter().map(|(_, _, b)| *b).fold(0.0, f64::max);
        let foot_top = rest.iter().filter(|(w, top, _)| *top > 760.0 && (foot_words.contains_key(w) || w.parse::<u32>().is_ok())).map(|(_, t, _)| *t).fold(f64::MAX, f64::min);
        for (w, top, bottom) in &rest {
            let in_foot = *top >= foot_top - 0.5;
            assert!(*top > head_bottom && (in_foot || *bottom < foot_top), "page {}: {w:?} at {top}..{bottom}, the head ending at {head_bottom} and the foot beginning at {foot_top}", i + 1);
        }
    }
}

#[test]
fn a_record_s_pages_hold_each_text_once_within_their_band_its_head_and_foot_whole() {
    let t = Plant::new();
    let slow = format!("  step w write plc_main.run := 1\n  step hold wait plc_main.speed > 1.9 timeout 5s\n{}", &WRITES[WRITES.find("  step c").expect("its check")..]);
    std::fs::write(t.dir.path().join("slow.test"), test_of("W", &slow)).expect("the waiting test");
    // A test's id as long as comissionador takes (64 characters): the head and the foot whole.
    let id = "ACCEPTANCE-CONVEYOR-WEST-DESTINATION-ROUTING-CHECK-REVISION-12-A";
    assert_eq!(id.len(), 64);
    std::fs::write(t.dir.path().join("zid.test"), test_of(id, "  step r report plc_main.level\n")).expect("a test of a long id");
    let shell = t.start();
    shell.wait_for(&item("runStatus"), "text", "8 test file(s)");
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder for the documents");
    let version = env!("CARGO_PKG_VERSION");

    let folder = run(&shell, "zid.test", false);
    assert_eq!(folder, format!("runs/{}/0001", id.to_ascii_lowercase()));
    let pdf = out.path().join("id.pdf");
    let status = draw_to(&shell, &pdf);
    let n = pages(&status, &pdf);
    holds_its_band(&pdf, n, &[format!("{id} · run 1"), "passed · unsigned".to_string()], &format!("Drawn from {folder}/report.toml by Oficina {version}"));

    // The writing test's record, its note lengthened line by line so that each heading, each
    // table's end and the note's own lines fall at every height of a page in turn.
    let folder = run(&shell, "slow.test", true);
    let report = t.dir.path().join(&folder).join("report.toml");
    let kept = std::fs::read_to_string(&report).expect("the report");
    assert!(kept.contains("\nnote = \"\"\n"), "{kept}");
    let head = ["W · run 1".to_string(), "passed · unsigned".to_string()];
    let foot = format!("Drawn from {folder}/report.toml by Oficina {version}");
    for lines in 0..=70usize {
        // Each line long enough to wrap, each word of it once in the record.
        let note: Vec<String> = (1..=lines).map(|l| (1..=24).map(|w| format!("n{l:03}w{w:02}")).collect::<Vec<_>>().join(" ")).collect();
        std::fs::write(&report, kept.replacen("\nnote = \"\"\n", &format!("\nnote = {}\n", serde_json::to_string(&note.join("\n")).expect("a TOML string")), 1)).expect("the note");
        let pdf = out.path().join(format!("note-{lines}.pdf"));
        let status = draw_to(&shell, &pdf);
        let n = pages(&status, &pdf);
        holds_its_band(&pdf, n, &head, &foot);
        let all = words(&poppler("pdftotext", &["-raw"], &pdf));
        for heading in ["Signatures", "Steps", "Criteria", "Evidence"] {
            assert_eq!(all.get(heading), Some(&1), "{lines} lines: {heading}");
        }
        for l in &note {
            for w in l.split(' ') {
                assert_eq!(all.get(w), Some(&1), "{lines} lines: {w}");
            }
        }
        for s in ["w", "hold", "c", "r"] {
            assert!(all.contains_key(s), "{lines} lines: the step {s}");
        }
    }

    // Evidence of 600 rows of 15 columns: its first 500 drawn, each cell once, within the drawing's
    // deadline (Qt's own document laid a table out again for each cell: minutes at this size).
    let csv = t.dir.path().join(&folder).join("evidence/plc_main.csv");
    let columns: Vec<String> = ["time", "arrival", "source", "key", "seq"].iter().map(|s| s.to_string()).chain((1..=10).map(|c| format!("c{c:02}"))).collect();
    let mut text = columns.join(",") + "\n";
    for r in 1..=600 {
        text += &((0..15).map(|c| format!("r{r:04}c{c:02}")).collect::<Vec<_>>().join(",") + "\n");
    }
    std::fs::write(&csv, text).expect("the evidence");
    let kept_rows = kept.split("\nrows = ").nth(1).and_then(|r| r.split('\n').next()).expect("the evidence's rows").to_string();
    std::fs::write(&report, kept.replacen(&format!("\nrows = {kept_rows}\n"), "\nrows = 600\n", 1)).expect("the report");
    let pdf = out.path().join("evidence.pdf");
    let status = draw_to(&shell, &pdf);
    let n = pages(&status, &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    let text = poppler("pdftotext", &["-raw"], &pdf);
    let all = words(&text);
    for r in 1..=600 {
        for c in 0..15 {
            let cell = format!("r{r:04}c{c:02}");
            assert_eq!(all.get(&cell).copied(), if r <= 500 { Some(1) } else { None }, "{cell}");
        }
    }
    assert!(flat(&text).contains(&flat("The first 500 of its 600 rows; every one is in evidence/plc_main.csv.")), "{text}");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// The reference's worked example (`docs/report-schema.md`).
fn reference() -> String {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/report-schema.md")).expect("the reference");
    let section = doc.split("## The worked example").nth(1).expect("its section");
    section.split("```toml\n").nth(1).and_then(|b| b.split("\n```").next()).expect("its TOML block").to_string() + "\n"
}

#[test]
fn the_record_s_reader_refuses_what_comissionador_s_own_refuses_in_its_words() {
    let exe = beside("veredas-comissionador");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let base = reference();
    // Each change to the reference (one edit, or two): some read by both, the rest refused by both.
    let signature = "[[signature]]\nrole = \"tester\"\nname = \"A. Tester\"\nat = \"2026-11-22 14:10:42.000\"\n";
    let changes: &[&[(&str, &str)]] = &[
        &[("", "")],
        &[(signature, ""), ("note = ", "signature = []\nnote = ")],
        &[(signature, ""), ("note = ", "signature = [{ role = \"witness\", name = \"W\", at = \"2026-11-22 14:10:42.000\" }]\nnote = ")],
        &[("table = \"status\"\nfile = \"evidence/status.csv\"", "table = \"nul\"\nfile = \"evidence/table.2.csv\"")],
        &[("decided_at = \"summary\"\n", "")],
        &[("outcome = \"pass\"\ndetail = \"3 reported\"", "detail = \"3 reported\"")],
        &[("note = \"Destination 4 held full throughout; rerouting as specified.\"\n", "")],
        &[("file = \"test.test\"\n", "file = \"test.test\"\nsign = [\"witness\", \"tester\"]\n")],
        &[("at = \"2026-11-22 14:10:42.000\"", "at = \"2024-02-29 23:59:59.999\"")],
        &[("version = 1", "version = 2")],
        &[("note = ", "extra = 1\nnote = ")],
        &[("file = \"test.test\"", "file = \"test.test\"\nowner = \"x\"")],
        &[("detail = \"3 reported\"", "detail = \"3 reported\"\nextra = true")],
        &[("reason = \"`summary` passed the run\"\n", "")],
        &[("number = 1", "number = 4294967296")],
        &[("number = 1", "number = 0")],
        &[("rows = 31", "rows = -1")],
        &[("sent = true", "sent = \"yes\"")],
        &[("mode = \"live\"", "mode = \"Live\"")],
        &[("verdict = \"passed\"", "verdict = \"pass\"")],
        &[("outcome = \"pass\"", "outcome = \"skipped\"")],
        &[("attempt = 1", "attempt = 0")],
        &[("from = \"2026-11-22 14:02:11.120\"", "from = \"2026-11-22 14:02:11\"")],
        &[("to = \"2026-11-22 14:02:18.311\"", "to = \"2026-02-30 14:02:18.311\"")],
        &[("at = \"2026-11-22 14:10:42.000\"", "at = \"2026-11-22 14:10:60.000\"")],
        &[("at = \"2026-11-22 14:10:42.000\"", "at = \"2026-11-22 24:10:42.000\"")],
        &[("at = \"2026-11-22 14:10:42.000\"", "at = \"2025-02-29 14:10:42.000\"")],
        &[("at = \"2026-11-22 14:10:42.000\"", "at = \"10000-11-22 14:10:42.000\"")],
        &[("file = \"test.test\"", "file = \"t.test\"")],
        &[("file = \"functions/1.fn\"", "file = \"functions/2.fn\"")],
        &[("file = \"evidence/status.csv\"", "file = \"evidence/table.2.csv\"")],
        &[("table = \"status\"", "table = \"OUTCOME\"")],
        &[("table = \"status\"\nfile = \"evidence/status.csv\"", "table = \"nul\"\nfile = \"evidence/nul.csv\"")],
        &[("role = \"tester\"", "role = \"boss\"")],
        &[("name = \"A. Tester\"", "name = \" . \"")],
        &[("file = \"test.test\"\n", "file = \"test.test\"\nsign = [\"tester\", \"tester\"]\n")],
        &[("file = \"test.test\"\n", "file = \"test.test\"\nsign = [\"chief\"]\n")],
        &[("file = \"test.test\"\n", "file = \"test.test\"\nsign = [\"witness\"]\n")],
        &[("[[signature]]\n", "[[signature]]\nrole = \"tester\"\nname = \"B\"\nat = \"2026-11-22 14:11:00.000\"\n\n[[signature]]\n")],
    ];
    let (mut read, mut refused) = (0, 0);
    for (i, edits) in changes.iter().enumerate() {
        let mut text = base.clone();
        for (from, to) in edits.iter() {
            assert!(text.contains(from), "{from}");
            text = text.replacen(from, to, 1);
        }
        let to = format!("{edits:?}");
        let run = dir.path().join(format!("{i}"));
        std::fs::create_dir_all(&run).expect("a run's folder");
        std::fs::write(run.join("report.toml"), &text).expect("the report");
        let out = Command::new(&exe).arg("note").arg(&run).args(["--json", "--", "probe"]).output().expect("comissionador runs");
        let said: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{to}: {e}: {}", String::from_utf8_lossy(&out.stderr)));
        let theirs = said["refused"]["kind"].as_str().filter(|k| *k == "record").map(|_| said["refused"]["reasons"][0].as_str().expect("its reason").to_string());
        let mine = veredas_oficina::record::parse(&text);
        match (&mine, &theirs) {
            (Ok(_), None) => read += 1,
            (Err(m), Some(t)) => {
                refused += 1;
                let path = format!("{}/report.toml: ", run.display());
                let t = t.strip_prefix(&path).unwrap_or_else(|| panic!("{t}"));
                // The stamp: each says it in its own words; every other refusal in the same ones.
                if m.ends_with("this Oficina reads that one alone") {
                    assert!(t.contains("version 2"), "{t}");
                } else {
                    assert_eq!(m, t, "{to}");
                }
            }
            _ => panic!("{to}: Oficina's reader {mine:?}, comissionador's {said}"),
        }
    }
    assert_eq!((read, refused), (9, changes.len() - 9));
}
