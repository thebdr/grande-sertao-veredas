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

use common::{CONTROL, KEY_A, KEY_RETURN, Shell, X};
use plant::{Plant, WRITES, beside, test_of};
use sha2::Digest;

const PANE: &str = "oficina/runsPane";

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

/// Scroll the pane to the item named `name`, as a person does before pressing in it.
fn reveal(shell: &Shell, name: &str) {
    assert_eq!(shell.act(PANE, "reveal", &[X::Str(name.into())]), X::Bool(true), "{name}");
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
    let kept = shell.wait_until(&item("runKept"), "text", Duration::from_secs(10), |t| t.starts_with("kept in "), "the record's folder");
    kept.strip_prefix("kept in ").expect("its words").to_string()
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
    shell.expect_shown(&item("drawStatus"), false, "nothing drawn yet");
    // Drawn where the dialog offers: the documents' folder (none in this home: the home itself)
    // and the test's id with the run's number.
    reveal(&shell, "drawRecord");
    shell.click(&item("drawRecord"));
    shell.wait_for(PANE, "drawAsking", "true");
    let offered = t.home.path().join("W-0001.pdf");
    shell.expect(PANE, "drawOffered", &format!("file://{}", offered.display()), "");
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
    assert_eq!(words(&text).get(&sha), Some(&1), "the SHA-256 whole on one line, in the fixed-width type");

    // The test naming its signers, run with no confirmation; signed as the tester by a name
    // holding markup, drawn as its characters; drawn where the person names another file.
    let folder = run(&shell, "none.test", false);
    assert_eq!(folder, "runs/n/0001");
    shell.expect_shown(&item("drawStatus"), false, "what was drawn of the record before is no longer said");
    shell.wait_for(&item("recordStanding"), "text", "awaiting tester, witness");
    reveal(&shell, "record");
    shell.set_property(&item("signName"), "text", "Zé <b>Ninguém</b> & Co");
    shell.click(&item("signRecord"));
    shell.wait_for(&item("recordStanding"), "text", "awaiting witness");
    // The dialog a tester gets where the system offers none (the offscreen platform here; the
    // tester machine's XFCE, the release staging no platform theme): Qt Quick's own, its file
    // name field holding the name offered, retyped as a person does, Return pressed.
    reveal(&shell, "drawRecord");
    shell.click(&item("drawRecord"));
    shell.wait_for(PANE, "drawAsking", "true");
    let field = "oficina/fileNameTextField";
    shell.wait_for(field, "visible", "true");
    shell.wait_for(field, "text", "N-0001.pdf");
    // The field focused (the dialog's own popup takes no click of the driver's), its name
    // selected whole, typed over, Return pressed.
    shell.invoke(field, "forceActiveFocus", &[]);
    shell.wait_for(field, "activeFocus", "true");
    shell.key(field, KEY_A, CONTROL);
    shell.type_text(field, "the record of N.pdf");
    shell.wait_for(field, "text", "the record of N.pdf");
    shell.key(field, KEY_RETURN, 0);
    // Its Save pressed (a button the driver has no name for): the dialog accepted.
    shell.invoke(PANE, "acceptDrawing", &[]);
    let pdf = t.home.path().join("the record of N.pdf");
    let status = shell.wait_until(&item("drawStatus"), "text", Duration::from_secs(60), |s| s.starts_with(&format!("drawn in {}: ", pdf.display())) || s.starts_with("not drawn: "), "drawn where the field says");
    let n = pages(&status, &pdf);
    shell.expect(PANE, "drawAsking", &"false", "the dialog closed");
    let mut there: Vec<String> = std::fs::read_dir(t.home.path()).expect("the home").map(|e| e.expect("an entry").file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".pdf")).collect();
    there.sort();
    assert_eq!(there, ["W-0001.pdf", "the record of N.pdf"], "the two documents, no file left beside them");
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder for the refusals");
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
    let said = draw(&shell, &format!("file://{}", pdf.display()));
    assert_eq!(said, format!("not drawn: evidence/plc_main.csv: {} rows, where its report says {rows}", rows + 1));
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

/// A word on a page and its box: its text, top, bottom, left and right, in points.
type WordBox = (String, f64, f64, f64, f64);

/// Every word's box on every page (`pdftotext -bbox`).
fn boxes(pdf: &Path) -> Vec<Vec<WordBox>> {
    let html = poppler("pdftotext", &["-bbox"], pdf);
    let mut pages = Vec::new();
    for page in html.split("<page ").skip(1) {
        let mut out = Vec::new();
        for w in page.split("<word ").skip(1) {
            let attr = |k: &str| -> f64 { w.split(&format!("{k}=\"")).nth(1).and_then(|r| r.split('"').next()).and_then(|v| v.parse().ok()).expect(k) };
            let text = w.split('>').nth(1).and_then(|r| r.split('<').next()).unwrap_or_default().to_string();
            out.push((text, attr("yMin"), attr("yMax"), attr("xMin"), attr("xMax")));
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
        // The body's end, its blanks set aside (a table's head may wrap over lines): no heading and
        // no table's head there.
        assert!(!ends.iter().any(|e| body.ends_with(&flat(e))), "page {} ends on a heading or a table's head:\n{text}", i + 1);
    }
    // Every word inside the band its page gives the record's text: below the head's last word
    // and above the foot's first, so none is drawn where the head or the foot hides it.
    let foot_words = words(&format!("{foot} page of"));
    for (i, page) in boxes(pdf).iter().enumerate() {
        let (heads, rest): (Vec<_>, Vec<_>) = page.iter().partition(|(_, top, ..)| *top < 60.0);
        let head_bottom = heads.iter().map(|(_, _, b, ..)| *b).fold(0.0, f64::max);
        let foot_top = rest.iter().filter(|(w, top, ..)| *top > 760.0 && (foot_words.contains_key(w) || w.parse::<u32>().is_ok())).map(|(_, t, ..)| *t).fold(f64::MAX, f64::min);
        for (w, top, bottom, ..) in &rest {
            let in_foot = *top >= foot_top - 0.5;
            assert!(*top > head_bottom && (in_foot || *bottom < foot_top), "page {}: {w:?} at {top}..{bottom}, the head ending at {head_bottom} and the foot beginning at {foot_top}", i + 1);
        }
        // Within the page's margins (18 mm each side of an A4 page), and no word over another.
        let margin = 18.0 / 25.4 * 72.0;
        for (w, _, _, left, right) in page {
            assert!(*left >= margin - 0.5 && *right <= 595.28 - margin + 0.5, "page {}: {w:?} from {left} to {right}, past a margin", i + 1);
        }
        let mut sorted: Vec<_> = page.iter().collect();
        sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (k, a) in sorted.iter().enumerate() {
            for b in &sorted[k + 1..] {
                if b.1 >= a.2 - 0.01 {
                    break;
                }
                let apart = a.4 <= b.3 + 0.01 || b.4 <= a.3 + 0.01 || a.2 <= b.1 + 0.01 || b.2 <= a.1 + 0.01;
                assert!(apart, "page {}: {:?} and {:?} drawn over each other", i + 1, a.0, b.0);
            }
        }
    }
}

/// The report `kept` with the first `from` replaced by `to`, written.
fn edit(report: &Path, kept: &str, from: &str, to: &str) {
    assert!(kept.contains(from), "{from}");
    std::fs::write(report, kept.replacen(from, to, 1)).expect("the report");
}

/// A fontconfig file preferring DejaVu Sans and DejaVu Sans Mono, the families the tester
/// machine's recipe installs (`fonts-dejavu`), over this machine's own (Noto Sans here).
const DEJAVU: &str = r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>
  <match target="pattern">
    <test qual="any" name="family"><string>sans-serif</string></test>
    <edit name="family" mode="prepend" binding="strong"><string>DejaVu Sans</string></edit>
  </match>
  <match target="pattern">
    <test qual="any" name="family"><string>Sans Serif</string></test>
    <edit name="family" mode="prepend" binding="strong"><string>DejaVu Sans</string></edit>
  </match>
  <match target="pattern">
    <test qual="any" name="family"><string>monospace</string></test>
    <edit name="family" mode="prepend" binding="strong"><string>DejaVu Sans Mono</string></edit>
  </match>
</fontconfig>
"#;

/// The paging held in the tester machine's fonts: the window started with fontconfig preferring
/// DejaVu (installed here too), the documents embedding DejaVu and no other family.
#[test]
fn a_record_s_pages_hold_each_text_once_within_their_band_its_head_and_foot_whole() {
    let t = Plant::new();
    let slow = format!("  step w write plc_main.run := 1\n  step hold wait plc_main.speed > 1.9 timeout 5s\n{}", &WRITES[WRITES.find("  step c").expect("its check")..]);
    std::fs::write(t.dir.path().join("slow.test"), test_of("W", &slow)).expect("the waiting test");
    // A test's id as long as comissionador takes (64 characters): the head and the foot whole.
    let id = "ACCEPTANCE-CONVEYOR-WEST-DESTINATION-ROUTING-CHECK-REVISION-12-A";
    assert_eq!(id.len(), 64);
    std::fs::write(t.dir.path().join("zid.test"), test_of(id, "  step r report plc_main.level\n")).expect("a test of a long id");
    let fonts = t.home.path().join("dejavu.conf");
    std::fs::write(&fonts, DEJAVU).expect("the fontconfig file");
    let fonts = fonts.display().to_string();
    let shell = t.start_with(&[("FONTCONFIG_FILE", &fonts)]);
    shell.wait_for(&item("runStatus"), "text", "8 test file(s)");
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder for the documents");
    let version = env!("CARGO_PKG_VERSION");

    let folder = run(&shell, "zid.test", false);
    assert_eq!(folder, format!("runs/{}/0001", id.to_ascii_lowercase()));
    let pdf = out.path().join("id.pdf");
    let status = draw_to(&shell, &pdf);
    let n = pages(&status, &pdf);
    holds_its_band(&pdf, n, &[format!("{id} · run 1"), "passed · unsigned".to_string()], &format!("Drawn from {folder}/report.toml by Oficina {version}"));
    // The report's SHA-256 whole on one line (the fixed-width type: its width never depends on the
    // hash, so the page's layout does not either).
    let bytes = std::fs::read(t.dir.path().join(&folder).join("report.toml")).expect("the report");
    let sha = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(words(&poppler("pdftotext", &["-raw"], &pdf)).get(&sha), Some(&1), "{sha}");
    // DejaVu's families alone, each embedded (a subset's name is `ABCDEF+<font>`).
    let families: std::collections::BTreeSet<String> = poppler("pdffonts", &[], &pdf).lines().skip(2).filter_map(|l| l.split_whitespace().next()).map(|n| n.split('+').next_back().unwrap_or(n).to_string()).collect();
    assert!(families.contains("DejaVuSans") && families.iter().all(|f| f.starts_with("DejaVuSans")), "{families:?}");

    // The writing test's record, its reason lengthened one line at a time so that every heading
    // below it, every table's end and the note's lines fall at every height of a page in turn; the
    // note and the test that ran each beginning with a blank line under their heading.
    let folder = run(&shell, "slow.test", true);
    let report = t.dir.path().join(&folder).join("report.toml");
    let kept = std::fs::read_to_string(&report).expect("the report");
    assert!(kept.contains("\nnote = \"\"\n"), "{kept}");
    let reason_line = "\nreason = \"the run passed its last step\"\n";
    assert!(kept.contains(reason_line), "{kept}");
    let head = ["W · run 1".to_string(), "passed · unsigned".to_string()];
    let foot = format!("Drawn from {folder}/report.toml by Oficina {version}");
    let test_file = t.dir.path().join(&folder).join("test.test");
    let test_text = std::fs::read_to_string(&test_file).expect("the test that ran");
    assert!(test_text.ends_with('\n'));
    std::fs::write(&test_file, format!("\n{test_text}")).expect("the test, a blank line first");
    let note: Vec<String> = (1..=3).map(|l| (1..=24).map(|w| format!("n{l:03}w{w:02}")).collect::<Vec<_>>().join(" ")).collect();
    let noted = kept.replacen("\nnote = \"\"\n", &format!("\nnote = {}\n", serde_json::to_string(&format!("\n{}", note.join("\n"))).expect("a TOML string")), 1);
    for lines in 0..=70usize {
        let reason: Vec<String> = (1..=lines).map(|l| format!("q{l:03}")).collect();
        let text = format!("{}the run passed its last step", reason.iter().map(|q| format!("{q}\n")).collect::<String>());
        std::fs::write(&report, noted.replacen(reason_line, &format!("\nreason = {}\n", serde_json::to_string(&text).expect("a TOML string")), 1)).expect("the reason");
        let pdf = out.path().join(format!("reason-{lines}.pdf"));
        let status = draw_to(&shell, &pdf);
        let n = pages(&status, &pdf);
        holds_its_band(&pdf, n, &head, &foot);
        let all = words(&poppler("pdftotext", &["-raw"], &pdf));
        for heading in ["Signatures", "Steps", "Criteria", "Evidence"] {
            assert_eq!(all.get(heading), Some(&1), "{lines} lines: {heading}");
        }
        for w in reason.iter().chain(note.iter().flat_map(|l| l.split(' ').map(str::to_string)).collect::<Vec<_>>().iter()) {
            assert_eq!(all.get(w.as_str()), Some(&1), "{lines} lines: {w}");
        }
        for s in ["w", "hold", "c", "r"] {
            assert!(all.contains_key(s), "{lines} lines: the step {s}");
        }
    }
    std::fs::write(&report, &kept).expect("the report as kept");
    std::fs::write(&test_file, &test_text).expect("the test as kept");

    // A first row a page holds whole but not with its heading and the table's head above it: the
    // first step's detail from 40 to 66 lines, through the band where heading, head and row fit
    // on no page. The heading never alone, the row cut under it, each line once.
    for lines in 40..=66usize {
        let detail: Vec<String> = (1..=lines).map(|l| format!("e{l:03}")).collect();
        edit(&report, &kept, "detail = \"plc_main.run := 1: Good\"", &format!("detail = {}", serde_json::to_string(&detail.join("\n")).expect("a TOML string")));
        let pdf = out.path().join(format!("row-{lines}.pdf"));
        let n = pages(&draw_to(&shell, &pdf), &pdf);
        holds_its_band(&pdf, n, &head, &foot);
        let all = words(&poppler("pdftotext", &["-raw"], &pdf));
        assert_eq!(all.get("Steps"), Some(&1), "{lines} lines");
        for w in &detail {
            assert_eq!(all.get(w.as_str()), Some(&1), "{lines} lines: {w}");
        }
    }
    std::fs::write(&report, &kept).expect("the report as kept");

    // The same band with `Steps` near page 1's foot at every height (in DejaVu its table's head is
    // two lines: `Outcome` wraps). A line of the reason moves `Steps` by one line of the body's
    // type, a line of the title by one of the subtitle's, larger: the two together move it by a
    // third of a line or so. Where it lands is read from drawings; then, for 0 to 2 title lines,
    // the reason puts it at each of the last lines in turn, the first step's detail at each height
    // from 54 to 68 lines, the band where heading, head and row fit on no page together.
    let title_line = "\ntitle = \"W\"\n";
    assert!(kept.contains(title_line), "{kept}");
    let steps_at = |lines: usize, detail: usize, titles: usize| {
        let reason: String = (1..=lines).map(|l| format!("q{l:03}\n")).collect::<String>() + "the run passed its last step";
        let title: String = std::iter::once("W".to_string()).chain((1..=titles).map(|t| format!("x{t:02}"))).collect::<Vec<_>>().join("\n");
        let detail: Vec<String> = (1..=detail).map(|l| format!("e{l:03}")).collect();
        let text = kept
            .replacen(reason_line, &format!("\nreason = {}\n", serde_json::to_string(&reason).expect("a TOML string")), 1)
            .replacen(title_line, &format!("\ntitle = {}\n", serde_json::to_string(&title).expect("a TOML string")), 1)
            .replacen("detail = \"plc_main.run := 1: Good\"", &format!("detail = {}", serde_json::to_string(&detail.join("\n")).expect("a TOML string")), 1);
        std::fs::write(&report, text).expect("the report");
    };
    let measure = |lines: usize, titles: usize| {
        steps_at(lines, 1, titles);
        let pdf = out.path().join(format!("measure-{lines}-{titles}.pdf"));
        pages(&draw_to(&shell, &pdf), &pdf);
        let first = boxes(&pdf).into_iter().next().expect("a page");
        let steps = first.iter().find(|w| w.0 == "Steps").map(|w| w.2).expect("Steps on page 1");
        let foot = first.iter().filter(|w| w.0 == "Drawn").map(|w| w.1).fold(f64::MAX, f64::min);
        (steps, foot)
    };
    for titles in 0..=2usize {
        let (steps0, foot0) = measure(0, titles);
        let (steps1, _) = measure(1, titles);
        let line = steps1 - steps0;
        assert!(line > 5.0, "a reason's line moves Steps down: {line}");
        let to_foot = ((foot0 - steps0) / line).floor() as usize;
        for lines in to_foot.saturating_sub(5)..=to_foot {
            for detail in 54..=68usize {
                steps_at(lines, detail, titles);
                let pdf = out.path().join(format!("band-{titles}-{lines}-{detail}.pdf"));
                let n = pages(&draw_to(&shell, &pdf), &pdf);
                holds_its_band(&pdf, n, &head, &foot);
                let all = words(&poppler("pdftotext", &["-raw"], &pdf));
                let at = format!("{titles} title lines, {lines} reason lines, {detail} detail lines");
                assert_eq!(all.get("Steps"), Some(&1), "{at}");
                for l in 1..=detail {
                    assert_eq!(all.get(&format!("e{l:03}")), Some(&1), "{at}: e{l:03}");
                }
            }
        }
    }
    // A short first row (three lines) with `Steps` at the same heights: heading, head and row on
    // one page, the row never cut away from its heading when they fit a page together.
    for titles in 0..=2usize {
        let (steps0, foot0) = measure(0, titles);
        let (steps1, _) = measure(1, titles);
        let to_foot = ((foot0 - steps0) / (steps1 - steps0)).floor() as usize;
        for lines in to_foot.saturating_sub(5)..=to_foot {
            steps_at(lines, 3, titles);
            let pdf = out.path().join(format!("short-{titles}-{lines}.pdf"));
            let n = pages(&draw_to(&shell, &pdf), &pdf);
            holds_its_band(&pdf, n, &head, &foot);
            let texts = page_texts(&pdf, n);
            let with = texts.iter().find(|t| words(t).contains_key("Steps")).unwrap_or_else(|| panic!("Steps drawn: {texts:?}"));
            let page = words(with);
            assert!(["e001", "e002", "e003"].iter().all(|e| page.get(*e) == Some(&1)), "{titles} title lines, {lines} reason lines: the row whole beside its heading:\n{with}");
        }
    }
    // A note of blank lines alone: said in words, so no heading stands over lines that show nothing.
    edit(&report, &kept, "\nnote = \"\"\n", &format!("\nnote = {}\n", serde_json::to_string(&"\n".repeat(60)).expect("a TOML string")));
    let pdf = out.path().join("blank-note.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    assert!(flat(&poppler("pdftotext", &["-raw"], &pdf)).contains(&flat("The tester's note It holds blanks alone: 60 bytes.")));
    std::fs::write(&report, &kept).expect("the report as kept");

    // The test that ran, its lines added one by one, each ending in a line feed, so that its last
    // line falls at every height of a page in turn: no page left with no text of the record.
    for added in 0..=70usize {
        let more: String = (1..=added).map(|l| format!("# t{l:03}\n")).collect();
        std::fs::write(&test_file, format!("{test_text}{more}")).expect("the test");
        let pdf = out.path().join(format!("test-{added}.pdf"));
        let n = pages(&draw_to(&shell, &pdf), &pdf);
        holds_its_band(&pdf, n, &head, &foot);
        let all = words(&poppler("pdftotext", &["-raw"], &pdf));
        for l in 1..=added {
            assert_eq!(all.get(&format!("t{l:03}")), Some(&1), "{added} lines added: t{l:03}");
        }
    }
    // A run of blank lines longer than a page inside it: no page of blank lines alone.
    std::fs::write(&test_file, format!("{test_text}# zbefore\n{}# zafter\n", "\n".repeat(150))).expect("the test");
    let pdf = out.path().join("blank.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    let all = words(&poppler("pdftotext", &["-raw"], &pdf));
    assert_eq!((all.get("zbefore"), all.get("zafter")), (Some(&1), Some(&1)));
    // The test that ran beginning with more blank lines than a page holds, and the note with 100:
    // each heading on the page of the first line that draws after it.
    std::fs::write(&test_file, format!("{}{test_text}", "\n".repeat(150))).expect("the test");
    edit(&report, &kept, "\nnote = \"\"\n", &format!("\nnote = {}\n", serde_json::to_string(&format!("{}zaftern", "\n".repeat(100))).expect("a TOML string")));
    let pdf = out.path().join("blank-first.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    let all = words(&poppler("pdftotext", &["-raw"], &pdf));
    assert_eq!((all.get("zaftern"), all.get("Steps")), (Some(&1), Some(&1)));
    std::fs::write(&test_file, &test_text).expect("the test as kept");
    std::fs::write(&report, &kept).expect("the report as kept");

    // A first row taller than a page, under its heading: a step's detail of 1,500 words, then a
    // criterion measuring 150 values. The heading, the table's head and the row's first lines on
    // one page, the row cut between its lines onto the next pages, each word once.
    let detail: Vec<String> = (1..=1500).map(|w| format!("d{w:04}")).collect();
    edit(&report, &kept, "detail = \"plc_main.run := 1: Good\"", &format!("detail = \"{}\"", detail.join(" ")));
    let pdf = out.path().join("tall-step.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    let all = words(&poppler("pdftotext", &["-raw"], &pdf));
    for w in &detail {
        assert_eq!(all.get(w), Some(&1), "{w}");
    }
    assert_eq!(all.get("Steps"), Some(&1));
    let measured: Vec<String> = (1..=150).map(|m| format!("\"m{m:03} = 1\"")).collect();
    edit(&report, &kept, "measured = [\"plc_main.level = 0.9\"]", &format!("measured = [{}]", measured.join(", ")));
    let pdf = out.path().join("tall-criterion.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    let all = words(&poppler("pdftotext", &["-raw"], &pdf));
    for m in 1..=150 {
        assert_eq!(all.get(&format!("m{m:03}")), Some(&1), "m{m:03}");
    }

    // A report edited by hand to an id far past comissionador's 64 characters: the head names its
    // first 64 and `…`, the body keeps the record's text on every page.
    let long = format!("{}{}", "L".repeat(64), "X".repeat(236));
    edit(&report, &kept, "id = \"W\"", &format!("id = \"{long}\""));
    let pdf = out.path().join("long-id.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &[format!("{}… · run 1", "L".repeat(64)), "passed · unsigned".to_string()], &foot);
    std::fs::write(&report, &kept).expect("the report as kept");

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
    // In groups of columns where the fonts make it wider than the page at the smallest type
    // (DejaVu's do), its first column beside each group.
    let groups = text.matches("Columns ").count().max(1);
    for r in 1..=600 {
        for c in 0..15 {
            let cell = format!("r{r:04}c{c:02}");
            let times = if c == 0 { groups } else { 1 };
            assert_eq!(all.get(&cell).copied(), if r <= 500 { Some(times) } else { None }, "{cell}");
        }
    }
    assert!(flat(&text).contains(&flat("The first 500 of its 600 rows; every one is in evidence/plc_main.csv.")), "{text}");

    // Evidence of 255 columns, more than the page takes at the smallest type: drawn in groups of
    // columns, each said, no word over another and none past a margin, each cell once.
    let columns: Vec<String> = ["time", "arrival", "source", "key", "seq"].iter().map(|s| s.to_string()).chain((1..=250).map(|c| format!("k{c:03}"))).collect();
    let mut text = columns.join(",") + "\n";
    for r in 1..=20 {
        text += &((0..255).map(|c| format!("v{r:02}x{c:03}")).collect::<Vec<_>>().join(",") + "\n");
    }
    std::fs::write(&csv, text).expect("the evidence");
    std::fs::write(&report, kept.replacen(&format!("\nrows = {kept_rows}\n"), "\nrows = 20\n", 1)).expect("the report");
    let pdf = out.path().join("columns.pdf");
    let n = pages(&draw_to(&shell, &pdf), &pdf);
    holds_its_band(&pdf, n, &head, &foot);
    let text = poppler("pdftotext", &["-raw"], &pdf);
    let all = words(&text);
    // Its groups, each said; the first column (the time) beside each, every other column once.
    let groups = text.matches("Columns ").count();
    assert!(groups >= 2 && flat(&text).contains(&flat("Columns 1 to ")) && text.matches(", beside its first:").count() == groups - 1, "{text}");
    for r in 1..=20 {
        assert_eq!(all.get(&format!("v{r:02}x000")), Some(&groups), "v{r:02}x000");
        for c in 1..255 {
            assert_eq!(all.get(&format!("v{r:02}x{c:03}")), Some(&1), "v{r:02}x{c:03}");
        }
    }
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
