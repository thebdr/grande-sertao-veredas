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

`crates/veredas-comissionador/tests/writes.rs` reads this page's JSON blocks and holds the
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
