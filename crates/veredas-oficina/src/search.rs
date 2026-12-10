//! Grep over logs at rest's model (C-261; docs/oficina-plan.md, "Grep over logs at rest: what the
//! window does"): the rows a search draws as portal's search finds them (C-094), its totals and its
//! end in words, the selection and its copy. No Qt and no portal: the seam hands each of portal's
//! events over in the model's own terms.
//!
//! Rows come in the order portal finds them: a file's head before its first line, its matching and
//! context lines, a break between two blocks of one file, and a row for a file that could not be
//! read or a folder that could not be listed. What a search holds is bounded twice: portal stops at
//! [`CAP`] matching lines, and the pane takes lines up to [`HELD`] bytes and stops the search there
//! (each line is held whole, so that a copy is exact).

use std::path::Path;
use std::sync::Arc;

use crate::trail::drawn;

/// The matching lines a search holds at most: portal's search stops there.
pub const CAP: u64 = 10_000;
/// The most bytes of lines a search holds: the pane takes no line past them and stops the search.
pub const HELD: usize = 64 * 1024 * 1024;
/// The characters of a line drawn; the rest are counted.
pub const DRAWN: usize = 2_000;
/// The most lines of context before or after a match.
pub const CONTEXT: usize = 20;

/// A row of a search, in the order the search found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A file's head, before its first line: its name as shown, and its matching lines once the
    /// file is done.
    File { file: Arc<str>, matches: Option<u64> },
    /// A matching line, or a context line around one: its file, its number from 1, its text as
    /// read, and the matches in it as byte ranges of the text (none on a context line).
    Line { file: Arc<str>, number: u64, matching: bool, text: String, spans: Vec<(usize, usize)> },
    /// A gap between two blocks of lines of one file (grep's `--`).
    Break { file: Arc<str> },
    /// A file that could not be read, or a folder that could not be listed: where, and why.
    Unread { place: String, why: String },
}

/// The totals of a search, as portal counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub searched: u64,
    pub matched: u64,
    pub matches: u64,
    pub unread: u64,
    pub binary: u64,
}

/// How a search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Every file searched.
    Done,
    /// Stopped by the person, or by the next search.
    Stopped,
    /// Stopped at [`CAP`] matching lines.
    Capped,
    /// Stopped at [`HELD`] bytes of lines held.
    Full,
}

/// A search's rows, totals, end and selection.
#[derive(Debug, Default)]
pub struct Search {
    rows: Vec<Row>,
    totals: Totals,
    end: Option<(End, u64)>,
    selection: Option<(usize, usize)>,
    /// The last head's row.
    last_head: Option<usize>,
}

impl Search {
    pub fn new() -> Search {
        Search::default()
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// A line found in `file` (its name as shown): its file's head first when the line is the
    /// file's first. The rows added.
    pub fn line(&mut self, file: &str, number: u64, matching: bool, text: String, spans: Vec<(usize, usize)>) -> usize {
        let before = self.rows.len();
        let file = self.head(file);
        self.rows.push(Row::Line { file, number, matching, text, spans });
        self.rows.len() - before
    }

    /// The shared name of `file`: the last head's while it names the same file and that file is not
    /// done, else a new head row (a file that comes again after it was done is headed again).
    fn head(&mut self, file: &str) -> Arc<str> {
        if let Some(Row::File { file: f, matches: None }) = self.last_head.and_then(|i| self.rows.get(i))
            && &**f == file
        {
            return f.clone();
        }
        let name: Arc<str> = Arc::from(file);
        self.last_head = Some(self.rows.len());
        self.rows.push(Row::File { file: name.clone(), matches: None });
        name
    }

    /// A gap between two blocks of `file`. The rows added.
    pub fn gap(&mut self, file: &str) -> usize {
        let before = self.rows.len();
        let file = self.head(file);
        self.rows.push(Row::Break { file });
        self.rows.len() - before
    }

    /// `file` done with `matches` matching lines: said at the last head of that file not yet done;
    /// that head's row, if there is one.
    pub fn file_done(&mut self, file: &str, matches: u64) -> Option<usize> {
        let at = self.rows.iter().rposition(|r| matches!(r, Row::File { file: f, matches: None } if &**f == file))?;
        if let Row::File { matches: m, .. } = &mut self.rows[at] {
            *m = Some(matches);
        }
        Some(at)
    }

    /// A file that could not be read, or a folder that could not be listed.
    pub fn unread(&mut self, place: &str, why: &str) {
        self.rows.push(Row::Unread { place: place.to_string(), why: why.to_string() });
    }

    pub fn set_totals(&mut self, totals: Totals) {
        self.totals = totals;
    }

    pub fn totals(&self) -> Totals {
        self.totals
    }

    /// The search ended so, after `ms` milliseconds.
    pub fn set_end(&mut self, end: End, ms: u64) {
        self.end = Some((end, ms));
    }

    pub fn end(&self) -> Option<(End, u64)> {
        self.end
    }

    /// The totals and, once it ended, the end, in words.
    pub fn said(&self) -> String {
        let t = self.totals;
        let mut out = format!(
            "{} matching {} in {} of {} {} searched",
            t.matches,
            if t.matches == 1 { "line" } else { "lines" },
            t.matched,
            t.searched,
            if t.searched == 1 { "file" } else { "files" }
        );
        if t.unread > 0 {
            out.push_str(&format!("; {} could not be read", t.unread));
        }
        if t.binary > 0 {
            out.push_str(&format!("; {} binary passed over", t.binary));
        }
        if let Some((end, ms)) = self.end {
            let time = seconds(ms);
            out.push_str(&match end {
                End::Done => format!(": done in {time}"),
                End::Stopped => format!(": stopped after {time}"),
                End::Capped => format!(": stopped at {CAP} matching lines, after {time}"),
                End::Full => format!(": stopped at {} MiB of lines held, after {time}", HELD / (1024 * 1024)),
            });
        }
        out
    }

    /// Select the rows `first` to `last` (in either order), those that exist.
    pub fn select(&mut self, first: usize, last: usize) {
        let (a, b) = if first <= last { (first, last) } else { (last, first) };
        self.selection = if a < self.rows.len() { Some((a, b.min(self.rows.len() - 1))) } else { None };
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        self.selection
    }

    /// The selected rows' lines, one a line: exactly (each line's text), or as grep prints them
    /// (`<file>:<n>:` before a matching line, `<file>-<n>-` before a context line, `--` for a
    /// break). Heads and unread rows are not lines.
    pub fn copy(&self, as_grep: bool) -> String {
        let Some((a, b)) = self.selection else {
            return String::new();
        };
        let mut out = String::new();
        for r in &self.rows[a..=b] {
            match r {
                Row::Line { file, number, matching, text, .. } if as_grep => {
                    let sep = if *matching { ':' } else { '-' };
                    out.push_str(&format!("{file}{sep}{number}{sep}{text}\n"));
                }
                Row::Line { text, .. } => {
                    out.push_str(text);
                    out.push('\n');
                }
                Row::Break { .. } if as_grep => out.push_str("--\n"),
                _ => {}
            }
        }
        out
    }
}

/// Milliseconds as seconds said with one decimal (`0.4 s`, `12.0 s`).
pub fn seconds(ms: u64) -> String {
    format!("{}.{} s", ms / 1000, (ms % 1000) / 100)
}

/// A file's name as the pane shows it: its path from the project's `folder` when inside it, else
/// the path whole.
pub fn shown(path: &Path, folder: &Path) -> String {
    match path.strip_prefix(folder) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => path.display().to_string(),
    }
}

/// A line's text as drawn, in pieces, each marked when a match: the matches are byte ranges of the
/// text (sorted, apart), each piece drawn as its characters ([`drawn`]); the first [`DRAWN`]
/// characters of the text drawn, and how many more it holds. A range that does not fall on the
/// text's characters is moved out to the nearest that do; one past the text's end is cut there.
pub fn pieces(text: &str, spans: &[(usize, usize)]) -> (Vec<(String, bool)>, usize) {
    let total = text.chars().count();
    let end_at = text.char_indices().nth(DRAWN).map_or(text.len(), |(i, _)| i);
    let shown = &text[..end_at];
    let floor = |mut i: usize| {
        i = i.min(shown.len());
        while !shown.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    let ceil = |mut i: usize| {
        i = i.min(shown.len());
        while !shown.is_char_boundary(i) {
            i += 1;
        }
        i
    };
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut at = 0;
    for &(start, end) in spans {
        let (s, e) = (floor(start).max(at), ceil(end));
        if s >= e {
            continue;
        }
        if s > at {
            out.push((drawn(&shown[at..s]), false));
        }
        out.push((drawn(&shown[s..e]), true));
        at = e;
    }
    if at < shown.len() || out.is_empty() {
        out.push((drawn(&shown[at..]), false));
    }
    (out, total.saturating_sub(DRAWN))
}

/// The colours a match is drawn in: its text and its ground.
pub const MARK: (&str, &str) = ("#1A1A1C", "#E8C55A");

/// The columns a tab reaches to, as a terminal draws it.
pub const TAB: usize = 8;

/// A line's pieces as the rich text the pane draws: every piece's characters escaped, so that
/// nothing in a line is read as markup, spaces kept and the line wrapped where it must
/// (`white-space: pre-wrap`), a tab drawn as the spaces to the next multiple of [`TAB`] columns
/// (rich text would draw it as nothing), each match in [`MARK`]'s colours.
pub fn html(pieces: &[(String, bool)]) -> String {
    let mut out = String::from("<span style=\"white-space: pre-wrap\">");
    let mut column = 0;
    for (text, marked) in pieces {
        let mut escaped = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '\t' => {
                    let n = TAB - column % TAB;
                    escaped.extend(std::iter::repeat_n(' ', n));
                    column += n;
                    continue;
                }
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '"' => escaped.push_str("&quot;"),
                c => escaped.push(c),
            }
            column += 1;
        }
        if *marked {
            out.push_str(&format!("<span style=\"color: {}; background-color: {}\">{escaped}</span>", MARK.0, MARK.1));
        } else {
            out.push_str(&escaped);
        }
    }
    out.push_str("</span>");
    out
}
