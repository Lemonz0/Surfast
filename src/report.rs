//! Counts what is blocked, for the privacy report on Home. That happens in a thread of its own, so that
//! pages wait neither for the rules nor for the disk. `history` keeps the numbers.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use crate::{
    ads::Rules,
    history::{Blocked, History},
    permission,
};

/// How long to collect requests before they are written down together.
const BATCH: Duration = Duration::from_secs(2);
/// How often to note that nothing was blocked, which tells such a day from one without data.
const IDLE: Duration = Duration::from_secs(60);
/// How many sizes of each kind to remember, and how many it takes for an estimate.
const LATEST: usize = 99;
const LEAST: usize = 5;

pub enum Event {
    /// A request of this page was blocked. Sent once for each, as the engine has no ids for them.
    Blocked {
        url: String,
        page: String,
        /// As for [`crate::ads::Blocker::blocks`].
        kind: &'static str,
    },
    /// Something of this kind was loaded, which took so many bytes, compressed as it was sent.
    Loaded(&'static str, u64),
    /// Forget what was counted since then, in seconds since 1970.
    Forget(i64),
    /// Write down everything now, and then say so.
    Save(Sender<()>),
}

/// Starts to count, and keeps the numbers in `file`, that of the history.
pub fn start(rules: Arc<Rules>, file: PathBuf) -> Sender<Event> {
    let (sender, events) = channel();
    thread::spawn(move || match History::open(&file, false) {
        Ok(history) => count(&events, &history, &rules),
        Err(error) => eprintln!("nothing is counted for the privacy report: {error}"),
    });
    sender
}

pub fn now() -> i64 {
    let now = SystemTime::UNIX_EPOCH.elapsed();
    now.unwrap_or_default().as_secs() as i64
}

fn count(events: &Receiver<Event>, history: &History, rules: &Rules) {
    let mut sizes = Sizes::default();
    let mut new = Vec::new();
    let mut save_at = Instant::now();
    let save = |new: &mut Vec<Blocked>| {
        if new.is_empty() && !rules.can_count() {
            return;
        }
        match history.count(now(), new) {
            Ok(()) => new.clear(),
            // Nothing of it was written, so it can be tried again.
            Err(error) => eprintln!("the privacy report was not saved: {error}"),
        }
    };
    loop {
        match events.recv_timeout(save_at.saturating_duration_since(Instant::now())) {
            Ok(Event::Loaded(kind, bytes)) => sizes.add(kind, bytes),
            Ok(Event::Blocked { url, page, kind }) => {
                let site = permission::site(&page);
                if let (Some(tracker), Some(site)) = (rules.is_tracker(&url, &page, kind), site) {
                    if new.is_empty() {
                        save_at = save_at.min(Instant::now() + BATCH);
                    }
                    new.push(Blocked {
                        at: now(),
                        site,
                        tracker,
                        bytes: sizes.usual(kind),
                    });
                }
            }
            Ok(Event::Forget(since)) => {
                new.clear();
                // Again, as some may have been written since the history was cleared.
                if let Err(error) = history.clear_report(since) {
                    eprintln!("the privacy report was not cleared: {error}");
                }
                // Today counts on.
                save(&mut new);
            }
            Ok(Event::Save(done)) => {
                save(&mut new);
                let _ = done.send(());
            }
            Err(RecvTimeoutError::Timeout) => {
                save(&mut new);
                save_at = Instant::now() + IDLE;
            }
            Err(RecvTimeoutError::Disconnected) => return save(&mut new),
        }
    }
}

/// The latest sizes of what was loaded, by kind. Only in memory.
#[derive(Default)]
struct Sizes(HashMap<&'static str, VecDeque<u64>>);

impl Sizes {
    fn add(&mut self, kind: &'static str, bytes: u64) {
        let latest = self.0.entry(kind).or_default();
        if latest.len() == LATEST {
            latest.pop_front();
        }
        latest.push_back(bytes);
    }

    /// The size in the middle, which a few huge files do not change. `None` if too little is known.
    fn usual(&self, kind: &str) -> Option<u64> {
        let mut sizes = Vec::from(self.0.get(kind)?.clone());
        sizes.sort_unstable();
        (sizes.len() >= LEAST).then(|| sizes[sizes.len() / 2])
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn estimates_come_from_what_was_loaded() {
        let mut sizes = Sizes::default();
        for bytes in [10, 30, 9_000_000, 20] {
            sizes.add("script", bytes);
        }
        assert_eq!(sizes.usual("script"), None, "too few");
        sizes.add("script", 40);
        assert_eq!(sizes.usual("script"), Some(30));
        assert_eq!(sizes.usual("image"), None, "another kind");
        for _ in 0..LATEST {
            sizes.add("script", 7);
        }
        assert_eq!(sizes.usual("script"), Some(7), "the old ones are gone");
        assert_eq!(sizes.0["script"].len(), LATEST);
    }

    #[test]
    fn counts_each_request_once() {
        let rules = Rules::of(
            "||ads.example^\n",
            "||tracker.example^\n||ads.example/both\n",
        );
        let page = || "https://www.news.example/story?q=secret".to_string();
        let blocked = |url: &str| Event::Blocked {
            url: url.into(),
            page: page(),
            kind: "script",
        };
        let run = |all: Vec<Event>, history: &History| {
            let (sender, events) = channel();
            for event in all {
                sender.send(event).unwrap();
            }
            drop(sender);
            count(&events, history, &rules);
        };
        // The last day, and the sites.
        let today = |history: &History| {
            let json = history.report(now()).unwrap();
            let (days, sites) = json.split_once(r#"],"sites":"#).unwrap();
            let (_, last) = days.rsplit_once('[').unwrap();
            let (_, numbers) = last.split_once(',').unwrap();
            format!("{numbers}{sites}")
        };

        let history = History::open(Path::new(":memory:"), false).unwrap();
        let mut all = vec![blocked("https://ads.example/early.js")];
        all.extend((0..LEAST).map(|_| Event::Loaded("script", 1000)));
        all.push(blocked("https://ads.example/ad.js"));
        all.push(blocked("https://tracker.example/t.js"));
        all.push(blocked("https://ads.example/both.js"));
        run(all, &history);
        assert_eq!(
            today(&history),
            r#"2,2,3000,1]{"30":1,"7":1}}"#,
            "one had no estimate, and both lists make it a tracker"
        );

        run(
            vec![blocked("https://ads.example/x"), Event::Forget(0)],
            &history,
        );
        assert_eq!(today(&history), r#"0,0,0,0]{"30":0,"7":0}}"#);
    }
}
