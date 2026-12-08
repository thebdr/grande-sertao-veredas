# veredas-aranha: the plan

The network scanner of Veredas 2. `docs/veredas-plan.md` ("veredas-aranha: the network scanner")
wins on intent; `.zen/contract.md` (P-005, then the `C-xxx` clauses it becomes) wins on status.
This file says what aranha does, what it takes from Veredas 1 and what it leaves there, in which
order it lands, and the traps already known. Written 2026-11-22, before any code (law L6).

## Paused 2026-12-08

- Paused by the architect until said otherwise (`docs/veredas-plan.md`, b531fa33). Last rounds answered and recorded: C-134 to C-140 their first, C-141 r4, C-142 r4, C-143 r3, C-144 r3, C-145 r6, C-146 r2, C-147 r4, C-148 r5; C-149's fifth recorded refuted (a0a9ad14), its answer not committed.
- That answer (the sticky check as the kernel decides it for a namespace's root, both places looked at again as it writes, the critic's cases in `tests/executable.rs`, C-149's words, a trap) is `~/.cache/veredas/aranha/mutants/c149r5-answer/answer.patch`, applied uncommitted in the worktree `aranha-fe97f2`; its executable test passed; its evidence is unwritten.
- Its mutant replay (`run.py` beside the patch, resumed by `results.jsonl`) stopped with the machine after 3 of 13 (M01, M17, M22 killed); M27 to A9 not run.
- On resuming, first: `executable::a_scan_written_by_the_executable_and_the_diff_of_two_say_what_the_bench_did` red once in the whole suite at b531fa33 under load (executable.rs:376: the second scan heard the device and its link, not its name and address, so the diff said them one-sided); the ask case red once under load before is settled (650241a6).
- Then: apply the patch if the worktree lost it, `python3 run.py` to finish the replay, C-149's evidence, clippy and the Windows check, the reachable suite, commit, push, C-149's run recorded; then the rotation's next critic.

## The role nobody covers
**Aranha tells who is on an industrial Ethernet segment, how each device names itself and who is
cabled to whom, from what the wire says, with the evidence behind every value, and what changed
since a baseline: for setup and fault-finding, never while the plant produces.**

No other component answers this. Portal reads the plant's data from sources a project names; it
never asks a segment who is there. Maquinar *plays* devices; aranha *finds* them. Controlador's
real-time path exchanges IO with devices its configuration already names; its hardware
configuration needs to be told what is actually on the wire, which is aranha's answer, embedded
there (the plan, "Architecture"). Oficina draws and edits; it owns no plant connection. Without
aranha, the commissioning engineer reaches for a vendor's tool, and the compare and merge of a
controller's hardware configuration has nothing of the suite's own to compare against.

## Scope
- **The PROFINET codecs** (`profinet`): pure code, the frames as bytes and back, with no socket and
  no dependency on the rest of aranha. First the discovery frames: Ethernet II with one 802.1Q tag,
  the MAC address, **DCP** (Identify, Hello, Get, Set and their answers, every option and
  suboption the identify and configure paths use) and **LLDP** (the standard TLVs and the
  organisation TLVs of PROFINET, IEEE 802.1 and IEEE 802.3). Then the frames a PROFINET IO
  controller and a PROFINET device exchange: the **cyclic real-time frame** (frame id, IO data
  with its provider and consumer status, cycle counter, data and transfer status), the **alarm
  frame** (the acyclic real-time protocol's data, acknowledgement and error PDUs and the alarm
  notification), and **PNIO over connectionless DCE/RPC** (the RPC header, the NDR header, the
  PNIO blocks of connect, control, read, write and release, the implicit read, the I&M records and
  the port's neighbour data). These move into core when the IO controller needs them (P-018); the
  bench's PROFINET device speaks through them meanwhile (`docs/questions.md` Q5).
- **The wire** (`wire`): one seam every frame passes through, with three kinds behind it: a raw
  link on a named interface (an `AF_PACKET` socket on Linux), a capture file (classic pcap, read
  and written), and a memory hub for the pure tests.
- **Listening** (`listen`): a worker per interface that hears everything the wire carries before
  anything is sent, keeps every frame verbatim with its interface and time, decodes it into
  **observations** (one thing one frame says about one device, with its witness), and counts what
  it cannot decode, by class, never dropping it unseen.
- **Fusion** (`fusion`): observations into **devices**, the MAC the identity; every field keeps
  every value it was given with the witnesses for each, so a disagreement is a **conflict** on
  record (two devices with one station name, two with one address, a device that changed name or
  address, a device flagging its own address conflict), never a silent overwrite.
- **Asking** (`ask`): DCP Identify (all, by station name, by alias), paced, bounded, and only
  through a listener already running on that interface, so every answer is heard by the same ears
  that heard the wire first.
- **The topology** (`topology`): nodes (devices with their ports, this machine's interfaces,
  chassis named by a neighbour table and not yet identified), links with the confidence their
  evidence earns (heard on our own cable, reported by one side's neighbour table, confirmed by
  both; inferred from a forwarding table with the SNMP phase), MRP rings, connected components.
- **Scan files and the diff** (`scan`): a scan written as a versioned TOML file (`veredas-scan`,
  law L7) beside the capture of its frames, read back whole; a **baseline** is a saved scan; the
  diff of a scan against a baseline (appeared, vanished, renamed, readdressed, rewired, conflicts
  new and cleared), each device by its MAC, a value compared only where both scans state it (one
  stated by one scan alone is said so, neither a change nor silence), a link by its two ends, and
  the interfaces only one scan listened on named. Its schema document lands with it
  (`docs/scan-schema.md`).
- **The executable** (`veredas-aranha`): listen on an interface for a while and write the scan;
  identify; diff two scan files. The commissioning tool on its own, from the command line: plain
  text out, the diff's exit status diff(1)'s, so a script can ask whether a plant changed since its
  baseline.
- **Later phases**, named, no code now:
  - **deep identity**: the PROFINET implicit read (never an application relation): I&M0 to I&M4,
    the port's neighbour data (where device-to-device links come from), the real identification
    data (the module and submodule layout the hardware configuration compares);
  - **the IP-layer probes**: EtherNet/IP `ListIdentity`, Modbus TCP device identification
    (function 43/14), S7 identity, OPC UA `FindServers` and `GetEndpoints` on core's client, BACnet
    `Who-Is`; and SNMP v2c for managed switches (their LLDP neighbour tables and forwarding
    tables);
  - **writes**: DCP Set of a station name, an IP suite, the identification signal (blink), gated
    (below, "Rules");
  - **Windows**: raw frames there through Npcap, which the engineer installs from its publisher
    (the free edition: up to five computers, a virtual machine counting as one); aranha neither
    ships nor starts its installer, and says so where it needs it (Q281, ruled 2026-11-26; below,
    "Npcap's licence").

Not in scope, for good: opening an application relation (an IO exchange is the controller's, and
a second controller contending for a device disturbs the first); any frame sent onto a bus that an
active frame can disturb (EtherCAT, POWERLINK: classified and counted, never sent to); watching a
plant in production.

## Rules
- **Setup and fault-finding only**, never while the plant produces (the plan). Nothing in aranha
  runs as a service or feeds portal's store.
- **A test tool that owns its sockets** (the plan, "Architecture"): it opens its raw link and its
  IP sockets itself, past portal.
- **It listens before it asks.** The first thing a scan holds is what the wire already carries. An
  active step is refused on an interface that no listener of this process is hearing.
- **Every active step is bounded and paced.** A rate per interface (Veredas 1's default, 20
  frames a second), a timeout per probe, a cap on what is outstanding. A step that would flood
  (an address sweep wider than a /16) is refused, not throttled into a flood: cheap device
  stacks fall over under scans, and a scanner that stops a line is worse than none.
- **It never guesses identity.** The MAC is the identity, an address is secondary, a name is never
  a key. Where protocols disagree the scan holds every value with its witnesses and names the
  conflict; a chassis key two devices claim resolves to neither, and its links are drawn to an
  ambiguous node with a note.
- **Frames are kept verbatim**, decoded on demand: every observation names the frame it came from,
  and a decoder fixed later reads the same capture again.
- **Writes are a whitelist behind gates, enforced in the library**, below any caller: DCP Set of a
  name, an IP suite and the signal, and nothing else (no factory reset is expressible); one device
  named by its MAC (the codec refuses a multicast or broadcast target); an arming step naming that
  device; a confirmation per action; a running listener. Renaming a device that exchanges data
  with a controller needs the arming step and a confirmation (the architect, 2026-11-15,
  `docs/oficina-plan.md`, "The IO check from a laptop"). It runs both from the laptop on the
  segment and through a target's embedded aranha when the laptop is not (Q45's G2, ruled
  2026-11-25); the gates are the same either way.
- **The codecs are written to core's rules from their first line**, so their move into core is a
  move and not a rewrite: they depend on no member and on nothing of aranha; they are
  content-agnostic (no vendor, product or device is named in their code, comments, tests or
  fixtures, and no section sign cites a document, core's `tests/foundation.rs` reader); typed
  errors; total on input (a damaged block is reported with its bytes, never a panic). The rest of
  aranha follows the same rule on names: the vendor a MAC prefix belongs to comes from the IEEE
  registry file read at run time, never from a table in the code.
- **A codec is checked against a decoder that is not ours.** A frame our encoder writes is read
  back by Wireshark's dissectors (`tshark`) and every field compared, besides our own decoder's
  round trip. An encoder and decoder written from one reading of the standard agree with each
  other however wrong that reading is (the review of the briefing, entry 26); the dissectors are a
  second reading, maintained against real devices. Captures of real devices, when a site gives
  them, are fixtures too, kept out of the repository (a plant's MACs and names are plant data).
- **Fixture first.** The scanner's clauses are proven against maquinar's PROFINET bench device on
  a real link, never against frames aranha's own test writes (P-020; the bench uses these codecs,
  so the drift it rules out is between the bench's device and the scanner's reading, and the
  dissectors rule out the drift of both from the standard). The bench runs as its executable on a
  bench file, built by the test into a target folder of its own and started in the private
  network: maquinar depends on aranha, so a dev-dependency on it would be a cycle the codecs'
  split build cannot hold, and a build of maquinar alone into the workspace's target would put
  its executable in place again under maquinar's own tests (C-143).
- **The real wire in tests, without privilege.** A test that sends frames runs in a private user
  and network namespace, where it may, with a veth pair between the bench's device and the
  scanner: the kernel's own Ethernet path, nothing of the host's touched, gone when the test ends
  ("Traps", the namespace).
- **Configured, not programmed.** Every plain-text file is TOML stating `format` and `version`
  (law L7), a misspelled key refused; a scan is `veredas-scan`.
- **A library first, one executable on top.** Everything runs in-process behind handles, so
  Oficina and controlador embed it. No interface of its own (`docs/questions.md` Q280, ruled
  2026-11-25): a library and one command-line executable (scan to a file, identify, diff two
  scans); the table, the topology and the diff are Oficina's surfaces, and until then the scan
  file is read as text.
- **Light.** The bench depends on aranha for its codecs, and the bench is test-only and light: no
  database, no web stack, no UI crate in aranha's graph.
- **Typed errors on the public surface**; no `unwrap`/`expect` on an I/O path; tests may unwrap.
- **One test file per capability** under `tests/`, so each clause links one file and a change to
  one capability re-stales only its own recorded run.

## What it absorbs from Veredas 1
Read before the port: `docs/aranha-plan.md` and `docs/aranha-usage.md`, all of
`crates/veredas-aranha` (`src/`, its examples and tests), the `aranha/` page, and maquinar's
`pnsim.rs` and `tests/pnsim.rs` that speak through it. What moves where:

| Veredas 1 | Veredas 2 | Why |
|---|---|---|
| `mac.rs`, `ether.rs`, `dcp.rs`, `lldp.rs` | `profinet::{mac, ether, dcp, lldp}` | the discovery codecs, checked against the dissectors on the way in ("Traps") |
| `probes/pnrpc.rs` (the RPC header, the implicit read of I&M0) | `profinet::rpc`, the implicit read in deep identity | the RPC framing serves the controller's connect as much as the read; its own header says it was never checked against a real device |
| (new) | `profinet::{rt, alarm}`, the connect, control, write and release blocks | the IO controller and the bench device need them; Veredas 1 had none of the cyclic exchange |
| `wire.rs` (`Wire`, `ReplayWire`, `Hub`), `pcap.rs` | `wire` | the seam and its file and memory kinds; pcap written as well as read |
| `npcap.rs`, `adapters.rs` (Windows, `wpcap.dll` and `GetAdaptersAddresses` bound by hand) | later, the Windows phase | the Linux raw link comes first (`AF_PACKET`, the interface's MAC from the kernel); on Windows a wire drives the Npcap the engineer installed (Q281) |
| `observe.rs`, `fusion.rs`, `engine.rs` | `observe`, `fusion`, `listen` | as they were, with typed decode errors and the own-machine filter |
| `capture.rs` (a thread per adapter, the one paced sender) | `listen` | the listener is the only sender on its interface, so asking is paced where it is heard |
| `active.rs` (Identify-All, the ARP sweep) | `ask` | the ARP sweep with the IP-layer probes, later |
| `active.rs` (the SNMP survey), `snmp.rs` | later, the IP-layer probes | where device-to-device links come from on managed switches |
| `probes/opcua.rs` | later, on core's OPC UA client | Veredas 1 rode the client crate directly |
| `topology.rs` | `topology` | the confidence tiers, rings, components, the ambiguous chassis |
| `snapshot.rs` (JSON snapshot, baseline, diff, the expected list) | `scan` | TOML (law L7); the expected list is not carried: comparing what the wire shows with what a configuration expects is controlador's hardware configuration, fed by the scan |
| `write.rs` (the gates, `actions.log`) | later, `write` | the gates re-read against the rulings of 2026-11-15 |
| `oui.rs` (thirty vendor prefixes built in) | not carried as a table | content-agnostic: the IEEE registry file is read at run time, and the column says when a prefix is not in it |
| `prefs.rs`, `project.rs`, `files.rs` (`%APPDATA%` JSON, the project's `aranha/` folder) | not carried | a scan file and the executable's arguments; where a project keeps its baselines is Oficina's and controlador's to say |
| `server.rs`, `main.rs` (axum: JSON, SSE), the `aranha/` page (vite, TypeScript) | not carried | Q280 (ruled): the surfaces are Oficina's; the executable is a command line |
| `examples/fake_switch.rs` (an SNMP agent) | maquinar, with the SNMP phase | a fixture is the bench's |
| `examples/npcap_probe.rs`, `examples/synth_capture.rs` | not carried | a spike and a fixture builder; the codecs' own encoders build fixtures in the tests |
| `tests/offline_capture.rs`, `tests/opcua_probe.rs` | `tests/*.rs`, one per clause | real links and real servers |
| maquinar's `pnsim.rs`, `tests/pnsim.rs` | maquinar's PROFINET device (P-020) | on these codecs; its `Wire` the scanner's seam |

Changed on the way, each recorded in its clause's evidence note:
- edition 2024; the `String` errors of the pcap reader, the SNMP client and the write log typed;
- a damaged DCP block carries a typed reason, not a sentence in a `String`;
- the fixtures name no vendor and no product: neutral station names, the locally administered
  MAC range (`02:…`), made-up vendor and device ids;
- the Windows-only raw binding gives way to the Linux link first;
- JSON files give way to TOML;
- what the dissectors show Veredas 1 read wrongly ("Traps") is fixed with a test that pins the
  dissectors' reading.

## Module map
```
veredas_aranha
  profinet      the codecs; no dependency on the rest of the crate (they move into core: P-018)
    mac           Mac: the identity, its spellings, the multicast addresses DCP and LLDP use
    ether         Ethernet II with one 802.1Q tag; the EtherTypes
    dcp           DCP: the header, the blocks, Identify, Hello, Get, Set and their answers
    lldp          LLDP: the TLVs, the PROFINET, 802.1 and 802.3 organisation TLVs
    rt            the cyclic frame: frame id ranges, IO data, cycle counter, data and transfer status
    alarm         the acyclic real-time PDUs and the alarm notification and acknowledgement
    rpc           connectionless DCE/RPC and NDR headers, the PNIO blocks, the record read
    record        the records a read returns: I&M0, the port's real data with its peers
  wire          the seam; the raw link (Linux), the pcap file, the memory hub
  netns         the private network a test makes: a user and network namespace, veth pairs
  observe       a frame into observations with their witness; the frame's class
  fusion        devices with per-field provenance; conflicts
  listen        the listener: a worker per interface, the kept frames, the paced sender, status
  ask           DCP Identify, paced, through a listener
  topology      nodes, links with confidence, rings, components, notes
  scan          the scan file (`veredas-scan`); a baseline is a saved one
  diff          a scan against a baseline: by MAC, by value stated, by link ends
  ip            IPv4 and UDP on the raw link: one datagram a frame, both checksums
  read          the implicit read through the listener; the ports' neighbours
  main.rs       veredas-aranha listen | identify | diff
```

## Phases
1. **The plan** (this file) and its questions, before any code (L6).
2. **The discovery codecs.** `crates/veredas-aranha` at `2.0.0-alpha.1`, listed; the component
   clause (P-005 promoted: a library and at most one executable, its plan before its code, core
   its only member dependency, nothing heavy in its graph); `profinet::{mac, ether, dcp, lldp}`
   with Veredas 1's tests, exact bytes, and the dissectors' reading of every frame. Pushed at once:
   the bench's PROFINET device needs them.
3. **The IO codecs.** `profinet::{rt, alarm, rpc}`: what the IO controller (core) and the bench's
   device (maquinar) need of the frames, each pinned by exact bytes and by the dissectors. Their
   order follows what those two sessions ask for first; with no ask yet, the cyclic frame and the
   alarm frame came first, then the RPC's header, arguments and record read (aranha's own need in
   phase 6), and the records I&M0 and the port's data; connect, control, write and release follow
   when core asks.
4. **The wire and listening.** The raw link, the pcap file, the hub; the listener with its kept
   frames, observations and fusion; proven on a veth pair in a private namespace against
   maquinar's PROFINET device (fixture first: until it lands, this phase waits on it).
5. **Asking.** DCP Identify through the listener, paced; the bench device's answers fused with the
   Hello and the LLDP already heard, each value with its witnesses; a staged duplicate name
   flagged.
6. **The topology, the scan file and the diff.** Heard links, MRP rings, the ambiguous chassis;
   `veredas-scan` with `docs/scan-schema.md`; a baseline saved and a rewired, renamed or vanished
   bench device found by the diff. Device-to-device links need a neighbour table (Traps), so
   this phase reads the bench device's port data by the implicit read, the first of deep identity:
   a record read with no connection through the listener (any record: I&M0 reads the same way,
   its use left to deep identity).
7. **The executable.**
8. **Later**: the rest of deep identity, the IP-layer probes one at a time (each with its bench
   responder first), writes, Windows (a wire over the Npcap the engineer installed, Q281); the
   scan saying which devices' ports it read, so a diff against a scan that read none calls their
   reported links one-sided rather than removed (C-147's fourth refute round: today a scan taken
   without `--ports` says every reported link removed).

Each phase ends with its clauses recorded, refuted and verified, the laws green and every test
the change can reach green, and is pushed.

## Decided in the briefing of November 2026
The architect's decisions of 13 to 16 November 2026 that touch aranha (`docs/briefing/`,
`docs/controlador-plan.md`, `docs/oficina-plan.md`); status P-005.
- **Its scan feeds the compare and merge of controlador's hardware configuration, and the topology
  view** (Oficina's). Aranha offers the scan as library types and as a file; the comparison with a
  configuration, and the drawing, are theirs.
- **Its PROFINET codecs move into core** when the controller needs them (P-018), and the bench then
  takes them from core (Q5, revisited). Until then they live here, written to core's rules.
- **The hardware configuration is built on an embedded aranha** (controlador), so aranha is a
  library that runs inside another process, on Linux, with the raw-socket privilege that process
  holds.
- **Renaming a device that exchanges data with another controller** needs an arming step and a
  confirmation (the rules of the laptop IO check).
- Ruled 2026-11-25 (Q45): "identify, name and address" runs from the laptop when it is on the
  segment and through a target's embedded aranha when it is not (G2); the readers of GSDML, ESI
  and EDS files live in core (C5), so aranha's deep identity reads a device's description from
  core when it needs one.
- Ruled 2026-11-26 (Q281), against the recommendation of none on Windows: "The engineer installs
  Npcap", the option reading "The engineer installs the free Npcap from its publisher; aranha
  neither ships nor starts its installer and says so where it needs it". The laptop's own path of
  G2 runs on Windows too, over a wire driving that Npcap; the Windows phase stays later, the ruling
  changing what it builds, not when. Where aranha needs Npcap, the text the engineer reads names
  its publisher and the free edition's limit (five computers, a virtual machine counting as one).

## Npcap's licence (read 2026-11-26)
A fact for the record, and no legal advice; the decision it fed is Q281's (above: the engineer
installs it). Read from its publisher, Nmap Software
LLC: the licence text (`github.com/nmap/npcap`, `LICENSE`, the copyright line 2013-2025, no version
line; npcap.com/license points to it), npcap.com, and its OEM pages (`npcap.com/oem`,
`/oem/redist`, `/oem/internal`); Npcap 1.90 of 2026-10-21 was current.
- **The engineer installing it, free**: the free edition may be installed and used on up to five
  computers, by up to five users, a virtual machine or a container counting as a computer; copies
  used only with Nmap, Wireshark or Microsoft Defender for Identity do not count. No exception for
  internal or commercial use: an organisation's laptops count against the five as anyone's.
- **A suite that asks the engineer to install it**: the licence itself recommends that authors who
  would redistribute it ask their users to download and install it themselves, free up to the five
  copies, so a suite that points the engineer to npcap.com holds no Npcap licence of its own. Its
  opening line says it "may not be redistributed or used in other software without special
  permission", which it does not define, while the publisher's pages say software built on the
  libpcap API works with the free edition and developers build against its SDK: a strict reading
  of "used in other software" is unsettled by the text. A suite's installer that fetches or starts
  Npcap's installer for the engineer is not addressed; the reading that is safe is the engineer
  downloading and running it.
- **A suite that bundles it**: forbidden under the free licence (no redistribution without written
  consent, no copies but archival ones), and the free edition has no silent installer. Bundling or
  installing it silently needs the OEM redistribution licence (published from $39,980 perpetual,
  or $6,980 a quarter; the licence says a quarterly term, the home page an annual one), and an
  organisation's own installs past five the OEM internal-use licence (from $4,980 for 100
  installs). No exception for free or open-source software: the licence invites such authors to ask.
- **Beside it**: the libpcap, WinPcap and radiotap licences it carries (BSD-style) ask for their
  acknowledgement in a redistributor's documentation; the Npcap licence is silent on a suite's own
  MIT or Apache-2.0 licence, which grants nothing of Npcap's; and on Windows Server it adds nothing,
  but the five users of a shared machine.

## Traps
Known before the code, from reading Veredas 1 against the standard and from this machine; each
is pinned by a test when its phase lands.

- **Raw frames need a privilege this machine does not give, and a namespace gives it.** An
  `AF_PACKET` socket needs `CAP_NET_RAW`; no session has sudo. A process may make a user and
  network namespace of its own, where it holds `CAP_NET_RAW` and `CAP_NET_ADMIN` over that
  namespace only: a veth pair made there carries raw frames through the kernel's real path, and
  vanishes with the process (measured 2026-11-22: a DCP frame sent on one end read back whole on
  the other, no sudo). Two conditions: (1) Ubuntu restricts unprivileged user namespaces through
  AppArmor (`kernel.apparmor_restrict_unprivileged_userns = 1`); the desktop app's profile
  (`/etc/apparmor.d/claude-desktop`) grants `userns`, and every process it starts inherits it, so
  the sessions' test runs may; a test run from a plain terminal may not, and needs, once and by
  root, that setting at 0 or a profile granting `userns` to the test binaries. (2)
  `unshare(CLONE_NEWUSER)` refuses a multi-threaded process, and a test binary is one, so the
  namespace is made in a child process that runs the test's body, with the uid map written, or the
  child loses its capabilities at `exec`. A real interface on a real plant needs the privilege
  itself: `setcap cap_net_raw+ep` on the executable, an install step.
- **Passive LLDP gives nodes, not edges** (Veredas 1, phase A1). LLDP is link-local: what a
  listener hears is the far end of its own cable. An interface hearing several senders is a mirror
  port or a hub, and no cable is drawn from it. Device-to-device links come from neighbour tables:
  the PROFINET port data (implicit read) and the switches' LLDP tables (SNMP).
- **One reading of the standard agrees with itself.** Veredas 1's codecs had places where its
  encoder and decoder agreed with each other and not with the dissectors (tshark 4.6.6, read on
  2026-11-22): a Set's control response is option, suboption and error, three bytes and no block
  info, where Veredas 1 wrote and read five (tshark reads that frame's error as 2); and the status
  word of the MRP port TLV is MRRT's port status (off, configured, up), not a ring port that is up
  or down, so "status 0 is not in a ring" would miss every ring whose MRRT is off: the ring is read
  from the domain. Both are pinned (C-132, C-133).
- **A Hello goes to its own group address**, `01:0e:cf:00:00:01`, not the Identify one
  (`01:0e:cf:00:00:00`); a listener and a bench device that use one address for both miss real
  Hellos (C-132's first refute round).
- **The kernel takes a VLAN tag out of a frame** before a packet socket reads it, keeping it beside
  the frame; a socket bound to one EtherType gets a priority-tagged frame with its tag dropped for
  good. The raw link reads every type, filters in the kernel with a program that looks inside a
  tag, and puts the tag back (C-134). Core's IO controller meets the same on its cyclic frames.
- **The dissector reads the alarm frame more loosely than it is written.** It reads TACK as the
  whole high nibble of AddFlags (reserved bits with it), does not bound a block by the var part's
  length (it reads on into the frame's pad), and breaks on a DATA PDU with no block. The alarm
  codec bounds every read by the var part, keeps the reserved bits apart, and keeps what it does
  not read with the reason (C-136).
- **PNIO's RPC is two byte orders at once.** The connectionless header's integers, its UUIDs' first
  three fields, PNIO's argument counts and a response's PNIO status (a 32-bit value) follow the
  header's data representation (most stacks write little-endian); the blocks are big-endian always.
  A codec that writes the counts big-endian under a little-endian header is read by the dissector
  as a gigabyte of arguments, and a status written byte by byte under it reads as another error
  (C-137, its first refute round).
- **A veth end shows its carrier before it sends what it is given.** Right after a pair comes up,
  a frame sent at once from the end raised first is lost about one time in ten (measured by C-134's
  third critic), though `ip` already shows the end up, its carrier on and its queue set. The
  fixture waits for a numbered probe to cross each pair each way (`netns::wait_pairs`); a test that
  raises a pair again calls it too. The raw link's tests wait on deadlines: they run one at a time
  on the machine, under the suite lock, as maquinar's timed tests do.
- **A Linux bridge keeps LLDP to itself.** A bridge in the private network (one segment of several
  bench devices, C-144) forwards DCP's group addresses but not `01:80:c2:00:00:0e`, as a switch
  does not: behind it a device is heard by its DCP, and a test that needs its LLDP cables it to the
  listener directly (C-143). Told to (`group_fwd_mask 0x4000`, bit 14 for LLDP's group, which a
  user namespace allows), it forwards it, as a switch that passes LLDP on: the segment of C-148,
  where two devices hear each other and report each other in their port data.
- **The ports a scanner hears are the ones facing it.** LLDP is link-local, so a device's port
  that faces another device is never heard here, and its neighbour data is exactly what is
  needed: the read walks the port subslots from 0x8001 until the device says one is not there,
  never only the ports heard, and names each port as its record does (the bench keeps its one
  port at 0x8001 whatever its name; `port-NNN` at 0x8000 + NNN is a habit, not a rule read here).
- **The component test builds a copy of the crate's working tree.** The codecs' split
  (`tests/component.rs`) copies `src/` and `tests/` as they are on disk: a draft file there while
  the suite runs fails it (a test naming a module not yet declared). Drafts live outside the tree
  until they are whole.
- **A pace measured under the whole suite's load comes late.** The listener's and asking's timed
  tests bound the pace within a few milliseconds where the wire is handed each frame; they run
  with the machine to themselves (`.config/nextest.toml`), as maquinar's timed tests do.
- **A private network's `/sys` is the host's.** The namespace is a network of its own, but sysfs
  stays mounted as the host's, so its interfaces are not in `/sys/class/net`: a test reads an
  interface's MAC from a raw link on it (C-143), or asks the kernel by netlink (`ip`).
- **tshark reads PROFINET security into a plain cyclic frame** (measured, 4.6.6): when the data's
  bytes 6 and 7 are the data's length less 20, it takes bytes 0 to 7 for a security header and the
  status from other bytes, or none, with no complaint. Only the connection says a frame is
  secured, so the codec reads every frame plain (C-135); a test whose data meets the pattern by
  chance reads in tshark otherwise than written (about once in 65 536 random frames).
- **The kernel takes a frame's outer tag out on the far end, not on the sending end**, so a filter
  that counts the tags left in the frame looks one tag deeper on one end than on the other. The
  raw link's filter counts the tag the kernel took out (C-134).
- **A frame shorter than 60 bytes is padded on the wire, and a capture may or may not hold the
  pad**: DCP is bounded by its own data length and LLDP by its end TLV, never by the frame.
- **This machine announces itself.** An operating system's own LLDP agent and its own ARP are on
  the wire too: observations about the listener's own MACs are counted apart and not shown as
  devices (Veredas 1, phase A2).
- **An answer before the listener is lost.** A Hello sent before a listener opens is gone; the
  bench device's Hello, and every answer to an Identify, must come after the listener is up, so a
  test opens the listener first and the bench second, and an Identify is refused without a
  listener (the rule above).
- **Odd lengths and DCP's padding**: a DCP block is padded to an even length and the pad is not
  counted in its length; an odd station name is where an encoder that forgets it breaks the next
  block.
- **The capture file has its own clock.** A pcap record holds seconds and a fraction, micro- or
  nanoseconds by the file's magic number; a frame's stamp is nanoseconds since the epoch, so the
  wire writes nanosecond pcap and nothing heard on a raw link loses its time. A scan written and
  read back keeps the frame's own time, not the time of the read. tshark reads a record's seconds
  as unsigned (to 2106) but writes them signed (to 2038): its rewrite of a capture fails on a later
  stamp, ours does not.
- **tshark reads a capture by its version, not only its magic number** (measured, 4.6.6): before
  2.3 a record's two lengths stand the other way round (on the wire first), at 2.3 the smaller is
  taken as the bytes kept, and the nanosecond magic counts microseconds before 2.4; version 2.2
  with the microsecond magic and link type 6 is AIX's Ethernet, stamped in nanoseconds; the
  modified magic (a1b2cd34) has record headers eight bytes longer; the link type is Ethernet when
  its low 16 bits are 1 and bits 16 to 25 are clear, whatever bits 26 to 31 say. It holds no
  snapshot length against a record, reads a fraction past a second or a length on the wire under
  the bytes kept with a complaint, reads major version 3 and refuses 1, and gives the frames
  before a record cut short with a note. The reader follows all of it (a file of each kind is
  compared with tshark's reading in the tests), but for two places where tshark's own arithmetic
  wraps: a fraction past a second is carried into the next (tshark keeps an invalid fraction and
  wraps it past 2^31 nanoseconds) and a length on the wire past 2^31 − 1 is kept (tshark shows
  2^31 − 1), and one place where tshark guesses: under the microsecond and modified magic numbers
  it tries the record layouts of 1999's patched tcpdumps (RedHat 6.1, Nokia, SuSE 6.3) on the first
  records, where the reader reads the magic's own layout; such a capture is read otherwise here,
  named in C-139 (following tshark's guess waits for a site's capture that needs it). A first
  reading of the format from its 2.4 header alone was wrong in both lengths' order and the link
  type's bits (C-139's first refute round).
- **An interface holds more than the device's network's address.** An engineer's laptop keeps its
  office address and adds one on the plant's network (192.168.0.x) to reach its devices, and an
  autoconfiguring daemon adds a link-local one (169.254/16, scope link) the system may list first.
  A device with no gateway answers only a source on its own network, by its own mask, so a read
  from the first address listed goes unanswered: the read goes from the interface's address on the
  device's network by the device's mask, and is refused, nothing sent, where the interface holds
  none there (C-148's third refute round). The system's list of addresses (`getifaddrs`) names an
  IPv4 address by its label (`a0:plant`, as `ifconfig eth0:1` makes) and never by an interface's
  alternative name: the read lists an interface's addresses from the kernel's own dump by the
  interface's index, and never sends from the device's own address (the fourth round). A name is
  not the interface either: Linux renames an interface while it is up (since 6.2) and moves or
  drops an alternative name, while a raw link stays bound to the index it was opened on, so a read
  looks its addresses up by that index, which the wire says (the fifth round).
- **`Path` reads `s.toml/.` as `s.toml`**: its file name, extension and parent drop a trailing
  `.`, while the system's calls resolve it (a folder, or no such file); a check on the scan's path
  reads its last part as given. Renaming onto a mount point fails (busy): the one way a test makes
  the scan's rename fail after the capture's without a race, a file bound over the scan's place in
  a mount namespace of the run's own (C-149's third refute round).
- **A ring's cables are its member devices' cables.** A port's MRP domain is known only where its
  LLDP is heard, and a ring's ports face each other, not this machine: a ring is closed by the
  links among its member devices, whatever their ports, so two rings over one set of devices see
  each other's cables and read open. Telling them apart waits on reading each port's MRP data
  (the port's own record of its domain, by the implicit read) (C-145's sixth refute round).
- **The order frames are kept in is no order of cause across interfaces.** A worker hands a frame to
  its wire and then keeps it as sent; on a hub, a bridge or a peer answering on another link,
  another interface's worker may keep a frame the sending caused (the answer heard there) before
  the request is numbered, as the raw wire stamps a frame before its worker takes the listener's
  lock (C-147's third round). On the asking interface the answer is always after its request (one
  worker sends and hears). A test reading another interface's frames from a request's number reads
  an order nothing promises: it reads from where the listener stood before it asked (found
  2026-11-27, an Identify case red once under the whole suite's load, then reproduced at will by a
  pause between the wire's send and the keep).
- **A sticky folder (as /tmp is) lets a user link another user's file but not remove it.** A user
  who may read and write a file may give it a second name (`fs.protected_hardlinks`), and in a
  sticky folder only the file's owner, the folder's or a privileged user may unlink either name:
  a capture kept aside by a second link there can be neither put back nor cleaned up. The run
  keeps it aside by a rename that replaces nothing (`renameat2` with `RENAME_NOREPLACE`, which
  fails there leaving nothing), and refuses another user's file in a sticky folder before
  anything is opened (C-149's fourth refute round). A test needs a second user: a user namespace
  mapping this user's range of ids (`unshare --map-auto`) gives one, and `setpriv` runs as it.
