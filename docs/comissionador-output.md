# Comissionador's output for a program

What `veredas-comissionador` prints for a program: a screen (Oficina's) or a pipeline drives the
executable and reads its standard output. A person's output is as `docs/comissionador-plan.md`
says ("The executable for a program"); a program asks for its own with `--json`, given once. Each
JSON text is one line, its first object naming its `format` and its `version`, so a program refuses
a version it does not know; a later version adds what it must and says so here. The exit codes are the
person's (the executable's header, `crates/veredas-comissionador/src/main.rs`): 0, 1, 2, 3, 4,
5. The keys of an object come in no order of meaning. A wrong command line prints the usage on
standard error and nothing on standard output, exit 2, `--json` or not: it is the program's own
mistake.

`crates/veredas-comissionador/tests/suite/writes.rs` reads this page's JSON blocks and holds the
executable's output to them: the same keys, each of the same kind of value (a text, a number, a
truth, a list, an object, or `null` where the block shows `null` or says a key may be), and the
same `format`, `version` and `kind`; an example made of the test's own inputs is held whole.

## The gated writes: `veredas-gated-writes` version 1

`veredas-comissionador writes <test> --project <project.toml> --json` prints one object, nothing
run: no portal session is started and no instance joined; the test and the project are read as a
run reads them (C-208).

```json
{"format": "veredas-gated-writes", "version": 1, "test": "T", "session": "the press hall", "writes": ["write plc_main.run := 1", "send sorter.command(code: 0)"], "replies": ["sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")"], "fingerprint": "5f0c3a1e9b7d24c6a8e1f03b6d92c4a7", "project_arms": false}
```

- `test`: the test's `id` as the file writes it.
- `session`: the project's session name, its `name`.
- `writes`: the test's gated writes in the order of its steps, each as the test writes it, its blanks
  and line ends one space: `write <table>.<column> := <value>`, `send <channel>.<message>(<field>:
  <value>, ...)`; an empty list when it writes nothing.
- `replies`: the session's own automatic sends, which the armed switch lets reach the plant as
  well (`docs/questions.md` Q321), one per reply rule of the project's channels, `<channel>: on
  <message> reply <message>(<field>: from <field>, <field>: "<value>", ...)`; an empty list when
  the project has none.
- `fingerprint`: 32 lowercase hexadecimal digits confirming exactly this list and the texts it
  depends on (the test's text and its function files), what a run is given with `--arm`; `null`
  when the test writes nothing (a run asks for no confirmation).
- `project_arms`: whether the project arms portal's write switch itself (`[session] writes_armed =
  true`); then a live run asks for no confirmation either (C-205, C-207: through an instance the
  instance's own project must arm it too).

Exit 0. A test file with problems prints its problems instead, each with its place, exit 1:

```json
{"format": "veredas-gated-writes", "version": 1, "problems": [{"file": "t.test", "line": 6, "column": 15, "message": "`maybe` where `pass` or `fail` was expected"}]}
```

A project that does not load is refused, its kind `project` and the reader's words, exit 4:

```json
{"format": "veredas-gated-writes", "version": 1, "refused": {"kind": "project", "reasons": ["project.toml: version 9 of `veredas-project` is not known here (this reader knows 1)"]}}
```

## A run's events: `veredas-run-events` version 1

`veredas-comissionador run ... --json` and `replay ... --json` print the run as it goes, one object
a line on standard output and nothing on standard error (C-209). The first line names the format:

```json
{"format": "veredas-run-events", "version": 1, "event": "run", "file": "w.test", "project": "project.toml", "mode": "live"}
```

`file` and `project` as the command line names them, `mode` `live` or `replay`. Every later line is
one event, named by its `event`; a program skips an event it does not know. A live run through the
project's shared instance (C-207) says first which it joined:

```json
{"event": "instance", "process": 4242, "started_here": true, "edited": false, "armed_by_project": false, "held_by": []}
```

`process` the instance's, `started_here` whether this run started it, `edited` whether it runs other files
than the run read (the project as it was before an edit, or edited since: joined with
`--join-edited`, by a run that holds no switch; an instance that runs the files the run read is
`false`, saved since or not), `armed_by_project` whether the
project it runs arms its switch, `held_by` the members holding the switch as the run joined. Then the
library's events (C-202), as the run makes them; moments are the store's axis, `YYYY-MM-DD
HH:MM:SS.mmm`:

```json
{"event": "step_started", "step": "w", "attempt": 1, "at": "2026-12-09 19:20:01.120"}
```

```json
{"event": "write", "step": "w", "attempt": 1, "text": "plc_main.run := 1", "sent": true, "answer": "Good", "ok": true}
```

```json
{"event": "step_ended", "step": "w", "attempt": 1, "outcome": "pass", "detail": "plc_main.run := 1: Good", "from": "2026-12-09 19:20:01.120", "to": "2026-12-09 19:20:01.134"}
```

```json
{"event": "criterion", "step": "c", "attempt": 1, "text": "plc_main.level < 5", "measured": ["plc_main.level = 0.9"], "result": "pass"}
```

```json
{"event": "reported", "step": "r", "attempt": 1, "text": "plc_main.level = 0.9", "note": false}
```

```json
{"event": "ended", "verdict": "passed", "decided_at": "r", "reason": "the run passed its last step"}
```

```json
{"event": "kept", "folder": "runs/t/0001"}
```

- `step_started`: a step's attempt (from 1) begun, at its moment.
- `write`: a gated write or send as made: its text as the test writes it, whether it went to the
  plant (`sent`: a replay sends nothing; a write refused before it left is not sent; one whose
  answer never came is), the plant's answer or the refusal in their words, and whether it was done.
- `step_ended`: its outcome (`pass`, `fail`, `error`, `timeout`; `null` when the run stopped inside
  it: the tester's stop, a replay's window ending, the run's bound, a store that stopped answering),
  its detail in words, its two moments.
- `criterion`: a check or a branch's decision: its label or its text, the values it read (`name =
  value`, or `name: why` for one that could not be read), and its result: `pass` or `fail`, `error`
  when what it judges could not be evaluated, the arm a branch took, or `no arm` when none of a
  branch's arms held (`docs/report-schema.md`, a criterion).
- `reported`: what a `report` recorded: a value (`name = value`), what could not be evaluated and why
  (`name: why`), or a note, `note` telling the note apart.
- `ended`: the verdict, `passed`, `failed` or `aborted`, the step that decided it (`null` when none
  did) and why; then `kept` with the run's folder (`docs/report-schema.md`), or `not_kept` with why,
  the run ran (exit 5):

```json
{"event": "not_kept", "reason": "runs/t/0001: Permission denied (os error 13)"}
```

A run refused prints `refused` as its last line, exit 4, nothing run and nothing kept, each reason
with its kind; one asking for the person's confirmation carries the writes, the replies and the
fingerprint as `writes` lists them (`veredas-gated-writes`):

```json
{"event": "refused", "reasons": [{"kind": "confirmation", "text": "the test writes, and portal's write switch is off: its 1 gated write and the session's 1 reply, confirmed as `5f0c3a1e9b7d24c6a8e1f03b6d92c4a7`, arm it for the run"}], "writes": ["write plc_main.run := 1"], "replies": ["sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")"], "fingerprint": "5f0c3a1e9b7d24c6a8e1f03b6d92c4a7"}
```

The kinds, each named where its refusal is made (`docs/comissionador-plan.md`, "The executable for a
program"):

| kind | what is refused |
|---|---|
| `project` | the project does not load; its store keeps only a window; a replay over a project arming itself (Q323); its files changed while a live run read them (run again) |
| `instance` | portal's executable not beside this one; an instance of another release, one that cannot start, none answering; its session not answering |
| `edited` | the instance runs other files than the run read, and `--join-edited` was not given: portal's refusal of an edited project, before any join, or, the files changed between the run's reading and portal's own, the run's once joined, unless it would hold the switch (`edited_hold`). Joined with the flag by a run that holds no switch; a confirmed run of a test that writes over a project file arming the switch is then refused `edited_hold` when the instance's project does not arm it |
| `edited_hold` | the run would hold portal's write switch (a confirmed test that writes, the switch not armed by both the project file and the project the instance runs) over an instance running other files than the run read: the replies the held switch lets through are the instance's, not the ones confirmed; refused before any hold, with `--join-edited` or without, but where the project file arms the switch and portal refuses the edited instance first without the flag (`edited`); restart the instance on the saved files, or run without a hold |
| `session` | the session of the run's own did not start (its store refused) |
| `history` | a log's history not in the store at the bound |
| `store` | the store could not be read (the catalog, a replay's tables) |
| `record` | the run cannot be kept: its folder cannot be made |
| `session_name` | the test is written for another portal session |
| `mode` | the test does not run in this mode |
| `window` | a replay's window: ending before it starts, past the store's present, or opening before the store holds what the test reads |
| `binding` | a table, a column, a writable tag or a channel's message the session does not have |
| `confirmation` | the test writes, and the switch is off: its gated writes not confirmed (`--arm`) |
| `constant` | a constant of the test that does not evaluate |

A test file with problems prints them instead of running, exit 1:

```json
{"event": "problems", "problems": [{"file": "t.test", "line": 6, "column": 15, "message": "`maybe` where `pass` or `fail` was expected"}]}
```

A run ended by the tester or by a signal prints what it made so far; a program reads the exit code.
`crates/veredas-comissionador/tests/suite/events.rs` holds this section: each event the executable prints
against its block here, by its keys and the kinds of their values.

## A record noted or signed: `veredas-record-change` version 1

`veredas-comissionador note <folder> <text> --json` sets the tester's note on a kept run (a text
that begins with `--` follows `--`: `note <folder> --json -- "--text"`), and
`veredas-comissionador sign <folder> --role <role> --name <name> --json` signs its report
(`record::note`, `record::sign`, C-204's rules; C-210): each prints the report as it then stands,
one object:

```json
{"format": "veredas-record-change", "version": 1, "folder": "runs/t/0001", "note": "Destination 4 held full throughout.", "signatures": [{"role": "tester", "name": "Ana Lima", "at": "2026-12-09 19:40:12.004"}], "awaiting": ["witness"], "standing": "awaiting witness"}
```

- `folder`: the run's folder as the command line names it.
- `note`: the tester's note, `""` when none.
- `signatures`: every signature in the order made: its role (`tester` or `witness`), the name as
  typed, the moment on the plant's clock.
- `awaiting`: the roles the test names to sign that have not signed yet, in the test's order.
- `standing`: `awaiting <roles>` while a role the test names has not signed (the roles in the test's
  order, separated by `, `), `signed` once every one has, or once anyone has when the test names
  none, and `unsigned` before (`docs/report-schema.md`, a report's roles).

Exit 0. A change the report refuses prints `refused` with its kind, exit 4, the folder as it was
(no file made in it, the change judged before anything is written); one the drive refuses while
writing (full, or a pipe, a folder or a link where the report is staged) is refused `record`, the
report as it was and its `report.lock` left, nothing else. One failure is told otherwise: the wait for
the disk to hold the folder's names comes after the report is moved into place, so when it fails the
change is made though refused `record`, the reason naming the run's folder itself rather than a file
in it; a program that meets it reads the report again:

```json
{"format": "veredas-record-change", "version": 1, "refused": {"kind": "signed", "reasons": ["runs/t/0001: the report is signed, so it is frozen: a correction is a new run"]}}
```

| kind | what is refused |
|---|---|
| `signed` | the report is signed (frozen to notes and further signatures), or the role has signed already |
| `signature` | a role that is not `tester` or `witness`, or not one the test names; a name with no letter or digit |
| `record` | the folder holds no report that can be read, cannot be opened, or holds a lock that is no file of its own |

For a person, `noted: <folder>` or `signed: <folder>` and the standing on the next line, a refusal
on standard error. `crates/veredas-comissionador/tests/suite/record_commands.rs` holds this section.
