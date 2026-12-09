//! The editor's document with no window (C-253's model, brought from the own-shell spike's point
//! 2): a form edit changes the characters of one value and nothing else, on every TOML text the
//! suite holds; the text view's edit is held as typed, a text that does not parse with where it
//! fails; the file's bytes come back as they were read, each line with its own ending; a save
//! refuses a file changed on disk. These run in every build of the suite, Qt or none; the
//! window's own (tests/document.rs) drive the editor.

// With the window built in (`shell`), its generated C++ is linked into this test too, and calls
// into cxx-qt's crates and the bridge: the test links them.
#[cfg(feature = "shell")]
extern crate cxx_qt;
#[cfg(feature = "shell")]
extern crate cxx_qt_lib;

use std::collections::BTreeSet;
use std::path::Path;

use veredas_oficina::document::{Document, EditError, Field, Kind, KeyPath, LARGEST, LineEndings, MAX_STEPS, OpenError, ParseError, PathError, SaveError, Scalar, Segment, Step, ViewEdit, is_toml_name};
use veredas_oficina::formats::FORMATS;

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

fn doc(text: &str) -> Document {
    Document::from_bytes(text.as_bytes()).expect("the sample opens")
}

fn path(s: &str) -> KeyPath {
    s.parse().expect("the path reads")
}

fn field(path: &str, value: Scalar, raw: &str, line: usize, comment: Option<&str>, stamp: bool) -> Field {
    Field { path: self::path(path), value, raw: raw.to_string(), line, comment: comment.map(str::to_string), stamp }
}

#[test]
fn the_form_lists_every_scalar_in_the_order_of_the_text() {
    use Scalar::*;
    let d = doc(SAMPLE);
    assert_eq!(
        d.fields(),
        vec![
            field("format", String("veredas-channel".into()), "\"veredas-channel\"", 2, None, true),
            field("version", Integer(1), "1", 3, None, true),
            field("link.role", String("client".into()), "\"client\"", 6, Some("dials the device"), false),
            field("link.host", String("127.0.0.1".into()), "'127.0.0.1'", 7, None, false),
            field("link.port", Integer(5028), "0x13A4", 8, Some("5028"), false),
            field("link.timeout_ms", Integer(2000), "2000", 9, None, false),
            field("link.keepalive", Boolean(true), "true", 10, None, false),
            field("link.ratio", Float(1.5), "1.5", 11, None, false),
            field("frame[0].name", String("announce".into()), "\"announce\"", 15, None, false),
            field("frame[0].fields[0]", String("id".into()), "\"id\"", 16, None, false),
            field("frame[0].fields[1]", String("length".into()), "\"length\"", 16, None, false),
            field("frame[0].limits.min", Integer(4), "4", 17, None, false),
            field("frame[0].limits.max", Integer(512), "512", 17, None, false),
            field("frame[0].\"odd.key\"", String("kept".into()), "\"kept\"", 18, None, false),
        ]
    );
    assert_eq!(d.text(), SAMPLE);
    assert_eq!(d.revision(), 0);
    assert_eq!(d.stamp().map(|s| (s.format, s.version)), Ok(("veredas-channel".to_string(), 1)));
}

#[test]
fn a_form_edit_changes_that_value_alone_in_the_old_value_s_style() {
    // (path, new value, the line before, the line after): every other byte of the file stays.
    let edits: Vec<(&str, Scalar, &str, &str)> = vec![
        ("link.role", Scalar::String("server".into()), "role = \"client\"   # dials the device", "role = \"server\"   # dials the device"),
        ("link.host", Scalar::String("10.0.0.7".into()), "host = '127.0.0.1'", "host = '10.0.0.7'"),
        ("link.host", Scalar::String("it's".into()), "host = '127.0.0.1'", "host = \"it's\""),
        ("link.port", Scalar::Integer(5029), "port = 0x13A4  # 5028", "port = 0x13A5  # 5028"),
        ("link.port", Scalar::Integer(-1), "port = 0x13A4  # 5028", "port = -1  # 5028"),
        ("link.timeout_ms", Scalar::Integer(250), "timeout_ms = 2000", "timeout_ms = 250"),
        ("link.keepalive", Scalar::Boolean(false), "keepalive = true", "keepalive = false"),
        ("link.ratio", Scalar::Float(2.0), "ratio = 1.5", "ratio = 2.0"),
        ("frame[0].fields[1]", Scalar::String("len".into()), "fields = [\"id\", \"length\"]  # in order", "fields = [\"id\", \"len\"]  # in order"),
        ("frame[0].limits.max", Scalar::Integer(1024), "limits = { min = 4, max = 512 }", "limits = { min = 4, max = 1024 }"),
        ("frame[0].\"odd.key\"", Scalar::String("still".into()), "\"odd.key\" = \"kept\"", "\"odd.key\" = \"still\""),
    ];
    for (p, value, before, after) in edits {
        let mut d = doc(SAMPLE);
        d.set(&path(p), value.clone()).unwrap_or_else(|e| panic!("{p}: {e}"));
        assert_eq!(d.text(), SAMPLE.replacen(before, after, 1), "{p}");
        assert_eq!(d.field(&path(p)).map(|f| f.value), Some(value), "{p} reads back");
        assert_eq!(d.revision(), 1, "{p}");
    }
}

#[test]
fn the_same_value_set_again_changes_nothing() {
    let mut d = doc(SAMPLE);
    d.set(&path("link.timeout_ms"), Scalar::Integer(2000)).expect("the same value");
    assert_eq!((d.text(), d.revision()), (SAMPLE, 0));
}

#[test]
fn a_form_edit_that_cannot_be_made_is_refused_by_name_and_changes_nothing() {
    let mut d = doc(SAMPLE);
    let refused = |d: &mut Document, p: &str, v: Scalar| d.set(&path(p), v).unwrap_err();
    assert_eq!(refused(&mut d, "format", Scalar::String("veredas-catalog".into())), EditError::Stamp(path("format")));
    assert_eq!(refused(&mut d, "version", Scalar::Integer(2)), EditError::Stamp(path("version")));
    assert_eq!(
        refused(&mut d, "link.port", Scalar::String("5028".into())),
        EditError::Kind { path: path("link.port"), found: Kind::Integer, sent: Kind::String }
    );
    assert_eq!(refused(&mut d, "link.ratio", Scalar::Integer(2)), EditError::Kind { path: path("link.ratio"), found: Kind::Float, sent: Kind::Integer });
    assert_eq!(refused(&mut d, "link", Scalar::Integer(1)), EditError::NotScalar(path("link")));
    assert_eq!(refused(&mut d, "frame[0].fields", Scalar::Integer(1)), EditError::NotScalar(path("frame[0].fields")));
    assert_eq!(refused(&mut d, "frame[0].limits", Scalar::Integer(1)), EditError::NotScalar(path("frame[0].limits")));
    assert_eq!(refused(&mut d, "link.speed", Scalar::Integer(1)), EditError::NoValue(path("link.speed")));
    assert_eq!(refused(&mut d, "frame[1].name", Scalar::String("x".into())), EditError::NoValue(path("frame[1].name")));
    assert_eq!(refused(&mut d, "link.port[0]", Scalar::Integer(1)), EditError::NoValue(path("link.port[0]")));
    assert_eq!((d.text(), d.revision()), (SAMPLE, 0));
    // The texts a view shows.
    assert_eq!(EditError::Stamp(path("format")).to_string(), "`format` is the file's stamp: its format and version are not the form's to change");
    assert_eq!(
        EditError::Kind { path: path("link.port"), found: Kind::Integer, sent: Kind::String }.to_string(),
        "`link.port` holds an integer, and the form sets a string: a value keeps its type"
    );
    assert_eq!(EditError::NotScalar(path("link")).to_string(), "`link` is no single value: a table or an array is edited as text");
    assert_eq!(EditError::NoValue(path("link.speed")).to_string(), "no value at `link.speed`");
    // A `format` that is not the top-level stamp is an ordinary value.
    let mut nested = doc("format = \"veredas-x\"\nversion = 1\n[t]\nformat = \"csv\"\n");
    nested.set(&path("t.format"), Scalar::String("json".into())).expect("a nested format");
    assert_eq!(nested.text(), "format = \"veredas-x\"\nversion = 1\n[t]\nformat = \"json\"\n");
}

#[test]
fn a_date_time_is_checked_before_it_is_written() {
    let mut d = doc("at = 1979-05-27T07:32:00Z # the first\n");
    assert_eq!(
        d.set(&path("at"), Scalar::Datetime("the 27th".into())).unwrap_err().to_string(),
        "`at`: `the 27th` is not a TOML date-time"
    );
    d.set(&path("at"), Scalar::Datetime("2026-11-22T10:00:00+01:00".into())).expect("a date-time");
    assert_eq!(d.text(), "at = 2026-11-22T10:00:00+01:00 # the first\n");
    assert_eq!(d.fields()[0].value, Scalar::Datetime("2026-11-22T10:00:00+01:00".into()));
}

#[test]
fn line_endings_and_a_byte_order_mark_come_back_as_they_were_read() {
    let crlf = format!("\u{feff}{}", SAMPLE.replace('\n', "\r\n"));
    let mut d = Document::from_bytes(crlf.as_bytes()).expect("CR LF and a mark open");
    assert_eq!((d.text(), d.endings(), d.has_bom()), (SAMPLE, LineEndings::Crlf, true));
    assert_eq!(d.to_bytes(), crlf.as_bytes());
    d.set(&path("link.port"), Scalar::Integer(5029)).expect("an edit");
    assert_eq!(String::from_utf8(d.to_bytes()).expect("UTF-8"), crlf.replacen("0x13A4", "0x13A5", 1));
    // Lines ended both ways come back each with its own: the file read is not modified.
    let mixed = doc("a = 1\r\nb = 2\nc = 3\r\n");
    assert_eq!(mixed.endings(), LineEndings::Mixed { lf: 1, crlf: 2, cr: 0 });
    assert_eq!(mixed.to_bytes(), b"a = 1\r\nb = 2\nc = 3\r\n");
    assert!(!mixed.modified());
    let tie = doc("a = 1\r\nb = 2\n");
    assert_eq!(tie.endings(), LineEndings::Mixed { lf: 1, crlf: 1, cr: 0 });
    assert_eq!(tie.to_bytes(), b"a = 1\r\nb = 2\n");
    // One line and no ending, and an empty file, are LF and come back as they were.
    assert_eq!(doc("a = 1").to_bytes(), b"a = 1");
    assert_eq!((doc("").to_bytes(), doc("").endings()), (Vec::new(), LineEndings::Lf));
}

#[test]
fn bytes_that_are_not_utf8_are_refused_at_their_offset() {
    assert_eq!(Document::from_bytes(b"a = \"\xff\"\n").unwrap_err(), OpenError::NotUtf8 { offset: 5 });
    assert_eq!(Document::from_bytes(b"\xef\xbb\xbfa = \"\xff\"\n").unwrap_err(), OpenError::NotUtf8 { offset: 8 });
    assert_eq!(OpenError::NotUtf8 { offset: 5 }.to_string(), "not text in UTF-8: the byte at offset 5 begins no character");
}

#[test]
fn a_text_that_does_not_parse_is_held_as_typed_with_where_it_fails_and_the_form_keeps_the_last_that_parsed() {
    let mut d = doc(SAMPLE);
    let form = d.fields();
    // The column counts UTF-16 code units, as both views do: `ã` is one, `😀` two.
    let accented = "format = \"veredas-ã\"\nversion = = 1\n";
    let first = ParseError { message: "extra `=`, expected nothing".into(), line: 2, column: 11, offset: 32 };
    assert_eq!(d.set_text(accented).unwrap_err(), first);
    assert_eq!((d.text(), d.revision(), d.unparsed()), (accented, 1, Some(&first)));
    assert_eq!(d.fields(), form, "the form: the last text that parsed");
    assert!(d.is_toml() && d.modified());
    let emoji = "a = \"😀\" x\n";
    let e = d.set_text(emoji).unwrap_err();
    assert_eq!(e, ParseError { message: "unexpected key or value, expected newline, `#`".into(), line: 1, column: 10, offset: 11 });
    assert_eq!(e.to_string(), "line 1, column 10: unexpected key or value, expected newline, `#`");
    assert_eq!((d.text(), d.revision()), (emoji, 2));
    assert_eq!(d.fields(), form);
    // The same text again changes nothing, and says again where it fails.
    assert_eq!(d.set_text(emoji), Err(e.clone()));
    assert_eq!(d.revision(), 2);
    // The form changes nothing while the text does not parse, and such a text is not saved.
    assert_eq!(d.set(&path("link.timeout_ms"), Scalar::Integer(1)), Err(EditError::Unparsed));
    assert_eq!(EditError::Unparsed.to_string(), "the text does not parse: it is mended in the text before the form changes a value");
    let dir = scratch();
    let file = dir.path().join("a.toml");
    std::fs::write(&file, SAMPLE).expect("written");
    assert_eq!(d.save(&file), Err(SaveError::Unparsed));
    assert_eq!(d.save_over(&file), Err(SaveError::Unparsed));
    assert_eq!(SaveError::Unparsed.to_string(), "the text does not parse: mend it before saving");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), SAMPLE, "nothing written");
    // Opening such bytes strictly is refused the same way; as a file, they open as their text.
    assert_eq!(Document::from_bytes(emoji.as_bytes()).unwrap_err(), OpenError::Parse(e.clone()));
    let read = Document::toml_from_bytes(emoji.as_bytes()).expect("held as written");
    assert_eq!((read.text(), read.unparsed(), read.fields(), read.modified(), read.is_toml()), (emoji, Some(&e), Vec::new(), false, true));
    // A text that parses is taken whole, CR LF read as LF; the same text again is no change.
    let edited = SAMPLE.replace("2000", "3000");
    d.set_text(&edited.replace('\n', "\r\n")).expect("a text that parses");
    assert_eq!((d.text(), d.revision(), d.unparsed()), (edited.as_str(), 3, None));
    d.set_text(&edited).expect("the same text");
    assert_eq!(d.revision(), 3);
    assert_eq!(d.field(&path("link.timeout_ms")).map(|f| f.value), Some(Scalar::Integer(3000)));
}

#[test]
fn a_toml_file_that_does_not_parse_opens_as_its_text_to_be_mended() {
    let dir = scratch();
    let file = dir.path().join("broken.toml");
    let text = "format = \"veredas-channel\"\r\nversion = 1\r\nport = = 7\r\n";
    std::fs::write(&file, text).expect("written");
    let mut d = Document::read(&file).expect("opens as its text");
    assert_eq!(d.text(), "format = \"veredas-channel\"\nversion = 1\nport = = 7\n");
    assert_eq!(d.unparsed().map(|e| (e.line, e.column)), Some((3, 8)));
    assert_eq!((d.fields(), d.modified()), (Vec::new(), false));
    d.set_text("format = \"veredas-channel\"\nversion = 1\nport = 7\n").expect("mended");
    assert_eq!(d.field(&path("port")).map(|f| f.value), Some(Scalar::Integer(7)));
    d.save(&file).expect("saved");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "format = \"veredas-channel\"\r\nversion = 1\r\nport = 7\r\n");
}

#[test]
fn a_form_edit_writes_its_value_in_its_place_and_every_other_byte_stays() {
    // Dotted keys of one table apart in the text, a value between them: an edit moves none.
    let dotted = "link.host = \"a\"\nname = 'x'\nlink.port = 7 # seven\n[t]\nu.v = 1\nw = 2\nu.x = 3\n";
    for (p, value, after) in [
        ("link.host", Scalar::String("b".into()), dotted.replacen("\"a\"", "\"b\"", 1)),
        ("link.port", Scalar::Integer(8), dotted.replacen("= 7", "= 8", 1)),
        ("t.u.x", Scalar::Integer(4), dotted.replacen("u.x = 3", "u.x = 4", 1)),
    ] {
        let mut d = doc(dotted);
        d.set(&path(p), value).unwrap_or_else(|e| panic!("{p}: {e}"));
        assert_eq!(d.text(), after, "{p}");
    }
    // Each string keeps its quoting where the new value allows it, escaped as that quoting needs.
    let cases: Vec<(&str, &str, &str)> = vec![
        (r#"s = "C:\\dir""#, r"D:\dir", r#"s = "D:\\dir""#),
        (r#"s = "a""#, "say \"hi\"\tthen\nmore\u{1}", r#"s = "say \"hi\"	then\nmore\u0001""#),
        ("s = 'a'", r"C:\dir", r"s = 'C:\dir'"),
        ("s = 'a'", "tab\there", "s = 'tab\there'"),
        ("s = 'a'", "it's", r#"s = "it's""#),
        ("s = 'a'", "line\nnext", r#"s = "line\nnext""#),
        ("s = '''\nfirst\nsecond'''", "only\nthis", "s = '''\nonly\nthis'''"),
        ("s = '''first'''", "\nled", "s = '''\n\nled'''"),
        ("s = '''\nfirst'''", "has ''' in", "s = \"\"\"\nhas ''' in\"\"\""),
        ("s = '''\nfirst'''", "ends'", "s = '''\nends''''"),
        ("s = '''\nfirst'''", "''both''", "s = '''\n''both'''''"),
        ("s = '''\nfirst'''", "a\rb", "s = \"\"\"\na\\rb\"\"\""),
        ("s = 'a'", "x\u{85}y", "s = 'x\u{85}y'"),
        ("s = 'a'", "del\u{7f}", "s = \"del\\u007F\""),
        ("s = \"a\"", "c1\u{85}", "s = \"c1\u{85}\""),
        ("s = \"\"\"\nfirst \\\n  second\"\"\"", "a \"b\"\nc\\d", "s = \"\"\"\na \\\"b\\\"\nc\\\\d\"\"\""),
        ("s = \"\"\"x\"\"\"", "y", "s = \"\"\"y\"\"\""),
    ];
    for (before, value, after) in cases {
        let text = format!("{before} # kept\nnext = 1\n");
        let mut d = doc(&text);
        d.set(&path("s"), Scalar::String(value.into())).unwrap_or_else(|e| panic!("{before}: {e}"));
        assert_eq!(d.text(), format!("{after} # kept\nnext = 1\n"), "{before} set to {value:?}");
        assert_eq!(d.field(&path("s")).map(|f| f.value), Some(Scalar::String(value.into())), "{before} reads back");
    }
    // Numbers: a radix kept, a float written to read back as a float, NaN and the infinities.
    for (before, value, after) in [
        ("n = 0o17", Scalar::Integer(8), "n = 0o10"),
        ("n = 0b101", Scalar::Integer(2), "n = 0b10"),
        ("n = 0xff", Scalar::Integer(4095), "n = 0xfff"),
        ("n = +3", Scalar::Integer(4), "n = 4"),
        ("x = 1.5", Scalar::Float(3.0), "x = 3.0"),
        ("x = 1.5", Scalar::Float(1e300), "x = 1e300"),
        ("x = 1.5", Scalar::Float(-0.0), "x = -0.0"),
        ("x = 1.5", Scalar::Float(f64::NEG_INFINITY), "x = -inf"),
        ("x = 1.5", Scalar::Float(f64::NAN), "x = nan"),
        ("x = nan", Scalar::Float(1.0), "x = 1.0"),
    ] {
        let mut d = doc(&format!("{before}\n"));
        d.set(&path(&before[..1]), value).unwrap_or_else(|e| panic!("{before}: {e}"));
        assert_eq!(d.text(), format!("{after}\n"), "{before}");
    }
    // The value it holds already, however written, leaves the text as it is.
    let mut d = doc("x = 1e2\n");
    d.set(&path("x"), Scalar::Float(100.0)).expect("the same value");
    assert_eq!((d.text(), d.revision()), ("x = 1e2\n", 0));
}

#[test]
fn an_element_of_an_array_written_over_lines_shows_its_own_comment() {
    let d = doc("list = [\n  1, # one\n  2, # two\n  3 # three\n]\ninline = [4, 5] # all\n");
    let comments: Vec<(String, Option<String>)> = d.fields().into_iter().map(|f| (f.path.to_string(), f.comment)).collect();
    let some = |c: &str| Some(c.to_string());
    assert_eq!(
        comments,
        vec![
            ("list[0]".to_string(), some("one")),
            ("list[1]".to_string(), some("two")),
            ("list[2]".to_string(), some("three")),
            ("inline[0]".to_string(), None),
            ("inline[1]".to_string(), None),
        ]
    );
    // The last element, with no comma after it: its own line's comment alone, none from a line
    // below it (C-253's ninth refute round).
    let d = doc("list = [\n  1,\n  2\n  # later\n]\nm = [\n  3 # three\n  # more\n]\n");
    let comments: Vec<(String, Option<String>)> = d.fields().into_iter().map(|f| (f.path.to_string(), f.comment)).collect();
    assert_eq!(comments, vec![("list[0]".to_string(), None), ("list[1]".to_string(), None), ("m[0]".to_string(), some("three"))]);
}

#[test]
fn each_line_keeps_its_own_ending_through_edits() {
    let text = "a = 1\r\nb = 2\nc = 3\r\nd = '''\nx\ny'''\r\n";
    // A form edit changes that line alone, ending included.
    let mut d = doc(text);
    d.set(&path("b"), Scalar::Integer(5)).expect("an edit");
    assert_eq!(d.to_bytes(), text.replacen("b = 2", "b = 5", 1).as_bytes());
    // A value written over fewer lines drops its own lines' endings, the others' stay.
    d.set(&path("d"), Scalar::String("z".into())).expect("an edit");
    assert_eq!(String::from_utf8(d.to_bytes()).expect("UTF-8"), "a = 1\r\nb = 5\nc = 3\r\nd = '''\nz'''\r\n");
    // A line typed in ends as most lines were read (LF on a tie, as here); the others keep theirs.
    let mut d = doc(text);
    d.set_text("a = 1\nb = 2\nnew = 4\nc = 3\nd = '''\nx\ny'''\n").expect("a line added");
    assert_eq!(String::from_utf8(d.to_bytes()).expect("UTF-8"), "a = 1\r\nb = 2\nnew = 4\nc = 3\r\nd = '''\nx\ny'''\r\n");
    d.set_text("b = 2\nnew = 4\nc = 3\nd = '''\nx\ny'''\n").expect("a line removed");
    assert_eq!(String::from_utf8(d.to_bytes()).expect("UTF-8"), "b = 2\nnew = 4\nc = 3\r\nd = '''\nx\ny'''\r\n");
    // In a file whose lines end by a CR LF, by a CR LF.
    let mut c = doc("a = 1\r\nb = 2\r\n");
    c.set_text("a = 1\nnew = 3\nb = 2\n").expect("a line added");
    assert_eq!(c.to_bytes(), b"a = 1\r\nnew = 3\r\nb = 2\r\n");
}

#[test]
fn a_text_view_s_edit_keeps_the_characters_it_reads_otherwise() {
    // A native text view reads a no-break space back as a space, and a line or paragraph
    // separator as a line feed: an edit elsewhere keeps them as the file has them. With no place
    // said, the change is taken to run from the first character the view reads otherwise to the
    // last.
    let text = "a = \"x\u{a0}y\" # n\u{a0}b\nb = 1 # p\u{2028}q\u{2029}r\n";
    let viewed = "a = \"x y\" # n b\nb = 1 # p\nq\nr\n";
    let mut d = doc(text);
    d.set_view_text(viewed, None).expect("the same text, as the view reads it");
    assert_eq!((d.text(), d.revision()), (text, 0));
    d.set_view_text(&viewed.replacen("b = 1", "b = 2", 1), None).expect("an edit");
    assert_eq!(d.text(), text.replacen("b = 1", "b = 2", 1));
    // Typed next to such a character, the character stays.
    d.set_view_text(&viewed.replacen("b = 1", "b = 2", 1).replacen("x y", "x yz", 1), None).expect("an edit");
    assert_eq!(d.text(), text.replacen("b = 1", "b = 2", 1).replacen("x\u{a0}y", "x\u{a0}yz", 1));
    // What the view's edit replaces is the view's: a no-break space typed over is gone.
    d.set_view_text("a = \"x\" # n b\nb = 2 # p\nq\nr\n", None).expect("an edit");
    assert_eq!(d.text(), "a = \"x\" # n\u{a0}b\nb = 2 # p\u{2028}q\u{2029}r\n");
}

#[test]
fn a_key_path_is_written_as_toml_writes_keys_and_read_back() {
    let cases: Vec<(KeyPath, &str)> = vec![
        (KeyPath(vec![Segment::Key("log".into()), Segment::Index(0), Segment::Key("timestamp".into()), Segment::Key("pattern".into())]), "log[0].timestamp.pattern"),
        (KeyPath::keys(&["odd.key"]), "\"odd.key\""),
        (KeyPath::keys(&["a", "with space", "b"]), "a.\"with space\".b"),
        (KeyPath::keys(&["ação"]), "\"ação\""),
        (KeyPath::keys(&["quo\"te", "back\\slash"]), "\"quo\\\"te\".\"back\\\\slash\""),
        (KeyPath::keys(&["tab\there"]), "\"tab\\u0009here\""),
        (KeyPath::keys(&[""]), "\"\""),
        (KeyPath(vec![Segment::Key("m".into()), Segment::Index(2), Segment::Index(10)]), "m[2][10]"),
    ];
    for (p, text) in cases {
        assert_eq!(p.to_string(), text);
        assert_eq!(text.parse::<KeyPath>(), Ok(p), "{text}");
    }
    let refused = |s: &str| s.parse::<KeyPath>().unwrap_err();
    assert_eq!(refused(""), PathError { at: 0, why: "an empty path" });
    assert_eq!(refused("a."), PathError { at: 2, why: "a key after `.`" });
    assert_eq!(refused("a..b"), PathError { at: 2, why: "a bare key is ASCII letters, digits, `-` and `_`; quote any other" });
    assert_eq!(refused("a[x]"), PathError { at: 1, why: "an index is digits between `[` and `]`" });
    assert_eq!(refused("a[1"), PathError { at: 1, why: "an index is digits between `[` and `]`" });
    assert_eq!(refused("\"open"), PathError { at: 5, why: "a quoted key closes with `\"`" });
    assert_eq!(refused("a b"), PathError { at: 1, why: "`.` or `[` between the steps" });
    assert_eq!(refused("\"\\q\""), PathError { at: 1, why: "an escape is `\\\"`, `\\\\` or `\\uXXXX`" });
}

/// Every TOML text the suite holds to the stamp, as the laws read them (L7: every TOML file that
/// is not a cargo manifest, and every TOML block of a reference under `docs/`).
fn corpus() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    leis::Suite::read(&root).expect("the repository reads").stamped
}

/// The tree's table of formats and the suite's TOML texts name the same formats: no stamped text
/// of the suite is shown without its component, and the table names no format the suite dropped.
#[test]
fn every_toml_text_of_the_suite_comes_back_byte_for_byte_and_covers_every_known_format() {
    let corpus = corpus();
    let mut formats = BTreeSet::new();
    for (place, text) in &corpus {
        let d = Document::from_bytes(text.as_bytes()).unwrap_or_else(|e| panic!("{place}: {e}"));
        assert_eq!(d.to_bytes(), text.as_bytes(), "{place}");
        if let Ok(s) = d.stamp() {
            formats.insert(s.format);
        }
    }
    let known: BTreeSet<String> = FORMATS.iter().map(|(f, _)| f.to_string()).collect();
    assert_eq!(known, formats, "the table of formats against the formats of the suite's TOML texts");
}

/// A value of the same type that differs from `v`.
fn other(v: &Scalar) -> Option<Scalar> {
    Some(match v {
        Scalar::String(s) => Scalar::String(format!("{s}x")),
        Scalar::Integer(n) => Scalar::Integer(n.checked_add(1).unwrap_or(n - 1)),
        Scalar::Float(x) if x.is_finite() => Scalar::Float(x + 0.5),
        Scalar::Float(_) => Scalar::Float(1.5),
        Scalar::Boolean(b) => Scalar::Boolean(!b),
        Scalar::Datetime(_) => return None,
    })
}

#[test]
fn every_value_of_every_toml_text_of_the_suite_edits_alone() {
    let mut edits = 0;
    for (place, text) in corpus() {
        let d = Document::from_bytes(text.as_bytes()).unwrap_or_else(|e| panic!("{place}: {e}"));
        let before = d.fields();
        // At most 40 values of a text, evenly spaced: every edit parses the text again, and a
        // text of thousands of values (ábaco's oracle baseline) would cost minutes.
        let editable: Vec<&Field> = before.iter().filter(|f| !f.stamp).collect();
        let stride = editable.len().div_ceil(40).max(1);
        for f in editable.into_iter().step_by(stride) {
            let Some(new) = other(&f.value) else { continue };
            let mut e = d.clone();
            e.set(&f.path, new.clone()).unwrap_or_else(|err| panic!("{place} `{}`: {err}", f.path));
            edits += 1;
            let after = e.fields();
            assert_eq!(after.len(), before.len(), "{place} `{}`", f.path);
            for (b, a) in before.iter().zip(&after) {
                assert_eq!((&a.path, &a.comment), (&b.path, &b.comment), "{place}: editing `{}` moved a value or a comment", f.path);
                if b.path == f.path {
                    assert_eq!(a.value, new, "{place} `{}` reads back", f.path);
                } else {
                    assert_eq!(a.raw, b.raw, "{place}: editing `{}` changed another value", f.path);
                }
            }
            if !f.raw.contains('\n') {
                let changed: Vec<usize> = text.lines().zip(e.text().lines()).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i + 1).collect();
                assert_eq!(text.lines().count(), e.text().lines().count(), "{place} `{}`", f.path);
                assert_eq!(changed, vec![f.line], "{place}: editing `{}` changed other lines", f.path);
            }
        }
    }
    assert!(edits > 0, "the corpus holds values to edit");
    eprintln!("{edits} edits, each alone");
}

#[test]
fn a_field_is_written_as_a_person_types_it_and_read_back_by_its_kind() {
    let cases: Vec<(Scalar, &str)> = vec![
        (Scalar::String("C:\\dir 'x'".into()), "C:\\dir 'x'"),
        (Scalar::Integer(5028), "5028"),
        (Scalar::Integer(-1), "-1"),
        (Scalar::Float(1.5), "1.5"),
        (Scalar::Float(2.0), "2"),
        (Scalar::Boolean(false), "false"),
        (Scalar::Datetime("1979-05-27T07:32:00Z".into()), "1979-05-27T07:32:00Z"),
    ];
    for (value, text) in cases {
        assert_eq!(value.to_text(), text);
        assert_eq!(Scalar::parse(value.kind(), text), Ok(value.clone()), "{text}");
    }
    // Spaces around a number or a boolean are not part of it; a string keeps them.
    assert_eq!(Scalar::parse(Kind::Integer, " 12 "), Ok(Scalar::Integer(12)));
    assert_eq!(Scalar::parse(Kind::String, " 12 "), Ok(Scalar::String(" 12 ".into())));
    assert_eq!(Scalar::parse(Kind::Float, "inf"), Ok(Scalar::Float(f64::INFINITY)));
    assert!(matches!(Scalar::parse(Kind::Float, "nan"), Ok(Scalar::Float(x)) if x.is_nan()));
    let refused = |k: Kind, t: &str| Scalar::parse(k, t).unwrap_err();
    assert_eq!(refused(Kind::Integer, "0x13A5"), "`0x13A5` is not a whole number from -9223372036854775808 to 9223372036854775807");
    assert_eq!(refused(Kind::Integer, "9223372036854775808"), "`9223372036854775808` is not a whole number from -9223372036854775808 to 9223372036854775807");
    assert_eq!(refused(Kind::Float, "1,5"), "`1,5` is not a number");
    assert_eq!(refused(Kind::Float, "infinity"), "`infinity` is not a number");
    assert_eq!(refused(Kind::Boolean, "yes"), "`yes` is neither `true` nor `false`");
    assert_eq!(refused(Kind::Boolean, "True"), "`True` is neither `true` nor `false`");
    assert_eq!(
        [Kind::String, Kind::Integer, Kind::Float, Kind::Boolean, Kind::Datetime].map(Kind::name),
        ["string", "integer", "float", "boolean", "datetime"]
    );
}

fn scratch() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a scratch folder")
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).expect("listed").map(|e| e.expect("an entry").file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_document_is_saved_whole_over_its_file() {
    let dir = scratch();
    let file = dir.path().join("channel.toml");
    let crlf = format!("\u{feff}{}", SAMPLE.replace('\n', "\r\n"));
    std::fs::write(&file, &crlf).expect("written");
    let mut d = Document::read(&file).expect("opens");
    assert!(d.is_toml() && !d.modified());
    d.set(&path("link.port"), Scalar::Integer(5029)).expect("an edit");
    assert!(d.modified());
    d.save(&file).expect("saved");
    assert!(!d.modified());
    assert_eq!(std::fs::read(&file).expect("read"), crlf.replacen("0x13A4", "0x13A5", 1).into_bytes());
    assert_eq!(names(dir.path()), vec!["channel.toml"], "nothing left beside it");
    // Saved again with no change between: the disk holds what was saved, so it is not refused.
    d.set(&path("link.port"), Scalar::Integer(5030)).expect("an edit");
    d.save(&file).expect("saved again");
    assert_eq!(std::fs::read(&file).expect("read"), crlf.replacen("0x13A4", "0x13A6", 1).into_bytes());
    // An edit and its undoing leave the document unmodified.
    d.set(&path("link.timeout_ms"), Scalar::Integer(1)).expect("an edit");
    assert!(d.modified());
    d.set(&path("link.timeout_ms"), Scalar::Integer(2000)).expect("undone");
    assert!(!d.modified());
}

#[cfg(unix)]
#[test]
fn a_save_keeps_the_file_s_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let file = dir.path().join("secret.toml");
    std::fs::write(&file, "a = 1\n").expect("written");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("0600");
    let mut d = Document::read(&file).expect("opens");
    d.set(&path("a"), Scalar::Integer(2)).expect("an edit");
    d.save(&file).expect("saved");
    assert_eq!(std::fs::metadata(&file).expect("its metadata").permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_save_over_a_file_changed_on_disk_is_refused_and_overwriting_it_is_the_person_s_choice() {
    let dir = scratch();
    let file = dir.path().join("project.toml");
    std::fs::write(&file, "a = 1\n").expect("written");
    let mut d = Document::read(&file).expect("opens");
    d.set(&path("a"), Scalar::Integer(2)).expect("an edit");
    // Another program writes the file meanwhile.
    std::fs::write(&file, "a = 7 # theirs\n").expect("theirs");
    assert_eq!(d.save(&file), Err(SaveError::Changed));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "a = 7 # theirs\n", "theirs left alone");
    assert!(d.modified(), "still unsaved");
    assert_eq!(
        SaveError::Changed.to_string(),
        "the file on disk changed since it was read: overwrite it with this text, or reopen it and lose these changes"
    );
    // Removed meanwhile: refused the same way.
    std::fs::remove_file(&file).expect("removed");
    assert_eq!(d.save(&file), Err(SaveError::Changed));
    assert!(!file.exists());
    // Overwriting is the person's choice, and then the disk holds this text.
    std::fs::write(&file, "a = 7 # theirs\n").expect("theirs");
    d.save_over(&file).expect("overwritten");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "a = 2\n");
    assert!(!d.modified());
    d.set(&path("a"), Scalar::Integer(3)).expect("an edit");
    d.save(&file).expect("saved: the disk holds what was last written");
}

#[test]
fn a_file_that_is_not_toml_is_the_text_view_s_alone() {
    let dir = scratch();
    let file = dir.path().join("sorter.test");
    let text = "\u{feff}format = \"veredas-test\"\r\nversion = 1\r\n\r\ntest \"sorter starts\"\r\n  wait 2 s\r\n";
    std::fs::write(&file, text).expect("written");
    let mut d = Document::read(&file).expect("opens");
    assert!(!d.is_toml());
    assert_eq!(d.fields(), Vec::new(), "no form");
    assert_eq!(d.text(), "format = \"veredas-test\"\nversion = 1\n\ntest \"sorter starts\"\n  wait 2 s\n");
    assert_eq!(d.set(&path("version"), Scalar::Integer(2)), Err(EditError::NotToml));
    // Any text is taken, TOML or not.
    d.set_text("test \"sorter starts\"\n  wait 3 s\n= =\n").expect("any text");
    assert_eq!(d.revision(), 1);
    d.save(&file).expect("saved");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "\u{feff}test \"sorter starts\"\r\n  wait 3 s\r\n= =\r\n");
    assert_eq!(EditError::NotToml.to_string(), "the file is not TOML: it is edited as text");
    // Which files are TOML: by the name's extension, its case aside.
    for (name, toml) in [("a.toml", true), ("A.TOML", true), ("Cargo.toml", true), ("a.toml.bak", false), ("toml", false), (".toml", false), ("a.test", false)] {
        assert_eq!(is_toml_name(Path::new(name)), toml, "{name}");
    }
    // Not UTF-8: refused at its byte, as a TOML file is.
    std::fs::write(&file, b"wait \xff\n").expect("written");
    assert_eq!(Document::read(&file).unwrap_err(), OpenError::NotUtf8 { offset: 5 });
}

#[test]
fn a_file_over_four_mib_a_link_and_a_folder_are_not_opened() {
    let dir = scratch();
    let exact = dir.path().join("exact.toml");
    let mut text = "a = 1\n".to_string();
    text.push_str(&"#".repeat(LARGEST as usize - text.len()));
    std::fs::write(&exact, &text).expect("written");
    assert_eq!(std::fs::metadata(&exact).expect("its size").len(), 4 * 1024 * 1024);
    assert!(Document::read(&exact).is_ok(), "exactly 4 MiB opens");
    let over = dir.path().join("over.log");
    std::fs::write(&over, format!("{text}#")).expect("written");
    assert_eq!(Document::read(&over).unwrap_err(), OpenError::TooLarge { size: 4 * 1024 * 1024 + 1 });
    assert_eq!(
        OpenError::TooLarge { size: 4_194_305 }.to_string(),
        "4194305 bytes: a file over 4 MiB (4 194 304 bytes) is not opened in the editor"
    );
    assert_eq!(Document::read(dir.path()).unwrap_err(), OpenError::NotAFile);
    assert!(matches!(Document::read(&dir.path().join("absent.toml")), Err(OpenError::Read(_))));
    #[cfg(unix)]
    {
        let link = dir.path().join("link.toml");
        std::os::unix::fs::symlink(&exact, &link).expect("a link");
        assert_eq!(Document::read(&link).unwrap_err(), OpenError::Link);
        assert_eq!(OpenError::Link.to_string(), "a link: the editor opens no link, only the file itself");
    }
}

#[cfg(unix)]
#[test]
fn a_save_that_cannot_write_leaves_nothing_beside_the_file() {
    let dir = scratch();
    let file = dir.path().join("a.toml");
    std::fs::write(&file, "a = 1\n").expect("written");
    let mut d = Document::read(&file).expect("opens");
    d.set(&path("a"), Scalar::Integer(2)).expect("an edit");
    // The file's name taken by a folder holding something: the rename over it fails.
    std::fs::remove_file(&file).expect("removed");
    std::fs::create_dir(&file).expect("a folder in its place");
    std::fs::write(file.join("inside"), "x").expect("something inside");
    assert!(matches!(d.save_over(&file), Err(SaveError::Write(_))));
    assert_eq!(names(dir.path()), vec!["a.toml"], "nothing left beside it");
    assert!(d.modified(), "still unsaved");
}

#[test]
fn a_text_view_s_edit_is_written_where_the_view_made_it() {
    let at = |at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Same });
    // A no-break space typed over with a space: the view's text reads the same before and after,
    // and the place says what went.
    let mut d = Document::toml_from_bytes("format = \"veredas-channel\"\nversion = 1\nport\u{a0}= 7\n".as_bytes()).expect("opens");
    assert!(d.unparsed().is_some(), "a no-break space is no TOML whitespace");
    let viewed = "format = \"veredas-channel\"\nversion = 1\nport = 7\n";
    d.set_view_text(viewed, None).expect_err("no place said: nothing taken to change");
    assert_eq!(d.revision(), 0);
    d.set_view_text(viewed, at(43, 1, 1)).expect("the space typed over it parses");
    assert_eq!(d.text(), viewed);
    // A CR left before a line's CR LF (a file converted twice): two line breaks, as the view
    // draws them, and an edit on the next line keeps both.
    let mut d = Document::plain_from_bytes(b"one\r\r\ntwo\n").expect("opens");
    assert_eq!((d.text(), d.modified()), ("one\n\ntwo\n", false));
    d.set_view_text("one\n\nTWO\n", at(5, 3, 3)).expect("an edit");
    assert_eq!(d.to_bytes(), b"one\r\r\nTWO\n");
    let mut d = Document::plain_from_bytes(b"one\r\r\ntwo\n").expect("opens");
    d.set_view_text("one\n\nTWO\n", None).expect("an edit, its place guessed");
    assert_eq!(d.to_bytes(), b"one\r\r\nTWO\n");
    // Of two blank lines ended differently, the one removed takes its own ending with it.
    let mut d = doc("x = 1\r\n\r\n\ny = 2\n");
    d.set_view_text("x = 1\n\ny = 2\n", at(6, 1, 0)).expect("the CR LF blank line removed");
    assert_eq!(d.to_bytes(), b"x = 1\r\n\ny = 2\n");
    let mut d = doc("x = 1\r\n\r\n\ny = 2\n");
    d.set_view_text("x = 1\n\ny = 2\n", at(7, 1, 0)).expect("the LF blank line removed");
    assert_eq!(d.to_bytes(), b"x = 1\r\n\r\ny = 2\n");
    // The place counts UTF-16 units, as Qt does: a character beyond the first plane is two.
    let mut d = doc("a = \"😀\" # x\u{a0}y\n");
    d.set_view_text("a = \"😀\" # x Zy\n", at(13, 0, 1)).expect("typed after the no-break space");
    assert_eq!(d.text(), "a = \"😀\" # x\u{a0}Zy\n");
    // A place that does not fit the text (its numbers do not add up, it splits a character, or
    // the view differs outside it) is not trusted: the change is guessed.
    for wrong in [at(99, 0, 1), at(13, 0, 2), at(6, 0, 1), at(7, 0, 1), at(0, 0, 1)] {
        let mut d = doc("a = \"😀\" # x\u{a0}y\n");
        d.set_view_text("a = \"😀\" # x Zy\n", wrong).expect("an edit");
        assert_eq!(d.text(), "a = \"😀\" # x\u{a0}Zy\n", "{wrong:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_save_writes_a_new_file_and_renames_it_over_the_old() {
    use std::os::unix::fs::MetadataExt;
    let dir = scratch();
    let file = dir.path().join("a.toml");
    std::fs::write(&file, "a = 1\n").expect("written");
    // A second name for the old file: written in place, it would show the new bytes too.
    let other = dir.path().join("other-name");
    std::fs::hard_link(&file, &other).expect("a hard link");
    let before = std::fs::metadata(&file).expect("its metadata").ino();
    let mut d = Document::read(&file).expect("opens");
    d.set(&path("a"), Scalar::Integer(2)).expect("an edit");
    d.save(&file).expect("saved");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "a = 2\n");
    assert_eq!(std::fs::read_to_string(&other).expect("read"), "a = 1\n", "the old file untouched");
    assert_ne!(std::fs::metadata(&file).expect("its metadata").ino(), before, "a new file in its place");
}

#[test]
fn a_cr_left_before_a_line_s_end_is_refused_in_toml_where_it_stands() {
    // A file converted twice: its first line ends CR CR LF. TOML refuses the CR not followed by a
    // LF, as core's reader does: the document holds the text as written, marked there.
    let text = "format = \"veredas-channel\"\r\r\nversion = 1\r\nport = 7\r\n";
    let mut d = Document::toml_from_bytes(text.as_bytes()).expect("opens as its text");
    let e = d.unparsed().cloned().expect("refused");
    assert_eq!((e.line, e.column, e.offset, e.message.as_str()), (1, 27, 26, "carriage return must be followed by newline, expected newline"));
    assert_eq!(d.view_offset(e.offset), 26, "where the view draws the line's end");
    assert_eq!((d.fields(), d.modified()), (Vec::new(), false));
    assert!(d.stamp().is_err(), "core's reader refuses the file's own text too");
    assert_eq!(d.to_bytes(), text.as_bytes(), "kept as written");
    // A lone CR inside a string written over lines: TOML's own words of it, where it stands, as
    // the view draws it a line break (C-253's ninth refute round).
    for quote in ["\"\"\"", "'''"] {
        let text = format!("format = \"veredas-x\"\nversion = 1\ns = {quote}a\rb{quote}\n");
        let d = Document::toml_from_bytes(text.as_bytes()).expect("opens as its text");
        let e = d.unparsed().cloned().expect("refused");
        assert_eq!((e.line, e.column, e.message.as_str()), (3, 9, "carriage return must be followed by newline, expected newline"), "{quote}");
        assert!(d.stamp().is_err(), "core's reader refuses the file's own text too");
        // A CR left before a CR LF there (a file converted twice): the same words, at that CR (the
        // tenth round).
        let twice = format!("format = \"veredas-x\"\nversion = 1\ns = {quote}a\r\r\nb{quote}\n");
        let d = Document::toml_from_bytes(twice.as_bytes()).expect("opens as its text");
        let e = d.unparsed().cloned().expect("refused");
        assert_eq!((e.line, e.column, e.message.as_str()), (3, 9, "carriage return must be followed by newline, expected newline"), "{quote} twice");
        // The lines before it ended by CR LF: the CR's place in the file counted over them (the
        // eleventh round), alone and before a CR LF.
        for cr in ["\r", "\r\r\n"] {
            let crlf = format!("format = \"veredas-x\"\r\nversion = 1\r\ns = {quote}a{cr}b{quote}\r\n");
            let d = Document::toml_from_bytes(crlf.as_bytes()).expect("opens as its text");
            let e = d.unparsed().cloned().expect("refused");
            assert_eq!((e.line, e.column, e.message.as_str()), (3, 9, "carriage return must be followed by newline, expected newline"), "{quote} {cr:?} after CR LF lines");
        }
    }
    // An error before the CR is the one said.
    let earlier = Document::toml_from_bytes(b"a = = 1\r\r\nb = 2\r\n").expect("opens");
    assert_eq!(earlier.unparsed().map(|e| (e.line, e.column)), Some((1, 5)));
    // Mended in the view: the CR's line break, the first of the two the view draws, removed.
    let viewed = "format = \"veredas-channel\"\nversion = 1\nport = 7\n";
    let at = |at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Same });
    d.set_view_text(viewed, at(26, 1, 0)).expect("mended");
    assert_eq!(d.to_bytes(), b"format = \"veredas-channel\"\r\nversion = 1\r\nport = 7\r\n");
    assert_eq!(d.stamp().map(|s| (s.format, s.version)), Ok(("veredas-channel".to_string(), 1)));
}

#[cfg(unix)]
#[test]
fn a_save_makes_its_file_beside_new_and_never_writes_through_what_lies_there() {
    let dir = scratch();
    let file = dir.path().join("a.toml");
    std::fs::write(&file, "a = 1\n").expect("written");
    // A link and a file left where a save writes beside (a cloned repository may carry them).
    let victim = dir.path().join("victim.txt");
    std::fs::write(&victim, "theirs\n").expect("written");
    std::os::unix::fs::symlink(&victim, dir.path().join("a.toml.oficina-new")).expect("a link");
    std::fs::write(dir.path().join("a.toml.oficina-new-1"), "left\n").expect("written");
    let mut d = Document::read(&file).expect("opens");
    d.set(&path("a"), Scalar::Integer(2)).expect("an edit");
    d.save(&file).expect("saved");
    assert_eq!(std::fs::read_to_string(&victim).expect("read"), "theirs\n", "nothing written through the link");
    assert_eq!(std::fs::read_link(dir.path().join("a.toml.oficina-new")).expect("still a link"), victim);
    assert_eq!(std::fs::read_to_string(dir.path().join("a.toml.oficina-new-1")).expect("read"), "left\n");
    assert!(std::fs::symlink_metadata(&file).expect("its metadata").is_file(), "the saved file a file");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "a = 2\n");
    assert_eq!(names(dir.path()), ["a.toml", "a.toml.oficina-new", "a.toml.oficina-new-1", "victim.txt"]);
    assert_eq!(Document::read(&file).expect("opens again").text(), "a = 2\n");
}

#[test]
fn a_lone_cr_ends_a_line_and_a_line_break_typed_ends_as_most_lines_do() {
    let at = |at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Same });
    // A file whose lines end in a lone CR (an old Mac's): each is a line, as the view draws it.
    let mut d = Document::plain_from_bytes(b"one\rtwo\rthree\r").expect("opens");
    assert_eq!((d.text(), d.endings(), d.modified()), ("one\ntwo\nthree\n", LineEndings::Cr, false));
    // Return at the start of `two`: an empty line, ended as most lines are, kept apart.
    d.set_view_text("one\n\ntwo\nthree\n", at(4, 0, 1)).expect("a line break typed");
    assert_eq!(d.to_bytes(), b"one\r\rtwo\rthree\r");
    assert_eq!(Document::plain_from_bytes(&d.to_bytes()).expect("read again").text(), "one\n\ntwo\nthree\n");
    // A line ended by a CR emptied before a line ended by a LF: written `\r\n`, it would read as
    // one line ended by a CR LF; the emptied line ends by a CR, apart.
    let mut d = Document::plain_from_bytes(b"a\rx\nb\n").expect("opens");
    assert_eq!(d.endings(), LineEndings::Mixed { lf: 2, crlf: 0, cr: 1 });
    d.set_view_text("a\n\nb\n", at(2, 1, 0)).expect("x taken away");
    assert_eq!(d.to_bytes(), b"a\r\rb\n");
    assert_eq!(Document::plain_from_bytes(&d.to_bytes()).expect("read again").text(), "a\n\nb\n");
    // A line break typed over another, Qt's place said, ends as most lines do: the stray CR of a
    // TOML file converted twice mended by Return over it.
    let text = "format = \"veredas-channel\"\r\r\nversion = 1\r\nport = 7\r\n";
    let mut d = Document::toml_from_bytes(text.as_bytes()).expect("opens");
    let shown = "format = \"veredas-channel\"\n\nversion = 1\nport = 7\n";
    assert_eq!(d.text(), shown, "the CR and the CR LF two line breaks, as the view draws them");
    d.set_view_text(shown, at(26, 1, 1)).expect("Return over the first line break");
    assert_eq!(d.to_bytes(), b"format = \"veredas-channel\"\r\n\r\nversion = 1\r\nport = 7\r\n");
    // With no place said, the same text is no change.
    let mut same = Document::toml_from_bytes(text.as_bytes()).expect("opens");
    same.set_view_text(shown, None).expect_err("still refused");
    assert_eq!((same.revision(), same.to_bytes()), (0, text.as_bytes().to_vec()));
}

#[test]
fn a_line_break_taken_away_and_put_back_ends_as_it_did() {
    let new = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::New(n) });
    let undo = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Undo(n) });
    // Backspace at the start of `b` joins it to `a`, whose CR LF goes; undone, the line break
    // comes back at that place with its CR LF, though most lines end by a LF.
    let mut d = Document::plain_from_bytes(b"a\r\nb\nc\n").expect("opens");
    d.set_view_text("ab\nc\n", new(1, 1, 1, 0)).expect("joined");
    assert_eq!(d.to_bytes(), b"ab\nc\n");
    d.set_view_text("a\nb\nc\n", undo(1, 1, 0, 1)).expect("undone");
    assert_eq!(d.to_bytes(), b"a\r\nb\nc\n");
    assert!(!d.modified(), "an edit and its undoing: unmodified");
    // Two lines taken away and put back: both endings, in order.
    let mut d = Document::plain_from_bytes(b"a\r\nb\rc\nd\n").expect("opens");
    d.set_view_text("ad\n", new(1, 1, 4, 0)).expect("two lines taken away");
    d.set_view_text("a\nb\nc\nd\n", undo(1, 1, 0, 4)).expect("undone");
    assert!(!d.modified());
    // A line break typed elsewhere after it is no undoing: it ends as most lines do.
    let mut d = Document::plain_from_bytes(b"a\r\nb\nc\n").expect("opens");
    d.set_view_text("ab\nc\n", new(1, 1, 1, 0)).expect("joined");
    d.set_view_text("ab\nc\n\n", new(2, 5, 0, 1)).expect("a line added at the end");
    assert_eq!(d.to_bytes(), b"ab\nc\n\n");
}

#[test]
fn an_empty_line_kept_apart_from_a_cr_ends_as_its_own_once_it_holds_anything() {
    let new = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::New(n) });
    let undo = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Undo(n) });
    let plain = |b: &[u8]| Document::plain_from_bytes(b).expect("opens");
    // (a) Emptied, then undone: as read.
    let mut d = plain(b"a\rx\nb\n");
    d.set_view_text("a\n\nb\n", new(1, 2, 1, 0)).expect("x taken away");
    assert_eq!(d.to_bytes(), b"a\r\rb\n");
    d.set_view_text("a\nx\nb\n", undo(1, 2, 0, 1)).expect("undone");
    assert_eq!((d.to_bytes(), d.modified()), (b"a\rx\nb\n".to_vec(), false));
    // (b) A line taken away whole beside an empty line, then undone: the empty line's ending as read.
    let mut d = plain(b"a\rb\n\nc\n");
    d.set_view_text("a\n\nc\n", new(1, 2, 2, 0)).expect("b taken away");
    assert_eq!(d.to_bytes(), b"a\r\rc\n");
    d.set_view_text("a\nb\n\nc\n", undo(1, 2, 0, 2)).expect("undone");
    assert_eq!((d.to_bytes(), d.modified()), (b"a\rb\n\nc\n".to_vec(), false));
    // (c) Emptied, then typed into: the line's own LF.
    let mut d = plain(b"a\rx\nb\n");
    d.set_view_text("a\n\nb\n", new(1, 2, 1, 0)).expect("x taken away");
    d.set_view_text("a\ny\nb\n", new(2, 2, 0, 1)).expect("y typed");
    assert_eq!(d.to_bytes(), b"a\ry\nb\n");
    // (d) Return after a CR, then typed into: the line break typed ends as most lines do.
    let mut d = plain(b"a\rb\nc\nd\n");
    d.set_view_text("a\n\nb\nc\nd\n", new(1, 2, 0, 1)).expect("Return");
    assert_eq!(d.to_bytes(), b"a\r\rb\nc\nd\n");
    d.set_view_text("a\nz\nb\nc\nd\n", new(2, 2, 0, 1)).expect("z typed");
    assert_eq!(d.to_bytes(), b"a\rz\nb\nc\nd\n");
}

#[test]
fn a_toml_file_of_an_old_mac_s_line_ends_is_mended_by_line_breaks_typed_over_them() {
    let at = |at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Same });
    let text = "format = \"veredas-channel\"\rversion = 1\rport = 7\r";
    let shown = "format = \"veredas-channel\"\nversion = 1\nport = 7\n";
    let mut d = Document::toml_from_bytes(text.as_bytes()).expect("opens");
    assert_eq!((d.text(), d.endings()), (shown, LineEndings::Cr));
    assert_eq!(d.unparsed().map(|e| (e.line, e.column)), Some((1, 27)));
    // Return over each line's end: a line break written in a TOML file ends by no lone CR.
    d.set_view_text(shown, at(26, 1, 1)).expect_err("the next line still ends by a CR");
    assert_eq!(d.unparsed().map(|e| (e.line, e.column)), Some((2, 12)));
    d.set_view_text(shown, at(38, 1, 1)).expect_err("the last line still ends by a CR");
    d.set_view_text(shown, at(47, 1, 1)).expect("mended");
    assert_eq!(d.to_bytes(), shown.as_bytes());
    // Mixed, more lines by a CR than by a LF: the line break written ends by a LF.
    let mut m = Document::toml_from_bytes(b"a = 1\rb = 2\rc = 3\n").expect("opens");
    m.set_view_text("a = 1\nb = 2\nc = 3\n", at(5, 1, 1)).expect_err("b's line still ends by a CR");
    assert_eq!(m.to_bytes(), b"a = 1\nb = 2\rc = 3\n");
    // A CR's line before a later error: the CR is said, at its line's end.
    let later = Document::toml_from_bytes(b"a = 1\r\r\nb = = 2\r\n").expect("opens");
    assert_eq!(later.unparsed().map(|e| (e.line, e.column)), Some((1, 6)));
}

#[test]
fn line_breaks_taken_away_come_back_as_they_were_only_by_their_undoing() {
    let new = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::New(n) });
    let undo = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Undo(n) });
    // Two line breaks taken away one after the other, undone in turn: as read.
    let mut d = Document::plain_from_bytes(b"a\n\r\nb\n").expect("opens");
    d.set_view_text("a\nb\n", new(1, 2, 1, 0)).expect("the CR LF taken away");
    d.set_view_text("ab\n", new(2, 1, 1, 0)).expect("the LF taken away");
    d.set_view_text("a\nb\n", undo(2, 1, 0, 1)).expect("undone");
    d.set_view_text("a\n\nb\n", undo(1, 2, 0, 1)).expect("undone");
    assert_eq!((d.to_bytes(), d.modified()), (b"a\n\r\nb\n".to_vec(), false));
    // Another edit between: the line break put back at the same place is a new one.
    let mut d = Document::plain_from_bytes(b"a\r\nb\nc\n").expect("opens");
    d.set_view_text("ab\nc\n", new(1, 1, 1, 0)).expect("joined");
    d.set_view_text("ab\nc\nx", new(2, 5, 0, 1)).expect("x typed at the end");
    d.set_view_text("a\nb\nc\nx", new(3, 1, 0, 1)).expect("Return where the join was");
    assert_eq!(d.to_bytes(), b"a\nb\nc\nx");
}

#[test]
fn an_undo_step_gives_back_the_endings_it_began_with_and_nothing_else_does() {
    let new = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::New(n) });
    let same = |at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Same });
    let undo = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Undo(n) });
    // A word typed over a selection holding a CR LF, its second key part of the first's step;
    // that one step undone: as read.
    let mut d = Document::plain_from_bytes(b"a\r\nb\nc\n").expect("opens");
    d.set_view_text("aX\nc\n", new(1, 1, 2, 1)).expect("X over the selection");
    d.set_view_text("aXY\nc\n", same(2, 0, 1)).expect("Y, the same step");
    d.set_view_text("a\nb\nc\n", undo(1, 1, 2, 2)).expect("the step undone");
    assert_eq!((d.to_bytes(), d.modified()), (b"a\r\nb\nc\n".to_vec(), false));
    // Backspace, then Return typed at the same place in an old Mac's TOML file: a new step, so the
    // line break typed is no CR, and the error moves on to the next line.
    let mac = "format = \"veredas-channel\"\rversion = 1\rport = 7\r";
    let mut m = Document::toml_from_bytes(mac.as_bytes()).expect("opens");
    m.set_view_text("format = \"veredas-channel\"version = 1\nport = 7\n", new(1, 26, 1, 0)).expect_err("joined");
    m.set_view_text("format = \"veredas-channel\"\nversion = 1\nport = 7\n", new(2, 26, 0, 1)).expect_err("the next line still ends by a CR");
    assert_eq!(m.unparsed().map(|e| (e.line, e.column)), Some((2, 12)));
    // A step undone to another text than it began on (a form edit between, its text set anew):
    // the line break put back ends as most lines do.
    let mut f = doc("x = 1\r\n\r\ny = 2\nz = 3\n");
    f.set_view_text("x = 1\r\ny = 2\nz = 3\n".replace('\r', "").as_str(), new(1, 6, 1, 0)).expect("joined");
    f.set(&path("x"), Scalar::Integer(2)).expect("a form edit");
    f.set(&path("x"), Scalar::Integer(1)).expect("and back");
    f.set_view_text("x = 1\n\ny = 2\nz = 3\n", undo(1, 6, 0, 1)).expect("an undo after them");
    assert_eq!(f.to_bytes(), b"x = 1\r\n\ny = 2\nz = 3\n");
}

#[test]
fn line_breaks_written_in_a_toml_file_of_lone_crs_end_as_the_rest_of_its_lines_do() {
    let at = |at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::New(1) });
    // More lines by a CR LF than by a LF: a CR LF.
    let mut d = Document::toml_from_bytes(b"a = 1\rb = 2\rc = 3\rd = 4\r\ne = 5\r\n").expect("opens");
    d.set_view_text("a = 1\nb = 2\nc = 3\nd = 4\ne = 5\n", at(5, 1, 1)).expect_err("b's line still ends by a CR");
    assert_eq!(d.to_bytes(), b"a = 1\r\nb = 2\rc = 3\rd = 4\r\ne = 5\r\n");
    // As many by a LF: a LF.
    let mut t = Document::toml_from_bytes(b"a = 1\rb = 2\rc = 3\rd = 4\r\ne = 5\n").expect("opens");
    t.set_view_text("a = 1\nb = 2\nc = 3\nd = 4\ne = 5\n", at(5, 1, 1)).expect_err("b's line still ends by a CR");
    assert_eq!(t.to_bytes(), b"a = 1\nb = 2\rc = 3\rd = 4\r\ne = 5\n");
    // Two empty lines after a line ended by a CR: each kept apart by a CR, both read back.
    let mut e = Document::plain_from_bytes(b"a\rb\nc\n").expect("opens");
    e.set_view_text("a\n\nb\nc\n", at(2, 0, 1)).expect("Return");
    e.set_view_text("a\n\n\nb\nc\n", Some(ViewEdit { at: 3, removed: 0, added: 1, step: Step::New(2) })).expect("Return again");
    assert_eq!(e.to_bytes(), b"a\r\r\rb\nc\n");
    assert_eq!(Document::plain_from_bytes(&e.to_bytes()).expect("read again").text(), "a\n\n\nb\nc\n");
}

#[test]
fn characters_qt_holds_are_written_as_it_holds_them_and_an_undo_gives_them_back() {
    let edit = |at: usize, removed: usize, added: usize, step: Step| ViewEdit { at, removed, added, step };
    let plain = |b: &str| Document::plain_from_bytes(b.as_bytes()).expect("opens");
    // A no-break space, a letter and a CR LF line break typed over, the step undone: Qt puts its
    // own characters back (the view reads the no-break space as a space), and the line's ending.
    let mut d = plain("x\u{a0}y\r\nz\nw\n");
    d.set_view_text_held("xQz\nw\n", edit(1, 3, 1, Step::New(1)), "Q").expect("Q over them");
    d.set_view_text_held("x y\nz\nw\n", edit(1, 1, 3, Step::Undo(1)), "\u{a0}y\u{2029}").expect("undone");
    assert_eq!((d.to_bytes(), d.modified()), ("x\u{a0}y\r\nz\nw\n".as_bytes().to_vec(), false));
    // A line separator typed over and undone.
    let mut l = plain("p\u{2028}q\n");
    l.set_view_text_held("pXq\n", edit(1, 1, 1, Step::New(1)), "X").expect("X over it");
    l.set_view_text_held("p\nq\n", edit(1, 1, 1, Step::Undo(1)), "\u{2028}").expect("undone");
    assert_eq!((l.text(), l.modified()), ("p\u{2028}q\n", false));
    // A no-break space typed: kept as itself.
    let mut n = doc("name = \"12V\"\n");
    n.set_view_text_held("name = \"12 V\"\n", edit(10, 0, 1, Step::New(1)), "\u{a0}").expect("typed");
    assert_eq!(n.text(), "name = \"12\u{a0}V\"\n");
    // Characters that do not fit what the view shows (their count, their reading) are not trusted:
    // the view's are written.
    for held in ["YZ", "Y"] {
        let mut m = plain("ab\n");
        m.set_view_text_held("aXb\n", edit(1, 0, 1, Step::New(1)), held).expect("typed");
        assert_eq!(m.text(), "aXb\n", "{held}");
    }
}

#[test]
fn the_endings_of_the_view_s_last_256_steps_are_kept() {
    assert_eq!(MAX_STEPS, 256);
    let new = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::New(n) });
    let undo = |n: usize, at: usize, removed: usize, added: usize| Some(ViewEdit { at, removed, added, step: Step::Undo(n) });
    // A join, then `later` steps typing at the end, all undone, then the join undone: its CR LF
    // back while it is among the last 256 steps begun.
    for (later, kept) in [(MAX_STEPS - 1, true), (MAX_STEPS, false)] {
        let mut d = Document::plain_from_bytes(b"a\r\nb\nc\n").expect("opens");
        d.set_view_text("ab\nc\n", new(1, 1, 1, 0)).expect("joined");
        let mut text = "ab\nc\n".to_string();
        for k in 0..later {
            let at = text.encode_utf16().count();
            text.push('x');
            d.set_view_text(&text, new(k + 2, at, 0, 1)).expect("typed");
        }
        for k in (0..later).rev() {
            text.pop();
            let at = text.encode_utf16().count();
            d.set_view_text(&text, undo(k + 2, at, 1, 0)).expect("undone");
        }
        d.set_view_text("a\nb\nc\n", undo(1, 1, 0, 1)).expect("the join undone");
        assert_eq!(d.modified(), !kept, "{later} steps after it");
    }
}
