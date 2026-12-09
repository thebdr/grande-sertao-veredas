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
    let mut out = vec![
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
    ];
    out.extend(texts());
    out
}

/// The lengths the reader checks itself: a text it refuses blank (one character taken, none
/// refused), and a count of characters (C-117's second round).
fn texts() -> Vec<Bound> {
    use Shown::Length;
    let chars = |n: usize| "a".repeat(n);
    let least = |path: &'static str, part: &str, why: &'static str| Bound { path, shows: Length(Some(1), None), part: part.to_string(), takes: vec!["a".into()], refuses: vec![(String::new(), why)] };
    let points = "[[modbus]]\nname = \"mm\"\npoints = [ { name = \"{}\", table = \"coil\", address = 0 } ]\n";
    let emitter = "[[emitter]]\nname = \"{}\"\ntemplate = \"{ts}\"\nts_format = \"%H\"\ninterval_ms = 1000\nfile = \"e.log\"\n";
    let channel = |field: &str| format!("[[channel]]\nname = \"c\"\nrole = \"listen\"\n{field}port = 47999\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n");
    let profinet = |key: &str| format!("[[profinet]]\nname = \"p\"\ninterface = \"pn0\"\n{key} = \"{{}}\"\n");
    vec![
        // A part's name, of every kind.
        least("emitter.name", emitter, "the emitter has no name"),
        least("opc.name", "[[opc]]\nname = \"{}\"\n", "the opc has no name"),
        least("modbus.name", "[[modbus]]\nname = \"{}\"\n", "the modbus has no name"),
        least("ethernetip.name", "[[ethernetip]]\nname = \"{}\"\n", "the ethernetip has no name"),
        least("profinet.name", "[[profinet]]\nname = \"{}\"\ninterface = \"pn0\"\n", "the profinet has no name"),
        least("ethercat.name", "[[ethercat]]\nname = \"{}\"\ninterface = \"ec0\"\ndevices = [ { name = \"t\" } ]\n", "the ethercat has no name"),
        least("fisica.name", "[[fisica]]\nname = \"{}\"\nscene = \"scene.toml\"\n", "the fisica has no name"),
        least("reflexo.name", "[[reflexo]]\nname = \"{}\"\ndrive = [ { name = \"d\", run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1 } ]\n", "the reflexo has no name"),
        least("channel.name", &channel("").replace("name = \"c\"", "name = \"{}\""), "the channel has no name"),
        // What else the reader refuses blank.
        least("emitter.values.name", &emitter.replace("name = \"{}\"", "name = \"e\"").replace("file = \"e.log\"\n", "file = \"e.log\"\nvalues = [ { name = \"{}\", low = 0, high = 1 } ]\n"), "the value has no name"),
        least("emitter.file", &emitter.replace("name = \"{}\"", "name = \"e\"").replace("file = \"e.log\"", "file = \"{}\""), "the file pattern is empty"),
        least("channel.host", &channel("host = \"{}\"\n"), "host is empty"),
        least("opc.bind", "[[opc]]\nname = \"o\"\nbind = \"{}\"\n", "opc.bind is empty"),
        least("modbus.bind", "[[modbus]]\nname = \"m\"\nbind = \"{}\"\n", "modbus.bind is empty"),
        // A dotted quad besides (a form, the plan's list): the shortest the reader takes is an address.
        Bound { takes: vec!["127.0.0.1".into()], ..least("ethernetip.bind", "[[ethernetip]]\nname = \"x\"\nbind = \"{}\"\n", "ethernetip.bind is empty") },
        least("opc.user.name", "[[opc]]\nname = \"o\"\nuser = { name = \"{}\", password = \"p\" }\n", "opc.user.name is empty"),
        least("opc.tags.id", "[[opc]]\nname = \"o\"\ntags = [ { id = \"{}\", type = \"int\" } ]\n", "the tag has no id"),
        least("modbus.points.name", points, "the point has no name"),
        least(
            "ethernetip.points.name",
            "[[ethernetip]]\nname = \"x\"\nassemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"{}\", assembly = 1, byte = 0 } ]\n",
            "a point's name is not empty",
        ),
        least("profinet.interface", "[[profinet]]\nname = \"p\"\ninterface = \"{}\"\n", "profinet.interface is empty"),
        least("ethercat.interface", "[[ethercat]]\nname = \"s\"\ninterface = \"{}\"\ndevices = [ { name = \"t\" } ]\n", "ethercat.interface is empty"),
        least("ethercat.devices.name", "[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\ndevices = [ { name = \"{}\" } ]\n", "a device's name is not empty"),
        least("reflexo.drive.name", "[[reflexo]]\nname = \"rx\"\ndrive = [ { name = \"{}\", run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1 } ]\n", "the drive has no name"),
        least(
            "reflexo.conveyor.name",
            "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nconveyor = [ { name = \"{}\", belt = \"infeed\", metres_per_unit = 0.1, run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1 } ]\n",
            "the conveyor has no name",
        ),
        least("reflexo.sensor.name", "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nsensor = [ { name = \"{}\", sensor = \"B1\", point = \"m.b1\" } ]\n", "the sensor has no name"),
        least(
            "reflexo.actuator.name",
            "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nactuator = [ { name = \"{}\", mover = \"pusher\", extend = \"m.x\", retracted = { at = [0, 0, 0] }, extended = { at = [0.1, 0, 0] }, stroke_ms = 100 } ]\n",
            "the actuator has no name",
        ),
        least(
            "channel.messages.fields.name",
            &channel("messages = [ { message = \"status\", fields = [ { name = \"{}\", value = 1 }, { name = \"running\", value = 1 }, { name = \"speed\", value = 1 } ] } ]\n"),
            "the field has no name",
        ),
        // A count of characters.
        Bound {
            path: "ethercat.devices.product_name",
            shows: Length(Some(1), Some(255)),
            part: "[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\ndevices = [ { name = \"t\", product_name = \"{}\" } ]\n".into(),
            takes: vec![chars(1), chars(255)],
            refuses: vec![(String::new(), "1 to 255 ASCII characters"), (chars(256), "1 to 255 ASCII characters")],
        },
        Bound {
            path: "ethernetip.identity.product_name",
            shows: Length(None, Some(32)),
            part: "[[ethernetip]]\nname = \"x\"\nidentity = { product_name = \"{}\" }\n".into(),
            takes: vec![chars(32)],
            refuses: vec![(chars(33), "at most 32 ASCII characters")],
        },
        Bound {
            path: "profinet.vendor",
            shows: Length(Some(1), Some(255)),
            part: profinet("vendor"),
            takes: vec![chars(1), chars(255)],
            refuses: vec![(String::new(), "1 to 255 visible ASCII characters"), (chars(256), "1 to 255 visible ASCII characters")],
        },
        Bound {
            path: "profinet.order_id",
            shows: Length(Some(1), Some(20)),
            part: profinet("order_id"),
            takes: vec![chars(1), chars(20)],
            refuses: vec![(String::new(), "1 to 20 visible characters"), (chars(21), "1 to 20 visible characters")],
        },
        Bound {
            path: "profinet.serial_number",
            shows: Length(None, Some(16)),
            part: profinet("serial_number"),
            takes: vec![String::new(), chars(16)],
            refuses: vec![(chars(17), "up to 16 visible characters")],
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
    // and `FieldSpec` repeats `BenchField`'s three (`name`, `decimals`, `cycle`) for the controller's file.
    let shared = ["ethercat.devices.inputs.bits", "reflexo.actuator.extended.at[]"];
    let repeated = 3;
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

/// C-117's second refute round (2026-12-09): the critic's pins. The texts the reader refuses blank
/// show their least length (the bound test pins every such length, the counts of characters the
/// reader checks among them), and every statement beside the types is one the two scans read: no
/// validation attribute, no attribute off its line's start or behind `cfg_attr`, no schema written
/// by hand, `transform` or `schema_with`, no `extend` word but `"default"`, no `with` but
/// `BenchField`'s, and every file of `src/` that names schemars is one the scans read.
mod round_2 {
    use super::*;

    /// R2-P1 (the code's and the plan list's). The reader refuses an empty (blank) text at load on
    /// fields that are not a part's name: `opc.bind`, `modbus.bind`, `channel.host`,
    /// `profinet.interface`, `ethercat.interface`, `opc.user.name`, and the names of a tag, a
    /// Modbus point, an adapter's point, a SubDevice, a model, an emitter's value and a channel's
    /// field. "Not empty" is a length core's text kind carries (`min_length`), the bound the
    /// reader's "not blank" implies, as "from 0" is the bound a tolerance's "finite, 0 or more"
    /// implies (round 1's answer). None is stated, and the plan's list names "not blank" for a
    /// part's name alone. Fails at 697ec939: every path below shows `min_length: None`.
    #[test]
    fn an_empty_text_the_reader_refuses_shows_its_least_length() {
        let d = bench::describe().unwrap();
        let dir = folder("round2-empty");
        let channel = |host: &str, field: &str| {
            format!(
                "[[channel]]\nname = \"c\"\nrole = \"listen\"\nhost = \"{host}\"\nport = 47999\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\nmessages = [ {{ message = \"status\", fields = [ {{ name = \"{field}\", value = 1 }}, {{ name = \"running\", value = 1 }}, {{ name = \"speed\", value = 1 }} ] }} ]\n"
            )
        };
        let cases: Vec<(&str, String, String, &str)> = vec![
            ("opc.bind", "[[opc]]\nname = \"o\"\nbind = \"a\"\n".into(), "[[opc]]\nname = \"o\"\nbind = \"\"\n".into(), "opc.bind is empty"),
            (
                "opc.user.name",
                "[[opc]]\nname = \"o\"\nuser = { name = \"a\", password = \"p\" }\n".into(),
                "[[opc]]\nname = \"o\"\nuser = { name = \"\", password = \"p\" }\n".into(),
                "opc.user.name is empty",
            ),
            ("opc.tags.id", "[[opc]]\nname = \"o\"\ntags = [ { id = \"a\", type = \"int\" } ]\n".into(), "[[opc]]\nname = \"o\"\ntags = [ { id = \"\", type = \"int\" } ]\n".into(), "the tag has no id"),
            ("modbus.bind", "[[modbus]]\nname = \"m\"\nbind = \"a\"\n".into(), "[[modbus]]\nname = \"m\"\nbind = \"\"\n".into(), "modbus.bind is empty"),
            (
                "modbus.points.name",
                "[[modbus]]\nname = \"m\"\npoints = [ { name = \"a\", table = \"coil\", address = 0 } ]\n".into(),
                "[[modbus]]\nname = \"m\"\npoints = [ { name = \"\", table = \"coil\", address = 0 } ]\n".into(),
                "the point has no name",
            ),
            (
                "ethernetip.points.name",
                "[[ethernetip]]\nname = \"x\"\nassemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"a\", assembly = 1, byte = 0 } ]\n".into(),
                "[[ethernetip]]\nname = \"x\"\nassemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"\", assembly = 1, byte = 0 } ]\n".into(),
                "a point's name is not empty",
            ),
            ("profinet.interface", "[[profinet]]\nname = \"p\"\ninterface = \"a\"\n".into(), "[[profinet]]\nname = \"p\"\ninterface = \"\"\n".into(), "profinet.interface is empty"),
            (
                "ethercat.interface",
                "[[ethercat]]\nname = \"s\"\ninterface = \"a\"\ndevices = [ { name = \"t\" } ]\n".into(),
                "[[ethercat]]\nname = \"s\"\ninterface = \"\"\ndevices = [ { name = \"t\" } ]\n".into(),
                "ethercat.interface is empty",
            ),
            (
                "ethercat.devices.name",
                "[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\ndevices = [ { name = \"a\" } ]\n".into(),
                "[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\ndevices = [ { name = \"\" } ]\n".into(),
                "a device's name is not empty",
            ),
            (
                "emitter.values.name",
                "[[emitter]]\nname = \"e\"\ntemplate = \"{ts}\"\nts_format = \"%H\"\ninterval_ms = 1000\nfile = \"e.log\"\nvalues = [ { name = \"a\", low = 0, high = 1 } ]\n".into(),
                "[[emitter]]\nname = \"e\"\ntemplate = \"{ts}\"\nts_format = \"%H\"\ninterval_ms = 1000\nfile = \"e.log\"\nvalues = [ { name = \"\", low = 0, high = 1 } ]\n".into(),
                "the value has no name",
            ),
            ("channel.host", channel("a", "a"), channel("", "a"), "host is empty"),
            ("channel.messages.fields.name", channel("127.0.0.1", "a"), channel("127.0.0.1", ""), "the field has no name"),
            (
                "reflexo.drive.name",
                format!("{MODBUS_AND_SCENE}[[reflexo]]\nname = \"rx\"\ndrive = [ {{ name = \"a\", run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1 }} ]\n"),
                format!("{MODBUS_AND_SCENE}[[reflexo]]\nname = \"rx\"\ndrive = [ {{ name = \"\", run = \"m.x\", setpoint = \"m.sp\", accel = 1, decel = 1 }} ]\n"),
                "the drive has no name",
            ),
        ];
        let mut unshown = Vec::new();
        for (path, takes, refuses, why) in &cases {
            if let Err(e) = load(takes, &dir) {
                panic!("{path}: one character refused: {e}");
            }
            let e = load(refuses, &dir).err().unwrap_or_else(|| panic!("{path}: an empty text taken"));
            assert!(e.contains(why), "{path}: {e}");
            match &at(&d, path).kind {
                Kind::Text { min_length: Some(1), .. } => {}
                other => unshown.push(format!("{path}: {other:?}")),
            }
        }
        assert!(unshown.is_empty(), "the reader refuses an empty text, the description shows no least length:\n{}", unshown.join("\n"));
    }

    /// R2-P2 (the test's). The two scans read the lines that begin `#[schemars(` in the eleven
    /// files, and count `range(`, `length(` and `default` there. Schemars also reads `#[validate]`
    /// and `#[garde]` (its derive's helper attributes), takes `extend("maximum" = ...)`,
    /// `extend("minLength" = ...)` or `extend("enum" = [...])` for a bound or a choice, `transform = f`
    /// and `schema_with = "f"` for any word, and a type given by `with = "..."` brings its own statements from wherever it lives;
    /// a `#[schemars(...)]` sharing a line with another attribute is skipped. A bound that looks
    /// like a type's own, or a default, written any of those ways shows unpinned. Every way is
    /// refused here, and every file of `src/` that names schemars is one the scans read. Passes
    /// at 697ec939; fails on mutants R2-M1 to R2-M7 (logs/r2_r2M*.run.log).
    #[test]
    fn every_statement_beside_the_types_is_one_the_scans_read() {
        let mut problems = Vec::new();
        for (i, source) in SOURCES.iter().enumerate() {
            for (n, line) in source.lines().enumerate() {
                let bare: String = line.chars().filter(|c| !c.is_whitespace()).collect();
                let at = format!("SOURCES[{i}] line {}", n + 1);
                if bare.contains("#[validate") || bare.contains("#[garde") {
                    problems.push(format!("{at}: a validation attribute schemars reads: {line}"));
                }
                if bare.contains("#[schemars") && !bare.starts_with("#[schemars") {
                    problems.push(format!("{at}: a schemars attribute not at the start of its line: {line}"));
                }
                if bare.contains("cfg_attr(") && bare.contains("schemars") {
                    problems.push(format!("{at}: a schemars attribute behind cfg_attr: {line}"));
                }
                if bare.contains("implJsonSchemafor") || bare.contains("implschemars::JsonSchemafor") {
                    problems.push(format!("{at}: a schema written by hand: {line}"));
                }
            }
        }
        for a in schemars_attributes() {
            for word in ["transform", "schema_with"] {
                if a.contains(word) {
                    problems.push(format!("a schemars attribute with `{word}`: {a}"));
                }
            }
            // An `extend` writes any schema word, one `"word" = value` each: a bound (`"maximum"`,
            // `"minLength"`, `"minItems"`), a choice (`"enum"`, `"const"`), a default. Every word an
            // `extend` writes is `"default"`, one of the pinned.
            if a.matches("\"=").count() != a.matches("\"default\"=").count() {
                problems.push(format!("an `extend` that writes another word than a pinned default: {a}"));
            }
            // A type given by `with` is one whose statements the scans read: a list of `BenchField`
            // alone today.
            if a.contains("with=") && a != "#[schemars(with=\"Vec<BenchField>\")]" {
                problems.push(format!("a schema given by another type: {a}"));
            }
        }
        // Every file of the crate's sources that names schemars is one of the eleven.
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            if (text.contains("schemars") || text.contains("JsonSchema")) && !SOURCES.contains(&text.as_str()) {
                problems.push(format!("{}: names schemars, and the scans do not read it", f.display()));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

/// C-117's third refute round (2026-12-09): the code right, the test's scans read schemars' own
/// words as a list of refusals. Every `#[schemars(...)]` is now read against the forms the owner
/// states (a range, a length, an inner range or length, one `extend("default" = ...)`, `BenchField`'s
/// `with`), every `schemars(` of the sources opens an attribute the line scans read, and the plan's
/// list names a ramp's step over 0, which core's kinds cannot carry.
mod round_3 {
    use super::*;

    /// The parts of a list written at its top level, split at its commas (a string's, a
    /// bracket's or a parenthesis's commas aside).
    fn top_level(list: &str) -> Vec<String> {
        let (mut out, mut part, mut depth, mut quoted) = (Vec::new(), String::new(), 0i32, false);
        for c in list.chars() {
            match c {
                '"' => quoted = !quoted,
                '(' | '[' | '{' if !quoted => depth += 1,
                ')' | ']' | '}' if !quoted => depth -= 1,
                ',' if !quoted && depth == 0 => {
                    out.push(std::mem::take(&mut part));
                    continue;
                }
                _ => {}
            }
            part.push(c);
        }
        if !part.is_empty() {
            out.push(part);
        }
        out
    }

    /// Whether a range's or a length's list holds numbers under `min`, `max` or `equal` alone.
    fn bounds_only(inside: &str) -> bool {
        top_level(inside).iter().all(|item| {
            ["min=", "max=", "equal="].iter().any(|k| item.strip_prefix(k).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || "-.".contains(c))))
        })
    }

    /// R3-P1 (the test's). The scans of round 2 refuse what they name (`transform`, `schema_with`,
    /// an `extend` word written `"word" =`, `with` but `BenchField`'s, an attribute off its line's
    /// start or behind `cfg_attr` on that line) and let the rest of schemars' own words through.
    /// Each of these, written in a `#[schemars(...)]`, changes the description and not the reader,
    /// and the suite stays green (mutants r3M1 to r3M7, logs/r3_r3M*.run.log):
    /// - `extend(r#"maximum"# = 255)`: a raw string key has no `"=`;
    /// - `#[cfg_attr(` over three lines (as rustfmt writes a long one), `schemars(range(...))` on
    ///   a line of its own;
    /// - schemars' copies of serde's words, read by schemars alone: `rename`, `rename_all`,
    ///   `skip` (a key shown that the reader refuses, a choice word serde does not read, a key the
    ///   reader takes that is not shown);
    /// - its validation words: `required` (a key shown required that the reader takes absent) and
    ///   the formats `email`, `url`, `ip`, `ipv4`, `ipv6` (a text shown as an address that the
    ///   reader takes as any text), none of which the bound test's `Shown` compares.
    ///
    /// So every `#[schemars(...)]` is read against what the owner states (a `range`, a `length`,
    /// an `inner` range or length, an `extend("default" = ...)` of one word, `BenchField`'s
    /// `with`), and every `schemars(` of the sources, whitespace aside, opens one of the line
    /// scans' attributes. Passes at 460fc1e9; fails on each mutant.
    #[test]
    fn every_schemars_attribute_is_one_the_owner_states() {
        let mut problems = Vec::new();
        for a in schemars_attributes() {
            let inside = a.strip_prefix("#[schemars(").and_then(|r| r.strip_suffix(")]")).unwrap_or_else(|| panic!("{a}"));
            for item in top_level(inside) {
                let fine = if let Some(r) = item.strip_prefix("range(").or_else(|| item.strip_prefix("length(")) {
                    r.strip_suffix(')').is_some_and(bounds_only)
                } else if let Some(r) = item.strip_prefix("inner(") {
                    r.strip_suffix(')').is_some_and(|inner| {
                        inner.strip_prefix("range(").or_else(|| inner.strip_prefix("length(")).and_then(|b| b.strip_suffix(')')).is_some_and(bounds_only)
                    })
                } else if let Some(r) = item.strip_prefix("extend(\"default\"=") {
                    r.strip_suffix(')').is_some_and(|value| top_level(value).len() == 1)
                } else {
                    item == "with=\"Vec<BenchField>\""
                };
                if !fine {
                    problems.push(format!("`{item}` in {a}: not a statement the owner pins"));
                }
            }
        }
        // Every `schemars(` written in the sources opens a `#[schemars(` the line scans read: none
        // behind a `cfg_attr` written over lines, none whose `#` and `[` are apart.
        let whole: usize = SOURCES
            .iter()
            .map(|s| {
                let bare: String = s.chars().filter(|c| !c.is_whitespace()).collect();
                assert_eq!(bare.matches("schemars(").count(), bare.matches("#[schemars(").count(), "a `schemars(` that opens no attribute");
                bare.matches("#[schemars(").count()
            })
            .sum();
        assert_eq!(whole, schemars_attributes().len(), "an attribute the line scans do not read");
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// R3-P2 (the plan list's, a line of it; the code is right). The reader refuses a ramp's `step`
    /// of 0 or less at load (`opc::compile`: "the step 0 is not above 0 and at most the range's
    /// width"), a bound on one field that core's kinds cannot carry (an exclusive one), as a drive's
    /// rates "over 0" and a conveyor's ratio "not 0", which the plan's list names. The list names
    /// the ramp's step only as "at most its width", the description shows `step` as any float,
    /// so Oficina's form neither shows the rule nor is pointed to it. Fails at 460fc1e9.
    #[test]
    fn a_ramp_s_step_over_0_is_in_the_plan_s_list() {
        let d = bench::describe().unwrap();
        let dir = folder("round3-step");
        let ramp = |step: &str| format!("[[opc]]\nname = \"o\"\ntags = [ {{ id = \"t\", type = \"float\", ramp = {{ low = 0, high = 1, step = {step}, decimals = 1 }} }} ]\n");
        if let Err(e) = load(&ramp("0.1"), &dir) {
            panic!("a step of 0.1 refused: {e}");
        }
        for step in ["0", "-0.1"] {
            let e = load(&ramp(step), &dir).err().unwrap_or_else(|| panic!("a step of {step} taken"));
            assert!(e.contains("is not above 0"), "{step}: {e}");
        }
        assert_eq!(at(&d, "opc.tags.ramp.step").kind, Kind::Float { min: None, max: None });
        let plan = doc("maquinar-plan.md");
        let list = plan.split("- **What the description cannot say.**").nth(1).and_then(|r| r.split("- **Limits**").next()).unwrap();
        let opc = list.split("  - OPC UA:").nth(1).and_then(|r| r.split("\n  - ").next()).unwrap();
        assert!(opc.contains("over 0") || opc.contains("above 0"), "the plan's OPC UA line names no step over 0:{opc}");
    }
}

/// C-117's fourth refute round (2026-12-09): the code right for the second round in a row. The
/// plan's Names line names a value's name, which the reader refuses whitespace alone; and every
/// `#[serde(...)]` of the sources is a form schemars reads as the reader does, no `Deserialize`
/// written by hand, so the description cannot drift from the reader on the serde side either.
mod round_4 {
    use super::*;

    /// R4-P1 (the plan list's: one name missing from its Names line; the code is right). The
    /// reader refuses an emitter's value named by whitespace alone at load (`bench::load`: "the
    /// value has no name"); the description shows its least length, 1, which whitespace passes.
    /// The plan's Names line, which Oficina's form points to for "not whitespace alone", names a
    /// part's, a point's, a tag's id, a device's, a model's and a field's name, a bind, a host,
    /// an interface and a user's name, and not a value's. Fails at de0ba3cc.
    #[test]
    fn a_value_s_name_not_whitespace_alone_is_in_the_plan_s_list() {
        let d = bench::describe().unwrap();
        let dir = folder("round4-value");
        let emitter = |name: &str| format!("[[emitter]]\nname = \"e\"\ntemplate = \"{{ts}}\"\nts_format = \"%H\"\ninterval_ms = 1000\nfile = \"e.log\"\nvalues = [ {{ name = \"{name}\", low = 0, high = 1 }} ]\n");
        if let Err(e) = load(&emitter("v"), &dir) {
            panic!("a value named `v` refused: {e}");
        }
        let e = load(&emitter("   "), &dir).err().unwrap_or_else(|| panic!("a value named by whitespace taken"));
        assert!(e.contains("the value has no name"), "{e}");
        assert!(matches!(at(&d, "emitter.values.name").kind, Kind::Text { min_length: Some(1), max_length: None, .. }));
        let plan = doc("maquinar-plan.md");
        let list = plan.split("- **What the description cannot say.**").nth(1).and_then(|r| r.split("- **Limits**").next()).unwrap();
        let names = list.split("  - Names:").nth(1).and_then(|r| r.split("\n  - ").next()).unwrap();
        assert!(names.contains("value"), "the plan's Names line names no value:{names}");
    }

    /// R4-P2 (the test's). The scans read every `#[schemars(...)]`; what changes the reader alone
    /// goes unread. A `#[serde(deserialize_with = "...")]`, `with`, `from`, `try_from`, `other`,
    /// `flatten`, `remote` or `transparent`, or a `Deserialize` written by hand, makes the reader
    /// take what the derive's schema does not say (schemars describes the field's declared type):
    /// mutant r4M1 reads `modbus.port` through a function that takes text too, the description
    /// still says an integer, the kept file is unchanged, and the suite stays green while the
    /// reader takes `port = "1502"`. So every `#[serde(...)]` of the sources is one of the forms
    /// schemars reads as serde does: `default`, `default = "f"`, `deny_unknown_fields`, `rename`,
    /// `rename_all`, and `untagged` on `Literal` alone; and no `Deserialize` is written by hand.
    /// Passes at de0ba3cc; fails on r4M1.
    #[test]
    fn every_serde_attribute_is_one_schemars_reads_as_the_reader_does() {
        fn top_level(list: &str) -> Vec<String> {
            let (mut out, mut part, mut depth, mut quoted) = (Vec::new(), String::new(), 0i32, false);
            for c in list.chars() {
                match c {
                    '"' => quoted = !quoted,
                    '(' | '[' | '{' if !quoted => depth += 1,
                    ')' | ']' | '}' if !quoted => depth -= 1,
                    ',' if !quoted && depth == 0 => {
                        out.push(std::mem::take(&mut part));
                        continue;
                    }
                    _ => {}
                }
                part.push(c);
            }
            if !part.is_empty() {
                out.push(part);
            }
            out
        }
        let mut problems = Vec::new();
        let mut untagged = 0;
        for (i, source) in SOURCES.iter().enumerate() {
            let whole: String = source.chars().filter(|c| !c.is_whitespace()).collect();
            if whole.contains("Deserialize<'de>for") {
                problems.push(format!("SOURCES[{i}]: a `Deserialize` written by hand"));
            }
            assert_eq!(whole.matches("serde(").count(), whole.matches("#[serde(").count(), "SOURCES[{i}]: a `serde(` that opens no attribute");
            for line in source.lines() {
                let bare: String = line.chars().filter(|c| !c.is_whitespace()).collect();
                if bare.contains("#[serde") && !bare.starts_with("#[serde(") {
                    problems.push(format!("SOURCES[{i}]: a serde attribute off its line's start: {line}"));
                    continue;
                }
                let Some(inside) = bare.strip_prefix("#[serde(").and_then(|r| r.strip_suffix(")]")) else { continue };
                for item in top_level(inside) {
                    let fine = item == "default"
                        || item == "deny_unknown_fields"
                        || ["default=\"", "rename=\"", "rename_all=\""].iter().any(|k| item.starts_with(k) && item.ends_with('"'));
                    if item == "untagged" {
                        untagged += 1;
                    } else if !fine {
                        problems.push(format!("SOURCES[{i}]: `{item}` in {bare}, which the reader reads and the schema may not"));
                    }
                }
            }
        }
        if untagged != 1 {
            problems.push(format!("{untagged} `untagged`: one beside `Literal`'s"));
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
