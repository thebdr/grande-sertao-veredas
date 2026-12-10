//! A kept run's record drawn as a document (C-259), the model: the report read in full against its
//! reference (`docs/report-schema.md`), refusing what the reference says the engine refuses; the
//! run's folder read whole beside it; and what the document says, block by block.

use std::path::Path;

use serde_json::{Value, json};
use veredas_oficina::record::{self, EVIDENCE_ROWS, Evidence, Text, document, document_name, evidence_file, is_moment, parse};

/// The reference's worked example, as `docs/report-schema.md` writes it.
fn reference() -> String {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/report-schema.md")).expect("the reference");
    let section = doc.split("## The worked example").nth(1).expect("its section");
    section.split("```toml\n").nth(1).and_then(|b| b.split("\n```").next()).expect("its TOML block").to_string() + "\n"
}

const TEST_TEXT: &str = "format = \"veredas-test\"\nversion = 1\n\ntest \"Destination 4 full, items come round\" {\n  id CHK-012\n  use \"functions/routing.fn\"\n}\n";
const FUNCTIONS_TEXT: &str = "format = \"veredas-functions\"\nversion = 1\n\nfn ratio(a, b) = a / b\n";

/// A row of the outcome table's evidence, its cells as the engine writes them.
fn outcome_row(i: usize) -> Vec<String> {
    vec![
        format!("2026-11-22 14:02:{:02}.{:03}", 12 + i / 10, (i % 10) * 100),
        format!("2026-11-22 14:02:{:02}.{:03}", 12 + i / 10, (i % 10) * 100 + 4),
        "plc".to_string(),
        String::new(),
        i.to_string(),
        if i.is_multiple_of(2) { "rerouted, \"4\"".to_string() } else { "line\r\nfeed".to_string() },
    ]
}

/// A CSV cell as the engine writes one: quoted when it holds a comma, a quote or a line end.
fn cell(t: &str) -> String {
    if t.contains([',', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() }
}

fn csv(head: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = head.iter().map(|h| cell(h)).collect::<Vec<_>>().join(",") + "\n";
    for r in rows {
        out += &(r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",") + "\n");
    }
    out
}

const OUTCOME_HEAD: [&str; 6] = ["time", "arrival", "source", "key", "seq", "dest"];
const STATUS_HEAD: [&str; 6] = ["time", "arrival", "source", "key", "seq", "running"];

/// The worked example's run, kept whole in a folder: its report, the test that ran, its function
/// file and its two tables' evidence (31 rows and 1).
fn kept(dir: &Path) {
    std::fs::create_dir_all(dir.join("functions")).expect("a folder");
    std::fs::create_dir_all(dir.join("evidence")).expect("a folder");
    std::fs::write(dir.join("report.toml"), reference()).expect("the report");
    std::fs::write(dir.join("test.test"), TEST_TEXT).expect("the test");
    std::fs::write(dir.join("functions/1.fn"), FUNCTIONS_TEXT).expect("the functions");
    let rows: Vec<Vec<String>> = (0..31).map(outcome_row).collect();
    std::fs::write(dir.join("evidence/outcome.csv"), csv(&OUTCOME_HEAD, &rows)).expect("the outcome");
    std::fs::write(dir.join("evidence/status.csv"), csv(&STATUS_HEAD, &[vec!["2026-11-22 14:02:15.733".into(), "2026-11-22 14:02:15.735".into(), "plc".into(), String::new(), "7".into(), "1".into()]])).expect("the status");
}

fn scratch() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder")
}

#[test]
fn the_reference_s_report_is_read_whole() {
    let r = parse(&reference()).expect("the reference reads");
    assert_eq!((r.format.as_str(), r.version, r.note.as_str()), ("veredas-report", 1, "Destination 4 held full throughout; rerouting as specified."));
    assert_eq!((r.test.id.as_str(), r.test.title.as_str(), r.test.file.as_str()), ("CHK-012", "Destination 4 full, items come round", "test.test"));
    assert_eq!(r.test.functions.iter().map(|f| (f.used_as.as_str(), f.file.as_str())).collect::<Vec<_>>(), [("functions/routing.fn", "functions/1.fn")]);
    assert!(r.test.sign.is_empty());
    assert_eq!(
        (r.run.number, r.run.mode.as_str(), r.run.session.as_str(), r.run.from.as_str(), r.run.to.as_str()),
        (1, "live", "the press hall", "2026-11-22 14:02:11.120", "2026-11-22 14:02:18.311")
    );
    assert_eq!((r.run.verdict.as_str(), r.run.decided_at.as_deref(), r.run.reason.as_str()), ("passed", Some("summary"), "`summary` passed the run"));
    assert_eq!(r.steps.iter().map(|s| s.step.as_str()).collect::<Vec<_>>(), ["start", "running", "route", "ratio", "verdict", "release", "summary"]);
    assert!(r.steps.iter().all(|s| s.attempt == 1 && s.outcome.as_deref() == Some("pass")));
    assert_eq!(r.steps[1].detail, "status.running == 1 held after 4605ms");
    assert_eq!(r.criteria.len(), 1);
    assert_eq!((r.criteria[0].measured.as_slice(), r.criteria[0].result.as_str()), (&["ratio = 1".to_string()][..], ">= 0.95 -> release"));
    assert_eq!(r.reported.iter().map(|x| (x.text.as_str(), x.note)).collect::<Vec<_>>(), [("ratio = 1", false), ("margin = 0.050000000000000044", false), ("rerouted = 20", false)]);
    assert_eq!(r.writes.iter().map(|w| (w.step.as_str(), w.text.as_str(), w.sent, w.answer.as_str(), w.ok)).collect::<Vec<_>>(), [("start", "sorter.command(code: 1)", true, "sent", true), ("release", "sorter.command(code: 0)", true, "sent", true)]);
    assert_eq!(r.evidence.iter().map(|e| (e.table.as_str(), e.file.as_str(), e.rows)).collect::<Vec<_>>(), [("outcome", "evidence/outcome.csv", 31), ("status", "evidence/status.csv", 1)]);
    assert_eq!(r.signatures.iter().map(|g| (g.role.as_str(), g.name.as_str(), g.at.as_str())).collect::<Vec<_>>(), [("tester", "A. Tester", "2026-11-22 14:10:42.000")]);
    // No role named: its one signature signs it.
    assert_eq!((r.standing(), r.awaiting()), ("signed".to_string(), Vec::<String>::new()));
}

/// The reference with `from` replaced by `to`, once, read: its refusal.
fn refused(from: &str, to: &str) -> String {
    let text = reference();
    assert!(text.contains(from), "{from}");
    parse(&text.replacen(from, to, 1)).expect_err(to)
}

#[test]
fn what_the_reference_says_the_engine_refuses_is_refused() {
    // Another stamp, by name.
    assert_eq!(refused("version = 1", "version = 2"), "`veredas-report` version 2 is not `veredas-report` version 1: this Oficina reads that one alone");
    assert_eq!(refused("format = \"veredas-report\"", "format = \"veredas-other\""), "`veredas-other` version 1 is not `veredas-report` version 1: this Oficina reads that one alone");
    // A key the format does not know, at each level; one missing; one of another type.
    for (from, to, words) in [
        ("note = ", "extra = 1\nnote = ", "unknown field `extra`"),
        ("file = \"test.test\"", "file = \"test.test\"\nowner = \"x\"", "unknown field `owner`"),
        ("session = \"the press hall\"", "session = \"the press hall\"\nhost = \"x\"", "unknown field `host`"),
        ("detail = \"3 reported\"", "detail = \"3 reported\"\nextra = true", "unknown field `extra`"),
        ("rows = 1\n", "rows = 1\nbytes = 3\n", "unknown field `bytes`"),
        ("at = \"2026-11-22 14:10:42.000\"", "at = \"2026-11-22 14:10:42.000\"\nmail = \"a@b\"", "unknown field `mail`"),
        ("reason = \"`summary` passed the run\"\n", "", "missing field `reason`"),
        ("title = \"Destination 4 full, items come round\"\n", "", "missing field `title`"),
        ("number = 1", "number = \"1\"", "invalid type: string \"1\""),
        ("number = 1", "number = 4294967296", "4294967296"),
        ("sent = true", "sent = \"yes\"", "invalid type: string \"yes\", expected a boolean"),
        ("rows = 31", "rows = -1", "-1"),
    ] {
        let why = refused(from, to);
        assert!(why.contains(words), "{to}: {why}");
    }
    // A value outside the ones its key names; a moment not in its form; counts from 1.
    for (from, to, why) in [
        ("mode = \"live\"", "mode = \"Live\"", "`run.mode` is `Live`: `live`, `replay`"),
        ("verdict = \"passed\"", "verdict = \"pass\"", "`run.verdict` is `pass`: `passed`, `failed`, `aborted`"),
        ("outcome = \"pass\"", "outcome = \"skipped\"", "`step.outcome` is `skipped`: `pass`, `fail`, `timeout`, `error`"),
        ("number = 1", "number = 0", "`run.number` is 0: it counts from 1"),
        ("attempt = 1", "attempt = 0", "`step.attempt` is 0: it counts from 1"),
        ("from = \"2026-11-22 14:02:11.120\"", "from = \"2026-11-22 14:02:11\"", "`run.from` is `2026-11-22 14:02:11`: a moment is `YYYY-MM-DD HH:MM:SS.mmm`"),
        ("to = \"2026-11-22 14:02:18.311\"", "to = \"2026-02-30 14:02:18.311\"", "`run.to` is `2026-02-30 14:02:18.311`: a moment is `YYYY-MM-DD HH:MM:SS.mmm`"),
        ("at = \"2026-11-22 14:10:42.000\"", "at = \"10000-11-22 14:10:42.000\"", "`signature.at` is `10000-11-22 14:10:42.000`: a moment is `YYYY-MM-DD HH:MM:SS.mmm`"),
        ("file = \"test.test\"", "file = \"t.test\"", "`test.file` is `t.test`: `test.test`"),
        ("file = \"functions/1.fn\"", "file = \"functions/2.fn\"", "`test.functions.file` is `functions/2.fn`: `functions/1.fn`"),
        ("file = \"evidence/status.csv\"", "file = \"evidence/table.2.csv\"", "`evidence.file` is `evidence/table.2.csv`: `evidence/status.csv`"),
        ("table = \"status\"", "table = \"OUTCOME\"", "`evidence.table` `OUTCOME` is given twice"),
        ("role = \"tester\"", "role = \"boss\"", "a signature's role is `tester` or `witness`, not `boss`"),
        ("name = \"A. Tester\"", "name = \" . \"", "a signature names its signer, a name with a letter or a digit, not ` . `"),
    ] {
        assert_eq!(refused(from, to), why, "{to}");
    }
    // The roles a test names: known, each once; a signature as one of them, once each; none
    // named, one signature alone.
    let named = |sign: &str| refused("file = \"test.test\"\n", &format!("file = \"test.test\"\nsign = {sign}\n"));
    assert_eq!(named("[\"tester\", \"tester\"]"), "`test.sign` names `tester` twice");
    assert_eq!(named("[\"chief\"]"), "`test.sign` is `chief`: `tester`, `witness`");
    assert_eq!(named("[\"witness\"]"), "a signature as `tester`: the test names `witness` to sign, each once");
    let twice = "[[signature]]\nrole = \"tester\"\nname = \"B\"\nat = \"2026-11-22 14:11:00.000\"\n";
    assert_eq!(refused("[[signature]]\n", &format!("{twice}\n[[signature]]\n")), "two signatures on a report whose test names no role to sign: the first froze it");
}

#[test]
fn a_moment_is_the_reference_s_form_on_the_calendar() {
    for good in ["2026-11-22 14:02:11.120", "2024-02-29 00:00:00.000", "2000-02-29 23:59:59.999", "0000-01-01 00:00:00.000", "9999-12-31 23:59:59.999"] {
        assert!(is_moment(good), "{good}");
    }
    for bad in [
        "2026-11-22 14:02:11.12",
        "2026-11-22T14:02:11.120",
        "2026-11-22 14:02:11,120",
        "2025-02-29 00:00:00.000",
        "1900-02-29 00:00:00.000",
        "2026-04-31 00:00:00.000",
        "2026-13-01 00:00:00.000",
        "2026-00-01 00:00:00.000",
        "2026-01-00 00:00:00.000",
        "2026-01-01 24:00:00.000",
        "2026-01-01 00:60:00.000",
        "2026-01-01 00:00:60.000",
        "+026-01-01 00:00:00.000",
        "２026-01-01 00:00:00.00",
    ] {
        assert!(!is_moment(bad), "{bad}");
    }
}

#[test]
fn an_evidence_file_is_named_by_its_table_when_plain_else_by_its_place() {
    assert_eq!(evidence_file(1, "outcome"), "evidence/outcome.csv");
    assert_eq!(evidence_file(2, "plc_main-2"), "evidence/plc_main-2.csv");
    for (place, table) in [(3, "nul"), (4, "Com1"), (5, "LPT\u{b9}"), (6, "a.b"), (7, "état"), (8, ""), (9, &"t".repeat(65))] {
        assert_eq!(evidence_file(place, table), format!("evidence/table.{place}.csv"), "{table}");
    }
    assert_eq!(evidence_file(10, &"t".repeat(64)), format!("evidence/{}.csv", "t".repeat(64)));
}

#[test]
fn a_record_is_read_whole_and_its_document_says_it_block_by_block() {
    let dir = scratch();
    let run = dir.path().join("runs/chk-012/0001");
    kept(&run);
    let r = record::read(&run, "runs/chk-012/0001").expect("the record reads whole");
    assert_eq!(r.test, Text::Whole(TEST_TEXT.to_string()));
    assert_eq!(r.functions, [Text::Whole(FUNCTIONS_TEXT.to_string())]);
    let rows: Vec<Vec<String>> = (0..31).map(outcome_row).collect();
    assert_eq!(r.evidence[0], Evidence { head: OUTCOME_HEAD.iter().map(|s| s.to_string()).collect(), rows: rows.clone(), count: 31 });
    assert_eq!(r.evidence[1].count, 1);
    let sha = {
        use sha2::Digest;
        sha2::Sha256::digest(reference().as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    assert_eq!(r.sha256, sha);
    assert_eq!(document_name(&r.report), "CHK-012-0001.pdf");
    let version = env!("CARGO_PKG_VERSION");
    let expected = json!({
        "title": "Acceptance report: CHK-012, run 1",
        "creator": format!("Oficina {version}"),
        "header": ["CHK-012 · run 1", "passed · signed"],
        "footer": format!("Drawn from runs/chk-012/0001/report.toml by Oficina {version}"),
        "blocks": [
            {"kind": "title", "text": "Acceptance report"},
            {"kind": "subtitle", "text": "CHK-012: Destination 4 full, items come round"},
            {"kind": "fields", "rows": [
                ["Verdict", "passed"],
                ["Decided at", "summary"],
                ["Reason", "`summary` passed the run"],
                ["Standing", "signed"],
                ["To sign", "anyone, once: the first signature signs it"],
                ["Run", "1"],
                ["Mode", "live"],
                ["Session", "the press hall"],
                ["Window", "2026-11-22 14:02:11.120 to 2026-11-22 14:02:18.311, on the plant's clock"],
                ["Record", "runs/chk-012/0001/report.toml"],
                ["Its SHA-256", sha, "mono"],
            ]},
            {"kind": "heading", "text": "Signatures"},
            {"kind": "table", "head": ["Role", "Name", "At"], "rows": [["tester", "A. Tester", "2026-11-22 14:10:42.000"]], "widths": [16, 50, 34], "small": false},
            {"kind": "heading", "text": "The tester's note"},
            {"kind": "para", "text": "Destination 4 held full throughout; rerouting as specified."},
            {"kind": "heading", "text": "Steps"},
            {"kind": "table", "head": ["Step", "Attempt", "Outcome", "From", "To", "Detail"], "rows": [
                ["start", "1", "pass", "2026-11-22 14:02:11.120", "2026-11-22 14:02:11.128", "sorter.command(code: 1): sent"],
                ["running", "1", "pass", "2026-11-22 14:02:11.128", "2026-11-22 14:02:15.733", "status.running == 1 held after 4605ms"],
                ["route", "1", "pass", "2026-11-22 14:02:15.733", "2026-11-22 14:02:16.721", "delivered 0 · rerouted 20"],
                ["ratio", "1", "pass", "2026-11-22 14:02:16.721", "2026-11-22 14:02:16.721", "margin = 0.050000000000000044, ratio = 1"],
                ["verdict", "1", "pass", "2026-11-22 14:02:16.721", "2026-11-22 14:02:16.721", "1 matched >= 0.95 -> release"],
                ["release", "1", "pass", "2026-11-22 14:02:16.721", "2026-11-22 14:02:18.311", "sorter.command(code: 0): sent"],
                ["summary", "1", "pass", "2026-11-22 14:02:18.311", "2026-11-22 14:02:18.311", "3 reported"],
            ], "widths": [11, 10, 10, 17, 17, 35], "small": false},
            {"kind": "heading", "text": "Criteria"},
            {"kind": "table", "head": ["Step", "Attempt", "Criterion", "Measured", "Result"], "rows": [
                ["verdict", "1", "ratio: >= 0.95 -> release; 0.85 .. 0.95 -> retry route max 1; else -> fail_log", "ratio = 1", ">= 0.95 -> release"],
            ], "widths": [11, 10, 35, 24, 20], "small": false},
            {"kind": "heading", "text": "Values reported"},
            {"kind": "table", "head": ["Step", "Attempt", "Reported", "Kind"], "rows": [
                ["summary", "1", "ratio = 1", "value"],
                ["summary", "1", "margin = 0.050000000000000044", "value"],
                ["summary", "1", "rerouted = 20", "value"],
            ], "widths": [11, 10, 67, 12], "small": false},
            {"kind": "heading", "text": "Gated writes"},
            {"kind": "table", "head": ["Step", "Attempt", "Write", "Sent", "Answer", "Done"], "rows": [
                ["start", "1", "sorter.command(code: 1)", "yes", "sent", "yes"],
                ["release", "1", "sorter.command(code: 0)", "yes", "sent", "yes"],
            ], "widths": [11, 10, 31, 8, 32, 8], "small": false},
            {"kind": "heading", "text": "Evidence"},
            {"kind": "table", "head": ["Table", "File", "Rows"], "rows": [["outcome", "evidence/outcome.csv", "31"], ["status", "evidence/status.csv", "1"]], "widths": [34, 50, 16], "small": false},
            {"kind": "subheading", "text": "outcome: evidence/outcome.csv"},
            {"kind": "table", "head": OUTCOME_HEAD, "rows": rows, "widths": [], "small": true},
            {"kind": "subheading", "text": "status: evidence/status.csv"},
            {"kind": "table", "head": STATUS_HEAD, "rows": [["2026-11-22 14:02:15.733", "2026-11-22 14:02:15.735", "plc", "", "7", "1"]], "widths": [], "small": true},
            {"kind": "heading", "text": "The test that ran"},
            {"kind": "subheading", "text": "test.test"},
            {"kind": "code", "text": TEST_TEXT},
            {"kind": "subheading", "text": "functions/1.fn, used as functions/routing.fn"},
            {"kind": "code", "text": FUNCTIONS_TEXT},
        ],
    });
    assert_eq!(document(&r), expected);
}

/// The block of `kind` after the heading or subheading `after`.
fn block_after(doc: &Value, after: &str) -> Value {
    let blocks = doc["blocks"].as_array().expect("blocks");
    let i = blocks.iter().position(|b| b["text"] == after).unwrap_or_else(|| panic!("{after}"));
    blocks[i + 1].clone()
}

#[test]
fn what_a_report_lacks_or_names_otherwise_is_said_in_the_document() {
    let dir = scratch();
    let run = dir.path().join("r");
    kept(&run);
    // Nothing signed, two roles named, one of them signed; no note, no step, nothing judged,
    // reported or written; no table read; a step the run stopped inside; a note reported.
    let text = reference();
    let cut = |t: &str, from: &str, to: &str| -> String { t[..t.find(from).expect(from)].to_string() + &t[t.find(to).expect(to)..] };
    let bare = cut(&cut(&text, "[[step]]", "[[signature]]"), "note = \"Destination", "\n[test]");
    let bare = bare.replacen("file = \"test.test\"\n", "file = \"test.test\"\nsign = [\"tester\", \"witness\"]\n", 1).replacen("decided_at = \"summary\"\n", "", 1);
    std::fs::write(run.join("report.toml"), &bare).expect("the report");
    let r = record::read(&run, "r").expect("reads");
    let doc = document(&r);
    assert_eq!(doc["header"], json!(["CHK-012 · run 1", "passed · awaiting witness"]));
    let fields = doc["blocks"][2]["rows"].as_array().expect("fields").clone();
    assert_eq!(fields[1], json!(["Decided at", "no step"]));
    assert_eq!((fields[3].clone(), fields[4].clone()), (json!(["Standing", "awaiting witness"]), json!(["To sign", "tester, witness"])));
    assert_eq!(block_after(&doc, "Signatures")["rows"], json!([["tester", "A. Tester", "2026-11-22 14:10:42.000"]]));
    let blocks = doc["blocks"].as_array().expect("blocks");
    let at = blocks.iter().position(|b| b["text"] == "Signatures").expect("signatures");
    assert_eq!(blocks[at + 2], json!({"kind": "para", "text": "Awaiting: witness."}));
    assert_eq!(block_after(&doc, "The tester's note"), json!({"kind": "para", "text": "No note."}));
    assert_eq!(block_after(&doc, "Steps"), json!({"kind": "para", "text": "No step was taken."}));
    assert_eq!(block_after(&doc, "Criteria"), json!({"kind": "para", "text": "No criterion was judged."}));
    assert_eq!(block_after(&doc, "Values reported"), json!({"kind": "para", "text": "Nothing was reported."}));
    assert_eq!(block_after(&doc, "Gated writes"), json!({"kind": "para", "text": "No gated write was made."}));
    assert_eq!(block_after(&doc, "Evidence"), json!({"kind": "para", "text": "The test reads no table."}));
    // Nobody signed yet, none named: unsigned, and said so.
    let none = bare[..bare.find("[[signature]]").expect("the signature")].replacen("sign = [\"tester\", \"witness\"]\n", "", 1);
    std::fs::write(run.join("report.toml"), &none).expect("the report");
    let doc = document(&record::read(&run, "r").expect("reads"));
    assert_eq!(doc["header"][1], "passed · unsigned");
    assert_eq!(block_after(&doc, "Signatures"), json!({"kind": "para", "text": "No signature."}));
    // A note of blanks alone: said, not drawn as lines that show nothing.
    std::fs::write(run.join("report.toml"), text.replacen("note = \"Destination 4 held full throughout; rerouting as specified.\"", "note = \"\\n \\n\\t\"", 1)).expect("the report");
    let doc = document(&record::read(&run, "r").expect("reads"));
    assert_eq!(block_after(&doc, "The tester's note"), json!({"kind": "para", "text": "It holds blanks alone: 4 bytes."}));
    // A step stopped inside; a note reported.
    let stopped = text.replacen("outcome = \"pass\"\ndetail = \"3 reported\"", "detail = \"3 reported\"", 1).replacen("text = \"rerouted = 20\"\nnote = false", "text = \"rerouted = 20\"\nnote = true", 1);
    std::fs::write(run.join("report.toml"), &stopped).expect("the report");
    let doc = document(&record::read(&run, "r").expect("reads"));
    assert_eq!(block_after(&doc, "Steps")["rows"][6][2], "stopped inside");
    assert_eq!(block_after(&doc, "Values reported")["rows"][2], json!(["summary", "1", "rerouted = 20", "note"]));
}

#[test]
fn long_evidence_is_drawn_to_its_first_rows_and_a_long_text_is_named_by_its_size() {
    let dir = scratch();
    let run = dir.path().join("r");
    kept(&run);
    let many = EVIDENCE_ROWS + 1;
    let rows: Vec<Vec<String>> = (0..many).map(outcome_row).collect();
    // The last row without its line end, as a file cut after its last cell reads.
    let text = csv(&OUTCOME_HEAD, &rows);
    std::fs::write(run.join("evidence/outcome.csv"), text.strip_suffix('\n').expect("a line end")).expect("the outcome");
    std::fs::write(run.join("report.toml"), reference().replacen("rows = 31", &format!("rows = {many}"), 1)).expect("the report");
    std::fs::write(run.join("test.test"), "x".repeat((1 << 20) + 1)).expect("a long test");
    std::fs::write(run.join("functions/1.fn"), "y".repeat(1 << 20)).expect("a function file of exactly 1 MiB");
    let r = record::read(&run, "r").expect("reads");
    assert_eq!((r.evidence[0].count, r.evidence[0].rows.len()), (many as u64, EVIDENCE_ROWS));
    assert_eq!(r.evidence[0].rows[..], rows[..EVIDENCE_ROWS]);
    assert_eq!(r.test, Text::Over((1 << 20) + 1));
    assert_eq!(r.functions, [Text::Whole("y".repeat(1 << 20))]);
    let doc = document(&r);
    let blocks = doc["blocks"].as_array().expect("blocks");
    let at = blocks.iter().position(|b| b["text"] == "outcome: evidence/outcome.csv").expect("the outcome's");
    assert_eq!(blocks[at + 2], json!({"kind": "para", "text": format!("The first {EVIDENCE_ROWS} of its {many} rows; every one is in evidence/outcome.csv.")}));
    assert_eq!(block_after(&doc, "test.test"), json!({"kind": "para", "text": "Not drawn: 1048577 bytes, over the 1 MiB a text is drawn to."}));
    // A test that is empty, a function file of blanks alone: said, not drawn as lines that show
    // nothing.
    std::fs::write(run.join("test.test"), "").expect("an empty test");
    std::fs::write(run.join("functions/1.fn"), "\n \t\r\n\n").expect("blanks alone");
    let doc = document(&record::read(&run, "r").expect("reads"));
    assert_eq!(block_after(&doc, "test.test"), json!({"kind": "para", "text": "It is empty."}));
    assert_eq!(block_after(&doc, "functions/1.fn, used as functions/routing.fn"), json!({"kind": "para", "text": "It holds blanks alone: 6 bytes."}));
    // A table with no row in the window.
    std::fs::write(run.join("evidence/status.csv"), csv(&STATUS_HEAD, &[])).expect("no row");
    std::fs::write(run.join("report.toml"), reference().replacen("rows = 31", &format!("rows = {many}"), 1).replacen("rows = 1\n", "rows = 0\n", 1)).expect("the report");
    let doc = document(&record::read(&run, "r").expect("reads"));
    assert_eq!(block_after(&doc, "status: evidence/status.csv"), json!({"kind": "para", "text": "No row in the run's window."}));
}

#[test]
fn a_record_not_whole_is_refused_with_what_is_missing_or_differs() {
    let fresh = || {
        let dir = scratch();
        kept(dir.path());
        dir
    };
    let why = |dir: &tempfile::TempDir| record::read(dir.path(), "r").expect_err("refused");
    let d = fresh();
    std::fs::remove_file(d.path().join("report.toml")).expect("removed");
    assert!(why(&d).starts_with("report.toml: "), "{}", why(&d));
    let d = fresh();
    std::fs::write(d.path().join("report.toml"), reference().replace("version = 1", "version = 2")).expect("written");
    assert_eq!(why(&d), "report.toml: `veredas-report` version 2 is not `veredas-report` version 1: this Oficina reads that one alone");
    let d = fresh();
    std::fs::write(d.path().join("report.toml"), [reference().as_bytes(), b"# \xff\n"].concat()).expect("written");
    assert_eq!(why(&d), "report.toml: not UTF-8 text");
    let d = fresh();
    std::fs::File::create(d.path().join("report.toml")).and_then(|f| f.set_len((16 << 20) + 1)).expect("a long report");
    assert_eq!(why(&d), "report.toml: 16777217 bytes, over the 16 MiB a report is read to");
    let d = fresh();
    std::fs::remove_file(d.path().join("test.test")).expect("removed");
    assert!(why(&d).starts_with("test.test: "), "{}", why(&d));
    let d = fresh();
    std::fs::remove_file(d.path().join("functions/1.fn")).expect("removed");
    std::fs::create_dir(d.path().join("functions/1.fn")).expect("a folder in its place");
    assert_eq!(why(&d), "functions/1.fn: not a file (a folder, a pipe or a device)");
    let d = fresh();
    std::fs::write(d.path().join("test.test"), b"\xfe").expect("written");
    assert_eq!(why(&d), "test.test: not UTF-8 text");
    let d = fresh();
    std::fs::remove_file(d.path().join("evidence/status.csv")).expect("removed");
    assert!(why(&d).starts_with("evidence/status.csv: "), "{}", why(&d));
    // The evidence: as many rows as its report says, its header, its cells.
    let outcome = |text: &str| {
        let d = fresh();
        std::fs::write(d.path().join("evidence/outcome.csv"), text).expect("written");
        why(&d)
    };
    let rows: Vec<Vec<String>> = (0..30).map(outcome_row).collect();
    assert_eq!(outcome(&csv(&OUTCOME_HEAD, &rows)), "evidence/outcome.csv: 30 rows, where its report says 31");
    assert_eq!(outcome(""), "evidence/outcome.csv: no header");
    assert_eq!(outcome("time,arrival,source,seq,key,dest\n"), "evidence/outcome.csv, line 1: its header does not begin `time,arrival,source,key,seq`");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,d,e\n"), "evidence/outcome.csv, line 2: a row of 5 cells under a header of 6");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,\"d\nd\",e,f,g\n"), "evidence/outcome.csv, line 2: a row of 7 cells under a header of 6");
    // A line end inside a quoted cell: the next row begins two lines on.
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,\"d\nd\",e,f\nx\n"), "evidence/outcome.csv, line 4: a row of 1 cell under a header of 6");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,d\"x,e,f\n"), "evidence/outcome.csv, line 2: a quote inside a cell that is not quoted");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,\"d\"x,e,f\n"), "evidence/outcome.csv, line 2: a quoted cell followed by more than a comma or a line's end");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,\"d,e,f\n"), "evidence/outcome.csv, line 2: a quoted cell never closed");
    // A carriage return outside a quoted cell, as a file saved with Windows' line ends holds:
    // not the reference's writing (it quotes one), refused rather than drawn as a line break.
    assert_eq!(outcome("time,arrival,source,key,seq,dest\r\na,b,c,d,e,f\r\n"), "evidence/outcome.csv, line 1: a carriage return outside a quoted cell");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,d,e,f\r\n"), "evidence/outcome.csv, line 2: a carriage return outside a quoted cell");
    assert_eq!(outcome("time,arrival,source,key,seq,dest\na,b,c,d,e,\"f\"\r\n"), "evidence/outcome.csv, line 2: a carriage return outside a quoted cell");
    let d = fresh();
    std::fs::write(d.path().join("evidence/outcome.csv"), [b"time,arrival,source,key,seq,dest\n".as_slice(), b"a,b,\xff,d,e,f\n"].concat()).expect("written");
    assert_eq!(why(&d), "evidence/outcome.csv, line 2: not UTF-8 text");
}

#[cfg(target_os = "linux")]
#[test]
fn a_pipe_in_a_record_s_place_is_refused_without_waiting_for_a_writer() {
    for name in ["report.toml", "test.test", "evidence/outcome.csv"] {
        let dir = scratch();
        kept(dir.path());
        let path = dir.path().join(name);
        std::fs::remove_file(&path).expect("removed");
        assert!(std::process::Command::new("mkfifo").arg(&path).status().expect("mkfifo").success());
        let (tx, rx) = std::sync::mpsc::channel();
        let folder = dir.path().to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(record::read(&folder, "r"));
        });
        let read = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap_or_else(|_| panic!("{name}: the read waited"));
        assert_eq!(read.expect_err(name), format!("{name}: not a file (a folder, a pipe or a device)"));
    }
}

#[test]
fn a_document_s_name_is_the_test_s_id_and_the_run_s_number() {
    let r = parse(&reference()).expect("reads");
    let named = |id: &str, n: u32| {
        let mut r = r.clone();
        r.test.id = id.to_string();
        r.run.number = n;
        document_name(&r)
    };
    assert_eq!(named("CHK-012", 1), "CHK-012-0001.pdf");
    assert_eq!(named("T", 10000), "T-10000.pdf");
    assert_eq!(named("a/b\\c:d*e?f\"g<h>i|j\u{7}k", 12), "a_b_c_d_e_f_g_h_i_j_k-0012.pdf");
    assert_eq!(named("Válvula 3", 2), "Válvula 3-0002.pdf");
}

#[test]
fn a_page_s_head_names_an_id_whole_to_64_characters_and_cut_past_them() {
    let dir = scratch();
    kept(dir.path());
    let id64 = "A".repeat(63) + "é";
    let long = id64.clone() + "Z".repeat(1000).as_str();
    for (id, head) in [(id64.clone(), id64.clone()), (long.clone(), id64.clone() + "…")] {
        std::fs::write(dir.path().join("report.toml"), reference().replacen("id = \"CHK-012\"", &format!("id = \"{id}\""), 1)).expect("the report");
        let doc = document(&record::read(dir.path(), "r").expect("reads"));
        assert_eq!(doc["header"][0], format!("{head} · run 1"));
        assert_eq!(doc["blocks"][1]["text"], format!("{id}: Destination 4 full, items come round"), "the body names it whole");
    }
}
