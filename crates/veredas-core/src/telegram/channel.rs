//! The telegram channel: one TCP link, held correctly, by rules that are configuration.
//!
//! Either side of a link uses it, listening or dialling, because the obligations are the same
//! in both directions and two copies would drift. It knows framing and timing from its
//! [`ChannelSpec`] (a channel file, [`crate::telegram::schema`]), never what a telegram means.
//!
//! The link rules, each a setting of the channel file:
//!
//! - Either role: **listen** for the peer, or **dial** it and re-dial with backoff until it
//!   answers.
//! - **Sequence** (when the layout has a sequence field and the file has `[sequence]` rules):
//!   the connect keep-alive carries `connect`; frames then carry `first..=last`, cycling,
//!   stamped at send time; the receiver skips a frame repeating the last number it saw. With
//!   `keepalive_counts` a keep-alive takes a number and counts as seen; without it a keep-alive
//!   (a probe or one the owner sends) carries the last number, takes none, and is ignored.
//! - **Keep-alive**: one on connect when `on_connect`; a probe after `idle` of silence (nothing
//!   read, nothing written), once per window, never while the peer talks.
//! - **A peer that stops reading** (its socket takes nothing for `write_timeout`) is dropped.
//!
//! Hardening, pinned by `tests/telegram_channel.rs`:
//!
//! - **Replies are unicast, keyed by a monotonic peer id**, never an index (a disconnect shifts
//!   indices and a queued reply would reach the wrong link) and never a broadcast.
//! - **Frames go to the socket as soon as it takes them**; a bounded per-peer outbox holds only
//!   what it refuses, and the queued commands are handled at once, at most 4096 frames' work a
//!   wake-up (a send to every peer weighing as many as the peers it reaches), each taken only when
//!   it will be handled, so a reading peer keeps up with a burst whatever other peers are
//!   connected; after a full wake-up the channel yields to its runtime and its tick comes first,
//!   and a write pass hands a socket at most a wake-up's frames, so a backlog, or a reader
//!   draining one after a pause, never holds up the tick (reads, probes, the write timeout) or an
//!   accept.
//! - **Nothing in the service tick waits**: reads are non-blocking, and the write timeout is a
//!   clock checked each tick, so a deaf peer stalls no other peer and no shutdown.
//! - **`set_nodelay(true)`** on every socket: Nagle plus delayed ACK can add ~200 ms to a small
//!   reply.
//! - **Decode is interleaved with reads**, so the "not framed" guard only measures an
//!   undecodable prefix; resyncs are counted, a climbing count being the visible symptom of a
//!   wrong byte order.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::telegram::framing::{DecodeError, Frame};
use crate::telegram::schema::{ChannelSpec, SequenceRules};

/// How often the channel services its peers.
pub const TICK: Duration = Duration::from_millis(20);
/// How long a dial may take before it counts as failed.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Reconnect backoff bounds for the dialling role.
const RETRY_MIN: Duration = Duration::from_millis(500);
const RETRY_MAX: Duration = Duration::from_secs(15);
/// Reads per peer per tick, so one flooding peer cannot starve the others.
const READS_PER_TICK: usize = 64;
/// The frames' work a wake-up handles before the tick gets its turn again: a command to one peer
/// weighs one, a command to every peer as many as the peers it reaches (C-012's round 2: counted
/// by commands, a backlog of sends to eight peers made a wake-up eight times as long).
const FRAMES_PER_WAKE: usize = 4096;
/// Records the wire tap keeps unpolled; past them a record is not kept, and is counted in
/// [`ChannelStatus::wire_dropped`] (C-076).
pub const WIRE_KEPT: usize = 16_384;
/// Undecodable bytes tolerated (at least this, or one largest frame) before a peer is judged to
/// be speaking some other protocol.
const MIN_UNDECODABLE: usize = 64 * 1024;

/// Which side of the link this channel is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// Wait for the peer to connect.
    Listen { bind: String, port: u16 },
    /// Dial the peer.
    Connect { host: String, port: u16 },
}

/// A channel: its name, its role, and the rules of its file.
#[derive(Clone, Debug)]
pub struct ChannelConfig {
    pub name: String,
    pub role: Role,
    pub spec: ChannelSpec,
    /// Record every frame for [`Channel::poll_wire`] (C-076); false from [`ChannelConfig::new`].
    pub wire_tap: bool,
}

impl ChannelConfig {
    pub fn new(name: impl Into<String>, role: Role, spec: ChannelSpec) -> ChannelConfig {
        ChannelConfig { name: name.into(), role, spec, wire_tap: false }
    }

    /// The same channel, recording every frame it writes and reads for [`Channel::poll_wire`].
    pub fn with_wire_tap(self) -> ChannelConfig {
        ChannelConfig { wire_tap: true, ..self }
    }
}

/// One frame as the wire carried it, in the order the link completed it (C-076): what a channel
/// started [`ChannelConfig::with_wire_tap`] records for [`Channel::poll_wire`], both directions,
/// for a monitor. Not an event: [`ChannelEvent`] stays as its owners match it. Every record
/// names its peer by id and by the address its `Connected` event gave (`addr`), so a reader
/// needs no event to name it; `at_us` is the wall clock, in microseconds since the Unix epoch,
/// when the link completed the write or the read.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WireRecord {
    /// The socket took the frame's last byte: `raw` is exactly what was written, the stamped
    /// sequence number included. `by_link`: a keep-alive the link sent by itself (the connect
    /// keep-alive, an idle probe); false for any frame the owner sent.
    #[non_exhaustive]
    Sent { peer: PeerId, addr: String, at_us: i64, raw: Vec<u8>, by_link: bool },
    /// A frame the link read and decoded, exactly as it arrived; keep-alives and frames skipped
    /// as duplicates included.
    #[non_exhaustive]
    Received { peer: PeerId, addr: String, at_us: i64, raw: Vec<u8> },
    /// A frame queued for a peer that was dropped before the socket took all of it: its first
    /// `written` bytes went over the wire.
    #[non_exhaustive]
    Unsent { peer: PeerId, addr: String, at_us: i64, raw: Vec<u8>, written: usize },
}

/// The wall clock in microseconds since the Unix epoch, for the wire tap's times: the clock of
/// `now_unix_ms` (C-008) at a finer grain, a clock set before 1970 giving the negative offset.
fn now_unix_us() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_micros()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_micros()).unwrap_or(i64::MAX),
    }
}

/// The wire tap's sender, bounded at [`WIRE_KEPT`] unpolled records.
type Tap = std::sync::mpsc::SyncSender<WireRecord>;

/// Hand a record to the tap without waiting: one past the bound is counted, not kept.
fn record(tap: &Tap, status: &Arc<Mutex<ChannelStatus>>, record: WireRecord) {
    if let Err(std::sync::mpsc::TrySendError::Full(_)) = tap.try_send(record) {
        bump(status, |s| s.wire_dropped += 1);
    }
}

/// A connected peer's identity. Monotonic and never reused, so a reply queued for a peer that
/// has since disconnected is dropped rather than delivered to whoever took its place.
pub type PeerId = u64;

/// What the channel tells its owner.
#[derive(Debug, Clone)]
pub enum ChannelEvent {
    /// A peer connected. `addr` is what it dialled from.
    Connected { peer: PeerId, addr: String },
    Disconnected { peer: PeerId, why: String },
    /// A decoded frame, segments whole.
    Received {
        peer: PeerId,
        frame: Frame,
        /// The frame exactly as it arrived, so every event can be decoded again later.
        raw: Vec<u8>,
    },
    /// A keep-alive arrived: the link is alive though quiet.
    /// The frame is delivered too: in a layout without segments a message with an empty body
    /// is indistinguishable from a keep-alive, and its fields must not be lost.
    KeepAlive { peer: PeerId, frame: Frame },
    /// The channel's own trouble (a bind failure, a dial that keeps failing).
    Trouble(String),
}

/// Something to send.
pub enum ChannelCommand {
    /// Send to one peer; the sequence number is stamped at send time.
    Send { peer: PeerId, frame: Frame },
    /// Send to every connected peer (status broadcasts, not replies).
    SendAll { frame: Frame },
    Stop,
}

/// Live counters and state, for a status pane.
#[derive(Clone, Debug, Default)]
pub struct ChannelStatus {
    pub state: String,
    pub peers: usize,
    pub sent: u64,
    pub received: u64,
    pub keepalives_sent: u64,
    pub keepalives_received: u64,
    /// Frames skipped because their sequence number repeated the last one seen. A climbing
    /// count means the peer is retransmitting.
    pub duplicates_skipped: u64,
    /// Times bytes were discarded to regain framing.
    pub resyncs: u64,
    pub dropped_peers: u64,
    /// Wire tap records not kept: past [`WIRE_KEPT`] unpolled (C-076).
    pub wire_dropped: u64,
    pub last_error: Option<String>,
}

/// A running channel.
pub struct Channel {
    pub status: Arc<Mutex<ChannelStatus>>,
    commands: tokio::sync::mpsc::UnboundedSender<ChannelCommand>,
    events: std::sync::mpsc::Receiver<ChannelEvent>,
    /// The wire tap's records, when the channel was started with it.
    wire: Option<std::sync::mpsc::Receiver<WireRecord>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Channel {
    /// Start the channel on its own thread and runtime.
    pub fn start(config: ChannelConfig) -> Channel {
        let status = Arc::new(Mutex::new(ChannelStatus {
            state: "starting".into(),
            ..Default::default()
        }));
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let (tap, wire) = if config.wire_tap {
            let (tx, rx) = std::sync::mpsc::sync_channel(WIRE_KEPT);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let worker_status = status.clone();
        let name = config.name.clone();
        let thread = std::thread::Builder::new()
            .name(format!("telegram-{name}"))
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(rt) => rt,
                    Err(e) => {
                        if let Ok(mut s) = worker_status.lock() {
                            s.state = "failed".into();
                            s.last_error = Some(format!("runtime: {e}"));
                        }
                        return;
                    }
                };
                rt.block_on(run(config, worker_status, cmd_rx, event_tx, tap));
            })
            .ok();
        Channel { status, commands: cmd_tx, events: event_rx, wire, thread }
    }

    /// Stop the channel and hand back what its wire tap still holds: the records not yet polled,
    /// then each frame still queued for a peer at the stop, as `Unsent` (C-076). Empty without
    /// the tap; [`Channel::stop`] drops them.
    pub fn finish(mut self) -> Vec<WireRecord> {
        self.shutdown_and_join();
        self.poll_wire()
    }

    /// Drain the wire tap ([`WireRecord`]). Never blocks; always empty for a channel started
    /// without it.
    pub fn poll_wire(&self) -> Vec<WireRecord> {
        let mut out = Vec::new();
        if let Some(wire) = &self.wire {
            while let Ok(record) = wire.try_recv() {
                out.push(record);
            }
        }
        out
    }

    /// Drain whatever the channel has said. Never blocks.
    pub fn poll(&self) -> Vec<ChannelEvent> {
        let mut out = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            out.push(event);
        }
        out
    }

    /// Wait for the next event, up to `timeout`.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<ChannelEvent> {
        self.events.recv_timeout(timeout).ok()
    }

    pub fn send(&self, peer: PeerId, frame: Frame) {
        let _ = self.commands.send(ChannelCommand::Send { peer, frame });
    }

    pub fn send_all(&self, frame: Frame) {
        let _ = self.commands.send(ChannelCommand::SendAll { frame });
    }

    pub fn status(&self) -> ChannelStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().map(|t| t.is_finished()).unwrap_or(true)
    }

    fn shutdown_and_join(&mut self) {
        let _ = self.commands.send(ChannelCommand::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    pub fn stop(mut self) {
        self.shutdown_and_join();
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.shutdown_and_join();
    }
}

fn set_state(status: &Arc<Mutex<ChannelStatus>>, state: impl Into<String>) {
    if let Ok(mut s) = status.lock() {
        s.state = state.into();
    }
}

fn set_error(status: &Arc<Mutex<ChannelStatus>>, msg: impl Into<String>) {
    if let Ok(mut s) = status.lock() {
        s.last_error = Some(msg.into());
    }
}

fn bump(status: &Arc<Mutex<ChannelStatus>>, f: impl FnOnce(&mut ChannelStatus)) {
    if let Ok(mut s) = status.lock() {
        f(&mut s);
    }
}

/// The next peer id, process-wide: ids never repeat, so a stale reply cannot reach a new
/// connection.
static NEXT_PEER: AtomicU64 = AtomicU64::new(1);

/// One connected socket: its buffers, its counters, its sequence state.
struct Peer {
    id: PeerId,
    addr: String,
    socket: tokio::net::TcpStream,
    /// Bytes not yet forming a complete frame.
    inbox: Vec<u8>,
    /// Frames the socket has not taken yet.
    outbox: VecDeque<Outgoing>,
    /// The wire tap, when the channel was started with it: nothing is copied without it.
    tap: Option<Tap>,
    /// How much of the front frame the socket has already taken.
    front_sent: usize,
    /// Bytes in the outbox not yet taken by the socket.
    queued_bytes: usize,
    /// Since when the socket has taken nothing while bytes wait: the write timeout runs from
    /// here, checked on each tick, never awaited.
    stalled_since: Option<tokio::time::Instant>,
    /// The last sequence number stamped after connect (`None`: the next is `first`).
    sequence: Option<u64>,
    /// The last sequence number seen from this peer, for duplicate skipping.
    last_seen: Option<u64>,
    /// When we last wrote and last read, for the keep-alive probe.
    last_tx: tokio::time::Instant,
    last_rx: tokio::time::Instant,
    /// Undecodable prefix length, reset whenever a frame decodes.
    undecodable: usize,
}

/// A frame waiting for the socket, and whether the link sent it by itself (a keep-alive of its
/// own), for the wire tap.
struct Outgoing {
    bytes: Vec<u8>,
    by_link: bool,
}

impl Peer {
    fn new(id: PeerId, addr: String, socket: tokio::net::TcpStream, tap: Option<Tap>) -> Peer {
        // Nagle off: a small reply must not wait for an ACK.
        let _ = socket.set_nodelay(true);
        let now = tokio::time::Instant::now();
        Peer {
            id,
            addr,
            socket,
            inbox: Vec::new(),
            outbox: VecDeque::new(),
            tap,
            front_sent: 0,
            queued_bytes: 0,
            stalled_since: None,
            sequence: None,
            last_seen: None,
            last_tx: now,
            last_rx: now,
            undecodable: 0,
        }
    }

    /// The number after the last one stamped: `first..=last`, cycling. Taking it is the
    /// caller's, once the frame it stamps has encoded.
    fn following(&self, rules: &SequenceRules) -> u64 {
        match self.sequence {
            Some(s) if s >= rules.first && s < rules.last => s + 1,
            _ => rules.first,
        }
    }

    /// Queue a frame and hand the socket whatever it takes now, without waiting. `Err` means
    /// the peer must be dropped (its outbox outgrew the memory bound).
    fn queue(&mut self, bytes: Vec<u8>, by_link: bool, spec: &ChannelSpec, status: &Arc<Mutex<ChannelStatus>>) -> Result<(), String> {
        self.queued_bytes += bytes.len();
        self.outbox.push_back(Outgoing { bytes, by_link });
        self.push_now(status)?;
        if self.queued_bytes > spec.link.outbox_limit_bytes {
            return Err(format!("{} is not reading: {} bytes queued", self.addr, self.queued_bytes));
        }
        Ok(())
    }

    /// Write queued bytes as far as the socket accepts them right now, at most `FRAMES_PER_WAKE`
    /// frames a pass, and note since when it has taken nothing while bytes wait.
    fn push_now(&mut self, status: &Arc<Mutex<ChannelStatus>>) -> Result<(), String> {
        let mut progressed = false;
        // At most a wake-up's work a pass: a reader that paused and then reads fast would
        // otherwise take its whole outbox in one tick, and nothing else run meanwhile (up to 235 000
        // frames, a second; C-012's round 3, 2026-12-10). The rest waits for the next pass, the
        // next command to this peer or the next tick.
        let mut taken = 0;
        while let Some(frame) = self.outbox.front() {
            if taken == FRAMES_PER_WAKE {
                break;
            }
            // Written through the socket itself, not tokio's readiness cache: tokio answers
            // WouldBlock without asking the OS until it has seen a writable edge, and Linux
            // signals one only when a third of the send buffer is free, so a slow but reading
            // peer would look deaf (C-012, refute round 3).
            match socket2::SockRef::from(&self.socket).send(&frame.bytes[self.front_sent..]) {
                Ok(n) => {
                    progressed |= n > 0;
                    self.front_sent += n;
                    self.queued_bytes -= n;
                    if self.front_sent == frame.bytes.len() {
                        let done = self.outbox.pop_front();
                        taken += 1;
                        self.front_sent = 0;
                        self.last_tx = tokio::time::Instant::now();
                        bump(status, |s| s.sent += 1);
                        // Recorded now, before anything is read after this write, so the answer
                        // to it comes after it in the tap (C-076).
                        if let (Some(tap), Some(done)) = (&self.tap, done) {
                            let sent = WireRecord::Sent {
                                peer: self.id,
                                addr: self.addr.clone(),
                                at_us: now_unix_us(),
                                raw: done.bytes,
                                by_link: done.by_link,
                            };
                            record(tap, status, sent);
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        if self.outbox.is_empty() {
            self.stalled_since = None;
        } else if progressed || self.stalled_since.is_none() {
            self.stalled_since = Some(tokio::time::Instant::now());
        }
        Ok(())
    }

    /// Push what the socket takes now, and judge the peer: one whose socket has taken nothing
    /// for the write timeout is not reading. Never waits.
    fn service_writes(&mut self, spec: &ChannelSpec, status: &Arc<Mutex<ChannelStatus>>) -> Result<(), String> {
        self.push_now(status)?;
        match self.stalled_since {
            Some(since) if since.elapsed() >= spec.link.write_timeout => {
                Err("write timed out — the peer is not reading".into())
            }
            _ => Ok(()),
        }
    }

    /// Read what is already there and decode every complete frame. Never waits.
    fn pump(
        &mut self,
        spec: &ChannelSpec,
        status: &Arc<Mutex<ChannelStatus>>,
        events: &std::sync::mpsc::Sender<ChannelEvent>,
    ) -> Result<(), String> {
        let mut chunk = [0u8; 8192];
        let limit = MIN_UNDECODABLE.max(spec.framing.max_frame);
        for _ in 0..READS_PER_TICK {
            match self.socket.try_read(&mut chunk) {
                Ok(0) => return Err("the peer closed the connection".into()),
                Ok(n) => {
                    self.inbox.extend_from_slice(&chunk[..n]);
                    self.last_rx = tokio::time::Instant::now();
                    // Decode as we read: a legitimate burst must not look like garbage.
                    self.drain_frames(spec, status, events);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.to_string()),
            }
            if self.undecodable > limit {
                return Err(format!(
                    "{} bytes without a frame — is this the right framing (or byte order)?",
                    self.undecodable
                ));
            }
        }
        Ok(())
    }

    fn drain_frames(
        &mut self,
        spec: &ChannelSpec,
        status: &Arc<Mutex<ChannelStatus>>,
        events: &std::sync::mpsc::Sender<ChannelEvent>,
    ) {
        loop {
            match spec.framing.decode(&self.inbox) {
                Ok((frame, used)) => {
                    let raw: Vec<u8> = self.inbox.drain(..used).collect();
                    self.undecodable = 0;
                    // Every frame that decoded, a keep-alive and a duplicate the link skips
                    // included: the tap is the wire's, not the events' (C-076).
                    if let Some(tap) = &self.tap {
                        record(tap, status, WireRecord::Received { peer: self.id, addr: self.addr.clone(), at_us: now_unix_us(), raw: raw.clone() });
                    }
                    let keepalive = frame.is_keepalive();
                    if let (Some(rules), Some(seq)) = (&spec.sequence, spec.framing.sequence_of(&frame)) {
                        // The receiver skips a repeated number. A keep-alive is never skipped;
                        // its number counts as seen when the rules say so (bar the connect
                        // keep-alive's), because a sender whose probes take numbers can come
                        // back round to the last data frame's.
                        if rules.skip_duplicates && !keepalive && self.last_seen == Some(seq) {
                            bump(status, |s| s.duplicates_skipped += 1);
                            continue;
                        }
                        if !keepalive || (rules.keepalive_counts && seq != rules.connect) {
                            self.last_seen = Some(seq);
                        }
                    }
                    if keepalive {
                        bump(status, |s| s.keepalives_received += 1);
                        let _ = events.send(ChannelEvent::KeepAlive { peer: self.id, frame });
                    } else {
                        bump(status, |s| s.received += 1);
                        let _ = events.send(ChannelEvent::Received { peer: self.id, frame, raw });
                    }
                }
                Err(DecodeError::NeedMore) => break,
                Err(DecodeError::BadFrame { resync }) => {
                    let skip = resync.max(1).min(self.inbox.len());
                    self.inbox.drain(..skip);
                    self.undecodable += skip;
                    bump(status, |s| s.resyncs += 1);
                    if self.inbox.is_empty() {
                        break;
                    }
                }
            }
        }
    }
}

/// Whether the peer will read this frame as a keep-alive: no segments, or, in a layout without
/// segments, an empty body (which decodes as none).
fn reads_as_keepalive(spec: &ChannelSpec, frame: &Frame) -> bool {
    frame.segments.is_empty() || (spec.framing.segment.is_none() && frame.segments.iter().all(|s| s.body.is_empty()))
}

/// Encode a frame for a peer, stamping a sequence number when the rules ask for one. A data
/// frame takes the next number. A keep-alive, the channel's own probe or one the owner sends,
/// takes the next number when the rules count keep-alives (`keepalive_counts`); when they do
/// not, it carries the last number stamped (or `connect`) and takes none, so the receiver, which
/// ignores its number, never meets a data frame that came back round to the previous one
/// (C-012, refute rounds 4 and 5). A number is taken only once its frame has encoded: a send
/// the encoder refuses goes out with nothing and takes nothing (round 6).
fn encode_for(peer: &mut Peer, spec: &ChannelSpec, frame: &Frame) -> Result<Vec<u8>, String> {
    let keepalive = reads_as_keepalive(spec, frame);
    // The number to stamp, and whether stamping it takes it.
    let stamp = spec.sequence.as_ref().map(|rules| {
        if keepalive && !rules.keepalive_counts {
            (peer.sequence.unwrap_or(rules.connect), false)
        } else {
            (peer.following(rules), true)
        }
    });
    let bytes = spec.framing.encode(frame, stamp.map(|(n, _)| n)).map_err(|e| e.to_string())?;
    if let Some((n, true)) = stamp {
        peer.sequence = Some(n);
    }
    Ok(bytes)
}

/// A keep-alive probe: an empty frame, numbered as any keep-alive is.
fn encode_probe(peer: &mut Peer, spec: &ChannelSpec) -> Result<Vec<u8>, String> {
    encode_for(peer, spec, &Frame::default())
}

/// A new peer: send the connect keep-alive when the rules ask for one.
fn greet(peer: &mut Peer, spec: &ChannelSpec, status: &Arc<Mutex<ChannelStatus>>) {
    if spec.keepalive.on_connect {
        let connect = spec.sequence.as_ref().map(|r| r.connect);
        if let Ok(bytes) = spec.framing.encode(&Frame::default(), connect) {
            let _ = peer.queue(bytes, true, spec, status);
        }
    }
}

async fn run(
    config: ChannelConfig,
    status: Arc<Mutex<ChannelStatus>>,
    mut commands: tokio::sync::mpsc::UnboundedReceiver<ChannelCommand>,
    events: std::sync::mpsc::Sender<ChannelEvent>,
    tap: Option<Tap>,
) {
    let spec = &config.spec;
    let mut peers: Vec<Peer> = Vec::new();
    let mut listener: Option<tokio::net::TcpListener> = None;
    let mut retry_at: Option<tokio::time::Instant> = Some(tokio::time::Instant::now());
    let mut backoff = RETRY_MIN;

    if let Role::Listen { bind, port } = &config.role {
        match tokio::net::TcpListener::bind((bind.trim(), *port)).await {
            Ok(l) => {
                let where_ = l.local_addr().map(|a| a.to_string()).unwrap_or_else(|_| format!("{bind}:{port}"));
                set_state(&status, format!("listening on {where_}"));
                listener = Some(l);
            }
            Err(e) => {
                set_state(&status, "failed");
                set_error(&status, format!("binding {bind}:{port}: {e}"));
                let _ = events.send(ChannelEvent::Trouble(format!("cannot listen on {bind}:{port}: {e}")));
                // Nothing to serve; wait to be stopped rather than spin.
                while let Some(cmd) = commands.recv().await {
                    if matches!(cmd, ChannelCommand::Stop) {
                        break;
                    }
                }
                return;
            }
        }
    }

    // One interval for the life of the channel: a sleep re-armed on every pass would be
    // restarted by every command, and under a steady stream the tick would never fire.
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        let accepted = async {
            match &listener {
                Some(l) if peers.len() < spec.link.max_peers => {
                    l.accept().await.map(|(s, a)| (s, a.to_string())).ok()
                }
                // Nothing to accept (dialling role, or at the peer cap).
                _ => std::future::pending().await,
            }
        };

        tokio::select! {
            // Biased, in this order: the tick first, then a peer to accept, then the commands.
            // Under a backlog the commands are always ready; left to chance (select!'s random
            // pick) the tick lost several wake-ups in a row after each yield, and a backlog of
            // sends to every peer held a peer's frame unread up to 1 s (C-012's round 2,
            // 2026-12-10). The tick is ready once a TICK and a peer to accept only when one
            // dials, so the commands are never starved.
            biased;
            _ = tick.tick() => {
                // Dial out when it is time to (dialling role).
                if let Role::Connect { host, port } = &config.role
                    && peers.is_empty()
                    && retry_at.is_some_and(|t| tokio::time::Instant::now() >= t)
                {
                    set_state(&status, format!("connecting to {host}:{port}"));
                    match tokio::time::timeout(
                        CONNECT_TIMEOUT,
                        tokio::net::TcpStream::connect((host.trim(), *port)),
                    )
                    .await
                    {
                        Ok(Ok(socket)) => {
                            let id = NEXT_PEER.fetch_add(1, Ordering::Relaxed);
                            let addr = format!("{host}:{port}");
                            let mut peer = Peer::new(id, addr.clone(), socket, tap.clone());
                            greet(&mut peer, spec, &status);
                            peers.push(peer);
                            set_state(&status, format!("connected to {addr}"));
                            bump(&status, |s| { s.peers = 1; s.last_error = None; });
                            retry_at = None;
                            backoff = RETRY_MIN;
                            let _ = events.send(ChannelEvent::Connected { peer: id, addr });
                        }
                        Ok(Err(e)) => {
                            set_error(&status, format!("connecting: {e}"));
                            set_state(&status, "retrying");
                            retry_at = Some(tokio::time::Instant::now() + backoff);
                            backoff = (backoff * 2).min(RETRY_MAX);
                        }
                        Err(_) => {
                            set_error(&status, "connect timed out");
                            set_state(&status, "retrying");
                            retry_at = Some(tokio::time::Instant::now() + backoff);
                            backoff = (backoff * 2).min(RETRY_MAX);
                        }
                    }
                }

                // Read, decode, probe, write — and drop whoever failed. Nothing here waits.
                let mut doomed: Vec<(PeerId, String)> = Vec::new();
                for p in peers.iter_mut() {
                    if let Err(e) = p.pump(spec, &status, &events) {
                        doomed.push((p.id, e));
                        continue;
                    }
                    let idle = spec.keepalive.idle;
                    if !idle.is_zero() && p.last_rx.elapsed() >= idle && p.last_tx.elapsed() >= idle {
                        if let Ok(bytes) = encode_probe(p, spec)
                            && p.queue(bytes, true, spec, &status).is_ok()
                        {
                            bump(&status, |s| s.keepalives_sent += 1);
                        }
                        // Reset the read clock so the probe goes once per idle window.
                        p.last_rx = tokio::time::Instant::now();
                    }
                    if let Err(e) = p.service_writes(spec, &status) {
                        doomed.push((p.id, e));
                    }
                }
                for (id, why) in doomed {
                    drop_peer(&mut peers, id, &why, &status, &events);
                    if matches!(config.role, Role::Connect { .. }) {
                        retry_at = Some(tokio::time::Instant::now() + RETRY_MIN);
                    }
                }
            }
            Some((socket, addr)) = accepted => {
                let id = NEXT_PEER.fetch_add(1, Ordering::Relaxed);
                let mut peer = Peer::new(id, addr.clone(), socket, tap.clone());
                greet(&mut peer, spec, &status);
                peers.push(peer);
                set_state(&status, format!("{} peer(s)", peers.len()));
                bump(&status, |s| s.peers = peers.len());
                let _ = events.send(ChannelEvent::Connected { peer: id, addr });
            }
            cmd = commands.recv() => {
                // This command and every one already queued behind it, so a burst never waits
                // a tick per frame and a Stop is never stuck behind a backlog.
                // A command is taken from the queue only when it will be handled: one taken at the
                // end of a full wake-up and then left would be lost (a burst past the bound lost
                // every 4097th send, found by C-076's test, 2026-12-10).
                let mut next = cmd;
                let mut stop = false;
                let mut handled = 0;
                loop {
                    match next {
                        None | Some(ChannelCommand::Stop) => {
                            stop = true;
                            break;
                        }
                        Some(cmd) => {
                            let weight = match cmd {
                                ChannelCommand::SendAll { .. } => peers.len().max(1),
                                _ => 1,
                            };
                            handle_command(cmd, &mut peers, spec, &status, &events);
                            handled += weight;
                        }
                    }
                    if handled >= FRAMES_PER_WAKE {
                        break;
                    }
                    match commands.try_recv() {
                        Ok(cmd) => next = Some(cmd),
                        Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                        Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => next = None,
                    }
                }
                if stop {
                    break;
                }
                // A full wake-up gives the runtime its turn: without it the commands branch is
                // ready again at once, the runtime's driver never turns, and the tick's timer
                // never fires while a backlog lasts (no reads, no probes, no write timeout, no
                // accepts; a peer's frame read 1.4 s late under 200 000 sends, C-012's round of
                // 2026-12-10).
                if handled >= FRAMES_PER_WAKE {
                    tokio::task::yield_now().await;
                }
            }
        }
    }
    // What the stop leaves queued, for `Channel::finish` (C-076).
    for peer in peers {
        unsent(peer, &status);
    }
    set_state(&status, "stopped");
}

/// A peer the link lets go, by a drop or the stop: each frame the socket never took whole is
/// `Unsent`, the front one's first bytes having perhaps gone (C-076).
fn unsent(peer: Peer, status: &Arc<Mutex<ChannelStatus>>) {
    if let Some(tap) = &peer.tap {
        let at_us = now_unix_us();
        for (k, frame) in peer.outbox.into_iter().enumerate() {
            let written = if k == 0 { peer.front_sent } else { 0 };
            record(tap, status, WireRecord::Unsent { peer: peer.id, addr: peer.addr.clone(), at_us, raw: frame.bytes, written });
        }
    }
}

/// One send command: stamp, encode, queue, and drop a peer whose outbox overflows.
fn handle_command(
    cmd: ChannelCommand,
    peers: &mut Vec<Peer>,
    spec: &ChannelSpec,
    status: &Arc<Mutex<ChannelStatus>>,
    events: &std::sync::mpsc::Sender<ChannelEvent>,
) {
    match cmd {
        ChannelCommand::Stop => {}
        ChannelCommand::Send { peer, frame } => {
            // Unicast by id: a peer that has gone is a drop, never a delivery to whoever
            // replaced it.
            match peers.iter_mut().find(|p| p.id == peer) {
                Some(p) => match encode_for(p, spec, &frame) {
                    Ok(bytes) => {
                        if let Err(e) = p.queue(bytes, false, spec, status) {
                            set_error(status, e.clone());
                            let id = p.id;
                            drop_peer(peers, id, &e, status, events);
                        }
                    }
                    Err(e) => set_error(status, e),
                },
                None => set_error(status, format!("peer {peer} is gone; the reply was dropped")),
            }
        }
        ChannelCommand::SendAll { frame } => {
            let mut doomed = Vec::new();
            for p in peers.iter_mut() {
                match encode_for(p, spec, &frame) {
                    Ok(bytes) => {
                        if let Err(e) = p.queue(bytes, false, spec, status) {
                            doomed.push((p.id, e));
                        }
                    }
                    Err(e) => set_error(status, e),
                }
            }
            for (id, why) in doomed {
                drop_peer(peers, id, &why, status, events);
            }
        }
    }
}

fn drop_peer(
    peers: &mut Vec<Peer>,
    id: PeerId,
    why: &str,
    status: &Arc<Mutex<ChannelStatus>>,
    events: &std::sync::mpsc::Sender<ChannelEvent>,
) {
    if let Some(i) = peers.iter().position(|p| p.id == id) {
        let peer = peers.remove(i);
        let addr = peer.addr.clone();
        unsent(peer, status);
        bump(status, |s| {
            s.peers = peers.len();
            s.dropped_peers += 1;
            s.last_error = Some(format!("{addr}: {why}"));
        });
        set_state(status, format!("{} peer(s)", peers.len()));
        let _ = events.send(ChannelEvent::Disconnected { peer: id, why: why.to_string() });
    }
}
