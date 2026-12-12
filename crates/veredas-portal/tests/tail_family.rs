//! Log families (contract: the families clause): a rotating family resolved from its names in
//! rotation order, and followed through its rotations with zero lines lost, zero duplicated and
//! the order kept: against the bench's emitters writing the files a plant writes, and against a
//! writer that plays the rotation races a plant logger shows (a straggler landing late in the
//! retired file, torn writes, generations born inside one rescan).

mod common;

use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use common::{FamilyWriter, NamingScheme, RotateStyle, assert_exact, collect_until};
use veredas_maquinar::emit::{self, EmitterConfig, Encoding, ValueField, family_shape};
use veredas_portal::{
    ActiveMode, FamilyFile, FamilySpec, FamilyStart, FamilyTailConfig, FamilyTailSource, LineEvent, OrderKey,
    SourceError, SourceSet,
};

// ---- resolving a family ----------------------------------------------------------------------

fn touch(dir: &Path, name: &str) {
    std::fs::write(dir.join(name), b"x\n").unwrap();
}

fn names(files: &[FamilyFile]) -> Vec<&str> {
    files.iter().map(|f| f.file_name.as_str()).collect()
}

#[test]
fn unpadded_indices_sort_numerically_and_the_newest_is_active() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["app_10.log", "app_2.log", "app_1.log", "app_9.log"] {
        touch(dir.path(), n);
    }
    let spec = FamilySpec::new(dir.path(), r"app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
    let files = spec.resolve().unwrap();
    assert_eq!(names(&files), vec!["app_1.log", "app_2.log", "app_9.log", "app_10.log"]);
    assert_eq!(files.iter().map(|f| f.is_active).collect::<Vec<_>>(), [false, false, false, true]);
    assert_eq!(files[3].key, OrderKey { date: None, idx: Some(10) });
    assert_eq!(files[0].path, dir.path().join("app_1.log"));
}

#[test]
fn dated_files_sort_chronologically_and_date_plus_index_by_date_then_index() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["sys-2026-07-15.log", "sys-2026-01-20.log", "sys-2026-07-01.log"] {
        touch(dir.path(), n);
    }
    let spec =
        FamilySpec::new(dir.path(), r"sys-(?P<date>\d{4}-\d{2}-\d{2})\.log", Some("%Y-%m-%d"), ActiveMode::NewestByOrder)
            .unwrap();
    assert_eq!(names(&spec.resolve().unwrap()), vec!["sys-2026-01-20.log", "sys-2026-07-01.log", "sys-2026-07-15.log"]);

    let dir = tempfile::tempdir().unwrap();
    for n in ["m_20260717_3.log", "m_20260716_12.log", "m_20260717_10.log", "m_20260716_2.log"] {
        touch(dir.path(), n);
    }
    let spec =
        FamilySpec::new(dir.path(), r"m_(?P<date>\d{8})_(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder)
            .unwrap();
    assert_eq!(
        names(&spec.resolve().unwrap()),
        vec!["m_20260716_2.log", "m_20260716_12.log", "m_20260717_3.log", "m_20260717_10.log"]
    );
}

#[test]
fn full_datetime_stamps_parse_and_a_date_alone_is_midnight() {
    let spec = FamilySpec::new("unused", r"t_(?P<date>\d{8}_\d{6})\.log", Some("%Y%m%d_%H%M%S"), ActiveMode::NewestByOrder)
        .unwrap();
    let key = spec.parse_key("t_20260717_143005.log").unwrap();
    assert_eq!(key.date.unwrap().to_string(), "2026-07-17 14:30:05");
    assert_eq!(key.idx, None);
    let spec = FamilySpec::new("unused", r"d_(?P<date>\d{8})\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    assert_eq!(spec.parse_key("d_20260717.log").unwrap().date.unwrap().to_string(), "2026-07-17 00:00:00");
    assert_eq!(spec.parse_key("other.log"), None);
}

#[test]
fn fixed_mode_lists_the_active_file_last_and_marked() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["current.log", "retired_2026-07-15.log", "retired_2026-07-16.log"] {
        touch(dir.path(), n);
    }
    let spec = FamilySpec::new(
        dir.path(),
        r"retired_(?P<date>\d{4}-\d{2}-\d{2})\.log",
        Some("%Y-%m-%d"),
        ActiveMode::Fixed("current.log".into()),
    )
    .unwrap();
    let files = spec.resolve().unwrap();
    assert_eq!(names(&files), vec!["retired_2026-07-15.log", "retired_2026-07-16.log", "current.log"]);
    assert!(files.last().unwrap().is_active);
    assert_eq!(files.iter().filter(|f| f.is_active).count(), 1);
    assert_eq!(files[2].key, OrderKey::NONE);
}

#[test]
fn fixed_mode_without_the_active_file_lists_only_the_retirees() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "retired_1.log");
    let spec = FamilySpec::new(dir.path(), r"retired_(?P<idx>\d+)\.log", None, ActiveMode::Fixed("current.log".into())).unwrap();
    let files = spec.resolve().unwrap();
    assert_eq!(names(&files), vec!["retired_1.log"]);
    assert!(!files[0].is_active);
}

#[test]
fn non_members_are_excluded_and_the_match_is_the_whole_name() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["app_1.log", "notes.txt", "app_x.log", "xapp_2.logx"] {
        touch(dir.path(), n);
    }
    std::fs::create_dir(dir.path().join("app_3.log")).unwrap(); // a folder of a member's name
    let spec = FamilySpec::new(dir.path(), r"app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
    assert_eq!(names(&spec.resolve().unwrap()), vec!["app_1.log"]);
}

#[test]
fn an_unparseable_date_token_degrades_to_none_and_sorts_first() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["d_99999999.log", "d_20260717.log"] {
        touch(dir.path(), n);
    }
    let spec = FamilySpec::new(dir.path(), r"d_(?P<date>\d{8})\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    let files = spec.resolve().unwrap();
    assert_eq!(names(&files), vec!["d_99999999.log", "d_20260717.log"]);
    assert_eq!(files[0].key, OrderKey::NONE);
    assert!(files[1].key.date.is_some());
}

#[test]
fn a_recursive_scan_matches_relative_paths_orders_across_subfolders_and_keeps_same_names_apart() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["01", "02", "02/deep"] {
        std::fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    touch(dir.path(), "f_0.log");
    touch(&dir.path().join("01"), "f_1.log");
    touch(&dir.path().join("02"), "f_2.log");
    touch(&dir.path().join("01"), "f_3.log");
    touch(&dir.path().join("02/deep"), "f_9.log");
    touch(&dir.path().join("01"), "notes.txt");
    let spec = FamilySpec::new(dir.path(), r"(?:[^/]+/)*f_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder)
        .unwrap()
        .with_recursive(true);
    assert!(spec.recursive());
    let files = spec.resolve().unwrap();
    assert_eq!(names(&files), vec!["f_0.log", "01/f_1.log", "02/f_2.log", "01/f_3.log", "02/deep/f_9.log"]);
    assert!(files.last().unwrap().is_active);
    assert_eq!(files[4].path, dir.path().join("02").join("deep").join("f_9.log"));
    // The same spec without the flag sees the flat folder alone.
    let flat = FamilySpec::new(dir.path(), r"(?:[^/]+/)*f_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
    assert_eq!(names(&flat.resolve().unwrap()), vec!["f_0.log"]);
    // A pattern confined to a subtree.
    let one = FamilySpec::new(dir.path(), r"01/f_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap().with_recursive(true);
    assert_eq!(names(&one.resolve().unwrap()), vec!["01/f_1.log", "01/f_3.log"]);
    // The same file name in two folders stays two members.
    touch(&dir.path().join("01"), "x.log");
    touch(&dir.path().join("02"), "x.log");
    let same = FamilySpec::new(dir.path(), r"\d+/x\.log", None, ActiveMode::NewestByOrder).unwrap().with_recursive(true);
    let mut got = names(&same.resolve().unwrap()).into_iter().map(String::from).collect::<Vec<_>>();
    got.sort();
    assert_eq!(got, vec!["01/x.log", "02/x.log"]);
}

#[test]
fn a_date_group_and_its_format_come_together_and_a_bad_pattern_is_refused() {
    let err = FamilySpec::new("x", r"(?P<date>\d+)\.log", None, ActiveMode::NewestByOrder).err().unwrap();
    assert_eq!(err.to_string(), r"family spec: pattern `(?P<date>\d+)\.log` captures (?P<date>…) but no date format was given");
    let err = FamilySpec::new("x", r"plain\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).err().unwrap();
    assert_eq!(err.to_string(), r"family spec: date format `%Y%m%d` given but pattern `plain\.log` has no (?P<date>…) group");
    assert!(matches!(FamilySpec::new("x", r"(broken", None, ActiveMode::NewestByOrder), Err(SourceError::Pattern(_))));
}

#[test]
fn keyless_members_order_by_mtime_then_name_and_a_missing_folder_is_an_io_error() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "b.log");
    touch(dir.path(), "a.log");
    let spec = FamilySpec::new(dir.path(), r"[ab]\.log", None, ActiveMode::NewestByOrder).unwrap();
    let files = spec.resolve().unwrap();
    assert_eq!(files.len(), 2);
    let mut sorted = names(&files);
    sorted.sort();
    assert_eq!(sorted, vec!["a.log", "b.log"]);

    let missing = FamilySpec::new(dir.path().join("nope"), r".*", None, ActiveMode::NewestByOrder).unwrap();
    match missing.resolve() {
        Err(SourceError::Io { path, .. }) => assert_eq!(path, dir.path().join("nope")),
        other => panic!("expected an I/O error naming the folder, got {other:?}"),
    }
}

// ---- following a family through its rotations -------------------------------------------------

const DONE: &str = "DONE";
const ATTACH: &str = "ATTACH";

struct Scenario {
    name: &'static str,
    scheme: NamingScheme,
    active_mode: ActiveMode,
    pattern: &'static str,
    rotate_style: RotateStyle,
    split_writes: bool,
    total_lines: u64,
    cap_bytes: u64,
    /// The writer's pacing: a 1 ms pause every N lines (0 is flat out).
    breath_every: u64,
    cfg: FamilyTailConfig,
}

fn indexed_scheme() -> (NamingScheme, ActiveMode, &'static str) {
    (NamingScheme::Indexed { prefix: "syn_".into() }, ActiveMode::NewestByOrder, r"syn_(?P<idx>\d+)\.log")
}

fn fixed_scheme() -> (NamingScheme, ActiveMode, &'static str) {
    (
        NamingScheme::Fixed { active: "current.log".into(), retired_prefix: "old_".into() },
        ActiveMode::Fixed("current.log".into()),
        r"old_(?P<idx>\d+)\.log",
    )
}

fn first_file_name(scheme: &NamingScheme) -> String {
    match scheme {
        NamingScheme::Indexed { prefix } => format!("{prefix}1.log"),
        NamingScheme::Fixed { active, .. } => active.clone(),
    }
}

fn cfg(poll_ms: u64, rescan_ms: u64, grace_ms: u64) -> FamilyTailConfig {
    FamilyTailConfig {
        poll_interval: Duration::from_millis(poll_ms),
        rescan_interval: Duration::from_millis(rescan_ms),
        drain_grace: Duration::from_millis(grace_ms),
        use_notify: None,
        start: FamilyStart::ActiveBegin,
    }
}

fn spawn_tail(
    dir: &Path,
    pattern: &str,
    active_mode: ActiveMode,
    cfg: FamilyTailConfig,
    name: &'static str,
) -> (SourceSet, Receiver<LineEvent>) {
    let spec = FamilySpec::new(dir, pattern, None, active_mode).unwrap();
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("fam", name, spec, cfg))).unwrap();
    (set, rx)
}

fn run_writer(
    dir: &Path,
    scheme: NamingScheme,
    cap_bytes: u64,
    rotate_style: RotateStyle,
    split_writes: bool,
    total_lines: u64,
    breath_every: u64,
) -> std::thread::JoinHandle<u32> {
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        let mut w = FamilyWriter::new(dir, scheme, cap_bytes);
        w.rotate_style = rotate_style;
        w.split_writes = split_writes;
        for n in 0..total_lines {
            w.write_line(&format!("L{n:06}"));
            if breath_every > 0 && n % breath_every == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        w.write_line(DONE);
        let generations = w.generations_finished();
        w.finish();
        generations
    })
}

fn expected_sequence(total: u64) -> Vec<String> {
    (0..total).map(|n| format!("L{n:06}")).chain(std::iter::once(DONE.to_string())).collect()
}

/// Drive one scenario end to end and hand back every received line.
fn run_scenario(s: Scenario) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    // The attach handshake: the first file exists with a sentinel line before the tail starts,
    // and the writer starts only after the tail emitted the sentinel, so the attach provably
    // precedes the first real line however fast the writer rotates.
    std::fs::write(dir.path().join(first_file_name(&s.scheme)), b"ATTACH\r\n").unwrap();
    let (set, rx) = spawn_tail(dir.path(), s.pattern, s.active_mode.clone(), s.cfg.clone(), s.name);
    let attach = rx.recv_timeout(Duration::from_secs(30)).expect("the tail never emitted the attach sentinel");
    assert_eq!(attach.line, ATTACH);

    let writer = run_writer(dir.path(), s.scheme.clone(), s.cap_bytes, s.rotate_style, s.split_writes, s.total_lines, s.breath_every);
    let collected: Vec<String> = collect_until(&rx, DONE, Duration::from_secs(120)).into_iter().map(|e| e.line).collect();
    let generations = writer.join().expect("the writer panicked");
    assert!(generations >= 3, "{}: the scenario is too tame, only {generations} generations finished", s.name);
    set.stop_all();
    collected
}

#[test]
fn indexed_clean_rotation_loses_nothing() {
    let (scheme, active_mode, pattern) = indexed_scheme();
    let total = 5_000;
    let collected = run_scenario(Scenario {
        name: "indexed/clean",
        scheme,
        active_mode,
        pattern,
        rotate_style: RotateStyle::CleanClose,
        split_writes: false,
        total_lines: total,
        cap_bytes: 2_000,
        breath_every: 50,
        cfg: cfg(10, 25, 60),
    });
    assert_exact("indexed/clean", &collected, &expected_sequence(total));
}

#[test]
fn indexed_straggler_and_split_writes_lose_nothing() {
    let (scheme, active_mode, pattern) = indexed_scheme();
    let total = 3_000;
    let collected = run_scenario(Scenario {
        name: "indexed/straggler+split",
        scheme,
        active_mode,
        pattern,
        rotate_style: RotateStyle::LateFinalWrite,
        split_writes: true,
        total_lines: total,
        cap_bytes: 1_500,
        breath_every: 40,
        cfg: cfg(10, 25, 400), // the grace must comfortably exceed the straggle delay, under a loaded suite too
    });
    assert_exact("indexed/straggler+split", &collected, &expected_sequence(total));
}

#[test]
fn indexed_generation_bursts_faster_than_the_rescan_lose_nothing() {
    let (scheme, active_mode, pattern) = indexed_scheme();
    let total = 3_000;
    let collected = run_scenario(Scenario {
        name: "indexed/burst",
        scheme,
        active_mode,
        pattern,
        rotate_style: RotateStyle::CleanClose,
        split_writes: false,
        total_lines: total,
        // Tiny caps, a flat-out writer and a slow rescan: several generations are born inside
        // one rescan window, the missed-generation catch-up path.
        cap_bytes: 250,
        breath_every: 0,
        cfg: cfg(15, 80, 60),
    });
    assert_exact("indexed/burst", &collected, &expected_sequence(total));
}

#[test]
fn fixed_name_clean_rotation_loses_nothing() {
    let (scheme, active_mode, pattern) = fixed_scheme();
    let total = 2_000;
    let collected = run_scenario(Scenario {
        name: "fixed/clean",
        scheme,
        active_mode,
        pattern,
        rotate_style: RotateStyle::CleanClose,
        split_writes: false,
        total_lines: total,
        cap_bytes: 1_500,
        breath_every: 50,
        cfg: cfg(10, 25, 60),
    });
    assert_exact("fixed/clean", &collected, &expected_sequence(total));
}

#[test]
fn fixed_name_straggler_into_the_renamed_file_loses_nothing() {
    let (scheme, active_mode, pattern) = fixed_scheme();
    let total = 1_500;
    let collected = run_scenario(Scenario {
        name: "fixed/straggler",
        scheme,
        active_mode,
        pattern,
        rotate_style: RotateStyle::LateFinalWrite,
        split_writes: true,
        total_lines: total,
        cap_bytes: 1_200,
        breath_every: 40,
        cfg: cfg(10, 25, 400), // the grace must comfortably exceed the straggle delay, under a loaded suite too
    });
    assert_exact("fixed/straggler", &collected, &expected_sequence(total));
}

#[test]
fn fixed_name_generation_bursts_lose_nothing() {
    let (scheme, active_mode, pattern) = fixed_scheme();
    let total = 2_000;
    let collected = run_scenario(Scenario {
        name: "fixed/burst",
        scheme,
        active_mode,
        pattern,
        rotate_style: RotateStyle::CleanClose,
        split_writes: false,
        total_lines: total,
        cap_bytes: 250,
        breath_every: 0,
        cfg: cfg(15, 80, 60),
    });
    assert_exact("fixed/burst", &collected, &expected_sequence(total));
}

/// A family whose first file appears only after the tail attached is all new content, the
/// generations that retire before the rescan notices them included.
#[test]
fn a_family_born_after_attach_is_captured_whole_in_both_modes() {
    for (scheme, active_mode, pattern, name) in [
        {
            let (s, a, p) = fixed_scheme();
            (s, a, p, "fixed/born-after-attach")
        },
        {
            let (s, a, p) = indexed_scheme();
            (s, a, p, "indexed/born-after-attach")
        },
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (set, rx) = spawn_tail(dir.path(), pattern, active_mode, cfg(10, 40, 60), "born");
        // Ample time for the first (empty) resolve, whatever the scheduler is doing.
        std::thread::sleep(Duration::from_millis(1500));
        let total = 300;
        let writer = run_writer(dir.path(), scheme, 400, RotateStyle::CleanClose, false, total, 0);
        let collected: Vec<String> = collect_until(&rx, DONE, Duration::from_secs(60)).into_iter().map(|e| e.line).collect();
        let generations = writer.join().expect("the writer panicked");
        assert!(generations >= 3, "only {generations} generations finished");
        set.stop_all();
        assert_exact(name, &collected, &expected_sequence(total));
    }
}

/// A family that predates the session: its retirees are history, only the active file is
/// followed, from its end or its beginning as configured.
#[test]
fn a_preexisting_family_is_followed_from_the_active_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = FamilyWriter::new(dir.path(), NamingScheme::Indexed { prefix: "pre_".into() }, 60);
    for n in 0..30 {
        w.write_line(&format!("H{n:03}"));
    }
    assert!(w.generations_finished() >= 3);
    // The active file holds the lines since the last rotation.
    let active = std::fs::read_to_string(w.active_path()).unwrap();
    let active_lines: Vec<String> = active.lines().map(String::from).collect();

    for (start, expect_history) in [(FamilyStart::ActiveBegin, true), (FamilyStart::ActiveEnd, false)] {
        let spec = FamilySpec::new(dir.path(), r"pre_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
        let (mut set, rx) = SourceSet::new();
        let mut c = cfg(10, 25, 60);
        c.start = start;
        set.spawn(Box::new(FamilyTailSource::new("fam", "pre", spec, c))).unwrap();
        if expect_history {
            for expected in &active_lines {
                assert_eq!(&rx.recv_timeout(Duration::from_secs(10)).unwrap().line, expected);
            }
        }
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "history leaked");
        w.write_line("NEW");
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap().line, "NEW");
        set.stop_all();
    }
    w.finish();
}

// ---- the bench's emitters: the files a plant writes --------------------------------------------

fn emitter(name: &str, file: &str, max_lines: u64, encoding: Encoding) -> EmitterConfig {
    EmitterConfig {
        name: name.into(),
        template: "{ts} SCAN code={code} weight={weight}".into(),
        ts_format: "%Y-%m-%d %H:%M:%S%.3f".into(),
        values: vec![
            ValueField { name: "code".into(), low: 1000.0, high: 9999.0, decimals: 0 },
            ValueField { name: "weight".into(), low: 0.1, high: 30.0, decimals: 2 },
        ],
        interval_ms: 1,
        file: file.into(),
        max_lines,
        encoding,
        seed: Some(7),
    }
}

/// Every line of every file of the family on disk, in family order, decoded per the encoding.
fn lines_on_disk(spec: &FamilySpec, encoding: Encoding) -> Vec<String> {
    let mut out = Vec::new();
    for f in spec.resolve().unwrap() {
        let bytes = std::fs::read(&f.path).unwrap();
        let text = match encoding {
            Encoding::Utf8 => String::from_utf8(bytes).unwrap(),
            Encoding::Utf16le => {
                assert_eq!(&bytes[..2], &[0xFF, 0xFE], "{}: a byte-order mark first", f.file_name);
                let units: Vec<u16> = bytes[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                String::from_utf16(&units).unwrap()
            }
        };
        out.extend(text.lines().map(String::from));
    }
    out
}

/// The bench's emitter rotates on a line count into dated, indexed names; the family spec is the
/// emitter's own `family_shape`, and the tail, attached before the first file, follows every
/// rotation: what it emitted is exactly what is on disk, in order, with nothing lost or doubled.
fn follow_the_emitter(encoding: Encoding, file: &str, max_lines: u64, run_for: Duration) {
    let dir = tempfile::tempdir().unwrap();
    let shape = family_shape(file).expect("the pattern has a family shape");
    let spec = FamilySpec::new(dir.path(), &shape.regex, Some(&shape.date_format), ActiveMode::NewestByOrder).unwrap();
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("plant", "plant", spec.clone(), cfg(10, 25, 60)))).unwrap();
    std::thread::sleep(Duration::from_millis(300));

    let handle = emit::spawn(emitter("plant", file, max_lines, encoding), dir.path().to_path_buf(), 0).unwrap();
    std::thread::sleep(run_for);
    handle.join();
    let status = emit::spawn(emitter("probe", "probe_%Y.log", 0, Encoding::Utf8), dir.path().join("probe"), 1).unwrap();
    status.join();
    let on_disk = lines_on_disk(&spec, encoding);
    let files = spec.resolve().unwrap();
    assert!(files.len() >= 3, "the emitter rotated at least twice: {}", files.len());
    assert!(on_disk.len() as u64 >= max_lines * 2, "{} lines written", on_disk.len());

    let mut got: Vec<String> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    while got.len() < on_disk.len() {
        let remaining = deadline.checked_duration_since(Instant::now()).unwrap_or_else(|| {
            panic!("timed out at {}/{} lines (last {:?})", got.len(), on_disk.len(), got.last())
        });
        match rx.recv_timeout(remaining.min(Duration::from_secs(5))) {
            Ok(ev) => {
                assert_eq!(ev.seq, got.len() as u64, "the sequence is dense");
                got.push(ev.line);
            }
            Err(e) => panic!("stalled at {}/{}: {e:?}", got.len(), on_disk.len()),
        }
    }
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "more lines than the files hold");
    assert_exact(&format!("emitter/{}", encoding.label()), &got, &on_disk);
    for (_, r) in set.stop_all() {
        r.unwrap();
    }
}

#[test]
fn the_bench_emitter_rotating_on_a_line_count_is_followed_whole_in_utf8() {
    follow_the_emitter(Encoding::Utf8, "%Y%m%d_scanner{n}.log", 40, Duration::from_millis(1500));
}

#[test]
fn the_bench_emitter_rotating_on_a_line_count_is_followed_whole_in_utf16() {
    follow_the_emitter(Encoding::Utf16le, "%d%m%Y_Trace{n}.txt", 25, Duration::from_millis(1200));
}

/// The emitter's family shape resolves exactly the names the emitter writes, in the order it
/// wrote them, with the date read back: the bench's shape and the gateway's reader agree.
#[test]
fn the_emitter_s_family_shape_resolves_its_files_in_rotation_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = "%Y%m%d_scanner{n}.log";
    let handle = emit::spawn(emitter("s", file, 5, Encoding::Utf8), dir.path().to_path_buf(), 0).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    handle.join();
    let shape = family_shape(file).unwrap();
    assert_eq!(shape.regex, r"(?P<date>\d{4}\d{2}\d{2})_scanner(?P<idx>\d+)\.log");
    assert_eq!(shape.date_format, "%Y%m%d");
    let spec = FamilySpec::new(dir.path(), &shape.regex, Some(&shape.date_format), ActiveMode::NewestByOrder).unwrap();
    let files = spec.resolve().unwrap();
    assert!(files.len() >= 3, "{files:?}");
    let today = chrono::Local::now().date_naive();
    for (i, f) in files.iter().enumerate() {
        assert_eq!(f.key.idx, Some(i as u64 + 1), "{}", f.file_name);
        assert_eq!(f.key.date.unwrap().date(), today, "{}", f.file_name);
        assert_eq!(f.is_active, i + 1 == files.len());
    }
    // Every file but the active one holds exactly the rotation count.
    for f in &files[..files.len() - 1] {
        assert_eq!(std::fs::read_to_string(&f.path).unwrap().lines().count(), 5, "{}", f.file_name);
    }
}

// ---- the start's attach, the keys, the hours ---------------------------------------------------

fn from_the_end() -> FamilyTailConfig {
    FamilyTailConfig { start: FamilyStart::ActiveEnd, ..cfg(25, 50, 60) }
}

/// A family's start returns once its folder has been listed, so a line written to the active file
/// right after it is read, never taken as history.
#[test]
fn a_family_start_returns_attached_so_a_line_written_right_after_is_read() {
    for i in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("app_1.log"), "old\n").unwrap();
        std::fs::write(dir.path().join("app_2.log"), "history\n").unwrap();
        let spec = FamilySpec::new(dir.path(), r"app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new("f", "family", spec, from_the_end()))).unwrap();
        let mut f = std::fs::OpenOptions::new().append(true).open(dir.path().join("app_2.log")).unwrap();
        std::io::Write::write_all(&mut f, b"new\n").unwrap();
        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|e| panic!("round {i}: {e:?}"));
        assert_eq!(ev.line, "new", "round {i}");
        set.stop_all();
    }
}

/// A keyless pattern lists its members by modification time, then name; following it is refused:
/// a family is followed by its keys, and without them no rotation order holds against a straggler.
#[test]
fn a_keyless_family_is_listed_by_time_then_name_and_refused_for_following() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "b.log");
    touch(dir.path(), "a.log");
    let older = std::time::SystemTime::now() - Duration::from_secs(60);
    std::fs::File::options().write(true).open(dir.path().join("b.log")).unwrap().set_modified(older).unwrap();
    let spec = FamilySpec::new(dir.path(), r"[ab]\.log", None, ActiveMode::NewestByOrder).unwrap();
    let files = spec.resolve().unwrap();
    assert_eq!(names(&files), ["b.log", "a.log"], "the older first, whatever the names");
    assert!(files[1].is_active);
    // The same time: the name decides.
    std::fs::File::options().write(true).open(dir.path().join("a.log")).unwrap().set_modified(older).unwrap();
    assert_eq!(names(&spec.resolve().unwrap()), ["a.log", "b.log"]);
    // Following needs a key: refused by text, no worker started.
    assert!(!spec.keyed());
    let (mut set, _rx) = SourceSet::new();
    let err = set.spawn(Box::new(FamilyTailSource::new("k", "keyless", spec, from_the_end()))).err().expect("refused").to_string();
    assert_eq!(
        err,
        "family spec: the pattern has neither a `date` nor an `idx` group: a family is followed by its keys, and one without them has no rotation order to follow (a listing orders it by modification time, then name)"
    );
    assert!(set.handles().is_empty());
}

/// The emitter's hourly shape: an hour without its minutes reads back as the start of the hour,
/// so the next hour outranks every index of the one before, and its first file is followed; a
/// pattern whose date is not one run has no shape.
#[test]
fn an_hourly_shape_orders_the_hours_and_the_next_hour_is_followed() {
    use chrono::TimeZone;
    let dir = tempfile::tempdir().unwrap();
    let pattern = "trace_%Y%m%d_%H_{n}.log";
    let shape = family_shape(pattern).unwrap();
    assert_eq!((shape.regex.as_str(), shape.date_format.as_str()), (r"trace_(?P<date>\d{4}\d{2}\d{2}_\d{2})_(?P<idx>\d+)\.log", "%Y%m%d_%H"));
    let spec = FamilySpec::new(dir.path(), &shape.regex, Some(&shape.date_format), ActiveMode::NewestByOrder).unwrap();
    let ten = chrono::Local.with_ymd_and_hms(2026, 11, 8, 10, 15, 0).unwrap();
    let eleven = ten + chrono::Duration::minutes(50);
    let at_ten: Vec<String> = (1..=3).map(|i| emit::file_name_for(pattern, &ten, i).unwrap()).collect();
    let at_eleven = emit::file_name_for(pattern, &eleven, 1).unwrap();
    let key = |n: &str| spec.parse_key(n).unwrap();
    assert_eq!(key(&at_eleven).date, Some(chrono::NaiveDate::from_ymd_opt(2026, 11, 8).unwrap().and_hms_opt(11, 0, 0).unwrap()));
    assert!(key(&at_eleven) > key(&at_ten[2]), "{:?} over {:?}", key(&at_eleven), key(&at_ten[2]));
    for n in &at_ten {
        std::fs::write(dir.path().join(n), format!("{n}\n")).unwrap();
    }
    assert_eq!(names(&spec.resolve().unwrap()), at_ten.iter().map(String::as_str).collect::<Vec<_>>());
    // Followed from the end of the active ten o'clock file, the next hour's first file is read.
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("h", "hourly", spec, from_the_end()))).unwrap();
    std::fs::write(dir.path().join(&at_eleven), "H11_1\n").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap().line, "H11_1");
    set.stop_all();
    assert!(family_shape("%Y_x{n}_%m%d.log").is_none(), "two runs of date specifiers have no shape");
}

/// A name carries what it carries: a year alone is its first day, a month its first, so names of
/// every granularity order on one axis with the full stamps.
#[test]
fn a_name_carries_what_it_carries_and_orders_with_the_full_stamps() {
    let dir = tempfile::tempdir().unwrap();
    let key = |pattern: &str, fmt: &str, name: &str| {
        FamilySpec::new(dir.path(), pattern, Some(fmt), ActiveMode::NewestByOrder).unwrap().parse_key(name).unwrap().date.unwrap()
    };
    let at = |y: i32, m: u32, d: u32, h: u32| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, 0, 0).unwrap();
    assert_eq!(key(r"y(?P<date>\d{4})\.log", "%Y", "y2026.log"), at(2026, 1, 1, 0));
    assert_eq!(key(r"m(?P<date>\d{6})\.log", "%Y%m", "m202611.log"), at(2026, 11, 1, 0));
    assert_eq!(key(r"h(?P<date>\d{10})\.log", "%Y%m%d%H", "h2026110813.log"), at(2026, 11, 8, 13));
    assert_eq!(key(r"s(?P<date>\d{12})\.log", "%Y%m%d%H%M", "s202611081345.log"), at(2026, 11, 8, 13) + chrono::Duration::minutes(45));
}

/// A fixed-name family whose active file is not there at the start: the folder is listed, so
/// the start returns at once, and the active, when it comes, is new content read from its start.
#[test]
fn a_fixed_active_absent_at_the_start_is_new_content_when_it_comes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("old_1.log"), "R1\n").unwrap();
    let spec = FamilySpec::new(dir.path(), r"old_(?P<idx>\d+)\.log", None, ActiveMode::Fixed("current.log".into())).unwrap();
    let (mut set, rx) = SourceSet::new();
    let started = Instant::now();
    set.spawn(Box::new(FamilyTailSource::new("f", "fixed", spec, from_the_end()))).unwrap();
    // A start waits at most 5 s for its worker's look (`ATTACH_WAIT`): sooner, it returned on the
    // listing, not on the absent active.
    assert!(started.elapsed() < Duration::from_secs(5), "the start waited {:?}, its whole bound on the worker's look", started.elapsed());
    std::fs::write(dir.path().join("current.log"), "X\n").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap().line, "X");
    set.stop_all();
}

/// The keys must separate generations: a pre-existing family on which no key parses is refused
/// by text; members whose keys tie are followed by name, the lower name history (the listing
/// breaks the tie by time), so a writer that reuses a key is not followed.
#[test]
fn keys_that_tie_are_followed_by_name_and_keys_that_never_parse_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app_b.log"), "B1\n").unwrap();
    let spec = FamilySpec::new(dir.path(), r"app_(?P<date>[a-z])\.log", None, ActiveMode::NewestByOrder);
    assert!(spec.is_err(), "a date group needs its format");
    let spec = FamilySpec::new(dir.path(), r"app_(?P<date>[a-z])\.log", Some("%Y"), ActiveMode::NewestByOrder).unwrap();
    assert!(spec.keyed());
    let (mut set, _rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("n", "none", spec, from_the_end()))).unwrap();
    let ended = set.stop_all();
    assert_eq!(
        ended[0].1.as_ref().unwrap_err().to_string(),
        "family spec: the pattern's key groups parse on no member of the family: a family is followed by its keys, and these name none (check the date format against the names)"
    );
    // A reused index: the file of the lower name ranks below the active and is history.
    let dir = tempfile::tempdir().unwrap();
    let spec = FamilySpec::new(dir.path(), r"[a-z]_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("t", "tie", spec, from_the_end()))).unwrap();
    std::fs::write(dir.path().join("b_1.log"), "B1\n").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap().line, "B1");
    std::fs::write(dir.path().join("a_1.log"), "A1\n").unwrap();
    std::fs::write(dir.path().join("a_2.log"), "A2\n").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap().line, "A2", "the tie at 1 is broken by name, and a_1 is history");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
    set.stop_all();
}

/// A twelve-hour hour without its minutes is the start of the hour too.
#[test]
fn a_twelve_hour_hour_without_minutes_is_the_start_of_the_hour() {
    let dir = tempfile::tempdir().unwrap();
    let spec = FamilySpec::new(dir.path(), r"t_(?P<date>\d{8}_\d{2}[AP]M)\.log", Some("%Y%m%d_%I%p"), ActiveMode::NewestByOrder).unwrap();
    let key = |name: &str| spec.parse_key(name).unwrap().date.unwrap();
    let at = |h: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, 8).unwrap().and_hms_opt(h, 0, 0).unwrap();
    assert_eq!((key("t_20261108_10AM.log"), key("t_20261108_11AM.log"), key("t_20261108_01PM.log")), (at(10), at(11), at(13)));
}

/// A fixed-name active born after the start may retire before the worker opens it: the family
/// is followed from the start as one born after it, with the pre-start retirees as history, so
/// every generation born since is read, in order.
#[test]
fn a_fixed_active_born_after_the_start_keeps_the_generations_that_retire_before_it_is_opened() {
    for round in 0..5 {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("old_1.log"), "R1\n").unwrap();
        let spec = FamilySpec::new(dir.path(), r"old_(?P<idx>\d+)\.log", None, ActiveMode::Fixed("current.log".into())).unwrap();
        // The watcher off, as over a share: the poll alone sees the births.
        let cfg = FamilyTailConfig { start: FamilyStart::ActiveEnd, use_notify: Some(false), ..cfg(100, 50, 60) };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new("f", "fixed", spec, cfg))).unwrap();
        for (i, line) in ["G1", "G2", "G3"].iter().enumerate() {
            std::fs::write(dir.path().join("current.log"), format!("{line}\n")).unwrap();
            if i < 2 {
                std::fs::rename(dir.path().join("current.log"), dir.path().join(format!("old_{}.log", i + 2))).unwrap();
            }
        }
        let got: Vec<String> = (0..3).map(|_| rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|e| panic!("round {round}: {e:?}")).line).collect();
        assert_eq!(got, ["G1", "G2", "G3"], "round {round}");
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "round {round}: nothing twice");
        set.stop_all();
    }
}

/// A padding modifier on the hour (`%-H`) is still an hour: the minutes are filled.
#[test]
fn a_padded_hour_specifier_still_gets_its_minutes_filled() {
    let dir = tempfile::tempdir().unwrap();
    let spec = FamilySpec::new(dir.path(), r"t_(?P<date>\d{8}_\d{1,2})\.log", Some("%Y%m%d_%-H"), ActiveMode::NewestByOrder).unwrap();
    let key = |name: &str| spec.parse_key(name).unwrap().date.unwrap();
    let at = |h: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, 8).unwrap().and_hms_opt(h, 0, 0).unwrap();
    assert_eq!((key("t_20261108_9.log"), key("t_20261108_10.log")), (at(9), at(10)));
    assert!(key("t_20261108_9.log") < key("t_20261108_10.log"));
}

/// Two rotations inside the pre-read sweep of a freshly adopted active: the sweep reads the
/// retirees older than the cursor's own file and stops at it, so the generation the cursor holds
/// comes before the ones that retired after it, every line once and in order (the inversion CI
/// met on a slow runner: a whole generation after its successor, nothing missing).
#[test]
fn a_second_rotation_inside_the_pre_read_sweep_keeps_the_order() {
    let dir = tempfile::tempdir().unwrap();
    let current = dir.path().join("current.log");
    let cfg = FamilyTailConfig { use_notify: Some(false), ..cfg(10, 40, 1500) };
    let (set, rx) = spawn_tail(dir.path(), r"old_(?P<idx>\d+)\.log", ActiveMode::Fixed("current.log".into()), cfg, "two-rotations");
    std::thread::sleep(Duration::from_millis(300));
    let until = |rx: &Receiver<LineEvent>, line: &str| -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut got = Vec::new();
        loop {
            let ev = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).unwrap_or_else(|_| panic!("timed out waiting for {line}; got {got:?}"));
            got.push(ev.line.clone());
            if ev.line == line {
                return got;
            }
        }
    };
    // Generation 1, its last line torn; then retired: the flush of the torn line marks the end of
    // the drain, and the tail then polls the missing active inside its adopt.
    std::fs::write(&current, "L000000\r\nL000001\r\nL000002").unwrap();
    let mut got = until(&rx, "L000001");
    std::fs::rename(&current, dir.path().join("old_1.log")).unwrap();
    got.extend(until(&rx, "L000002"));
    std::thread::sleep(Duration::from_millis(300));
    // Generation 2 born and retired between two looks, then generation 3 as the active: the adopt
    // opens generation 3 and its pre-read sweep reads generation 2, holding its 1.5 s grace.
    let staged = dir.path().join("staged.tmp");
    std::fs::write(&staged, "L000003\r\nL000004\r\nL000005\r\n").unwrap();
    std::fs::rename(&staged, dir.path().join("old_2.log")).unwrap();
    std::fs::write(&current, "L000006\r\nL000007\r\nL000008\r\n").unwrap();
    got.extend(until(&rx, "L000005"));
    // Inside that grace: generation 3 retires, generation 4 is written and retires, generation 5
    // is the active. Without the stop, the sweep's next listing read generation 4 before the
    // cursor had read generation 3.
    std::fs::rename(&current, dir.path().join("old_3.log")).unwrap();
    std::fs::write(&current, "L000009\r\nL000010\r\nL000011\r\n").unwrap();
    std::fs::rename(&current, dir.path().join("old_4.log")).unwrap();
    std::fs::write(&current, format!("{DONE}\r\n")).unwrap();
    got.extend(collect_until(&rx, DONE, Duration::from_secs(30)).into_iter().map(|e| e.line));
    set.stop_all();
    assert_exact("fixed/two-rotations-in-a-sweep", &got, &expected_sequence(12));
}

/// The processor time a thread of this process named `name` has used, in seconds (Linux).
#[cfg(target_os = "linux")]
fn thread_cpu_s(name: &str) -> Option<f64> {
    for task in std::fs::read_dir("/proc/self/task").ok()?.flatten() {
        if std::fs::read_to_string(task.path().join("comm")).ok()?.trim_end() != name {
            continue;
        }
        let stat = std::fs::read_to_string(task.path().join("stat")).ok()?;
        let fields: Vec<&str> = stat.rsplit_once(") ")?.1.split(' ').collect();
        return Some((fields[11].parse::<u64>().ok()? + fields[12].parse::<u64>().ok()?) as f64 / 100.0);
    }
    None
}

/// Following a quiet family costs almost nothing, in either mode, however many members it holds
/// and however busy its folder, and the watcher still wakes it for what a writer does. With a poll
/// of five seconds every early read is the watcher's: a dated family (the reference plant's shape)
/// and a fixed-name one, each with three thousand retired members and a neighbour that is no
/// member written flat out (a file that is none made and removed beside it a thousand times a second), each active gaining a line every 200 ms, each line read within half a
/// second of its write, the follower's thread and the watcher's each under a tenth of a second of
/// processor time; then a rotation, a new dated member born or the fixed active renamed into a
/// retiree with a new one made, the new active's line read within the drain grace and half a
/// second. Woken by its own opens it held a whole core; listing its folder every rescan, a year of
/// daily members cost it a third of one; woken by a neighbour, most of one (C-036's second
/// idle-cost refute round).
#[cfg(target_os = "linux")]
#[test]
fn following_a_quiet_family_costs_almost_no_processor_time() {
    let dir = tempfile::tempdir().unwrap();
    let dated = dir.path().join("dated");
    std::fs::create_dir_all(&dated).unwrap();
    let fixed = dir.path().join("fixed");
    std::fs::create_dir_all(&fixed).unwrap();
    // Three thousand retirees each: 300 days of ten sorts, and 3000 indexed generations.
    let day0 = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    for d in 0..300 {
        let day = (day0 + chrono::Days::new(d)).format("%Y%m%d");
        for i in 1..=10 {
            std::fs::write(dated.join(format!("{day}_sorts{i}.log")), "old\n").unwrap();
        }
    }
    for i in 1..=3000 {
        std::fs::write(fixed.join(format!("done_{i}.log")), "old\n").unwrap();
    }
    std::fs::write(dated.join("20261126_sorts1.log"), "").unwrap();
    std::fs::write(fixed.join("current.log"), "").unwrap();
    let append_line = |path: &Path, line: &str| {
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
        std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()).unwrap();
    };
    let cases = [
        ("qdated", FamilySpec::new(&dated, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap(), dated.join("20261126_sorts1.log"), dated.join("noise.txt")),
        ("qfixed", FamilySpec::new(&fixed, r"done_(?P<idx>\d+)\.log", None, ActiveMode::Fixed("current.log".into())).unwrap(), fixed.join("current.log"), fixed.join("noise.txt")),
    ];
    for (id, spec, active, noise) in cases {
        let (mut set, rx) = SourceSet::new();
        let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
        let grace = cfg.drain_grace;
        set.spawn(Box::new(FamilyTailSource::new(id, id, spec, cfg))).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let read_within = |what: &str, within: Duration| {
            let written = Instant::now();
            let got = rx.recv_timeout(within).map(|e| e.line);
            assert_eq!(got.as_deref(), Ok(what), "{id}: {what} read within {within:?} of its write ({:?})", written.elapsed());
        };
        let name = format!("family:{id}");
        let before = thread_cpu_s(&name).expect("the follower's thread");
        let watcher_before = thread_cpu_s("tail-watch").expect("the watcher's thread");
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let busy = {
            let mut f = std::fs::OpenOptions::new().append(true).create(true).open(&noise).unwrap();
            let churn = noise.with_extension("tmp");
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut writes = 0u64;
                let mut churned = Instant::now();
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    std::io::Write::write_all(&mut f, b"noise\n").unwrap();
                    writes += 1;
                    if churned.elapsed() >= Duration::from_millis(1) {
                        std::fs::File::create(&churn).unwrap();
                        std::fs::remove_file(&churn).unwrap();
                        churned = Instant::now();
                    }
                }
                writes
            })
        };
        for i in 0..15 {
            append_line(&active, &format!("line {i}"));
            read_within(&format!("line {i}"), Duration::from_millis(500));
            std::thread::sleep(Duration::from_millis(200));
        }
        let used = thread_cpu_s(&name).expect("the follower's thread") - before;
        let watcher_used = thread_cpu_s("tail-watch").expect("the watcher's thread") - watcher_before;
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let writes = busy.join().unwrap();
        assert!(writes > 100_000, "{id}: the neighbour was busy ({writes} writes)");
        assert!(used < 0.1, "{id}: three seconds of following a quiet family used {used:.2} s of the follower's processor time");
        assert!(watcher_used < 0.1, "{id}: three seconds of following a quiet family used {watcher_used:.2} s of the watcher's processor time");
        // A rotation: the new active's line read within the drain grace and half a second.
        if id == "qdated" {
            append_line(&dated.join("20261126_sorts2.log"), "rotated 0");
        } else {
            std::fs::rename(&active, fixed.join("done_3001.log")).unwrap();
            append_line(&active, "rotated 0");
        }
        read_within("rotated 0", grace + Duration::from_millis(500));
        set.stop_all();
    }
}

/// A newest-by-order family whose active is replaced at its own name reads the new file whole:
/// deleted and made again 600 ms later (its torn last line flushed first), then a replacement
/// renamed over it, then a rotation to a newer member, every line once and in order, with the
/// watcher on and off. The file at the same name ranks the same, never newer, so no rotation
/// brought it, and every line of it was lost (C-036's second idle-cost refute round).
#[test]
fn a_newest_active_replaced_at_its_own_name_is_read_from_its_start() {
    for notify in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let active = dir.path().join("20261126_sorts1.log");
        std::fs::write(&active, "history\n").unwrap();
        let spec = FamilySpec::new(dir.path(), r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
        let cfg = FamilyTailConfig { use_notify: Some(notify), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new("sameplace", "sameplace", spec, cfg))).unwrap();
        let append = |path: &Path, text: &str| {
            let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
            std::io::Write::write_all(&mut f, text.as_bytes()).unwrap();
        };
        let next = |what: &str| {
            let got = rx.recv_timeout(Duration::from_secs(5)).map(|e| e.line);
            assert_eq!(got.as_deref(), Ok(what), "watcher {notify}: {what}");
        };
        append(&active, "kept 0\n");
        next("kept 0");
        append(&active, "torn");
        std::thread::sleep(Duration::from_millis(300));
        std::fs::remove_file(&active).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        std::fs::write(&active, "made again 0\n").unwrap();
        next("torn");
        next("made again 0");
        append(&active, "made again 1\n");
        next("made again 1");
        let aside = dir.path().join("replacement.tmp");
        std::fs::write(&aside, "renamed over 0\n").unwrap();
        std::fs::rename(&aside, &active).unwrap();
        next("renamed over 0");
        append(&active, "renamed over 1\n");
        next("renamed over 1");
        append(&dir.path().join("20261126_sorts2.log"), "rotated 0\n");
        next("rotated 0");
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "watcher {notify}: nothing more");
        set.stop_all();
    }
}

/// With no watcher, a newest-by-order family waits no longer than its next rescan, whatever its
/// poll: under a poll of five seconds and a rescan of 200 ms, each line appended to the active is
/// read within 400 ms of its write, and a new member's line within the rescan, the drain grace
/// and 400 ms, three rotations in a row. A wait of a second passes each line with odds of two in
/// five (C-036's second idle-cost refute round).
#[test]
fn with_no_watcher_a_newest_family_waits_no_longer_than_its_rescan() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("20261126_sorts1.log"), "").unwrap();
    let spec = FamilySpec::new(dir.path(), r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    let cfg = FamilyTailConfig {
        poll_interval: Duration::from_secs(5),
        rescan_interval: Duration::from_millis(200),
        use_notify: Some(false),
        start: FamilyStart::ActiveEnd,
        ..FamilyTailConfig::default()
    };
    let bound = cfg.rescan_interval + cfg.drain_grace + Duration::from_millis(400);
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("nowatch", "nowatch", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let read_within = |what: &str, within: Duration| {
        let written = Instant::now();
        let got = rx.recv_timeout(within).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok(what), "{what} read within {within:?} of its write ({:?})", written.elapsed());
    };
    for g in 1..=3 {
        let path = dir.path().join(format!("20261126_sorts{g}.log"));
        for i in 0..5 {
            let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
            std::io::Write::write_all(&mut f, format!("gen {g} line {i}\n").as_bytes()).unwrap();
            read_within(&format!("gen {g} line {i}"), Duration::from_millis(400));
            std::thread::sleep(Duration::from_millis(150));
        }
        std::fs::write(dir.path().join(format!("20261126_sorts{}.log", g + 1)), format!("gen {} born\n", g + 1)).unwrap();
        read_within(&format!("gen {} born", g + 1), bound);
    }
    set.stop_all();
}

/// A family's folder removed and made again is watched again from the first pass that sees it
/// back: with no watcher then, the folder is listed every rescan, so the new member is read within
/// the rescan and the drain grace, and the lines after it, under a poll of five seconds, each
/// within half a second of its write, the watcher's (C-036's second idle-cost refute round).
#[cfg(target_os = "linux")]
#[test]
fn a_family_folder_made_anew_is_watched_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("logs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("20261126_sorts1.log"), "").unwrap();
    let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let bound = cfg.rescan_interval + cfg.drain_grace + Duration::from_millis(500);
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("remadefam", "remadefam", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let read_within = |what: &str, within: Duration| {
        let written = Instant::now();
        let got = rx.recv_timeout(within).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok(what), "{what} read within {within:?} of its write ({:?})", written.elapsed());
    };
    let lines = |path: &Path, what: &str| {
        for i in 0..5 {
            let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
            std::io::Write::write_all(&mut f, format!("{what} {i}\n").as_bytes()).unwrap();
            read_within(&format!("{what} {i}"), Duration::from_millis(500));
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    lines(&dir.join("20261126_sorts1.log"), "before");
    std::fs::remove_dir_all(&dir).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("20261127_sorts1.log"), "back 0\n").unwrap();
    read_within("back 0", bound);
    lines(&dir.join("20261127_sorts1.log"), "after");
    set.stop_all();
}

/// A newest-by-order active replaced at its own name and a newer member born in one burst, before
/// the follower looks: the replacement is read whole before the newer member, with the watcher on
/// and off, for a file renamed over the active and for the active deleted (its torn last line
/// flushed first) and made again. Taken as a rotation from the old name's rank, the replacement,
/// ranked the same, was never read (C-036's third idle-cost refute round).
#[test]
fn a_replacement_and_a_newer_member_in_one_burst_are_read_in_order() {
    for notify in [true, false] {
        for deleted in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let active = dir.path().join("20261126_sorts1.log");
            std::fs::write(&active, "history\n").unwrap();
            let spec = FamilySpec::new(dir.path(), r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
            let cfg = FamilyTailConfig { use_notify: Some(notify), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
            let (mut set, rx) = SourceSet::new();
            set.spawn(Box::new(FamilyTailSource::new("burst", "burst", spec, cfg))).unwrap();
            let append = |path: &Path, text: &str| {
                let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
                std::io::Write::write_all(&mut f, text.as_bytes()).unwrap();
            };
            append(&active, "kept 0\n");
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)).map(|e| e.line).as_deref(), Ok("kept 0"));
            let expected: Vec<&str> = if deleted {
                append(&active, "torn");
                std::thread::sleep(Duration::from_millis(300));
                std::fs::remove_file(&active).unwrap();
                std::fs::write(&active, "made again 0\n").unwrap();
                vec!["torn", "made again 0", "rotated 0"]
            } else {
                let aside = dir.path().join("replacement.tmp");
                std::fs::write(&aside, "renamed over 0\n").unwrap();
                std::fs::rename(&aside, &active).unwrap();
                vec!["renamed over 0", "rotated 0"]
            };
            append(&dir.path().join("20261126_sorts2.log"), "rotated 0\n");
            let got: Vec<String> = (0..expected.len()).filter_map(|_| rx.recv_timeout(Duration::from_secs(5)).ok().map(|e| e.line)).collect();
            assert_eq!(got, expected, "watcher {notify}, deleted {deleted}");
            assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "watcher {notify}, deleted {deleted}: nothing more");
            set.stop_all();
        }
    }
}

/// A family not there yet, or there and empty, is looked at every rescan while no watcher is
/// armed, whatever its poll, and watched from the round that finds its folder: under a poll of
/// five seconds, an empty folder with the watcher off reads its first member's line within the
/// rescan and 400 ms and the next within 400 ms; a folder absent at the start with the watcher on,
/// made with a member, reads the member's line within the rescan and 400 ms and the next line,
/// the watcher's, within half a second. The attach waited its whole poll, and the live loop armed
/// the watch after its read, the next line a poll late (C-036's third idle-cost refute round).
#[test]
fn a_family_not_yet_there_or_empty_is_looked_at_every_rescan() {
    for (case, notify) in [("empty", false), ("absent", true)] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("logs");
        if case == "empty" {
            std::fs::create_dir_all(&dir).unwrap();
        }
        let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
        let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), rescan_interval: Duration::from_millis(200), use_notify: Some(notify), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
        let first = cfg.rescan_interval + Duration::from_millis(400);
        let next = if notify { Duration::from_millis(500) } else { Duration::from_millis(400) };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new(case, case, spec, cfg))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        std::fs::create_dir_all(&dir).unwrap();
        let member = dir.join("20261126_sorts1.log");
        std::fs::write(&member, "first 0\n").unwrap();
        let made = Instant::now();
        let got = rx.recv_timeout(first).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok("first 0"), "{case}: the first member read within {first:?} ({:?})", made.elapsed());
        for i in 1..4 {
            let mut f = std::fs::OpenOptions::new().append(true).open(&member).unwrap();
            std::io::Write::write_all(&mut f, format!("first {i}\n").as_bytes()).unwrap();
            let written = Instant::now();
            let got = rx.recv_timeout(next).map(|e| e.line);
            assert_eq!(got.as_deref(), Ok(format!("first {i}").as_str()), "{case}: line {i} read within {next:?} ({:?})", written.elapsed());
            std::thread::sleep(Duration::from_millis(150));
        }
        set.stop_all();
    }
}

/// A recursive family is watched in every folder of its tree, a folder born in it included: under
/// a poll of five seconds, a write to a member in a subfolder read within half a second, a new
/// member there within the drain grace and half a second, a folder made with a member in it
/// within the same bound, a write to that member within half a second, and a second member made
/// in that folder later within the grace and half a second (its own watch's word). The tree's watch was
/// untested: a watch on the top folder alone passed every test (C-036's third idle-cost round).
#[cfg(target_os = "linux")]
#[test]
fn a_recursive_family_is_woken_in_every_folder_of_its_tree() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a")).unwrap();
    std::fs::write(dir.path().join("a/app_1.log"), "").unwrap();
    let spec = FamilySpec::new(dir.path(), r"[a-z]/app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap().with_recursive(true);
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let rotation = cfg.drain_grace + Duration::from_millis(500);
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("tree", "tree", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let read_within = |what: &str, within: Duration| {
        let written = Instant::now();
        let got = rx.recv_timeout(within).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok(what), "{what} read within {within:?} of its write ({:?})", written.elapsed());
    };
    let append = |rel: &str, line: &str| {
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(dir.path().join(rel)).unwrap();
        std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()).unwrap();
    };
    append("a/app_1.log", "a 1");
    read_within("a 1", Duration::from_millis(500));
    append("a/app_2.log", "a 2");
    read_within("a 2", rotation);
    std::fs::create_dir_all(dir.path().join("b")).unwrap();
    append("b/app_3.log", "b 3");
    read_within("b 3", rotation);
    std::thread::sleep(Duration::from_millis(200));
    append("b/app_3.log", "b 3 again");
    read_within("b 3 again", Duration::from_millis(500));
    // A second member in the folder born in the tree: its birth woke by that folder's own watch.
    std::thread::sleep(Duration::from_millis(300));
    append("b/app_4.log", "b 4");
    read_within("b 4", rotation);
    set.stop_all();
}

/// A newest-by-order family whose active is deleted, or made again where it cannot be read yet,
/// costs almost nothing while that lasts, however many members it holds: three thousand retired
/// members, the default poll and the watcher on, the follower's thread under a tenth of a second
/// over three seconds of each, then the held active read within a second of the change of mode
/// that opens it. A path not the active's asked for a listing at every pass while it lasted,
/// 1.06 s and 0.65 s of the three (C-036's fourth idle-cost refute round).
#[cfg(target_os = "linux")]
#[test]
fn a_newest_family_whose_active_is_gone_or_held_costs_almost_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("dated");
    std::fs::create_dir_all(&dir).unwrap();
    let day0 = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    for d in 0..300 {
        let day = (day0 + chrono::Days::new(d)).format("%Y%m%d");
        for i in 1..=10 {
            std::fs::write(dir.join(format!("{day}_sorts{i}.log")), "old\n").unwrap();
        }
    }
    let active = dir.join("20261126_sorts1.log");
    std::fs::write(&active, "").unwrap();
    let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    let cfg = FamilyTailConfig { use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("gone", "gone", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let mut f = std::fs::OpenOptions::new().append(true).open(&active).unwrap();
    std::io::Write::write_all(&mut f, b"kept 0\n").unwrap();
    drop(f);
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).map(|e| e.line).as_deref(), Ok("kept 0"));
    let costs = |what: &str| {
        std::thread::sleep(Duration::from_millis(300));
        let before = thread_cpu_s("family:gone").expect("the follower's thread");
        std::thread::sleep(Duration::from_secs(3));
        let used = thread_cpu_s("family:gone").expect("the follower's thread") - before;
        assert!(used < 0.1, "three seconds with the active {what} used {used:.2} s of the follower's processor time");
    };
    std::fs::remove_file(&active).unwrap();
    costs("deleted");
    let aside = root.path().join("held.log");
    std::fs::write(&aside, "held 0\n").unwrap();
    std::fs::set_permissions(&aside, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::rename(&aside, &active).unwrap();
    costs("made again unreadable");
    std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o644)).unwrap();
    let opened = Instant::now();
    let got = rx.recv_timeout(Duration::from_secs(1)).map(|e| e.line);
    assert_eq!(got.as_deref(), Ok("held 0"), "the held active read within a second of its chmod ({:?})", opened.elapsed());
    set.stop_all();
}

/// A newest-by-order active deleted, or moved out of its folder, while its writer still writes:
/// the follower still reads it, woken by its writes under a poll of five seconds, each of three
/// lines within half a second. Its watch followed the path, dropped once nothing stood there, and
/// every line came a poll late (C-036's fifth idle-cost refute round).
#[cfg(target_os = "linux")]
#[test]
fn a_newest_active_deleted_or_moved_away_while_written_still_wakes() {
    for case in ["deleted", "moved out"] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("logs");
        std::fs::create_dir_all(&dir).unwrap();
        let active = dir.join("20261126_sorts1.log");
        std::fs::write(&active, "").unwrap();
        let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
        let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new("written", "written", spec, cfg))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let mut writer = std::fs::OpenOptions::new().append(true).open(&active).unwrap();
        let mut line = |text: &str| {
            std::io::Write::write_all(&mut writer, format!("{text}\n").as_bytes()).unwrap();
            let written = Instant::now();
            let got = rx.recv_timeout(Duration::from_millis(500)).map(|e| e.line);
            assert_eq!(got.as_deref(), Ok(text), "{case}: {text} read within 500 ms of its write ({:?})", written.elapsed());
        };
        line("before 0");
        if case == "deleted" {
            std::fs::remove_file(&active).unwrap();
        } else {
            std::fs::rename(&active, root.path().join("away.log")).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        for i in 0..3 {
            line(&format!("after {i}"));
            std::thread::sleep(Duration::from_millis(200));
        }
        set.stop_all();
    }
}

/// A family's folder, there and empty at the start and watched, removed (or moved away) and made
/// again empty while the start still waits for its first member: in either mode, under a poll of five seconds
/// and a rescan of 200 ms, the member made then is read within the rescan and 400 ms. A removal the
/// kernel does not report (a file deleted in the folder and still open keeps it unreported) is the
/// stated limit, seen a poll later at most: the member then within the poll and 600 ms. The dead
/// watch still read as armed, and the start waited its poll (C-036's fifth idle-cost round).
#[cfg(target_os = "linux")]
#[test]
fn a_family_folder_made_anew_during_the_start_is_looked_at_every_rescan() {
    for (mode, pinned, moved) in [("newest", false, false), ("fixed", false, false), ("newest", true, false), ("fixed", true, false), ("newest", false, true), ("fixed", false, true)] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("logs");
        std::fs::create_dir_all(&dir).unwrap();
        // A file no member's, deleted and held open: the folder's removal goes unreported.
        let pin = pinned.then(|| {
            let held = dir.join("held.tmp");
            let f = std::fs::File::create(&held).unwrap();
            std::fs::remove_file(&held).unwrap();
            f
        });
        let (spec, member) = if mode == "newest" {
            (FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap(), dir.join("20261126_sorts1.log"))
        } else {
            (FamilySpec::new(&dir, r"done_(?P<idx>\d+)\.log", None, ActiveMode::Fixed("current.log".into())).unwrap(), dir.join("current.log"))
        };
        let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), rescan_interval: Duration::from_millis(200), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
        let bound = if pinned { cfg.poll_interval + Duration::from_millis(600) } else { cfg.rescan_interval + Duration::from_millis(400) };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new(mode, mode, spec, cfg))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        if moved {
            std::fs::rename(&dir, root.path().join("logs.old")).unwrap();
        } else {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::thread::sleep(Duration::from_millis(200));
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(&member, "first 0\n").unwrap();
        let made = Instant::now();
        let got = rx.recv_timeout(bound).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok("first 0"), "{mode}, pinned {pinned}, moved {moved}: the first member read within {bound:?} ({:?})", made.elapsed());
        drop(pin);
        set.stop_all();
    }
}

/// A newest-by-order active replaced at its own name by a file that cannot be read yet, then a
/// newer member born, then the replacement's mode opened: the replacement's lines then the newer
/// member's, with the watcher on and off. Read as a gone path, the newer member sent the loop past
/// the replacement and it was lost (C-036's fifth idle-cost refute round).
#[cfg(unix)]
#[test]
fn a_held_replacement_then_a_newer_member_are_read_in_order() {
    use std::os::unix::fs::PermissionsExt;
    for notify in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("logs");
        std::fs::create_dir_all(&dir).unwrap();
        let active = dir.join("20261126_sorts1.log");
        std::fs::write(&active, "").unwrap();
        let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
        let cfg = FamilyTailConfig { use_notify: Some(notify), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new("heldrep", "heldrep", spec, cfg))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let append = |path: &Path, text: &str| {
            let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
            std::io::Write::write_all(&mut f, text.as_bytes()).unwrap();
        };
        append(&active, "kept 0\n");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).map(|e| e.line).as_deref(), Ok("kept 0"));
        let held = root.path().join("held.log");
        std::fs::write(&held, "replacement 0\n").unwrap();
        std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o000)).unwrap();
        std::fs::rename(&held, &active).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        append(&dir.join("20261126_sorts2.log"), "rotated 0\n");
        std::thread::sleep(Duration::from_millis(500));
        std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o644)).unwrap();
        let got: Vec<String> = (0..2).filter_map(|_| rx.recv_timeout(Duration::from_secs(5)).ok().map(|e| e.line)).collect();
        assert_eq!(got, ["replacement 0", "rotated 0"], "watcher {notify}");
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "watcher {notify}: nothing more");
        set.stop_all();
    }
}

/// Folders born nested at once in a recursive tree (`mkdir -p`) are each watched: a member made
/// in the deepest half a second later is read within the drain grace and half a second under a
/// poll of five seconds, not at the ten-second fallback (C-036's fifth idle-cost round).
#[cfg(target_os = "linux")]
#[test]
fn folders_born_nested_at_once_in_a_tree_are_each_watched() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a")).unwrap();
    std::fs::write(dir.path().join("a/app_1.log"), "").unwrap();
    let spec = FamilySpec::new(dir.path(), r"(?:[a-z]/)+app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap().with_recursive(true);
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let bound = cfg.drain_grace + Duration::from_millis(500);
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("nested", "nested", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::create_dir_all(dir.path().join("c/d/e")).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    std::fs::write(dir.path().join("c/d/e/app_2.log"), "deep 0\n").unwrap();
    let made = Instant::now();
    let got = rx.recv_timeout(bound).map(|e| e.line);
    assert_eq!(got.as_deref(), Ok("deep 0"), "the member in the deepest folder read within {bound:?} ({:?})", made.elapsed());
    set.stop_all();
}

/// A newer member born first, then the active replaced at its own name 50 ms later, while the old
/// file drains: the replacement's line then the newer member's, with the watcher on
/// and off, for a file renamed over the active and for the active deleted and made again. The
/// watcher's early wake on the newer member listed it before the replacement landed, and the
/// catch-up from the old name's rank left the replacement unread (C-036's sixth idle-cost round).
#[cfg(unix)]
#[test]
fn a_newer_member_then_a_replacement_are_read_in_order() {
    use std::os::unix::fs::PermissionsExt;
    for notify in [true, false] {
        for (deleted, held) in [(false, false), (true, false), (false, true)] {
            let dir = tempfile::tempdir().unwrap();
            let active = dir.path().join("20261126_sorts1.log");
            std::fs::write(&active, "").unwrap();
            let spec = FamilySpec::new(dir.path(), r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
            let cfg = FamilyTailConfig { use_notify: Some(notify), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
            let (mut set, rx) = SourceSet::new();
            set.spawn(Box::new(FamilyTailSource::new("newerfirst", "newerfirst", spec, cfg))).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            let append = |path: &Path, text: &str| {
                let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
                std::io::Write::write_all(&mut f, text.as_bytes()).unwrap();
            };
            append(&active, "kept 0\n");
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)).map(|e| e.line).as_deref(), Ok("kept 0"));
            append(&dir.path().join("20261126_sorts2.log"), "rotated 0\n");
            // Inside the old file's drain grace, after the follower's pass found the newer member.
            std::thread::sleep(Duration::from_millis(50));
            if deleted {
                std::fs::remove_file(&active).unwrap();
                std::fs::write(&active, "replacement 0\n").unwrap();
            } else {
                // Held: made where it cannot be read yet, opened a second later.
                let aside = dir.path().join("replacement.tmp");
                std::fs::write(&aside, "replacement 0\n").unwrap();
                if held {
                    std::fs::set_permissions(&aside, std::fs::Permissions::from_mode(0o000)).unwrap();
                }
                std::fs::rename(&aside, &active).unwrap();
                if held {
                    std::thread::sleep(Duration::from_secs(1));
                    std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o644)).unwrap();
                }
            }
            let got: Vec<String> = (0..2).filter_map(|_| rx.recv_timeout(Duration::from_secs(5)).ok().map(|e| e.line)).collect();
            assert_eq!(got, ["replacement 0", "rotated 0"], "watcher {notify}, deleted {deleted}, held {held}");
            assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "watcher {notify}, deleted {deleted}, held {held}: nothing more");
            set.stop_all();
        }
    }
}

/// With no watcher, a held replacement is awaited no longer than the rescan: under a poll of five
/// seconds and a rescan of 200 ms, a replacement that cannot be read yet, opened 1.5 s later, is
/// read within the rescan, the drain grace and 400 ms of the change of mode. Its wait was the
/// default poll's in every test, below the rescan (C-036's sixth idle-cost round).
#[cfg(unix)]
#[test]
fn with_no_watcher_a_held_replacement_is_awaited_no_longer_than_the_rescan() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("logs");
    std::fs::create_dir_all(&dir).unwrap();
    let active = dir.join("20261126_sorts1.log");
    std::fs::write(&active, "").unwrap();
    let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), rescan_interval: Duration::from_millis(200), use_notify: Some(false), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let bound = cfg.rescan_interval + cfg.drain_grace + Duration::from_millis(400);
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("heldnw", "heldnw", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let held = root.path().join("held.log");
    std::fs::write(&held, "replacement 0\n").unwrap();
    std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::rename(&held, &active).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o644)).unwrap();
    let opened = Instant::now();
    let got = rx.recv_timeout(bound).map(|e| e.line);
    assert_eq!(got.as_deref(), Ok("replacement 0"), "the held replacement read within {bound:?} of its chmod ({:?})", opened.elapsed());
    set.stop_all();
}

/// A recursive family beside a busy folder that can hold no member costs almost nothing, however
/// many members it holds: three thousand members, a folder made and removed a thousand times a
/// second at the top and another in a subfolder, under a poll of five seconds, each of fifteen
/// lines read within half a second and the follower's thread and the watcher's each under a tenth
/// of a second over three seconds. Every folder event listed the whole tree, a full core (C-036's
/// sixth idle-cost round).
#[cfg(target_os = "linux")]
#[test]
fn a_recursive_family_beside_a_busy_folder_costs_almost_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (sub, n) in [("a", 1500), ("b", 1500)] {
        std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        for i in 1..=n {
            std::fs::write(dir.path().join(format!("{sub}/app_{i}.log")), "old\n").unwrap();
        }
    }
    let active = dir.path().join("b/app_1501.log");
    std::fs::write(&active, "").unwrap();
    let spec = FamilySpec::new(dir.path(), r"[a-z]/app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap().with_recursive(true);
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("busytree", "busytree", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let churn = |at: std::path::PathBuf, stop: std::sync::Arc<std::sync::atomic::AtomicBool>| {
        std::thread::spawn(move || {
            let mut n = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                std::fs::create_dir(&at).unwrap();
                std::fs::remove_dir(&at).unwrap();
                n += 1;
                std::thread::sleep(Duration::from_millis(1));
            }
            n
        })
    };
    let before = thread_cpu_s("family:busytree").expect("the follower's thread");
    let watcher_before = thread_cpu_s("tail-watch").expect("the watcher's thread");
    let top = churn(dir.path().join("tmp_build"), stop.clone());
    let inner = churn(dir.path().join("a/tmp_build"), stop.clone());
    for i in 0..15 {
        let mut f = std::fs::OpenOptions::new().append(true).open(&active).unwrap();
        std::io::Write::write_all(&mut f, format!("line {i}\n").as_bytes()).unwrap();
        let written = Instant::now();
        let got = rx.recv_timeout(Duration::from_millis(500)).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok(format!("line {i}").as_str()), "line {i} read within 500 ms of its write ({:?})", written.elapsed());
        std::thread::sleep(Duration::from_millis(200));
    }
    let used = thread_cpu_s("family:busytree").expect("the follower's thread") - before;
    let watcher_used = thread_cpu_s("tail-watch").expect("the watcher's thread") - watcher_before;
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let churned = top.join().unwrap() + inner.join().unwrap();
    assert!(churned > 1000, "the folders were busy ({churned} made and removed)");
    assert!(used < 0.1, "three seconds beside a busy folder used {used:.2} s of the follower's processor time");
    assert!(watcher_used < 0.1, "three seconds beside a busy folder used {watcher_used:.2} s of the watcher's processor time");
    set.stop_all();
}

/// A folder holding a newer member, moved into a recursive tree: the member's line is read within
/// the drain grace and half a second under a poll of five seconds, the folder looked into at its
/// arrival and the tree listed. Woken without a listing, the member waited the ten-second
/// fallback (C-036's seventh idle-cost round).
#[cfg(target_os = "linux")]
#[test]
fn a_folder_moved_into_a_tree_with_a_newer_member_is_read() {
    let root = tempfile::tempdir().unwrap();
    let top = root.path().join("tree");
    std::fs::create_dir_all(top.join("a")).unwrap();
    std::fs::write(top.join("a/app_1.log"), "").unwrap();
    let spec = FamilySpec::new(&top, r"[a-z]/app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap().with_recursive(true);
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let bound = cfg.drain_grace + Duration::from_millis(500);
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("movedin", "movedin", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::create_dir_all(root.path().join("b")).unwrap();
    std::fs::write(root.path().join("b/app_2.log"), "moved in 0\n").unwrap();
    std::fs::rename(root.path().join("b"), top.join("b")).unwrap();
    let moved = Instant::now();
    let got = rx.recv_timeout(bound).map(|e| e.line);
    assert_eq!(got.as_deref(), Ok("moved in 0"), "the moved-in member read within {bound:?} ({:?})", moved.elapsed());
    set.stop_all();
}

/// A quiet family beside a neighbour making and removing names flat out, four writers at once (the
/// kernel's queue overflowing): three thousand retired members, a poll of five seconds, each of
/// fifteen lines read within half a second and the follower's thread under a tenth of a second
/// over three seconds. Every overflow listed the family, 0.70 s to 1.35 s of the three (C-036's
/// seventh idle-cost round). The watcher's own thread reads the flood (what a neighbour does
/// reaches at most it, C-035).
#[cfg(target_os = "linux")]
#[test]
fn a_quiet_family_beside_a_flood_of_names_costs_its_follower_almost_nothing() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("dated");
    std::fs::create_dir_all(&dir).unwrap();
    let day0 = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    for d in 0..300 {
        let day = (day0 + chrono::Days::new(d)).format("%Y%m%d");
        for i in 1..=10 {
            std::fs::write(dir.join(format!("{day}_sorts{i}.log")), "old\n").unwrap();
        }
    }
    let active = dir.join("20261126_sorts1.log");
    std::fs::write(&active, "").unwrap();
    let spec = FamilySpec::new(&dir, r"(?P<date>\d{8})_sorts(?P<idx>\d+)\.log", Some("%Y%m%d"), ActiveMode::NewestByOrder).unwrap();
    let cfg = FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() };
    let (mut set, rx) = SourceSet::new();
    set.spawn(Box::new(FamilyTailSource::new("flood", "flood", spec, cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flood: Vec<_> = (0..4)
        .map(|t| {
            let (dir, stop) = (dir.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut n = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let p = dir.join(format!("spool_{t}_{n}.tmp"));
                    // A failed test removes the folder under the flood: it stops there.
                    if std::fs::write(&p, "").and_then(|()| std::fs::remove_file(&p)).is_err() {
                        break;
                    }
                    n += 1;
                }
                n
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(300));
    let before = thread_cpu_s("family:flood").expect("the follower's thread");
    for i in 0..15 {
        let mut f = std::fs::OpenOptions::new().append(true).open(&active).unwrap();
        std::io::Write::write_all(&mut f, format!("line {i}\n").as_bytes()).unwrap();
        let written = Instant::now();
        let got = rx.recv_timeout(Duration::from_millis(500)).map(|e| e.line);
        assert_eq!(got.as_deref(), Ok(format!("line {i}").as_str()), "line {i} read within 500 ms of its write ({:?})", written.elapsed());
        std::thread::sleep(Duration::from_millis(200));
    }
    let used = thread_cpu_s("family:flood").expect("the follower's thread") - before;
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let names: u64 = flood.into_iter().map(|f| f.join().unwrap()).sum();
    assert!(names > 100_000, "the neighbours were busy ({names} names made and removed)");
    assert!(used < 0.1, "three seconds beside a flood of names used {used:.2} s of the follower's processor time");
    set.stop_all();
}

/// A newer member born and gone again (moved out of the folder) while the old active drains, its
/// writer still writing the old active: the old active is read on, each of five lines within half a
/// second (a poll of five seconds with the watcher on, the default poll with it off), and when a
/// newer member comes at last every one of those lines is read once, in order, before its first.
/// The catch-up found nothing above the old active and waited there, the active read no more:
/// sixteen lines lost (C-036's ninth idle-cost refute round).
#[test]
fn a_newer_member_gone_while_the_old_active_drains_leaves_the_old_active_read() {
    for notify in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("logs");
        std::fs::create_dir_all(&dir).unwrap();
        let active = dir.join("app_1.log");
        std::fs::write(&active, "").unwrap();
        let spec = FamilySpec::new(&dir, r"app_(?P<idx>\d+)\.log", None, ActiveMode::NewestByOrder).unwrap();
        let cfg = if notify {
            FamilyTailConfig { poll_interval: Duration::from_secs(5), use_notify: Some(true), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() }
        } else {
            // A rescan of 50 ms lists the newer member in the 150 ms it lives, gone before the drain
            // ends.
            FamilyTailConfig { rescan_interval: Duration::from_millis(50), use_notify: Some(false), start: FamilyStart::ActiveEnd, ..FamilyTailConfig::default() }
        };
        let (mut set, rx) = SourceSet::new();
        set.spawn(Box::new(FamilyTailSource::new("vanished", "vanished", spec, cfg))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let mut writer = std::fs::OpenOptions::new().append(true).open(&active).unwrap();
        let mut line = |text: &str| {
            std::io::Write::write_all(&mut writer, format!("{text}\n").as_bytes()).unwrap();
            let written = Instant::now();
            let got = rx.recv_timeout(Duration::from_millis(500)).map(|e| e.line);
            assert_eq!(got.as_deref(), Ok(text), "watcher {notify}: {text} read within 500 ms of its write ({:?})", written.elapsed());
        };
        line("a 0");
        std::fs::write(dir.join("app_2.log"), "").unwrap();
        std::thread::sleep(Duration::from_millis(150));
        std::fs::rename(dir.join("app_2.log"), root.path().join("away.log")).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        for i in 1..=5 {
            line(&format!("a {i}"));
            std::thread::sleep(Duration::from_millis(200));
        }
        // Written unread, then a newer member: the old active's lines first, once, in order.
        let mut f = std::fs::OpenOptions::new().append(true).open(&active).unwrap();
        std::io::Write::write_all(&mut f, b"a 6\na 7\n").unwrap();
        drop(f);
        std::fs::write(dir.join("app_3.log"), "new 0\n").unwrap();
        let got: Vec<String> = (0..3).filter_map(|_| rx.recv_timeout(Duration::from_secs(5)).ok().map(|e| e.line)).collect();
        assert_eq!(got, ["a 6", "a 7", "new 0"], "watcher {notify}");
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "watcher {notify}: nothing more");
        set.stop_all();
    }
}
