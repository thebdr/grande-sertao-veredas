//! A test run and its report (C-257), the model alone: comissionador's output read as its
//! reference (`docs/comissionador-output.md`) states it, the reference's own JSON blocks read
//! through it; a format or version not known refused; an event not known skipped; a run's lines
//! folded into the rows a person follows.

use veredas_oficina::run::{Change, Problem, Refusal, Row, Run, Writes, read_change, read_report, read_writes};

/// The JSON blocks of the reference's section headed `heading`, in order.
fn blocks(heading: &str) -> Vec<String> {
    let doc = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/comissionador-output.md")).expect("the reference");
    let start = doc.find(heading).unwrap_or_else(|| panic!("no section {heading}"));
    let section = &doc[start..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |i| i + 3)];
    section.split("```json\n").skip(1).map(|b| b.split("\n```").next().expect("a block").to_string()).collect()
}

#[test]
fn the_reference_s_gated_writes_read_as_listed_problems_and_a_refusal() {
    let b = blocks("## The gated writes");
    assert_eq!(b.len(), 3, "{b:?}");
    let listed = read_writes(&b[0]).expect("listed");
    assert_eq!(
        listed,
        Writes::Listed {
            test: "T".into(),
            session: "the press hall".into(),
            writes: vec!["write plc_main.run := 1".into(), "send sorter.command(code: 0)".into()],
            replies: vec!["sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")".into()],
            fingerprint: Some("5f0c3a1e9b7d24c6a8e1f03b6d92c4a7".into()),
            project_arms: false,
        }
    );
    assert!(listed.asks(), "writes, a fingerprint, a switch the project does not arm");
    assert_eq!(
        read_writes(&b[1]).expect("problems"),
        Writes::Problems(vec![Problem { file: "t.test".into(), line: 6, column: 15, message: "`maybe` where `pass` or `fail` was expected".into() }])
    );
    assert_eq!(read_writes(&b[2]).expect("refused"), Writes::Refused(vec![Refusal { kind: "project".into(), text: "project.toml: version 9 of `veredas-project` is not known here (this reader knows 1)".into() }]));
    // No confirmation asked: a test writing nothing, a project arming its switch itself.
    let nothing = b[0].replace("\"fingerprint\": \"5f0c3a1e9b7d24c6a8e1f03b6d92c4a7\"", "\"fingerprint\": null");
    assert!(!read_writes(&nothing).expect("listed").asks());
    let arms = b[0].replace("\"project_arms\": false", "\"project_arms\": true");
    assert!(!read_writes(&arms).expect("listed").asks());
}

#[test]
fn another_format_or_version_is_refused_and_a_shape_out_of_the_reference_too() {
    let b = blocks("## The gated writes");
    let later = b[0].replace("\"version\": 1", "\"version\": 2");
    assert_eq!(read_writes(&later), Err("`veredas-gated-writes` version 2 is not `veredas-gated-writes` version 1: this Oficina reads that one alone".to_string()));
    assert!(read_writes(&b[0].replace("veredas-gated-writes", "veredas-run-events")).is_err());
    assert!(read_writes(&b[0].replace("\"writes\": [", "\"writes\": [3, ")).is_err(), "a write that is no text");
    assert!(read_writes("not json").is_err());
    let mut run = Run::default();
    run.take(&blocks("## A run's events")[0].replace("\"version\": 1", "\"version\": 7"));
    assert!(run.error.as_deref().is_some_and(|e| e.contains("version 7")), "{run:?}");
    run.take("{\"event\": \"kept\", \"folder\": \"x\"}");
    assert_eq!(run.kept, None, "not followed past a refused format");
}

#[test]
fn the_reference_s_run_events_fold_into_the_rows_a_person_follows() {
    let b = blocks("## A run's events");
    let mut run = Run::default();
    // The format line, the instance, the library's events as the reference orders them.
    for line in &b[..9] {
        run.take(line);
    }
    assert_eq!(run.error, None);
    assert_eq!(run.started, Some(("w.test".into(), "project.toml".into(), "live".into())));
    let instance = run.instance.clone().expect("the instance");
    assert_eq!((instance.process, instance.started_here, instance.edited, instance.armed_by_project), (4242, true, false, false));
    assert_eq!(
        run.rows,
        [
            Row { kind: "step", step: "w".into(), attempt: 1, text: String::new(), state: "pass".into(), detail: "plc_main.run := 1: Good".into(), moments: "2026-12-09 19:20:01.120 – 2026-12-09 19:20:01.134".into() },
            Row { kind: "write", step: "w".into(), attempt: 1, text: "plc_main.run := 1".into(), state: "done".into(), detail: "Good".into(), moments: String::new() },
            Row { kind: "criterion", step: "c".into(), attempt: 1, text: "plc_main.level < 5".into(), state: "pass".into(), detail: "plc_main.level = 0.9".into(), moments: String::new() },
            Row { kind: "report", step: "r".into(), attempt: 1, text: "plc_main.level = 0.9".into(), state: "value".into(), detail: String::new(), moments: String::new() },
        ]
    );
    assert_eq!(run.ended, Some(("passed".into(), Some("r".into()), "the run passed its last step".into())));
    assert_eq!(run.kept.as_deref(), Some("runs/t/0001"));
    // Not kept, refused with a confirmation's writes, problems.
    run.take(&b[9]);
    assert_eq!(run.not_kept.as_deref(), Some("runs/t/0001: Permission denied (os error 13)"));
    let mut refused = Run::default();
    refused.take(&b[0]);
    refused.take(&b[10]);
    let (reasons, confirm) = refused.refused.clone().expect("refused");
    assert_eq!(reasons[0].kind, "confirmation");
    assert!(reasons[0].text.contains("5f0c3a1e9b7d24c6a8e1f03b6d92c4a7"));
    match confirm {
        Some(Writes::Listed { writes, replies, fingerprint, .. }) => {
            assert_eq!(writes, ["write plc_main.run := 1"]);
            assert_eq!(replies.len(), 1);
            assert_eq!(fingerprint.as_deref(), Some("5f0c3a1e9b7d24c6a8e1f03b6d92c4a7"));
        }
        other => panic!("{other:?}"),
    }
    let mut problems = Run::default();
    problems.take(&b[0]);
    problems.take(&b[11]);
    assert_eq!(problems.problems.len(), 1);
    assert_eq!(problems.problems[0].to_string(), "t.test:6:15: `maybe` where `pass` or `fail` was expected");
}

#[test]
fn a_step_begun_and_not_ended_is_under_way_and_one_stopped_inside_says_so() {
    let b = blocks("## A run's events");
    let mut run = Run::default();
    run.take(&b[0]);
    run.take(&b[2]);
    assert_eq!(run.rows[0].state, "under way");
    assert_eq!(run.rows[0].moments, "2026-12-09 19:20:01.120");
    // Stopped inside it: the outcome null.
    run.take(&b[4].replace("\"outcome\": \"pass\"", "\"outcome\": null"));
    assert_eq!(run.rows[0].state, "stopped");
    // A second attempt is a row of its own; an event not known is skipped.
    run.take(&b[2].replace("\"attempt\": 1", "\"attempt\": 2"));
    run.take("{\"event\": \"a_later_event\", \"x\": 1}");
    assert_eq!(run.error, None);
    assert_eq!(run.rows.iter().map(|r| (r.attempt, r.state.as_str())).collect::<Vec<_>>(), [(1, "stopped"), (2, "under way")]);
    // A write refused before it left, and one sent with no answer done.
    run.take(&b[3].replace("\"sent\": true", "\"sent\": false").replace("\"ok\": true", "\"ok\": false"));
    run.take(&b[3].replace("\"ok\": true", "\"ok\": false"));
    assert_eq!(run.rows[2..].iter().map(|r| r.state.as_str()).collect::<Vec<_>>(), ["not sent", "not done"]);
    // The process ended inside a step, no line for its end: the step stopped.
    let mut cut = Run::default();
    cut.take(&b[0]);
    cut.take(&b[2]);
    cut.finish();
    assert_eq!(cut.rows[0].state, "stopped");
    // A note reported.
    run.take(&b[6].replace("\"note\": false", "\"note\": true"));
    assert_eq!(run.rows.last().map(|r| r.state.as_str()), Some("note"));
}

#[test]
fn the_reference_s_record_change_reads_as_changed_and_refused() {
    let b = blocks("## A record noted or signed");
    assert_eq!(
        read_change(&b[0]).expect("changed"),
        Change::Changed {
            folder: "runs/t/0001".into(),
            note: "Destination 4 held full throughout.".into(),
            signatures: vec![("tester".into(), "Ana Lima".into(), "2026-12-09 19:40:12.004".into())],
            awaiting: vec!["witness".into()],
            standing: "awaiting witness".into(),
        }
    );
    assert_eq!(read_change(&b[1]).expect("refused"), Change::Refused(vec![Refusal { kind: "signed".into(), text: "runs/t/0001: the report is signed, so it is frozen: a correction is a new run".into() }]));
    assert!(read_change(&b[0].replace("\"version\": 1", "\"version\": 2")).is_err());
}

#[test]
fn an_event_out_of_the_reference_s_shape_stops_the_reading_there() {
    let b = blocks("## A run's events");
    for bad in [b[4].replace(", \"to\": \"2026-12-09 19:20:01.134\"", ""), b[3].replace("\"sent\": true", "\"sent\": \"yes\"")] {
        let mut run = Run::default();
        run.take(&b[0]);
        run.take(&bad);
        assert!(run.error.is_some(), "{bad}");
        run.take(&b[8]);
        assert_eq!(run.kept, None, "not read past it: {bad}");
    }
}

#[test]
fn a_kept_report_s_standing_is_its_own_by_the_report_s_rule() {
    // A whole report, as comissionador keeps one: the full reader (C-259) judges every key.
    let report = |sign: &str, signatures: &str| {
        format!(
            "format = \"veredas-report\"\nversion = 1\nnote = \"n\"\n\n[test]\nid = \"T\"\ntitle = \"t\"\nfile = \"test.test\"\n{sign}\n[run]\nnumber = 1\nmode = \"live\"\nsession = \"s\"\nfrom = \"2026-12-09 19:40:00.000\"\nto = \"2026-12-09 19:40:01.000\"\nverdict = \"passed\"\nreason = \"r\"\n{signatures}"
        )
    };
    let standing = |sign: &str, signatures: &str| match read_report("runs/T/0001", &report(sign, signatures)).expect("read") {
        Change::Changed { standing, awaiting, .. } => (standing, awaiting),
        other => panic!("{other:?}"),
    };
    let tester = "\n[[signature]]\nrole = \"tester\"\nname = \"Ana Lima\"\nat = \"2026-12-09 19:40:12.004\"\n";
    let witness = "\n[[signature]]\nrole = \"witness\"\nname = \"Rui\"\nat = \"2026-12-09 19:41:00.000\"\n";
    let named = "sign = [\"tester\", \"witness\"]\n";
    assert_eq!(standing(named, ""), ("awaiting tester, witness".to_string(), vec!["tester".to_string(), "witness".to_string()]));
    assert_eq!(standing(named, tester), ("awaiting witness".to_string(), vec!["witness".to_string()]));
    assert_eq!(standing(named, &format!("{tester}{witness}")).0, "signed");
    assert_eq!(standing("", "").0, "unsigned");
    // At the top, as comissionador's writer puts an inline list: empty when none signed.
    let top = |line: &str| match read_report("f", &report(named, "").replacen("note = \"n\"\n", &format!("note = \"n\"\n{line}"), 1)).expect("read") {
        Change::Changed { standing, .. } => standing,
        other => panic!("{other:?}"),
    };
    assert_eq!(top("signature = []\n"), "awaiting tester, witness", "an empty list, as comissionador writes none");
    assert_eq!(top("signature = [ { role = \"tester\", name = \"A\", at = \"2026-12-09 19:40:12.004\" } ]\n"), "awaiting witness");
    assert_eq!(standing("", tester).0, "signed");
    match read_report("f", &report(named, tester)).expect("read") {
        Change::Changed { note, signatures, folder, .. } => {
            assert_eq!((note.as_str(), folder.as_str()), ("n", "f"));
            assert_eq!(signatures, [("tester".to_string(), "Ana Lima".to_string(), "2026-12-09 19:40:12.004".to_string())]);
        }
        other => panic!("{other:?}"),
    }
    assert!(read_report("f", &report(named, "").replace("version = 1", "version = 2")).is_err());
    // Written otherwise than comissionador keeps it: refused by the full reader in the reference's
    // terms (C-259), never shown.
    for (sign, signatures, why) in [
        ("sign = [\"tester\"]\n", format!("{tester}{witness}"), "a signature as `witness`: the test names `tester` to sign, each once"),
        (named, format!("{tester}{tester}"), "a signature as `tester`: the test names `tester` and `witness` to sign, each once"),
        ("", format!("{tester}{witness}"), "two signatures on a report whose test names no role to sign: the first froze it"),
        ("sign = [\"boss\"]\n", String::new(), "`test.sign` is `boss`: `tester`, `witness`"),
    ] {
        assert_eq!(read_report("f", &report(sign, &signatures)), Err(why.to_string()));
    }
    for (sign, note, what) in [("sign = \"tester\"\n", "note = \"n\"", "invalid type: string \"tester\", expected a sequence"), (named, "note = 3", "invalid type: integer `3`, expected a string")] {
        let why = read_report("f", &report(sign, "").replace("note = \"n\"", note)).expect_err(what);
        assert!(why.contains(what), "{why}");
    }
}
