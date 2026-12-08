//! The editor (C-253), driven through the window as a person drives it: a file picked in the
//! project's tree opens in an editor; a TOML file as a form and as text, two views of one
//! document, an edit in either shown in the other, a text that does not parse marked where it fails
//! while the form keeps its state; saving writes the file back with its line endings and its mark,
//! never over a file another program changed meanwhile unless the person chooses to; any other
//! text file as text alone; nothing unsaved lost by closing its dock or the window.

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{CONTROL, KEY_A, KEY_RETURN, Shell, X};

const SAMPLE: &str = "\
# A channel to the sorter.
format = \"veredas-channel\"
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
const VALUES: [&str; 14] = ["veredas-channel", "1", "client", "127.0.0.1", "5028", "2000", "true", "1.5", "announce", "id", "length", "4", "512", "kept"];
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
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        shell.click(path);
        let tried = Instant::now() + Duration::from_secs(1);
        while Instant::now() < tried {
            if shell.property(path, "activeFocus") == "true" {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(Instant::now() < until, "{path} never took the focus\nthe shell's log:\n{}", shell.log_text());
    }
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
    shell.wait_for(&ed(0, "stamp"), "text", "veredas-channel 1");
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
    // Clicked where a person sees it, unless the caret is already there: the text view grows with
    // its text, so its own centre can lie below the part shown; and a click lands after Spix
    // answers, so one sent while the text has the focus could land after the selection below and
    // undo it.
    if shell.property(&ed(n, "textView"), "activeFocus") != "true" {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            shell.click(&ed(n, "textScroll"));
            let tried = Instant::now() + Duration::from_secs(1);
            while Instant::now() < tried && shell.property(&ed(n, "textView"), "activeFocus") != "true" {
                std::thread::sleep(Duration::from_millis(20));
            }
            if shell.property(&ed(n, "textView"), "activeFocus") == "true" {
                break;
            }
            assert!(Instant::now() < until, "the text view never took the focus");
        }
        std::thread::sleep(Duration::from_millis(200));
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
    assert_eq!(shell.property(&ed(0, "fieldRow2/comment"), "text"), "dials the device");
    assert_eq!(shell.property(&ed(0, "field0"), "readOnly"), "true", "the stamp is not the form's");
    assert_eq!(shell.property(&ed(0, "field1"), "readOnly"), "true");
    assert_eq!(shell.property(&ed(0, "field4"), "readOnly"), "false");
    assert_eq!(shell.property(&ed(0, "form"), "visible"), "true");
    assert_eq!(shell.property(&ed(0, "save"), "enabled"), "false", "nothing to save yet");
    assert_eq!(shell.property(&ed(0, "fileName"), "text"), dir.path().join("channel.toml").display().to_string());

    // The form: the port typed in decimal comes back in the text in the old value's radix, its
    // comment kept, every other character of the file unmoved.
    retype(&shell, &ed(0, "field4"), "5029");
    let after_form = SAMPLE.replacen("port = 0x13A4  # 5028", "port = 0x13A5  # 5028", 1);
    shell.wait_for(&ed(0, "textView"), "text", &after_form);
    let mut values = VALUES;
    values[4] = "5029";
    wait_fields(&shell, 0, &values);
    assert_eq!(shell.property(&ed(0, "save"), "enabled"), "true", "the file changed");

    // The text: a typed change shows in its field.
    select_in_text(&shell, 0, &after_form, "2000");
    shell.type_text(&ed(0, "textView"), "3000");
    values[5] = "3000";
    wait_fields(&shell, 0, &values);
    let after_text = after_form.replacen("timeout_ms = 2000", "timeout_ms = 3000", 1);
    shell.wait_for(&ed(0, "textView"), "text", &after_text);
    assert_eq!(shell.property(&ed(0, "editorError"), "text"), "");
    // A value of the wrong type typed into the form is refused by name, the text untouched.
    retype(&shell, &ed(0, "field6"), "yes");
    shell.wait_for(&ed(0, "editorError"), "text", "`link.keepalive`: `yes` is neither `true` nor `false`");
    shell.wait_for(&ed(0, "textView"), "text", &after_text);
    // Nothing reached the disk before a save.
    assert_eq!(fs::read_to_string(dir.path().join("channel.toml")).expect("read"), SAMPLE);
    // Leave nothing unsaved: the window would not close.
    shell.click(&ed(0, "reopen"));
    shell.wait_for(&ed(0, "textView"), "text", SAMPLE);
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
    assert_eq!(shell.property(&ed(0, "errorMarker"), "line"), "9");
    assert_eq!(shell.property(&ed(0, "errorMarker"), "column"), "14");
    assert_eq!(shell.property(&ed(0, "form"), "enabled"), "false");
    assert_eq!(fields(&shell, 0), VALUES, "the form shows the last text that parsed");
    assert_eq!(shell.property(&ed(0, "save"), "enabled"), "false", "a text that does not parse is not saved");
    // Yet it is the person's typing, held by the view alone: its editor counts as unsaved, so
    // neither its dock nor the window closes over it.
    assert_eq!(shell.invoke("oficina/area", "closeButtonEnabled", &[X::Str("editor0".into())]), X::Bool(false));
    assert!(shell.property(&ed(0, "reopen"), "visible") == "true");
    shell.invoke("oficina", "close", &[]);
    let file = dir.path().join("channel.toml");
    shell.wait_for("oficina/status", "text", &format!("Not closed: {} unsaved. Save each, or reopen it from the disk.", file.display()));
    // Mended, the text is taken again and the form follows.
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
    assert_eq!(shell.property(&ed(0, "overwrite"), "visible"), "false");
    // Another program writes the file meanwhile.
    let theirs = SAMPLE.replacen("ratio = 1.5", "ratio = 2.5", 1);
    fs::write(&file, &theirs).expect("theirs");
    shell.click(&ed(0, "save"));
    shell.wait_for(
        &ed(0, "editorError"),
        "text",
        "the file on disk changed since it was read: overwrite it with this text, or reopen it and lose these changes",
    );
    shell.wait_for(&ed(0, "overwrite"), "visible", "true");
    assert_eq!(fs::read_to_string(&file).expect("read"), theirs, "theirs left alone");
    assert_eq!(shell.property(&ed(0, "save"), "enabled"), "true", "still unsaved");
    shell.click(&ed(0, "overwrite"));
    shell.wait_for(&ed(0, "overwrite"), "visible", "false");
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(&file).expect("read"), SAMPLE.replacen("0x13A4", "0x13A5", 1));
    assert_eq!(shell.property(&ed(0, "editorError"), "text"), "");
    // Changed again by the other program: reopened from the disk, the editor shows theirs.
    fs::write(&file, &theirs).expect("theirs");
    retype(&shell, &ed(0, "field5"), "2001");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "overwrite"), "visible", "true");
    shell.click(&ed(0, "reopen"));
    shell.wait_for(&ed(0, "textView"), "text", &theirs);
    shell.wait_for(&ed(0, "overwrite"), "visible", "false");
    assert_eq!(shell.property(&ed(0, "save"), "enabled"), "false");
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
    assert_eq!(shell.property(&ed(0, "form"), "visible"), "false", "no form for a file that is not TOML");
    assert_eq!(shell.property(&ed(0, "stamp"), "text"), "");
    // Any text is taken, TOML or not, and saved with its endings and its mark.
    select_in_text(&shell, 0, shown, "2 s");
    shell.type_text(&ed(0, "textView"), "= =");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    assert_eq!(shell.property(&ed(0, "editorError"), "text"), "");
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(fs::read_to_string(&file).expect("read"), test_text.replacen("2 s", "= =", 1));
    // Bytes that are not UTF-8: the editor says where, and holds nothing to save.
    pick(&shell, "blob.toml");
    shell.wait_for(&ed(1, "editorError"), "text", "not text in UTF-8: the byte at offset 5 begins no character");
    assert_eq!(shell.property(&ed(1, "textView"), "text"), "");
    assert_eq!(shell.property(&ed(1, "save"), "enabled"), "false");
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
    assert_eq!(shell.property("oficina/area", "opened"), "2");
    assert_eq!(
        docks(&shell),
        r#"[["project",true,false,true,true],["editor0",true,false,true,true],["editor1",true,false,true,true]]"#
    );
    let close_enabled = |name: &str| shell.invoke("oficina/area", "closeButtonEnabled", &[X::Str(name.into())]);
    assert_eq!(close_enabled("editor0"), X::Bool(true), "a saved editor closes");
    // An unsaved editor's dock does not close: its title bar's close button is off, the group's
    // for the editors tabbed with it too, so no press reaches it; and the window does not close
    // either, saying why.
    retype(&shell, &ed(0, "field4"), "5029");
    shell.wait_for(&ed(0, "save"), "enabled", "true");
    assert_eq!(close_enabled("editor0"), X::Bool(false));
    assert_eq!(close_enabled("editor1"), X::Bool(false), "the editors share one title bar");
    assert_eq!(close_enabled("project"), X::Bool(true), "the project's own stays on");
    shell.invoke("oficina", "close", &[]);
    let file = dir.path().join("channel.toml");
    shell.wait_for("oficina/status", "text", &format!("Not closed: {} unsaved. Save each, or reopen it from the disk.", file.display()));
    assert!(shell.visible("oficina/area"), "the window stays");
    assert_eq!(
        docks(&shell),
        r#"[["project",true,false,true,true],["editor0",true,false,true,true],["editor1",true,false,true,true]]"#,
        "every dock as it was"
    );
    // Saved, its close button comes back, and pressed it closes the editors' group; picked
    // again, a file opens with what the disk holds now.
    shell.click(&ed(0, "save"));
    shell.wait_for(&ed(0, "save"), "enabled", "false");
    assert_eq!(close_enabled("editor0"), X::Bool(true));
    shell.invoke("oficina/area", "pressClose", &[X::Str("editor0".into())]);
    let until = Instant::now() + Duration::from_secs(10);
    while !docks(&shell).contains(r#"["editor0",false,"#) {
        assert!(Instant::now() < until, "editor0 never closed: {}", docks(&shell));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(docks(&shell).contains(r#"["project",true,false,true,true]"#), "{}", docks(&shell));
    let theirs = SAMPLE.replacen("0x13A4", "0x13A5", 1).replacen("ratio = 1.5", "ratio = 2.5", 1);
    fs::write(&file, &theirs).expect("theirs");
    pick(&shell, "channel.toml");
    shell.wait_for(&ed(0, "textView"), "text", &theirs);
    assert!(docks(&shell).contains(r#"["editor0",true,"#), "{}", docks(&shell));
    assert_eq!(shell.property("oficina/area", "opened"), "2");
}
