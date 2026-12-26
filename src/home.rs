//! The browser's own pages: Home and the lists of tabs, bookmarks, history and downloads, and
//! the settings. The page engine shows them like any site, and gets them from here.

use std::{
    cell::{Cell, OnceCell, RefCell},
    error::Error,
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process,
    thread::JoinHandle,
    time::SystemTime,
};

use url::form_urlencoded;

use crate::{
    address::{self, ENGINES},
    engine::{Download, Engine, Kind, Request, Response},
    extensions::{self, Change},
    history::{Bookmark, History},
    passwords::{self, Grant},
    permission::{self, Access, Exception, Permission},
    report,
    settings::{self, Settings},
    system,
    toolbar::{Command, TabInfo, states, title},
    update,
    weather::Weather,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// What the pages show.
#[derive(Default)]
pub struct Shared {
    /// Stays empty if the file cannot be opened.
    pub history: OnceCell<History>,
    /// The tabs, the active one and whether a closed one can be opened again.
    pub tabs: RefCell<(Vec<TabInfo>, usize, bool)>,
    /// Downloads that were started in this window.
    pub downloads: RefCell<Vec<Live>>,
    pub settings: RefCell<Settings>,
    /// Where downloads go.
    pub folder: RefCell<String>,
    /// Known from the first page on.
    pub engine: RefCell<Option<Engine>>,
    /// The answers that are kept for sites.
    pub exceptions: RefCell<Vec<Exception>>,
    /// Whether this is a private window.
    pub private: Cell<bool>,
    /// How many tabs could be opened again after the browser did not close properly.
    pub offer: Cell<u32>,
    pub extensions: RefCell<extensions::State>,
    /// The password that is about to be shown or copied.
    pub grant: RefCell<Option<Grant>>,
    pub weather: Weather,
    /// The look for a new version that the settings page asked for.
    pub check: RefCell<Option<JoinHandle<bool>>>,
}

pub struct Live {
    /// In the history.
    pub id: i64,
    /// The tab it was started in.
    pub tab: u64,
    pub download: Download,
}

impl Shared {
    /// Writes down how far the downloads got.
    pub fn save_downloads(&self) -> Result<()> {
        let Some(history) = self.history.get() else {
            return Ok(());
        };
        for Live { id, download, .. } in &*self.downloads.borrow() {
            let mut now = download.status()?;
            now.state = stored(&now.state).into();
            history.update_download(*id, &now)?;
        }
        Ok(())
    }

    /// How many downloads of this window run or are paused.
    pub fn running_downloads(&self) -> usize {
        let runs = |live: &&Live| {
            let status = live.download.status();
            status.is_ok_and(|now| matches!(&*now.state, "active" | "paused"))
        };
        self.downloads.borrow().iter().filter(runs).count()
    }

    /// Whether a download from this tab has not ended yet.
    pub fn downloading(&self, tab: u64) -> bool {
        self.downloads.borrow().iter().any(|live| {
            let status = live.download.status();
            live.tab == tab && status.is_ok_and(|now| stored(&now.state) == "unfinished")
        })
    }
}

/// The state to write down for a download, which is what is true if the browser ends right now.
pub fn stored(state: &str) -> &str {
    match state {
        "active" | "paused" | "stopped" => "unfinished",
        ended => ended,
    }
}

const NAVIGATION: &str = include_str!("pages/nav.html");
const STYLE: &str = include_str!("pages/page.css");
/// Nothing from elsewhere runs or loads here but the icons of bookmarks, and no site can show these
/// pages inside its own.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; \
     img-src 'self' https:; connect-src 'self'; form-action 'none'; base-uri 'none'; \
     frame-ancestors 'none'";

/// Answers a request for one of the browser's own pages, or from one. `run` gets what the browser
/// should do.
pub fn serve(
    shared: &Shared,
    request: &Request<Vec<u8>>,
    run: &dyn Fn(Command),
) -> Response<Vec<u8>> {
    let uri = request.uri();
    // Requests for other hosts that start with the name of the browser come here too.
    if uri.authority().is_none_or(|host| host != "browser") {
        return answer(404, "text/plain", "");
    }
    let query = uri.query().unwrap_or_default().as_bytes();
    let script = |text: &str| Ok(answer(200, "text/javascript", text));
    let done = match (request.method().as_str(), uri.path()) {
        ("GET", "/") => page(shared, "/", include_str!("pages/home.html")),
        ("GET", "/tabs") => page(shared, "/tabs", include_str!("pages/tabs.html")),
        ("GET", "/bookmarks") => page(shared, "/bookmarks", include_str!("pages/bookmarks.html")),
        ("GET", "/history") => page(shared, "/history", include_str!("pages/history.html")),
        ("GET", "/downloads") => page(shared, "/downloads", include_str!("pages/downloads.html")),
        ("GET", "/settings") => page(shared, "/settings", include_str!("pages/settings.html")),
        ("GET", "/setup") => page(shared, "/setup", include_str!("pages/setup.html")),
        ("GET", "/setup.js") => script(include_str!("pages/setup.js")),
        ("GET", "/place.js") => script(include_str!("pages/place.js")),
        ("GET", "/logo.ico") => Ok(answer(200, "image/x-icon", include_bytes!("icon.ico"))),
        ("GET", "/passwords") => page(shared, "/passwords", include_str!("pages/passwords.html")),
        ("GET", "/extensions") => {
            page(shared, "/extensions", include_str!("pages/extensions.html"))
        }
        ("GET", "/extensions.js") => script(include_str!("pages/extensions.js")),
        ("GET", "/passwords.js") => script(include_str!("pages/passwords.js")),
        ("GET", "/settings.js") => script(include_str!("pages/settings.js")),
        ("GET", "/page.js") => script(include_str!("pages/page.js")),
        ("GET", "/home.js") => script(include_str!("pages/home.js")),
        ("GET", "/tabs.js") => script(include_str!("pages/tabs.js")),
        ("GET", "/bookmarks.js") => script(include_str!("pages/bookmarks.js")),
        ("GET", "/history.js") => script(include_str!("pages/history.js")),
        ("GET", "/downloads.js") => script(include_str!("pages/downloads.js")),
        ("GET", "/icon") => icon(shared.history.get(), query),
        ("GET", path) if path.starts_with("/weather/") => Ok(match sky(&path[9..]) {
            Some(png) => answer(200, "image/png", png),
            None => answer(404, "text/plain", ""),
        }),
        ("GET", path) => match path.strip_suffix("/data") {
            Some(of) => data(shared, of, query).map(|json| answer(200, "application/json", json)),
            None => Ok(answer(404, "text/plain", "")),
        },
        // A site cannot add this header without permission, which it does not get.
        ("POST", _) if !request.headers().contains_key("x-rust-browser") => {
            Ok(answer(403, "text/plain", ""))
        }
        ("POST", "/open") => {
            run(Command::Open(
                String::from_utf8_lossy(request.body()).into(),
            ));
            Ok(answer(200, "text/plain", ""))
        }
        ("POST", "/bookmarks") => change(shared, request.body()),
        ("POST", "/history") => forget(shared, request.body(), run),
        ("POST", "/tabs") => {
            let id = |name| field(request.body(), name).and_then(|id| id.parse().ok());
            if let Some(id) = id("select") {
                run(Command::SelectId(id));
            } else if let Some(id) = id("close") {
                run(Command::CloseId(id));
            } else if let Some(open) = field(request.body(), "restore") {
                shared.offer.set(0);
                run(Command::Restore(open == "1"));
            } else {
                run(Command::Reopen);
            }
            Ok(answer(200, "text/plain", ""))
        }
        ("POST", "/settings") => choose(shared, request.body(), run),
        ("POST", "/passwords") => passwords(shared, request.body(), run),
        ("POST", "/extensions") => match extension(request.body()) {
            Some(change) => {
                run(Command::Extension(change));
                Ok(answer(200, "text/plain", ""))
            }
            None => Err("nothing to do".into()),
        },
        ("POST", "/downloads") => control(shared, request.body(), run),
        _ => Ok(answer(404, "text/plain", "")),
    };
    done.unwrap_or_else(|error| {
        eprintln!("{error}");
        answer(500, "text/plain", format!("That didn't work: {error}"))
    })
}

fn answer(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", format!("{kind}; charset=utf-8"))
        .header("Content-Security-Policy", POLICY)
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        .header("Cache-Control", "no-store")
        .body(body.into())
        .expect("the headers are valid")
}

/// What the page at `path` shows, as JSON.
fn data(shared: &Shared, path: &str, query: &[u8]) -> Result<String> {
    let history = shared.history.get();
    Ok(match path {
        "/tabs" => tabs(shared),
        "/history" => {
            let text = field(query, "text").unwrap_or_default();
            let limit = field(query, "limit").and_then(|n| n.parse().ok());
            // The page asks for this many at first.
            history.map_or(Ok("[]".into()), |h| h.list(&text, limit.unwrap_or(200)))?
        }
        "/downloads" => downloads(shared)?,
        "/settings" | "/setup" => settings(shared),
        "/passwords" => logins(shared)?,
        "/extensions" => shared.extensions.borrow().json(
            history,
            shared.private.get(),
            shared.settings.borrow().is("extension-updates", "on"),
        )?,
        "/bookmarks" => lists(history)?,
        _ => {
            // A private window tells nobody where the user is.
            let settings = shared.settings.borrow();
            let place = settings.get("place");
            let place = if shared.private.get() { "" } else { place };
            let (forecast, loading) = shared.weather.now(place);
            // Nor does it show what others do.
            let history = history.filter(|_| !shared.private.get());
            let report = history.map(|h| h.report(report::now())).transpose()?;
            format!(
                r#"{{"lists":{},"report":{},"settings":{{{}}},"private":{},"offer":{},"forecast":{},"loading":{loading}}}"#,
                lists(history)?,
                report.unwrap_or("null".into()),
                choices(shared),
                shared.private.get(),
                shared.offer.get(),
                // The page reads it, as it may be anything.
                quote(&forecast.unwrap_or_default()),
            )
        }
    })
}

fn lists(history: Option<&History>) -> Result<String> {
    Ok(history.map_or(Ok(r#"{"bookmarks":[],"recent":[]}"#.into()), History::json)?)
}

/// What is chosen in the settings and the search engines.
fn choices(shared: &Shared) -> String {
    let settings = shared.settings.borrow();
    let values = settings
        .all()
        .map(|(name, value)| format!("{}:{}", quote(name), quote(value)));
    let engines = ENGINES
        .iter()
        .map(|e| format!("[{},{}]", quote(e.id), quote(e.name)));
    format!(
        r#""values":{{{}}},"engines":[{}]"#,
        values.collect::<Vec<_>>().join(","),
        engines.collect::<Vec<_>>().join(","),
    )
}

fn settings(shared: &Shared) -> String {
    let engine = shared.engine.borrow();
    let engine = engine.as_ref();
    let exceptions = shared.exceptions.borrow();
    let exceptions = exceptions.iter().map(|e| {
        format!(
            "[{},{},{}]",
            quote(e.permission.id()),
            quote(&e.site),
            quote(e.access.id()),
        )
    });
    let permissions = Permission::ALL.map(|p| format!("[{},{}]", quote(p.id()), quote(p.name())));
    let browsers = BROWSERS
        .iter()
        .filter(|(_, folder)| bookmarks_file(folder).is_some_and(|file| file.exists()))
        .map(|(name, _)| quote(name))
        .chain(firefox_file().map(|_| quote("Firefox")));
    format!(
        r#"{{{},"folder":{},"version":{},"update":{},"installed":{},"engine":{},"memory":{},"browsers":[{}],"permissions":[{}],"exceptions":[{}],"private":{}}}"#,
        choices(shared),
        quote(&shared.folder.borrow()),
        quote(env!("CARGO_PKG_VERSION")),
        quote(&update::status()),
        update::is_installed(),
        quote(&engine.and_then(|e| e.version().ok()).unwrap_or_default()),
        engine.and_then(|e| e.memory().ok()).unwrap_or_default(),
        browsers.collect::<Vec<_>>().join(","),
        permissions.join(","),
        exceptions.collect::<Vec<_>>().join(","),
        shared.private.get(),
    )
}

/// Browsers whose bookmarks can be read, with their folder.
const BROWSERS: [(&str, &str); 3] = [
    ("Brave", r"BraveSoftware\Brave-Browser"),
    ("Edge", r"Microsoft\Edge"),
    ("Chrome", r"Google\Chrome"),
];

// shortcut: only the first profile of the browser, list the others when someone needs them
fn bookmarks_file(folder: &str) -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join(folder).join(r"User Data\Default\Bookmarks"))
}

/// The bookmarks and history of the Firefox profile that was used last.
fn firefox_file() -> Option<PathBuf> {
    let profiles = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Mozilla\Firefox\Profiles");
    let files = fs::read_dir(profiles).ok()?.flatten();
    let files = files.map(|profile| profile.path().join("places.sqlite"));
    let used = files.filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file)));
    used.max().map(|(_, file)| file)
}

/// For messages, like "1 page" and "2 pages".
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// The saved logins, but never their passwords.
fn logins(shared: &Shared) -> Result<String> {
    let history = shared.history.get();
    let logins = history.map_or(Ok(Vec::new()), |h| h.logins(None))?;
    let never = history.map_or(Ok(Vec::new()), History::never_saved)?;
    let logins = logins.iter().map(|login| {
        format!(
            r#"{{"id":{},"site":{},"name":{}}}"#,
            login.id,
            quote(&login.site),
            quote(&login.name),
        )
    });
    let never = never.iter().map(|site| quote(site));
    Ok(format!(
        r#"{{{},"logins":[{}],"never":[{}]}}"#,
        choices(shared),
        logins.collect::<Vec<_>>().join(","),
        never.collect::<Vec<_>>().join(","),
    ))
}

fn tabs(shared: &Shared) -> String {
    let (tabs, active, can_reopen) = &*shared.tabs.borrow();
    let tabs: Vec<String> = tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            format!(
                r#"{{"id":{},"title":{},"url":{},"state":{},"active":{}}}"#,
                tab.id,
                quote(title(tab)),
                quote(&tab.url),
                quote(&states(tab)),
                i == *active,
            )
        })
        .collect();
    format!(r#"{{"tabs":[{}],"reopen":{can_reopen}}}"#, tabs.join(","))
}

fn downloads(shared: &Shared) -> Result<String> {
    let Some(history) = shared.history.get() else {
        return Ok("[]".into());
    };
    let live = shared.downloads.borrow();
    let list = history.downloads()?.into_iter().map(|(id, stored)| {
        let download = live.iter().find(|live| live.id == id);
        let now = download.and_then(|live| live.download.status().ok());
        let now = now.unwrap_or(stored);
        format!(
            r#"{{"id":{id},"url":{},"path":{},"state":{},"received":{},"total":{}}}"#,
            quote(&now.url),
            quote(&now.path),
            quote(&now.state),
            now.received,
            now.total,
        )
    });
    Ok(format!("[{}]", list.collect::<Vec<_>>().join(",")))
}

/// Text as JSON, which JavaScript also understands.
pub fn quote(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

fn page(shared: &Shared, path: &str, html: &str) -> Result<Response<Vec<u8>>> {
    // A title may contain the end of the script tag that the data is in.
    let data = data(shared, path, b"")?.replace('<', "\\u003c");
    // The data goes last, as nothing in it may be replaced.
    let theme = quote(shared.settings.borrow().get("theme"));
    let html = html
        .replacen("<html", &format!("<html data-theme={theme}"), 1)
        .replace("{{style}}", STYLE)
        .replace("{{navigation}}", NAVIGATION)
        .replace("{{data}}", &data);
    Ok(answer(200, "text/html", html))
}

fn icon(history: Option<&History>, query: &[u8]) -> Result<Response<Vec<u8>>> {
    let origin = field(query, "site").unwrap_or_default();
    let png = history.map(|h| h.icon(&origin)).transpose()?.flatten();
    Ok(match png {
        Some(png) => answer(200, "image/png", png),
        None => answer(404, "text/plain", ""),
    })
}

/// The picture of a weather condition, see `SKY` in pages/home.js.
fn sky(file: &str) -> Option<&'static [u8]> {
    Some(match file.strip_suffix(".png")? {
        "clear-day" => include_bytes!("pages/weather/clear-day.png"),
        "clear-night" => include_bytes!("pages/weather/clear-night.png"),
        "fog" => include_bytes!("pages/weather/fog.png"),
        "heavy-rain" => include_bytes!("pages/weather/heavy-rain.png"),
        "overcast" => include_bytes!("pages/weather/overcast.png"),
        "partly-cloudy-day" => include_bytes!("pages/weather/partly-cloudy-day.png"),
        "partly-cloudy-night" => include_bytes!("pages/weather/partly-cloudy-night.png"),
        "rain" => include_bytes!("pages/weather/rain.png"),
        "sleet" => include_bytes!("pages/weather/sleet.png"),
        "snow" => include_bytes!("pages/weather/snow.png"),
        "thunderstorm" => include_bytes!("pages/weather/thunderstorm.png"),
        _ => return None,
    })
}

fn field(form: &[u8], name: &str) -> Option<String> {
    form_urlencoded::parse(form)
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// Does what a form of the bookmarks page says and answers with the new data.
fn change(shared: &Shared, form: &[u8]) -> Result<Response<Vec<u8>>> {
    let history = shared
        .history
        .get()
        .ok_or("the history file can't be used")?;
    let done = || data(shared, "/bookmarks", b"").map(|json| answer(200, "application/json", json));
    if let Some(url) = field(form, "remove") {
        history.unsave(&url)?;
        return done();
    }

    // Each bookmark starts with its address.
    let mut found: Vec<Option<Bookmark>> = Vec::new();
    for (key, value) in form_urlencoded::parse(form) {
        match (&*key, found.last_mut()) {
            ("url", _) => found.push(address::site(&value).map(|url| Bookmark {
                url: url.into(),
                title: String::new(),
                folder: String::new(),
            })),
            ("title", Some(Some(b))) => b.title = value.trim().into(),
            ("folder", Some(Some(b))) => b.folder = value.trim().into(),
            _ => {}
        }
    }
    if field(form, "import").is_some() {
        history.import(found.into_iter().flatten().collect())?;
    } else if let Some(Some(new)) = found.pop() {
        let old = field(form, "old").unwrap_or_default();
        history.save(new, &old, field(form, "before").as_deref())?;
    } else {
        return Ok(answer(
            400,
            "text/plain",
            "Enter an address like example.com.",
        ));
    }
    done()
}

/// Does what the settings page says.
fn choose(shared: &Shared, form: &[u8], run: &dyn Fn(Command)) -> Result<Response<Vec<u8>>> {
    let history = shared
        .history
        .get()
        .ok_or("the history file can't be used")?;
    let mut text = String::new();
    if let Some(name) = field(form, "set") {
        let value = field(form, "value").unwrap_or_default();
        let value = settings::check(&name, &value).ok_or("there is no such choice")?;
        history.set(&name, &value)?;
        shared.settings.replace(history.settings()?);
        run(Command::Settings);
    } else if let Some(name) = field(form, "permission") {
        let site = field(form, "site").unwrap_or_default();
        let access = field(form, "access").unwrap_or_default();
        let new = Exception {
            permission: *Permission::ALL
                .iter()
                .find(|p| p.id() == name)
                .ok_or("there is no such permission")?,
            site: permission::site(&site).ok_or("there is no such site")?,
            access: *Access::ALL
                .iter()
                .find(|a| a.id() == access)
                .ok_or("there is no such answer")?,
        };
        permission::keep(&mut shared.exceptions.borrow_mut(), new.clone());
        run(Command::Permit(new));
    } else if let Some(name) = field(form, "find") {
        let name = name.trim();
        // The page asks again until it is there.
        return Ok(match shared.weather.search(name) {
            _ if name.is_empty() => answer(200, "application/json", "{}"),
            None => answer(202, "text/plain", ""),
            Some(Ok(places)) => answer(200, "application/json", places),
            Some(Err(error)) => return Err(error.into()),
        });
    } else if let Some(update) = field(form, "update") {
        return check(shared, update == "start", run);
    } else if field(form, "pick").is_some() {
        run(Command::PickFolder);
    } else if field(form, "import").as_deref() == Some("Firefox") {
        let file = firefox_file().ok_or("Firefox was not found")?;
        let (bookmarks, pages) = history
            .import_firefox(&file)
            .map_err(|e| format!("{e}. Close Firefox and try again."))?;
        text = match (bookmarks, pages) {
            (0, 0) => "You already have all bookmarks and pages from Firefox.".into(),
            _ => format!(
                "Added {} and {} of the history from Firefox.",
                count(bookmarks, "bookmark"),
                count(pages, "page"),
            ),
        };
    } else if let Some(name) = field(form, "import") {
        let browser = BROWSERS.iter().find(|(n, _)| *n == name);
        let (_, folder) = browser.ok_or("there is no such browser")?;
        let file = bookmarks_file(folder).ok_or("its folder is unknown")?;
        let found = history.read_bookmarks(&fs::read_to_string(file)?)?;
        let sites = found.into_iter().filter_map(|mut bookmark| {
            bookmark.url = address::site(&bookmark.url)?.into();
            Some(bookmark)
        });
        text = match history.import(sites.collect())? {
            0 => format!("You already have all bookmarks from {name}."),
            n => format!("Added {} from {name}.", count(n, "bookmark")),
        };
    } else if let Some(page) = field(form, "open") {
        let page = match &*page {
            "contrast" => "ms-settings:easeofaccess-highcontrast",
            "default" => "ms-settings:defaultapps?registeredAppUser=Surfast",
            "captions" => "ms-settings:easeofaccess-closedcaptioning",
            _ => return Err("there is no such page".into()),
        };
        process::Command::new("explorer").arg(page).spawn()?;
    } else {
        let since = since(form)?;
        let has = |name| field(form, name).is_some();
        if has("history") {
            history.clear(since)?;
        }
        if has("passwords") {
            history.clear_logins(since)?;
        }
        for (name, kind) in [
            ("history", Kind::History),
            ("cache", Kind::Cache),
            ("sites", Kind::Sites),
            ("forms", Kind::Forms),
        ] {
            if has(name) {
                run(Command::Clear(kind, since));
            }
        }
    }
    Ok(answer(200, "text/plain", text))
}

/// Looks for a new version, and installs it if no other window would have to close for that. Takes one
/// request to `start`, and then others for the result, until that is not 202 any more.
fn check(shared: &Shared, start: bool, run: &dyn Fn(Command)) -> Result<Response<Vec<u8>>> {
    let mut check = shared.check.borrow_mut();
    if start && check.as_ref().is_none_or(JoinHandle::is_finished) {
        *check = update::check();
    }
    if check.as_ref().is_some_and(|check| !check.is_finished()) {
        return Ok(answer(202, "text/plain", ""));
    }
    let worked = check
        .take()
        .is_some_and(|check| check.join().unwrap_or(false));
    // One may be there from before, also without a connection.
    let text = match update::ready() {
        Some(_) if shared.private.get() || system::has_other_windows() => update::status(),
        Some((version, _)) => {
            run(Command::Update);
            format!("Version {version} is ready. Surfast restarts to install it.")
        }
        None if worked => "This is the newest version.".into(),
        None => "Could not look for a new version. Check the connection and try again.".into(),
    };
    Ok(answer(200, "text/plain", text))
}

/// When the last hours of a form began, in seconds since 1970. 0 hours are all time.
fn since(form: &[u8]) -> Result<i64> {
    let hours: i64 = field(form, "hours").ok_or("no time")?.parse()?;
    let now = SystemTime::UNIX_EPOCH.elapsed()?.as_secs() as i64;
    Ok(if hours == 0 { 0 } else { now - hours * 3600 })
}

/// Removes one page from the history, or all of the last hours.
fn forget(shared: &Shared, form: &[u8], run: &dyn Fn(Command)) -> Result<Response<Vec<u8>>> {
    let history = shared
        .history
        .get()
        .ok_or("the history file can't be used")?;
    if let Some(url) = field(form, "remove") {
        history.remove(&url)?;
    } else {
        let since = since(form)?;
        history.clear(since)?;
        // For what the page engine keeps.
        run(Command::Clear(Kind::History, since));
    }
    Ok(answer(200, "text/plain", ""))
}

/// Does something with a saved login. To show or copy its password takes two requests: one that
/// starts the check who is there, and then one for the result, until that is not 202 any more.
fn passwords(shared: &Shared, form: &[u8], run: &dyn Fn(Command)) -> Result<Response<Vec<u8>>> {
    let history = shared
        .history
        .get()
        .ok_or("the history file can't be used")?;
    let what = field(form, "do").unwrap_or_default();
    if what == "offer" {
        history.never_save(&field(form, "site").unwrap_or_default(), false)?;
        return Ok(answer(200, "text/plain", ""));
    }
    if what == "import" {
        let file = field(form, "file").unwrap_or_default();
        let (logins, skipped) = passwords::read_export(&file)
            .ok_or("this is not a CSV file with the columns url, username and password")?;
        let logins = logins.into_iter().map(|login| {
            let secret = system::protect(&login.password, &login.site)?;
            Ok((login.site, login.name, secret))
        });
        let logins = logins.collect::<Result<Vec<_>>>()?;
        let added = history.import_logins(&logins)?;
        let mut text = format!("Added {}.", count(added, "password"));
        if added < logins.len() {
            text += &format!(
                " {} already saved and stayed as before.",
                logins.len() - added
            );
        }
        if skipped > 0 {
            text += &format!(" {skipped} left out, without a site or password.");
        }
        text += " Delete the file now: anyone who opens it can read the passwords.";
        return Ok(answer(200, "text/plain", text));
    }
    let id: i64 = field(form, "id").ok_or("no id")?.parse()?;
    match &*what {
        "remove" => history.remove_login(id)?,
        "show" | "copy" => {
            let new = Grant {
                id,
                copy: what == "copy",
                result: None,
            };
            shared.grant.replace(Some(new));
            run(Command::Verify(id));
            return Ok(answer(202, "text/plain", ""));
        }
        "result" => {
            let mut grant = shared.grant.borrow_mut();
            let found = grant.as_ref().filter(|g| g.id == id);
            let Some(allowed) = found.ok_or("nobody asked for it")?.allows() else {
                return Ok(answer(202, "text/plain", ""));
            };
            // It counts once.
            let copied = grant.take().is_some_and(|g| g.copy);
            return Ok(match allowed {
                Err(why) => answer(403, "text/plain", why),
                Ok(()) if copied => answer(200, "text/plain", ""),
                Ok(()) => {
                    let (site, _, secret) = history.secret(id)?;
                    answer(200, "text/plain", system::unprotect(&secret, &site)?)
                }
            });
        }
        _ => return Err("nothing to do".into()),
    }
    Ok(answer(200, "text/plain", ""))
}

/// What a form of the extensions page says.
fn extension(form: &[u8]) -> Option<Change> {
    let id = || field(form, "id");
    Some(match &*field(form, "do")? {
        "folder" => Change::PickFolder,
        "file" => Change::PickFile,
        "renew" => Change::Renew(id()?),
        "add" => Change::Add(true),
        "cancel" => Change::Add(false),
        "on" => Change::Turn(id()?, true),
        "off" => Change::Turn(id()?, false),
        "remove" => Change::Remove(id()?),
        _ => return None,
    })
}

/// Does something with a download.
fn control(shared: &Shared, form: &[u8], run: &dyn Fn(Command)) -> Result<Response<Vec<u8>>> {
    let history = shared
        .history
        .get()
        .ok_or("the history file can't be used")?;
    let id: i64 = field(form, "id").ok_or("no id")?.parse()?;
    let list = history.downloads()?;
    let (_, stored) = list.iter().find(|(i, _)| *i == id).ok_or("it is gone")?;
    let with = |f: fn(&Download) -> windows::core::Result<()>| -> Result<()> {
        let live = shared.downloads.borrow();
        let live = live.iter().find(|live| live.id == id);
        let live = live.ok_or("it belongs to another window")?;
        Ok(f(&live.download)?)
    };
    match field(form, "do").as_deref() {
        Some("pause") => with(Download::pause)?,
        Some("resume") => with(Download::resume)?,
        Some("cancel") => with(Download::cancel)?,
        Some("show") => {
            // Explorer reads its arguments in its own way. A path cannot contain quotes.
            let select = format!("/select,\"{}\"", stored.path);
            process::Command::new("explorer").raw_arg(select).spawn()?;
        }
        // The new one gets an entry of its own.
        Some("retry") => run(Command::Open(stored.url.clone())),
        Some("remove") => {
            shared.downloads.borrow_mut().retain(|live| live.id != id);
            history.remove_download(id)?;
        }
        _ => return Err("nothing to do".into()),
    }
    Ok(answer(200, "text/plain", ""))
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, path::Path};

    use super::*;
    use crate::history::Transfer;

    #[test]
    fn conditions_have_icons() {
        let script = include_str!("pages/home.js");
        let (_, list) = script.split_once("const SKY = {").unwrap();
        let (list, _) = list.split_once("};").unwrap();
        let icons: Vec<_> = list.split("', '").skip(1).collect();
        assert!(!icons.is_empty());
        for icon in icons {
            let (icon, _) = icon.split_once('\'').unwrap();
            let files = match icon {
                "clear" | "partly-cloudy" => vec![format!("{icon}-day"), format!("{icon}-night")],
                _ => vec![icon.to_string()],
            };
            for file in files {
                assert!(sky(&format!("{file}.png")).is_some(), "{file}");
            }
        }
        assert!(sky("wind.png").is_none() && sky("clear-day").is_none());
    }

    #[test]
    fn answers_only_its_own_pages() {
        let shared = Shared::default();
        let _ = shared
            .history
            .set(History::open(Path::new(":memory:"), false).unwrap());
        let ran = RefCell::new(Vec::new());
        let ask = |method: &str, uri: &str, own: bool, body: &str| {
            let mut request = Request::builder().method(method).uri(uri);
            if own {
                request = request.header("X-Rust-Browser", "1");
            }
            let request = request.body(body.into()).unwrap();
            let r = serve(&shared, &request, &|c| ran.borrow_mut().push(c));
            let body = String::from_utf8(r.body().clone()).unwrap();
            (r.status().as_u16(), body)
        };
        let post = |body| ask("POST", "rust-browser://browser/bookmarks", true, body);

        let evil = "url=evil.example&title=</script><script>{{data}}&folder=+News+";
        let refused = ask("POST", "rust-browser://browser/bookmarks", false, evil);
        assert_eq!(refused.0, 403, "sent by a site");
        assert_eq!(
            ask("POST", "rust-browser://browser/open", false, "x").0,
            403
        );
        assert_eq!(ask("GET", "rust-browser://example.com/", false, "").0, 404);
        assert_eq!(ask("GET", "rust-browser://browser:8080/", false, "").0, 404);
        assert_eq!(
            ask("OPTIONS", "rust-browser://browser/open", false, "").0,
            404
        );

        let (status, json) = post(evil);
        assert_eq!(status, 200);
        assert!(json.contains(r#""url":"https://evil.example/""#) && json.contains(r#":"News""#));
        for path in [
            "tabs",
            "history",
            "downloads",
            "settings",
            "passwords",
            "setup",
        ] {
            let (status, html) = ask("GET", &format!("rust-browser://browser/{path}"), false, "");
            assert!(status == 200 && !html.contains("{{"), "{path}");
            assert!(html.contains(r#"<html data-theme="system" "#), "{path}");
        }
        for path in ["", "bookmarks"] {
            let (_, html) = ask("GET", &format!("rust-browser://browser/{path}"), false, "");
            assert!(html.contains("{{data}}") && !html.contains("{{style}}"));
            assert!(html.contains(r"\u003c/script>") && !html.contains("</script><script>"));
        }

        // Without the check who is there, no request gives a password.
        let secret = system::protect("hunter2", "https://a.example").unwrap();
        let history = shared.history.get().unwrap();
        history
            .save_login("https://a.example", "ann", &secret)
            .unwrap();
        let page = "rust-browser://browser/passwords";
        let (_, html) = ask("GET", page, false, "");
        assert!(html.contains("ann") && !html.contains("hunter2"));
        let login = |body| ask("POST", page, true, body);
        assert_eq!(ask("POST", page, false, "do=show&id=1").0, 403, "a site");
        assert_eq!(login("do=result&id=1").0, 500);
        assert_eq!(login("do=show&id=1").0, 202);
        assert_eq!(ran.borrow().last(), Some(&Command::Verify(1)));
        assert_eq!(login("do=result&id=1"), (202, String::new()));
        let end = |result| {
            let mut grant = shared.grant.borrow_mut();
            grant.as_mut().unwrap().result = Some((std::time::Instant::now(), result));
        };
        end(Err("No.".into()));
        assert_eq!(login("do=result&id=1"), (403, "No.".into()));
        login("do=show&id=1");
        end(Ok(()));
        assert_eq!(login("do=result&id=2").0, 500, "another one");
        assert_eq!(login("do=result&id=1"), (200, "hunter2".into()));
        assert_eq!(login("do=result&id=1").0, 500, "only once");
        login("do=copy&id=1");
        end(Ok(()));
        assert_eq!(login("do=result&id=1"), (200, String::new()));
        let file = "do=import&file=url,username,password%0A\
            https://a.example,ann,other%0Ahttps://b.example,bob,hunter3%0A,x,y";
        assert_eq!(ask("POST", page, false, file).0, 403, "a site");
        let (status, text) = login(file);
        assert!(status == 200 && text.starts_with("Added 1 password. 1 already saved"));
        assert!(text.contains("1 left out") && !text.contains("hunter"));
        let open = |id| {
            let (site, _, secret) = history.secret(id).unwrap();
            system::unprotect(&secret, &site).unwrap()
        };
        let ids: Vec<_> = history.logins(None).unwrap().iter().map(|l| l.id).collect();
        assert_eq!([open(ids[0]), open(ids[1])], ["hunter2", "hunter3"]);
        assert_eq!(login("do=import&file=x").0, 500);
        ran.borrow_mut().clear();

        assert_eq!(post("url=javascript:alert(1)").0, 400);
        assert_eq!(post("url=file:///C:/a.html").0, 400);
        assert_eq!(post("url=two words").0, 400);
        let (_, json) =
            post("import=1&url=evil.example&title=x&url=:&title=y&url=b.example&title=B");
        assert_eq!(json.matches("url").count(), 2);
        let (_, json) = post("remove=https%3A%2F%2Fevil.example%2F");
        assert_eq!(json.matches("url").count(), 1);

        assert_eq!(
            ask("POST", "rust-browser://browser/open", true, "a b").0,
            200
        );
        assert_eq!(ran.take(), [Command::Open("a b".into())]);

        // A private window shows nothing of the others.
        let home = || ask("GET", "rust-browser://browser/data", false, "").1;
        history.visit("https://seen.example/", "Seen").unwrap();
        assert!(home().contains("seen.example") && home().contains(r#""report":{"days":["#));
        shared.private.set(true);
        let private = home();
        assert!(private.contains(r#"{"bookmarks":[],"recent":[]},"report":null,"#));
        assert!(!private.contains(".example"));
        shared.private.set(false);

        // The other lists.
        shared.tabs.borrow_mut().0.push(TabInfo {
            id: 7,
            url: "https://a.example/".into(),
            title: "\"\\\n".into(),
            pinned: true,
            ..Default::default()
        });
        assert_eq!(
            ask("GET", "rust-browser://browser/tabs/data", false, "").1,
            r#"{"tabs":[{"id":7,"title":"\"\\\u000a","url":"https://a.example/","state":"Pinned","active":true}],"reopen":false}"#
        );
        let history = shared.history.get().unwrap();
        let id = history
            .add_download(&Transfer {
                url: "https://a.example/f.zip".into(),
                path: r"C:\f.zip".into(),
                state: stored("active").into(),
                received: 5,
                total: 9,
            })
            .unwrap();
        assert_eq!(
            ask("GET", "rust-browser://browser/downloads/data", false, "").1,
            r#"[{"id":1,"url":"https://a.example/f.zip","path":"C:\\f.zip","state":"unfinished","received":5,"total":9}]"#
        );
        for (list, body, status) in [
            ("tabs", "close=7".into(), 200),
            ("history", "hours=0".into(), 200),
            ("history", "hours=x".into(), 500),
            ("settings", "set=theme&value=dark".into(), 200),
            ("settings", "set=report-days&value=7".into(), 200),
            ("settings", "set=report-days&value=9".into(), 500),
            ("settings", "set=theme&value=pink".into(), 500),
            ("settings", "set=folder&value=C:".into(), 500),
            ("settings", "set=place&value=Berlin".into(), 500),
            ("settings", "find=+".into(), 200),
            ("settings", "open=calc.exe".into(), 500),
            ("settings", "import=..".into(), 500),
            (
                "settings",
                "permission=camera&site=https://a.example/x&access=block".into(),
                200,
            ),
            (
                "settings",
                "permission=root&site=https://a.example&access=allow".into(),
                500,
            ),
            (
                "settings",
                "permission=camera&site=file:///C:/&access=allow".into(),
                500,
            ),
            ("settings", "hours=0&cache=on&sites=on".into(), 200),
            ("downloads", format!("id={id}&do=pause"), 500),
            ("downloads", format!("id={id}&do=retry"), 200),
            ("downloads", format!("id={id}&do=remove"), 200),
            ("downloads", format!("id={id}&do=retry"), 500),
        ] {
            let uri = format!("rust-browser://browser/{list}");
            assert_eq!(ask("POST", &uri, false, &body).0, 403, "sent by a site");
            assert_eq!(ask("POST", &uri, true, &body).0, status, "{body}");
        }
        assert_eq!(
            ran.take(),
            [
                Command::CloseId(7),
                Command::Clear(Kind::History, 0),
                Command::Settings,
                Command::Settings,
                Command::Permit(shared.exceptions.borrow()[0].clone()),
                Command::Clear(Kind::Cache, 0),
                Command::Clear(Kind::Sites, 0),
                Command::Open("https://a.example/f.zip".into())
            ]
        );
    }
}
