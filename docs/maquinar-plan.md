# veredas-maquinar: the plan

The bench of Veredas 2. `docs/veredas-plan.md` ("veredas-maquinar: the bench") wins on intent;
`.zen/contract.md` (P-004, then the `C-xxx` clauses it became) wins on status. This file says what
the bench plays, what it took from Veredas 1 and what it left there, in which order it lands, and
the traps met on the way.

## The role nobody covers
**Maquinar plays the plant's hardware on the real wire, by configuration, so every consumer meets
its plant on a bench before it meets the plant.**

No other component answers this: core moves and reads bytes but plays nobody; portal is the
gateway that *talks to* the plant; aranha scans a network; comissionador checks what portal
reports. Without the bench each consumer would be tested against the field, or against a mock of
its own that drifts from the wire. The bench is the fixture every other member is built against
(the plan, "Fixture first"), so it comes before the consumer that needs it, and it is test-only:
it never runs in production, owns its sockets, and carries no store and no desktop.

## Scope
- **Log emitters** (`emit`): lines rendered from a template (`{ts}` and `{name}` values drawn
  within ranges), written the way a plant logger writes them (CRLF, flushed per line, UTF-8 or
  UTF-16LE with its BOM) into files named by a date pattern and a rotation index, rotating on a
  line count and on the day; a restart never appends to a file it already wrote; the family
  shape (regex and date format) that reads the files back, for portal's log families.
- **A configurable OPC UA server** (`opc`): a tag list (type, access, initial value, a draw
  within a range on an interval, or a ramp stepping through a range and wrapping, the plant motion
  supervisão's layout shows: a place along a loop, a level filling) served on a real endpoint, anonymous or by user and password;
  values set and read on the server side (write-only tags included); **reactions**, a write of a
  given value into a tag answered by a timed sequence of values, so a consumer's pulse and
  handshake have a plant to land on; a relay (core's `opc::demo::Relay`) for a link that goes
  silent; the stack's limits (nodes per read, sessions) as knobs.
- **Telegram channels** (`channel`): a channel in either role, framed and held by core's channel
  file (`docs/channel-schema.md`), speaking a **catalog** of messages (core's catalog file: a
  name, the id its frame carries, the body's fields) built from named fields and read back into them;
  cyclic and on-demand messages; a monitor of what arrived, by name and field.
- **A simulated controller** (`controller`): the controller's behaviour as a versioned rules file
  of its own: **items** it announces at a rate and awaits an answer for (an announcement, a
  reply keyed by a field, an outcome after a travel time, drawn from a weighted mix or forced
  by the destination's state), **answers** it gives to incoming messages (fields copied,
  constant, drawn, or decided by rules: first-match patterns, a weighted spread, a reject
  value, sticky per key), **registers** cyclic messages read and **commands** set, and
  **destinations** with named state bits that block. The same file plays either side of a
  conversation: the machine, or the stand-in for the unit that answers it.
- **Controllable pressure**: the announcement rate, named faults as a percentage of items
  (a no-read: the fields a fault blanks or sets), destination states (a full chute), every one
  live on the handle while the bench runs.
- **A Modbus server** (`modbus`, P-020's first device): a device's four tables (coils, discrete
  inputs, input and holding registers) sized by the bench file, named points in them (a bool, or a
  `u16`, `i16`, `u32`, `i32` or `f32` over one or two registers in either word order), every
  public function code of the data model answered on a real TCP socket with the protocol's
  exceptions, a unit it does not play answered as a gateway answers; the plant side by point and
  by address; the knobs a client's failure paths need (every answer late, none at all, every
  connection dropped, a connection limit).
- **An EtherNet/IP adapter** (`ethernetip`, P-020's second device): an identity, assemblies by
  instance, the Class 1 connections it accepts, points in the assemblies' bytes; the encapsulation's
  commands on TCP (ListIdentity on UDP too), the Identity and Assembly objects, the Connection
  Manager's Forward_Open and Forward_Close (directly or inside an Unconnected_Send) with each
  fault's status, Class 1 cyclic I/O over UDP produced at the RPI and consumed, a silent
  originator's connection closed at its timeout; the plant side by point or as bytes; the knobs a
  scanner's failure paths need (production stalled, the sessions silent, the device restarted).
- **A PROFINET device** (`profinet`, P-020's third device, its first slice): discovery and naming
  on a network interface, raw frames through aranha's link and codecs (Linux): a DCP Hello at
  start, an Identify it matches (all, its station name, its alias) answered within the request's
  response delay, a Set of its name, its IP suite or the identification signal applied and each
  block answered with its three-byte control response, a Get answered, LLDP on its port with the
  PROFINET fields; the plant side names it, flags an address conflict, mutes it. The AR and the
  cyclic data come with core's IO controller; the nameplate and port records after.
- **An emulated EtherCAT segment** (`ethercat`, P-020's fourth device): SubDevices answering a
  master's frames on a network interface (Linux, aranha's raw link), each an ESC whose memory
  answers every command with the working counter the standard gives, its AL state machine, its SII
  EEPROM read through the registers, its distributed clock latched and offset, its FMMUs mapping
  the logical commands; the frame sent back from the segment's far end; the plant side reads the
  outputs, sets the inputs, faults a device, silences the segment.
- **The bench file** (`bench`): one versioned TOML file for the whole plant (emitters, the OPC
  and Modbus servers, the channels and the files each points at), started as a library (`Bench::start`,
  for portal's tests and later comissionador) or from the command line (`veredas-maquinar
  <bench.toml>`, until stopped).
- **Later phases**, named, no code now: the rest of P-020 (phase 6 below: the EtherNet/IP
  adapter, the PROFINET device on aranha's codecs, the EtherCAT device, `fisica`, `reflexo`); a
  PKI folder, when the OPC server first needs a secured endpoint. A desktop
  UI is not planned: the architect decided (`docs/questions.md` Q12, 2026-11-07) that the bench
  is the library and its executable.

## Rules
- **Fixtures first.** A consumer's hardware is simulated here before or alongside the consumer;
  portal (P-002) is tested against this bench, never against a mock of its own.
- **A test tool that owns its sockets** (the plan, "Architecture"): it binds, listens and dials
  itself, past portal, and never runs in production.
- **Speaks the real device's wire**, so a consumer cannot tell the difference: a real OPC UA
  server on a real endpoint, real TCP by core's channel, files on a real disk. A mock is never
  the evidence of a clause.
- **Content-agnostic**, like core (`docs/questions.md` Q8): no device, vendor, message catalog
  or product is named in its code, comments, tests or fixtures. What a controller's telegrams
  mean is configuration: a channel file, a catalog, a rules file. The fixtures use the channel
  schema's worked example, a segmented envelope, with message names that say what a message
  does (an announcement, an answer, an outcome), never whose it is. The bench's own test reads
  every file of the crate for the vendor terms core bans.
- **Generalisation first** (the plan, "Adding a component", 2). What portal would also need is
  designed for core and lands there with its own clauses: the compose engine (a body built from
  named fields, the inverse of `telegram::capture`) and the catalog file. Core still depends on
  nothing (L4); the bench depends on core, and on nothing else of the suite until aranha exists.
- **Configured, not programmed.** Every plain-text file is TOML stating `format` and `version`,
  a misspelled key refused, an unknown version refused (`docs/questions.md` Q10; P-010): the
  bench file (`veredas-bench`), the controller rules (`veredas-controller`), and core's channel
  and catalog files. Each format has its schema document under `docs/`, and its test loads the
  document's own example.
- **A library first, one executable on top.** Everything runs in-process behind handles, so a
  consumer's tests embed a bench; `src/main.rs` runs a bench file from the command line. No
  other executable, no examples: cargo, asked what it would build, names one library, one
  binary and tests.
- **Test-only and light**: no DuckDB, never portal's store or desktop, no UI crate (Q12,
  decided: library only).
- **Every worker owns a thread and stops promptly**; a handle's drop stops its worker; a
  status is read without blocking; every knob of pressure is live on the handle.
- **Typed errors on the public surface**; no `unwrap`/`expect` on an I/O path; tests may unwrap.
- **One test file per capability** under `tests/`, so each clause links one file and a change
  to one capability re-stales only its own recorded run.

## What it absorbs from Veredas 1
Read in full before the port: all of `crates/veredas-maquinar` (`config.rs`, `logsim.rs`,
`opcsim.rs`, `tcpsim.rs`, `mscsim.rs`, `pnsim.rs`, `app.rs`, the four `ui_*.rs`, `tests/`,
`examples/fake_eu.rs`, `pki/`) and the automated replies of `crates/veredas-trajetorias`
(`plan.rs`, `service.rs`; its `store.rs` and DuckDB are not carried, decision 2). What moves where:

| Veredas 1 | Veredas 2 | Why |
|---|---|---|
| `logsim.rs` (templates, file naming, the rotor, the emitter worker, `family_spec_for`) | `emit` | the log emitters, as they were, with typed errors |
| `opcsim.rs` (the tag list served, draws, server-side set and snapshot) | `opc` | the configurable server; its vendor command handshake (a trigger written 100, read 99 then 1) becomes a configured **reaction** |
| `tcpsim.rs` (a channel in either role, cyclic and on-demand telegrams, the monitor) | `channel` | the framing and link rules are core's channel file; an ASCII or hex body becomes a catalog message composed from fields |
| `mscsim.rs` (the parcel factory: announce, destination, outcome, chute states, commands, status) | `controller` | generalised into the rules file: items, answers, outcomes, destinations with named bits, registers, commands, cyclic messages; no message, field or state is named in code |
| trajetorias `plan.rs`, `service.rs` (routing rules first match, weighted spread, reject, sticky) | `controller` answers (`decide`) | the automated replies, with no HTTP, no CSV and no DuckDB: rules in the controller file |
| `config.rs` (the JSON project, preferences, recents) | `bench` (`veredas-bench`, TOML) | Q10; no preferences: a bench file is handed to the executable |
| `examples/fake_eu.rs` | a channel with an answer rule | the stand-in unit is the controller file played from the other side |
| `tests/logsim.rs`, `opcsim.rs`, `tcpsim.rs`, `mscsim_e2e.rs` | `tests/*.rs`, one per clause | real directories, a real client, real sockets |
| `tests/family_contract.rs` | portal's, when its log families land | the scanner it pins is portal's (P-002) |
| `pnsim.rs`, `tests/pnsim.rs` | a later phase | waits for aranha's codecs (P-005, Q5) |
| `app.rs`, `ui_*.rs` (an egui desktop) | not carried | Q12, decided 2026-11-07: the bench is a library and a command-line executable |
| `pki/` | a later phase | the server serves an unsecured endpoint, as Veredas 1's did |

Changed on the way, each recorded in the clause's evidence note:
- edition 2024; typed errors (`EmitError`, `OpcError`, `ChannelError`, `RulesError`, `BenchError`)
  where Veredas 1 returned `String`;
- the telegram channel's envelope node ids, byte order and keep-alive are the channel file's,
  not fields of the bench's own;
- the message id is a catalog entry, not a number typed per telegram, and a body is fields;
- the sorter's catalog, state-word bits, commands and outcome codes left the code: they are the
  rules file's, and the worked fixtures use neutral names and small numbers;
- the no-read is a named fault with a percentage, one of any number the file may declare;
- the GUI-only pieces (previews, the "restart to apply" snapshot comparison, recents) are gone;
  a config applies at start, and a running part is stopped and started to apply a change.

## Module map
```
veredas_maquinar
  emit        template rendering, file naming and rotation, the emitter worker, the family shape
  opc         the configurable OPC UA server, its reactions, the relay (core's demo)
  channel     a bench channel: channel file + catalog, cyclic and on-demand messages, the monitor
  controller  the rules file (schema), the engine (items, answers, registers, commands, cyclic,
              destinations), the pressure knobs
  modbus      the Modbus/TCP server: four tables, points, the function codes, the knobs
  ethernetip  the EtherNet/IP adapter: its wire (encapsulation, CPF, EPATH, Forward_Open, the Class 1
              frame), its configuration, the objects, the sessions, Class 1 I/O, the knobs
  profinet    the PROFINET device: DCP (Hello, Identify, Set, Get) and LLDP on aranha's codecs and
              raw link, the knobs (Linux)
  ethercat    the emulated EtherCAT segment: the ESC core (registers, commands, AL, SII, DC, FMMUs)
              and the SII image, pure; the segment on a raw link, the knobs (Linux)
  fisica      the scene file (veredas-cena), the World on Rapier stepped at a fixed step, its
              runner in real time and its handle, hooks before each step (C-114)
  reflexo     ready-made models (drive, conveyor, sensor, actuator) between a device's named
              points and a scene, stepped on the scene's thread (C-115)
  bench       the bench file (schema), Bench::start, every part's status
  status      the bench's status line for a program (C-119): its parts, its escapes
  frames      the frames the parts exchange, for a program (C-120): the lines, Modbus's and a
              channel's fields, the queue that drops and counts, the dial, the opening and
              closing lines
  main.rs     veredas-maquinar <bench.toml> [--check | --ready json] [--frames <host:port>] | --version;
              stops on stdin's end, `stop`,
              SIGTERM or SIGINT
veredas_core (added for the bench, kept for portal)
  telegram::compose   a body built from named fields: binary fields at offsets, a text template
  telegram::catalog   the catalog file: messages by name, the id their frame carries, body rules,
                      what a message reads, where the ids ride in a channel file
```

## Phases
1. **The crate and the emitters.** `crates/veredas-maquinar` at `2.0.0-alpha.1`, listed; the
   component clause (P-004 promoted: a library and one executable, content-agnostic, its plan
   before its code); `emit` with Veredas 1's tests against a real directory.
2. **The OPC UA server**, driven by the same client library portal will use: reads, draws,
   writes landing server-side, write-only tags, reactions, a port in use, stop freeing the port.
3. **Core: compose and the catalog.** `telegram::compose` (the inverse of capture, round-tripped
   through it) and `telegram::catalog` (`docs/catalog-schema.md`), each its own clause and test
   file in core; core's plan and module map updated.
4. **Channels and the controller.** `channel` over real loopback sockets in both roles; the
   controller rules file (`docs/controller-schema.md`); the engine, pure and tick-driven, pinned
   without sleeping, then the whole conversation over a real socket; pressure live.
5. **The bench file and the executable.** `docs/bench-schema.md`; `Bench::start`; `main.rs`
   run as a process with a bench file; Q12 asked and decided: library only.

6. **P-020, fixture first** (the briefing of November 2026, below), each device before or alongside
   the master in core that meets it, each a clause of its own proven on the real wire: the Modbus
   server (C-110), then the EtherNet/IP adapter, the PROFINET device on aranha's codecs, the
   EtherCAT device on a raw network card, then `fisica` and `reflexo`'s ready-made models.

Each phase ends with `cargo nextest run --workspace` green bare, `cargo test -p leis` green, and
its clauses recorded, refuted and verified. Push at the end of each phase.

## P-020: the bench devices, as they land
- **The Modbus server** (C-110, 2026-11-22). Written here, not taken from a crate: the protocol is
  small, and what a bench needs of it (the exceptions in the protocol's order, a frame of another
  protocol dropped, a length no frame has closing the stream, answers held or withheld, every
  connection dropped) is the server's own behaviour, which a library would hide. Its proof is
  the protocol specification's own worked examples byte for byte from a raw client, and a client
  library the bench did not write (`tokio-modbus`, a dev-dependency) reading and writing every
  table. No draws, ramps or reactions of its own, unlike the OPC UA server: what makes a device
  move is `reflexo`'s models, driving any bench device's points through its handle, so each
  fieldbus device carries its wire and nothing more. Core's Modbus TCP client meets it: law L4
  keeps core's own tests from starting it (`docs/questions.md` Q34), so a test starts it as the
  library (`modbus::start`) from a crate the map lets use maquinar, or as the executable on a
  bench file with `port = 0`, reading the bound address from the status line it prints at start
  (`modbus <name>: 127.0.0.1:<port> ...`).
- **The EtherNet/IP adapter** (C-111, 2026-11-22). The bench's own code again, for the reason the
  Modbus server is: what a bench must show (each Forward_Open fault's extended status, a stray
  frame, a silent originator's timeout, production stalled) is the adapter's own behaviour. The
  object model is the least a scanner meets: Identity, Assembly, the Connection Manager; Class 1
  cyclic only, point to point both ways (a multicast T→O is refused 0x0108, and is the first thing
  to add when a consumer needs it), no connected explicit messaging (SendUnitData answered 0x0001).
  Its proof has three readers the bench did not write: `ethernetip-connections` (its Forward_Open
  encoder, its reply decoder, its Class 1 frame codec), `ethernetip-core` (its encapsulation and
  common packet format), and Wireshark's dissectors (tshark, in the home folder as aranha's tests
  find it). The young crate is not taken whole: its scanner states a connection's size without the
  16-bit sequence count, and its socket-address item codes are swapped (its originator endpoint
  goes out as 0x8000, the protocol's O→T item); the test drives its codecs with the protocol's sizes
  and codes, and shows its own scanner refused 0x0127 for the sizes. Core's EtherNet/IP scanner, if
  it forks that crate, has both to fix.
  Its first refute round set four borders a scanner's author meets: the adapter routes one level
  (an Unconnected_Send nested in another is refused 0x08, else a thousand levels overflowed the
  thread's stack and killed the bench); produced frames go to the originator's own host, at the
  port its T→O item gives (the item's address is not obeyed, as OpENer does); a frame whose 32-bit
  sequence is not newer than the last taken is dropped as stale; and a ListIdentity broadcast is
  heard only by an adapter bound to `0.0.0.0` (Linux hands a broadcast to the any-address alone),
  whose item then names the address its reply leaves from.
  Its status is on its own clock (C-111's re-base, 2026-12-10 and 12): the times its watchdog acts
  on (when a frame last fed it, its deadline), read when the status is taken so the two cannot
  part; the silence each connection its watchdog closed was allowed and had; and every production
  slot since the open produced or skipped once (a pass come late past it, the knob's stall, a send
  that failed). Its tests judge the watchdog and the production on that clock; how soon a silence
  closes and the pace itself are a quiet host's, in the runner's `timed` group.
- **The PROFINET device's first slice** (C-112, 2026-11-22): discovery and naming, which aranha's
  scanner and Oficina's engineering tool meet first. It speaks through aranha's codecs and raw
  link (`docs/questions.md` Q5, the map's row: the scanner and the bench cannot drift apart on the
  wire), so C-024's rule that the bench's graph holds no member but core now admits aranha. The
  device and the test's controller share those codecs, so the second reading is Wireshark's
  dissectors over every frame the device sends. aranha's builders refuse a bad station name, so a
  test of the device's refusal writes that one request's bytes itself. Its tests run in aranha's
  `netns::isolated` private network, a veth pair per test. Next: the AR (the DCE/RPC Connect, the
  parameter writes, PrmEnd and ApplicationReady) and the cyclic RT frames on aranha's C-135, with
  core's IO controller; then I&M and the port's neighbour data by the connectionless read.
  Next, before the AR (2026-11-22): the record read aranha's phase 6 needs, fixture first. The
  device answers on its raw link as a real one does, with no host address of its own: ARP for
  the IP suite it holds (from the file or a DCP Set), and connectionless DCE/RPC on UDP 34964
  with aranha's codecs (`profinet::rpc`, `profinet::record`): an implicit read of I&M0 (0xAFF0,
  from the file's identity) and of the port's real data (0x802A at subslot 0x8001: its link, and
  the neighbour its own LLDP reception heard), any other index refused with the PNIO status the
  standard gives; tshark and aranha's own reader as the second readings.
  Landed as C-116 on 2026-11-23. Its test's client is the kernel's own IP stack on the far end of
  the veth pair, so ARP, IPv4 and the UDP checksum are judged by code the bench did not write.
  Trap: a veth leaves a UDP checksum to an offload that never happens, so a raw socket on the
  other end reads only its partial sum and the device (which checks it, as a device does) drops
  the datagram; the test turns transmit offload off on the client's end (`ethtool -K a0 tx off`),
  as a real card writes the whole checksum on the wire.
- **The emulated EtherCAT segment** (C-113, 2026-11-22). Review entry 27 said it plainly: an
  EtherCAT device handles frames in a chip as they pass, and an emulation on an ordinary card is a
  slave controller written in software, functional, never exact in time; its clause says what it
  covers. The ESC is its registers and 8 KB of process RAM, answering every register as stored, with behaviour only where
  the standard gives one: the read-only registers kept, the AL state machine (a transition it
  refuses flagged with code 0x0011 until acknowledged), the SII interface (a read loads 8 bytes at
  once, never busy), the distributed clock (a write to port 0's receive time latches every port's;
  the system time read live, its offset the master's; an FRMW of it sets the difference), the
  FMMUs for the logical commands. The EEPROM image is built from the bench file: the identity, one
  string (the name, given as both order number and name, since a master names a device by its
  order number), General, FMMU and SyncManager categories, the PDOs; no mailbox, so a master maps
  the process data from the EEPROM. The frame goes back on the wire it came from with the source's
  locally administered bit set, as a first device sets it: ethercrab drops a frame still carrying
  its own source. Proof: ethercrab 0.7.1 (the crate core's master stands on) finds the devices,
  reads them, addresses them, takes them to OP and exchanges process data; hand-built frames pin
  each command's data and counter; tshark reads the frame as sent and as returned.
  Its first refute round (2026-11-22) corrected what a master other than ethercrab would meet: an
  LWR counts 1 a device (2 only for an LRW's write); FMMUs map bit by bit, as the features
  register says they do, so masters that pack 1-bit terminals into shared bytes are served; the
  system time difference is sign and magnitude, as an ESC states it; the registers EtherCAT only
  reads are kept (the alias, each SyncManager's status, the receive times); the alias addresses a
  device once the master sets DL control's bit 24; a fault never raises a state; a PDO holds 255
  entries a way, the EEPROM counting them in a byte. The ESC core is pure, so its clock's values
  are pinned to the nanosecond by calling it directly.
- **Raw frames without a privilege.** The EtherCAT and PROFINET devices answer raw Ethernet
  frames, which need `CAP_NET_RAW`, and the machines here have no sudo. Checked on the Linux
  machine (2026-11-22): `unshare -Urn` (an unprivileged user namespace with its own network
  namespace) gives a process root inside it; there it creates a veth pair, brings it up and sends
  an EtherCAT frame (EtherType 88A4) from one end to an `AF_PACKET` socket on the other. So those
  tests run the device and the master inside such a namespace, on a veth pair, and the suite
  needs no privilege and no setting on the host; a real network card is the commissioning case,
  not the suite's.
- **`fisica`, as designed before its code** (2026-11-22). The bodies of a plant's scene and their
  motion, headless, at a fixed step, on Rapier (`docs/questions.md` Q160, decided 2026-11-25; its
  double-precision build since C-114's fourth round), which
  only `fisica`'s own module names. A scene is a file of its own, `veredas-cena` version 1, read by
  the bench file's `[[fisica]]` part, so that Oficina's view (review entry 31, option a) draws what
  the bench moves from the same file. Metres, kilograms, seconds; z up, x along a line; a pose is
  a centre and three angles in degrees (yaw about z, then pitch about the new y, then roll about
  the new x). Its parts, boxes all in this first slice: fixed shapes (a floor, guides, a chute's
  sides), belts (a fixed box whose top surface moves along its own x at a speed the plant side
  sets: the solver's contacts with it given that tangent velocity, its sides left still), bodies
  (cartons, parts: dynamic, a mass, a friction), movers (kinematic boxes the plant side moves, a
  pusher's blade or a lift's table, which push bodies and are not pushed) and sensors (a box or a
  ball that reports the bodies inside it, the step each entered and left: a light barrier's beam,
  a proximity switch's field). A `World` is pure and stepped by its caller, so the tests pin the
  physics without sleeping; `fisica::start` runs one on its own thread in real time, with a handle
  that reads every pose and sensor, sets belts' speeds and movers' poses, adds and removes bodies.
  Its status says, on the runner's own clock (zero the instant it began), when its last step began
  and when that step was due, so the tests judge a late step, a catch-up and a step never skipped on
  that clock; only how close the runner keeps to real time needs a quiet host (re-based
  2026-12-12). The same scene and the same inputs give the same run, bit for bit (Rapier's
  `enhanced-determinism`). Checked first with Rapier 0.36.1 (spike, 2026-11-22): a 0.3 m carton on
  a belt at 0.5 m/s reached the belt's speed within 0.05 s and broke a 1 cm beam at 2.0 m from
  x = 1.849 to x = 2.157 (its edges, to the step), and two runs agreed bit for bit; the tangent
  velocity's sign follows which collider of the pair the belt is. `reflexo`'s models (a drive, a
  sensor, a conveyor, an actuator) bind these to a bench device's points through their handles.
  Landed as C-114 the same day. What its test taught: a sensor sees a body one step after the
  first step whose poses overlap, since Rapier detects contacts before it moves the bodies (the
  clause states it; 4 ms at the default step, a real sensor's own delay is longer); a part's
  `size` is along its own axes, so a belt yawed 90° is still long in its own x.
  Its seventh refute round taught that one engine step per scene step makes a long step coarse
  (a body falling through a body, a mover through a body, a part held at a seam at 50 to 100 ms):
  the world steps its engine 4 ms at a time at most, a mover carried over those substeps, so a
  scene's step chooses how often its models and readers meet it, not how well it is solved; a
  second of scene costs least at a step that is a multiple of 4 ms (a 5 ms step is two substeps of
  2.5 ms, a 1 ms step four times the work of 4 ms). Its eighth round taught that the engine's own
  contacts give way under a stack's load (ten cartons at a gravity of 19, forty at 9.81, thirty
  trays sank through one another and the floor): the world sets Rapier's contact softness at
  120 Hz between bodies and 240 Hz against a fixed part, four times its defaults, so every stack
  measured stands, a resting body sinks some thousandths of a millimetre, and depths are alike at
  every step; Rapier stays tuned for parts of a centimetre and more, stacks of 5 mm parts sinking
  into themselves.
- **`reflexo`'s first half, as designed before its code** (2026-11-22). Ready-made models that make
  a bench device behave as the machine behind it: a model reads what a controller wrote to the
  device (its outputs) and writes what the controller reads (its inputs), and moves a `fisica`
  scene's parts. A model names a device's point as `<part>.<point>`, of the bench's Modbus servers
  and EtherNet/IP adapters (their points are named); a bool point carries 0 or 1, a number is
  converted to the point's type (an integer rounded and held to its range). The models step on
  the scene's thread, before each step and at its fixed step, so a model and the bodies it moves
  share one clock and a run repeats. Four kinds:
  - a **drive**: `run` and an optional `reverse` read, a `setpoint` read in the drive's own unit;
    its speed ramps toward the setpoint (0 when not running) at its `accel` and `decel` (units a
    second); it writes its `speed`, `running` (speed not 0) and `at_speed` (within its
    `tolerance` of a running setpoint) where the file names those points;
  - a **conveyor**: a drive whose speed moves a belt of the scene, `metres_per_unit` of surface
    speed per unit of the drive's;
  - a **sensor**: a scene sensor written to a bool point, occupied as 1 (0 when `normally_closed`),
    after its `on_delay_ms` and `off_delay_ms`;
  - an **actuator**: a cylinder; its `extend` read, a mover travelling between its `retracted` and
    `extended` poses in `stroke_ms`, its end switches written when it is at either end.
  The bench file gains `[[fisica]]` (a scene file run in real time) and `[[reflexo]]` (a scene
  part's models). The second half, ORCL function blocks, waits for controlador's interpreter;
  EtherCAT devices, whose process data has no named points, are bound by byte and bit then.
  Landed as C-115 the same day, without a `step_ms` key (models without a scene step every 4 ms:
  a key that would be refused beside `scene` waits for a consumer that needs another step). Its
  test found a ramp summed in floating point landing a step late (0.4 added 125 times is
  49.9999999999999). Its first refute round (2026-11-23) found the same drift in long ramps and in
  the actuator's stroke: a ramp is now worked out from a count of steps per stretch, an actuator's
  travel and a sensor's delay counted in whole nanoseconds, so each lands at the first step at or
  after its time. It also found a scene running before its models were hooked in while another
  scene was built: the bench builds every scene paused (`fisica::paused`), hooks the models in,
  then runs them.

## The bench file's description (C-117)
Oficina shows a bench file as a form built from the reader's own types (docs/questions.md Q31
entry 30), without linking the bench (law L5): `bench::describe()` generates the bench file's
description by core's mechanism (C-075, docs/core-plan.md "Forms: a format's description"), and
`tests/description.rs` keeps it as `schemas/veredas-bench.v1.json`, which Oficina embeds
(its C-258). `VEREDAS_FORMS_WRITE=1 cargo nextest run -p veredas-maquinar --test description`
writes the file again; a change to the types and the file go in one commit.
- **What the types carry.** `Serialize` and `JsonSchema` on the 44 types the file is read into
  (schemars writes no default for a type without `Serialize`), `schemars` from the workspace's
  exact pin, and a doc comment on every type and field: the form's text, written for the person who
  edits a bench file, from the keys of `docs/bench-schema.md`. A note for developers is a plain
  comment. A default the reader applies in code to an absent key (a wrapper's
  `unwrap_or`, the word order's `unwrap_or_default`, the adapter's `OUTPUT_HEADER` and
  `INPUT_HEADER`) is stated beside the field (`extend("default" = ...)`). A default that depends on
  another value is no constant: the field stays optional, and its text says what absence means.
  The bounds the reader checks are stated as ranges and list lengths.
- **How it is held.** Every default stated beside the types equals what a bench file without
  the key resolves to, and every `default` in a `#[schemars(...)]` attribute is one of them. Every
  bound the description shows beyond a type's own, anywhere in its kinds (a float's, a text's
  length, a list's items), is pinned: a file at the bound loads, one past it is refused with its
  reason; and every range and length written beside the types is counted against the pinned, so
  one that looks like a type's own (`range(max = 255)` beside a `u16`) is caught too. `BenchField`
  is held to `FieldSpec` key for key. Every statement beside the types is one the scans read, of
  the forms the owner states and no other: a range, a length, an inner range or length, one
  `extend("default" = ...)`, `BenchField`'s `with`; no schemars attribute off its line's start, behind
  `cfg_attr` or written over lines, no validation attribute, no schema written by hand, and every
  file of `src/` that names schemars a scanned one (C-117's rounds 2 and 3). Schemars' own copies of
  serde's words (`rename`, `skip`) and its formats are refused, and every `#[serde(...)]` is a form
  schemars reads as serde does, no `Deserialize` written by hand (round 4), so the description reads
  the reader's serde attributes alone.
- **A bench channel's fields (decided 2026-12-09).** `FieldSpec` is shared with the controller's
  file and holds three sources a bench channel always refuses (`from`, `register`, `decide`). The
  description shows `channel::BenchField`, a schema-only copy without the three
  (`#[schemars(with = "Vec<BenchField>")]` on `CyclicMessage.fields`). The test holds the copy to
  `FieldSpec`: the same schema once the three keys and the types only `decide` uses are taken out,
  texts aside. A key added to `FieldSpec` is refused there until `BenchField` takes it or the test
  names it refused. Long-term: the form offers only what a bench channel takes, and the controller's
  file keeps its whole table for the day it is described. Leaving the three in would offer three
  sources the reader always refuses. Skipping them on `FieldSpec` would drop them from the
  controller's description too.
- **A segment's devices (decided 2026-12-09).** `devices` was read with a default and then refused
  empty; it is now required, with a count of at least one. Long-term: the form says what the
  reader takes, and does not offer an empty default the reader always refuses. A file without the
  key is refused by the reader as missing (serde's message), as every required key is, and
  `docs/bench-schema.md` states it required.
- **A draw's places.** A ramp's, a value's and a field's `decimals` are refused past 15, and the
  description says so. A draw's (`randomize.decimals`) are taken from 0 to 255 and drawn with at
  most 15 (core's `uniform`). The description shows what the reader takes, and the text says the
  rest. Refusing past 15 there too would change C-026, so it is not done here.
- **What is stated, and what is listed.** A bound the reader checks on one field, and core's kinds
  carry, is stated: a range, a list's count, and a text's least or most length where the reader
  checks emptiness or a count of characters itself (a name, a bind, an interface; a product name,
  an order id) (C-117's rounds 1 and 2). A length that only follows from a form the reader checks
  (a station name, a port's name, an alias, a revision, a dotted quad) is the form's, and the form
  is listed below; so is a text that is blank but not empty, and a number's finiteness.
- **What the description cannot say.** Oficina's form points here, and the reader's refusal
  judges, with the place named (`docs/bench-schema.md`, the closing paragraph):
  - Names: a part's name, a value's, a point's, a tag's id, a device's, a model's and a field's are not
    whitespace alone (empty is their least length, shown), not padded where the reader says so,
    a part's name without a dot or a control character; a part's name is no other part's of any
    kind, and a point's, a device's, a model's and a tag's are unique where they live. A bind, a
    host, an interface and a user's name are not whitespace alone either.
  - Numbers: finite wherever the reader says so (a value's and a draw's range, a ramp, a model's
    rates, ratio and tolerance, a pose's coordinates and angles, a field's range).
  - Emitters: the `file` pattern and its rendered name (Windows-safe); `ts_format` and `now` are
    chrono formats; a value's `low` is not above its `high`, both finite.
  - OPC UA: a tag's `value` parses as its `type`. A ramp and a draw exclude each other, finite;
    a ramp's `low` is below its `high`, a draw's not above. An int ramp is whole and takes no
    `decimals`, and a float ramp needs them. A ramp's step is over 0 and at most its width, and
    the start value lies in its range. Reactions name tags.
  - Modbus: points fit their table's type and size and do not overlap; `words` only on a
    two-register type.
  - EtherNet/IP: `bind` is a dotted IPv4 address; `revision` is `major.minor`, `product_name`
    ASCII (its length shown); `rpi_min_us` is not above `rpi_max_us`; connections and points name
    assemblies; a bool point names a `bit` and no other takes one; no overlap.
  - PROFINET: station names by the standard's rule, `port-xyz` names, `alias` a port and a station;
    an IP suite a host can hold; `lldp_interval_ms` 1 to 9 refused; `vendor`, `order_id` and
    `serial_number` visible ASCII (their lengths shown).
  - EtherCAT: at most 1024 bytes a way, summed over the entries; `product_name` ASCII (its length
    shown).
  - Reflexo: conveyors, actuators and sensors need a `scene`; points are `<part>.<point>` of a
    Modbus server or an EtherNet/IP adapter, of the right kind; one writer per point and one mover
    per belt or mover; a drive's rates over 0, a conveyor's `metres_per_unit` not 0.
  - Channels: a field has exactly one source; `range` finite with `low` not above `high`; a
    `template` parses; every name the catalog's message needs is written.
  - References: to other files (`out_dir`, `fisica[].scene`, a channel's `channel`, `catalog` and
    `controller`), and to other entries (`reflexo[].scene` names a `[[fisica]]` part; belts, movers
    and sensors are named in its scene; `messages[].message` names a catalog message).
- **Limits** are core's (C-075): a description's keys are in key order, not the file's; a float
  takes an integer; a rule across fields, a unique name and a reference are the reader's alone.
  `veredas-cena` and the controller's file are not described here.

## The bench's status for a program (C-119)
Oficina starts the bench beside a session and shows its parts (the orchestrator's order of
2026-12-10, 13:52). It needs to know when the bench is up, where each part serves, and how each
part stands, in a form a program reads rather than the lines a person reads. It links nothing of
the bench's (L5): it reads what the executable prints.

With `--ready json` (before or after the bench file), standard output holds status lines and
nothing else. Each line is one JSON object, its keys in this order, ending at one line break:
- The **first** line comes once every part has started, so each address it names already answers:
  every server bound, every listening channel listening, every scene running.
- Then **one line a second** while the bench runs.
- The **last** line comes once every part has stopped, its `state` `"stopped"`.

For the worked example of `docs/bench-schema.md`, run from `/srv/plant` (the bench file
`/srv/plant/bench.toml`), with the OPC UA server given port 49152 and the unit connected to the
machine, a line while it runs is:

```json
{"format":"veredas-bench-status","version":1,"state":"running","parts":[{"kind":"emitter","name":"scanner","state":"running","file":"/srv/plant/logs/20261210_scanner1.log","error":null},{"kind":"opc","name":"plc","state":"running","endpoint":"opc.tcp://127.0.0.1:49152/","error":null},{"kind":"channel","name":"machine","state":"connected","role":"listen","address":"127.0.0.1:5020","peers":1,"error":null},{"kind":"channel","name":"unit","state":"connected","role":"connect","address":"127.0.0.1:5020","peers":1,"error":null}]}
```

- `format` is always `"veredas-bench-status"` and `version` is `1`. A reader refuses a format or a
  version it does not know, and any later change to the line changes `version`.
- `state` is `"running"` on every line but the last, which says `"stopped"`.
- `parts` lists every part, in the order the person's lines give them: the emitters, the OPC UA
  servers, the Modbus servers, the EtherNet/IP adapters, the PROFINET devices, the EtherCAT
  segments, the scenes (`fisica`), the model sets (`reflexo`), then the channels. Within a kind
  the parts are in the file's order. Each part has its `kind` (one of those nine words, as the
  file names its table), its `name`, its `state`, the keys of its kind, and last its `error`, the
  part's last error or `null`, on every kind:
  - `emitter`: `file`, the absolute path of the file it writes now (the emitters' folder as the
    bench resolved it against the bench file's folder, made absolute against the bench's working
    folder, joined with the file's name), `null` before its first and while it is `"failed"` (it
    writes no line then). A path that is no UTF-8 is written with its invalid bytes replaced
    (U+FFFD), and then names no file on disk.
  - `opc`: `endpoint`, the endpoint URL with the port it bound, an IPv6 address in brackets.
  - `modbus`: `address`, the address and port it bound.
  - `ethernetip`: `address`, the address and encapsulation port it bound (TCP and UDP), and
    `io_address`, its Class 1 address and port (UDP).
  - `profinet`: `interface`, `station` (its name of station now, `""` while it has none) and
    `mac`, its MAC address as `aa:bb:cc:dd:ee:ff`.
  - `ethercat`: `interface`.
  - `fisica` and `reflexo`: no address.
  - `channel`: `role`, `"listen"` or `"connect"`; `address`, the address and port it listens on
    (the port the system chose when the file says `0`) or the host and port it dials; `peers`,
    how many are connected.
- A part's `state` is `"stopped"` on the last line. While the bench runs it is one of
  `"running"`, `"failed"` (the part not doing its work, its `error` saying why), or for a channel
  its link's: `"listening"` (listening, no peer), `"connecting"` (dialling, no peer yet),
  `"connected"` (a peer or more) or `"retrying"` (a dial failed, another comes). What the bench
  notices after the start, kind by kind, in version 1:
  - `emitter`: a write that fails (its folder gone or not writable, a disk full, no free file name)
    makes it `"failed"`, its `error` the write's and its `file` `null`; it tries again at its next
    line and is `"running"` again, `error` `null` and `file` the new one, once a write succeeds.
  - `reflexo`: a point a model could not write sets `error`, kept once set; its models step on,
    so it stays `"running"`.
  - `channel`: its link's state and its last error or its link's: a refused dial is `"retrying"`
    with the refusal. A channel that cannot listen stops the start, so no line names one
    `"failed"`.
  - `opc`, `modbus`, `ethernetip`: nothing watches their sockets once they serve (an accept that
    fails is passed over, the server task is not watched): they stay `"running"`, `error` `null`.
  - `profinet`, `ethercat`: a receive that fails on the raw link is taken as no frame: they stay
    `"running"`, `error` `null`.
  - `fisica`: nothing reports from a running scene: `"running"`, `error` `null`.
  Watching what is unwatched here is a capability of its own, with its fixture, and a later
  version of the line.
- An address is written as Rust writes a socket address: an IPv6 address in brackets.
- A name, a path or an error that holds a quote, a backslash, a control character (DEL and the
  C1 controls among them) or Unicode's line or paragraph separator is escaped, so the line stays
  one however a reader splits it; other letters are written as they are.
- A program reads up to the line break: a long line may arrive in more than one read.

How it ends:
- The bench stops as without the flag (C-033): its standard input closes or says `stop`, or a
  SIGTERM or SIGINT comes (Unix). The last line is written, then the process exits 0. A program
  that started the bench and goes away closes its end of the bench's standard input, and the
  bench stops.
- A reader gone (its end of standard output closed) makes the next line's write fail: the bench
  stops every part, says `standard output: <reason>: the bench stops` on standard error, and exits
  74 (sysexits' I/O error). So does the last line: a reader gone before it is written gives 74
  however the bench was asked to stop. A program that goes away closes its ends of both pipes, so
  the bench stops and exits 74.
- A reader that stays but does not read holds nothing: a line a second that finds the writer 1024
  lines behind is dropped (C-033's rule for the person's lines); the first and the last are
  queued whatever the lag, and the end waits for them two seconds at most. Those two seconds may
  run out in the middle of a line a reader left unread, so a reader drops a last piece that has no
  line break: it is no line.
- A bench that does not start writes nothing on standard output: its reason goes to standard
  error, exit 2, as without the flag.

The arguments: `veredas-maquinar <bench.toml> [--check | --ready json] [--frames <host:port>] | --version`
(`--frames`: C-120). `--ready`
takes the word `json` and nothing else. Without its word, with another word, twice, or beside
`--check`, it is a usage error: exit 1, the reason and the usage line on standard error, nothing on
standard output. `--ready=json` is an unknown option, as any argument that starts with a dash but
`-` alone. `--version` wins over every other argument (C-033): with it the executable prints its
version line alone, exit 0, whatever else is given. Without the flag, the lines a person reads are
unchanged (C-033).

Amended in place on 2026-12-10, before any reader (Oficina built nothing against it): `error` on
every kind, `"failed"` a state any part may take with what each kind can reach stated, the
emitter's path absolute. The line stays version 1, a version being owed to readers and none
existing yet.

What it takes from supervisão's ready line (C-057, `docs/supervisao-plan.md`, "The ready line for
a program"): the format and version in the object, a reader refusing what it does not know, keys
in a fixed order, the escapes that keep a line one, the line written whole with its one line
break, a reader gone answered by 74, every reason written to standard error through a write whose
own failure is dropped, so each exit status holds with standard error's reader gone too. What
differs, and why:
- Many lines, not one: a channel connects and loses its peer, an emitter meets an error, so the
  status goes on changing after the start. The first line plays the ready line's part.
- A usage error exits 1, the bench's code since C-033, not 64; and any argument that starts with
  a dash is an option (C-033), where supervisão takes two.
- Without the flag, a reader gone is ignored, as C-033 states for the person's lines; the 74 is
  the program's mode alone.
- The status a second is dropped when the reader falls behind: the bench runs a plant, and a
  reader never holds it.

Built in the bench: `status::line(state, parts)`, the line from the parts (pure, so the example
above is the line it writes for the example's values); `Bench::status_parts`, every part as the
line names it; and `main.rs`'s mode. A listening channel's address is the one its link said first
(`listening on <address>`, core's words). A peer that connects before the bench has read them
leaves the address the file gave; with port `0` no peer can, the port being unknown until the
bench says it.

## The bench's frames for a program (C-120)
Oficina's traffic monitor shows the frames a bench exchanges, each with its bytes, its direction
and its decoded fields (the orchestrator's order of 2026-12-10, 13:52, item 2; `docs/oficina-plan.md`,
"The bench's surfaces"). It reads what the executable sends, linking nothing of the bench's (L5).

**Over what: a connection the program offers.** `--frames <host:port>` (beside `--ready json` or
without it) makes the bench dial that address over TCP once its file is read, before any part
starts, and write the frames there as JSON lines, one frame a line, each ending at one line break.
The program listens on an address it chose (a loopback one, in practice), so the bench reports no
address of its own and C-119's status line is untouched. Kept apart from standard output, a flood
of frames never delays or drops a status line, and a status line never waits behind a frame.
- **Who listens there, and who dialled.** Both ends are told apart by the starter, not by the bench.
  - The bench sends every frame, in clear, to whatever listens at the address the command names,
    and cannot tell the program that started it from another process listening there. The
    starter binds its port before it starts the bench, so no other process is dialled in its
    place. The bench takes any address, a loopback one or another machine's (a bench on a lab
    machine watched from a desk), as it binds its parts' ports where its file says.
  - The starter cannot tell the bench from another process of the machine that connects to its
    port first. The bench's first line on the connection, before any frame, says so: it carries a
    token the starter gave the bench outside the command line, in the environment variable
    `VEREDAS_BENCH_FRAMES_TOKEN`, which another user does not see as arguments are seen. The
    starter takes the connection whose first line holds its token and closes the others.
  - The token tells a starter its own bench from another process, and nothing else: it is no
    secret of the plant's, the bench writes it on that first line alone (never on standard output
    or standard error), and the frames stay a simulator's traffic, sent in clear, what its parts
    exchange with their clients, never anything of the bench's own.
- A dial that fails, or that no one answers within 5 s, stops the start: nothing starts, nothing
  goes to standard output, the reason goes to standard error (`frames <host:port>: <reason>`), exit
  2, as for a part that cannot start.
- The connection lost while the bench runs: the bench says `frames: <reason>: no more frames`
  once on standard error and runs on without frames; its exit status is not changed by it. The
  bench learns of it when a write fails, so a program that closes its end while no frame comes is
  told of by nothing, and the first write after a close may still go through: the line comes with
  a later frame, or never.
- At the stop, once every part has stopped, the frames still waiting are written for two seconds
  at most, then the closing line, then the bench closes its end: the program reads the end of the
  stream. So it ends whatever stops the bench: stdin, `stop`, a signal, the status line's reader
  gone (C-119's 74), and a part that cannot start after the dial (exit 2, the parts started before
  it stopped). A stream that ends without its closing line was cut (the connection lost, or the
  two seconds past), and its last piece may then be part of a line: a reader passes over a last
  piece that has no line break.
- The bench reads nothing from the connection.

**The bound: frames dropped and counted, never the bench held.** Between the parts and the
connection, a queue holds 4096 frames. A frame offered when the queue is full is dropped; a part
never waits for the queue or the connection. Every frame the bench offers takes the next number,
`seq` from 1, whether it is written or dropped, and each line says in `dropped` how many frames
were dropped since the line before it: a reader sees each gap and counts it. A reader stuck while
frames came leaves the queue full, and every frame offered meanwhile is dropped: a later frame's
line counts them, and the closing line counts those after the last frame's line.

**Which protocols, in order.**
1. **Modbus/TCP first**, both directions. The bench reads every request and writes every answer
   itself, so each frame's bytes are exactly what went over the wire.
2. **Channels next**, both directions, through core's wire tap (C-076, on main at c3997325): a
   frame the bench receives comes with its bytes as they arrived, and one it sends with the bytes
   core's link wrote, the sequence number it stamps per peer included. Their lines are stated
   below, "A channel's frames".
3. Then EtherNet/IP, the PROFINET device and the EtherCAT segment, each when it is asked for.
4. Not OPC UA: its frames are its stack's secure-channel exchanges, and what a client reads of it
   is values, which portal's pages show.

A new kind comes without a change of `version`: a reader passes over a line whose `kind` it does
not know. A change to what a kind's line says changes `version`.

**The lines.** Each line is one JSON object, its keys in this order. The connection opens with a
line of its own, then a line a frame, and closes with a line of its own. A Modbus client reading
two holding registers from 10 at unit 1, and the bench's answer, on a connection opened with the
token `e1d4c0a7`, the bench then stopped:

```json
{"format":"veredas-bench-frames","version":1,"line":"opening","token":"e1d4c0a7"}
{"format":"veredas-bench-frame","version":1,"seq":1,"answers":null,"dropped":0,"at":"2026-12-10T14:42:01.123456Z","part":"drive","kind":"modbus","direction":"in","peer":"127.0.0.1:50123","bytes":"0001000000060103000a0002","fields":{"transaction":1,"protocol":0,"unit":1,"function":3,"address":10,"quantity":2}}
{"format":"veredas-bench-frame","version":1,"seq":2,"answers":1,"dropped":0,"at":"2026-12-10T14:42:01.123610Z","part":"drive","kind":"modbus","direction":"out","peer":"127.0.0.1:50123","bytes":"000100000007010304002a0000","fields":{"transaction":1,"protocol":0,"unit":1,"function":3,"values":[42,0]}}
{"format":"veredas-bench-frames","version":1,"line":"closing","offered":2,"dropped":0}
```

The stream's own lines, `format` always `"veredas-bench-frames"`, `version` `1`, and `line`
saying which:
- `"opening"`, written once the dial succeeds and before any frame: `token`, the value of
  `VEREDAS_BENCH_FRAMES_TOKEN` as the bench's environment holds it (an empty one `""`, one that is
  no UTF-8 read with its invalid bytes replaced), or `null` without the variable.
- `"closing"`, written at the stop after the last frame's line: `offered`, how many frames the
  bench offered in all (the last `seq`), and `dropped`, how many of them were dropped after the
  last frame's line.

A frame's line:
- `format` is always `"veredas-bench-frame"` and `version` is `1`; a reader refuses a version it
  does not know.
- `seq` and `dropped`, as above.
- `answers`: the `seq` of the frame the bench read and wrote this one in answer to, or `null`.
  Every frame the bench received is `null`, and so is one it sent unasked. A Modbus answer names
  its request; a request the server leaves unanswered (a protocol identifier that is not 0, a
  silence, a connection gone first) is named by no answer. A request the queue dropped is still
  named by its answer, so a reader can say the answer's request was dropped. A kind that pairs no
  frames writes `null` on every line; each kind says how it pairs when it comes.
- `at`: the bench's wall clock (the system's, in UTC, to the microsecond), read when the part read
  the frame whole (`in`) or wrote it (`out`). Order is `seq`'s: the frames in the order the bench
  offered them, every part together, which within one connection is the order on the wire. `at`
  across parts compares clock reads taken on different threads at different points, a moment
  apart from the wire; a clock set back moves them all. C-119's status line carries no time, and
  portal stamps what it reads with its own clock: `at` is not that time.
- `part`: the part's name; `kind`: its kind, as the bench file names its table.
- `direction`: `"in"`, a frame the bench received, or `"out"`, one it sent.
- `peer`: the other end's address and port.
- `bytes`: the frame as it went over the wire, in lowercase hexadecimal, two digits a byte.
- `fields`: what the frame says, by the kind's rules below, or `null` when it cannot be read.

**A Modbus frame's `fields`.** Every frame: `transaction`, `protocol`, `unit` and `function` (the
function code as sent, its high bit set in an exception). Then, by function:
- A request (`in`): `address` and `quantity` for 1 to 4 (the reads); `address` and `value`, the
  word as sent, for 5 and 6 (`65280` sets a coil, `0` clears it); `address`, `quantity` and
  `values` for 15 (each bit, `0` or `1`, as many as `quantity`) and 16 (each word), the byte
  count not read (a frame too short for its quantity has the four keys alone); `address`,
  `and_mask` and `or_mask` for 22; `read_address`, `read_quantity`, `write_address`,
  `write_quantity` and `values` for 23. A function the bench does not answer, or a request too
  short for its function, has the four keys alone.
- An answer (`out`): `values` for 1 and 2 (every bit of the bytes sent, eight a byte, as the
  answer carries them) and for 3, 4 and 23 (each word); the request's `address` and `value` for 5
  and 6, `address` and `quantity` for 15 and 16, `address`, `and_mask` and `or_mask` for 22; an
  exception's `exception`, its code.
- A request whose protocol identifier is not 0 is offered as read, its fields as they are; the
  server drops it unanswered (C-110). A header whose length no frame has is offered with the seven
  bytes read and `fields` `null`; the server then closes the connection.

**A channel's frames** (the second kind, through core's wire tap, C-076). With `--frames`, every
`[[channel]]` part starts its link with the tap on and drains it at every turn of its loop, which
waits for an event a tick at most (20 ms): each record becomes a frame line, in the order the link
completed them.
- `direction`: `"in"` for a frame the link read whole and decoded (a keep-alive and a frame skipped
  as a duplicate among them), `"out"` for one whose last byte the socket took, and for one the
  link dropped before the socket took all of it.
- `at`: core's stamp, the moment the link completed the write or the read, on the bench's wall
  clock (UTC, to the microsecond): not the moment the bench drained it.
- `peer`: what the link names the other end by. For a listening channel, the address and port it
  accepted the peer from; for a dialling one, the host and port it dials as the file gives them,
  which may be a name (`plant.local:5020`), not an address.
- `bytes`: what went over the wire: the whole frame, but for a frame the link dropped part-way,
  whose bytes are the ones it wrote before (none when it wrote none).
- `answers`: on a frame the bench sent because its controller (C-031, its rules C-030's file)
  answered a message it read, the `seq` of the received frame that carried that message; `null`
  on every other channel frame (a received one, a keep-alive, a message the bench sends on its own
  or on a schedule, one the link sends). The bench knows the pairing because it chose to answer:
  it keeps, for each peer, the order of the frames it handed the link, each marked with the frame
  it answers, and the link writes a peer's frames in that order (C-076); a frame the catalog or
  the framing refuses is never handed. An answer to everyone (no peer named) is marked for every
  peer the bench knew when it sent it; a peer that connected meanwhile gets it with `answers`
  `null`. A received frame's number is kept for its answer by peer and bytes, the latest 4096: two
  frames of the same bytes from one peer are named by the later one's.
- `fields`, in this order:
  - `keepalive`: `true` for a frame that carries no message.
  - `by_link`: on a sent frame, `true` for a keep-alive the link sent by itself (the connect
    keep-alive, an idle probe), `false` for one the bench sent; absent on a received frame.
  - `messages`: each message the frame carries, in its order, as the catalog reads it: `id` (the
    id it rides with, or `null` in a layout without ids), `message` (the catalog's name, or
    `null`), `values` (its fields by name, in name order, each the text the catalog's reading
    rules give it, `null` when the message is not read) and `refused` (why the message is not
    read, `null` when it is). `values` is what the catalog reads from the bytes, not a second
    reading: a field the bytes cut short is no value, and the whole message is then refused. The
    reasons are the bench's words, core's catalog saying only whether it reads a body: `no message
    with id <n>` (the catalog has none), `body of <n> bytes, <name> wants <m>` (a message of fixed
    length), `the body does not satisfy <name>'s rules` (any other refusal), `no id in the frame`
    (a segment whose id the framing does not carry).
  - `unsent`: on a frame the link dropped part-way, how many of its bytes never went; absent
    otherwise. A frame dropped with none of its bytes written is a line with `bytes` `""` and
    `unsent` its whole length: a reader sees it was never sent, and its `messages` say what it
    would have said.
- Its drops are counted with the queue's: core's tap keeps 16384 records unpolled at most, and
  counts the rest (`wire_dropped`). At each drain the bench offers the frames the drain brought,
  then that count's growth as that many frames dropped: the tap drops the newest past its bound,
  so the lost ones came after the ones kept, and their numbers come after the drain's frames. Each
  takes its `seq` and is counted in the next line's `dropped` and in the closing line, so "n frames
  dropped" covers both places a channel frame can be lost.
- At the stop, the link is finished rather than stopped: what the tap still holds comes back,
  frames still queued for a peer as dropped ones, and is offered before the closing line.

**The arguments.** `veredas-maquinar <bench.toml> [--check | --ready json] [--frames <host:port>] |
--version`. `--frames` without its address, twice, or beside `--check` is a usage error, exit 1;
its address is read when the bench dials it. Without it, nothing changes.

## Decided in the briefing of November 2026, not built
The architect's decisions of 13 to 16 November 2026 that touch the bench
(`docs/controlador-plan.md`, `docs/oficina-plan.md`); status P-020.
- **Bench devices for all four fieldbuses**, in Rust, inside maquinar: a PROFINET device, an
  emulated EtherCAT device answering on a raw network card (built: C-113), an EtherNet/IP adapter
  (built: C-111),
  a Modbus server (built: C-110).
- **Two extensions inside maquinar**, called by their bare names as `acerto` is in its host:
  `fisica` (the bodies, their motion, which sensor an object reached) and `reflexo` (what makes
  simulated devices behave: ready-made models for drive, sensor, conveyor and actuator, and beyond
  them ORCL function blocks run by the same interpreter as controlador). Both compute headless, at
  a fixed step; Oficina's 3D view only draws the positions it is sent.
- **Two new dependencies**, allowed by the architect: the interpreter and a physics engine.
- **The codecs it shares with aranha move into core** with the fieldbus masters (Q5, revisited).
- **Q12 stands:** the bench has no interface of its own. Its surfaces are Oficina's.
- Ruled on 2026-11-25 under Q31 (`docs/questions.md` holds the questions and the answers word for
  word):
  - Entry 26, "(a)+(b) Modbus proves, real device": Modbus TCP is the bus on which the runtime is
    first proven; PROFINET stays the first fieldbus written, and from its first clause the PROFINET
    work has a real device in the loop and a real controller's captured traffic as fixtures. For
    the bench: the PROFINET device's AR and cyclic data are proven against those captures as well
    as against core's controller, so the captures are a need (the architect's hardware).
  - Entry 27, "(a) A partial emulator, said so" and "(b) Real terminals in the loop"; EtherNet/IP is
    not moved to a later release. C-113 already says what it covers and no more ("functional,
    never exact in time", the list of what it leaves out); real terminals are the commissioning
    proof of core's master, beside the emulator, not instead of it.
  - Entry 31, "(a) View-only 3D first" and "(b) Ready-made behaviours only": Oficina's view draws a
    scene from the scene file and plays back the positions the bench sends; `reflexo` stays its
    ready-made models (C-115) until controlador's interpreter exists.
  - Entry 36, "(a) Interfaces declared isolated" and "(c) Bench identity refused"; not "(b) A scan
    refuses a live network". Two capabilities of the bench, proposed below, the second agreed with
    controlador through the orchestrator.
- Open under Q31: entry 25 (the two extensions can only be modules here, since laws L1 and L2
  refuse them as crates).

## The fault catalogue's plant side (Q237), noted, not built
The architect ruled on 2026-11-26 (`docs/questions.md` Q237, controlador's): each robustness rule
is proven by a test that shows the controller keeping it under the fault it guards against, the
bench playing the plant on virtual time, by "(b) A fault catalogue (a named fault the bench injects
for every rule ...), a long soak of weeks of virtual time with random faults before each release,
and a few power cuts on real boards". The bench is the catalogue's player for the plant's and the
wire's side: a device lost mid-exchange, a device that returns, a peer that lies about time, each
by configuration as every part here is (the knobs the Modbus server, the adapter, the PROFINET
device and the EtherCAT segment already have are the start: delay, silence, drop, a mute, a fault,
a restart). The target's own faults (a power cut at an instruction, a drive failing a write,
memory full) are controlador's harness. Nothing is built for it now: when controlador writes the
catalogue it asks, through the orchestrator, for each plant-side fault's form, and each becomes a
clause of this block then.

## Entry 36: proposed, not built
A bench device on a real network can pass for a real one: a laptop plugged into a plant answers
with a real device's station name and a controller takes it, its "guard closed" then coming from a
model. The architect chose two answers (2026-11-25); both are proposals here, their clause numbers
the next free in the bench's block.
- **Proposed C-117, interfaces declared isolated.** A bench file states the network interfaces it
  may use: a top-level `isolated` list of interface names, each a statement by whoever writes the
  file that the interface is on a network of its own (a veth pair, a cable to the device under
  test, a switch with nothing else on it). The reader refuses by place a PROFINET device or an
  EtherCAT segment whose `interface` the list lacks, and `Bench::start` refuses an IP part (OPC UA,
  Modbus, EtherNet/IP) whose `bind` is neither a loopback address nor an address one of the listed
  interfaces holds, before anything opens. The bench checks the statement's form, not its truth:
  probing the network was entry 36's option (b), not chosen. A file version 1 took with a raw part
  or another bind would now be refused, so the key comes with `veredas-bench` version 2: a version 1
  file still loads with loopback parts alone, and a raw part or another bind in it is refused by
  place, saying version 2 declares its interface. The worked example and every reference example
  move to version 2.
- **Proposed C-118, a bench identity a controller refuses outside simulation.** Every bench device
  says it is the bench, in the field its bus has for a vendor's text, read before any data is
  exchanged, and the bench file cannot turn it off: PROFINET's DCP type of station (the
  DeviceVendorValue an Identify returns) and I&M0's order id; EtherNet/IP's Identity object's
  product name (ListIdentity and attribute 7); EtherCAT's device name and order number in the SII;
  Modbus TCP's Read Device Identification (function 43/14, the VendorName object), which the
  server would answer for the first time. The proposal is a fixed prefix, `veredas-bench:`, before
  the text the file gives (cut to what the field holds); controlador, outside simulation, refuses a
  device whose field carries it. The form (the prefix, the fields, whether the vendor and device
  ids carry a mark too) is agreed with controlador before the code, through the orchestrator.

## Traps
Recorded as the port meets them.

- **A Linux-only `cfg` used everywhere breaks Windows unseen** (2026-11-24, found by Oficina's
  Windows run): the PROFINET device's neighbour deadline used `Instant` on every target while its
  import sat under `#[cfg(target_os = "linux")]`, from 8d445e9 to the fix; nothing on the Linux
  machine builds for Windows. The raw-interface parts (PROFINET, EtherCAT) exist on every target as
  configuration, validation, bench-file parts and handles, and `start` refuses off Linux
  (`Unsupported`); what is Linux-only is their link and their loop. Before a push that touches a
  `cfg`, the crate is checked for Windows from here (the target in the home folder,
  `rustup target add x86_64-pc-windows-msvc`): `cargo clippy -p veredas-maquinar --all-targets
  --target x86_64-pc-windows-msvc`, clean, no C dependency stopping it.

- **Check the disk before the first build.** Core's OPC phase filled C: twice (`docs/core-plan.md`,
  "Traps"); each OPC test binary carries a PDB of about 200 MB, and this crate adds a server
  and a client per test file. 52 GB were free when this plan was written, the target at 6 GB;
  42 GB after phase 3, the target at 12.6 GB (the debug PDBs), without a clean.
- **The OPC namespace must not be the application URI** (inherited from Veredas 1's `opcsim`
  and core's demo): the diagnostics node manager registers first and takes a colliding index,
  and every read then answers `BadNodeIdUnknown` with the nodes plainly present.
- **Bind first, advertise the bound port**: with port 0 the server's advertised endpoint must
  carry the port the OS gave, or a client's endpoint match finds nothing.
- **The stack takes any scalar into any tag.** async-opcua's write validation refuses arrays and
  byte strings only; an Int32 lands in a float tag and `get` returns it. A write callback is
  called *instead of* the write, under the address-space lock, so it cannot store a good value
  itself: the bench answers `BadTypeMismatch` in the callback and hands a right value to a task
  on the server's runtime, which lands it the moment the lock is free (C-026, rounds 2 and 3).
- **A due time taken from the tick's clock drifts by a tick.** `Instant::now()` after a tick is
  a little past it, so the next due time is just past a boundary and waits one more tick; every
  interval stretched by 20 ms. Schedule from the last due instant and skip what a stall missed
  (C-026, round 4). The tick itself lands at the host's timer quantum, which the bench holds at a
  millisecond while any of its parts runs (`timer::FineTimer`: on Windows the process opts out
  of power throttling's timer coarsening, then `timeBeginPeriod(1)`, paired with its release;
  `docs/questions.md` Q13, decided 2026-11-09): 20 ms on both platforms, where Windows ticked
  about every 31 ms before. The request alone still ticked every 30 ms on Windows 11, which
  ignores it from a process without a foreground window; the opt-out is what makes it count.
- **A rate is judged on the server's own clock; only the tick's length needs a quiet host.** With
  the timer held fine, the 20 ms tag still drew 65 times in 2 s under the whole suite's sixteen
  parallel processes (a 31 ms tick, the scheduler's doing, not the timer's), and 95 alone; a count
  over the test's own clock judged the host, and failed by it (69 against a floor of 70 at
  df836638). The server's status says its ticks, its clock at its last tick, and the draws and
  steps a stall skipped, so the rate tests hold the schedule on its own clock: every due slot
  drawn, stepped or skipped once, on every read through a second (C-026, re-based 2026-12-10, its
  refute round on the re-base). Only how long a tick is measures the host:
  `the_tick_is_20_ms_on_a_quiet_host` holds its mean on the server's clock between 19 and 25 ms,
  in the runner's `timed` group.
- **Which of the bench's tests go behind the machine's lock** (the architect's rule as the
  orchestrator relayed it, 2026-11-22: the lock is for a test that measures time or drives a
  browser). Behind `flock /tmp/veredas-suite.lock`, built first: a test that measures the host's
  clock, a rate, a tick or an upper bound on how soon something happens. Free: a test that reads a
  file, checks a refusal, or talks over a socket with a deadline that only bounds a wait, and a
  test whose only time check is a lower bound (a delay can only grow under load; not so against a
  runner that takes its late steps at once, whose own steps are then the measure). The lock keeps
  grouped tests apart from each other, not from other sessions' builds and critics, so a rate is
  judged on the code's own clock where the code can report it (the orchestrator's order of
  2026-12-10, 18:24: the OPC UA server's draws, steps and stalls counted against its own ticks and
  clock, C-026), the wall clock kept as a bound from below; only what needs a quiet host (the
  tick's own length) stays timed. The timed ones, as a filter a run (a critic's mutant run too)
  leaves out to go free:
  `test(the_tick_is_20_ms_on_a_quiet_host)
  | test(a_reaction_answers_a_write_with_a_timed_sequence) | test(a_stop_is_prompt_whatever_the_interval)
  | test(the_machine_announces_awaits_the_answer_and_reports_the_outcome_tick_by_tick)
  | test(a_destination_s_state_forces_the_outcome_and_the_bench_s_knobs_set_it)
  | test(faults_mark_their_share_of_items_and_the_rate_is_the_interval_s_whatever_the_tick)
  | test(the_machine_and_the_unit_converse_over_a_real_socket_and_the_knobs_turn_live)
  | binary(pressure) | test(the_knobs_delay_silence_and_drop_every_connection)
  | test(a_connection_s_first_frame_comes_at_once_whatever_the_others_wait_for)
  | test(a_silent_connection_closes_promptly_on_a_quiet_host) | test(class_1_production_keeps_its_rpi_on_a_quiet_host)
  | test(the_runner_keeps_real_time_on_a_quiet_host)
  | test(an_identify_is_answered_within_its_response_delay)
  | test(lldp_names_the_station_and_the_port_and_says_when_it_leaves)
  | test(round_1::the_delay_follows_the_factor) | test(round_1::lldp_comes_on_its_interval) | test(round_2::the_first_frame_comes_at_once_at_a_long_rpi) | binary(reflexo)
  | test(round_4::an_answer_to_a_client_that_closed_during_its_delay_is_counted_as_none)
  | test(round_4::the_same_client_closing_with_a_reset_counts_none_either)
  | test(round_5::a_client_that_closes_or_resets_during_the_delay_is_gone_at_once_whatever_it_pipelined)
  | test(round_3::a_restart_closes_a_session_whose_answers_wait_unread)
  | test(round_2::a_neighbour_silent_past_its_ttl_ages_out)
  | test(round_3::the_executable_prints_the_status_lines_once_a_second)
  | test(round_6::two_connections_wait_out_their_delays_together)
  | test(round_6::a_close_behind_many_pipelined_requests_is_seen_at_once)
  | test(round_3::no_dcp_frame_is_handed_to_the_interface_after_the_mute_returns)
  | test(round_3::the_same_neighbour_heard_again_is_kept_to_its_last_frame_s_ttl)
  | test(round_7::the_read_ahead_stops_at_64_kib_and_a_request_past_it_is_judged_when_it_is_read)
  | test(round_7::a_connection_past_the_limit_is_closed_within_300_ms)
  | test(round_4::an_identify_read_before_a_mute_is_not_taken_after_it)
  | test(round_4::a_shorter_ttl_heard_again_is_the_one_kept)
  | test(round_4::the_last_heard_neighbour_ages_at_its_own_ttl)
  | test(round_5::a_stdout_nobody_reads_holds_neither_a_stop_nor_the_end)
  | test(round_8::a_request_finished_while_silent_across_a_stretch_s_start_is_withheld)
  | test(round_8::a_frame_beginning_at_65536_is_past_the_read_ahead)
  | test(round_8::a_frame_beginning_at_65535_is_within_the_read_ahead)
  | test(round_8::the_cap_counts_what_an_earlier_delay_read_ahead)
  | test(round_5::lldp_goes_on_while_the_dcp_is_muted)
  | test(round_6::a_stop_after_the_writer_is_far_behind_ends_the_run)
  | test(round_6::a_sigterm_after_the_writer_is_far_behind_ends_the_run)
  | test(round_6::a_bench_whose_start_s_lines_pass_the_pipe_still_stops)
  | test(round_6::a_status_line_the_writer_is_far_behind_on_is_dropped)
  | (binary(modbus_server) & test(round_9::))
  | (binary(bench_file) & test(round_7::the_end_gives_the_last_lines_their_two_seconds))
  | (binary(modbus_server) & test(round_10::))
  | (binary(profinet_device) & (test(round_7::a_request_waiting_when_a_mute_is_lifted_is_answered)
    | test(round_7::the_shortest_lldp_interval_is_kept_and_factor_1_is_at_once)))
  | test(a_line_comes_once_a_second_while_the_bench_runs)
  | test(a_stuck_reader_holds_the_end_two_seconds_at_most)`
  (the Modbus server's "gone at once" bounds, the first two added late: 2026-11-23; the adapter's
  multiplier at 3 and its restart within a second, and its timeouts, keep-alives and counts of round 7; the PROFINET neighbour aged out by its TTL, and
  kept to its last frame's when heard again, a shorter one and another's included; the Modbus server's read-ahead filled during a delay
  (its cap to the byte, a request straddling a touched delay) and its refusal at the limit within
  300 ms, and its silence met in the middle of a frame (rounds 9 and 10); the
  executable's status lines a second apart, a person's and a program's (C-119), the frames' end
  given two seconds at most behind a stuck reader (C-120), and its stop with a stdout nobody reads (by `stop` and by SIGTERM once its writer is far behind, its start's lines past the pipe, the status lines it dropped, and the two seconds its last lines are given); the Modbus server's delays side by side and a close
  behind many requests seen at once; the PROFINET device's strict mute, whose bursts meet the mute
  as the load lets them, and an Identify read before a mute not taken after it, and LLDP going on while muted, a request waiting when a mute is lifted answered, and the device's pace (LLDP at 10 ms, factor 1 at once); `fisica`'s runner kept to real time at a 4, a 10 and a 20 ms step on a quiet host, its late steps, catch-ups and own step judged on its own clock since 2026-12-12).
  Free, by that rule: the bench file, the channels, the controller's rules, the component, the
  EtherCAT segment (ethercrab's own timeouts are deadlines), `fisica` but its runner's real time, and every
  other test of the files above. A new test that measures time joins this list in its commit, and
  `.config/nextest.toml`'s exclusive block with it. A run record of a file that holds one goes
  through `cargo nextest run`, which honours that block; `cargo test` runs a file's tests as threads
  of one process, the timed ones beside the rest (C-111's record failed so on 2026-11-23).
- **Rapier's allowed linear error is not a deadzone.** `normalized_allowed_linear_error` reads like
  the penetration a contact may keep; in Rapier 0.36.1 only the CCD solver uses it, and contacts
  are corrected to zero penetration. A body on a lighter one sinks into it with the mass ratio
  (2.6 mm at ten times). Measure a setting's effect before claiming it (C-114, round 2).
- **Rapier's default build is single precision.** `rapier3d` computes in f32: at 1000 m from the
  origin a position's step is 61 µm, past what a slow belt moves in a step, so a belt there carried
  nothing while its velocity read right. The bench runs on `rapier3d-f64` (C-114, round 4).
- **Recycled contacts let a body cross a floor at a long step.** A body falling from beyond the 2 cm
  prediction distance has no contact that step; Rapier keeps the empty set the next step while the
  body moved less than the 5 cm recycle distance, and the body crosses whole (CCD does not help).
  `contact_recycling` is off (C-114, round 4).
- **A peek sees only the first byte.** The Modbus server watched a delayed answer's client with a
  one-byte peek; a request pipelined behind made the peek ready for good, and a close behind it went
  unseen till the delay ended. Read ahead into the connection's own buffer instead: the end of the
  stream comes after whatever was sent (C-110, round 5).
- **The accept loop runs before what woke with it.** On a current-thread runtime the `block_on`
  future is polled before the tasks woken in the same tick, so a client that closes and connects
  again at once finds its old connection still counted against the limit. Yield once at the limit
  before refusing (C-110, round 5).
- **A thread spawned is not a line written.** The emitter's loop reads its stop flag before its
  first line, so a part that fails right after it (a server on a taken port) can stop and join
  it before its thread's first tick, and its file is not there: CI on Linux did exactly that
  (the run for 4dcdbf8). A test of "stopped and joined before the error came back" asserts the
  file's state unchanged over two and a half intervals, a first line or none, never that the
  first line is on disk the moment `Bench::start` returns.
- **Dep-info is one compilation's view.** The content check reads what rustc read, so it sees
  only what the `cfg`s of that run compiled in: it builds debug and checks release on the
  platform of the run (Windows here, Linux in CI); another OS, `cfg(doc)` and `cfg(doctest)`
  are outside it, and the clause says so rather than claiming more (C-024, rounds 4 and 5).
- **Never open a log file by name.** A reopen after a failed write appends to whoever took the
  name meanwhile, or sticks on a file that is gone: leave the file and take a fresh name with
  `create_new` (C-025, round 4).
- **A knob is answered after the status mirrors it.** The channel's service loop answered a
  knob as it applied it and mirrored the controller's status at the end of the pass, so a caller
  reading the status right after `set_bit` saw the pass before; the reply now follows the mirror
  (C-031's socket test).
- **Peer ids are core's, counted across the process.** Two channels in one test see ids 1 and 3,
  never 1 and 1: read the id from the status's peers, never assume it.
- **An item at no chute gets a drawn outcome.** A destination outside the list (the unit's
  reject, 0) forces nothing, so "every chute full" leaves it alone; a test of FULL outcomes
  counts the outcomes at a chute (C-032).
- **`cargo metadata` spans every platform; `--offline` does not.** The dependency walk resolves
  the graph for every platform (a banned crate behind another platform's `cfg` must be seen),
  and a registry cache holds only what this platform fetched to build: on a fresh Linux runner
  the walk failed offline on chrono's Android crate. The walk's metadata call is online; the
  nested build and the `--no-deps` metadata calls stay offline.
- **serde's `flatten` disarms `deny_unknown_fields`.** The bench's OPC table flattened the
  server's config under the part's name and accepted a misspelled key; a table that adds a key
  to another struct's spells that struct's keys out (C-033).
- **Record on CRLF.** `core.autocrlf=true` makes a freshly written LF file show as modified at
  the next checkout, which stales a record. Before `zen-record-run`: `git ls-files --eol` lists
  `i/lf w/lf` files, `perl -pi -e 's/\r?\n/\r\n/'` converts them, and `git add -u` must then
  show nothing.
- **One stream, many purposes, is timing in disguise.** The controller drew items, outcomes,
  cyclic messages and answers from one seeded stream; a tick long enough to carry an outcome and
  the next announce in the other order (a starved host) shifted every later item's draw, and two
  runs under one seed disagreed on CI. A stream per purpose keeps a seed meaning "the same run".
  Found with a status read that could not see travelling items and a count taken before the
  list it was read from had caught up: a test that reads a snapshot waits for what it asserts.
- **A randomized tag holds its initial value until its first draw.** The draws test read a tag
  right after connecting and, on a slow runner, got the configured 0 outside the range it drew
  in (C-026, found by CI twice). A test of what a clock moves waits for the move it asserts: the
  status counts the draws, so the read waits for the first.
- **A Modbus frame holds 253 bytes of PDU, and a request past it is no request.** A write of 124
  registers with its 248 bytes needs a PDU of 254: its length field says 255, which no frame has,
  and the server closes the stream rather than answer 03. A test of a quantity one past the limit
  asks it inside the largest frame there is (C-110).
