//! Decides which requests of pages are for ads or trackers, and what to hide in pages, by the rules
//! of EasyList and EasyPrivacy.

use std::{
    cell::{OnceCell, RefCell},
    error::Error,
    fs,
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread::{self, Thread},
    time::Duration,
};

use adblock::{Engine, lists::FilterSet, request::Request};

use crate::{
    address,
    report::{self, Event},
    settings::Settings,
    system,
};

/// The last one is the one for trackers.
const LISTS: [&str; 2] = [
    "https://easylist.to/easylist/easylist.txt",
    "https://easylist.to/easylist/easyprivacy.txt",
];
/// As the lists ask for.
const MAX_AGE: Duration = Duration::from_secs(4 * 24 * 60 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct Rules {
    /// `None` until they are loaded.
    engine: RwLock<Option<Engine>>,
    /// Those of EasyPrivacy alone. They do not decide what is blocked, but tell trackers from ads.
    trackers: RwLock<Option<Engine>>,
    /// Whether to keep them up to date.
    on: AtomicBool,
}

#[derive(Default)]
pub struct Blocker {
    rules: Arc<Rules>,
    /// Loads and updates the rules.
    updater: OnceCell<Thread>,
    settings: RefCell<Settings>,
    /// Counts for the privacy report.
    counter: OnceCell<Sender<Event>>,
}

impl Blocker {
    /// Counts what is blocked from now on, in the file of the history. Not for private windows.
    pub fn count_in(&self, file: impl FnOnce() -> Option<PathBuf>) {
        if self.counter.get().is_none()
            && let Some(file) = file()
        {
            let _ = self.counter.set(report::start(self.rules.clone(), file));
        }
    }

    /// Does nothing if nothing is counted.
    pub fn tell(&self, event: Event) {
        if let Some(counter) = self.counter.get() {
            let _ = counter.send(event);
        }
    }

    /// Waits until what was counted is written down, as the browser is about to end.
    pub fn save_counts(&self) {
        let (done, saved) = channel();
        self.tell(Event::Save(done));
        let _ = saved.recv_timeout(Duration::from_secs(1));
    }

    /// Uses these settings from now on. The rules are kept in `file`.
    pub fn follow(&self, settings: &Settings, file: impl FnOnce() -> Option<PathBuf>) {
        let on = settings.is("ads", "block");
        self.settings.replace(settings.clone());
        self.rules.on.store(on, Ordering::Relaxed);
        if !on {
            return;
        }
        if let Some(updater) = self.updater.get() {
            updater.unpark();
        } else if let Some(file) = file() {
            let rules = self.rules.clone();
            let updater = thread::spawn(move || rules.keep_up_to_date(&file));
            let _ = self.updater.set(updater.thread().clone());
        }
    }

    /// Whether ads are blocked on this page. `None` if that is off, or the page is not of a site.
    pub fn works_on(&self, page: &str) -> Option<bool> {
        let settings = self.settings.borrow();
        let url = address::site(page).filter(|_| settings.is("ads", "block"))?;
        Some(!settings.lists("ads-allowed", url.host_str()?))
    }

    /// Whether to block a request of this page. `kind` is what it is for, as the lists call it.
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        // The cookie question of Google does not accept any answer if it can't send its own log.
        if page.starts_with("https://consent.google.com/")
            && url.starts_with("https://play.google.com/log?")
        {
            return false;
        }
        self.with_rules(page, |engine| {
            let request = Request::new(url, page, kind, "").ok()?;
            Some(engine.check_network_request(&request).should_block())
        }) == Some(true)
    }

    /// The style rules that hide ads on this page, and whether more depend on its classes and ids,
    /// see [`Blocker::hides_too`].
    pub fn hides(&self, page: &str) -> Option<(String, bool)> {
        self.with_rules(page, |engine| {
            let found = engine.url_cosmetic_resources(page);
            Some((css(found.hide_selectors), !found.generichide))
        })
    }

    /// The style rules for these classes and ids, one on each line, starting with `.` or `#`.
    pub fn hides_too(&self, page: &str, names: &str) -> Option<String> {
        let all = |start: char| names.lines().filter_map(move |n| n.strip_prefix(start));
        self.with_rules(page, |engine| {
            let not = engine.url_cosmetic_resources(page).exceptions;
            let found = engine.hidden_class_id_selectors(all('.'), all('#'), &not);
            Some(css(found)).filter(|css| !css.is_empty())
        })
    }

    fn with_rules<T>(&self, page: &str, f: impl FnOnce(&Engine) -> Option<T>) -> Option<T> {
        self.works_on(page).filter(|works| *works)?;
        f(self.rules.engine.read().ok()?.as_ref()?)
    }
}

/// One rule for each selector, as the engine drops a whole rule if it does not know a part of it.
fn css(selectors: impl IntoIterator<Item = String>) -> String {
    let rule = |selector| format!("{selector}{{display:none!important}}");
    selectors.into_iter().map(rule).collect()
}

/// Where the rules that tell trackers from ads are kept, next to all rules in `file`.
fn trackers(file: &Path) -> PathBuf {
    file.with_file_name("trackers.dat")
}

fn load(file: PathBuf) -> Option<Engine> {
    let mut engine = Engine::default();
    let kept = fs::read(file).ok()?;
    // Fails also after an update of the library, and then they are fetched again.
    engine.deserialize(&kept).ok().map(|()| engine)
}

impl Rules {
    /// Whether what is blocked can be counted: blocking is on, and all rules are there.
    pub fn can_count(&self) -> bool {
        let there = |rules: &RwLock<Option<Engine>>| rules.read().is_ok_and(|r| r.is_some());
        self.on.load(Ordering::Relaxed) && there(&self.engine) && there(&self.trackers)
    }

    /// Whether a blocked request was for a tracker, else it was for an ad. What both lists name is a
    /// tracker. `None` until the rules are loaded.
    pub fn is_tracker(&self, url: &str, page: &str, kind: &str) -> Option<bool> {
        let request = Request::new(url, page, kind, "").ok()?;
        let rules = self.trackers.read().ok()?;
        let found = rules.as_ref()?.check_network_request(&request);
        Some(found.filter.is_some())
    }

    #[cfg(test)]
    pub fn of(ads: &str, privacy: &str) -> Self {
        let rules = Self::default();
        rules.set(
            Some(parse([ads.into(), privacy.into()])),
            Some(parse([privacy.into()])),
        );
        rules.on.store(true, Ordering::Relaxed);
        rules
    }

    fn keep_up_to_date(&self, file: &Path) {
        let (engine, tracks) = (load(file.into()), load(trackers(file)));
        let mut works = engine.is_some() && tracks.is_some();
        self.set(engine, tracks);
        // shortcut: a window only takes over what it fetched itself, others use it from their next start
        loop {
            let age = fs::metadata(file).and_then(|m| m.modified());
            let age = age.ok().and_then(|time| time.elapsed().ok());
            let fresh = works && age.is_some_and(|age| age < MAX_AGE);
            if !fresh && self.on.load(Ordering::Relaxed) {
                match fetch(file) {
                    Ok((engine, tracks)) => {
                        works = true;
                        self.set(Some(engine), Some(tracks));
                    }
                    Err(error) => eprintln!("the block lists were not updated: {error}"),
                }
            }
            thread::park_timeout(CHECK_EVERY);
        }
    }

    /// Keeps the rules it has in place of `None`.
    fn set(&self, engine: Option<Engine>, tracks: Option<Engine>) {
        for (rules, new) in [(&self.engine, engine), (&self.trackers, tracks)] {
            if let (Ok(mut current), Some(new)) = (rules.write(), new) {
                *current = Some(new);
            }
        }
    }
}

/// Fetches the lists and keeps their rules in `file` and [`trackers`], in a form that loads fast.
/// Returns both.
fn fetch(file: &Path) -> Result<(Engine, Engine), Box<dyn Error>> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut texts = Vec::new();
    for url in LISTS {
        let text = system::download(url).map_err(Box::from).and_then(read);
        texts.push(text.map_err(|error: Box<dyn Error>| format!("{url}: {error}"))?);
    }
    let tracks = parse(texts.last().cloned());
    let engine = parse(texts);
    // The age of `file` counts, so it goes last.
    for (rules, file) in [(&tracks, &*trackers(file)), (&engine, file)] {
        // Another window may do the same.
        let part = file.with_extension(process::id().to_string());
        fs::write(&part, rules.serialize())?;
        fs::rename(&part, file).inspect_err(|_| drop(fs::remove_file(&part)))?;
    }
    Ok((engine, tracks))
}

fn read(list: Vec<u8>) -> Result<String, Box<dyn Error>> {
    let text = String::from_utf8_lossy(&list).into_owned();
    // A network that asks to sign in first may answer with its own page.
    if !text.starts_with("[Adblock") {
        return Err("this is no block list".into());
    }
    Ok(text)
}

fn parse(lists: impl IntoIterator<Item = String>) -> Engine {
    let mut rules = FilterSet::new(false);
    for list in lists {
        rules.add_filter_list(list, Default::default());
    }
    Engine::new_with_filter_set(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://www.news.example/story";

    fn blocker(settings: &[(&str, &str)]) -> Blocker {
        let list = "||tracker.example^$third-party\n/log?format=\n@@||tracker.example/needed.js\n/banner/*$image\n\
                    ||ads.example^$subdocument\n##.ad-box\n###ad-top\nnews.example##.promo > div\n\
                    news.example#@#.ad-fine\n##.ad-fine\n";
        let blocker = Blocker::default();
        // As it is after the next start.
        let mut engine = Engine::default();
        engine
            .deserialize(&parse([list.into()]).serialize())
            .unwrap();
        blocker.rules.set(Some(engine), None);
        let settings = settings.iter().map(|(n, v)| (n.to_string(), v.to_string()));
        blocker.follow(&Settings(settings.collect()), || None);
        blocker
    }

    #[test]
    fn blocks_requests() {
        let ads = blocker(&[]);
        assert!(ads.blocks("https://a.tracker.example/t.js", PAGE, "script"));
        assert!(!ads.blocks("https://tracker.example/needed.js", PAGE, "script"));
        assert!(!ads.blocks(
            "https://tracker.example/",
            "https://tracker.example/",
            "script"
        ));
        assert!(ads.blocks("https://news.example/banner/1.png", PAGE, "image"));
        assert!(!ads.blocks("https://news.example/banner/1.js", PAGE, "script"));
        assert!(ads.blocks("https://ads.example/", PAGE, "sub_frame"));
        let log = "https://play.google.com/log?format=json";
        assert!(ads.blocks(log, PAGE, "xhr"));
        assert!(!ads.blocks(log, "https://consent.google.com/c/o", "xhr"));
        assert!(!ads.blocks("https://ads.example/", address::HOME, "sub_frame"));
    }

    #[test]
    fn tells_trackers_from_ads() {
        let rules = Rules::of(
            "||ads.example^\n||both.example^\n",
            "||both.example^\n/t.gif?\n",
        );
        let is_tracker = |url| rules.is_tracker(url, PAGE, "image");
        assert_eq!(is_tracker("https://ads.example/1.png"), Some(false));
        assert_eq!(is_tracker("https://both.example/1.png"), Some(true));
        assert_eq!(is_tracker("https://news.example/t.gif?1"), Some(true));
        assert!(rules.can_count());
        rules.on.store(false, Ordering::Relaxed);
        assert!(!rules.can_count(), "turned off");
        // Rules from before there was a report.
        let old = blocker(&[]).rules;
        assert!(!old.can_count());
        assert_eq!(old.is_tracker("https://ads.example/", PAGE, "image"), None);
    }

    #[test]
    fn hides_what_is_left() {
        let ads = blocker(&[]);
        let (css, watch) = ads.hides(PAGE).unwrap();
        assert_eq!(css, ".promo > div{display:none!important}");
        assert!(watch);
        let css = ads
            .hides_too(PAGE, ".story\n.ad-box\n.ad-fine\n#ad-top")
            .unwrap();
        assert!(css.contains(".ad-box{") && css.contains("#ad-top{"));
        assert!(!css.contains(".ad-fine"), "the list allows it on this site");
        assert_eq!(ads.hides_too(PAGE, ".story\n#ad-box"), None);
    }

    #[test]
    fn can_be_turned_off() {
        let url = "https://tracker.example/t.js";
        let site = blocker(&[("ads-allowed", "other.example\nnews.example")]);
        assert_eq!(site.works_on(PAGE), Some(false));
        assert!(!site.blocks(url, PAGE, "script") && site.hides(PAGE).is_none());
        assert!(site.blocks(url, "https://third.example/", "script"));
        let off = blocker(&[("ads", "allow")]);
        assert_eq!(off.works_on(PAGE), None);
        assert!(!off.blocks(url, PAGE, "script"));
    }

    /// With the real lists: `cargo test --release -- --ignored --nocapture speed <folder>`, where
    /// `ADS` is a folder with them.
    #[test]
    #[ignore = "needs the lists"]
    fn speed() {
        let folder = PathBuf::from(std::env::var_os("ADS").unwrap());
        let lists = ["easylist.txt", "easyprivacy.txt"]
            .map(|f| read(fs::read(folder.join(f)).unwrap()).unwrap());
        let time = std::time::Instant::now();
        let kept = parse(lists).serialize();
        println!("parse {:?}, {} bytes", time.elapsed(), kept.len());
        fs::write(folder.join("ads.dat"), &kept).unwrap();
        let ads = blocker(&[]);
        let time = std::time::Instant::now();
        let mut engine = Engine::default();
        engine.deserialize(&kept).unwrap();
        println!("load {:?}", time.elapsed());
        ads.rules.set(Some(engine), None);
        for (url, kind) in [
            (
                "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
                "script",
            ),
            ("https://www.google-analytics.com/analytics.js", "script"),
            (
                "https://upload.example/pictures/2026/12/a-long-name.jpg?width=600",
                "image",
            ),
        ] {
            let time = std::time::Instant::now();
            let blocked = (0..1000).filter(|_| ads.blocks(url, PAGE, kind)).count();
            println!("{blocked} of 1000 in {:?} {url}", time.elapsed());
        }
        let time = std::time::Instant::now();
        let css = ads.hides(PAGE).unwrap().0;
        println!("hides {:?}, {} bytes", time.elapsed(), css.len());
    }
}
