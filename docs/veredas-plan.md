# Veredas 2: the plan

This is the founding plan for **grande-sertao-veredas**, the Veredas 2 suite. It records
what was decided in the review of 2026-11-05. When anything else disagrees with this file,
this file wins; change it in the same commit as the decision that changes it.

Veredas 1 (the `Veredas` repo) keeps its own history and may keep developing; the two
lines never merge.

## Why a second generation
Veredas 1 grew phase by phase into 16 crates sharing one workspace version (0.2.1), with a
crate called `veredas-core` that is really the first app's data plane. Many features are
unfinished. Veredas 2 sets the borders before the suite grows further: one versioning
scheme, one naming rule, and a clear role for each component.

## Versioning

### SemVer, per component
`MAJOR.MINOR.PATCH`. **Every component starts at 2.0.0.**

| Part | Bump when |
|---|---|
| MAJOR | A breaking change to a public API, a wire protocol or a plain-text file format |
| MINOR | A new capability that keeps every existing consumer working |
| PATCH | A fix that changes no interface |
| Pre-release | Work toward a version not yet promised stable (`-alpha.N`, `-beta.N`, `-rc.N`) |

### How releases work
- **Independent versions.** After 2.0.0 each component owns its version; there is no shared
  workspace version.
- **Suite releases.** A suite release is a manifest that pins a tested set of component
  versions, shipped and installed together.
- **The tester machine.** A suite release also ships as a virtual machine for VMware, on a light
  Linux distribution, holding the whole release suite: testers and designers run the suite
  without building it (the architect, 2026-11-22). Both are planned in `docs/alforge-plan.md`
  (the contract's C-290 to C-293, P-011 promoted into them, and P-022).
- **Core ripples outward.** A MAJOR bump of `veredas-core` means every dependent is rebuilt
  and retested before its own next release.
- **A version names its build's inputs** (the architect, 2026-11-25, `docs/questions.md` Q441):
  in a release, a component's version names everything its build reads but the toolchain (its
  folder, the members and path packages it uses, what its sources name outside them, the lock
  file's entries of its dependencies, the workspace's manifest). A change to any of them bumps the
  component's version before the next release pins it; the release refuses one version at two
  sets of inputs (`docs/alforge-plan.md`; of the workspace's manifest only what cargo reads to
  build the component counts, and a component's tests, benches and examples do not: Q442 and
  Q445, ruled 2026-11-26).
- **Versioned files.** Every plain-text config and project file is TOML and states its
  schema as `format` and `version`; a misspelled key is refused. Portal migrates it or
  refuses it, and never guesses. The one named exception: a fieldbus vendor's description file
  (GSDML, ESI, EDS) sits in a project as its vendor wrote it, an input read and never written
  (the architect, 2026-11-25; `docs/questions.md` Q31, entry 23). Veredas 1's JSON project files are not carried as they are:
  what portal absorbs of them is read into TOML (`docs/questions.md` Q10; the pattern is in
  each `docs/*-schema.md`, from the channel file on: the worked example loaded by the test,
  every key statement the reader's, and, from the catalog on, the text held as the test's copy).
  Law L7 (`tools/leis`) holds every TOML file that is not a cargo manifest and every TOML block of
  a reference to the stamp; one reader in core (`veredas_core::schema`) reads it for every file.
- **New components** start at core's current MAJOR (3.0.0 if core is on 3.x).
- **ORCL** has its own SemVer as a language; controlador states which ORCL versions it runs.

## Naming
`veredas-<nome>`:
- **Portuguese, and it names the role.** Aranha, the spider, crawls the network. Ábaco, the
  abacus, computes. Portal is the gateway. Oficina is the workshop.
- **ASCII ids, accented display names.** Crates and binaries stay plain
  (`veredas-abaco`, `veredas-supervisao`); screens say Ábaco and Supervisão.
- **Exceptions.** `veredas-core` keeps its name. ORCL is a language, not a component, and
  keeps its own crate names (`orcl-std`, `orcl-runtime`). `veredas-wms` keeps the industry's
  acronym. Extensions live inside their host and drop the `veredas-` prefix (`acerto`, an
  Ábaco extension).

## Adding a component
1. **A role nobody covers.** One sentence no existing component already answers, written
   in `docs/<nome>-plan.md` before the code.
2. **Generalization first.** Anything a second component could use is designed for
   `veredas-core` from the start.
3. **Through portal.** All exchange with the outside world goes through `veredas-portal`.
   Exempt: the test tools (maquinar, aranha) and controlador's real-time path.
4. **Fixture first.** Any hardware it talks to has a simulator in `veredas-maquinar`, built
   before or alongside it.
5. **Named and versioned.** A Portuguese `veredas-<nome>`, starting at core's current MAJOR.

## Architecture
Every component meets the outside world (PLCs and OPC UA servers, TCP telegrams, log files,
browsers) through **portal**. Two kinds of exception:
- **Test tools own their sockets.** Maquinar plays the hardware and aranha scans the
  network; neither runs during production.
- **Controlador's real-time path** goes straight to the fieldbus through its NIC. Everything
  else it does rides an embedded portal, the full one with its store and its server (the
  architect, 2026-11-15; this plan first said "portal-lite"); its hardware configuration embeds
  aranha.

`veredas-core` sits underneath everything as a library, not a service.

**Oficina**, the one native application, reaches every component: a local one directly, a remote
target over SSH, where it starts and stops the components' executables, copies files and carries
their loopback interfaces inside the connection. Plant data and commands still go through portal:
Oficina embeds a portal, which talks to the portal embedded in controlador over portal's own HTTP
interface (the architect, 2026-11-13 to 2026-11-16; `docs/oficina-plan.md`).

## Components

### veredas-core: the foundation
Every class and library more than one component needs.
- Scope: shared types (tags, values, timestamps, quality); shared protocol layers (a
  hardened TCP socket; a framing engine driven by a channel configuration schema, with no
  frame layout of its own; a rules engine that reads message fields by configuration; the
  OPC UA client); plain-text file schemas with their version stamps, the channel file being
  the first (`docs/channel-schema.md`); errors, logging and test-fixture plumbing.
- Rules: new functionality is designed as if a second consumer already existed; component
  code moves here once a second component needs it; a library container, never an
  executable, with no limit on what it holds; depends on no other component;
  content-agnostic: names no device, vendor or message catalog, because what a device's
  telegrams mean is configuration (decisions, 2026-11-05).
- From Veredas 1: `veredas-telegram` (its socket, framing and capture only), `veredas-opc`.
- Decided in the briefing of November 2026, not built (`docs/core-plan.md`): the controller's
  state text, one writer and one reader, with the table of reason numbers; the functions that
  drive hardware, the four fieldbus masters, safe in controlador on Linux and callable by other
  crates for testing only; aranha's PROFINET codecs and the OPC UA server code move here. The
  masters' frames are fixed by their standards; the rule that core's telegram framing holds no
  layout of its own stands (`docs/questions.md` Q9, revisited).

### veredas-portal: the gateway
The single point of information exchange between Veredas and the outside world.
- Scope: the data plane (tailing, log families, regex capture; telegram channels configured
  by rules); the DuckDB session store; SSE, windowed REST and the gated write surface; one
  executable, `veredas-portal <project.toml>`, as its shell (Q14, decided 2026-11-09: no desktop
  UI in portal; the operator works through the executable and supervisão's web interface).
- Rules: every component exchanges data through portal, except the test tools and
  controlador's real-time path; writes stay gated (whitelisted tags, master switch off by
  default); a device spoken over TCP is a telegram channel configured by encoding and
  decoding rules (plain text, versioned, in a project folder, as an OPC rule maps tags and a
  log rule captures fields), its data stored like any other protocol's, never vendor code;
  ships a light, embeddable build (controlador embeds the full portal, not the light build: the
  architect, 2026-11-15).
- From Veredas 1: `veredas-core`, `veredas-store`, `veredas-server`, `veredas-desktop`.
- Decided in the briefing of November 2026 (`docs/portal-plan.md`): Oficina embeds a portal too,
  and two portals speak portal's own HTTP interface (HTTPS later), commands on the same link (the
  reading side built, C-095; the commands wait for Q37); the portal embedded in a controller keeps its store in memory as a fixed window (built,
  C-090), records to the drive when the project says so (built, C-091), writes its store at a
  fault (built, C-093), stores the controller's states and faults like any other data (built,
  C-092), and serves OPC UA and Modbus/TCP to other systems (not built: it waits for core's
  server, P-018); the grep over logs at rest is a library of portal's (built, C-094).

### veredas-controlador: the softPLC
Programmed in ORCL (Open Rust Control Language), and in ladder later.
- Scope: ORCL programs in a deterministic scan cycle with watchdog and safe outputs; direct
  NIC access for real-time communication; PLC Hardware Configuration built on an embedded
  aranha; an embedded portal for logging and non-real-time protocols (the full portal: the
  architect, 2026-11-15).
- Rules: the only production component allowed past portal, and only on the real-time path;
  everything else goes through its embedded portal; ORCL stays a translatable subset of real
  Rust, with its own SemVer; controlador states which ORCL versions it runs.
- Builds on: `orcl-std`, `orcl-runtime`, `demos/conveyor`.
- Plan: `docs/controlador-plan.md`, from the briefing of November 2026: the state model, faults,
  forcing and debugging, the shadow test, four fieldbuses, what other systems may read and write,
  and what keeps a machine running for decades (`docs/robustness.md`).

### veredas-maquinar: the bench
Tools that simulate real hardware, so every consumer meets its plant on a bench first.
- Scope: log emitters and a configurable OPC UA server; TCP telegram channels up to a full
  simulated controller, driven by the same rules a portal telegram channel is configured
  with, never by vendor code; automated replies to incoming data, random or rule-based;
  controllable pressure (rates, no-reads, full chutes); later, a 2D/3D plant simulator.
- Rules: fixtures come before the consumer that needs them; a test tool that owns its
  sockets; speaks the real device's wire, so a consumer cannot tell the difference;
  test-only and light: no DuckDB, never portal's store or desktop; may use aranha's codecs
  to emulate the devices aranha scans, so the two never drift apart on the wire
  (`docs/questions.md` Q5).
- From Veredas 1: `veredas-maquinar`, `veredas-trajetorias` (the automated replies only).
- Decided in the briefing of November 2026, not built (`docs/maquinar-plan.md`): bench devices
  for the four fieldbuses, and two extensions inside maquinar, `fisica` and `reflexo`, that
  compute the plant simulator's physics and device behaviour headless.

### veredas-aranha: the network scanner
For setup and troubleshooting, never for production.
- Scope: PROFINET DCP and LLDP first, then EtherNet/IP, Modbus, S7, OPC UA, BACnet; listens
  before it asks and fuses every protocol's answer with provenance; draws the topology and
  diffs it against a baseline.
- Rules: used for setup and fault-finding only, not while the plant produces; a test tool
  that owns its sockets; embedded by controlador as its PLC Hardware Configuration; also
  runs on its own for commissioning.
- From Veredas 1: `veredas-aranha` and its plan.
- Decided in the briefing of November 2026: its scan feeds the compare and merge of controlador's
  hardware configuration and the topology view; its PROFINET codecs move into core when the
  controller needs them (`docs/core-plan.md`).

### veredas-comissionador: the testing platform
Predefined checks on portal data, live or replayed over history.
- Scope: checks run in real time or replay historical windows; its own designer with one
  test file and two views, text or flow chart; script boxes, and custom functions written
  in text then reused as blocks (like ladder function blocks); branching on any outcome,
  with retries; an acceptance report for every run.
- Rules: reads plant data only through portal; drives machinery only through portal's
  gated writes; tests are plain text, diff-able in git.
- Design: `design/comissionador/`.
- Plan: `docs/comissionador-plan.md`; the test file and the function file in
  `docs/test-schema.md` (2026-11-22; the syntax is the assistant's until `docs/questions.md` Q310
  is ruled).

### veredas-abaco: the engineering spreadsheet
For engineering work where Excel gets too tight.
- Scope: a fork of IronCalc modified for engineering; Python macros and custom functions;
  byte-faithful `.xlsx` edits with no Office on the machine; its own `.abaco` workspace
  file; extensions, starting with `acerto` (plant alignment).
- Rules: edits the same engineering workbooks the other components read; fork fixes go
  back upstream to IronCalc where they fit; accuracy is measured against Excel's own
  cached values.
- From Veredas 1: `veredas-abaco`, `veredas-abaco-py`, the IronCalc fork, `abaco-oracle`
  (as test tooling), `python/veredas-acerto` (as the `acerto` extension).

### veredas-supervisao: the web interface
The suite's web interface: a plant watched and operated from a browser. Oficina shows its pages
inside the workbench (the architect, 2026-11-13; this plan first said "the unified web interface
for the whole suite").
- Scope: layouts in 2D (SVG) and 3D (glTF) sharing one set of object IDs; objects that move
  live across the layout; dashboards, charts and tables, absorbing Veredas 1's dashboard;
  several sessions served side by side from one machine; editing in the browser or in
  config files.
- Rules: configuration is plain text, never binary, and 3D models are assets it points to;
  owns no plant connection, every value arrives through portal; every write rides portal's
  gated surface; it starts the plants' portal sessions in its own process from their project
  files (Q19); its plant model is a binding file and an SVG, never a plant's engineering exports
  (Q18); local, no accounts (Q20); 3D after the 2D views are verified (Q21).
- From Veredas 1: `veredas-supervisao` (not its export readers), `dashboard/`.
- Design: `design/supervisao/`.
- Decided in the briefing of November 2026, not built (`docs/supervisao-plan.md`): colour, size,
  position and visibility as expressions of values, computed in Rust; a behaviour editor with
  object types; translatable from day one; green as the colour of a good state. Built on
  2026-11-19: the accent moved from green to lavanda (`docs/questions.md` Q22, reversed).

### veredas-oficina: the workshop
The one native application through which a person sets up, programs, monitors and commissions
every component.
- Scope: a workbench (one project tree for every component, tabbed editors, inspector, docking,
  command palette); every TOML file as a form and as text; portal's and the bench's surfaces
  first, with supervisão's pages embedded; then each component's surfaces as it lands,
  controlador's above all (the ORCL editor, forcing, breakpoints, the shadow test, hardware
  configuration).
- Rules: Qt Quick with its logic in Rust; Windows 11 and Linux; owns no plant connection, it
  embeds a portal and reaches a remote target over SSH; only Oficina and the target change a
  controller's state; translatable from day one; GPLv3, the crates it links under a permissive
  licence; every test drives the real interface.
- New in Veredas 2 (the architect, 2026-11-13). Plan: `docs/oficina-plan.md`.

### A panel HMI: still to be planned
A separate, lighter runtime for small operator panels, whose screens Oficina's HMI creator edits.
It has no name, no technology and no plan yet (the briefing of November 2026).

### veredas-wms: later
A production warehouse management system, structured for the job. It arrives after the
components above, with a dedicated study, then its own plan and development phase. Production
storage lives here, never in maquinar; its structure comes from the study, not from
`veredas-trajetorias`.

## From Veredas 1 crates to Veredas 2

| Veredas 1 | Veredas 2 |
|---|---|
| `veredas-core`, `veredas-store`, `veredas-server`, `veredas-desktop` | portal |
| `veredas-maquinar` | maquinar |
| `veredas-trajetorias` | maquinar (automated replies); its DuckDB store is not carried |
| `veredas-aranha` | aranha |
| `veredas-supervisao`, `dashboard/` | supervisao |
| `veredas-abaco`, `veredas-abaco-py`, IronCalc fork | abaco |
| `abaco-oracle` | abaco, as test tooling |
| `python/veredas-acerto` | `acerto`, an Ábaco extension |
| `orcl-std`, `orcl-runtime`, `demos/conveyor` | ORCL, used by controlador |
| `veredas-telegram` (socket, framing, capture), `veredas-opc` | core |
| `veredas-telegram` (GENIBELT catalog, sort plan, decision client) | not carried: rules a portal channel and maquinar's controller are configured with |
| (new) | comissionador, controlador app, oficina, a panel HMI (to be planned), wms (later) |

## Decisions log
2026-11-05, plan review:
1. Test tools (maquinar, aranha) own their sockets, past portal.
2. Trajetorias' automated replies move to maquinar, with no DuckDB.
3. The telegram and OPC layers move into core, a container with no limits.
4. Acerto becomes an Ábaco extension, without the `veredas-` prefix.
5. Core keeps its name; WMS keeps the industry's acronym.
6. Comissionador: one test file, two views, with script and function blocks and branching.
7. ORCL has its own SemVer; controlador holds the compatibility requirements.
8. A new component starts at core's current MAJOR.
9. Supervisão: 2D layouts in SVG, 3D in glTF, one set of object IDs.

2026-11-05, laying the base (`docs/questions.md` Q1–Q5): the laws live in `tools/leis`; the
review deck is committed; no session log; the plan wins on intent, the contract on status;
maquinar may use aranha's codecs.

2026-11-05, porting core (`docs/questions.md` Q8, Q9): GENIBELT does not belong in core. The
architect: "genibelt is a machine my company manufactures and the interface via TCP socket
should only be something veredas-portal manages, using encoding and decoding rules and storing
the data in the database, as per the other protocols. veredas shall be a generic platform to
build on top of, which reliably manages communication with the outside world, while being
content-agnostic. genibelt does not belong in core, a tcp socket configurable for it does."
Core keeps the socket, its framing and the capture rules engine; the GENIBELT catalog, the sort
plan and the decision client are not carried into the suite as code. Then, on Q9: "Design
configurable framing now": core holds no frame layout; a framing engine runs whatever layout a
versioned channel file describes (`docs/channel-schema.md`), and GENIBELT's layout is such a
file, outside the suite's code.

2026-11-09, planning supervisão (`docs/questions.md` Q18–Q21, the architect): Veredas 1's parsing
of one company's engineering exports is not carried at all; supervisão starts the portal sessions
in its own process; local, no accounts; the 3D view comes later.

2026-11-13 to 2026-11-19, the briefing on Oficina and controlador (the architect;
`docs/oficina-plan.md`, `docs/controlador-plan.md`, `docs/robustness.md`, `docs/questions.md`
Q31–Q45; the list that was reviewed and its review are kept in `docs/briefing/`):
1. A new component, `veredas-oficina`: the one native application, for every component.
   Supervisão and the warehouse system stay web and appear inside it.
2. Controlador's scope is set: its state model, faults, forcing and debugging, the shadow test,
   four fieldbuses with their masters in core, Modbus/TCP and OPC UA to other systems.
3. Only a person, in Oficina or at the target, changes a controller's state (the program may
   stop itself); every
   engineering change needs a switch armed at the target.
4. Controlador embeds the full portal and Oficina embeds a portal; the two speak portal's own
   HTTP interface, commands on the same link.
5. Core gains the fieldbus masters; its telegram framing still holds no layout of its own
   (`docs/questions.md` Q9, revisited).
6. The accent is lavanda; green means a good state (`docs/questions.md` Q22, reversed).
7. Oficina is GPLv3; the crates it links carry a permissive licence.
8. A robustness round for the whole suite, for machines that run unattended for decades: begun,
   not finished. A security round is owed.
9. A panel HMI is a component still to be planned.

2026-11-22, the move to Linux (the architect):
1. Development is on a Linux machine, with a Windows 11 virtual machine on it for testing on
   Windows. The suite green on that machine is the gate; GitHub's run on every push stays as a
   clean-checkout check no push waits for.
2. One session per component, its main developer, for the nine components planned (core,
   maquinar, portal, supervisão, controlador, aranha, comissionador, ábaco, oficina), and one for
   suite releases; an orchestrating session checks their results and carries the questions. The
   warehouse system and the panel HMI stay parked. This overtakes "one member at a time" and
   aranha's wait for the architect's word (`CLAUDE.md`, "Several sessions at once").
3. A new product: the tester machine, a VMware virtual machine on a light Linux distribution
   holding the whole release suite, for testers and designers ("How releases work").
4. Every machine checks out LF (`docs/questions.md` Q46, taken meanwhile).
5. Before a push, a member other than supervisão leaves supervisão's browser tests out of its
   run; supervisão runs them before its own pushes and the orchestrating session runs the whole
   suite on `main`. Asked "Let members other than supervisão skip its browser tests before a
   push?", the architect answered "Yes, skip them". A browser test another member's push turns
   red is so found on `main`, after the push, and answered by the next one (`CLAUDE.md`,
   "Several sessions at once"; the runner's profile `no-browser`).
6. Development builds carry line tables only, for every crate (2026-11-24: "Yes, line tables";
   `docs/questions.md` Q47): a panic names its place and a backtrace still names file and line,
   and a build folder grows about half as fast.

2026-11-25 and 2026-11-26, the open questions put to the architect (`docs/questions.md`: the lines
dated those days under each entry hold the question as it was put and the answer in the
architect's words; each component's plan carries what binds it):
1. The licence: every crate but Oficina states `MIT OR Apache-2.0` and carries its two texts,
   Oficina `GPL-3.0-or-later`, the copyright holder thebdr, and no licence file at the root
   claims the whole repository (Q35). It widens decision 7 of the briefing above.
2. The release member is alforge, repo tooling still (`tools/alforge`, Q430). A release carries
   a SemVer of its own and tags nothing (Q431, Q432); a component's version names every input
   of its build but the toolchain (Q441, with Q442 to Q445 and Q448); the tester machine is
   Debian 13 with Xfce, an OVA published nowhere yet, updated by a command inside it (Q433 to
   Q440), and a bundle carries the Qt its Oficina loads (Q446).
3. Oficina's window is built by default, so a build of the suite needs Qt 6.12 (Q370).
4. On a host that runs both, Oficina and supervisão share one portal instance, started by
   whichever comes first (Q31, entry 22, amending Q19 for such a host).
5. A vendor's description file is a read-only input of a project, and its readers live in core
   (Q31, entry 23; Q45; the contract's P-023).
6. Nothing of Veredas 1's grid or of its Excel host is carried, and acerto stays outside this
   repository, which keeps the extension point and a public example (Q341 to Q343, amending
   decision 4 of 2026-11-05).
7. The robustness round is ruled through (`docs/robustness.md`; Q36 to Q42 and Q234 to Q237),
   with the specification of a live takeover (Q32, `docs/controlador/live-takeover.md`). Nothing
   beyond the controller and its embedded portal counts as critical. On a controller's drive
   the oldest record gives way at a size limit; a project's store on a PC keeps Q16's rule.
8. The briefing review's majors and minors are ruled entry by entry (Q31), its security entries
   among them: a session token with Host and Origin checks for portal and supervisão, Unix
   sockets for controlador's engineering channel, a project that runs nothing when opened, text
   from outside shown as plain text. A controller may be used without a credential, which
   Oficina discourages by a warning. Three points wait for the security study: certificates
   after 2038, a signed download, a keyed check on altering requests (Q43).
9. Release 1 serves discrete IO, written as ORCL text with a completed standard library;
   technology objects come later and ladder becomes editable in release 2 (Q31, entries 40 and
   41).

2026-12-08, the first deliveries for testing (the architect: "we need to start delivering some
packages for testing, so let's pause some of the packages and focus on the ones that matter now"):
1. The focus: oficina ("as the gui for testers to set up and monitor their environments"),
   comissionador and supervisão; core and portal work "when needed" for those, and so does the
   bench (maquinar), the fixture and the conveyor a tester tries first; the release member
   (alforge) delivers.
2. Paused until the architect says otherwise: controlador with ORCL, ábaco and aranha.
3. The first tests are "commissioning activities such as automated tests and continous monitoring
   on a conveyor system", whose controller is reached over "opcua and logs", what portal reads
   today. The monitoring is "A person watching the page" (asked which is built first, against
   unattended recording over days and notifications): supervisão's layout and dashboards on a
   screen during commissioning.
4. One portal instance shared on a host by what tests and what monitors (Q31, entry 22, ruled
   2026-11-25) is a priority: until it is built a test run and supervisão's host each start a
   session of their own on the same plant.

2026-12-09, a first package for testers this week (the architect):
1. Asked "Cut a first package for testers this week, with clauses green but not all verified?",
   "Yes, this week". The package is what `main` holds green in the whole suite at its cut:
   supervisão's page, comissionador from the command line with a worked first test, the bench
   playing a conveyor plant, Oficina's window as far as it stands, in the tester machine. A clause
   still in its refute rounds ships; verifying goes on behind the package, and what a tester
   reports goes before the next round.
2. "log trailing is a priority": of Oficina's surfaces it is not one to leave out of a delivery,
   and portal serves a log's lines for it next after the shared instance.

2026-12-09, the crates the workspace does not list (the architect, `docs/questions.md` Q50): asked
"Q50: should L5 follow a component's dependencies through crates the workspace does not list?",
"Yes, L5 follows them". Law L5 follows a component's dependencies through the crates of the
repository that the workspace does not list, however many, and judges a member reached that way
as the component's own edge against its row of the map (C-005). Both routes Q50 named are closed
by it: an excluded crate and a crate cargo takes into the workspace by itself give a component
nothing its row refuses. Such a crate is not judged itself, so Oficina's spike stands as it is.

2026-12-09, the SSD's writes (the architect): "the sessions have written 900GiB to the ssd in the
last few hours, I suppose this behavior can be optimized, and even if each session keeps its own
build cache only i can not justify all this data transit. the 30GB cahe limit is translated to
recompiling often and it is also slowing down the development and testing I guess." Measured the
same night from each session's process counters: the release member 280 GiB, Oficina 195, the
orchestrator 110, core 106, comissionador 86, portal 68, ábaco 42, supervisão 40. A test
executable is about 240 MB (the bundled engine is linked into each), a workspace test build links
190 of them (14.5 GB), and the pre-push run built all of them to run a few. Answered and done:
1. The pre-push run goes by package (`CLAUDE.md`, b6608a2c); a mutant's run names its test files;
   no copy of the seed per refute round; no build folder is reset for its size (the limit of 30 GB
   is lifted, a sweep of stale units replaces it).
2. On the release member's 280 GiB: "in the development phase, is it really necessary to update
   this part every change? the app has never seen a real environment or user yet". As the
   orchestrator reads it (its reading, not the architect's words): a cut in the builder machine
   and a record on a real machine are made for a package handed to people, not at each change or
   refute round; between packages the release tool's own tests run without a machine, and a clause
   the machine proves waits for the next package's record.
3. On linking the engine as one shared library in development builds: "yes". Portal designs it; a
   release cut stays as it is.
4. On dropping line tables for third-party crates in development builds (`docs/questions.md` Q47,
   in part): "maybe it's worth dropping it, and re enabling in particular cases only".

2026-12-09, later the same night (the architect), three answers that settle the entry above:
1. On the orchestrator's reading of point 2 ("Machine images at every change: no, it is not
   necessary"): "let me decide when it has to rebuild its output". The release member makes no cut
   in the builder machine, no machine and no image until the architect says so, the package's own
   included; the orchestrator asks at the cut-off. This replaces the orchestrator's reading above.
2. Told that dropping third-party line tables costs every build folder one rebuild of about 10 GB
   and pays back within a day by the orchestrator's estimate: "all decisions are long term focused,
   unless stated otherwise." So the change is applied (the workspace manifest), and the sentence is
   a standing rule for every later decision: the long-term effect decides unless the architect
   states another horizon.
3. sccache is in front of every compile on the development machine since 03:38 (the architect:
   "sccache is installed but isn't set up in your Cargo config, so nothing is shared between
   worktrees"), with the worktrees listed as its base directories so that they share the engine's
   objects (a second build folder took 293 of 296 from the cache, 2m25 down to 47 s).

2026-12-09, a stopping rule for refute rounds (the architect). A clause's refute rounds end when
two consecutive rounds find only gaps in its tests, the code under test being right: the clause is
then verified, and what the last round found is listed in `.zen/residuals.md` to be managed
later. A round that finds the code wrong, or a statement of the clause false, starts the count
again. Reason: fourteen rounds on C-005 in one night, of which two corrected the law and twelve
added tests to a law that was right, at about a hundred thousand tokens a round; the test file
had become several times the size of the law.

2026-12-09, where the shared engine's table lives (the orchestrator; portal's C-104 leaves the
place to it). The table that makes a development build link the database engine as one shared
library (`docs/portal-plan.md`, "The engine as a shared library in development builds") is one
file on the development machine, `~/.cache/veredas/duckdb-shared/cargo-config.toml`. A tree builds
with it when a `.cargo/config.toml` in a folder above the tree is a link to that file.
- Linked in two kinds of place: `.claude/worktrees/.cargo/` in the main checkout, above every
  member's worktree at once, and each member's folder under `~/.cache/veredas/`, above its critic
  trees.
- Never inside a tree. The first placement, a link at each worktree's root (05e8ff21), lasted
  ninety minutes: supervisão's `component` test refuses a cargo configuration from its crate's
  folder up to the tree's root, and portal's first gate with the link went red there. A folder
  above the tree is that test's stated limit, and the table replaces no source.
- Never linked, so that they build the engine static, as shipped: the main checkout, the
  orchestrator's whole-suite tree (the one regular run of the shipped shape on this machine) and
  `~/.cargo/`.
- The release member's worktree stands under `.claude/worktrees/` and reads the table like the
  others. A cut refuses a tree that reads it (alforge, 3e66adca), so a cut runs from a tree
  outside that folder; which tree is the release member's to state in its plan before the next
  cut.
- When the lock moves `libduckdb-sys`, portal's script is run again and the one file takes the
  table it prints; until then portal's `engine` test is red by name.

2026-12-09, a gate in two passes (the orchestrator, inside the rule of 2026-11-22 that a run
holding a test that measures time or drives a browser goes one at a time on the machine; contract
C-300). A run that holds no such test never needed the machine's lock, yet every gate held it for
all its tests: the whole suite 31 minutes, core's gate 30, three runs waiting behind it.
- Measured on de560f2e, 24 cores: the 206 tests that measure time take 6 minutes, a test at a
  time; the 2840 others that drive no browser take 6 minutes with no lock. Run side by side, both
  passes were green, the timed one as fast as with the machine quiet.
- `.config/nextest.toml` names the timed tests as the group `timed`: every override that gives a
  test every thread of its run.
- `tools/gate.sh <selection>` builds, runs every test the runner's file puts in no test group
  with no lock, then every grouped test (`timed`, `browser`, any group added later) behind
  `/tmp/veredas-suite.lock`. It is a member's run before a push and the orchestrator's
  whole-suite run. A test that needs a quiet machine is given a group in the runner's file by
  its member's word; the script does not change for it.
- Every package, test binary and test an override of the runner's file names is looked up in the
  tree's sources by a test of `tools/leis` (since 2026-12-09: a renamed test had left its group
  unnoticed). A member that renames or removes a test named there changes the name there in the
  same commit; the file's groups and which tests they hold stay the orchestrator's.
- A selection with no grouped test never asks for the lock (since the evening of 2026-12-09): the
  script has the runner list the selection's grouped tests first, and only a listing that
  succeeds and names none spares the locked pass.
- A timed test now runs beside other sessions' other tests, as it always ran beside their builds,
  and an ungrouped test runs at the machine's full width beside other sessions' runs. The first
  whole-suite run through the script (40a62b70) showed the second: two of Oficina's window tests
  red in the unlocked pass and green alone. Such a test goes to its member, who makes it hold on
  a busy machine or names it for a group; a timed test red in a gate goes to the orchestrator
  with its output, and the count decides whether the passes stay apart.

2026-12-09, after the review of the sessions' shared memory (the architect, each point ruled on
its own):
1. The repository first. The repository holds everything that is not about the architect; a
   session's memory holds how the architect wants the sessions to work, and pointers. Carried
   out in `CLAUDE.md`'s "Working rules" and in `.zen/practice.md` (bb53f3f7); the notes those two
   hold leave memory.
2. The Windows desk's export of 2026-11-22 (`HANDOFF.md`, `handoff/`) left the clone for
   `~/.cache/veredas/handoff-2026-11-22/`. It was out of date (the pre-push run, the seed copy)
   and told a session to relay the architect's answers as quotations. Nothing reads from it.
3. The first package has no date. It is cut when it is ready and the architect orders it. The
   orchestrator reports when `main` is green in the whole suite with the package's contents in
   (supervisão's page, comissionador from the command line with a worked first test, the bench
   playing a conveyor plant, Oficina's window as far as it stands) and asks for the order then.
   The words "this week" in the entry of 2026-12-09 above no longer bind, and the clock times
   once sent to the members are withdrawn; the rest of that entry stands.
4. The contract is slimmed by a pilot, then on touch. The orchestrator takes one law's clause
   down to two or three sentences of intent, its test link and its evidence link, the rest moved
   to the clause's file in `.zen/evidence/`, and checks that the clause's run and refute records
   stay fresh and that the turn-end gate accepts it. If that holds, each member slims a clause
   the next time it touches it: no campaign, and nothing held up for the package. If it does
   not, the orchestrator reports what failed before anyone else slims a clause.
5. No session reads, writes or names files on the architect's Drive.

2026-12-09, who joins the shared instance, and its write switch (the orchestrator, inside the
rulings of 2026-11-25 on Q31 entry 22, Q313 (c), Q314 (b) and Q320 2 (a), and the entry of
2026-12-08 above, point 4). Portal's shared instance is on `main` (C-099 to C-102) and Oficina
joins it (C-254, C-255); Oficina's check of C-254 against the contract found the other users'
texts silent or stale on it.
1. The switch. A shared instance's switch is armed while its project arms it or a member holds
   an arm, placed through the instance's own route on the loopback behind its token; a member's
   leaving releases its hold. That is how "the run arms and disarms" (Q314 (b)) and "left as
   found" (Q320 2 (a)) hold when the session is another process's. "Set in process, never over
   the wire" stands for a session a process starts for itself, and for every page: a page never
   arms, and supervisão's host never passes the route through. The texts that say it of every
   session (C-044's statement, `docs/project-schema.md`, supervisão's and Oficina's plans) are
   corrected by their owners.
2. Comissionador. A live run joins the project's instance, or starts it, and arms by a member's
   hold; the session in the run's own process stays behind the same `Plant` (Q313 (c)) where its
   plan keeps it. It is comissionador's next work.
3. Supervisão. Its host reaches a plant through the shared instance alone, in the order its note
   of 2026-12-09 gives (C-049, C-050, C-052, C-053, C-054, C-048, C-047), after the forms
   (C-055); the long-run test of the page (C-056) follows on the joined host. One path, so the
   tests drive what a tester runs and the host's graph loses the database engine. Its one-time
   cost: each of those clauses changes its test and goes back through its refute rounds.
4. Until its join is on `main`, a member's clause states the limit: a run, or a host's session,
   is a second session on the same plant with a switch of its own, unseen by the instance's users.
5. A release holds `veredas-portal` of its own release beside every executable that joins an
   instance; the release tool checks it.

2026-12-10, a crate's tests as one program (the orchestrator, inside the entry of 2026-12-09 on
the SSD's writes: a build writes only what the change in hand needs). Measured again on
2026-12-10: 2584 GiB in the 43 hours since boot, and 100 to 250 GiB an hour with core, the bench
and Oficina at work. What was done on 2026-12-09 holds (line tables only, no incremental
compilation, the shared engine in members' trees, the compile cache, the sweep). What is left is
the count of test programs: 161 of 76 MB, 12 GiB together, one for each file under a crate's
`tests/`, each linking its crate's whole dependency tree; a change to a crate links again every
program standing on it. Comissionador tried its 13 as one, in a scratch tree: 1102 MB of programs
became 161, a line in its library writes 246 MB where it wrote 1187, the same 176 tests pass in
the same time; a test-file edit and a critic's mutant build compile all of the crate's tests, one
to two and a half seconds more there.
1. What is decided. A crate's tests are one test program, its test files left in place
   (`autotests = false`, a `[[test]]` named `suite`, a `tests/suite.rs` declaring each file as
   a module), with a second only where cargo needs one for a feature or a harness. The laws'
   tests stay one program a law. The form in place was taken the same evening, in place of
   moving the files as the pilot did: supervisão found that aranha's test reads supervisão's
   and core's test files by path, and a moved file changes every clause's test link, every doc
   that names it and every relative include in it.
2. Its scope and order. Comissionador moved first, as the pilot (18646a84). Each other crate moves
   at a clause boundary of its member, named by the orchestrator, one crate a commit; portal's
   waits for its session. One `git revert` takes a crate back.
3. What changes for a member. Its manifest, one new file, a line in each test file, its run
   records' commands and its names in the runner's file; a clause's run and a mutant's run
   filter by module. Its clauses' test links and its docs' paths stay. The practice file has the move, the two commands and the cost
   (`.zen/practice.md`, "Builds" and "Refute critics").
4. How it is checked. The runner lists the same tests before and after, by name less the module;
   the law that reads the runner's file is red on a name left behind and on a test file that no
   test program names (C-300); each clause's run is recorded again; the orchestrator's whole-suite run reports what its build writes.
Two levers the trial named are not decided: what the compile cache's server writes (its cache is
at its cap, so each miss writes an entry and evicts another), and a test program's symbol names
and line tables, about half of its bytes.

2026-12-13, who the peer of a passed request is (the orchestrator; Q132). `PeerClient::forward`
(C-105) hands an answer back "as it came", and nothing said who answers. Seven refute rounds
found one to three faults of the code each, without falling: more and more of them in the reading
of answers no portal instance writes (two lengths that differ, a folded header line, a value that
is no UTF-8, trailers without end), and two of round 6's were regressions of round 5's answer.
Each answer no instance writes that the client learned to read was the next round's ground.
1. The peer of a passed request is a portal instance of this suite. "As it came" is claimed for
   what such an instance writes, which C-105 lists from portal's own server.
2. Every other shape of an answer is refused by name: a typed error saying which shape, within
   the same bounds, never passed on, never repaired, never guessed. An interim answer, trailers,
   a folded line, a value that is no UTF-8 and lengths that differ are such shapes, unless
   portal shows that its own instance writes one.
3. Against any peer, portal's or not, two things hold and stay under test: every read is
   bounded in bytes and in time, and the client neither waits without end nor panics.
4. A peer that is not portal's is a decision of its own, and reopens Q132's option (b).
What changes: portal restates C-105 and turns what the client reads beyond point 1 into refusals;
a critic of C-105 is told this boundary; supervisão's host hands a refusal on as it does any
failure of the instance (C-049). Checked by C-105's tests: each refused shape by its name and the
two bounds of point 3 against a stand-in that is not portal, exactness against portal's server.

## Next steps
1. Record each decision above where it applies (component plans, `docs/questions.md`).
2. Reshape the workspace: move and rename crates per the table; drop the shared version.
3. Cut `2.0.0-alpha.1`: every component on the new scheme, building and tested.

Borders first, then features.
