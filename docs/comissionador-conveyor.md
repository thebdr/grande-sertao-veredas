# A tester's first test: a conveyor over OPC UA, its logs beside it

A worked example a tester copies and edits: a conveyor system's controller reached over OPC UA,
the logs it writes beside it, a portal project that reads both, and a test that starts the
conveyor, waits for it to run and for a parcel at the scanner's light barrier within a time,
counts the parcels the outfeed log says reached lane S, and stops the conveyor. The plant is the
tester machine's conveyor (`docs/alforge-plan.md`, "The conveyor plant"), its tags and logs named
as its contract names them. The test language is `docs/test-schema.md`; what a run keeps is
`docs/report-schema.md`. `crates/veredas-comissionador/tests/conveyor.rs` writes the four files
below into a folder, starts the bench on the first, runs the test with the executable as a tester
would, and holds what this page says it does; it reads this page, so an edit here is an edit
there.

## The plant, on the bench

On a commissioning site the controller and its logs are there; here the bench
(`docs/bench-schema.md`) stands in for them, with the part of the conveyor's contract the test
reads. The controller, `transporte`, serves the command `cmd` (written 1 it starts every conveyor,
0 stops them), the state `state` (1 once started, 0 once stopped), the trunk's conveyors running
(`t1_running` to `t3_running`) and the scanner's light barrier `pe_scan` (1 while a parcel blocks
it). Portal reads a tag as a whole number, a number, a text or a moment, so a Boolean reads as 0 or
1. Written 1, the trunk runs within 300 ms and a parcel breaks the scanner's barrier at 800 ms for
200 ms. The scanner and the outfeed write their logs into `logs/`, a line every 200 ms each; here
they write whether or not the conveyor runs (the bench's emitters draw on an interval, below).

```toml
format = "veredas-bench"
version = 1
seed = 11
out_dir = "logs"

[[emitter]]
name = "scanner"
template = "{ts} SCAN id=A{id} origin=A"
ts_format = "%Y-%m-%d %H:%M:%S%.3f"
values = [ { name = "id", low = 1000, high = 9999 } ]
interval_ms = 200
file = "scanner.log"

[[emitter]]
name = "outfeed"
template = "{ts} OUT id=A{id} lane=S"
ts_format = "%Y-%m-%d %H:%M:%S%.3f"
values = [ { name = "id", low = 1000, high = 9999 } ]
interval_ms = 200
file = "outfeed.log"

[[opc]]
name = "transporte"
port = 4856
tags = [
  { id = "cmd", type = "int", access = "read-write" },
  { id = "state", type = "int" },
  { id = "t1_running", type = "bool" },
  { id = "t2_running", type = "bool" },
  { id = "t3_running", type = "bool" },
  { id = "pe_scan", type = "bool" },
]
reactions = [
  { on_write = "cmd", equals = "1", tag = "state", then = [ { after_ms = 100, set = "1" } ] },
  { on_write = "cmd", equals = "1", tag = "t1_running", then = [ { after_ms = 100, set = "true" } ] },
  { on_write = "cmd", equals = "1", tag = "t2_running", then = [ { after_ms = 200, set = "true" } ] },
  { on_write = "cmd", equals = "1", tag = "t3_running", then = [ { after_ms = 300, set = "true" } ] },
  { on_write = "cmd", equals = "1", tag = "pe_scan", then = [ { after_ms = 800, set = "true" }, { after_ms = 1000, set = "false" } ] },
  { on_write = "cmd", equals = "0", tag = "state", then = [ { after_ms = 100, set = "0" } ] },
  { on_write = "cmd", equals = "0", tag = "t1_running", then = [ { after_ms = 100, set = "false" } ] },
  { on_write = "cmd", equals = "0", tag = "t2_running", then = [ { after_ms = 100, set = "false" } ] },
  { on_write = "cmd", equals = "0", tag = "t3_running", then = [ { after_ms = 100, set = "false" } ] },
]
```

Saved as `bench.toml` in the folder that will hold the project, the test and its function file,
the bench is started first, in a terminal of its own, and left running there (it stops when that
terminal's input closes, so not in the background of a script; `docs/bench-schema.md`):

```sh
veredas-maquinar bench.toml
```

It writes its logs under `logs/` beside its own file, where the project below reads them, beside
its own; port 4856 must be free (a part that cannot start ends the bench). Start the bench first:
with no bench, the first run is refused at once all the same, its writes listed for confirmation
(that is decided before anything starts), and the confirmed run waits 30 s for the controller, then
is aborted at `start`, its write refused as not connected to the server, and kept under
`runs/cnv-001/0001/`, so the run with the bench takes the next number. If another server answers on
that port, the confirmed run reaches it: its first write is sent there and refused, and the run is
aborted at `start` with that server's own answer (`the plant answered BadNodeIdUnknown` when it holds
no `cmd`), and kept the same way; the run sends a write once and never waits a server out, so stop
what holds the port, start the bench and run again. On the tester machine the conveyor already
runs on that port, with a project of its own beside it: there the tester uses that project and
leaves this stand-in aside.

## The portal project

What the tester's portal reads: the controller's tags into a table `transporte` (`cmd` the one it
may write), the scanner's log into `scans` and the outfeed's into `outs`, a row for every line. The
write switch is off: the test's writes wait for the tester to confirm them (below).

```toml
format = "veredas-project"
version = 1
name = "conveyor"

[session]
writes_armed = false

[[opc]]
source_id = "transporte"
endpoint_url = "opc.tcp://127.0.0.1:4856/"
poll_ms = 50
rules = [ { name = "transporte", tags = [
  { node_id = "ns=2;s=cmd", series = "cmd", type = "int", writable = true },
  { node_id = "ns=2;s=state", series = "state", type = "int" },
  { node_id = "ns=2;s=t1_running", series = "t1_running", type = "int" },
  { node_id = "ns=2;s=t2_running", series = "t2_running", type = "int" },
  { node_id = "ns=2;s=t3_running", series = "t3_running", type = "int" },
  { node_id = "ns=2;s=pe_scan", series = "pe_scan", type = "int" },
] } ]

[[log]]
id = "scanner"
file = "logs/scanner.log"
timestamp = { pattern = "^(?P<ts>\\S+ \\S+)", formats = ["%Y-%m-%d %H:%M:%S%.3f"] }

[[log]]
id = "outfeed"
file = "logs/outfeed.log"
timestamp = { pattern = "^(?P<ts>\\S+ \\S+)", formats = ["%Y-%m-%d %H:%M:%S%.3f"] }

[[rule]]
name = "scans"
pattern = "SCAN id=(?P<id>\\S+) origin=(?P<origin>\\S+)"
scope = "scanner"

[[rule]]
name = "outs"
pattern = "OUT id=(?P<id>\\S+) lane=(?P<lane>\\S+)"
scope = "outfeed"
```

## The test

`conveyor.test`, beside a folder `functions` holding the function file:

```test
format = "veredas-test"
version = 1

# CNV-001 · The conveyor starts, a parcel reaches the scanner, parcels reach lane S
test "The conveyor starts, a parcel reaches the scanner, parcels reach lane S" {
  id      CNV-001
  area    conveyor
  portal  conveyor
  modes   live, replay
  timeout 3min
  use     functions/conveyor.fn
  let     parcels = 20

  step start      write transporte.cmd := 1
  step running    wait transporte.state == 1 and transporte.t1_running == 1 and transporte.t2_running == 1 and transporte.t3_running == 1 timeout 5s
                  on timeout -> halt
  step scanned    wait transporte.pe_scan == 1 timeout 10s
                  on timeout -> halt
  step out        call CountOut(lane: "S", parcels: parcels) -> counted
                  on timeout -> halt
  step enough     check counted == parcels
                  on fail -> halt
  step off        write transporte.cmd := 0
  step stopped    wait transporte.state == 0 timeout 5s
                  on timeout -> halt
  step summary    report counted, transporte.state
                  stop pass
  step halt       write transporte.cmd := 0
                  report "the conveyor stopped before {parcels} parcels reached lane S"
                  stop fail
}
```

The function file, `functions/conveyor.fn`:

```function
format = "veredas-functions"
version = 1

# Counts the parcels the outfeed log says reached a lane, up to a number, all within two minutes.
function CountOut(lane: text, parcels: int) -> (counted: int) {
  reads   outs
  timeout 2min

  counted = 0
  for n in 1 .. parcels {
    o = await outs where o.lane == lane
    counted += 1
  }
}
```

## Running it

The tester runs it against the project with the executable, `veredas-portal` of the same release
beside it (a release ships them together):

```sh
veredas-comissionador run conveyor.test --project project.toml
```

The switch is off and the test writes, so the run is refused before anything is sent, its three
gated writes (the command, written at `start`, `off` and `halt`) listed with their fingerprint
(`docs/questions.md` Q314, Q320). The tester reads them, then confirms them by the fingerprint:

```sh
veredas-comissionador run conveyor.test --project project.toml --arm <fingerprint>
```

The run joins the project's portal instance on the host as the member `comissionador`: the one
running for this project (Oficina's Session pane, say, started it), or one it starts from
`veredas-portal` when none runs. Its first line says which: ``portal instance <process> (started
by this run), joined as `comissionador` ``, or `(running)` for one it found. Through it the run holds
the switch for itself, prints every step as it ends, and passes at `summary` with 20 parcels
counted; it releases its hold at its end, leaves the instance (which stops a few seconds later when
the run was its last member), and keeps the run under `runs/cnv-001/0001/`, its acceptance report
with the evidence of `transporte` and `outs` over the run's window. Anyone else joined to the
instance sees the run among its members and its hold on the switch while it runs.

A replay starts a portal session of its own from the project, and this project reads no history at
its start (it has no `[session] start`), so that session's store holds the controller's tags and
the logs' lines from its own start alone: the live run's window, replayed afterwards with the
executable (`veredas-comissionador replay conveyor.test --project project.toml --from <from> --to
<to>`, the moments the `from` and `to` of `[run]` in the run's `report.toml`), is refused, a tag of `transporte` and the table `outs` each named as held from the
replay's session's start (`docs/questions.md` Q313). A replay of a live run's window needs the
store that ran it, the instance's, which a replay does not read yet; for the logs alone, a project
whose start reads them back (`[session] start = { last_hours = 1 }`) holds their lines.

## What comes next

The conveyor's plan (`docs/alforge-plan.md`) has the first test feed line A (`feed_a`) and send the
divert to lane S (`divert_s`) before it counts. Both are Boolean tags the test writes, and portal
writes a tag as a whole number, a number or a text today, which a Boolean tag refuses; the test
gains those two writes once portal writes a Boolean. The bench's emitters write a line on an
interval, whether a parcel passed or not; once the bench feeds parcels and a sensor writes the
log's line for each, the count is of the parcels the test sent to S, and the page's bench block
becomes the conveyor's own part.
