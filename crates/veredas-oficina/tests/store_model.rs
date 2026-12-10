//! The store's explorer's model (C-262): a cell of portal's rows as the grid draws it and as CSV
//! writes it, formula cells neutralised (entry 34), and the words for a table and a page. No Qt and
//! no portal.

use serde_json::json;
use veredas_oficina::explorer::{Cell, EXPORT_PAGE, NULL, PAGE, csv_header, csv_line, neutralised, page_said, quoted, table_said};

#[test]
fn a_cell_is_what_portal_sent_drawn_as_plain_text() {
    assert_eq!(Cell::of(&json!(null)), Cell::Null);
    assert_eq!(Cell::of(&json!("x")), Cell::Text("x".into()));
    assert_eq!(Cell::of(&json!(-1.5)), Cell::Number("-1.5".into()));
    assert_eq!(Cell::of(&json!(42)), Cell::Number("42".into()));
    assert_eq!(Cell::of(&json!(true)), Cell::Bool(true));
    assert_eq!(Cell::of(&json!([1, "a"])), Cell::Other("[1,\"a\"]".into()));
    assert_eq!(Cell::of(&json!({"k": 1})), Cell::Other("{\"k\":1}".into()));
    assert!(Cell::Null.is_null() && !Cell::Text(String::new()).is_null());
    // Drawn: a null apart from any text, a text's escapes as pictures, a tab kept.
    assert_eq!(Cell::Null.drawn(), NULL);
    assert_eq!(Cell::Text(String::new()).drawn(), "");
    assert_eq!(Cell::Text("null".into()).drawn(), "null", "a text that reads null draws so; the grid marks a null by its own flag");
    assert_eq!(Cell::Text("\u{1b}[31mred\u{9b}\tx".into()).drawn(), "\u{241b}[31mred\u{27e8}U+009B\u{27e9}\tx");
    assert_eq!(Cell::Text("<b>bold</b>".into()).drawn(), "<b>bold</b>", "markup is characters");
    assert_eq!(Cell::Number("-3".into()).drawn(), "-3");
    assert_eq!(Cell::Bool(false).drawn(), "false");
    assert_eq!(Cell::Other("[\u{1b}]".into()).drawn(), "[\u{241b}]");
}

#[test]
fn a_text_a_spreadsheet_would_read_as_a_formula_is_written_as_text() {
    for lead in ['=', '+', '-', '@', '\t', '\r'] {
        let t = format!("{lead}SUM(A1)");
        assert_eq!(neutralised(&t), format!("'{t}"), "{lead:?}");
    }
    for plain in ["", "SUM", " =1", "'=1", "a=b", "1-2"] {
        assert_eq!(neutralised(plain), plain, "{plain:?}");
    }
    // Numbers and booleans as portal sends them: a negative number is a number, not a formula.
    assert_eq!(Cell::Number("-12.5".into()).csv(), "-12.5");
    assert_eq!(Cell::Bool(true).csv(), "true");
    assert_eq!(Cell::Null.csv(), "", "a null empty");
    assert_eq!(Cell::Text("-12.5".into()).csv(), "'-12.5", "a text that begins so is a text");
    assert_eq!(Cell::Text("=HYPERLINK(\"http://x\")".into()).csv(), "\"'=HYPERLINK(\"\"http://x\"\")\"", "neutralised, then quoted");
    assert_eq!(Cell::Other("[1,2]".into()).csv(), "\"[1,2]\"");
}

#[test]
fn a_field_is_quoted_when_it_must_be() {
    assert_eq!(quoted("plain text"), "plain text");
    assert_eq!(quoted("a,b"), "\"a,b\"");
    assert_eq!(quoted("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(quoted("one\ntwo"), "\"one\ntwo\"");
    assert_eq!(quoted("one\rtwo"), "\"one\rtwo\"");
    assert_eq!(quoted(""), "");
    let line = csv_line(&[Cell::Number("1".into()), Cell::Null, Cell::Text("a,b".into()), Cell::Text("@x".into()), Cell::Bool(false)]);
    assert_eq!(line, "1,,\"a,b\",'@x,false\n");
    assert_eq!(csv_line(&[]), "\n");
    assert_eq!(csv_header(&["time", "temp", "a,b", "-x"]), "time,temp,\"a,b\",'-x\n", "a header's names are texts");
}

#[test]
fn a_table_and_a_page_are_said_in_words() {
    assert_eq!(table_said("readings", "table", 3, Some(12)), "readings (table, 3 columns, 12 rows)");
    assert_eq!(table_said("one", "table", 1, Some(1)), "one (table, 1 column, 1 row)");
    assert_eq!(table_said("v", "view", 2, None), "v (view, 2 columns)");
    assert_eq!(page_said(0, 200, Some(450), true), "rows 1 to 200 of 450");
    assert_eq!(page_said(400, 50, Some(450), false), "rows 401 to 450 of 450");
    assert_eq!(page_said(0, 200, None, true), "rows 1 to 200, more follow");
    assert_eq!(page_said(200, 3, None, false), "rows 201 to 203, the last");
    assert_eq!(page_said(0, 0, Some(0), false), "no row");
    assert_eq!(page_said(0, 0, None, false), "no row");
    assert_eq!(page_said(600, 0, Some(450), false), "no row past 600 of 450");
    assert_eq!((PAGE, EXPORT_PAGE), (200, 2_000));
}
