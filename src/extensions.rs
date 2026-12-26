//! Extensions: adding them from a store, a file or a folder, keeping them up to date, turning them on
//! and off, removing them, and their pop-ups. The page engine runs them, and `pages/extensions.js`
//! explains what they may do.

use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime},
};

use rusqlite::{Connection, OptionalExtension};
use rust_glass::{
    Context,
    prelude::vec2,
    winit::dpi::{PhysicalPosition, PhysicalSize},
};

use crate::{
    Browser,
    address::HOME,
    engine::{self, Page, PageEvent},
    history::{History, KeptExtension},
    home::quote,
    menu::Overlay,
    report,
    store::{self, Package, Store},
    system::{self, Pick},
    toolbar::{self, Shown},
    update,
};

/// How often to look whether it is time to look for updates, in seconds.
const LOOK_EVERY: f64 = 30.0 * 60.0;
/// How often to look for updates, in seconds. All windows together do it once.
const UPDATE_EVERY: i64 = 6 * 60 * 60;
/// The size of a pop-up until it says how large it wants to be.
const POPUP: [u32; 2] = [360, 600];
/// What pop-ups may be at most and have to be at least, as in Chrome.
const POPUP_LIMITS: [[f32; 2]; 2] = [[60.0, 40.0], [800.0, 600.0]];
/// Permissions that nobody has to agree to when an update adds them.
const HARMLESS: [&str; 12] = [
    "activeTab",
    "alarms",
    "contextMenus",
    "fontSettings",
    "idle",
    "menus",
    "offscreen",
    "scripting",
    "sidePanel",
    "storage",
    "tts",
    "unlimitedStorage",
];

/// What the page engine says about an extension.
#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub on: bool,
}

/// What to do with extensions.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Ask for the folder or file of a new one.
    PickFolder,
    PickFile,
    /// Get the one that the page in view is about.
    Get,
    /// Get the newest version of the one with this id.
    Renew(String),
    /// Add the one that was found, or not.
    Add(bool),
    Turn(String, bool),
    Remove(String),
}

/// An extension whose files are there, but that is not added yet.
#[derive(Debug)]
pub struct Offer {
    folder: PathBuf,
    /// As JSON.
    manifest: String,
    name: String,
}

/// What a thread has found.
pub enum Found {
    /// `None` if nothing was picked.
    New(Option<Offer>),
    Update(Offer),
    /// The update of the extension with this id to this version needs an answer, as it wants more.
    WantsMore(String, String),
    /// The updates can't be reached.
    Unknown(String),
}

pub type Finding = Result<Found, String>;

/// An extension that may have an update.
struct Known {
    store: Store,
    id: String,
    version: String,
    manifest: String,
    /// The version that waits for an answer.
    asks: Option<String>,
}

/// The pop-up of an extension.
pub struct Popup {
    page: Page,
    /// As the id of a tab.
    id: u64,
    /// The tab that it is about.
    about: u64,
    /// Whether it is in view, and not only loading.
    shown: bool,
    placed: [i32; 4],
}

#[derive(Default)]
pub struct State {
    /// What the page engine has. `None` until it says so.
    running: Option<Vec<Extension>>,
    offer: Option<Offer>,
    /// Something is not done yet.
    busy: bool,
    /// `running` changed since the page engine said so.
    stale: bool,
    problem: String,
}

impl State {
    /// What the extensions page shows, as JSON.
    pub fn json(
        &self,
        history: Option<&History>,
        private: bool,
        on: bool,
    ) -> rusqlite::Result<String> {
        let running = self.running.as_deref().unwrap_or_default();
        let kept = history.filter(|_| self.running.is_some());
        let kept = kept.map_or(Ok(Vec::new()), History::extensions)?;
        let all = kept.iter().map(|k| {
            let manifest = manifest_of(k);
            let store = manifest.as_deref().and_then(store_of);
            // The engine drops an extension whose files have changed. What else it has are parts of
            // its own, such as the one for PDF files.
            let on = running.iter().find(|e| e.id == k.id).map(|e| e.on);
            format!(
                r#"{{"id":{},"name":{},"on":{},"store":{},"asks":{},"manifest":{}}}"#,
                quote(&k.id),
                quote(&k.name),
                on.map_or("null".into(), |on| on.to_string()),
                store.is_some(),
                k.asks.as_deref().map_or("null".into(), quote),
                manifest.as_deref().unwrap_or("null"),
            )
        });
        let offer = self
            .offer
            .as_ref()
            .map(|o| format!(r#"{{"name":{},"manifest":{}}}"#, quote(&o.name), o.manifest));
        Ok(format!(
            r#"{{"all":[{}],"offer":{},"busy":{},"problem":{},"updates":{on},"private":{private}}}"#,
            all.collect::<Vec<_>>().join(","),
            offer.as_deref().unwrap_or("null"),
            self.busy || self.stale || self.running.is_none(),
            quote(&self.problem),
        ))
    }
}

impl Browser {
    pub(crate) fn change_extension(&mut self, ctx: &mut Context, change: Change) {
        let shared = self.shared.clone();
        let page = self.pages[self.active].as_ref();
        let (Some(page), Some(window), false) = (page, self.window(), self.private()) else {
            return;
        };
        let mut state = shared.extensions.borrow_mut();
        // The page shows what is going on, and then nothing else can be chosen there.
        if state.busy {
            return;
        }
        state.problem.clear();
        let done = self.on_event(ctx, 0);
        match change {
            Change::PickFolder | Change::PickFile => {
                let send = self.found(ctx);
                let start = std::env::var("USERPROFILE").unwrap_or_default() + r"\Downloads";
                let folder = change == Change::PickFolder;
                let pick = if folder {
                    Pick::Folder
                } else {
                    Pick::Extension
                };
                system::ask(window, start, pick, move |path| {
                    let take = |path: String| {
                        if folder {
                            return take(Path::new(&path));
                        }
                        unpack(&Package::read(fs::read(path)?)?)
                    };
                    let picked = path.map(take).transpose().map(Found::New);
                    send(picked.map_err(|error| error.to_string()));
                });
                state.busy = true;
            }
            Change::Get | Change::Renew(_) => {
                let wanted = if let Change::Renew(id) = change {
                    let kept = shared.history.get().and_then(|h| report(h.extensions()));
                    let kept = kept.into_iter().flatten().find(|k| k.id == id);
                    let store = kept.and_then(|k| store_of(&manifest_of(&k)?));
                    store.map(|store| (store, id))
                } else {
                    store::on_page(&self.info[self.active].url)
                };
                let Some((store, id)) = wanted else {
                    return;
                };
                let (send, engine) = (self.found(ctx), self.engine_version());
                thread::spawn(move || {
                    let get = || {
                        let found = store.newest(&[(id.clone(), "0".into())], &engine)?;
                        let version = found.into_iter().find(|v| v.id == id);
                        let version = version.ok_or("the store has no version for this browser")?;
                        unpack(&version.download()?)
                    };
                    send(
                        get().map(|o| Found::New(Some(o))).map_err(|error| {
                            format!("It can't be fetched from the store: {error}")
                        }),
                    );
                });
                state.busy = true;
                drop(state);
                // Asks there whether to add it.
                let page = format!("{HOME}extensions");
                if self.info[self.active].url != page {
                    self.open_tab(ctx, &page);
                }
            }
            Change::Add(add) => {
                let Some(offer) = state.offer.take() else {
                    return;
                };
                if !add {
                    remove_files(&offer.folder);
                } else if report(page.add_extension(&offer.folder, done)).is_some() {
                    state.busy = true;
                } else {
                    remove_files(&offer.folder);
                    state.problem = "The page engine can't add extensions.".into();
                }
            }
            Change::Turn(id, on) => {
                state.busy = report(page.change_extension(id, Some(on), done)).is_some();
            }
            Change::Remove(id) => {
                state.busy = report(page.change_extension(id, None, done)).is_some();
            }
        }
    }

    /// Gives what a thread has found to [`Browser::use_found`].
    fn found(&self, ctx: &Context) -> impl Fn(Finding) + Send + use<> {
        let (sender, waker) = (self.offered.0.clone(), ctx.waker());
        move |found| {
            // Fails only if the browser was closed meanwhile.
            let _ = sender.send(found);
            if let Some(waker) = &waker {
                waker.wake();
            }
        }
    }

    fn engine_version(&self) -> String {
        let engine = self.shared.engine.borrow();
        let version = engine.as_ref().and_then(|e| report(e.version()));
        // Beta versions have a word after the number.
        let version = version.unwrap_or_default();
        version.split(' ').next().unwrap_or_default().into()
    }

    pub(crate) fn use_found(&self, ctx: &Context, found: Finding) {
        let history = self.shared.history.get();
        let mut state = self.shared.extensions.borrow_mut();
        match found {
            Ok(Found::New(offer)) => {
                state.busy = false;
                state.offer = offer;
            }
            Err(problem) => {
                state.busy = false;
                state.problem = problem;
            }
            Ok(Found::Update(offer)) => {
                let page = self.pages[self.active].as_ref();
                let done = self.on_event(ctx, 0);
                if page
                    .and_then(|p| report(p.add_extension(&offer.folder, done)))
                    .is_none()
                {
                    remove_files(&offer.folder);
                }
            }
            Ok(Found::WantsMore(id, version)) => {
                history.and_then(|h| report(h.ask_for_extension(&id, &version)));
            }
            Ok(Found::Unknown(error)) => {
                eprintln!("no updates for extensions: {error}");
                // Tries again the next time that a window looks.
                history.and_then(|h| report(h.set(CHECKED, "0")));
            }
        }
    }

    /// Looks for updates of the browser and of extensions if it is time for that.
    pub(crate) fn look_for_updates(&mut self, ctx: &mut Context) {
        if ctx.time < self.look_at {
            let wait = Duration::from_secs_f64(self.look_at - ctx.time);
            return ctx.request_repaint_after(wait);
        }
        self.look_at = ctx.time + LOOK_EVERY;
        let shared = self.shared.clone();
        if let Some(history) = shared.history.get().filter(|_| !self.private()) {
            update::look(history);
        }
        let state = shared.extensions.borrow();
        let (Some(history), Some(running), false, true) = (
            shared.history.get(),
            &state.running,
            self.private(),
            self.is("extension-updates", "on"),
        ) else {
            return;
        };
        let kept = report(history.extensions()).unwrap_or_default();
        if kept.is_empty() || report(history.claim(CHECKED, UPDATE_EVERY)) != Some(true) {
            return;
        }
        remove_leftovers(&kept);
        // Adding a new version also turns it on, so the others wait until they are used again.
        let on = |id: &str| running.iter().any(|e| e.id == id && e.on);
        let known = kept.into_iter().filter(|k| on(&k.id)).filter_map(|k| {
            let manifest = manifest_of(&k)?;
            Some(Known {
                store: store_of(&manifest)?,
                version: text(&manifest, "$.version")?,
                id: k.id,
                asks: k.asks,
                manifest,
            })
        });
        let known: Vec<_> = known.collect();
        let (send, engine) = (self.found(ctx), self.engine_version());
        thread::spawn(move || {
            for store in [Store::Chrome, Store::Edge] {
                let known: Vec<_> = known.iter().filter(|k| k.store == store).collect();
                if let Err(error) = update(store, &known, &engine, &send) {
                    send(Ok(Found::Unknown(error.to_string())));
                }
            }
        });
    }

    /// Does what the page engine reports about extensions, and returns all else.
    pub(crate) fn extension_event(
        &mut self,
        ctx: &mut Context,
        id: u64,
        event: PageEvent,
    ) -> Option<PageEvent> {
        if self.popup.as_ref().is_some_and(|p| p.id == id) {
            self.popup_event(ctx, event);
            return None;
        }
        let history = self.shared.history.get();
        let mut state = self.shared.extensions.borrow_mut();
        match event {
            PageEvent::Extensions(running) => {
                state.running = Some(running);
                state.stale = false;
                return None;
            }
            PageEvent::ExtensionAdded(folder, Ok(new)) => {
                match history.and_then(|h| report(h.add_extension(&new, &folder))) {
                    // The same extension was there before, with other files.
                    Some(Some(old)) => remove_files(Path::new(&old)),
                    Some(None) => {}
                    // It must not run without being in the list.
                    None => {
                        state.problem = "It can't be added to the list of extensions.".into();
                        if let Some(page) = &self.pages[self.active] {
                            let done = self.on_event(ctx, 0);
                            report(page.change_extension(new.id, None, done));
                        }
                        remove_files(&folder);
                    }
                }
            }
            PageEvent::ExtensionAdded(folder, Err(error)) => {
                remove_files(&folder);
                state.problem = format!("The page engine did not accept it: {error}");
            }
            PageEvent::ExtensionChanged(id, Ok(true)) => {
                let folder = history.and_then(|h| report(h.remove_extension(&id)));
                if let Some(folder) = folder.flatten() {
                    remove_files(Path::new(&folder));
                }
            }
            PageEvent::ExtensionChanged(_, Ok(false)) => {}
            PageEvent::ExtensionChanged(_, Err(error)) => {
                state.problem = format!("That didn't work: {error}");
            }
            other => return Some(other),
        }
        state.busy = false;
        if let Some(page) = &self.pages[self.active] {
            state.stale = report(page.extensions(self.on_event(ctx, 0))).is_some();
        }
        drop(state);
        self.tell_others();
        None
    }
    /// Shows the extensions that have something to open.
    pub(crate) fn show_extensions(&mut self, ctx: &mut Context) {
        let shared = self.shared.clone();
        let state = shared.extensions.borrow();
        let kept = shared.history.get().and_then(|h| report(h.extensions()));
        let kept = kept.unwrap_or_default();
        let running = state.running.as_deref().unwrap_or_default();
        for old in std::mem::take(&mut self.toolbar.extensions) {
            for image in old.icon.into_iter().flatten() {
                ctx.remove_image(image);
            }
        }
        let size = crate::icon_size(ctx);
        for k in kept
            .iter()
            .filter(|k| running.iter().any(|e| e.id == k.id && e.on))
        {
            let Some(manifest) = manifest_of(k) else {
                continue;
            };
            // Paths in a manifest start at the folder, and those of others are not there.
            let icon =
                icon_path(&manifest).map(|p| Path::new(&k.folder).join(p.trim_start_matches('/')));
            let icon = icon.filter(|p| {
                fs::canonicalize(p).is_ok_and(|p| {
                    fs::canonicalize(&k.folder).is_ok_and(|folder| p.starts_with(folder))
                })
            });
            let icon = icon.and_then(|p| engine::icon(&fs::read(p).ok()?, size).ok());
            let page = ["$.action", "$.browser_action", "$.page_action"].into_iter();
            let page = page
                .filter_map(|a| text(&manifest, &format!("{a}.default_popup")))
                .next();
            self.toolbar.extensions.push(Shown {
                name: k.name.clone(),
                icon: icon.map(|pixels| crate::add_icon(ctx, pixels)),
                popup: page.filter(|p| !p.is_empty()).and_then(|page| {
                    let base = url::Url::parse(&format!("chrome-extension://{}/", k.id)).ok()?;
                    Some(base.join(&page).ok()?.into())
                }),
            });
        }
        self.toolbar.open(Overlay::Extensions);
    }

    /// Starts to load a pop-up. It is shown once it says how large it is.
    pub(crate) fn open_popup(&mut self, ctx: &mut Context, url: &str) {
        self.close_popup();
        let (id, about) = (self.next_id, self.info[self.active].id);
        self.next_id += 1;
        // Out of view, but not hidden, as a hidden page does not find out its size.
        let scale = |points: u32| (points as f32 * ctx.pixels_per_point) as u32;
        let below = (ctx.screen.height() * ctx.pixels_per_point) as i32;
        let bounds = wry::Rect {
            position: PhysicalPosition::new(0, below).into(),
            size: PhysicalSize::new(scale(POPUP[0]), scale(POPUP[1])).into(),
        };
        let Some(page) = self.open_page_at(ctx, id, "about:blank", bounds) else {
            return;
        };
        // Extensions make them as large as fits at this zoom.
        report(page.zoom(0, 1.0));
        let current = self.pages[self.active].as_ref();
        let started = page.show_popup(current, url.into(), self.on_event(ctx, id));
        if report(started).is_some() {
            self.popup = Some(Popup {
                page,
                id,
                about,
                shown: false,
                placed: [0; 4],
            });
        }
    }

    fn popup_event(&mut self, ctx: &mut Context, event: PageEvent) {
        let Some(popup) = &mut self.popup else {
            return;
        };
        match event {
            PageEvent::Size(size) => {
                let [least, most] = POPUP_LIMITS;
                let points = |i: usize| size[i] as f32 / ctx.pixels_per_point;
                let fit = |i: usize| points(i).clamp(least[i], most[i]);
                let size = vec2(fit(0), fit(1));
                // A page that is as large as its window would creep, as both round their size.
                if let Some(Overlay::Popup(now)) = self.toolbar.overlay
                    && popup.shown
                    && (now.x - size.x).abs() <= 2.0
                    && (now.y - size.y).abs() <= 2.0
                {
                    return;
                }
                if !std::mem::replace(&mut popup.shown, true) {
                    self.toolbar.open(Overlay::Popup(size));
                } else if matches!(self.toolbar.overlay, Some(Overlay::Popup(_))) {
                    self.toolbar.overlay = Some(Overlay::Popup(size));
                }
                ctx.request_repaint();
            }
            PageEvent::Left if popup.shown => {
                self.toolbar.overlay = None;
                self.close_popup();
            }
            PageEvent::OpenTab(url) => {
                self.open_tab(ctx, &url);
            }
            PageEvent::Download(download) => {
                let id = popup.id;
                self.track(id, download);
            }
            PageEvent::Save(save) => {
                let id = popup.id;
                self.ask_for_place(ctx, id, save);
            }
            _ => {}
        }
    }

    pub(crate) fn close_popup(&mut self) {
        let Some(popup) = self.popup.take() else {
            return;
        };
        if self.shared.downloading(popup.id) {
            report(popup.page.set_visible(false));
            self.finishing.push((popup.id, popup.page));
        }
    }

    /// Fits the pop-up into its panel, or closes it if that is gone.
    pub(crate) fn place_popup(&mut self, ctx: &Context) {
        let about = self.info[self.active].id;
        let Some(popup) = &mut self.popup else {
            return;
        };
        let open = matches!(self.toolbar.overlay, Some(Overlay::Popup(_)));
        if popup.about != about || popup.shown && !open {
            return self.close_popup();
        }
        let Some(panel) = self.toolbar.panel.filter(|_| popup.shown) else {
            return;
        };
        let inner = panel.shrink(toolbar::POPUP_EDGE);
        let pixels = |points: f32| (points * ctx.pixels_per_point).round() as i32;
        let place = [inner.min.x, inner.min.y, inner.width(), inner.height()].map(pixels);
        if place != popup.placed {
            let first = popup.placed == [0; 4];
            popup.placed = place;
            let [x, y, width, height] = place;
            report(popup.page.set_bounds(wry::Rect {
                position: PhysicalPosition::new(x, y).into(),
                size: PhysicalSize::new(width, height).into(),
            }));
            if first {
                report(popup.page.focus());
            }
        }
    }
}

/// The setting that says when updates were looked for, in seconds since 1970.
const CHECKED: &str = "extensions-checked";

/// Fetches the updates of extensions from this store.
fn update(
    store: Store,
    known: &[&Known],
    engine: &str,
    send: &impl Fn(Finding),
) -> Result<(), Box<dyn Error>> {
    if known.is_empty() {
        return Ok(());
    }
    let asked: Vec<_> = known
        .iter()
        .map(|k| (k.id.clone(), k.version.clone()))
        .collect();
    for new in store.newest(&asked, engine)? {
        let Some(old) = known.iter().find(|k| k.id == new.id) else {
            continue;
        };
        if !store::is_newer(&new.version, &old.version) || old.asks.as_ref() == Some(&new.version) {
            continue;
        }
        let offer = unpack(&new.download()?)?;
        if wants_more(&old.manifest, &offer.manifest)? {
            remove_files(&offer.folder);
            send(Ok(Found::WantsMore(new.id, new.version)));
        } else {
            send(Ok(Found::Update(offer)));
        }
    }
    Ok(())
}

/// Whether the new manifest asks for something that the old one did not.
fn wants_more(old: &str, new: &str) -> rusqlite::Result<bool> {
    let rights = |manifest: &str| -> rusqlite::Result<BTreeSet<String>> {
        Connection::open_in_memory()?
            .prepare(
                "SELECT value FROM json_each(?1, '$.permissions')
                 UNION SELECT value FROM json_each(?1, '$.host_permissions')
                 UNION SELECT m.value FROM json_each(?1, '$.content_scripts') s, json_each(s.value, '$.matches') m",
            )?
            .query_map([manifest], |row| row.get(0))?
            .collect()
    };
    let old = rights(old)?;
    let is_site = |right: &str| right == "<all_urls>" || right.contains("://");
    let has = |right: &str| old.contains(right);
    let everywhere = has("<all_urls>") || has("*://*/*") || has("http://*/*") && has("https://*/*");
    Ok(rights(new)?
        .iter()
        .any(|right| !(has(right) || HARMLESS.contains(&&**right) || everywhere && is_site(right))))
}

/// JSON that people wrote, with comments and so on, as JSON that all programs read. `key` says who
/// signed an extension, which gives it the same id as elsewhere.
fn json(manifest: &str, key: Option<&[u8]>) -> rusqlite::Result<String> {
    let db = Connection::open_in_memory()?;
    match key {
        Some(key) => db.query_row(
            "SELECT json_set(?1, '$.key', ?2)",
            [manifest, &system::base64(key)],
            |row| row.get(0),
        ),
        None => db.query_row("SELECT json(?1)", [manifest], |row| row.get(0)),
    }
}

/// The text at a place in JSON, if there is one.
fn text(json: &str, path: &str) -> Option<String> {
    let db = report(Connection::open_in_memory())?;
    let found = "SELECT json_extract(?1, ?2) WHERE json_type(?1, ?2) = 'text'";
    let found = db.query_row(found, [json, path], |row| row.get(0));
    report(found.optional())?
}

fn store_of(manifest: &str) -> Option<Store> {
    Store::of(&text(manifest, "$.update_url")?)
}

/// The smallest icon that is still sharp.
fn icon_path(manifest: &str) -> Option<String> {
    let db = report(Connection::open_in_memory())?;
    let found = "SELECT value FROM (
             SELECT key, value, type FROM json_each(?1, '$.icons')
             UNION ALL SELECT key, value, type FROM json_each(?1, '$.action.default_icon')
         ) WHERE type = 'text' ORDER BY key + 0 < 32, key + 0 LIMIT 1";
    let found = db.query_row(found, [manifest], |row| row.get(0));
    report(found.optional())?
}

/// The name for people. That in the manifest may only say where to look for it.
fn name(folder: &Path, manifest: &str) -> Option<String> {
    let name = text(manifest, "$.name")?;
    let Some(key) = name
        .strip_prefix("__MSG_")
        .and_then(|n| n.strip_suffix("__"))
    else {
        return Some(name);
    };
    let locale = text(manifest, "$.default_locale").filter(|l| !l.contains(['/', '\\', '.']))?;
    let texts = fs::read(folder.join("_locales").join(locale).join("messages.json")).ok()?;
    let texts = String::from_utf8_lossy(&texts);
    let db = report(Connection::open_in_memory())?;
    let found = "SELECT value ->> 'message' FROM json_each(?1) WHERE key = ?2 COLLATE NOCASE";
    db.query_row(found, [texts.trim_start_matches('\u{feff}'), key], |row| {
        row.get(0)
    })
    .ok()
}

fn manifest_of(kept: &KeptExtension) -> Option<String> {
    json(&read_manifest(Path::new(&kept.folder)).ok()?, None).ok()
}

/// Deletes files that were never added, for example as the browser was closed before.
fn remove_leftovers(kept: &[KeptExtension]) {
    const OLD: Duration = Duration::from_secs(24 * 60 * 60);
    let entries = all_files().and_then(fs::read_dir);
    for entry in entries.into_iter().flatten().flatten() {
        let path = entry.path();
        let old = entry.metadata().and_then(|m| m.modified());
        let old = old.is_ok_and(|time| time.elapsed().is_ok_and(|age| age > OLD));
        if old && !kept.iter().any(|k| Path::new(&k.folder) == path) {
            remove_files(&path);
        }
    }
}

/// Where the files of all extensions are.
fn all_files() -> std::io::Result<PathBuf> {
    Ok(engine::profile()?.join("extensions"))
}

/// Only removes what is in the folder for extensions, whatever the list of them says.
fn remove_files(folder: &Path) {
    if all_files().is_ok_and(|all| folder.parent() == Some(&all)) {
        report(fs::remove_dir_all(folder));
    }
}

fn read_manifest(folder: &Path) -> std::io::Result<String> {
    let text = fs::read(folder.join("manifest.json"))?;
    let text = String::from_utf8_lossy(&text);
    Ok(text.trim_start_matches('\u{feff}').into())
}

/// Copies an extension, as the engine uses its files from where they are for as long as it is there.
fn take(folder: &Path) -> Result<Offer, Box<dyn Error>> {
    if read_manifest(folder).is_err() {
        return Err(
            "There is no extension in this folder. Pick the one with manifest.json.".into(),
        );
    }
    offer(None, |own| Ok(copy(folder, own)?))
}

fn unpack(package: &Package) -> Result<Offer, Box<dyn Error>> {
    offer(package.key.as_deref(), |own| package.unpack(own))
}

/// Makes a folder for an extension, which `fill` puts its files into.
fn offer(
    key: Option<&[u8]>,
    fill: impl FnOnce(&Path) -> Result<(), Box<dyn Error>>,
) -> Result<Offer, Box<dyn Error>> {
    let now = SystemTime::UNIX_EPOCH.elapsed()?.as_nanos();
    // Never one that was used before, as the engine tells extensions apart by their folder.
    let own = all_files()?.join(now.to_string());
    fs::create_dir_all(&own)?;
    let ready = || -> Result<Offer, Box<dyn Error>> {
        fill(&own).map_err(|error| format!("Its files can't be copied: {error}"))?;
        // Added by the store, and refused by the engine.
        let _ = fs::remove_dir_all(own.join("_metadata"));
        let manifest = read_manifest(&own).map_err(|_| "There is no extension in this file.")?;
        let manifest = json(&manifest, key).map_err(|_| "Its file manifest.json can't be read.")?;
        if key.is_some() {
            fs::write(own.join("manifest.json"), &manifest)?;
        }
        Ok(Offer {
            name: name(&own, &manifest).unwrap_or_else(|| "this extension".into()),
            folder: own.clone(),
            manifest,
        })
    };
    ready().inspect_err(|_| remove_files(&own))
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, name) = (entry.file_type()?, entry.file_name());
        let to = to.join(name);
        if kind.is_dir() {
            fs::create_dir(&to)?;
            copy(&entry.path(), &to)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_an_extension() {
        let folder = std::env::temp_dir().join(format!("rust-browser-{}", std::process::id()));
        let (from, to) = (folder.join("from"), folder.join("to"));
        for folder in [from.join("_locales/en"), to.clone()] {
            fs::create_dir_all(folder).unwrap();
        }
        assert!(read_manifest(&from).is_err());
        fs::write(from.join("manifest.json"), "\u{feff}{}").unwrap();
        fs::write(from.join("_locales/en/messages.json"), "{}").unwrap();
        copy(&from, &to).unwrap();
        assert_eq!(read_manifest(&to).unwrap(), "{}");
        assert!(to.join("_locales/en/messages.json").exists());
        remove_files(&to);
        assert!(to.exists(), "belongs to someone else");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn lists_extensions() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let new = |id: &str| Extension {
            id: id.into(),
            name: "A \"b\"".into(),
            on: true,
        };
        history
            .add_extension(&new("a"), Path::new("C:\\none"))
            .unwrap();
        history
            .add_extension(&new("b"), Path::new("C:\\none"))
            .unwrap();
        let state = State {
            running: Some(vec![new("a"), new("part of the engine")]),
            ..Default::default()
        };
        assert_eq!(
            state.json(Some(&history), false, true).unwrap(),
            r#"{"all":[{"id":"a","name":"A \"b\"","on":true,"store":false,"asks":null,"manifest":null},{"id":"b","name":"A \"b\"","on":null,"store":false,"asks":null,"manifest":null}],"offer":null,"busy":false,"problem":"","updates":true,"private":false}"#
        );
        history.ask_for_extension("a", "2").unwrap();
        assert_eq!(history.extensions().unwrap()[0].asks.as_deref(), Some("2"));
        history
            .add_extension(&new("a"), Path::new("C:\\new"))
            .unwrap();
        assert_eq!(
            history.extensions().unwrap()[0].asks,
            None,
            "it is the new one now"
        );
    }

    #[test]
    fn reads_manifests() {
        let manifest = json(
            "{// yes\n'name':'__MSG_N__','icons':{'16':'a','48':'b','128':'c'},}",
            Some(b"key"),
        )
        .unwrap();
        assert_eq!(text(&manifest, "$.key").as_deref(), Some("a2V5"));
        assert_eq!(icon_path(&manifest).as_deref(), Some("b"));
        assert_eq!(text(&manifest, "$.icons"), None, "is no text");
        assert_eq!(text(&manifest, "$.none"), None);
        assert!(json("no", None).is_err());
    }

    #[test]
    fn updates_do_not_get_more_by_themselves() {
        let old =
            r#"{"permissions":["tabs"],"content_scripts":[{"matches":["https://a.example/*"]}]}"#;
        let more = |new: &str| wants_more(old, new).unwrap();
        assert!(!more(old) && !more("{}"));
        assert!(!more(
            r#"{"permissions":["tabs","storage"],"host_permissions":["https://a.example/*"]}"#
        ));
        assert!(more(r#"{"permissions":["cookies"]}"#));
        assert!(more(
            r#"{"content_scripts":[{"matches":["https://b.example/*"]}]}"#
        ));
        let all = r#"{"host_permissions":["<all_urls>"]}"#;
        assert!(
            more(all)
                && !wants_more(all, r#"{"host_permissions":["https://b.example/*"]}"#).unwrap()
        );
    }
}
