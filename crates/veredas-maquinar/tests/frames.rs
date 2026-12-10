//! The bench's frames for a program (contract C-120; `docs/maquinar-plan.md`, "The bench's frames
//! for a program"): with `--frames <host:port>` the executable dials the program, opens the
//! connection with the starter's token and writes every Modbus/TCP frame there, one JSON line a
//! frame, numbered, an answer naming its request, dropped and counted when the queue is full,
//! never holding the part.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use veredas_maquinar::frames::{self, Direction, FORMAT, Fields, ModbusFields, STREAM, TOKEN, VERSION};

const EXE: &str = env!("CARGO_BIN_EXE_veredas-maquinar");

fn doc(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("veredas-frames-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A bench of one Modbus server on a port the system chooses.
fn bench(dir: &Path) -> PathBuf {
    let path = dir.join("bench.toml");
    std::fs::write(
        &path,
        "format = \"veredas-bench\"\nversion = 1\n\n[[modbus]]\nname = \"drive\"\nport = 0\npoints = [ { name = \"speed\", table = \"holding-register\", address = 10, value = \"42\" } ]\n",
    )
    .unwrap();
    path
}

fn mf(transaction: u16, function: u8) -> ModbusFields {
    ModbusFields { transaction, protocol: 0, unit: 1, function, ..Default::default() }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

/// An ADU: the header (transaction, protocol 0, length, unit 1) before `pdu`.
fn adu(transaction: u16, pdu: &[u8]) -> Vec<u8> {
    let mut out = transaction.to_be_bytes().to_vec();
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&(pdu.len() as u16 + 1).to_be_bytes());
    out.push(1);
    out.extend_from_slice(pdu);
    out
}

#[test]
fn the_plan_s_example_is_the_lines_the_code_writes() {
    let plan = doc("maquinar-plan.md");
    let section = plan.split("\n## The bench's frames for a program (C-120)\n").nth(1).expect("the section").split("\n## ").next().unwrap();
    let blocks: Vec<&str> = section.split("```json\n").skip(1).map(|b| &b[..b.find("```").unwrap()]).collect();
    assert_eq!(blocks.len(), 1, "the section's one JSON block");
    let peer = "127.0.0.1:50123";
    let request = unhex("0001000000060103000a0002");
    let answer = unhex("000100000007010304002a0000");
    let lines = [
        frames::opening(Some("e1d4c0a7")),
        frames::line(1, None, 0, "2026-12-10T14:42:01.123456Z", "drive", "modbus", Direction::In, peer, &request, frames::modbus_fields(Direction::In, &request).map(Fields::Modbus).as_ref()),
        frames::line(2, Some(1), 0, "2026-12-10T14:42:01.123610Z", "drive", "modbus", Direction::Out, peer, &answer, frames::modbus_fields(Direction::Out, &answer).map(Fields::Modbus).as_ref()),
        frames::closing(2, 0),
    ];
    assert_eq!(blocks[0], format!("{}\n{}\n{}\n{}\n", lines[0], lines[1], lines[2], lines[3]));
    assert_eq!((FORMAT, STREAM, VERSION, TOKEN, frames::QUEUE), ("veredas-bench-frame", "veredas-bench-frames", 1, "VEREDAS_BENCH_FRAMES_TOKEN", 4096));
    assert_eq!(frames::opening(None), r#"{"format":"veredas-bench-frames","version":1,"line":"opening","token":null}"#);
    assert_eq!(frames::opening(Some("a\"b\n")), r#"{"format":"veredas-bench-frames","version":1,"line":"opening","token":"a\"b\n"}"#);
    assert_eq!(frames::closing(100000, 87205), r#"{"format":"veredas-bench-frames","version":1,"line":"closing","offered":100000,"dropped":87205}"#);
}

#[test]
fn every_function_s_fields_are_read_as_stated() {
    use Direction::{In, Out};
    let w = |v: &[u16]| Some(v.to_vec());
    let cases: Vec<(Direction, Vec<u8>, ModbusFields)> = vec![
        // The reads, asked and answered.
        (In, adu(1, &[1, 0, 5, 0, 10]), ModbusFields { address: Some(5), quantity: Some(10), ..mf(1, 1) }),
        (In, adu(2, &[2, 0, 0, 0, 3]), ModbusFields { address: Some(0), quantity: Some(3), ..mf(2, 2) }),
        (In, adu(3, &[3, 0, 10, 0, 2]), ModbusFields { address: Some(10), quantity: Some(2), ..mf(3, 3) }),
        (In, adu(4, &[4, 0xff, 0xff, 0, 1]), ModbusFields { address: Some(65535), quantity: Some(1), ..mf(4, 4) }),
        (Out, adu(1, &[1, 2, 0b1010_0101, 0b0000_0011]), ModbusFields { values: w(&[1, 0, 1, 0, 0, 1, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0]), ..mf(1, 1) }),
        (Out, adu(2, &[2, 1, 0b0000_0100]), ModbusFields { values: w(&[0, 0, 1, 0, 0, 0, 0, 0]), ..mf(2, 2) }),
        (Out, adu(3, &[3, 4, 0, 42, 1, 0]), ModbusFields { values: w(&[42, 256]), ..mf(3, 3) }),
        (Out, adu(4, &[4, 2, 0xab, 0xcd]), ModbusFields { values: w(&[0xabcd]), ..mf(4, 4) }),
        // The single writes, asked and echoed.
        (In, adu(5, &[5, 0, 7, 0xff, 0]), ModbusFields { address: Some(7), value: Some(65280), ..mf(5, 5) }),
        (Out, adu(5, &[5, 0, 7, 0xff, 0]), ModbusFields { address: Some(7), value: Some(65280), ..mf(5, 5) }),
        (In, adu(6, &[6, 0, 1, 0x12, 0x34]), ModbusFields { address: Some(1), value: Some(0x1234), ..mf(6, 6) }),
        (Out, adu(6, &[6, 0, 1, 0x12, 0x34]), ModbusFields { address: Some(1), value: Some(0x1234), ..mf(6, 6) }),
        // The multiple writes: as many bits as the quantity, each word.
        (In, adu(15, &[15, 0, 3, 0, 10, 2, 0b1100_1101, 0b0000_0010]), ModbusFields { address: Some(3), quantity: Some(10), values: w(&[1, 0, 1, 1, 0, 0, 1, 1, 0, 1]), ..mf(15, 15) }),
        (Out, adu(15, &[15, 0, 3, 0, 10]), ModbusFields { address: Some(3), quantity: Some(10), ..mf(15, 15) }),
        (In, adu(16, &[16, 0, 2, 0, 2, 4, 0, 1, 0, 2]), ModbusFields { address: Some(2), quantity: Some(2), values: w(&[1, 2]), ..mf(16, 16) }),
        (Out, adu(16, &[16, 0, 2, 0, 2]), ModbusFields { address: Some(2), quantity: Some(2), ..mf(16, 16) }),
        // The mask write, asked and echoed; the read and write, asked and answered.
        (In, adu(22, &[22, 0, 4, 0, 0xf2, 0, 0x25]), ModbusFields { address: Some(4), and_mask: Some(0xf2), or_mask: Some(0x25), ..mf(22, 22) }),
        (Out, adu(22, &[22, 0, 4, 0, 0xf2, 0, 0x25]), ModbusFields { address: Some(4), and_mask: Some(0xf2), or_mask: Some(0x25), ..mf(22, 22) }),
        (
            In,
            adu(23, &[23, 0, 3, 0, 2, 0, 14, 0, 1, 2, 0, 0xff]),
            ModbusFields { read_address: Some(3), read_quantity: Some(2), write_address: Some(14), write_quantity: Some(1), values: w(&[255]), ..mf(23, 23) },
        ),
        (Out, adu(23, &[23, 4, 0, 9, 0, 8]), ModbusFields { values: w(&[9, 8]), ..mf(23, 23) }),
        // An exception; a function the bench does not answer; requests too short for theirs.
        (Out, adu(9, &[0x83, 2]), ModbusFields { exception: Some(2), ..mf(9, 0x83) }),
        (In, adu(10, &[0x2b, 0x0e, 1, 0]), mf(10, 0x2b)),
        (In, adu(11, &[3, 0, 1]), mf(11, 3)),
        (In, adu(12, &[16, 0, 0, 0, 3, 6, 0, 1]), mf(12, 16)),
        (Out, adu(13, &[3, 4, 0, 1]), mf(13, 3)),
    ];
    for (direction, bytes, expected) in cases {
        assert_eq!(frames::modbus_fields(direction, &bytes), Some(expected), "{direction:?} {}", hex(&bytes));
    }
    // The byte count is not read: 15, 16 and 23 take their values by the quantity alone (C-120's
    // first round: 15 read through it and fell back to the four keys).
    for (bytes, expected) in [
        (adu(20, &[15, 0, 3, 0, 10, 1, 0b1100_1101, 0b0000_0010]), ModbusFields { address: Some(3), quantity: Some(10), values: w(&[1, 0, 1, 1, 0, 0, 1, 1, 0, 1]), ..mf(20, 15) }),
        (adu(21, &[15, 0, 3, 0, 10, 9, 0b1100_1101, 0b0000_0010]), ModbusFields { address: Some(3), quantity: Some(10), values: w(&[1, 0, 1, 1, 0, 0, 1, 1, 0, 1]), ..mf(21, 15) }),
        (adu(22, &[16, 0, 2, 0, 2, 9, 0, 1, 0, 2]), ModbusFields { address: Some(2), quantity: Some(2), values: w(&[1, 2]), ..mf(22, 16) }),
        (adu(23, &[23, 0, 3, 0, 2, 0, 14, 0, 1, 0, 0, 0xff]), ModbusFields { read_address: Some(3), read_quantity: Some(2), write_address: Some(14), write_quantity: Some(1), values: w(&[255]), ..mf(23, 23) }),
        (adu(24, &[15, 0, 3, 0, 10, 2, 0b1100_1101]), mf(24, 15)),
    ] {
        assert_eq!(frames::modbus_fields(Direction::In, &bytes), Some(expected), "{}", hex(&bytes));
    }
    // A protocol identifier that is not 0, read as it is.
    let mut odd = adu(14, &[3, 0, 0, 0, 1]);
    odd[2..4].copy_from_slice(&7u16.to_be_bytes());
    assert_eq!(frames::modbus_fields(Direction::In, &odd), Some(ModbusFields { protocol: 7, address: Some(0), quantity: Some(1), ..mf(14, 3) }));
    // Shorter than a header and a function code: none.
    assert_eq!(frames::modbus_fields(Direction::In, &[0, 1, 0, 0, 0, 9, 1]), None);
    // The keys in their order, a key the function does not have left out.
    let text = frames::line(3, None, 0, "t", "p", "modbus", Direction::In, "a", &[], Some(&Fields::Modbus(ModbusFields { read_address: Some(3), read_quantity: Some(2), write_address: Some(14), write_quantity: Some(1), values: w(&[255]), ..mf(23, 23) })));
    assert!(text.ends_with(r#""fields":{"transaction":23,"protocol":0,"unit":1,"function":23,"read_address":3,"read_quantity":2,"write_address":14,"write_quantity":1,"values":[255]}}"#), "{text}");
    let none = frames::line(4, Some(2), 2, "t", "p\u{2028}", "modbus", Direction::In, "a", &[0xab], None);
    assert_eq!(none, r#"{"format":"veredas-bench-frame","version":1,"seq":4,"answers":2,"dropped":2,"at":"t","part":"p\u2028","kind":"modbus","direction":"in","peer":"a","bytes":"ab","fields":null}"#);
}

/// The program's side: a listener the bench dials, and the executable on a bench file.
struct Run {
    child: Child,
    /// The program's end of the frames' connection, `None` once the test has closed it.
    frames: Option<BufReader<TcpStream>>,
    status: BufReader<std::process::ChildStdout>,
}

impl Run {
    /// The executable with `--frames` to a listener of the test's own, the token given or not; the
    /// connection taken and its opening line read.
    fn start(dir: &Path, token: Option<&str>) -> (Run, TcpListener, Value) {
        Run::start_with(dir, token, TcpListener::bind("127.0.0.1:0").unwrap())
    }

    fn start_with(dir: &Path, token: Option<&str>, program: TcpListener) -> (Run, TcpListener, Value) {
        let at = program.local_addr().unwrap().to_string();
        let mut command = Command::new(EXE);
        command.args(["bench.toml", "--ready", "json", "--frames", &at]).env_remove(TOKEN);
        if let Some(token) = token {
            command.env(TOKEN, token);
        }
        let mut child = command
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        program.set_nonblocking(false).unwrap();
        let (stream, _) = accept_within(&program, Duration::from_secs(20));
        let status = BufReader::new(child.stdout.take().unwrap());
        let mut run = Run { child, frames: Some(BufReader::new(stream)), status };
        let opening = run.frame();
        (run, program, opening)
    }

    /// The Modbus server's address, from the first status line.
    fn modbus_at(&mut self) -> SocketAddr {
        let mut line = String::new();
        self.status.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        v["parts"][0]["address"].as_str().unwrap().parse().unwrap()
    }

    fn frame(&mut self) -> Value {
        let mut line = String::new();
        let n = self.frames.as_mut().unwrap().read_line(&mut line).unwrap();
        assert!(n > 0, "the frames ended");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn accept_within(listener: &TcpListener, within: Duration) -> (TcpStream, SocketAddr) {
    listener.set_nonblocking(true).unwrap();
    let started = Instant::now();
    loop {
        match listener.accept() {
            Ok((s, a)) => {
                s.set_nonblocking(false).unwrap();
                s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
                return (s, a);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(started.elapsed() < within, "the bench did not dial within {within:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("{e}"),
        }
    }
}

/// A frame line's own keys, without its `at`, as the test expects them.
fn expected(seq: u64, answers: Option<u64>, direction: &str, peer: &SocketAddr, bytes: &[u8], fields: Value) -> Value {
    serde_json::json!({
        "format": "veredas-bench-frame", "version": 1, "seq": seq, "answers": answers, "dropped": 0, "part": "drive", "kind": "modbus",
        "direction": direction, "peer": peer.to_string(), "bytes": hex(bytes), "fields": fields,
    })
}

#[test]
fn every_modbus_frame_goes_to_the_program_with_its_bytes_and_fields() {
    let dir = scratch("live");
    bench(&dir);
    let (mut run, _program, opening) = Run::start(&dir, Some("e1d4c0a7"));
    assert_eq!(opening, serde_json::json!({"format": "veredas-bench-frames", "version": 1, "line": "opening", "token": "e1d4c0a7"}));
    let at = run.modbus_at();
    let mut client = TcpStream::connect(at).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let me = client.local_addr().unwrap();
    let read = adu(1, &[3, 0, 10, 0, 1]);
    let write = adu(2, &[6, 0, 10, 0, 7]);
    let unknown = adu(3, &[0x2b, 0x0e, 1, 0]);
    let mut answers = Vec::new();
    let before = chrono::Utc::now();
    for request in [&read, &write, &unknown] {
        client.write_all(request).unwrap();
        let mut header = [0u8; 7];
        client.read_exact(&mut header).unwrap();
        let mut pdu = vec![0u8; usize::from(u16::from_be_bytes([header[4], header[5]])) - 1];
        client.read_exact(&mut pdu).unwrap();
        answers.push([header.to_vec(), pdu].concat());
    }
    assert_eq!(answers, [adu(1, &[3, 2, 0, 42]), adu(2, &[6, 0, 10, 0, 7]), adu(3, &[0xab, 1])]);
    let after = chrono::Utc::now();
    let wanted = [
        expected(1, None, "in", &me, &read, serde_json::json!({"transaction": 1, "protocol": 0, "unit": 1, "function": 3, "address": 10, "quantity": 1})),
        expected(2, Some(1), "out", &me, &answers[0], serde_json::json!({"transaction": 1, "protocol": 0, "unit": 1, "function": 3, "values": [42]})),
        expected(3, None, "in", &me, &write, serde_json::json!({"transaction": 2, "protocol": 0, "unit": 1, "function": 6, "address": 10, "value": 7})),
        expected(4, Some(3), "out", &me, &answers[1], serde_json::json!({"transaction": 2, "protocol": 0, "unit": 1, "function": 6, "address": 10, "value": 7})),
        expected(5, None, "in", &me, &unknown, serde_json::json!({"transaction": 3, "protocol": 0, "unit": 1, "function": 0x2b})),
        expected(6, Some(5), "out", &me, &answers[2], serde_json::json!({"transaction": 3, "protocol": 0, "unit": 1, "function": 0xab, "exception": 1})),
    ];
    let mut last_at = String::new();
    for want in wanted {
        let mut got = run.frame();
        let at = got.as_object_mut().unwrap().remove("at").unwrap().as_str().unwrap().to_string();
        assert!(chrono::DateTime::parse_from_rfc3339(&at).is_ok() && at.ends_with('Z') && at.len() == "2026-12-10T14:42:01.123456Z".len(), "{at}");
        // The bench's clock, read between the first request's write and the last answer's read
        // (C-120's first round: an hour off passed).
        let stamp = chrono::DateTime::parse_from_rfc3339(&at).unwrap().with_timezone(&chrono::Utc);
        assert!(stamp >= before - chrono::Duration::milliseconds(1) && stamp <= after + chrono::Duration::milliseconds(1), "{at} not between {before} and {after}");
        assert!(at >= last_at, "{at} before {last_at}");
        last_at = at;
        assert_eq!(got, want);
    }
    // A protocol identifier that is not 0: offered as read, unanswered.
    let mut odd = adu(4, &[3, 0, 10, 0, 1]);
    odd[2..4].copy_from_slice(&7u16.to_be_bytes());
    client.write_all(&odd).unwrap();
    let mut got = run.frame();
    got.as_object_mut().unwrap().remove("at");
    assert_eq!(got, expected(7, None, "in", &me, &odd, serde_json::json!({"transaction": 4, "protocol": 7, "unit": 1, "function": 3, "address": 10, "quantity": 1})));
    // A length no frame has: the seven bytes read, no fields; the server closes the connection.
    let bad = [0u8, 5, 0, 0, 0, 0, 1];
    client.write_all(&bad).unwrap();
    let mut got = run.frame();
    got.as_object_mut().unwrap().remove("at");
    assert_eq!(got, expected(8, None, "in", &me, &bad, Value::Null));
    let mut rest = Vec::new();
    assert_eq!(client.read_to_end(&mut rest).map(|_| rest.len()).unwrap_or(0), 0, "the connection closed, nothing answered");
    // The stop: the queue written, the closing line, then the end of the stream.
    drop(run.child.stdin.take());
    let mut tail = String::new();
    run.frames.as_mut().unwrap().read_to_string(&mut tail).unwrap();
    assert_eq!(tail, format!("{}\n", frames::closing(8, 0)), "the closing line after the last frame, nothing after it");
    let status = run.child.wait().unwrap();
    assert_eq!(status.code(), Some(0));
    // The token on the opening line alone: neither standard output nor standard error says it.
    let mut out = String::new();
    run.status.read_to_string(&mut out).unwrap();
    let mut err = String::new();
    run.child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    assert!(!out.contains("e1d4c0a7") && !err.contains("e1d4c0a7") && err.is_empty(), "stdout: {out:?}, stderr: {err:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_the_variable_the_token_is_null_and_an_empty_one_is_empty() {
    for (token, said) in [(None, Value::Null), (Some(""), Value::from(""))] {
        let dir = scratch(if token.is_none() { "notoken" } else { "emptytoken" });
        bench(&dir);
        let (run, _program, opening) = Run::start(&dir, token);
        assert_eq!(opening, serde_json::json!({"format": "veredas-bench-frames", "version": 1, "line": "opening", "token": said}));
        drop(run);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_reader_that_does_not_read_holds_no_answer_and_every_drop_is_counted() {
    let dir = scratch("flood");
    bench(&dir);
    // The program's receive buffer held small (a size set by hand is not grown by the system, which
    // here grows one to 32 MB), so what the bench writes and the program does not read stays in
    // the bench's own buffers and queue.
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    socket2::SockRef::from(&program).set_recv_buffer_size(4096).unwrap();
    let (mut run, _program, _) = Run::start_with(&dir, None, program);
    let at = run.modbus_at();
    // The program reads nothing while a client asks 50000 times, its requests pipelined (some 33 MB
    // of lines, past what the queue and the bench's socket buffer hold): every answer comes all the
    // same.
    const ASKED: u16 = 50000;
    let mut client = TcpStream::connect(at).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut writer = client.try_clone().unwrap();
    let sending = std::thread::spawn(move || {
        for t in 0..ASKED {
            writer.write_all(&adu(t, &[3, 0, 10, 0, 1])).unwrap();
        }
    });
    let mut answer = [0u8; 11];
    for t in 0..ASKED {
        client.read_exact(&mut answer).unwrap_or_else(|e| panic!("answer {t}: {e}"));
        assert_eq!(answer[..2], t.to_be_bytes(), "answers in order");
    }
    sending.join().unwrap();
    // Now the program reads: the lines in their numbers' order, each gap counted on the line after
    // it, every answer naming its request, numbered or dropped.
    drop(run.child.stdin.take());
    let mut seqs = Vec::new();
    let (mut dropped, mut last) = (0u64, 0u64);
    let closing = loop {
        let mut line = String::new();
        assert!(run.frames.as_mut().unwrap().read_line(&mut line).unwrap() > 0, "the stream ended without its closing line");
        let v: Value = serde_json::from_str(&line).unwrap();
        if v["format"] == STREAM {
            break v;
        }
        let seq = v["seq"].as_u64().unwrap();
        assert_eq!(seq - last - 1, v["dropped"].as_u64().unwrap(), "the drops before seq {seq}");
        dropped += v["dropped"].as_u64().unwrap();
        if v["direction"] == "out" {
            assert_eq!(v["answers"].as_u64().unwrap() % 2, 1, "an answer names its request: {line}");
            assert_eq!(v["answers"].as_u64().unwrap() + 1, seq, "the request just before it");
        }
        seqs.push(seq);
        last = seq;
    };
    let total = u64::from(ASKED) * 2;
    // The closing line: every frame offered, and those dropped after the last line.
    assert_eq!((closing["line"].as_str(), closing["offered"].as_u64()), (Some("closing"), Some(total)), "{closing}");
    let after = closing["dropped"].as_u64().unwrap();
    assert_eq!(after, total - last, "the drops after the last frame's line, counted at the close");
    assert!(dropped + after > 0, "a reader that read nothing for {total} frames saw some dropped");
    assert_eq!(seqs.len() as u64 + dropped + after, total, "every frame written or counted");
    let mut rest = String::new();
    run.frames.as_mut().unwrap().read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "", "nothing after the closing line");
    assert_eq!(run.child.wait().unwrap().code(), Some(0));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_dial_that_fails_starts_nothing() {
    let dir = scratch("nodial");
    bench(&dir);
    // A port nothing listens on: taken and let go.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let out = Command::new(EXE).args(["bench.toml", "--ready", "json", "--frames", &gone]).current_dir(&dir).stdin(Stdio::null()).output().unwrap();
    let refused = TcpStream::connect(&gone).unwrap_err().to_string();
    assert_eq!(
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned()),
        (Some(2), String::new(), format!("frames {gone}: {refused}\n"))
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_connection_lost_ends_the_frames_and_the_bench_runs_on() {
    let dir = scratch("lost");
    bench(&dir);
    let (mut run, _program, _) = Run::start(&dir, None);
    let at = run.modbus_at();
    // The program goes: its end closed, what it left unread reset.
    drop(run.frames.take());
    let Run { child, status, .. } = &mut run;
    // Frames offered after it: the write fails, the bench says so once and serves on.
    let mut client = TcpStream::connect(at).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let started = Instant::now();
    let mut answer = [0u8; 11];
    let mut asked = 0u16;
    let mut err = child.stderr.take().unwrap();
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = err.read_to_string(&mut text);
        text
    });
    while started.elapsed() < Duration::from_secs(3) {
        client.write_all(&adu(asked, &[3, 0, 10, 0, 1])).unwrap();
        client.read_exact(&mut answer).unwrap();
        asked += 1;
    }
    let mut line = String::new();
    status.read_line(&mut line).unwrap();
    assert!(line.contains("\"state\":\"running\""), "the bench runs on: {line}");
    drop(child.stdin.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    let said = said.join().unwrap();
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 1, "said once: {said:?}");
    assert!(lines[0].starts_with("frames: ") && lines[0].ends_with(": no more frames"), "{said:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_flag_s_other_arrangements_are_usage_errors() {
    let dir = scratch("usage");
    bench(&dir);
    let usage = "usage: veredas-maquinar <bench.toml> [--check | --ready json] [--frames <host:port>] | --version";
    for (args, reason) in [
        (vec!["bench.toml", "--frames"], "`--frames` takes an address, `<host:port>`"),
        (vec!["bench.toml", "--frames", "127.0.0.1:1", "--frames", "127.0.0.1:2"], "`--frames` given twice"),
        (vec!["bench.toml", "--check", "--frames", "127.0.0.1:1"], "`--check` and `--frames` together"),
        (vec!["--frames", "127.0.0.1:1", "--check", "bench.toml"], "`--check` and `--frames` together"),
        (vec!["bench.toml", "--frames=127.0.0.1:1"], "unknown option `--frames=127.0.0.1:1`"),
        // An option is no address (C-120's first round: `--frames --check` dialled "--check").
        (vec!["bench.toml", "--frames", "--check"], "`--frames` takes an address, `<host:port>`"),
        (vec!["bench.toml", "--frames", "--ready", "json"], "`--frames` takes an address, `<host:port>`"),
    ] {
        let out = Command::new(EXE).args(&args).current_dir(&dir).stdin(Stdio::null()).output().unwrap();
        assert_eq!(
            (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned()),
            (Some(1), String::new(), format!("{reason}\n{usage}\n")),
            "{args:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_status_reader_gone_still_closes_the_frames_stream() {
    // C-119's 74 with the frames' connection whole: its stream ends as at any stop (C-120's first
    // round: the closing line was skipped).
    let dir = scratch("gone74");
    bench(&dir);
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = program.local_addr().unwrap().to_string();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut child = Command::new(EXE).args(["bench.toml", "--ready", "json", "--frames", &at]).env_remove(TOKEN).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::from(writer)).stderr(Stdio::piped()).spawn().unwrap();
    let (stream, _) = accept_within(&program, Duration::from_secs(20));
    let mut text = String::new();
    BufReader::new(stream).read_to_string(&mut text).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((lines.len(), lines.last().copied()), (2, Some(frames::closing(0, 0).as_str())), "{text}");
    assert!(text.ends_with('\n'));
    assert_eq!(child.wait().unwrap().code(), Some(74));
    drop(child.stdin.take());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_part_that_cannot_start_after_the_dial_closes_the_stream() {
    let dir = scratch("nostart");
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(dir.join("bench.toml"), format!("format = \"veredas-bench\"\nversion = 1\n\n[[modbus]]\nname = \"drive\"\nport = {}\n", taken.local_addr().unwrap().port())).unwrap();
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = program.local_addr().unwrap().to_string();
    let child = Command::new(EXE).args(["bench.toml", "--frames", &at]).env_remove(TOKEN).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (stream, _) = accept_within(&program, Duration::from_secs(20));
    let mut text = String::new();
    BufReader::new(stream).read_to_string(&mut text).unwrap();
    assert_eq!(text, format!("{}\n{}\n", frames::opening(None), frames::closing(0, 0)));
    let out = child.wait_with_output().unwrap();
    assert_eq!((out.status.code(), out.stdout.is_empty()), (Some(2), true));
    assert!(String::from_utf8_lossy(&out.stderr).contains("drive"), "{}", String::from_utf8_lossy(&out.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_frames_go_without_the_status_lines_too() {
    // C-120's first round: no test ran `--frames` beside a person's lines.
    let dir = scratch("person");
    bench(&dir);
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = program.local_addr().unwrap().to_string();
    let mut child = Command::new(EXE).args(["bench.toml", "--frames", &at]).env_remove(TOKEN).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (stream, _) = accept_within(&program, Duration::from_secs(20));
    let mut frames_in = BufReader::new(stream);
    // The person's line for the server names its address.
    let mut person = BufReader::new(child.stdout.take().unwrap());
    let modbus_at: SocketAddr = loop {
        let mut line = String::new();
        assert!(person.read_line(&mut line).unwrap() > 0, "the person's lines ended");
        if let Some(rest) = line.strip_prefix("modbus drive: ") {
            break rest.split_whitespace().next().unwrap().parse().unwrap();
        }
    };
    let mut client = TcpStream::connect(modbus_at).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    client.write_all(&adu(1, &[3, 0, 10, 0, 1])).unwrap();
    let mut answer = [0u8; 11];
    client.read_exact(&mut answer).unwrap();
    let mut line = String::new();
    for want in [frames::opening(None).as_str(), "in", "out"] {
        line.clear();
        frames_in.read_line(&mut line).unwrap();
        if want.starts_with('{') {
            assert_eq!(line.trim_end(), want);
        } else {
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_eq!((v["direction"].as_str(), v["kind"].as_str()), (Some(want), Some("modbus")), "{line}");
        }
    }
    drop(child.stdin.take());
    let mut tail = String::new();
    frames_in.read_to_string(&mut tail).unwrap();
    assert_eq!(tail, format!("{}\n", frames::closing(2, 0)));
    assert_eq!(child.wait().unwrap().code(), Some(0));
    std::fs::remove_dir_all(&dir).unwrap();
}

// Linux drops a connection a full queue cannot take, so the dial waits; Windows refuses it at once.
#[cfg(target_os = "linux")]
#[test]
fn a_dial_no_one_answers_fails_after_5_s_and_nothing_starts_meanwhile() {
    // A listener whose queue is full answers no new connection: the dial waits its 5 s and fails.
    // While it waits, the bench's server has not bound its port (C-120's first round: "nothing
    // starts" and the 5 s were held by nothing).
    let full = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    full.bind(&SocketAddr::from(([127, 0, 0, 1], 0)).into()).unwrap();
    full.listen(0).unwrap();
    let full_at = full.local_addr().unwrap().as_socket().unwrap();
    let mut queued = Vec::new();
    // Connections the listener never takes, till one more would wait.
    loop {
        match TcpStream::connect_timeout(&full_at, Duration::from_millis(300)) {
            Ok(s) => queued.push(s),
            Err(_) => break,
        }
        assert!(queued.len() < 64, "the listener's queue never filled");
    }
    let timed_out = TcpStream::connect_timeout(&full_at, Duration::from_millis(100)).unwrap_err().to_string();
    let dir = scratch("unanswered");
    let port = {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    std::fs::write(dir.join("bench.toml"), format!("format = \"veredas-bench\"\nversion = 1\n\n[[modbus]]\nname = \"drive\"\nport = {port}\n")).unwrap();
    let started = Instant::now();
    let mut child = Command::new(EXE).args(["bench.toml", "--frames", &full_at.to_string()]).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(child.try_wait().unwrap().is_none(), "the dial still waits");
    assert!(TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(500)).is_err(), "nothing started while the dial waits");
    let out = loop {
        if child.try_wait().unwrap().is_some() {
            break child.wait_with_output().unwrap();
        }
        assert!(started.elapsed() < Duration::from_secs(60), "the dial never gave up");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(started.elapsed() >= Duration::from_millis(4900), "{:?}", started.elapsed());
    assert_eq!(
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned()),
        (Some(2), String::new(), format!("frames {full_at}: {timed_out}\n"))
    );
    drop(queued);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_token_that_is_no_utf_8_is_written_with_its_bytes_replaced() {
    use std::os::unix::ffi::OsStrExt;
    let dir = scratch("bytetoken");
    bench(&dir);
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = program.local_addr().unwrap().to_string();
    let child = Command::new(EXE)
        .args(["bench.toml", "--frames", &at])
        .env(TOKEN, std::ffi::OsStr::from_bytes(b"ab\xffcd"))
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (stream, _) = accept_within(&program, Duration::from_secs(20));
    let mut opening = String::new();
    BufReader::new(stream).read_line(&mut opening).unwrap();
    assert_eq!(opening.trim_end(), frames::opening(Some("ab\u{fffd}cd")));
    let _ = child.wait_with_output();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_stuck_reader_holds_the_end_two_seconds_at_most() {
    // Timed: in the runner's `timed` group. A program that reads nothing while frames pile up,
    // then the stop: the frames still queued get two seconds, then the bench exits (C-120's first
    // round: waiting forever passed).
    let dir = scratch("stuck");
    bench(&dir);
    let program = TcpListener::bind("127.0.0.1:0").unwrap();
    socket2::SockRef::from(&program).set_recv_buffer_size(4096).unwrap();
    let (mut run, _program, _) = Run::start_with(&dir, None, program);
    let at = run.modbus_at();
    let mut client = TcpStream::connect(at).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut writer = client.try_clone().unwrap();
    let sending = std::thread::spawn(move || {
        for t in 0..30000u16 {
            writer.write_all(&adu(t, &[3, 0, 10, 0, 1])).unwrap();
        }
    });
    let mut answer = [0u8; 11];
    for _ in 0..30000 {
        client.read_exact(&mut answer).unwrap();
    }
    sending.join().unwrap();
    let stopped = Instant::now();
    drop(run.child.stdin.take());
    let code = loop {
        if let Some(status) = run.child.try_wait().unwrap() {
            break status.code();
        }
        assert!(stopped.elapsed() < Duration::from_secs(20), "the bench waited past its two seconds");
        std::thread::sleep(Duration::from_millis(20));
    };
    let took = stopped.elapsed();
    assert_eq!(code, Some(0));
    assert!(took >= Duration::from_millis(1900) && took < Duration::from_millis(4000), "the end took {took:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The fenced TOML blocks of a document, in order.
fn toml_blocks(name: &str) -> Vec<String> {
    doc(name).split("```toml\n").skip(1).map(|b| b[..b.find("```").unwrap()].to_string()).collect()
}

#[test]
fn a_channel_s_frames_go_both_ways_with_their_messages_as_the_catalog_reads_them() {
    // The worked example's machine and unit, each on its own channel, through core's wire tap: the
    // same bytes out of one end and into the other, the link's keep-alives marked as its own, the
    // catalog's messages read, a dialling channel's peer as the file names it.
    let dir = scratch("channels");
    std::fs::write(dir.join("channel.toml"), toml_blocks("channel-schema.md")[0].as_bytes()).unwrap();
    let controller = toml_blocks("controller-schema.md");
    std::fs::write(dir.join("catalog.toml"), controller[0].as_bytes()).unwrap();
    std::fs::write(dir.join("machine.toml"), controller[1].as_bytes()).unwrap();
    std::fs::write(dir.join("unit.toml"), controller[2].as_bytes()).unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(
        dir.join("bench.toml"),
        format!(
            "format = \"veredas-bench\"\nversion = 1\n\n\
             [[channel]]\nname = \"machine\"\nrole = \"listen\"\nport = {port}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\ncontroller = \"machine.toml\"\n\n\
             [[channel]]\nname = \"unit\"\nrole = \"connect\"\nhost = \"localhost\"\nport = {port}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\ncontroller = \"unit.toml\"\n"
        ),
    )
    .unwrap();
    let before = chrono::Utc::now();
    let (mut run, _program, _) = Run::start(&dir, None);
    // The machine announces an item, the unit answers it, the machine reports the outcome.
    let started = Instant::now();
    let mut lines = Vec::new();
    while !lines.iter().any(|v: &Value| v["part"] == "machine" && v["direction"] == "in" && v["fields"]["messages"][0]["message"] == "answer") {
        assert!(started.elapsed() < Duration::from_secs(20), "no answer read by the machine: {lines:?}");
        lines.push(run.frame());
    }
    drop(run.child.stdin.take());
    loop {
        let v = run.frame();
        if v["format"] == STREAM {
            assert_eq!((v["offered"].as_u64(), v["dropped"].as_u64()), (lines.last().map(|l: &Value| l["seq"].as_u64().unwrap()), Some(0)), "{v}");
            break;
        }
        lines.push(v);
    }
    let after = chrono::Utc::now();
    assert_eq!(run.child.wait().unwrap().code(), Some(0));
    let mut unit_peer = None;
    let mut machine_peer = None;
    for (i, v) in lines.iter().enumerate() {
        assert_eq!((v["seq"].as_u64(), v["dropped"].as_u64(), v["kind"].as_str()), (Some(i as u64 + 1), Some(0), Some("channel")), "{v}");
        // Only a frame the bench sent because its controller answered a message names another.
        let answering = v["direction"] == "out" && v["fields"]["messages"].as_array().is_some_and(|m| m.iter().any(|m| m["message"] == "answer"));
        assert_eq!(v["answers"].is_null(), !answering, "{v}");
        let stamp = chrono::DateTime::parse_from_rfc3339(v["at"].as_str().unwrap()).unwrap().with_timezone(&chrono::Utc);
        assert!(stamp >= before && stamp <= after, "{v}");
        let fields = v["fields"].as_object().unwrap_or_else(|| panic!("every frame read: {v}"));
        let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        // Sent frames say who sent them; received ones do not (serde_json reads keys sorted).
        let expected: &[&str] = if v["direction"] == "out" { &["by_link", "keepalive", "messages"] } else { &["keepalive", "messages"] };
        assert_eq!(keys, expected, "{v}");
        assert_eq!(fields["keepalive"].as_bool(), Some(fields["messages"].as_array().unwrap().is_empty()), "{v}");
        let peer = v["peer"].as_str().unwrap().to_string();
        match v["part"].as_str().unwrap() {
            "unit" => assert_eq!(unit_peer.get_or_insert(peer.clone()), &peer),
            _ => assert_eq!(machine_peer.get_or_insert(peer.clone()), &peer),
        }
    }
    assert_eq!(unit_peer.as_deref(), Some(format!("localhost:{port}").as_str()), "a dialling channel names its peer as the file does");
    assert!(machine_peer.as_deref().is_some_and(|p| p.starts_with("127.0.0.1:")), "{machine_peer:?}");
    // What one end read, the other wrote, byte for byte, in the order it was written: what was read
    // is the start of what was written (the frames in flight at the stop written but not read).
    let wire = |part: &str, direction: &str| -> Vec<String> { lines.iter().filter(|v| v["part"] == part && v["direction"] == direction).map(|v| v["bytes"].as_str().unwrap().to_string()).collect() };
    for (from, to) in [("unit", "machine"), ("machine", "unit")] {
        let (sent, read) = (wire(from, "out"), wire(to, "in"));
        assert!(!read.is_empty() && sent.starts_with(&read), "{from} wrote {sent:?}, {to} read {read:?}");
    }
    // The link's connect keep-alive is its own; the messages the controllers sent are not.
    for part in ["unit", "machine"] {
        let out: Vec<&Value> = lines.iter().filter(|v| v["part"] == part && v["direction"] == "out").collect();
        assert!(out.iter().any(|v| v["fields"]["by_link"] == true && v["fields"]["keepalive"] == true), "{part}: {out:?}");
        assert!(out.iter().all(|v| v["fields"]["by_link"] == false || v["fields"]["keepalive"] == true), "{part}: {out:?}");
    }
    let said = |part: &str, direction: &str, message: &str| lines.iter().find(|v| v["part"] == part && v["direction"] == direction && v["fields"]["messages"][0]["message"] == message).cloned();
    let announce = said("machine", "out", "announce").expect("the machine announced");
    assert_eq!(said("unit", "in", "announce").map(|v| v["bytes"].clone()), Some(announce["bytes"].clone()));
    let item = &announce["fields"]["messages"][0];
    assert!(item["id"].is_u64() && item["values"]["item"].is_string(), "{item}");
    let answer = said("unit", "out", "answer").expect("the unit answered");
    assert_eq!(answer["fields"]["messages"][0]["values"]["item"], item["values"]["item"], "the answer names the announced item");
    // The answer names the frame that carried the announcement, as the unit read it.
    let heard = lines.iter().find(|v| v["part"] == "unit" && v["direction"] == "in" && v["bytes"] == announce["bytes"]).unwrap();
    assert_eq!(answer["answers"], heard["seq"], "{answer}");
    // Every message read: `refused` null beside a name and values.
    for v in &lines {
        for m in v["fields"]["messages"].as_array().unwrap() {
            assert!(m["message"].is_string() && m["values"].is_object() && m["refused"].is_null(), "{v}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_message_the_catalog_does_not_read_says_why() {
    // Frames a client the bench did not write sends a listening channel: an id the catalog lacks, a
    // body of a fixed-length message cut short, a body a message's pattern refuses. Each is read
    // as far as the framing goes, its message refused in the bench's words.
    let dir = scratch("refused");
    let channel_file = toml_blocks("channel-schema.md")[0].clone();
    let catalog_file = toml_blocks("controller-schema.md")[0].clone();
    std::fs::write(dir.join("channel.toml"), channel_file.as_bytes()).unwrap();
    std::fs::write(dir.join("catalog.toml"), catalog_file.as_bytes()).unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(dir.join("bench.toml"), format!("format = \"veredas-bench\"\nversion = 1\n\n[[channel]]\nname = \"machine\"\nrole = \"listen\"\nport = {port}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n")).unwrap();
    let (mut run, _program, _) = Run::start(&dir, None);
    let spec = veredas_core::telegram::schema::load(&channel_file).unwrap();
    let catalog = veredas_core::telegram::catalog::load(&catalog_file).unwrap();
    let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let me = client.local_addr().unwrap();
    let sent: Vec<(u64, Vec<u8>, &str)> = vec![
        (99, b"abcd".to_vec(), "no message with id 99"),
        (25, vec![1, 0, 2], "body of 3 bytes, heartbeat wants 4"),
        (23, b"nothing like it".to_vec(), "the body does not satisfy outcome's rules"),
    ];
    let mut wire = Vec::new();
    for (n, (id, body, _)) in sent.iter().enumerate() {
        let raw = spec.framing.encode(&catalog.frame(&spec.framing, *id, body.clone()), Some(n as u64 + 1)).unwrap();
        client.write_all(&raw).unwrap();
        wire.push(raw);
    }
    let mut read = Vec::new();
    while read.len() < sent.len() {
        let v = run.frame();
        if v["direction"] == "in" && v["peer"] == me.to_string() && v["fields"]["keepalive"] == false {
            read.push(v);
        }
    }
    for ((v, raw), (id, _, why)) in read.iter().zip(&wire).zip(&sent) {
        assert_eq!(v["bytes"], hex(raw), "{v}");
        assert_eq!(v["fields"]["messages"], serde_json::json!([{ "id": id, "message": null, "values": null, "refused": why }]), "{v}");
    }
    drop(run.child.stdin.take());
    assert_eq!(run.child.wait().unwrap().code(), Some(0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// C-120's first refute round: the critic's probes, kept as pins: the frames of answers a delay, a
/// silence or a drop touches, through the library, and two parts' frames in one stream.
mod round_1 {
    use super::adu;
    use serde_json::Value;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;
    use veredas_maquinar::frames;
    use veredas_maquinar::modbus::{self, ModbusConfig};

    /// The lines a program reads, `run` having offered through the sink.
    fn lines_after(run: impl FnOnce(&frames::Sink)) -> Vec<Value> {
        let program = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = program.local_addr().unwrap().to_string();
        let (sink, writer) = frames::dial(&at, None, |s| panic!("{s}")).unwrap();
        let (conn, _) = program.accept().unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        run(&sink);
        drop(sink);
        writer.finish(Duration::from_secs(2));
        let mut text = String::new();
        BufReader::new(conn).read_to_string(&mut text).unwrap();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn server(sink: &frames::Sink, name: &str) -> modbus::ModbusHandle {
        let cfg: ModbusConfig = toml::from_str("port = 0\npoints = [ { name = \"speed\", table = \"holding-register\", address = 10, value = \"42\" } ]").unwrap();
        modbus::start_with(&cfg, Some(sink.part(name, "modbus"))).unwrap()
    }

    #[test]
    fn an_answer_silence_withholds_during_its_delay_is_offered_by_no_line() {
        let lines = lines_after(|sink| {
            let h = server(sink, "drive");
            h.set_delay(Duration::from_millis(400));
            let mut c = TcpStream::connect(h.addr).unwrap();
            c.write_all(&adu(1, &[3, 0, 10, 0, 1])).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            h.set_silent(true);
            c.set_read_timeout(Some(Duration::from_millis(800))).unwrap();
            let mut b = [0u8; 11];
            assert!(c.read_exact(&mut b).is_err(), "silence withheld the answer");
            h.stop();
        });
        let directions: Vec<&str> = lines.iter().filter_map(|v| v["direction"].as_str()).collect();
        assert_eq!(directions, ["in"], "{lines:?}");
    }

    #[test]
    fn a_delayed_answer_s_at_is_when_it_was_written() {
        // A lower bound alone: a delay can only grow under load.
        let lines = lines_after(|sink| {
            let h = server(sink, "drive");
            h.set_delay(Duration::from_millis(300));
            let mut c = TcpStream::connect(h.addr).unwrap();
            c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            c.write_all(&adu(1, &[3, 0, 10, 0, 1])).unwrap();
            let mut b = [0u8; 11];
            c.read_exact(&mut b).unwrap();
            h.stop();
        });
        let at = |v: &Value| chrono::DateTime::parse_from_rfc3339(v["at"].as_str().unwrap()).unwrap();
        let (request, answer) = (&lines[1], &lines[2]);
        assert_eq!((request["direction"].as_str(), answer["direction"].as_str(), answer["answers"].as_u64()), (Some("in"), Some("out"), request["seq"].as_u64()));
        assert!((at(answer) - at(request)).num_milliseconds() >= 300, "{} then {}", request["at"], answer["at"]);
    }

    #[test]
    fn a_drop_during_the_delay_leaves_the_request_unanswered() {
        let lines = lines_after(|sink| {
            let h = server(sink, "drive");
            h.set_delay(Duration::from_millis(500));
            let mut c = TcpStream::connect(h.addr).unwrap();
            c.write_all(&adu(1, &[3, 0, 10, 0, 1])).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            h.drop_connections();
            h.stop();
        });
        let directions: Vec<&str> = lines.iter().filter_map(|v| v["direction"].as_str()).collect();
        assert_eq!(directions, ["in"], "{lines:?}");
    }

    #[test]
    fn two_parts_frames_go_in_seq_order_and_every_drop_is_counted() {
        // Two parts, two clients on each flooding them, the program reading nothing till the end.
        let program = TcpListener::bind("127.0.0.1:0").unwrap();
        socket2::SockRef::from(&program).set_recv_buffer_size(4096).unwrap();
        let at = program.local_addr().unwrap().to_string();
        let (sink, writer) = frames::dial(&at, None, |s| panic!("{s}")).unwrap();
        let (conn, _) = program.accept().unwrap();
        let (a, b) = (server(&sink, "a"), server(&sink, "b"));
        let mut threads = Vec::new();
        for addr in [a.addr, b.addr, a.addr, b.addr] {
            threads.push(std::thread::spawn(move || {
                let mut c = TcpStream::connect(addr).unwrap();
                c.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
                let mut w = c.try_clone().unwrap();
                let s = std::thread::spawn(move || {
                    for t in 0..20000u16 {
                        w.write_all(&adu(t, &[3, 0, 10, 0, 1])).unwrap();
                    }
                });
                let mut buf = [0u8; 11];
                for _ in 0..20000 {
                    c.read_exact(&mut buf).unwrap();
                }
                s.join().unwrap();
            }));
        }
        for t in threads {
            t.join().unwrap();
        }
        a.stop();
        b.stop();
        drop(sink);
        let reader = std::thread::spawn(move || {
            let mut r = BufReader::new(conn);
            let mut out = Vec::new();
            let mut line = String::new();
            while r.read_line(&mut line).unwrap() > 0 {
                out.push(line.clone());
                line.clear();
            }
            out
        });
        writer.finish(Duration::from_secs(20));
        let lines = reader.join().unwrap();
        let (mut last, mut dropped, mut written, mut parts) = (0u64, 0u64, 0u64, std::collections::BTreeSet::new());
        let mut closing = None;
        for l in &lines[1..] {
            let v: Value = serde_json::from_str(l).unwrap();
            if v["format"] == frames::STREAM {
                closing = Some(v);
                break;
            }
            let seq = v["seq"].as_u64().unwrap();
            assert!(seq > last, "seq {seq} after {last}");
            assert_eq!(seq - last - 1, v["dropped"].as_u64().unwrap(), "the drops before {seq}");
            dropped += v["dropped"].as_u64().unwrap();
            written += 1;
            parts.insert(v["part"].as_str().unwrap().to_string());
            last = seq;
        }
        let closing = closing.expect("the closing line");
        let total = 4 * 20000 * 2;
        assert_eq!((closing["offered"].as_u64(), closing["dropped"].as_u64()), (Some(total), Some(total - last)));
        assert_eq!(written + dropped + (total - last), total);
        assert!(dropped + (total - last) > 0, "a reader that read nothing saw some dropped");
        assert_eq!(parts.into_iter().collect::<Vec<_>>(), ["a", "b"], "both parts' frames in the one stream");
    }
}

