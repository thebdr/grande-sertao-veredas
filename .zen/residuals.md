# Residuals

What a clause's refute rounds left unanswered when the stopping rule verified it
(`docs/veredas-plan.md`, decisions log, 2026-12-09): after two consecutive rounds that find only
gaps in the tests, the code under test being right, the clause is verified and what the last round
found is listed here, to be managed later. One section per clause; an item goes when a test
answers it or it is ruled out.

## C-005, law L5 (the dependency map): verified 2026-12-09 after fourteen rounds

Rounds 12, 13 and 14 found gaps in the tests only. Left from round 14 (its account is the last
section of `.zen/evidence/C-005.md`; the critic's mutants and layouts are named there):

- **A stray folder whose path is a prefix of a listed member's** (`crate` beside
  `crates/veredas-…`). A law that told a listed folder by `listed.starts_with(folder)` would drop
  the stray crate from the unlisted ones and hide what the bench reaches through it. No case
  holds it; the cases for a longer folder, another case and a folder beneath a member exist.
- **An unlisted crate whose name is a shorter prefix of a member's** (`mete` beside the tool
  `meter`). A law that took it for the member would name an edge the description does not. No
  case holds it; the cases for a longer name and for other capitals exist.
- **A listed member written `./crates/x` or `crates/x/`.** With `normalize` broken, L5 misses
  that member's edges; L1 goes red on the same tree, so the repository's gate still fails. No L5
  case writes a member's path that way.

## C-290, a release's manifest: verified 2026-12-09 after forty-two rounds

Rounds 41 and 42 found gaps in the tests only, the code right; round 42's finding (the left-out
lists held equal one way only) was answered by a test (ab5c404c). Left from round 42, named by
its critic and not counted (its account is the last round's section of `.zen/evidence/C-290.md`):

- **A manifest listing a component its commit leaves out still charges `check_together`.** Such a
  manifest is refused by `check` anyway; `check_together` adds a pin difference for it against
  another release. Wording only, no verdict changes; skipping the names `left_out_at` returns
  there would answer it.
- **A misspelled key (`left_out` with an underscore) in the root manifest reads as no list.**
  Nothing is then left out, erring toward listing more; no case holds a refusal of an unknown key
  in `[workspace.metadata.veredas]`.
- **`left-out = [1]`** (a number in the list): refused today as "not a list of components'
  names"; a `filter_map` mutant accepting it would pass every test. No case holds it.

## C-291, portal beside the executables that join its instance: holds after two rounds, 2026-12-09

Rounds one and two of the new part found gaps in the tests alone, the code right, each answered by
a case (`.zen/evidence/C-291.md`, the rounds under "Portal beside the executables that join its
instance"). Left, named by its critic and not counted:

- **r2m26, the after-packing check skipped when the release holds portal**, survives as an
  equivalent: the check before anything runs makes portal ship `veredas-portal`, and assembly
  copies every shipped executable as a file or fails, so no case can tell the two apart.
- **A joiner is one that can call `shared::open`**, read from what cargo compiles, not from what
  the executable calls, and where it looks for portal is its own clause's (C-254, C-255, C-207): a
  stated limit of the clause, no case for it.
- **C-291 stays pending verification**: its machine record (`--features corte`) waits for the
  architect's order (9fd67f50, 33ce166b); its run record is the clause's tests without it.

## C-290, the lock repairs and the fences of rounds 43 to 50: verified again 2026-12-09

Rounds 49 and 50 found gaps in the tests alone, the code right (`.zen/evidence/C-290.md`, rounds 43
to 50). Left, named by its critic and not counted:

- **m16, the model's climb stopping at any folder named `package`**, survives: such a layout reaches
  the fence's guard, which gives the same reason, or is refused by cargo's error; no verdict changes.
- **The refusal of a workspace root cargo names outside the tree and the fence's stderr reason** are
  guards behind the manifests' model, unreached while the model follows cargo's search (m11b
  equivalent).
- **An unreadable `.cargo/config` beside a readable `config.toml`** is refused, where cargo falls
  back to `config.toml`: a broken environment, outside the promise, erring toward refusal.
- **The rest of a configuration** (a `links` table, `[resolver]`, `[env]`, `[net]`, a registry other
  than crates.io) is the environment's, as the statement's Limits say.

## C-295, the list's pinned call, fence and walk: holds after rounds 5 and 6, 2026-12-09

The rounds on the list's reading (`.zen/evidence/C-295.md`, its first to sixth rounds on the pinned
call) ended with two holding. C-295 itself stays pending for its round 13's deferred answer (Qt's
and KDDockWidgets' compiled-in third parties, the release's dependencies). Named and not counted:

- **Exit order outside a repository:** `alforge components HEAD --release not-semver` run outside
  any repository exits 2 ("not inside a git repository"), where a flag in the commit's place exits
  1 before the repository is looked for; the SemVer check comes after it. The statement's scope is
  a folder of the repository.
- **Purls of versions with build metadata** (`toml 1.2.0+spec-1.1.0`) carry the `+` as it is; some
  purl tooling writes `%2B`. The statement says `pkg:cargo/<name>@<version>` literally, and common
  parsers read `+` as `+`.
- **A vendored crate the root patches in from a folder it does not exclude**, with no workspace of
  its own, is refused (cargo reads it as a patch, yet cannot read it alone), as C-290 refuses such a
  package for a component that uses it: declared in the statement.

## C-073, core's layers by feature: verified 2026-12-09 after twenty-seven rounds, its amendment by C-075 after round 28, the repair of its test's time by the stopping rule after rounds 29 and 30 (2026-12-10)

Rounds 25 and 26 found gaps in the tests only, both answered, and round 27 held: no finding is left
from them (`.zen/evidence/C-073.md`, its last section). Left unattacked:

- **The OPC UA server's form** (`opc-server` without the demo plant, controlador's), added to the
  clause and to `features.rs` with C-074 (fc6646d2, 2026-11-27), after round 27. The test holds the
  feature, its direct dependencies, its gate and its layer; no critic has tried those lines.

Round 28 (2026-12-09) attacked C-075's amendment and held. Left from it:

- **Developer docs that left out C-075's modules**: put right, the two doc comments in `features.rs`
  with round 30's answer and the crate doc's Features paragraph and the `[features]` comment with
  core's next change of code, Q52's mark (2026-12-10).
- **The probe never writes or reads back a description** and gives every field no default; today no
  form can differ there (no gate, serde's and toml's features alike in every form), but a lock that
  turned on `toml/preserve_order` in a plant-facing form would go unseen. Within the clause's limit
  to what the probe's calls write.

Rounds 29 and 30 (2026-12-10) attacked the repair of the test's time: each view of rustdoc
starting from a cleared doc folder. Both found faults of the test alone, the code right, each
answered: round 29 a gap, round 30 a false red after a toolchain update. So they ended by the
stopping rule. Left from them:

- **Windows.** The check on a bare doc folder was argued there and not run: the crates' names
  collide in no case-folding, and none is a reserved device name.
- **A real toolchain change.** An edited fingerprint stood for one, version string 1.100.0 to
  1.99.0. A `rustup update` that moves rustdoc's output itself (another layout of the search index,
  of `trait.impl`) is met when it comes, by the test's own checks.
- **The other tests of `features.rs`** were not attacked in rounds 29 and 30. Only the compiler
  test changed.
- **maquinar's walk of the whole build folder.** It met this test's removals. The critic judged it
  no finding: cargo leaves `CARGO_TARGET_TMPDIR` to the tests. It is the orchestrator's, being
  repaired in maquinar.

## C-076, a channel's wire tap: verified 2026-12-10 by the stopping rule

Rounds 1 and 2 found gaps in the test only, the code right, each answered. Left from them:

- **"Copies nothing" is held by its effect only.** An untapped channel holds no queue, drops
  nothing and gives nothing. A variant that built each record and threw it away would pass every
  test; only an allocation count in the test executable could see it.
- **A test that measures time.** `a_busy_link_and_a_dropped_peer_go_alike_with_the_tap_and_without`
  compares a busy link's probing (the owner writing every 60 ms against a 300 ms idle window).
  Its margin, about 240 ms of stall, held under four copies of the file at once. Its name went
  to the orchestrator for a test group.
- **Windows** is untested, and so is a kernel whose buffers differ from this machine's. The tests
  that need frames left queued (the stop, the bound's accounting) send 3000 or 2000 frames of
  4000 bytes, about three times what this kernel takes for a deaf peer, and assert that some are
  left.

## C-049, the host: verified 2026-12-13 by the stopping rule (rounds 25 and 26, the joined host)

Rounds 25 and 26 found gaps in the tests only, the code right, each answered by a test (a07d8f60
and the round-26 commit). Left, not a defect (round 25): a HEAD on a passed route is the host's 405,
`PASSED` listing GET alone where portal's router answers HEAD on a `get` route; the clause's "by
method and path, another method a 405" says so, and the 405 test asks no HEAD. Round 23's residual
(a `.fallback(` on portal's router) is moot since the join. The rounds' account is the last
sections of `.zen/evidence/C-049.md`.

## C-052, the dashboards: verified 2026-12-09 by the stopping rule

Rounds 25 and 26 found gaps in the tests only, the code right; both were answered by tests
(21d29bcd, a208d289) before the rule. Nothing left.

## C-054, writes gated: verified 2026-12-09 by the stopping rule

Rounds 25 and 26 found gaps in the tests only, the code right; both were answered by tests
(255bf55e, 86c40450) before the rule. Nothing left.

## C-202, the engine, live: verified 2026-12-09 after ten rounds

Rounds 9 and 10 found gaps in the tests only, the engine right (`src/run.rs`, `plant.rs`, `eval.rs`
as round 8 left them). Left from round 10 (its account is the last section of
`.zen/evidence/C-202.md`):

- **A store fault in a wait's re-read of a shared stamp.** A wait reads the store at its start, in
  its window, and again at a stamp where a table has two rows (`run.rs`, the re-read of `latest` at
  the row's stamp). The store test fails every value reading or every window, and `plc_main` never
  has two rows at one stamp, so a re-read that took a fault for no value (a timeout, passing by `on
  timeout`) or for a routable fault (passing by `on error`) would pass every test. The critic's
  layout: the rules' project, two `a` rows at one stamp (`log_together`), `wait a.x == 9 timeout
  9s` with `on error, timeout -> stop pass`, a plant answering its first `latest_until` and failing
  the second: aborted on the store today, live and replayed.
- **The disarm when a run ends by panicking.** The switch is disarmed by a guard on the run's end
  whichever way it ends; every way out the tests try returns through the run's main loop, so a
  disarm moved after it would pass every test and leave portal's switch armed after an embedder's
  listener panicked. The critic's layout: a confirmed `write plc_main.run := 1`, a listener
  panicking at the Write event, caught with `catch_unwind`: the switch is off afterwards today.

- **The step bound's boundary and its count of every step** (from C-201's refute round 21). The
  engine aborts a run after 100 000 steps taken, whatever its routes; `live.rs` holds the bound by one
  endless route back and its message alone. A bound one short (aborting at 99 999) gives the same
  message, and an engine counting only steps a route back reaches would let a straight test of
  100 001 steps pass: no test notices either. The critic's cases: a route back passing at exactly
  100 000 steps and aborted one past it, and a straight test of 100 001 steps aborted. Trivial with
  it: the reason says "without an end" for a run whose end lies ahead.

## C-203, replay: verified 2026-12-09 after ten rounds

Rounds 9 and 10 found gaps in the tests only, the engine right. Left from round 10 (its account is
the last section of `.zen/evidence/C-203.md`):

- **The settle wait before a window ending at the present.** The test replays such a window over a
  line stamped 60 ms before its end and passes at that stamp; without the wait (the critic's
  emulation: a plant whose `now_ms` runs 300 ms ahead) the same assertion held in 3 runs of 12,
  so a green run does not show the wait is there. A wrapping plant recording the store's present at
  its first reading, at least the window's end and the settle, would hold it.

## C-300, a gate in two passes: verified 2026-12-09 after six rounds, again 2026-12-12 after sixteen

Round 1 found the script wrong (a caller's filter behind another short flag), rounds 2 and 3 the
script and the runner's file right and gaps in the test only. Both gaps were closed and the
clause gained the names of the runner's file; round 4 found that new reader wrong in two places,
round 5 nothing; the script then learnt to spare the lock for a selection with no grouped test,
and round 6 found nothing (`.zen/evidence/C-300.md` has each round's account; the mutants are in
the critic's replay folder). The clause then gained the test files (2026-12-10) and went back to
pending: rounds 7 to 10 and 12 to 14 each found that new reader wrong, 11 its code right, and
rounds 15 and 16 found the code right with gaps in the test alone, the last of them on the whole
clause (the script's listing, the order of the runner file's overrides, the names). What is left:

- Closed on 2026-12-09 (`the_script_is_its_header_comment_and_this_body_and_nothing_else`): the
  script's list of what it takes was read arm by arm. Its whole body below the header comment is
  now held against a copy in the test, as round 3's critic proposed.
- Closed on 2026-12-09 (`tools/leis/tests/gate_names.rs`): a name an override gives that the tree
  no longer holds. Left of it, stated in the clause's full text: the names are read from the
  sources and not from a build (a macro's test, a `cfg`), nothing is looked for under a `not`, and
  a short name is held as long as any test contains it.
- **The stand-in `cargo` is silent on stderr when it lists**, where the real one prints cargo's
  "Finished" line. A script that captured the listing's stderr would then take the lock on every
  run; only the script's body held whole is red for it. For the next touch of `gate.rs`: the
  stand-in prints that line.
- **The test files (2026-12-10, its stance changed 2026-12-12).** Rounds 7, 8 and 9 each found
  the reader wrong against rustc's or cargo's rules for placing a file, further each time from
  the form the suite uses; since round 9 the check follows the suite's forms and says by name
  what it does not place. Rounds 10, 12, 13 and 14 found one more form each (a `cfg_attr` path,
  a string holding a quote, a raw spelling of an attribute's name, of a module's); every one is
  planted. Known limits, stated in the clause: a file brought in by
  `include!` alone is named as left out, a module behind a `cfg` counts as held, a module a macro
  builds itself is neither followed nor said, a folder of inputs is excepted by a list in the
  test, and the manifest's rules for targets are followed as far as the clause states. If a
  round finds another of cargo's rules misread, the answer to weigh is to ask cargo for a
  member's targets (`cargo metadata`) in place of reading the manifest.
- **A binary's name that begins another's** (round 16, a gap in the test, the code right): no
  planted filter names a binary that is a strict beginning of a real one (`binary(wir)` beside
  `wire`), so a comparison by beginning in place of the whole name would pass the tests. For the
  next touch of `gate_names.rs`.
- **A module's filter in the one-program form holds by containment**, as the runner reads it:
  `binary(suite) & test(host::)` also takes a test of a module whose name ends the same way
  (`ghost::`), into the lock and, under the `no-browser` profile's `not`, out of a member's run.
  No module of today's tree does. The runner's exact form is a pattern (`test(/^host::/)`), which
  this check does not read (a plain name alone); to weigh if a crate ever names two modules so.
- **That the list of timed tests is complete** is held by no test, as before the gate: a member
  names its timed tests in its plan and they are given the group.
- **A grouped test beside another session's builds and unlocked pass** has the lock and not the
  machine: seen red twice on 2026-12-10 (the bench's ramps test at 12b1dccf; two more of the
  bench's at df836638), each green three times alone (`.zen/evidence/C-300.md`, "The trial"). The
  lock was never said to keep ungrouped work off the machine. Weighed and not done: a retry, and
  a shared lock for ungrouped work; the reasons are in the evidence. A whole-suite run red by
  timed tests alone that pass alone is read as the load's; a release cut's suite run is made
  with the members' builds paused.

## C-053, tables and series over portal's REST: verified 2026-12-09 by the stopping rule

Rounds 25 and 26 found gaps in the tests only, the code right; round 25's were answered by tests
(50eb9cdd). Left from round 26 (its account is the last round's section of `.zen/evidence/C-053.md`;
the critic's mutants and their exact edits are named there):

- **A read made by a way the source's reading takes for another.** `read_ways()` refuses an unknown
  way by name only on a line naming `onclick`, `addEventListener`, `setTimeout` or `setInterval`;
  any other (an `on<event>` property, `requestAnimationFrame`, a microtask, an observer, a promise's
  callback) is read as a call inside the method above it, dropped without a word in a constructor,
  and `main.ts` is read for one `void <view>.<m>()` anywhere. A page asked on a key, its refusal
  drawn with no words (M1), stayed green. The suggested hold: any `this.<method>(` inside a closure
  but the three buttons' refused by name, and every view call of `main.ts` on `route()`'s own lines.
- **A read refused before the page holds a status.** Every refusal kind is driven with the session's
  now held; the page with no status drives none. A window refused after the clock came left on its
  wait (M3) and a page asked with no status left unsaid when refused (M4) stayed green. The suggested
  hold: the refusal kinds over the page with no status too (a page picked, a series picked while
  waiting and then given the clock).
- **A refusal whose body is no JSON.** The kinds driven are a 404 or a 500 with a JSON body, a 200
  with none and a redirect; a refusal of another status with no JSON body (a 400 in plain text, as the
  routes' query extractors answer, the window past the 64-bit range among them) is never driven. Such
  an answer taken for data (M2) stayed green. The suggested hold: a kind "a refusal with no JSON",
  expected as `Error: 400 Bad Request`, or the extractors' rejection read among the statuses.
- **Two limits the clause could state:** the read ways are read from the source's literal text (a
  read under another name, an alias or a bound method, is seen by no reading of text), as it states
  for the `draw` calls; and the window past the 64-bit range is said as its refusal by the code, but
  no test drives that answer.

## C-201, the test and function files: verified again 2026-12-09 at round 22, after the guarded read

Round 22 held on the guarded read (ab7f9e83). Left, trivial or out of this machine's reach:

- **A very large file costs its size, linearly** (round 13's ruling): `load_test` of a 256 MiB file
  takes about a minute of the debug build's CPU, 7× its 32 MiB time; a 2 GiB sparse file held the
  debug executable past 60 s at 2.1 GB of memory.
- **A socket is refused as "not a file (a folder, a pipe or a device)"**, the words not naming a
  socket.
- **Windows, not probed:** the pipe tests are `#[cfg(unix)]`; there `read_file` has no open without
  waiting, and a path such as `\\.\pipe\x` is judged by Rust's `is_file` alone. Whether it is
  refused without waiting needs the Windows guest.

## C-209, a run's events for a program: verified 2026-12-09 at its tenth round, held again at its thirteenth

Round 10 held. Rounds 4 to 9 found the limits' words false or not whole (portal's reads of a file
that is a pipe), each answered in the clause in full; the limits now state a rule by the process
that reads. Left, the tests alone (the code right on each, probed or read):

- **Kinds no test reaches**, named in the clause's limits: the engine's `store`, the executable's
  `store`, `instance` for an instance's session that stops answering, `history` through an instance,
  `session` from a plant that cannot be made in process.
- **The pipe holds** (portal's, asked of portal through the orchestrator): a project, a channel's,
  a secrets, a table's SQL or a log file that is a pipe, and the instance's rendezvous or log. Only
  `kept` told before the session's end is tested (`a_kept_run_says_where_before_its_session_ends`).
- **The bounds through the instance** (30 s, a look's 5 s, 10 s, 60 s) and the live outcomes of a
  missing answer (`step_ended` with no outcome, `aborted` and `not_kept`, exit 5; `not_kept` after a
  passed run), probed, not tested.
- **The early refusals over a pipe** (the test's `portal` or modes, a window that ends before it
  opens, a project that arms the switch, a key missing or malformed): each refusal tested, none run
  over a pipe to show it still exits.
- **C-204's words, trivial:** `not_kept`'s reason reads "the evidence of ``" when the store's
  catalog does not answer as a run is kept (`record::keep` gives its error no table there); the
  reason still says why.

Rounds 11 to 13 (2026-12-10), over the kind `edited_hold` (C-207's repair of the hold over an edited
instance): round 11 found the reverse window a fault of the code (answered under C-207), round 12 one
sentence of the reference; round 13 held. Left, the tests alone (the code right, probed):

- **The reverse window for a program:** C-207's pipe test asserts the person's line there (the
  instance joined, `(running)`); no test asserts the `instance` line's `"edited": false` for a
  program.
- **The two-read window**, both directions (the run's own read and its digest served different
  files): stated in C-207's limit, probed (refused `edited` over an instance running the files the
  run loaded; joined, not refused, over one running the files its digest read), not tested.

## C-210, note and sign from the command line: verified 2026-12-09 at its fourth round

Round 4 held. Left, the tests alone:

- **The change made though refused after a failed wait on the folder's names** is stated and probed
  (an error injected with strace), not tested.
- **A further signature on a signed report** is checked by its kind `signed`, not by the record's
  words.

## C-208, the gated writes for a program: verified 2026-12-09 at its first round

Round 1 held. Left, the tests alone:

- **The fingerprint's sameness over a richer test and project** (a function file, several channels
  and replies, values with quotes, separators, line ends and non-ASCII letters) is held by no test:
  `writes.rs` checks one test and one reply. Probed right.
- **A function file's problems in the JSON, and standard error empty at exit 0**, not asserted.
## C-207, a live run joins the shared instance: verified 2026-12-09 after four rounds, again 2026-12-10 at round 14

Rounds 3 and 4 found the code right (round 3 a gap of the tests, answered; round 4 the plan's switch
rule left as round 2 found it, answered in the plan); rounds 1 and 2 found the code wrong and were
answered in it. Left from round 4, its account in `.zen/evidence/C-207.md`:

- **A write refused in the instance's own words is held by no test.** Only the relay's 504 is: a
  write of `1.5` to the bench's integer tag through the instance gives `w #1 error: plc_main.run
  := 1.5: `1.5` is not a whole number`, exit 3, the same line as in process.
- **The line naming the project's arming and another member's hold together** (`portal's write
  switch is armed (by the project, and held by `oficina`): left so`) is printed as stated and held
  by no test.

Rounds 5 to 14 (2026-12-09 and 10), over the repair of a hold on an edited instance (Oficina's C-257
round, Q321 (a)): rounds 5, 10, 12 and 13 found the code wrong and were answered in it, rounds 6, 9
and 11 statements false, round 8 a gap of the tests; the orchestrator ruled the boundary of the
edited checks (a person's or a program's saved edit guarded whenever it lands; a party racing the
run's own reads on purpose a stated limit); round 14 held against it. Left:

- **The re-check of the rebind** (a project file become a link, or another, while the run reads it)
  is driven by the critics under a debugger alone (rounds 13 and 14): no read of the files lies
  between the rebind's look and portal's canonicalizing, so a pipe cannot hold it open.
- **The fault at a plant**: no test drives the bench's machine announcing and the instance replying
  with an earlier destination under a hold; the tests show the two lists differ by `writes --json`
  and the digests.
- **The started-instance line in the reverse window** (`(running)`, `started_here: false` for an
  instance the run's own first open started), stated and held by no test.
- **Limits by the ruling**: an edit and its undo within the run's own reads; the two reads of
  portal's own digest.
- **Asked of portal** (the asks' note, item 5): the reply rules the instance runs, or their digest
  (so a run that holds may join an edited instance where they agree); `SharedError::Edited` saying
  whether that open started the instance; `read_project` digesting the bytes it loads.

- **An instance's stop late twice under load, its cause not seen** (2026-12-12). In the gate and
  alone, at a machine load near 55,
  `instance::files_edited_while_the_run_starts_its_instance_are_an_edit_for_its_hold` waited 20 s
  for the instance the run started and left to go, and it had not; measured fifteen times at a load
  of 27 to 40 it went 5.0 s after the run, its grace. The three such waits now allow 45 s, past the
  first member's wait, and a miss names what is still there (each rendezvous, its process alive or
  gone, the log's last lines), so the next one tells a late stop from one that never comes.

## C-206, the tester's conveyor: verified again 2026-12-09 after five rounds, the shared instance's among them

Rounds 4 and 5 found the code right (round 4 a sentence of the page, round 5 two of the page,
each answered in it). Left from round 5, the tests alone:

- **The confirmed run's 30 s wait with no bench is held by no lower bound.** The test bounds the
  first run's refusal from above (under 20 s) and checks the confirmed run's abort, its lines and
  its folder; a confirmed run aborting at once would pass. A lower bound (29 s) would hold it; it
  makes the test one that measures time, for the orchestrator's test group.

## C-206, the tester's conveyor: verified 2026-12-09 after three rounds

Rounds 2 and 3 found gaps in the tests only, the page and its run right. Left from round 3 (its
account is the last section of `.zen/evidence/C-206.md`):

- **The reactions compared by their text, not by what fires.** The test keeps the reactions whose
  `on_write` is `cmd` and whose `equals` is `"1"` as written; the bench fires on more (an `equals`
  of `"01"` read as the tag's type, an `on_write` with blanks, a reaction with no `equals` firing on
  any change). The critic's layout: the three `equals = "0"` reactions on the trunk removed, an
  `"01"` reaction holding `t3_running` false until 2.5 s, one with no `equals` on `t2_running`, and
  an `"01"` barrier at 2.8 s: every assertion held, the trunk left running after the stop. The whole
  reaction list of `transporte` compared to the page's nine would hold it.
- **A tag's own fields not compared.** `pe_scan` given a starting value and a `randomize` flipping
  it every 150 ms passed every assertion, the barrier blocked from the start. Each tag compared
  whole (its type, access, no starting value, no draw nor ramp) would hold it.
- Aside, not counted by the critic: the page's words on the bench's terminal cite
  `docs/bench-schema.md`, which does not state that the bench stops when its input closes; the
  executable's header and `docs/maquinar-plan.md` do.

## C-200, comissionador as a component: verified again 2026-12-09 after thirteen rounds, the shared instance's guard among them

Rounds 12 and 13 found the sources right and the guard short. Left from round 13 (its account in
`.zen/evidence/C-200.md`), each a plain edit the guard passes, none in the sources:

- **A `loaded` bound by a pattern in `main.rs`** (`if let Some(loaded) = Some(&live)`) reaches the
  session's store through the `loaded.store` exemption: the read of `/etc/hostname` through the
  store measured. Holding the exemption to `loaded.store` as the scrutinee of `if let Store::..`, or
  refusing any binding of `loaded` but the one `let`, would hold it.
- **The run's disarm skipped by an early return in `set_armed`** (a call of the instance's state
  before the hold, returning when any member holds), `armed` still named once: the hold stays to
  the plant's drop after the run is kept. Holding the `.arm(` call as the body's only statement
  under `if let Some(m) = &self.membership`, or a test reading the instance after `run()` returns
  and before the plant is dropped, would hold it.
- **A second plant joining another file** through `InstancePlant` renamed in an import, or
  `Self::join` inside `plant.rs`: its writes stay gated by that instance's switch. Refusing the
  rename and `Self::join` would hold it.

## C-200, comissionador as a component: verified 2026-12-09 after eleven rounds

Rounds 10 and 11 found gaps in the guard only, the sources right. Left from round 11 (its account
is in `.zen/evidence/C-200.md`):

- **A project read from another file under the name `project`.** The guard holds the load
  statement's argument to the token `project`, and nothing ties that name to the `--project` path:
  `project` rebound at the top of `with_session` to a file written with a view added, or `go`
  calling `with_session` with such a file, passes all fourteen guard tests, and the view's SQL
  (`read_text('/etc/hostname')`) reaches the store and the report. A tuple pattern shadowing
  `loaded` inside the start's loop passes too. Holding `project` to `go`'s `--project` binding and
  `with_session`'s parameter, unshadowed, and refusing any other binding of `loaded`, `config` or
  `project`, would hold it; or an executable test whose run over a project with no view is refused a
  table the project does not have.

## C-205, the executable: verified again 2026-12-09 at round 20, after the live run's join

Round 20 held the executable through the shared instance (C-207). Left, trivial:

- **A live run's session of its own (Windows) is reached by no Linux test**, by design: the Windows
  guest's run of the suite holds it.
- **`out` sets apart a leading instance line**, so one a replay printed wrongly would be hidden; a
  replay joining an instance would still fail the store-naming tests.

## C-205, the executable: verified again 2026-12-09 at round 19, after the suite's race

Round 19 held the answer to a run refused in the whole suite (a store another run is still making
read as a name taken, 5f336efb). Left, trivial (its account is in `.zen/evidence/C-205.md`):

- **The race test asserts the outcome alone.** `a_store_another_run_is_still_making_is_a_name_taken`
  holds eight passes and eight whole stores, not that a run met a store being made, so in a build
  where `LD_PRELOAD` cannot interpose (fully static or musl, neither built here) it would pass
  untested. The library writing a line per delayed make to a file the test reads would hold it.
- **An empty file left by the maker that loses its lock.** Portal's: asked through the
  orchestrator (`comissionador-ask-portal-store-name-2026-12-09.md` in the notes folder).

## C-075, a format's description: verified 2026-12-09 by the stopping rule

Rounds 1 to 5 found the generator wrong and were answered in the code; rounds 6 and 7 found it right,
round 6 a gap of the test and a sentence of the statement, round 7 a gap of the statement, both
answered (the rounds' accounts are in `.zen/evidence/C-075.md`; the mutants and probes in core's
rounds folder, `~/.cache/veredas/core/rounds/c075-r1` to `-r7`). Left:

- **A default of another kind than its field's is described as it is.** A field read through
  `deserialize_with` with a default and no `#[schemars(with = ...)]` shows an integer kind with a
  text default. The generator could refuse a default whose TOML type does not fit its kind; the
  statement's fourth limit says it does not compare them instead.
- **Not attacked by a round:** a container's `#[serde(from)]` or `try_from`,
  `#[schemars(schema_with = ...)]`, `rename` on a variant beside `rename_all`, and Windows.


## C-120, the bench's frames for a program: refute rounds from 2026-12-10

Left so far (round 1, at 7504462c; the account is in `.zen/evidence/C-120.md`, the critic's probes
and mutants in `~/.cache/veredas/maquinar/critic-c120-work/`):

- **The queue's 4096 is held as a constant alone**: a queue of 16 passes, the loopback sockets'
  buffers holding some 8800 lines before the first drop, so no bound read from outside pins it.
- **The dial's 5 s is each address's**: a host naming several addresses waits 5 s for each, where
  the section says the dial; not driven (localhost names one here).
- **A flood never delays a status line**: true by construction (the frames' writer and the status
  lines' are threads of their own, sharing no lock), untested.
- **The channel kind's rarer records are not driven**: a frame the link dropped part-way
  (`Unsent`, shown out with the bytes written and `unsent` the rest), the tap's own drops (counted
  as lost frames at the drain after them), and the tail `Channel::finish` returns at the stop. Each
  needs the link held in a state a test reaches only by filling a peer's socket for minutes, or
  core's tap past 16384 records within one 20 ms turn.

## C-119, the bench's status for a program: refute rounds from 2026-12-10

Left so far (round 1, at 1becfb23; the account is in `.zen/evidence/C-119.md`, the critic's probes
and mutants in `~/.cache/veredas/maquinar/critic-c119-work/`):

- **The 74 path's "stops every part"** is held by no test: a bench that exits 74 before stopping
  its parts passes, the process's end freeing their sockets either way. A PROFINET device says it
  leaves (an LLDP frame with a TTL of 0) only when stopped, so a private-network test reading that
  frame on the 74 path would show it.

## C-026, the OPC UA server's rates on its own clock: refute rounds from 2026-12-12

Left so far (the re-base's round, at 92e1b5ee; the account is in `.zen/evidence/C-026.md`, the
critic's probes and mutants in `~/.cache/veredas/maquinar/critic-c026-work/`):

- **The tick test's margin is thin.** Behind the lock, at a load of 51 from other sessions' builds,
  its mean was 21.6 to 23.3 ms against a ceiling of 25: it measures the host, as it is meant to, and
  can still go red when the machine is not quiet. Its floor of 19 cannot fail on Linux.
- **`stopping_frees_the_port_for_the_next_start`** starts again on the port its server just let
  go; another test's bind of port 0 landing on that port in that moment would turn it red.

## C-024, the bench: the vendor check's walk under a changing build folder: verified 2026-12-10 by the stopping rule

Verified 2026-12-10 by the stopping rule: rounds 7 (at 6fa655ea) and 8 (at 60f83209) found the
code right and a gap in the test each, both answered (the real walk's scratch pinned, then the
check's own walk watched); the accounts are in `.zen/evidence/C-024.md`, the critic's mutants and
logs in `~/.cache/veredas/maquinar/critic-c024-work/`. Left:

- **The every-target rule counts crate roots, not units.** The library's and the executable's
  roots each have two units a profile (the target and its unit tests), so the rule passes when one
  unit's dep-info is gone, though the target's own is the one that lists a `cfg(not(test))`
  include. Nothing in the suite removes the bench's units between the nested build and the walk;
  closing it would key the rule by unit (each root's test and non-test dep-info in each profile).
- **An entry whose kind cannot be read once it is gone** is passed over by a guard no run here
  drives: Linux's file systems give the kind with the listing.
- **A build folder without `tmp/`** fails the check (the scratch is not listed) until cargo
  compiles an integration test again and makes it; it fails closed, and no script here removes it.

## C-033, the bench file and the executable: verified 2026-12-10 by the stopping rule

Rounds 1 to 8 (2026-11-07 to 11-27) found the code wrong and were answered in it; rounds 9 and 10
(2026-12-10) found it right, round 9 the stdin limit unpinned (answered, `round_9`), round 10 three
gaps of the test (the rounds' accounts are in `.zen/evidence/C-033.md`; the critic's probes,
mutants and logs in `~/.cache/veredas/maquinar/critic-c033-work/`). Left:

- **The start's lines are queued however far behind the writer is.** A start whose plan and status
  lines are offered like a tick's drops them past 1024 waiting, and no test reads the start of a
  bench that large. The critic's
  `round_10::the_start_s_lines_are_all_queued_however_far_behind_the_writer_is` (1200 servers,
  stdout read from 3 s, `stop` at 8 s; `probes/round_10.rs` there) holds it; it needs the machine to
  itself, so it is to be adopted with its name in the runner's `timed` group.
- **The end's `stopped` is queued however far behind the writer is.** Offered like a status line, a
  status line comes last; round 6's pin reads from the moment of `stop` and drains the queue first.
  The critic's `round_10::the_end_s_line_is_queued_however_far_behind_the_writer_is` (400 servers,
  a one-page pipe nobody reads for 3 s) holds it, on the end's two seconds: to be adopted the same
  way.
- **"Read again a moment later" and "written again a moment later"** (stdin and stdout left
  non-blocking) state no bound a pin could hold.

## C-117, the bench file's description: verified 2026-12-09 by the stopping rule

Rounds 1 and 2 found the code wrong (bounds and lengths the reader checks, left unstated) and were
answered in the code; rounds 3 and 4 found it right, each a gap of the test and a line of the
plan's list, both answered (the rounds' accounts are in `.zen/evidence/C-117.md`; the critic's
probes, mutants and logs in `~/.cache/veredas/maquinar/critic-c117-work/`). Left:

- **A counter without `last` "never wraps"**: at `u64::MAX` it wraps to 0 (`wrapping_add`), an
  edge no run reaches. The field's text could say so; it is `Counter`'s, shared with the
  controller's file.
- **The texts are not held to the reader word for word.** Each comes from the reference's key
  statements, which C-033's test holds to the reader, and four critics read them against the
  reader and found none false; no test reads a text.
- **A float's least and most bound against the reader's own when both are exclusive** (a drive's
  rates over 0, a ramp's step over 0, a ratio not 0): listed, not stated, as core's kinds carry
  inclusive bounds alone.

## C-254, session control and health: verified 2026-12-09 after five rounds

Rounds 4 and 5 found gaps in the tests only, the code right; both were answered by tests. Left, as
limits the statement names (the accounts are the last sections of `.zen/evidence/C-254.md`, the
critic's mutants named there):

- **The cadence** (round 1's T11): the pane reads every second while joined, looks every second
  while not, and looks at once when the membership is taken or ends; a critic's mutant reading every
  three seconds and looking every five, the wake removed, stayed green. A test that counts the
  refreshes over a span measures time and would go behind the suite's lock (a timed test asked of
  the orchestrator, by name); none is written.
- **How soon an end is said while a read waits** (round 2's G1): the watch says a membership's end
  while a read of a stalled instance is under way (it selects over the read); a critic's mutant
  awaiting the read first (its ten seconds) stayed green, the test giving the note forty seconds.
  Telling the two apart measures time (a timed test, asked by name if wanted).
- **A session shown `stopped`** (round 2's G5): a session stops only as its instance stops, which
  ends the membership first; no test reaches the word.
- **A press in the instant after the wait's join is taken** (round 3's G8): the wait's own check on
  the pane's thread leaves that membership if a press came first; no test lands a press in that
  instant (it would need a hook in the window for the test), so a mutant without the check stays
  green; so do the two lines that answer the same instant from the other side (round 4): the
  wait's check showing the membership itself, and a press while waiting leaving a membership of
  the project the wait took and the pane has not shown.

## C-256, supervisão's pages as tabs: verified 2026-12-10 after five rounds

Rounds 1 to 3 found the code wrong (each answered, two of the answers bringing the next round's
finding); rounds 4 and 5 found gaps in the tests only. Left, as limits the statement names or gaps
not answered by a test (the accounts are the last sections of `.zen/evidence/C-256.md`):

- **How long the window's closing lasts** (round 5): no test asserts the window ends as soon as the
  host does (a closing that always waited the full ten seconds would pass); a bound would make the
  page tests timed tests.
- **A second session until the host joins** the project's instance (decision 4 of 2026-12-09): the
  pane says so; the join waits for a pass-through in portal's client.
- **A host already serving** (Q373): found only after a start fails, at the file's bound address
  now, its version unknown; a host bound to a port the system chooses never found. The lasting
  answer, a rendezvous of the host's, is planned with its join.
- **The drawing probe's OpenGL and Direct3D branches** are run by no test here (the tests run on
  `offscreen`, no private X server installed); the virtual-machine clause amends the probe.
- **Not built:** dashboards listed by Oficina (the page's bar lists them), the host over SSH, pages in
  the system browser where Chromium cannot draw, the footer's word on drawing in software.
- **Windows:** the page tests are Linux's (they use `/proc` and shell stand-ins); the window starts
  with WebEngine and the probe there, and the model's page tests pass (the Windows record).
- **Not tested, no weight found** (round 5): the Pages pane's own place, the status with no
  supervisão file, the 64 KiB cap on the first line (a longer line refused and the pipe closed
  early, the host then ending as supervisão ends on a closed pipe).

## C-257, a test run and its report: verified 2026-12-10 after nine rounds

Rounds 4 and 5 found gaps in the tests only; comissionador's repairs of an edited instance then
brought `edited_hold`, the run again and the restart on the saved files, judged in rounds 6 to 9:
rounds 6 and 7 found the code wrong, round 8 gaps in the tests alone, round 9 nothing. Left, as
limits the statement names (the accounts are the last sections of `.zen/evidence/C-257.md`):

- **The restart's leaving of the window's own membership** (rounds 6 to 9): only of an instance
  running other files than the saved ones, not driven by a window test (the tests' window holds
  no membership while it runs a test).
- **A failed look during the restart** (round 9, not a finding): a look that times out, or an
  instance stopping as it is looked at, runs at once; comissionador refuses `edited_hold` again
  and the pane returns to `held`.
- **A kept report is read for the keys the pane shows** (round 3): closed 2026-12-10 by C-259, whose
  reader of the whole report the pane now reads it through (held to comissionador's own reader).
- **No line while a wait waits**: a wait shows `under way` with no value read or time left; asked of
  comissionador when the screen needs them.
- **Not offered yet:** a replay (C-203's), an earlier run's record opened. The record drawn is C-259's.
- **The members' look that fails** (rounds 4 and 5, not counted): a look timing out says no instance
  runs, beside the general sentence on other members' writes.

## C-258, the form shaped by a format's description: verified 2026-12-09 after four rounds

Round 3 found gaps in the tests only, answered by tests, and round 4 nothing. Left (the accounts
are the last sections of `.zen/evidence/C-258.md`):

- **The tooltip shown when a key is pointed at** (round 3): the key's tooltip holds the
  description's text and what its reader takes (tested through its `tip`), shown while the key is
  hovered; the tests' driver has no pointing, so a mutant never showing it stays green.
- **An insert's read-back check** (round 4): the text an added key makes is parsed again and the
  value read back before it is taken; no input reaches a failure (tables written inline, through
  dotted keys or only through their tables' headers are refused before it), so a mutant without
  it stays green. It guards the edit's own making, as C-253's edit does.
- **What no description on main has:** an open table's mark (`sets it aside`), a map's keys and a
  value under `Any` are the code's, untested; the statement names them as limits.

## C-255, log trailing: verified 2026-12-09 after eighteen rounds

Rounds 17 and 18 found gaps in the tests only, the code right; round 17's gaps were answered by
tests (3d58259f). Left from round 18, and one item earlier rounds left as measured, not tested (the
accounts are the last sections of `.zen/evidence/C-255.md`; the critics' mutants are named there):

- **An instance's kept lines and a log's first live lines in one take: the kept lines first.** The
  bridge's `take_pending` takes `arrive_kept` before `arrive`; taking the live lines first survives
  every test (paused, the live lines open a gap the kept lines then fill as older lines, counted as
  nothing new: "2 new" for "4 new"). It needs a log's kept lines and its first live lines in one
  take, which depends on the window's thread being busy as a log is read again. Moving the take
  into the model (one call for a take's kept and live lines) and asserting the count there would
  answer it.
- **The window telling the view of changes one by one with no copy of its rows for each** (round
  13): measured (two logs of ten thousand lines written at once, at capacity), not tested.

## C-253, form and text: verified 2026-12-09 after fourteen rounds

- **On Windows' own desktop platform** (the `win11` guest, 2026-12-10; `.zen/evidence/C-256.md`,
  "The Windows record"), two things:
  - *The desktop's doing, settled:* run in parallel, three typing tests
    (`edits_undone_beside_line_ends_of_every_kind_leave_nothing_to_save`,
    `line_breaks_typed_beside_a_lone_cr_and_undone_keep_every_line`,
    `a_text_set_anew_holds_the_document_s_own_characters_and_a_committed_letter_keeps_its_line_s_end`)
    lose keys to windows opened beside theirs on the one desktop (the keyboard's focus taken). They
    pass one at a time, and the run script now runs that platform's step one at a time.
  - *Still open:* run one at a time, `a_file_changed_on_disk_is_not_saved_over_until_the_person_overwrites_it`
    waited for its Overwrite button once in a run of 131, and passed five times in five alone. If it
    shows again, the next step is to find what the button waits for there (the file watcher's notice
    of the change on disk, as the guest reports it).

Round 13 found a gap in the tests only, the code right (answered by tests, bf193416), and round 14
held, finding nothing (its account is the last section of `.zen/evidence/C-253.md`). Nothing is
left unanswered. The limits its statement names stay the clause's, not residuals: an input method's
event that both removes a selection and replaces a range apart from it taken as one change (a line
end between them written anew), and an inline array's elements shown with no comment.

## C-048, the supervisão file and the binding file: verified 2026-12-09 by the stopping rule

Rounds 29 and 30 found gaps in the tests only, the code right; round 29's were answered by tests
(d92b1c1b). Left from round 30 (its account is the last round's section of `.zen/evidence/C-048.md`;
the critic's mutants and their exact edits are named there):

- **A `~` past a path's first byte, plain.** The reader refuses a `~` as a path's first byte alone,
  the engine's own reading; the test drives refused `~` paths (`~`, `~x`) and never a `~` past the
  first byte loading. A `~` refused anywhere (M1) stayed green, and would refuse plain paths (a
  Windows short name such as `RUNNER~1`, a `proj~/` folder). The suggested hold: a supervisão file
  at `b/x~y/` and `x~/`, loading or refused beside the file it names, as `b/x:y` is.
- **What ends a first part on Linux.** A first part is cut at `/`, and at `\` on Windows alone; on
  Linux no first part with a `\` before its colon is driven, so cutting at `\` there too (M2)
  stayed green, loading `a\b:c/`. The suggested hold: `a\b:c` among the first parts refused by name
  on Linux.
- **Two sentences the clause could say:** the reader's three marks are wider than the engine's own
  rule (it refuses `:x`, `a\b:c` and `my-ext:x`, which the engine reads as files), which Q190's
  ruling leaves outside the claim; and "nothing of them reaches the page" for Inkscape's dropped
  elements is kept by the page's own reading of the drawing (C-051's `clean`), the drawing's route
  serving the file whole under its policy (C-049), not by the reader.

## C-051, the 2D layout: verified 2026-12-09 by the stopping rule

Rounds 36 and 37 found gaps in the tests only, the code right; round 36's were answered by tests
(0f4dacbb). Left from round 37 (its account is the last round's section of `.zen/evidence/C-051.md`;
the critic's mutants and their exact edits are named there):

- **Where the readout turns from percent to a factor, and how a factor rounds.** The buttons' steps
  read 931 % then ×12, so the ten-times edge and the factor's rounding are pinned nowhere: the factor
  from eleven times (its R1) and a factor rounded up (its R2) stayed green. The suggested hold: ten
  button steps and one wheel turn in (10.43, `×10`), twenty wheel turns (9.65, `965%`), and the
  buttons past eleven (18.19, `×18`).
- **How near is on the fit's frame.** The views read just off the frame are the smallest pans at the
  fit, about 5e-3 of it: a tolerance of a thousandth (its T3) stayed green. The suggested hold: zoom
  in n steps, pan past the slop, zoom out n steps, `100%` (n = 24 gives 2e-5 of the frame), and
  `Fit` after the same steps with no pan.
- **Fit starting the frame again from the drawing's own.** Fit is never pressed after a word that
  grew the frame has gone: Fit keeping the largest frame ever reached (its F4) stayed green. The
  suggested hold: Fit with the bottom edge's word said, then unsaid and Fit again, the second view
  smaller, its bottom above the first's.
- **The slop in CSS pixels.** Every emulated window has a device pixel ratio of 1, so a slop counted
  in device pixels (its S5) stayed green. The suggested hold: the slop's cases replayed under a
  device scale factor of 2 (3 px and (2, 2) clicks, 4 px a pan). The browser's own Ctrl-zoom is not
  driven headless: a limit, the emulated ratio standing in for it.

## C-055, the two files' descriptions: verified 2026-12-09 by the stopping rule

Rounds 3 and 4 found gaps in the tests only, the code right; round 3's were answered by tests
(6da47bf4). Left from round 4 (its account is the last round's section of `.zen/evidence/C-055.md`;
the critic's mutants and their exact edits are named there):

- **A rule's `equals`, the kinds it does not state.** The test tries the kinds of a short hand list,
  of which three are stated, so only a boolean is tried as foreign: a list, a table and a datetime
  never are. The reader taking a list as a text (its M1) stayed green. The suggested hold: every
  variant of `toml::Value` (a boolean, a datetime, an array, a table beside the three stated) tried
  at both rule places and refused for its kind. (A TOML datetime is a kind core's model cannot state:
  the clause's "each kind it does not state" then reaches TOML's own kinds.)
- **The eight panel tables, each held by its word alone.** Nothing ties the reader's arm for a kind
  to the table the description states for it: the grid's arm reading a timeline's table (its M2)
  stayed green, a grid's `minutes` then read though the described grid holds none. The suggested
  hold: a foreign key on the example's panel of each kind, serde's refusal listing the keys that
  arm's table reads, compared both ways with the option's described keys.

## C-050, the object feed: verified 2026-12-10 by the stopping rule

Reopened on 2026-12-09 for the keys the fold held (1f6ce7cb; found by C-056's long run). Rounds 11
and 12 found gaps in the tests only, the code right; round 11's were answered by tests (1716e095).
Left from round 12 (its account is the last round's section of `.zen/evidence/C-050.md`; the
critic's mutants, exact edits and killing probes are in the scratch tree's `mut/C-050/r12/`):

- **A key named across `show`.** The keys a fold holds by name are driven through a state object, a
  key-bound marker and a rule on a state object; a level or value object bound to a key, and a rule
  with a key on a level, value or marker object, never are. The suggested hold: every `Show` (the
  exhaustive match the marker side already uses) bound to a key, and every `Show` carrying a rule
  over a key, the key held and read past every bound.
- **A clock's step back, by its size.** One step of 100 s is driven; a step under a second, at it,
  between it and the markers' bound, and past the bound would drive the class (the code's own
  thresholds). A step under a second not restarting the count (its M3) stays green.
- **The weighing's phase.** Every asserted weighing falls on a whole second; the five `feed::TICK`
  phases within `WEIGH_EVERY_MS` (0, 200, 400, 600 and 800 ms) would drive it. A weighing clock
  rounded down to the second (its M4) stays green.

## C-291, C-292, Qt WebEngine's runtime (its part's rounds 1 to 3, 2026-12-10; holds at 0677863c)
- Qt's position plugins (`plugins/position/`) are not staged: WebEngine's geolocation would find
  none. No statement claims them.
- The staged layout under the real `patchelf`, and a page drawn from it, are proven only by the first
  ordered cut (the staging's tests and spikes run with a stand-in `patchelf`).
- Qt's `qmlimportscanner` reads the window's component folder whole: a QML file the window never
  compiles (under `tests/` or `examples/`) importing `QtWebEngine` brings the runtime too (about
  270 MB). Oficina's folder holds none today. A QML module the window loads from another crate's
  folder is not seen by the scan (not WebEngine's alone; the builder's ten-second run refuses a
  window that cannot load a module).
- Wiring held by no test, each run only with a machine (round 3's surviving mutants): the builder
  disk's key and its cloud-init naming WebEngine's packages (`builder::image`, m21, m22); the cut's
  `after_build` calling `bundle::webengine_faults` (m25; a `corte` cut of a whole runtime asserts no
  fault, none hands it a partial one); `maquina::build` taking the machine's packages from
  `carries_webengine_at` (m26). Each part is tested; their call is read from the code.

## C-057, the ready line for a program: verified 2026-12-10 by the stopping rule

Rounds 2 and 3 found defects (a title's DEL written raw; an argument starting with `--` that is no
UTF-8 read as a file), both answered in the code. Rounds 4 and 5 found the code right; round 4's
gaps were answered by the test (c6328415). Left from round 5 (its account is the last round's section
of `.zen/evidence/C-057.md`; the critic's edits and logs are in the scratch tree's `mut/C-057/r5/`):

- **The characters a misspelling is made of.** Insertions and replacements use an `x` (a `y` for an
  `x`) alone, so a `--check` matched after `trim` (its M1: `" --check"`, `"--check\t"` taken) passes.
  The suggested hold: every whitespace character std's `trim` strips, or every ASCII character
  0x01 to 0x7F with them, at every place of each literal, in each form.
- **A file under a name that is no UTF-8, opened by that name.** The edges test uses missing files
  for such names, so it proves "not a flag" but not that the file opened is the one named: a lossy
  path in the `[p, --ready, json]` arm (its M3) passes (`files.rs` holds `--check`'s form alone).
  The suggested hold: a folder named `\xff` (unix; an unpaired surrogate on Windows) holding the
  file, each of the five forms run on it, the line written or the plan printed.
- **Standard input's lines with the flag.** The flag test closes standard input without sending a
  line; C-049's test sends lines that are no close without the flag. The clause credits that
  sentence to C-049; the suggested hold here: C-049's inputs (`hello`, a line in Latin-1, an empty
  line with and without its carriage return) sent before the close, the host serving on and
  standard output holding the line alone.
- **The stop's reasons, across sessions and sources (round 8, after the handled write was
  verified again on 2026-12-10).** The test drives one session with one failing source and accepts
  the stop's reason absent on the 74 path, so the first session's reasons alone (its M1), the first
  failing source alone (M2) or the 74 path's stop left to `Drop` (M3) pass. The suggested hold, from
  the critic's probe (`mut/C-057/r8/probe.py`): a second session `hall` failing as `loop` does,
  standard error exactly both reasons on the exit-0 path; and on the 74 path standard output's pipe
  filled before the start (the address fixed in the file), both sources' failure awaited through
  their health, the reader then dropped, standard error exactly the 74 reason and both stops' (unix).

## C-056, a page left open: verified again 2026-12-10 by the stopping rule

Reopened on 2026-12-10 for round 2's residuals (2930f41d, both answered); rounds 3 and 4 found the
code right; round 3's gaps were answered by the test (bef84ea1). Left from round 4 (its account is
the last round's section of `.zen/evidence/C-056.md`; the critic's edit, trial and probe are in the
scratch tree's `mut/C-056/r4/`):

- **The six before the first event: the open's snapshot.** Nothing reads the layout's six objects
  between the page's open and the first stop, and a layout's element starts stale, so the stop's
  check passes for objects the page never drew fresh: drawing an object only once the page knew it
  (its M4, `if (prev) layout?.update(o);` in `main.ts`'s `note`) passes every event, half the plant
  stale while it runs. The suggested hold: after the page opens and before the run,
  `plant_objects_stale(&mut page, false, Duration::from_secs(30))`: the infeed and outlets 2 and 3
  change no more while the source runs, so they are read fresh through the open's snapshot alone.

## C-259, a kept run's record drawn as a document: verified 2026-12-10 after six rounds
- **No timing test of the paginator** (round 5): its time grows with the record's size by
  construction (each text shaped once, each table laid out once, each blank line's next drawing
  piece found once); a test that measures it would go in the timed group the orchestrator keeps.
- **The race of a report changed while the record is read** (rounds 1 to 5): the drawing re-reads the
  report's SHA-256 and refuses when it differs; no test changes the report in that window.
- **One line of text of hundreds of kilobytes** shapes in seconds (Qt's shaping), the window held.
- **Fonts other than this machine's and DejaVu** are not tested.
- **The trial and the drawing placing a chain alike** (round 6): one function places both, and the
  page-end, band and once-only checks hold the outcome; no test compares a trial with its drawing.
- **Which order a row takes** (round 6): whole here, whole on a fresh page (the heading moving, part
  of the page left empty), or cut under the heading; the tests hold the outcome (no heading alone, a
  three-line row whole beside it), not the choice for each height between three lines and the band.
- **Windows** (run at cae99225): the model and every window test of the crate pass there, but
  `tests/record.rs` is Linux's alone: the drawing, Windows' own save dialog and the PDF read back
  are not run on Windows.

## C-251, the table of formats' rule (2026-12-10)
- **A format stated in prose or code alone** (round 1 of the amendment): the check reads the formats
  the suite's stamped TOML texts state (L7's corpus); a format a reader states that no reference
  shows in a stamped block is seen by no test. `veredas-abaco-workbook` was one: its row is marked
  awaited until Ábaco's reference shows the part.
- **A mark left on** after its format's text landed fails nothing; were that text removed later, the
  row would stand unflagged. The mark is taken off when the text lands.
- **A mark waiting on another member's text has no expiry** (round 2): the text comes in a push that
  cannot touch Oficina's table, so nothing tells Oficina to take the mark off but the orchestrator's
  word (`.zen/practice.md`, "Cargo's reach misses who reads the suite's TOML texts", rewritten to
  the three-push order at 710170fb); were the owner to drop the format meanwhile, the marked row would
  stand with no test failing. Today's mark: `veredas-abaco-workbook`, awaiting Ábaco's example block.
- **A row's component** is not checked against its reader's crate (not claimed).
- **The check reads each stamp through the editor's document** (`Document::stamp`), the tree through
  core's reader on the raw text (round 5): they agree on every text today (C-253's byte-for-byte
  test holds the document to each text); a text with a byte-order mark would rest on the parser
  passing over it, and the corpus holds none.

## C-260, an earlier run's record opened: verified 2026-12-10 after seven rounds
- **The refusals while a test's writes are read or a run waits to start** are driven by no test (a
  wait needs an instance running an earlier version of the project; a check ends in a blink); the
  same guard as a run under way's, which the test drives.
- **Windows**: the records' window test is Linux's alone; the model's runs there.
- **A listing that ends after a later one began** says nothing (its number checked); no test drives
  the two at once.
- **A note's and a signature's answers crossing on one record** (round 3): the pane matched the disk
  in both orders as the critic drove it; no test drives the crossing.
- **Arrow keys during the list's opening, and a highlight moved on a stale list** (round 6): the
  pick, not a highlight moved before a listing ends, is what the list shows again once replaced
  (visibly); the critic drove both under three styles; no test drives arrow keys.
- **Driven by the critic, by no test** (round 7): unreadable test and run folders passed over by the
  listing; the order by name at each depth where it differs from the paths' string order (`a/`
  before `a-b/`); an unreadable record drawn in red; an opening from a refusal's phase (`refused`,
  `again`, `edited`, `held`) clearing the run's refusals.
- **A record shown does not follow outside changes** (round 7): signed by comissionador's executable
  or another window meanwhile, it keeps its standing on screen until opened again, the pane's own
  change refused with why (C-257's showing); its drawing is of the report on the disk then (C-259's).

## C-250, the tests' driver's own server (2026-12-10)

Round 17 found gaps in the tests only and round 18 held (`.zen/evidence/C-250.md`, the last two
sections). Left:
- The sockets are close-on-exec from their making on Linux (`SOCK_CLOEXEC`, `accept4`): the test
  reads the flag once the socket exists, so a `fcntl` a moment after would pass it too. A reading
  of `cpp/test_server.cpp`'s Linux path would hold it.
- A value nested past 64 levels refused, and `command` refused, are probed by hand, not tested.
- A read sent after `close` waits for ever (the window's destructor waits for the request, which
  waits on a command the closed window no longer runs; AnyRpcServer's did the same); the harness
  asks nothing after `close_window`.
- An integer parameter sent as a double, and a `dateTime.iso8601` parameter, are refused where
  AnyRPC converted them; no caller sends one. An idle client holds the one-at-a-time server up to
  30 s.
- The delivery check (round 20): a click that ended the window would leave `pressesSeen`'s read
  waiting on the window's thread, a red by the socket's timeout; no test ends the window by a
  click (`close_window` invokes). The landing is checked by name: two items of one name, one where
  the other was, are not told apart.
- The read-once guard (round 21) does not see: a read kept in a variable; a function of another
  file or of an inline module named by its path; a value mention where the file binds a variable of
  that name; a query through `act`; a wait whose condition holds for anything; a snapshot filled by
  a QML function not named `describe…`. None is in the suite today.
- Round 22 ended the rounds (two in a row with gaps in the tests alone, `holds` recorded). The
  read-once guard still does not see: a snapshot property named through a constant, read through a
  helper of the file inside a wait, or handed to a helper that waits on it (the critic's U03 to
  U05); a trait's method named through the type that implements it (`Shell::m(&shell)`,
  `<Shell as T>::m(&shell)`, Q06 and Q07); a closure inside a constructor named by its full path
  (`std::rc::Rc::new`, U06). The guard has no test of its own: its reach rests on the critics'
  planted files (`~/.cache/veredas/oficina/c250-refute22/`), and removing a rule of it leaves the
  suite green. None of these forms is in the suite today.

## C-111, the adapter's watchdog and production on its own clock: refute rounds from 2026-12-12

- The pace (every slot produced, none skipped) is held on a quiet host alone, in the timed
  `class_1_production_keeps_its_rpi_on_a_quiet_host`; under load a late pass skips slots and the
  record says so, which the untimed tests hold.
- `produced_frames_go_to_the_originator_s_host_at_its_port_or_the_standard_one` binds
  127.0.0.1:2222, the port the protocol names when the originator gives none. No other test of the
  suite binds it (the scanner's tests bind port 0); a machine that holds it fails the test by name.
- `round_7::a_failed_send_first_leaves_the_other_connection_s_frames` reads B's `produced` 0 after
  100 ms of A's silence: an adapter thread held past that between a pass and its failed send's
  correction would read B's frame still counted (as before the re-base).

## C-105, a request passed through: refute round 4 (2026-12-12)

- The request's half of the connection is held open until the answer is read. A peer that refuses
  a body, drains it, and answers with a body running to the connection's end (no length, no
  chunks) waits on a close the client never makes: its status comes, its body not until the
  silence. RFC 9112, 9.5 has a client that stopped sending close its side; closing it here ends the
  instance's streams (hyper reads a half close as the client gone).
- An answer of success that comes before the body is read has the body written to its end before
  it is read: a peer that then writes an answer larger than the sockets' buffers before reading the
  body holds both until the client's time.

## C-041, a table's walk (2026-12-13)

- Two rows of one base table equal in time, arrival, sequence, source and key are one place to a
  walk: a walk whose cursor is one of them leaves the other out. It takes a source's worker
  started again within the millisecond of its last start (its sequence from 0 again) and two rows
  of one key; the page by offset still gives both, the place breaking the tie.

## C-105, a request passed through: refute round 6 (2026-12-13)

- The silence counts from a byte as the client takes it from the socket, not as it reached the
  kernel: a caller away past the silence, the peer's last bytes waiting for it, gets them, then
  `Silent` up to one silence later, never early. The client cannot see a byte's arrival unread.
