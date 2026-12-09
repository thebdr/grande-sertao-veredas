//! The last lines of each log, matched or not (C-102): what a person trailing a log reads. A line
//! no rule matches is counted and stored nowhere; it is kept here with the others, so the trail
//! shows the whole log as it came, and every line says which rules read it.

use std::collections::VecDeque;

use serde::Serialize;

/// How many lines each log keeps, unless its session says otherwise.
pub const LINES_KEPT: usize = 2_000;
/// How many bytes of text each log keeps at most, its newest line always kept.
pub const LINE_BYTES_KEPT: usize = 4 * 1024 * 1024;

/// One line of a log as it came.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeptLine {
    /// The line's place in its log: counted from 0 at the session's start, one apart.
    pub seq: u64,
    /// When it arrived, on the unix clock.
    pub arrival_ms: i64,
    /// The stamp parsed from it, on the store's axis; none for a line without one.
    pub stamp_ms: Option<i64>,
    pub text: String,
    /// The capture rules that read it, by name, in the project's order; none for a line no rule
    /// matches.
    pub rules: Vec<String>,
}

/// A log's kept lines, as asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeptLines {
    pub source: String,
    /// Oldest first.
    pub lines: Vec<KeptLine>,
    /// The oldest line the log still keeps: those before it are let go. The next line's place
    /// when it keeps none.
    pub first_seq: u64,
    /// The next line's place: how many lines the log has given since the session started.
    pub next_seq: u64,
}

/// The lines of one batch of the pump's, for the line stream.
#[derive(Clone, Debug)]
pub(crate) struct LineBatch {
    pub(crate) source: String,
    pub(crate) lines: Vec<KeptLine>,
}

/// One log's last lines, bounded by a count and by bytes.
pub(crate) struct LogRing {
    lines: VecDeque<KeptLine>,
    bytes: usize,
    next_seq: u64,
    keep: usize,
    keep_bytes: usize,
}

impl LogRing {
    pub(crate) fn new(keep: usize, keep_bytes: usize) -> LogRing {
        LogRing { lines: VecDeque::new(), bytes: 0, next_seq: 0, keep: keep.max(1), keep_bytes }
    }

    pub(crate) fn push(&mut self, line: KeptLine) {
        self.next_seq = self.next_seq.max(line.seq + 1);
        self.bytes += line.text.len();
        self.lines.push_back(line);
        while self.lines.len() > self.keep || (self.bytes > self.keep_bytes && self.lines.len() > 1) {
            if let Some(gone) = self.lines.pop_front() {
                self.bytes -= gone.text.len();
            }
        }
    }

    /// The lines after `after` (oldest first, at most `limit`), or with no `after` the newest
    /// `limit` (every kept line when no limit).
    pub(crate) fn read(&self, source: &str, after: Option<u64>, limit: Option<usize>) -> KeptLines {
        let lines: Vec<KeptLine> = match after {
            Some(a) => self.lines.iter().filter(|l| l.seq > a).take(limit.unwrap_or(usize::MAX)).cloned().collect(),
            None => {
                let skip = self.lines.len().saturating_sub(limit.unwrap_or(usize::MAX));
                self.lines.iter().skip(skip).cloned().collect()
            }
        };
        KeptLines {
            source: source.to_string(),
            lines,
            first_seq: self.lines.front().map_or(self.next_seq, |l| l.seq),
            next_seq: self.next_seq,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(seq: u64, text: &str) -> KeptLine {
        KeptLine { seq, arrival_ms: 0, stamp_ms: None, text: text.into(), rules: vec![] }
    }

    #[test]
    fn a_ring_keeps_its_count_and_its_bytes_and_reads_after_a_place_or_its_newest() {
        let mut r = LogRing::new(3, 1_000);
        assert_eq!((r.read("l", None, None).first_seq, r.read("l", None, None).next_seq), (0, 0));
        for i in 0..5 {
            r.push(line(i, "x"));
        }
        let all = r.read("l", None, None);
        assert_eq!((all.lines.iter().map(|l| l.seq).collect::<Vec<_>>(), all.first_seq, all.next_seq), (vec![2, 3, 4], 2, 5));
        assert_eq!(r.read("l", None, Some(2)).lines.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![3, 4]);
        assert_eq!(r.read("l", Some(2), Some(1)).lines.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![3]);
        assert!(r.read("l", Some(4), None).lines.is_empty());
        // Bytes: the oldest go until the text fits, the newest kept whatever its length.
        let mut b = LogRing::new(100, 10);
        b.push(line(0, "aaaa"));
        b.push(line(1, "bbbb"));
        b.push(line(2, "cccc"));
        assert_eq!(b.read("l", None, None).lines.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![1, 2]);
        b.push(line(3, &"z".repeat(50)));
        assert_eq!(b.read("l", None, None).lines.iter().map(|l| l.seq).collect::<Vec<_>>(), vec![3]);
    }
}
