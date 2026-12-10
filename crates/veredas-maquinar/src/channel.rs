//! A bench channel: one TCP telegram link in either role, framed and held by core's channel
//! file, speaking the messages of a catalog, with cyclic and on-demand messages built from
//! fields, a monitor of what came and went, and, when a rules file rides it, the simulated
//! controller ([`crate::controller`]).
//!
//! The socket is core's [`Channel`]: the framing, the sequence, the keep-alive and the link
//! rules are the channel file's, and the bench adds nothing to the wire a consumer could tell
//! apart. Above it, a message is a name: the catalog says what id the frame carries and how its
//! body is written and read; the channel puts the id where the catalog's `id_field` names (a
//! segment header field, or the envelope's in a layout without segments).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use veredas_core::rng::Pcg32;
use veredas_core::telegram::catalog::Catalog;
use veredas_core::telegram::channel::{Channel, ChannelConfig as WireConfig, ChannelEvent, ChannelStatus as WireStatus, PeerId, Role, WireRecord};
use veredas_core::telegram::framing::{Frame, preview};
use veredas_core::telegram::schema::ChannelSpec;

use crate::controller::{Context, Controller, ControllerStatus, Counter, FieldSpec, Literal, Fields, Outgoing, Place, Rules, RulesError};

/// The service loop's period.
pub const TICK: Duration = Duration::from_millis(20);
/// How many monitor lines are kept.
pub const RECENT: usize = 100;

/// A message of the catalog the channel sends on an interval, or on demand.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CyclicMessage {
    /// The message's name in the catalog.
    pub message: String,
    /// Milliseconds between sends; 0 sends it on demand only.
    #[serde(default)]
    pub every_ms: u64,
    /// The message's fields, one for every name the message writes, as inline tables.
    #[serde(default)]
    // The bench's channels take the sources a plain channel has: the form shows those alone
    // (docs/maquinar-plan.md, "The bench file's description").
    #[schemars(with = "Vec<BenchField>")]
    pub fields: Vec<FieldSpec>,
}

/// A field of a message a bench channel sends, and where its value comes from: exactly one of
/// `value`, `range`, `counter`, `cycle`, `template` or `now`.
///
/// The schema-only face of [`FieldSpec`] in the bench file's description: the controller's file
/// reads the same table with three sources more (`from`, `register`, `decide`), which a bench
/// channel refuses, so the description names the fields a bench channel takes. Nothing reads into
/// it; `tests/description.rs` holds it to `FieldSpec` key for key.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BenchField {
    /// The field's name, as the catalog's message names it.
    #[schemars(length(min = 1))]
    pub name: String,
    /// A constant: a number, a flag or text.
    #[serde(default)]
    pub value: Option<Literal>,
    /// A draw within `[low, high]`, finite, `low` not above `high`; whole at zero `decimals`.
    #[serde(default)]
    pub range: Option<[f64; 2]>,
    /// The places of a draw from `range`.
    #[serde(default)]
    #[schemars(range(max = 15))]
    pub decimals: u8,
    /// A number counting up from `first`, back to it after `last`.
    #[serde(default)]
    pub counter: Option<Counter>,
    /// The next of these values, round and round.
    #[serde(default)]
    #[schemars(length(min = 1))]
    pub cycle: Option<Vec<Literal>>,
    /// Text with `{name}` placeholders of the fields before it.
    #[serde(default)]
    pub template: Option<String>,
    /// The wall clock, in this chrono format.
    #[serde(default)]
    pub now: Option<String>,
}

/// How a bench channel is started: its name, which side of the link it is, the channel file
/// and the catalog it speaks, its own cyclic messages, and the controller riding it.
pub struct ChannelConfig {
    pub name: String,
    pub role: Role,
    pub spec: ChannelSpec,
    pub catalog: Catalog,
    pub messages: Vec<CyclicMessage>,
    pub controller: Option<Rules>,
    /// A fixed seed for the channel's own draws; the clock when absent.
    pub seed: Option<u64>,
}

/// Why a channel did not start.
#[derive(Debug, thiserror::Error)]
pub enum ChannelError {
    /// The catalog's `id_field` is not a field of the framing where an id can ride.
    #[error("{0}")]
    IdField(String),
    #[error("messages[{index}] (`{message}`): {source}")]
    Message { index: usize, message: String, source: RulesError },
    #[error("messages[{index}]: the catalog has no message `{message}`")]
    UnknownMessage { index: usize, message: String },
    #[error("spawn the channel thread: {0}")]
    Thread(std::io::Error),
    /// A listening channel that could not listen (its port taken): what its wire said.
    #[error("{0}")]
    Listen(String),
}

/// Which way a monitor line went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
    /// Not a message: a connection, a refusal, the controller's own line.
    Note,
}

/// One line of the monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct RxLine {
    pub at: String,
    pub direction: Direction,
    /// The message's name, or what the line is about.
    pub message: String,
    pub fields: BTreeMap<String, String>,
    /// The body as an operator reads it, or the note.
    pub preview: String,
    pub peer: Option<PeerId>,
}

/// What the channel reports.
#[derive(Clone, Debug, Default)]
pub struct ChannelStatus {
    /// The link, as core's channel reports it.
    pub wire: WireStatus,
    /// Connected peers, by id.
    pub peers: Vec<PeerId>,
    /// Newest first, at most [`RECENT`].
    pub recent: VecDeque<RxLine>,
    /// Messages sent, by name.
    pub sent: BTreeMap<String, u64>,
    /// Messages received and decoded, by name.
    pub received: BTreeMap<String, u64>,
    /// Frames carrying an id the catalog does not hold.
    pub unknown_ids: u64,
    /// Bodies the catalog's rules refused.
    pub undecodable: u64,
    pub controller: Option<ControllerStatus>,
    pub last_error: Option<String>,
    /// Where a listening channel listens, the port it bound (the system's choice when the file
    /// says 0), as core's link first said it (`listening on <address>`); `None` before that, and
    /// for a dialling channel.
    pub listening_on: Option<String>,
}

/// A knob turned on the controller from outside.
enum Knob {
    Interval(u64),
    Fault(String, u8),
    Destination(u64, u32),
    Bit(u64, String, bool),
    BitEverywhere(String, bool),
    Register(String, i64),
    AnnounceNow,
}

enum Request {
    SendNow { message: String, fields: HashMap<String, String>, to: Option<PeerId> },
    Knob(Knob, Sender<Result<(), String>>),
}

/// A running bench channel. Dropping it stops the link.
pub struct BenchChannel {
    pub name: String,
    role: Role,
    status: Arc<Mutex<ChannelStatus>>,
    requests: Sender<Request>,
    shutdown: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl BenchChannel {
    pub fn status(&self) -> ChannelStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Whether it listens or dials, and where, as its configuration says.
    pub fn role(&self) -> &Role {
        &self.role
    }

    /// Send a message now, built from these values, to one peer or to everyone.
    pub fn send_now(&self, message: &str, fields: HashMap<String, String>, to: Option<PeerId>) {
        let _ = self.requests.send(Request::SendNow { message: message.to_string(), fields, to });
    }

    fn knob(&self, knob: Knob) -> Result<(), String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.requests.send(Request::Knob(knob, tx)).map_err(|_| "the channel has stopped".to_string())?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "the channel did not answer".to_string())?
    }

    /// The controller's announcement interval, live.
    pub fn set_interval(&self, ms: u64) -> Result<(), String> {
        self.knob(Knob::Interval(ms))
    }

    /// A named fault's share of items, live.
    pub fn set_fault(&self, name: &str, percent: u8) -> Result<(), String> {
        self.knob(Knob::Fault(name.to_string(), percent))
    }

    /// A destination's whole state word.
    pub fn set_destination(&self, destination: u64, word: u32) -> Result<(), String> {
        self.knob(Knob::Destination(destination, word))
    }

    /// One named bit of a destination.
    pub fn set_bit(&self, destination: u64, bit: &str, on: bool) -> Result<(), String> {
        self.knob(Knob::Bit(destination, bit.to_string(), on))
    }

    /// One named bit on every destination: every chute full, every chute back.
    pub fn set_bit_everywhere(&self, bit: &str, on: bool) -> Result<(), String> {
        self.knob(Knob::BitEverywhere(bit.to_string(), on))
    }

    /// A register's value, as a command would set it.
    pub fn set_register(&self, name: &str, value: i64) -> Result<(), String> {
        self.knob(Knob::Register(name.to_string(), value))
    }

    /// Announce an item now, whatever the interval.
    pub fn announce_now(&self) -> Result<(), String> {
        self.knob(Knob::AnnounceNow)
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().map(|t| t.is_finished()).unwrap_or(true)
    }

    fn shutdown_and_join(&mut self) {
        self.shutdown.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    pub fn stop(mut self) {
        self.shutdown_and_join();
    }
}

impl Drop for BenchChannel {
    fn drop(&mut self) {
        self.shutdown_and_join();
    }
}

/// Where the catalog's id rides in this framing: a segment header field, or an envelope field
/// in a layout without segments.
pub fn check_id_field(spec: &ChannelSpec, catalog: &Catalog) -> Result<(), ChannelError> {
    // The catalog's own check: it knows what portal's channel will need to know too.
    catalog.check_framing(&spec.framing).map_err(|e| ChannelError::IdField(e.to_string()))
}

/// Start a bench channel. Returns once its thread runs; a bind failure shows in the status.
pub fn start(cfg: ChannelConfig) -> Result<BenchChannel, ChannelError> {
    start_with(cfg, None)
}

/// [`start`], every frame its link reads or writes offered to `frames` (C-120), through core's wire
/// tap (C-076).
pub fn start_with(cfg: ChannelConfig, frames: Option<crate::frames::PartSink>) -> Result<BenchChannel, ChannelError> {
    check_id_field(&cfg.spec, &cfg.catalog)?;
    let empty = BTreeMap::new();
    let mut cyclic = Vec::new();
    for (i, m) in cfg.messages.iter().enumerate() {
        let message = cfg.catalog.by_name(&m.message).ok_or_else(|| ChannelError::UnknownMessage { index: i, message: m.message.clone() })?;
        let fields = Fields::compile(&format!("messages[{i}]"), &m.fields, Place::Plain, &empty, Some(&message.names()))
            .map_err(|source| ChannelError::Message { index: i, message: m.message.clone(), source })?;
        cyclic.push((m.message.clone(), m.every_ms, fields));
    }
    let status = Arc::new(Mutex::new(ChannelStatus { wire: WireStatus { state: "starting".into(), ..Default::default() }, ..Default::default() }));
    let (req_tx, req_rx) = std::sync::mpsc::channel::<Request>();
    let shutdown = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker_status = status.clone();
    let worker_shutdown = shutdown.clone();
    let name = cfg.name.clone();
    let role = cfg.role.clone();
    let thread = std::thread::Builder::new()
        .name(format!("maquinar-channel-{name}"))
        .spawn(move || {
            let _timer = crate::timer::FineTimer::hold();
            run(cfg, cyclic, worker_status, req_rx, worker_shutdown, frames)
        })
        .map_err(ChannelError::Thread)?;
    Ok(BenchChannel { name, role, status, requests: req_tx, shutdown, thread: Some(thread) })
}

fn stamp() -> String {
    Local::now().format("%H:%M:%S%.3f").to_string()
}

fn note(status: &Arc<Mutex<ChannelStatus>>, line: RxLine) {
    if let Ok(mut s) = status.lock() {
        push_line(&mut s, line);
    }
}

/// A line onto the monitor, the status already held: a frame's count and its line are written
/// under one lock, so no status read sees the one without the other.
fn push_line(s: &mut ChannelStatus, line: RxLine) {
    s.recent.push_front(line);
    while s.recent.len() > RECENT {
        s.recent.pop_back();
    }
}

fn note_text(status: &Arc<Mutex<ChannelStatus>>, text: String) {
    note(status, text_line(text));
}

fn text_line(text: String) -> RxLine {
    RxLine { at: stamp(), direction: Direction::Note, message: String::new(), fields: BTreeMap::new(), preview: text, peer: None }
}

/// The last error and its note, under one lock: no status read sees the one without the other.
fn trouble(status: &Arc<Mutex<ChannelStatus>>, error: String, text: String) {
    if let Ok(mut s) = status.lock() {
        s.last_error = Some(error);
        push_line(&mut s, text_line(text));
    }
}

struct Link {
    channel: Channel,
    catalog: Catalog,
    spec: ChannelSpec,
    status: Arc<Mutex<ChannelStatus>>,
}

impl Link {
    /// A frame carrying `id` and `body` where this framing takes them (the catalog's placing).
    fn frame(&self, id: u64, body: Vec<u8>) -> Frame {
        self.catalog.frame(&self.spec.framing, id, body)
    }

    /// Build and send a message, or say why not: whether it was handed to the link (a message the
    /// catalog or the framing refuses is not).
    fn send(&self, message: &str, fields: &HashMap<String, String>, to: Option<PeerId>) -> bool {
        match self.catalog.encode(message, fields) {
            None => {
                trouble(&self.status, format!("{message}: the catalog has no such message"), format!("{message} not sent: the catalog has no such message"));
                false
            }
            Some(Err(e)) => {
                trouble(&self.status, format!("{message}: {e}"), format!("{message} not sent: {e}"));
                false
            }
            Some(Ok((id, body))) => {
                if body.is_empty() && self.spec.framing.segment.is_none() {
                    // The wire carries an empty body as a keep-alive in a layout without
                    // segments: the peer would never see a message.
                    trouble(&self.status, format!("{message}: an empty body is a keep-alive in a layout without segments"), format!("{message} not sent: an empty body is a keep-alive in a layout without segments"));
                    return false;
                }
                let line = RxLine {
                    at: stamp(),
                    direction: Direction::Out,
                    message: message.to_string(),
                    fields: fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                    preview: preview(&body),
                    peer: to,
                };
                let frame = self.frame(id, body);
                // What the framing would refuse (a body over the frame limit) is refused here,
                // before the message is counted as sent; the sequence is the channel's.
                if let Err(e) = self.spec.framing.encode(&frame, None) {
                    trouble(&self.status, format!("{message}: {e}"), format!("{message} not sent: {e}"));
                    return false;
                }
                // Counted and shown before it goes: a peer never counts a frame the sender has
                // not counted yet.
                if let Ok(mut s) = self.status.lock() {
                    *s.sent.entry(message.to_string()).or_default() += 1;
                    push_line(&mut s, line);
                }
                match to {
                    Some(peer) => self.channel.send(peer, frame),
                    None => self.channel.send_all(frame),
                }
                true
            }
        }
    }

    /// The messages a received frame carries: `(id, body)` per segment (or the one body of a
    /// segmentless layout), as the catalog reads them.
    fn messages_of(&self, frame: &Frame) -> Vec<(Option<u64>, Vec<u8>)> {
        self.catalog.messages_of(&self.spec.framing, frame)
    }
}

fn run(cfg: ChannelConfig, mut cyclic: Vec<(String, u64, Fields)>, status: Arc<Mutex<ChannelStatus>>, requests: Receiver<Request>, shutdown: Arc<std::sync::atomic::AtomicBool>, frames: Option<crate::frames::PartSink>) {
    let wire = WireConfig::new(cfg.name.clone(), cfg.role.clone(), cfg.spec.clone());
    let channel = Channel::start(if frames.is_some() { wire.with_wire_tap() } else { wire });
    // The tap's records not kept, so far: their growth at each drain is offered as frames lost.
    let mut tap_dropped = 0u64;
    // Which received frame each frame the bench sends answers (C-120's `answers`).
    let mut pairing = Pairing::default();
    let link = Link { channel, catalog: cfg.catalog, spec: cfg.spec, status: status.clone() };
    let mut controller = cfg.controller.map(|rules| Controller::new(rules, cfg.seed));
    let mut rng = match cfg.seed {
        Some(s) => Pcg32::new(s, 3),
        None => Pcg32::from_entropy(3),
    };
    let mut peers: Vec<PeerId> = Vec::new();
    let mut last = Instant::now();
    let mut due: Vec<Instant> = cyclic.iter().map(|(_, every, _)| last + Duration::from_millis((*every).max(1))).collect();
    let empty_fields = HashMap::new();
    let empty_registers = BTreeMap::new();

    while !shutdown.load(std::sync::atomic::Ordering::SeqCst) {
        // What the wire said (waiting at most a tick for it).
        // The wait lands at the host's timer quantum, held at a millisecond while the bench runs
        // (timer::FineTimer; docs/questions.md Q13, decided 2026-11-09), so 20 ms on both
        // platforms; every due time below
        // is scheduled from the last due time, never from the tick, so the rates hold.
        let mut events = Vec::new();
        if let Some(e) = link.channel.recv_timeout(TICK) {
            events.push(e);
        }
        events.extend(link.channel.poll());
        // The wire tap drained at every turn, a tick at most apart (C-120).
        if let Some(frames) = &frames {
            for record in link.channel.poll_wire() {
                offer_record(frames, &link.spec, &link.catalog, record, &mut pairing);
            }
            let dropped = link.channel.status().wire_dropped;
            if dropped > tap_dropped {
                frames.lost(dropped - tap_dropped);
                tap_dropped = dropped;
            }
        }
        // What the bench sends this turn, each marked with the bytes of the frame it answers.
        let mut outgoing: Vec<(Outgoing, Option<Vec<u8>>)> = Vec::new();
        for event in events {
            match event {
                ChannelEvent::Connected { peer, addr } => {
                    peers.push(peer);
                    note_text(&status, format!("peer {peer} connected from {addr}"));
                }
                ChannelEvent::Disconnected { peer, why } => {
                    peers.retain(|p| *p != peer);
                    pairing.gone(peer);
                    note_text(&status, format!("peer {peer} disconnected: {why}"));
                }
                ChannelEvent::KeepAlive { peer, .. } => {
                    note(&status, RxLine { at: stamp(), direction: Direction::In, message: String::new(), fields: BTreeMap::new(), preview: "(keep-alive)".into(), peer: Some(peer) });
                }
                ChannelEvent::Received { peer, frame, raw } => {
                    for (id, body) in link.messages_of(&frame) {
                        let Some(id) = id else {
                            if let Ok(mut s) = status.lock() {
                                s.unknown_ids += 1;
                                push_line(&mut s, RxLine { at: stamp(), direction: Direction::In, message: "(no id)".into(), fields: BTreeMap::new(), preview: preview(&body), peer: Some(peer) });
                            }
                            continue;
                        };
                        match link.catalog.decode(id, &body) {
                            Some((message, fields)) => {
                                if let Ok(mut s) = status.lock() {
                                    *s.received.entry(message.name.clone()).or_default() += 1;
                                    push_line(&mut s, RxLine {
                                        at: stamp(),
                                        direction: Direction::In,
                                        message: message.name.clone(),
                                        fields: fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                                        preview: preview(&body),
                                        peer: Some(peer),
                                    });
                                }
                                if let Some(c) = controller.as_mut() {
                                    // An answer to this frame: its bytes name it.
                                    outgoing.extend(c.on_message(&message.name, &fields, Some(peer)).into_iter().map(|o| (o, Some(raw.clone()))));
                                }
                            }
                            None => {
                                let what = match link.catalog.by_id(id) {
                                    Some(m) => format!("{} (body refused)", m.name),
                                    None => format!("unknown id {id}"),
                                };
                                if let Ok(mut s) = status.lock() {
                                    if link.catalog.by_id(id).is_some() {
                                        s.undecodable += 1;
                                    } else {
                                        s.unknown_ids += 1;
                                    }
                                    push_line(&mut s, RxLine { at: stamp(), direction: Direction::In, message: what, fields: BTreeMap::new(), preview: preview(&body), peer: Some(peer) });
                                }
                            }
                        }
                    }
                }
                ChannelEvent::Trouble(e) => {
                    trouble(&status, e.clone(), e);
                }
            }
        }

        // Requests from outside. A knob is answered only once the status pane shows its
        // effect, at the end of this pass, so a caller that reads the status right after the
        // call sees what it set.
        type Reply = (Sender<Result<(), String>>, Result<(), String>);
        let mut replies: Vec<Reply> = Vec::new();
        while let Ok(request) = requests.try_recv() {
            match request {
                Request::SendNow { message, fields, to } => {
                    if link.send(&message, &fields, to) {
                        pairing.handed(to, &peers, None);
                    }
                }
                Request::Knob(knob, reply) => {
                    let result = match controller.as_mut() {
                        None => Err("this channel has no controller".to_string()),
                        Some(c) => match knob {
                            Knob::Interval(ms) => c.set_interval(ms).map_err(|e| e.to_string()),
                            Knob::Fault(name, pct) => c.set_fault(&name, pct).map_err(|e| e.to_string()),
                            Knob::Destination(d, w) => c.set_destination(d, w).map_err(|e| e.to_string()),
                            Knob::Bit(d, bit, on) => c.set_bit(d, &bit, on).map_err(|e| e.to_string()),
                            Knob::BitEverywhere(bit, on) => c.set_bit_everywhere(&bit, on).map_err(|e| e.to_string()),
                            Knob::Register(name, v) => c.set_register(&name, v).map_err(|e| e.to_string()),
                            Knob::AnnounceNow => {
                                if let Some(o) = c.announce_now() {
                                    outgoing.push((o, None));
                                }
                                Ok(())
                            }
                        },
                    };
                    replies.push((reply, result));
                }
            }
        }

        // Time passes: the controller's own traffic, and the channel's cyclic messages.
        // Whole milliseconds, the remainder carried to the next pass, so the controller's
        // clock does not fall behind the wall clock by a fraction every pass.
        let now = Instant::now();
        let elapsed = now.duration_since(last).as_millis() as u64;
        last += Duration::from_millis(elapsed);
        if let Some(c) = controller.as_mut() {
            outgoing.extend(c.tick(elapsed, peers.len()).into_iter().map(|o| (o, None)));
        }
        for (i, (message, every, fields)) in cyclic.iter_mut().enumerate() {
            if *every == 0 || now < due[i] {
                continue;
            }
            // Due an interval after the last was due; a stall skips what it missed.
            let step = Duration::from_millis(*every);
            let mut next = due[i] + step;
            while next <= now {
                next += step;
            }
            due[i] = next;
            let mut ctx = Context { fields: &empty_fields, registers: &empty_registers, blocked: &[], rng: &mut rng };
            match fields.render(&mut ctx) {
                Ok(values) => {
                    if link.send(message, &values, None) {
                        pairing.handed(None, &peers, None);
                    }
                }
                Err(e) => note_text(&status, format!("{message} not sent: {e}")),
            }
        }
        for (o, answers) in outgoing {
            if o.message.is_empty() {
                note_text(&status, o.note);
            } else {
                note_text(&status, o.note.clone());
                if link.send(&o.message, &o.fields, o.to) {
                    pairing.handed(o.to, &peers, answers.as_deref());
                }
            }
        }

        // The status pane, then the knobs' answers.
        if let Ok(mut s) = status.lock() {
            s.wire = link.channel.status();
            if s.listening_on.is_none()
                && let Some(at) = s.wire.state.strip_prefix("listening on ")
            {
                s.listening_on = Some(at.to_string());
            }
            s.peers = peers.clone();
            s.controller = controller.as_ref().map(Controller::status);
        }
        for (reply, result) in replies {
            let _ = reply.send(result);
        }
    }
    match &frames {
        // Finished, not stopped: what the tap still holds is offered, frames still queued for a
        // peer among it as dropped ones.
        Some(frames) => {
            for record in link.channel.finish() {
                offer_record(frames, &link.spec, &link.catalog, record, &mut pairing);
            }
        }
        None => link.channel.stop(),
    }
    if let Ok(mut s) = status.lock() {
        s.wire.state = "stopped".into();
    }
}

/// One record of core's wire tap as a frame line: its direction, its other end as the link names
/// it, what went over the wire, and what the frame says (C-120, "A channel's frames").
fn offer_record(frames: &crate::frames::PartSink, spec: &ChannelSpec, catalog: &Catalog, record: WireRecord, pairing: &mut Pairing) {
    use crate::frames::Direction;
    match record {
        WireRecord::Sent { peer, addr, at_us, raw, by_link, .. } => {
            // A keep-alive of the link's own answers nothing and was handed by no one.
            let answers = if by_link { None } else { pairing.sent(peer) };
            let fields = wire_fields(spec, catalog, &raw, Some(by_link), None);
            frames.offer_at(at_us, Direction::Out, answers, &addr, &raw, fields);
        }
        WireRecord::Received { peer, addr, at_us, raw, .. } => {
            let fields = wire_fields(spec, catalog, &raw, None, None);
            let seq = frames.offer_at(at_us, Direction::In, None, &addr, &raw, fields);
            pairing.received(peer, raw, seq);
        }
        WireRecord::Unsent { peer, addr, at_us, raw, written, .. } => {
            let answers = pairing.sent(peer);
            let written = written.min(raw.len());
            let fields = wire_fields(spec, catalog, &raw, Some(false), Some(raw.len() - written));
            frames.offer_at(at_us, Direction::Out, answers, &addr, &raw[..written], fields);
        }
        _ => {}
    }
}

/// How many received frames' numbers are kept for an answer to name.
const PAIRED: usize = 4096;

/// Which received frame each frame the bench sends answers, for the frames' `answers` (C-120): for
/// each peer, the frames handed the link in order, each marked with the bytes of the frame it
/// answers (the link writes a peer's frames in the order it was handed them, C-076); and the
/// numbers the received frames took, by peer and bytes, the latest [`PAIRED`] kept.
#[derive(Default)]
struct Pairing {
    handed: HashMap<PeerId, std::collections::VecDeque<Option<Vec<u8>>>>,
    numbered: HashMap<(PeerId, Vec<u8>), u64>,
    order: std::collections::VecDeque<((PeerId, Vec<u8>), u64)>,
}

impl Pairing {
    /// A frame handed the link for `to` (every peer the bench knows when `None`), answering the
    /// frame of these bytes or none.
    fn handed(&mut self, to: Option<PeerId>, peers: &[PeerId], answers: Option<&[u8]>) {
        let targets: Vec<PeerId> = match to {
            Some(p) => vec![p],
            None => peers.to_vec(),
        };
        for p in targets {
            self.handed.entry(p).or_default().push_back(answers.map(<[u8]>::to_vec));
        }
    }

    /// A peer gone: what was handed for it and never written is let go.
    fn gone(&mut self, peer: PeerId) {
        self.handed.remove(&peer);
    }

    /// A received frame offered under `seq`.
    fn received(&mut self, peer: PeerId, raw: Vec<u8>, seq: u64) {
        self.numbered.insert((peer, raw.clone()), seq);
        self.order.push_back(((peer, raw), seq));
        if self.order.len() > PAIRED
            && let Some((key, old)) = self.order.pop_front()
            && self.numbered.get(&key) == Some(&old)
        {
            self.numbered.remove(&key);
        }
    }

    /// The `seq` of the frame the next frame the bench handed for `peer` answers, if any.
    fn sent(&mut self, peer: PeerId) -> Option<u64> {
        let answers = self.handed.get_mut(&peer)?.pop_front()??;
        self.numbered.get(&(peer, answers)).copied()
    }
}

/// What a whole frame says, by the channel file's framing and the catalog: `None` when the framing
/// cannot read it.
fn wire_fields(spec: &ChannelSpec, catalog: &Catalog, raw: &[u8], by_link: Option<bool>, unsent: Option<usize>) -> Option<crate::frames::Fields> {
    let (frame, _) = spec.framing.decode(raw).ok()?;
    let messages = catalog
        .messages_of(&spec.framing, &frame)
        .into_iter()
        .map(|(id, body)| {
            // Read by the catalog, or the reason it is not: core's catalog says only yes or no, so
            // the reason is the bench's, as fine as it can tell.
            let read: Result<(String, std::collections::BTreeMap<String, String>), String> = match id {
                None => Err("no id in the frame".to_string()),
                Some(id) => match (catalog.by_id(id), catalog.decode(id, &body)) {
                    (_, Some((message, values))) => Ok((message.name.clone(), values.into_iter().collect())),
                    (None, None) => Err(format!("no message with id {id}")),
                    (Some(message), None) => Err(match message.compose_spec.len {
                        Some(len) if body.len() != len => format!("body of {} bytes, {} wants {len}", body.len(), message.name),
                        _ => format!("the body does not satisfy {}'s rules", message.name),
                    }),
                },
            };
            match read {
                Ok((message, values)) => crate::frames::ChannelMessage { id, message: Some(message), values: Some(values), refused: None },
                Err(why) => crate::frames::ChannelMessage { id, message: None, values: None, refused: Some(why) },
            }
        })
        .collect();
    Some(crate::frames::Fields::Channel(crate::frames::ChannelFields { keepalive: frame.is_keepalive(), by_link, messages, unsent }))
}
