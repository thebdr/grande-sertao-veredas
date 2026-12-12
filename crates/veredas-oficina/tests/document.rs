//! The editor (C-253), driven through the window as a person drives it: a file picked in the
//! project's tree opens in an editor, to the right of the tree; a TOML file as a form and as text,
//! two views of one document, an edit in either shown in the other, each value written in its own
//! place and every other character kept; a text that does not parse, typed or read so from the
//! disk, marked where it fails while the form keeps its state; saving writes the file back with
//! each line's ending and its mark, never over a file another program changed meanwhile unless the
//! person chooses to; any other text file as text alone; nothing unsaved lost by closing its dock
//! or the window, whose title marks it.

use crate::common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{CONTROL, KEY_A, KEY_BACKSPACE, KEY_RETURN, KEY_Z, SHIFT, Shell, X};

const SAMPLE: &str = "\
# A channel to the sorter.
format = \"veredas-example\"
version = 1

[link]
role = \"client\"   # dials the device
host = '127.0.0.1'
port = 0x13A4  # 5028
timeout_ms = 2000
keepalive = true
ratio = 1.5

# Framing below.
[[frame]]
name = \"announce\"
fields = [\"id\", \"length\"]  # in order
limits = { min = 4, max = 512 }
\"odd.key\" = \"kept\"
";

/// The form's fields as the sample's values, in the order of its text.
const VALUES: [&str; 14] = ["veredas-example", "1", "client", "127.0.0.1", "5028", "2000", "true", "1.5", "announce", "id", "length", "4", "512", "kept"];
const KEYS: [&str; 14] = [
    "format",
    "version",
    "link.role",
    "link.host",
    "link.port",
    "link.timeout_ms",
    "link.keepalive",
    "link.ratio",
    "frame[0].name",
    "frame[0].fields[0]",
    "frame[0].fields[1]",
    "frame[0].limits.min",
    "frame[0].limits.max",
    "frame[0].\"odd.key\"",
];

/// A folder for a test's project, under the build's own temporary folder.
fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let base = std::env::var_os("OFICINA_SCRATCH").map(std::path::PathBuf::from).unwrap_or_else(|| env!("CARGO_TARGET_TMPDIR").into());
    let dir = tempfile::tempdir_in(base).expect("a scratch folder");
    for (name, bytes) in files {
        fs::write(dir.path().join(name), bytes).expect("a file");
    }
    dir
}

fn start(dir: &Path) -> Shell {
    Shell::start(&[dir.to_str().expect("a UTF-8 path")], &[])
}

/// The path of an item inside the editor `n` (the editors are numbered in the order their files
/// were first opened).
fn ed(n: usize, item: &str) -> String {
    format!("oficina/editor{n}/{item}")
}

/// Click `path` until it has the focus, as a person clicks again: an editor just docked may still
/// be moving into place when the first click lands.
fn focus(shell: &Shell, path: &str) {
    // One click, waited for: a click is a posted event a busy machine delivers late, and a second
    // one sent meanwhile would land after what the test does next.
    for _ in 0..2 {
        shell.click(path);
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until {
            if shell.property(path, "activeFocus") == "true" {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    panic!("{path} never took the focus\nthe shell's log:\n{}", shell.log_text());
}

/// Replace a field's whole text as a person does: click it, select all, type, Return.
fn retype(shell: &Shell, path: &str, text: &str) {
    focus(shell, path);
    shell.key(path, KEY_A, CONTROL);
    shell.type_text(path, text);
    shell.key(path, KEY_RETURN, 0);
}

/// Pick a file in the tree, as a person clicks it.
fn pick(shell: &Shell, name: &str) {
    shell.click(&shell.row_of(name));
}

/// Open the sample from the tree and wait for both views to show it.
fn open_sample(shell: &Shell) {
    pick(shell, "channel.toml");
    shell.wait_for(&ed(0, "textView"), "text", SAMPLE);
    shell.wait_for(&ed(0, "stamp"), "text", "veredas-example 1");
}

fn fields(shell: &Shell, n: usize) -> Vec<String> {
    (0..VALUES.len()).map(|i| shell.property(&ed(n, &format!("field{i}")), "text")).collect()
}

fn wait_fields(shell: &Shell, n: usize, expected: &[&str]) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let now = fields(shell, n);
        if now == expected {
            return;
        }
        assert!(Instant::now() < until, "the form: waited for {expected:?}, last read {now:?}\nthe shell's log:\n{}", shell.log_text());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Select `what` in the editor's text view, at its first place, as the UTF-16 offsets the view
/// counts.
fn select_in_text(shell: &Shell, n: usize, text: &str, what: &str) {
    let at = text.find(what).unwrap_or_else(|| panic!("no {what:?} in the text"));
    let start = text[..at].encode_utf16().count() as i64;
    let end = start + what.encode_utf16().count() as i64;
    // The focus given, not clicked: a click is a posted event a busy machine delivers late, after
    // the selection below, which it would undo.
    if shell.property(&ed(n, "textView"), "activeFocus") != "true" {
        shell.invoke(&ed(n, "textView"), "forceActiveFocus", &[]);
        shell.wait_for(&ed(n, "textView"), "activeFocus", "true");
    }
    shell.invoke(&ed(n, "textView"), "select", &[X::Int(start), X::Int(end)]);
    shell.wait_for(&ed(n, "textView"), "selectedText", what);
}

/// The docks as the window describes them: name, open, floating, inside the docking area, drawn
/// in the window.
fn docks(shell: &Shell) -> String {
    shell.invoke("oficina/area", "describeDocks", &[]);
    shell.property("oficina/area", "docks")
}

#[test]
fn an_edit_in_the_form_shows_in_the_text_and_a_typed_edit_in_the_text_shows_in_the_form() {
    let dir = project(&[("channel.toml", SAMPLE.as_bytes())]);
    let shell = start(dir.path());
    open_sample(&shell);
    wait_fields(&shell, 0, &VALUES);
    let keys: Vec<String> = (0..KEYS.len()).map(|i| shell.property(&ed(0, &format!("fieldRow{i}/key")), "text")).collect();
    assert_eq!(keys, KEYS, "every scalar a field, by its key path, in the order of the text");
    shell.expect(&ed(0, "fieldRow2/comment"), "text", &"dials the device", "");
    shell.expect(&ed(0, "field0"), "readOnly", &"true", "the stamp is not the form's");
    shell.expect(&ed(0, "field1"), "readOnly", &"true", "");
    shell.expect(&ed(0, "field4"), "readOnly", &"false", "");
    shell.expect(&ed(0, "form"), "visible", &"true", "");
    shell.expect(&ed(0, "save"), "enabled", &"false", "nothing to save yet");
    shell.expect(&ed(0, "fileName"), "text", &dir.path().join("channel.toml").display().to_string(), "");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("channel.toml".into()), "");

    // The form: the port typed in decimal comes back in the text in the old value's radix, its
    // comment kept, every other character of the file unmoved.
    retype(&shell, &ed(0, "field4"), "5029");
    let after_form = SAMPLE.replacen("port = 0x13A4  # 5028", "port = 0x13A5  # 5028", 1);
    shell.wait_for(&ed(0, "textView"), "text", &after_form);
    let mut values = VALUES;
    values[4] = "5029";
    wait_fields(&shell, 0, &values);
    shell.expect(&ed(0, "save"), "enabled", &"true", "the file changed");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("channel.toml •".into()), "the dock marks it unsaved");

    // The text: a typed change shows in its field.
    select_in_text(&shell, 0, &after_form, "2000");
    shell.type_text(&ed(0, "textView"), "3000");
    values[5] = "3000";
    wait_fields(&shell, 0, &values);
    let after_text = after_form.replacen("timeout_ms = 2000", "timeout_ms = 3000", 1);
    shell.wait_for(&ed(0, "textView"), "text", &after_text);
    shell.expect(&ed(0, "editorError"), "text", &"", "");
    // A value of the wrong type typed into the form is refused by name, the text untouched.
    retype(&shell, &ed(0, "field6"), "yes");
    shell.wait_for(&ed(0, "editorError"), "text", "`link.keepalive`: `yes` is neither `true` nor `false`");
    shell.wait_for(&ed(0, "textView"), "text", &after_text);
    // Nothing reached the disk before a save.
    assert_eq!(fs::read_to_string(dir.path().join("channel.toml")).expect("read"), SAMPLE);
    // Leave nothing unsaved: the window would not close.
    shell.click(&ed(0, "reopen"));
    shell.wait_for(&ed(0, "textView"), "text", SAMPLE);
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("channel.toml".into()), "");
}

#[test]
fn a_text_that_does_not_parse_is_marked_where_it_fails_and_the_form_keeps_its_state() {
    let dir = project(&[("channel.toml", SAMPLE.as_bytes())]);
    let shell = start(dir.path());
    open_sample(&shell);
    wait_fields(&shell, 0, &VALUES);
    select_in_text(&shell, 0, SAMPLE, "2000");
    shell.type_text(&ed(0, "textView"), "= =");
    shell.wait_until(&ed(0, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 9, column 14: "), "line 9, column 14");
    shell.wait_for(&ed(0, "errorMarker"), "visible", "true");
    shell.expect(&ed(0, "errorMarker"), "line", &"9", "");
    shell.expect(&ed(0, "errorMarker"), "column", &"14", "");
    shell.expect(&ed(0, "form"), "enabled", &"false", "");
    shell.expect_value(|| fields(&shell, 0), &VALUES, "the form shows the last text that parsed");
    shell.expect(&ed(0, "save"), "enabled", &"false", "a text that does not parse is not saved");
    // Yet it is the person's typing, held as typed: its editor counts as unsaved, so neither its
    // dock nor the window closes over it.
    shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str("editor0".into())], X::Bool(false), "");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("channel.toml •".into()), "");
    shell.expect(&ed(0, "reopen"), "visible", &"true", "");
    shell.invoke("oficina", "close", &[]);
    let file = dir.path().join("channel.toml");
    shell.wait_for("oficina/status", "text", &format!("Not closed: {} unsaved. Save each, or reopen it from the disk.", file.display()));
    // Reopened from the disk, the view shows the disk's text, nothing marked.
    shell.click(&ed(0, "reopen"));
    shell.wait_for(&ed(0, "textView"), "text", SAMPLE);
    shell.wait_for(&ed(0, "editorError"), "text", "");
    shell.wait_for(&ed(0, "form"), "enabled", "true");
    shell.expect(&ed(0, "errorMarker"), "visible", &"false", "");
    shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str("editor0".into())], X::Bool(true), "");
    // Broken again, then mended: the text is taken again and the form follows.
    select_in_text(&shell, 0, SAMPLE, "2000");
    shell.type_text(&ed(0, "textView"), "= =");
    shell.wait_until(&ed(0, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 9, column 14: "), "line 9, column 14");
    let broken = SAMPLE.replacen("2000", "= =", 1);
    select_in_text(&shell, 0, &broken, "= = =");
    shell.type_text(&ed(0, "textView"), "= 2500");
    let mut values = VALUES;
    values[5] = "2500";
    wait_fields(&shell, 0, &values);
    shell.wait_for(&ed(0, "editorError"), "text", "");
    shell.wait_for(&ed(0, "form"), "enabled", "true");
    shell.wait_for(&ed(0, "errorMarker"), "visible", "false");
    shell.click(&ed(0, "reopen"));
    shell.wait_for(&ed(0, "textView"), "text", SAMPLE);
}

#[test]
fn saving_writes_the_file_whole_with_its_line_endings_and_its_mark() {
    let crlf = format!("\u{feff}{}", SAMPLE.replace('\n', "\r\n"));
    let dir = project(&[("channel.toml", crlf.as_bytes())]);
    let file = dir.path().join("channel.toml");
    let shell = start(dir.path());
    open_sample(&shell);
    retype(&shell, &ed(0, "field4"), "5029");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    let expected = crlf.replacen("0x13A4", "0x13A5", 1);
    assert_eq!(String::from_utf8(fs::read(&file).expect("read")).expect("UTF-8"), expected);
    let mut names: Vec<String> = fs::read_dir(dir.path()).expect("listed").map(|e| e.expect("an entry").file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, vec!["channel.toml"], "nothing left beside it");
}

#[test]
fn a_file_changed_on_disk_is_not_saved_over_until_the_person_overwrites_it() {
    let dir = project(&[("channel.toml", SAMPLE.as_bytes())]);
    let file = dir.path().join("channel.toml");
    let shell = start(dir.path());
    open_sample(&shell);
    retype(&shell, &ed(0, "field4"), "5029");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.expect(&ed(0, "overwrite"), "visible", &"false", "");
    // Another program writes the file meanwhile.
    let theirs = SAMPLE.replacen("ratio = 1.5", "ratio = 2.5", 1);
    fs::write(&file, &theirs).expect("theirs");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(
        &ed(0, "editorError"),
        "text",
        "the file on disk changed since it was read: overwrite it with this text, or reopen it and lose these changes",
    );
    shell.wait_for(&ed(0, "overwrite"), "visible", "true");
    assert_eq!(fs::read_to_string(&file).expect("read"), theirs, "theirs left alone");
    shell.expect(&ed(0, "save"), "enabled", &"true", "still unsaved");
    shell.click(&ed(0, "overwrite"));
    shell.wait_for(&ed(0, "overwrite"), "visible", "false");
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(&file).expect("read"), SAMPLE.replacen("0x13A4", "0x13A5", 1));
    shell.expect(&ed(0, "editorError"), "text", &"", "");
    // Changed again by the other program: reopened from the disk, the editor shows theirs.
    fs::write(&file, &theirs).expect("theirs");
    retype(&shell, &ed(0, "field5"), "2001");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "overwrite"), "visible", "true");
    shell.click(&ed(0, "reopen"));
    shell.wait_for(&ed(0, "textView"), "text", &theirs);
    shell.wait_for(&ed(0, "overwrite"), "visible", "false");
    shell.expect(&ed(0, "save"), "enabled", &"false", "");
}

#[test]
fn a_file_that_is_not_toml_opens_as_text_alone_and_one_that_is_not_text_says_why() {
    let test_text = "\u{feff}format = \"veredas-test\"\r\nversion = 1\r\n\r\ntest \"sorter starts\"\r\n  wait 2 s\r\n";
    let dir = project(&[("sorter.test", test_text.as_bytes()), ("blob.toml", b"a = \"\xff\"\n")]);
    let file = dir.path().join("sorter.test");
    let shell = start(dir.path());
    pick(&shell, "sorter.test");
    let shown = "format = \"veredas-test\"\nversion = 1\n\ntest \"sorter starts\"\n  wait 2 s\n";
    shell.wait_for(&ed(0, "textView"), "text", shown);
    shell.expect(&ed(0, "form"), "visible", &"false", "no form for a file that is not TOML");
    shell.expect(&ed(0, "stamp"), "text", &"", "");
    // Any text is taken, TOML or not, and saved with its endings and its mark.
    select_in_text(&shell, 0, shown, "2 s");
    shell.type_text(&ed(0, "textView"), "= =");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.expect(&ed(0, "editorError"), "text", &"", "");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(&file).expect("read"), test_text.replacen("2 s", "= =", 1));
    // Bytes that are not UTF-8: the editor says where, and holds nothing to save.
    pick(&shell, "blob.toml");
    shell.wait_for(&ed(1, "editorError"), "text", "not text in UTF-8: the byte at offset 5 begins no character");
    shell.expect(&ed(1, "textView"), "text", &"", "");
    shell.expect(&ed(1, "save"), "enabled", &"false", "");
}

#[test]
fn a_file_opens_once_and_nothing_unsaved_is_lost_by_closing_its_dock_or_the_window() {
    let dir = project(&[("channel.toml", SAMPLE.as_bytes()), ("notes.txt", b"one\n")]);
    let shell = start(dir.path());
    open_sample(&shell);
    pick(&shell, "notes.txt");
    shell.wait_for(&ed(1, "textView"), "text", "one\n");
    // Picked again, a file's editor is brought forward, not made again.
    pick(&shell, "channel.toml");
    std::thread::sleep(Duration::from_millis(300));
    shell.expect("oficina/area", "opened", &"2", "");
    shell.expect_value(|| docks(&shell), &r#"[["project",true,false,true,true],["editor0",true,false,true,true],["editor1",true,false,true,true]]"#, "");
    // Whether a dock's close button is on, asked again until it answers `on`.
    let close_enabled = |name: &str, on: bool, what: &str| shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str(name.into())], X::Bool(on), what);
    close_enabled("editor0", true, "a saved editor closes");
    // An unsaved editor's dock does not close: its title bar's close button is off, the group's
    // for the editors tabbed with it too, so no press reaches it; and the window does not close
    // either, saying why.
    retype(&shell, &ed(0, "field4"), "5029");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    close_enabled("editor0", false, "");
    close_enabled("editor1", false, "the editors share one title bar");
    close_enabled("project", true, "the project's own stays on");
    shell.invoke("oficina", "close", &[]);
    let file = dir.path().join("channel.toml");
    shell.wait_for("oficina/status", "text", &format!("Not closed: {} unsaved. Save each, or reopen it from the disk.", file.display()));
    shell.expect_shown("oficina/area", true, "the window stays");
    shell.expect_value(|| docks(&shell), &r#"[["project",true,false,true,true],["editor0",true,false,true,true],["editor1",true,false,true,true]]"#, "every dock as it was");
    // Saved, its close button comes back, and pressed it closes the editors' group; picked
    // again, a file opens with what the disk holds now.
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    close_enabled("editor0", true, "");
    shell.invoke("oficina/area", "pressClose", &[X::Str("editor0".into())]);
    let until = Instant::now() + Duration::from_secs(10);
    while !docks(&shell).contains(r#"["editor0",false,"#) {
        assert!(Instant::now() < until, "editor0 never closed: {}", docks(&shell));
        std::thread::sleep(Duration::from_millis(50));
    }
    shell.eventually(|| docks(&shell).contains(r#"["project",true,false,true,true]"#), &format!("{}", docks(&shell)));
    let theirs = SAMPLE.replacen("0x13A4", "0x13A5", 1).replacen("ratio = 1.5", "ratio = 2.5", 1);
    fs::write(&file, &theirs).expect("theirs");
    pick(&shell, "channel.toml");
    shell.wait_for(&ed(0, "textView"), "text", &theirs);
    shell.eventually(|| docks(&shell).contains(r#"["editor0",true,"#), &format!("{}", docks(&shell)));
    shell.expect("oficina/area", "opened", &"2", "");
}

/// Wait until the editor's text view shows `text`, a no-break space drawn as a space.
fn wait_viewed(shell: &Shell, n: usize, text: &str) {
    let want = text.replace('\u{a0}', " ");
    shell.wait_until(&ed(n, "textView"), "text", Duration::from_secs(10), |t| t.replace('\u{a0}', " ") == want, &want);
}

fn dock_title(shell: &Shell, name: &str) -> X {
    shell.invoke("oficina/area", "dockTitle", &[X::Str(name.into())])
}

/// Where a dock's pane is drawn in the window: left, top, width, height.
fn pane_rect(shell: &Shell, name: &str) -> [f64; 4] {
    let json = shell.invoke("oficina/area", "paneRect", &[X::Str(name.into())]);
    let v: Vec<f64> = json.str().trim_matches(['[', ']']).split(',').map(|n| n.trim().parse().expect("a number")).collect();
    v.try_into().unwrap_or_else(|v| panic!("four numbers: {v:?}"))
}

#[test]
fn a_file_is_kept_as_written_through_both_views_edits_and_saved_so() {
    // Lines ended both ways, dotted keys of one table apart, a basic string with a backslash, a
    // multi-line literal string, an array's elements with comments of their own, no-break spaces.
    let text = "format = \"veredas-example\"\r\nversion = 1\n\nlink.host = \"C:\\\\dir\"\r\nname = 'x'\nlink.port = 7 # seven\r\nnote = '''\nfirst\nsecond'''\nlist = [\n  1, # one\n  2, # two\n]\nwide = \"a\u{a0}b\" # c\u{a0}d\n";
    let dir = project(&[("kept.toml", text.as_bytes())]);
    let file = dir.path().join("kept.toml");
    let shell = start(dir.path());
    pick(&shell, "kept.toml");
    let shown = text.replace("\r\n", "\n");
    wait_viewed(&shell, 0, &shown);
    // The form's rows are laid out after the text shows: each key waited for, never read once (a
    // read under the suite's load found the first rows not yet bound, 2026-12-10).
    for (i, key) in ["format", "version", "link.host", "name", "link.port", "note", "list[0]", "list[1]", "wide"].into_iter().enumerate() {
        shell.wait_for(&ed(0, &format!("fieldRow{i}/key")), "text", key);
    }
    let comments: Vec<String> = [4, 6, 7].iter().map(|i| shell.property(&ed(0, &format!("fieldRow{i}/comment")), "text")).collect();
    assert_eq!(comments, ["seven", "one", "two"], "an array's elements show their own comments");
    // Opened, nothing is unsaved: its lines ended both ways are kept as they are.
    shell.expect(&ed(0, "save"), "enabled", &"false", "");
    shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str("editor0".into())], X::Bool(true), "");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("kept.toml".into()), "");

    // The form: each value written in its own place, in its own quoting, nothing else moved.
    retype(&shell, &ed(0, "field2"), "D:\\dir");
    retype(&shell, &ed(0, "field3"), "it's");
    retype(&shell, &ed(0, "field5"), "only");
    let edited = |t: &str| t.replacen("\"C:\\\\dir\"", "\"D:\\\\dir\"", 1).replacen("'x'", "\"it's\"", 1).replacen("first\nsecond", "only", 1);
    let after_form = edited(&shown);
    wait_viewed(&shell, 0, &after_form);
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("kept.toml •".into()), "the dock marks a file unsaved");

    // The text: a typed edit elsewhere keeps the no-break spaces the view draws as spaces.
    select_in_text(&shell, 0, &after_form, "= 7");
    shell.type_text(&ed(0, "textView"), "= 8");
    shell.wait_for(&ed(0, "field4"), "text", "8");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    let expected = edited(text).replacen("= 7", "= 8", 1);
    assert_eq!(String::from_utf8(fs::read(&file).expect("read")).expect("UTF-8"), expected, "every line with its own ending, every character kept");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("kept.toml".into()), "");
    // The editor sits to the right of the project's tree, above the logs, which keep the window's
    // width.
    let (project, editor, logs) = (pane_rect(&shell, "project"), pane_rect(&shell, "editor0"), pane_rect(&shell, "logs"));
    assert!(editor[0] >= project[0] + project[2], "the editor right of the tree: {editor:?} {project:?}");
    assert!(editor[1] + editor[3] <= logs[1], "the editor above the logs: {editor:?} {logs:?}");
    assert!(editor[2] > 0.0 && editor[3] > 0.0, "{editor:?}");
    assert!(logs[0] <= project[0] && logs[0] + logs[2] >= editor[0] + editor[2], "the logs under both: {logs:?} {project:?} {editor:?}");
}

#[test]
fn a_toml_file_that_does_not_parse_opens_as_its_text_marked_where_it_fails() {
    let text = "format = \"veredas-example\"\nversion = 1\nport = = 7\n";
    let dir = project(&[("broken.toml", text.as_bytes())]);
    let file = dir.path().join("broken.toml");
    let shell = start(dir.path());
    pick(&shell, "broken.toml");
    shell.wait_for(&ed(0, "textView"), "text", text);
    shell.wait_until(&ed(0, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 3, column 8: "), "line 3, column 8");
    shell.wait_for(&ed(0, "errorMarker"), "visible", "true");
    shell.expect(&ed(0, "form"), "enabled", &"false", "");
    shell.expect(&ed(0, "form"), "count", &"0", "no text has parsed yet");
    // Nothing is unsaved: the editor holds what the disk does.
    shell.expect(&ed(0, "save"), "enabled", &"false", "");
    shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str("editor0".into())], X::Bool(true), "");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("broken.toml".into()), "");
    // Mended in the text, its form appears, and it is saved.
    select_in_text(&shell, 0, text, "= = 7");
    shell.type_text(&ed(0, "textView"), "= 8");
    shell.wait_for(&ed(0, "editorError"), "text", "");
    shell.wait_for(&ed(0, "form"), "enabled", "true");
    shell.wait_for(&ed(0, "form"), "count", "3");
    shell.wait_for(&ed(0, "field2"), "text", "8");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("broken.toml •".into()), "");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(&file).expect("read"), text.replacen("= = 7", "= 8", 1));
}

/// Where the editor's text view draws the character at a UTF-16 offset of its text.
fn rect_at(shell: &Shell, n: usize, offset: usize) -> String {
    shell.invoke(&format!("oficina/editor{n}"), "rectAt", &[X::Int(offset as i64)]).str().to_string()
}

#[test]
fn the_error_marker_is_drawn_at_the_character_where_the_text_fails() {
    // On its third line, after characters of one and of two UTF-16 units: `x` fails.
    let text = "format = \"veredas-example\"\nversion = 1\nname = \"ã😀\" x\n";
    let dir = project(&[("marked.toml", text.as_bytes())]);
    let shell = start(dir.path());
    pick(&shell, "marked.toml");
    shell.wait_for(&ed(0, "textView"), "text", text);
    shell.wait_until(&ed(0, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 3, column 14: "), "line 3, column 14");
    shell.wait_for(&ed(0, "errorMarker"), "visible", "true");
    let failing = text[..text.find(" x").expect("the x") + 1].encode_utf16().count();
    let marker = || format!("[{},{}]", shell.property(&ed(0, "errorMarker"), "x"), shell.property(&ed(0, "errorMarker"), "y"));
    shell.eventually(|| marker() == rect_at(&shell, 0, failing), "the marker at the failing character");
    shell.eventually(|| rect_at(&shell, 0, failing) != rect_at(&shell, 0, 0), "a place that is not the text's start");
    shell.eventually(|| rect_at(&shell, 0, failing) != rect_at(&shell, 0, failing - 1), "nor the character before it");
}

#[test]
fn a_typed_edit_is_written_where_it_was_made() {
    let nbsp = "format = \"veredas-example\"\nversion = 1\nport\u{a0}= 7\n";
    let dir = project(&[("nbsp.toml", nbsp.as_bytes()), ("twice.txt", b"one\r\r\ntwo\n"), ("blank.toml", b"x = 1\r\n\r\n\ny = 2\n")]);
    let shell = start(dir.path());
    // A no-break space where TOML wants a space, typed over with a space: the view's text reads
    // the same before and after, and the edit is still the space.
    pick(&shell, "nbsp.toml");
    let viewed = nbsp.replace('\u{a0}', " ");
    wait_viewed(&shell, 0, nbsp);
    shell.wait_until(&ed(0, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 3, column 5: "), "line 3, column 5");
    select_in_text(&shell, 0, &viewed, " = 7");
    shell.invoke(&ed(0, "textView"), "select", &[X::Int(43), X::Int(44)]);
    shell.type_text(&ed(0, "textView"), " ");
    shell.wait_for(&ed(0, "editorError"), "text", "");
    shell.wait_for(&ed(0, "form"), "enabled", "true");
    shell.wait_for(&ed(0, "field2"), "text", "7");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(dir.path().join("nbsp.toml")).expect("read"), viewed);
    // A CR left before a line's CR LF: two line breaks, as the view draws them, and an edit on
    // the next line keeps both.
    pick(&shell, "twice.txt");
    shell.wait_for(&ed(1, "textView"), "text", "one\n\ntwo\n");
    shell.expect(&ed(1, "save"), "enabled", &"false", "opened unmodified");
    select_in_text(&shell, 1, "one\n\ntwo\n", "two");
    shell.type_text(&ed(1, "textView"), "TWO");
    shell.wait_for(&ed(1, "textView"), "text", "one\n\nTWO\n");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(1, "save"), "enabled", "true");
    shell.click(&ed(1, "save"));
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("twice.txt")).expect("read"), b"one\r\r\nTWO\n");
    // Of two blank lines ended differently, the one removed takes its own ending with it.
    pick(&shell, "blank.toml");
    let shown = "x = 1\n\n\ny = 2\n";
    shell.wait_for(&ed(2, "textView"), "text", shown);
    select_in_text(&shell, 2, shown, "x = 1");
    shell.invoke(&ed(2, "textView"), "select", &[X::Int(6), X::Int(7)]);
    shell.key(&ed(2, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(2, "textView"), "text", "x = 1\n\ny = 2\n");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(2, "save"), "enabled", "true");
    shell.click(&ed(2, "save"));
    shell.wait_for(&ed(2, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("blank.toml")).expect("read"), b"x = 1\r\n\ny = 2\n");
}

#[test]
fn a_click_into_the_text_changes_nothing() {
    // Many lines, each holding characters the view draws otherwise: no-break spaces; lone CRs
    // ending lines with line separators in them; a TOML value with a no-break space.
    let nbsp: String = (0..60).map(|i| format!("k{i}\u{a0}v\n")).collect::<String>() + "end\n";
    let lone: String = (0..60).map(|i| format!("a{i}\u{2028}b\r")).collect::<String>() + "end\r";
    let toml: String = (0..60).map(|i| format!("k{i} = \"x\u{a0}y\"\n")).collect::<String>() + "end = 1\n";
    // Lines ended by a CR LF, each with a no-break space, where most lines end by a LF: the
    // clicked line keeps its characters and its ending.
    let mixed: String = (0..60).map(|i| format!("m{i}\u{a0}v\r\n")).collect::<String>() + &(0..70).map(|i| format!("n{i}\n")).collect::<String>() + "end\n";
    let dir = project(&[("many.txt", nbsp.as_bytes()), ("lone.txt", lone.as_bytes()), ("values.toml", toml.as_bytes()), ("mixed.txt", mixed.as_bytes())]);
    let shell = start(dir.path());
    for (n, name, text) in [(0, "mixed.txt", &mixed), (1, "many.txt", &nbsp), (2, "lone.txt", &lone), (3, "values.toml", &toml)] {
        pick(&shell, name);
        let shown = text.replace("\r\n", "\n").replace(['\r', '\u{2028}'], "\n");
        wait_viewed(&shell, n, &shown);
        // Clicked into the text once, on a line of it, and an input method's composition shown at
        // the caret and dropped there (what a person's input method does as they begin an
        // accented letter; Qt reports it as a change of the caret's whole line): nothing typed,
        // nothing changed.
        shell.click(&ed(n, "textScroll"));
        shell.wait_until(&ed(n, "textView"), "activeFocus", Duration::from_secs(30), |f| f == "true", "the focus");
        // The caret moves after the focus arrives: waited for where the click puts it.
        let units = shown.encode_utf16().count();
        shell.wait_until(&ed(n, "textView"), "cursorPosition", Duration::from_secs(10), |p| p.parse::<usize>().is_ok_and(|at| at > 0 && at < units - 4), &format!("{name}: the click on a line of the text"));
        assert_eq!(shell.act(&format!("oficina/editor{n}"), "compose", &[X::Str("é".into())]), X::Bool(true), "{name}: a composition");
        shell.expect(&ed(n, "save"), "enabled", &"false", &format!("{name}: nothing to save"));
        shell.expect_value(|| dock_title(&shell, &format!("editor{n}")), &X::Str(name.into()), &format!("{name}: no mark"));
        // Typed at its end and saved: every other character as the file has it.
        let end = shown.rfind("end").expect("the last line");
        let start16 = shown[..end].encode_utf16().count() as i64;
        shell.invoke(&ed(n, "textView"), "select", &[X::Int(start16), X::Int(start16 + 3)]);
        shell.wait_for(&ed(n, "textView"), "selectedText", "end");
        shell.type_text(&ed(n, "textView"), "END");
        wait_viewed(&shell, n, &format!("{}END{}", &shown[..end], &shown[end + 3..]));
        shell.wait_for(&ed(n, "save"), "enabled", "true");
        shell.click(&ed(n, "save"));
        shell.wait_for(&ed(n, "save"), "enabled", "false");
        let saved = String::from_utf8(fs::read(dir.path().join(name)).expect("read")).expect("UTF-8");
        let at_end = text.rfind("end").expect("the last line");
        assert_eq!(saved, format!("{}END{}", &text[..at_end], &text[at_end + 3..]), "{name}: kept as written but the word typed");
    }
}

#[test]
fn a_toml_file_with_a_cr_before_a_line_s_end_is_marked_there() {
    let text = "format = \"veredas-example\"\r\r\nversion = 1\r\nport = 7\r\n";
    let dir = project(&[("twice.toml", text.as_bytes())]);
    let shell = start(dir.path());
    pick(&shell, "twice.toml");
    // The CR and the CR LF: two line breaks.
    let shown = "format = \"veredas-example\"\n\nversion = 1\nport = 7\n";
    shell.wait_for(&ed(0, "textView"), "text", shown);
    shell.wait_until(&ed(0, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 1, column 27: "), "line 1, column 27");
    shell.wait_for(&ed(0, "errorMarker"), "visible", "true");
    let marker = || format!("[{},{}]", shell.property(&ed(0, "errorMarker"), "x"), shell.property(&ed(0, "errorMarker"), "y"));
    shell.eventually(|| marker() == rect_at(&shell, 0, 26), "the marker where the line ends");
    shell.expect(&ed(0, "form"), "enabled", &"false", "");
    shell.expect(&ed(0, "form"), "count", &"0", "");
    shell.expect(&ed(0, "save"), "enabled", &"false", "");
    shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str("editor0".into())], X::Bool(true), "");
    // Mended: Return typed over the CR's line break.
    select_in_text(&shell, 0, shown, "version");
    shell.invoke(&ed(0, "textView"), "select", &[X::Int(26), X::Int(27)]);
    shell.key(&ed(0, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(0, "editorError"), "text", "");
    shell.wait_for(&ed(0, "form"), "count", "3");
    shell.wait_for(&ed(0, "stamp"), "text", "veredas-example 1");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("twice.toml")).expect("read"), b"format = \"veredas-example\"\r\n\r\nversion = 1\r\nport = 7\r\n");
}

#[test]
fn line_breaks_typed_beside_a_lone_cr_and_undone_keep_every_line() {
    let dir = project(&[("lone.txt", b"one\rtwo\rthree\r"), ("between.txt", b"a\rx\nb\n"), ("undo.txt", b"a\r\nb\nc\n")]);
    let shell = start(dir.path());
    // Return at the start of `two`: saved, and read again, the empty line is there.
    pick(&shell, "lone.txt");
    shell.wait_for(&ed(0, "textView"), "text", "one\ntwo\nthree\n");
    select_in_text(&shell, 0, "one\ntwo\nthree\n", "two");
    shell.invoke(&ed(0, "textView"), "select", &[X::Int(4), X::Int(4)]);
    shell.key(&ed(0, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(0, "textView"), "text", "one\n\ntwo\nthree\n");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("lone.txt")).expect("read"), b"one\r\rtwo\rthree\r");
    // (A click on Reopen stood here: hidden once saved, it was never a click. The file is read
    // from the disk just above.)
    shell.expect(&ed(0, "textView"), "text", "one\n\ntwo\nthree\n", "the view as saved");
    // A line emptied between a CR and a LF: saved, and read again, it is there.
    pick(&shell, "between.txt");
    shell.wait_for(&ed(1, "textView"), "text", "a\nx\nb\n");
    select_in_text(&shell, 1, "a\nx\nb\n", "x");
    shell.key(&ed(1, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(1, "textView"), "text", "a\n\nb\n");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(1, "save"), "enabled", "true");
    shell.click(&ed(1, "save"));
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("between.txt")).expect("read"), b"a\r\rb\n");
    // (A click on Reopen stood here: hidden once saved, it was never a click.)
    shell.expect(&ed(1, "textView"), "text", "a\n\nb\n", "the view as saved");
    // Backspace joining two lines, then Ctrl+Z: as read, nothing to save, no mark.
    pick(&shell, "undo.txt");
    shell.wait_for(&ed(2, "textView"), "text", "a\nb\nc\n");
    select_in_text(&shell, 2, "a\nb\nc\n", "b");
    shell.invoke(&ed(2, "textView"), "select", &[X::Int(2), X::Int(2)]);
    shell.key(&ed(2, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(2, "textView"), "text", "ab\nc\n");
    shell.wait_for(&ed(2, "save"), "enabled", "true");
    shell.key(&ed(2, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(2, "textView"), "text", "a\nb\nc\n");
    shell.wait_for(&ed(2, "save"), "enabled", "false");
    shell.expect_value(|| dock_title(&shell, "editor2"), &X::Str("undo.txt".into()), "");
}

#[test]
fn edits_undone_beside_line_ends_of_every_kind_leave_nothing_to_save() {
    let mac = "format = \"veredas-example\"\rversion = 1\rport = 7\r";
    let dir = project(&[("between.txt", b"a\rx\nb\n"), ("two.txt", b"a\n\r\nb\n"), ("mac.toml", mac.as_bytes())]);
    let shell = start(dir.path());
    // A line emptied between a CR and a LF, then Ctrl+Z.
    pick(&shell, "between.txt");
    shell.wait_for(&ed(0, "textView"), "text", "a\nx\nb\n");
    select_in_text(&shell, 0, "a\nx\nb\n", "x");
    shell.key(&ed(0, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(0, "textView"), "text", "a\n\nb\n");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.key(&ed(0, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(0, "textView"), "text", "a\nx\nb\n");
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("between.txt".into()), "");
    // Two line breaks taken away by two Backspaces, then two Ctrl+Z.
    pick(&shell, "two.txt");
    shell.wait_for(&ed(1, "textView"), "text", "a\n\nb\n");
    select_in_text(&shell, 1, "a\n\nb\n", "b");
    shell.invoke(&ed(1, "textView"), "select", &[X::Int(3), X::Int(3)]);
    shell.key(&ed(1, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(1, "textView"), "text", "a\nb\n");
    shell.key(&ed(1, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(1, "textView"), "text", "ab\n");
    shell.key(&ed(1, "textView"), KEY_Z, CONTROL);
    shell.key(&ed(1, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(1, "textView"), "text", "a\n\nb\n");
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    // An old Mac's TOML file, refused, mended by Return over each line's end, saved with LFs.
    pick(&shell, "mac.toml");
    let shown = "format = \"veredas-example\"\nversion = 1\nport = 7\n";
    shell.wait_for(&ed(2, "textView"), "text", shown);
    shell.wait_until(&ed(2, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 1, column 27: "), "line 1, column 27");
    select_in_text(&shell, 2, shown, "version");
    for (from, line) in [(26, "line 2, column 12: "), (38, "line 3, column 9: "), (47, "")] {
        shell.invoke(&ed(2, "textView"), "select", &[X::Int(from), X::Int(from + 1)]);
        shell.key(&ed(2, "textView"), KEY_RETURN, 0);
        shell.wait_until(&ed(2, "editorError"), "text", Duration::from_secs(10), |e| if line.is_empty() { e.is_empty() } else { e.starts_with(line) }, line);
    }
    shell.wait_for(&ed(2, "form"), "count", "3");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(2, "save"), "enabled", "true");
    shell.click(&ed(2, "save"));
    shell.wait_for(&ed(2, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(dir.path().join("mac.toml")).expect("read"), shown);
}

#[test]
fn a_word_typed_over_line_breaks_undone_and_a_line_end_retyped_are_as_qt_steps_them() {
    let mac = "format = \"veredas-example\"\rversion = 1\rport = 7\r";
    let dir = project(&[("over.txt", b"a\r\nb\nc\n"), ("mac.toml", mac.as_bytes())]);
    let shell = start(dir.path());
    // A word of two keys typed over a selection holding a CR LF, then one Ctrl+Z: as read.
    pick(&shell, "over.txt");
    shell.wait_for(&ed(0, "textView"), "text", "a\nb\nc\n");
    select_in_text(&shell, 0, "a\nb\nc\n", "\nb");
    shell.type_text(&ed(0, "textView"), "XY");
    shell.wait_for(&ed(0, "textView"), "text", "aXY\nc\n");
    shell.key(&ed(0, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(0, "textView"), "text", "a\nb\nc\n");
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("over.txt".into()), "");
    // Backspace at the start of the old Mac TOML file's second line, then Return: the first line's
    // end mended, the error on the second.
    pick(&shell, "mac.toml");
    let shown = "format = \"veredas-example\"\nversion = 1\nport = 7\n";
    shell.wait_for(&ed(1, "textView"), "text", shown);
    select_in_text(&shell, 1, shown, "version");
    shell.invoke(&ed(1, "textView"), "select", &[X::Int(27), X::Int(27)]);
    shell.key(&ed(1, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(1, "textView"), "text", "format = \"veredas-example\"version = 1\nport = 7\n");
    shell.key(&ed(1, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(1, "textView"), "text", shown);
    shell.wait_until(&ed(1, "editorError"), "text", Duration::from_secs(10), |e| e.starts_with("line 2, column 12: "), "line 2, column 12");
}

#[test]
fn an_undo_gives_back_what_qt_holds_and_a_text_set_anew_leaves_no_step_to_undo() {
    let form = "format = \"veredas-example\"\nversion = 1\ns = \"a\u{a0}b\"\nt = 1\n";
    let dir = project(&[("nb.txt", "x\u{a0}y\r\nz\nw\n".as_bytes()), ("ls.txt", "p\u{2028}q\n".as_bytes()), ("re.txt", b"a\rb\n"), ("form.toml", form.as_bytes())]);
    let shell = start(dir.path());
    // A no-break space, a letter and a CR LF line break typed over, then Ctrl+Z: as read.
    pick(&shell, "nb.txt");
    wait_viewed(&shell, 0, "x\u{a0}y\nz\nw\n");
    select_in_text(&shell, 0, "x y\nz\nw\n", "z");
    shell.invoke(&ed(0, "textView"), "select", &[X::Int(1), X::Int(4)]);
    shell.type_text(&ed(0, "textView"), "Q");
    shell.wait_for(&ed(0, "textView"), "text", "xQz\nw\n");
    shell.key(&ed(0, "textView"), KEY_Z, CONTROL);
    wait_viewed(&shell, 0, "x\u{a0}y\nz\nw\n");
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("nb.txt".into()), "");
    // A line separator typed over, then Ctrl+Z: as read.
    pick(&shell, "ls.txt");
    shell.wait_for(&ed(1, "textView"), "text", "p\nq\n");
    select_in_text(&shell, 1, "p\nq\n", "q");
    shell.invoke(&ed(1, "textView"), "select", &[X::Int(1), X::Int(2)]);
    shell.type_text(&ed(1, "textView"), "X");
    shell.wait_for(&ed(1, "textView"), "text", "pXq\n");
    shell.key(&ed(1, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(1, "textView"), "text", "p\nq\n");
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    // Return over a lone CR's line break, then Reopen from disk: no step left to undo.
    pick(&shell, "re.txt");
    shell.wait_for(&ed(2, "textView"), "text", "a\nb\n");
    select_in_text(&shell, 2, "a\nb\n", "b");
    shell.invoke(&ed(2, "textView"), "select", &[X::Int(1), X::Int(2)]);
    shell.key(&ed(2, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(2, "save"), "enabled", "true");
    shell.click(&ed(2, "reopen"));
    shell.wait_for(&ed(2, "save"), "enabled", "false");
    shell.wait_for(&ed(2, "textView"), "canUndo", "false");
    // A form edit the view reads as the same text: no step left to undo either.
    pick(&shell, "form.toml");
    wait_viewed(&shell, 3, form);
    let shown = form.replace('\u{a0}', " ");
    select_in_text(&shell, 3, &shown, "t = 1");
    shell.invoke(&ed(3, "textView"), "select", &[X::Int(shown.find("t = 1").expect("t") as i64 + 5), X::Int(shown.find("t = 1").expect("t") as i64 + 5)]);
    shell.type_text(&ed(3, "textView"), " ");
    shell.wait_for(&ed(3, "textView"), "canUndo", "true");
    retype(&shell, &ed(3, "field2"), "a b");
    shell.wait_for(&ed(3, "field2"), "text", "a b");
    shell.wait_for(&ed(3, "textView"), "canUndo", "false");
    shell.click(&ed(3, "reopen"));
    shell.wait_for(&ed(3, "save"), "enabled", "false");
}

/// Select the UTF-16 units `from..to` of the editor's text view (a line break among them, which its
/// selected text does not read back as one), and wait until the view says so.
fn select_range(shell: &Shell, n: usize, from: i64, to: i64) {
    shell.invoke(&ed(n, "textView"), "select", &[X::Int(from), X::Int(to)]);
    shell.wait_for(&ed(n, "textView"), "selectionStart", &from.to_string());
    shell.wait_for(&ed(n, "textView"), "selectionEnd", &to.to_string());
}

/// Close an editor's dock by its title bar's button, and wait until it is closed.
fn close_editor(shell: &Shell, name: &str) {
    shell.expect_answer("oficina/area", "closeButtonEnabled", &[X::Str(name.into())], X::Bool(true), &format!("{name}: closable"));
    shell.invoke("oficina/area", "pressClose", &[X::Str(name.into())]);
    let until = Instant::now() + Duration::from_secs(20);
    while !docks(shell).contains(&format!("[\"{name}\",false,")) {
        assert!(Instant::now() < until, "{name} never closed: {}", docks(shell));
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_text_set_anew_holds_the_document_s_own_characters_and_a_committed_letter_keeps_its_line_s_end() {
    let form = "format = \"veredas-example\"\nversion = 1\ns = \"a\u{a0}b\"\r\nt = 1\nu = 2\n";
    let dir = project(&[("f.toml", form.as_bytes()), ("p.txt", b"p\r\nq\nr\n"), ("lf.txt", b"ab\r\ncd\nef\n"), ("steps.txt", b"a\r\nb\nc\n")]);
    let file = dir.path().join("f.toml");
    let shell = start(dir.path());
    let shown = "format = \"veredas-example\"\nversion = 1\ns = \"a b\"\nt = 1\nu = 2\n";
    let typed_over = shown.replacen("a b\"\nt", "X", 1);
    // A form edit the view reads as the same text (a no-break space set to a space), saved; then a
    // letter typed over that line's end, and Ctrl+Z: nothing to save.
    pick(&shell, "f.toml");
    wait_viewed(&shell, 0, &form.replace("\r\n", "\n"));
    retype(&shell, &ed(0, "field2"), "a b");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(&file).expect("read"), form.replace('\u{a0}', " "));
    select_in_text(&shell, 0, shown, "a b\"\nt");
    shell.type_text(&ed(0, "textView"), "X");
    shell.wait_for(&ed(0, "textView"), "text", &typed_over);
    shell.key(&ed(0, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(0, "textView"), "text", shown);
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    shell.expect_value(|| dock_title(&shell, "editor0"), &X::Str("f.toml".into()), "");
    // Closed, written by another program (a no-break space again), picked again: the same.
    close_editor(&shell, "editor0");
    fs::write(&file, form).expect("theirs");
    pick(&shell, "f.toml");
    wait_viewed(&shell, 0, &form.replace("\r\n", "\n"));
    select_in_text(&shell, 0, shown, "a b\"\nt");
    shell.type_text(&ed(0, "textView"), "X");
    shell.wait_for(&ed(0, "textView"), "text", &typed_over);
    shell.key(&ed(0, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(0, "textView"), "text", shown);
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    // A line separator typed over a CR LF's line break (Shift+Return), then Reopen from disk:
    // a letter typed over that line's end and Ctrl+Z leave nothing to save.
    pick(&shell, "p.txt");
    shell.wait_for(&ed(1, "textView"), "text", "p\nq\nr\n");
    select_in_text(&shell, 1, "p\nq\nr\n", "q");
    select_range(&shell, 1, 1, 2);
    shell.key(&ed(1, "textView"), KEY_RETURN, SHIFT);
    shell.wait_for(&ed(1, "save"), "enabled", "true");
    shell.click(&ed(1, "reopen"));
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    select_in_text(&shell, 1, "p\nq\nr\n", "p\nq");
    shell.type_text(&ed(1, "textView"), "X");
    shell.wait_for(&ed(1, "textView"), "text", "X\nr\n");
    shell.key(&ed(1, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(1, "textView"), "text", "p\nq\nr\n");
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    // A letter an input method commits keeps its line's ending, though most lines end otherwise.
    pick(&shell, "lf.txt");
    shell.wait_for(&ed(2, "textView"), "text", "ab\ncd\nef\n");
    select_in_text(&shell, 2, "ab\ncd\nef\n", "b");
    shell.invoke(&ed(2, "textView"), "select", &[X::Int(1), X::Int(1)]);
    assert_eq!(shell.act("oficina/editor2", "commit", &[X::Str("é".into())]), X::Bool(true));
    shell.wait_for(&ed(2, "textView"), "text", "aéb\ncd\nef\n");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(2, "save"), "enabled", "true");
    shell.click(&ed(2, "save"));
    shell.wait_for(&ed(2, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(dir.path().join("lf.txt")).expect("read"), "aéb\r\ncd\nef\n");
    // A line break typed over a CR LF's, then Reopen from disk, then a join and Ctrl+Z: the join's
    // step numbered anew, its CR LF given back, nothing to save.
    pick(&shell, "steps.txt");
    shell.wait_for(&ed(3, "textView"), "text", "a\nb\nc\n");
    select_in_text(&shell, 3, "a\nb\nc\n", "b");
    select_range(&shell, 3, 1, 2);
    shell.key(&ed(3, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(3, "save"), "enabled", "true");
    shell.click(&ed(3, "reopen"));
    shell.wait_for(&ed(3, "save"), "enabled", "false");
    select_in_text(&shell, 3, "a\nb\nc\n", "b");
    select_range(&shell, 3, 2, 2);
    shell.key(&ed(3, "textView"), KEY_BACKSPACE, 0);
    shell.wait_for(&ed(3, "textView"), "text", "ab\nc\n");
    shell.key(&ed(3, "textView"), KEY_Z, CONTROL);
    shell.wait_for(&ed(3, "textView"), "text", "a\nb\nc\n");
    shell.wait_for(&ed(3, "save"), "enabled", "false");
}

#[test]
fn a_line_break_typed_over_whole_lines_is_the_one_typed_and_one_an_input_method_commits_too() {
    let dir = project(&[("w.txt", b"a\nb\r\nc\nd\n"), ("e.txt", b"a\n\r\nb\n"), ("i.txt", b"a\n\r\nb\n"), ("all.txt", b"p\nq\nr\r\n")]);
    let shell = start(dir.path());
    // Return over a line selected from its start with its line break (a CR LF, most lines LF):
    // the line break typed, ending as most lines were read (C-253's ninth refute round).
    pick(&shell, "w.txt");
    shell.wait_for(&ed(0, "textView"), "text", "a\nb\nc\nd\n");
    select_in_text(&shell, 0, "a\nb\nc\nd\n", "b");
    select_range(&shell, 0, 2, 4);
    shell.key(&ed(0, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(0, "textView"), "text", "a\n\nc\nd\n");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("w.txt")).expect("read"), b"a\n\nc\nd\n");
    // Return over an empty line's CR LF, selected from its start: the one typed.
    pick(&shell, "e.txt");
    shell.wait_for(&ed(1, "textView"), "text", "a\n\nb\n");
    select_in_text(&shell, 1, "a\n\nb\n", "b");
    select_range(&shell, 1, 2, 3);
    shell.key(&ed(1, "textView"), KEY_RETURN, 0);
    shell.wait_for(&ed(1, "save"), "enabled", "true");
    shell.click(&ed(1, "save"));
    shell.wait_for(&ed(1, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("e.txt")).expect("read"), b"a\n\nb\n");
    // An input method committing a line break over the same: the one committed (nothing else
    // changed in the line Qt reports).
    pick(&shell, "i.txt");
    shell.wait_for(&ed(2, "textView"), "text", "a\n\nb\n");
    select_in_text(&shell, 2, "a\n\nb\n", "b");
    select_range(&shell, 2, 2, 3);
    assert_eq!(shell.act("oficina/editor2", "commit", &[X::Str("\n".into())]), X::Bool(true));
    shell.wait_for(&ed(2, "save"), "enabled", "true");
    shell.click(&ed(2, "save"));
    shell.wait_for(&ed(2, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("i.txt")).expect("read"), b"a\n\nb\n");
    // Everything selected and Return: the line break typed, not the last line's CR LF.
    pick(&shell, "all.txt");
    shell.wait_for(&ed(3, "textView"), "text", "p\nq\nr\n");
    select_in_text(&shell, 3, "p\nq\nr\n", "p");
    select_range(&shell, 3, 0, 6);
    shell.key(&ed(3, "textView"), KEY_RETURN, 0);
    // A text of line breaks alone reads back empty through the driver: its length is read.
    shell.wait_for(&ed(3, "textView"), "length", "1");
    shell.wait_for(&ed(3, "textView"), "lineCount", "2");
    // Pressed once its edit has enabled it, as a person presses it (a press before is none).
    shell.wait_for(&ed(3, "save"), "enabled", "true");
    shell.click(&ed(3, "save"));
    shell.wait_for(&ed(3, "save"), "enabled", "false");
    assert_eq!(fs::read(dir.path().join("all.txt")).expect("read"), b"\n");
}

#[test]
fn an_input_method_s_change_is_the_one_its_event_makes() {
    let files: [(&str, &[u8]); 4] = [("j.txt", b"a\r\n\nc\n"), ("x.txt", b"x\r\nx\nz\n"), ("n.txt", b"a\n\r\n\nb\n"), ("b.txt", b"ab\r\ncd\nef\n")];
    let dir = project(&files);
    let shell = start(dir.path());
    let saved = |n: usize, name: &str| {
        // Pressed once its edit has enabled it, as a person presses it (a press before is none).
        shell.wait_for(&ed(n, "save"), "enabled", "true");
        shell.click(&ed(n, "save"));
        shell.wait_for(&ed(n, "save"), "enabled", "false");
        fs::read(dir.path().join(name)).expect("read")
    };
    // A composition begun over a line's CR LF, the next line empty: that CR LF removed, as a key
    // removes it (C-253's tenth refute round).
    pick(&shell, "j.txt");
    shell.wait_for(&ed(0, "textView"), "text", "a\n\nc\n");
    select_in_text(&shell, 0, "a\n\nc\n", "a");
    select_range(&shell, 0, 1, 2);
    assert_eq!(shell.act("oficina/editor0", "compose", &[X::Str("é".into())]), X::Bool(true));
    shell.wait_for(&ed(0, "textView"), "text", "a\nc\n");
    assert_eq!(saved(0, "j.txt"), b"a\nc\n");
    // Over a whole line with its CR LF, the next line reading the same: that line and its ending.
    pick(&shell, "x.txt");
    shell.wait_for(&ed(1, "textView"), "text", "x\nx\nz\n");
    select_in_text(&shell, 1, "x\nx\nz\n", "x");
    select_range(&shell, 1, 0, 2);
    assert_eq!(shell.act("oficina/editor1", "compose", &[X::Str("é".into())]), X::Bool(true));
    shell.wait_for(&ed(1, "textView"), "text", "x\nz\n");
    assert_eq!(saved(1, "x.txt"), b"x\nz\n");
    // A line break committed over two empty lines' from the first's start: the one committed.
    pick(&shell, "n.txt");
    shell.wait_for(&ed(2, "textView"), "text", "a\n\n\nb\n");
    select_in_text(&shell, 2, "a\n\n\nb\n", "b");
    select_range(&shell, 2, 2, 4);
    assert_eq!(shell.act("oficina/editor2", "commit", &[X::Str("\n".into())]), X::Bool(true));
    shell.wait_for(&ed(2, "textView"), "text", "a\n\nb\n");
    assert_eq!(saved(2, "n.txt"), b"a\n\nb\n");
    // A letter committed over the same letter, then another after it: the line's CR LF kept.
    pick(&shell, "b.txt");
    shell.wait_for(&ed(3, "textView"), "text", "ab\ncd\nef\n");
    select_in_text(&shell, 3, "ab\ncd\nef\n", "b");
    assert_eq!(shell.act("oficina/editor3", "commit", &[X::Str("b".into())]), X::Bool(true));
    assert_eq!(shell.act("oficina/editor3", "commit", &[X::Str("Z".into())]), X::Bool(true));
    shell.wait_for(&ed(3, "textView"), "text", "abZ\ncd\nef\n");
    assert_eq!(saved(3, "b.txt"), b"abZ\r\ncd\nef\n");
}

#[test]
fn an_input_method_s_replacement_and_its_committed_cr_lf_are_the_event_s_own() {
    let text: &[u8] = b"ab\r\ncd\nef\n";
    let files: [(&str, &[u8]); 9] = [("c.txt", text), ("w.txt", text), ("j.txt", text), ("e.txt", b"a\r\n\nc\n"), ("b.txt", text), ("a.txt", text), ("s.txt", text), ("p.txt", text), ("n.txt", text)];
    let dir = project(&files);
    let shell = start(dir.path());
    // A commit holding a CR LF: one line break, as Qt inserts it, written as typed; the line it
    // splits keeps its own CR LF (C-253's eleventh refute round).
    let cases: [(&str, &str, i64, &str, i64, i64, &str, &[u8]); 9] = [
        ("c.txt", "ab\ncd\nef\n", 1, "x\r\ny", 0, 0, "ax\nyb\ncd\nef\n", b"ax\nyb\r\ncd\nef\n"),
        // The word before the caret replaced, on a CR LF line among LF lines: its CR LF kept.
        ("w.txt", "ab\ncd\nef\n", 2, "XY", -2, 2, "XY\ncd\nef\n", b"XY\r\ncd\nef\n"),
        // The character before the caret removed at a line's start: the lines joined, as a
        // Backspace joins them.
        ("j.txt", "ab\ncd\nef\n", 3, "", -1, 1, "abcd\nef\n", b"abcd\nef\n"),
        // The line break before an empty line removed: that CR LF, not the empty line's LF.
        ("e.txt", "a\n\nc\n", 2, "", -1, 1, "a\nc\n", b"a\nc\n"),
        // A range away from the caret, the CR LF between them: the range alone replaced, that
        // CR LF kept (C-253's twelfth refute round). Before the caret, two back over one.
        ("b.txt", "ab\ncd\nef\n", 3, "X", -2, 1, "aX\ncd\nef\n", b"aX\r\ncd\nef\n"),
        // After it.
        ("a.txt", "ab\ncd\nef\n", 2, "X", 1, 1, "ab\nXd\nef\n", b"ab\r\nXd\nef\n"),
        // Starting before the text: Qt's cursor stays at the caret, the range from there.
        ("s.txt", "ab\ncd\nef\n", 0, "X", -1, 1, "Xb\ncd\nef\n", b"Xb\r\ncd\nef\n"),
        // Ending past the text: the cursor's end not moved, the commit inserted at the caret
        // (C-253's thirteenth refute round).
        ("p.txt", "ab\ncd\nef\n", 1, "X", 0, 20, "aXb\ncd\nef\n", b"aXb\r\ncd\nef\n"),
        // A negative length: the range reaching back from its start.
        ("n.txt", "ab\ncd\nef\n", 2, "X", 0, -1, "aX\ncd\nef\n", b"aX\r\ncd\nef\n"),
    ];
    for (n, (name, read, caret, commit, start, length, shown, saved)) in cases.into_iter().enumerate() {
        pick(&shell, name);
        shell.wait_for(&ed(n, "textView"), "text", read);
        select_in_text(&shell, n, read, &read[..1]);
        select_range(&shell, n, caret, caret);
        assert_eq!(shell.act(&format!("oficina/editor{n}"), "commitOver", &[X::Str(commit.into()), X::Int(start), X::Int(length)]), X::Bool(true), "{name}");
        shell.wait_for(&ed(n, "textView"), "text", shown);
        // Pressed once its edit has enabled it, as a person presses it (a press before is none).
        shell.wait_for(&ed(n, "save"), "enabled", "true");
        shell.click(&ed(n, "save"));
        shell.wait_for(&ed(n, "save"), "enabled", "false");
        assert_eq!(fs::read(dir.path().join(name)).expect("read"), saved, "{name}");
    }
}
