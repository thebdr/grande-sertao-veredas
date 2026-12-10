//! The bench's status for a program (contract C-119; `docs/maquinar-plan.md`, "The bench's status
//! for a program"): with `--ready json` the executable writes status lines alone, each one JSON
//! object stamped `veredas-bench-status` version 1, the first once every part has started, one a
//! second, the last once every part has stopped; a reader gone ends it with 74.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use serde_json::Value;
use veredas_maquinar::status::{self, FORMAT, Part, State, VERSION};

const EXE: &str = env!("CARGO_BIN_EXE_veredas-maquinar");
const USAGE: &str = "usage: veredas-maquinar <bench.toml> [--check | --ready json] [--frames <host:port>] | --version";

fn doc(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

/// The fenced blocks of `lang` in a document, in order.
fn blocks(name: &str, lang: &str) -> Vec<String> {
    let fence = format!("```{lang}\n");
    doc(name).split(&fence).skip(1).map(|b| b[..b.find("```").unwrap()].to_string()).collect()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("veredas-status-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A bench file in `dir`, its header and `body`, with the channel references' files beside it.
fn bench(dir: &Path, body: &str) -> PathBuf {
    std::fs::write(dir.join("channel.toml"), blocks("channel-schema.md", "toml")[0].as_bytes()).unwrap();
    std::fs::write(dir.join("catalog.toml"), blocks("controller-schema.md", "toml")[0].as_bytes()).unwrap();
    let path = dir.join("bench.toml");
    std::fs::write(&path, format!("format = \"veredas-bench\"\nversion = 1\n{body}")).unwrap();
    path
}

/// The executable on a bench file, its stdout read line by line on a thread of its own; killed
/// when dropped.
struct Run {
    child: Child,
    lines: Receiver<String>,
}

impl Run {
    fn start(args: &[&str], dir: &Path) -> Run {
        let mut child = Command::new(EXE).args(args).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Run { child, lines }
    }

    /// The next line, within `within`.
    fn line(&self, within: Duration) -> Value {
        let line = self.lines.recv_timeout(within).unwrap_or_else(|e| panic!("no status line within {within:?}: {e}"));
        read(&line)
    }

    /// Lines until one `what` holds, within `within`.
    fn until(&self, within: Duration, what: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let left = within.checked_sub(started.elapsed()).unwrap_or_else(|| panic!("no such line within {within:?}"));
            let line = self.line(left);
            if what(&line) {
                return line;
            }
        }
    }

    /// Stdin closed: every line left (the last among them), then the exit status and stderr.
    fn end(mut self) -> (Vec<Value>, Option<i32>, String) {
        drop(self.child.stdin.take());
        let mut rest = Vec::new();
        let started = Instant::now();
        loop {
            match self.lines.recv_timeout(Duration::from_secs(20).saturating_sub(started.elapsed())) {
                Ok(line) => rest.push(read(&line)),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("stdout did not end within 20 s"),
            }
        }
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "the bench did not exit within 20 s");
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut err = String::new();
        self.child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
        (rest, status.code(), err)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The keys of a part of `kind`, in their order.
fn order(kind: &str) -> &'static [&'static str] {
    match kind {
        "emitter" => &["kind", "name", "state", "file", "error"],
        "opc" => &["kind", "name", "state", "endpoint", "error"],
        "modbus" => &["kind", "name", "state", "address", "error"],
        "ethernetip" => &["kind", "name", "state", "address", "io_address", "error"],
        "profinet" => &["kind", "name", "state", "interface", "station", "mac", "error"],
        "ethercat" => &["kind", "name", "state", "interface", "error"],
        "fisica" => &["kind", "name", "state", "error"],
        "reflexo" => &["kind", "name", "state", "error"],
        "channel" => &["kind", "name", "state", "role", "address", "peers", "error"],
        other => panic!("a kind the line does not have: {other}"),
    }
}

/// A line written again from what it says, every key in its stated order and no other: equal to the
/// line read when its keys were in that order (the workspace's serde_json reads an object's keys
/// sorted, so the order is held on the text).
fn rebuilt(v: &Value) -> String {
    let text = |x: &Value| serde_json::to_string(x).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 4, "format, version, state, parts: {v}");
    let parts: Vec<String> = v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let keys = order(p["kind"].as_str().unwrap());
            assert_eq!(p.as_object().unwrap().len(), keys.len(), "no other key: {p}");
            format!("{{{}}}", keys.iter().map(|k| format!("\"{k}\":{}", text(&p[*k]))).collect::<Vec<_>>().join(","))
        })
        .collect();
    format!("{{\"format\":{},\"version\":{},\"state\":{},\"parts\":[{}]}}", text(&v["format"]), text(&v["version"]), text(&v["state"]), parts.join(","))
}

/// A line read: its stamp, its keys in their order.
fn read(line: &str) -> Value {
    let value: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
    assert_eq!((value["format"].as_str(), value["version"].as_u64()), (Some(FORMAT), Some(u64::from(VERSION))), "{line}");
    assert_eq!(line, rebuilt(&value), "every key in its order");
    value
}

/// The part named `name` on a line.
fn part<'a>(line: &'a Value, name: &str) -> &'a Value {
    line["parts"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("no part `{name}`: {line}"))
}

/// A finished run's output and exit status, its stdin given nothing.
fn output(args: &[&str], dir: &Path) -> (Option<i32>, String, String) {
    let out = Command::new(EXE).args(args).current_dir(dir).stdin(Stdio::null()).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn the_plan_s_example_is_the_line_the_code_writes() {
    // The JSON block of the plan's section on the status line (C-120's section has its own).
    let plan = doc("maquinar-plan.md");
    let section = plan.split("\n## The bench's status for a program (C-119)\n").nth(1).expect("the section").split("\n## ").next().unwrap();
    let plan: Vec<String> = section.split("```json\n").skip(1).map(|b| b[..b.find("```").unwrap()].to_string()).collect();
    assert_eq!(plan.len(), 1, "the section's one JSON block");
    let parts = [
        Part::Emitter { name: "scanner".into(), state: State::Running, file: Some("/srv/plant/logs/20261210_scanner1.log".into()), error: None },
        Part::Opc { name: "plc".into(), state: State::Running, endpoint: "opc.tcp://127.0.0.1:49152/".into(), error: None },
        Part::Channel { name: "machine".into(), state: State::Connected, role: "listen".into(), address: "127.0.0.1:5020".into(), peers: 1, error: None },
        Part::Channel { name: "unit".into(), state: State::Connected, role: "connect".into(), address: "127.0.0.1:5020".into(), peers: 1, error: None },
    ];
    assert_eq!(plan[0], format!("{}\n", status::line(State::Running, &parts)));
    assert_eq!((FORMAT, VERSION), ("veredas-bench-status", 1));
}

#[test]
fn every_kind_s_keys_are_written_in_their_order_and_the_last_line_stops_them_all() {
    let parts = vec![
        Part::Emitter { name: "e".into(), state: State::Failed, file: None, error: Some("disk full".into()) },
        Part::Opc { name: "o".into(), state: State::Running, endpoint: "opc.tcp://[::1]:4855/".into(), error: None },
        Part::Modbus { name: "m".into(), state: State::Running, address: "[::1]:502".into(), error: None },
        Part::Ethernetip { name: "i".into(), state: State::Running, address: "127.0.0.1:44818".into(), io_address: "127.0.0.1:2222".into(), error: None },
        Part::Profinet { name: "p".into(), state: State::Running, interface: "b0".into(), station: "".into(), mac: "02:00:00:00:00:01".into(), error: None },
        Part::Ethercat { name: "c".into(), state: State::Running, interface: "b1".into(), error: None },
        Part::Fisica { name: "f".into(), state: State::Running, error: None },
        Part::Reflexo { name: "r".into(), state: State::Running, error: None },
        Part::Channel { name: "l".into(), state: State::Listening, role: "listen".into(), address: "0.0.0.0:5020".into(), peers: 0, error: None },
        Part::Channel { name: "d".into(), state: State::Retrying, role: "connect".into(), address: "plant.local:5020".into(), peers: 0, error: Some("refused".into()) },
    ];
    assert_eq!(
        status::line(State::Running, &parts),
        concat!(
            r#"{"format":"veredas-bench-status","version":1,"state":"running","parts":["#,
            r#"{"kind":"emitter","name":"e","state":"failed","file":null,"error":"disk full"},"#,
            r#"{"kind":"opc","name":"o","state":"running","endpoint":"opc.tcp://[::1]:4855/","error":null},"#,
            r#"{"kind":"modbus","name":"m","state":"running","address":"[::1]:502","error":null},"#,
            r#"{"kind":"ethernetip","name":"i","state":"running","address":"127.0.0.1:44818","io_address":"127.0.0.1:2222","error":null},"#,
            r#"{"kind":"profinet","name":"p","state":"running","interface":"b0","station":"","mac":"02:00:00:00:00:01","error":null},"#,
            r#"{"kind":"ethercat","name":"c","state":"running","interface":"b1","error":null},"#,
            r#"{"kind":"fisica","name":"f","state":"running","error":null},"#,
            r#"{"kind":"reflexo","name":"r","state":"running","error":null},"#,
            r#"{"kind":"channel","name":"l","state":"listening","role":"listen","address":"0.0.0.0:5020","peers":0,"error":null},"#,
            r#"{"kind":"channel","name":"d","state":"retrying","role":"connect","address":"plant.local:5020","peers":0,"error":"refused"}]}"#,
        )
    );
    // The last line: the bench and every part stopped, the rest as it was.
    let last: Vec<Part> = parts.iter().cloned().map(Part::stopped).collect();
    let line: Value = serde_json::from_str(&status::line(State::Stopped, &last)).unwrap();
    assert_eq!(line["state"], "stopped");
    for (p, was) in line["parts"].as_array().unwrap().iter().zip(serde_json::from_str::<Value>(&status::line(State::Running, &parts)).unwrap()["parts"].as_array().unwrap()) {
        assert_eq!(p["state"], "stopped", "{p}");
        let mut same = p.clone();
        same["state"] = was["state"].clone();
        assert_eq!(&same, was);
    }
    // Every state's word.
    let words: Vec<String> = [State::Running, State::Stopped, State::Listening, State::Connecting, State::Connected, State::Retrying, State::Failed]
        .iter()
        .map(|s| serde_json::to_value(s).unwrap().as_str().unwrap().to_string())
        .collect();
    assert_eq!(words, ["running", "stopped", "listening", "connecting", "connected", "retrying", "failed"]);
}

/// A text as the line writes it inside its quotes: JSON's escapes (a quote, a backslash, the short
/// forms, `\u` and four lowercase hex digits for the other controls below U+0020), and the same
/// `\u` form for DEL, the C1 controls and Unicode's line and paragraph separators.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

#[test]
fn a_text_s_characters_are_escaped_so_the_line_stays_one() {
    let name = "a\"b\\c\nd\te\u{1}f\u{7f}g\u{85}h\u{9f}i\u{2028}j\u{2029}k é ü 漢";
    let line = status::line(State::Running, &[Part::Fisica { name: name.into(), state: State::Running, error: None }]);
    let expected = concat!(
        r#"{"format":"veredas-bench-status","version":1,"state":"running","parts":[{"kind":"fisica","name":"#,
        r#""a\"b\\c\nd\te\u0001f\u007fg\u0085h\u009fi"#,
        "\\u2028j\\u2029k \u{e9} \u{fc} \u{6f22}",
        r#"","state":"running","error":null}]}"#
    );
    assert_eq!(line, expected);
    let back: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(back["parts"][0]["name"], name);
}

#[test]
fn every_character_of_a_name_is_written_as_it_is_or_escaped() {
    let name: String = (0..=0x10FFFFu32).filter_map(char::from_u32).collect();
    let line = status::line(State::Running, &[Part::Fisica { name: name.clone(), state: State::Running, error: None }, Part::Reflexo { name: "r".into(), state: State::Running, error: Some(name.clone()) }]);
    assert_eq!(
        line,
        format!(
            r#"{{"format":"veredas-bench-status","version":1,"state":"running","parts":[{{"kind":"fisica","name":"{e}","state":"running","error":null}},{{"kind":"reflexo","name":"r","state":"running","error":"{e}"}}]}}"#,
            e = escaped(&name)
        ),
        "every character written as it is, or escaped"
    );
    let bad: Vec<char> = line.chars().filter(|c| c.is_control() || *c == '\u{2028}' || *c == '\u{2029}').collect();
    assert_eq!(bad, Vec::<char>::new(), "no control character and neither separator in the line");
    let back: Value = serde_json::from_str(&line).unwrap();
    assert_eq!((back["parts"][0]["name"].as_str(), back["parts"][1]["error"].as_str()), (Some(name.as_str()), Some(name.as_str())));
}

#[test]
fn the_executable_s_lines_name_every_part_where_it_answers_and_end_stopped() {
    let dir = scratch("live");
    // A peer the dialling channel reaches: accepted and held.
    let peer = TcpListener::bind("127.0.0.1:0").unwrap();
    let peer_at = peer.local_addr().unwrap();
    let held = std::thread::spawn(move || peer.accept().map(|(s, _)| s));
    let path = bench(
        &dir,
        &format!(
            "out_dir = \"logs\"\n\n\
             [[emitter]]\nname = \"scanner\"\ntemplate = \"{{ts}} SCAN\"\nts_format = \"%H:%M:%S\"\ninterval_ms = 50\nfile = \"scan{{n}}.log\"\n\n\
             [[opc]]\nname = \"plc\"\nport = 0\ntags = [ {{ id = \"speed\", type = \"float\", value = \"1.5\" }} ]\n\n\
             [[modbus]]\nname = \"drive\"\nport = 0\n\n\
             [[ethernetip]]\nname = \"block\"\nport = 0\nio_port = 0\n\n\
             [[channel]]\nname = \"machine\"\nrole = \"listen\"\nport = 0\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n\n\
             [[channel]]\nname = \"unit\"\nrole = \"connect\"\nport = {}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n",
            peer_at.port()
        ),
    );
    let mut run = Run::start(&[path.to_str().unwrap(), "--ready", "json"], &dir);
    let first = run.line(Duration::from_secs(20));
    assert_eq!(first["state"], "running");
    let kinds: Vec<(String, String)> = first["parts"].as_array().unwrap().iter().map(|p| (p["kind"].as_str().unwrap().into(), p["name"].as_str().unwrap().into())).collect();
    let expected: Vec<(String, String)> = [("emitter", "scanner"), ("opc", "plc"), ("modbus", "drive"), ("ethernetip", "block"), ("channel", "machine"), ("channel", "unit")]
        .iter()
        .map(|(k, n)| (k.to_string(), n.to_string()))
        .collect();
    assert_eq!(kinds, expected);
    // Every address answers as the first line is read.
    let endpoint = part(&first, "plc")["endpoint"].as_str().unwrap();
    let opc_at = endpoint.strip_prefix("opc.tcp://").and_then(|r| r.strip_suffix('/')).unwrap_or_else(|| panic!("{endpoint}"));
    for at in [opc_at, part(&first, "drive")["address"].as_str().unwrap(), part(&first, "block")["address"].as_str().unwrap()] {
        let at: SocketAddr = at.parse().unwrap();
        assert_ne!(at.port(), 0);
        TcpStream::connect_timeout(&at, Duration::from_secs(5)).unwrap_or_else(|e| panic!("{at}: {e}"));
    }
    let io_at: SocketAddr = part(&first, "block")["io_address"].as_str().unwrap().parse().unwrap();
    assert_ne!(io_at.port(), 0);
    // The listening channel names the port the system chose, and answers there.
    let machine = part(&first, "machine");
    assert_eq!((machine["role"].as_str(), machine["peers"].as_u64(), machine["error"].is_null()), (Some("listen"), Some(0), true), "{machine}");
    assert_eq!(machine["state"], "listening", "{machine}");
    let machine_at: SocketAddr = machine["address"].as_str().unwrap().parse().unwrap();
    assert_ne!(machine_at.port(), 0);
    let _visitor = TcpStream::connect_timeout(&machine_at, Duration::from_secs(5)).unwrap();
    // The dialling channel names what it dials, and is connected once the peer has taken it.
    let unit = part(&first, "unit");
    assert_eq!((unit["role"].as_str(), unit["address"].as_str()), (Some("connect"), Some(peer_at.to_string().as_str())), "{unit}");
    let _held = held.join().unwrap().unwrap();
    // The states as the links move, the emitter's file once it writes: a line a second.
    let later = run.until(Duration::from_secs(20), |l| {
        part(l, "machine")["state"] == "connected" && part(l, "unit")["state"] == "connected" && !part(l, "scanner")["file"].is_null()
    });
    assert_eq!((part(&later, "machine")["peers"].as_u64(), part(&later, "unit")["peers"].as_u64()), (Some(1), Some(1)));
    // The bench file named by its full path: the emitters' folder resolved against its folder.
    let file = PathBuf::from(part(&later, "scanner")["file"].as_str().unwrap());
    assert_eq!(file, dir.join("logs").join("scan1.log"), "the emitters' folder as the bench resolved it, joined with the file's name");
    assert!(file.is_file(), "{}", file.display());
    // Stdin closed: the last line once every part has stopped, so each port it names is free the
    // moment it is read (C-119's first round: the line sent before the stop passed every test).
    drop(run.child.stdin.take());
    let last = run.until(Duration::from_secs(20), |l| l["state"] == "stopped");
    let tcp = |at: &str| -> SocketAddr { at.parse().unwrap() };
    for at in [tcp(opc_at), tcp(part(&last, "drive")["address"].as_str().unwrap()), tcp(part(&last, "block")["address"].as_str().unwrap()), machine_at] {
        TcpListener::bind(at).unwrap_or_else(|e| panic!("{at} still taken at the last line: {e}"));
    }
    for at in [tcp(part(&last, "block")["address"].as_str().unwrap()), io_at] {
        std::net::UdpSocket::bind(at).unwrap_or_else(|e| panic!("{at} (UDP) still taken at the last line: {e}"));
    }
    assert!(last["parts"].as_array().unwrap().iter().all(|p| p["state"] == "stopped"), "{last}");
    assert_eq!(part(&last, "machine")["address"], machine_at.to_string());
    let (rest, code, err) = run.end();
    assert!(rest.is_empty(), "nothing after the last line: {rest:?}");
    assert_eq!((code, err.as_str()), (Some(0), ""));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_flag_may_come_before_the_file_and_a_dial_that_fails_is_retrying() {
    let dir = scratch("before");
    // A port nothing listens on: taken and let go.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let path = bench(&dir, &format!("[[channel]]\nname = \"unit\"\nrole = \"connect\"\nport = {gone}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n"));
    let run = Run::start(&["--ready", "json", path.to_str().unwrap()], &dir);
    let first = run.line(Duration::from_secs(20));
    assert!(["connecting", "retrying"].contains(&part(&first, "unit")["state"].as_str().unwrap()), "{first}");
    let retrying = run.until(Duration::from_secs(20), |l| part(l, "unit")["state"] == "retrying");
    let unit = part(&retrying, "unit");
    assert_eq!((unit["peers"].as_u64(), unit["error"].is_string()), (Some(0), true), "{unit}");
    let (rest, code, err) = run.end();
    assert_eq!((rest.last().map(|l| l["state"].clone()), code, err.as_str()), (Some(Value::from("stopped")), Some(0), ""));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_conveyor_example_names_its_scene_and_its_models() {
    let dir = scratch("conveyor");
    std::fs::write(dir.join("line.cena.toml"), blocks("cena-schema.md", "toml")[0].as_bytes()).unwrap();
    let block = blocks("bench-schema.md", "toml").into_iter().find(|b| b.contains("[[reflexo]]")).expect("the conveyor example");
    std::fs::write(dir.join("bench.toml"), block.as_bytes()).unwrap();
    let run = Run::start(&["bench.toml", "--ready", "json"], &dir);
    let first = run.line(Duration::from_secs(20));
    let kinds: Vec<(&str, &str)> = first["parts"].as_array().unwrap().iter().map(|p| (p["kind"].as_str().unwrap(), p["name"].as_str().unwrap())).collect();
    assert_eq!(kinds, [("modbus", "plc-io"), ("fisica", "line"), ("reflexo", "line-models")]);
    for name in ["plc-io", "line", "line-models"] {
        assert_eq!((part(&first, name)["state"].as_str(), part(&first, name)["error"].is_null()), (Some("running"), true), "{first}");
    }
    let (rest, code, _) = run.end();
    assert_eq!((rest.last().map(|l| l["state"].clone()), code), (Some(Value::from("stopped")), Some(0)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn the_raw_parts_name_their_interfaces_station_and_mac() {
    veredas_aranha::netns::isolated("the_raw_parts_name_their_interfaces_station_and_mac", &[("a0", "b0"), ("a1", "b1")], || {
        let dir = scratch("raw");
        let profinet = blocks("bench-schema.md", "toml").into_iter().find(|b| b.contains("[[profinet]]")).expect("the PROFINET example");
        let ethercat = blocks("bench-schema.md", "toml").into_iter().find(|b| b.contains("[[ethercat]]")).expect("the EtherCAT example");
        let body = profinet.split_once("version = 1\n").unwrap().1.to_string() + ethercat.split_once("version = 1\n").unwrap().1.replace("interface = \"b0\"", "interface = \"b1\"").as_str();
        std::fs::write(dir.join("bench.toml"), format!("format = \"veredas-bench\"\nversion = 1\n{body}")).unwrap();
        // The interface's own address, as the private network gave it (its /sys is the host's).
        let mac = veredas_aranha::wire::raw::RawLink::open_with("b0", veredas_aranha::wire::raw::Options { ethertype: Some(0x8892), promiscuous: false, outgoing: false }).unwrap().mac().to_string();
        let run = Run::start(&["bench.toml", "--ready", "json"], &dir);
        let first = run.line(Duration::from_secs(20));
        assert_eq!(
            first["parts"],
            serde_json::json!([
                { "kind": "profinet", "name": "fresh", "state": "running", "interface": "b0", "station": "", "mac": mac, "error": null },
                { "kind": "ethercat", "name": "line", "state": "running", "interface": "b1", "error": null },
            ])
        );
        let (rest, code, err) = run.end();
        assert_eq!((rest.last().map(|l| l["state"].clone()), code, err.as_str()), (Some(Value::from("stopped")), Some(0), ""));
        std::fs::remove_dir_all(&dir).unwrap();
    });
}

#[cfg(unix)]
#[test]
fn an_emitter_s_file_is_absolute_and_a_failed_write_is_failed_till_one_succeeds() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("emitter");
    // A new file for every line, so every line opens one in the folder.
    bench(&dir, "out_dir = \"logs\"\n\n[[emitter]]\nname = \"scanner\"\ntemplate = \"SCAN\"\nts_format = \"%H\"\ninterval_ms = 50\nfile = \"scan{n}.log\"\nmax_lines = 1\n");
    // The bench file named from its folder: the emitter's path absolute all the same.
    let run = Run::start(&["bench.toml", "--ready", "json"], &dir);
    let writing = run.until(Duration::from_secs(20), |l| !part(l, "scanner")["file"].is_null());
    let file = PathBuf::from(part(&writing, "scanner")["file"].as_str().unwrap());
    assert!(file.is_absolute() && file.parent() == Some(dir.join("logs").as_path()), "{}", file.display());
    assert_eq!((part(&writing, "scanner")["state"].as_str(), part(&writing, "scanner")["error"].is_null()), (Some("running"), true));
    // Its folder made read-only: the next file cannot be made.
    let logs = dir.join("logs");
    std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o555)).unwrap();
    let failed = run.until(Duration::from_secs(20), |l| part(l, "scanner")["state"] == "failed");
    let error = part(&failed, "scanner")["error"].as_str().unwrap_or_else(|| panic!("a failed part says why: {failed}")).to_string();
    assert!(error.contains("ermission denied"), "{error}");
    assert!(part(&failed, "scanner")["file"].is_null(), "no file while it writes no line: {failed}");
    // Writable again: running, no error.
    std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o755)).unwrap();
    let again = run.until(Duration::from_secs(20), |l| part(l, "scanner")["state"] == "running");
    assert!(part(&again, "scanner")["error"].is_null(), "{again}");
    let back = PathBuf::from(part(&again, "scanner")["file"].as_str().unwrap_or_else(|| panic!("a file again: {again}")));
    assert!(back.is_absolute() && back.parent() == Some(logs.as_path()) && back != file, "{}", back.display());
    let (rest, code, err) = run.end();
    assert_eq!((rest.last().map(|l| l["state"].clone()), code, err.as_str()), (Some(Value::from("stopped")), Some(0), ""));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reader_gone_before_the_last_line_is_74() {
    // The reader leaves with the stop: stdin closed and stdout's reader gone together, after the
    // first line. The last line's write fails: 74 and the reason, as for any line.
    let dir = scratch("lastgone");
    let path = bench(&dir, "[[opc]]\nname = \"plc\"\nport = 0\n");
    let mut child = Command::new(EXE).args([path.to_str().unwrap(), "--ready", "json"]).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    read(first.trim_end());
    drop(out);
    drop(child.stdin.take());
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "the bench did not end within 20 s");
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut err = String::new();
    child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    assert_eq!((status.code(), err), (Some(74), format!("standard output: {}: the bench stops\n", closed_pipe_error())));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_line_comes_once_a_second_while_the_bench_runs() {
    // Timed: in the runner's `timed` group. The first at the start, then once a second: four gaps
    // after the first, each under two seconds, their mean within 0.8 to 1.4 s (C-033's bounds for
    // the person's lines; C-119's first round: a line every fourth second passed every test).
    let dir = scratch("cadence");
    let path = bench(&dir, "[[opc]]\nname = \"plc\"\nport = 0\n");
    let run = Run::start(&[path.to_str().unwrap(), "--ready", "json"], &dir);
    let mut at = Vec::new();
    while at.len() < 6 {
        let line = run.line(Duration::from_secs(20));
        assert_eq!(line["state"], "running");
        at.push(Instant::now());
    }
    let gaps: Vec<Duration> = at.windows(2).skip(1).map(|w| w[1] - w[0]).collect();
    let mean = (at[5] - at[1]) / 4;
    assert!(gaps.iter().all(|g| *g < Duration::from_millis(1900)) && mean >= Duration::from_millis(800) && mean <= Duration::from_millis(1400), "{gaps:?}, mean {mean:?}");
    let (rest, code, _) = run.end();
    assert_eq!((rest.last().map(|l| l["state"].clone()), code), (Some(Value::from("stopped")), Some(0)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_ipv6_bind_is_written_in_brackets_and_a_client_reaches_it_there() {
    // C-119's first round: an OPC UA endpoint on `::1` was written `opc.tcp://::1:port/`, no URL.
    let dir = scratch("ipv6");
    // A peer on `::1` the dialling channel reaches.
    let peer = TcpListener::bind("[::1]:0").unwrap();
    let peer_at = peer.local_addr().unwrap();
    let path = bench(
        &dir,
        &format!("[[opc]]\nname = \"plc\"\nbind = \"::1\"\nport = 0\ntags = [ {{ id = \"speed\", type = \"float\", value = \"1.5\" }} ]\n\n\
         [[modbus]]\nname = \"drive\"\nbind = \"::1\"\nport = 0\n\n\
         [[channel]]\nname = \"machine\"\nrole = \"listen\"\nhost = \"::1\"\nport = 0\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n\n\
         [[channel]]\nname = \"unit\"\nrole = \"connect\"\nhost = \"::1\"\nport = {}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n",
        peer_at.port()
    ));
    let run = Run::start(&[path.to_str().unwrap(), "--ready", "json"], &dir);
    let first = run.line(Duration::from_secs(20));
    let endpoint = part(&first, "plc")["endpoint"].as_str().unwrap().to_string();
    let authority = endpoint.strip_prefix("opc.tcp://[::1]:").and_then(|r| r.strip_suffix('/')).unwrap_or_else(|| panic!("{endpoint}"));
    assert!(authority.parse::<u16>().is_ok_and(|p| p != 0), "{endpoint}");
    for name in ["drive", "machine"] {
        let at: SocketAddr = part(&first, name)["address"].as_str().unwrap().parse().unwrap();
        assert!(at.is_ipv6() && part(&first, name)["address"].as_str().unwrap().starts_with("[::1]:"), "{first}");
        TcpStream::connect_timeout(&at, Duration::from_secs(5)).unwrap_or_else(|e| panic!("{at}: {e}"));
    }
    // The dialling channel names what it dials, in brackets.
    assert_eq!(part(&first, "unit")["address"], format!("[::1]:{}", peer_at.port()));
    drop(peer);
    // A client the bench did not write reaches the server at the endpoint the line names.
    let read = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut client = opcua_client::ClientBuilder::new()
            .application_name("maquinar status test")
            .application_uri("urn:veredas:maquinar:status-test")
            .product_uri("urn:veredas:maquinar:status-test")
            .create_sample_keypair(false)
            .trust_server_certs(true)
            .session_retry_limit(1)
            .client()
            .expect("client builds");
        let endpoint_description: opcua_types::EndpointDescription = (endpoint.as_str(), "None", opcua_types::MessageSecurityMode::None, opcua_types::UserTokenPolicy::anonymous()).into();
        let (session, event_loop) = client.connect_to_matching_endpoint(endpoint_description, opcua_client::IdentityToken::Anonymous).await.unwrap_or_else(|e| panic!("{endpoint}: {e}"));
        let handle = event_loop.spawn();
        let connected = tokio::time::timeout(Duration::from_secs(20), session.wait_for_connection()).await.unwrap_or(false);
        let _ = session.disconnect().await;
        handle.abort();
        connected
    });
    assert!(read, "an OPC UA client connected at {endpoint}");
    let (rest, code, _) = run.end();
    assert_eq!((rest.last().map(|l| l["state"].clone()), code), (Some(Value::from("stopped")), Some(0)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn version_wins_over_every_other_argument() {
    // C-033's rule, said in C-119's section: beside `--ready`, with its word or another, and
    // beside `--check` (C-119's second round: judging the arguments first passed).
    let dir = scratch("version");
    let path = bench(&dir, "[[opc]]\nname = \"plc\"\nport = 0\n");
    let file = path.to_str().unwrap();
    for args in [vec![file, "--ready", "xml", "--version"], vec![file, "--ready", "json", "--version"], vec![file, "--ready", "json", "--check", "--version"], vec!["--version", "--ready"]] {
        let (code, out, err) = output(&args, &dir);
        assert_eq!((code, out, err.as_str()), (Some(0), format!("veredas-maquinar {}\n", env!("CARGO_PKG_VERSION")), ""), "{args:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn a_path_that_is_no_utf_8_is_written_with_its_bytes_replaced() {
    // A bench in a folder whose name is no UTF-8 (C-119's second round): the emitter's file is
    // written with the invalid byte replaced, a name that then names no file on disk.
    use std::os::unix::ffi::OsStrExt;
    let base = scratch("bytes");
    let dir = base.join(std::ffi::OsStr::from_bytes(b"plant\xff"));
    std::fs::create_dir_all(&dir).unwrap();
    bench(&dir, "out_dir = \"logs\"\n\n[[emitter]]\nname = \"scanner\"\ntemplate = \"SCAN\"\nts_format = \"%H\"\ninterval_ms = 50\nfile = \"scan{n}.log\"\n");
    let run = Run::start(&["bench.toml", "--ready", "json"], &dir);
    let writing = run.until(Duration::from_secs(20), |l| !part(l, "scanner")["file"].is_null());
    let real = dir.join("logs").join("scan1.log");
    let written = part(&writing, "scanner")["file"].as_str().unwrap().to_string();
    assert_eq!(written, real.to_string_lossy());
    assert!(written.contains('\u{fffd}') && real.is_file() && !Path::new(&written).exists(), "{written}");
    let (rest, code, _) = run.end();
    assert_eq!((rest.last().map(|l| l["state"].clone()), code), (Some(Value::from("stopped")), Some(0)));
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn every_other_arrangement_of_the_flag_is_a_usage_error() {
    let dir = scratch("usage");
    let path = bench(&dir, "[[opc]]\nname = \"plc\"\nport = 0\n");
    let file = path.to_str().unwrap();
    let cases: Vec<(Vec<&str>, String)> = vec![
        (vec![file, "--ready"], "`--ready` takes `json`".into()),
        (vec!["--ready", file], format!("`--ready` takes `json`, not `{file}`")),
        (vec![file, "--ready", "xml"], "`--ready` takes `json`, not `xml`".into()),
        (vec![file, "--ready", "JSON"], "`--ready` takes `json`, not `JSON`".into()),
        (vec![file, "--ready", "json", "--ready", "json"], "`--ready json` given twice".into()),
        (vec!["--ready", "json", "--check", file], "`--check` and `--ready json` together".into()),
        (vec![file, "--check", "--ready", "json"], "`--check` and `--ready json` together".into()),
        (vec![file, "--ready", "--check"], "`--ready` takes `json`, not `--check`".into()),
        (vec![file, "--ready=json"], "unknown option `--ready=json`".into()),
        (vec!["json", "--ready", file], format!("`--ready` takes `json`, not `{file}`")),
        (vec![], String::new()),
    ];
    for (args, reason) in cases {
        let (code, out, err) = output(&args, &dir);
        let wanted = if reason.is_empty() { format!("{USAGE}\n") } else { format!("{reason}\n{USAGE}\n") };
        assert_eq!((code, out.as_str(), err), (Some(1), "", wanted), "{args:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_bench_that_does_not_start_writes_no_line() {
    let dir = scratch("nostart");
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let path = bench(&dir, &format!("[[modbus]]\nname = \"drive\"\nport = {port}\n"));
    let (code, out, err) = output(&[path.to_str().unwrap(), "--ready", "json"], &dir);
    assert_eq!((code, out.as_str()), (Some(2), ""), "{err}");
    assert!(err.starts_with(&format!("{}: ", path.display())) && err.contains("drive"), "{err}");
    let missing = dir.join("missing.toml");
    let (code, out, err) = output(&["--ready", "json", missing.to_str().unwrap()], &dir);
    assert_eq!((code, out.as_str()), (Some(2), ""), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The system's own error for a write to a pipe whose reader is gone.
fn closed_pipe_error() -> String {
    let (reader, mut writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.write_all(b"x\n").unwrap_err().to_string()
}

#[test]
fn a_reader_gone_stops_the_bench_with_74() {
    let dir = scratch("gone");
    let path = bench(&dir, "[[opc]]\nname = \"plc\"\nport = 0\n\n[[modbus]]\nname = \"drive\"\nport = 0\n");
    let reason = format!("standard output: {}: the bench stops\n", closed_pipe_error());
    // Stdout's reader gone before the start; stdin held open, so only the write ends the bench.
    for both in [false, true] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let (err_reader, err_writer) = std::io::pipe().unwrap();
        let stderr = if both { Stdio::from(writer.try_clone().unwrap()) } else { Stdio::from(err_writer.try_clone().unwrap()) };
        let mut child = Command::new(EXE).args([path.to_str().unwrap(), "--ready", "json"]).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::from(writer)).stderr(stderr).spawn().unwrap();
        drop(err_writer);
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if started.elapsed() > Duration::from_secs(20) {
                let _ = child.kill();
                panic!("the bench ran on with its reader gone (both: {both})");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(status.code(), Some(74), "both: {both}");
        if !both {
            let mut err = String::new();
            BufReader::new(err_reader).read_to_string(&mut err).unwrap();
            assert_eq!(err, reason);
        }
        drop(child.stdin.take());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_termination_signal_ends_with_the_last_line() {
    let dir = scratch("signal");
    let path = bench(&dir, "[[opc]]\nname = \"plc\"\nport = 0\n");
    let run = Run::start(&[path.to_str().unwrap(), "--ready", "json"], &dir);
    run.line(Duration::from_secs(20));
    let pid = run.child.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    let started = Instant::now();
    let last = loop {
        let line = run.line(Duration::from_secs(20).saturating_sub(started.elapsed()));
        if line["state"] == "stopped" {
            break line;
        }
    };
    assert_eq!(part(&last, "plc")["state"], "stopped");
    let (rest, code, err) = run.end();
    assert_eq!((rest.len(), code, err.as_str()), (0, Some(0), ""));
    std::fs::remove_dir_all(&dir).unwrap();
}
