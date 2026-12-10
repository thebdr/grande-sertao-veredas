//! Grep over logs at rest's model (C-261): the rows a search draws in the order portal finds them,
//! the totals and the end in words, the copy exactly or as grep prints it, a line drawn in pieces
//! with its matches marked, and what a search holds at most. No Qt and no portal.

use std::path::Path;

use veredas_oficina::search::{CAP, DRAWN, End, MARK, Row, Search, TAB, Totals, html, pieces, seconds, shown};

fn line(file: &str, number: u64, matching: bool, text: &str) -> Row {
    Row::Line { file: file.into(), number, matching, text: text.to_string(), spans: if matching { vec![(0, 1)] } else { vec![] } }
}

#[test]
fn rows_come_as_found_a_file_s_head_before_its_first_line_and_its_count_once_done() {
    let mut s = Search::new();
    assert_eq!(s.line("a.log", 3, true, "x one".into(), vec![(0, 1)]), 2, "a head and its line");
    assert_eq!(s.line("a.log", 4, false, "y".into(), vec![]), 1, "the same file: the line alone");
    assert_eq!(s.gap("a.log"), 1);
    assert_eq!(s.line("a.log", 9, true, "x two".into(), vec![(0, 1)]), 1);
    s.file_done("a.log", 2);
    s.unread("gone.log", "No such file or directory (os error 2)");
    assert_eq!(s.line("b.log", 1, true, "x".into(), vec![(0, 1)]), 2, "another file: its head again");
    assert_eq!(s.gap("c.log"), 2, "a break of a file not seen yet comes after its head");
    s.file_done("b.log", 1);
    assert_eq!(
        s.rows(),
        [
            Row::File { file: "a.log".into(), matches: Some(2) },
            line("a.log", 3, true, "x one"),
            line("a.log", 4, false, "y"),
            Row::Break { file: "a.log".into() },
            line("a.log", 9, true, "x two"),
            Row::Unread { place: "gone.log".into(), why: "No such file or directory (os error 2)".into() },
            Row::File { file: "b.log".into(), matches: Some(1) },
            line("b.log", 1, true, "x"),
            Row::File { file: "c.log".into(), matches: None },
            Row::Break { file: "c.log".into() },
        ]
    );
    // A file seen again after another is a new head.
    assert_eq!(s.line("a.log", 20, true, "x".into(), vec![(0, 1)]), 2);
}

#[test]
fn a_file_that_comes_again_after_it_was_done_is_headed_again_and_each_head_says_its_own_count() {
    let mut s = Search::new();
    s.line("a.log", 1, true, "x".into(), vec![(0, 1)]);
    assert_eq!(s.file_done("a.log", 1), Some(0));
    assert_eq!(s.line("a.log", 1, true, "x".into(), vec![(0, 1)]), 2, "done, then again: a head of its own");
    assert_eq!(s.line("a.log", 2, true, "x".into(), vec![(0, 1)]), 1, "not done yet: the same head");
    assert_eq!(s.file_done("a.log", 2), Some(2), "the head not yet done");
    assert_eq!(s.file_done("a.log", 9), None, "no head left to finish");
    assert_eq!(s.file_done("never.log", 1), None);
    assert_eq!(
        s.rows(),
        [
            Row::File { file: "a.log".into(), matches: Some(1) },
            line("a.log", 1, true, "x"),
            Row::File { file: "a.log".into(), matches: Some(2) },
            line("a.log", 1, true, "x"),
            line("a.log", 2, true, "x"),
        ]
    );
    // An unread row between a file's lines leaves its head as it was.
    let mut s = Search::new();
    s.line("b.log", 1, true, "x".into(), vec![(0, 1)]);
    s.unread("c.log", "why");
    assert_eq!(s.line("b.log", 2, true, "x".into(), vec![(0, 1)]), 1);
}

#[test]
fn a_copy_is_the_lines_exactly_or_as_grep_prints_them() {
    let mut s = Search::new();
    s.line("logs/a.log", 3, true, "x\tone ".into(), vec![(0, 1)]);
    s.line("logs/a.log", 4, false, "".into(), vec![]);
    s.gap("logs/a.log");
    s.line("logs/a.log", 9, true, "x two".into(), vec![(0, 1)]);
    s.unread("gone.log", "why");
    s.line("b.log", 1, true, "\u{1b}[31mx".into(), vec![(5, 6)]);
    assert_eq!(s.copy(false), "", "nothing selected, nothing copied");
    s.select(7, 0);
    assert_eq!(s.selection(), Some((0, 7)), "either order");
    assert_eq!(s.copy(false), "x\tone \n\nx two\n\u{1b}[31mx\n", "each line's text as read, heads, breaks and unread rows not lines");
    assert_eq!(s.copy(true), "logs/a.log:3:x\tone \nlogs/a.log-4-\n--\nlogs/a.log:9:x two\nb.log:1:\u{1b}[31mx\n");
    s.select(2, 2);
    assert_eq!(s.copy(true), "logs/a.log-4-\n", "a context line alone");
    s.select(5, 100);
    assert_eq!(s.selection(), Some((5, 7)), "cut at the last row");
    s.select(8, 9);
    assert_eq!(s.selection(), None, "past the rows: none");
    assert_eq!(s.copy(true), "");
}

#[test]
fn the_totals_and_the_end_are_said_in_words() {
    let mut s = Search::new();
    assert_eq!(s.said(), "0 matching lines in 0 of 0 files searched");
    s.set_totals(Totals { searched: 1, matched: 1, matches: 1, unread: 0, binary: 0 });
    assert_eq!(s.said(), "1 matching line in 1 of 1 file searched");
    s.set_totals(Totals { searched: 12, matched: 3, matches: 40, unread: 2, binary: 1 });
    assert_eq!(s.totals().matches, 40);
    assert_eq!(s.said(), "40 matching lines in 3 of 12 files searched; 2 could not be read; 1 binary passed over");
    assert_eq!(s.end(), None);
    let ends = [
        (End::Done, 1234, ": done in 1.2 s"),
        (End::Stopped, 50, ": stopped after 0.0 s"),
        (End::Capped, 61_999, ": stopped at 10000 matching lines, after 61.9 s"),
        (End::Full, 7_000, ": stopped at 64 MiB of lines held, after 7.0 s"),
    ];
    for (end, ms, words) in ends {
        s.set_end(end, ms);
        assert_eq!(s.end(), Some((end, ms)));
        assert_eq!(s.said(), format!("40 matching lines in 3 of 12 files searched; 2 could not be read; 1 binary passed over{words}"));
    }
    assert_eq!(CAP, 10_000);
    assert_eq!(seconds(0), "0.0 s");
    assert_eq!(seconds(999), "0.9 s");
    assert_eq!(seconds(3_600_000), "3600.0 s");
}

#[test]
fn a_line_is_drawn_in_pieces_its_matches_marked_its_escapes_as_pictures() {
    let p = |t: &str, s: &[(usize, usize)]| pieces(t, s);
    assert_eq!(p("", &[]), (vec![(String::new(), false)], 0), "an empty line, one empty piece");
    assert_eq!(p("plain", &[]), (vec![("plain".into(), false)], 0));
    assert_eq!(
        p("a ERROR b ERROR", &[(2, 7), (10, 15)]),
        (vec![("a ".into(), false), ("ERROR".into(), true), (" b ".into(), false), ("ERROR".into(), true)], 0)
    );
    assert_eq!(p("ERR", &[(0, 3)]), (vec![("ERR".into(), true)], 0), "the whole line, one marked piece");
    // A terminal's escapes drawn as their pictures, in a match and out of it; a tab kept.
    assert_eq!(
        p("\u{1b}[31mred\u{1b}[0m\tx\u{9b}", &[(5, 8)]),
        (vec![("\u{241b}[31m".into(), false), ("red".into(), true), ("\u{241b}[0m\tx\u{27e8}U+009B\u{27e9}".into(), false)], 0)
    );
    // Ranges inside a character moved out to the character's edges; overlapping or past the end
    // cut; one wholly behind the last taken passed over.
    let text = "aé€b";
    assert_eq!(p(text, &[(2, 4)]), (vec![("a".into(), false), ("é€".into(), true), ("b".into(), false)], 0));
    assert_eq!(p(text, &[(0, 1), (0, 3), (6, 99)]), (vec![("a".into(), true), ("é".into(), true), ("€".into(), false), ("b".into(), true)], 0));
}

#[test]
fn a_long_line_is_drawn_to_its_first_characters_and_the_rest_counted() {
    let text = format!("{}é{}", "x".repeat(DRAWN - 1), "y".repeat(500));
    let (drawn, more) = pieces(&text, &[(DRAWN - 3, DRAWN + 10)]);
    assert_eq!(more, 500, "characters past the first {DRAWN}");
    assert_eq!(drawn, vec![("x".repeat(DRAWN - 3), false), ("xxé".into(), true)], "a match across the cut drawn to it");
    let chars: usize = drawn.iter().map(|(t, _)| t.chars().count()).sum();
    assert_eq!(chars, DRAWN);
    let (_, more) = pieces(&"z".repeat(DRAWN), &[]);
    assert_eq!(more, 0, "exactly {DRAWN} characters: none more");
}

#[test]
fn a_file_is_shown_from_the_project_s_folder_when_inside_it() {
    let folder = Path::new("/p/project");
    assert_eq!(shown(&folder.join("logs").join("a.log"), folder), Path::new("logs").join("a.log").display().to_string());
    assert_eq!(shown(Path::new("/var/log/b.log"), folder), "/var/log/b.log");
    assert_eq!(shown(folder, folder), "/p/project", "the folder itself, whole");
    assert_eq!(shown(Path::new("/p/project-two/c.log"), folder), "/p/project-two/c.log", "a folder named alike is another");
}

#[test]
fn a_line_s_rich_text_escapes_every_character_and_marks_its_matches() {
    let (drawn, _) = pieces("<b>&amp;</b> \"x\"\t  ERROR <i>", &[(19, 24)]);
    let mark = format!("<span style=\"color: {}; background-color: {}\">", MARK.0, MARK.1);
    assert_eq!(
        html(&drawn),
        format!("<span style=\"white-space: pre-wrap\">&lt;b&gt;&amp;amp;&lt;/b&gt; &quot;x&quot;{}  {mark}ERROR</span> &lt;i&gt;</span>", " ".repeat(8)),
        "markup in a line is text; spaces kept; the tab at column 16 drawn to 24; the match marked"
    );
    // A tab drawn as the spaces to the next multiple of eight columns, counted across pieces.
    assert_eq!(TAB, 8);
    let (drawn, _) = pieces("ab\tc\t\td", &[(3, 4)]);
    assert_eq!(html(&drawn), format!("<span style=\"white-space: pre-wrap\">ab      {mark}c</span>{}d</span>", " ".repeat(7 + 8)));
    assert_eq!(html(&[]), "<span style=\"white-space: pre-wrap\"></span>");
}
