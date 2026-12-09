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
use veredas_core::form::{Description, Field, Kind, Table};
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
    // Each default stated so is one of these: a `extend("default" = ...)` in the reader's types
    // without a pin above fails here.
    let sources = [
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
    let written: usize = sources.iter().map(|s| s.matches("extend(\"default\"").count()).sum();
    assert_eq!(written, stated.len(), "defaults stated beside the types against those pinned here");
    // An adapter without an identity reports the defaults its identity's keys show.
    let shown: Identity = toml::from_str("").unwrap();
    assert_eq!(enip.identity, shown);
    for key in ["vendor_id", "device_type", "product_code", "revision", "serial", "product_name"] {
        assert!(at(&d, &format!("ethernetip.identity.{key}")).default.is_some(), "{key}");
    }
    assert_eq!(at(&d, "ethernetip.identity").default, None);
}

/// A bound a kind carries that its Rust type does not: the path, the bound, a bench file at the
/// bound, and one past it with a word of its refusal.
struct Bound {
    path: &'static str,
    min: Option<i64>,
    max: Option<i64>,
    /// Each a bench file's parts, `{}` the value.
    part: &'static str,
    /// The values the reader takes, then those it refuses, with a word of each refusal.
    takes: &'static [&'static str],
    refuses: &'static [(&'static str, &'static str)],
}

const MODBUS_AND_SCENE: &str = "[[modbus]]\nname = \"m\"\nport = 0\npoints = [ { name = \"x\", table = \"coil\", address = 0 }, { name = \"b1\", table = \"coil\", address = 1 } ]\n\n[[fisica]]\nname = \"sc\"\nscene = \"scene.toml\"\n\n";

fn bounds() -> Vec<Bound> {
    let emitter = "[[emitter]]\nname = \"e\"\ntemplate = \"{ts} {v}\"\nts_format = \"%H\"\ninterval_ms = 1000\nfile = \"e.log\"\nvalues = [ { name = \"v\", low = 0, high = 1, decimals = {} } ]\n";
    let channel = "[[channel]]\nname = \"c\"\nrole = \"listen\"\nport = 47999\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\nmessages = [ { message = \"status\", fields = [ { name = \"running\", value = 1 }, {} ] } ]\n";
    let opc = "[[opc]]\nname = \"o\"\n{}\n";
    let modbus = "[[modbus]]\nname = \"m\"\n{}\n";
    let enip = "[[ethernetip]]\nname = \"x\"\n{}\n";
    let segment = "[[ethercat]]\nname = \"s\"\ninterface = \"ec0\"\n{}\n";
    vec![
        Bound { path: "emitter.values.decimals", min: Some(0), max: Some(15), part: emitter, takes: &["15"], refuses: &[("16", "over 15")] },
        Bound {
            path: "channel.messages.fields.decimals",
            min: Some(0),
            max: Some(15),
            part: channel,
            takes: &["{ name = \"speed\", range = [0, 1], decimals = 15 }"],
            refuses: &[("{ name = \"speed\", range = [0, 1], decimals = 16 }", "over 15")],
        },
        Bound {
            path: "channel.messages.fields.cycle",
            min: Some(1),
            max: None,
            part: channel,
            takes: &["{ name = \"speed\", cycle = [1] }"],
            refuses: &[("{ name = \"speed\", cycle = [] }", "the cycle is empty")],
        },
        Bound {
            path: "opc.tags.ramp.decimals",
            min: Some(0),
            max: Some(15),
            part: opc,
            takes: &["tags = [ { id = \"t\", type = \"float\", ramp = { low = 0, high = 1, step = 0.5, decimals = 15 } } ]"],
            refuses: &[("tags = [ { id = \"t\", type = \"float\", ramp = { low = 0, high = 1, step = 0.5, decimals = 16 } } ]", "past 15")],
        },
        Bound {
            path: "opc.tags.ramp.interval_ms",
            min: Some(20),
            max: None,
            part: opc,
            takes: &["tags = [ { id = \"t\", type = \"int\", ramp = { low = 0, high = 10, interval_ms = 20 } } ]"],
            refuses: &[("tags = [ { id = \"t\", type = \"int\", ramp = { low = 0, high = 10, interval_ms = 19 } } ]", "tick")],
        },
        Bound {
            path: "opc.tags.randomize.interval_ms",
            min: Some(20),
            max: None,
            part: opc,
            takes: &["tags = [ { id = \"t\", type = \"int\", randomize = { low = 0, high = 10, interval_ms = 20 } } ]"],
            refuses: &[("tags = [ { id = \"t\", type = \"int\", randomize = { low = 0, high = 10, interval_ms = 19 } } ]", "tick")],
        },
        Bound { path: "opc.max_nodes_per_read", min: Some(1), max: None, part: opc, takes: &["max_nodes_per_read = 1"], refuses: &[("max_nodes_per_read = 0", "is 0")] },
        Bound { path: "opc.max_sessions", min: Some(1), max: None, part: opc, takes: &["max_sessions = 1"], refuses: &[("max_sessions = 0", "is 0")] },
        Bound {
            path: "opc.reactions.then",
            min: Some(1),
            max: None,
            part: opc,
            takes: &["tags = [ { id = \"t\", type = \"int\" } ]\nreactions = [ { on_write = \"t\", then = [ { set = \"1\" } ] } ]"],
            refuses: &[("tags = [ { id = \"t\", type = \"int\" } ]\nreactions = [ { on_write = \"t\", then = [] } ]", "then is empty")],
        },
        Bound { path: "modbus.max_connections", min: Some(1), max: None, part: modbus, takes: &["max_connections = 1"], refuses: &[("max_connections = 0", "is 0")] },
        Bound { path: "modbus.coils", min: Some(0), max: Some(65536), part: modbus, takes: &["coils = 65536"], refuses: &[("coils = 65537", "over the 65536")] },
        Bound { path: "modbus.discrete_inputs", min: Some(0), max: Some(65536), part: modbus, takes: &["discrete_inputs = 65536"], refuses: &[("discrete_inputs = 65537", "over the 65536")] },
        Bound { path: "modbus.input_registers", min: Some(0), max: Some(65536), part: modbus, takes: &["input_registers = 65536"], refuses: &[("input_registers = 65537", "over the 65536")] },
        Bound { path: "modbus.holding_registers", min: Some(0), max: Some(65536), part: modbus, takes: &["holding_registers = 65536"], refuses: &[("holding_registers = 65537", "over the 65536")] },
        Bound { path: "ethernetip.rpi_min_us", min: Some(1), max: Some(u32::MAX as i64), part: enip, takes: &["rpi_min_us = 1"], refuses: &[("rpi_min_us = 0", "is empty")] },
        Bound { path: "ethernetip.max_sessions", min: Some(1), max: None, part: enip, takes: &["max_sessions = 1"], refuses: &[("max_sessions = 0", "lets nobody in")] },
        Bound { path: "ethernetip.max_connections", min: Some(1), max: None, part: enip, takes: &["max_connections = 1"], refuses: &[("max_connections = 0", "lets nobody in")] },
        Bound {
            path: "ethernetip.assemblies.instance",
            min: Some(1),
            max: Some(65535),
            part: enip,
            takes: &["assemblies = [ { instance = 1, size = 1 } ]", "assemblies = [ { instance = 65535, size = 1 } ]"],
            refuses: &[("assemblies = [ { instance = 0, size = 1 } ]", "instance 0")],
        },
        Bound {
            path: "ethernetip.assemblies.size",
            min: Some(0),
            max: Some(65000),
            part: enip,
            takes: &["assemblies = [ { instance = 1, size = 65000 } ]"],
            refuses: &[("assemblies = [ { instance = 1, size = 65001 } ]", "over 65000")],
        },
        Bound {
            path: "ethernetip.points.bit",
            min: Some(0),
            max: Some(7),
            part: enip,
            takes: &["assemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"p\", assembly = 1, byte = 0, bit = 7 } ]"],
            refuses: &[("assemblies = [ { instance = 1, size = 1 } ]\npoints = [ { name = \"p\", assembly = 1, byte = 0, bit = 8 } ]", "not 0 to 7")],
        },
        Bound {
            path: "profinet.lldp_interval_ms",
            min: Some(0),
            max: Some(3_600_000),
            part: "[[profinet]]\nname = \"p\"\ninterface = \"pn0\"\n{}\n",
            takes: &["lldp_interval_ms = 3600000", "lldp_interval_ms = 0"],
            refuses: &[("lldp_interval_ms = 3600001", "over 3600000")],
        },
        Bound { path: "ethercat.devices", min: Some(1), max: None, part: segment, takes: &["devices = [ { name = \"t\" } ]"], refuses: &[("devices = []", "at least one device")] },
        Bound {
            path: "ethercat.devices.outputs.bits",
            min: Some(1),
            max: Some(64),
            part: segment,
            takes: &["devices = [ { name = \"t\", outputs = [ { index = 28672, subindex = 1, bits = 1 }, { index = 28672, subindex = 2, bits = 64 } ] } ]"],
            refuses: &[
                ("devices = [ { name = \"t\", outputs = [ { index = 28672, subindex = 1, bits = 0 } ] } ]", "not 1 to 64"),
                ("devices = [ { name = \"t\", outputs = [ { index = 28672, subindex = 1, bits = 65 } ] } ]", "not 1 to 64"),
            ],
        },
        Bound {
            path: "ethercat.devices.inputs.bits",
            min: Some(1),
            max: Some(64),
            part: segment,
            takes: &["devices = [ { name = \"t\", inputs = [ { index = 24576, subindex = 1, bits = 1 }, { index = 24576, subindex = 2, bits = 64 } ] } ]"],
            refuses: &[
                ("devices = [ { name = \"t\", inputs = [ { index = 24576, subindex = 1, bits = 0 } ] } ]", "not 1 to 64"),
                ("devices = [ { name = \"t\", inputs = [ { index = 24576, subindex = 1, bits = 65 } ] } ]", "not 1 to 64"),
            ],
        },
        Bound {
            path: "reflexo.sensor.on_delay_ms",
            min: Some(0),
            max: Some(600_000),
            part: "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nsensor = [ { name = \"s\", sensor = \"B1\", point = \"m.b1\", on_delay_ms = {} } ]\n",
            takes: &["600000"],
            refuses: &[("600001", "over 600000")],
        },
        Bound {
            path: "reflexo.sensor.off_delay_ms",
            min: Some(0),
            max: Some(600_000),
            part: "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nsensor = [ { name = \"s\", sensor = \"B1\", point = \"m.b1\", off_delay_ms = {} } ]\n",
            takes: &["600000"],
            refuses: &[("600001", "over 600000")],
        },
        Bound {
            path: "reflexo.actuator.stroke_ms",
            min: Some(1),
            max: Some(600_000),
            part: "[[reflexo]]\nname = \"rx\"\nscene = \"sc\"\nactuator = [ { name = \"a\", mover = \"pusher\", extend = \"m.x\", retracted = { at = [0, 0, 0] }, extended = { at = [0.1, 0, 0] }, stroke_ms = {} } ]\n",
            takes: &["1", "600000"],
            refuses: &[("0", "not 1 to 600000"), ("600001", "not 1 to 600000")],
        },
    ]
}

/// The bounds a field's Rust type gives it, which no owner states: an unsigned integer's, an
/// unbounded number's, a list's none, and a fixed array's count.
fn natural(path: &str, kind: &Kind) -> bool {
    match kind {
        Kind::Integer { min, max } => matches!((min, max), (Some(0), Some(255) | Some(65535) | Some(4294967295) | None) | (None, None)),
        Kind::List { min_items, max_items, .. } => match (min_items, max_items) {
            (None, None) => true,
            (Some(2), Some(2)) => path == "channel.messages.fields.range",
            (Some(3), Some(3)) => path.ends_with("ed.at"),
            _ => false,
        },
        _ => true,
    }
}

fn stated(table: &Table, at: &str, out: &mut BTreeSet<String>) {
    for f in &table.fields {
        let path = if at.is_empty() { f.key.clone() } else { format!("{at}.{}", f.key) };
        if path != "version" && !natural(&path, &f.kind) {
            out.insert(path.clone());
        }
        let mut kind = &f.kind;
        while let Kind::List { item, .. } = kind {
            kind = item;
        }
        if let Kind::Table(t) = kind {
            stated(t, &path, out);
        }
    }
}

/// Every bound the description states beyond a type's own is the reader's: a bench file at the
/// bound loads, one past it is refused by the reader with its reason, and no bound is stated that
/// is not pinned here. The stamp's version, 1 to 1, is core's.
#[test]
fn every_bound_the_description_states_is_the_reader_s_refusal() {
    let d = bench::describe().unwrap();
    let dir = folder("bounds");
    let cases = bounds();
    let mut stated_paths = BTreeSet::new();
    stated(&d.body, "", &mut stated_paths);
    let pinned: BTreeSet<String> = cases.iter().map(|b| b.path.to_string()).collect();
    assert_eq!(stated_paths, pinned, "bounds the description states against those pinned here");
    for b in &cases {
        match &at(&d, b.path).kind {
            Kind::Integer { min, max } => assert_eq!((*min, *max), (b.min, b.max), "{}", b.path),
            Kind::List { min_items, max_items, .. } => {
                assert_eq!((min_items.map(|n| n as i64), max_items.map(|n| n as i64)), (b.min, b.max), "{}", b.path)
            }
            other => panic!("{}: {other:?}", b.path),
        }
        let with_scene = |v: &str| {
            let part = b.part.replacen("{}", v, 1);
            if b.path.starts_with("reflexo.") { format!("{MODBUS_AND_SCENE}{part}") } else { part }
        };
        for v in b.takes {
            if let Err(e) = load(&with_scene(v), &dir) {
                panic!("{}: {v} refused: {e}", b.path);
            }
        }
        for (v, why) in b.refuses {
            match load(&with_scene(v), &dir) {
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
