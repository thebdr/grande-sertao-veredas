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
    for request in [&read, &write, &unknown] {
        client.write_all(request).unwrap();
        let mut header = [0u8; 7];
        client.read_exact(&mut header).unwrap();
        let mut pdu = vec![0u8; usize::from(u16::from_be_bytes([header[4], header[5]])) - 1];
        client.read_exact(&mut pdu).unwrap();
        answers.push([header.to_vec(), pdu].concat());
    }
    assert_eq!(answers, [adu(1, &[3, 2, 0, 42]), adu(2, &[6, 0, 10, 0, 7]), adu(3, &[0xab, 1])]);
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
