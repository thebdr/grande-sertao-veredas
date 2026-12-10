//! A channel's wire tap (contract C-076): every frame a channel writes and reads, its bytes as the
//! wire carried them, in the order the link completed them, for a monitor that asks. Over real
//! loopback TCP, a channel against a raw socket whose every byte the test reads and writes itself,
//! or two channels against each other; each channel listens on a port the system chose.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

use veredas_core::telegram::channel::*;
use veredas_core::telegram::framing::{DecodeError, Frame, Framing, Segment};
use veredas_core::telegram::schema::{ChannelSpec, load};

/// The channel file every test runs with (the segmented envelope layout, with sequence and
/// keep-alive rules); `idle_ms` 0 never probes, `link` is an optional `[link]` table.
fn spec(idle_ms: u64, link: &str) -> ChannelSpec {
    load(&format!(
        r#"
format = "veredas-channel"
version = 1

[framing]
start = "FD"
end = "FE"
envelope = [
  {{ name = "class", size = 1 }},
  {{ name = "source", size = 1, value = 1 }},
  {{ name = "destination", size = 1, value = 2 }},
  {{ name = "sequence", size = 1, role = "sequence" }},
  {{ name = "spare", size = 3 }},
  {{ name = "length", size = 2, role = "length" }},
  {{ name = "count", size = 2, role = "count" }},
]
segment = [ {{ name = "id", size = 2 }}, {{ name = "length", size = 2, role = "length" }} ]
tail = [ {{ name = "tail_spare", size = 2 }}, {{ name = "check", size = 1 }} ]

[sequence]
connect = 0
first = 1
last = 255

[keepalive]
on_connect = true
idle_ms = {idle_ms}
{link}
"#
    ))
    .unwrap()
}

/// The layout, parsed once: a raw peer that parses the channel file at every frame answers a tick
/// late, and an order test with such a peer proves little (C-076 round 1).
fn layout() -> &'static Framing {
    static LAYOUT: std::sync::OnceLock<Framing> = std::sync::OnceLock::new();
    LAYOUT.get_or_init(|| spec(0, "").framing)
}

fn payload(id: u64, body: &[u8]) -> Frame {
    Frame {
        fields: BTreeMap::new(),
        segments: vec![Segment {
            fields: BTreeMap::from([("id".to_string(), id)]),
            body: body.to_vec(),
        }],
    }
}

/// A frame as a raw peer writes it, with its sequence number (no body: a keep-alive).
fn raw_frame(sequence: u8, body: &[u8]) -> Vec<u8> {
    let mut f = if body.is_empty() {
        Frame::default()
    } else {
        payload(7, body)
    };
    f.fields.insert("source".into(), 9);
    f.fields.insert("destination".into(), 1);
    layout().encode(&f, Some(u64::from(sequence))).unwrap()
}

/// What a frame's bytes say: its sequence number and its first segment's body (empty: none).
fn read(raw: &[u8]) -> (u64, Vec<u8>) {
    let (frame, used) = layout().decode(raw).expect("a whole frame");
    assert_eq!(used, raw.len(), "one frame exactly: {raw:?}");
    let sequence = layout().sequence_of(&frame).expect("a sequence number");
    (
        sequence,
        frame
            .segments
            .first()
            .map(|s| s.body.clone())
            .unwrap_or_default(),
    )
}

/// The wall clock in microseconds since the Unix epoch.
fn now_us() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros() as i64
}

/// A channel listening on a port the system chose, and that port.
fn listen(spec: ChannelSpec, tap: bool) -> (Channel, u16) {
    let config = ChannelConfig::new(
        "tapped",
        Role::Listen {
            bind: "127.0.0.1".into(),
            port: 0,
        },
        spec,
    );
    let channel = Channel::start(if tap { config.with_wire_tap() } else { config });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = channel.status().state;
        if let Some(addr) = state.strip_prefix("listening on ") {
            let port = addr.rsplit(':').next().unwrap().parse().unwrap();
            return (channel, port);
        }
        assert!(
            Instant::now() < deadline,
            "the channel never listened: {state}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Events and wire records gathered until `done` says enough, with a deadline.
struct Seen {
    events: Vec<ChannelEvent>,
    wire: Vec<WireRecord>,
}

impl Seen {
    fn new() -> Seen {
        Seen {
            events: Vec::new(),
            wire: Vec::new(),
        }
    }

    fn until(&mut self, ch: &Channel, what: &str, mut done: impl FnMut(&Seen) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.events.extend(ch.poll());
            self.wire.extend(ch.poll_wire());
            if done(self) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn connected(&self) -> Vec<PeerId> {
        self.events
            .iter()
            .filter_map(|e| match e {
                ChannelEvent::Connected { peer, .. } => Some(*peer),
                _ => None,
            })
            .collect()
    }

    /// Every record's address, in order.
    fn addrs(&self) -> Vec<String> {
        self.wire
            .iter()
            .map(|r| match r {
                WireRecord::Sent { addr, .. }
                | WireRecord::Received { addr, .. }
                | WireRecord::Unsent { addr, .. } => addr.clone(),
                _ => unreachable!("a record of another kind"),
            })
            .collect()
    }

    /// The address the `Connected` event gave a peer.
    fn connected_addr(&self, peer: PeerId) -> String {
        self.events
            .iter()
            .find_map(|e| match e {
                ChannelEvent::Connected { peer: p, addr } if *p == peer => Some(addr.clone()),
                _ => None,
            })
            .expect("the peer's Connected event")
    }

    fn sent(&self) -> Vec<(PeerId, Vec<u8>, bool)> {
        self.wire
            .iter()
            .filter_map(|r| match r {
                WireRecord::Sent {
                    peer, raw, by_link, ..
                } => Some((*peer, raw.clone(), *by_link)),
                _ => None,
            })
            .collect()
    }

    fn received(&self) -> Vec<(PeerId, Vec<u8>)> {
        self.wire
            .iter()
            .filter_map(|r| match r {
                WireRecord::Received { peer, raw, .. } => Some((*peer, raw.clone())),
                _ => None,
            })
            .collect()
    }
}

/// A raw socket peer: every byte it reads, read whole frames at a time.
struct Raw {
    socket: std::net::TcpStream,
    got: Vec<u8>,
}

impl Raw {
    fn connect(port: u16) -> Raw {
        let socket =
            std::net::TcpStream::connect(("127.0.0.1", port)).expect("the raw peer connects");
        socket
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        Raw {
            socket,
            got: Vec::new(),
        }
    }

    /// Read until at least `frames` whole frames have arrived in all, with a deadline; every
    /// frame read so far.
    fn frames(&mut self, frames: usize) -> Vec<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let split = split(&self.got);
            if split.len() >= frames {
                return split;
            }
            assert!(
                Instant::now() < deadline,
                "the raw peer read {} of {frames} frames",
                split.len()
            );
            let mut chunk = [0u8; 4096];
            match self.socket.read(&mut chunk) {
                Ok(0) => panic!("the channel closed the link"),
                Ok(n) => self.got.extend_from_slice(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => panic!("{e}"),
            }
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        self.socket.write_all(bytes).unwrap();
    }
}

/// Bytes cut into whole frames.
fn split(mut bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        match layout().decode(bytes) {
            Ok((_, used)) => {
                out.push(bytes[..used].to_vec());
                bytes = &bytes[used..];
            }
            Err(DecodeError::NeedMore) => return out,
            Err(e) => panic!("not a frame: {e:?}"),
        }
    }
}

/// One scripted exchange with a raw peer: what the peer read and wrote, and what the channel
/// told its owner, with the tap or without it.
struct Exchange {
    /// The raw peer's own address, as the channel sees it.
    addr: String,
    peer_read: Vec<u8>,
    peer_wrote: Vec<u8>,
    peer: PeerId,
    seen: Seen,
    status: ChannelStatus,
}

fn exchange(tap: bool) -> Exchange {
    let (ch, port) = listen(spec(0, ""), tap);
    let mut raw = Raw::connect(port);
    let mut seen = Seen::new();
    seen.until(&ch, "the raw peer's connection", |s| {
        !s.connected().is_empty()
    });
    let peer = seen.connected()[0];
    // The connect keep-alive first.
    raw.frames(1);
    // The peer: a frame, the same frame again (a duplicate the link skips), a keep-alive, another.
    let mut peer_wrote = Vec::new();
    for bytes in [
        raw_frame(1, b"alpha"),
        raw_frame(1, b"alpha"),
        raw_frame(1, b""),
        raw_frame(2, b"beta"),
    ] {
        raw.write(&bytes);
        peer_wrote.extend_from_slice(&bytes);
    }
    seen.until(&ch, "the peer's frames", |s| {
        s.events
            .iter()
            .filter(|e| matches!(e, ChannelEvent::Received { .. }))
            .count()
            == 2
            && s.events
                .iter()
                .any(|e| matches!(e, ChannelEvent::KeepAlive { .. }))
    });
    // The owner: three frames, a keep-alive of its own, and a frame to every peer.
    for i in 0..3u8 {
        ch.send(peer, payload(10 + u64::from(i), &[b'a' + i; 3]));
    }
    ch.send(peer, Frame::default());
    ch.send_all(payload(20, b"all"));
    assert_eq!(raw.frames(6).len(), 6, "more frames than the owner sent");
    // The counters settle on the link's own thread.
    seen.until(&ch, "the counters", |_| ch.status().sent == 6);
    let status = ch.status();
    seen.wire.extend(ch.poll_wire());
    Exchange {
        addr: raw.socket.local_addr().unwrap().to_string(),
        peer_read: raw.got.clone(),
        peer_wrote,
        peer,
        seen,
        status,
    }
}

#[test]
fn a_channel_that_does_not_ask_records_nothing_and_its_link_is_unchanged() {
    let plain = exchange(false);
    let tapped = exchange(true);
    assert!(plain.seen.wire.is_empty(), "{:?}", plain.seen.wire);
    // The same bytes on the wire, both ways, and the same events and counters.
    assert_eq!(plain.peer_read, tapped.peer_read);
    assert_eq!(plain.peer_wrote, tapped.peer_wrote);
    let shape = |x: &Exchange| -> Vec<String> {
        x.seen
            .events
            .iter()
            .map(|e| match e {
                ChannelEvent::Connected { .. } => "connected".to_string(),
                ChannelEvent::Received { frame, raw, .. } => format!("received {frame:?} {raw:?}"),
                ChannelEvent::KeepAlive { frame, .. } => format!("keep-alive {frame:?}"),
                other => format!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(shape(&plain), shape(&tapped));
    let counters = |s: &ChannelStatus| {
        (
            s.peers,
            s.sent,
            s.received,
            s.keepalives_sent,
            s.keepalives_received,
            s.duplicates_skipped,
            s.resyncs,
        )
    };
    assert_eq!(counters(&plain.status), counters(&tapped.status));
    assert_eq!(counters(&tapped.status), (1, 6, 2, 0, 1, 1, 0));
}

#[test]
fn the_tap_holds_every_frame_both_ways_exactly_as_the_wire_carried_it() {
    let started = now_us();
    let x = exchange(true);
    let sent = x.seen.sent();
    let received = x.seen.received();
    // Every byte the peer read is a sent frame's, in order, and nothing else; every byte it wrote
    // a received frame's, the duplicate and the keep-alive among them.
    assert_eq!(
        sent.iter()
            .flat_map(|(_, raw, _)| raw.clone())
            .collect::<Vec<u8>>(),
        x.peer_read
    );
    assert_eq!(
        received
            .iter()
            .flat_map(|(_, raw)| raw.clone())
            .collect::<Vec<u8>>(),
        x.peer_wrote
    );
    assert!(sent.iter().all(|(p, ..)| *p == x.peer) && received.iter().all(|(p, _)| *p == x.peer));
    // Each record names its peer by the address its Connected event gave: the raw peer's own.
    assert_eq!(x.seen.connected_addr(x.peer), x.addr);
    assert!(
        x.seen.addrs().iter().all(|a| *a == x.addr),
        "{:?}",
        x.seen.addrs()
    );
    // Each sent frame with its stamp: the connect keep-alive the link's own (0); the owner's three
    // frames 1 to 3; its keep-alive 4 (keep-alives take numbers in this file, `keepalive_counts`'
    // default), the owner's; the frame to every peer 5.
    let what: Vec<(u64, Vec<u8>, bool)> = sent
        .iter()
        .map(|(_, raw, by_link)| {
            let (sequence, body) = read(raw);
            (sequence, body, *by_link)
        })
        .collect();
    assert_eq!(
        what,
        vec![
            (0, vec![], true),
            (1, b"aaa".to_vec(), false),
            (2, b"bbb".to_vec(), false),
            (3, b"ccc".to_vec(), false),
            (4, vec![], false),
            (5, b"all".to_vec(), false),
        ]
    );
    let got: Vec<(u64, Vec<u8>)> = received.iter().map(|(_, raw)| read(raw)).collect();
    assert_eq!(
        got,
        vec![
            (1, b"alpha".to_vec()),
            (1, b"alpha".to_vec()),
            (1, vec![]),
            (2, b"beta".to_vec())
        ]
    );
    // The peer's frames before the owner's answer them, as the script ran; the times in order and
    // within the test's own.
    let order: Vec<&str> = x
        .seen
        .wire
        .iter()
        .map(|r| match r {
            WireRecord::Sent { .. } => "sent",
            WireRecord::Received { .. } => "received",
            _ => "other",
        })
        .collect();
    assert_eq!(
        order,
        [
            "sent", "received", "received", "received", "received", "sent", "sent", "sent", "sent",
            "sent"
        ]
    );
    let times: Vec<i64> = x
        .seen
        .wire
        .iter()
        .map(|r| match r {
            WireRecord::Sent { at_us, .. }
            | WireRecord::Received { at_us, .. }
            | WireRecord::Unsent { at_us, .. } => *at_us,
            _ => unreachable!(),
        })
        .collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]), "{times:?}");
    assert!(
        times[0] >= started && *times.last().unwrap() <= now_us(),
        "{times:?}"
    );
}

#[test]
fn an_answer_comes_after_the_frame_it_answers_in_the_tap() {
    let (ch, port) = listen(spec(0, ""), true);
    let mut raw = Raw::connect(port);
    let mut seen = Seen::new();
    seen.until(&ch, "the connection", |s| !s.connected().is_empty());
    let peer = seen.connected()[0];
    raw.frames(1);
    // The raw peer answers each frame once it has read it whole, with the same body.
    let answering = std::thread::spawn(move || {
        let mut answered = 0;
        let mut next = 1u8;
        while answered < 50 {
            let frames = raw.frames(1 + answered + 1);
            let (_, body) = read(&frames[1 + answered]);
            raw.write(&raw_frame(next, &body));
            next = next.wrapping_add(1).max(1);
            answered += 1;
        }
        raw
    });
    for i in 0..50u8 {
        ch.send(peer, payload(1, &[i, i, i]));
    }
    seen.until(&ch, "fifty answers", |s| {
        s.events
            .iter()
            .filter(|e| matches!(e, ChannelEvent::Received { .. }))
            .count()
            == 50
    });
    let _raw = answering.join().expect("the raw peer");
    seen.wire.extend(ch.poll_wire());
    let place = |kind: &str, body: &[u8]| -> usize {
        seen.wire
            .iter()
            .position(|r| match (kind, r) {
                ("sent", WireRecord::Sent { raw, .. })
                | ("received", WireRecord::Received { raw, .. }) => read(raw).1 == body,
                _ => false,
            })
            .unwrap_or_else(|| panic!("no {kind} record of {body:?}"))
    };
    // For one peer, the owner's frames are recorded sent in the order it sent them.
    let bodies: Vec<Vec<u8>> = seen
        .sent()
        .iter()
        .skip(1)
        .map(|(_, raw, _)| read(raw).1)
        .collect();
    assert_eq!(bodies, (0..50u8).map(|i| vec![i, i, i]).collect::<Vec<_>>());
    for i in 0..50u8 {
        let body = [i, i, i];
        assert!(
            place("sent", &body) < place("received", &body),
            "the answer to {i} came before its question"
        );
    }
}

#[test]
fn the_links_own_probe_is_sent_by_the_link() {
    let (ch, port) = listen(spec(300, ""), true);
    let mut raw = Raw::connect(port);
    let mut seen = Seen::new();
    seen.until(&ch, "the connection", |s| !s.connected().is_empty());
    let started = Instant::now();
    // The connect keep-alive, then the probe after an idle window of silence both ways, taking
    // the first number.
    let frames = raw.frames(2);
    assert!(
        started.elapsed() >= Duration::from_millis(250),
        "the probe came early"
    );
    seen.until(&ch, "the probe's record", |s| s.sent().len() >= 2);
    let sent = seen.sent();
    assert_eq!(
        sent[..2]
            .iter()
            .map(|(_, raw, by_link)| (raw.clone(), *by_link))
            .collect::<Vec<_>>(),
        vec![(frames[0].clone(), true), (frames[1].clone(), true),]
    );
    assert_eq!(read(&frames[1]), (1, vec![]));
    assert!(ch.status().keepalives_sent >= 1);
}

#[test]
fn a_dropped_peers_queue_is_unsent_with_the_bytes_that_went() {
    let (ch, port) = listen(spec(0, "\n[link]\nwrite_timeout_ms = 300\n"), true);
    let mut deaf = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let deaf_addr = deaf.local_addr().unwrap().to_string();
    let mut seen = Seen::new();
    seen.until(&ch, "the connection", |s| !s.connected().is_empty());
    let peer = seen.connected()[0];
    let big = payload(23, &[b'x'; 4000]);
    let started = Instant::now();
    loop {
        ch.send(peer, big.clone());
        std::thread::sleep(Duration::from_millis(2));
        seen.events.extend(ch.poll());
        seen.wire.extend(ch.poll_wire());
        if seen
            .events
            .iter()
            .any(|e| matches!(e, ChannelEvent::Disconnected { .. }))
        {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the deaf peer was never dropped"
        );
    }
    seen.wire.extend(ch.poll_wire());
    // Sent frames, then the queue that never went whole, and nothing after.
    let kinds: Vec<&str> = seen
        .wire
        .iter()
        .map(|r| match r {
            WireRecord::Sent { .. } => "sent",
            WireRecord::Unsent { .. } => "unsent",
            _ => "other",
        })
        .collect();
    let first_unsent = kinds
        .iter()
        .position(|k| *k == "unsent")
        .expect("an unsent record");
    assert!(
        kinds[..first_unsent].iter().all(|k| *k == "sent")
            && kinds[first_unsent..].iter().all(|k| *k == "unsent"),
        "{kinds:?}"
    );
    let unsent: Vec<(Vec<u8>, usize)> = seen
        .wire
        .iter()
        .filter_map(|r| match r {
            WireRecord::Unsent {
                peer: p,
                raw,
                written,
                ..
            } if *p == peer => Some((raw.clone(), *written)),
            _ => None,
        })
        .collect();
    assert!(
        unsent[0].1 < unsent[0].0.len(),
        "the front frame went whole"
    );
    assert!(unsent[1..].iter().all(|(_, written)| *written == 0));
    assert!(
        seen.addrs().iter().all(|a| *a == deaf_addr),
        "{:?}",
        seen.addrs()
    );
    // Each queued frame's bytes are the frame the owner sent, stamped.
    assert!(
        unsent
            .iter()
            .all(|(raw, _)| read(raw).1 == vec![b'x'; 4000])
    );
    // The deaf peer now reads all the kernel kept for it: the sent frames whole, then the front
    // frame's first bytes, then the end of the link.
    deaf.set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut got = Vec::new();
    deaf.read_to_end(&mut got).expect("the rest of the link");
    let mut wire: Vec<u8> = seen
        .sent()
        .into_iter()
        .flat_map(|(_, raw, _)| raw)
        .collect();
    wire.extend_from_slice(&unsent[0].0[..unsent[0].1]);
    assert_eq!(got.len(), wire.len());
    assert!(got == wire, "the bytes read differ from the records'");
}

#[test]
fn a_frame_to_every_peer_is_one_record_per_peer_with_its_own_stamp() {
    let (ch, port) = listen(spec(0, ""), true);
    let mut first = Raw::connect(port);
    let mut seen = Seen::new();
    seen.until(&ch, "the first peer", |s| s.connected().len() == 1);
    let mut second = Raw::connect(port);
    seen.until(&ch, "the second peer", |s| s.connected().len() == 2);
    let (a, b) = (seen.connected()[0], seen.connected()[1]);
    first.frames(1);
    second.frames(1);
    ch.send(a, payload(1, b"one"));
    first.frames(2);
    ch.send_all(payload(2, b"both"));
    let to_first = first.frames(3);
    let to_second = second.frames(2);
    seen.until(&ch, "five records", |s| s.sent().len() == 5);
    let of = |peer: PeerId| -> Vec<Vec<u8>> {
        seen.sent()
            .into_iter()
            .filter(|(p, ..)| *p == peer)
            .map(|(_, raw, _)| raw)
            .collect()
    };
    assert_eq!(of(a), to_first);
    assert_eq!(of(b), to_second);
    assert_eq!(read(&to_first[2]), (2, b"both".to_vec()));
    assert_eq!(read(&to_second[1]), (1, b"both".to_vec()));
}

#[test]
fn two_tapped_channels_each_see_the_others_bytes() {
    let (server, port) = listen(spec(0, ""), true);
    let client = Channel::start(
        ChannelConfig::new(
            "dialer",
            Role::Connect {
                host: "127.0.0.1".into(),
                port,
            },
            spec(0, ""),
        )
        .with_wire_tap(),
    );
    let (mut on_server, mut on_client) = (Seen::new(), Seen::new());
    on_server.until(&server, "the server's peer", |s| !s.connected().is_empty());
    on_client.until(&client, "the client's peer", |s| !s.connected().is_empty());
    let (to_client, to_server) = (on_server.connected()[0], on_client.connected()[0]);
    for i in 0..5u8 {
        server.send(to_client, payload(3, &[i; 2]));
        client.send(to_server, payload(4, &[i; 3]));
    }
    // Each side: its connect keep-alive and five frames sent, the other's six received.
    on_server.until(&server, "six both ways", |s| {
        s.sent().len() == 6 && s.received().len() == 6
    });
    on_client.until(&client, "six both ways", |s| {
        s.sent().len() == 6 && s.received().len() == 6
    });
    let bytes =
        |v: Vec<(PeerId, Vec<u8>)>| -> Vec<Vec<u8>> { v.into_iter().map(|(_, raw)| raw).collect() };
    let sent = |s: &Seen| -> Vec<Vec<u8>> { s.sent().into_iter().map(|(_, raw, _)| raw).collect() };
    assert_eq!(sent(&on_server), bytes(on_client.received()));
    assert_eq!(sent(&on_client), bytes(on_server.received()));
    assert_eq!(read(&sent(&on_client)[5]), (5, vec![4; 3]));
    // The dialer names its peer by the address it dialled, the listener by the dialer's own.
    assert!(
        on_client
            .addrs()
            .iter()
            .all(|a| *a == format!("127.0.0.1:{port}")),
        "{:?}",
        on_client.addrs()
    );
    let dialer = on_server.connected_addr(to_client);
    assert!(
        dialer.starts_with("127.0.0.1:") && dialer != format!("127.0.0.1:{port}"),
        "{dialer}"
    );
    assert!(
        on_server.addrs().iter().all(|a| *a == dialer),
        "{:?}",
        on_server.addrs()
    );
}

#[test]
fn the_tap_keeps_its_bound_and_counts_what_it_cannot_keep() {
    let (ch, port) = listen(spec(0, ""), true);
    let mut raw = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    raw.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mut seen = Seen::new();
    // The connection, but the tap left unpolled from here on.
    let deadline = Instant::now() + Duration::from_secs(10);
    let peer = loop {
        if let Some(peer) = ch.poll().into_iter().find_map(|e| match e {
            ChannelEvent::Connected { peer, .. } => Some(peer),
            _ => None,
        }) {
            break peer;
        }
        assert!(Instant::now() < deadline, "no connection");
        std::thread::sleep(Duration::from_millis(5));
    };
    let n = WIRE_KEPT + 1000;
    let frame = |i: usize| payload(1, &(i as u32).to_le_bytes());
    let connect_len = layout().encode(&Frame::default(), Some(0)).unwrap().len();
    let frame_len = layout().encode(&frame(0), Some(1)).unwrap().len();
    for i in 0..n {
        ch.send(peer, frame(i));
    }
    // The peer reads every byte: the connect keep-alive and the n frames.
    let want = connect_len + n * frame_len;
    let mut got = Vec::with_capacity(want);
    let mut chunk = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(30);
    while got.len() < want {
        assert!(
            Instant::now() < deadline,
            "the peer read {} of {want} bytes; the channel: {:?}",
            got.len(),
            ch.status()
        );
        match raw.read(&mut chunk) {
            Ok(0) => panic!(
                "the link closed after {} of {want} bytes: {:?}",
                got.len(),
                ch.status()
            ),
            Ok(k) => got.extend_from_slice(&chunk[..k]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => panic!("{e}"),
        }
    }
    assert_eq!(got.len(), want, "more bytes than the frames sent");
    // The counters settle on the link's thread; the tap is not polled meanwhile.
    let deadline = Instant::now() + Duration::from_secs(10);
    while ch.status().sent != n as u64 + 1 {
        assert!(Instant::now() < deadline, "{:?}", ch.status());
        std::thread::sleep(Duration::from_millis(5));
    }
    let kept = ch.poll_wire();
    assert_eq!(ch.status().wire_dropped, (n + 1 - WIRE_KEPT) as u64);
    assert_eq!(kept.len(), WIRE_KEPT);
    // The first kept, in order: the connect keep-alive, then the owner's frames from 0.
    let bodies: Vec<Vec<u8>> = kept
        .iter()
        .map(|r| match r {
            WireRecord::Sent { raw, .. } => read(raw).1,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(bodies[0].is_empty());
    assert!(
        bodies[1..]
            .iter()
            .enumerate()
            .all(|(i, b)| *b == (i as u32).to_le_bytes())
    );
    // Polled, the tap keeps again: the next frame is recorded.
    ch.send(peer, frame(n));
    let mut last = vec![0u8; frame_len];
    raw.read_exact(&mut last).unwrap();
    seen.until(&ch, "the next record", |s| s.sent().len() == 1);
    assert_eq!(read(&seen.sent()[0].1).1, (n as u32).to_le_bytes());
    assert_eq!(ch.status().wire_dropped, (n + 1 - WIRE_KEPT) as u64);
}

#[test]
fn finish_hands_back_the_tail_and_what_the_stop_left_queued() {
    let (ch, port) = listen(spec(0, ""), true);
    let mut deaf = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let deaf_addr = deaf.local_addr().unwrap().to_string();
    let mut seen = Seen::new();
    seen.until(&ch, "the connection", |s| !s.connected().is_empty());
    let peer = seen.connected()[0];
    // More than the kernel's buffers take, fewer than the outbox's bound, and the stop at once,
    // well within the write timeout: the link drops nobody, the stop leaves frames queued.
    let frames = 3000;
    for i in 0..frames {
        ch.send(peer, payload(5, &[(i % 251) as u8; 4000]));
    }
    // The connect keep-alive's record was taken while waiting for the connection.
    let mut records = std::mem::take(&mut seen.wire);
    records.extend(ch.poll_wire());
    records.extend(ch.finish());
    let kinds: Vec<&str> = records
        .iter()
        .map(|r| match r {
            WireRecord::Sent { .. } => "sent",
            WireRecord::Unsent { .. } => "unsent",
            _ => "other",
        })
        .collect();
    let first_unsent = kinds
        .iter()
        .position(|k| *k == "unsent")
        .expect("frames left queued at the stop");
    assert!(
        kinds[..first_unsent].iter().all(|k| *k == "sent")
            && kinds[first_unsent..].iter().all(|k| *k == "unsent"),
        "{kinds:?}"
    );
    // Every frame of the owner's exactly once, sent or left, in its order, after the connect
    // keep-alive; each record naming the deaf peer.
    assert_eq!(records.len(), frames + 1);
    let bodies: Vec<u8> = records[1..]
        .iter()
        .map(|r| match r {
            WireRecord::Sent { raw, .. } | WireRecord::Unsent { raw, .. } => read(raw).1[0],
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        bodies,
        (0..frames).map(|i| (i % 251) as u8).collect::<Vec<_>>()
    );
    let written: Vec<usize> = records
        .iter()
        .filter_map(|r| match r {
            WireRecord::Unsent { written, addr, .. } => {
                assert_eq!(*addr, deaf_addr);
                Some(*written)
            }
            _ => None,
        })
        .collect();
    assert!(written[1..].iter().all(|w| *w == 0));
    // What the deaf peer reads, to the end of the link: the sent frames whole, then the front
    // frame's first bytes.
    let mut wire: Vec<u8> = Vec::new();
    for r in &records {
        match r {
            WireRecord::Sent { raw, .. } => wire.extend_from_slice(raw),
            WireRecord::Unsent { raw, written, .. } => wire.extend_from_slice(&raw[..*written]),
            _ => unreachable!(),
        }
    }
    deaf.set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut got = Vec::new();
    deaf.read_to_end(&mut got).expect("the rest of the link");
    assert_eq!(got.len(), wire.len());
    assert!(got == wire, "the bytes read differ from the records'");
}

/// A channel listening, its port, and the peer a raw socket became.
fn listening_with_a_peer(spec: ChannelSpec, tap: bool) -> (Channel, std::net::TcpStream, PeerId) {
    let (ch, port) = listen(spec, tap);
    let raw = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let peer = loop {
        if let Some(peer) = ch.poll().into_iter().find_map(|e| match e {
            ChannelEvent::Connected { peer, .. } => Some(peer),
            _ => None,
        }) {
            break peer;
        }
        assert!(Instant::now() < deadline, "no connection");
        std::thread::sleep(Duration::from_millis(5));
    };
    (ch, raw, peer)
}

#[test]
fn a_prompt_answer_comes_after_its_question() {
    // A peer that answers each frame the moment it has read it whole, nothing parsed on the way,
    // the owner sending one frame at a time: each answer's Received after its question's Sent
    // (C-076 round 1: a Sent held past the next tick's reads passed the slower peer's test).
    let (ch, mut raw, peer) = listening_with_a_peer(spec(0, ""), true);
    let connect_len = layout().encode(&Frame::default(), Some(0)).unwrap().len();
    let frame_len = layout()
        .encode(&payload(1, &[0, 0, 0]), Some(1))
        .unwrap()
        .len();
    let answers: Vec<Vec<u8>> = (0..50u8).map(|i| raw_frame(i + 1, &[i, i, i])).collect();
    raw.set_nodelay(true).unwrap();
    raw.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut first = vec![0u8; connect_len];
    raw.read_exact(&mut first).unwrap();
    let answering = std::thread::spawn(move || {
        let mut question = vec![0u8; frame_len];
        for answer in &answers {
            raw.read_exact(&mut question).unwrap();
            raw.write_all(answer).unwrap();
        }
        raw
    });
    let mut wire = Vec::new();
    let mut answered = 0;
    for i in 0..50u8 {
        ch.send(peer, payload(1, &[i, i, i]));
        let deadline = Instant::now() + Duration::from_secs(10);
        while answered <= usize::from(i) {
            assert!(Instant::now() < deadline, "no answer to {i}");
            answered += ch
                .poll()
                .iter()
                .filter(|e| matches!(e, ChannelEvent::Received { .. }))
                .count();
            wire.extend(ch.poll_wire());
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let _raw = answering.join().expect("the answering peer");
    let deadline = Instant::now() + Duration::from_secs(10);
    while wire
        .iter()
        .filter(|r| matches!(r, WireRecord::Sent { .. }))
        .count()
        < 51
    {
        assert!(Instant::now() < deadline);
        wire.extend(ch.poll_wire());
        std::thread::sleep(Duration::from_millis(5));
    }
    let place = |sent: bool, body: &[u8]| -> usize {
        wire.iter()
            .position(|r| match r {
                WireRecord::Sent { raw, .. } if sent => read(raw).1 == body,
                WireRecord::Received { raw, .. } if !sent => read(raw).1 == body,
                _ => false,
            })
            .unwrap_or_else(|| panic!("no record of {body:?}"))
    };
    let misordered: Vec<u8> = (0..50u8)
        .filter(|i| place(false, &[*i; 3]) < place(true, &[*i; 3]))
        .collect();
    assert!(
        misordered.is_empty(),
        "answers before their questions: {misordered:?}"
    );
}

#[test]
fn a_sent_frame_is_stamped_when_the_socket_took_its_last_byte() {
    // More than the kernel's buffers take, for a peer that reads nothing for 400 ms and then
    // everything: the last frame went after the peer began to read, and is stamped so (C-076
    // round 1: a frame stamped when it was queued passed).
    let (ch, mut raw, peer) = listening_with_a_peer(spec(0, ""), true);
    let n = 3000;
    for _ in 0..n {
        ch.send(peer, payload(1, &[b'q'; 4000]));
    }
    std::thread::sleep(Duration::from_millis(400));
    let reading_from = now_us();
    raw.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let mut chunk = vec![0u8; 65536];
    let mut wire = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while wire
        .iter()
        .filter(|r| matches!(r, WireRecord::Sent { .. }))
        .count()
        < n + 1
    {
        assert!(Instant::now() < deadline, "{:?}", ch.status());
        let _ = raw.read(&mut chunk);
        wire.extend(ch.poll_wire());
    }
    let last = wire
        .iter()
        .rev()
        .find_map(|r| match r {
            WireRecord::Sent { at_us, .. } => Some(*at_us),
            _ => None,
        })
        .unwrap();
    assert!(
        last >= reading_from,
        "the last frame went after {reading_from} but is stamped {last}"
    );
}

#[test]
fn an_unsent_record_is_stamped_at_the_stop_not_at_its_queueing() {
    // More frames than any kernel takes for a deaf peer, the queue left to settle (the link's
    // `sent` still for 100 ms, well within the 2 s write timeout), then the stop: each Unsent time
    // within the finish's own clock (C-076 rounds 1 and 2: a time of 0, and a time of the
    // frame's queueing, passed the test that stopped while the sends were still being handled).
    let (ch, _deaf, peer) = listening_with_a_peer(spec(0, ""), true);
    for _ in 0..3000 {
        ch.send(peer, payload(5, &[7u8; 4000]));
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut last = (ch.status().sent, Instant::now());
    while last.1.elapsed() < Duration::from_millis(100) {
        assert!(
            Instant::now() < deadline,
            "the queue never settled: {:?}",
            ch.status()
        );
        std::thread::sleep(Duration::from_millis(5));
        let sent = ch.status().sent;
        if sent != last.0 {
            last = (sent, Instant::now());
        }
    }
    let before = now_us();
    let records = ch.finish();
    let after = now_us();
    let times: Vec<i64> = records
        .iter()
        .filter_map(|r| match r {
            WireRecord::Unsent { at_us, .. } => Some(*at_us),
            _ => None,
        })
        .collect();
    assert!(!times.is_empty(), "nothing left queued at the stop");
    assert!(
        times.iter().all(|t| *t >= before && *t <= after),
        "{:?} not within {before}..{after}",
        &times[..3.min(times.len())]
    );
}

#[test]
fn an_untapped_channel_holds_no_queue() {
    // Past WIRE_KEPT frames, a channel that did not ask has dropped nothing, because it kept
    // nothing (C-076 round 1: records built and kept for every channel, only their poll gated,
    // passed).
    let (ch, mut raw, peer) = listening_with_a_peer(spec(0, ""), false);
    raw.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let n = WIRE_KEPT + 100;
    for i in 0..n {
        ch.send(peer, payload(1, &(i as u32).to_le_bytes()));
    }
    let mut chunk = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(30);
    while ch.status().sent < n as u64 + 1 {
        assert!(Instant::now() < deadline, "{:?}", ch.status());
        let _ = raw.read(&mut chunk);
    }
    assert!(ch.poll_wire().is_empty());
    assert_eq!(
        ch.status().wire_dropped,
        0,
        "an untapped channel held records"
    );
}

/// The owner writes every 60 ms for 1.2 s to a silent peer, on a channel that probes after 300 ms
/// idle both ways: the keep-alives the channel counts and the peer reads.
fn steady(tap: bool) -> (u64, usize) {
    let (ch, mut raw, peer) = listening_with_a_peer(spec(300, ""), tap);
    raw.set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let mut got = Vec::new();
    let mut chunk = [0u8; 4096];
    for i in 0..20u8 {
        ch.send(peer, payload(1, &[i; 3]));
        let until = Instant::now() + Duration::from_millis(60);
        while Instant::now() < until {
            if let Ok(k) = raw.read(&mut chunk) {
                got.extend_from_slice(&chunk[..k]);
            }
        }
    }
    let keepalives = split(&got).iter().filter(|f| read(f).1.is_empty()).count();
    (ch.status().keepalives_sent, keepalives)
}

/// A deaf peer dropped by a 300 ms write timeout: why, and the counters after.
fn deaf_dropped(tap: bool) -> (String, u64, u64) {
    let (ch, _deaf, peer) =
        listening_with_a_peer(spec(0, "\n[link]\nwrite_timeout_ms = 300\n"), tap);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        ch.send(peer, payload(23, &[b'x'; 4000]));
        std::thread::sleep(Duration::from_millis(2));
        if let Some(why) = ch.poll().into_iter().find_map(|e| match e {
            ChannelEvent::Disconnected { why, .. } => Some(why),
            _ => None,
        }) {
            let s = ch.status();
            return (why, s.dropped_peers, s.peers as u64);
        }
        assert!(Instant::now() < deadline, "the deaf peer was never dropped");
    }
}

#[test]
fn a_busy_link_and_a_dropped_peer_go_alike_with_the_tap_and_without() {
    // The link's own probing and its drop, with the tap and without it (C-076 round 1: the write's
    // time moved under the tap's guard made an untapped channel probe a peer it was busy writing
    // to, and passed the single exchange the comparison ran).
    let (plain, tapped) = (steady(false), steady(true));
    assert_eq!(
        plain, tapped,
        "keep-alives counted and read: without the tap {plain:?}, with it {tapped:?}"
    );
    let (plain, tapped) = (deaf_dropped(false), deaf_dropped(true));
    assert_eq!(plain, tapped);
    assert_eq!(
        plain,
        (
            "write timed out — the peer is not reading".to_string(),
            1,
            0
        )
    );
}

#[test]
fn an_owners_keepalive_to_every_peer_is_not_the_links() {
    // C-076 round 1: an owner's keep-alive sent to every peer marked as the link's own passed.
    let (ch, mut raw, _peer) = listening_with_a_peer(spec(0, ""), true);
    raw.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    ch.send_all(Frame::default());
    let mut seen = Seen::new();
    seen.until(&ch, "two sent records", |s| s.sent().len() == 2);
    let flags: Vec<bool> = seen.sent().iter().map(|(_, _, by_link)| *by_link).collect();
    assert_eq!(
        flags,
        vec![true, false],
        "the connect keep-alive the link's, the owner's not"
    );
}

#[test]
fn every_record_past_the_bound_is_counted_whatever_its_kind() {
    // With the tap full, the sent, received and unsent records past it are counted, each once:
    // the kept and the dropped together are every record made (C-076 round 1: an unsent or a
    // received record past the bound lost uncounted passed).
    let (ch, port) = listen(spec(0, ""), true);
    let status = ch.status.clone();
    let mut reader = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let a = loop {
        if let Some(p) = ch.poll().into_iter().find_map(|e| match e {
            ChannelEvent::Connected { peer, .. } => Some(peer),
            _ => None,
        }) {
            break p;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    let _deaf = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let b = loop {
        if let Some(p) = ch.poll().into_iter().find_map(|e| match e {
            ChannelEvent::Connected { peer, .. } => Some(peer),
            _ => None,
        }) {
            break p;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    // The reader takes WIRE_KEPT frames: the tap is full past the two connect keep-alives.
    reader
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    for i in 0..WIRE_KEPT {
        ch.send(a, payload(1, &(i as u32).to_le_bytes()));
    }
    let mut chunk = vec![0u8; 65536];
    while status.lock().unwrap().sent < WIRE_KEPT as u64 + 2 {
        assert!(
            Instant::now() < deadline + Duration::from_secs(30),
            "{:?}",
            ch.status()
        );
        let _ = reader.read(&mut chunk);
    }
    // Then the reader writes 100 frames, and the deaf peer is sent 2000 it cannot all take.
    for i in 0..100u8 {
        reader.write_all(&raw_frame(i + 1, &[i])).unwrap();
    }
    for _ in 0..2000 {
        ch.send(b, payload(5, &[9u8; 4000]));
    }
    while status.lock().unwrap().received < 100 {
        assert!(
            Instant::now() < deadline + Duration::from_secs(60),
            "{:?}",
            ch.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // Some of the deaf peer's frames still queued, so the stop has Unsent records to count.
    assert!(
        status.lock().unwrap().sent < (WIRE_KEPT + 2 + 2000) as u64,
        "nothing left queued for the deaf peer"
    );
    let kept = ch.finish();
    let dropped = status.lock().unwrap().wire_dropped;
    assert_eq!(kept.len(), WIRE_KEPT);
    // Every record made: two connect keep-alives, the reader's frames, its 100, and the deaf
    // peer's 2000, each sent or left unsent once.
    assert_eq!(
        kept.len() as u64 + dropped,
        2 + WIRE_KEPT as u64 + 100 + 2000
    );
}

/// A record's time.
fn at(r: &WireRecord) -> i64 {
    match r {
        WireRecord::Sent { at_us, .. }
        | WireRecord::Received { at_us, .. }
        | WireRecord::Unsent { at_us, .. } => *at_us,
        _ => unreachable!("a record of another kind"),
    }
}

#[test]
fn an_answer_to_a_frame_that_went_late_comes_after_it() {
    // Frames the socket took only once a full buffer drained, in a tick's write pass, each answered
    // the moment the peer has read it whole: every answer after its question (C-076 round 2: such
    // a frame's record held past the next tick's reads passed, the order tests' frames all taken
    // at once).
    let (ch, mut raw, peer) = listening_with_a_peer(spec(0, ""), true);
    raw.set_nodelay(true).unwrap();
    raw.set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let n = 3000u32;
    for i in 0..n {
        let mut body = vec![0u8; 4000];
        body[..4].copy_from_slice(&i.to_le_bytes());
        ch.send(peer, payload(1, &body));
    }
    std::thread::sleep(Duration::from_millis(300));
    let mut got: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 65536];
    let mut wire = Vec::new();
    let mut answered = 0usize;
    let mut connect_seen = false;
    let deadline = Instant::now() + Duration::from_secs(30);
    while answered < n as usize {
        assert!(
            Instant::now() < deadline,
            "answered {answered}: {:?}",
            ch.status()
        );
        if let Ok(k) = raw.read(&mut chunk) {
            got.extend_from_slice(&chunk[..k]);
        }
        loop {
            match layout().decode(&got) {
                Ok((f, used)) => {
                    got.drain(..used);
                    if !connect_seen {
                        connect_seen = true;
                        continue;
                    }
                    raw.write_all(&raw_frame(
                        (answered % 255) as u8 + 1,
                        &f.segments[0].body[..4],
                    ))
                    .unwrap();
                    answered += 1;
                }
                Err(DecodeError::NeedMore) => break,
                Err(e) => panic!("{e:?}"),
            }
        }
        wire.extend(ch.poll_wire());
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while wire
        .iter()
        .filter(|r| matches!(r, WireRecord::Received { .. }))
        .count()
        < n as usize
    {
        assert!(Instant::now() < deadline, "{:?}", ch.status());
        wire.extend(ch.poll_wire());
        std::thread::sleep(Duration::from_millis(5));
    }
    let index = |raw: &[u8]| u32::from_le_bytes(read(raw).1[..4].try_into().unwrap()) as usize;
    let mut sent_at = vec![usize::MAX; n as usize];
    let mut received_at = vec![usize::MAX; n as usize];
    for (k, r) in wire.iter().enumerate() {
        match r {
            WireRecord::Sent {
                raw,
                by_link: false,
                ..
            } => sent_at[index(raw)] = k,
            WireRecord::Received { raw, .. } => received_at[index(raw)] = k,
            _ => {}
        }
    }
    assert!(
        sent_at.iter().all(|k| *k != usize::MAX),
        "a question with no Sent record"
    );
    let misordered: Vec<usize> = (0..n as usize)
        .filter(|i| received_at[*i] < sent_at[*i])
        .collect();
    assert!(
        misordered.is_empty(),
        "{} answers before their questions, first {:?}",
        misordered.len(),
        &misordered[..misordered.len().min(5)]
    );
}

#[test]
fn the_times_stay_in_order_across_a_stall() {
    // A frame the peer writes in the middle of a stall: the tap's times never go back in its
    // order, the frame that straddled the stall timed by its last byte (C-076 round 2: a frame
    // timed by its first byte passed).
    let (ch, mut raw, peer) = listening_with_a_peer(spec(0, ""), true);
    raw.set_nodelay(true).unwrap();
    raw.set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let n = 3000;
    for _ in 0..n {
        ch.send(peer, payload(1, &[b'q'; 4000]));
    }
    std::thread::sleep(Duration::from_millis(200));
    raw.write_all(&raw_frame(1, b"mid-stall")).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let mut chunk = vec![0u8; 65536];
    let mut wire = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    while wire
        .iter()
        .filter(|r| matches!(r, WireRecord::Sent { .. }))
        .count()
        < n + 1
    {
        assert!(Instant::now() < deadline, "{:?}", ch.status());
        let _ = raw.read(&mut chunk);
        wire.extend(ch.poll_wire());
    }
    assert!(
        wire.iter()
            .any(|r| matches!(r, WireRecord::Received { .. })),
        "the mid-stall frame"
    );
    let times: Vec<i64> = wire.iter().map(at).collect();
    let back: Vec<(i64, i64)> = (1..times.len())
        .filter(|k| times[*k] < times[k - 1])
        .map(|k| (times[k - 1], times[k]))
        .collect();
    assert!(back.is_empty(), "times going back: {back:?}");
}

#[test]
fn discarded_bytes_are_no_record() {
    // Bytes the link discards to regain framing are no frame and no record: noise then a frame is
    // one Received record, the frame, and a resync (C-076 round 2: the skipped bytes recorded as a
    // Received passed).
    let (ch, mut raw, _peer) = listening_with_a_peer(spec(0, ""), true);
    let frame = raw_frame(1, b"after the noise");
    raw.write_all(&[0x00u8; 100]).unwrap();
    raw.write_all(&frame).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while ch.status().received < 1 {
        assert!(Instant::now() < deadline, "{:?}", ch.status());
        std::thread::sleep(Duration::from_millis(5));
    }
    let received: Vec<Vec<u8>> = ch
        .poll_wire()
        .into_iter()
        .filter_map(|r| match r {
            WireRecord::Received { raw, .. } => Some(raw),
            _ => None,
        })
        .collect();
    assert!(ch.status().resyncs >= 1);
    assert_eq!(received, vec![frame]);
}

#[test]
fn a_peer_dropped_for_its_outbox_lists_its_queue() {
    // A deaf peer dropped because its outbox passed its bound, the write timeout long: its queue is
    // Unsent, every frame recorded once at most (C-076 round 2: a drop from a send command left no
    // Unsent and passed, only the write timeout's drop tested).
    let (ch, _deaf, peer) = listening_with_a_peer(
        spec(
            0,
            "\n[link]\nwrite_timeout_ms = 20000\noutbox_limit_bytes = 1048576\n",
        ),
        true,
    );
    let mut sends = 0usize;
    let mut why = None;
    let mut wire = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    while why.is_none() {
        assert!(
            Instant::now() < deadline,
            "never dropped: {:?}",
            ch.status()
        );
        ch.send(
            peer,
            payload(23, &(sends as u32).to_le_bytes().repeat(1000)),
        );
        sends += 1;
        std::thread::sleep(Duration::from_millis(1));
        why = ch.poll().into_iter().find_map(|e| match e {
            ChannelEvent::Disconnected { why, .. } => Some(why),
            _ => None,
        });
        wire.extend(ch.poll_wire());
    }
    let why = why.unwrap();
    assert!(why.contains("is not reading"), "{why}");
    std::thread::sleep(Duration::from_millis(100));
    wire.extend(ch.poll_wire());
    let unsent = wire
        .iter()
        .filter(|r| matches!(r, WireRecord::Unsent { .. }))
        .count();
    let owners: Vec<u32> = wire
        .iter()
        .filter_map(|r| match r {
            WireRecord::Sent {
                raw,
                by_link: false,
                ..
            }
            | WireRecord::Unsent { raw, .. } => {
                Some(u32::from_le_bytes(read(raw).1[..4].try_into().unwrap()))
            }
            _ => None,
        })
        .collect();
    assert!(
        unsent > 0,
        "no Unsent record for a peer dropped for its outbox"
    );
    // The owner's frames before the drop, each once and in order; the sends after it went to a
    // peer already gone, and none is recorded.
    assert_eq!(owners, (0..owners.len() as u32).collect::<Vec<_>>());
    assert!(owners.len() <= sends);
}
