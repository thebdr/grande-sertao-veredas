//! C-056: a page left open on a running host, over a run of half an hour (`VEREDAS_LONG_RUN_MIN`,
//! 30 by default; hours by hand), the reference plant played at a raised rate (its markers at 20
//! samples a second, a keyed marker's keys coming and going, one a second), the session's store kept
//! as a window and its record at a small size limit. First the plant's OPC source stopped for a
//! minute, every one of its objects shown stale, then started again, fresh; then the host stopped and
//! started again on its address under the open page, which reconnects and draws the plant's values
//! again; then the plant's source stopped once more, its objects read stale and fresh through the
//! restarted host. Then the host's new session settles (a quarter of an hour) and the run measures: every
//! minute, the garbage collected first, the page's JS heap, DOM nodes and event listeners (the
//! browser's own metrics) and the host's process (this one, the host running in it; its session is
//! the project's shared instance, another process, whose store is portal's, bounded by portal's
//! C-090, its figure printed beside them): its heap in use and its resident memory; each held to a
//! bound on its slope over the samples measured, so a leak fails the run.
//!
//! Ignored by default, run on demand when the machine is quiet, the suite's lock held for its whole
//! length: `flock /tmp/veredas-suite.lock cargo test -p veredas-supervisao --test suite --
//! long_run:: --ignored --nocapture` (the series and the slopes printed, the last lines a record keeps). Linux with glibc alone: the process's memory is read from `/proc` and from glibc's
//! own count of its heap.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use crate::common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use common::browser::Browser;
use common::{append, get, joined, live_example, plant_on, stamp, store_now, write_example};
use serde_json::json;
use veredas_supervisao::host::Host;

/// The run's length in minutes.
fn minutes() -> u64 {
    std::env::var("VEREDAS_LONG_RUN_MIN").ok().and_then(|m| m.parse().ok()).unwrap_or(30)
}

/// A port the system gives now, free again once read.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// This process's resident memory, in bytes.
fn resident() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let kb: f64 = status.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse().ok()).expect("VmRSS");
    kb * 1024.0
}

/// glibc's `struct mallinfo2` (glibc 2.33 on).
#[repr(C)]
struct Mallinfo2 {
    _arena: usize,
    _ordblks: usize,
    _smblks: usize,
    _hblks: usize,
    hblkhd: usize,
    _usmblks: usize,
    _fsmblks: usize,
    uordblks: usize,
    _fordblks: usize,
    _keepcost: usize,
}

unsafe extern "C" {
    fn mallinfo2() -> Mallinfo2;
}

/// This process's heap in use, in bytes, by glibc's own count over every arena (the chunks handed
/// out and the blocks mapped for large ones): what the process holds, apart from the memory the
/// allocator keeps for reuse once freed, which the resident memory counts too.
fn heap_in_use() -> f64 {
    // SAFETY: `mallinfo2` takes nothing and returns a struct of counts by value; the struct above
    // is glibc's, field for field.
    let m = unsafe { mallinfo2() };
    (m.uordblks + m.hblkhd) as f64
}

/// One sample: the minute it was taken at, the page's JS heap used, DOM nodes and event listeners,
/// the host's process (its heap in use, its resident memory), and the instance's store's own figure
/// (the engine's memory in the instance's process, as the session's snapshot gives it), printed.
#[derive(Clone, Copy, Debug)]
struct Sample {
    at_min: f64,
    heap: f64,
    nodes: f64,
    listeners: f64,
    in_use: f64,
    rss: f64,
    store: f64,
}

fn sample(page: &mut Browser, addr: SocketAddr, since: Instant) -> Sample {
    page.call("HeapProfiler.collectGarbage", json!({}));
    let m = page.call("Performance.getMetrics", json!({}));
    let metric = |name: &str| m["metrics"].as_array().unwrap().iter().find(|x| x["name"] == name).and_then(|x| x["value"].as_f64()).unwrap_or_else(|| panic!("no {name} among the page's metrics: {m}"));
    let (status, session) = get(addr, "/s/loop/portal/api/session");
    let store = session["store_bytes"].as_f64().unwrap_or_else(|| panic!("no store figure in the session's snapshot ({status}): {session}"));
    Sample { at_min: since.elapsed().as_secs_f64() / 60.0, heap: metric("JSHeapUsedSize"), nodes: metric("Nodes"), listeners: metric("JSEventListeners"), in_use: heap_in_use(), rss: resident(), store }
}

/// The least-squares slope of `ys` over the samples' minutes, per hour.
fn slope_per_hour(samples: &[Sample], y: impl Fn(&Sample) -> f64) -> f64 {
    let n = samples.len() as f64;
    let (mx, my) = (samples.iter().map(|s| s.at_min).sum::<f64>() / n, samples.iter().map(&y).sum::<f64>() / n);
    let (num, den) = samples.iter().fold((0.0, 0.0), |(num, den), s| (num + (s.at_min - mx) * (y(s) - my), den + (s.at_min - mx).powi(2)));
    num / den * 60.0
}

/// The plant's objects on the layout: their elements carry the state's class (`speed`, the plant's
/// too, is in the headline alone).
const PLANT_OBJECTS: [&str; 6] = ["infeed", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2"];

/// Waits until every one of the plant's objects is stale on the page, or every one fresh, naming
/// those that are not when the time is up.
fn plant_objects_stale(page: &mut Browser, stale: bool, within: Duration) {
    let ids = serde_json::to_string(&PLANT_OBJECTS).unwrap();
    let deadline = Instant::now() + within;
    loop {
        let off = page.eval(&format!("{ids}.filter((id) => document.getElementById(id)?.classList.contains('sv-state-stale') !== {stale}).map((id) => [id, document.getElementById(id)?.getAttribute('class')])"));
        if off.as_array().is_some_and(|a| a.is_empty()) {
            return;
        }
        assert!(Instant::now() < deadline, "waited {within:?} for the plant's objects {}: {off}", if stale { "stale" } else { "fresh" });
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Waits until the page's live mark says its feed open (its state token `on` and its words
/// "● live") or lost (`off`, "○ stopped"), the token read as the class's own (`main.ts` writes
/// `live mono on`: "mono" holds "on", so a substring of the class would read open either way).
fn live_mark(page: &mut Browser, open: bool, within: Duration) {
    let (token, words) = if open { ("on", "● live") } else { ("off", "○ stopped") };
    page.wait_for(&format!("(() => {{ const m = document.querySelector('.live'); return m && m.classList.contains('{token}') && m.textContent.startsWith('{words}') ? true : null; }})()"), within);
}

/// The dashboards drawn (their panels on the page, six seconds of their refresh), then the layout
/// again.
fn visit_dashboards(page: &mut Browser) {
    page.eval("(() => { location.hash = 'dashboards/0'; return true; })()");
    page.wait_for("document.querySelector('.panel') ? true : null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_secs(6));
    page.eval("(() => { location.hash = 'layout'; return true; })()");
    page.wait_for("document.getElementById('outlet-1') ? true : null", Duration::from_secs(20));
}

/// When the plant's source stops (it starts again a minute later), when the host restarts, and
/// when the plant's source stops once more, its objects then followed through the restarted host.
const PLANT_STOP_AT: Duration = Duration::from_secs(2 * 60);
const HOST_RESTART_AT: Duration = Duration::from_secs(5 * 60);
const PLANT_STOP_AGAIN_AT: Duration = Duration::from_secs(7 * 60);
/// The shortest run: its events end by its tenth minute, and a trial measures its last three
/// minutes (four samples), read for its events alone, its slopes being its session's warm-up's.
const SHORTEST: Duration = Duration::from_secs(13 * 60);
/// How long the host's new session settles before the run measures: its heap in use (in process
/// then, less the store's figure) grew over its first quarter hour and then held (a run of 2026-12-09, 18 MB at
/// its start, 26 MB at 14 minutes, 26 to 27 MB from then to 30), so a slope over it would be a
/// warm-up's.
const SETTLE: Duration = Duration::from_secs(15 * 60);

#[test]
#[ignore = "half an hour (VEREDAS_LONG_RUN_MIN), on demand, the suite's lock held: cargo test -p veredas-supervisao --test suite -- long_run:: --ignored --nocapture"]
fn a_page_left_open_holds_its_memory_and_follows_its_plant() {
    let total = Duration::from_secs(minutes() * 60);
    assert!(total >= SHORTEST, "a run of {} minutes at least: its events take the first ten", SHORTEST.as_secs() / 60);
    // A run of half an hour or more settles a quarter of an hour after the restart and measures the
    // rest; a trial measures its last three minutes.
    let measure_from = if total >= HOST_RESTART_AT + SETTLE + Duration::from_secs(10 * 60) { HOST_RESTART_AT + SETTLE } else { total - Duration::from_secs(3 * 60) };
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut bench = Some(plant_on(&dir.path().join("bench"), port));
    let mut ex = live_example(bench.as_ref().unwrap(), false);
    let namespace = bench.as_ref().unwrap().server("plc").unwrap().namespace;
    // A store kept as a window and a record at a small size limit; a keyed marker, its keys forgotten
    // six seconds after their last sample.
    assert!(ex.project.contains("\nstore = \"ram\"\n"));
    ex.project = ex.project.replace("\nstore = \"ram\"\n", "\nstore = { window_s = 120 }\nrecord = { dir = \"../records\", max_mb = 1 }\n");
    ex.project.push_str("\n[[rule]]\nname = \"positions\"\npattern = 'POS item=(?P<item>\\w+) at=(?P<at>[0-9.]+)'\nscope = \"sorter\"\ntypes = { at = \"float\" }\nkey = \"item\"\n");
    ex.binding = ex.binding.replacen("\n[[dashboard]]", "\n[[object]]\nid = \"tracked\"\nlabel = \"Tracked\"\nvalue = { source = \"sorter\", series = \"at\" }\nshow = \"move\"\npath = \"loop\"\nstale_after_ms = 6000\n\n[[dashboard]]", 1);
    ex.svg = ex.svg.replacen("</svg>", "  <circle id=\"tracked\" r=\"4\" />\n</svg>", 1);
    let path = write_example(dir.path(), &ex);
    let mut host = Some(Host::start(joined(&path)).unwrap());
    let addr: SocketAddr = host.as_ref().unwrap().addr();
    // The host's address kept, so it starts again where the page looks for it.
    ex.host = ex.host.replace("bind = \"127.0.0.1:0\"", &format!("bind = \"{addr}\""));
    write_example(dir.path(), &ex);
    let mut page = Browser::open(&format!("http://{addr}/s/loop/#layout"));
    live_mark(&mut page, true, Duration::from_secs(30));
    page.call("Performance.enable", json!({}));
    // The dashboards drawn once before the run: what they keep while hidden (their last panels, so a
    // visit draws at once) is in place before the first sample, not counted as growth. The tables,
    // the series and the alarms keep nothing while hidden (each fetches or renders while shown) and
    // the run does not visit them.
    visit_dashboards(&mut page);
    let sorts = dir.path().join("loop/sorts.log");

    let start = Instant::now();
    let (mut stopped, mut restarted, mut host_restarted) = (false, false, false);
    let (mut stopped_again, mut restarted_again) = (false, false);
    let (mut next_set, mut next_key, mut next_sample) = (start, start, start);
    let mut samples = Vec::new();
    let (mut tick, mut key) = (0u64, 0u64);
    while start.elapsed() < total {
        let now = Instant::now();
        // The plant at 20 samples a second: the markers moving along the loop, the levels breathing.
        if let Some(b) = &bench
            && now >= next_set
        {
            let plc = b.server("plc").unwrap();
            plc.set("p1", ((tick % 200) as f64) / 2.0);
            plc.set("p2", (((tick + 100) % 200) as f64) / 2.0);
            if tick % 20 == 0 {
                plc.set("fill1", 30.0 + (tick / 20 % 40) as f64);
                plc.set("speed", 1.0 + (tick / 20 % 10) as f64 / 10.0);
            }
            tick += 1;
            next_set += Duration::from_millis(50);
        }
        // A new key a second, each said once: keys come and go.
        if now >= next_key {
            append(&sorts, &[format!("{} POS item=K{key} at={}", stamp(store_now()), (key * 7) % 100)]);
            key += 1;
            next_key += Duration::from_secs(1);
        }
        if now >= next_sample {
            samples.push(sample(&mut page, addr, start));
            // Every fifth minute the dashboards drawn and the layout again.
            if samples.len() % 5 == 0 {
                visit_dashboards(&mut page);
            }
            next_sample += Duration::from_secs(60);
        }
        // The plant's source stopped: every one of its objects stale on the page; a minute later
        // started again where the project points: fresh.
        if !stopped && start.elapsed() >= PLANT_STOP_AT {
            bench.take().unwrap().stop();
            plant_objects_stale(&mut page, true, Duration::from_secs(60));
            stopped = true;
        }
        if stopped && !restarted && start.elapsed() >= PLANT_STOP_AT + Duration::from_secs(60) {
            bench = Some(plant_on(&dir.path().join("bench"), port));
            assert_eq!(bench.as_ref().unwrap().server("plc").unwrap().namespace, namespace, "the plant again under its namespace");
            next_set = Instant::now();
            plant_objects_stale(&mut page, false, Duration::from_secs(90));
            restarted = true;
        }
        // The host stopped under the open page (its feed lost), the plant's source stopped while it
        // is down, the host started again on its address with the source away: the feed open again
        // and the six read stale, which the reconnection's snapshot alone carries (they change no
        // more); then the source started again, the six fresh, the plant's value drawn anew.
        if restarted && !host_restarted && start.elapsed() >= HOST_RESTART_AT {
            host.take().unwrap().stop();
            live_mark(&mut page, false, Duration::from_secs(30));
            bench.take().unwrap().stop();
            host = Some(Host::start(joined(&path)).unwrap());
            assert_eq!(host.as_ref().unwrap().addr(), addr, "the host again on its address");
            live_mark(&mut page, true, Duration::from_secs(60));
            plant_objects_stale(&mut page, true, Duration::from_secs(60));
            bench = Some(plant_on(&dir.path().join("bench"), port));
            assert_eq!(bench.as_ref().unwrap().server("plc").unwrap().namespace, namespace, "the plant again under its namespace");
            next_set = Instant::now();
            plant_objects_stale(&mut page, false, Duration::from_secs(90));
            bench.as_ref().unwrap().server("plc").unwrap().set("speed", 6.5);
            page.wait_for("document.body.innerText.includes('6.5') || null", Duration::from_secs(30));
            host_restarted = true;
        }
        // The plant's source stopped once more, after the restart: its objects read stale through
        // the restarted host (the page following its plant, not states it held from before the
        // stop), then fresh when it starts again.
        if host_restarted && !stopped_again && start.elapsed() >= PLANT_STOP_AGAIN_AT {
            bench.take().unwrap().stop();
            plant_objects_stale(&mut page, true, Duration::from_secs(60));
            stopped_again = true;
        }
        if stopped_again && !restarted_again && start.elapsed() >= PLANT_STOP_AGAIN_AT + Duration::from_secs(60) {
            bench = Some(plant_on(&dir.path().join("bench"), port));
            assert_eq!(bench.as_ref().unwrap().server("plc").unwrap().namespace, namespace, "the plant again under its namespace");
            next_set = Instant::now();
            plant_objects_stale(&mut page, false, Duration::from_secs(90));
            restarted_again = true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    samples.push(sample(&mut page, addr, start));
    assert!(stopped && restarted && host_restarted && stopped_again && restarted_again, "every event of the run driven");
    let measured: Vec<Sample> = samples.iter().copied().filter(|s| s.at_min >= measure_from.as_secs_f64() / 60.0).collect();
    assert!(measured.len() >= 3, "samples measured: {samples:?}");
    let slope = |y: fn(&Sample) -> f64| slope_per_hour(&measured, y);
    let (heap, nodes, listeners, in_use, rss, store) = (slope(|s| s.heap), slope(|s| s.nodes), slope(|s| s.listeners), slope(|s| s.in_use), slope(|s| s.rss), slope(|s| s.store));
    // The series on one line and the slopes on the next, the last lines a record keeps.
    let series: Vec<String> = samples.iter().map(|s| format!("{:.2}: {:.0}/{:.0}/{:.0}/{:.0}/{:.0}/{:.0}", s.at_min, s.heap, s.nodes, s.listeners, s.in_use, s.rss, s.store)).collect();
    eprintln!("long run series (minute: JS heap B/nodes/listeners/heap in use B/resident B/the store B): {}", series.join("; "));
    eprintln!(
        "long run, {} minutes, {} samples measured from minute {}: slopes an hour: JS heap {heap:.0} B, nodes {nodes:.1}, listeners {listeners:.1}, heap in use {in_use:.0} B, resident {rss:.0} B; the instance's store {store:.0} B",
        minutes(),
        measured.len(),
        measure_from.as_secs() / 60
    );
    // A trial is read for its events alone: its measured minutes are its new session's warm-up, so
    // its slopes are printed, never judged.
    if measure_from != HOST_RESTART_AT + SETTLE {
        eprintln!("a trial: every event driven; its slopes, its session's warm-up's, are not judged");
        drop(page);
        host.take().unwrap().stop();
        if let Some(b) = bench {
            b.stop();
        }
        return;
    }
    assert!(heap <= HEAP_PER_HOUR, "the page's JS heap grows {heap:.0} B an hour, past {HEAP_PER_HOUR}");
    assert!(nodes <= NODES_PER_HOUR, "the page's DOM nodes grow {nodes:.1} an hour, past {NODES_PER_HOUR}");
    assert!(listeners <= LISTENERS_PER_HOUR, "the page's event listeners grow {listeners:.1} an hour, past {LISTENERS_PER_HOUR}");
    assert!(in_use <= IN_USE_PER_HOUR, "the host's heap in use grows {in_use:.0} B an hour, past {IN_USE_PER_HOUR}");
    assert!(rss <= RSS_PER_HOUR, "the host's resident memory grows {rss:.0} B an hour, past {RSS_PER_HOUR}");
    drop(page);
    host.take().unwrap().stop();
    if let Some(b) = bench {
        b.stop();
    }
}

/// The bounds on the slopes, an hour, each with room over a measured run (the clause's evidence):
/// the page's JS heap 1 MiB, its DOM nodes 240 and its listeners 120 (a node left behind at each of
/// the feed's changes goes far past them; up to twenty left at each dashboard visit, twelve an hour,
/// do not); the host's heap in use 8 MiB, the leak's measure; its resident memory 64 MiB: over the
/// session's first hour it grew while glibc's arenas filled, then held (a two-hour run of
/// 2026-12-09, the session then in the host's process, less the store's figure: 139 MB at 10
/// minutes, 152 MB at 60, 150 to 153 MB from then to 120), so a half hour's window reads the
/// filling, which this bound allows and a leak of the resident memory past it does not pass. Both
/// measured on the host that ran its session in process; the joined host's run is C-056's to make.
const HEAP_PER_HOUR: f64 = 1_048_576.0;
const NODES_PER_HOUR: f64 = 240.0;
const LISTENERS_PER_HOUR: f64 = 120.0;
const IN_USE_PER_HOUR: f64 = 8.0 * 1_048_576.0;
const RSS_PER_HOUR: f64 = 64.0 * 1_048_576.0;
