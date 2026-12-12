# veredas-supervisao: the plan

The web interface of Veredas 2; screens say **Supervisão**. `docs/veredas-plan.md`
("veredas-supervisao: the web interface", decision 9) wins on intent; `.zen/contract.md` (P-008,
then the `C-xxx` clauses it became) wins on status. This file says what supervisão holds, what it
took from Veredas 1 and what it left there, in which order it lands, and the traps met on the way.
The look is `docs/design/README.md` and `docs/design/supervisao/`.

## The role nobody covers
**Supervisão is the one place a person watches and acts on a running plant: it starts a plant's
portal sessions, binds their live values to the objects of a 2D layout and of dashboards by one
set of object IDs, and offers the plant's writes only through portal's gated surface.**

No other component answers this: portal reads, stores and serves the plant's data and gates its
writes, but draws nothing (Q14: its executable is its shell, no UI); comissionador runs checks and
reports; ábaco computes on workbooks; the bench and the scanner are test and setup tools. Without
supervisão every app would draw its own plant, as Veredas 1's three screens (the dashboard inside
the gateway, the desktop, the supervision app) each did.

## Decisions it builds on
- **Decision 9** (the plan): 2D layouts in SVG, 3D in glTF, one set of object IDs; configuration is
  plain text, never binary; 3D models are assets it points to.
- **Q18, decided** (the architect, 2026-11-09): Veredas 1's parsing of one company's engineering
  exports and control-software project files is **not carried, at all**. The plant model comes only
  from plain-text TOML a person (or anything else) writes: the binding file, and the SVG layout it
  points to. No export reader is planned in the suite or beside it.
- **Q19, decided** (the architect, 2026-11-09): **supervisão starts the sessions.** It ran each
  plant's portal session in its own process from the plant's project file, through portal's library
  (`project::load_file`, `Session::start`), so one executable serves everything; it owns no plant
  connection of its own (the map, L5: supervisão uses portal; every value arrives through portal).
  Amended by Q31 entry 22 (below, "One portal instance for a host that runs both"): each session is
  now the project's shared instance, started by the host or found running and joined.
- **Q20, decided** (the architect, 2026-11-09): **local, no accounts.** The host binds the loopback
  by default; everyone who reaches it sees the same; a write rests on portal's switch and on the
  actions the binding file declares. A page never arms the switch and the host never passes the
  arming route through; a shared instance's switch is armed by its project or by a member's hold
  through the instance's own route behind its token (Q314 (b), Q320 2 (a)); "never over the wire"
  stands for a session a process starts for itself, armed by its project alone.
- **Q21, decided** (the architect, 2026-11-09): **3D later**, after the 2D layout, the dashboards,
  the gated writes and the sessions are verified. The binding file's object IDs are the ones a glTF
  model's nodes will carry; no 3D key exists until the 3D view does (a key that does nothing is a
  lie, and adding one later is a MINOR bump of the binding format).

## Scope
- **The host** (`host`, `main.rs`): one executable, `veredas-supervisao <supervisao.toml>`, reads
  the supervisão file (`veredas-supervisao` v1: the address it binds, and the plant sessions, each
  a name, a portal project file and a binding file), checks every file whole before anything
  starts, starts every session through portal, serves them side by side, one path per session
  (`/s/<name>/`), and stops them all when it stops (`--check` reads, checks and prints the plan
  without starting anything).
- **The binding file** (`binding`; `docs/binding-schema.md`, `veredas-binding` v1): a session's
  objects by ID, each bound to a portal series (a source, a series, an optional key) with its unit,
  its state rules, how the layout shows it (a state, a level, a value, a marker moving along a path)
  and the writes it offers; the SVG layout it points to; the headline figures; the dashboards and
  their panels. Checked against the session's project when it loads (every source named is the
  project's; every write an OPC tag a rule marks writable) and against the SVG (every move path is
  an element of it).
- **The object feed** (`feed`): per session, every object's live value, its state (a class with a
  mark and a word, by the first rule that holds), stale when its source is away or its value
  older than the object says, and a marker's place along its path (one per key of a keyed series),
  evaluated in Rust from portal's live frames and caches and served as a stream and a snapshot.
  The browser draws; it decides nothing.
- **The dashboards** (`panel`): each panel computed in Rust from the session's store (the windows
  and pages portal's server serves) into exactly what the page draws: a value tile in four states,
  a trend with its limit and breaches, bars per interval against a target with the running one
  marked, state over time per object, a state grid, levels against ticks, a table with inline bars
  and state words, and charts in cells (per key a median, its sparkline, a distribution on one
  scale for every row, σ and n).
- **Portal's surface, per session**: each session's instance's surface passed through at
  `/s/<name>/portal/` (portal's C-105), its routes by method and path as the host lists them: the
  live stream, the windowed REST, the tables, and the gated writes. The Tables and Series views
  read it; the page's write buttons post to it.
- **The web interface** (`web/`, embedded): TypeScript built by vite into `web/dist/`, committed,
  and compiled into the crate, so `cargo build` and CI never need Node. The top bar (wordmark,
  session, view tabs, headline figures, live clock), the layout view (the SVG bound by object ID,
  layer toggles, legend, zoom, the side panel with the selected object and the "needs attention"
  list, the alarm strip), the dashboards, the tables and series views.
- **Later, named, no code now:** the 3D view (Q21); editing the binding in the browser (the
  config file is the editor until then); reloading a binding file when it changes on disk; the
  tracking-accuracy object of the design (its definitions are open, `docs/design/supervisao/`);
  starting, stopping or adding a session from the browser; the grep tool over logs at rest and the
  skew monitor that Q14 left waiting; a session's own `[server]` address (supervisão serves the
  session's surface under its own address and binds no other); the dashboards' charts
  interactive, zoomed in and out on the page, and each chart's data exported as CSV (the
  architect, 2026-11-11, from a demo run).

## Rules
- **Every value arrives through portal; every write rides portal's gated surface.** Supervisão
  holds no plant socket, no OPC client and no store of its own: it reads a session's stream,
  listing and store through its instance's peer client (portal's `peer`, the one feature it takes
  of portal), and its page writes by posting to portal's own write routes under
  `/s/<name>/portal/`, passed to the instance as they came, where the switch and the whitelist
  answer. There is no write path in
  supervisão's code; a page never arms the switch, the host never passes the arming route through,
  and a session the host starts for itself is armed by its project alone (a shared instance's by its
  project or a member's hold, behind its token: Q314 (b), Q320 2 (a)).
- **No two sessions of a host open one database file**, nor one of the write-ahead logs the engine
  keeps beside a database (`.wal`, `.wal.checkpoint`, `.wal.recovery`, the bundled engine's), however
  their paths are written; a path the database engine may read otherwise than as a file here (a
  database's type, another file system, a URL or its query, the home folder) is refused by name,
  never read as the engine would (Q190, ruled 2026-11-26, "Refuse it by name"). The engine's temporary files,
  which portal keeps in each database's own folder, are shared by two databases in one folder and
  not compared (Q192, open: supervisão asks portal for a folder of each database's own). The
  supervisão file's reference is `docs/binding-schema.md`.
- **The plant model is configuration.** A binding file and an SVG, plain text, written by a person
  or by anything; no export, workbook or vendor project format is read (Q18). The layout's geometry
  is the SVG's, never computed from a plant's data. The layout is drawn in Inkscape (Q25, decided
  2026-11-15) and read as Inkscape saves it, its editor's own elements dropped (its script beside
  a mesh gradient or a hatch among them, Q27, the mesh then showing no fill); a construct
  Inkscape does not write is answered at the reader (refused by name), never by teaching the page
  a new construct. Naming the drawing tool is the architect's decision on the file format, not plant
  content (Q8 keeps the plant's devices, vendors and customers out).
- **Content-agnostic** (Q8): no device, vendor, product or customer named in code, comments, tests,
  fixtures or the built bundle; the sample plants are invented and named for their shape. The
  component test reads every file git holds or could hold under the crate, `web/dist/` included.
  It guards against accidents, not deliberate hiding (Q26, decided 2026-11-15): a name written as an
  editor, a formatter or the build toolchain writes text, a file or a source brought in as cargo,
  the compiler and git work in ordinary use; a name or a file concealed on purpose is outside it.
- **The browser decides nothing.** States, staleness, positions and every panel's numbers are
  computed in Rust and tested there with exact values; the page maps what it receives onto the SVG
  and the panels, and is verified by driving it (`zen-verify`), never by a unit test alone.
- **The page loads its own files alone** (Q23, decided 2026-11-15). The reader asks a drawing's
  pictures to be embedded; the host serves the page under a content policy that lets the browser
  load and run the page's own files alone, and the drawing's own route sandboxed, so nothing a
  drawing points to on another host is loaded or run, whatever its syntax; and no other page may
  show the page, or the drawing, inside a frame (the architect's ruling of 2026-11-15).
- **Every state has a mark and a word** (the design's rule): normal ●, near ■, warn ■, alarm !,
  disabled ▨, stale ◌, selected ◆. A rule names the class and the word ("full", "stopped",
  "fault"); the accent (lavanda `#B9A9E8`, Q22) marks selection, focus and primary actions, never a
  state. Writes are shown gated (the warn colour) wherever they appear, and disabled while the
  session's switch is off.
- **Staleness is judged on the arrival clock.** An object is stale when it has no value yet, when its source
  is away (idle past the project's window, retrying, ended or failed, or waiting again once it has
  delivered, as portal reads a reconnect; a source waiting before its first delivery is not away,
  its health lagging its first value by a refresh), or when the object names a
  freshness bound and no sample came within it. A quiet plant
  storing on change is not stale (Veredas 1's lesson: on-change storage makes a healthy plant look
  dead when staleness reads sample age).
- **Every file is TOML stating `format` and `version`** (Q10, L7), read by core's one header reader
  (`veredas_core::schema`); a misspelled key refused; an unknown version refused.
- **Fixture first: the bench is the plant.** Every clause is proven against portal sessions fed by
  `veredas-maquinar` (its OPC UA server, its log emitters) and by stamped logs the test writes, over
  real sockets and real HTTP; plant motion the layout needs (positions along a loop, levels filling)
  is the bench's first (its OPC tags' `ramp`, C-026).
- **One test file per capability** under `tests/`, so each clause links one file. The files are the
  modules of one program, `tests/suite.rs` (`autotests = false`), which declares each once and the
  shared helpers (`common`) once, each file reaching them by `use crate::common;`: the crate's
  dependency tree is linked once (the practice file, "A crate's tests are one program").
- **Typed errors in library code**, no `unwrap`/`expect` on an I/O path; tests may unwrap.

## Forms: the two files' descriptions (C-055)
Oficina shows the supervisão file and the binding file as forms built from their descriptions
(its C-258), which supervisão generates from its readers' own types by core's mechanism (C-075) and
keeps in `schemas/` (`veredas-supervisao.v1.json`, `veredas-binding.v1.json`), regenerated and
compared by `tests/description.rs`. A type's or a field's doc comment is the form's text for the
person who edits the file; a developer's note goes in a plain comment. A change to a raw type is a
change to its file: `VEREDAS_FORMS_WRITE=1 cargo nextest run -p veredas-supervisao --test
suite -E 'test(/^description::/)'` writes it again, committed with the type.
- **The panels, by shape (a)** (decided 2026-12-09, by the long-term effect): the reader keeps
  taking a panel by hand on its `kind`, its refusals naming the dashboard and the panel (C-048); a
  schema-only `PanelShape` states the shape for the form, one of eight closed tables each with its
  one word, and the description test holds its words and the reader's equal both ways (the
  reader's own refusal of an unknown kind lists its kinds). Reading the panels as a serde enum
  tagged by `kind` would make one source of the two, at the price of those refusals and of a change
  to core's mechanism; not taken.
- **`session` without its default** (decided 2026-12-09): the form says what the reader takes, the
  sessions required, at least one; a file with no `session` is refused by the TOML reader as the
  key it misses, an empty list still by the reader's own words.
- **What a description cannot say**, the list Oficina's form points to (its reader's refusal the
  judge, C-048):
  - The supervisão file: `bind` parses as an address and a port; a session's name is a lowercase
    letter or digit, then lowercase letters, digits or `-`, and unique; `project` and `binding` are
    not blank and are paths against the file's folder, the project loaded by portal's reader and the
    binding against that project; no two sessions open one database or record file, nor one the
    engine keeps beside them; a path the engine may read otherwise is refused by name.
  - The binding file, rules after reading: an object's id is an ASCII letter, then letters, digits,
    `-`, `_` or `.`, not `app` nor `sv-*`, unique whatever the case; `level` and `move` need a
    numeric series, `move` a `path` and a layout, and a `path` only on a marker (`show = "move"`);
    a `range` is finite, low below high; a rule holds exactly one comparison, its numbers finite; a
    `target` (a value tile's, bars'), a trend's limit and a tick are finite numbers; a `key` only on
    a numeric series; an action's label, a dashboard's name, a column's name and the layout's path
    are not blank (stated not empty; all spaces the reader refuses), a dashboard's name unique; a
    span within the dashboard's columns; a trend's limit exactly one of above or below; a trend's,
    bars', a timeline's and levels' objects numeric, a timeline's with no rule over another
    series; cells' spread above 0 and its `value` column numeric; a column's rule naming no
    `source`, `series` or `key`; a sort column among the listed columns; words read trimmed
    (`show`, `state`) wider than the description's one form. This list is kept by review against
    the reader's refusals (a test compares no prose with them).
  - The binding file, references: to the project, through the session (sources and their series,
    tables and their columns, an action's OPC source and its writable tag); to the layout, an SVG
    (object ids and `path` as element ids, with the element rules); to the file's own entries
    (`headline`, a panel's `object` and `objects`, with `prefix*`, name objects).

## What it absorbs from Veredas 1
Read for this plan (read only): Veredas 1's `crates/veredas-supervisao` (server, proxy, project,
wizard, the model compiler), `supervisao/` (the TypeScript frontend), `dashboard/` (the gateway's
dashboard), and its `docs/supervisao-plan.md`.

| Veredas 1 | Veredas 2 | Why |
|---|---|---|
| the server's shape (axum, the embedded `dist/`, the model route) | `host`, `web` | one executable serving the page and its data |
| `proxy.rs` (a hand-rolled HTTP pass-through to the gateway, one whitelisted POST) | not carried (Q19), then answered by portal's own pass-through (Q31 entry 22, C-105) | each session is its project's shared instance; the host passes the instance's routes it lists as they came, so its writes are portal's own routes |
| `project.rs` (seven JSON files under `supervisao/`), `prefs.rs`, the launcher-file registration | `config` (the supervisão file), `binding` | one TOML host file and one TOML binding file per session; no per-user preferences file, no registry entries |
| `model/*` export readers, `genrules.rs`, `origins.rs`, `registry::type_dir_for`, the vendor half of `compile.rs`, the drawing correlation | not carried (Q18) | parsing one company's exports is not suite code, nor beside it |
| the model's ideas: stable object IDs, provenance shown, unknown shown as absence, a report with stable codes | `binding`'s checks | a refused binding names its place; an object never bound shows no value, never a guess |
| `live.ts` (frames folded into a last-value map, primed from the listing, health polled) | `feed` (in Rust) | the same feed, evaluated where it can be tested exactly |
| `colours.ts` (condition apart from colour, dropped on stale) | `feed` states, the design's vocabulary | a class with a mark and a word; stale overrides colour |
| `strips.ts` (SVG generated from the model, mutated, never rebuilt) | `web` layout view | the SVG is the operator's file; it is bound, never generated; mutated, never rebuilt |
| the drawer and popup (selected object, live words, documents) | the side panel | the selected object, its value, its sparkline, its gated writes |
| `threed/` (a Canvas2D orthographic renderer of bodies built in code) | later, as glTF (Q21) | the 3D view draws assets the binding points to |
| the wizard (build mode, placements, overrides, bindings) | later (browser editing) | the binding file is the editor for now |
| `dashboard/` (panels `line`, `bar`, `series`, `table`, `stat`, `button`, `input`; a layout JSON posted to the gateway; uPlot; the time span) | `panel` and the dashboards view | panels are TOML in the binding file and their numbers are computed in Rust; the charts are drawn as plain SVG; the `button`/`input` writes are the objects' declared actions |
| the dashboard's layout endpoint (`/api/layout`) and command sequencer | not carried | portal carries neither; a dashboard is the binding file's |

## The web interface
- `web/` holds the TypeScript sources, `index.html`, `package.json`, the vite and TypeScript
  configuration, and `dist/`, the built bundle, committed. The build writes fixed names
  (`dist/index.html`, `dist/assets/app.js`, `dist/assets/app.css`) and two hashes (line endings
  normalised): `dist/source.hash` over every source the bundle is built from, `dist/output.hash`
  over the three files as written; the crate compiles the three files in with `include_str!`, so
  no embedding crate and no build script is needed. The hashes are written once the bundle is on
  disk, never by a failed build.
- The build reads nothing beside its sources (no `.env`, no `public/`, no PostCSS file; a module,
  or a file a stylesheet pulls in, outside `src/`, the hashed files and `node_modules/` refused)
  and emits the three files alone (a second chunk or an asset refused, none inlined):
  `vite.config.ts` holds the guards, and the component test holds `vite.config.ts` word for word.
  The hashes are over bytes (CR LF read as LF), so a source that is not text counts byte for byte.
- The component test recomputes both hashes, the first from the sources in the tree, the second
  from the page compiled in, and holds every file under the crate to Rust, a hashed source or the
  page: an edit to `web/src` without a rebuild, a page edited by hand, or a new file the build
  could read is red on every machine, Node or not.
- Node and npm are needed only to change the page (`npm ci`, `npm run build` in `web/`); the crate,
  its tests and CI never run them. `web/node_modules/` is never committed.
- The tests run the page itself in a headless Chromium (Edge on Windows, Chrome or Chromium
  elsewhere, the one `VEREDAS_BROWSER` names first), driven over the DevTools protocol through a
  WebSocket the tests write in a few lines, and read back what it drew. The suite needs that
  browser as it needs a socket: a missing one fails, never skips. GitHub's Ubuntu runner carries
  Chrome.
- The page is claimed in Chromium (`docs/questions.md` Q48, ruled 2026-11-26, "chromium is
  sufficient"): the engine the tests drive and the tester machine ships. What it does in another
  engine is outside the claim, and so is a refute round's finding that needs one (the markers the
  architect found off their path in Firefox on 2026-11-26 among it; in Chrome for Testing they
  were right).
- What the page adds to the drawing for an object carries the object's id in `data-for` (a
  marker's tag its key in `data-key`), so the drawing is read by id, as it is bound.
- The charts are SVG drawn by the page's own code: the objects are small and specific (dashed
  limits, breach dots, state bars, distributions on one scale), and a chart library would be one
  more thing in the bundle to keep content-agnostic.

## Module map
```
veredas_supervisao
  config      the supervisão file (veredas-supervisao v1): bind, sessions (name, project, binding)
  binding     the binding file (veredas-binding v1): objects, rules, layout, headline, dashboards;
              checked against the project and the SVG
  svg         the layout asset read as XML: its element ids, the geometry elements a marker can follow
  state       the state vocabulary and the rules: a value into a class, a mark and a word
  feed        a session's objects live: values from portal's frames and caches, states, staleness,
              markers along paths; a snapshot and a stream
  panel       the dashboards' panels computed from the session's store
  host        sessions started from the supervisão file, served side by side under /s/<name>/
  web         the embedded page (index.html, app.js, app.css) and its source hash
  main.rs     veredas-supervisao <supervisao.toml> [--check]
web/          the page: TypeScript sources, vite configuration, dist/ committed
```

Routes (all under one address; `<name>` a session):

| Route | What |
|---|---|
| `GET /` | the page (it lists the sessions and opens the first) |
| `GET /assets/app.js`, `/assets/app.css` | the page's bundle |
| `GET /api/sessions` | the sessions: name, title, path |
| `GET /s/<name>/` | the page, opened on that session |
| `GET /s/<name>/binding` | the binding as the page needs it (objects, headline, dashboards, the layout's name) |
| `GET /s/<name>/layout.svg` | the SVG asset, as written |
| `GET /s/<name>/objects` | the object feed: an SSE stream, a snapshot then changes, the session's switch and health |
| `GET /s/<name>/objects.json` | the object feed's snapshot |
| `GET /s/<name>/dashboard/<index>` | a dashboard's panels, computed (`to` optional: the window's right edge on the store's axis) |
| `/s/<name>/portal/...` | the session's instance's routes the host lists (`host::PASSED`), passed through as they came (portal's C-105); another path 404, a listed path asked with another method 405 |

## Phases
1. **The plan and the files.** This plan, `docs/binding-schema.md` (the supervisão file and the
   binding file, each worked example loaded by its test), Q18–Q21 recorded, P-008 promoted.
2. **The crate and the host.** `crates/veredas-supervisao` at `2.0.0-alpha.1`, listed; the
   component clause (a library and one executable, content-agnostic over every file git holds or
   could hold under it, `dist/` matching its sources, core and portal alone); the host starting
   sessions from the supervisão file and serving each under its name, portal's surface nested
   (since the join, each session its project's shared instance, its surface passed through);
   several side by side.
3. **The bench's motion.** The OPC server's `ramp` (C-026 grows): a value stepping through a range
   on an interval and wrapping, for markers that move and levels that fill.
4. **The object feed.** States, staleness, markers, against a session fed by the bench and by a
   log the test writes.
5. **The 2D layout.** The page binds the SVG by object ID: states with a mark and a word, levels,
   markers moving, the side panel, the attention list, the alarm strip; verified in the browser.
6. **The dashboards.** Every panel kind computed exactly in Rust and drawn by the page; verified
   in the browser.
7. **Tables and series.** The views over portal's REST (nested, then passed through since the
   join).
8. **Writes, gated.** Actions declared in the binding, shown gated and disabled while the switch
   is off, refused 403 through portal's surface on the wire with nothing reaching the plant; armed
   by the project, landing at the bench.
9. **Later:** the 3D view (Q21), browser editing, live reload of the binding file.

Each phase ends with `cargo nextest run --workspace` green bare, `cargo test -p leis` green, and
its clauses recorded, refuted and verified. Push at the end of a phase green end to end.

## The ready line for a program (C-057)
Oficina opens supervisão's pages as its tabs (its C-256). It starts the host for a project, a
supervisão file it writes, and needs to know where the host serves, in a form a program reads
rather than the lines a person reads. With `--ready json` (before or after the file), standard
output holds one line and nothing else, printed once the address is held and every session has
started, so a request to it is answered. The line is one JSON object, its keys in this order. For
the file `bind = "127.0.0.1:8902"` with the worked example's one session:

```json
{"format":"veredas-supervisao-ready","version":1,"address":"http://127.0.0.1:8902/","sessions":[{"name":"loop","title":"The loop","path":"/s/loop/"}]}
```

- `format` is always `"veredas-supervisao-ready"` and `version` is `1`. A reader refuses a format
  or a version it does not know, and a later version of the line changes `version`.
- `address` is where the host serves, `http://<address>:<port>/`: the port the system chose when
  the file says `0`, and an IPv6 address in brackets.
- `sessions` lists each session in the file's order: its `name`, its binding's `title`, and its
  `path`, `/s/<name>/`. It is the same list `/api/sessions` serves. A quote, a control character, a
  line break, or one of Unicode's line or paragraph separators in a title is escaped, so the line
  stays one however a reader splits it.
- A program reads up to the line's one line break, because a long line may arrive in more than one
  read. A reader gone before the line (its end of standard output closed) makes the write fail.
  The host then stops its sessions, says why on standard error and exits 74 (sysexits' I/O error).
  The same holds for the lines a person reads, and for `--check`'s plan, where no host has
  started. Every reason goes to standard error through a write whose own failure is dropped, so the
  exit status (74, 64 or 2) holds even when standard error's reader is gone too, as with `2>&1`
  into a reader that left; the reason is then lost. An IPv6 address with a zone (`%`) is written as Rust writes it, and some URL readers refuse
  that form.
- A host that does not start writes nothing on standard output: its reason goes to standard error,
  with exit status 2, as without the flag. A `--ready` with any other word, or beside `--check`, is
  a usage error (exit 64). An argument that starts with `--` is a flag, whatever follows, even what
  is no UTF-8, and any other is the file's name.
- Without the flag, the lines a person reads are unchanged. Either way the host serves until its
  standard input closes.

Each view's address is served already, so Oficina builds to one page per session. The session's
page is the address followed by its `path`, and its views are its `#layout`, `#dashboards/<n>`,
`#tables`, `#series` and `#alarms`, each proven by its own clause: C-051 the layout and the alarms,
C-052 the dashboards, C-053 the tables and the series. The pages refuse a frame (`frame-ancestors 'none'`), so Oficina
opens them as top-level pages.

## A host found, not started twice (design, 2026-12-10; nothing built before the architect rules Q373)
The tester machine runs the host as a service (`veredas-supervisao.service`, `User=` the desktop's
user) on `~/planta/supervisao.toml`, bound to `0.0.0.0:8902`. Oficina's Pages pane starts a host
on that same file and finds the address in use: the second start exits 2, `cannot bind`. The
lasting answer recommended to the architect is that a host is found, not started twice, as portal's
instance is (portal's plan, "The shared instance"). This is what that would be, built on the same
rules so the suite has one way to find a running process.

**Where the rendezvous lives.** In `<home>/.local/state/veredas/supervisao/` (0700), the home being
the process's own whatever the environment says of a runtime folder: portal's rule, for portal's
reason (a system unit run as a user has no `$XDG_RUNTIME_DIR`, and `/run/user/<uid>` is removed at
the last logout). The service and Oficina, both the desktop's user, meet there. A host's files are
named by the first 32 hexadecimal digits of SHA-256 over the supervisão file's canonical path (made
absolute, read part by part as the drive reads it, each link followed, as C-048 reads a place):
- `<id>.lock` is the lock, std's file lock (`flock` on Linux), taken before anything is bound and
  held for the host's whole life, never renamed;
- `<id>.toml` is the rendezvous, 0600, written whole (to a name of its own, then renamed).

**What the rendezvous holds.** Its format and version first (law L7), then what the ready line
says and what tells this host from another:

```toml
format = "veredas-supervisao-host"
version = 1
pid = 52114
address = "http://0.0.0.0:8902/"
reach = "http://127.0.0.1:8902/"
supervisao_file = "/home/veredas/planta/supervisao.toml"
digest = "<SHA-256 of the supervisão file and every file its sessions read>"
release = "2.0.0-alpha.2"
started_ms = 1796880000000
sessions = [ { name = "loop", title = "The loop", path = "/s/loop/" } ]
```

- `address` is the address bound, as the ready line writes it. `reach` is where a program on this
  machine reaches it: the same address, or the loopback in its family when the bound address is
  unspecified (`0.0.0.0`, `::`).
- `digest` covers the supervisão file and, for each session, its project (with the files portal's
  `Project::referenced_files` names), its binding and its layout, in the file's order. An edit to
  any of them changes it.
- The host answers who it is at `GET /api/host`, with the same fields but `sessions`, so a reader
  tells a live host from a stale file, and this host from another process that took the port.

**Who writes it and who removes it.** The host. It takes the lock first: held, a host runs this
file, so it does what a second start does (below). Then it binds and starts its sessions, writes
the rendezvous, and only then writes its ready line or the lines a person reads. At its stop the
rendezvous is removed first, then the server and the sessions stop, and the lock is released last:
portal's order. A host that dies leaves a stale rendezvous, which is harmless: its lock is free,
nobody answers at its address as this host, and the next host writes over it.

**What a second start on the same file does.** The lock is held, so it binds nothing and starts no
session. It reads the rendezvous and asks `GET /api/host` at `reach`.
- *The host answers with this file, this digest and this release.* With `--ready json`, the second
  start writes that host's ready line with `"started": false` and exits 0 at once, without reading
  standard input: the host is not its to stop. Without the flag (a person, or the service), it says
  which host serves the file (address and pid) and waits for that host to end, then starts its own.
  So the service queues behind a host Oficina started, and takes the file over when that host
  stops: the tester machine's page comes back without a restart.
- *The host answers with another digest* (the file or one it reads was edited since the host read
  them): refused, exit 3, ``a host serves `<file>` as it read it before an edit (pid <n>, <address>):
  stop it to serve the edit``. Never a default join of an old reading, as portal refuses joining an
  edited project unless asked; a `--join-edited` choice is left for the ruling.
- *Another release*: refused the same way, exit 3, naming both releases.
- *Nobody answers as this host while the lock is held* (it is starting, or stopping): the second
  start waits up to 30 s for the rendezvous to name an answering host, then says so and exits 3.

**What Oficina reads.** What it reads today, the ready line, from the executable it starts with
`--ready json`. The line gains one key, so its version becomes 2: `started`, `true` when this
process serves and stops when its standard input closes, `false` when it found a host that is not
its own to stop. Oficina refuses a version it does not know, so the change is announced and Oficina
reads version 2 from the day it is built. Oficina reads no rendezvous itself: supervisão stays the
one reader of its own file.

**How the machine's service fits.** It runs `veredas-supervisao ~/planta/supervisao.toml` (no
flag), as the desktop's user, so its rendezvous is where Oficina's start looks. Started first at
boot, it serves and Oficina finds it. Started while a host Oficina began still serves the file, it
waits and takes over when that host stops. Its `0.0.0.0` bind stays the file's: whoever serves
binds what the file says, and `reach` gives Oficina the loopback.

**How it meets the join.** After the join the host holds no session of its own: each session is a
member of portal's shared instance for its project. The host's rendezvous and portal's are
separate files in separate folders, for separate processes: one host per supervisão file, one
instance per project. A host found means its memberships already stand, and a second start adds no
member. Oficina's own screens join portal's instances as members of their own, beside the host. The
digest's project part is the same reading portal's instance makes, so a project edited under a
running host is refused by both for the same reason.

**What it would change when built.** A new clause of supervisão's block for the rendezvous, the
lock and the second start (C-058, naming C-049, C-057 and portal's C-099). C-057's line goes to
version 2 with `started`. C-049's executable gains the second start's ways and exit 3. Its tests: two
starts on one file, the second's line the first's with `started = false`; an edit refused with exit
3; a stale rendezvous written over; the service's start waiting and taking over; `reach` for an
unspecified bind.

**For the ruling (Q373).** Three choices, with the recommendation first:
1. A second start with `--ready json` finds the host and exits, and without the flag it waits (as
   above), or both find and exit.
2. An edited file is refused (as above), or the found host serves its old reading under a choice of
   the starter's.
3. The line's `started` is in a version 2 of the line (as above), or the line is left alone and
   Oficina reads the rendezvous itself.

## A page left open (C-056)
A tester leaves the page open through a commissioning shift. What holds over hours is measured by
one test, `tests/long_run.rs`. It is ignored by default and run on demand: its length is set by
`VEREDAS_LONG_RUN_MIN` (30 minutes as recorded, hours by hand), and the suite's lock is held for its
whole length, so it runs when the machine is quiet and never in a gate. Its record is committed as
the clause's evidence, made by `cargo test`, so a run of hours has no limit of the runner's. Through
the runner (`--run-ignored`) it is in the group `timed` and ends at its override's 45 minutes. The
run:
- The reference plant is played by the bench at a raised rate. The markers are set 20 times a
  second. The sorter's log adds a keyed line a second, and each key is forgotten six seconds after
  its last sample. The session's store is kept as a window, and its record at a small size limit.
- The events come first. The plant's OPC source stops for a minute (its objects shown stale, then
  fresh), then the host stops and starts on its address under the open page (the feed lost and
  open again, the plant's value drawn anew).
- The host's new session then settles for a quarter of an hour. Then, every minute, the garbage is
  collected and the run samples the page's JS heap, DOM nodes and event listeners, and the host
  process's heap in use (glibc's count) and resident memory, the instance's store's own figure
  (portal's, in the instance's process) printed beside them. Every fifth minute the dashboards are
  drawn, then the layout again.
- Each measure is held to a bound on its slope an hour. The bounds and the run they come from are
  in the clause's evidence.

Until the join the host ran its sessions in its own process, portal's store and ingest beside
supervisão's code, so the process's figures were both components' (each taken less the store's
figure). The run is made again on the joined host, where the page and its harness are the same and
the store is out of the process.

## The join: the host reaches a plant through portal's shared instance (2026-12-09)
The plan's decisions log of 2026-12-09 ("who joins the shared instance, and its write switch",
item 3): the host's every session is the project's shared instance (C-099), joined, as its only
path; no session runs in the host's process, and the host's graph takes portal by `peer` alone (no
store, no engine). The design:
- **Opening** (C-049): each session of the file is `shared::open(project, portal_exe, opts)` under
  the member name `supervisao`, `portal_exe` the `veredas-portal` beside the host's own executable
  (refused by name when absent), the folder of instances the home's (`OpenOptions::dir`, a test's
  own in the tests); an instance running another project's digest is refused by name (no
  `join_edited`). The membership is held for the host's life; its stop is leaving, every session's,
  and an instance the host started stops on its own when its last member leaves.
- **Portal's surface under `/s/<name>/portal/`** (C-049, C-053, C-054): the session's interface,
  the routes of portal's `serve::router` by method and path (`host::PASSED`, held to portal's
  source by C-049's test), each request passed to the instance as it came (method, path and query,
  body, and of its headers those a reader needs: `accept`, `content-type`, `cache-control`,
  `last-event-id`; never an `Origin`, which the instance refuses, nor a cookie), a body up to
  `host::PASS_BODY` (256 KiB, four times portal's limit, so the instance judges every body it may
  and its own 413 comes back; one over it the host's own 413 in portal's error form, naming the
  session: a larger body is not sent, since an instance that answers before reading, its switch
  off, closes on the rest and the client's write would break), the token added
  by the client, the answer passed back as it came (status, headers, the body piece by piece, a
  stream as a stream); a path passed with another method a 405 naming the methods it takes, and
  every other path a 404 from the host, the instance's own routes (its SQL, about, members' and
  arming routes) among them, never passed. A list of what passes, not of what does not: a route
  portal adds to its instance is not reached until it is listed here. The page's reads (tables,
  series) and its writes (posted to the instance's write route, through its one switch) go
  through it; the host never arms.
- **The object feed** (C-050): the instance's event stream (numeric samples, keyed) and its
  snapshot (each source's health, polled); the latest value of a series the stream does not carry
  (text, time) read from the instance's listing, polled; a keyed series' keys seen within their
  forget window read at join and after a lag from the samples table; arrival stamped by the host on
  receipt. The instance away is every object stale, as a source away is.
- **The dashboards** (C-052): every panel computed in Rust from the instance's windowed reads
  (series windows, table pages and charts), never its SQL route.
- **The files** (C-048): what a session's project states of its store and recording is the
  instance's starter's; the host's comparison of two sessions' database files stands for sessions
  of one file, whose instances each open their own.
- **The component** (C-047): portal by `peer` alone.

The code moves as one change (the host, the feed, the dashboards and the pass-through read one
instance; no step leaves a session in the process), and every clause it reaches goes back through
its rounds in the order of the log: C-049, C-050, C-052, C-053, C-054, C-048, C-047. Then C-056, a
page left open, on the joined host.

Asked of portal (through the orchestrator, 2026-12-09): a raw pass-through on its peer client,
`PeerClient` forwarding one request with the token and handing back the answer as it came, a
stream as a stream. Supervisão's sources dial no socket of their own (C-054's reading), and a client
of hyper's would move the engine's build (portal's traps), so the pass-through is portal's to give;
everything else the host needs, the client already reads.

## Decided in the briefing of November 2026, not built
The architect's decisions of 13 to 15 November 2026 that touch supervisão
(`docs/oficina-plan.md`); status P-021.
- **It stays web.** The browser still decides nothing and there are no scripts: the architect was
  restating the border, not relaxing it. Oficina embeds its pages as tabs.
- **Colour, size, position and visibility become expressions of values**, in the binding file's
  rules, computed and tested in Rust. A colour expression resolves to a state class, which brings
  its mark and word, or to a declared scale with a legend; the syntax palette's green for strings
  moves with the number colour (Q31 entry 24, ruled 2026-11-25, "(b) A class or a declared scale").
- **Edit mode gets a behaviour editor.** The binding file gains object types: a type holds the
  behaviour and objects may override it. Applying is either to all objects of a type, or to the
  selected objects, where the first selected is the master and only compatible parameters are
  applied.
- **Translatable from day one**, the interface alone.
- **Green means a good state** (`docs/questions.md` Q22, reversed on 2026-11-15), and "good" is
  the colour of the normal class, no class of its own (Q45 K12, ruled 2026-11-25, "The colour of
  normal"): the normal state takes green when it is built. The other half of Q22 is built: the
  accent moved from green to lavanda `#B9A9E8` on 2026-11-19 (C-051), after the architect's
  "lavanda is important" that day.
- **One portal instance for a host that runs both** (Q31 entry 22, ruled 2026-11-25, the
  architect's own words "if oficina and supervisao run on the same host they share one portal
  instance", then "Whichever comes first"): the first of Oficina and supervisão to need a project
  starts its instance, the other finds it running and joins, and it stops when the last one
  leaves; Oficina's SQL reaches a running store through a read-only route in portal. This amends
  Q19 for such a host. Portal's side is on main (C-099); supervisão's host joins it as its only
  path (built 2026-12-12; its clauses back through their rounds in the order C-049, C-050, C-052,
  C-053, C-054, C-048, C-047; the plan's decisions log, 2026-12-09, "who joins the shared instance,
  and its write switch"): the host's sessions are the instance's, its switch the instance's one.
- **A token for the web** (Q31 entry 33, ruled 2026-11-25, "(c) Both; token alone for the web",
  answering Q29 and P-014's two items): a random token per session, handed over SSH and required
  on every request, with Host and Origin checks, for portal and supervisão. Not built before
  portal's side exists; until then C-054 keeps a write posted by another site's page as a stated
  limit.
- **Text from outside is always plain text** (Q31 entry 34, ruled 2026-11-25, "Yes, the whole
  rule"): a name or a value from a device, a log or a file is shown as text, never as markup; the
  interface reads the structured state, never parsed state text; a CSV export, when there is one,
  neutralises formula cells.
- **A light theme joins the list** (Q31 entry 43, ruled 2026-11-26, "A light theme joins the
  list"): it is the suite's interfaces', and reaches the page when the shared look gains it,
  nothing built before then. Colour blindness is answered by the mark-and-word rule the page keeps
  (a state's mark and word beside its colour); the outline keeps its colour ("Outline becomes
  #7A7399" not chosen).
- **Each component's role as a subtitle** (Q31 minor 54, ruled 2026-11-26, "Yes, subtitle and
  aliases"): the top bar shows supervisão's role under its name, in the interface's language; the
  command palette's unaccented and English aliases are Oficina's. Built with the shared look's
  subtitle.
- **A linked CSV read both ways** (`docs/questions.md` Q131, ruled 2026-11-25, "Show both, operator
  picks"): a file that fits two dialects comes from portal with both readings and their first rows,
  and a page shows them for the operator to pick, the pick written into the view. Whether that page
  is supervisão's or Oficina's waits on the shape of portal's call.

## The member's tools (outside the repository)
Kept in `~/.cache/veredas/supervisao-tools/`, where a reboot leaves them (the scratchpad is a tmpfs):
- `push-round.sh <log>`: rebases onto `origin/main`, builds supervisão's and the laws' tests by
  package (a first build of the engine behind its lock), runs them by the gate in two passes
  (`tools/gate.sh -p leis -p veredas-supervisao`, C-300: the browser tests behind the suite lock,
  the rest free), pushes, and runs them again when `main` moved into what supervisão builds before
  the push.
- `push-records.sh`: pushes commits that hold no code (run records, evidence, residuals) without
  the suite, rebased onto `origin/main`; a rebase that meets a conflict is aborted and its files
  named, never left half done.
- `mutrunner-own.cjs <list.json> [prefix...]`: applies each mutant of a list alone in this
  checkout (one file or several, one edit or several), rebuilds the page for a page mutant, runs
  the clause's own test files, restores every file from its saved bytes, and keeps each mutant's
  full output beside the list.
- `briefs/make.cjs`: writes a refute critic's brief for a clause and round from its rulings, what
  moved since the last round, its test files, its command and its code; the critic works in the one
  scratch tree `~/.cache/veredas/supervisao-refute/wt` with its build folder beside it.

## Traps
Recorded as the port meets them. Carried from Veredas 1's supervision app, where they apply here:

- **Staleness by sample age makes a quiet plant look dead.** Storage on change sends nothing while
  nothing changes; judge staleness by the source's health on the arrival clock, and drop the colour
  of a stale object rather than hold it.
- **Mutate, never rebuild, the SVG.** Rebuilding the layout on every frame loses the selection and
  the zoom and costs a frame per update; the page binds the elements once and changes attributes.
- **Priming at scale freezes a page.** The feed is seeded from portal's series cache on the server,
  never by the browser walking every series.
- **Naming literals shared across components must be pinned by tests, or nothing lights up.** A
  binding's sources and writable tags are checked against the project when it loads.
- **Scope creep in 3D**, and the pressure to make a screen look complete: a screen shows what its
  bindings carry, and an unbound object shows no value.

Met during the port:

- **Waiting is also a reconnect.** Portal reads an OPC source reconnecting and a channel whose peer
  left as waiting, the state of a source before its first value; staleness reads waiting as away
  only once the source has delivered (C-050, found in the browser with the plant stopped).
- **An arrival is not a change.** Every poll refreshes an object's arrival; a change published on
  it would send every polled object every tick. A change is anything but the arrival (C-050).
- **The health lags the first value** by one refresh (500 ms): an object whose source still reads
  waiting while its value arrived is not stale (C-050).
- **An element replaced between a press and its release loses the click.** The top bar and the side
  panel are built once and updated in place; the attention list is rebuilt only when it changes.
- **A transition is for a step, not a first place.** Markers slid in from the drawing's origin and
  levels grew from empty on load until the first paint was made instant.
- **The workspace's resolve is not a package's.** Once supervisão used portal's default features,
  `cargo metadata` unified them into portal's node and portal's light-build test found the engine;
  a build of one package alone is asked of `cargo tree -p` (C-034).
- **A running demo holds its executable.** Cargo cannot relink a binary a bench or supervisão demo
  is running; stop the demo before recording a clause whose test builds it.
- **Verify a page at the browser pane's own size.** Pointer clicks were mis-mapped under an
  emulated viewport scaled down to fit; screenshots also lag the page by a frame or two, so read
  the page back by script as well.
- **The refute target's path must be short.** The bundled database engine's build overflows
  Windows path lengths under the session's scratch folder; the critic's target lives at
  `%TEMP%\vs-target`, and its first build takes over an hour.
- **A line computes a fill.** A `<line>` (and a straight path with no `fill` written) computes the
  default fill, black, though it paints none: read by its fill alone, the design's conveyors drawn
  as lines 10 wide were not drawn as lines. A shape is drawn as a line when its fill is `none` or
  when it draws no area (Q30, C-051).
- **The desktop app's browser pane can hold a session for days.** A call to open a local file in
  it (2026-11-16) came back fifty hours later, only as the machine woke from standby, and the pane
  shows a local file as a static snapshot, its scripts not run. Probe a page with the headless
  browser the tests drive (`tests/common/browser.rs`) or a node script driving headless Edge or
  Chrome over its DevTools socket, never with a tool that waits on the app's window or on a person.
