//! The store's explorer's model (C-262): a cell of portal's rows as the grid draws it and as CSV
//! writes it, formula cells neutralised (entry 34), and the words for a table and a page. No Qt and
//! no portal.

use serde_json::json;
use veredas_oficina::explorer::{Ask, Cell, EXPORT_PAGE, NULL, PAGE, csv_header, csv_line, neutralised, page_said, quoted, table_said, time_column, times};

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

/// An export's next ask (C-262): a table's next page from the time of the last row read, inclusive,
/// past the rows of that time read, counted on while a page holds that time alone; a query, a table
/// no time column orders and a view's rows of no time by offset from what was written.
#[test]
fn an_export_asks_each_page_from_the_time_of_the_last_row_read() {
    assert_eq!(Ask::Newest.page(), (0, None));
    assert_eq!(Ask::Before { to_ms: 7, skip: 3 }.page(), (3, Some(7)));
    assert_eq!(Ask::From(400).page(), (400, None));
    // Times apart: one row of the last time read.
    assert_eq!(Ask::Newest.after(&[Some(9), Some(8), Some(5)], 3), Ask::Before { to_ms: 5, skip: 1 });
    // The last time shared by three rows; a time shared earlier in the page counts for nothing.
    assert_eq!(Ask::Newest.after(&[Some(9), Some(9), Some(6), Some(5), Some(5), Some(5)], 6), Ask::Before { to_ms: 5, skip: 3 });
    // A page from that time holding it alone: its rows counted on.
    assert_eq!(Ask::Before { to_ms: 5, skip: 3 }.after(&[Some(5), Some(5)], 8), Ask::Before { to_ms: 5, skip: 5 });
    // A page from that time reaching an earlier one: counted afresh.
    assert_eq!(Ask::Before { to_ms: 5, skip: 3 }.after(&[Some(5), Some(4), Some(4)], 9), Ask::Before { to_ms: 4, skip: 2 });
    assert_eq!(Ask::Before { to_ms: 5, skip: 3 }.after(&[Some(3)], 7), Ask::Before { to_ms: 3, skip: 1 });
    // A negative time (before 1970) as any other.
    assert_eq!(Ask::Newest.after(&[Some(-1), Some(-2)], 2), Ask::Before { to_ms: -2, skip: 1 });
    // No time on the last row: on by offset from what was written.
    assert_eq!(Ask::Newest.after(&[None, None], 2), Ask::From(2));
    assert_eq!(Ask::Newest.after(&[Some(4), None], 2), Ask::From(2));
    assert_eq!(Ask::Before { to_ms: 5, skip: 1 }.after(&[None], 7), Ask::From(7));
    // A query's pages, and a table's once by offset: on by the page's rows.
    assert_eq!(Ask::From(0).after(&[None, None, None], 3), Ask::From(3));
    assert_eq!(Ask::From(2_000).after(&[Some(5); 4], 2_004), Ask::From(2_004));
    assert_eq!(Ask::From(0).after(&[], 0), Ask::From(0));
}

/// The column a table is ordered by, as portal orders it, and each row's time read from it.
#[test]
fn a_table_s_time_is_its_index_else_its_stamp_as_portal_sends_it() {
    assert_eq!(time_column(&["source", "key", "index_ms", "ts", "n"]), Some(2));
    assert_eq!(time_column(&["ts", "x", "index_ms"]), Some(2));
    assert_eq!(time_column(&["x", "ts"]), Some(1));
    assert_eq!(time_column(&["x", "y"]), None);
    assert_eq!(time_column::<&str>(&[]), None);
    let rows = vec![vec![json!("a"), json!(1_797_000_000_123_i64)], vec![json!("b"), json!(null)], vec![json!("c"), json!("12")], vec![json!("d"), json!(-5)], vec![json!("e")]];
    assert_eq!(times(&rows, Some(1)), [Some(1_797_000_000_123), None, None, Some(-5), None]);
    assert_eq!(times(&rows, None), [None, None, None, None, None]);
}
