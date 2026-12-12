# veredas-comissionador: the plan

The testing platform of Veredas 2; screens say **Comissionador**. `docs/veredas-plan.md`
("veredas-comissionador: the testing platform", decision 6) wins on intent; `.zen/contract.md`
(P-006, then the `C-2xx` clauses it becomes) wins on status. This file says what comissionador
holds, how a test runs against a plant, what the engine offers Oficina, in which order it lands,
and the traps met on the way. The test file and the function file are `docs/test-schema.md`; the
look is `docs/design/comissionador/`. Phases 1 to 5 and 7 to 9 are built: the reading and the
check (C-200, C-201), the engine, live and replayed (C-202, C-203), the run record and the report
(C-204, `docs/report-schema.md`), the executable (C-205), the tester's first test (C-206), the live
run's join of the shared instance (C-207) and the executable for a program (C-208, C-209, C-210);
phase 6, for Oficina's designer, waits for it.

## The role nobody covers
**Comissionador runs a plant's acceptance tests: a test, written as one plain-text file, drives
the machine through portal's gated writes, waits for and measures what the plant does through
portal's data, live or replayed over a stored window, branches on what it measured, and ends
every run in an acceptance report kept with the evidence it rests on.**

No other component answers this: portal reads, stores and serves the plant and gates its writes,
but judges nothing; supervisão shows a plant to a person and offers its writes one at a time;
the bench plays a plant and judges nothing either; controlador runs a machine's program, where a
test checks the machine from outside; ábaco computes on workbooks. Veredas 1 never had it: its
`comissionador` was a name and a list of questions (`docs/comissionador-plan.md` there, the
seed of 2026-10-24), and the acceptance tests of a plant were run by hand, watching a dashboard.

## Decisions it builds on
- **Decision 6** (the plan, 2026-11-05): one test file, two views (text and flow chart), script
  boxes, functions written in text and reused as blocks, branching on any outcome, with retries;
  an acceptance report for every run; tests in plain text, diff-able in git.
- **Through portal** (the plan, "Adding a component", rule 3; law L5's map: comissionador uses
  portal): it reads plant data only through portal and drives machinery only through portal's
  gated writes. It holds no socket, no OPC UA client and no catalog of its own.
- **The design** (`docs/design/comissionador/`): the block kinds and their colours, the flow
  chart's top-to-bottom reading with branch exits to the right, functions as blocks with input
  ports left and output ports right, a `reads` line and no writes in a function, the layout
  written by the flow view as the file's last block, gated writes counted before a run, runs
  kept under `runs/<test>/<n>` with their step results, the portal data they used and their
  report, a failed live run replayable from its own window, a run that times out on a wait
  shown as aborted (the run history's "replay · aborted · wait_pe timeout").
- **The designer is Oficina's** (`docs/oficina-plan.md`, "Surfaces that arrive with their
  components"; the briefing's A6.2): the flow-chart designer, the text editor on the same file
  and the run-and-report screen (PDF, sign-off) are delivered together in Oficina. Comissionador
  is the engine they stand on: a library and one executable, no interface of its own, like
  portal and the bench (Q12, Q14).
- **Local, no accounts** (Q20): whoever runs a test types the name the report carries.
- **Sessions in process** (Q19, supervisão's ruling, followed here meanwhile): comissionador's
  executable starts the plant's portal session from its project file in its own process, as
  supervisão does (Q313 asks whether it should reach a portal over HTTP instead, or as well). A
  live run on Linux joins the project's shared portal instance instead (C-207; C-099; the
  decisions log of 2026-12-09, "who joins the shared instance"); a replay, and a live run on a host
  with no shared instance, keep a session of their own (below, "A live run joins the project's
  shared instance").

## Scope
- **The test language** (`lex`, `parse`, `model`; `docs/test-schema.md`): the test file
  (`veredas-test`) and the function file (`veredas-functions`), stamped in TOML and read by
  core's header reader, every node of the syntax tree carrying its place in the text.
- **The check** (`check`): a test and the function files it uses checked whole before a run,
  every problem named with its file, line and column; the counts the designer shows (steps,
  branches, functions, gated writes); the flow graph the flow view draws.
- **The engine** (`plant`, `eval`, `run`): a checked test bound to a portal session and run,
  step by step, on a clock that is the store's axis, live against the plant or replayed over a
  stored window; writes through portal's gated handles alone; branches, `on` routes and retries;
  functions and script boxes; a stream of events while it runs; a stop by the tester.
- **The run record and the acceptance report** (`record`): every run kept under
  `runs/<id>/<nnnn>/` with the exact text that ran, its steps, its criteria, the values it
  reported, its writes, the rows it read and its verdict; a tester's note and signatures; read
  back for the run history and for a replay of the run's own window. Its form is Q312's.
- **The executable** (`main.rs`): `veredas-comissionador check <test>`, `run <test> --project
  <project.toml>` and `replay <test> --project <project.toml> --from <t> --to <t>`, the verdict
  in the exit code, for a commissioning laptop and for a pipeline with no Oficina.
- **For Oficina, later**: the edits the flow view makes, written back into the text with
  everything else kept byte for byte (below, "What the engine offers Oficina").
- **Built** (the decisions log of 2026-12-09, C-207): a live run joins the project's shared portal
  instance (C-099) over its HTTP interface, behind the same `Plant` (Q313 (c)).
- **Later, named, no code now**: a replay from a run's kept
  evidence once its session is gone (it needs a stored window portal can open read only); a
  `sign` setting for safety tests that need a witness (Q312).

## Rules
- **Through portal, both ways.** Every value a test reads is a row of portal's store, read through
  portal's library; every write is portal's OPC UA handle or channel handle, behind portal's
  master switch and whitelist (C-043, C-044). A run arms the switch for itself only once the
  person has confirmed its test's gated writes (their list's fingerprint), by the session's own
  arming its embedder hands it, or through the project's shared instance by a member's hold of its
  own (C-207), and disarms it at its end; a switch it finds armed it leaves as it found it (Q314
  (b), the confirmation's form Q320). Its sources name the session's arming once, in the
  executable, and the hold once, in the instance's plant, and a test holds that by reading them.
- **The test file is the program.** What a run does is what the file says; the flow chart is a
  view of it, and positions are the one thing the view adds (the `layout` block). Nothing about a
  test lives elsewhere: no hidden settings, no state between runs but the runs folder.
- **A function only reads; a script box never touches the plant.** A block that is a function
  can be placed anywhere without a review of what it might write; a script box computes the same
  in a live run and in its replay.
- **Live and replay are one engine.** The same interpreter judges every step on the rows' own
  stamps; the modes differ in where the rows come from (arriving, or stored) and in what a write
  does (sent, or noted). A replay of a live run's window reads the rows the live run read.
- **Every run ends in a report**, whatever its verdict, aborted ones included; a run that could
  not start (refused at its check or at binding) is no run and leaves nothing.
- **Fixture first: the bench is the plant.** Every clause of the engine is proven against a
  portal session fed by maquinar (`Bench::start`: its OPC UA server with reactions, its
  controller reference over a real socket), never a mock of portal; comissionador's tests
  dev-depend on the bench (law L5 ignores dev tables).
- **Content-agnostic**, like the rest of the suite (Q8): no device, vendor or product in code,
  comments, tests or fixtures; the fixtures are the schemas' worked examples.
- **Typed errors on the public surface**; no `unwrap`/`expect` on an I/O path; tests may unwrap.
- **A library first, one executable on top**, depending on core and portal alone (`MAP`:
  `veredas-comissionador → [veredas-portal]`).
- **One test file per capability**, so a clause links one file and a change to one capability
  re-stales only its own recorded run (the recorder hashes the file a clause links, not a program).
- **The tests are one program, each file where it always was** (2026-12-10, the suite's pilot;
  `.zen/practice.md`, "Builds", "A crate's tests are one program, its test files left in place").
  The manifest turns `autotests` off and names one test, `suite`, at `tests/suite.rs`, which
  declares each file of `tests/` as a module by `#[path]`, named as its program was
  (`instance::a_run_…`), and the helpers of `tests/common/` once; each file uses them as
  `crate::common`. A new test file is a new line there, or the law C-300 names it. The pilot moved
  the files to `tests/suite/` first (18646a84); they came back, since a path is named from outside
  the crate too. Every heavy program linked portal, the bench and their dependencies again; one
  program links them once. Measured in a copy of main at b58ec358, its
  build folder warm: the test programs 1102 MB to 161 MB; a line in the library 1187 MB written to
  246 MB; a line in core 1373 MB to 432 MB; the same 176 tests in the same time; a line in one
  test file 121 MB to 146 MB and one to two and a half seconds more, since it compiles every
  module. The two commands:
  - **A clause's run**: `cargo nextest run --profile no-browser -p veredas-comissionador --test
    suite -E 'test(/^<module>::/)'` (C-200's adds `-p leis --test real_tree` and `|
    binary(real_tree)`), recorded with `zen-record-run.js` as ever.
  - **A mutant's build and run**: `cargo nextest run --profile no-browser -p veredas-comissionador
    --test suite --no-run`, then the clause's run with each module of the clause in the filter
    (`-E 'test(/^a::/) | test(/^b::/)'`). The build is the whole program whatever the clause; the
    filter keeps the run to its tests.
  - A critic's probe is a program of its own beside it, built only in the critic's copy: with
    `autotests` off, the copy's manifest names it (`[[test]]`, `name = "probe"`, `path =
    "tests/probe.rs"`), and `tests/probe.rs` declares `#[path = "common/mod.rs"] mod common;`
    and includes a file it needs as `#[path = "<x>.rs"] mod <x>;`.

## What it absorbs from Veredas 1
Nothing of code: Veredas 1 has no comissionador crate. Its seed plan (2026-10-24) asked five
questions, and this plan answers them as follows:

| The seed's question | Here |
|---|---|
| The plant I/O boundary: a consumer of veredas's gated surfaces, or a direct connector? | Through portal, reads and writes (the plan's rule; decision 6) |
| The authoring surface: egui, web, or its own app? | Oficina's designer (A6.2); the engine has none |
| What a procedure is on disk | One plain-text test file (`docs/test-schema.md`, Q310) |
| Execution semantics: steps, assertions, timeouts, retries; manual entries | The test language; a step for a person's entry is not designed yet (below, "Open") |
| The report: format, contents, where it lands | `runs/<id>/<nnnn>/`, its form Q312 |

## How a run meets the plant

**The door.** The engine reaches portal through one interface, `Plant`, so a second way to reach
it (Q313) is a second implementation, not a second engine. It asks four things: the store's
catalog (every table with its columns and types); the rows of a table in a window of the store's
axis (`DuckStore::query_rows`, newest first, which the engine pages and orders); a write of one
OPC UA tag (the session's `OpcHandle::write_tags`, the tag found by its table and column in the
session's compiled spec, the value coerced to the tag's type by `serve::coerce`); a send of one
catalog message (`ChannelHandle::send`). It reads the switch's position, and sets it only by the
arming its embedder hands it (`LivePlant::with_arming`, the session's own `set_writes_armed`), for a
run whose gated writes the person confirmed (Q314 (b)). The in-process implementation holds a
session's `Live` and reaches its store by two readers alone (`query_rows`, `list_tables`).

**The clock.** A run keeps a moment on the store's axis (`docs/test-schema.md`, "Time"). A wait
gathers the rows of every table its condition reads, from the clock on, in stamp order, applies
each to the values it knows and evaluates the condition at that row's stamp; the first stamp at
which it holds is the step's moment, and the clock moves there. Live, the engine polls the store
every 50 ms and treats a moment as read once it is 250 ms past (the session's pump flushes every
50 ms), and a write moves the clock to the plant's answer. Replayed, the rows are all there, and
the stored window's end is the run's horizon. The same rows give the same verdict both ways.

**Bound before it runs.** Before its first step a run checks the test against the session: the
session's name against `portal`, the mode against `modes`, every table and column the test and
its functions read (a column read through a name no table it may hold a row of has among them, an `await`'s and through every copy), every `write` target an OPC UA tag marked writable, every `send` a channel
and a message of the session, and, live, when the test writes, the switch armed, or the person's
confirmation of its gated writes (the fingerprint of their list and of every text they depend on)
with a way to arm it. A refusal there starts nothing and writes no run.

**What a write is.** Live, a `write` or a `send` goes to the plant through portal's handle and the
step's detail keeps portal's answer word for word; a refusal (the switch turned off mid-run, a
server away, a write that may or may not have reached the plant) ends the step in `error`, which
aborts the run unless the test routes it. Replayed, nothing is sent; the step passes with the
note "not sent: replay" (Q315).

## A live run joins the project's shared instance

Decided in the plan's decisions log (2026-12-09, "who joins the shared instance, and its write
switch"), inside Q31 entry 22, Q313 (c), Q314 (b) and Q320 2 (a): one portal instance per project
on a host, shared by what tests and what monitors (portal's C-099 to C-102). A live run is one of
its members, so the plant is polled by one process, and the run, its hold on the switch and its
writes are seen by the instance's other members (Oficina's Session pane, C-254; a supervisão page).

**Which runs join.** `run` on Linux opens the project's instance as the member `comissionador`
(`shared::open`, portal's `peer` feature): the one that runs on the host for this project, found
through the rendezvous in the home's folder of instances, or one it starts from `veredas-portal`
beside its own executable (a release ships them side by side, the decisions log's point 5). The
run reads and writes through the instance (`InstancePlant`, the second implementation of `Plant`)
and its end is its leaving; the instance stops after its grace when the run was its last member.
Two runs of one project at once are two members of one instance, so the store-name retry of a
session started in process (C-205's rounds 12 to 14) does not apply to them. Portal's executable
not beside comissionador's, or an instance that cannot start, refuses the run (4) by its cause,
nothing run and nothing kept.

**What stays in process, and why.** A `replay` starts its own session from the project, as now:
its window is a past one, whose rows the instance's store need not hold (that store begins at the
instance's start, the session's start reading what its logs hold back), it sends nothing, and it
needs nothing polled from the plant, so it starts no instance and joins none; its session's
switch stays off ("never over the wire" stands for it). A store the project names outright that a
running instance holds refuses such a replay by portal's text. A live run on a host with no
shared instance (Windows, portal's P-024) starts its own session as before, with C-205's limit
stated: a second session on the plant, with a switch of its own, unseen by an instance's users.

**The switch.** What a run must be confirmed for is decided from the test and the project, before
anything starts, as now (Q320, Q321): a test that writes is refused unless its gated writes are
confirmed by their fingerprint or the project arms the switch itself (then the instance's base is
armed for every member), another member's hold never sparing it. Joined by choice to an edited
project, the project arms the switch only where the file the run read and the project the instance
runs both arm it: a file that does not is asked before joining, an instance whose project does not
is asked after joining, and the confirmed run holds the switch itself (C-207's round 2: a file
arming over an instance that does not had let a write reach the plant on another member's hold).
A confirmed run places a member's hold
(`POST /api/arming`, through the instance's own route behind its token) once joined and before its
first step, and releases it at its end; the instance releases it too when the run's process dies
(its membership ends). A switch already armed when the run joins (the project's base, another
member's hold) is said so at the start, and the run's own hold goes beside it, so another
member's release does not turn it off under the run; released at its end, the switch is left as
the others hold it (Q320 2 (a)). Another member may release its own hold or leave mid-run; the
run's writes stay armed by its hold. Q323 stands as (a): a replay over a project that arms its own
switch is refused; through an instance such a project's base is armed, which a live run says.

**An edited project.** An instance running the project as it was before an edit is refused by
name with both digests (portal's `SharedError::Edited`), nothing run and nothing kept; `--join-edited`
joins it as it runs, the tester's choice, said in the run's output. A run that would hold the
switch never runs through such an instance, `--join-edited` or not (the orchestrator's repair of
2026-12-09, inside Q321 (a), from Oficina's C-257 round): the held switch lets through the
replies of the project the instance runs, while the person confirmed the replies of the files as
they are now (`writes`, a refusal's `replies`), and the instance does not serve its own. It is
refused `edited_hold` before any hold: before joining when the file leaves the switch off (the
hold is then certain, and portal is asked not to join an edited instance), flag or not; after
joining and leaving when the file arms the switch and the instance's project does not (the hold
shows once the instance's switch is read), with the flag alone: without it portal refuses the
edited instance first (`edited`). The person restarts the instance on the saved files, or runs
without a hold; a run that holds nothing (a test with no gated write, or a switch both the file and
the instance's project arm) joins as before. The instance is held to the files as the run read
them, by their digest taken around its reading of them: files edited while it joins (an instance it starts
loads them seconds later) count as an edit, and so do files that no longer read. The digest is
taken before the run loads the project and again after (portal reads the files apart from the
load): two digests apart name no one version, and the run is refused `project`, to run again
(C-207's round 11); an edit and its undo both landing within the run's own reads are not seen. Edited between
the run's reading and portal's own, so that portal finds them alike, they are joined (C-207's
round 5): a run that would hold then leaves before any hold, refused `edited_hold`, flag or not,
and one that would not, given no flag, leaves at once, refused `edited`. Edited the other way
round (after the run read them, before portal did), portal refuses as edited an instance that runs
what the run read: its refusal names the instance's digest, and the run, finding it its own, joins
the instance as it runs (C-209's round 11). The finer answer, the confirmation listing the
replies the instance runs so the join is allowed where they agree, needs the instance to serve its reply rules or their digest:
asked of portal (below). The run checks its test
against the instance's catalog; which tags are writable and which messages a channel sends it
compiles from the project file as it reads it (a project file that is a link read from its
target's folder, as portal reads it, and named by its target in the run's words) (portal's `opc::compile`, each channel's catalog),
the instance's own digest unless joined edited, where a write the instance does not allow is
refused by the instance at that step: portal serving them is asked (below).

**What it reads of the instance.** The catalog (`/api/tables`); a table's rows in a window of the
store's axis (`/api/table/data`, the page `query_rows` gives in process, newest first); the
switch and the members (`/api/instance`); the session's name and each log's `history_read`, waited
for as a live run waits now (the snapshot's health, read by key until portal types it); the plant
clock on the host (the instance's clock is the same host's). It writes (`/api/opc/write`, the tag
by its node id) and sends (`/api/channels/send`), and keeps what it read as its evidence as now.
It waits up to 60 s for each answer, past the plant's own bound on a write, so the instance's 504
(a write that may have reached the plant) is read; a write or a send that left for the instance and
got no answer within it is kept sent, as one that may have reached the plant (C-207's round 1).

**Asked of portal** (through the orchestrator): the writable tags and the channels' messages a
member may write and send, as the instance runs them; `history_read` typed in the snapshot's
health (Oficina's ask too); the reply rules the instance runs, or their digest, so a confirmation
lists them and a run that holds the switch may join an edited instance where they agree.

**Its tests.** A run and a second member on one instance, one process polling the bench's plant;
the run's hold seen by the other member while it runs and gone after, the switch left as the
other holds it; a run that finds the switch held by the other member; an edited project refused
by name, then joined by choice; a run that would hold the switch over an edited instance
refused, never joined, flag or not, where the file leaves the switch off, or joined and left with
no hold where the file arms it, `edited` first without the flag; files changed while a run joins
(a project file that is a pipe, each reader served its version), refused by kind; a run killed mid-run, its hold
and membership released by the instance; two runs at once as two members of one instance.

**The one-time cost.** C-205's live-run tests go through an instance and its statement changes;
C-200's guard holds the join and the hold each in one place; C-206's page and test run through an
instance: each goes back through its refute rounds. C-201 to C-204 keep their tests.

## What the engine offers Oficina
Oficina's designer and run-and-report screen (A6.2) stand on this, all of it headless and tested
here, so Oficina's tests drive its interface and not the engine's logic:
- **Parse with places**: the syntax tree of a test or a function file, every step, action, arm,
  route and position with its byte range, line and column; problems never a panic, each with its
  place, so the text view underlines them.
- **The check and its counts**: problems; steps, branches, functions and gated writes (the
  inspector's "3 gated writes in this test"); a function's signature, the block's ports.
- **The flow graph**: a node per step with its block kind (the kind of its first action, `stop
  fail` drawn as a fail end) and its actions as text; edges for the fall-through, each `on` route
  (labelled with its outcomes), each branch arm (labelled with its pattern), each retry (with its
  `max`), each `stop`, and the start and end nodes; the positions from `layout`.
- **Edits as text**: a step's position set (the `layout` block written, every other byte kept),
  then, as the flow view needs them, a step added, removed, renamed (its routes renamed with it),
  an edge moved; each returns the new text, so the text view and git see what the flow view did.
- **Binding against a session**: the same checks a run makes before its first step, without a
  run, so the inspector can say a target is not writable or the switch is off.
- **A run with its events**: every step's start and end (outcome, detail, attempt), every
  criterion as it is judged, every value reported, every write and its answer, the verdict; the
  tester's stop.
- **The runs of a test**: listed newest first with mode, verdict and duration; one read back
  whole; a note added; a report signed, and frozen once signed.

**For the first delivery** (2026-12-08). Oficina runs no session and drives comissionador as its
executable (`docs/oficina-plan.md`, "How Oficina meets the others"). What the executable gave a
screen on that day, and what was to build (built as "The executable for a program" says, below):
- **The gated writes, to confirm**: a run without `--arm` lists the test's gated writes and the
  session's replies with their fingerprint, as text on standard error, once the session started
  (Q320, Q321). To build: a command printing them for a test and a project as JSON, nothing run.
- **A run confirmed**: `--arm <fingerprint>`, built.
- **A run followed**: every step printed as it ends, for a person. To build: the library's events
  (C-202) as one JSON object a line, the record's folder at the end; nothing is printed while a
  wait waits, so the value last read and the time left are to add if the screen shows them.
- **Its record**: read by Oficina against `docs/report-schema.md`. To build: `note` and `sign` as
  commands (the library's `record::note`, `record::sign`).
- **A refusal** is plain text (`Refused`); a screen telling the switch off from a binding
  problem needs its kind.

## The executable for a program

Asked by Oficina's plan ("Comissionador, for the run") and briefed by the orchestrator on
2026-12-09: a screen drives the executable and reads what it prints, so the executable gives a
program what the library holds, in formats of their own, each stated in
`docs/comissionador-output.md` and held to the letter by the tests. What a person reads stays as it
is: the program's form is asked for with `--json`, given once, on `writes`, `run`, `replay`,
`note` and `sign`. A program's output is a format like a file's: each JSON text names its `format`
and its `version` in its first object, so a program refuses a version it does not know.

- **The gated writes, to confirm** (C-208): `writes <test> --project <project.toml>` lists a test's
  gated writes and the session's replies with their fingerprint, nothing run: no session started
  and no instance joined, the test and the project read as a run reads them. For a person, the
  lines a refused run prints; with `--json`, one object, `veredas-gated-writes` version 1: the
  test's id, the project's session name, the writes as the test writes them, the replies as the
  project gives them, the fingerprint that confirms them (`--arm`), and whether the project arms
  the switch itself (then a run asks for none).
- **A run followed** (C-209): `run --json` and `replay --json` print the run's events as one JSON
  object a line, `veredas-run-events` version 1, named in the first line with the test, the mode
  and the project: the instance joined (a live run through it, C-207), each step started and ended
  (its attempt, outcome, detail and moments), each criterion, each value or note reported, each
  write or send with its answer, the verdict, and the record's folder at the end (or why it was not
  kept). A refused run's last line is the refusal with its kind; a test with problems, its problems
  with their places. Not taken for the first delivery: a line while a wait waits, the value last
  read and the time left. The engine reads the store every 50 ms and decides a wait in itself;
  a line per read would flood a screen and one a second needs the engine to hand out its
  condition's values mid-wait, a change of C-202's events. A screen shows a step's start (its
  moment) and its text from the test; the wait's bound is in the test. Asked again if Oficina's
  screen needs it.
- **A refusal's kind** (C-209): every refusal a program reads names its kind, typed where it is
  made (never read back from its words): `command line` aside (exit 2, the usage, a program's own
  mistake), a test's problems told as `problems` rather than as a refusal, `project` (it does not
  load, a store keeping a window, a
  replay over a project arming itself, its files changing while a live run reads them), `instance` (portal's executable missing, another release,
  one that cannot start or none answering), `edited` (the instance runs other files than the
  run read, the flag not given: portal's refusal before any join, or the run's once joined when
  the files changed between its reading and portal's, unless it would hold; joined with
  `--join-edited` by a run that holds no switch), `edited_hold` (a run that would hold the
  switch over an edited instance: restart it on the saved files; flag or not, but where the
  project file arms the switch and portal refuses the edited instance first without the flag,
  `edited`), `session` (the session of the run's own did not start), `history` (a log's
  history not in the store at the bound), `store` (the store could not be read), `record` (the run
  cannot be kept), and the engine's own (C-202): `session_name`, `mode`, `window`, `binding`,
  `confirmation` (the switch off for unconfirmed writes, the writes and the fingerprint with it),
  `store` and `constant`.
- **Its record** (C-210): `note <folder> <text>` and `sign <folder> --role <role> --name <name>`
  over a kept run (`record::note`, `record::sign`, C-204's rules: a signed report frozen, a role a
  test names), for a person a line, with `--json` the report's state as one object,
  `veredas-record-change` version 1.

## Module map
```
veredas_comissionador
  lex       the tokens of a test or a function file, each with its place; the header cut off
  parse     the syntax tree, every node with its place; the stamp read by core's header reader
  model     a test and its functions as the engine runs them: steps, actions, routes, expressions
  check     the whole check: names, routes, retries, calls, reads; the counts; the flow graph
  eval      values and expressions: the types, the comparisons across them, interpolation
  plant     the door to portal: the catalog, rows in a window, the gated write and send, in
            process (`LivePlant`) or through the project's shared instance (`InstancePlant`)
  run       the interpreter: the clock, steps, outcomes, branches, retries, functions, events
  record    the runs folder: the record and the report written and read back, note, signature
  edit      the flow view's edits as text (later, as Oficina's designer needs them)
  main.rs   veredas-comissionador check | writes | run | replay | note | sign, `--json` for a program
```

## Phases
1. **The grammar and the check.** The crate at `2.0.0-alpha.1`, listed in the workspace;
   `lex`, `parse`, `model`, `check`; the reference's worked examples loaded from
   `docs/test-schema.md` and every statement of it held against the reader; every refusal by its
   text and place. Clauses: C-200, the component (P-006 promoted: a library and one executable,
   core and portal alone, its plan before its code, the switch armed in one place, for a run alone);
   C-201, the test file and the function file read and checked.
2. **The engine, live.** `eval`, `plant`, `run` against a portal session fed by the bench: the
   worked example against the controller reference's machine, and tests of every action, route,
   outcome and verdict against the bench's OPC UA server and its reactions (a gated write
   refused while the switch is off, then landing armed; a wait on a reaction; a branch and a
   retry; a function's timeout; a script's fault). Clause C-202.
3. **Replay.** The same tests replayed over a stored window of the session; a live run's own
   window replayed to the same verdict and values; the window's end aborting a run. Clause C-203.
4. **The run record and the report.** `record`: written under `runs/<id>/<nnnn>/`, read back,
   listed; the note; the signature, frozen after (as Q312 is answered). Clause C-204, its
   reference `docs/report-schema.md`.
5. **The executable.** `check`, `run`, `replay` from the command line, the verdict in the exit
   code. Clause C-205.
6. **For the designer.** The flow graph and the edits as text, when Oficina's designer starts
   (P-015); clauses then.
7. **The tester's first test** (2026-12-08, the first deliveries for testing):
   `docs/comissionador-conveyor.md`, a conveyor over OPC UA with its logs beside it, named by the
   tester machine's conveyor contract (`docs/alforge-plan.md`), copied from its page and run with
   the executable against the bench in the suite. Clause C-206.
8. **The shared instance** (2026-12-09, the decisions log): a live run joins the project's
   instance as a member, holds the switch for its confirmed writes, leaves at its end (above, "A
   live run joins the project's shared instance"). Clause C-207; C-200, C-205 and C-206 back
   through their rounds.
9. **The executable for a program** (2026-12-09, Oficina's first delivery): the gated writes as
   JSON, a run's events as JSON lines with a refusal's kind, `note` and `sign` as commands
   (above, "The executable for a program"). Clauses C-208, C-209, C-210.

Each phase ends with `tools/gate.sh --profile no-browser -p leis -p veredas-comissionador` green
(its reach: `cargo tree -i veredas-comissionador --workspace -e normal,build,dev --prefix none`),
its clauses recorded, refuted and verified, and a push.

## Questions
Asked in `docs/questions.md`; Q310 to Q319 decided by the architect on 2026-11-25, Q320 and Q321
on 2026-11-26:
- **Q310** the test file's syntax: the design's language, refined, with the suite's stamp.
- **Q311** the script box's language: the test language's own statements.
- **Q312** what an acceptance report holds and who signs it: a TOML record per run with the
  evidence beside it, the PDF drawn by Oficina; anyone signs by a typed name, a signed report is
  frozen, and a test may name the roles that must sign, its report awaiting them until they have
  ((e), built: C-204).
- **Q313** how the engine reaches portal: in process now, over portal's HTTP interface once the
  link between two portals exists (P-019), behind the one `Plant` ((c)). For a live run on the
  host of the project's shared instance the link is C-099's, which needs no P-019: the run joins
  it (the decisions log of 2026-12-09, C-207).
- **Q314** who arms portal's write switch for a run: the run, once the person has confirmed its
  test's gated writes, disarming it at its end ((b)).
- **Q315** what a write does in a replay: not sent, noted.
- **Q316** how retries count: per route, over the whole run, never reset.
- **Q317** how a test names plant data: portal's own `table.column`, aliases when tests over many
  alike objects need them.
- **Q318** where a replay's clock stands after a write: portal stores each write with the moment
  it was answered ((a), waiting on portal; the limit stands meanwhile).
- **Q319** how a replay knows a session start's read-in is done: portal says so ((a); built,
  portal's `SourceHealth::history_read` of C-096, which the replay waits on).
- **Q320** how a person confirms a run's gated writes with no screen, and what a run does with a
  switch it finds armed: by the list's fingerprint (`--arm`), and leaves it as found.
- **Q321** what the confirmation covers, the switch being the whole session's: the test's gated
  writes and the session's own replies, listed and fingerprinted together ((a)).
- **Q322** whether a replayed write takes its live run's answer: once portal's table of writes is
  built (Q318 (a)), the outcome the live write had, read from it by its target and its moment
  ((b)); until then not sent and passing, C-203's claim narrowed to live runs whose every write
  and send was taken.

Open and not asked yet, because nothing waits on them: a step in which a person enters a
measurement or confirms what they saw (the seed's "minimal manual work"); how many ports a
function block shows before it collapses (the design's open point, Oficina's to draw).

## Traps
Recorded as the build meets them.

- **A replay could not see a session start's read-in end** (C-205, Q319). Portal showed a log's
  line count and last stamp only: lines holding still across two refreshes were a guess that a
  family's empty members beat (portal waits for each member to hold still before the next), and
  a stamp past the session's start one that a clock ahead beat. Portal now says it per log
  (`SourceHealth::history_read`, C-096). A history that cannot be whole is never said read, so the
  replay keeps a bound of its own; a log with no stamps holds nothing of a past window and is not
  waited for then.
- **`--test component` did not build across the workspace** (C-200). Oficina has a test of that
  name that needs its `driver` feature, so `cargo test --workspace --test component` refused to
  build. Since the tests are one program, comissionador has no `component` program: the guard runs
  as `--test suite -E 'test(/^component::/)'`, and a critic's copy runs it inside its probe binary
  (`#[path = "component.rs"] mod guard;` in `tests/probe.rs`).
- **A port picked free and let go is anyone's** (C-206, C-202). The conveyor's test picked its
  port free, let it go and ran with no bench on it for half a minute: under the whole suite another
  test's OPC UA server took it once, and the run with no bench met that server, `the plant answered
  BadNodeIdUnknown`, where it expected nothing (core's gate, 2026-12-10). A test binds port 0 and
  writes the project for the port it got; a port that must answer nothing is held by the test
  (`common::Closer`, a listener closing every connection), also after a server it stops.
- **A session's store is fresh** (C-205). Portal refuses a database already at the store's path,
  so a session started for a replay holds only what its start reads, and the project's start in
  the past is the stamped logs' alone: a file is read from its first line, a family backfills from
  the start, a log without stamps and every OPC UA source and channel read from the session's start.
  A backfill stores no line before the start, so the value at a moment after it may lie in a line
  it never read: a family's rows are held from the start, each column's latest value from the
  family's first row holding one (a row may hold none of a column). The executable tells the plant
  from which moment the store holds each table's rows and each column's values (a rule's table its
  logs' latest; a view not judged), and the binding refuses a window opening before it for a value
  the test reads or a table it awaits.
- **A word the language reads by its place is no reserved word** (C-201). `max` was reserved for
  `retry <step> max <n>` and is also a built-in call, so `max(a, b)` could not be written. The
  route reads `max` by its place; the reserved list is the reader's and the reference's at once,
  held equal by the grammar test.
- **A read waits for its moment to be stored** (C-202). The session's pump flushes every 50 ms,
  so a live run reads a moment only once it is 250 ms past; read sooner, the rows stamped just
  before it are not there yet, and a live run and its replay would disagree.
- **A fixture must reply to the destination the test follows** (C-202). The worked example's
  function counts outcomes for destination 4; a bench whose replies name another destination makes
  it wait out its 60 s bound, which is right and reads like a hang.
- **A column that is always empty is read back to the table's first row** (C-202, named, not
  built): the latest value passes holes, so a rule's optional group that never matches makes every
  read of it a scan of the table.
- **A step is not named after an action.** The design names a step `report`; the reader refuses
  the language's words as names, so the reference's step is `summary`. A name that is an action
  would make a step's first line read two ways.
- **A bench channel says where it listens only until a peer has come and gone** (C-205). Its wire
  state reads `listening on <address>` while it waits for its first peer and `<n> peer(s)` after,
  so every project text that needs the machine's port is written before the first run dials it.
- **A hand-written TOML scan keeps losing to TOML** (C-201, rounds 1, 3, 4 and 5): an escape, a
  quote run, a character past ASCII each hid a header key. The header is read by the `toml`
  crate's own document reader (`toml::de::DeTable`), its keys with their spans, its values left
  as text.
- **A replay's write moves no clock** (C-203, Q318). Live, a write moves the clock to the plant's
  answer, at least the read settle after a step that read the plant; a replay sends nothing and
  stays. Plant data read right after a write, before that lag has passed, is the plant before the
  write in a replay: a tight wait times out, an await takes an earlier row, a read the old value.
  Until portal keeps each write's moment, a test meant to replay reads nothing right after a
  write.
- **The run's bound is the run's clock's** (C-202, C-203). Judged on the machine's clock live, a
  read's settle put a run past its bound that its own window, replayed, never reached; on the
  run's clock in both modes a script box meets it never, its statement budget and the tester's
  stop ending a runaway loop.
- **A view's rows carry no source or sequence** (C-202). An await told the last row it took by
  its source and sequence, so over a view it retook a row of a shared stamp; a stamp's rows now
  stand in one order whatever the store's, and an await counts what it passed.
- **The store's latest breaks a tie its own way** (C-202). Two rows of a table at one stamp (two
  keys, two sources): a wait applying them in sequence disagreed with a read; a tied stamp is
  read back through `latest` before the wait judges it.
- **Rows share stamps** (C-202). A log stamped to the second, or two messages in one millisecond,
  give rows of one stamp: a wait judges a stamp once all its rows are applied, and an await at the
  stamp of the row the last one took takes the next row there, or a counting loop misses events.

