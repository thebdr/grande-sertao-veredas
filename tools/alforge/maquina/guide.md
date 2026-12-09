# The Veredas tester machine

This machine holds a suite release of Veredas 2, built from the repository by its recipe
(`docs/alforge-plan.md` in the release's docs). Nothing here needs building. Read this page first.

## What runs from the first boot
- **The bench** (`veredas-bancada.service`): `veredas-maquinar` playing two plants from
  `~/planta/bench.toml`, standing in for real controllers and their logs:
  - **the loop**: a controller on OPC UA (`opc.tcp://127.0.0.1:4855/`) whose parcels move along a
    loop and whose outlets fill, and a sorter writing its log;
  - **the conveyor**: a controller `transporte` on OPC UA (`opc.tcp://127.0.0.1:4856/`) with a
    command `cmd` (1 starts the conveyor, 0 stops it), its state, its trunk's conveyors running and
    the scanner's light barrier, and two logs, the scanner's and the outfeed's.

  Every log is written under `~/planta/logs/`.
- **Supervisão** (`veredas-supervisao.service`): the page of the loop, on port 8902 of every
  interface of the machine. The browser opens it at login; from the host it is
  `http://<this machine's address>:8902/`. The plant's writes are off: "Release" is offered and
  portal refuses it.

`systemctl status veredas-bancada veredas-supervisao` shows both; `journalctl -u veredas-supervisao`
shows what each printed. After editing a file of the plant, `sudo systemctl restart
veredas-bancada veredas-supervisao`.

## The first test: the conveyor, from a terminal
The test is in `~/planta/conveyor/`: `conveyor.test` (written in the language of
`docs/test-schema.md`), its function `functions/conveyor.fn`, and `project.toml`, which reads the
conveyor's controller and both its logs. It starts the conveyor, waits for it to run and for a
parcel at the scanner, counts 20 parcels reaching lane S in the outfeed's log, and stops it.

    cd ~/planta/conveyor
    veredas-comissionador run conveyor.test --project project.toml

The first run is refused before anything is sent: the test writes, and every write waits for you.
It lists its three writes (`transporte.cmd := 1`, then `:= 0` twice) and a fingerprint. Read them,
then confirm them by that fingerprint:

    veredas-comissionador run conveyor.test --project project.toml --arm <fingerprint>

Each step is printed as it ends, and the run passes at `summary` with 20 parcels counted. Its record
is kept in `runs/cnv-001/0001/`: `report.toml` (what each step found), `evidence/` (what the
controller and the logs said over the run) and the test as it ran. The next run is `0002`.
`veredas-comissionador check conveyor.test` reads a test without running it.

## Oficina's window
`veredas-oficina ~/planta` opens the plant's folder: the tree of its files, and a file picked there
opened as a form and as text. It is as far as it stands in this release.

## Your own conveyor
Copy the folder (`cp -r ~/planta/conveyor ~/my-conveyor`) and edit its `project.toml`:
- `endpoint_url`: your controller's OPC UA address, `opc.tcp://<address>:<port>/`;
- each tag's `node_id`: the node your controller names for it (the test reads them by their
  `series` name, so the test needs no change while those stay);
- each `[[log]]`'s `file`: where this machine reads your controller's logs (a folder shared with
  the machine, or files copied in).

Keep `writes_armed = false`: each run's writes are confirmed by their fingerprint, as above. Then run
the test from that folder.

## What does not work yet
- The page and a test run each start their own session: the page does not show a test's run as
  it happens, and a run's window cannot be replayed afterwards.
- There is no report screen: a run's record is the files under `runs/`.
- The conveyor here is a stand-in: its logs gain a line every 200 ms whether or not a parcel
  passed, and the test does not feed a line or set the divert (those are on/off tags, which this
  release cannot write yet).
- The page draws the loop, not the conveyor.

## Where things are
- The release: `/opt/veredas/current/` (its executables in `bin/`, on every user's `PATH`; its
  manifest `release.toml`; `SHA256SUMS`, checked at every boot).
- The documents: `/opt/veredas/current/docs/`, the file references (`*-schema.md`) first.
- The plant: `~/planta/`, your own copy; the release's own is `/opt/veredas/current/planta/`.

## Running your own
Each executable reads its file and runs until its standard input closes (Ctrl+D in a terminal):
`veredas-maquinar <bench.toml>`, `veredas-portal <project.toml>`, `veredas-supervisao
<supervisao.toml>`; `--check` reads a file and prints its plan without starting anything.
