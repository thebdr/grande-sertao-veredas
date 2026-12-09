//! The bench file's description, generated from the reader's own types by core's `describe`
//! (C-075) and kept as `schemas/veredas-bench.v1.json` (contract C-117; docs/maquinar-plan.md,
//! "The bench file's description"): the file the types give, every default it states held to the
//! value the reader applies, every bound it states held to the reader's refusal, a bench channel's
//! fields held to the controller's, and the shapes the description shows narrower than serde's
//! (a segment's devices, a bench channel's sources) refused by the reader too.
//!
//! `VEREDAS_FORMS_WRITE=1` writes the description file again from the types; without it the file
//! must already hold what the types give.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use veredas_core::describe as generate;
use veredas_core::form::{Description, Field, Kind};
use veredas_maquinar::bench::{self, BenchSpec};
use veredas_maquinar::channel::BenchField;
use veredas_maquinar::controller::FieldSpec;
use veredas_maquinar::ethernetip::{self, Identity};
use veredas_maquinar::modbus::WordOrder;

/// Where the suite keeps its description files: one per format and version, at the repository's
/// root, which Oficina embeds at its build.
fn schemas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas")
}

fn kept(description: &Description) {
    let path = schemas().join(format!("{}.v{}.json", description.format, description.version));
    if std::env::var("VEREDAS_FORMS_WRITE").as_deref() == Ok("1") {
        generate::write_file(&path, description).unwrap();
    }
    generate::check_file(&path, description).unwrap();
    let read: Description = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(&read, description);
}

fn at<'a>(d: &'a Description, path: &str) -> &'a Field {
    let keys: Vec<&str> = path.split('.').collect();
    d.field(&keys).unwrap_or_else(|| panic!("no field `{path}` in the description"))
}

fn doc(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(name)).unwrap()
}

/// The TOML blocks of a reference, in order.
fn blocks(name: &str) -> Vec<String> {
    let text = doc(name);
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("```toml\n") {
        let body = &rest[start + "```toml\n".len()..];
        let end = body.find("```").unwrap();
        out.push(body[..end].to_string());
        rest = &body[end + 3..];
    }
    out
}

/// A folder holding the references' channel file, catalog and scene, which a bench file below
/// points at.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("veredas-description-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("channel.toml"), &blocks("channel-schema.md")[0]).unwrap();
    std::fs::write(dir.join("catalog.toml"), &blocks("controller-schema.md")[0]).unwrap();
    std::fs::write(dir.join("scene.toml"), &blocks("cena-schema.md")[0]).unwrap();
    dir
}

fn header() -> &'static str {
    "format = \"veredas-bench\"\nversion = 1\n"
}

/// The reader's types: every file that holds a type the bench file is read into.
const SOURCES: [&str; 11] = [
    include_str!("../src/bench.rs"),
    include_str!("../src/modbus.rs"),
    include_str!("../src/ethernetip/config.rs"),
    include_str!("../src/opc.rs"),
    include_str!("../src/emit.rs"),
    include_str!("../src/profinet.rs"),
    include_str!("../src/ethercat/mod.rs"),
    include_str!("../src/reflexo.rs"),
    include_str!("../src/fisica/scene.rs"),
    include_str!("../src/channel.rs"),
    include_str!("../src/controller.rs"),
];

/// Every `#[schemars(...)]` attribute of the sources, its whitespace taken out; each is one line.
fn schemars_attributes() -> Vec<String> {
    let mut out = Vec::new();
    for line in SOURCES.iter().flat_map(|s| s.lines()) {
        let bare: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if bare.starts_with("#[schemars") {
            assert!(bare.starts_with("#[schemars(") && bare.ends_with(")]"), "an attribute on more than one line: {line}");
            out.push(bare);
        }
    }
    out
}

/// How many times `word` is written in the `#[schemars(...)]` attributes of the sources.
fn stated_in_attributes(word: &str) -> usize {
    schemars_attributes().iter().map(|a| a.matches(word).count()).sum()
}

fn load(part: &str, dir: &Path) -> Result<BenchSpec, String> {
    bench::load(&format!("{}{part}", header()), dir).map_err(|e| e.to_string())
}

#[test]
fn the_bench_file_s_description_is_kept_as_the_reader_s_types_give_it() {
    let d = bench::describe().unwrap();
    assert_eq!((d.format.as_str(), d.version), (bench::FORMAT, bench::VERSION));
    assert!(d.text.starts_with("A bench file: the plant a consumer meets before the real one"), "{}", d.text);
    kept(&d);
    // The top level's keys: the stamp, the seed, the folder and the nine kinds of part.
    let keys: Vec<&str> = d.body.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        ["channel", "emitter", "ethercat", "ethernetip", "fisica", "format", "modbus", "opc", "out_dir", "profinet", "reflexo", "seed", "version"]
    );
    assert!(d.body.closed);
}

/// A default the reader applies in code to an absent key, stated beside the type: each equals what
/// a bench file without the key resolves to.
#[test]
fn every_default_stated_beside_the_types_is_the_one_the_reader_applies() {
    let d = bench::describe().unwrap();
    let dir = folder("defaults");
    let spec = load(
        "[[opc]]\nname = \"o\"\n\n[[modbus]]\nname = \"m\"\n\n[[ethernetip]]\nname = \"x\"\n\n[[profinet]]\nname = \"p\"\ninterface = \"pn0\"\n",
        &dir,
    )
    .unwrap();
    let (opc, modbus, enip, pn) = (&spec.servers[0].1, &spec.modbus[0].1, &spec.ethernetip[0].1, &spec.profinet[0].1);
    let s = |x: &str| toml::Value::String(x.to_string());
    let n = |x: u64| toml::Value::Integer(x as i64);
    let stated: Vec<(&str, toml::Value)> = vec![
        ("opc.bind", s(&opc.bind)),
        ("opc.port", n(opc.port as u64)),
        ("modbus.bind", s(&modbus.bind)),
        ("modbus.port", n(modbus.port as u64)),
        ("modbus.points.words", toml::Value::try_from(WordOrder::default()).unwrap()),
        ("ethernetip.bind", s(&enip.bind)),
        ("ethernetip.port", n(enip.port as u64)),
        ("ethernetip.io_port", n(enip.io_port as u64)),
        ("ethernetip.rpi_min_us", n(enip.rpi_min_us as u64)),
        ("ethernetip.rpi_max_us", n(enip.rpi_max_us as u64)),
        ("ethernetip.connections.output_header", toml::Value::try_from(ethernetip::OUTPUT_HEADER).unwrap()),
        ("ethernetip.connections.input_header", toml::Value::try_from(ethernetip::INPUT_HEADER).unwrap()),
        ("profinet.station", s(&pn.station)),
        ("profinet.vendor", s(&pn.vendor)),
        ("profinet.vendor_id", n(pn.vendor_id as u64)),
        ("profinet.device_id", n(pn.device_id as u64)),
        ("profinet.hello", toml::Value::Boolean(pn.hello)),
        ("profinet.lldp_interval_ms", n(pn.lldp_interval_ms)),
        ("profinet.port", s(&pn.port)),
        ("profinet.order_id", s(&pn.order_id)),
        ("profinet.serial_number", s(&pn.serial_number)),
    ];
    for (path, value) in &stated {
        assert_eq!(at(&d, path).default.as_ref(), Some(value), "{path}");
        assert!(!at(&d, path).required, "{path}");
    }
    // Each default written beside the types is one of these: every `default` in a `#[schemars(...)]`
    // attribute (schemars' own `default = "f"`, which serde never reads, among them) is an
    // `extend("default" = ...)`, and there are as many as pinned above.
    assert_eq!(stated_in_attributes("default"), stated.len(), "defaults written in schemars attributes against those pinned here");
    assert_eq!(stated_in_attributes("extend(\"default\"="), stated.len(), "defaults stated otherwise than by `extend`");
    // An adapter without an identity reports the defaults its identity's keys show.
    let shown: Identity = toml::from_str("").unwrap();
    assert_eq!(enip.identity, shown);
    for key in ["vendor_id", "device_type", "product_code", "revision", "serial", "product_name"] {
        assert!(at(&d, &format!("ethernetip.identity.{key}")).default.is_some(), "{key}");
    }
    assert_eq!(at(&d, "ethernetip.identity").default, None);
}

/// What a kind shows of its bounds: an integer's or a float's range, a list's count, a text's
/// length.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    Int(Option<i64>, Option<i64>),
    Float(Option<f64>, Option<f64>),
    Count(Option<u64>, Option<u64>),
    Length(Option<u64>, Option<u64>),
    Unbounded,
}

fn shown(kind: &Kind) -> Shown {
    match kind {
        Kind::Integer { min, max } => Shown::Int(*min, *max),
        Kind::Float { min, max } => Shown::Float(*min, *max),
        Kind::List { min_items, max_items, .. } => Shown::Count(*min_items, *max_items),
        Kind::Text { min_length, max_length, .. } => Shown::Length(*min_length, *max_length),
        _ => Shown::Unbounded,
    }
}

/// A bound a kind carries that its Rust type does not: the path (`[]` after a list of values' key
/// for its items' kind), what it shows, a bench file's parts at the bound, and past it with a word of the
/// reader's refusal.
struct Bound {
    path: &'static str,
    shows: Shown,
    /// A bench file's parts, `{}` the value.
    part: String,
    /// The values the reader takes, then those it refuses, with a word of each refusal.
    takes: Vec<String>,
    refuses: Vec<(String, &'static str)>,
}

const MODBUS_AND_SCENE: &str = "[[modbus]]\nname = \"m\"\nport = 0\npoints = [ { name = \"x\", table = \"coil\", address = 0 }, { name = \"b1\", table = \"coil\", address = 1 }, { name = \"sp\", table = \"holding-register\", address = 0 } ]\n\n[[fisica]]\nname = \"sc\"\nscene = \"scene.toml\"\n\n";

fn bound(path: &'static str, shows: Shown, part: &str, takes: &[&str], refuses: &[(&str, &'static str)]) -> Bound {
    Bound {
        path,
        shows,
        part: part.to_string(),
        takes: takes.iter().map(|v| v.to_string()).collect(),
        refuses: refuses.iter().map(|(v, why)| (v.to_string(), *why)).collect(),
    }
}

fn bounds() -> Vec<Bound> {
    use Shown::*;
    let emitter = "[[emitter]]\nname = \"e\"\ntemplate = \"{ts} {v}\"\nts_format = \"%H\"\ninterval_ms = 1000\nfile = \"e.log\"\nvalues = [ { name = \"v\", low = 0, high = 1, decimals = {} } ]\n";
    let channel = "[[channel]]\nname = \"c\"\nrole = \"listen\"\nport = 47999\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\nmessages = [ { message = \"status\", fields = [ { name = \"running\", value = 1 }, {} ] } ]\n";
    let opc = "[[opc]]\nname = \"o\"\n{}\n";
    let modbus = "[[modbus]]\nname = \"m\"\n{}\n";
    let enip = "[[ethernetip]]\nname = \"x\"\n{}\n";
    let segment = "[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\n{}\n";
    let entries = |way: &str, n: usize| {
        let list: Vec<String> = (0..n).map(|i| format!("{{ index = 28672, subindex = {}, bits = 1 }}", i % 256)).collect();
        format!("devices = [ {{ name = \"t\", {way} = [ {} ] }} ]", list.join(", "))
    };
    let drive = "[[reflexo]]\nname = \"rx\"\ndrive = [ { name = \"d\", run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1, tolerance = {} } ]\n";
    let conveyor = "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nconveyor = [ { name = \"c\", belt = \"infeed\", metres_per_unit = 0.1, run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1, tolerance = {} } ]\n";
    let actuator = |end: &str| {
        let (retracted, extended) = if end == "retracted" { ("[{}, 0, 0]", "[0.1, 0, 0]") } else { ("[0, 0, 0]", "[0, {}, 0]") };
        format!("[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nactuator = [ {{ name = \"a\", mover = \"pusher\", extend = \"m.x\", retracted = {{ at = {retracted} }}, extended = {{ at = {extended} }}, stroke_ms = 100 }} ]\n")
    };
    vec![
        bound("emitter.values.decimals", Int(Some(0), Some(15)), emitter, &["15"], &[("16", "over 15")]),
        bound(
            "channel.messages.fields.decimals",
            Int(Some(0), Some(15)),
            channel,
            &["{ name = \"speed\", range = [0, 1], decimals = 15 }"],
            &[("{ name = \"speed\", range = [0, 1], decimals = 16 }", "over 15")],
        ),
        bound("channel.messages.fields.cycle", Count(Some(1), None), channel, &["{ name = \"speed\", cycle = [1] }"], &[("{ name = \"speed\", cycle = [] }", "the cycle is empty")]),
        bound(
            "opc.tags.ramp.decimals",
            Int(Some(0), Some(15)),
            opc,
            &["tags = [ { id = \"t\", type = \"float\", ramp = { low = 0, high = 1, step = 0.5, decimals = 15 } } ]"],
            &[("tags = [ { id = \"t\", type = \"float\", ramp = { low = 0, high = 1, step = 0.5, decimals = 16 } } ]", "past 15")],
        ),
        bound(
            "opc.tags.ramp.interval_ms",
            Int(Some(20), None),
            opc,
            &["tags = [ { id = \"t\", type = \"int\", ramp = { low = 0, high = 10, interval_ms = 20 } } ]"],
            &[("tags = [ { id = \"t\", type = \"int\", ramp = { low = 0, high = 10, interval_ms = 19 } } ]", "tick")],
        ),
        bound(
            "opc.tags.randomize.interval_ms",
            Int(Some(20), None),
            opc,
            &["tags = [ { id = \"t\", type = \"int\", randomize = { low = 0, high = 10, interval_ms = 20 } } ]"],
            &[("tags = [ { id = \"t\", type = \"int\", randomize = { low = 0, high = 10, interval_ms = 19 } } ]", "tick")],
        ),
        bound("opc.max_nodes_per_read", Int(Some(1), None), opc, &["max_nodes_per_read = 1"], &[("max_nodes_per_read = 0", "is 0")]),
        bound("opc.max_sessions", Int(Some(1), None), opc, &["max_sessions = 1"], &[("max_sessions = 0", "is 0")]),
        bound(
            "opc.reactions.then",
            Count(Some(1), None),
            opc,
            &["tags = [ { id = \"t\", type = \"int\" } ]\nreactions = [ { on_write = \"t\", then = [ { set = \"1\" } ] } ]"],
            &[("tags = [ { id = \"t\", type = \"int\" } ]\nreactions = [ { on_write = \"t\", then = [] } ]", "then is empty")],
        ),
        bound("modbus.max_connections", Int(Some(1), None), modbus, &["max_connections = 1"], &[("max_connections = 0", "is 0")]),
        bound("modbus.coils", Int(Some(0), Some(65536)), modbus, &["coils = 65536"], &[("coils = 65537", "over the 65536")]),
        bound("modbus.discrete_inputs", Int(Some(0), Some(65536)), modbus, &["discrete_inputs = 65536"], &[("discrete_inputs = 65537", "over the 65536")]),
        bound("modbus.input_registers", Int(Some(0), Some(65536)), modbus, &["input_registers = 65536"], &[("input_registers = 65537", "over the 65536")]),
        bound("modbus.holding_registers", Int(Some(0), Some(65536)), modbus, &["holding_registers = 65536"], &[("holding_registers = 65537", "over the 65536")]),
        bound("ethernetip.rpi_min_us", Int(Some(1), Some(u32::MAX as i64)), enip, &["rpi_min_us = 1"], &[("rpi_min_us = 0", "is empty")]),
        bound("ethernetip.max_sessions", Int(Some(1), None), enip, &["max_sessions = 1"], &[("max_sessions = 0", "lets nobody in")]),
        bound("ethernetip.max_connections", Int(Some(1), None), enip, &["max_connections = 1"], &[("max_connections = 0", "lets nobody in")]),
        bound(
            "ethernetip.assemblies.instance",
            Int(Some(1), Some(65535)),
            enip,
            &["assemblies = [ { instance = 1, size = 1 } ]", "assemblies = [ { instance = 65535, size = 1 } ]"],
            &[("assemblies = [ { instance = 0, size = 1 } ]", "instance 0")],
        ),
        bound("ethernetip.assemblies.size", Int(Some(0), Some(65000)), enip, &["assemblies = [ { instance = 1, size = 65000 } ]"], &[("assemblies = [ { instance = 1, size = 65001 } ]", "over 65000")]),
        bound(
            "ethernetip.points.bit",
            Int(Some(0), Some(7)),
            enip,
            &["assemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"p\", assembly = 1, byte = 0, bit = 7 } ]"],
            &[("assemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"p\", assembly = 1, byte = 0, bit = 8 } ]", "not 0 to 7")],
        ),
        bound(
            "profinet.lldp_interval_ms",
            Int(Some(0), Some(3_600_000)),
            "[[profinet]]\nname = \"p\"\ninterface = \"pn0\"\n{}\n",
            &["lldp_interval_ms = 3600000", "lldp_interval_ms = 0"],
            &[("lldp_interval_ms = 3600001", "over 3600000")],
        ),
        bound("ethercat.devices", Count(Some(1), None), segment, &["devices = [ { name = \"t\" } ]"], &[("devices = []", "at least one device")]),
        Bound { path: "ethercat.devices.outputs", shows: Count(None, Some(255)), part: segment.to_string(), takes: vec![entries("outputs", 255)], refuses: vec![(entries("outputs", 256), "256 entries, over 255")] },
        Bound { path: "ethercat.devices.inputs", shows: Count(None, Some(255)), part: segment.to_string(), takes: vec![entries("inputs", 255)], refuses: vec![(entries("inputs", 256), "256 entries, over 255")] },
        bound(
            "ethercat.devices.outputs.bits",
            Int(Some(1), Some(64)),
            segment,
            &["devices = [ { name = \"t\", outputs = [ { index = 28672, subindex = 1, bits = 1 }, { index = 28672, subindex = 2, bits = 64 } ] } ]"],
            &[
                ("devices = [ { name = \"t\", outputs = [ { index = 28672, subindex = 1, bits = 0 } ] } ]", "not 1 to 64"),
                ("devices = [ { name = \"t\", outputs = [ { index = 28672, subindex = 1, bits = 65 } ] } ]", "not 1 to 64"),
            ],
        ),
        bound(
            "ethercat.devices.inputs.bits",
            Int(Some(1), Some(64)),
            segment,
            &["devices = [ { name = \"t\", inputs = [ { index = 24576, subindex = 1, bits = 1 }, { index = 24576, subindex = 2, bits = 64 } ] } ]"],
            &[
                ("devices = [ { name = \"t\", inputs = [ { index = 24576, subindex = 1, bits = 0 } ] } ]", "not 1 to 64"),
                ("devices = [ { name = \"t\", inputs = [ { index = 24576, subindex = 1, bits = 65 } ] } ]", "not 1 to 64"),
            ],
        ),
        bound("reflexo.drive.tolerance", Float(Some(0.0), None), drive, &["0", "0.5"], &[("-0.5", "not a finite number from 0")]),
        bound("reflexo.conveyor.tolerance", Float(Some(0.0), None), conveyor, &["0", "0.5"], &[("-0.5", "not a finite number from 0")]),
        bound(
            "reflexo.sensor.on_delay_ms",
            Int(Some(0), Some(600_000)),
            "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nsensor = [ { name = \"s\", sensor = \"B1\", point = \"m.b1\", on_delay_ms = {} } ]\n",
            &["600000"],
            &[("600001", "over 600000")],
        ),
        bound(
            "reflexo.sensor.off_delay_ms",
            Int(Some(0), Some(600_000)),
            "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nsensor = [ { name = \"s\", sensor = \"B1\", point = \"m.b1\", off_delay_ms = {} } ]\n",
            &["600000"],
            &[("600001", "over 600000")],
        ),
        bound(
            "reflexo.actuator.stroke_ms",
            Int(Some(1), Some(600_000)),
            "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nactuator = [ { name = \"a\", mover = \"pusher\", extend = \"m.x\", retracted = { at = [0, 0, 0] }, extended = { at = [0.1, 0, 0] }, stroke_ms = {} } ]\n",
            &["1", "600000"],
            &[("0", "not 1 to 600000"), ("600001", "not 1 to 600000")],
        ),
        Bound {
            path: "reflexo.actuator.retracted.at[]",
            shows: Float(Some(-10000.0), Some(10000.0)),
            part: actuator("retracted"),
            takes: vec!["-10000".into(), "10000".into()],
            refuses: vec![("-10000.5".into(), "each coordinate within 10000"), ("10000.5".into(), "each coordinate within 10000")],
        },
        Bound {
            path: "reflexo.actuator.extended.at[]",
            shows: Float(Some(-10000.0), Some(10000.0)),
            part: actuator("extended"),
            takes: vec!["-10000".into(), "10000".into()],
            refuses: vec![("-10000.5".into(), "each coordinate within 10000"), ("10000.5".into(), "each coordinate within 10000")],
        },
    ]
}

/// The bounds a kind's Rust type gives it, which no owner states: an unsigned integer's, an
/// unbounded number's, a list's none, a fixed array's count, a text's none.
fn natural(path: &str, kind: &Kind) -> bool {
    match shown(kind) {
        Shown::Int(min, max) => matches!((min, max), (Some(0), Some(255) | Some(65535) | Some(4294967295) | None) | (None, None)),
        Shown::Float(min, max) => (min, max) == (None, None),
        Shown::Length(min, max) => (min, max) == (None, None),
        Shown::Count(None, None) => true,
        Shown::Count(Some(2), Some(2)) => path == "channel.messages.fields.range",
        Shown::Count(Some(3), Some(3)) => path.ends_with("ed.at"),
        Shown::Count(..) => false,
        Shown::Unbounded => true,
    }
}

/// Every path whose kind shows a bound beyond its type's own, through tables, lists (a list of values'
/// items as `[]`), one-ofs' options and maps' values (`.*`).
fn stated(kind: &Kind, path: &str, out: &mut BTreeSet<String>) {
    if !path.is_empty() && path != "version" && !natural(path, kind) {
        out.insert(path.to_string());
    }
    match kind {
        Kind::Table(t) => {
            for f in &t.fields {
                let p = if path.is_empty() { f.key.clone() } else { format!("{path}.{}", f.key) };
                stated(&f.kind, &p, out);
            }
        }
        // A list of tables names its tables' keys under its own; a list of values, its items as `[]`.
        Kind::List { item, .. } if matches!(**item, Kind::Table(_)) => stated(item, path, out),
        Kind::List { item, .. } => stated(item, &format!("{path}[]"), out),
        Kind::OneOf { options } => options.iter().for_each(|o| stated(o, path, out)),
        Kind::Map { value } => stated(value, &format!("{path}.*"), out),
        _ => {}
    }
}

/// The kind at a path, `[]` after a list's key naming its items' kind.
fn kind_at<'a>(d: &'a Description, path: &str) -> &'a Kind {
    let mut kind: Option<&Kind> = None;
    for part in path.split('.') {
        let (key, items) = part.strip_suffix("[]").map_or((part, false), |k| (k, true));
        let table = match kind {
            None => &d.body,
            Some(mut k) => {
                while let Kind::List { item, .. } = k {
                    k = item;
                }
                match k {
                    Kind::Table(t) => t,
                    other => panic!("{path}: {key} under {other:?}"),
                }
            }
        };
        let field = table.fields.iter().find(|f| f.key == key).unwrap_or_else(|| panic!("{path}: no `{key}`"));
        kind = Some(&field.kind);
        if items {
            let Kind::List { item, .. } = &field.kind else { panic!("{path}: `{key}` is no list") };
            kind = Some(item);
        }
    }
    kind.unwrap()
}

/// Every bound the description states beyond a type's own is the reader's: a bench file at the
/// bound loads, one past it is refused by the reader with its reason, no bound is shown that is not
/// pinned here, and every range and length written beside the types is one of the pinned. The
/// stamp's version, 1 to 1, is core's.
#[test]
fn every_bound_the_description_states_is_the_reader_s_refusal() {
    let d = bench::describe().unwrap();
    let dir = folder("bounds");
    let cases = bounds();
    let mut shown_paths = BTreeSet::new();
    stated(&Kind::Table(d.body.clone()), "", &mut shown_paths);
    let pinned: BTreeSet<String> = cases.iter().map(|b| b.path.to_string()).collect();
    assert_eq!(shown_paths, pinned, "bounds the description shows against those pinned here");
    // A bound that looks like a type's own (`range(max = 255)` beside a `u16`) shows nowhere above:
    // every range and length written beside the types is counted. One statement serves two pinned
    // paths where a type is used twice (an entry's `bits`, each way; a pose's `at`, at each end),
    // and `FieldSpec` repeats `BenchField`'s two (`decimals`, `cycle`) for the controller's file.
    let shared = ["ethercat.devices.inputs.bits", "reflexo.actuator.extended.at[]"];
    let repeated = 2;
    let written = stated_in_attributes("range(") + stated_in_attributes("length(");
    assert_eq!(written, cases.len() - shared.len() + repeated, "ranges and lengths written beside the types against those pinned here");
    for b in &cases {
        assert_eq!(shown(kind_at(&d, b.path)), b.shows, "{}", b.path);
        let with_parts = |v: &str| {
            let part = b.part.replacen("{}", v, 1);
            if b.path.starts_with("reflexo.") { format!("{MODBUS_AND_SCENE}{part}") } else { part }
        };
        for v in &b.takes {
            if let Err(e) = load(&with_parts(v), &dir) {
                panic!("{}: {v} refused: {e}", b.path);
            }
        }
        for (v, why) in &b.refuses {
            match load(&with_parts(v), &dir) {
                Ok(_) => panic!("{}: {v} taken", b.path),
                Err(e) => assert!(e.contains(why), "{}: {v}: {e}", b.path),
            }
        }
    }
}

/// The bench file's channels describe their fields by `BenchField`, the controller's `FieldSpec`
/// without the three sources a bench channel refuses; the two are the same keys, kinds, defaults
/// and bounds otherwise, and the reader refuses each of the three in a bench channel.
#[test]
fn a_bench_channel_s_fields_are_the_controller_s_but_the_three_sources_it_refuses() {
    fn bare(mut v: serde_json::Value) -> serde_json::Value {
        fn strip(v: &mut serde_json::Value) {
            match v {
                serde_json::Value::Object(m) => {
                    m.remove("description");
                    m.remove("title");
                    m.values_mut().for_each(strip);
                }
                serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
                _ => {}
            }
        }
        strip(&mut v);
        v
    }
    let refused = ["from", "register", "decide"];
    let mut full = bare(serde_json::to_value(schemars::schema_for!(FieldSpec)).unwrap());
    let shown = bare(serde_json::to_value(schemars::schema_for!(BenchField)).unwrap());
    let properties = full["properties"].as_object_mut().unwrap();
    for key in refused {
        assert!(properties.remove(key).is_some(), "{key}");
    }
    let defs = full["$defs"].as_object_mut().unwrap();
    for only_decide in ["Decide", "Rule", "Share"] {
        assert!(defs.remove(only_decide).is_some(), "{only_decide}");
    }
    assert_eq!(full, shown);
    // What the description shows of a message's fields is `BenchField`'s.
    let d = bench::describe().unwrap();
    let Kind::List { item, .. } = &at(&d, "channel.messages.fields").kind else { panic!() };
    let Kind::Table(t) = item.as_ref() else { panic!() };
    let keys: Vec<&str> = t.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["counter", "cycle", "decimals", "name", "now", "range", "template", "value"]);
    assert!(t.closed);
    // The reader refuses each of the three in a bench channel's message.
    let dir = folder("sources");
    let channel = |field: &str| {
        format!("[[channel]]\nname = \"c\"\nrole = \"listen\"\nport = 47999\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\nmessages = [ {{ message = \"status\", fields = [ {field}, {{ name = \"speed\", value = 1 }} ] }} ]\n")
    };
    for (field, why) in [
        ("{ name = \"running\", from = \"x\" }", "`from` needs a message or an item to read from"),
        ("{ name = \"running\", register = \"x\" }", "a plain channel has no registers"),
        ("{ name = \"running\", decide = { spread = [ { value = 1, weight = 1 } ] } }", "`decide` answers a message"),
    ] {
        let e = load(&channel(field), &dir).err().unwrap_or_else(|| panic!("{field} taken"));
        assert!(e.ends_with(why), "{field}: {e}");
    }
    assert!(load(&channel("{ name = \"running\", value = 1 }"), &dir).is_ok());
}

/// A segment's devices are required: the description says so, and a file without them is refused
/// for the key, one with none for the count.
#[test]
fn a_segment_s_devices_are_required_and_at_least_one() {
    let d = bench::describe().unwrap();
    let devices = at(&d, "ethercat.devices");
    assert!(devices.required);
    assert_eq!(devices.default, None);
    let dir = folder("devices");
    let e = load("[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\n", &dir).err().unwrap();
    assert!(e.contains("missing field `devices`"), "{e}");
    let e = load("[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\ndevices = []\n", &dir).err().unwrap();
    assert!(e.ends_with("ethercat.devices: a segment holds at least one device"), "{e}");
}

/// C-117's first refute round (2026-12-09): the critic's pins of the code. A drive's and a
/// conveyor's `tolerance`, a device's entries each way and a pose's coordinates are bounds the
/// reader checks on one field, which the description now shows. The round's other three probes are
/// the guards above: a float bound and a text length shown anywhere are pinned
/// (`every_bound_the_description_states_is_the_reader_s_refusal`, through lists' items and
/// one-ofs' options), every range and length written beside the types is counted against the
/// pinned, and every `default` in a `#[schemars(...)]` attribute is a pinned `extend`.
mod round_1 {
    use super::*;

    /// P1 (the code's). The reader refuses a drive's and a conveyor's `tolerance` below 0 at
    /// load (`reflexo::validate_beside`: "not a finite number from 0"), an inclusive bound on one
    /// field that core's float kind carries (`Kind::Float { min }`, C-075: "float with bounds").
    /// It is neither stated beside `Drive.tolerance` / `Conveyor.tolerance` nor in the plan's list
    /// of what the description cannot say (its reflexo line names "a drive's rates", `accel` and
    /// `decel`, whose bound is exclusive). Fails at 6c732882: both show `Float { None, None }`.
    #[test]
    fn a_tolerance_shows_the_reader_s_bound_from_0() {
        let d = bench::describe().unwrap();
        let dir = folder("round1-tolerance");
        let points = "[[modbus]]\nname = \"m\"\nport = 0\npoints = [ { name = \"run\", table = \"coil\", address = 0 }, { name = \"sp\", table = \"holding-register\", address = 0 } ]\n\n[[fisica]]\nname = \"sc\"\nscene = \"scene.toml\"\n\n";
        for (path, part) in [
            ("reflexo.drive.tolerance", "[[reflexo]]\nname = \"rx\"\ndrive = [ { name = \"d\", run = \"m.run\", setpoint = \"m.sp\", accel = 1, decel = 1, tolerance = {} } ]\n"),
            (
                "reflexo.conveyor.tolerance",
                "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nconveyor = [ { name = \"c\", belt = \"infeed\", metres_per_unit = 0.1, run = \"m.run\", setpoint = \"m.sp\", accel = 1, decel = 1, tolerance = {} } ]\n",
            ),
        ] {
            let with = |v: &str| format!("{points}{}", part.replacen("{}", v, 1));
            if let Err(e) = load(&with("0"), &dir) {
                panic!("{path}: 0 refused: {e}");
            }
            let e = load(&with("-0.5"), &dir).err().unwrap_or_else(|| panic!("{path}: -0.5 taken"));
            assert!(e.contains("not a finite number from 0"), "{path}: {e}");
            assert_eq!(at(&d, path).kind, Kind::Float { min: Some(0.0), max: None }, "{path}: the reader's bound is not shown");
        }
    }

    /// P6 (the code's and the plan's list). Two bounds the plan files under "What the description
    /// cannot say" are single-field bounds core's kinds carry: a SubDevice's `outputs` and `inputs`
    /// hold at most 255 entries (`#[schemars(length(max = 255))]`, `Kind::List { max_items }`), and
    /// an actuator's pose coordinates lie within 10000 of the origin
    /// (`#[schemars(inner(range(min = -10000.0, max = 10000.0)))]` on `Placement.at`, a list of
    /// floats with bounds). The reader refuses one past each at load. Fails at 6c732882.
    #[test]
    fn the_bounds_the_plan_files_as_unsayable_are_shown() {
        let d = bench::describe().unwrap();
        let dir = folder("round1-listed");
        let entries = |n: usize| (0..n).map(|i| format!("{{ index = 28672, subindex = {}, bits = 1 }}", i % 256)).collect::<Vec<_>>().join(", ");
        for way in ["outputs", "inputs"] {
            let part = |n: usize| format!("[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\ndevices = [ {{ name = \"t\", {way} = [ {} ] }} ]\n", entries(n));
            if let Err(e) = load(&part(255), &dir) {
                panic!("{way}: 255 entries refused: {e}");
            }
            let e = load(&part(256), &dir).err().unwrap_or_else(|| panic!("{way}: 256 entries taken"));
            assert!(e.contains("256 entries, over 255"), "{way}: {e}");
            let Kind::List { max_items, .. } = &at(&d, &format!("ethercat.devices.{way}")).kind else { panic!("{way}") };
            assert_eq!(*max_items, Some(255), "ethercat.devices.{way}: the reader's count is not shown");
        }
        let actuator = |x: &str| {
            format!(
                "{MODBUS_AND_SCENE}[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nactuator = [ {{ name = \"a\", mover = \"pusher\", extend = \"m.x\", retracted = {{ at = [{x}, 0, 0] }}, extended = {{ at = [0.1, 0, 0] }}, stroke_ms = 100 }} ]\n"
            )
        };
        if let Err(e) = load(&actuator("-10000"), &dir) {
            panic!("a coordinate of -10000 refused: {e}");
        }
        let e = load(&actuator("-10000.5"), &dir).err().unwrap_or_else(|| panic!("a coordinate of -10000.5 taken"));
        assert!(e.contains("each coordinate within 10000"), "{e}");
        for path in ["reflexo.actuator.retracted.at", "reflexo.actuator.extended.at"] {
            let Kind::List { item, .. } = &at(&d, path).kind else { panic!("{path}") };
            assert_eq!(**item, Kind::Float { min: Some(-10000.0), max: Some(10000.0) }, "{path}: the reader's bound is not shown");
        }
    }
}
