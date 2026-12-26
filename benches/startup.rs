//! Launch to window shown, and launch to page loaded: median of five runs.
//! Not a true cold start: Windows has already cached the files from disk.

use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const RUNS: usize = 5;

fn run() -> [Duration; 2] {
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_surfast"))
        .arg("data:text/html,<h1>startup</h1>") // no network, so runs are comparable
        .env(
            "WEBVIEW2_USER_DATA_FOLDER",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/startup-profile"),
        )
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    // The page may be loaded before the window shows.
    let mut times = [None; 2];
    while times.contains(&None) {
        let line = lines.next().expect("browser exited early").unwrap();
        let which = ["window", "loaded"].iter().position(|name| *name == line);
        times[which.expect("only these lines")].get_or_insert(start.elapsed());
    }
    child.kill().unwrap();
    child.wait().unwrap();
    // Let the engine's own processes exit, or the next run would reuse them.
    sleep(Duration::from_secs(2));
    times.map(Option::unwrap)
}

fn main() {
    run(); // untimed: the first run creates the profile
    let runs: Vec<_> = (0..RUNS).map(|_| run()).collect();
    for (i, name) in ["window shown", "page loaded"].iter().enumerate() {
        let mut times: Vec<_> = runs.iter().map(|r| r[i]).collect();
        times.sort();
        println!("{name}: median {:.0?}  (all: {times:.0?})", times[RUNS / 2]);
    }
}
