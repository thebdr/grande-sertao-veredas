//! The bench's frames for a program (C-120; `docs/maquinar-plan.md`, "The bench's frames for a
//! program"): every frame a part exchanges, offered to a connection the program listens on, one
//! JSON line a frame, through a queue that drops and counts when it is full and never holds a part.

use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;

/// A frame line's format, on every frame's line.
pub const FORMAT: &str = "veredas-bench-frame";

/// The stream's own lines' format: the opening line, before any frame, and the closing one, after
/// the last.
pub const STREAM: &str = "veredas-bench-frames";

/// The environment variable whose value the opening line carries as its `token`.
pub const TOKEN: &str = "VEREDAS_BENCH_FRAMES_TOKEN";

/// The lines' version, the opening line's and the frames': a change to what a kind's line says
/// changes it; a new kind does not.
pub const VERSION: u32 = 1;

/// How many frames wait between the parts and the connection.
pub const QUEUE: usize = 4096;

/// How long a dial may take before it fails.
pub const DIAL: Duration = Duration::from_secs(5);

/// Which way a frame went, as the bench sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// A frame the bench received.
    In,
    /// A frame the bench sent.
    Out,
}

/// What a Modbus/TCP frame says: the header's four keys, then the function's, in this order; a key
/// the function does not have is not written.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ModbusFields {
    pub transaction: u16,
    pub protocol: u16,
    pub unit: u8,
    pub function: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub and_mask: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub or_mask: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_address: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_quantity: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_address: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_quantity: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<u16>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exception: Option<u8>,
}

/// One message a channel frame carries, as the catalog reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelMessage {
    /// The id it rides with, `None` in a layout without ids.
    pub id: Option<u64>,
    /// The catalog's name, `None` when the message is not read.
    pub message: Option<String>,
    /// Its fields by name, each the text the catalog's reading rules give it, `None` when it is
    /// not read.
    pub values: Option<std::collections::BTreeMap<String, String>>,
    /// Why it is not read, `None` when it is.
    pub refused: Option<String>,
}

/// What a channel frame says: whether it is a keep-alive, who sent it, its messages, and what of
/// it never went over the wire; a key that does not apply is not written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelFields {
    pub keepalive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_link: Option<bool>,
    pub messages: Vec<ChannelMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsent: Option<usize>,
}

/// What a frame says, by its kind's rules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Fields {
    Modbus(ModbusFields),
    Channel(ChannelFields),
}

#[derive(Serialize)]
struct Line<'a> {
    format: &'static str,
    version: u32,
    seq: u64,
    answers: Option<u64>,
    dropped: u64,
    at: &'a str,
    part: &'a str,
    kind: &'a str,
    direction: Direction,
    peer: &'a str,
    bytes: &'a str,
    fields: Option<&'a Fields>,
}

/// One frame's line, without its line break: its keys in the stated order, the text escaped as
/// the status line's is (C-119), so it stays one line however a reader splits it.
#[allow(clippy::too_many_arguments)]
pub fn line(seq: u64, answers: Option<u64>, dropped: u64, at: &str, part: &str, kind: &str, direction: Direction, peer: &str, bytes: &[u8], fields: Option<&Fields>) -> String {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let line = Line { format: FORMAT, version: VERSION, seq, answers, dropped, at, part, kind, direction, peer, bytes: &hex, fields };
    // Strings, numbers and lists of plain structs: serde_json cannot fail on them.
    crate::status::escape_beyond_json(&serde_json::to_string(&line).unwrap_or_default())
}

#[derive(Serialize)]
struct Opening<'a> {
    format: &'static str,
    version: u32,
    line: &'static str,
    token: Option<&'a str>,
}

#[derive(Serialize)]
struct Closing {
    format: &'static str,
    version: u32,
    line: &'static str,
    offered: u64,
    dropped: u64,
}

/// The connection's opening line, without its line break: the starter's token, or `None`.
pub fn opening(token: Option<&str>) -> String {
    crate::status::escape_beyond_json(&serde_json::to_string(&Opening { format: STREAM, version: VERSION, line: "opening", token }).unwrap_or_default())
}

/// The connection's closing line, without its line break: how many frames the bench offered in
/// all, and how many it dropped after the last frame's line.
pub fn closing(offered: u64, dropped: u64) -> String {
    serde_json::to_string(&Closing { format: STREAM, version: VERSION, line: "closing", offered, dropped }).unwrap_or_default()
}

/// A Modbus/TCP frame's fields, from the whole frame (its seven-byte header and its PDU): `None`
/// for a frame shorter than a header and a function code.
pub fn modbus_fields(direction: Direction, adu: &[u8]) -> Option<ModbusFields> {
    if adu.len() < 8 {
        return None;
    }
    let word = |b: &[u8], at: usize| -> Option<u16> { b.get(at..at + 2).map(|w| u16::from_be_bytes([w[0], w[1]])) };
    let mut f = ModbusFields { transaction: word(adu, 0)?, protocol: word(adu, 2)?, unit: adu[6], function: adu[7], ..Default::default() };
    let d = &adu[8..];
    let words = |b: &[u8], n: usize| -> Option<Vec<u16>> { (0..n).map(|i| word(b, 2 * i)).collect() };
    let bits = |b: &[u8], n: usize| -> Option<Vec<u16>> { (0..n).map(|i| b.get(i / 8).map(|byte| u16::from((byte >> (i % 8)) & 1))).collect() };
    // Each function's keys, or the header's alone when the frame is too short for them.
    let full = |f: &mut ModbusFields| -> Option<()> {
        match (direction, f.function) {
            (Direction::In, 1..=4) => {
                f.address = Some(word(d, 0)?);
                f.quantity = Some(word(d, 2)?);
            }
            (_, 5 | 6) => {
                f.address = Some(word(d, 0)?);
                f.value = Some(word(d, 2)?);
            }
            (Direction::In, 15) => {
                // The values by the quantity, the byte count not read, as for 16 and 23.
                let (address, quantity) = (word(d, 0)?, word(d, 2)?);
                let values = bits(d.get(5..)?, usize::from(quantity))?;
                (f.address, f.quantity, f.values) = (Some(address), Some(quantity), Some(values));
            }
            (Direction::In, 16) => {
                let (address, quantity) = (word(d, 0)?, word(d, 2)?);
                let values = words(d.get(5..)?, usize::from(quantity))?;
                (f.address, f.quantity, f.values) = (Some(address), Some(quantity), Some(values));
            }
            (_, 22) => {
                let (address, and_mask, or_mask) = (word(d, 0)?, word(d, 2)?, word(d, 4)?);
                (f.address, f.and_mask, f.or_mask) = (Some(address), Some(and_mask), Some(or_mask));
            }
            (Direction::In, 23) => {
                let (ra, rq, wa, wq) = (word(d, 0)?, word(d, 2)?, word(d, 4)?, word(d, 6)?);
                let values = words(d.get(9..)?, usize::from(wq))?;
                (f.read_address, f.read_quantity, f.write_address, f.write_quantity, f.values) = (Some(ra), Some(rq), Some(wa), Some(wq), Some(values));
            }
            (Direction::Out, code) if code & 0x80 != 0 => f.exception = Some(*d.first()?),
            (Direction::Out, 1 | 2) => {
                let count = usize::from(*d.first()?);
                f.values = Some(bits(d.get(1..1 + count)?, count * 8)?);
            }
            (Direction::Out, 3 | 4 | 23) => {
                let count = usize::from(*d.first()?);
                f.values = Some(words(d.get(1..1 + count)?, count / 2)?);
            }
            (Direction::Out, 15 | 16) => {
                f.address = Some(word(d, 0)?);
                f.quantity = Some(word(d, 2)?);
            }
            _ => {}
        }
        Some(())
    };
    let mut keys = f.clone();
    if full(&mut keys).is_some() {
        f = keys;
    }
    Some(f)
}

/// The numbering of the frames offered: every frame takes the next `seq`, written or dropped;
/// the frames dropped since the last one queued go on the next one queued.
struct Count {
    seq: u64,
    dropped: u64,
}

/// Where the parts offer their frames: cloned into each part that has frames to offer. Offering
/// never waits: a frame that finds the queue full is dropped and counted.
#[derive(Clone)]
pub struct Sink {
    tx: SyncSender<String>,
    count: Arc<Mutex<Count>>,
}

impl Sink {
    /// This sink as one part offers through it.
    pub fn part(&self, name: &str, kind: &'static str) -> PartSink {
        PartSink { sink: self.clone(), name: name.to_string(), kind }
    }
}

/// A part's frames: its name and kind on every line.
#[derive(Clone)]
pub struct PartSink {
    sink: Sink,
    name: String,
    kind: &'static str,
}

impl PartSink {
    /// Offer a frame, read whole or written just now; `answers`, the `seq` of the frame this one
    /// answers. Its own `seq`, whether it was queued or dropped (0 when the sink is poisoned).
    pub fn offer(&self, direction: Direction, answers: Option<u64>, peer: &std::net::SocketAddr, bytes: &[u8], fields: Option<Fields>) -> u64 {
        self.offer_stamped(chrono::Utc::now(), direction, answers, &peer.to_string(), bytes, fields)
    }

    /// Offer a frame stamped `at_us` (microseconds since the Unix epoch) by whoever read or wrote
    /// it, its other end named `peer` as that one names it.
    pub fn offer_at(&self, at_us: i64, direction: Direction, answers: Option<u64>, peer: &str, bytes: &[u8], fields: Option<Fields>) -> u64 {
        let at = chrono::DateTime::<chrono::Utc>::from_timestamp_micros(at_us).unwrap_or_default();
        self.offer_stamped(at, direction, answers, peer, bytes, fields)
    }

    /// `n` frames lost before the bench saw them (a channel's tap full): each takes its `seq` and
    /// is counted on the next line, as a frame the queue dropped.
    pub fn lost(&self, n: u64) {
        if let Ok(mut count) = self.sink.count.lock() {
            count.seq += n;
            count.dropped += n;
        }
    }

    fn offer_stamped(&self, at: chrono::DateTime<chrono::Utc>, direction: Direction, answers: Option<u64>, peer: &str, bytes: &[u8], fields: Option<Fields>) -> u64 {
        let at = at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string();
        // Numbered and queued under one lock, so the lines go out in their numbers' order and
        // each carries the drops since the one before it.
        let Ok(mut count) = self.sink.count.lock() else { return 0 };
        count.seq += 1;
        let text = line(count.seq, answers, count.dropped, &at, &self.name, self.kind, direction, peer, bytes, fields.as_ref());
        match self.sink.tx.try_send(text) {
            Ok(()) => count.dropped = 0,
            Err(TrySendError::Full(_)) => count.dropped += 1,
            Err(TrySendError::Disconnected(_)) => {}
        }
        count.seq
    }
}

/// The connection's writer: its thread, and how to wait for it at the end.
pub struct Writer {
    done: Receiver<()>,
}

impl Writer {
    /// Every frame queued written (the sinks all dropped), or `within` past; then the bench's end
    /// of the connection is closed.
    pub fn finish(self, within: Duration) {
        let _ = self.done.recv_timeout(within);
    }
}

/// Dial `address` (`host:port`), each address it names in turn, each within [`DIAL`], and write
/// the opening line with `token`: the sink the parts offer through and the writer that sends their
/// lines. `say` is how the writer tells that the connection was lost (once).
pub fn dial(address: &str, token: Option<&str>, say: impl Fn(String) + Send + 'static) -> std::io::Result<(Sink, Writer)> {
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "the address names no host");
    let mut stream = None;
    for at in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&at, DIAL) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = e,
        }
    }
    let mut stream = stream.ok_or(last)?;
    let _ = stream.set_nodelay(true);
    stream.write_all(format!("{}\n", opening(token)).as_bytes())?;
    let (tx, rx) = mpsc::sync_channel::<String>(QUEUE);
    let (done_tx, done) = mpsc::channel();
    let count = Arc::new(Mutex::new(Count { seq: 0, dropped: 0 }));
    let counted = Arc::clone(&count);
    std::thread::Builder::new().name("maquinar-frames".into()).spawn(move || {
        let mut lost = false;
        for text in rx {
            if let Err(e) = stream.write_all(format!("{text}\n").as_bytes()) {
                say(format!("frames: {e}: no more frames"));
                lost = true;
                break;
            }
        }
        // Every sink dropped and every line queued written: the count is final.
        if !lost && let Ok(count) = counted.lock() {
            let _ = stream.write_all(format!("{}\n", closing(count.seq, count.dropped)).as_bytes());
        }
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let _ = done_tx.send(());
    })?;
    Ok((Sink { tx, count }, Writer { done }))
}
