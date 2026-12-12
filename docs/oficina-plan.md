# veredas-oficina: the plan

The workshop of Veredas 2; screens say Oficina. `docs/veredas-plan.md` ("veredas-oficina: the
workshop") wins on intent; `.zen/contract.md` (P-015, and C-250 on) wins on status. Its crate began
on 2026-11-25 ("The crate", below), after the own-shell spike's verdict. This file
holds what the architect decided in the briefing of 13 to 16 November 2026 and in the rulings of
15 November on its adversarial review. The list that was reviewed and the review itself are kept as
they were delivered (`docs/briefing/deliverables.md`, `docs/briefing/review.md`); where they differ
from this file, this file is the later word. What is not decided is a question in
`docs/questions.md`, named under "Open" below; nothing open is written here as settled.

## The role nobody covers
**Oficina is the one native application through which a person sets up, programs, monitors and
commissions every component of the suite.**

No other component answers this. Portal and the bench are a library and an executable each, with
no desktop interface (`docs/questions.md` Q14, Q12). Supervisão is the web interface a plant is
watched through; it stays web, and so will the warehouse system. Oficina shows their pages inside
its own window and adds what a browser page is not asked to be: the engineering tool of its three
users, the PLC programmer, the commissioning technician and the software engineer.

## Scope

### Foundations
- **Shell in Qt Quick (QML), logic in Rust** through the cxx-qt bridge, kept behind one seam so
  the bridge can be replaced (The Qt Company's own Rust bridge was a technology preview when this
  was decided). C++ wherever Qt needs it, with no limit. The bridge is looked at again when Qt's
  own leaves preview, in 2027 (minor 51, Q31, ruled 2026-11-26).
- **QML may hold view logic** (formatting, animation, selection), never project or plant logic.
- **Windows 11 and Linux**, Linux through X11 compatibility first. No Windows 10 and no ARM build:
  an ARM device runs components only. Each Oficina release pins one Qt version (minor 51), Qt
  6.12.0 today. On Linux Oficina chooses X11 itself unless the person names a platform (Qt's
  `-platform` or `QT_QPA_PLATFORM`), so on a Wayland desktop it runs through XWayland, as its
  tests ran; Wayland is claimed once the window's tests run on a headless Wayland compositor (Q372,
  ruled 2026-12-08, "X11 itself, Wayland later"; C-252: left alone, Qt 6.12 tries Wayland first
  wherever a compositor answers, so Oficina puts `-platform xcb` first on Qt's command line when
  `QT_QPA_PLATFORM` names nothing, and a `-platform` the person writes still wins).
- **Hosts without a GPU are virtual machines only** (Hyper-V, VMware, VirtualBox, Linux guests).
  There everything except 3D works: Oficina detects software drawing before its first window, runs
  with Qt Quick's software backend, switches effects off, starts the embedded browser in software
  mode and says so; the 3D view is unavailable (minor 52, Q31, ruled 2026-11-26, against the
  review's wording, which kept the normal pipeline over a software rasteriser). The spike measured
  both: the normal pipeline over llvmpipe and WARP, and the software backend on `offscreen`, where
  points 1, 2, 3, 5 and 7 passed (point 6, below). The software backend on a display is for the
  drawing probe's clause to run.
- **An embedded Chromium** shows supervisão's pages and the warehouse system's, and hosts the code
  editor (Monaco). Where Chromium cannot draw: a plain native text editor, and web pages open in
  the system browser.
- **Docking through KDDockWidgets**: panes float to other monitors, drag to re-dock, named layouts
  are saved and restored. Auto-hide side panes are written here, because the library has none on
  its Qt Quick side. Docking across monitors is not declared outside the suite (entry 29's third
  option was not chosen, Q31): it is proven where a display is, not headless.
- **3D in Qt Quick 3D**, view-only first, its behaviours chosen from ready-made ones only (entry
  31, Q31); on a host with a GPU only (minor 52).
- **Translatable from day one**, the interface alone: a component's state text and its logs stay
  English.
- **The components' names stay Portuguese on screen** (law L2): where a screen presents a
  component, its role shows as a subtitle, and the command palette matches unaccented spellings and
  English aliases (minor 54, Q31, ruled 2026-11-26).
- **The accent is lavanda `#B9A9E8`** (soft `#2B2838`, outline `#494360`, text on the accent
  `#12101C`; the hover and data-series tint `#CFC3F2` is the assistant's proposal). Green
  `#30D158` means a good state and is never the accent (`docs/questions.md` Q22, reversed on
  2026-11-15). Every state has a mark and a word, so it reads without colour (the design's rule,
  `docs/design/README.md`; entry 43, Q31, ruled 2026-11-26): good, warning and fault are one khaki
  under the most common colour blindness. The outline keeps its tone (the review's `#7A7399` not
  chosen). A light theme joins the list (entry 43), its tones set with the first code that draws
  it.
- **Licence GPLv3.** Every crate Oficina links carries a permissive licence that GPLv3 accepts, and
  a check of dependency licences runs in CI (the architect, 2026-11-15). The suite's permissive
  crates state `MIT OR Apache-2.0` and Oficina `GPL-3.0-or-later`, the GPL version 3 text beside
  its manifest (`COPYING`), the licence files' copyright holder thebdr (Q35, ruled 2026-11-25).
- **Two tiers of proof** (entry 29, Q31, ruled 2026-11-25): logic is proven on the Rust model, and
  each surface by a Rust test that drives the real interface through the Spix tool, the own-shell
  spike being the gate both stand on.
- Qt Creator was dropped as a base and is kept as a reference.

### How it reaches a target
- **Over SSH.** The components on a target keep listening on the loopback. Oficina logs in by SSH,
  over the same LAN or a VPN, starts and stops the components' executables, copies files, and
  carries their interfaces inside the connection. No accounts of its own (Q20 stands). Loopback is
  no boundary (entry 33, Q31, ruled 2026-11-25): portal and supervisão require on every request a
  random token per session, handed over SSH, and check `Host` and `Origin`; controlador's
  engineering channel is a Unix socket (a named pipe on Windows) under the system's permissions.
- **Pairing is one step** (entry 42, Q31, ruled 2026-11-26): Oficina creates the key and installs
  it on the target. Not chosen: opening the project from the target, and one connection view.
- **A controller may run without a credential**, permitted and discouraged (Q43, ruled
  2026-11-26): Oficina warns at each connection to a controller without a credential; the
  controller itself raises nothing.
- **An older controller** (Q235, ruled 2026-11-26): Oficina speaks its versions for everything
  short of a download (connecting, reading the state and the records, watching, forcing), writing
  only what that controller reads. A program download to a controller older than Oficina's release
  is refused, the controller's update offered first. No interface is frozen as a rescue path. How
  far back Oficina speaks is Q371.
- **Portal to portal.** Oficina embeds a portal (amended: it runs no session in its own process,
  but starts or joins the host's shared instance, Q31 entry 22 and the decision of 2026-12-08;
  C-254), and that portal talks to the portal embedded in
  controlador (the architect, 2026-11-15) over portal's own HTTP interface, "http (https, later)"
  (2026-11-16): the event stream, the windowed reads, the gated write surface. The interface
  answers on the controller's loopback only. On a host that runs supervisão too, Oficina and
  supervisão share one portal instance for a project: whichever needs it first starts it, the other
  joins, and it stops when the last leaves (entry 22, Q31, ruled 2026-11-25; Q19 amended for such a
  host). SQL over a running session's store goes through a read-only route in portal.
- **Commands travel on the same link** (2026-11-16): forcing, breakpoints, downloads, start, stop
  and acknowledge. Portal carries them and controlador handles them behind its portal, where the
  commissioning switch is checked (`docs/controlador-plan.md`).
- **Everything that alters the controller is robust**: "every bit of data that alters the
  controller shall be robust, that includes commands such as variable writes, breakpoints setting,
  state change" (the architect, 2026-11-16). A download carries a hash, "so no corrupted program
  may run". Ruled of Q37 on 2026-11-25: each altering request carries a SHA-256 of its content
  (HTTP's `Content-Digest`, RFC 9530) that the controller checks before acting; a change is
  applied whole, at one point of the scan; and a request whose answer is lost is shown as
  "unknown", its outcome asked of the controller by the request's number, never assumed. What
  Oficina shows as done is read back from the controller (the value now in memory, the new state
  text, the whole breakpoint list), never an echo of what was asked, and a write's answer says how
  far it got, applied and then saved. A command passes portal's write switch and then the
  commissioning switch (Q37). A signature over a download's manifest and a keyed check on each
  altering request wait for the security study (Q43, 2026-11-26).
- **Only Oficina and the target change a controller's state** (2026-11-15): a person does it in
  Oficina or at the target, and the program may stop itself. Supervisão, SCADA, MES and other
  controllers read the state and never change it.
- **The commissioning switch is not Oficina's to set.** It is a file on the controller's operating
  system that is not writable from outside; a person arms it at the target. Every engineering
  change needs it armed; reading and stopping are free.

### The first release
The workbench, with portal's and the bench's surfaces and supervisão embedded. It does not wait for
controlador. Its surfaces come in an order (entry 30, Q31, ruled 2026-11-25): the shell, the tree,
form and text, the target over SSH, session control and health, log trailing and supervisão's tabs
first, the rest in point releases.

- **Workbench only**, no guided or task view: one project tree covering every component, tabbed
  editors, an inspector, messages and a command palette; a target selector, and a status bar
  showing the target, the switch's state and the running download.
- **Every TOML file opens as a form and as text**, two views of one file. The form is built from
  core's types (entry 30, Q31, ruled 2026-11-25), read as each reader's own types (Q49, ruled
  2026-12-09, "Each reader's own types"): each format's schema is generated from the types of the
  member that reads it, by one mechanism core provides, and committed as a file per format that
  Oficina reads as data; no reader moves. Edits round-trip and keep comments. The two meet
  as "Answers to portal and core" below says: the format's schema gives the form its shape, the
  document its values; a format with no schema yet gets the form of its values alone.
- **Compare** offline against online and offline against offline. No Git integration.
- **Portal's surfaces:**
  - an OPC UA address browser that writes the polling rules;
  - a capture-rule tester: sample log lines against a rule, live;
  - a telegram frame designer with a live hex view of real traffic, decoded by field;
  - the project's sealed secrets file;
  - certificates (the OPC UA trust list) wait for Q52 (2026-12-10): core's OPC UA client speaks
    SecurityPolicy None alone and accepts any server's certificate, so there is no trust list to
    keep; until the ruling the first release reads OPC UA unsecured, its stated limit, and nothing
    of the surface is built. When the session pane (C-254) is next touched, an OPC UA source says
    it is read unsecured, its clause amended then;
  - session control and health: start or join, leave (a shared instance stops when its last
    member leaves, C-099), per-source state, lag, reconnects;
  - log trailing, and grep over logs at rest, very large files included;
  - a database explorer for the DuckDB store: tables and views, SQL through portal's read-only
    route, a result grid, CSV export (a cell that would read as a formula neutralised, entry 34),
    snapshot;
  - one scope for any live or stored signal, reused later for controller variables.
- **The bench's surfaces:** the bench file editor; a traffic monitor with decoded fields; starting
  a bench beside the portal session that reads it. Later: the live pressure panel.
- **Supervisão's pages** embedded as tabs.

### The first delivery for testing (2026-12-08)
The architect, 2026-12-08 (`docs/veredas-plan.md`, decisions): deliveries for testing start,
Oficina "as the gui for testers to set up and monitor their environments", the first tests
"commissioning activities such as automated tests and continous monitoring on a conveyor system"
reached over "opcua and logs"; continuous monitoring is "A person watching the page" (the same
day). Controlador and the
target over SSH wait with it. So the delivery is the first release's surfaces in their ruled order,
each a clause of Oficina's block proven by a test that drives the real window (two tiers):
1. **The platform** (C-252, Q372): X11 on Linux unless the person names one; see Foundations.
2. **Form and text** (C-253): every TOML file of a project opens as text and as a form; the tester
   writes a project file, a binding and the host's file with it. The document keeps every
   comment, space and quote: a form edit writes the new value's text in the old value's place,
   in its quoting and radix, and parses the text again (the spike's point 2 read values and spans
   with `toml_edit`; writing the whole document back through it regrouped dotted keys and
   requoted strings, C-253's first refute round), each line's own ending and a byte-order mark
   put back. A text that does not parse, typed or read so, is held and marked at its line and
   column, the form waiting at the last text that parsed. The text view serves every format at once, a test file's
   own grammar included; the form of C-253 is the form of the document's own values, every TOML
   file at once. **The form shaped by a format's schema** (C-258) comes once the schema files
   exist (below), first `veredas-project`, `veredas-binding` and `veredas-supervisao`.
3. **Log trailing** (C-255): a log source's lines as they arrive, the matched and the unmatched
   (below, "Log trailing: what it reads"). Ahead of session control since the architect's "log
   trailing is a priority" (2026-12-09, `docs/veredas-plan.md`): not a surface left out of a
   delivery.
4. **Session control and health** (C-254): start the project's portal session or join the one
   running on the host, leave it, and watch each source's state, lag and reconnects and the
   session's counters, as a person watching a page.
5. **Supervisão's pages as tabs** (C-256): the project's views opened in the window's web view as
   top-level pages (supervisão's pages refuse a frame).
6. **A test run and its report** (C-257): the test's gated writes and the session's replies listed
   and confirmed by their fingerprint (Q314, Q320, Q321), the run followed step by step, its record
   kept, noted and signed by a typed name; the record drawn as PDF (Q312) is C-259 (below, "A kept
   run's record drawn as a document").
Grep over logs at rest, the store's explorer and the rest of the first release follow in point
releases. The target over SSH waits with controlador: the first plant is read by portal over OPC UA
and from log files it reaches (a local path or a share), so SSH serves no tester yet; it comes back
if a tester's logs sit on a machine portal reaches by no share.

**How Oficina meets the others.** Oficina runs no session in its own process: it starts or joins
the host's portal instance (Q31 entry 22: the first of Oficina and supervisão starts it, the other
joins, it stops when the last leaves, so it lives in a process of its own) and talks to it over
portal's HTTP interface; it starts supervisão's host and comissionador's runs as their executables
and reads what they print and write. Its graph stays core's and a portal client's, never the
engine's, so a build of Oficina compiles no database (L5: its `MAP` row, core and portal, is a
contract change carried with its first edge to portal).

**What each surface needs, asked through the orchestrator** (2026-12-08; nothing of it built):
- **Core and the formats' owners, for the form** (entry 30's "(a) Forms from core's types": "the
  form schema is generated from core's Rust types, one source for reader and form"). Today every
  reader is a private serde struct and nothing describes a format's fields. Asked: a description
  of a format in core (each field's key, kind, whether required, its default, its text), produced
  from the reader's own types by each format's owner (portal for `veredas-project`, supervisão for
  `veredas-binding` and `veredas-supervisao`, maquinar for `veredas-bench` when the bench is in
  use), and kept in the repository as a file per format and version that the owner's test
  regenerates and compares, so Oficina reads it without linking the reader's crate. Ruled so
  (Q49, 2026-12-09): core builds the mechanism (JSON Schema from the reader's serde types, the
  suite's stamp wrapped on by `veredas_core::schema`, a drift test each owner runs) and tells the
  owners what to derive; portal's project file and supervisão's binding and host file come first,
  and with them C-258.
- **Portal, for session control and health, log trailing and the runs to come:**
  - the shared instance: started by the executable for a project file, found by another process
    on the same host (an instance file naming its address, its token and its process), joined and
    left by a hold that ends when the holder goes, stopping when the last hold ends;
  - a token on every request and the `Host` and `Origin` checks (entry 33), the token read from
    the instance file;
  - per source: its reconnects counted and its lag as a figure, beside today's state, count and
    last arrival (`/api/session`); typed in portal's client, not only in the raw JSON;
  - a log source's lines served, unmatched ones included (today a line no rule matches is counted
    and dropped): the last lines kept and the new ones as events, as "Log trailing: what it
    reads" below says line by line;
  - portal's client (C-095) in a build without the session, the store and the engine, so Oficina
    links it (a client feature), with the new calls in it.
- **Supervisão, for its tabs:** starting its host for a project and reading its address in a form
  made for a program (today the line "serving on http://…" on standard output); each view's
  address (`/api/sessions` and the view's `#` name, already served); and, once portal's shared
  instance exists, its host joining it rather than starting its own sessions.
- **Comissionador, for the run:** its executable giving a screen what the library holds in
  process: the list of a test's gated writes and the session's replies with their fingerprint for
  a test and a project; a run started with that fingerprint confirmed, its events (step started
  and ended, criterion, write, end) printed as one JSON object a line and the record's folder at
  its end; and `note` and `sign` on a record. Oficina reads the record (`veredas-report`) itself
  and draws its PDF.
- **The switch of a shared instance** (asked 2026-12-08; settled 2026-12-09, `docs/veredas-plan.md`,
  "who joins the shared instance, and its write switch"): a run that joins the instance arms by a
  member's hold, placed through the instance's own route on the loopback behind its token and
  released when the member leaves (C-099), so the run arms at its start (Q314) from its own
  process; "set in process, never over the wire" stands for a session a process starts for itself,
  and a page never arms. Oficina's Session pane holds no arm (C-254); the run's arming is
  comissionador's, joined, and the screen that confirms its writes Oficina's (C-257).

**Log trailing: what it reads** (C-255, 2026-12-09, for portal to build to). Portal today holds
each line as `LineEvent { source, seq, arrival_unix_ms, parsed_ts, line }` (`source.rs`), tries it
against every rule in project order (a line may match several), stores a matched line as a row
without its text and drops an unmatched one uncounted; nothing serves lines. What C-255 reads:
- **Per line**, in an event and in a page alike: `source` (the log's id), `seq` (portal's dense
  per-source number, already kept), `arrival_ms` (when portal read it), `ts_ms` (the log's parsed
  stamp, C-038, or null), `text` (the line as decoded, its line ending gone, already kept), and
  `rules`: the names of the rules that matched it, in project order, empty for an unmatched line.
  Later, not in the first delivery: each matched rule's captured values, the member file of a
  family the line came from, and the groups whose value failed its type.
- **The new lines** as an event on `/events` (`event: lines`, `{"type":"lines","lines":[...]}`,
  in chunks as `data` is); a dropped stretch is known by its `seq` and filled from the kept lines.
- **The kept lines**: the last 5 000 lines of each source in portal's memory (matched and
  unmatched; a figure portal may move, stated in its answer), read newest first before a `seq`:
  `GET /api/log/lines?source=<id>&before=<seq>&limit=<n>` (limit at most 2 000, as the table
  route), answering `{lines, first_kept}`, so the view pages back to where portal's memory ends.
- **Per source in `/api/session`'s health**: `unmatched`, the lines no rule matched, beside
  `count`.
- **In portal's client** (`peer`, the build without the engine, which exists): `log_lines(source,
  before, limit)` and `PeerEvent::Lines`, typed, so Oficina reads no raw JSON.
- **Oficina's edge to portal**: its `MAP` row (core and portal, the `peer` feature alone) and C-005's
  list of portal's users, a contract change carried with this first edge (L5), asked through the
  orchestrator.
- **How the window reads a log** (C-255's sixteenth refute round): its kept lines first
  (`log_lines` after its last place held, all of them when it starts), then its line stream after
  them, read so again when the stream ends. The kept lines are placed by their stamps however far
  behind another log's (an instance joined after it has read for a while serves them a log at a
  time); a line read live more than ten seconds behind the newest line read from any log is taken
  as read after the clock stepped back and goes last.

What a tester does with them: **follow** (the newest line kept in view as lines arrive, on by
default); **pause** (scrolling up or Pause stops following; arriving lines are kept and counted,
"1 234 new", and Resume goes to the newest); **filter** (by source, one, several or all, merged by
arrival then `seq`; matched, unmatched, or one rule; text, by substring with or without case, or a
regular expression; the counts shown and hidden said; a filter hides and never drops); **copy**
(the selected lines' text exactly as read, one a line, or with each line's source and arrival time
before it); a line's **details** (source, `seq`, arrival, stamp, rules). Every line is drawn as its
characters, terminal escapes included (entry 34). The window holds up to 50 000 lines across
sources, the oldest leaving with a line saying so; scrolling past them reads portal's kept lines;
before those, grep over logs at rest (a point release) reads the files.

Built before portal's push, against this shape recorded: the model (Rust, no Qt: the held lines,
follow and pause, the filters, copy) with its tests, and the view; the clause lands with portal's
route, its test starting a real instance on a project whose log file the test writes, since a
clause's test drives the real interface.

Portal answered the same day (C-102): every line kept in a ring per log (the last 2 000, at most 4
MiB), read after a place (`/api/log/lines?source=&after=&limit=`) and streamed
(`/api/log/events`, a `lines` event per batch, a `lost` count where a slow reader missed some), in
its client as `log_lines` and `log_stream`; a line carries its place, arrival, stamp, text and
rules, as asked. Oficina's row in the map came with it (core and portal, L5, C-005). So C-255 is
built on them: the window links portal's client alone (the `peer` feature: no store, no engine;
the model still holds no plant crate), the logs pane joins the project's shared instance as the
member `oficina`, starting it from portal's executable beside Oficina's own (a release ships them
side by side), and reads each log's stream, opening it again after its last line when it ends.
The instance is the user's (its rendezvous in the home folder): what Oficina starts, supervisão
and a run join. Not yet: the text filter by regular expression (in the window, where portal's
client brings `regex`; the model stays without it), paging back past what portal keeps, and a
line's captured values.

**Session control and health: what it reads** (C-254, 2026-12-09). The Session pane, a tab beside
the logs at the window's bottom, is where a person starts the project's portal instance or joins
the one running on the host, leaves it, and watches it as a page:
- **One membership.** The window is one member of the project's instance, `oficina`, whichever
  pane joined: the session pane's Start or Join and the logs pane's Trail both take the one
  membership the window holds (the first starts or joins the instance, the second reads through
  it), and Leave ends it, the logs' reading with it. It ends too when the instance goes (its
  membership stream ends or falls silent past portal's five seconds), and the pane says which.
  Its calls run on one runtime the window keeps for its life, so the membership lives as long as
  it is held, not as long as the pane that took it.
- **Not joined**, the pane looks at the project's rendezvous every second, and at once when the
  membership is taken or ends, and asks the instance it names who it is, with its token and
  without joining: no instance of the project runs (Start), one runs (Join), or one runs an
  earlier version of the project's files. Its process, release, start, members and switch are
  shown either way.
- **An instance running an earlier version of the project's files** (portal's refusal
  `SharedError::Edited`, its two digests differing): "Join it as it runs" (portal's
  `join_edited`) or "Wait until it ends" (the window joins nothing meanwhile, and joins the one it
  starts from the files once that instance has stopped; Stop waiting leaves the choice as it was).
  Joined to it, the pane says it runs an earlier version and that a saved change takes effect when
  it restarts; the window its only member, "Restart with the saved files" (leave, wait until it
  ends, start from the files); with other members, no restart, and the pane says so.
- **Watched**, every second while joined: the instance (`/api/instance`: its process, release,
  start, members with their joining and their arming hold, the write switch) and the session
  (`/api/session`: its name, whether it runs, its start; each source with its name and id, kind,
  state and the state's detail, count, last arrival as an age on portal's own clock, last stamp on
  the plant's clock, whether its history is read; the session's counters and the store's vitals:
  lines read, polls, messages, rows stored, failures (portal's own word: values refused, polls not
  mapped, frames and replies refused), store errors, live frames, pump
  passes, rows let go by the window, fault copies and the last one, the last error, samples
  stored, the store's size, type conflicts, the recording). Left or ended, nothing of the session
  stays shown. The health and the counters are read from the snapshot as portal serves it
  (`PeerSnapshot::as_served`) until portal's client types them. The pane arms nothing: it shows
  the switch and each member's hold as the instance says them.
- **What else a look finds:** an instance of another release (said so, no join: one release
  serves its users, C-099), and project files that do not load by portal's reader (said beside
  the instance found, nothing to start or join). A session another program runs in its own
  process (portal's executable, supervisão's host, comissionador's executable) has no rendezvous:
  the pane does not see it, and Start makes a second session beside it, as the decision of
  2026-12-08 accepts until they join the instance.
- **Not yet, asked of portal** (2026-12-09, through the orchestrator): each source's reconnects
  counted and its lag as a figure in `/api/session`'s health, the health and the counters typed in
  `PeerSnapshot`; the files that differ in `Edited`'s refusal and in a call the window makes
  without joining (with each file's digest), so the tree and the editors mark them. Until then
  the pane shows no lag or reconnects (a figure made from today's fields, the last arrival against
  the last stamp, could be two lines' and would be no figure of portal's: a source retrying shows
  as `retrying` with portal's reason), and says an instance runs an earlier version without naming
  the files.

**Answers to portal and core** (2026-12-08, the orchestrator's notes
`portal-shared-instance-design-2026-12-08.md` and `core-forms-from-types.md`):
- **Portal's open point 2, a project edited while its instance runs.** Yes: joining what runs is
  the person's explicit choice, never a default, and saving a file never restarts or reloads the
  instance (other members read it). What the window shows when the files on disk and the running
  instance part:
  - at opening, in the session panel: a session of this project runs from an earlier version of
    its files, since when, which files differ and who its members are; two actions, "Join it as it
    runs" and "Wait until it ends" (Oficina starts a fresh instance from the disk when it stops);
  - while joined to such an instance: the status bar says it runs an earlier version and how many
    files differ; each such file is marked in the tree and on its editor's tab, and its editor
    says the running session reads it as it was when the session started, so a saved change
    takes effect when the session restarts;
  - when Oficina is its only member, "Restart with the saved files" (leave, the instance stops
    after its grace, open again); with other members, no restart, and the line names them.
  What that needs of portal: the digest of the files on disk computed by the instance's own rule
  (the project and every file it references), with each file's own digest beside it so the
  window marks which changed, as a call of the client library in the build without the session,
  the store and the engine (Oficina cannot find the references without portal's reader); the
  snapshot's list of members, each with the name it gave at joining (`oficina`, `supervisao`,
  a test run's name); and `shared::open`'s refusal as a value naming both digests and the files
  that differ, so the window offers the choice and joins on it. Later, for "Compare" against what
  runs: each file's text as the instance loaded it.
- **Core's point 2, where the schema files live.** `schemas/<format>.v<n>.json` at the
  repository's root, as the orchestrator leans. Oficina embeds them at build: its build script
  lists the folder and embeds every file, rebuilt when the folder changes, and checks each file's
  stamp (its format and version, as core's stamp function writes them) against its name, so a
  release is whole and reads nothing of the repository's tooling at run time. A file stamped with
  a format and version Oficina carries no schema for opens as text and as the form of its values
  alone, the form saying which schema it lacks ("veredas-binding 2: this Oficina knows version 1");
  never the schema of a nearby version (law L7's "never guesses").
- **Core's point 4, "core's types" or "the document's own values".** Both, and this is how they
  meet. The schema gives the form its shape: the keys a table may hold, each one's kind, the closed
  words as a choice, a default shown in an empty field, what is required, a stated range. The
  document gives what the file holds and where: its values, their order, comments and quoting;
  every edit goes through the document, so a form edit still changes one value's characters. The
  form lists the file's keys in the file's order, then the keys the schema allows and the file
  lacks, empty with their default shown (filling one writes it at the end of its table); a key the
  schema does not know is shown as the file has it and marked as one its reader refuses. With no
  schema the form is the values' alone, as the spike built it ("not from a schema" was the spike's
  scope, not a rule). The first delivery takes the values' form now (C-253) and the schema's shape
  when the files exist (C-258); the reader's own refusal, in the owner's words, stays the judge of
  what the schema cannot say (rules after reading, references to other files).

**The form shaped by a description: what it does** (C-258, 2026-12-09). Built on core's model
(`veredas_core::form`, C-075) and the descriptions in `schemas/` as their owners write them
(core's channel and catalog, maquinar's bench, supervisão's binding and host file; portal's
project file when its session runs again). What it does, as "Answers to portal and core" (core's
points 2 and 4) rules:
- **Embedded at build.** The build script lists `schemas/` at the repository's root, refuses a
  file whose name is not `<format>.v<n>.json` or whose own `format` and `version` are not its
  name's, and embeds every file; the window parses them once. A release reads nothing of the
  repository at run time.
- **Which description.** A TOML file's stamp names it. The form says which one it uses
  (`veredas-bench 1, as its reader describes it`), or which it lacks: `veredas-binding 2: this
  Oficina knows version 1; the form of the file's values` for another version (never the schema of a nearby version, L7), `no
  description of veredas-test` for a format with none; such a file keeps the form of its values
  alone, as C-253 built it.
- **The rows.** The file's own scalars first, in the file's order, each with what the description
  says of it: its text, whether required, its kind (a float field takes an integer, as serde
  reads one), its words as a choice (a value of another kind keeps its field), its default, its
  bounds. Then, after a table's last row, each key the description allows in that table and the
  file lacks, empty with its default shown (or `required`); a table of the file read through a
  list's item, a map's value or one of several tables is that table's description, of several
  tables the one its tag names (a key of one word the file writes with that word), else the one
  naming the most of its keys, for its rows and its missing keys alike. Filling a missing scalar writes `key = value` at
  the end of its table, when the table is the file's top or written under its own header
  (`[x]`, `[[x]]`); in a table written inline or through dotted keys the form says to write it
  in the text.
- **Marks, never refusals.** A key a closed table does not name (its reader refuses it), a key an
  open one does not name (its reader sets it aside), a value of another kind, out of its bounds,
  not one of its words, or of a length outside its bounds, is marked on its row with why; the
  form still writes what the person types (C-253's edit), the reader's own refusal staying the
  judge. What no description says (a rule across fields, a unique name, a reference to another
  file) is the reader's alone; each owner's plan lists it (maquinar's "The bench file's
  description").
- **The rows announced in place only while each keeps its key.** A key filled moves its table's
  rows; drawn anew then, so a field never writes what was typed for one key into another.
- **Not yet:** a list's count (`min_items`, `max_items`, `unique`), a text's `format` word
  (shown, not checked), and a missing table or list (shown as missing, filled in the text); a description of a format's file that is a table
  holding itself (refused by core's generator, so none exists).

**A test run and its report: what the window does** (C-257, 2026-12-09). Built on comissionador's
executable as a program drives it (`docs/comissionador-output.md`, C-208 to C-210; a live run joins
the project's instance as the member `comissionador`, C-207), started from beside Oficina's own as a
release ships them; Oficina links nothing of comissionador's (L5) and reads what it prints and the
report a run keeps (`veredas-report` 1, against `docs/report-schema.md`), refusing a `format` or
`version` it does not know, skipping an event it does not know. The record, its writing, its note
and signature and the standing's rule are comissionador's (C-204, its commands C-210); reading the
report, showing it and drawing it are Oficina's (C-257, C-259).
- **The Runs pane**, a tab beside the logs and the session, lists the project's test files (the
  files under the project's folder stamped `veredas-test`, by path) and runs the one picked live.
- **Before a run, its writes to confirm** (Q314, Q320, Q321): `writes <test> --project <project>
  --json` (`veredas-gated-writes` 1) gives the test's gated writes, the session's automatic
  replies and their fingerprint. A test that writes nothing, or a project that arms its switch
  itself, runs with no confirmation; otherwise the pane lists the writes and the replies, says the
  limit the architect holds (Q324: while the run holds the instance's switch, its other members'
  writes reach the plant too, and this list does not name them) with the instance's members as
  the Session pane's look finds them, and "Confirm and run" starts the run with `--arm
  <fingerprint>`. The test edited since, the run refuses (`confirmation`) and the pane lists the
  writes again. A test with problems shows them, each with its place; a project that does not
  load, its refusal.
- **The run followed** (`run … --json`, `veredas-run-events` 1): the instance joined; each step's
  attempts with their outcome, detail and moments; each write with whether it was sent, its
  answer and whether it was done; each criterion with what it measured and its result; each
  report; the verdict and the step that decided it; the record's folder kept, or why not. A step
  begun and not ended shows as under way (no line comes while a wait waits: what a wait has last
  read and the time it has left are asked of comissionador when the screen needs them). A refusal
  shows each reason with its kind (`confirmation`, `binding`, `instance` …). Refused for its
  project (`project`: it does not load, or its files changed while the run read them), the same
  run is offered again. Refused because the instance runs other files than the run read
  (`edited`: an earlier version, or files saved after the run read them), the pane offers the run
  again and the run on the instance as it runs (`--join-edited`, a run holding no switch); a run
  that would hold the switch there (`edited_hold`) is offered the restart on the saved files and
  the run again (the window's membership left and the instance's end waited for only when it runs
  other files than the saved ones; "Stop waiting", another test checked or a run started ends the
  wait, nothing run when the instance ends). Stop ends the run as a signal does, what it made so far shown.
- **The record kept**: its note set (`note … --json`) and its report signed by a typed name in a
  role (`sign … --role … --name … --json`, `veredas-record-change` 1), the pane showing the note,
  the signatures, who is awaited and the standing; a refusal (`signed`, `signature`, `record`)
  with its kind. Drawing the record as a document (Q312's PDF) is C-259's.
- **Not yet:** a replay over a stored window (`replay … --from --to`). The record drawn as a
  document is C-259's (below), the kept report read through C-259's reader; an earlier run's record
  opened is C-260's (below), from the pane's list rather than the tree.

**A kept run's record drawn as a document: what the window does** (C-259, 2026-12-10). Q312 left
the PDF's layout with the screen: Oficina draws it from the record a run keeps (`docs/report-schema.md`),
linking nothing of comissionador's (L5), and states nothing of the record (C-204's).
- **The record read in full**, by a reader of Oficina's own (`src/record.rs`): every key of
  `veredas-report` 1, a key the format does not know, one missing or one of another type refused,
  and every value the reference gives a set or a form judged as comissionador's reader judges it
  (the mode, the verdict, an outcome, a role; a moment `YYYY-MM-DD HH:MM:SS.mmm` on the calendar,
  the year 0 to 9999; the attempts and the run's number from 1, the number within 32 bits; the files
  where the run's folder keeps them, an evidence's by the reference's plain name; each table's
  evidence once in any ASCII case; the roles the test names, each once, and the signatures they
  allow). Its refusals are comissionador's reader's words but for the stamp's, each its own: a test
  holds the two to each other over the same reports through comissionador's executable (`note …
  --json`, whose refusal of kind `record` carries its reader's words). The run's folder is read
  whole beside it: the test that ran and its function files as UTF-8 text, one over 1 MiB named by
  its size and not drawn; each table's evidence as the reference writes it (a header beginning
  `time,arrival,source,key,seq`, cells quoted when they hold a comma, a quote or a line end, quotes
  doubled, a carriage return outside a quoted cell refused), holding as many rows as the report says. Every file is read only when it is a file of
  its own (a pipe or a folder in its place refused, never waited on), the report to 16 MiB, the
  evidence as it streams. A record that is not whole is not drawn, the pane saying which file and
  what is missing or differs. C-257's showing of the kept record (its note, signatures and
  standing) reads the report through the same reader, so the two never disagree on a report.
- **Drawn where the person says**: under the record kept, "Draw as PDF…" asks for a file as a save
  dialog does (Qt's `FileDialog`, the system's own where it has one), offering the person's
  documents folder (their home when it has none) and `<test id>-<nnnn>.pdf`, the run's number as
  its folder writes it (a character a file name cannot hold on Windows or Linux written `_`). Where
  the system offers none (the tester machine, the tests' offscreen platform), the dialog is Qt
  Quick's, which leaves its name field empty: the window puts the offered name there. The
  file is written whole or not at all (a save file renamed over the path once every page is
  drawn: a failure leaves what was there). The record is read away from the window's thread and
  drawn on it, where Qt's fonts live; the pane says `drawn in <path>: <n> page(s)`, or `not drawn:
  <why>`, and forgets it when another record is shown, a run begins or a note or a signature changes
  the record; a report changed while the record was read is not drawn, the pane asking for it again.
- **The document**: PDF/A-1b on A4 pages, by QtGui's own PDF writer, each text shaped by QtGui's
  text layout and the pages cut by Oficina (nothing the release does not ship already; the dialog's
  module comes with WebEngine's), in the system's own fonts, embedded, with their ligatures off (a
  word extracted from the page as written, so a search finds it); its title `Acceptance report: <id>, run <n>`, Oficina and its version its maker. Each
  page's head names the test and the run, the verdict and the standing; its foot, the record's
  folder and Oficina's version, and `page <i> of <n>`. Then, in order: the test's id and title; the
  verdict, the step that decided it (`no step`) and why; the standing by the report's rule and who
  is to sign (`anyone, once: the first signature signs it` when the test names no role); the run's
  number, mode, session and window on the plant's clock; the record's path and the SHA-256 of its
  report's bytes, so a printed document is matched to the record it was drawn from; the signatures
  (role, name, moment; `No signature.`) and the roles awaited; the tester's note (`No note.`); every
  step (attempt, outcome or `stopped inside`, its two moments, its detail), criterion (its text,
  what it measured, its result), value reported (a value or a note) and gated write (sent, the
  answer, done), each section saying when it holds none; the evidence's tables (file, rows) and
  each one's first 500 rows (`No row in the run's window.`; past 500, how many its file holds and
  where); the test that ran and each function file, as text. Every text of the record is drawn as
  its characters, never read as markup (entry 34). The head and the foot are whole on every page,
  wrapped where long (a test's id runs to 64 characters; one edited past that is cut in the head).
  Pages are cut between two lines or two rows of a table, never through a line (a row taller than a
  page cut where each page ends), so each line is drawn once, on one page, between the head and the
  foot; a blank line never begins a page; a heading and a table's head stay on the page of what
  follows them (their chain tried by the same rule that draws it, up to the first line that draws,
  before they are drawn: its rows whole here, else whole on a new page, else cut under the
  heading, which begins a new page when that line would land on a later one);
  a text of blanks alone is said in words; a table's head is drawn again on each page it runs onto; an evidence wider than the
  page takes a smaller type, 5.5 points at the least, and past that goes in groups of whole columns,
  each beside its first (the time). Each table is laid out once, so the time grows with
  the record alone (Qt's paginating text document, tried first, drew a line at a page's edge on
  both pages, the copy out of sight but found by a search, and laid a table out again for each of
  its cells: minutes for 500 rows; C-259's first refute round).
- **Tested** over real runs of comissionador's executable (a test that writes and waits on the
  bench's answer, so its window holds rows of its table, a test naming its signers, a test of a
  64-character id), the PDF read back by poppler's tools (`pdfinfo`, `pdffonts`, `pdftotext`: the
  Debian package `poppler-utils`, on the development machine); the paging in this machine's fonts
  and in DejaVu (`fonts-dejavu`, the tester machine's), through a fontconfig file. The record's window tests are
  `tests/record.rs`, behind the `driver` feature like every window test, so a cut's suite run and
  GitHub's build, which enable no `driver`, run none of them; the model's (`tests/record_model.rs`)
  run everywhere.
- **Not yet:** a replay over a stored window; the document opened in the system's viewer from the
  pane; the evidence's rows past the first 500 drawn. An earlier run's record, opened, is drawn as
  the one a run kept (C-260).

**An earlier run's record opened: what the window does** (C-260, 2026-12-10, the orchestrator's
order of 11:14: a witness signs later). A test's roles sign when they can: the witness of an
acceptance seldom stands beside the tester at the run. The Runs pane opens any record the project
keeps, as it opens the one a run just kept, so the record is noted, signed and drawn whenever.
- **The project's records listed**: every folder `runs/<test's folder>/<nnnn>/` under the project's
  folder (the folder `runs` beside each test, where comissionador keeps a test's runs unless told
  otherwise), the run's folder named as comissionador names one (its number in four digits at
  least, from 1); hidden folders and links not followed, a `runs` folder's own records not searched
  for further `runs`. A run's folder without its report (a run being kept, or cut short) is passed
  over, as comissionador's own list does. Each record by its folder, and, read by C-259's reader,
  `<test id> run <n>: <verdict>, <standing>`, or why its report cannot be read; by test folder,
  newest run first. The list is read again each time a person opens it, on a thread of its own.
- **One opened**: it becomes the pane's record, the run shown before cleared (its rows, its verdict,
  its record) so the two never mix: its folder, note, signatures, the roles awaited and its standing,
  as C-257 shows a record kept; noted and signed through comissionador's `note` and `sign` (C-210),
  drawn as C-259 draws, as for the record a run kept.
- **Not offered**: a replay over a stored window (comissionador's C-203), a record opened from the
  project's tree, records kept elsewhere (`--runs`), a record deleted or moved.

**Grep over logs at rest: what the window does** (C-261, 2026-12-10, the orchestrator's order of
13:06: the first of the first release's surfaces that can be built now). Built on portal's search
over logs at rest (C-094, `veredas_portal::grep`: Veredas 1's grep engine carried "for the workbench
that shows it") and its project reader (`veredas_portal::project`), both in the client build Oficina
already links: nothing new is linked, no session is needed, and every file is read where it lies,
for reading alone.
- **The Search pane**, a tab beside the logs, the session, the runs and the pages, lists the
  project's logs as portal's own reader reads the project file (a file portal refuses is said in
  portal's words): each by its name and what it reads, one file or a family (a folder and a
  pattern), the family resolved when a search starts into its members in rotation order, oldest
  first, as the log itself reads. The person searches one, several or all of them: every log the
  project names when a search starts but those the person left out (a log added since the list
  was read is searched, its box ticked). A file two logs name (a family's active member named as a
  log of its own) is searched once, where it first comes.
- **The query**: one or more patterns, each a regular expression in the suite's one syntax
  (portal's) or, all of them at once, literal text; each may be negated; combined per line (every
  one holds, any one, or an odd number of them); with or without case; whole words alone; up to 20
  lines of context before and after a match; a file that looks binary searched only when asked. A
  pattern that does not compile is refused before any file is read, in portal's words; a refusal,
  or a project file that cannot be read, is said in a line of its own, which a search running
  does not write over, and goes when a search starts. A project refused or naming no log is read
  again at each click.
- **The search** runs on portal's worker thread and the pane draws as it finds: each file's matching
  lines under the file's name (its path from the project's folder when inside it), each line with
  its number and its text drawn as its characters (terminal escapes as their pictures, entry 34; a
  tab as the spaces to the next of every eighth column, as a terminal draws it; a line past 2 000
  characters drawn to there, the rest counted), the patterns' matches marked; context lines apart
  from matching ones, and a break between blocks, as grep draws them; a file's head says its
  matching lines once it is done. The totals run live, as portal counts them (files searched, files
  matched, matching lines, files that could not be read, binary files passed over; a file that
  cannot be read is not counted searched), and the end is said in words: done, stopped by the
  person, stopped at 10 000 matching lines (portal's cap, which the pane asks), or stopped at 64 MiB
  of lines held (each line is held whole, so that a copy is exact: the line that crosses 64 MiB is
  taken, the next is not and stops the search, the cut file's head saying no count), with the time
  taken. A file of any size is searched whole (portal searches a line past 4 MiB in
  its first 4 MiB). A file that cannot be read, or a family whose folder cannot be listed, is said
  in its row, and the search goes on.
- **Stopped** by the person, or by the next search; a search's rows stay until the next starts.
- **Copy**: the selected rows, exactly (each line's whole text, one a line), or as grep prints them
  (`<file>:<line>:` before a matching line, `<file>-<line>-` before a context line, `--` for a break).
- **Not yet**: a folder that is not one of the project's logs; a hit opened in the trail or the
  editor; compressed members; queries kept. Never a replace: portal opens every file for reading.

**The store's explorer: what the window does** (C-262, 2026-12-10, the orchestrator's order of
13:06, (b) of the buildable list). Built on portal's client (C-095: `tables`, `table_page`, `sql`)
through the window's one membership of the project's instance (C-254), over portal's routes (C-044's
tables and pages, C-100's read-only SQL): nothing new linked, nothing written to the store.
- **The Store pane**, a tab beside the logs, the session, the runs, the pages and the search. "Read
  the store" joins the project's instance as the logs pane does (starting it when none runs) and
  lists the store's tables and views: each by its name, its kind, its columns with their types, and
  a table's count of rows. A failure to join or to read is said in portal's words.
- **A table or a view picked** shows its rows a page at a time, newest first (portal's
  `table_page`, 200 a page), with the next and the previous page and the rows in all.
- **A query**: one SELECT typed and run through portal's read-only route, which refuses anything
  else before any of it runs (portal's words shown); its rows a page of 200 at a time by offset,
  "more rows follow" when portal says so; portal stops a query at 30 s.
- **The grid**: the columns' names and types over the rows; every cell drawn as plain text, its
  characters as the trail draws them (terminal escapes as pictures, entry 34), a null drawn apart
  from an empty text, numbers and booleans as portal sends them, a list or a record as portal
  sends it (its engine's text today, `List([Int(1), Int(2)])`; JSON asked of portal, C-262).
- **CSV export** of what the grid shows from (a table or a query), every row of it, read from
  portal 2 000 at a time, to a file the person names in a save dialog: a header row of the
  columns' names, then the rows; fields separated by commas, lines ended by a line feed, a field
  quoted (its quotes doubled) when it holds a comma, a quote, a carriage return or a line feed; a
  null an empty field; numbers and booleans as portal sends them; a text that begins with `=`,
  `+`, `-`, `@`, a tab or a carriage return written with a `'` before it, so that a spreadsheet
  reads it as text and not as a formula (entry 34). The rows written said, or why the file could
  not be written. A table is read newest first from its newest row when the export begins, each
  page asked up to the time of the last row written (portal's `to`), so rows arriving meanwhile
  with a later time are outside it whatever the table's stamps say of the clock, then a view's rows
  of no time, which a bound by time leaves out; every page after the first is asked from the row
  before the last one written, whose place in the page says where the rows not yet written begin,
  wherever rows arriving have moved it. A query's export runs the query again, page by page.
- **Not yet**: the store's snapshot (a route portal does not serve, on the list held for portal's
  session); a view made from the pane; a column charted (the scope, (d)).

**The capture-rule tester: what the window does** (C-263, 2026-12-10, the orchestrator's order of
13:06, (c) of the buildable list). Built on portal's capture rules (C-038: `CaptureRule`,
`named_groups`, `TimestampSpec`) and its project reader (C-046), in the client build Oficina links,
and on the trail's lines (C-255), as Veredas 1's rule editor previewed a rule against the running
tail: nothing new linked (the `regex` crate portal compiles a rule with reads a group's text for
the words, the same engine), no session started, nothing written.
- **The Rules pane**, a tab beside the others, lists the project's capture rules as portal's reader
  reads the project file (a file portal refuses said in portal's words), read again at each click.
  A rule picked fills the rule's fields with its own: its name, its pattern, its scope (every log,
  or one of the project's logs), its key group and each group's type; "A new rule" empties them.
  What the person changes there is tried, never written: the project's file is edited in its
  editor (C-253).
- **The rule as portal compiles it**, at each change: the pattern's named groups follow it as it is
  typed (portal's `named_groups`), each offered a type (text, int, float, time) and the key group
  chosen among them; a pattern portal refuses, a rule's or a group's name portal refuses (a table's
  and a column's), a key group the pattern lacks, each said in portal's words, and nothing tried.
- **The lines tried**: the trail's newest 200 lines, tried again as lines arrive while the trail
  follows the logs (a rule scoped to a log tries that log's lines and says how many of the others it
  passed over); or lines typed or pasted, one a line, tried as lines of a log the person picks, each
  line's stamp read by that log's timestamp rule.
- **The outcome**, live: the lines tried, the lines matched, the values that refused their type;
  each line in the log's order, drawn as its characters (terminal escapes as their pictures, entry
  34), matched or not, its key, and each group's value as the store would hold it (a time as its
  date and time) or its text refused as its type, an optional group absent said so. A time group
  reads with its log's formats, in order; a line of a log with no timestamp rule refuses every time
  value, as portal does.
- **Not yet**: the rule written into the project file from the pane; the outcome as a series'
  table (the store's explorer shows the store's own).

**Supervisão's pages as tabs: what the window does** (C-256, 2026-12-10). Built on supervisão's
host as a program drives it: `veredas-supervisao <supervisao.toml> --ready json` writes one line,
`veredas-supervisao-ready` 1 (`docs/supervisao-plan.md`, "The ready line for a program (C-057)"),
once its address answers and every session has started, and serves until its standard input
closes. Oficina starts it from beside its own executable, as a release ships them, links nothing of
supervisão's (L5), reads the line and refuses a `format` or `version` it does not know.
- **The Pages pane**, a tab beside the logs, the session and the runs, lists the project's
  supervisão files (C-048's, the TOML files under the project's folder whose stamp core's one
  header reader finds `veredas-supervisao`, read whole as the tree reads them, by path) and starts
  the host on the one picked. Started, it shows where the host serves and each
  session by its title and name; a host that does not start shows its reason (its standard error)
  and its exit status, and one whose line is out of the reference's shape or of another version is
  stopped, the reason said. Stop closes the host's standard input, as does the window's closing;
  a host still running ten seconds after is killed, the window's closing waiting that long for one
  that hangs. A start forgets what an earlier host offered; the list of files is read again each
  time it is opened.
- **A session's page as a tab**: opened, the session's page (the address and the session's `path`;
  an address the host bound unspecified, `0.0.0.0` or `[::]`, reached at the loopback, as C-057's
  reference asks of a program) shows in a tab of the window's web view named by the session's name,
  where the editors open, as a top-level page (the pages refuse a frame); file names, session titles
  and the host's words are drawn as their characters (entry 34); its views (`#layout`, `#tables`, `#series`, `#alarms`) are offered from the pane
  and from the page's own bar, its dashboards from the page's bar. The page finds no bridge
  object: no web channel is offered to a page Oficina does not ship (the review's entry 32); a test
  reads the page through a hook on Oficina's side, in a world of its own. The host stopped or
  ended, its pages' tabs close.
- **Drawing in software**: where what draws the window is a processor (no OpenGL, or a renderer
  named as software: llvmpipe, softpipe, swrast, SwiftShader, WARP, Microsoft Basic Render, GDI
  Generic), the web view is started without the GPU (`--disable-gpu`), as the spike's point 6 did.
  The footer's word on it and effects off come with the clause that promises virtual machines.
- **A host already serving the file** (the tester machine serves one at boot; Q373, as the
  orchestrator decided it meanwhile on 2026-12-10): when a start ends with no line and a supervisão
  host answers its sessions (`GET /api/sessions`) at the address the file binds (its `bind`, a port
  of its own), the pane says so, shows that host's sessions and opens their pages; Oficina stops
  nothing it did not start, and says it cannot tell which version of the file that host runs.
- **A second session, until the host joins**: the host still starts its own portal sessions (its
  join of the shared instance waits for a pass-through in portal's client), so a page's plant is a
  second session on the same plant, with a write switch of its own, unseen by the instance's users
  (decision 4 of 2026-12-09); the pane says so.
- **Not yet:** a page's own dashboards listed by Oficina (they come from the binding file, which
  is supervisão's to read: the page's bar lists them), the host on a target over SSH, a host
  serving the file found before a start (a rendezvous of the host's, planned with its join: Q373),
  pages in the system browser where Chromium cannot draw. The
  page's behaviour is supervisão's, claimed in Chromium as its tests drive it (C-047, Q48) and over
  a run in C-056; in Qt WebEngine C-256 holds the page loading, its headline and a view. The
  drawing probe's list of software renderers is C-256's: the clause that promises virtual machines
  (minor 52) amends it rather than restating it.

**The shared instance in use** (C-099 on main, 2026-12-09): log trailing (C-255) joins it, starting
it when none runs; session control and health (C-254) reads its snapshot through the same
membership. When supervisão's host still runs sessions of its own, Oficina's instance is a second
session on the same plant, as the ruling of 2026-12-08 accepts until the host joins the instance.

### Surfaces that arrive with their components
- **Aranha**, which keeps no interface of its own (Q280, ruled 2026-11-25): the device table, the
  topology, the diff, identify, name and address, as the bench's surfaces are Oficina's.
- **Ábaco:** the grid as a tab, with the engine and Python of each workspace in its own process; a
  Python editor with completion; run with stop-on-error; a full debugger; forms as controls on the
  sheet and as designed dialogs. Later: a macro recorder. The Python editor and debugger use the
  one language-server client and the one debugger client Oficina writes for ORCL too (entry 28,
  Q31, ruled 2026-11-25). The grid's behaviour (Excel's navigation
  and selection, the editor's modes, the clipboard, the filters) is Oficina's own code, written new:
  nothing of Veredas 1's grid is carried, neither its egui crate nor its renderer-neutral core,
  which may be read as a description of the behaviour (Q341, ruled 2026-11-25). Ábaco's worker
  serves the model (cells, values, edits, recalculation) over a local interface the two plans agree
  when the tab is planned.
- **Comissionador:** the flow-chart designer, the text editor on the same file, and the
  run-and-report screen, delivered together. The report is comissionador's TOML record of a run,
  its evidence beside it, which the screen draws as PDF (Q312, ruled 2026-11-25); anyone signs by a
  typed name, a test may name the roles that must sign (the report reads "awaiting witness" until
  they have), and a signed report is frozen. A run started from Oficina first shows the test's gated
  writes for the person to confirm, then arms portal's write switch at its start and disarms it at
  its end (Q314, ruled 2026-11-25): that confirming step is a screen of Oficina's.
- **Controlador:**
  - the ORCL editor with a language server and context help, and a quick switch between ORCL and
    a ladder view of the same source, ladder read-only in release 1 and editable from release 2
    (entries 40 and 45, Q31, ruled 2026-11-26); one language-server client and one debugger
    client on Oficina's side, shared by ORCL and ábaco's Python (entry 28, Q31);
  - a library of blocks shared across projects is a crate named by path or by Git revision,
    pinned in the project file, with no build scripts (entry 44, Q31; entry 32's rule);
  - inline live values; cross-reference and call tree; the subset checker's messages; static
    analysis and naming rules;
  - the IO list, the alarm list and the cross-reference exported to CSV and PDF (entry 45), and
    an example project per network shipped with Oficina (entry 45);
  - watch tables; forcing, with its three modes for variables, each mode shown in words in a
    table, never by the [!] mark alone (minor 49); a structure expands member by member in watch
    tables, forcing and the IO mapping (entry 44). "Force once now" on a variable is the online
    change of a value, TIA's Modify (minor 48);
  - breakpoints, stepping, single cycle, pause on command;
  - the shadow test: what would differ (outputs and a watch list), swap, accept, and in the
    download popup the fallback flag and its time limit, the engineer's, ten minutes by default
    (Q32, ruled 2026-11-26). The popup offers the fallback only where the live-takeover
    specification allows it (`docs/controlador/live-takeover.md`, its S list), and Oficina says
    when the right to take over ends. Where the doubled scan does not fit, the way is stop and
    download, the popup saying so (minor 48). A download to a controller older than Oficina's
    release offers the controller's update first (Q235);
  - hardware configuration: the device tree and its parameters; scan, compare and merge; topology;
    the IO mapping with live values, forcing and the per-output halt setting. Vendor description
    files (GSDML, ESI, EDS) are inputs, read and never written, parsed with document type
    definitions and entities off, their readers in core (entry 23, Q31; Q45's C5). A Modbus module
    with no timeout of its own, or too long a one, is warned of in production too, the engineer
    free to accept it (Q45);
  - simulator controls: virtual time, snapshots;
  - project data editors: multilingual text lists, alarms and events, recipes, units and limits;
  - the download history (the last 10) and rollback; a shadow test accepted when its time limit
    ran out is recorded there as "accepted by timeout", and as an event (minor 47);
  - the controller's state as a strip; a click opens a detail view with the state's history and
    the fault records, which are also shown in a loud popup. A maintenance request carries a
    "seen" mark, so clearing one whose cause persists does not look like a dead button, and the
    detail view decodes the shadow term (`shadow(drives=13, watches=12)`) (minor 50). A fault
    record's snapshot of all data is read through Oficina only, peers getting the cause, the
    number and the time (entry 35, Q31);
  - a backup is one file with a rebuild sheet (Q236, ruled 2026-11-26): its manifest lists the
    program and its source, the hardware configuration, the IO mapping, the target's settings and
    the retained data at that moment, each with its SHA-256, and the sheet says in plain text, for
    someone who never met Veredas, the board and drive needed, the system image and where to get
    it, the network names and addresses, what to install and in what order. Oficina makes it from
    the controller and restores it to any target that meets the hardware requirements, checked by
    its manifest, asking whether the retained data is restored or the program starts cold;
  - the intervention log the target keeps (entry 37, Q31): each line with the time and who, the
    SSH user, the peer's address and a name typed once per Oficina installation;
  - the retained variables' saves: where the drive reports its wear, Oficina shows the years it
    has left at the save's period and its shortest life at the shortest gap (Q40);
  - what a Rust engineer gets (entry 46, Q31, ruled 2026-11-26): an ORCL project is a cargo crate
    whose logic `cargo test` runs, the subset checker works outside Oficina and in CI, and the
    allowed subset of Rust is published as one page (ORCL's, `docs/orcl/README.md`). Oficina is
    one way into such a project, never the only one.
- **Commissioning:** IO check without a program; identify, name and address a device, from the
  laptop when it is on the segment and through a target's embedded aranha when it is not (Q45's G2,
  ruled 2026-11-25). Later: drive parameters, a control panel, tuning, a drive scope.
- **The 3D plant simulator** as an authoring environment in Qt Quick 3D: place equipment from a
  library, set behaviours, collisions and physics; view-only first, behaviours chosen from
  ready-made ones only (entry 31, Q31); unavailable on a host without a GPU (minor 52). The
  physics and the devices' replies are
  computed in maquinar, headless, at a fixed step; Oficina's view draws the positions it is sent
  (`docs/maquinar-plan.md`).
- **The HMI creator** edits the screens of a separate panel HMI, a component still to be planned
  (`docs/veredas-plan.md`, "A panel HMI").

### The IO check from a laptop
With no controlador target set, a light controlador session holding only the logic to drive a
remote IO module runs on the laptop itself, with timeouts never above 2 s and with known devices
only, on Linux laptops only: on a Windows laptop it goes through a target (Q45, ruled
2026-11-25). The architect kept it on 2026-11-15, under three rules:
- the laptop session has an arming step of its own in Oficina, per session, naming the device;
- driving outputs is refused for a device that exchanges data with another controller, and on
  Modbus when the module has no timeout of its own or too long a one; renaming such a device needs
  the arming step and a confirmation;
- outputs are momentary, on only while the control is held; latching one is a separate, explicit
  choice.

## Rules
- **One seam for the bridge.** Nothing outside it knows which bridge joins QML and Rust.
- **No project or plant logic in QML.**
- **Through portal.** Oficina owns no plant connection: it reaches a plant through the host's
  shared portal instance, which it starts or joins (C-254), linking portal's client alone, and a
  target through SSH; supervisão's pages (C-256) excepted until its host joins that instance, a
  second session meanwhile (decision 4 of 2026-12-09). The one exception is the IO check from a laptop: the light
  controlador session Oficina starts there drives a module itself, on controlador's real-time
  path, behind Oficina's own arming step. It embeds supervisão's pages, never supervisão's code.
- **Oficina changes a plant only through gates it does not own:** the commissioning switch armed
  at the target, portal's master switch and whitelist, and its own arming step for the laptop IO
  check.
- **The state text is never translated and never rewritten**: the same characters on every screen,
  log and test, produced by core's one writer (`docs/core-plan.md`).
- **Green is a state, never the accent.**
- **Two tiers of proof** (entry 29, Q31, ruled 2026-11-25): a clause of logic is proven on the Rust
  model; a clause of a surface only by a test that drives the real interface.
- **Opening a project runs nothing** (entry 32, Q31): ORCL projects have no build scripts and no
  procedural macros; the folder's cargo configuration is not honoured; Python runs after a trust
  prompt per folder; pages not shipped inside Oficina get no native bridge.
- **Text from outside is plain text** (entry 34, Q31): every text from a plant, a file or a peer is
  drawn as plain text, held by a test over the QML; the CSV export neutralises a cell that would
  read as a formula; the interface reads the structured state, never parsed state text.

## Before the code
- **One own-shell spike before this plan commits to its framework** (decided 2026-11-13): open a
  project folder and show the tree; one TOML file as form and text with a round trip that keeps
  comments; a million-row table from a Rust model; a Monaco tab with a language server on an ORCL
  file; a supervisão page embedded and read back by a test; a run on each GPU-less virtual machine
  (Windows on Hyper-V, VMware and VirtualBox, and Linux guests); one headless test that drives the
  interface. How each point is judged, and the spike's verdict, are below ("The own-shell
  spike").
- **Repository changes owed with the first code**, as they stand since the crate began
  (2026-11-25): `crates/veredas-oficina` at core's MAJOR, listed (done, C-250); P-015 becomes
  clauses (C-250 and C-251 so far). Its row in `MAP` (`tools/leis`), portal beside core, came with
  its first edge to portal (67f0a537, C-005, 2026-12-09: log trailing, C-255); controlador joins it
  if the laptop IO check's session is linked in. In
  `docs/design/README.md` (which holds the accent's tones since 2026-11-19) the syntax palette's
  number colour (`#D2A8FF`) moves, sitting too close to the accent, and its string green with it,
  green being a state's (entry 24, Q31): with the code editor's clause, the first code that draws
  it. The licence: `GPL-3.0-or-later` and `COPYING` (done, Q35).

## The crate
`crates/veredas-oficina`, from 2026-11-25 (C-250): a library whose model builds on any machine the
suite builds on, the window its feature `shell`, on by default since 2026-11-26 (Q370, ruled: every
machine that builds the suite carries Qt 6.12 and KDDockWidgets, this machine's cargo configuration
naming `QMAKE`), and the tests' driver a feature of its own, never on by default.
- **The model**, no Qt: `tree` (the project tree), `formats` (which component reads each format),
  `document` (the editor's document) and `trail` (log trailing's lines). Its members are core alone,
  without core's default features: the header reader, with none of core's plant-facing layers
  (C-073). The window adds portal's client alone (`veredas-portal` without its default features,
  `peer`: no store, no server, no engine) and tokio for it, both brought by `shell` (C-250, C-255).
- **`shell`**, on by default, the window and the executable `veredas-oficina`: Qt Quick, its logic
  in Rust through cxx-qt, the seam a private module (`src/shell`) with one C++ file beside it
  (`cpp/shell.cpp`), KDDockWidgets docking; `--no-default-features` builds the model alone. It
  needs `QMAKE` naming Qt 6.12's qmake in cargo's environment (cxx-qt's own build scripts read it,
  not only Oficina's) and `OFICINA_DEPS` (`~/.local/opt/oficina-deps` by default) holding
  KDDockWidgets. In the workspace's unified build its crates give two of Ábaco's crates a feature
  each, `span-locations` on proc-macro2 and `std` on foldhash, which Ábaco reviewed (C-220,
  2026-11-26).
- **`driver`**, the tests' driver: Spix's commands, served inside the window by its own server
  (`cpp/test_server.cpp`, XML-RPC over HTTP as Spix's own served them) on 127.0.0.1 alone, only
  when `OFICINA_SPIX_PORT` names a port; 0, the tests' way, is a port the system chooses, which the
  window says on its error output (`Oficina's test server listens on 127.0.0.1:<port>`), and a port
  it cannot hold ends it with 69, said. Spix in `OFICINA_DEPS` (AnyRPC is built for Spix's library,
  not linked: Spix's own server over it lost its port to another test's window under load and then
  aborted in `select`, C-250's evidence). Only the tests build it: what ships carries no test server.
- **Its tests.** A clause's test drives the window through Spix, on Qt's `offscreen` platform
  unless `OFICINA_TEST_PLATFORM` names another (`xcb` for X11, `windows`):
  `QMAKE=$HOME/.local/opt/Qt/6.12.0/gcc_64/bin/qmake cargo nextest run -p veredas-oficina --features driver`.
  The model's own tests (`tests/tree_model.rs`, `tests/document_model.rs`) run in every build of
  the suite, Qt or none; a clause names them beside its window's test where they prove a breadth
  no window run can (C-253: every TOML text the suite holds, edited value by value). The tests are two programs, `model`, built in every
  build, and `window`, which requires `driver` (`autotests = false`): each test file stays where it
  lies, a module of one of them, and one that starts the window reads the driver's module (`use
  crate::common;`), which the window's root declares once (C-250 holds that rule, not a list of
  names). A clause's tests run by their modules: `-E 'test(/^store::/) | test(/^store_model::/)'`. A test acts through the harness
  (`tests/common/mod.rs`) as a person does: a click waits until its target is ready (shown,
  enabled, still, its middle inside the window, the click landing on it), scrolling the views
  that hold it toward it as a person scrolls, as often as it takes within ten seconds (content
  laid out after a scroll can push it out again); keys wait until the target holds the focus; each
  action is checked against the item that took it, and a failure says by name what it last read
  (C-250). A pane keeps no seam to scroll for the tests; a list's row not yet made is no item, and
  its test brings it in (the editor's `showField`). The platform's test (C-252) is
  itself the X server and every Wayland compositor the window could find (sockets that only
  listen, and one handed over by `WAYLAND_SOCKET`), in each session where Qt left alone would try
  Wayland, so it needs no display. The whole-suite run holds the window's tests with `--features veredas-oficina/driver`.
  On Linux the component test builds the model inside bubblewrap (`bwrap`, no root needed), Qt and
  the C++ libraries hidden, as a machine without them would; GitHub's run builds it before Qt is
  installed.
- **Brought from the spike**, as its verdict kept them: the project tree (its model and its bridge),
  the formats' table, the window's docking and the test driver; the TOML document with C-253 (any
  text file, a save that refuses a file changed on disk, the editors' docks and the window's close
  added). The code editor and its language-server client, the table, the embedded pages and the
  drawing probe come over with their clauses; the spike's folder stays as its record.
- **Closing guards what is unsaved.** KDDockWidgets filters the window's close event and closes
  every dock before QML's `onClosing` runs, so Oficina's own filter on the window, installed after
  it and so run first, asks the window (`mayClose()`) and swallows the close while an editor is
  unsaved. A dock's `DockWidgetOption_NotClosable` turns off its title bar's close button (the
  group's, for docks tabbed together); `close()` from code and the title bar's `onCloseClicked()`
  ignore it, so nothing in Oficina closes an editor by code.
- **What its terminal shows is Oficina's.** The architect's first run (2026-11-26, on Wayland)
  printed two kinds of others' lines: Qt's warning category `qt.qpa.wayland.textinput` (its
  text-input surface "Trying to disable" one surface while none is focused), and `qml: -2x`, a
  `console.log` left in KDDockWidgets 2.5.1's own title bar (`TitleBar.qml`, at each click of a
  dock's float button: the image suffix for a display at twice the density). A release keeps them
  out at the window's start: a Qt category known as noise by a logging rule set before the
  application, so that a person's `QT_LOGGING_RULES` still turns it back on, and a library's own
  print by a message handler that drops what that library's QML file sends, until a release of
  the library drops it. Each lands with a clause whose test reads what the window writes.
  Reporting the print to KDDockWidgets' project is an outward step, the architect's to take or
  allow.
- **What a release ships** (Q443 and Q446, ruled 2026-11-26): the release builder turns on the
  features the executable needs, `shell` and never `driver`, whatever the defaults; the bundle
  carries Qt 6.12's libraries and KDDockWidgets in `lib/` beside `bin/`, with their licence texts
  and where their sources are, the executable finding them by its `RUNPATH`, `$ORIGIN/../lib`.
  The build script writes only this machine's folders into the `RUNPATH` today: `$ORIGIN/../lib`
  joins them when the release member's bundle first carries the window.
- **Which of Oficina's tests go behind the machine's lock** (the architect's rule as the
  orchestrator relayed it, 2026-11-22: the lock is for a test that measures time or drives a
  browser). Timed, behind `/tmp/veredas-suite.lock`: a test that bounds how soon something
  happens, `at_capacity_the_newest_line_still_shows_as_it_arrives` (tests/trail.rs) and
  `at_capacity_an_arrival_reads_no_held_line_again` (tests/trail_model.rs), both of log trailing at
  its capacity (C-255), in the runner's test group `timed` (`.config/nextest.toml`, the
  orchestrator's file: a test of Oficina's renamed there, or a new one that measures time, is told
  to the orchestrator). Free: every other test, whose waits have deadlines that only bound a wait;
  the tests that drive the window (`component`, `tree`, `platform`, `document`, `trail`, `session`,
  `form`, `runs`, `pages`) among them, which wait for what they read (a row drawn, a focus taken, a text typed) rather than for a
  while, click once and wait rather than click again, and start their windows with no input
  method of the machine's (the person's IBus once turned typed capitals into small letters under
  the machine's full load, 2026-12-09). `pages` drives Qt WebEngine's Chromium inside the window
  (a page loaded, read through the window's hook within a deadline that only bounds the wait),
  taken as free until the orchestrator says whether it belongs with the browser tests (asked
  2026-12-10). The package's pre-push run is the suite's gate in two
  passes (C-300), the free tests with no lock and the grouped ones behind it:
  `tools/gate.sh --profile no-browser -p leis -p veredas-oficina --features veredas-oficina/driver`,
  run bare and its exit code read. C-255's recorded run, which holds the timed two, takes the
  suite's lock whole; a critic runs the free tests with no lock and the timed two by name behind it.

## The own-shell spike
The spike answers one question before `crates/veredas-oficina` exists: does Qt Quick, with its
logic in Rust through cxx-qt behind one seam, KDDockWidgets for docking, Qt WebEngine for Monaco
and the embedded pages, and Spix for the tests, carry the workbench on Windows 11 and Linux, GPU or
none? Its verdict, written at the end of this section, is the architect's to read before the crate
begins. It is not the crate: it proves no clause (its tests are evidence for P-015,
`.zen/evidence/P-015.md`), and what it builds is kept only where the verdict says so.

### Where its code lives
- `spikes/oficina/`, a cargo workspace of its own, outside the suite's. Its packages are named
  `oficina-spike-*`: no `veredas-*` or `orcl-*` name and no folder under `crates/` or `tools/`, so
  it is no member and the laws leave it be (L1: a crate elsewhere that is not the suite's is
  nobody's business; L2 and L6 judge members). L7 still holds any TOML file it keeps to the stamp.
  The suite's `cargo build --workspace` never builds it, so no machine needs Qt to build the suite.
- `spikes/oficina/model`: the Rust side the bridge seam hides, with no Qt: the project tree
  (`tree`), the TOML document behind the form and the text (`document`), the formats' components
  (`formats`). It uses core's one header reader by path, and the laws' own reader of the suite's
  TOML texts in its tests. It builds anywhere:
  `cargo nextest run --manifest-path spikes/oficina/Cargo.toml -p oficina-spike-model`.
- `spikes/oficina/shell` (with Qt): the window, the QML and the bridge, a library with a thin
  `main` so its tests link what it runs. Only its `bridge` module names cxx-qt, and one C++ file
  inside the seam starts what Qt wants started in C++ (WebEngine, the docking library, the test
  server); the model's types never cross the seam as Qt types. It builds where `QMAKE` names Qt's
  qmake and `OFICINA_DEPS` (by default `~/.local/opt/oficina-deps`) holds KDDockWidgets, Spix and
  AnyRPC. Its tests start the window on Qt's `offscreen` platform and drive it through Spix; a
  timing is judged on a release build, alone on the machine.
- Pinned for the spike: Qt 6.12.0 (6.12.1's WebEngine is not published yet), cxx-qt 0.10.0,
  KDDockWidgets 2.5.1 (its Qt Quick side), Spix 0.14 over AnyRPC's master at b1949b3 (its 1.0.2
  forces AddressSanitizer on), Monaco 0.57.0,
  rust-analyzer from rustup, CMake 4.5.1 for the C++ libraries. How the machine gets Qt is the
  architect's (the measured routes are in the evidence). Everything is built on Linux here, and
  on Windows in the `win11` guest on this machine (below).

### The seven points
Each point is judged by a Rust test that drives the shell through Spix with no display, unless
the point says otherwise; numbers are taken on this machine and on each virtual machine run.
Where a point leans on one of the review's entries, the entry is not ruled (Q31): the spike
measures it so the answer exists whichever way it is ruled.

1. **A project folder opened, its tree shown.** Proves that a Rust model reaches a QML `TreeView`
   through the bridge as a lazy item model, its ids kept across a re-read. Rust side, built: a
   folder is read when it opens and once; folders first, then by name with case folded; each TOML
   file named by its stamp through core's reader and by the component whose reader states the
   format, a refusal in the reader's own words; a link shown and never followed; nothing in the
   folder run or honoured. Judged by: the planted project of the model's tests shown row for row;
   a folder read only when the view opens it; a refresh that keeps the selection and the open
   folders; a name holding markup drawn as its characters (entry 34); a folder of 100 000 files
   opening in under one second. Failing it: if the bridge cannot express a lazy item model, its
   C++ side grows inside the seam (allowed, "C++ wherever Qt needs it"); if no glue makes it
   lazy, the bridge itself is in question.
2. **One TOML file as form and text, comments kept.** Proves two views of one document. Rust side,
   built: a form edit changes the characters of one value and nothing else (its comment, spacing,
   quoting and radix kept), proven on every TOML text the suite holds (544 edits, each changing
   one line); a text that does not parse is refused at its line and UTF-16 column, the document
   left as it was; CR LF and a byte-order mark, which the TOML editing library drops, put back on
   writing. The form is built from the document's own values, not from a schema (entry 30).
   Judged by: an edit in the form appearing in the text as exactly the expected text; a typed
   change in the text appearing in the form's field; an invalid text marked where it fails while
   the form keeps its last state; the saved bytes equal to the model's. The text view here is a
   native QML editor, the plan's fallback where Chromium cannot draw, so this point proves that
   fallback too. Failing it: if two views cannot stay in step through the bridge, the form and
   the text become two modes of one view.
3. **A million rows from a Rust model.** Proves that a QML `TableView` over a table model written
   in Rust draws only what is visible. Rust side, to build with the point: cells computed on
   demand from a deterministic source (core's PCG32), nothing materialised. Judged by: 1 000 000
   rows of 8 columns open in under one second; the last row reached and its cell read back; the
   process's memory with a million rows within 20 MB of its memory with a thousand; scrolling
   frame times recorded with a GPU and without. Failing it: the cell path moves into C++ inside
   the seam; if it is still too slow, the bridge is in question.
4. **Monaco with a language server on an ORCL file.** Proves that Monaco runs in WebEngine from
   files Oficina ships (no network), reaches Rust through a web channel, and that a
   language-server client on Oficina's side (entry 28) drives rust-analyzer on an ORCL file using
   `orcl-std`. Judged by: a planted type error marked at its line and column within 10 seconds of
   opening, within 2 seconds of an edit; completion offering the timer's methods; and nothing
   run on opening (entry 32): the test plants a build script, a procedural macro and a cargo
   configuration naming a compiler wrapper, each writing a marker file if run, and no marker
   appears. Failing it: a native code editor replaces Monaco (entry 28's third option); if
   rust-analyzer cannot be held to running nothing, the ORCL subset checker is the only check.
5. **A supervisão page embedded and read back.** Proves that a page served by a real supervisão
   host, started by the test on supervisão's own fixtures, shows in a WebEngine tab and that a
   test reads it back through a hook on Oficina's side, never through a script the page carries.
   Judged by: the value of a known object, driven by the bench through portal, read from the page
   equal to what the bench drove; the served page finding no native bridge object (entry 32:
   pages not shipped with Oficina get none). Failing it: on hosts where WebEngine cannot draw,
   web pages open in the system browser, as the plan already says; if it fails everywhere, the
   embedded browser is in question.
6. **Without a GPU.** Proves the plan's promise for virtual machines: everything but 3D works,
   Oficina detects software drawing, switches effects off, starts WebEngine in software mode and
   says so. Here: this machine with Mesa's software rasteriser forced, a Linux guest on QEMU/KVM
   without a virtual GPU, and Windows 11 on QEMU/KVM (the orchestrator's machine) on WARP. Judged
   by: points 1, 2, 3, 5 and 7 passing in each, the detection naming the software adapter, and
   point 3's frame times recorded. **Stated remainder:** Windows on Hyper-V, VMware and
   VirtualBox need machines this one does not have; they wait for the architect. Failing it: Qt
   Quick's one fallback is the normal pipeline over a software rasteriser, chosen before the first
   window (the review's minor 52); if that cannot carry the workbench, the plan's promise for
   virtual machines changes.
7. **One headless test that drives the interface.** Proves that a Rust test, run by cargo
   nextest, starts the shell with Spix's server, drives QML items by name (click, type, read a
   property) with no display, and that its exit code is the verdict. Judged by: one run that
   drives a QML control and an edit inside Monaco, the page read through Oficina's hook (entry
   29's first option); green 20 times in a row here; Qt's `offscreen` platform first, Xvfb only if
   WebEngine needs a display server. The window is a KDDockWidgets main window from point 1 on:
   its panes docked, and a named layout saved and restored inside the headless test; panes floated
   to another monitor are not judged headless (entry 29's third option). Failing it: another
   driver takes Spix's place (Qt's own test library from C++, or the accessibility tree), at the
   cost entry 29 counts.

### The runs elsewhere
Each is one command whose result is one file, so a run on another machine is a command to start
and a file to read back.
- **A Linux guest with no GPU** (point 6): `spikes/oficina/run-guest.sh` on this machine. It boots
  Ubuntu 26.10's own cloud image (this machine's release: the spike runs there as built here) on
  QEMU/KVM with 4 cores, 4 GB and no display device, this machine's folders mounted at their own
  paths, runs the spike's tests from nextest archives on `offscreen` and on X11 under Xvfb, where
  Mesa draws with llvmpipe, and shuts the guest down. Result:
  `spikes/oficina/target/guest/guest-run.txt`; the image and the guest's disk in
  `~/.cache/veredas/oficina/`.
- **Windows**, at a clone of the repository on the Windows machine:
  `powershell -ExecutionPolicy Bypass -File spikes\oficina\run-windows.ps1 -Expect software
  -ExpectAdapter "Microsoft Basic Render"` (no GPU) or `-Expect gpu`. It builds what is missing
  (AnyRPC, Spix and KDDockWidgets as here, Monaco from npm, supervisão's host), runs the suite on
  `offscreen` and on `windows`, point 7 twenty times, and the release timings. Result:
  `spikes\oficina\target\windows-run.txt`, its last lines each step's exit code. Run in the
  `win11` guest on 2026-11-24, started in the signed-in user's desktop session (the `windows`
  platform needs a desktop, which an SSH logon has not). What it needs installed first,
  in the versions this machine used where they apply, is installed by one command run elevated,
  `powershell -ExecutionPolicy Bypass -File spikes\oficina\install-windows-tools.ps1`, each piece
  from its publisher and checked before it runs (in the `win11` guest on 2026-11-24: 49 minutes,
  Build Tools 17.14.45, Git 2.56.1, uv 0.13.9 running aqtinstall's master at 4c75985). It also
  sets, for the user, `QMAKE` and `PATH` with Qt's `bin` and the C++ libraries' `bin`: any cargo
  build of Oficina's window needs the first (MSVC is found without a developer shell), and any test
  of its package the second, its window linked in (measured in the guest, 2026-11-25):
  - Visual Studio 2022 Build Tools 17.14 or later, workload "Desktop development with C++" (MSVC
    v143 for x64 and a Windows 11 SDK): Qt's `msvc2022_64` build is made with it.
  - Qt 6.12.0 for MSVC 2022 64-bit in `C:\Qt\6.12.0\msvc2022_64` (`-Qt` names another place),
    with Qt WebEngine, Qt WebChannel, Qt Positioning, Qt ShaderTools and Qt Quick 3D: through
    Qt's online installer (an account), or aqtinstall from its repository after 2026-11-22, since
    its last release, 3.3.0, cannot read Qt 6.12's Windows repository.
  - Rust 1.100.0 through rustup, its host `x86_64-pc-windows-msvc`, with the components
    `rust-src` and `rust-analyzer`; cargo-nextest 0.9.152.
  - CMake 4.5.1 and Ninja 1.13.2 on `PATH`; Git for Windows; Node.js 26.13.0 with npm 11.20.0.
  - Windows PowerShell 5.1, Windows' own; network to github.com, registry.npmjs.org and
    crates.io during the run; about 40 GB free and 16 GB of memory (the database engine's C++,
    built for supervisão's host, is the largest part).

### Results
On this machine, Qt 6.12.0 on its `offscreen` platform, through Spix, and again on X11 and in
Windows 11 (below); the numbers and what was learnt on the way are in the evidence. A test run
names its platform with `OFICINA_TEST_PLATFORM` (`offscreen` when unnamed).

1. **Passed** (2026-11-22). The planted project drawn row for row; a folder read when it opens
   and not before; a refresh keeps the open folders and the selection; a name holding markup drawn
   as its characters; a folder of 100 000 files opened in 157 to 343 ms from the click to its first
   row drawn (a release build, three runs, the machine's load about 30 on 24 cores). The bridge
   expresses the lazy item model in Rust alone; one C++ file starts the application.
2. **Passed** (2026-11-22). A TOML file opened from the tree shows as a form and as text. A value
   typed into the form came back in the text as exactly the expected text (its radix and its
   comment kept); a change typed into the text showed in its field; a value of the wrong type was
   refused by name; a text that does not parse was marked at its line and column while the form
   kept its last state and saving was refused, and once mended the form followed; saved, the file's
   bytes were the CR LF and the byte-order mark it was read with. The text view is Qt Quick's own
   text editor, so the plan's fallback where Chromium cannot draw passed with it.
3. **Passed** (2026-11-22; its frame times recorded with point 6). A table of 1 000 000 rows of 8
   columns, each cell computed from its row when the view asks: open in about 40 ms, its last row
   drawn in 22 to 28 ms after the jump, every cell of it the model's own, and the process's memory
   with a million rows within 0.2 MB of its memory with a thousand (release, three runs). The
   scrolling frame times, with a GPU and without, are under point 6, where the drawing paths are
   set.
4. **Passed** (2026-11-22). An ORCL file opened from the tree shows in Monaco, in a page Oficina
   ships, joined by Qt's web channel to a language-server client of Oficina's own (the review's
   entry 28, its first option, written in the model so ábaco's Python can share it). rust-analyzer
   marked a planted error at its place 3.8 to 6.1 s after the file was opened; Ctrl+Space offered
   the timer's methods; a correction typed into Monaco removed the mark 0.13 to 0.20 s later; and
   nothing of the project's folder ran (entry 32): a planted build script, a cargo configuration
   naming a compiler wrapper and a toolchain file naming a toolchain of scripts stayed unrun, where
   rust-analyzer started as editors commonly start it ran them. What holds them off: the project
   given to rust-analyzer as an inline description of its crates, build scripts and procedural
   macros off, the toolchain's own binary started in a folder of Oficina's. Spix cannot type into the
   page; a typing hook of Oficina's does, by the keyboard's path.
5. **Passed** (2026-11-23). Supervisão's own host, started by the test on the reference's worked
   example with maquinar's bench playing the plant, served its page into Oficina's web pane; the
   loop's speed, set by the bench and read by portal, was read back from the page through
   Oficina's hook (in a script world of Oficina's own, the page carrying no script for it) equal
   to what the bench held, 0.16 to 0.34 s after each change; the served page found no bridge
   object, where the page Oficina ships found its own.
6. **Passed** (2026-11-23, Windows 2026-11-24), but for its stated remainder. With Mesa's
   software rasteriser forced here (`LIBGL_ALWAYS_SOFTWARE=1`, on X11), and by itself in a Linux
   guest on QEMU/KVM with no display device (Ubuntu 26.10's cloud image, 4 cores, 4 GB, on X11
   under Xvfb), Oficina named llvmpipe as what draws it before its first window, switched its
   effects off, started WebEngine without the GPU (pages get no WebGL) and said so in its footer;
   Qt Quick kept its normal pipeline (OpenGL) over llvmpipe, the plan's fallback. Points 1, 2, 3,
   5 and 7 passed in both, and on `offscreen` in the guest, where Qt Quick draws with its own
   software renderer and Oficina counts that as software too (here in release, 100 000 files in
   174 to 227 ms and a million rows in 51 to 63 ms; in the guest 139 and 50 ms). Point 3's frame
   times, scrolling 500 rows a second for 3 s (median, 95th percentile and worst interval, ms): on
   this machine's GPU 17, 29 to 40, 41 to 105; over llvmpipe here 25 to 31, 42 to 54, 54 to 67;
   on `offscreen` 16, 17 to 24, 18 to 45; in the guest over llvmpipe under Xvfb, which holds no
   frame to a display's rate, 12, 20, 31. In Windows 11 on QEMU/KVM with no GPU (the `win11`
   guest), Oficina asked Direct3D 11 for its adapter before the first window and named WARP, the
   Microsoft Basic Render Driver; Qt Quick drew through Direct3D 11 over it, effects off, pages
   without WebGL, and the footer said so; points 1, 2, 3, 5 and 7 passed there on `windows` and on
   `offscreen`; the frame times over WARP 31 to 32, 49 to 51, 56 to 67. **Not run:** the stated
   remainder, Hyper-V, VMware and VirtualBox.
7. **Passed** (2026-11-23). One test, run by cargo nextest with no display, its exit code the
   verdict: a value typed into the form and the text following it, an edit typed into Monaco and
   read back through Oficina's hook, and a named layout saved by KDDockWidgets' own saver, the
   panes laid out anew (one closed, one floated into a window of its own) and the layout restored,
   every pane back in the main window at its place and size, the page that floated and came back
   still holding its edit (moved, not reloaded). Green 20 times in a row, about 2 s a run. Panes
   floated to another monitor are not judged headless.

On X11 too (2026-11-22, once the architect installed the seven libraries Qt's X11 plugin needs):
the same tests passed on Qt's `xcb` platform, through this machine's display (the desktop's
XWayland, OpenGL 4.6 on its Intel GPU), and the timings held in release (a million rows open in
47 to 63 ms, 100 000 files in 154 to 226 ms); on 2026-11-23 the spike's 40 tests, points 4, 5 and
7 among them, passed there with the GPU and over llvmpipe.

In Windows 11 (2026-11-24, the `win11` guest on this machine: QEMU/KVM, 8 cores, 16 GB, no GPU, so
Direct3D 11 over WARP), Qt 6.12.0 for MSVC 2022: the spike's 40 tests (Linux's 43 but for three of
Unix's own: an unreadable folder, a symbolic link, a name that is not UTF-8) passed on Qt's
`windows` platform in the signed-in desktop and on `offscreen`, every point among them, from one
command (`run-windows.ps1`) that built the C++ libraries from nothing; point 7 20 times in a row,
about 2.3 s a run. Release, three runs: a million rows open in 46 to 88 ms, the last row drawn in
23 to 50 ms, its memory within 2.3 to 7.1 MB of a thousand rows'; 100 000 files in 160 to 228 ms.
In the run of record point 4 marked the planted error in 5.0 and 5.1 s and cleared it 0.13 and 0.16
s after the edit; once, with this machine loaded by other sessions, the mark came after its 10 s,
and five runs straight after marked in 3.6 to 5.2 s. Point 5's page read 0.11 to 0.31 s after each
change. "Nothing of the folder ran" says less there of the planted toolchain file, whose scripts
Windows does not run.

### Verdict
Given 2026-11-25, on the seven points' evidence: **Qt Quick, its logic in Rust through cxx-qt
behind one seam, KDDockWidgets, Qt WebEngine for Monaco and the embedded pages, and Spix for the
tests carry the workbench, on Linux with a GPU and without, and on Windows 11 without one.** Every
point passed on Linux (`offscreen`, X11 with this machine's GPU and over llvmpipe, a Linux guest on
QEMU/KVM with no GPU) and in Windows 11 on QEMU/KVM over WARP (`windows` and `offscreen`), each
from one command whose exit code is the verdict, and no failing branch of any point was taken: the
bridge expresses the lazy models in Rust alone, the C++ stays one file inside the seam, Monaco is
kept, rust-analyzer is held to running nothing of the folder, and the embedded browser stays.
- **What it does not cover:** the stated remainder, Windows on Hyper-V, VMware and VirtualBox,
  needs machines this one has not (the architect's); Windows with a GPU was not run, the guest
  having none, and no point asked for it (Qt Quick takes Direct3D 11 there too, on the GPU's
  adapter instead of WARP); panes floated to another monitor are not judged headless; on Windows
  the planted toolchain file proves less (its scripts do not run there). The review's entries the
  spike measured (28, 29, 32, 34 among them) stay unruled under Q31: the spike gives their answers,
  not their rulings.
- **What is kept:** the model (`tree`, `document`, `formats`, `lsp`) and the bridge's shape (one
  seam, one C++ file) are the crate's starting point, each part entering as its clause is
  written; the test driver (Spix through the tests' `common`) and the runs elsewhere
  (`run-guest.sh`, `install-windows-tools.ps1`, `run-windows.ps1`) carry on as the crate's. The
  QML panes are the spike's and are rewritten under the design system. P-015 becomes clauses
  with the crate (Before the code).

## Open
- **Q31, the review's majors and minors**: ruled on 2026-11-25 and 2026-11-26, those that touch
  Oficina written above where each applies (22, 23, 24, 28 to 35, 37, 40, 42 to 46, and the minors
  47 to 52 and 54). Left: minor 53, bookkeeping (what waits on undecided work, marked so: the HMI
  creator waits for the panel HMI's plan).
- **Q371**, Oficina's: how far back it speaks to an older controller (Q235's floor); it waits
  with controlador, paused.
- **The first delivery's asks** ("The first delivery for testing", above): the form's schema from
  the formats' owners, portal's shared instance with its token, health figures, lines and client
  build, supervisão's host for a program, comissionador's executable for a screen, and the
  architect's word on a run arming a shared session's switch.
- **Q36, Q37 and Q43**: ruled but for what waits on the security study (Q43, 2026-11-26): a
  signature over a download's manifest, a keyed check on each altering request, and the end date
  of certificates issued after 2038. **Q45**'s remaining readings (its points on Windows, G2, C5
  and a Modbus module's own timeout are ruled and written above).
- The research behind these decisions (five PLC suites' manuals; three toolkits, Qt 6.12, Avalonia
  12.1 and Slint 1.18; studies of Qt without a GPU, of cxx-qt and KDDockWidgets, of Qt Creator as
  a platform, of softPLC debug and online-change mechanisms and of fieldbus master stacks) was
  read in the assistant's research runs. Their reports are not in this repository.
