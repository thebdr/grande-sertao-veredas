# Practice on the development machine

How every session builds, tests, runs critics and keeps its runs alive on the development
machine. It holds practice, not rules of the product: the rules are `CLAUDE.md`'s, a component's
traps are its plan's, and why a practice was chosen is in the decisions log of
`docs/veredas-plan.md`. The orchestrating session keeps this file; a member asks it for a change.
Read it before a first build.

## The machine

The Linux machine every session runs on since 2026-11-22: 24 cores, 61 GB of memory, the clone
in `~/code/grande-sertao-veredas`. Session tools print UTC; `date` and `git log` print the
machine's local time, so read `date` before stating a time.

**Limits**
- A session has no sudo here. Tools install in the home folder; a need for root (a system
  package, a capability, swap) is reported, stated exactly, and never worked around silently.
- Memory is the limit, not disk. On 2026-11-22 the kernel's out-of-memory killer took the desktop
  app and every session with it (53 C++ compilers of the bundled engine at once, 35 GB). Since
  then: the engine lock ("Builds" below), 8 jobs a cargo run (`~/.cargo/config.toml`), a C or
  C++ build of one's own at 4 jobs, one virtual machine of at most 6 GB at a time, and the
  orchestrator's guard, which sends TERM to every `cc1plus` under 5 GB available.
- `/tmp` is a tmpfs with a quota per user, and every scratchpad is under it: memory, emptied by a
  reboot.
- No session reads, writes or names files on the architect's Drive (the plan's decisions log,
  2026-12-09).

**Where things live**
- Toolchain: Rust through rustup (`~/.cargo/bin`), cargo-nextest, sccache, Node in
  `~/.local/opt` (linked in `~/.local/bin`). A shell older than the install lacks them: prefix
  `PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"`.
- `~/.cargo/config.toml` gives every cargo run the test browser (`VEREDAS_BROWSER`: Chrome for
  Testing under `~/.local/opt/chrome-for-testing/`), Qt's qmake (`QMAKE`: Qt 6.12 under
  `~/.local/opt/Qt/`) and the compile cache.
- The contract tool, the `<plugin>` of `CLAUDE.md`:
  `~/.claude/plugins/cache/implication-machine-marketplace/implication-machine/0.1.0`.
- Veredas 1, read only: `~/code/Veredas`. Never edit, commit or push there.
- Member worktrees: `.claude/worktrees/<name>-<hex>` on branch `claude/<name>-<hex>`.
- Each session's long-lived files (build folders of critics, scratch trees, tools, reports):
  `~/.cache/veredas/<member>/`; the orchestrator's are in `~/.cache/veredas/orquestrador/`, with
  its whole-suite worktree `main`.
- The Windows desk's export of 2026-11-22 (session notes, partly out of date, never the
  repository's): `~/.cache/veredas/handoff-2026-11-22/`. Nothing reads from it.

**The hook trap.** A terminal application on this machine writes a hook for every session event
into `~/.claude/settings.json`; each runs a program that is gone when that application is not
running. A `WorktreeCreate` hook replaces git's own worktree creation, so its failure stops a
session from starting ("WorktreeCreate hook failed."). A session that fails to start with that
message: look there first; a change to that file needs the architect's yes.

## Builds

A build writes only what the change in hand needs. On 2026-12-09 the sessions wrote 900 GiB to
the SSD in five hours.

**Why:** a test executable that links the database engine is 135 to 180 MB, and a workspace test
build linked about 190 executables on 2026-12-09 (179 on 2026-12-10, falling as crates move to
one test program each, below); the test runner builds every test executable of the packages
cargo selects before a filter applies; a version move or a lock change leaves the old units
beside the new. To measure again: a session's writes are `write_bytes` in `/proc/<pid>/io` of its
process (reaped children included), the disk's are field 7 x 512 of `/sys/block/<disk>/stat`.

- Test by package, through the gate ("Tests" below). Keep one package set per build folder:
  another set, `--lib` alone, or a dependency moved to another target table resolves features
  differently and compiles shared crates again. Portal's light build is `--no-default-features`.
- **The engine as a shared library.** A development tree links the database engine as one shared
  library built once per machine (portal's C-104), through a cargo table that a `.cargo/config.toml`
  above the tree links to: one in `.claude/worktrees/.cargo/` for every member's worktree, one in
  each member's folder under `~/.cache/veredas/` for its critic trees. Never a `.cargo/` inside a
  tree: supervisão's `component` test refuses it. The main checkout, the orchestrator's
  whole-suite tree and the tree a release cut runs in build the engine static, as shipped. One
  run static in a linked tree is asked of the orchestrator, never had by removing a link.
- **The engine lock.** Where the engine is compiled (a static tree, an unfamiliar build shape) it
  is compiled by one build at a time on the machine: that build goes behind
  `CARGO_BUILD_JOBS=16 flock /tmp/veredas-engine.lock`. To try an unfamiliar build shape, run it
  under `timeout 120` and stop at `Compiling libduckdb-sys`.
- **The compile cache.** sccache fronts every compile (`rustc-wrapper` in `~/.cargo/config.toml`).
  It shares compile time, not bytes, among the trees listed as `basedirs` in
  `~/.config/sccache/config`; a tree shares only if it is listed and builds into its own build
  folder. The orchestrator adds a tree, then stops the cache's server (`sccache --stop-server`):
  it reads the list only when it starts, and the next compile starts it again. On an error naming sccache, rerun that command with
  `RUSTC_WRAPPER=` in front and tell the orchestrator.
- **A crate's tests are one program, its test files left in place** (decided 2026-12-10 from a
  trial on comissionador, the pilot, 18646a84; each other crate at a clause boundary the
  orchestrator names). Every program under `tests/` links its crate's whole dependency tree
  again: the suite's 161 test programs were 12 GiB, and a gate of a crate low in the graph wrote
  8 to 12 GiB. On comissionador 13 programs of 1102 MB became one of 161 MB, a line changed in
  its library writes 246 MB where it wrote 1187, and the same 176 tests run in the same time.
  - **The form.** In the crate's manifest, `autotests = false` under `[package]` and one
    `[[test]]` with `name = "suite"` and `path = "tests/suite.rs"`. In `tests/suite.rs`, the one
    new file, each shared module once and a line for each test file: `mod common;` then
    `mod x;`. A target's root file reads a module beside itself, so `tests/x.rs` is found where
    it lies and no `#[path]` is needed (supervisão's form, d648ca26; comissionador wrote a
    `#[path]` on each line, which names the same file and does the same). In each test file,
    `mod common;` becomes `use crate::common;` (the same for any other shared module it
    declared). No file moves and no test is renamed: its name gains its module (`x::name`), and
    a `test()` filter of the runner's file still matches it.
  - **Why in place.** A test file's path is read from outside its crate (aranha's `component`
    test reads supervisão's `tests/component.rs` and core's `tests/foundation.rs`) and named by
    every clause's test link, by docs and by relative `include_str!` in the file; moving the
    files, as the pilot did, changes all of them for nothing. A module a test file declares
    for itself (`mod helper;` inside `tests/x.rs`) is looked for under `tests/x/` when the root
    declares the file by plain `mod x;`, and beside it, in `tests/`, when the root declares it
    by `#[path = "x.rs"]`: a file that has such a module is declared by `#[path]`, or the build
    says which file it misses. A file's `mod common;` left as
    it is would still compile, as a copy of the shared module of that file's own: one copy,
    declared in `suite.rs`, is what cuts the bytes, and two copies of a module with a static in
    it are two statics.
  - **A second program only where cargo needs one**: a `[[test]]` with `required-features` or
    `harness = false` (Oficina's window tests behind `driver`, beside its model's tests).
  - **In the same commit**: every `binary()` of the crate in `.config/nextest.toml`, which
    becomes `binary(suite) & test(x::)` by plain names no other test of the crate contains. A
    name under a `not` is looked up by no law (the `no-browser` profile's `default-filter`): the
    member checks it by the runner's lists, before and after equal by name less the module, for
    each group and for that profile, the counts in the commit's message.
  - **Held by the laws** (C-300, `tools/leis/tests/gate_names.rs`): every Rust file under a
    member's `tests/` is in one of its test binaries, so a file `suite.rs` forgot is named and
    not silently gone; a `binary()` of a file that is a binary no longer is named. A folder of
    Rust files that are a test's input joins the law's list on its member's word.
  - **After it**: each clause's run recorded again, `cargo nextest run --profile no-browser -p
    <crate> --test suite -E 'test(/^<module>::/)'`, behind the suite's lock where its tests are
    grouped; a line in each clause's evidence that the change touched no assertion, so its
    critic's verdict stands. The clauses' test links do not change.
  - **What it costs**: a test-file edit and a mutant's build compile all of the crate's tests
    (one to two and a half seconds more on comissionador, more on a crate with many window
    tests); one test file that does not compile stops every module; under a bare `cargo test`
    the tests of former programs share a process, where nextest runs each alone.
  - The laws' tests (`tools/leis`) stay one program a law: they are small, and a law's record
    is read by its file. Comissionador, which moved its files to `tests/suite/` as the pilot,
    is brought to this form by its member.
  - Measuring a build's writes: read the build's gross `write_bytes` or `sync` first, since a
    file replaced within thirty seconds of its writing cancels the earlier bytes; and count the
    compile cache's server apart, since a crate that misses the cache is compiled under the
    server, in no build's process tree.
- One kept build folder per tree. No seed is copied, per round or per suite run. A folder is not
  reset for its size: its member sweeps it of the units its gate no longer uses
  (`python3 -I ~/.cache/veredas/orquestrador/tools/sweep-target.py [--apply] <cargo's selection>`
  from the tree's root, when nothing of the tree runs). It is never renamed or copied (build
  scripts record its absolute path), and its tree is not removed while a background job builds
  from it. A folder cargo did not create itself lacks `CACHEDIR.TAG`, which a test of the bench
  uses to find its own build folder: let cargo create the folder.
- Third-party crates carry no debug information in development builds (the workspace manifest's
  comment has the one `--config` that gives a crate its lines back for a command).

## Tests

- **The gate before a push** is `CLAUDE.md`'s: `tools/gate.sh --profile no-browser -p leis -p
  <each package of the reach>` (contract C-300). It builds, runs every test the runner's file
  puts in no test group with no lock, then the grouped tests behind `/tmp/veredas-suite.lock`;
  a selection with no grouped test never waits on that lock.
  Its arguments are a selection and nothing else; run it bare and read its exit code.
- **A verdict is read from the gate's own exit code**, and a gate is a suite, a linter's run, a
  zen run record, the push itself. Besides a pipe, three ways have hidden a red one from the
  command that pushed: `cat <log> && git push` succeeds whatever the log holds; a background
  run's "completed (exit code 0)" is the exit code of the call's last command, the gate's only
  when the gate is that command; `grep "HEAD -> main"` also matches git's
  `! [rejected] HEAD -> main`. A push is judged by `git push`'s own exit code, or afterwards by
  `git log origin/main..HEAD` being empty after a fetch.
- One test by name is `cargo nextest run` of one's own, behind
  `flock /tmp/veredas-suite.lock` when the test is grouped.
- **Cargo's reach misses who runs an executable.** Oficina's tests run comissionador's executable
  and portal's, comissionador's and (after its join) supervisão's run portal's, the release tool's
  run `tools/gate.sh`: none of it is an edge cargo knows, so the gate of the member that owns the
  executable does not run those tests. A change to what such an executable prints for a program,
  refuses or exits with (its reference's text, a refusal's kind) is told to the orchestrator
  before its push, with the reference's change; the member whose tests read it adapts in its next
  push, and the whole-suite run between the two pushes is red by name. On 2026-12-09
  comissionador's repair of a held run on an edited instance (22f98e47, 23:03) left Oficina's
  `runs` test waiting for a phase that no longer came: red in the whole suite at 55ff548b, Oficina
  meeting the new kind at 23:55 (3833df53).
- **Cargo's reach misses who reads the suite's TOML texts.** Oficina's table of formats
  (`crates/veredas-oficina/src/formats.rs`) is held against the formats of every stamped TOML
  text the laws read (every TOML file that is not a manifest, every TOML block of a reference in
  `docs/`) by its `formats_model` test (C-251), so a push of a plan alone reaches that test. A
  format is born or removed in three pushes, `main` green at each:
  - **Born.** Its owner tells the orchestrator before stating a new `veredas-*` format in such a
    text, a design's example block included. Oficina pushes the format's row with its mark in
    `formats::AWAITED`; the owner pushes the text; Oficina takes the mark off.
  - **Removed.** Its owner tells the orchestrator before removing the last text of one. Oficina
    marks the format; the owner removes the text; Oficina removes the row and the mark.
  - What the test still fails, each by name: a text with no row, a row with no text and no mark,
    a mark with no row. A mark left on a format a text states fails nothing.

  Before the mark the table was held equal to the texts, and no order of two pushes kept `main`
  green: on 2026-12-10 supervisão's design for Q373, ordered by the orchestrator (df081f52,
  06:26), stated `veredas-supervisao-host` in its plan, and Oficina's test was red on `main`
  until its row (a27941a2, 07:18), no whole-suite run falling between the two. The mark is
  6381291b's.
- Oficina's `record` tests (C-259, behind its `driver` feature) read the document they draw with
  poppler's `pdfinfo`, `pdffonts` and `pdftotext` (the package `poppler-utils`, installed on the
  development machine); without them the tests fail by the tool's name. A cut's suite run and
  GitHub's build no `driver` feature and run none of them.
- A test that starts portal's shared instance (comissionador's, Oficina's, supervisão's once its
  host joins) runs the `veredas-portal` that stands beside its own executable, and a gate by
  package builds that executable only when portal's package is in the selection. Before such a
  gate, and after any rebase that moved portal: `cargo build -p veredas-portal --bin
  veredas-portal` in the member's tree. A stale one answers as the portal of an older commit.
- **A test never picks a port and lets it go.** A port found free (bound at port 0, its number
  read, the listener dropped) and handed to what starts later is free only until another test
  takes it, and under the whole suite one does: Oficina's test driver met another window on its
  port four times (repaired 4bd67283), and comissionador's conveyor test read another plant's
  server as its own and failed by that server's answer (repaired b2753a1a). What is under test
  binds port 0 itself and says the port it got (the bench's status line, a ready line, a
  route); a test that means "nothing serves here" holds the port with a listener of its own for
  as long as it means it.
- A test that measures time, drives a browser or otherwise needs the machine to itself is given a
  test group in `.config/nextest.toml` by the orchestrator, on its member's word; its member's
  plan lists it. A member that renames or removes a test an override of that file names changes
  the name there in the same commit, and nothing else of the file: the laws read every name an
  override gives against the tree's sources and are red on one that is gone (C-300). A name there
  is a plain name, never a matcher.
- A test red at the machine's full width and green alone is sensitive to load. It waits for what
  it reads (a row drawn, a focus taken, a file written), never for a while; a window it opens
  takes no input method of the machine's.
- A test that bounds how long a program ran bounds it from above by a stamp the program makes
  before it writes its output (in aranha, a scan's `taken_ns`), and by the process's exit from
  below only: a process's whole run includes the sync of its output files, which other sessions'
  builds stretch by seconds.
- **A test that reads another member's sources or names runs in every gate.** A check that
  holds a list against another member's code (the portal names a crate reaches, the statuses a
  route of portal's can answer) is red only when that member changes its code, so that member's
  gate has to run it. It lives in a module the `no-browser` profile keeps and in a program that
  builds with no feature, never beside the browser or window tests it serves. Three pushes of
  portal's turned such a check red on `main` in one night (2026-12-12: 7e8b6cf8 on supervisão's
  `writes::`, de6a2965 on Oficina's `session`, 3a2d3c33 on supervisão's `tables::`), each seen
  only by the whole-suite run. A member's test that cannot leave such a module (it drives the
  window) is named to the orchestrator, and the member whose code it reads runs it before the
  push that touches that code.
- **Every wait has a deadline** and a message naming what it waited for: a read, a child's exit,
  a file or a state to appear (`try_wait` in a loop, never `wait()` on a process that may not
  end). A child test process speaks through files in the test's temporary folder, not through
  its output, which the test harness captures. A spawned child is killed in a guard's `Drop`. A
  two-process test without deadlines once held the suite lock 51 minutes, each process waiting
  on the other.
- The test runner ends any test after twenty minutes and the run goes red
  (`.config/nextest.toml`); a test that honestly needs longer states its own limit there.

## Refute critics

- One critic at a time per member; the next waits for the running one's report.
- A critic works in a scratch git worktree of its own, kept from round to round and checked out
  at the commit under review, building into that tree's `target/`. Never point
  `CARGO_TARGET_DIR` at the member's worktree: cargo keys artifacts by relative path and judges
  freshness by file times, so the mutant is linked into the member's own next run.
- Its brief says to `cd` into the scratch tree in every shell and script. A log naming another
  path is a run that did not happen: check the path before taking a "held" or a "green".
- A mutant run builds the test program its clause's tests are in and runs those tests alone,
  never a package's whole tests. In a crate whose tests are one program (`tests/suite.rs`, a
  module per file), the mutant is built with `cargo nextest run -p <crate> --test suite --no-run`
  and run with `--test suite -E 'test(/^a::/) | test(/^b::/)'`, one module for each file the
  clause links. The build is the whole program whatever the clause; the filter keeps the run to
  its tests. In a crate not yet moved: `--test a --test b`. A critic of a law builds `-p leis`
  only.
- A file restored after a mutant is older than the mutant's build: `touch` it before the next
  build, or the next run is the mutant's binary. After any mix-up,
  `git ls-files crates/<crate> | xargs touch` before recording a run.
- A critic keeps each mutant's replay file and log as it goes. One killed by a restart is resumed
  and told which mutant was applied; the same critic is resumed for a clause's next rounds, never
  started anew.
- A slimmed clause is judged whole. Its Description in the contract keeps the intent and says
  that its limits are in its evidence file; the section "The clause in full" there is the
  statement, kept true as the clause changes, and the critic's brief names it. A critic given the
  slim text alone finds the clause claiming more than it delivers (comissionador's C-201, three
  limits dropped, 2026-12-09).
- Rounds end by rule: `CLAUDE.md`, "The zen loop here", and `.zen/residuals.md`.

## Background runs

Ten sessions run the same commands on one machine, and a run that never started, or that someone
else's command stopped, reports nothing.

- A run longer than a couple of minutes starts as a background run of the session's shell tool,
  never with `&` inside a call: that shell dies when the call returns and the log stays empty.
  Wait on the completion notice, not on a line the run prints.
- Stop only a process that is provably yours: by its PID among your shell's children, or by
  `readlink /proc/<pid>/cwd` naming your own worktree. Never `pkill -f` a command pattern: every
  member runs the same commands. A stray run of yours that holds a lock is waited for, not
  killed.
- To wait for a process: `while kill -0 <pid>`, or `pgrep -x <name>` (the kernel's 15-character
  name). A loop on `pgrep -f <pattern>` matches its own shell and never ends. A minute after
  queuing a chain, check that its first real step started (its log exists).
- Write nothing in a tree while its suite runs: a draft file there can fail the suite. Drafts go
  in a copy under `~/.cache/veredas/<member>/`.

## The Windows guest

A Windows 11 guest (QEMU/KVM, 8 cores, 16 GB, no GPU) stands for the Windows machine in tests.
Its way in is a script of Oficina's on this machine,
`~/.cache/veredas/oficina/win11/ssh.sh '<PowerShell command>'` (by key, from this machine alone),
with `dev.sh` beside it for the compiler's environment; the step-by-step is in the orchestrator's
notes, not here.

- A logon over SSH there gets neither the user's PATH nor a desktop, so a test on Qt's `windows`
  platform runs as an interactive scheduled task in the signed-in session (`launch-run.ps1`).
- It has a clone of its own; nothing is shared with this machine's trees.
- Shut it down after a run (`virsh shutdown win11`): it is the one virtual machine the memory
  limit allows.
