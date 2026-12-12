//! The form shaped by a format's description (C-258), driven through the window as a person drives
//! it: a file whose stamp names a described format opens with the description's line above its
//! form, each value with its words as a choice, its default and its marks, each key a table lacks
//! after the table's rows with its default shown, filled into the file at the table's end; a
//! version or a format with no description says so and keeps the values' form. The tests name what
//! they need of a description (a field, its words, a default), never a whole file's bytes.

use crate::common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{CONTROL, KEY_A, KEY_RETURN, Shell, X};
use veredas_oficina::document::Document;
use veredas_oficina::form;

/// A channel file: a value not among its words, a bound broken, a key the table does not name, an
/// entry of an array of tables, a table written inline; lines ended with CR LF.
const CHANNEL: &str = "\
format = \"veredas-channel\"\r
version = 1\r
keepalive = { idle_ms = 5 }\r
\r
[framing]\r
byte_order = \"middle\"\r
max_frame = 0\r
colour = \"red\"\r
\r
[[framing.envelope]]\r
name = \"stx\"\r
size = 1\r
\r
[link]\r
max_peers = 4\r
";

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a scratch folder");
    for (name, bytes) in files {
        fs::write(dir.path().join(name), bytes).expect("a file");
    }
    dir
}

fn start(dir: &Path) -> Shell {
    Shell::start(&[dir.to_str().expect("a UTF-8 path")], &[])
}

fn ed(item: &str) -> String {
    format!("oficina/editor0/{item}")
}

fn pick(shell: &Shell, name: &str) {
    shell.click(&shell.row_of(name));
}

/// The form's rows as drawn, by their keys (`*` after a required one), up to the first not drawn.
fn keys(shell: &Shell) -> Vec<String> {
    (0..).map_while(|i| {
        let row = ed(&format!("fieldRow{i}"));
        shell.visible(&row).then(|| shell.property(&ed(&format!("fieldRow{i}/key")), "text"))
    })
    .collect()
}

/// Wait up to ten seconds for the form's keys to be `expected`: the rows are laid out after the
/// form is said, so a read straight after may find none (one did under the suite's load).
fn wait_keys(shell: &Shell, expected: &[&str], what: &str) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let got = keys(shell);
        if got == expected {
            return;
        }
        assert!(Instant::now() < until, "{what}: {got:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The row drawn for `key` (as its key reads, without the required mark), waiting for it.
fn row(shell: &Shell, key: &str) -> usize {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(i) = keys(shell).iter().position(|k| k.trim_end_matches(" *") == key) {
            return i;
        }
        assert!(Instant::now() < until, "no row {key}: {:?}\n{}", keys(shell), shell.log_text());
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn prop(shell: &Shell, i: usize, item: &str, name: &str) -> String {
    shell.property(&ed(&format!("fieldRow{i}/{item}")), name)
}

/// Scroll the form to its row `i`, as a person does before typing in it.
fn show(shell: &Shell, i: usize) {
    shell.invoke("oficina/editor0", "showField", &[X::Int(i64::try_from(i).expect("a row"))]);
}

/// Click `path` until it has the focus, then replace its text and press Return, as a person does.
fn retype(shell: &Shell, path: &str, text: &str) {
    for _ in 0..2 {
        shell.click(path);
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until && shell.property(path, "activeFocus") != "true" {
            std::thread::sleep(Duration::from_millis(20));
        }
        if shell.property(path, "activeFocus") == "true" {
            break;
        }
    }
    shell.key(path, KEY_A, CONTROL);
    shell.type_text(path, text);
    shell.key(path, KEY_RETURN, 0);
}

/// Choose the `n`th word of a row's choice, as the box's popup does.
fn choose(shell: &Shell, i: usize, n: i64) {
    let path = ed(&format!("fieldRow{i}/choice{i}"));
    shell.set_property(&path, "currentIndex", &n.to_string());
    shell.invoke(&path, "activated", &[X::Int(n)]);
}

#[test]
fn a_described_file_s_form_carries_its_description_and_fills_what_its_tables_lack() {
    let dir = project(&[("channel.toml", CHANNEL.as_bytes())]);
    let file = dir.path().join("channel.toml");
    let shell = start(dir.path());
    pick(&shell, "channel.toml");
    shell.wait_for(&ed("formSchema"), "text", "veredas-channel 1, as its reader describes it");
    // The stamp: required, shown, not the form's to change.
    let format = row(&shell, "format");
    shell.expect_value(|| prop(&shell, format, "key", "text"), &"format *", "");
    shell.expect_value(|| prop(&shell, format, &format!("field{format}"), "readOnly"), &"true", "");
    // A value not among its words: offered as a choice, shown as written, marked.
    let order = row(&shell, "framing.byte_order");
    let choice = format!("choice{order}");
    shell.expect_value(|| prop(&shell, order, &choice, "visible"), &"true", "");
    shell.expect_value(|| prop(&shell, order, &choice, "displayText"), &"middle", "");
    shell.expect_value(|| prop(&shell, order, "marks", "text"), &"its reader takes one of little, big here", "");
    // A bound broken, and a key the closed table does not name: marked.
    let max = row(&shell, "framing.max_frame");
    shell.expect_value(|| prop(&shell, max, "marks", "text"), &"its reader takes an integer from 1 to 16777216 here", "");
    shell.expect_value(|| prop(&shell, row(&shell, "framing.colour"), "marks", "text"), &"veredas-channel 1 does not name this key: its reader refuses it", "");
    // Within bounds: no mark drawn.
    shell.expect_value(|| prop(&shell, row(&shell, "link.max_peers"), "marks", "visible"), &"false", "");
    // A present value's default drawn beside it; its key upright, and pointed at, the
    // description's text and what its reader takes.
    shell.expect_value(|| prop(&shell, max, "fallback", "text"), &"default 65536", "");
    shell.expect_value(|| prop(&shell, max, "key", "italic"), &"false", "");
    let model = form::rows(&Document::toml_from_bytes(CHANNEL.as_bytes()).expect("opens"));
    let described = model.iter().find(|r| r.path.to_string() == "framing.max_frame").expect("described");
    assert!(!described.text.is_empty());
    shell.expect_value(|| prop(&shell, max, "key", "hint"), &format!("{}\n{}", described.text, described.takes), "");
    shell.eventually(|| prop(&shell, max, "key", "tip") == prop(&shell, max, "key", "hint"), "the tooltip holds it");
    // The keys a table lacks, after its rows: their defaults shown, the form's to fill or not.
    let all = keys(&shell);
    let at = |k: &str| all.iter().position(|x| x.trim_end_matches(" *") == k).unwrap_or_else(|| panic!("{k}: {all:?}"));
    assert!(at("framing.colour") < at("framing.start") && at("framing.start") < at("framing.envelope[0].name"), "{all:?}");
    assert!(at("link.max_peers") < at("link.write_timeout_ms"), "{all:?}");
    let timeout = row(&shell, "link.write_timeout_ms");
    let field = format!("field{timeout}");
    shell.expect_value(|| prop(&shell, timeout, &field, "text"), &"", "");
    shell.expect_value(|| prop(&shell, timeout, &field, "placeholderText"), &"2000", "");
    shell.expect_value(|| prop(&shell, timeout, &field, "readOnly"), &"false", "");
    // A key the file lacks: in italics, its default in its field, not beside it.
    shell.expect_value(|| prop(&shell, timeout, "key", "italic"), &"true", "");
    shell.expect_value(|| prop(&shell, timeout, "fallback", "visible"), &"false", "");
    // A key of a table written inline: shown, not added by the form, saying why.
    let inline = row(&shell, "keepalive.on_connect");
    shell.expect_value(|| prop(&shell, inline, &format!("field{inline}"), "readOnly"), &"true", "");
    shell.expect_value(|| prop(&shell, inline, "marks", "text"), &"its table is written inline: it is added in the text", "");
    // A word chosen: written in its place, the mark gone.
    choose(&shell, order, 1);
    shell.wait_until(&ed("textView"), "text", Duration::from_secs(10), |t| t.contains("byte_order = \"big\"\n"), "the word written");
    let order = row(&shell, "framing.byte_order");
    shell.wait_for(&ed(&format!("fieldRow{order}/marks")), "visible", "false");
    // A missing key filled: written at its table's end, in the file's own writing.
    show(&shell, timeout);
    retype(&shell, &ed(&format!("fieldRow{timeout}/field{timeout}")), "500");
    shell.wait_until(&ed("textView"), "text", Duration::from_secs(10), |t| t.ends_with("[link]\nmax_peers = 4\nwrite_timeout_ms = 500\n"), "the key added at its table's end");
    let timeout = row(&shell, "link.write_timeout_ms");
    shell.expect_value(|| prop(&shell, timeout, &format!("field{timeout}"), "text"), &"500", "");
    // A missing key of an array of tables' entry, filled with one of its words.
    let role = row(&shell, "framing.envelope[0].role");
    shell.expect_value(|| prop(&shell, role, &format!("choice{role}"), "displayText"), &"\"opaque\"", "its default shown");
    choose(&shell, role, 2);
    shell.wait_until(&ed("textView"), "text", Duration::from_secs(10), |t| t.contains("size = 1\nrole = \"length\"\n"), "the word added to its entry");
    // Saved: the file whole, its CR LF kept, the additions with it.
    shell.click(&ed("save"));
    shell.wait_for(&ed("save"), "enabled", "false");
    let expected = CHANNEL
        .replace("byte_order = \"middle\"", "byte_order = \"big\"")
        .replace("size = 1\r\n", "size = 1\r\nrole = \"length\"\r\n")
        .replace("max_peers = 4\r\n", "max_peers = 4\r\nwrite_timeout_ms = 500\r\n");
    assert_eq!(fs::read_to_string(&file).expect("saved"), expected);
}

#[test]
fn a_version_or_a_format_with_no_description_keeps_the_form_of_its_values_and_says_so() {
    let later = "format = \"veredas-binding\"\nversion = 2\ntitle = \"x\"\n";
    let none = "format = \"veredas-example\"\nversion = 1\nport = 7\n";
    let dir = project(&[("a-later.toml", later.as_bytes()), ("b-none.toml", none.as_bytes()), ("c-plain.toml", b"port = 7\n")]);
    let shell = start(dir.path());
    pick(&shell, "a-later.toml");
    shell.wait_for(&ed("formSchema"), "text", "veredas-binding 2: this Oficina knows version 1; the form of the file's values");
    wait_keys(&shell, &["format", "version", "title"], "the values alone, nothing missing, nothing required");
    for i in 0..3 {
        shell.expect_value(|| prop(&shell, i, "marks", "visible"), &"false", "");
    }
    pick(&shell, "b-none.toml");
    shell.wait_for("oficina/editor1/formSchema", "text", "no description of veredas-example 1: the form of the file's values");
    pick(&shell, "c-plain.toml");
    shell.wait_for("oficina/editor2/formSchema", "visible", "false");
}

#[test]
fn a_value_of_another_kind_keeps_its_field_and_a_tagged_table_is_the_one_its_tag_names() {
    let odd = "format = \"veredas-channel\"\nversion = 1\n\n[framing]\nbyte_order = 1\n";
    let panels = "format = \"veredas-binding\"\nversion = 1\n\n[[dashboard]]\nname = \"d\"\n\n[[dashboard.panel]]\nkind = \"table\"\ntable = \"t\"\n";
    let dir = project(&[("a-odd.toml", odd.as_bytes()), ("b-panels.toml", panels.as_bytes())]);
    let shell = start(dir.path());
    // A word's row holding a number: its field kept (a value keeps its kind), its mark drawn.
    pick(&shell, "a-odd.toml");
    let order = row(&shell, "framing.byte_order");
    shell.expect_value(|| prop(&shell, order, &format!("field{order}"), "visible"), &"true", "");
    shell.expect_value(|| prop(&shell, order, &format!("field{order}"), "text"), &"1", "");
    shell.expect_value(|| prop(&shell, order, &format!("choice{order}"), "visible"), &"false", "");
    shell.expect_value(|| prop(&shell, order, "marks", "text"), &"its reader takes one of little, big here", "");
    // A table panel: its tag unmarked, its own missing keys, none of another kind's.
    pick(&shell, "b-panels.toml");
    let ed1 = |item: &str| format!("oficina/editor1/{item}");
    shell.wait_for(&ed1("formSchema"), "text", "veredas-binding 1, as its reader describes it");
    let until = Instant::now() + Duration::from_secs(10);
    let keys = loop {
        let keys: Vec<String> = (0..)
            .map_while(|i| shell.visible(&ed1(&format!("fieldRow{i}"))).then(|| shell.property(&ed1(&format!("fieldRow{i}/key")), "text")))
            .collect();
        if keys.iter().any(|k| k.starts_with("dashboard[0].panel[0].limit")) || Instant::now() > until {
            break keys;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let kind = keys.iter().position(|k| k.trim_end_matches(" *") == "dashboard[0].panel[0].kind").unwrap_or_else(|| panic!("{keys:?}"));
    shell.expect(&ed1(&format!("fieldRow{kind}/marks")), "visible", &"false", &format!("{keys:?}"));
    assert!(keys.iter().any(|k| k == "dashboard[0].panel[0].limit"), "{keys:?}");
    assert!(!keys.iter().any(|k| k.starts_with("dashboard[0].panel[0].spread")), "{keys:?}");
}
