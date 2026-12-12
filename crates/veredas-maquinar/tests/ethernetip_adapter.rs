//! The EtherNet/IP adapter (contract: the EtherNet/IP adapter clause): a device's assemblies on a
//! real TCP session and real Class 1 UDP frames, met by raw encapsulation bytes; by an originator
//! built from codecs the bench did not write (`ethernetip-connections`' Forward_Open and Class 1
//! frame, `ethernetip-core`'s encapsulation and common packet format, with the protocol's sizes and
//! item codes); and read back by Wireshark's dissectors (`tshark`), the second reading of the
//! standard. Each refusal comes with the status the protocol gives it; the plant side by point and
//! by bytes; the knobs; the ports freed on stop.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use ethernetip_connections::{ForwardCloseRequest, ForwardOpenRequest, ForwardOpenResponse, NetworkConnectionParameters};
use serde_json::Value as Json;
use veredas_maquinar::ethernetip::*;

fn config(text: &str) -> EnipConfig {
    toml::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn refused(text: &str) -> String {
    match validate(&config(text)) {
        Ok(()) => panic!("accepted: {text}"),
        Err(e) => e.to_string(),
    }
}

fn wait(within: Duration, mut what: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < within {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    what()
}

/// A device on a loopback address of its own, so its ports are its own in a parallel run.
fn device(host: u8) -> String {
    format!(
        "bind = \"127.0.0.{host}\"\nport = 0\nio_port = 0\n\
         identity = {{ vendor_id = 9, device_type = 7, product_code = 3, revision = \"2.5\", serial = 305419896, product_name = \"bench io\" }}\n\
         assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 2 }} ]\n\
         connections = [ {{ config = 151, output = 150, input = 100 }} ]\n\
         points = [\n\
           {{ name = \"start\", assembly = 150, byte = 0, bit = 0 }},\n\
           {{ name = \"setpoint\", assembly = 150, byte = 2, type = \"u16\" }},\n\
           {{ name = \"running\", assembly = 100, byte = 0, bit = 1 }},\n\
           {{ name = \"speed\", assembly = 100, byte = 4, type = \"f32\", value = \"12.5\" }},\n\
         ]\n"
    )
}

/// A raw encapsulation client: what is on the wire is what it asserts.
struct Encap {
    stream: TcpStream,
    /// Every frame sent and received, in order, for the dissectors.
    log: Vec<(bool, Vec<u8>)>,
}

impl Encap {
    fn connect(addr: SocketAddr) -> Encap {
        let stream = TcpStream::connect(addr).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        stream.set_nodelay(true).unwrap();
        Encap { stream, log: Vec::new() }
    }

    fn frame(command: u16, session: u32, context: [u8; 8], body: &[u8]) -> Vec<u8> {
        let mut buf = bytes::BytesMut::new();
        ethernetip_core::encap::Header { command, length: body.len() as u16, session_handle: session, status: 0, sender_context: context, options: 0 }
            .write_to(&mut buf);
        buf.extend_from_slice(body);
        buf.to_vec()
    }

    fn send(&mut self, bytes: &[u8]) {
        self.log.push((true, bytes.to_vec()));
        self.stream.write_all(bytes).unwrap();
    }

    fn read(&mut self) -> (ethernetip_core::encap::Header, Vec<u8>) {
        let mut h = [0u8; 24];
        self.stream.read_exact(&mut h).unwrap();
        let header = ethernetip_core::encap::Header::parse(&h).unwrap();
        let mut b = vec![0u8; header.length as usize];
        self.stream.read_exact(&mut b).unwrap();
        self.log.push((false, [h.to_vec(), b.clone()].concat()));
        (header, b)
    }

    fn ask(&mut self, command: u16, session: u32, body: &[u8]) -> (ethernetip_core::encap::Header, Vec<u8>) {
        self.send(&Encap::frame(command, session, *b"bench\x01\x02\x03", body));
        self.read()
    }

    fn register(&mut self) -> u32 {
        let (h, _) = self.ask(0x65, 0, &[1, 0, 0, 0]);
        assert_eq!(h.status, 0);
        assert_ne!(h.session_handle, 0);
        h.session_handle
    }

    /// A CIP request sent unconnected with these items besides; the reply's envelope.
    fn rr(&mut self, session: u32, request: &[u8], extra: Vec<ethernetip_core::cpf::Item>) -> ethernetip_core::cpf::Envelope {
        let mut items = vec![ethernetip_core::cpf::Item::null_address(), ethernetip_core::cpf::Item::new(0x00B2, request.to_vec())];
        items.extend(extra);
        let body = ethernetip_core::cpf::encode_envelope(0, 5, &items);
        let (h, reply) = self.ask(0x6F, session, &body);
        assert_eq!(h.status, 0, "SendRRData status");
        ethernetip_core::cpf::Envelope::parse(&reply).unwrap()
    }

    /// A CIP request; its reply frame.
    fn cip(&mut self, session: u32, request: &[u8]) -> Vec<u8> {
        let env = self.rr(session, request, Vec::new());
        env.find(0x00B2).unwrap().data.clone()
    }
}

/// The originator's side of a Class 1 connection, from the independent codecs: the Forward_Open
/// with the protocol's sizes (the data, the 16-bit sequence count, the 32-bit run/idle header when
/// the direction has one), a socket for the produced frames, the frames it sends.
struct Originator {
    encap: Encap,
    session: u32,
    udp: UdpSocket,
    serial: u16,
    t_to_o_id: u32,
}

/// A Forward_Open's fields a test varies.
#[derive(Clone)]
struct Open {
    config: u16,
    output: u16,
    input: u16,
    o_to_t_size: u16,
    t_to_o_size: u16,
    rpi_us: u32,
    multiplier: u8,
    transport: u8,
    o_to_t_kind: u8,
    t_to_o_kind: u8,
    key: Option<[u8; 10]>,
    config_data: Option<Vec<u8>>,
    serial: u16,
}

fn open_for(output_data: u16, input_data: u16) -> Open {
    Open {
        config: 151,
        output: 150,
        input: 100,
        // Run/idle on the consumed side, modeless on the produced one (the defaults).
        o_to_t_size: output_data + 2 + 4,
        t_to_o_size: input_data + 2,
        rpi_us: 20_000,
        multiplier: 2,
        transport: 0x01,
        o_to_t_kind: 2,
        t_to_o_kind: 2,
        key: None,
        config_data: None,
        serial: 0x1234,
    }
}

impl Originator {
    fn connect(adapter: &EnipHandle) -> Originator {
        let mut encap = Encap::connect(adapter.addr);
        let session = encap.register();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        Originator { encap, session, udp, serial: 0, t_to_o_id: 0 }
    }

    fn request(&self, o: &Open) -> ForwardOpenRequest {
        let mut path = Vec::new();
        if let Some(key) = o.key {
            path.extend_from_slice(&key);
        }
        path.extend_from_slice(&[0x20, 0x04]);
        path.extend_from_slice(&[0x24, o.config as u8]);
        if let Some(data) = &o.config_data {
            path.extend_from_slice(&[0x80, data.len().div_ceil(2) as u8]);
            path.extend_from_slice(data);
            if data.len() % 2 == 1 {
                path.push(0);
            }
        }
        path.extend_from_slice(&[0x2C, o.output as u8, 0x2C, o.input as u8]);
        let params = |kind: u8, size: u16| NetworkConnectionParameters { redundant_owner: false, connection_type: kind, priority: 0, variable_size: false, size };
        ForwardOpenRequest {
            priority_tick: 0x0A,
            timeout_ticks: 0x05,
            o_to_t_connection_id: 0,
            t_to_o_connection_id: 0x8000_0000 | o.serial as u32,
            connection_serial: o.serial,
            originator_vendor: 0x00FE,
            originator_serial: 0x0BADCAFE,
            connection_timeout_mult: o.multiplier,
            o_to_t_rpi_us: o.rpi_us,
            o_to_t_params: params(o.o_to_t_kind, o.o_to_t_size),
            t_to_o_rpi_us: o.rpi_us,
            t_to_o_params: params(o.t_to_o_kind, o.t_to_o_size),
            transport_type: o.transport,
            connection_path: path,
        }
    }

    /// Send a Forward_Open (through the Connection Manager, the originator's T→O endpoint in the
    /// protocol's item 0x8001); the reply's frame and envelope.
    fn forward_open(&mut self, o: &Open) -> (Vec<u8>, ethernetip_core::cpf::Envelope) {
        let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
        mr.extend(self.request(o).encode());
        let SocketAddr::V4(me) = self.udp.local_addr().unwrap() else { panic!() };
        let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
        let env = self.encap.rr(self.session, &mr, vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
        let reply = env.find(0x00B2).unwrap().data.clone();
        if reply[2] == 0 {
            self.serial = o.serial;
            self.t_to_o_id = 0x8000_0000 | o.serial as u32;
        }
        (reply, env)
    }

    /// A Forward_Open that must succeed: its decoded reply and where the adapter consumes.
    fn open(&mut self, adapter: &EnipHandle, o: &Open) -> (ForwardOpenResponse, SocketAddr) {
        let (reply, env) = self.forward_open(o);
        assert_eq!(&reply[..4], &[0xD4, 0x00, 0x00, 0x00], "Forward_Open refused: {reply:02X?}");
        let response = ForwardOpenResponse::decode(&reply[4..]).unwrap();
        // The adapter's I/O port is not the standard one here: its reply says where it is.
        let to = env.find(0x8000).map(|i| SocketAddr::V4(ethernetip_core::cpf::decode_sockaddr_in_v4(&i.data).unwrap())).unwrap();
        assert_eq!(to, adapter.io_addr);
        (response, to)
    }

    fn forward_close(&mut self, serial: u16) -> Vec<u8> {
        let mut path = vec![0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];
        let fc = ForwardCloseRequest { priority_tick: 0x0A, timeout_ticks: 0x05, connection_serial: serial, originator_vendor: 0x00FE, originator_serial: 0x0BADCAFE, connection_path: std::mem::take(&mut path) };
        let mut mr = vec![0x4E, 0x02, 0x20, 0x06, 0x24, 0x01];
        mr.extend(fc.encode());
        self.encap.cip(self.session, &mr)
    }

    /// The next produced frame, read by the independent codec.
    fn next_input(&self, run_idle: bool) -> ethernetip_connections::Frame {
        let mut buf = [0u8; 1500];
        let (n, _) = self.udp.recv_from(&mut buf).unwrap();
        ethernetip_connections::decode_frame(&buf[..n], run_idle).unwrap()
    }

    fn send_output(&self, to: SocketAddr, connection: u32, sequence: u32, count: u16, run: bool, data: &[u8]) {
        let frame = ethernetip_connections::encode_frame(&ethernetip_connections::Frame {
            connection_id: connection,
            sequence,
            cip_sequence: count,
            run_idle: Some(run),
            data: data.to_vec(),
        });
        self.udp.send_to(&frame, to).unwrap();
    }
}

/// The general status and the additional words of a reply frame.
fn status_of(reply: &[u8]) -> (u8, Vec<u16>) {
    let n = reply[3] as usize;
    (reply[2], (0..n).map(|i| u16::from_le_bytes([reply[4 + 2 * i], reply[5 + 2 * i]])).collect())
}

#[test]
fn the_configuration_reads_from_toml_with_its_defaults_and_refuses_what_cannot_serve() {
    let c = config("");
    assert_eq!(c, EnipConfig::default());
    assert_eq!((c.bind.as_str(), c.port, c.io_port, c.rpi_min_us, c.rpi_max_us), ("127.0.0.1", 44818, 2222, 1_000, 10_000_000));
    assert_eq!(c.identity, Identity { vendor_id: 0, device_type: 12, product_code: 0, revision: "1.1".into(), serial: 0, product_name: "veredas bench adapter".into() });
    let e = toml::from_str::<EnipConfig>("prot = 1").unwrap_err().to_string();
    assert!(e.contains("unknown field"), "{e}");
    let base = |rest: &str| format!("assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 0 }} ]\n{rest}");
    assert_eq!(refused("bind = \" \""), "ethernetip.bind is empty");
    assert_eq!(refused("identity = { revision = \"1\" }"), "ethernetip.identity.revision: `1` is not major.minor");
    assert_eq!(refused("identity = { revision = \"0.1\" }"), "ethernetip.identity.revision: `0.1`: a major revision is 1 to 127 and a minor 1 to 255");
    assert_eq!(refused("identity = { product_name = \"an adapter whose name runs past 32\" }"), "ethernetip.identity.product_name: at most 32 ASCII characters");
    assert_eq!(refused("rpi_min_us = 2000\nrpi_max_us = 1000"), "ethernetip: the RPI range 2000..=1000 us is empty");
    assert_eq!(refused("max_connections = 0"), "ethernetip: a limit of 0 lets nobody in");
    assert_eq!(refused("assemblies = [ { instance = 0, size = 1 } ]"), "ethernetip.assemblies[0]: instance 0 is the class, not an assembly");
    assert_eq!(refused("assemblies = [ { instance = 5, size = 1 }, { instance = 5, size = 2 } ]"), "ethernetip.assemblies[1]: instance 5 is declared twice");
    assert_eq!(refused(&base("connections = [ { config = 151, output = 150, input = 101 } ]")), "ethernetip.connections[0].input: no assembly 101");
    assert_eq!(refused(&base("connections = [ { config = 151, output = 150, input = 150 } ]")), "ethernetip.connections[0]: assembly 150 cannot be both consumed and produced");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0, type = \"bool\" } ]")), "ethernetip.points[0] (`a`): a bool names its bit");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0, bit = 8 } ]")), "ethernetip.points[0] (`a`): bit 8 is not 0 to 7");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0, bit = 1, type = \"u8\" } ]")), "ethernetip.points[0] (`a`): only a bool takes a bit");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 6, type = \"f32\" } ]")), "ethernetip.points[0] (`a`): a f32 at byte 6 runs past assembly 100's 8 byte(s)");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0, type = \"u16\" }, { name = \"b\", assembly = 100, byte = 1 } ]")), "ethernetip.points[1] (`b`): it overlaps point `a`");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0, bit = 3 }, { name = \"b\", assembly = 100, byte = 0, bit = 3 } ]")), "ethernetip.points[1] (`b`): it overlaps point `a`");
    assert!(validate(&config(&base("points = [ { name = \"a\", assembly = 100, byte = 0, bit = 3 }, { name = \"b\", assembly = 100, byte = 0, bit = 4 } ]"))).is_ok());
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0, type = \"i8\", value = \"200\" } ]")), "ethernetip.points[0] (`a`).value: `200` is not a i8");
}

/// The identity item a ListIdentity answers with, laid out as the protocol has it.
fn identity_item(addr: SocketAddr, status: u16) -> Vec<u8> {
    let SocketAddr::V4(v4) = addr else { panic!() };
    let mut body = vec![1, 0];
    body.extend_from_slice(&2u16.to_be_bytes());
    body.extend_from_slice(&v4.port().to_be_bytes());
    body.extend_from_slice(&v4.ip().octets());
    body.extend_from_slice(&[0; 8]);
    body.extend_from_slice(&9u16.to_le_bytes());
    body.extend_from_slice(&7u16.to_le_bytes());
    body.extend_from_slice(&3u16.to_le_bytes());
    body.extend_from_slice(&[2, 5]);
    body.extend_from_slice(&status.to_le_bytes());
    body.extend_from_slice(&305419896u32.to_le_bytes());
    body.push(8);
    body.extend_from_slice(b"bench io");
    body.push(3);
    let mut out = vec![1, 0, 0x0C, 0x00];
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    out.extend(body);
    out
}

#[test]
fn list_identity_answers_on_tcp_and_udp_with_the_configured_identity() {
    let adapter = start(&config(&device(41))).unwrap();
    let mut c = Encap::connect(adapter.addr);
    let (h, body) = c.ask(0x63, 0, &[]);
    assert_eq!((h.command, h.session_handle, h.status, h.sender_context, h.options), (0x63, 0, 0, *b"bench\x01\x02\x03", 0));
    assert_eq!(body, identity_item(adapter.addr, 0));
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    udp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    udp.send_to(&Encap::frame(0x63, 0, *b"udpquery", &[]), adapter.addr).unwrap();
    let mut buf = [0u8; 600];
    let (n, from) = udp.recv_from(&mut buf).unwrap();
    assert_eq!(from, adapter.addr);
    assert_eq!(&buf[12..20], b"udpquery");
    assert_eq!(buf[24..n].to_vec(), identity_item(adapter.addr, 0));
    // ListServices: one service, CIP over TCP and Class 1 over UDP; ListInterfaces: none.
    let (h, body) = c.ask(0x04, 0, &[]);
    assert_eq!(h.status, 0);
    let mut services = vec![1, 0, 0x00, 0x01, 20, 0, 1, 0, 0x20, 0x01];
    services.extend_from_slice(b"Communications\0\0");
    assert_eq!(body, services);
    let (h, body) = c.ask(0x64, 0, &[]);
    assert_eq!((h.status, body), (0, vec![0, 0]));
}

#[test]
fn a_session_is_registered_once_and_held_to_its_handle() {
    let adapter = start(&config(&format!("{}max_sessions = 1\n", device(42)))).unwrap();
    let mut c = Encap::connect(adapter.addr);
    // A request before any session: refused, the connection kept.
    let (h, _) = c.ask(0x6F, 0, &[0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(h.status, 0x64);
    // A version the adapter does not speak: refused with the one it does.
    let (h, body) = c.ask(0x65, 0, &[2, 0, 0, 0]);
    assert_eq!((h.status, h.session_handle, body), (0x69, 0, vec![1, 0, 0, 0]));
    let (h, body) = c.ask(0x65, 0, &[1, 0]);
    assert_eq!((h.status, body), (0x65, vec![1, 0]));
    let session = c.register();
    let (h, _) = c.ask(0x65, 0, &[1, 0, 0, 0]);
    assert_eq!((h.status, h.session_handle), (0x01, session), "a second registration on one connection");
    // Another handle than the session's: refused.
    let (h, _) = c.ask(0x6F, session + 1, &[0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(h.status, 0x64);
    // A command the adapter does not take (connected explicit messaging among them): 0x0001.
    for command in [0x0070u16, 0x0001, 0x00AA] {
        let (h, body) = c.ask(command, session, &[]);
        assert_eq!((h.command, h.status, body.len()), (command, 0x0001, 0), "command {command:#06x}");
    }
    // A SendRRData whose items are not a null address and unconnected data: incorrect data.
    let body = ethernetip_core::cpf::encode_envelope(0, 5, &[ethernetip_core::cpf::Item::new(0x00B2, vec![0x0E, 0x00])]);
    let (h, _) = c.ask(0x6F, session, &body);
    assert_eq!(h.status, 0x0003);
    let (h, _) = c.ask(0x6F, session, &[0, 0, 0, 0, 5, 0, 9, 0]);
    assert_eq!(h.status, 0x0003, "an item count past the bytes");
    // NOP: no answer; the next request is answered as the next.
    c.send(&Encap::frame(0x00, session, [0; 8], &[1, 2, 3]));
    let (h, _) = c.ask(0x63, 0, &[]);
    assert_eq!(h.command, 0x63);
    // The limit: a second connection may not register while the first holds its session.
    let mut d = Encap::connect(adapter.addr);
    let (h, _) = d.ask(0x65, 0, &[1, 0, 0, 0]);
    assert_eq!(h.status, 0x0002);
    // UnRegisterSession ends the connection, and frees the place.
    c.send(&Encap::frame(0x66, session, [0; 8], &[]));
    let mut b = [0u8; 1];
    assert_eq!(c.stream.read(&mut b).unwrap(), 0);
    assert!(wait(Duration::from_secs(5), || adapter.status().sessions == 0));
    let (h, _) = d.ask(0x65, 0, &[1, 0, 0, 0]);
    assert_eq!(h.status, 0);
    let s = adapter.status();
    assert_eq!((s.sessions, s.commands.get(&0x0065).copied()), (1, Some(6)));
}

#[test]
fn the_identity_object_answers_its_attributes_and_refuses_the_rest() {
    let adapter = start(&config(&device(43))).unwrap();
    let mut c = Encap::connect(adapter.addr);
    let s = c.register();
    let all = c.cip(s, &[0x01, 0x02, 0x20, 0x01, 0x24, 0x01]);
    let mut expected = vec![0x81, 0, 0, 0];
    expected.extend_from_slice(&[9, 0, 7, 0, 3, 0, 2, 5, 0, 0, 0x78, 0x56, 0x34, 0x12, 8]);
    expected.extend_from_slice(b"bench io");
    assert_eq!(all, expected);
    let single = |c: &mut Encap, attribute: u8| c.cip(s, &[0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, attribute]);
    let values: [&[u8]; 7] = [&[9, 0], &[7, 0], &[3, 0], &[2, 5], &[0, 0], &[0x78, 0x56, 0x34, 0x12], b"\x08bench io"];
    for (i, v) in values.iter().enumerate() {
        let r = single(&mut c, i as u8 + 1);
        assert_eq!(&r[..4], &[0x8E, 0, 0, 0], "attribute {}", i + 1);
        assert_eq!(&r[4..], *v, "attribute {}", i + 1);
    }
    assert_eq!(status_of(&single(&mut c, 8)), (0x14, vec![]));
    assert_eq!(status_of(&c.cip(s, &[0x10, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01, 0x00, 0x00])), (0x0E, vec![]), "the vendor is not settable");
    assert_eq!(status_of(&c.cip(s, &[0x0E, 0x03, 0x20, 0x01, 0x24, 0x00, 0x30, 0x01])), (0x00, vec![]), "the class's revision");
    assert_eq!(status_of(&c.cip(s, &[0x0E, 0x03, 0x20, 0x01, 0x24, 0x02, 0x30, 0x01])), (0x05, vec![]), "no second instance");
    assert_eq!(status_of(&c.cip(s, &[0x4B, 0x02, 0x20, 0x01, 0x24, 0x01])), (0x08, vec![]), "a service it does not offer");
    assert_eq!(status_of(&c.cip(s, &[0x0E, 0x02, 0x20, 0x77, 0x24, 0x01])), (0x05, vec![]), "a class it does not hold");
    assert_eq!(status_of(&c.cip(s, &[0x0E, 0x02, 0x20, 0x01, 0xE0, 0x01])), (0x04, vec![1]), "a segment it cannot read, its word named");
    assert_eq!(status_of(&c.cip(s, &[0x0E, 0x09, 0x20])), (0x13, vec![]), "a path longer than the request");
    // The Identity's status word owns bit 0 while a connection is open.
    let mut o = Originator::connect(&adapter);
    o.open(&adapter, &open_for(4, 8));
    assert_eq!(&single(&mut c, 5)[4..], &[1, 0]);
}

#[test]
fn the_assembly_object_reads_and_writes_the_data_the_plant_side_holds() {
    let adapter = start(&config(&device(44))).unwrap();
    let mut c = Encap::connect(adapter.addr);
    let s = c.register();
    let get = |c: &mut Encap, inst: u8, attr: u8| c.cip(s, &[0x0E, 0x03, 0x20, 0x04, 0x24, inst, 0x30, attr]);
    let set = |c: &mut Encap, inst: u8, data: &[u8]| {
        let mut r = vec![0x10, 0x03, 0x20, 0x04, 0x24, inst, 0x30, 0x03];
        r.extend_from_slice(data);
        c.cip(s, &r)
    };
    // The input assembly as the points' initial values left it: speed 12.5 at byte 4.
    let mut input = vec![0u8; 8];
    input[4..8].copy_from_slice(&12.5f32.to_le_bytes());
    assert_eq!(get(&mut c, 100, 3), [vec![0x8E, 0, 0, 0], input.clone()].concat());
    assert_eq!(get(&mut c, 100, 4), vec![0x8E, 0, 0, 0, 8, 0]);
    adapter.set("running", "true").unwrap();
    adapter.set_value("speed", Value::F32(-3.0)).unwrap();
    input[0] = 0b10;
    input[4..8].copy_from_slice(&(-3.0f32).to_le_bytes());
    assert_eq!(get(&mut c, 100, 3)[4..], input[..], "the plant side's set, read next");
    // The output assembly written whole lands where the plant side reads it.
    assert_eq!(set(&mut c, 150, &[0x01, 0x00, 0x34, 0x12]), vec![0x90, 0, 0, 0]);
    assert_eq!((adapter.get("start").unwrap(), adapter.get("setpoint").unwrap()), (Value::Bool(true), Value::U16(0x1234)));
    assert_eq!(adapter.assembly(150).unwrap(), [0x01, 0x00, 0x34, 0x12]);
    assert_eq!(status_of(&set(&mut c, 150, &[1, 2, 3])), (0x13, vec![]));
    assert_eq!(status_of(&set(&mut c, 150, &[1, 2, 3, 4, 5])), (0x15, vec![]));
    assert_eq!(adapter.assembly(150).unwrap(), [0x01, 0x00, 0x34, 0x12], "neither refused write landed");
    assert_eq!(status_of(&set(&mut c, 100, &[0; 8])), (0x0E, vec![]), "an assembly the adapter produces");
    assert_eq!(status_of(&get(&mut c, 100, 5)), (0x14, vec![]));
    assert_eq!(status_of(&get(&mut c, 99, 3)), (0x05, vec![]));
    // While a connection consumes the output assembly, an explicit write to it is a conflict.
    let mut o = Originator::connect(&adapter);
    o.open(&adapter, &open_for(4, 8));
    assert_eq!(status_of(&set(&mut c, 150, &[0; 4])), (0x0C, vec![]));
    // The plant side by bytes, and its refusals.
    assert_eq!(adapter.set_assembly(100, &[0; 3]).unwrap_err().to_string(), "assembly 100 holds 8 byte(s), not 3");
    assert_eq!(adapter.assembly(7).unwrap_err().to_string(), "no assembly 7");
    assert_eq!(adapter.set_value("speed", Value::U16(1)).unwrap_err().to_string(), "point `speed` is f32, not u16");
    assert_eq!(adapter.set("speed", "fast").unwrap_err().to_string(), "point `speed`: `fast` is not an f32");
    assert_eq!(adapter.get("nothing").unwrap_err().to_string(), "no point `nothing`");
}

#[test]
fn an_unconnected_send_is_answered_when_its_route_ends_here() {
    let adapter = start(&config(&device(45))).unwrap();
    let mut c = Encap::connect(adapter.addr);
    let s = c.register();
    let inner = [0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01];
    let wrapped = |route: &[u8]| {
        let mut r = vec![0x52, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        r.extend_from_slice(&(inner.len() as u16).to_le_bytes());
        r.extend_from_slice(&inner);
        r.push((route.len() / 2) as u8);
        r.push(0);
        r.extend_from_slice(route);
        r
    };
    // An empty route, or the backplane's slot 0: the embedded request's own reply.
    assert_eq!(c.cip(s, &wrapped(&[])), vec![0x8E, 0, 0, 0, 9, 0]);
    assert_eq!(c.cip(s, &wrapped(&[0x01, 0x00])), vec![0x8E, 0, 0, 0, 9, 0]);
    // Any other route goes nowhere: the Unconnected_Send's own failure.
    let r = c.cip(s, &wrapped(&[0x01, 0x02]));
    assert_eq!((r[0], status_of(&r)), (0xD2, (0x01, vec![0x0312])));
}

#[test]
fn a_class_1_connection_produces_at_its_rpi_and_consumes_what_its_originator_runs() {
    let adapter = start(&config(&device(46))).unwrap();
    let mut o = Originator::connect(&adapter);
    let open = open_for(4, 8);
    let (reply, to) = o.open(&adapter, &open);
    assert_eq!(
        (reply.t_to_o_connection_id, reply.connection_serial, reply.originator_vendor, reply.originator_serial, reply.o_to_t_actual_rpi_us, reply.t_to_o_actual_rpi_us),
        (0x8000_1234, 0x1234, 0x00FE, 0x0BADCAFE, 20_000, 20_000)
    );
    assert!(reply.app_reply.is_empty());
    let o_to_t = reply.o_to_t_connection_id;
    // Produced: the input assembly, modeless, to the originator's socket, at its RPI.
    let mut input = vec![0u8; 8];
    input[4..8].copy_from_slice(&12.5f32.to_le_bytes());
    let first = o.next_input(false);
    assert_eq!((first.connection_id, first.run_idle, first.data.clone()), (0x8000_1234, None, input.clone()));
    let mut frames = vec![first];
    while frames.len() < 50 {
        frames.push(o.next_input(false));
    }
    // At its RPI on the adapter's own clock (re-based 2026-12-10: 45 to 56 frames in a second of
    // the test's clock failed by the machine; 2026-12-12: no window of the test's clock at all):
    // every slot since the open produced or skipped once by the last production pass, so the first
    // frame is the open's own slot and no slot has two; every frame received was counted produced.
    // The pace, every slot produced, is a quiet host's: `class_1_production_keeps_its_rpi_on_a_quiet_host`.
    let c = adapter.status().connections[0].clone();
    let slots = (c.served_us - c.opened_us) / u64::from(c.t_to_o_rpi_us) + 1;
    assert_eq!(c.produced + c.produce_skipped, slots, "{c:?}");
    assert!(frames.len() as u64 <= c.produced, "{} frames received: {c:?}", frames.len());
    for w in frames.windows(2) {
        assert_eq!((w[1].sequence, w[1].cip_sequence), (w[0].sequence.wrapping_add(1), w[0].cip_sequence.wrapping_add(1)), "each frame counted on");
    }
    // The plant side's set is in the next frames.
    adapter.set_value("speed", Value::F32(99.0)).unwrap();
    let mut seen = false;
    for _ in 0..10 {
        if o.next_input(false).data[4..8] == 99.0f32.to_le_bytes() {
            seen = true;
            break;
        }
    }
    assert!(seen, "the plant side's value produced");
    // Consumed: a run frame's data lands in the output assembly.
    o.send_output(to, o_to_t, 1, 1, true, &[0x01, 0x00, 0x34, 0x12]);
    assert!(wait(Duration::from_secs(5), || adapter.get("setpoint").unwrap() == Value::U16(0x1234)));
    assert_eq!(adapter.get("start").unwrap(), Value::Bool(true));
    // The same sequence count again is no new data; an idle frame keeps the outputs as they are.
    o.send_output(to, o_to_t, 2, 1, true, &[0x00, 0x00, 0x99, 0x99]);
    o.send_output(to, o_to_t, 3, 2, false, &[0x00, 0x00, 0x77, 0x77]);
    assert!(wait(Duration::from_secs(5), || adapter.status().connections[0].consumed == 3));
    assert_eq!(adapter.assembly(150).unwrap(), [0x01, 0x00, 0x34, 0x12]);
    assert_eq!(adapter.status().connections[0].run, Some(false));
    o.send_output(to, o_to_t, 4, 3, true, &[0x00, 0x00, 0x01, 0x00]);
    assert!(wait(Duration::from_secs(5), || adapter.get("setpoint").unwrap() == Value::U16(1)));
    assert_eq!(adapter.status().connections[0].run, Some(true));
    // A frame of the wrong size, or for no connection, is stray and changes nothing.
    o.send_output(to, o_to_t, 5, 4, true, &[0xFF; 5]);
    o.send_output(to, 0xDEAD, 6, 5, true, &[0xFF; 4]);
    assert!(wait(Duration::from_secs(5), || adapter.status().stray_frames == 2));
    assert_eq!(adapter.get("setpoint").unwrap(), Value::U16(1));
    // Forward_Close: closed, produced no more; a second close finds nothing.
    let r = o.forward_close(0x1234);
    let closed = vec![0xCE, 0, 0, 0, 0x34, 0x12, 0xFE, 0x00, 0xFE, 0xCA, 0xAD, 0x0B, 0, 0];
    assert_eq!(r, closed);
    std::thread::sleep(Duration::from_millis(100));
    let mut buf = [0u8; 600];
    o.udp.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    while o.udp.recv_from(&mut buf).is_ok() {}
    o.udp.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    assert!(o.udp.recv_from(&mut buf).is_err(), "nothing produced after the close");
    let r = o.forward_close(0x1234);
    assert_eq!(status_of(&r), (0x01, vec![0x0107]));
    let s = adapter.status();
    assert_eq!((s.connections.len(), s.closed, s.timed_out), (0, 1, 0));
}

/// The last connection the adapter's watchdog closed: the silence it allowed, exactly, and a close
/// no sooner, both on the adapter's own clock (re-based 2026-12-10: the test's own clock failed by
/// the machine; how soon after its timeout the watchdog closes is `a_silent_connection_closes_promptly_on_a_quiet_host`'s).
fn closed_by_silence(s: &EnipStatus, first_frame: bool, waited_us: u64) {
    let last = s.silenced.back().unwrap_or_else(|| panic!("no connection closed by its silence: {s:?}"));
    assert_eq!((last.first_frame, last.waited_us), (first_frame, waited_us), "the silence allowed: {last:?}");
    assert!(last.silent_us >= last.waited_us, "closed before its timeout, on the adapter's clock: {last:?}");
}

/// An open whose T→O RPI is not its O→T RPI: the adapter's O→T id, and where its outputs go.
fn open_unequal(o: &mut Originator, o_to_t_us: u32, t_to_o_us: u32, multiplier: u8) -> (u32, SocketAddr) {
    let mut req = o.request(&Open { rpi_us: o_to_t_us, multiplier, ..open_for(4, 8) });
    req.t_to_o_rpi_us = t_to_o_us;
    let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
    mr.extend(req.encode());
    let SocketAddr::V4(me) = o.udp.local_addr().unwrap() else { panic!() };
    let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
    let env = o.encap.rr(o.session, &mr, vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
    let reply = env.find(0x00B2).unwrap().data.clone();
    assert_eq!(reply[2], 0, "{reply:02X?}");
    let to = env.find(0x8000).map(|i| SocketAddr::V4(ethernetip_core::cpf::decode_sockaddr_in_v4(&i.data).unwrap())).unwrap();
    (u32::from_le_bytes(reply[4..8].try_into().unwrap()), to)
}

#[test]
fn a_silent_connection_closes_promptly_on_a_quiet_host() {
    // Timed (the runner's `timed` group): how soon after its timeout the watchdog closes, which only
    // a quiet host holds. Measured on the adapter's own clock: the silence it had when it closed,
    // within 20 ms of the 40 ms it allowed. Its T→O RPI is a second, so no production pass comes
    // before the deadline and wakes the loop for it (2026-12-12: at 10 ms a pass did): the watchdog
    // wakes at the deadline itself.
    let adapter = start(&config(&device(46))).unwrap();
    let mut o = Originator::connect(&adapter);
    let (id, to) = open_unequal(&mut o, 10_000, 1_000_000, 0);
    o.send_output(to, id, 1, 1, true, &[0; 4]);
    assert!(wait(Duration::from_secs(5), || adapter.status().timed_out == 1));
    let s = adapter.status();
    closed_by_silence(&s, false, 40_000);
    let last = s.silenced.back().unwrap();
    assert!(last.silent_us < last.waited_us + 20_000, "closed {} us after its timeout: {last:?}", last.silent_us - last.waited_us);
}

#[test]
fn class_1_production_keeps_its_rpi_on_a_quiet_host() {
    // Timed (the runner's `timed` group): the pace, which only a quiet host holds; a loaded one may
    // make a pass late and skip slots, as the record says. On the adapter's own clock, a second at a
    // T→O RPI of 10 ms (its O→T 50 ms): every slot since the open produced and none skipped, so the
    // loop wakes at each slot's time, at the T→O RPI.
    let adapter = start(&config(&device(54))).unwrap();
    let mut o = Originator::connect(&adapter);
    open_unequal(&mut o, 50_000, 10_000, 0);
    o.next_input(false);
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(1) {
        o.next_input(false);
    }
    let c = adapter.status().connections[0].clone();
    let slots = (c.served_us - c.opened_us) / u64::from(c.t_to_o_rpi_us) + 1;
    assert_eq!((c.t_to_o_rpi_us, c.produced, c.produce_skipped), (10_000, slots, 0), "{c:?}");
    assert!(slots >= 100, "{slots} slots in a second: {c:?}");
}

#[test]
fn a_connection_whose_originator_falls_silent_is_closed_at_its_timeout() {
    let adapter = start(&config(&device(47))).unwrap();
    let mut o = Originator::connect(&adapter);
    // 10 ms RPI, multiplier 0: a timeout of 40 ms once frames have come.
    let open = Open { rpi_us: 10_000, multiplier: 0, ..open_for(4, 8) };
    let (reply, to) = o.open(&adapter, &open);
    for i in 0..10u32 {
        o.send_output(to, reply.o_to_t_connection_id, i, i as u16, true, &[0; 4]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(wait(Duration::from_secs(5), || adapter.status().timed_out == 1));
    closed_by_silence(&adapter.status(), false, 40_000);
    let s = adapter.status();
    assert_eq!((s.connections.len(), s.closed), (0, 1));
    // The output is free again: a new connection opens.
    o.open(&adapter, &Open { serial: 0x2222, ..open_for(4, 8) });
}

#[test]
fn every_forward_open_the_adapter_cannot_honour_is_refused_with_its_status() {
    let text = format!("{}max_connections = 2\nassemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 3 }}, {{ instance = 152, size = 2 }}, {{ instance = 101, size = 2 }} ]\nconnections = [ {{ config = 151, output = 150, input = 100 }}, {{ config = 151, output = 152, input = 101 }}, {{ config = 151, output = 101, input = 100 }} ]\n",
        device(48).replace("assemblies = [ { instance = 100, size = 8 }, { instance = 150, size = 4 }, { instance = 151, size = 2 } ]\n", "").replace("connections = [ { config = 151, output = 150, input = 100 } ]\n", ""));
    let adapter = start(&config(&text)).unwrap();
    let mut o = Originator::connect(&adapter);
    let base = open_for(4, 8);
    let refuse = |o: &mut Originator, open: &Open| -> Vec<u16> {
        let (r, _) = o.forward_open(open);
        let (general, additional) = status_of(&r);
        assert_eq!((r[0], general), (0xD4, 0x01), "{r:02X?}");
        // The originator's triple and a remaining path size of 0, after the status words.
        let at = 4 + 2 * additional.len();
        let mut triple = open.serial.to_le_bytes().to_vec();
        triple.extend_from_slice(&[0xFE, 0x00, 0xFE, 0xCA, 0xAD, 0x0B, 0, 0]);
        assert_eq!(&r[at..], &triple[..], "{r:02X?}");
        additional
    };
    // Sizes: the protocol's count the 16-bit sequence count (and the run/idle header where the
    // direction has one); a size without them is refused, the size wanted beside the status.
    assert_eq!(refuse(&mut o, &Open { o_to_t_size: 4 + 4, ..base.clone() }), [0x0127, 10]);
    assert_eq!(refuse(&mut o, &Open { t_to_o_size: 8, ..base.clone() }), [0x0128, 10]);
    assert_eq!(refuse(&mut o, &Open { transport: 0x03, ..base.clone() }), [0x0103], "class 3");
    assert_eq!(refuse(&mut o, &Open { transport: 0x11, ..base.clone() }), [0x0103], "change of state");
    assert_eq!(refuse(&mut o, &Open { t_to_o_kind: 1, ..base.clone() }), [0x0108], "a multicast T->O");
    assert_eq!(refuse(&mut o, &Open { o_to_t_kind: 0, ..base.clone() }), [0x0108], "a null O->T");
    assert_eq!(refuse(&mut o, &Open { config: 152, ..base.clone() }), [0x0129]);
    assert_eq!(refuse(&mut o, &Open { output: 152, input: 100, ..base.clone() }), [0x012B], "152 consumed, but with 101 only");
    assert_eq!(refuse(&mut o, &Open { output: 100, ..base.clone() }), [0x012A]);
    assert_eq!(refuse(&mut o, &Open { config_data: Some(vec![1, 2]), ..base.clone() }), [0x0126, 3]);
    assert_eq!(refuse(&mut o, &Open { rpi_us: 500, ..base.clone() }), [0x0111]);
    assert_eq!(refuse(&mut o, &Open { rpi_us: 10_000_001, ..base.clone() }), [0x0111]);
    // The electronic key: vendor, device type, product code, revision (the compatibility bit
    // takes any minor up to the device's).
    let key = |vendor: u16, device: u16, product: u16, major: u8, minor: u8| {
        let mut k = [0x34, 0x04, 0, 0, 0, 0, 0, 0, major, minor];
        k[2..4].copy_from_slice(&vendor.to_le_bytes());
        k[4..6].copy_from_slice(&device.to_le_bytes());
        k[6..8].copy_from_slice(&product.to_le_bytes());
        Some(k)
    };
    assert_eq!(refuse(&mut o, &Open { key: key(8, 7, 3, 2, 5), ..base.clone() }), [0x0114]);
    assert_eq!(refuse(&mut o, &Open { key: key(9, 7, 4, 2, 5), ..base.clone() }), [0x0114]);
    assert_eq!(refuse(&mut o, &Open { key: key(9, 6, 3, 2, 5), ..base.clone() }), [0x0115]);
    assert_eq!(refuse(&mut o, &Open { key: key(9, 7, 3, 3, 5), ..base.clone() }), [0x0116]);
    assert_eq!(refuse(&mut o, &Open { key: key(9, 7, 3, 2, 4), ..base.clone() }), [0x0116], "exact: the minor must match");
    assert_eq!(refuse(&mut o, &Open { key: key(9, 7, 3, 0x82, 6), ..base.clone() }), [0x0116], "compatible: a minor past the device's");
    let accepted = |o: &mut Originator, open: &Open| {
        let (r, _) = o.forward_open(open);
        assert_eq!(&r[..4], &[0xD4, 0, 0, 0], "{r:02X?}");
        o.forward_close(open.serial);
    };
    accepted(&mut o, &Open { key: key(9, 7, 3, 0x82, 4), ..base.clone() });
    accepted(&mut o, &Open { key: key(0, 0, 0, 0, 0), ..base.clone() });
    accepted(&mut o, &Open { config_data: Some(vec![7, 8, 9]), ..base.clone() });
    assert_eq!(adapter.assembly(151).unwrap(), [7, 8, 9], "the configuration data written to its assembly");
    // A triple already open; an output already owned; the connection limit.
    o.open(&adapter, &base);
    assert_eq!(refuse(&mut o, &base), [0x0100]);
    assert_eq!(refuse(&mut o, &Open { serial: 0x1235, ..base.clone() }), [0x0106]);
    let mut p = Originator::connect(&adapter);
    p.open(&adapter, &Open { output: 152, input: 101, o_to_t_size: 2 + 6, t_to_o_size: 2 + 2, serial: 0x0001, ..base.clone() });
    let (r, _) = p.forward_open(&Open { output: 101, input: 100, o_to_t_size: 2 + 6, serial: 0x0002, ..base.clone() });
    assert_eq!(status_of(&r), (0x01, vec![0x0113]));
    let s = adapter.status();
    assert_eq!(s.refused_opens.get(&0x0116), Some(&3));
    assert_eq!(s.connections.len(), 2);
}

#[test]
fn the_crate_s_own_scanner_leaves_the_sequence_count_out_and_is_refused_for_it() {
    // `ethernetip-connections` 0.1.1's scanner states a connection's size without the 16-bit
    // sequence count; an adapter that holds to the protocol refuses it, naming the size it wants.
    let adapter = start(&config(&device(49))).unwrap();
    let addr = adapter.addr;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let e = rt
        .block_on(ethernetip_connections::open_scanner_connection(ethernetip_connections::ScannerConfig::new(
            addr,
            ethernetip_connections::AssemblyRegistry::new(),
            151,
            150,
            100,
            4,
            8,
        )))
        .err()
        .expect("refused");
    assert!(matches!(e, ethernetip_core::EipError::Cip { status: 0x01, .. }), "{e:?}");
    assert_eq!(adapter.status().refused_opens.get(&0x0127), Some(&1));
}

#[test]
fn the_knobs_stall_production_silence_the_sessions_and_restart_the_device() {
    let adapter = start(&config(&device(50))).unwrap();
    let mut o = Originator::connect(&adapter);
    let (reply, to) = o.open(&adapter, &open_for(4, 8));
    o.next_input(false);
    // Production stalled: the originator's inputs fall silent; on again, they come.
    adapter.set_producing(false);
    std::thread::sleep(Duration::from_millis(60));
    let mut buf = [0u8; 600];
    o.udp.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
    while o.udp.recv_from(&mut buf).is_ok() {}
    o.udp.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    assert!(o.udp.recv_from(&mut buf).is_err(), "no frame while production is stalled");
    adapter.set_producing(true);
    o.udp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    o.next_input(false);
    // Silent: no encapsulation request answered, the connection kept; Class 1 runs on.
    adapter.set_silent(true);
    o.encap.send(&Encap::frame(0x63, 0, [0; 8], &[]));
    o.encap.stream.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
    let mut b = [0u8; 1];
    assert!(o.encap.stream.read(&mut b).is_err(), "no answer while silent");
    o.next_input(false);
    adapter.set_silent(false);
    o.encap.stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let (h, _) = o.encap.ask(0x63, 0, &[]);
    assert_eq!(h.command, 0x63);
    // Restart: every session's connection and every Class 1 connection closed; it listens on.
    o.send_output(to, reply.o_to_t_connection_id, 1, 1, true, &[0; 4]);
    adapter.restart();
    assert_eq!(o.encap.stream.read(&mut b).unwrap_or(0), 0, "the session's connection closed");
    let s = adapter.status();
    assert_eq!((s.connections.len(), s.tcp_connections), (0, 0));
    let mut again = Originator::connect(&adapter);
    again.open(&adapter, &Open { serial: 0x3333, ..open_for(4, 8) });
}

#[test]
fn stopping_closes_everything_and_frees_every_port() {
    let adapter = start(&config(&device(51))).unwrap();
    let (addr, io) = (adapter.addr, adapter.io_addr);
    let mut o = Originator::connect(&adapter);
    o.open(&adapter, &open_for(4, 8));
    adapter.stop();
    let mut b = [0u8; 1];
    assert_eq!(o.encap.stream.read(&mut b).unwrap_or(0), 0);
    assert!(std::net::TcpListener::bind(addr).is_ok(), "the encapsulation port, TCP");
    assert!(UdpSocket::bind(addr).is_ok(), "the encapsulation port, UDP");
    assert!(UdpSocket::bind(io).is_ok(), "the Class 1 port");
    // A port taken is refused by name, before anything else binds.
    let taken = std::net::TcpListener::bind("127.0.0.52:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let e = start(&config(&format!("bind = \"127.0.0.52\"\nport = {port}\nio_port = 0\n"))).unwrap_err();
    assert!(e.to_string().starts_with(&format!("bind 127.0.0.52:{port} (tcp): ")), "{e}");
}

/// A capture of `segments` (true: from the originator) as one TCP conversation to port 44818, and
/// `datagrams` as UDP to and from port 2222, for the dissectors.
fn capture(segments: &[(bool, Vec<u8>)], datagrams: &[(bool, Vec<u8>)]) -> Vec<Vec<u8>> {
    fn sum(b: &[u8]) -> u16 {
        let mut s: u32 = b.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]) as u32).sum();
        while s > 0xFFFF {
            s = (s & 0xFFFF) + (s >> 16);
        }
        !(s as u16)
    }
    fn ip(src: [u8; 4], dst: [u8; 4], proto: u8, payload: &[u8]) -> Vec<u8> {
        let mut h = vec![0x45, 0, 0, 0, 0, 1, 0, 0, 64, proto, 0, 0];
        h[2..4].copy_from_slice(&((20 + payload.len()) as u16).to_be_bytes());
        h.extend_from_slice(&src);
        h.extend_from_slice(&dst);
        let c = sum(&h);
        h[10..12].copy_from_slice(&c.to_be_bytes());
        let mut f = vec![0x02, 0, 0, 0, 0, 2, 0x02, 0, 0, 0, 0, 1, 0x08, 0x00];
        f.extend(h);
        f.extend_from_slice(payload);
        f
    }
    /// A TCP segment between `ends` (address and port each side), its checksum over the pseudo
    /// header.
    fn tcp(ends: (([u8; 4], u16), ([u8; 4], u16)), seq: u32, ack: u32, flags: u8, data: &[u8]) -> Vec<u8> {
        let ((src, sp), (dst, dp)) = ends;
        let mut t = Vec::new();
        t.extend_from_slice(&sp.to_be_bytes());
        t.extend_from_slice(&dp.to_be_bytes());
        t.extend_from_slice(&seq.to_be_bytes());
        t.extend_from_slice(&ack.to_be_bytes());
        t.extend_from_slice(&[0x50, flags, 0xFF, 0xFF, 0, 0, 0, 0]);
        t.extend_from_slice(data);
        let mut pseudo = Vec::new();
        pseudo.extend_from_slice(&src);
        pseudo.extend_from_slice(&dst);
        pseudo.extend_from_slice(&[0, 6]);
        pseudo.extend_from_slice(&(t.len() as u16).to_be_bytes());
        pseudo.extend_from_slice(&t);
        let c = sum(&pseudo);
        t[16..18].copy_from_slice(&c.to_be_bytes());
        ip(src, dst, 6, &t)
    }
    let (a, b) = ([10, 0, 0, 1], [10, 0, 0, 2]);
    let (mut sa, mut sb) = (1000u32, 5000u32);
    let (o, t) = ((a, 40000), (b, 44818));
    let mut out = vec![tcp((o, t), sa - 1, 0, 0x02, &[]), tcp((t, o), sb - 1, sa, 0x12, &[]), tcp((o, t), sa, sb, 0x10, &[])];
    for (from_originator, data) in segments {
        if *from_originator {
            out.push(tcp((o, t), sa, sb, 0x18, data));
            sa += data.len() as u32;
        } else {
            out.push(tcp((t, o), sb, sa, 0x18, data));
            sb += data.len() as u32;
        }
    }
    for (from_originator, data) in datagrams {
        let (src, dst) = if *from_originator { (a, b) } else { (b, a) };
        let mut u = Vec::new();
        u.extend_from_slice(&2222u16.to_be_bytes());
        u.extend_from_slice(&2222u16.to_be_bytes());
        u.extend_from_slice(&((8 + data.len()) as u16).to_be_bytes());
        u.extend_from_slice(&[0, 0]);
        u.extend_from_slice(data);
        out.push(ip(src, dst, 17, &u));
    }
    out
}

fn tshark() -> PathBuf {
    let candidates: Vec<PathBuf> = [
        std::env::var_os("VEREDAS_TSHARK").map(PathBuf::from),
        std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/opt/wireshark/tshark")),
        Some(PathBuf::from("tshark")),
    ]
    .into_iter()
    .flatten()
    .collect();
    for c in &candidates {
        if Command::new(c).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return c.clone();
        }
    }
    panic!("the dissectors are this test's second reading of the standard, and no tshark runs here: tried {candidates:?}; set VEREDAS_TSHARK or extract tshark into ~/.local/opt/wireshark");
}

/// Every packet's layers as the dissectors read them (`-T ek`).
fn dissect(frames: &[Vec<u8>]) -> Vec<Json> {
    // A folder of each call's own: tests run as threads of one process under `cargo test`.
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("veredas-enip-dissect-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("conversation.pcap");
    let mut pcap = Vec::new();
    pcap.extend_from_slice(&0xa1b2_c3d4u32.to_le_bytes());
    pcap.extend_from_slice(&2u16.to_le_bytes());
    pcap.extend_from_slice(&4u16.to_le_bytes());
    pcap.extend_from_slice(&[0; 8]);
    pcap.extend_from_slice(&65535u32.to_le_bytes());
    pcap.extend_from_slice(&1u32.to_le_bytes());
    for (i, f) in frames.iter().enumerate() {
        pcap.extend_from_slice(&(1_700_000_000u32 + i as u32).to_le_bytes());
        pcap.extend_from_slice(&0u32.to_le_bytes());
        pcap.extend_from_slice(&(f.len() as u32).to_le_bytes());
        pcap.extend_from_slice(&(f.len() as u32).to_le_bytes());
        pcap.extend_from_slice(f);
    }
    std::fs::write(&file, pcap).unwrap();
    let out = Command::new(tshark()).arg("-n").arg("-r").arg(&file).args(["-T", "ek"]).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(out.status.success(), "tshark: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().lines().filter(|l| !l.starts_with("{\"index\"")).map(|l| serde_json::from_str::<Json>(l).unwrap()["layers"].clone()).collect()
}

fn values(v: &Json, key: &str, out: &mut Vec<String>) {
    match v {
        Json::Object(map) => {
            for (k, x) in map {
                if k == key {
                    match x {
                        Json::Array(items) => out.extend(items.iter().map(|i| i.as_str().map(String::from).unwrap_or_else(|| i.to_string()))),
                        other => out.push(other.as_str().map(String::from).unwrap_or_else(|| other.to_string())),
                    }
                } else {
                    values(x, key, out);
                }
            }
        }
        Json::Array(items) => items.iter().for_each(|x| values(x, key, out)),
        _ => {}
    }
}

fn field(layers: &Json, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    values(layers, key, &mut out);
    out
}

/// What the dissectors complained of: a malformed packet, or expert information at warning or
/// error severity.
fn complaints(layers: &Json) -> Vec<String> {
    let mut out = Vec::new();
    if !layers["_ws_malformed"].is_null() {
        out.push(format!("malformed: {}", layers["_ws_malformed"]));
    }
    for sev in field(layers, "_ws_expert_severity") {
        if sev.parse::<u64>().unwrap_or(0) >= 6_291_456 {
            out.push(format!("expert at severity {sev}: {layers}"));
        }
    }
    out
}

#[test]
fn the_dissectors_read_a_whole_conversation_as_the_protocol_has_it() {
    let adapter = start(&config(&device(53))).unwrap();
    let mut o = Originator::connect(&adapter);
    o.encap.ask(0x63, 0, &[]);
    o.encap.cip(o.session, &[0x01, 0x02, 0x20, 0x01, 0x24, 0x01]);
    o.encap.cip(o.session, &[0x0E, 0x03, 0x20, 0x04, 0x24, 100, 0x30, 0x03]);
    let (reply, to) = o.open(&adapter, &open_for(4, 8));
    let mut datagrams = Vec::new();
    for i in 0..3u32 {
        let frame = ethernetip_connections::encode_frame(&ethernetip_connections::Frame {
            connection_id: reply.o_to_t_connection_id,
            sequence: i,
            cip_sequence: i as u16,
            run_idle: Some(true),
            data: vec![1, 0, 0x34, 0x12],
        });
        o.udp.send_to(&frame, to).unwrap();
        datagrams.push((true, frame));
        let mut buf = [0u8; 600];
        let (n, _) = o.udp.recv_from(&mut buf).unwrap();
        datagrams.push((false, buf[..n].to_vec()));
    }
    o.forward_close(0x1234);
    // The register's request is in the log too: the whole TCP conversation, then the datagrams.
    let packets = dissect(&capture(&o.encap.log, &datagrams));
    let enip: Vec<&Json> = packets.iter().filter(|p| !p["enip"].is_null()).collect();
    assert_eq!(enip.len(), o.encap.log.len() + datagrams.len(), "every frame read as EtherNet/IP");
    for p in &packets {
        assert_eq!(complaints(p), Vec::<String>::new());
    }
    let all = |key: &str| packets.iter().flat_map(|p| field(p, key)).collect::<Vec<_>>();
    assert_eq!(all("enip_enip_lir_vendor"), ["9"]);
    assert_eq!(all("enip_enip_lir_devtype"), ["7"]);
    assert_eq!(all("enip_enip_lir_prodcode"), ["3"]);
    assert_eq!(all("enip_enip_lir_serial"), ["305419896"], "0x12345678, as the dissector's EK output writes numbers");
    assert_eq!(all("enip_enip_lir_name"), ["bench io"]);
    // The Forward_Open as the dissector reads it: the sizes, the RPIs, the connection points.
    assert_eq!(all("cipcm_cip_cm_fwo_consize"), ["10", "10"]);
    assert_eq!(all("cipcm_cip_cm_otrpi"), ["20000"]);
    assert_eq!(all("cipcm_cip_cm_ot_connid").last(), Some(&reply.o_to_t_connection_id.to_string()));
    let statuses = all("cip_cip_genstat");
    assert!(!statuses.is_empty() && statuses.iter().all(|g| g == "0"), "{statuses:?}");
}

#[test]
fn the_documented_adapter_runs_from_its_bench_file() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/bench-schema.md")).unwrap().replace("\r\n", "\n");
    let mut rest = text.as_str();
    let mut blocks = Vec::new();
    while let Some(start) = rest.find("```toml\n") {
        let body = &rest[start + 8..];
        let end = body.find("```").unwrap();
        blocks.push(body[..end].to_string());
        rest = &body[end + 3..];
    }
    let block = blocks.into_iter().find(|b| b.contains("[[ethernetip]]")).expect("the reference's EtherNet/IP example");
    let text = block.replace("port = 44818", "port = 0").replace("io_port = 2222", "io_port = 0").replace("bind = \"127.0.0.1\"", "bind = \"127.0.0.54\"");
    let spec = veredas_maquinar::bench::load(&text, Path::new(".")).unwrap();
    let plant = veredas_maquinar::bench::Bench::start(spec).unwrap();
    let adapter = plant.ethernetip("remote-io").unwrap();
    let mut o = Originator::connect(adapter);
    let (reply, to) = o.open(adapter, &Open { config: 151, output: 150, input: 100, o_to_t_size: 2 + 4 + 2, t_to_o_size: 2 + 4, ..open_for(2, 4) });
    o.send_output(to, reply.o_to_t_connection_id, 1, 1, true, &[0x01, 0x00]);
    assert!(wait(Duration::from_secs(5), || adapter.get("start").unwrap() == Value::Bool(true)));
    adapter.set("ready", "true").unwrap();
    assert!(wait(Duration::from_secs(5), || o.next_input(false).data[0] & 1 == 1));
    let lines = plant.lines();
    assert!(lines[0].starts_with(&format!("ethernetip remote-io: {} (class 1 on {})", adapter.addr, adapter.io_addr)), "{lines:?}");
    plant.stop();
}

// ---- C-111, refute round 1: the pins (adapted from the critic's probes) ----

/// A request wrapped in an Unconnected_Send with `route`.
fn wrap_us(inner: &[u8], route: &[u8]) -> Vec<u8> {
    let mut r = vec![0x52, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
    r.extend_from_slice(&(inner.len() as u16).to_le_bytes());
    r.extend_from_slice(inner);
    if inner.len() % 2 == 1 {
        r.push(0);
    }
    r.push((route.len() / 2) as u8);
    r.push(0);
    r.extend_from_slice(route);
    r
}

/// A Large_Forward_Open request (32-bit network parameters) for 151, 150, 100.
fn large_fo(serial: u16, o_rpi: u32, t_rpi: u32, o_size: u16, t_size: u16) -> Vec<u8> {
    let mut b = vec![0x5B, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&(0x8000_0000u32 | serial as u32).to_le_bytes());
    b.extend_from_slice(&serial.to_le_bytes());
    b.extend_from_slice(&0x00FEu16.to_le_bytes());
    b.extend_from_slice(&0x0BADCAFEu32.to_le_bytes());
    b.extend_from_slice(&[2, 0, 0, 0]);
    b.extend_from_slice(&o_rpi.to_le_bytes());
    b.extend_from_slice(&((2u32 << 29) | o_size as u32).to_le_bytes());
    b.extend_from_slice(&t_rpi.to_le_bytes());
    b.extend_from_slice(&((2u32 << 29) | t_size as u32).to_le_bytes());
    b.push(0x01);
    let path = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];
    b.push((path.len() / 2) as u8);
    b.extend_from_slice(&path);
    b
}

#[test]
fn an_unconnected_send_nested_in_another_is_refused_and_the_adapter_lives_on() {
    let adapter = start(&config(&device(60))).unwrap();
    let mut c = Encap::connect(adapter.addr);
    let s = c.register();
    let inner = [0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01];
    // Two levels: the outer one's answer is the inner one's refusal, 0x08 for an Unconnected_Send.
    assert_eq!(c.cip(s, &wrap_us(&wrap_us(&inner, &[]), &[])), vec![0xD2, 0, 0x08, 0]);
    // A thousand levels, which overflowed the stack before: refused the same, and the adapter
    // answers the next request.
    let mut msg = inner.to_vec();
    for _ in 0..1000 {
        msg = wrap_us(&msg, &[]);
    }
    assert_eq!(c.cip(s, &msg), vec![0xD2, 0, 0x08, 0]);
    assert_eq!(c.cip(s, &wrap_us(&inner, &[])), vec![0x8E, 0, 0, 0, 9, 0]);
}

#[test]
fn a_large_forward_open_with_unequal_rpis_is_taken_or_refused_as_a_forward_open_is() {
    let adapter = start(&config(&device(63))).unwrap();
    let mut o = Originator::connect(&adapter);
    let SocketAddr::V4(me) = o.udp.local_addr().unwrap() else { panic!() };
    let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
    // O→T 50 ms, T→O 10 ms: the reply states each, and the inputs come every 10 ms.
    let session = o.session;
    let env = o.encap.rr(session, &large_fo(0x4444, 50_000, 10_000, 4 + 6, 8 + 2), vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
    let reply = env.find(0x00B2).unwrap().data.clone();
    assert_eq!(&reply[..4], &[0xDB, 0, 0, 0]);
    let api = |at: usize| u32::from_le_bytes(reply[4 + at..4 + at + 4].try_into().unwrap());
    assert_eq!((api(16), api(20)), (50_000, 10_000), "O→T then T→O");
    // At the T→O RPI on the adapter's own clock (2026-12-12: 80 to 110 frames in a second of the
    // test's clock): every 10 ms slot since the open produced or skipped once; at the O→T RPI the
    // slots would be a fifth. The pace is `class_1_production_keeps_its_rpi_on_a_quiet_host`'s.
    for _ in 0..30 {
        o.next_input(false);
    }
    let c = adapter.status().connections[0].clone();
    let slots = (c.served_us - c.opened_us) / 10_000 + 1;
    assert_eq!((c.o_to_t_rpi_us, c.t_to_o_rpi_us, c.produced + c.produce_skipped), (50_000, 10_000, slots), "{c:?}");
    assert!(c.produced >= 30, "{c:?}");
    // Refused for its size as a Forward_Open is, the size wanted beside it.
    let env = o.encap.rr(session, &large_fo(0x4445, 50_000, 10_000, 4, 8 + 2), vec![]);
    assert_eq!(status_of(&env.find(0x00B2).unwrap().data), (0x01, vec![0x0127, 10]));
    // A T→O RPI alone outside the range: refused 0x0111.
    let mut req = o.request(&open_for(4, 8));
    req.t_to_o_rpi_us = 500;
    let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
    mr.extend(req.encode());
    assert_eq!(status_of(&o.encap.cip(o.session, &mr)), (0x01, vec![0x0111]));
}

#[test]
fn the_timeout_counts_the_consumed_rpi_and_the_multiplier_and_the_first_frame_waits_ten_seconds() {
    let adapter = start(&config(&device(77))).unwrap();
    let mut o = Originator::connect(&adapter);
    // O→T 10 ms, T→O 30 ms, multiplier 1: 10 ms × 4 << 1 = 80 ms from the last frame.
    let mut req = o.request(&Open { rpi_us: 10_000, multiplier: 1, ..open_for(4, 8) });
    req.t_to_o_rpi_us = 30_000;
    let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
    mr.extend(req.encode());
    let SocketAddr::V4(me) = o.udp.local_addr().unwrap() else { panic!() };
    let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
    let env = o.encap.rr(o.session, &mr, vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
    let reply = env.find(0x00B2).unwrap().data.clone();
    assert_eq!(reply[2], 0);
    let to = env.find(0x8000).map(|i| SocketAddr::V4(ethernetip_core::cpf::decode_sockaddr_in_v4(&i.data).unwrap())).unwrap();
    let id = u32::from_le_bytes(reply[4..8].try_into().unwrap());
    for i in 0..10u32 {
        o.send_output(to, id, i, i as u16, true, &[0; 4]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(wait(Duration::from_secs(5), || adapter.status().timed_out == 1));
    closed_by_silence(&adapter.status(), false, 80_000);
    // No frame at all: the first frame's wait of 10 s. One whose timeout passes 10 s (an O→T RPI
    // of 2.75 s, multiplier 0: 11 s), on a second adapter, is given its timeout (round 9: the
    // clause said 10 s, the code gives the longer of the two, as CIP's first watchdog does). On
    // the adapter's clock, each closed no sooner (re-based 2026-12-10).
    let long = start(&config(&device(78))).unwrap();
    let mut p = Originator::connect(&adapter);
    let mut q = Originator::connect(&long);
    p.open(&adapter, &Open { rpi_us: 10_000, multiplier: 0, serial: 0x0F0F, ..open_for(4, 8) });
    q.open(&long, &Open { rpi_us: 2_750_000, multiplier: 0, serial: 0x0F10, ..open_for(4, 8) });
    assert!(wait(Duration::from_secs(30), || adapter.status().timed_out == 2 && long.status().timed_out == 1), "never closed");
    closed_by_silence(&adapter.status(), true, 10_000_000);
    closed_by_silence(&long.status(), true, 11_000_000);
}

#[test]
fn the_configured_headers_carry_the_frames_both_ways() {
    let text = device(66).replace("connections = [ { config = 151, output = 150, input = 100 } ]", "connections = [ { config = 151, output = 150, input = 100, output_header = \"modeless\", input_header = \"run-idle\" } ]");
    let adapter = start(&config(&text)).unwrap();
    let mut o = Originator::connect(&adapter);
    // Sizes with the headers swapped: O→T the data and the count, T→O those and run/idle.
    let (reply, to) = o.open(&adapter, &Open { o_to_t_size: 4 + 2, t_to_o_size: 8 + 2 + 4, ..open_for(4, 8) });
    let f = o.next_input(true);
    assert_eq!((f.run_idle, f.data.len()), (Some(true), 8));
    let frame = ethernetip_connections::encode_frame(&ethernetip_connections::Frame { connection_id: reply.o_to_t_connection_id, sequence: 1, cip_sequence: 1, run_idle: None, data: vec![1, 0, 0x66, 0x66] });
    o.udp.send_to(&frame, to).unwrap();
    assert!(wait(Duration::from_secs(2), || adapter.get("setpoint").unwrap() == Value::U16(0x6666)));
}

#[test]
fn a_frame_late_from_its_originator_or_from_another_host_is_kept_out() {
    let adapter = start(&config(&device(64))).unwrap();
    let mut o = Originator::connect(&adapter);
    let (reply, to) = o.open(&adapter, &open_for(4, 8));
    let id = reply.o_to_t_connection_id;
    o.send_output(to, id, 10, 10, true, &[1, 0, 0x11, 0x11]);
    assert!(wait(Duration::from_secs(5), || adapter.get("setpoint").unwrap() == Value::U16(0x1111)));
    // An older sequence number, late: dropped, the newer data kept.
    o.send_output(to, id, 9, 9, true, &[1, 0, 0x22, 0x22]);
    o.send_output(to, id, 1, 11, true, &[1, 0, 0x33, 0x33]);
    assert!(wait(Duration::from_secs(5), || adapter.status().stale_frames == 2));
    assert_eq!(adapter.get("setpoint").unwrap(), Value::U16(0x1111));
    // Forward in steps under 2^31 to the top and across the wrap: 0 is newer than 0xFFFFFFFF, and
    // 0xFFFFFFFE after it is late again.
    for (sequence, count) in [(0x7000_0000, 12), (0xE000_0000, 13), (0xFFFF_FFFF, 14)] {
        o.send_output(to, id, sequence, count, true, &[1, 0, 0x44, count as u8]);
        assert!(wait(Duration::from_secs(5), || adapter.get("setpoint").unwrap() == Value::U16(u16::from_le_bytes([0x44, count as u8]))), "{sequence:#X}");
    }
    o.send_output(to, id, 0, 15, true, &[1, 0, 0x55, 0x55]);
    assert!(wait(Duration::from_secs(5), || adapter.get("setpoint").unwrap() == Value::U16(0x5555)));
    o.send_output(to, id, 0xFFFF_FFFE, 16, true, &[1, 0, 0x66, 0x66]);
    assert!(wait(Duration::from_secs(5), || adapter.status().stale_frames == 3));
    assert_eq!(adapter.get("setpoint").unwrap(), Value::U16(0x5555));
    // A valid frame from another host than the originator's: stray.
    let other = UdpSocket::bind("127.0.0.2:0").unwrap();
    let frame = ethernetip_connections::encode_frame(&ethernetip_connections::Frame { connection_id: id, sequence: 1, cip_sequence: 99, run_idle: Some(true), data: vec![1, 0, 0x66, 0x66] });
    other.send_to(&frame, to).unwrap();
    assert!(wait(Duration::from_secs(5), || adapter.status().stray_frames == 1));
    assert_eq!(adapter.get("setpoint").unwrap(), Value::U16(0x5555));
}

#[test]
fn produced_frames_go_to_the_originator_s_host_at_its_port_or_the_standard_one() {
    // The item names another host: the frames go to the session's host at the item's port.
    let adapter = start(&config(&device(67))).unwrap();
    let mut o = Originator::connect(&adapter);
    // One port on two hosts, each socket held: the port the first was given, tried on the second
    // until both hold (2026-12-12: a port free on 127.0.0.9 was taken as free on 127.0.0.1, where
    // another test's socket may hold it).
    let (third, mine) = loop {
        let third = UdpSocket::bind("127.0.0.9:0").unwrap();
        if let Ok(mine) = UdpSocket::bind(("127.0.0.1", third.local_addr().unwrap().port())) {
            break (third, mine);
        }
    };
    third.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    mine.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
    mr.extend(o.request(&open_for(4, 8)).encode());
    let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(third.local_addr().unwrap()).unwrap();
    let env = o.encap.rr(o.session, &mr, vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
    assert_eq!(env.find(0x00B2).unwrap().data[2], 0);
    let mut buf = [0u8; 600];
    assert!(mine.recv_from(&mut buf).is_ok(), "the session's host, at the item's port");
    assert!(third.recv_from(&mut buf).is_err(), "never another host");
    // No item: the session's host at 2222, on an adapter whose own I/O port is 2222 (no O→T item
    // in its reply then).
    let Ok(standard) = UdpSocket::bind("127.0.0.1:2222") else { panic!("127.0.0.1:2222 is taken on this machine") };
    standard.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let adapter = start(&config(&device(74).replace("io_port = 0", "io_port = 2222"))).unwrap();
    let mut o = Originator::connect(&adapter);
    let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
    mr.extend(o.request(&open_for(4, 8)).encode());
    let env = o.encap.rr(o.session, &mr, vec![]);
    assert_eq!(env.find(0x00B2).unwrap().data[2], 0);
    assert!(env.find(0x8000).is_none(), "no O→T item on the standard port");
    assert!(standard.recv_from(&mut buf).is_ok(), "the originator's host at 2222");
}

#[test]
fn a_connection_s_first_frame_comes_at_once_whatever_the_others_wait_for() {
    let text = device(68).replace(
        "connections = [ { config = 151, output = 150, input = 100 } ]",
        "connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 151, input = 100 } ]",
    );
    let adapter = start(&config(&text)).unwrap();
    let mut a = Originator::connect(&adapter);
    a.open(&adapter, &Open { rpi_us: 5_000_000, multiplier: 0, ..open_for(4, 8) });
    a.next_input(false);
    std::thread::sleep(Duration::from_millis(200));
    let mut b = Originator::connect(&adapter);
    let opened = Instant::now();
    b.open(&adapter, &Open { output: 151, o_to_t_size: 2 + 2 + 4, serial: 0x0B0B, ..open_for(2, 8) });
    b.next_input(false);
    assert!(opened.elapsed() < Duration::from_millis(200), "{:?}", opened.elapsed());
}

#[test]
fn a_forward_open_inside_an_unconnected_send_keeps_its_items() {
    let adapter = start(&config(&device(75))).unwrap();
    let mut o = Originator::connect(&adapter);
    let mut fo = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
    fo.extend(o.request(&open_for(4, 8)).encode());
    let SocketAddr::V4(me) = o.udp.local_addr().unwrap() else { panic!() };
    let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
    let env = o.encap.rr(o.session, &wrap_us(&fo, &[]), vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
    assert_eq!(&env.find(0x00B2).unwrap().data[..4], &[0xD4, 0, 0, 0]);
    assert!(env.find(0x8000).is_some(), "the O→T item kept");
    o.next_input(false);
}

#[test]
fn a_path_the_adapter_cannot_read_is_refused_0x0315() {
    let adapter = start(&config(&device(76))).unwrap();
    let mut o = Originator::connect(&adapter);
    for path in [vec![0x20, 0x04, 0x24, 151, 0xE0, 0x00, 0x2C, 150, 0x2C, 100], vec![0x20, 0x04, 0x24, 151, 0x2C, 150]] {
        let mut req = o.request(&open_for(4, 8));
        req.connection_path = path.clone();
        let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
        mr.extend(req.encode());
        assert_eq!(status_of(&o.encap.cip(o.session, &mr)), (0x01, vec![0x0315]), "{path:02X?}");
    }
}

#[test]
fn list_identity_reaches_a_broadcast_and_names_the_address_it_answers_from() {
    // Bound to the any-address, a broadcast reaches it; its item names the address it answers
    // from, not 0.0.0.0.
    let adapter = start(&config("bind = \"0.0.0.0\"\nport = 0\nio_port = 0\n")).unwrap();
    let port = adapter.addr.port();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    udp.set_broadcast(true).unwrap();
    udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    udp.send_to(&Encap::frame(0x63, 0, *b"bcast...", &[]), ("127.255.255.255", port)).unwrap();
    let mut buf = [0u8; 600];
    let (n, _) = udp.recv_from(&mut buf).unwrap();
    // After the item count, type and length, the protocol version 1, then the socket address.
    assert!(n > 24 + 8 + 16);
    assert_eq!(&buf[24 + 6..24 + 8 + 8], &[1, 0, 0, 2, (port >> 8) as u8, port as u8, 127, 0, 0, 1]);
    // Silent: the UDP ListIdentity is not answered either.
    adapter.set_silent(true);
    udp.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    udp.send_to(&Encap::frame(0x63, 0, *b"udpquery", &[]), ("127.0.0.1", port)).unwrap();
    assert!(udp.recv_from(&mut buf).is_err());
}

#[test]
fn the_remaining_refusals_and_the_plant_side_by_bytes() {
    let base = |rest: &str| format!("assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 0 }} ]\n{rest}");
    assert_eq!(refused(&base("connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 150, input = 100 } ]")), "ethernetip.connections[1]: the same three assemblies twice");
    assert_eq!(refused("assemblies = [ { instance = 5, size = 65001 } ]"), "ethernetip.assemblies[0]: 65001 bytes, over 65000");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 100, byte = 0 }, { name = \"a\", assembly = 100, byte = 1 } ]")), "ethernetip.points[1]: two points are named `a`");
    assert_eq!(refused(&base("points = [ { name = \" a\", assembly = 100, byte = 0 } ]")), "ethernetip.points[0]: a point's name is not empty and has no surrounding whitespace");
    assert_eq!(refused(&base("points = [ { name = \"a\", assembly = 7, byte = 0 } ]")), "ethernetip.points[0] (`a`): no assembly 7");
    // A Class 1 port taken: named.
    let taken = UdpSocket::bind("127.0.0.72:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let e = start(&config(&format!("bind = \"127.0.0.72\"\nport = 0\nio_port = {port}\n"))).unwrap_err();
    assert!(e.to_string().starts_with(&format!("bind 127.0.0.72:{port} (udp, class 1): ")), "{e}");
    // The plant side by bytes, read back by point; the Identity class's revision 1.
    let adapter = start(&config(&device(70))).unwrap();
    adapter.set_assembly(150, &[1, 0, 0x78, 0x56]).unwrap();
    assert_eq!((adapter.get("start").unwrap(), adapter.get("setpoint").unwrap()), (Value::Bool(true), Value::U16(0x5678)));
    let mut c = Encap::connect(adapter.addr);
    let s = c.register();
    assert_eq!(c.cip(s, &[0x0E, 0x03, 0x20, 0x01, 0x24, 0x00, 0x30, 0x01]), vec![0x8E, 0, 0, 0, 1, 0]);
}

/// C-111's second refute round: the critic's probes, kept as pins (the multiplier 4 << m at 2, a
/// Large_Forward_Open past 511 bytes, the O→T RPI alone, an equal sequence, the compatibility
/// bit's major, the first frame at a long RPI, stale frames not feeding the watchdog, an IPv6 bind
/// refused, a request path's port, key or data segment refused, nested misspellings, refusals read
/// by the dissectors).
mod round_2 {
    use super::*;

    fn dissect_log(log: &[(bool, Vec<u8>)]) -> Vec<String> {
        let packets = dissect(&capture(log, &[]));
        let mut out = Vec::new();
        for p in &packets {
            out.extend(complaints(p));
        }
        out
    }

    #[test]
    fn the_refusals_read_by_the_dissectors() {
        let adapter = start(&config(&device(120))).unwrap();
        let mut report = Vec::new();
        // 1. An Unconnected_Send to another route: 0x01/0x0312.
        {
            let mut c = Encap::connect(adapter.addr);
            let s = c.register();
            let r = c.cip(s, &wrap_us(&[0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01], &[0x01, 0x02]));
            report.push(format!("unconnected_send 0x0312 reply {r:02X?}: {:?}", dissect_log(&c.log)));
        }
        // 2. A Forward_Open refused 0x0127 with its size.
        {
            let mut o = Originator::connect(&adapter);
            let (r, _) = o.forward_open(&Open { o_to_t_size: 8, ..open_for(4, 8) });
            report.push(format!("forward_open 0x0127 reply {r:02X?}: {:?}", dissect_log(&o.encap.log)));
        }
        // 3. A path segment error 0x04 with its word.
        {
            let mut c = Encap::connect(adapter.addr);
            let s = c.register();
            let r = c.cip(s, &[0x0E, 0x02, 0x20, 0x01, 0xE0, 0x01]);
            report.push(format!("path 0x04 reply {r:02X?}: {:?}", dissect_log(&c.log)));
        }
        // 4. A Large_Forward_Open taken, then a Forward_Close of nothing (0x0107).
        {
            let mut o = Originator::connect(&adapter);
            let SocketAddr::V4(me) = o.udp.local_addr().unwrap() else { panic!() };
            let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
            let env = o.encap.rr(o.session, &large_fo(0x4444, 20_000, 20_000, 4 + 6, 8 + 2), vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
            let r = env.find(0x00B2).unwrap().data.clone();
            let fc = o.forward_close(0x7777);
            report.push(format!("large_forward_open reply {r:02X?} then forward_close {fc:02X?}: {:?}", dissect_log(&o.encap.log)));
            o.forward_close(0x4444);
        }
        // 5. ListServices and ListInterfaces, a RegisterSession refused for its version.
        {
            let mut c = Encap::connect(adapter.addr);
            c.ask(0x04, 0, &[]);
            c.ask(0x64, 0, &[]);
            c.ask(0x65, 0, &[2, 0, 0, 0]);
            report.push(format!("list services/interfaces, register 0x69: {:?}", dissect_log(&c.log)));
        }
        // 6. A Forward_Open whose path size is short of its bytes: 0x13 with no triple.
        {
            let mut o = Originator::connect(&adapter);
            let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
            mr.extend(o.request(&open_for(4, 8)).encode());
            mr.extend_from_slice(&[0, 0]);
            let r = o.encap.cip(o.session, &mr);
            report.push(format!("forward_open with 2 trailing bytes, reply {r:02X?}: {:?}", dissect_log(&o.encap.log)));
        }
        for l in &report {
            eprintln!("PROBE {l}");
        }
        let bad: Vec<_> = report.iter().filter(|l| !l.ends_with(": []")).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn a_multiplier_of_two_is_sixteen_rpis() {
        let adapter = start(&config(&device(121))).unwrap();
        let mut o = Originator::connect(&adapter);
        // O→T 10 ms, multiplier 2: 10 ms × (4 << 2) = 160 ms; linear (4 × 3) would be 120 ms.
        let (reply, to) = o.open(&adapter, &Open { rpi_us: 10_000, multiplier: 2, ..open_for(4, 8) });
        for i in 0..10u32 {
            o.send_output(to, reply.o_to_t_connection_id, i, i as u16, true, &[0; 4]);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(wait(Duration::from_secs(5), || adapter.status().timed_out == 1));
        super::closed_by_silence(&adapter.status(), false, 160_000);
    }

    #[test]
    fn an_o_to_t_rpi_alone_outside_the_range_is_refused() {
        let adapter = start(&config(&device(122))).unwrap();
        let mut o = Originator::connect(&adapter);
        let mut req = o.request(&open_for(4, 8));
        req.o_to_t_rpi_us = 500;
        let mut mr = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01];
        mr.extend(req.encode());
        let r = o.encap.cip(o.session, &mr);
        eprintln!("PROBE O→T 500 us alone: {:?}", status_of(&r));
        assert_eq!(status_of(&r), (0x01, vec![0x0111]));
    }

    #[test]
    fn a_large_forward_open_carries_more_than_511_bytes() {
        let text = device(123)
            .replace("{ instance = 100, size = 8 }", "{ instance = 100, size = 600 }")
            .replace("{ instance = 150, size = 4 }", "{ instance = 150, size = 700 }");
        let adapter = start(&config(&text)).unwrap();
        let mut o = Originator::connect(&adapter);
        let SocketAddr::V4(me) = o.udp.local_addr().unwrap() else { panic!() };
        let sockaddr = ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap();
        let env = o.encap.rr(o.session, &large_fo(0x5555, 20_000, 20_000, 700 + 6, 600 + 2), vec![ethernetip_core::cpf::Item::new(0x8001, sockaddr)]);
        let r = env.find(0x00B2).unwrap().data.clone();
        eprintln!("PROBE large 700/600: {:02X?}", &r[..r.len().min(8)]);
        assert_eq!(&r[..4], &[0xDB, 0, 0, 0], "{r:02X?}");
        let mut buf = vec![0u8; 2000];
        let (n, _) = o.udp.recv_from(&mut buf).unwrap();
        let f = ethernetip_connections::decode_frame(&buf[..n], false).unwrap();
        assert_eq!(f.data.len(), 600);
        let to = env.find(0x8000).map(|i| SocketAddr::V4(ethernetip_core::cpf::decode_sockaddr_in_v4(&i.data).unwrap())).unwrap();
        let id = u32::from_le_bytes(r[4..8].try_into().unwrap());
        let mut data = vec![0u8; 700];
        data[0] = 1;
        data[2] = 0x21;
        data[3] = 0x43;
        o.send_output(to, id, 1, 1, true, &data);
        assert!(wait(Duration::from_secs(3), || adapter.get("setpoint").unwrap() == Value::U16(0x4321)));
    }

    #[test]
    fn an_equal_sequence_is_no_newer() {
        let adapter = start(&config(&device(124))).unwrap();
        let mut o = Originator::connect(&adapter);
        let (reply, to) = o.open(&adapter, &open_for(4, 8));
        let id = reply.o_to_t_connection_id;
        o.send_output(to, id, 10, 10, true, &[1, 0, 0x11, 0x11]);
        assert!(wait(Duration::from_secs(5), || adapter.get("setpoint").unwrap() == Value::U16(0x1111)));
        // The same 32-bit sequence again, with a new count and new data: no newer, so stale.
        o.send_output(to, id, 10, 11, true, &[1, 0, 0x22, 0x22]);
        std::thread::sleep(Duration::from_millis(200));
        let s = adapter.status();
        eprintln!("PROBE equal sequence: setpoint {:?}, stale {}, consumed {}", adapter.get("setpoint").unwrap(), s.stale_frames, s.connections[0].consumed);
        assert_eq!((adapter.get("setpoint").unwrap(), s.stale_frames), (Value::U16(0x1111), 1));
    }

    #[test]
    fn the_compatibility_bit_still_needs_the_major() {
        let adapter = start(&config(&device(125))).unwrap();
        let mut o = Originator::connect(&adapter);
        // The device is 2.5: compatible with major 3, minor 1 is not a revision it can emulate.
        let mut k = [0x34, 0x04, 0, 0, 0, 0, 0, 0, 0x83, 1];
        k[2..4].copy_from_slice(&9u16.to_le_bytes());
        k[4..6].copy_from_slice(&7u16.to_le_bytes());
        k[6..8].copy_from_slice(&3u16.to_le_bytes());
        let (r, _) = o.forward_open(&Open { key: Some(k), ..open_for(4, 8) });
        eprintln!("PROBE compat major 3: {:?}", status_of(&r));
        assert_eq!(status_of(&r), (0x01, vec![0x0116]));
    }

    #[test]
    fn the_first_frame_comes_at_once_at_a_long_rpi() {
        let adapter = start(&config(&device(126))).unwrap();
        let mut o = Originator::connect(&adapter);
        let opened = Instant::now();
        o.open(&adapter, &Open { rpi_us: 1_000_000, ..open_for(4, 8) });
        o.next_input(false);
        eprintln!("PROBE first frame at a 1 s RPI after {:?}", opened.elapsed());
        assert!(opened.elapsed() < Duration::from_millis(100), "{:?}", opened.elapsed());
    }

    /// Stale frames after a fresh one feed nothing: the time the watchdog was fed and its deadline
    /// (the ones it acts on) stay where the fresh frame put them, on a timeout of 10.24 s no stall
    /// of the test reaches, and the outputs stay the fresh frame's (2026-12-12: the close's record
    /// alone let stale frames that fed the watchdog pass, the record moving with them).
    #[test]
    fn stale_frames_do_not_feed_the_watchdog() {
        let adapter = start(&config(&device(127))).unwrap();
        let mut o = Originator::connect(&adapter);
        let (reply, to) = o.open(&adapter, &Open { multiplier: 7, ..open_for(4, 8) });
        let id = reply.o_to_t_connection_id;
        o.send_output(to, id, 100, 1, true, &[0x01, 0x00, 0x34, 0x12]);
        assert!(wait(Duration::from_secs(5), || adapter.status().connections[0].consumed == 1));
        let before = adapter.status().connections[0].clone();
        for (k, i) in (1..=5u64).zip(50u32..) {
            std::thread::sleep(Duration::from_millis(20));
            o.send_output(to, id, i, 1 + k as u16, true, &[0x00, 0x00, 0x99, 0x99]);
            assert!(wait(Duration::from_secs(5), || adapter.status().stale_frames == k), "stale frame {k} seen");
        }
        let c = adapter.status().connections[0].clone();
        assert_eq!((c.consumed, c.fed_us, c.deadline_us), (1, before.fed_us, before.deadline_us), "stale frames fed the watchdog: {c:?}");
        assert_eq!((adapter.get("setpoint").unwrap(), adapter.get("start").unwrap()), (Value::U16(0x1234), Value::Bool(true)));
    }

    #[test]
    fn an_ipv6_bind_is_refused() {
        for bind in ["::1", "::"] {
            let r = start(&config(&format!("bind = \"{bind}\"\nport = 0\nio_port = 0\n")));
            assert_eq!(r.err().map(|e| e.to_string()), Some(format!("ethernetip.bind `{bind}`: EtherNet/IP is IPv4, a dotted quad")));
        }
    }

    #[test]
    fn a_port_key_or_data_segment_in_a_request_path_is_refused() {
        let adapter = start(&config(&device(128))).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        // Get_Attribute_Single of the Identity's vendor through port 1, slot 5: the adapter routes nowhere.
        let r = c.cip(s, &[0x0E, 0x04, 0x01, 0x05, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01]);
        // A port segment where only logical ones belong: 0x04 at its word, 0.
        assert_eq!(&r[..6], &[0x8E, 0x00, 0x04, 0x01, 0x00, 0x00], "{r:02X?}");
        // A key or data segment likewise, at the word it begins.
        let r = c.cip(s, &[0x0E, 0x02, 0x20, 0x01, 0x80, 0x00]);
        assert_eq!(&r[..6], &[0x8E, 0x00, 0x04, 0x01, 0x01, 0x00], "{r:02X?}");
    }

    #[test]
    fn a_misspelled_key_in_a_nested_table_is_refused() {
        for text in [
            "identity = { vendor = 9 }",
            "assemblies = [ { instance = 100, size = 8, sise = 9 } ]",
            "assemblies = [ { instance = 100, size = 8 } ]\nconnections = [ { config = 100, output = 100, input = 100, output_hedaer = \"modeless\" } ]",
            "assemblies = [ { instance = 100, size = 8 } ]\npoints = [ { name = \"a\", assembly = 100, byte = 0, tpye = \"u16\" } ]",
        ] {
            let r = toml::from_str::<EnipConfig>(text);
            eprintln!("PROBE nested misspelling {text:?}: {:?}", r.as_ref().map(|_| ()).map_err(|e| e.to_string().lines().last().unwrap_or("").to_string()));
            assert!(r.is_err(), "{text}");
        }
    }
}

/// C-111's third refute round: the critic's probes (`~/.cache/veredas/critic-c111-r3/probes`), kept
/// as pins: a bind that is not a dotted quad however written, the triple's three fields, a key or an
/// extended port segment in a request's path, a restart past a session whose answers wait unread,
/// the multiplier at 3, a port segment in a connection path, a taken encapsulation port over UDP,
/// the routing refusal's remaining path size.
mod round_3 {
    use super::*;

    /// A Forward_Open as raw bytes: the triple's three fields and the T→O and O→T sizes chosen.
    #[allow(clippy::too_many_arguments)]
    fn fo(serial: u16, vendor: u16, originator: u32, rpi: u32, multiplier: u8, o_size: u16, t_size: u16, path: &[u8]) -> Vec<u8> {
        let mut b = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(0x8000_0000u32 | u32::from(serial)).to_le_bytes());
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&vendor.to_le_bytes());
        b.extend_from_slice(&originator.to_le_bytes());
        b.extend_from_slice(&[multiplier, 0, 0, 0]);
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | o_size).to_le_bytes());
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | t_size).to_le_bytes());
        b.push(0x01);
        b.push((path.len() / 2) as u8);
        b.extend_from_slice(path);
        b
    }

    /// A Forward_Close of the triple, by raw bytes.
    fn fc(serial: u16, vendor: u16, originator: u32) -> Vec<u8> {
        let mut b = vec![0x4E, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&vendor.to_le_bytes());
        b.extend_from_slice(&originator.to_le_bytes());
        b.push(4);
        b.push(0);
        b.extend_from_slice(&PATH_150_100);
        b
    }

    const PATH_150_100: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];
    const PATH_152_101: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 152, 0x2C, 101];

    /// `device(host)` with a second connection, outputs 152 and inputs 101.
    fn two_connections(host: u8) -> String {
        device(host)
            .replace("{ instance = 151, size = 2 } ]", "{ instance = 151, size = 2 }, { instance = 152, size = 2 }, { instance = 101, size = 2 } ]")
            .replace("connections = [ { config = 151, output = 150, input = 100 } ]", "connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 152, input = 101 } ]")
    }

    fn sockaddr(udp: &UdpSocket) -> ethernetip_core::cpf::Item {
        let SocketAddr::V4(me) = udp.local_addr().unwrap() else { panic!() };
        ethernetip_core::cpf::Item::new(0x8001, ethernetip_core::cpf::encode_sockaddr_in_v4(SocketAddr::V4(me)).unwrap())
    }

    #[test]
    fn a_bind_that_is_not_a_dotted_quad_is_refused_however_written() {
        for bind in [" ::1", "::1 ", "ip6-localhost", "localhost", "127.0.0.1.5"] {
            let text = format!("bind = \"{bind}\"\nport = 0\nio_port = 0\n");
            let want = format!("ethernetip.bind `{bind}`: EtherNet/IP is IPv4, a dotted quad");
            assert_eq!(validate(&config(&text)).err().map(|e| e.to_string()), Some(want.clone()), "{bind:?}");
            assert_eq!(start(&config(&text)).err().map(|e| e.to_string()), Some(want), "{bind:?}");
        }
        // A dotted quad with spaces around it is the address it names.
        let adapter = start(&config(" bind = \" 127.0.0.140 \"\nport = 0\nio_port = 0\n")).unwrap();
        assert_eq!(adapter.addr.ip().to_string(), "127.0.0.140");
    }

    #[test]
    fn a_connection_is_its_whole_triple_and_a_close_names_all_three() {
        let adapter = start(&config(&two_connections(141))).unwrap();
        let (mut a, mut b) = (Encap::connect(adapter.addr), Encap::connect(adapter.addr));
        let (sa, sb) = (a.register(), b.register());
        let (ua, ub) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
        // One connection serial under two originators' vendor and serial: two connections.
        let ra = a.rr(sa, &fo(0x0101, 0x00FE, 0x0BAD_CAFE, 20_000, 0, 4 + 6, 8 + 2, &PATH_150_100), vec![sockaddr(&ua)]).find(0x00B2).unwrap().data.clone();
        let rb = b.rr(sb, &fo(0x0101, 0x0001, 7, 20_000, 0, 2 + 6, 2 + 2, &PATH_152_101), vec![sockaddr(&ub)]).find(0x00B2).unwrap().data.clone();
        assert_eq!((status_of(&ra), status_of(&rb)), ((0, vec![]), (0, vec![])));
        // The same triple again: 0x0100.
        let again = b.rr(sb, &fo(0x0101, 0x0001, 7, 20_000, 0, 2 + 6, 2 + 2, &PATH_152_101), vec![sockaddr(&ub)]).find(0x00B2).unwrap().data.clone();
        assert_eq!(status_of(&again), (0x01, vec![0x0100]));
        // A close naming the serial under a third vendor, then under A's vendor with B's serial: none open.
        let mut c = Encap::connect(adapter.addr);
        let sc = c.register();
        assert_eq!(status_of(&c.cip(sc, &fc(0x0101, 0x0002, 0x0BAD_CAFE))), (0x01, vec![0x0107]));
        assert_eq!(status_of(&c.cip(sc, &fc(0x0101, 0x00FE, 7))), (0x01, vec![0x0107]));
        assert_eq!(adapter.status().connections.len(), 2);
        // A's own triple closes A's alone.
        assert_eq!(status_of(&c.cip(sc, &fc(0x0101, 0x00FE, 0x0BAD_CAFE))).0, 0);
        let open: Vec<u16> = adapter.status().connections.iter().map(|x| x.vendor).collect();
        assert_eq!(open, [0x0001]);
    }

    #[test]
    fn a_key_or_an_extended_port_segment_in_a_request_path_is_refused_at_its_word() {
        let adapter = start(&config(&device(142))).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        // The Identity's vendor, its path led by an electronic key naming this very device.
        let r = c.cip(s, &[0x0E, 0x08, 0x34, 0x04, 9, 0, 7, 0, 3, 0, 2, 5, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01]);
        assert_eq!(&r[..6], &[0x8E, 0x00, 0x04, 0x01, 0x00, 0x00], "{r:02X?}");
        // Port 2 with a two-byte link address (an extended port segment), then the same.
        let r = c.cip(s, &[0x0E, 0x05, 0x12, 0x02, 0x0A, 0x0B, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01]);
        assert_eq!(&r[..6], &[0x8E, 0x00, 0x04, 0x01, 0x00, 0x00], "{r:02X?}");
    }

    #[test]
    fn a_port_segment_in_a_connection_path_is_refused_0x0315() {
        let adapter = start(&config(&device(143))).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        let path = [0x01, 0x05, 0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];
        assert_eq!(status_of(&c.cip(s, &fo(0x0505, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, &path))), (0x01, vec![0x0315]));
    }

    #[test]
    fn a_taken_encapsulation_port_over_udp_is_named() {
        let taken = UdpSocket::bind("127.0.0.144:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let e = start(&config(&format!("bind = \"127.0.0.144\"\nport = {port}\nio_port = 0\n"))).unwrap_err().to_string();
        assert!(e.starts_with(&format!("bind 127.0.0.144:{port} (udp): ")), "{e}");
    }

    #[test]
    fn a_routing_refusal_carries_its_remaining_path_size_as_the_dissectors_read_it() {
        let adapter = start(&config(&device(145))).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        // The Identity's vendor routed through port 1 to slot 2: one word of route, none followed.
        let r = c.cip(s, &wrap_us(&[0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01], &[0x01, 0x02]));
        assert_eq!(r, [0xD2, 0x00, 0x01, 0x01, 0x12, 0x03, 0x01, 0x00]);
        let packets = dissect(&capture(&c.log, &[]));
        let sizes: Vec<String> = packets.iter().flat_map(|p| field(p, "cipcm_cip_cm_remain_path_size")).collect();
        let bad: Vec<String> = packets.iter().flat_map(complaints).collect();
        assert_eq!((sizes, bad), (vec!["1".to_string()], Vec::<String>::new()));
    }

    #[test]
    fn a_multiplier_of_three_is_thirty_two_rpis() {
        let adapter = start(&config(&device(146))).unwrap();
        let mut o = Originator::connect(&adapter);
        // O→T 10 ms, multiplier 3: 10 ms × (4 << 3) = 320 ms; held to 2 it would be 160.
        let (reply, to) = o.open(&adapter, &Open { rpi_us: 10_000, multiplier: 3, ..open_for(4, 8) });
        for i in 0..10u32 {
            o.send_output(to, reply.o_to_t_connection_id, i, i as u16, true, &[0; 4]);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(wait(Duration::from_secs(5), || adapter.status().timed_out == 1));
        super::closed_by_silence(&adapter.status(), false, 320_000);
    }

    #[test]
    fn a_restart_closes_a_session_whose_answers_wait_unread() {
        let text = device(147).replace("{ instance = 100, size = 8 }", "{ instance = 100, size = 65000 }");
        let adapter = start(&config(&text)).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        // 400 reads of a 65000-byte assembly, never read back: the session's write waits on them.
        let body = ethernetip_core::cpf::encode_envelope(0, 5, &[ethernetip_core::cpf::Item::null_address(), ethernetip_core::cpf::Item::new(0x00B2, vec![0x0E, 0x03, 0x20, 0x04, 0x24, 100, 0x30, 0x03])]);
        let one = Encap::frame(0x6F, s, *b"unread..", &body);
        c.stream.write_all(&one.repeat(400)).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let started = Instant::now();
        adapter.restart();
        let took = started.elapsed();
        let st = adapter.status();
        assert!(took < Duration::from_secs(1) && (st.tcp_connections, st.sessions) == (0, 0), "{took:?}, {} connection(s), {} session(s)", st.tcp_connections, st.sessions);
    }
}

/// C-111's fourth refute round: the critic's probes (`~/.cache/veredas/critic-c111-r4/probes`), kept
/// as pins: a restart with a request in flight opening nothing, routes of several words, a reply's
/// items in order, ListIdentity's status while a connection is open, the Assembly's other services.
mod round_4 {
    use super::*;
    use std::net::TcpStream;

    fn frame(command: u16, session: u32, body: &[u8]) -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(&command.to_le_bytes());
        f.extend_from_slice(&(body.len() as u16).to_le_bytes());
        f.extend_from_slice(&session.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(b"critic!!");
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(body);
        f
    }

    fn read(s: &mut TcpStream) -> Vec<u8> {
        let mut h = [0u8; 24];
        s.read_exact(&mut h).unwrap();
        let len = u16::from_le_bytes([h[2], h[3]]) as usize;
        let mut b = vec![0u8; len];
        s.read_exact(&mut b).unwrap();
        [h.to_vec(), b].concat()
    }

    /// A SendRRData body: interface 0, timeout 5, a null address, the request, and `extra` items.
    fn rr_body(request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 5, 0];
        b.extend_from_slice(&(2 + extra.len() as u16).to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&0x00B2u16.to_le_bytes());
        b.extend_from_slice(&(request.len() as u16).to_le_bytes());
        b.extend_from_slice(request);
        for (kind, data) in extra {
            b.extend_from_slice(&kind.to_le_bytes());
            b.extend_from_slice(&(data.len() as u16).to_le_bytes());
            b.extend_from_slice(data);
        }
        b
    }

    fn sockaddr_item(udp: &UdpSocket) -> (u16, Vec<u8>) {
        let SocketAddr::V4(me) = udp.local_addr().unwrap() else { panic!() };
        let mut d = 2u16.to_be_bytes().to_vec();
        d.extend_from_slice(&me.port().to_be_bytes());
        d.extend_from_slice(&me.ip().octets());
        d.extend_from_slice(&[0; 8]);
        (0x8001, d)
    }

    #[allow(clippy::too_many_arguments)]
    /// A Forward_Open as raw bytes (round 3's `fo`).
    fn fo(serial: u16, vendor: u16, originator: u32, rpi: u32, multiplier: u8, o_size: u16, t_size: u16, path: &[u8]) -> Vec<u8> {
        let mut b = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(0x8000_0000u32 | u32::from(serial)).to_le_bytes());
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&vendor.to_le_bytes());
        b.extend_from_slice(&originator.to_le_bytes());
        b.extend_from_slice(&[multiplier, 0, 0, 0]);
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | o_size).to_le_bytes());
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | t_size).to_le_bytes());
        b.push(0x01);
        b.push((path.len() / 2) as u8);
        b.extend_from_slice(path);
        b
    }

    const PATH: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];

    fn register(s: &mut TcpStream) -> u32 {
        s.write_all(&frame(0x65, 0, &[1, 0, 0, 0])).unwrap();
        let r = read(s);
        assert_eq!(&r[8..12], &[0, 0, 0, 0]);
        u32::from_le_bytes(r[4..8].try_into().unwrap())
    }

    /// The CPF items of a SendRRData reply, in the order they come: (type, data).
    fn items(reply: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let b = &reply[24 + 6..];
        let n = u16::from_le_bytes([b[0], b[1]]) as usize;
        let mut at = 2;
        let mut out = Vec::new();
        for _ in 0..n {
            let kind = u16::from_le_bytes([b[at], b[at + 1]]);
            let len = u16::from_le_bytes([b[at + 2], b[at + 3]]) as usize;
            out.push((kind, b[at + 4..at + 4 + len].to_vec()));
            at += 4 + len;
        }
        out
    }


    /// A session pipelining one Forward_Open over and over while a reader drains its replies; the
    /// first open held, then `restart()` comes 3 ms on.
    fn restart_under_pipelined_opens(adapter: &EnipHandle) -> (TcpStream, UdpSocket, std::thread::JoinHandle<()>, std::thread::JoinHandle<()>) {
        let mut s = TcpStream::connect(adapter.addr).unwrap();
        s.set_nodelay(true).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let session = register(&mut s);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let one = frame(0x6F, session, &rr_body(&fo(0x0101, 0x00FE, 0x0BAD_CAFE, 100_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]));
        let mut writer = s.try_clone().unwrap();
        let mut reader = s.try_clone().unwrap();
        let r = std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
            }
        });
        let w = std::thread::spawn(move || {
            let batch = one.repeat(200);
            for _ in 0..100 {
                if writer.write_all(&batch).is_err() {
                    break;
                }
            }
        });
        assert!(wait(Duration::from_secs(5), || adapter.status().connections.len() == 1), "the first open");
        std::thread::sleep(Duration::from_millis(3));
        adapter.restart();
        (s, udp, w, r)
    }

    #[test]
    fn a_restart_leaves_no_class_1_connection_a_request_in_flight_opened() {
        let adapter = start(&config(&device(150))).unwrap();
        let mut leaked = 0;
        for _ in 0..40 {
            let (s, _udp, w, r) = restart_under_pipelined_opens(&adapter);
            if !adapter.status().connections.is_empty() {
                leaked += 1;
            }
            let _ = s.shutdown(std::net::Shutdown::Both);
            let _ = w.join();
            let _ = r.join();
            adapter.restart();
        }
        assert_eq!(leaked, 0, "restart() returned with a Class 1 connection open in {leaked} of 40 rounds");
    }

    #[test]
    fn after_a_restart_a_reconnecting_scanner_opens_its_connection() {
        let adapter = start(&config(&device(151))).unwrap();
        let mut refused = Vec::new();
        for round in 0..40u16 {
            let (s, udp, w, r) = restart_under_pipelined_opens(&adapter);
            let _ = s.shutdown(std::net::Shutdown::Both);
            let _ = w.join();
            let _ = r.join();
            // The scanner reconnects at once and opens again under a new connection serial.
            let mut t = TcpStream::connect(adapter.addr).unwrap();
            t.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let session = register(&mut t);
            t.write_all(&frame(0x6F, session, &rr_body(&fo(0x0200 + round, 0x00FE, 0x0BAD_CAFE, 100_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]))).unwrap();
            let d = items(&read(&mut t)).into_iter().find(|i| i.0 == 0x00B2).unwrap().1;
            if d[2] != 0 {
                refused.push((round, status_of(&d)));
            }
            drop(t);
            adapter.restart();
        }
        assert!(refused.is_empty(), "{} of 40 reopenings refused: {refused:02X?}", refused.len());
    }

    #[test]
    fn the_routing_refusal_counts_a_route_of_several_words_as_the_dissectors_read_it() {
        let adapter = start(&config(&device(152))).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        let inner = [0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01];
        // An extended port segment: port 2, the link address "10.0.0.10" (9 bytes) and its pad: 6 words.
        let mut ip_route = vec![0x12, 9];
        ip_route.extend_from_slice(b"10.0.0.10");
        ip_route.push(0);
        let cases: Vec<(Vec<u8>, u8)> = vec![(vec![0x01, 0x02], 1), (vec![0x01, 0x02, 0x01, 0x03], 2), (vec![0x01, 0x00, 0x01, 0x02], 2), (ip_route, 6)];
        for (route, words) in &cases {
            assert_eq!(c.cip(s, &wrap_us(&inner, route)), [0xD2, 0x00, 0x01, 0x01, 0x12, 0x03, *words, 0x00], "{route:02X?}");
        }
        let packets = dissect(&capture(&c.log, &[]));
        let sizes: Vec<String> = packets.iter().flat_map(|p| field(p, "cipcm_cip_cm_remain_path_size")).collect();
        let bad: Vec<String> = packets.iter().flat_map(complaints).collect();
        assert_eq!((sizes, bad), (vec!["1".to_string(), "2".into(), "2".into(), "6".into()], Vec::<String>::new()));
        // Slot 0 in the long form (port 1 with a one-byte link 0, extended): another route, refused.
        assert_eq!(c.cip(s, &wrap_us(&inner, &[0x11, 0x01, 0x00, 0x00])), [0xD2, 0x00, 0x01, 0x01, 0x12, 0x03, 2, 0x00]);
    }

    #[test]
    fn a_send_rr_data_reply_has_its_items_in_the_protocol_s_order() {
        let adapter = start(&config(&device(153))).unwrap();
        let mut s = TcpStream::connect(adapter.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let session = register(&mut s);
        s.write_all(&frame(0x6F, session, &rr_body(&[0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x01], &[]))).unwrap();
        let plain: Vec<u16> = items(&read(&mut s)).iter().map(|i| i.0).collect();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.write_all(&frame(0x6F, session, &rr_body(&fo(0x0303, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]))).unwrap();
        let opened: Vec<u16> = items(&read(&mut s)).iter().map(|i| i.0).collect();
        assert_eq!((plain, opened), (vec![0x0000, 0x00B2], vec![0x0000, 0x00B2, 0x8000]));
    }

    #[test]
    fn list_identity_states_the_owned_bit_while_a_connection_is_open() {
        let adapter = start(&config(&device(154))).unwrap();
        let mut s = TcpStream::connect(adapter.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let session = register(&mut s);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.write_all(&frame(0x6F, session, &rr_body(&fo(0x0505, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]))).unwrap();
        read(&mut s);
        s.write_all(&frame(0x63, 0, &[])).unwrap();
        let r = read(&mut s);
        // The item's body after its count, type and length: version, socket address, vendor, device
        // type, product code, revision, then the status.
        let at = 24 + 6 + 2 + 16 + 2 + 2 + 2 + 2;
        assert_eq!(u16::from_le_bytes([r[at], r[at + 1]]), 1, "owned");
    }

    #[test]
    fn the_assembly_object_refuses_another_service_0x08() {
        let adapter = start(&config(&device(155))).unwrap();
        let mut c = Encap::connect(adapter.addr);
        let s = c.register();
        for service in [0x01u8, 0x4B, 0x05] {
            assert_eq!(c.cip(s, &[service, 0x02, 0x20, 0x04, 0x24, 100])[2], 0x08, "{service:#04x}");
        }
    }
}

/// Port 0 gives one number free for both TCP and UDP (the reference's "the same port for both"),
/// whatever already holds UDP ports: 2000 UDP sockets on the adapter's address, then 60 adapters
/// started on port 0, each its encapsulation UDP socket on its TCP listener's number. Before the
/// adapter chose again, about one start in fourteen met a UDP port taken and failed.
#[test]
fn port_0_finds_a_number_free_for_tcp_and_udp_whatever_holds_udp_ports() {
    let held: Vec<UdpSocket> = (0..2000).map(|_| UdpSocket::bind("127.0.0.160:0").unwrap()).collect();
    for _ in 0..60 {
        let adapter = start(&config("bind = \"127.0.0.160\"\nport = 0\nio_port = 0\n")).unwrap();
        let probe = UdpSocket::bind("127.0.0.160:0").unwrap();
        let mut list_identity = vec![0x63, 0x00];
        list_identity.extend_from_slice(&[0; 22]);
        probe.send_to(&list_identity, adapter.addr).unwrap();
        probe.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut buf = [0u8; 600];
        let (n, from) = probe.recv_from(&mut buf).unwrap();
        assert_eq!((from, &buf[..2]), (adapter.addr, &[0x63, 0x00][..]), "a ListIdentity over UDP on the TCP port");
        assert!(n > 24);
        adapter.stop();
    }
    drop(held);
}

/// C-111's fifth refute round: the critic's probes (`~/.cache/veredas/critic-c111-r5/probes`), kept
/// as pins: an exact electronic key, assemblies past 255 by 16-bit segments, other transports, a
/// dropped handle, an odd embedded request, two connections' own ids and outputs, a client still in
/// the listen queue at a restart, round 4's restart through an Unconnected_Send, a T->O port of 0.
mod round_5 {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream, UdpSocket};
    use std::time::Duration;

    use veredas_maquinar::ethernetip::*;

    use super::{config, device, wait};

    /// One session's TCP connection.
    pub(super) struct Conn {
        s: TcpStream,
        log: Vec<(bool, Vec<u8>)>,
        session: u32,
    }

    pub(super) fn frame(command: u16, session: u32, body: &[u8]) -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(&command.to_le_bytes());
        f.extend_from_slice(&(body.len() as u16).to_le_bytes());
        f.extend_from_slice(&session.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(b"round5!!");
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(body);
        f
    }

    pub(super) fn read_frame(s: &mut TcpStream) -> Vec<u8> {
        let mut h = [0u8; 24];
        s.read_exact(&mut h).unwrap();
        let len = u16::from_le_bytes([h[2], h[3]]) as usize;
        let mut b = vec![0u8; len];
        s.read_exact(&mut b).unwrap();
        [h.to_vec(), b].concat()
    }

    pub(super) fn rr_body(request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 5, 0];
        b.extend_from_slice(&(2 + extra.len() as u16).to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&0x00B2u16.to_le_bytes());
        b.extend_from_slice(&(request.len() as u16).to_le_bytes());
        b.extend_from_slice(request);
        for (kind, data) in extra {
            b.extend_from_slice(&kind.to_le_bytes());
            b.extend_from_slice(&(data.len() as u16).to_le_bytes());
            b.extend_from_slice(data);
        }
        b
    }

    pub(super) fn items(reply: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let b = &reply[24 + 6..];
        let n = u16::from_le_bytes([b[0], b[1]]) as usize;
        let mut at = 2;
        let mut out = Vec::new();
        for _ in 0..n {
            let kind = u16::from_le_bytes([b[at], b[at + 1]]);
            let len = u16::from_le_bytes([b[at + 2], b[at + 3]]) as usize;
            out.push((kind, b[at + 4..at + 4 + len].to_vec()));
            at += 4 + len;
        }
        out
    }

    impl Conn {
        pub(super) fn open(addr: SocketAddr) -> Conn {
            let s = TcpStream::connect(addr).unwrap();
            s.set_nodelay(true).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut c = Conn { s: s.try_clone().unwrap(), log: Vec::new(), session: 0 };
            let r = c.ask(0x65, 0, &[1, 0, 0, 0]);
            assert_eq!(&r[8..12], &[0, 0, 0, 0]);
            c.session = u32::from_le_bytes(r[4..8].try_into().unwrap());
            drop(s);
            c
        }
        fn ask(&mut self, command: u16, session: u32, body: &[u8]) -> Vec<u8> {
            let f = frame(command, session, body);
            self.log.push((true, f.clone()));
            self.s.write_all(&f).unwrap();
            let r = read_frame(&mut self.s);
            self.log.push((false, r.clone()));
            r
        }
        /// A CIP request with extra items; the reply's items.
        fn rr(&mut self, request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<(u16, Vec<u8>)> {
            let session = self.session;
            let r = self.ask(0x6F, session, &rr_body(request, extra));
            assert_eq!(&r[8..12], &[0, 0, 0, 0], "SendRRData status {r:02X?}");
            items(&r)
        }
        pub(super) fn cip(&mut self, request: &[u8]) -> Vec<u8> {
            self.rr(request, &[]).into_iter().find(|i| i.0 == 0x00B2).unwrap().1
        }
        pub(super) fn cip_with(&mut self, request: &[u8], extra: &[(u16, Vec<u8>)]) -> (Vec<u8>, Vec<(u16, Vec<u8>)>) {
            let items = self.rr(request, extra);
            (items.iter().find(|i| i.0 == 0x00B2).unwrap().1.clone(), items)
        }
    }

    pub(super) fn sockaddr_item(udp: &UdpSocket) -> (u16, Vec<u8>) {
        let SocketAddr::V4(me) = udp.local_addr().unwrap() else { panic!() };
        let mut d = 2u16.to_be_bytes().to_vec();
        d.extend_from_slice(&me.port().to_be_bytes());
        d.extend_from_slice(&me.ip().octets());
        d.extend_from_slice(&[0; 8]);
        (0x8001, d)
    }

    pub(super) fn o_to_t_addr(items: &[(u16, Vec<u8>)]) -> SocketAddr {
        let d = &items.iter().find(|i| i.0 == 0x8000).expect("an O->T item").1;
        SocketAddr::from(([d[4], d[5], d[6], d[7]], u16::from_be_bytes([d[2], d[3]])))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn fo_raw(serial: u16, vendor: u16, originator: u32, rpi: u32, multiplier: u8, o_size: u16, t_size: u16, transport: u8, path: &[u8]) -> Vec<u8> {
        let mut b = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(0x8000_0000u32 | u32::from(serial)).to_le_bytes());
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&vendor.to_le_bytes());
        b.extend_from_slice(&originator.to_le_bytes());
        b.extend_from_slice(&[multiplier, 0, 0, 0]);
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | o_size).to_le_bytes());
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | t_size).to_le_bytes());
        b.push(transport);
        b.push((path.len() / 2) as u8);
        b.extend_from_slice(path);
        b
    }

    pub(super) fn wrap_us(inner: &[u8], route: &[u8]) -> Vec<u8> {
        let mut r = vec![0x52, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        r.extend_from_slice(&(inner.len() as u16).to_le_bytes());
        r.extend_from_slice(inner);
        if inner.len() % 2 == 1 {
            r.push(0);
        }
        r.push((route.len() / 2) as u8);
        r.push(0);
        r.extend_from_slice(route);
        r
    }

    pub(super) fn status_of(reply: &[u8]) -> (u8, Vec<u16>) {
        let n = reply[3] as usize;
        (reply[2], (0..n).map(|i| u16::from_le_bytes([reply[4 + 2 * i], reply[5 + 2 * i]])).collect())
    }

    /// A Class 1 frame: sequenced address, connected data (count, run/idle when given, data).
    pub(super) fn class1(connection: u32, sequence: u32, count: u16, run: Option<bool>, data: &[u8]) -> Vec<u8> {
        let mut payload = count.to_le_bytes().to_vec();
        if let Some(r) = run {
            payload.extend_from_slice(&(r as u32).to_le_bytes());
        }
        payload.extend_from_slice(data);
        let mut f = 2u16.to_le_bytes().to_vec();
        f.extend_from_slice(&0x8002u16.to_le_bytes());
        f.extend_from_slice(&8u16.to_le_bytes());
        f.extend_from_slice(&connection.to_le_bytes());
        f.extend_from_slice(&sequence.to_le_bytes());
        f.extend_from_slice(&0x00B1u16.to_le_bytes());
        f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        f.extend_from_slice(&payload);
        f
    }

    pub(super) const PATH: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];
    #[test]
    fn an_electronic_key_matching_the_device_exactly_is_taken() {
        let adapter = start(&config(&device(201))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let key = [0x34, 0x04, 9, 0, 7, 0, 3, 0, 2, 5];
        let path = [key.to_vec(), PATH.to_vec()].concat();
        let (r, _) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, 0x01, &path), &[sockaddr_item(&udp)]);
        assert_eq!(status_of(&r), (0, vec![]), "an exact key refused: {r:02X?}");
    }

    #[test]
    fn an_assembly_past_255_is_read_and_connected_by_its_16_bit_segments() {
        let text = "bind = \"127.0.0.202\"\nport = 0\nio_port = 0\n\
            assemblies = [ { instance = 300, size = 8 }, { instance = 336, size = 4 }, { instance = 337, size = 2 } ]\n\
            connections = [ { config = 337, output = 336, input = 300 } ]\n\
            points = [ { name = \"sp\", assembly = 336, byte = 2, type = \"u16\" }, { name = \"speed\", assembly = 300, byte = 4, type = \"f32\", value = \"12.5\" } ]\n";
        let adapter = start(&config(text)).unwrap();
        let mut c = Conn::open(adapter.addr);
        // Get_Attribute_Single, class 4, instance 300 (0x25 00 2C 01), attribute 3.
        let r = c.cip(&[0x0E, 0x04, 0x20, 0x04, 0x25, 0x00, 0x2C, 0x01, 0x30, 0x03]);
        let mut want = vec![0x8E, 0, 0, 0, 0, 0, 0, 0];
        want.extend_from_slice(&12.5f32.to_le_bytes());
        assert_eq!(r, want, "assembly 300 read by its 16-bit instance segment");
        // A Forward_Open naming 337, 336, 300 in their 16-bit forms (as core's scanner writes them).
        let path = [0x20, 0x04, 0x25, 0x00, 0x51, 0x01, 0x2D, 0x00, 0x50, 0x01, 0x2D, 0x00, 0x2C, 0x01];
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (r, items) = c.cip_with(&fo_raw(0x0202, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, 0x01, &path), &[sockaddr_item(&udp)]);
        assert_eq!(status_of(&r), (0, vec![]), "{r:02X?}");
        let id = u32::from_le_bytes(r[4..8].try_into().unwrap());
        let to = o_to_t_addr(&items);
        udp.send_to(&class1(id, 1, 1, Some(true), &[0, 0, 0x34, 0x12]), to).unwrap();
        assert!(wait(Duration::from_secs(2), || adapter.get("sp").unwrap() == Value::U16(0x1234)), "the run data landed in 336");
    }

    #[test]
    fn application_triggered_and_class_0_transports_are_refused_0x0103() {
        let adapter = start(&config(&device(203))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut seen = Vec::new();
        for (serial, transport) in [(0x0301u16, 0x21u8), (0x0302, 0x00), (0x0303, 0x81)] {
            let (r, _) = c.cip_with(&fo_raw(serial, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, transport, &PATH), &[sockaddr_item(&udp)]);
            seen.push((transport, status_of(&r)));
            if r[2] == 0 {
                // Close it so the next one meets no owner.
                let mut fc = vec![0x4E, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
                fc.extend_from_slice(&serial.to_le_bytes());
                fc.extend_from_slice(&0x00FEu16.to_le_bytes());
                fc.extend_from_slice(&1u32.to_le_bytes());
                fc.extend_from_slice(&[4, 0]);
                fc.extend_from_slice(&PATH);
                c.cip(&fc);
            }
        }
        assert_eq!(seen, vec![(0x21, (1, vec![0x0103])), (0x00, (1, vec![0x0103])), (0x81, (1, vec![0x0103]))]);
    }

    #[test]
    fn dropping_the_handle_closes_its_sessions_and_frees_every_port() {
        let adapter = start(&config(&device(205))).unwrap();
        let (addr, io) = (adapter.addr, adapter.io_addr);
        let mut c = Conn::open(addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (r, _) = c.cip_with(&fo_raw(0x0505, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, 0x01, &PATH), &[sockaddr_item(&udp)]);
        assert_eq!(r[2], 0);
        drop(adapter);
        let mut b = [0u8; 1];
        let closed = c.s.read(&mut b).unwrap_or(0) == 0;
        let tcp = std::net::TcpListener::bind(addr).is_ok();
        let enc_udp = UdpSocket::bind(addr).is_ok();
        let io_udp = UdpSocket::bind(io).is_ok();
        assert_eq!((closed, tcp, enc_udp, io_udp), (true, true, true, true));
    }

    #[test]
    fn an_odd_embedded_request_is_answered_past_its_pad() {
        let text = device(206).replace("{ instance = 151, size = 2 }", "{ instance = 151, size = 3 }");
        let adapter = start(&config(&text)).unwrap();
        let mut c = Conn::open(adapter.addr);
        // Set_Attribute_Single of the 3-byte configuration assembly: 11 bytes, a pad after it.
        let inner = [0x10, 0x03, 0x20, 0x04, 0x24, 151, 0x30, 0x03, 7, 8, 9];
        let r = c.cip(&wrap_us(&inner, &[]));
        let r2 = c.cip(&wrap_us(&[0x10, 0x03, 0x20, 0x04, 0x24, 151, 0x30, 0x03, 4, 5, 6], &[0x01, 0x00]));
        assert_eq!((r, r2, adapter.assembly(151).unwrap()), (vec![0x90, 0, 0, 0], vec![0x90, 0, 0, 0], vec![4, 5, 6]));
    }

    #[test]
    fn two_originators_sharing_a_serial_each_feed_their_own_output() {
        let text = device(207)
            .replace("{ instance = 151, size = 2 } ]", "{ instance = 151, size = 2 }, { instance = 152, size = 4 }, { instance = 101, size = 8 } ]")
            .replace("connections = [ { config = 151, output = 150, input = 100 } ]", "connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 152, input = 101 } ]");
        let adapter = start(&config(&text)).unwrap();
        let (mut a, mut b) = (Conn::open(adapter.addr), Conn::open(adapter.addr));
        let (ua, ub) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
        let path_b = [0x20, 0x04, 0x24, 151, 0x2C, 152, 0x2C, 101];
        let (ra, ia) = a.cip_with(&fo_raw(0x0101, 0x00FE, 0x0BAD_CAFE, 20_000, 0, 4 + 6, 8 + 2, 0x01, &PATH), &[sockaddr_item(&ua)]);
        let (rb, ib) = b.cip_with(&fo_raw(0x0101, 0x0001, 7, 20_000, 0, 4 + 6, 8 + 2, 0x01, &path_b), &[sockaddr_item(&ub)]);
        assert_eq!((ra[2], rb[2]), (0, 0));
        let (ida, idb) = (u32::from_le_bytes(ra[4..8].try_into().unwrap()), u32::from_le_bytes(rb[4..8].try_into().unwrap()));
        ua.send_to(&class1(ida, 1, 1, Some(true), &[0xAA; 4]), o_to_t_addr(&ia)).unwrap();
        ub.send_to(&class1(idb, 1, 1, Some(true), &[0xBB; 4]), o_to_t_addr(&ib)).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let (oa, ob) = (adapter.assembly(150).unwrap(), adapter.assembly(152).unwrap());
        assert_ne!(ida, idb, "two open connections share an O->T id");
        assert_eq!((oa, ob), (vec![0xAA; 4], vec![0xBB; 4]));
    }

    #[test]
    fn a_client_whose_connect_returned_before_a_restart_is_closed_by_it() {
        let adapter = start(&config(&device(211))).unwrap();
        let mut survived = 0;
        let rounds = 200;
        for _ in 0..rounds {
            let mut late = TcpStream::connect(adapter.addr).unwrap();
            late.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
            late.write_all(&frame(0x65, 0, &[1, 0, 0, 0])).unwrap();
            adapter.restart();
            let mut h = [0u8; 28];
            if late.read_exact(&mut h).is_ok() && h[8..12] == [0, 0, 0, 0] {
                // Registered before the restart closed it, or after it returned: does it still
                // answer once the restart is back?
                let mut r = [0u8; 24];
                if late.write_all(&frame(0x63, 0, &[])).is_ok() && late.read_exact(&mut r).is_ok() && r[0] == 0x63 {
                    survived += 1;
                }
            }
            drop(late);
            adapter.restart();
        }
        assert_eq!(survived, 0, "{survived} of {rounds} connections made before restart() were served after it");
    }

    fn restart_under_pipelined_wrapped_opens(adapter: &EnipHandle) -> (TcpStream, UdpSocket, std::thread::JoinHandle<()>, std::thread::JoinHandle<()>) {
        let mut s = TcpStream::connect(adapter.addr).unwrap();
        s.set_nodelay(true).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(&frame(0x65, 0, &[1, 0, 0, 0])).unwrap();
        let r = read_frame(&mut s);
        let session = u32::from_le_bytes(r[4..8].try_into().unwrap());
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let inner = fo_raw(0x0101, 0x00FE, 0x0BAD_CAFE, 100_000, 0, 4 + 6, 8 + 2, 0x01, &PATH);
        let one = frame(0x6F, session, &rr_body(&wrap_us(&inner, &[0x01, 0x00]), &[sockaddr_item(&udp)]));
        let mut writer = s.try_clone().unwrap();
        let mut reader = s.try_clone().unwrap();
        let r = std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
            }
        });
        let w = std::thread::spawn(move || {
            let batch = one.repeat(200);
            for _ in 0..100 {
                if writer.write_all(&batch).is_err() {
                    break;
                }
            }
        });
        assert!(wait(Duration::from_secs(5), || adapter.status().connections.len() == 1), "the first open");
        std::thread::sleep(Duration::from_millis(3));
        adapter.restart();
        (s, udp, w, r)
    }

    #[test]
    fn a_restart_leaves_no_connection_a_wrapped_forward_open_in_flight_opened() {
        let adapter = start(&config(&device(204))).unwrap();
        let mut leaked = 0;
        for _ in 0..40 {
            let (s, _udp, w, r) = restart_under_pipelined_wrapped_opens(&adapter);
            if !adapter.status().connections.is_empty() {
                leaked += 1;
            }
            let _ = s.shutdown(std::net::Shutdown::Both);
            let _ = w.join();
            let _ = r.join();
            adapter.restart();
        }
        assert_eq!(leaked, 0, "restart() returned with a Class 1 connection open in {leaked} of 40 rounds");
    }

    #[test]
    fn a_t_to_o_item_of_port_0_names_the_standard_port() {
        let adapter = start(&config(&device(209))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut item = sockaddr_item(&udp);
        item.1[2] = 0;
        item.1[3] = 0;
        let (r, _) = c.cip_with(&fo_raw(0x0909, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, 0x01, &PATH), &[item]);
        assert_eq!(r[2], 0);
        assert_eq!(adapter.status().connections[0].sends_to, SocketAddr::from(([127, 0, 0, 1], 2222)));
    }
}

/// C-111's sixth refute round: the critic's probes (`~/.cache/veredas/critic-c111-r6/probes`), kept
/// as pins: the produced count every frame that went out, a send that fails taken back, and taken
/// back from its own connection when two originators chose the same T->O id.
mod round_6 {
    use std::net::UdpSocket;
    use std::time::{Duration, Instant};

    use veredas_maquinar::ethernetip::*;

    use super::round_5::{Conn, PATH, fo_raw, sockaddr_item};
    use super::{config, device};

    /// The frames waiting on `udp`, read till 100 ms pass without one.
    fn drain(udp: &UdpSocket) -> usize {
        let mut buf = [0u8; 1500];
        udp.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let mut n = 0;
        while udp.recv_from(&mut buf).is_ok() {
            n += 1;
        }
        n
    }

    /// The frames `udp` receives over `within`, production then stalled and the rest drained.
    fn received(adapter: &EnipHandle, udp: &UdpSocket, within: Duration) -> u64 {
        let mut buf = [0u8; 1500];
        udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (mut got, t) = (0, Instant::now());
        while t.elapsed() < within {
            udp.recv_from(&mut buf).unwrap();
            got += 1;
        }
        adapter.set_producing(false);
        (got + drain(udp)) as u64
    }

    #[test]
    fn the_produced_count_is_every_frame_that_went_out() {
        let adapter = start(&config(&device(221))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (r, _) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, 20_000, 2, 4 + 6, 8 + 2, 0x01, &PATH), &[sockaddr_item(&udp)]);
        assert_eq!(r[2], 0, "{r:02X?}");
        let got = received(&adapter, &udp, Duration::from_millis(600));
        assert_eq!(adapter.status().connections[0].produced, got, "the produced count against the frames received");
    }

    /// In a private network: UDP to port 47001 dropped on output, so a send there fails (EPERM).
    #[cfg(target_os = "linux")]
    fn drop_port_47001() {
        for rule in [&["add", "table", "inet", "t"][..], &["add", "chain", "inet", "t", "out", "{ type filter hook output priority 0; }"], &["add", "rule", "inet", "t", "out", "udp", "dport", "47001", "drop"]] {
            let out = std::process::Command::new("nft").args(rule).output().expect("nft");
            assert!(out.status.success(), "nft {rule:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_send_that_fails_is_taken_back() {
        veredas_aranha::netns::isolated("round_6::a_send_that_fails_is_taken_back", &[], || {
            drop_port_47001();
            let adapter = start(&config(&device(1))).unwrap();
            let mut c = Conn::open(adapter.addr);
            let dropped = UdpSocket::bind("127.0.0.1:47001").unwrap();
            let (r, _) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, 20_000, 2, 4 + 6, 8 + 2, 0x01, &PATH), &[sockaddr_item(&dropped)]);
            assert_eq!(r[2], 0, "{r:02X?}");
            std::thread::sleep(Duration::from_millis(1000));
            assert_eq!((drain(&dropped), adapter.status().connections[0].produced), (0, 0), "every send failed: none counted produced");
        });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_send_is_taken_back_from_its_own_connection() {
        veredas_aranha::netns::isolated("round_6::a_failed_send_is_taken_back_from_its_own_connection", &[], || {
            drop_port_47001();
            // Two connections whose originators chose the same T->O id (0x8000_0000 | serial).
            let text = device(1)
                .replace("{ instance = 151, size = 2 } ]", "{ instance = 151, size = 2 }, { instance = 152, size = 4 }, { instance = 101, size = 8 } ]")
                .replace("connections = [ { config = 151, output = 150, input = 100 } ]", "connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 152, input = 101 } ]");
            let adapter = start(&config(&text)).unwrap();
            let (mut a, mut b) = (Conn::open(adapter.addr), Conn::open(adapter.addr));
            let (ua, ub) = (UdpSocket::bind("127.0.0.1:47002").unwrap(), UdpSocket::bind("127.0.0.1:47001").unwrap());
            let path_b = [0x20, 0x04, 0x24, 151, 0x2C, 152, 0x2C, 101];
            let (ra, _) = a.cip_with(&fo_raw(0x0101, 0x00FE, 0x0BAD_CAFE, 20_000, 2, 4 + 6, 8 + 2, 0x01, &PATH), &[sockaddr_item(&ua)]);
            let (rb, _) = b.cip_with(&fo_raw(0x0101, 0x0001, 7, 20_000, 2, 4 + 6, 8 + 2, 0x01, &path_b), &[sockaddr_item(&ub)]);
            assert_eq!((ra[2], rb[2]), (0, 0));
            let got = received(&adapter, &ua, Duration::from_millis(1000));
            let s = adapter.status();
            assert_eq!(s.connections[0].t_to_o_id, s.connections[1].t_to_o_id, "one T->O id for both");
            assert_eq!((s.connections[0].produced, s.connections[1].produced, drain(&ub)), (got, 0, 0), "A's count its own, B's none");
        });
    }
}


/// C-111's seventh refute round: the critic's probes (`~/.cache/veredas/critic-c111-r7/probes`),
/// kept as pins (on the machine's lock: most count a connection's timeout or its RPI): a multiplier
/// of 0's timeout bounded from above and one past 7 taken as 7; idle frames and repeated counts
/// keeping a connection open, another host's and another size's not; the consumed count the frames
/// taken alone; a failed send opened first leaving the other connection's frames; two bools in one
/// byte; every point type little-endian on the wire; a Logix-order path's configuration data.
mod round_7 {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream, UdpSocket};
    use std::time::{Duration, Instant};

    use veredas_maquinar::ethernetip::*;

    fn config(text: &str) -> EnipConfig {
        toml::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    fn wait(within: Duration, mut what: impl FnMut() -> bool) -> bool {
        let started = Instant::now();
        while started.elapsed() < within {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        what()
    }

    fn device(host: u8) -> String {
        format!(
            "bind = \"127.0.0.{host}\"\nport = 0\nio_port = 0\n\
             identity = {{ vendor_id = 9, device_type = 7, product_code = 3, revision = \"2.5\", serial = 305419896, product_name = \"bench io\" }}\n\
             assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 2 }} ]\n\
             connections = [ {{ config = 151, output = 150, input = 100 }} ]\n"
        )
    }

    fn frame(command: u16, session: u32, body: &[u8]) -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(&command.to_le_bytes());
        f.extend_from_slice(&(body.len() as u16).to_le_bytes());
        f.extend_from_slice(&session.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(b"round-7!");
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(body);
        f
    }

    fn read_frame(s: &mut TcpStream) -> Vec<u8> {
        let mut h = [0u8; 24];
        s.read_exact(&mut h).unwrap();
        let len = u16::from_le_bytes([h[2], h[3]]) as usize;
        let mut b = vec![0u8; len];
        s.read_exact(&mut b).unwrap();
        [h.to_vec(), b].concat()
    }

    fn rr_body(request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 5, 0];
        b.extend_from_slice(&(2 + extra.len() as u16).to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&0x00B2u16.to_le_bytes());
        b.extend_from_slice(&(request.len() as u16).to_le_bytes());
        b.extend_from_slice(request);
        for (kind, data) in extra {
            b.extend_from_slice(&kind.to_le_bytes());
            b.extend_from_slice(&(data.len() as u16).to_le_bytes());
            b.extend_from_slice(data);
        }
        b
    }

    fn items(reply: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let b = &reply[24 + 6..];
        let n = u16::from_le_bytes([b[0], b[1]]) as usize;
        let mut at = 2;
        let mut out = Vec::new();
        for _ in 0..n {
            let kind = u16::from_le_bytes([b[at], b[at + 1]]);
            let len = u16::from_le_bytes([b[at + 2], b[at + 3]]) as usize;
            out.push((kind, b[at + 4..at + 4 + len].to_vec()));
            at += 4 + len;
        }
        out
    }

    struct Conn {
        s: TcpStream,
        session: u32,
    }

    impl Conn {
        fn open(addr: SocketAddr) -> Conn {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_nodelay(true).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(&frame(0x65, 0, &[1, 0, 0, 0])).unwrap();
            let r = read_frame(&mut s);
            assert_eq!(&r[8..12], &[0, 0, 0, 0]);
            let session = u32::from_le_bytes(r[4..8].try_into().unwrap());
            Conn { s, session }
        }
        fn cip_with(&mut self, request: &[u8], extra: &[(u16, Vec<u8>)]) -> (Vec<u8>, Vec<(u16, Vec<u8>)>) {
            self.s.write_all(&frame(0x6F, self.session, &rr_body(request, extra))).unwrap();
            let r = read_frame(&mut self.s);
            assert_eq!(&r[8..12], &[0, 0, 0, 0], "SendRRData status {r:02X?}");
            let it = items(&r);
            (it.iter().find(|i| i.0 == 0x00B2).unwrap().1.clone(), it)
        }
        fn cip(&mut self, request: &[u8]) -> Vec<u8> {
            self.cip_with(request, &[]).0
        }
    }

    fn sockaddr_item(udp: &UdpSocket) -> (u16, Vec<u8>) {
        let SocketAddr::V4(me) = udp.local_addr().unwrap() else { panic!() };
        let mut d = 2u16.to_be_bytes().to_vec();
        d.extend_from_slice(&me.port().to_be_bytes());
        d.extend_from_slice(&me.ip().octets());
        d.extend_from_slice(&[0; 8]);
        (0x8001, d)
    }

    fn o_to_t_addr(items: &[(u16, Vec<u8>)]) -> SocketAddr {
        let d = &items.iter().find(|i| i.0 == 0x8000).expect("an O->T item").1;
        SocketAddr::from(([d[4], d[5], d[6], d[7]], u16::from_be_bytes([d[2], d[3]])))
    }

    #[allow(clippy::too_many_arguments)]
    fn fo_raw(serial: u16, vendor: u16, originator: u32, rpi: u32, multiplier: u8, o_size: u16, t_size: u16, path: &[u8]) -> Vec<u8> {
        let mut b = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(0x8000_0000u32 | u32::from(serial)).to_le_bytes());
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&vendor.to_le_bytes());
        b.extend_from_slice(&originator.to_le_bytes());
        b.extend_from_slice(&[multiplier, 0, 0, 0]);
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | o_size).to_le_bytes());
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | t_size).to_le_bytes());
        b.push(0x01);
        b.push((path.len() / 2) as u8);
        b.extend_from_slice(path);
        b
    }

    fn class1(connection: u32, sequence: u32, count: u16, run: Option<bool>, data: &[u8]) -> Vec<u8> {
        let mut payload = count.to_le_bytes().to_vec();
        if let Some(r) = run {
            payload.extend_from_slice(&(r as u32).to_le_bytes());
        }
        payload.extend_from_slice(data);
        let mut f = 2u16.to_le_bytes().to_vec();
        f.extend_from_slice(&0x8002u16.to_le_bytes());
        f.extend_from_slice(&8u16.to_le_bytes());
        f.extend_from_slice(&connection.to_le_bytes());
        f.extend_from_slice(&sequence.to_le_bytes());
        f.extend_from_slice(&0x00B1u16.to_le_bytes());
        f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        f.extend_from_slice(&payload);
        f
    }

    const PATH: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];

    /// An open connection of `device(host)` at `rpi` and `multiplier`: the session, the originator's
    /// socket, the adapter's O->T id and where it consumes.
    fn opened(adapter: &EnipHandle, rpi: u32, multiplier: u8) -> (Conn, UdpSocket, u32, SocketAddr) {
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (r, it) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, rpi, multiplier, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]);
        assert_eq!(r[2], 0, "{r:02X?}");
        (c, udp, u32::from_le_bytes(r[4..8].try_into().unwrap()), o_to_t_addr(&it))
    }

    /// The multiplier 0 (x4, core's scanner's default and the commonest setting): a 50 ms connection
    /// whose originator falls silent is closed 200 ms after its last frame, not 400 (x8).
    #[test]
    fn a_multiplier_of_0_closes_four_rpis_after_the_last_frame() {
        let adapter = start(&config(&device(231))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 50_000, 0);
        for i in 1..=5u32 {
            udp.send_to(&class1(id, i, i as u16, Some(true), &[0; 4]), to).unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(wait(Duration::from_secs(3), || adapter.status().timed_out == 1));
        super::closed_by_silence(&adapter.status(), false, 200_000);
    }

    /// Idle frames are an originator's own frames: a connection fed idle frames at its RPI is not
    /// "silent" and stays open.
    #[test]
    fn idle_frames_keep_the_connection_open() {
        // Each idle frame feeds the watchdog, on the adapter's clock (re-based 2026-12-10: 600 ms of
        // frames on the test's clock): it moves when the watchdog was fed, and the deadline with it.
        // A timeout of 10.24 s (multiplier 7) that no stall of the test reaches.
        let adapter = start(&config(&device(232))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 20_000, 7);
        udp.send_to(&class1(id, 1, 1, Some(true), &[1, 0, 0, 0]), to).unwrap();
        fed_by(&adapter, &udp, to, 1, (2..=6).map(|i| class1(id, i, i as u16, Some(false), &[0; 4])));
    }

    /// Each frame fed in turn: taken (the consumed count), the time the watchdog was fed moving on
    /// with it and the deadline its timeout after that.
    fn fed_by(adapter: &EnipHandle, udp: &UdpSocket, to: SocketAddr, mut consumed: u64, frames: impl Iterator<Item = Vec<u8>>) {
        assert!(wait(Duration::from_secs(5), || adapter.status().connections.first().is_some_and(|c| c.consumed == consumed)));
        let mut fed = adapter.status().connections[0].fed_us;
        for f in frames {
            udp.send_to(&f, to).unwrap();
            consumed += 1;
            assert!(wait(Duration::from_secs(5), || adapter.status().connections.first().is_some_and(|c| c.consumed == consumed)), "frame {consumed} taken");
            let c = adapter.status().connections[0].clone();
            assert!(c.fed_us > fed && c.deadline_us == c.fed_us + c.timeout_us, "the watchdog fed: {c:?}");
            fed = c.fed_us;
        }
        assert_eq!(adapter.status().timed_out, 0);
    }

    /// Frames that do not feed the watchdog, sent after one that did: the time it was fed and its
    /// deadline stay where that one put them.
    fn not_fed_by(adapter: &EnipHandle, udp: &UdpSocket, to: SocketAddr, frames: impl Iterator<Item = Vec<u8>>) {
        assert!(wait(Duration::from_secs(5), || adapter.status().connections.first().is_some_and(|c| c.consumed == 1)));
        let before = adapter.status().connections[0].clone();
        for (strays, f) in (adapter.status().stray_frames + 1..).zip(frames) {
            udp.send_to(&f, to).unwrap();
            assert!(wait(Duration::from_secs(5), || adapter.status().stray_frames == strays), "the frame seen as stray");
        }
        let c = adapter.status().connections[0].clone();
        assert_eq!((c.consumed, c.fed_us, c.deadline_us), (1, before.fed_us, before.deadline_us), "the watchdog not fed: {c:?}");
    }

    /// Frames whose 16-bit count repeats (no new data, a newer 32-bit sequence) come from a live
    /// originator: the connection stays open.
    #[test]
    fn repeated_counts_keep_the_connection_open() {
        let adapter = start(&config(&device(233))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 20_000, 7);
        udp.send_to(&class1(id, 1, 7, Some(true), &[1, 0, 0, 0]), to).unwrap();
        fed_by(&adapter, &udp, to, 1, (2..=6).map(|i| class1(id, i, 7, Some(true), &[1, 0, 0, 0])));
    }

    /// A frame from another host is stray: it does not keep the originator's connection alive.
    #[test]
    fn another_host_s_frames_do_not_keep_it_open() {
        let adapter = start(&config(&device(234))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 20_000, 7);
        udp.send_to(&class1(id, 1, 1, Some(true), &[1, 0, 0, 0]), to).unwrap();
        let other = UdpSocket::bind("127.0.0.2:0").unwrap();
        not_fed_by(&adapter, &other, to, (2..=6).map(|i| class1(id, i, i as u16, Some(true), &[0; 4])));
    }

    /// A frame of another size is stray: it does not keep the connection alive.
    #[test]
    fn frames_of_another_size_do_not_keep_it_open() {
        let adapter = start(&config(&device(235))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 20_000, 7);
        udp.send_to(&class1(id, 1, 1, Some(true), &[1, 0, 0, 0]), to).unwrap();
        not_fed_by(&adapter, &udp, to, (2..=6).map(|i| class1(id, i, i as u16, Some(true), &[0; 5])));
    }

    /// The watchdog's own deadline, read from the close's record (C-111's re-base round, 2026-12-12:
    /// the keep-open tests read the status): frames that feed it (an idle one, a repeated count)
    /// move it, frames that do not (another host's, another size's, a stale one) leave it, and the
    /// connection closes its timeout after the last that fed it, 2.56 s (20 ms × 4 << 5).
    #[test]
    fn the_close_comes_its_timeout_after_the_last_frame_that_fed_the_watchdog() {
        let adapter = start(&config(&device(237))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 20_000, 5);
        udp.send_to(&class1(id, 1, 1, Some(true), &[1, 0, 0, 0]), to).unwrap();
        fed_by(&adapter, &udp, to, 1, [class1(id, 2, 2, Some(false), &[0; 4]), class1(id, 3, 2, Some(true), &[0; 4])].into_iter());
        UdpSocket::bind("127.0.0.2:0").unwrap().send_to(&class1(id, 4, 3, Some(true), &[0; 4]), to).unwrap();
        udp.send_to(&class1(id, 5, 4, Some(true), &[0; 5]), to).unwrap();
        udp.send_to(&class1(id, 1, 5, Some(true), &[0; 4]), to).unwrap();
        assert!(wait(Duration::from_secs(5), || { let s = adapter.status(); s.stray_frames == 2 && s.stale_frames == 1 }));
        assert!(wait(Duration::from_secs(10), || adapter.status().timed_out == 1), "never closed");
        let s = adapter.status();
        assert_eq!(s.connections.len(), 0);
        super::closed_by_silence(&s, false, 2_560_000);
    }

    /// The consumed count is the frames taken: not a stale one, not a stray one.
    #[test]
    fn the_consumed_count_is_the_frames_taken_alone() {
        let adapter = start(&config(&device(236))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 100_000, 2);
        udp.send_to(&class1(id, 10, 1, Some(true), &[1, 0, 0, 0]), to).unwrap();
        assert!(wait(Duration::from_secs(2), || adapter.status().connections[0].consumed == 1));
        udp.send_to(&class1(id, 9, 2, Some(true), &[1, 0, 0, 0]), to).unwrap();
        udp.send_to(&class1(id, 10, 3, Some(true), &[1, 0, 0, 0]), to).unwrap();
        udp.send_to(&class1(id, 11, 4, Some(true), &[1, 0, 0, 0, 0]), to).unwrap();
        UdpSocket::bind("127.0.0.2:0").unwrap().send_to(&class1(id, 12, 5, Some(true), &[1, 0, 0, 0]), to).unwrap();
        assert!(wait(Duration::from_secs(2), || { let s = adapter.status(); s.stale_frames == 2 && s.stray_frames == 2 }));
        std::thread::sleep(Duration::from_millis(50));
        let s = adapter.status();
        assert_eq!((s.connections[0].consumed, s.stale_frames, s.stray_frames), (1, 2, 2));
    }

    #[cfg(target_os = "linux")]
    fn drain(udp: &UdpSocket) -> usize {
        let mut buf = [0u8; 1500];
        udp.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let mut n = 0;
        while udp.recv_from(&mut buf).is_ok() {
            n += 1;
        }
        n
    }

    #[cfg(target_os = "linux")]
    fn drop_port_47001() {
        for rule in [&["add", "table", "inet", "t"][..], &["add", "chain", "inet", "t", "out", "{ type filter hook output priority 0; }"], &["add", "rule", "inet", "t", "out", "udp", "dport", "47001", "drop"]] {
            let out = std::process::Command::new("nft").args(rule).output().expect("nft");
            assert!(out.status.success(), "nft {rule:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    /// Round 6's pin, the failing connection opened first: a failed send is its own connection's
    /// alone, so the other's frames still go out and its count is what it received.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_send_first_leaves_the_other_connection_s_frames() {
        veredas_aranha::netns::isolated("round_7::a_failed_send_first_leaves_the_other_connection_s_frames", &[], || {
            drop_port_47001();
            let text = device(1)
                .replace("{ instance = 151, size = 2 } ]", "{ instance = 151, size = 2 }, { instance = 152, size = 4 }, { instance = 101, size = 8 } ]")
                .replace("connections = [ { config = 151, output = 150, input = 100 } ]", "connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 152, input = 101 } ]");
            let adapter = start(&config(&text)).unwrap();
            let (mut a, mut b) = (Conn::open(adapter.addr), Conn::open(adapter.addr));
            let (ua, ub) = (UdpSocket::bind("127.0.0.1:47002").unwrap(), UdpSocket::bind("127.0.0.1:47001").unwrap());
            let path_b = [0x20, 0x04, 0x24, 151, 0x2C, 152, 0x2C, 101];
            // B, whose sends fail, first; then A.
            let (rb, _) = b.cip_with(&fo_raw(0x0101, 0x0001, 7, 20_000, 2, 4 + 6, 8 + 2, &path_b), &[sockaddr_item(&ub)]);
            let (ra, _) = a.cip_with(&fo_raw(0x0202, 0x00FE, 0x0BAD_CAFE, 20_000, 2, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&ua)]);
            assert_eq!((ra[2], rb[2]), (0, 0));
            let mut buf = [0u8; 1500];
            // A's frames go on while B's every send fails (2026-12-12: counted, not a second's
            // window of the test's clock, which measured a pace): 25 of them, then the knob.
            ua.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut got = 0u64;
            while got < 25 {
                ua.recv_from(&mut buf).unwrap_or_else(|e| panic!("A's frame {got}: {e}"));
                got += 1;
            }
            adapter.set_producing(false);
            got += drain(&ua) as u64;
            let s = adapter.status();
            let by_vendor = |v: u16| s.connections.iter().find(|c| c.vendor == v).unwrap().clone();
            let (ca, cb) = (by_vendor(0x00FE), by_vendor(0x0001));
            assert_eq!((ca.produced, cb.produced), (got, 0));
            // Every slot of each produced or skipped once: B's failed sends and the knob's slots skipped.
            for c in [&ca, &cb] {
                let slots = (c.served_us - c.opened_us) / u64::from(c.t_to_o_rpi_us) + 1;
                assert_eq!(c.produced + c.produce_skipped, slots, "{c:?}");
            }
        });
    }

    /// Two bools on one byte (the reference allows them on different bits): setting one leaves the
    /// other, on the plant side and on the wire; reading one reads its bit alone.
    #[test]
    fn bools_sharing_a_byte_are_their_own_bits() {
        let text = device(238).replace(
            "connections = [ { config = 151, output = 150, input = 100 } ]\n",
            "connections = [ { config = 151, output = 150, input = 100 } ]\npoints = [ { name = \"a\", assembly = 100, byte = 0, bit = 3 }, { name = \"b\", assembly = 100, byte = 0, bit = 4 }, { name = \"c\", assembly = 150, byte = 0, bit = 0 }, { name = \"d\", assembly = 150, byte = 0, bit = 1 } ]\n",
        );
        let adapter = start(&config(&text)).unwrap();
        adapter.set("a", "true").unwrap();
        adapter.set("b", "true").unwrap();
        adapter.set("a", "false").unwrap();
        let mut c = Conn::open(adapter.addr);
        let r = c.cip(&[0x0E, 0x03, 0x20, 0x04, 0x24, 100, 0x30, 0x03]);
        let w = c.cip(&[0x10, 0x03, 0x20, 0x04, 0x24, 150, 0x30, 0x03, 0x02, 0, 0, 0]);
        let seen = (r[4], adapter.get("a").unwrap(), adapter.get("b").unwrap(), w[2], adapter.get("c").unwrap(), adapter.get("d").unwrap());
        assert_eq!(seen, (0x10, Value::Bool(false), Value::Bool(true), 0, Value::Bool(false), Value::Bool(true)));
    }

    /// Every point type is little-endian in the assembly's bytes, as CIP carries it: the plant side's
    /// values read over the wire, and the wire's bytes read by point.
    #[test]
    fn every_type_is_little_endian_on_the_wire() {
        let text = device(239)
            .replace("{ instance = 100, size = 8 }", "{ instance = 100, size = 12 }")
            .replace("{ instance = 150, size = 4 }", "{ instance = 150, size = 12 }")
            .replace(
                "connections = [ { config = 151, output = 150, input = 100 } ]\n",
                "connections = [ { config = 151, output = 150, input = 100 } ]\npoints = [\n\
                 { name = \"u8\", assembly = 100, byte = 0, type = \"u8\", value = \"171\" },\n\
                 { name = \"i8\", assembly = 100, byte = 1, type = \"i8\", value = \"-2\" },\n\
                 { name = \"i16\", assembly = 100, byte = 2, type = \"i16\", value = \"-2\" },\n\
                 { name = \"u32\", assembly = 100, byte = 4, type = \"u32\", value = \"16909060\" },\n\
                 { name = \"i32\", assembly = 100, byte = 8, type = \"i32\", value = \"-3\" },\n\
                 { name = \"ou8\", assembly = 150, byte = 0, type = \"u8\" },\n\
                 { name = \"oi8\", assembly = 150, byte = 1, type = \"i8\" },\n\
                 { name = \"oi16\", assembly = 150, byte = 2, type = \"i16\" },\n\
                 { name = \"ou32\", assembly = 150, byte = 4, type = \"u32\" },\n\
                 { name = \"oi32\", assembly = 150, byte = 8, type = \"i32\" },\n]\n",
            );
        let adapter = start(&config(&text)).unwrap();
        let mut c = Conn::open(adapter.addr);
        let r = c.cip(&[0x0E, 0x03, 0x20, 0x04, 0x24, 100, 0x30, 0x03]);
        let want_in = [0xAB, 0xFE, 0xFE, 0xFF, 0x04, 0x03, 0x02, 0x01, 0xFD, 0xFF, 0xFF, 0xFF];
        let mut set = vec![0x10, 0x03, 0x20, 0x04, 0x24, 150, 0x30, 0x03];
        set.extend_from_slice(&[0x12, 0x80, 0x34, 0x92, 0x78, 0x56, 0x34, 0x12, 0x00, 0x00, 0x00, 0x80]);
        let w = c.cip(&set);
        assert_eq!(w[2], 0, "the write's status: {w:02X?}");
        let got_out: Vec<Value> = ["ou8", "oi8", "oi16", "ou32", "oi32"].iter().map(|n| adapter.get(n).unwrap()).collect();
        assert_eq!(&r[4..], &want_in);
        assert_eq!(got_out, vec![Value::U8(0x12), Value::I8(-128), Value::I16(-28108), Value::U32(0x1234_5678), Value::I32(i32::MIN)]);
    }

    /// A multiplier past 7 (CIP reserves them) is taken as 7: at a 2 ms RPI, closed 2 ms x (4 << 7) =
    /// 1024 ms after the last frame, not 2048 (round 7: the clamp was the code's, the clause's formula
    /// unclamped).
    #[test]
    fn a_multiplier_past_7_is_taken_as_7() {
        let adapter = start(&config(&device(240))).unwrap();
        let (_c, udp, id, to) = opened(&adapter, 2_000, 8);
        udp.send_to(&class1(id, 1, 1, Some(true), &[0; 4]), to).unwrap();
        assert!(wait(Duration::from_secs(5), || adapter.status().timed_out == 1));
        super::closed_by_silence(&adapter.status(), false, 1_024_000);
    }

    /// A Logix-style connection path, its configuration data last (after the connection points), and
    /// an electronic key first: taken, the data written into the configuration assembly.
    #[test]
    fn configuration_data_after_the_connection_points_is_written() {
        let adapter = start(&config(&device(241))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let path = [0x34, 0x04, 9, 0, 7, 0, 3, 0, 0x82, 1, 0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100, 0x80, 0x01, 7, 8];
        let (r, _) = c.cip_with(&fo_raw(0x0B0B, 0x0001, 42, 20_000, 0, 4 + 6, 8 + 2, &path), &[sockaddr_item(&udp)]);
        assert_eq!((r[2], adapter.assembly(151).unwrap()), (0, vec![7, 8]));
    }
}


/// C-111's eighth refute round: the critic's probes (`~/.cache/veredas/critic-c111-r8/probes`),
/// kept as pins: a ListIdentity answer not answered on UDP; a refused Forward_Open writing no
/// configuration; a u16 the plant side sets and an f32 the wire writes, little-endian.
mod round_8 {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream, UdpSocket};
    use std::time::{Duration, Instant};

    use veredas_maquinar::ethernetip::*;

    fn config(text: &str) -> EnipConfig {
        toml::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    fn wait(within: Duration, mut what: impl FnMut() -> bool) -> bool {
        let started = Instant::now();
        while started.elapsed() < within {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        what()
    }

    fn device(host: u8) -> String {
        format!(
            "bind = \"127.0.0.{host}\"\nport = 0\nio_port = 0\n\
             identity = {{ vendor_id = 9, device_type = 7, product_code = 3, revision = \"2.5\", serial = 305419896, product_name = \"bench io\" }}\n\
             assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 2 }} ]\n\
             connections = [ {{ config = 151, output = 150, input = 100 }} ]\n"
        )
    }

    fn frame(command: u16, session: u32, body: &[u8]) -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(&command.to_le_bytes());
        f.extend_from_slice(&(body.len() as u16).to_le_bytes());
        f.extend_from_slice(&session.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(b"round-8!");
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(body);
        f
    }

    fn read_frame(s: &mut TcpStream) -> Vec<u8> {
        let mut h = [0u8; 24];
        s.read_exact(&mut h).unwrap();
        let len = u16::from_le_bytes([h[2], h[3]]) as usize;
        let mut b = vec![0u8; len];
        s.read_exact(&mut b).unwrap();
        [h.to_vec(), b].concat()
    }

    fn rr_body(request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 5, 0];
        b.extend_from_slice(&(2 + extra.len() as u16).to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&0x00B2u16.to_le_bytes());
        b.extend_from_slice(&(request.len() as u16).to_le_bytes());
        b.extend_from_slice(request);
        for (kind, data) in extra {
            b.extend_from_slice(&kind.to_le_bytes());
            b.extend_from_slice(&(data.len() as u16).to_le_bytes());
            b.extend_from_slice(data);
        }
        b
    }

    fn items(reply: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let b = &reply[24 + 6..];
        let n = u16::from_le_bytes([b[0], b[1]]) as usize;
        let mut at = 2;
        let mut out = Vec::new();
        for _ in 0..n {
            let kind = u16::from_le_bytes([b[at], b[at + 1]]);
            let len = u16::from_le_bytes([b[at + 2], b[at + 3]]) as usize;
            out.push((kind, b[at + 4..at + 4 + len].to_vec()));
            at += 4 + len;
        }
        out
    }

    struct Conn {
        s: TcpStream,
        session: u32,
    }

    impl Conn {
        fn open(addr: SocketAddr) -> Conn {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_nodelay(true).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(&frame(0x65, 0, &[1, 0, 0, 0])).unwrap();
            let r = read_frame(&mut s);
            assert_eq!(&r[8..12], &[0, 0, 0, 0]);
            let session = u32::from_le_bytes(r[4..8].try_into().unwrap());
            Conn { s, session }
        }
        fn cip_with(&mut self, request: &[u8], extra: &[(u16, Vec<u8>)]) -> (Vec<u8>, Vec<(u16, Vec<u8>)>) {
            self.s.write_all(&frame(0x6F, self.session, &rr_body(request, extra))).unwrap();
            let r = read_frame(&mut self.s);
            assert_eq!(&r[8..12], &[0, 0, 0, 0], "SendRRData status {r:02X?}");
            let it = items(&r);
            (it.iter().find(|i| i.0 == 0x00B2).unwrap().1.clone(), it)
        }
        fn cip(&mut self, request: &[u8]) -> Vec<u8> {
            self.cip_with(request, &[]).0
        }
    }

    fn sockaddr_item(udp: &UdpSocket) -> (u16, Vec<u8>) {
        let SocketAddr::V4(me) = udp.local_addr().unwrap() else { panic!() };
        let mut d = 2u16.to_be_bytes().to_vec();
        d.extend_from_slice(&me.port().to_be_bytes());
        d.extend_from_slice(&me.ip().octets());
        d.extend_from_slice(&[0; 8]);
        (0x8001, d)
    }

    fn o_to_t_addr(items: &[(u16, Vec<u8>)]) -> SocketAddr {
        let d = &items.iter().find(|i| i.0 == 0x8000).expect("an O->T item").1;
        SocketAddr::from(([d[4], d[5], d[6], d[7]], u16::from_be_bytes([d[2], d[3]])))
    }

    #[allow(clippy::too_many_arguments)]
    fn fo_raw(serial: u16, vendor: u16, originator: u32, rpi: u32, multiplier: u8, o_size: u16, t_size: u16, path: &[u8]) -> Vec<u8> {
        let mut b = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(0x8000_0000u32 | u32::from(serial)).to_le_bytes());
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&vendor.to_le_bytes());
        b.extend_from_slice(&originator.to_le_bytes());
        b.extend_from_slice(&[multiplier, 0, 0, 0]);
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | o_size).to_le_bytes());
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | t_size).to_le_bytes());
        b.push(0x01);
        b.push((path.len() / 2) as u8);
        b.extend_from_slice(path);
        b
    }

    fn class1(connection: u32, sequence: u32, count: u16, run: Option<bool>, data: &[u8]) -> Vec<u8> {
        let mut payload = count.to_le_bytes().to_vec();
        if let Some(r) = run {
            payload.extend_from_slice(&(r as u32).to_le_bytes());
        }
        payload.extend_from_slice(data);
        let mut f = 2u16.to_le_bytes().to_vec();
        f.extend_from_slice(&0x8002u16.to_le_bytes());
        f.extend_from_slice(&8u16.to_le_bytes());
        f.extend_from_slice(&connection.to_le_bytes());
        f.extend_from_slice(&sequence.to_le_bytes());
        f.extend_from_slice(&0x00B1u16.to_le_bytes());
        f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        f.extend_from_slice(&payload);
        f
    }

    fn status_of(reply: &[u8]) -> (u8, Vec<u16>) {
        let n = reply[3] as usize;
        (reply[2], (0..n).map(|i| u16::from_le_bytes([reply[4 + 2 * i], reply[5 + 2 * i]])).collect())
    }

    const PATH: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];

    fn list_identity_request() -> Vec<u8> {
        frame(0x63, 0, &[])
    }

    /// A ListIdentity answer (the adapter's own, as another adapter's would be) sent back to it from
    /// an ordinary socket is not answered: it was, so two adapters answered each other for ever (one
    /// datagram with a forged source started it, some 31 000 answers a second each).
    #[test]
    fn a_list_identity_answer_is_not_answered() {
        let a = start(&config("bind = \"127.0.0.84\"\nport = 0\nio_port = 0\n")).unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        udp.send_to(&list_identity_request(), a.addr).unwrap();
        let mut buf = [0u8; 600];
        let (n, _) = udp.recv_from(&mut buf).unwrap();
        let answer = buf[..n].to_vec();
        udp.send_to(&answer, a.addr).unwrap();
        let again = udp.recv_from(&mut buf).map(|(n, _)| buf[..n].to_vec());
        assert!(again.is_err(), "an answer was answered as a request");
    }

    /// A Forward_Open the adapter refuses changes nothing: its configuration data (a data segment
    /// of the configuration assembly's own size) is not written when the open is refused for its O->T
    /// size, its RPI, or an output another connection owns (a second scanner's open to an owned
    /// device: its configuration must not land under the owner's connection).
    #[test]
    fn a_refused_forward_open_writes_no_configuration() {
        let adapter = start(&config(&device(81))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let with_data = |d: [u8; 2]| [&[0x20, 0x04, 0x24, 151, 0x80, 0x01][..], &d[..], &[0x2C, 150, 0x2C, 100][..]].concat();
        let (r1, _) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, 20_000, 0, 4, 8 + 2, &with_data([1, 2])), &[sockaddr_item(&udp)]);
        let (r2, _) = c.cip_with(&fo_raw(0x0102, 0x00FE, 1, 500, 0, 4 + 6, 8 + 2, &with_data([3, 4])), &[sockaddr_item(&udp)]);
        let after_two = adapter.assembly(151).unwrap();
        let (r3, _) = c.cip_with(&fo_raw(0x0103, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]);
        let (r4, _) = c.cip_with(&fo_raw(0x0104, 0x0001, 7, 20_000, 0, 4 + 6, 8 + 2, &with_data([5, 6])), &[sockaddr_item(&udp)]);
        let after_owned = adapter.assembly(151).unwrap();
        assert_eq!((status_of(&r1), status_of(&r2), status_of(&r3).0, status_of(&r4)), ((1, vec![0x0127, 10]), (1, vec![0x0111]), 0, (1, vec![0x0106])));
        assert_eq!((after_two, after_owned), (vec![0, 0], vec![0, 0]), "a refused Forward_Open wrote its configuration");
    }


    /// A u16 the plant side sets (the reference's own example: "a speed the plant side sets", a
    /// u16 of the input assembly) goes out little-endian, read explicitly and in the produced frames.
    #[test]
    fn a_u16_the_plant_side_sets_goes_out_little_endian() {
        let text = format!("{}points = [ {{ name = \"speed\", assembly = 100, byte = 2, type = \"u16\" }} ]\n", device(82));
        let adapter = start(&config(&text)).unwrap();
        adapter.set("speed", "4660").unwrap();
        let mut c = Conn::open(adapter.addr);
        let r = c.cip(&[0x0E, 0x03, 0x20, 0x04, 0x24, 100, 0x30, 0x03]);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (o, _) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]);
        assert_eq!(o[2], 0);
        let mut buf = [0u8; 1500];
        let (n, _) = udp.recv_from(&mut buf).unwrap();
        let f = ethernetip_connections::decode_frame(&buf[..n], false).unwrap();
        assert_eq!((&r[6..8], &f.data[2..4]), (&[0x34, 0x12][..], &[0x34, 0x12][..]));
    }


    /// An f32 the wire writes (explicitly or in a run frame) is read little-endian by the plant.
    #[test]
    fn an_f32_the_wire_writes_is_read_little_endian() {
        let text = format!("{}points = [ {{ name = \"spf\", assembly = 150, byte = 0, type = \"f32\" }} ]\n", device(83));
        let adapter = start(&config(&text)).unwrap();
        let mut c = Conn::open(adapter.addr);
        let mut set = vec![0x10, 0x03, 0x20, 0x04, 0x24, 150, 0x30, 0x03];
        set.extend_from_slice(&12.5f32.to_le_bytes());
        let w = c.cip(&set);
        let explicit = adapter.get("spf").unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (o, it) = c.cip_with(&fo_raw(0x0101, 0x00FE, 1, 20_000, 0, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]);
        assert_eq!((w[2], o[2]), (0, 0));
        let id = u32::from_le_bytes(o[4..8].try_into().unwrap());
        udp.send_to(&class1(id, 1, 1, Some(true), &(-3.0f32).to_le_bytes()), o_to_t_addr(&it)).unwrap();
        assert!(wait(Duration::from_secs(2), || adapter.assembly(150).unwrap() == (-3.0f32).to_le_bytes()), "the run frame landed");
        let consumed = adapter.get("spf").unwrap();
        assert_eq!((explicit, consumed), (Value::F32(12.5), Value::F32(-3.0)));
    }
}

/// Refute round 9's probes (the critic's, `~/.cache/veredas/critic-c111-r9/probes`), kept as pins:
/// a header whose status or options are set ignored on UDP and TCP, the configuration's refusals
/// no assertion read, a Forward_Open refused for the limit writing no configuration, and
/// Get_Attributes_All stating the owned bit.
mod round_9 {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream, UdpSocket};
    use std::time::{Duration, Instant};

    use veredas_maquinar::ethernetip::*;

    use super::{config, refused};

    fn device(host: u8) -> String {
        format!(
            "bind = \"127.0.0.{host}\"\nport = 0\nio_port = 0\n\
             identity = {{ vendor_id = 9, device_type = 7, product_code = 3, revision = \"2.5\", serial = 305419896, product_name = \"bench io\" }}\n\
             assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 2 }} ]\n\
             connections = [ {{ config = 151, output = 150, input = 100 }} ]\n"
        )
    }

    fn frame_with(command: u16, session: u32, status: u32, options: u32, context: &[u8; 8], body: &[u8]) -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(&command.to_le_bytes());
        f.extend_from_slice(&(body.len() as u16).to_le_bytes());
        f.extend_from_slice(&session.to_le_bytes());
        f.extend_from_slice(&status.to_le_bytes());
        f.extend_from_slice(context);
        f.extend_from_slice(&options.to_le_bytes());
        f.extend_from_slice(body);
        f
    }

    fn frame(command: u16, session: u32, body: &[u8]) -> Vec<u8> {
        frame_with(command, session, 0, 0, b"round-9!", body)
    }

    fn read_frame(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
        let mut h = [0u8; 24];
        s.read_exact(&mut h)?;
        let mut b = vec![0u8; usize::from(u16::from_le_bytes([h[2], h[3]]))];
        s.read_exact(&mut b)?;
        Ok([h.to_vec(), b].concat())
    }

    fn rr_body(request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 5, 0];
        b.extend_from_slice(&(2 + extra.len() as u16).to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&0x00B2u16.to_le_bytes());
        b.extend_from_slice(&(request.len() as u16).to_le_bytes());
        b.extend_from_slice(request);
        for (kind, data) in extra {
            b.extend_from_slice(&kind.to_le_bytes());
            b.extend_from_slice(&(data.len() as u16).to_le_bytes());
            b.extend_from_slice(data);
        }
        b
    }

    /// The reply's CIP answer (its unconnected data item).
    fn answer(reply: &[u8]) -> Vec<u8> {
        let b = &reply[24 + 6..];
        let n = usize::from(u16::from_le_bytes([b[0], b[1]]));
        let mut at = 2;
        for _ in 0..n {
            let kind = u16::from_le_bytes([b[at], b[at + 1]]);
            let len = usize::from(u16::from_le_bytes([b[at + 2], b[at + 3]]));
            if kind == 0x00B2 {
                return b[at + 4..at + 4 + len].to_vec();
            }
            at += 4 + len;
        }
        panic!("no data item: {reply:02X?}")
    }

    struct Conn {
        s: TcpStream,
        session: u32,
    }

    impl Conn {
        fn open(addr: SocketAddr) -> Conn {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_nodelay(true).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(&frame(0x65, 0, &[1, 0, 0, 0])).unwrap();
            let r = read_frame(&mut s).unwrap();
            assert_eq!(&r[8..12], &[0, 0, 0, 0]);
            let session = u32::from_le_bytes(r[4..8].try_into().unwrap());
            Conn { s, session }
        }

        fn cip_with(&mut self, request: &[u8], extra: &[(u16, Vec<u8>)]) -> Vec<u8> {
            self.s.write_all(&frame(0x6F, self.session, &rr_body(request, extra))).unwrap();
            let r = read_frame(&mut self.s).unwrap();
            assert_eq!(&r[8..12], &[0, 0, 0, 0], "SendRRData status {r:02X?}");
            answer(&r)
        }
    }

    fn sockaddr_item(udp: &UdpSocket) -> (u16, Vec<u8>) {
        let SocketAddr::V4(me) = udp.local_addr().unwrap() else { panic!("not IPv4") };
        let mut d = 2u16.to_be_bytes().to_vec();
        d.extend_from_slice(&me.port().to_be_bytes());
        d.extend_from_slice(&me.ip().octets());
        d.extend_from_slice(&[0; 8]);
        (0x8001, d)
    }

    /// A Forward_Open of serial `serial`, both RPIs `rpi`, the sizes given, along `path`.
    fn forward_open(serial: u16, rpi: u32, o_size: u16, t_size: u16, path: &[u8]) -> Vec<u8> {
        let mut b = vec![0x54, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05];
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&(0x8000_0000u32 | u32::from(serial)).to_le_bytes());
        b.extend_from_slice(&serial.to_le_bytes());
        b.extend_from_slice(&0x00FEu16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | o_size).to_le_bytes());
        b.extend_from_slice(&rpi.to_le_bytes());
        b.extend_from_slice(&((2u16 << 13) | t_size).to_le_bytes());
        b.push(0x01);
        b.push((path.len() / 2) as u8);
        b.extend_from_slice(path);
        b
    }

    fn status_of(reply: &[u8]) -> (u8, Vec<u16>) {
        let n = usize::from(reply[3]);
        (reply[2], (0..n).map(|i| u16::from_le_bytes([reply[4 + 2 * i], reply[5 + 2 * i]])).collect())
    }

    const PATH: [u8; 8] = [0x20, 0x04, 0x24, 151, 0x2C, 150, 0x2C, 100];

    /// A ListIdentity whose status is 1 or 0x0065 (an error answer has no data either) or whose
    /// options are 1: no answer on UDP or on TCP, where the session goes on and answers the
    /// plain one after them (Vol 2 2-3.3 and 2-3.5; each was answered).
    #[test]
    fn a_header_whose_status_or_options_are_set_is_ignored() {
        let a = start(&config("bind = \"127.0.0.96\"\nport = 0\nio_port = 0\n")).unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let mut buf = [0u8; 600];
        let mut tcp = TcpStream::connect(a.addr).unwrap();
        tcp.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let mut got = Vec::new();
        for (what, status, options) in [("status 1", 1u32, 0u32), ("status 0x0065", 0x65, 0), ("options 1", 0, 1), ("plain", 0, 0)] {
            udp.send_to(&frame_with(0x63, 0, status, options, b"udp-ask!", &[]), a.addr).unwrap();
            let by_udp = udp.recv_from(&mut buf).is_ok();
            tcp.write_all(&frame_with(0x63, 0, status, options, b"tcp-ask!", &[])).unwrap();
            let by_tcp = read_frame(&mut tcp).map(|r| r[12..20] == *b"tcp-ask!").ok();
            got.push((what, by_udp, by_tcp));
        }
        assert_eq!(got, [("status 1", false, None), ("status 0x0065", false, None), ("options 1", false, None), ("plain", true, Some(true))]);
        assert_eq!(a.status().commands.get(&0x63), Some(&2), "the two plain ones counted alone");
    }

    /// A peer that answers the adapter's ListIdentity answer with an error answer of no data
    /// (status 0x0065): the adapter answers once, not for ever (18 283 times in 500 ms).
    #[test]
    fn an_error_answer_of_no_data_is_not_answered() {
        let a = start(&config("bind = \"127.0.0.97\"\nport = 0\nio_port = 0\n")).unwrap();
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        peer.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        peer.send_to(&frame(0x63, 0, &[]), a.addr).unwrap();
        let mut buf = [0u8; 600];
        let started = Instant::now();
        let mut answers = 0u64;
        while started.elapsed() < Duration::from_millis(500) {
            if let Ok((_, from)) = peer.recv_from(&mut buf) {
                answers += 1;
                if u16::from_le_bytes([buf[2], buf[3]]) != 0 {
                    peer.send_to(&frame_with(0x63, 0, 0x65, 0, b"round-9!", &[]), from).unwrap();
                }
            }
        }
        assert_eq!(answers, 1);
    }

    /// The configuration's refusals no assertion read, each by its text: an RPI range from 0 (an
    /// RPI of 0 spun the Class 1 loop for ever), a session limit of 0 (an adapter nobody can
    /// register with), a connection's config or output naming no assembly, a major past 127 and a
    /// minor of 0, a product name not ASCII, an empty point name, and a bool and a wider point
    /// sharing a byte either way.
    #[test]
    fn the_configuration_s_other_refusals_are_named() {
        let base = |rest: &str| format!("assemblies = [ {{ instance = 100, size = 8 }}, {{ instance = 150, size = 4 }}, {{ instance = 151, size = 0 }} ]\n{rest}");
        let got: Vec<String> = [
            "rpi_min_us = 0".to_string(),
            "max_sessions = 0".to_string(),
            base("connections = [ { config = 152, output = 150, input = 100 } ]"),
            base("connections = [ { config = 151, output = 152, input = 100 } ]"),
            "identity = { revision = \"128.1\" }".to_string(),
            "identity = { revision = \"1.0\" }".to_string(),
            "identity = { product_name = \"b\u{e9}nch\" }".to_string(),
            base("points = [ { name = \"\", assembly = 100, byte = 0 } ]"),
            base("points = [ { name = \"a\", assembly = 100, byte = 0, bit = 3 }, { name = \"b\", assembly = 100, byte = 0 } ]"),
            base("points = [ { name = \"a\", assembly = 100, byte = 0, type = \"u8\" }, { name = \"b\", assembly = 100, byte = 0, bit = 2 } ]"),
            base("points = [ { name = \"a\", assembly = 100, byte = 0, type = \"u16\" }, { name = \"b\", assembly = 100, byte = 1, bit = 7 } ]"),
        ]
        .iter()
        .map(|t| refused(t))
        .collect();
        assert_eq!(
            got,
            [
                "ethernetip: the RPI range 0..=10000000 us is empty",
                "ethernetip: a limit of 0 lets nobody in",
                "ethernetip.connections[0].config: no assembly 152",
                "ethernetip.connections[0].output: no assembly 152",
                "ethernetip.identity.revision: `128.1`: a major revision is 1 to 127 and a minor 1 to 255",
                "ethernetip.identity.revision: `1.0`: a major revision is 1 to 127 and a minor 1 to 255",
                "ethernetip.identity.product_name: at most 32 ASCII characters",
                "ethernetip.points[0]: a point's name is not empty and has no surrounding whitespace",
                "ethernetip.points[1] (`b`): it overlaps point `a`",
                "ethernetip.points[1] (`b`): it overlaps point `a`",
                "ethernetip.points[1] (`b`): it overlaps point `a`",
            ]
        );
    }

    /// A limit of one connection, a second Forward_Open carrying configuration data refused
    /// 0x0113: the configuration assembly still [0, 0] (written before the limit's check, it was
    /// [9, 9]).
    #[test]
    fn a_forward_open_refused_for_the_limit_writes_no_configuration() {
        let text = "bind = \"127.0.0.93\"\nport = 0\nio_port = 0\nmax_connections = 1\n\
            assemblies = [ { instance = 100, size = 8 }, { instance = 150, size = 4 }, { instance = 151, size = 2 }, { instance = 152, size = 4 } ]\n\
            connections = [ { config = 151, output = 150, input = 100 }, { config = 151, output = 152, input = 100 } ]\n";
        let adapter = start(&config(text)).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let first = c.cip_with(&forward_open(0x0201, 20_000, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)]);
        let with_data = [0x20, 0x04, 0x24, 151, 0x80, 0x01, 9, 9, 0x2C, 152, 0x2C, 100];
        let second = c.cip_with(&forward_open(0x0202, 20_000, 4 + 6, 8 + 2, &with_data), &[sockaddr_item(&udp)]);
        assert_eq!((status_of(&first).0, status_of(&second), adapter.assembly(151).unwrap()), (0, (1, vec![0x0113]), vec![0, 0]));
    }

    /// Get_Attributes_All's status word, bytes 8 and 9 of its attributes, says owned (bit 0) while
    /// a connection is open, as attribute 5 does (a status always 0 there passed).
    #[test]
    fn get_attributes_all_states_the_owned_bit_while_a_connection_is_open() {
        let adapter = start(&config(&device(95))).unwrap();
        let mut c = Conn::open(adapter.addr);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let all = |c: &mut Conn| c.cip_with(&[0x01, 0x02, 0x20, 0x01, 0x24, 0x01], &[]);
        let before = all(&mut c);
        assert_eq!(status_of(&c.cip_with(&forward_open(0x0401, 20_000, 4 + 6, 8 + 2, &PATH), &[sockaddr_item(&udp)])).0, 0);
        let after = all(&mut c);
        let single = c.cip_with(&[0x0E, 0x03, 0x20, 0x01, 0x24, 0x01, 0x30, 0x05], &[]);
        assert_eq!((&before[12..14], &after[12..14], &single[4..]), (&[0u8, 0][..], &[1u8, 0][..], &[1u8, 0][..]));
    }
}
