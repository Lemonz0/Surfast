// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
mod ads;
mod engine;
mod extensions;
mod groups;
mod history;
mod home;
mod look;
mod menu;
mod panels;
mod passwords;
mod permission;
mod preview;
mod report;
mod settings;
mod shortcuts;
mod store;
mod system;
mod titlebar;
mod toolbar;
mod update;
mod weather;

use std::{
    cell::RefCell,
    collections::VecDeque,
    fmt::Display,
    ops::Range,
    path::Path,
    process,
    rc::Rc,
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use address::HOME;
use engine::{Ask, Download, Kind, Page, PageEvent, PageMenu, Pixels, Rules, Save};
use groups::{Group, count_tabs};
use history::{Bookmark, History, SavedTab};
use home::{Live, Shared};
use look::Look;
use menu::Overlay;
use panels::{Problem, Question};
use passwords::{Login, Sent};
use permission::{Access, Exception, Permission};
use preview::{PICTURE, Picture};
use rust_glass::{
    App, Color, Context, FrameInfo, ImageId, Options, Rect,
    context::HostCommand,
    run, vec2,
    winit::{
        raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle},
        window::Window,
    },
};
use settings::Settings;
use system::Pick;
use titlebar::Titlebar;
use toolbar::{Command, TabInfo, Toolbar};
use windows::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::IsIconic},
};
use wry::dpi::{PhysicalPosition, PhysicalSize};

const KEY: &str = "\u{e8d7}";
/// Starts a private window.
const PRIVATE: &str = "--private";

/// How long a page may take to draw itself before it is shown anyway, in seconds.
const ARRIVAL: f64 = 0.4;

/// How long nothing must happen before Home is loaded for the next new tab, in seconds.
const CALM: f64 = 1.0;

type Picked = (Option<usize>, Option<String>);
type Verified = (i64, Result<(), String>);

/// The window the pages are placed in.
struct Parent(RawWindowHandle);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: rust-glass drops the app, and this with it, before the window.
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

/// Home, loaded out of view for the next new tab, as that takes about 100 ms.
struct Spare {
    id: u64,
    page: Page,
    loaded: bool,
}

/// What a page waits for the user to answer.
enum Wait {
    Permission(Ask),
    /// To fill in one of these logins, by id and name. The first is offered.
    Fill {
        site: String,
        logins: Vec<(i64, String)>,
    },
    /// To save a login, or the new password of one. Other pages do not end this until a time.
    Save {
        login: Login,
        replaces: bool,
        until: f64,
    },
}

/// Tabs that were closed together.
struct Closed {
    tabs: Vec<SavedTab>,
    /// The tabs that were left and right of a whole group, by id. `None` for a single tab.
    beside: Option<[Option<u64>; 2]>,
}

/// What to close, by id.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Tab(u64),
    Group(u64),
    Window,
    /// The window, to open it again in the new version.
    Update,
}

/// Something that closes once its pages agree.
struct Closing {
    target: Target,
    /// The number of the question whether downloads may stop, which comes before those of pages.
    downloads: Option<u64>,
    /// The tabs that were asked, by id. The last one has not answered yet.
    asked: Vec<u64>,
    /// When to go on without an answer. `None` while the page asks the user.
    until: Option<Instant>,
    /// The question of the page has the keyboard.
    focused: bool,
}

impl Target {
    fn includes(self, tab: &TabInfo) -> bool {
        match self {
            Self::Tab(id) => tab.id == id,
            Self::Group(id) => tab.group == Some(id),
            Self::Window | Self::Update => true,
        }
    }
}

impl Closing {
    /// The number of the question about downloads, while that waits for an answer.
    fn asks_about_downloads(&self) -> Option<u64> {
        self.downloads.filter(|_| self.asked.is_empty())
    }

    /// The next tab whose page has to be asked. `pages` has the same length and order as `tabs`.
    fn next<P>(&self, tabs: &[TabInfo], pages: &[Option<P>]) -> Option<usize> {
        tabs.iter().zip(pages).position(|(tab, page)| {
            let asks = page.is_some() && tab.problem.is_none() && !tab.url.starts_with(HOME);
            self.target.includes(tab) && asks && !self.asked.contains(&tab.id)
        })
    }
}

/// How long a page may take to answer whether it may close. One that hangs never does.
const ANSWER: Duration = Duration::from_secs(5);

/// How long to offer to open a closed group again, in seconds.
const UNDO: f64 = 6.0;

struct Browser {
    /// What to open, if anything was asked for.
    start: Option<String>,
    parent: Option<Parent>,
    titlebar: Option<Rc<Titlebar>>,
    /// Read while the window is created, until `setup`.
    read: Option<JoinHandle<(Option<History>, Settings, Look)>>,
    toolbar: Toolbar,
    /// Same length and order as `info`. `None` for tabs from last time that were not selected yet,
    /// never for the active one.
    pages: Vec<Option<Page>>,
    info: Vec<TabInfo>,
    active: usize,
    /// Closed tabs that still download something, by id. The engine would stop reporting that.
    finishing: Vec<(u64, Page)>,
    next_id: u64,
    /// Keeps the engine running until the first tab does.
    warm: Option<Sender<()>>,
    /// Keeps the graphics driver loaded until the window shows.
    warm_graphics: Option<Sender<()>>,
    /// What the browser's own pages show.
    shared: Rc<Shared>,
    rules: Rc<Rules>,
    /// The default zoom as a factor.
    zoom: f64,
    /// See `History::version`.
    version: i64,
    /// The tabs as they were last saved.
    saved: Vec<SavedTab>,
    /// Questions of pages, by number and tab id. The first of the active tab is in view.
    asking: Vec<(u64, u64, Wait)>,
    next_question: u64,
    /// Downloads that wait for a place, by number.
    waiting: Vec<(usize, u64, Save)>,
    /// What was picked in dialogs: a place for the download with this number, or the folder.
    picked: (Sender<Picked>, Receiver<Picked>),
    /// Whether Windows confirmed that the user may see the password with this id.
    verified: (Sender<Verified>, Receiver<Verified>),
    sent: Sent,
    /// Extensions that threads have found.
    offered: (Sender<extensions::Finding>, Receiver<extensions::Finding>),
    /// The pop-up of an extension.
    popup: Option<extensions::Popup>,
    /// The menu of the page that is open.
    page_menu: Option<PageMenu>,
    /// Pictures of pages for the glass of menus, by tab id.
    pictures: (Sender<(u64, Pixels)>, Receiver<(u64, Pixels)>),
    /// When to see whether it is time to look for updates.
    look_at: f64,
    /// What the pages reported since the last frame, by tab id.
    events: Rc<RefCell<Vec<(u64, PageEvent)>>>,
    /// Shortcuts pressed since the last frame.
    pressed: Rc<RefCell<Vec<Command>>>,
    /// Commands of the toolbar that wait until the engine can be used.
    delayed: Vec<Command>,
    /// Where the active page was last placed: top, width and height in pixels.
    placed: [u32; 3],
    /// Where the window shows through the active page, in its pixels, and the radius of the corners.
    holes: Vec<([i32; 4], i32)>,
    /// The bar is in view in full screen, where it covers the top of the page.
    revealed: bool,
    /// The last one at the end.
    closed: Vec<Closed>,
    /// The first one is being asked about, the others wait for that.
    closing: VecDeque<Closing>,
    /// The tab that was left, by id, and when to hide it at the latest. The engine only takes a
    /// picture of a page that is not hidden.
    leaving: Option<(u64, f64)>,
    /// The tab that was selected but has not drawn its page yet, by id, and when to show it at the
    /// latest. Until then the last page stays in view, as an empty one would flash.
    arriving: Option<(u64, f64)>,
    /// The page of the selected tab that was closed, while it is still in view for that.
    covering: Option<Page>,
    /// The tab whose page was just opened, by id.
    fresh: Option<u64>,
    spare: Option<Spare>,
    /// When to load the next one.
    spare_at: f64,
    /// The tab that is being searched, by id.
    finding: Option<u64>,
    /// Whether the window is there.
    shown: bool,
}

impl App for Browser {
    fn window_created(&mut self, window: &Window) {
        self.parent = window.window_handle().ok().map(|h| Parent(h.as_raw()));
    }

    fn setup(&mut self, ctx: &mut Context) {
        if let Some(Ok((history, settings, look))) = self.read.take().map(JoinHandle::join) {
            if let Some(history) = history {
                self.version = report(history.version()).unwrap_or_default();
                let _ = self.shared.history.set(history);
            }
            self.zoom = settings.zoom();
            self.shared.settings.replace(settings);
            self.set_look(ctx, look);
        }
        self.toolbar.private = self.private();
        self.follow_settings();
        ctx.text.sans = "Segoe UI Variable".into();
        // Nothing here is monospace, so that font is the one of the icons.
        ctx.text.mono = "Segoe Fluent Icons".into();
        if let Some(window) = self.window() {
            shortcuts::watch(window, self.on_shortcut(ctx));
            let waker = ctx.waker();
            self.titlebar = Some(Titlebar::attach(window, move || {
                if let Some(waker) = &waker {
                    waker.wake();
                }
            }));
        }
    }

    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        if self.pages.is_empty() {
            return true;
        }
        self.ask_to_close(ctx, Target::Window);
        // Nothing is drawn while the window is minimized, so no answer would be read.
        let minimized = |window| unsafe { IsIconic(window) }.as_bool();
        if !self.closing.is_empty() && self.window().is_some_and(minimized) {
            ctx.show_window();
        }
        false
    }

    /// Opens the first page, which the engine can load while the graphics are still being set up.
    fn opening(&mut self, ctx: &mut Context) {
        let start = self.start.take();
        let again = start.as_deref() == Some(update::REOPEN);
        let (new, own) = (self.is("startup", "new") && !again, process::id());
        if let Some(history) = self.shared.history.get().filter(|_| new && !self.private()) {
            let count = history.count_closed(&|id| id != own && system::is_open(id));
            self.shared.offer.set(report(count).unwrap_or_default());
        }
        match start.filter(|_| !again) {
            Some(start) => {
                let start = address::to_url(&start, self.toolbar.engine);
                self.open_tab(ctx, start.as_str());
            }
            None => {
                let restored = !new && !self.private() && self.reopen_tabs(ctx, true);
                // Without the file it could never be done.
                let kept = self.shared.history.get().is_some();
                if kept && !self.private() && self.is("setup", "due") {
                    let setup = format!("{HOME}setup");
                    // It may be one of the tabs from last time.
                    match self.info.iter().position(|tab| tab.url == setup) {
                        Some(i) => self.select(ctx, i),
                        None => _ = self.open_tab(ctx, &setup),
                    }
                    self.command(ctx, Command::FocusPage);
                } else if !restored {
                    self.open_tab(ctx, HOME);
                }
            }
        }
        let active = self.info.get(self.active);
        if active.is_some_and(|tab| address::is_new_tab(&tab.url)) {
            self.command(ctx, Command::EditAddress);
        }
    }

    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        // The window shows after the first frame.
        if !self.shown && info.encode_ms > 0.0 {
            self.shown = true;
            self.warm_graphics = None;
            // benches/startup.rs times this line and "loaded".
            println!("window");
        }
        // No page could be opened, so the window closes.
        if self.pages.is_empty() {
            return;
        }
        // The engine lets the window draw while it waits for Windows. Opening a page would then wait
        // for the engine, and so forever.
        if engine::is_running() {
            let commands = self.toolbar.show(ctx, &self.info, self.active);
            self.delayed.extend(commands);
            ctx.request_repaint();
            return;
        }
        // Before the events, as those may move the tabs that these are about.
        for command in std::mem::take(&mut self.delayed) {
            self.command(ctx, command);
            // Closing the last tab ends the app.
            if self.pages.is_empty() {
                return;
            }
        }

        let events = self.events.take();
        for (id, event) in events {
            if let Some(spare) = self.spare.as_mut().filter(|spare| spare.id == id) {
                match event {
                    PageEvent::Loaded => spare.loaded = true,
                    PageEvent::Failed(Some(_)) => self.spare = None,
                    PageEvent::Stopped => self.stopped(),
                    _ => {}
                }
                continue;
            }
            let Some(event) = self.login_event(ctx, id, event) else {
                continue;
            };
            let Some(event) = self.extension_event(ctx, id, event) else {
                continue;
            };
            match event {
                PageEvent::Download(download) => {
                    self.track(id, download);
                    self.close_empty(ctx, id);
                    continue;
                }
                PageEvent::Save(save) => {
                    self.ask_for_place(ctx, id, save);
                    continue;
                }
                PageEvent::Exceptions(all) => {
                    self.shared.exceptions.replace(all.clone());
                    self.toolbar.kept = all;
                    continue;
                }
                PageEvent::Ask(ask) => {
                    self.ask_permission(id, ask);
                    continue;
                }
                PageEvent::Stopped => {
                    self.stopped();
                    continue;
                }
                PageEvent::DownloadChanged => {
                    report(self.shared.save_downloads());
                    let shared = &self.shared;
                    self.finishing.retain(|(id, _)| shared.downloading(*id));
                    continue;
                }
                _ => {}
            }
            // The tab may be closed by now.
            if let Some(i) = self.info.iter().position(|t| t.id == id) {
                self.page_event(ctx, i, event);
            }
            // Closing the last tab ends the app.
            if self.pages.is_empty() {
                return;
            }
        }
        while let Ok(picked) = self.picked.1.try_recv() {
            self.use_picked(ctx, picked);
        }
        while let Ok((id, result)) = self.verified.1.try_recv() {
            self.use_verified(id, result);
        }
        while let Ok(picked) = self.offered.1.try_recv() {
            self.use_found(ctx, picked);
        }
        while let Ok((id, picture)) = self.pictures.1.try_recv() {
            self.use_behind(ctx, id, picture);
        }
        self.check_logins(ctx, None);
        let version = self.shared.history.get().map(History::version);
        if let Some(version) = version.and_then(report)
            && version != self.version
        {
            self.version = version;
            self.read_settings(ctx);
        }
        let changed = self.titlebar.as_ref().map(|t| t.settings_changed.take());
        if changed == Some(true) {
            let look = look(&self.shared.settings.borrow());
            self.set_look(ctx, look);
        }
        if let Some(titlebar) = &self.titlebar {
            self.toolbar.caption = titlebar.caption();
            self.toolbar.middle_click = titlebar.middle_click.take();
        }
        let mut commands = self.pressed.take();
        match self.titlebar.as_ref().and_then(|t| t.chrome_click.take()) {
            Some(true) => commands.push(Command::Menu),
            Some(false) if self.toolbar.in_menu() => commands.push(Command::Menu),
            _ => {}
        }
        self.show_question();
        self.toolbar.can_reopen = !self.closed.is_empty();
        self.look_behind(ctx);
        commands.extend(self.toolbar.show(ctx, &self.info, self.active));
        if let Some(titlebar) = &self.titlebar {
            titlebar.targets.replace(self.toolbar.targets.clone());
        }
        for command in commands {
            // Closing the last tab ends the app.
            if self.pages.is_empty() {
                return;
            }
            self.command(ctx, command);
        }
        if !self.pages.is_empty() {
            debug_assert!(groups::in_order(&self.info, &self.toolbar.groups));
            self.follow_closing(ctx);
        }
        if !self.pages.is_empty() {
            let can_reopen = !self.closed.is_empty();
            let tabs = (self.info.clone(), self.active, can_reopen);
            self.shared.tabs.replace(tabs);
            self.end_find();
            if !matches!(self.toolbar.overlay, Some(Overlay::Page { .. })) {
                self.page_menu = None;
            }
            self.arrive(ctx);
            self.hide_left(ctx);
            self.place(ctx);
            self.place_popup(ctx);
            // A page that sleeps would not answer.
            if self.closing.is_empty() {
                self.sleep(ctx);
            }
            self.look_for_updates(ctx);
            self.save_tabs();
            self.keep_spare(ctx);
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(history) = self.shared.history.get().filter(|_| !self.private()) {
            let keep = self.is("startup", "restore") || update::reopens();
            report(history.end_window(process::id(), keep, &system::is_open));
        }
        self.rules.ads.save_counts();
    }
}

impl Browser {
    fn window(&self) -> Option<HWND> {
        match &self.parent {
            Some(Parent(RawWindowHandle::Win32(window))) => Some(HWND(window.hwnd.get() as _)),
            _ => None,
        }
    }

    fn private(&self) -> bool {
        self.shared.private.get()
    }

    fn is(&self, setting: &str, value: &str) -> bool {
        self.shared.settings.borrow().is(setting, value)
    }

    /// Shows the page of tab `i`, unless it has a problem, and gives it the keyboard.
    fn show_page(&self, i: usize) {
        let Some(page) = &self.pages[i] else { return };
        let works = self.info[i].problem.is_none();
        report(page.set_visible(works));
        // `follow_closing` gives the keyboard to the question of a page.
        if !self.toolbar.busy() && self.asks_to_stay() != Some(self.info[i].id) {
            report(if works {
                page.focus()
            } else {
                page.focus_window()
            });
        }
    }

    /// All pages are gone. They come back when their tabs are used.
    fn stopped(&mut self) {
        self.pages.iter_mut().for_each(|page| *page = None);
        self.popup = None;
        self.spare = None;
        self.covering = None;
        self.finishing.clear();
        self.asking.clear();
        self.waiting.clear();
        for tab in &mut self.info {
            tab.progress = None;
            tab.suspended = true;
        }
        let tab = &mut self.info[self.active];
        tab.suspended = false;
        tab.problem = Some(Problem::Crashed);
    }

    /// Asks for a permission, or refuses it if that is the answer for all sites.
    fn ask_permission(&mut self, tab: u64, ask: Ask) {
        if self.is(ask.permission.id(), "block") {
            report(ask.answer(Access::Block, false));
        } else {
            self.wait_for_answer(tab, Wait::Permission(ask));
        }
    }

    fn wait_for_answer(&mut self, tab: u64, wait: Wait) {
        self.asking.push((self.next_question, tab, wait));
        self.next_question += 1;
    }

    /// Refuses this time what a tab still asks for, or what is left of that at `time` if the tab
    /// only shows another page.
    fn dismiss_questions(&mut self, tab: u64, time: Option<f64>) {
        let ended = self.asking.extract_if(.., |(_, id, wait)| {
            let stays =
                matches!((wait, time), (Wait::Save { until, .. }, Some(now)) if now < *until);
            *id == tab && !stays
        });
        for (_, _, wait) in ended.collect::<Vec<_>>() {
            if let Wait::Permission(ask) = wait {
                report(ask.answer(Access::Ask, false));
            }
        }
        self.sent.quiet.retain(|id| *id != tab);
    }

    /// Shows the first question of the active tab while nothing else is open.
    fn show_question(&mut self) {
        let closing = self.closing.front();
        if let Some(number) = closing.and_then(Closing::asks_about_downloads) {
            let count = self.shared.running_downloads();
            if count > 0 {
                let one = count == 1;
                self.toolbar.question = Some(Question {
                    number,
                    site: if one {
                        "A download is still running".into()
                    } else {
                        format!("{count} downloads are still running")
                    },
                    icon: "\u{e896}",
                    wish: format!(
                        "Closing the window stops {}.",
                        if one { "it" } else { "them" }
                    ),
                    answers: ["Keep open", "Close anyway"],
                });
                if self.toolbar.overlay.is_none() && self.toolbar.editing.is_none() {
                    self.toolbar.overlay = Some(Overlay::Question);
                }
                return;
            }
            // They ended meanwhile. The user may have waited for just that, so the window stays.
            self.closing.clear();
            if self.toolbar.overlay == Some(Overlay::Question) {
                self.toolbar.overlay = None;
                self.toolbar.part = None;
                self.show_page(self.active);
            }
        }
        let tab = &self.info[self.active];
        let first = self.asking.iter().find(|(_, id, _)| *id == tab.id);
        let of = |name: &str| match name {
            "" => String::new(),
            name => format!(" of {name}"),
        };
        self.toolbar.question = first.map(|(number, _, wait)| match wait {
            Wait::Permission(ask) => Question {
                number: *number,
                site: ask.site.clone(),
                icon: ask.permission.icon(),
                wish: ask.permission.wish().into(),
                answers: ["Block", "Allow once"],
            },
            Wait::Fill { site, logins } => Question {
                number: *number,
                site: site.clone(),
                icon: KEY,
                wish: format!("Fill in the password{}?", of(&logins[0].1)),
                answers: [
                    if logins.len() > 1 {
                        "Other login"
                    } else {
                        "Not now"
                    },
                    "Fill in",
                ],
            },
            Wait::Save {
                login, replaces, ..
            } => Question {
                number: *number,
                site: login.site.clone(),
                icon: KEY,
                wish: if *replaces {
                    format!("Save the new password{}?", of(&login.name))
                } else {
                    format!("Save the password{}?", of(&login.name))
                },
                answers: [if *replaces { "Not now" } else { "Never here" }, "Save"],
            },
        });
        let shown = self.toolbar.overlay == Some(Overlay::Question);
        if self.toolbar.question.is_none() {
            if shown {
                self.toolbar.overlay = None;
            }
        } else if self.toolbar.overlay.is_none() && self.toolbar.editing.is_none() {
            self.toolbar.overlay = Some(Overlay::Question);
        }
    }

    fn set_look(&mut self, ctx: &mut Context, look: Look) {
        self.toolbar.look = look;
        ctx.theme.dark = look.dark;
        ctx.clear_color = look.base;
    }

    /// Reads the settings again, which another window may have changed, and follows them.
    fn read_settings(&mut self, ctx: &mut Context) {
        let settings = self.shared.history.get().map(History::settings);
        let Some(settings) = settings.and_then(report) else {
            return;
        };
        let changed = settings != *self.shared.settings.borrow();
        self.shared.settings.replace(settings);
        if changed {
            self.apply_settings(ctx);
        }
    }

    /// Makes everything follow the settings.
    fn apply_settings(&mut self, ctx: &mut Context) {
        self.follow_settings();
        // The next one follows them too.
        self.spare = None;
        let settings = self.shared.settings.borrow().clone();
        self.set_look(ctx, look(&settings));
        // Tabs keep a zoom of their own until the default changes.
        if std::mem::replace(&mut self.zoom, settings.zoom()) != settings.zoom() {
            for page in self.pages.iter().flatten() {
                report(page.zoom(0, settings.zoom()));
            }
        }
        if let Some(page) = &self.pages[self.active] {
            self.prepare(ctx, page);
        }
        for (page, tab) in self.pages.iter().zip(&self.info) {
            // That would wake a suspended one, see `select`.
            if let Some(page) = page.as_ref().filter(|_| !tab.suspended) {
                report(page.show_theme(settings.get("theme")));
            }
        }
        for tab in &mut self.info {
            tab.sleep_at = ctx.time + settings.sleep_after().unwrap_or_default();
        }
        ctx.request_repaint();
    }

    /// The part that needs no page.
    fn follow_settings(&mut self) {
        let settings = self.shared.settings.borrow();
        self.toolbar.engine = address::engine(settings.get("search"));
        self.rules.popups.set(settings.is("popups", "allow"));
        self.rules.ask.set(settings.is("ask", "on"));
        let file = || Some(report(engine::profile())?.join("ads.dat"));
        self.rules.ads.follow(&settings, file);
        if !self.private() {
            let file = || Some(report(engine::profile())?.join("history.db"));
            self.rules.ads.count_in(file);
        }
        let refused = Permission::ALL
            .into_iter()
            .filter(|p| settings.is(p.id(), "block"));
        self.toolbar.refused = refused.collect();
    }

    /// Sets what counts for all pages, through one of them.
    fn prepare(&self, ctx: &Context, page: &Page) {
        let settings = self.shared.settings.borrow();
        report(page.set_preferences(
            settings.get("theme"),
            settings.get("tracking"),
            settings.is("autofill", "on"),
        ));
        report(page.exceptions(self.on_event(ctx, 0)));
        report(page.extensions(self.on_event(ctx, 0)));
        let folder = settings.get("folder");
        if !folder.is_empty() {
            report(page.set_download_folder(folder));
        }
        if let Some(folder) = report(page.download_folder()) {
            self.shared.folder.replace(folder);
        }
    }

    /// Opens the tabs of windows that are not open any more, and selects one. Returns whether there
    /// were any. `starting` says that this window has no tabs yet.
    fn reopen_tabs(&mut self, ctx: &mut Context, starting: bool) -> bool {
        let Some(history) = self.shared.history.get() else {
            return false;
        };
        let own = process::id();
        // An earlier window may have had the same id.
        let is_open = |id| (id != own || !starting) && system::is_open(id);
        let tabs = report(history.take_tabs(own, &is_open)).unwrap_or_default();
        let at = tabs.iter().position(|t| t.active).unwrap_or_default();
        if tabs.is_empty() {
            return false;
        }
        // Groups get ids of this window, as tabs do.
        let mut last = None;
        let mut selected = None;
        for (k, mut tab) in tabs.into_iter().enumerate() {
            if let Some(group) = &mut tab.group {
                let old = group.id;
                match last {
                    Some((id, new)) if id == old => group.id = new,
                    _ => {
                        group.id = self.new_id();
                        last = Some((old, group.id));
                        self.toolbar.groups.push(group.clone());
                    }
                }
            }
            let i = if tab.pinned {
                self.pinned()
            } else {
                self.pages.len()
            };
            let new = self.asleep(ctx, tab);
            if k == at {
                selected = Some(new.id);
            }
            self.info.insert(i, new);
            self.pages.insert(i, None);
            if i <= self.active && !starting {
                self.active += 1;
            }
        }
        let active = self.info.iter().position(|t| Some(t.id) == selected);
        let active = active.unwrap_or_default();
        if starting {
            self.active = active;
        }
        // A collapsed group stays so.
        self.show_tab(ctx, active);
        true
    }

    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// A tab whose page is not loaded before it is selected.
    fn asleep(&mut self, ctx: &mut Context, tab: SavedTab) -> TabInfo {
        let (mut title, mut icon) = Default::default();
        if let Some(history) = self.shared.history.get() {
            title = report(history.title(&tab.url)).unwrap_or_default();
            icon = site_icon(history, &tab.url)
                .and_then(|png| report(engine::icon(&png, icon_size(ctx))));
        }
        TabInfo {
            id: self.new_id(),
            title,
            url: tab.url,
            icon: icon.map(|pixels| add_icon(ctx, pixels)),
            pinned: tab.pinned,
            muted: tab.muted,
            group: tab.group.map(|g| g.id),
            suspended: true,
            ..Default::default()
        }
    }

    /// What to keep of tab `i` to open it again.
    fn saved(&self, i: usize) -> SavedTab {
        let tab = &self.info[i];
        let group = tab.group.and_then(|id| self.toolbar.group(id));
        SavedTab {
            url: tab.url.clone(),
            pinned: tab.pinned,
            muted: tab.muted,
            active: i == self.active,
            group: group.cloned(),
        }
    }

    /// Writes down the tabs after a change, to open them next time or after a crash.
    fn save_tabs(&mut self) {
        if self.private() {
            return;
        }
        let now: Vec<_> = (0..self.info.len()).map(|i| self.saved(i)).collect();
        if now != self.saved
            && let Some(history) = self.shared.history.get()
        {
            report(history.save_tabs(process::id(), &now));
            self.saved = now;
        }
    }

    /// Asks where to save a download of tab `id`.
    fn ask_for_place(&mut self, ctx: &Context, id: u64, save: Save) {
        let (Some(window), Some(path)) = (self.window(), report(save.path())) else {
            return;
        };
        let number = self.waiting.last().map_or(0, |(n, ..)| n + 1);
        self.waiting.push((number, id, save));
        self.ask(ctx, window, Some(number), path);
    }

    fn ask(&self, ctx: &Context, window: HWND, number: Option<usize>, path: String) {
        let (sender, waker) = (self.picked.0.clone(), ctx.waker());
        let pick = number.map_or(Pick::Folder, |_| Pick::Save);
        system::ask(window, path, pick, move |path| {
            // Fails only if the browser was closed meanwhile.
            let _ = sender.send((number, path));
            if let Some(waker) = waker {
                waker.wake();
            }
        });
    }

    fn use_picked(&mut self, ctx: &mut Context, (number, path): Picked) {
        let Some(number) = number else {
            if let (Some(folder), Some(history)) = (path, self.shared.history.get()) {
                report(history.set("folder", &folder));
                self.read_settings(ctx);
            }
            // The settings page asks again when it gets the keyboard.
            if let Some(page) = &self.pages[self.active] {
                report(page.focus());
            }
            return;
        };
        let Some(i) = self.waiting.iter().position(|(n, ..)| *n == number) else {
            return;
        };
        let (_, id, save) = self.waiting.remove(i);
        if let Some(Some(download)) = report(save.finish(path.as_deref())) {
            self.track(id, download);
        }
        self.close_empty(ctx, id);
    }

    fn page_event(&mut self, ctx: &mut Context, i: usize, event: PageEvent) {
        let (Some(page), tab) = (&self.pages[i], &mut self.info[i]) else {
            return;
        };
        match event {
            PageEvent::Starting => {
                tab.certificate.clear();
                tab.blocked.clear();
                let id = tab.id;
                self.dismiss_questions(id, Some(ctx.time));
            }
            // The same again: the engine or the user tried again.
            PageEvent::Failed(problem) if problem == tab.problem => {}
            PageEvent::Failed(problem) => {
                tab.problem = problem;
                set_picture(ctx, tab, Picture::None);
                if problem == Some(Problem::Crashed) {
                    tab.progress = None;
                }
                if i == self.active {
                    self.toolbar.details = false;
                    self.show_page(i);
                }
            }
            PageEvent::Certificate(text) => tab.certificate = text,
            PageEvent::Blocked(url) => tab.blocked.push(url),
            PageEvent::Loading(progress) => {
                if tab.progress.replace(progress).is_none() {
                    set_picture(ctx, tab, Picture::None);
                }
                let id = tab.id;
                // From here on the site draws, see `open_page`.
                if progress >= 0.5 {
                    report(page.set_background(None));
                }
                if progress >= 0.85 && self.arriving.is_some_and(|(new, _)| new == id) {
                    report(page.painted(self.on_event(ctx, id)));
                }
            }
            PageEvent::Painted => {
                if let Some((_, at)) = self.arriving.as_mut().filter(|(id, _)| *id == tab.id) {
                    *at = 0.0;
                }
            }
            PageEvent::Captured(url, pixels) => {
                if let Some((_, at)) = self.leaving.as_mut().filter(|(id, _)| *id == tab.id) {
                    *at = 0.0;
                }
                // The page may have gone elsewhere since.
                if url != tab.url {
                    return;
                }
                let picture = match pixels {
                    Some(Pixels(pixels, [w, h])) => {
                        Picture::Image(ctx.add_image(w, h, pixels), [w, h])
                    }
                    None => Picture::Secret,
                };
                set_picture(ctx, tab, picture);
            }
            PageEvent::Menu(mut menu) => {
                if i != self.active {
                    return;
                }
                let [x, y] = menu.at.map(|pixels| pixels as f32 / ctx.pixels_per_point);
                let top = self.placement(ctx)[0] as f32 / ctx.pixels_per_point;
                self.toolbar.page_rows = std::mem::take(&mut menu.rows);
                self.toolbar.open(Overlay::Page { x, y: y + top });
                self.page_menu = Some(menu);
                report(page.focus_window());
                // The one of the last menu may be old.
                self.forget_behind(ctx);
            }
            PageEvent::Loaded => {
                println!("loaded");
                tab.progress = None;
                if i == self.active {
                    // The page looks different now.
                    self.toolbar.looked_behind = false;
                }
                let works = tab.problem.is_none();
                if self.finding == Some(tab.id) {
                    report(page.find(&self.toolbar.find_text));
                }
                if works {
                    let id = tab.id;
                    self.check_logins(ctx, Some(id));
                }
            }
            PageEvent::Icon(icon) => {
                for image in tab.icon.take().into_iter().flatten() {
                    ctx.remove_image(image);
                }
                let site = icon.as_ref().and_then(|icon| address::site(&icon.url));
                if let (Some(history), Some(icon), Some(site)) =
                    (self.shared.history.get(), &icon, site)
                {
                    report(history.set_icon(&site.origin().ascii_serialization(), &icon.png));
                }
                tab.icon = icon.map(|icon| add_icon(ctx, icon.pixels));
            }
            PageEvent::Title(title) => {
                if let Some(history) = self.shared.history.get() {
                    report(history.set_title(&tab.url, &title));
                }
                tab.title = title;
            }
            PageEvent::Address | PageEvent::History => {
                let url = report(page.url()).unwrap_or_default();
                if url != tab.url {
                    set_picture(ctx, tab, Picture::None);
                }
                tab.url = url;
                (tab.can_go_back, tab.can_go_forward) = report(page.history()).unwrap_or_default();
            }
            PageEvent::Visited(url) => {
                if let Some(history) = self.shared.history.get() {
                    // The title is still the old one. A new one, if any, is reported next.
                    report(history.visit(&url, &tab.title));
                }
            }
            PageEvent::Broken(url) => {
                if let Some(history) = self.shared.history.get() {
                    report(history.forget(&url));
                }
            }
            PageEvent::Found(at, count) if i == self.active => self.toolbar.found = (at, count),
            PageEvent::Found(..) => {}
            PageEvent::Reader(state) if i == self.active => self.toolbar.reader = state,
            PageEvent::Reader(_) => {}
            PageEvent::Suspended if i == self.active => {}
            PageEvent::Suspended => tab.suspended = true,
            // Twice as long, as a page in the background may report this only once a minute.
            PageEvent::InCall => {
                let after = self.shared.settings.borrow().sleep_after();
                tab.sleep_at = ctx.time + 2.0 * after.unwrap_or_default();
            }
            PageEvent::Download(_)
            | PageEvent::Save(_)
            | PageEvent::DownloadChanged
            | PageEvent::Exceptions(_)
            | PageEvent::Extensions(_)
            | PageEvent::ExtensionAdded(..)
            | PageEvent::ExtensionChanged(..)
            | PageEvent::Size(_)
            | PageEvent::Left
            | PageEvent::Ask(_)
            | PageEvent::Form(..)
            | PageEvent::AsksForPassword(_)
            | PageEvent::Stopped => {}
            PageEvent::Unsaved => {
                // `follow_closing` shows the question.
                if self.awaits(self.info[i].id) {
                    self.closing[0].until = None;
                    self.closing[0].focused = false;
                }
            }
            PageEvent::MayClose(yes) => {
                let id = self.info[i].id;
                if !self.awaits(id) {
                    return;
                }
                // After a question of a tab in the background, Windows shows another program.
                if self.asks_to_stay() == Some(id) {
                    ctx.show_window();
                }
                if yes {
                    self.close_next(ctx);
                } else {
                    self.closing.clear();
                    self.show_page(self.active);
                }
            }
            PageEvent::OpenTab(url) => {
                self.open_tab(ctx, &url);
            }
        }
    }

    fn command(&mut self, ctx: &mut Context, command: Command) {
        // The engine stopped, and the tab is used again.
        if self.pages[self.active].is_none() {
            self.select(ctx, self.active);
        }
        let Some(page) = &self.pages[self.active] else {
            return;
        };
        let works = self.info[self.active].problem.is_none();
        let focus = || {
            if works {
                page.focus()
            } else {
                page.focus_window()
            }
        };
        let result = match command {
            Command::Back => page.back().and_then(|()| focus()),
            Command::Forward => page.forward().and_then(|()| focus()),
            Command::Reload => page.reload().and_then(|()| focus()),
            Command::Open(text) => page
                .load(address::to_url(&text, self.toolbar.engine).as_str())
                .and_then(|()| focus()),
            Command::FocusPage => focus(),
            Command::Stop if self.popup.is_some() => {
                self.toolbar.overlay = None;
                self.close_popup();
                return self.command(ctx, Command::FocusPage);
            }
            Command::Stop if self.toolbar.cancel_drag() => focus(),
            Command::Stop if self.toolbar.preview.dismiss() => Ok(()),
            Command::Stop if self.toolbar.overlay == Some(Overlay::Question) => {
                return self.command(ctx, Command::Answer(Access::Ask));
            }
            Command::Stop if self.toolbar.overlay == Some(Overlay::Find) => {
                self.toolbar.overlay = None;
                Ok(())
            }
            // Stopping an idle page would also stop what its scripts fetch.
            Command::Stop if self.info[self.active].progress.is_none() => Ok(()),
            Command::Stop => page.stop(),
            Command::Suggest(text) => {
                self.suggest(ctx, &text);
                Ok(())
            }
            Command::Clear(Kind::History, since) => {
                if let Some(history) = self.shared.history.get() {
                    report(history.clear(since));
                }
                self.rules.ads.tell(report::Event::Forget(since));
                report(page.clear(Kind::History, since));
                // The history page asks again by itself.
                if self.info[self.active].url == HOME {
                    report(page.reload());
                }
                self.suggest(ctx, "");
                Ok(())
            }
            Command::Clear(kind, since) => {
                report(page.clear(kind, since));
                Ok(())
            }
            Command::Settings => {
                self.apply_settings(ctx);
                Ok(())
            }
            Command::Update => {
                self.ask_to_close(ctx, Target::Update);
                Ok(())
            }
            Command::Verify(id) => {
                self.verify(ctx, id);
                Ok(())
            }
            Command::Extension(change) => {
                self.change_extension(ctx, change);
                Ok(())
            }
            Command::Extensions if self.toolbar.overlay == Some(Overlay::Extensions) => {
                self.toolbar.overlay = None;
                focus()
            }
            Command::Extensions => {
                let result = page.focus_window();
                self.show_extensions(ctx);
                result
            }
            Command::Popup(url) => {
                self.open_popup(ctx, &url);
                Ok(())
            }
            Command::PickFolder => {
                if let Some(window) = self.window() {
                    let folder = self.shared.folder.borrow().clone();
                    self.ask(ctx, window, None, folder);
                }
                Ok(())
            }
            Command::EditAddress => {
                self.toolbar.edit(&self.info[self.active].url);
                let result = page.focus_window();
                self.suggest(ctx, "");
                result
            }
            Command::NextPart => match self.toolbar.next_part() {
                Some(command) => return self.command(ctx, command),
                None => page.focus_window(),
            },
            Command::Menu if self.toolbar.in_menu() => {
                self.toolbar.overlay = None;
                focus()
            }
            Command::SiteInfo if self.toolbar.overlay == Some(Overlay::Site) => {
                self.toolbar.overlay = None;
                focus()
            }
            Command::SiteInfo => {
                // Another window may have changed them.
                report(page.exceptions(self.on_event(ctx, 0)));
                self.toolbar.ads = self.rules.ads.works_on(&self.info[self.active].url);
                self.toolbar.open(Overlay::Site);
                page.focus_window()
            }
            Command::Permit(new) => {
                permission::keep(&mut self.toolbar.kept, new.clone());
                report(page.set_exception(&new, self.on_event(ctx, 0)));
                self.tell_others();
                Ok(())
            }
            Command::BlockAds(block) => {
                let url = address::site(&self.info[self.active].url);
                let (Some(history), Some(host)) = (
                    self.shared.history.get(),
                    url.as_ref().and_then(|url| url.host_str()),
                ) else {
                    return;
                };
                let settings = self.shared.settings.borrow();
                let sites = settings.change_list("ads-allowed", host, !block);
                drop(settings);
                report(history.set("ads-allowed", &sites));
                self.toolbar.ads = Some(block);
                let result = page.reload();
                self.read_settings(ctx);
                result
            }
            Command::Answer(access)
                if self
                    .closing
                    .front()
                    .is_some_and(|c| c.asks_about_downloads().is_some()) =>
            {
                self.toolbar.overlay = None;
                if access == Access::Allow {
                    self.go_on_closing(ctx);
                } else {
                    self.closing.clear();
                }
                return;
            }
            Command::Answer(access) => {
                let id = self.info[self.active].id;
                let first = self.asking.iter().position(|(_, tab, _)| *tab == id);
                if let Some(i) = first {
                    let (_, tab, wait) = self.asking.remove(i);
                    self.toolbar.overlay = None;
                    let ask = match wait {
                        Wait::Permission(ask) => ask,
                        Wait::Fill { site, mut logins } => {
                            if access == Access::Allow {
                                self.fill(logins[0].0);
                            } else if access == Access::Block && logins.len() > 1 {
                                logins.rotate_left(1);
                                self.wait_for_answer(tab, Wait::Fill { site, logins });
                            } else {
                                self.sent.quiet.push(tab);
                            }
                            return;
                        }
                        Wait::Save {
                            login, replaces, ..
                        } => {
                            if access == Access::Allow {
                                self.save_login(&login);
                            } else if access == Access::Block
                                && !replaces
                                && let Some(history) = self.shared.history.get()
                            {
                                report(history.never_save(&login.site, true));
                            }
                            return;
                        }
                    };
                    let new = Exception {
                        permission: ask.permission,
                        site: ask.site.clone(),
                        access,
                    };
                    report(ask.answer(access, false));
                    if access == Access::Block {
                        return self.command(ctx, Command::Permit(new));
                    }
                }
                Ok(())
            }
            Command::OpenBlocked(i) => {
                let blocked = &mut self.info[self.active].blocked;
                if i < blocked.len() {
                    let url = blocked.remove(i);
                    self.open_tab(ctx, &url);
                }
                Ok(())
            }
            Command::ForgetSite => page.forget_site(),
            Command::Restore(open) => {
                self.shared.offer.set(0);
                let tab = &self.info[self.active];
                let empty = address::is_new_tab(&tab.url).then_some(tab.id);
                if !open {
                    if let Some(history) = self.shared.history.get() {
                        report(history.forget_closed(&system::is_open));
                    }
                } else if self.reopen_tabs(ctx, false)
                    && let Some(id) = empty
                {
                    return self.command(ctx, Command::CloseId(id));
                }
                Ok(())
            }
            Command::Menu | Command::OpenTabs => {
                // Looks for an article only now, as that would slow down every page.
                self.toolbar.reader = None;
                if command == Command::Menu
                    && works
                    && address::site(&self.info[self.active].url).is_some()
                {
                    let settings = self.shared.settings.borrow();
                    let on_event = self.on_event(ctx, self.info[self.active].id);
                    report(page.reader(false, settings.get("theme"), on_event));
                }
                self.toolbar.open(if command == Command::Menu {
                    Overlay::Menu
                } else {
                    Overlay::Tabs
                });
                page.focus_window()
            }
            Command::Bookmark => {
                let tab = &self.info[self.active];
                let (Some(history), Some(_)) = (self.shared.history.get(), address::site(&tab.url))
                else {
                    return;
                };
                let Some(saved) = report(history.bookmark(&tab.url)) else {
                    return;
                };
                let new = saved.is_none();
                let title = saved.map_or_else(|| toolbar::title(tab).into(), |b| b.title);
                if new
                    && report(history.save(
                        Bookmark {
                            url: tab.url.clone(),
                            title: title.clone(),
                            folder: String::new(),
                        },
                        "",
                        None,
                    ))
                    .is_none()
                {
                    return;
                }
                self.toolbar.bookmark = (tab.url.clone(), title);
                self.toolbar.open(Overlay::Bookmark { new });
                page.focus_window()
            }
            Command::RenameBookmark(title) => {
                if let Some(history) = self.shared.history.get() {
                    report(history.rename(&self.toolbar.bookmark.0, &title));
                }
                Ok(())
            }
            Command::RemoveBookmark => {
                if let Some(history) = self.shared.history.get() {
                    report(history.unsave(&self.toolbar.bookmark.0));
                }
                Ok(())
            }
            Command::Library(list) => {
                self.toolbar.stop_editing();
                page.load(&format!("{HOME}{list}")).and_then(|()| focus())
            }
            Command::Find => {
                self.toolbar.open(Overlay::Find);
                let result = page.focus_window();
                if self.finding.is_none() {
                    self.finding = Some(self.info[self.active].id);
                    self.toolbar.found = (0, 0);
                    report(page.find(&self.toolbar.find_text));
                }
                result
            }
            Command::FindText(text) => {
                self.toolbar.found = (0, 0);
                page.find(&text)
            }
            Command::FindNext(_) if self.finding.is_none() || self.toolbar.find_text.is_empty() => {
                return self.command(ctx, Command::Find);
            }
            Command::FindNext(forward) => page.find_next(forward),
            Command::Zoom(steps) => page
                .zoom(steps, self.zoom)
                .map(|factor| self.toolbar.show_zoom(factor, ctx.time)),
            Command::Save => page.save(),
            Command::Print => page.print(),
            Command::Reader if works && address::site(&self.info[self.active].url).is_some() => {
                let settings = self.shared.settings.borrow();
                let on_event = self.on_event(ctx, self.info[self.active].id);
                page.reader(true, settings.get("theme"), on_event)
            }
            Command::Reader => Ok(()),
            Command::DeveloperTools => page.developer_tools(),
            Command::FullScreen => {
                if let Some(titlebar) = &self.titlebar {
                    titlebar.toggle_full_screen();
                }
                Ok(())
            }
            Command::NewWindow | Command::NewPrivateWindow => {
                let private = (command == Command::NewPrivateWindow).then_some(PRIVATE);
                let window = std::env::current_exe()
                    .and_then(|exe| process::Command::new(exe).args(private).arg(HOME).spawn());
                report(window);
                Ok(())
            }
            Command::Reopen => {
                if let Some(last) = self.closed.pop() {
                    self.reopen(ctx, last);
                }
                Ok(())
            }
            Command::UndoClose => {
                // Single tabs may have been closed since.
                if let Some(i) = self.closed.iter().rposition(|c| c.beside.is_some()) {
                    let group = self.closed.remove(i);
                    self.reopen(ctx, group);
                }
                Ok(())
            }
            Command::Show(overlay) => {
                self.toolbar.open(overlay);
                page.focus_window()
            }
            Command::PageItem(id) => {
                if let Some(menu) = self.page_menu.take() {
                    report(menu.choose(id));
                }
                Ok(())
            }
            // The menu does this itself.
            Command::PageMore(_) => Ok(()),
            Command::ContextMenu => {
                self.toolbar.menu_key = true;
                Ok(())
            }
            Command::MakeGroup(tab, name, paint) => {
                if let Some(i) = self.info.iter().position(|t| t.id == tab) {
                    let active = self.info[self.active].id;
                    let id = self.new_id();
                    let new = Group {
                        id,
                        name,
                        paint,
                        collapsed: false,
                    };
                    let (tabs, pages) = (&mut self.info, &mut self.pages);
                    groups::make(tabs, pages, &mut self.toolbar.groups, i, new);
                    self.end_regrouping(active);
                    self.toolbar.group_changed(id, true);
                }
                Ok(())
            }
            Command::ChangeGroup(id, name, paint) => {
                if let Some(group) = self.toolbar.groups.iter_mut().find(|g| g.id == id) {
                    (group.name, group.paint) = (name, paint);
                    self.toolbar.group_changed(id, false);
                }
                Ok(())
            }
            Command::Collapse(id) => {
                if let Some(group) = self.toolbar.groups.iter_mut().find(|g| g.id == id) {
                    group.collapsed = !group.collapsed;
                    self.toolbar.regrouped();
                }
                Ok(())
            }
            Command::Ungroup(id) => {
                let members = groups::range(&self.info, id);
                self.info[members].iter_mut().for_each(|t| t.group = None);
                self.end_regrouping(self.info[self.active].id);
                Ok(())
            }
            Command::Join(tab, group) => {
                let end = groups::range(&self.info, group).end;
                if let Some(i) = self.info.iter().position(|t| t.id == tab) {
                    self.regroup(i..i + 1, end, Some(group));
                }
                Ok(())
            }
            Command::Leave(tab) => {
                if let Some(i) = self.info.iter().position(|t| t.id == tab)
                    && let Some(group) = self.info[i].group
                {
                    let end = groups::range(&self.info, group).end;
                    self.regroup(i..i + 1, end, None);
                }
                Ok(())
            }
            Command::MoveGroup(id, to) => {
                let members = groups::range(&self.info, id);
                if !members.is_empty() {
                    self.regroup(members, to, Some(id));
                    self.toolbar.group_changed(id, false);
                }
                Ok(())
            }
            Command::CloseGroup(group) => {
                self.ask_to_close(ctx, Target::Group(group));
                Ok(())
            }
            Command::TabMenu(i, x) => {
                let id = self.info[i].id;
                self.toolbar.open(Overlay::Tab { id, x });
                page.focus_window()
            }
            Command::Pin(i) => {
                self.pin(i);
                Ok(())
            }
            Command::Move(i, to, group) => {
                let id = self.info[i].id;
                self.regroup(i..i + 1, to, group);
                self.toolbar.moved(id);
                Ok(())
            }
            Command::TakeKeyboard => page.focus_window(),
            Command::Mute(i) => {
                self.mute(i);
                Ok(())
            }
            // shortcut: the copy starts without the back and forward history, which the engine cannot copy
            Command::Duplicate(i) => {
                let (url, muted) = (self.info[i].url.clone(), self.info[i].muted);
                if self.open_tab_after(ctx, &url, i) && muted {
                    self.mute(self.active);
                }
                Ok(())
            }
            Command::NewTab => {
                self.open_tab(ctx, HOME);
                self.toolbar.edit("");
                self.suggest(ctx, "");
                match &self.pages[self.active] {
                    Some(page) => page.focus_window(),
                    None => Ok(()),
                }
            }
            Command::Select(i) => {
                self.select(ctx, i);
                Ok(())
            }
            Command::SelectId(id) | Command::CloseId(id) => {
                let Some(i) = self.info.iter().position(|t| t.id == id) else {
                    return;
                };
                return self.command(
                    ctx,
                    if matches!(command, Command::CloseId(_)) {
                        Command::Close(i)
                    } else {
                        Command::Select(i)
                    },
                );
            }
            Command::NextTab => {
                self.select(ctx, (self.active + 1) % self.pages.len());
                Ok(())
            }
            Command::PreviousTab => {
                self.select(ctx, (self.active + self.pages.len() - 1) % self.pages.len());
                Ok(())
            }
            Command::CloseActive => {
                self.ask_to_close(ctx, Target::Tab(self.info[self.active].id));
                Ok(())
            }
            Command::Close(i) => {
                self.ask_to_close(ctx, Target::Tab(self.info[i].id));
                Ok(())
            }
        };
        report(result);
        ctx.request_repaint();
    }

    /// Lets other windows notice that the answers for sites or the extensions have changed.
    fn tell_others(&self) {
        let Some(history) = self.shared.history.get().filter(|_| !self.private()) else {
            return;
        };
        let now = std::time::SystemTime::UNIX_EPOCH.elapsed();
        let now = now.unwrap_or_default().as_nanos().to_string();
        report(history.set("exceptions", &now));
    }

    /// Adds a new download of a tab to the list.
    fn track(&self, tab: u64, download: Download) {
        let Some(history) = self.shared.history.get() else {
            return;
        };
        let id = report(download.status()).and_then(|mut now| {
            now.state = home::stored(&now.state).into();
            report(history.add_download(&now))
        });
        if let Some(id) = id {
            self.shared
                .downloads
                .borrow_mut()
                .push(Live { id, tab, download });
        }
    }

    /// Closes a tab that a link opened only to download a file.
    fn close_empty(&mut self, ctx: &mut Context, id: u64) {
        let Some(i) = self.info.iter().position(|t| t.id == id) else {
            return;
        };
        let url = self.pages[i].as_ref().and_then(|page| report(page.url()));
        let empty = url.is_some_and(|url| url == "about:blank");
        if !empty || self.pages.len() == 1 {
            return;
        }
        // Opening it again would only download the file again.
        self.info[i].url = "about:blank".into();
        if i == self.active {
            // Back to the page with the link.
            self.select(ctx, i.saturating_sub(1));
        }
        self.close(ctx, i);
    }

    /// Shows pages from the history for `text`, or the latest ones.
    fn suggest(&mut self, ctx: &mut Context, text: &str) {
        let wanted = self.shared.settings.borrow().is("suggestions", "on");
        let history = self.shared.history.get().filter(|_| wanted);
        let found = history.and_then(|h| report(h.search(text)));
        let found = found.unwrap_or_default();
        let completion = history.and_then(|h| report(h.complete(text)));
        self.toolbar.complete(completion.flatten());

        // Icons that are still needed stay, as a freed one would be missing in this frame.
        let mut old = std::mem::take(&mut self.toolbar.icons);
        let site = self.toolbar.completion.iter().map(|(_, url)| url);
        let urls: Vec<_> = site.chain(found.iter().map(|page| &page.url)).collect();
        let size = icon_size(ctx);
        for url in urls {
            let Some(png) = history.and_then(|h| site_icon(h, url)) else {
                continue;
            };
            let image = if let Some(i) = old.iter().position(|(_, p, _)| *p == png) {
                old.swap_remove(i).2
            } else if let Some(pixels) = report(engine::icon(&png, size)) {
                ctx.add_image(size, size, pixels)
            } else {
                continue;
            };
            self.toolbar.icons.push((url.clone(), png, image));
        }
        for (_, _, image) in old {
            ctx.remove_image(image);
        }
        self.toolbar.suggest(text, found);
    }

    /// Queues shortcuts for the next frame: a page must not be closed while it reports a key.
    fn on_shortcut(&self, ctx: &Context) -> impl Fn(Command) + 'static {
        let (pressed, waker) = (self.pressed.clone(), ctx.waker());
        move |command| {
            pressed.borrow_mut().push(command);
            if let Some(waker) = &waker {
                waker.wake();
            }
        }
    }

    /// Queues what page `id` reports for the next frame.
    fn on_event(&self, ctx: &Context, id: u64) -> impl Fn(PageEvent) + Clone + 'static {
        let (events, waker) = (self.events.clone(), ctx.waker());
        move |event| {
            events.borrow_mut().push((id, event));
            if let Some(waker) = &waker {
                waker.wake();
            }
        }
    }

    fn open_tab(&mut self, ctx: &mut Context, url: &str) -> bool {
        self.open_tab_after(ctx, url, self.active)
    }

    /// Opens and selects a tab next to tab `after` and in its group, but not among the pinned ones.
    /// Returns whether that worked.
    fn open_tab_after(&mut self, ctx: &mut Context, url: &str, after: usize) -> bool {
        let group = self.info.get(after).and_then(|t| t.group);
        self.open_tab_at(ctx, url, after + 1, group)
    }

    /// Opens and selects a tab before the one that is now at `i`, or behind the pinned ones.
    fn open_tab_at(&mut self, ctx: &mut Context, url: &str, i: usize, group: Option<u64>) -> bool {
        let spare = self.spare.take_if(|spare| spare.loaded && url == HOME);
        let ready = spare.is_some();
        let (id, page) = match spare {
            Some(spare) => {
                self.fresh = Some(spare.id);
                (spare.id, Some(spare.page))
            }
            None => {
                let id = self.new_id();
                (id, self.open_page(ctx, id, url))
            }
        };
        self.spare_at = ctx.time + CALM;
        let Some(page) = page else {
            if self.pages.is_empty() {
                ctx.host_commands.push(HostCommand::Close);
            }
            return false;
        };
        let i = i.max(self.pinned()).min(self.pages.len());
        self.pages.insert(i, Some(page));
        self.info.insert(
            i,
            TabInfo {
                id,
                url: url.into(),
                group,
                ..Default::default()
            },
        );
        // The selected tab made room.
        if i <= self.active && self.pages.len() > 1 {
            self.active += 1;
        }
        self.select(ctx, i);
        // It was hidden, and has nothing more to load that would tell when it is drawn.
        if let Some(page) = self.pages[self.active].as_ref().filter(|_| ready) {
            report(page.painted(self.on_event(ctx, id)));
        }
        true
    }

    /// Loads Home for the next new tab once the browser is calm, as that blocks the window for about
    /// 40 ms.
    fn keep_spare(&mut self, ctx: &mut Context) {
        if self.spare.is_some() {
            return;
        }
        if self.arriving.is_some()
            || self.leaving.is_some()
            || !self.closing.is_empty()
            || self.pages[self.active].is_none()
            || self.info[self.active].progress.is_some()
        {
            self.spare_at = ctx.time + CALM;
        }
        if ctx.time < self.spare_at {
            ctx.request_repaint_after(Duration::from_secs_f64(self.spare_at - ctx.time));
            return;
        }
        // If this fails, not again at once.
        self.spare_at = ctx.time + 60.0;
        let id = self.new_id();
        let page = self.open_page(ctx, id, HOME);
        self.fresh = None;
        self.spare = page.map(|page| {
            report(page.set_visible(false));
            Spare {
                id,
                page,
                loaded: false,
            }
        });
    }

    /// Opens a page for the tab with this id.
    fn open_page(&mut self, ctx: &Context, id: u64, url: &str) -> Option<Page> {
        // Out of view until it is drawn, see `arrive`.
        let page = self.open_page_at(ctx, id, url, above(self.placement(ctx)))?;
        self.fresh = Some(id);
        // For a site that takes long to answer.
        report(page.set_background(Some(self.toolbar.look.base.to_hex())));
        // On failure the page shows its own.
        report(page.hand_over_menu(self.on_event(ctx, id)));
        Some(page)
    }

    fn open_page_at(
        &mut self,
        ctx: &Context,
        id: u64,
        url: &str,
        bounds: wry::Rect,
    ) -> Option<Page> {
        let parent = self.parent.as_ref()?;
        let on_event = self.on_event(ctx, id);
        let run = self.on_shortcut(ctx);
        let on_key = move |key, repeat| {
            // The page gets this key too: it may close something there.
            if key == u32::from(VK_ESCAPE.0) {
                run(Command::Stop);
            }
            shortcuts::press(key, repeat, &run)
        };
        self.rules.icon_size.set(icon_size(ctx));
        let rules = self.rules.clone();
        let (shared, run) = (self.shared.clone(), self.on_shortcut(ctx));
        let serve = move |request| home::serve(&shared, &request, &run);
        let page = report(Page::open(
            parent, url, bounds, rules, on_event, serve, on_key,
        ))?;
        self.warm = None;
        // The first one, also after the engine stopped.
        if self.pages.iter().all(Option::is_none) {
            self.shared.engine.replace(Some(page.engine()));
            self.prepare(ctx, &page);
        }
        if self.zoom != 1.0 {
            report(page.zoom(0, self.zoom));
        }
        Some(page)
    }

    /// Loads a tab from last time. Returns whether its page is there.
    fn load(&mut self, ctx: &Context, i: usize) -> bool {
        if self.pages[i].is_none() {
            let (id, url) = (self.info[i].id, self.info[i].url.clone());
            self.pages[i] = self.open_page(ctx, id, &url);
            if self.pages[i].is_some() {
                self.info[i].problem = None;
            }
            if let Some(page) = self.pages[i].as_ref().filter(|_| self.info[i].muted) {
                report(page.set_muted(true));
            }
        }
        self.pages[i].is_some()
    }

    /// How many tabs are pinned. They come first.
    fn pinned(&self) -> usize {
        groups::pinned(&self.info)
    }

    /// Pins or unpins a tab, which puts it between the pinned tabs and the others.
    fn pin(&mut self, i: usize) {
        let end = self.pinned();
        let id = self.info[i].id;
        // As one that is not pinned it has the right to that place, and leaves its group.
        self.info[i].pinned = false;
        self.regroup(i..i + 1, end, None);
        if i >= end
            && let Some(i) = self.info.iter().position(|t| t.id == id)
        {
            self.info[i].pinned = true;
        }
        self.toolbar.moved(id);
    }

    /// Moves tabs and changes their group, see [`groups::regroup`]. The selected tab stays selected,
    /// and all pages stay as they are.
    fn regroup(&mut self, from: Range<usize>, to: usize, group: Option<u64>) {
        let active = self.info[self.active].id;
        // It may be gone since the menu for it was opened.
        let group = group.filter(|id| self.toolbar.group(*id).is_some());
        groups::regroup(&mut self.info, &mut self.pages, from, to, group);
        self.end_regrouping(active);
    }

    /// Finds the selected tab again by its id, forgets groups without tabs, and lets the rest glide to
    /// their places.
    fn end_regrouping(&mut self, active: u64) {
        let active = self.info.iter().position(|t| t.id == active);
        self.active = active.unwrap_or_default();
        groups::tidy(&self.info, &mut self.toolbar.groups);
        self.toolbar.regrouped();
    }

    /// Mutes or unmutes a tab.
    fn mute(&mut self, i: usize) {
        let muted = !self.info[i].muted;
        let page = self.pages[i].as_ref();
        // One that is not loaded yet is muted when it is.
        if page.is_none_or(|page| report(page.set_muted(muted)).is_some()) {
            self.info[i].muted = muted;
        }
    }

    fn close(&mut self, ctx: &mut Context, i: usize) {
        let was_active = i == self.active;
        if !address::is_new_tab(&self.info[i].url) {
            self.closed.push(Closed {
                tabs: vec![self.saved(i)],
                beside: None,
            });
        }
        self.remove(ctx, i);
        if self.pages.is_empty() {
            ctx.host_commands.push(HostCommand::Close);
            return;
        }
        if i < self.active || self.active == self.pages.len() {
            self.active -= 1;
        }
        if was_active {
            self.expand(self.active);
        }
        self.show_tab(ctx, self.active);
    }

    /// Takes a tab out of the lists and frees what it had.
    fn remove(&mut self, ctx: &mut Context, i: usize) {
        let page = self.pages.remove(i);
        let mut tab = self.info.remove(i);
        self.dismiss_questions(tab.id, None);
        if self.shared.downloading(tab.id) {
            if let Some(page) = page {
                report(page.set_visible(false));
                report(page.load("about:blank"));
                self.finishing.push((tab.id, page));
            }
        } else if i == self.active && self.arriving.is_none() && !self.pages.is_empty() {
            self.covering = page;
        }
        set_picture(ctx, &mut tab, Picture::None);
        for image in tab.icon.into_iter().flatten() {
            ctx.remove_image(image);
        }
        groups::tidy(&self.info, &mut self.toolbar.groups);
    }

    /// Closes something once its pages agree, and after what is closing already.
    fn ask_to_close(&mut self, ctx: &mut Context, target: Target) {
        if self.closing.iter().any(|c| c.target == target) {
            return;
        }
        let waits = |c: &Closing| c.asks_about_downloads().is_some();
        if self.closing.front().is_some_and(waits) {
            // The window is still used, so this does not wait for the answer.
            self.closing.clear();
        }
        self.closing.push_back(Closing {
            target,
            downloads: None,
            asked: Vec::new(),
            until: None,
            focused: false,
        });
        if self.closing.len() == 1 {
            self.close_next(ctx);
        }
    }

    /// The tab whose page asks the user right now whether to lose what was typed there.
    fn asks_to_stay(&self) -> Option<u64> {
        let closing = self.closing.front().filter(|c| c.until.is_none())?;
        closing.asked.last().copied()
    }

    /// Whether what closes now waits for the answer of this tab.
    fn awaits(&self, tab: u64) -> bool {
        let closing = self.closing.front();
        closing.is_some_and(|c| c.asked.last() == Some(&tab))
    }

    /// Shows the question of the page that was asked, or goes on if it is gone or does not answer.
    fn follow_closing(&mut self, ctx: &mut Context) {
        let Some(closing) = self.closing.front() else {
            return;
        };
        let (Some(&id), focused) = (closing.asked.last(), closing.focused) else {
            return;
        };
        let left = closing
            .until
            .map(|at| at.saturating_duration_since(Instant::now()));
        let works = |t: &TabInfo| t.id == id && t.problem != Some(Problem::Crashed);
        let i = self.info.iter().position(works);
        let Some(i) = i.filter(|i| left != Some(Duration::ZERO) && self.pages[*i].is_some()) else {
            return self.close_next(ctx);
        };
        if let Some(left) = left {
            ctx.request_repaint_after(left);
        } else if !focused {
            // The window can't be used until there is an answer, so another tab must not be in view.
            if i != self.active {
                self.select(ctx, i);
            }
            // The engine opens the question some time after it said so.
            let focused = self.window().is_some_and(system::focus_question);
            if let Some(closing) = self.closing.front_mut() {
                closing.focused = focused;
            }
            if !focused {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
    }

    /// Starts to close what is next, or asks first if that is all there is and would stop downloads.
    fn close_next(&mut self, ctx: &mut Context) {
        let Some(closing) = self.closing.front_mut() else {
            return;
        };
        let target = closing.target;
        if closing.asked.is_empty()
            && self.info.iter().all(|tab| target.includes(tab))
            && self.shared.running_downloads() > 0
        {
            closing.downloads = Some(self.next_question);
            self.next_question += 1;
            self.toolbar.ask();
            if let Some(page) = &self.pages[self.active] {
                report(page.focus_window());
            }
            ctx.show_window();
            ctx.request_repaint();
            return;
        }
        self.go_on_closing(ctx);
    }

    /// Asks the next page of what closes now whether it may, or closes it if all agreed.
    fn go_on_closing(&mut self, ctx: &mut Context) {
        let Some(closing) = self.closing.front_mut() else {
            return;
        };
        let target = closing.target;
        if let Some(i) = closing.next(&self.info, &self.pages) {
            closing.asked.push(self.info[i].id);
            closing.until = Some(Instant::now() + ANSWER);
            // Asking wakes it.
            self.info[i].suspended = false;
            let page = self.pages[i].as_ref();
            if page.and_then(|page| report(page.ask_to_close())).is_none() {
                self.go_on_closing(ctx);
            }
            return;
        }
        self.closing.pop_front();
        match target {
            Target::Tab(id) => {
                if let Some(i) = self.info.iter().position(|t| t.id == id) {
                    self.close(ctx, i);
                }
            }
            Target::Group(id) => self.close_group(ctx, id),
            Target::Window | Target::Update => {
                if target == Target::Update {
                    update::reopen();
                }
                self.closing.clear();
                ctx.host_commands.push(HostCommand::Close);
            }
        }
        self.close_next(ctx);
    }

    fn close_group(&mut self, ctx: &mut Context, id: u64) {
        let members = groups::range(&self.info, id);
        let Some(group) = self.toolbar.group(id).filter(|_| !members.is_empty()) else {
            return;
        };
        let text = format!(
            "Closed \u{201c}{}\u{201d} with {}",
            group.name,
            count_tabs(members.len())
        );
        let beside = [members.start.checked_sub(1), Some(members.end)];
        let id_of = |i: Option<usize>| Some(self.info.get(i?)?.id);
        self.closed.push(Closed {
            tabs: members.clone().map(|i| self.saved(i)).collect(),
            beside: Some(beside.map(id_of)),
        });
        for i in members.clone().rev() {
            self.remove(ctx, i);
        }
        if self.pages.is_empty() {
            ctx.host_commands.push(HostCommand::Close);
            return;
        }
        self.toolbar.regrouped();
        self.toolbar.notice = Some((text, ctx.time + UNDO));
        if members.contains(&self.active) {
            // The right neighbor, or else the left one.
            self.active = members.start.min(self.pages.len() - 1);
            self.expand(self.active);
            self.show_tab(ctx, self.active);
        } else if self.active >= members.end {
            self.active -= members.len();
        }
    }

    /// Opens closed tabs again.
    fn reopen(&mut self, ctx: &mut Context, closed: Closed) {
        if closed.beside.is_some() {
            self.toolbar.notice = None;
            return self.reopen_group(ctx, closed);
        }
        for tab in closed.tabs {
            let group = tab.group.map(|g| g.id);
            let group = group.filter(|id| self.toolbar.group(*id).is_some());
            let i = match group {
                Some(id) => groups::range(&self.info, id).end,
                None => groups::between(&self.info, self.active + 1),
            };
            if self.open_tab_at(ctx, &tab.url, i, group) {
                if tab.muted {
                    self.mute(self.active);
                }
                if tab.pinned {
                    self.pin(self.active);
                }
            }
        }
    }

    /// Opens a group again where it was, or as close to that as its old neighbors allow.
    fn reopen_group(&mut self, ctx: &mut Context, closed: Closed) {
        let Some(group) = closed.tabs.first().and_then(|t| t.group.clone()) else {
            return;
        };
        let find = |id: Option<u64>| self.info.iter().position(|t| Some(t.id) == id);
        let [left, right] = closed.beside.unwrap_or_default().map(find);
        let at = left.map(|i| i + 1).or(right).unwrap_or(self.info.len());
        let at = groups::between(&self.info, at);
        let count = closed.tabs.len();
        let selected = closed.tabs.iter().position(|t| t.active);
        for (k, tab) in closed.tabs.into_iter().enumerate() {
            let tab = self.asleep(ctx, tab);
            self.info.insert(at + k, tab);
            self.pages.insert(at + k, None);
        }
        if at <= self.active {
            self.active += count;
        }
        let id = group.id;
        self.toolbar.groups.push(group);
        self.toolbar.regrouped();
        self.toolbar.group_changed(id, true);
        if let Some(k) = selected {
            self.show_tab(ctx, at + k);
        }
    }

    /// Opens the group of tab `i`, if it has one.
    fn expand(&mut self, i: usize) {
        let group = self.info[i].group;
        if let Some(group) = self.toolbar.groups.iter_mut().find(|g| Some(g.id) == group) {
            group.collapsed = false;
        }
    }

    /// Selects a tab, which a collapsed group does not hide any longer.
    fn select(&mut self, ctx: &mut Context, i: usize) {
        if i != self.active {
            self.expand(i);
        }
        self.show_tab(ctx, i);
    }

    /// Selects a tab and leaves its group as it is.
    fn show_tab(&mut self, ctx: &mut Context, i: usize) {
        self.arriving = None;
        if !self.load(ctx, i) {
            self.covering = None;
            // Without a page there is nothing to show. The tabs are saved for the next time.
            if self.pages[self.active].is_none() {
                ctx.host_commands.push(HostCommand::Close);
            }
            return;
        }
        let after = self.shared.settings.borrow().sleep_after();
        self.info[self.active].sleep_at = ctx.time + after.unwrap_or_default();
        self.toolbar.stop_editing();
        self.toolbar.overlay = None;
        self.toolbar.panel = None;
        self.toolbar.details = false;
        if !std::mem::take(&mut self.holes).is_empty() {
            for page in self.pages[self.active].iter().chain(&self.covering) {
                report(page.set_holes(&[]));
            }
        }
        self.leaving = None;
        let left = self.active;
        if i != left && self.private() {
            set_picture(ctx, &mut self.info[left], Picture::Secret);
        } else if i != left && self.info[left].problem.is_none() && self.capture(ctx) {
            self.leaving = Some((self.info[left].id, ctx.time + 0.3));
        }
        let id = self.info[i].id;
        let fresh = self.fresh.take() == Some(id);
        if fresh || self.covering.is_some() {
            self.arriving = Some((id, ctx.time + ARRIVAL));
            if i != left && self.leaving.is_none() {
                self.leaving = Some((self.info[left].id, ctx.time));
            }
            ctx.request_repaint();
        }
        self.active = i;
        let slept = std::mem::take(&mut self.info[i].suspended);
        self.placed = [0; 3];
        self.place(ctx);
        // One that has a problem stays hidden, and its panel is shown.
        if let Some(page) = self.pages[i]
            .as_ref()
            .filter(|_| self.info[i].problem.is_none())
        {
            if slept {
                report(page.show_theme(self.shared.settings.borrow().get("theme")));
            }
            report(page.set_visible(true));
            // One that was just opened has nothing to draw yet.
            if self.arriving.is_some() && !fresh {
                report(page.painted(self.on_event(ctx, id)));
            }
        }
        for (j, page) in self.pages.iter().enumerate().filter(|(j, _)| *j != i) {
            let Some(page) = page else { continue };
            if j == left && self.leaving.is_some() {
                // Until `hide_left`.
                if self.arriving.is_none() {
                    report(page.set_bounds(above(self.placement(ctx))));
                }
            } else {
                report(page.set_visible(false));
            }
        }
        self.show_page(i);
    }

    /// Takes a picture of the selected tab for its preview. Returns whether one will come.
    fn capture(&self, ctx: &Context) -> bool {
        let pixels = |points: f32| (points * ctx.pixels_per_point).round() as u32;
        let size = [pixels(PICTURE.x), pixels(PICTURE.y)];
        let on_event = self.on_event(ctx, self.info[self.active].id);
        let page = self.pages[self.active].as_ref();
        page.is_some_and(|page| report(page.capture(size, on_event)).is_some())
    }

    /// Takes a picture of the page once a menu or the suggestions open, as their glass can't see
    /// another window. Drops it when they are closed.
    // shortcut: the glass shows the page as it was when the menu opened, take more pictures if that is
    // noticed over videos or while scrolling
    fn look_behind(&mut self, ctx: &mut Context) {
        if !self.toolbar.needs_picture() {
            return self.forget_behind(ctx);
        }
        let id = self.info[self.active].id;
        let Some(page) = &self.pages[self.active] else {
            return;
        };
        if self.info[self.active].problem.is_some()
            || self.arriving.is_some()
            || std::mem::replace(&mut self.toolbar.looked_behind, true)
        {
            return;
        }
        let [_, width, height] = self.placement(ctx);
        let (pictures, waker) = (self.pictures.0.clone(), ctx.waker());
        // In full size, as it is sharp right next to the corners of the panel.
        let taken = page.look_behind(
            [width, height].map(|pixels| pixels.max(1)),
            move |picture| {
                // It only fails if the window is gone.
                let _ = pictures.send((id, picture));
                if let Some(waker) = waker {
                    waker.wake();
                }
            },
        );
        report(taken);
    }

    fn use_behind(&mut self, ctx: &mut Context, id: u64, Pixels(pixels, [w, h]): Pixels) {
        if id != self.info[self.active].id || !self.toolbar.needs_picture() {
            return;
        }
        let top = self.placement(ctx)[0] as f32 / ctx.pixels_per_point;
        let width = ctx.screen.width();
        let size = vec2(width, width * h as f32 / w as f32);
        let area = Rect::from_min_size(vec2(0.0, top), size);
        let new = (ctx.add_image(w, h, pixels), area);
        if let Some((old, _)) = self.toolbar.behind.replace(new) {
            ctx.remove_image(old);
        }
    }

    fn forget_behind(&mut self, ctx: &mut Context) {
        self.toolbar.looked_behind = false;
        if let Some((image, _)) = self.toolbar.behind.take() {
            ctx.remove_image(image);
        }
    }

    /// Moves the page of the selected tab into view once it is drawn, and then drops the one that was
    /// there.
    fn arrive(&mut self, ctx: &mut Context) {
        let Some((_, at)) = self.arriving else { return };
        // The panel about a problem is part of the window.
        if ctx.time < at && self.info[self.active].problem.is_none() {
            ctx.request_repaint_after(Duration::from_secs_f64(at - ctx.time));
            return;
        }
        self.arriving = None;
        self.placed = [0; 3];
        self.place(ctx);
        self.covering = None;
    }

    /// Hides the tab that was left once its picture is taken and the new one is in view.
    fn hide_left(&mut self, ctx: &mut Context) {
        let Some((id, at)) = self.leaving.filter(|_| self.arriving.is_none()) else {
            return;
        };
        if ctx.time < at {
            ctx.request_repaint_after(Duration::from_secs_f64(at - ctx.time));
            return;
        }
        self.leaving = None;
        if let Some(page) = self.page(id) {
            report(page.set_visible(false));
        }
    }

    /// Suspends tabs that have been in the background for long enough.
    fn sleep(&mut self, ctx: &mut Context) {
        let shared = self.shared.clone();
        let settings = shared.settings.borrow();
        let Some(after) = settings.sleep_after() else {
            return;
        };
        for i in 0..self.pages.len() {
            let tab = &self.info[i];
            if i == self.active || tab.suspended {
                continue;
            }
            let url = address::site(&tab.url);
            if url.is_some_and(|url| settings.lists("awake", url.host_str().unwrap_or_default())) {
                continue;
            }
            let Some(page) = &self.pages[i] else { continue };
            if ctx.time >= tab.sleep_at {
                let on_event = self.on_event(ctx, tab.id);
                report(page.suspend(move || on_event(PageEvent::Suspended)));
                // The engine may refuse, so try again later.
                self.info[i].sleep_at = ctx.time + after;
            }
            let wait = self.info[i].sleep_at - ctx.time;
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
    }

    /// Stops highlighting once the find field is gone or another tab is selected.
    fn end_find(&mut self) {
        let Some(id) = self.finding else { return };
        let open = self.toolbar.overlay == Some(Overlay::Find);
        if open && self.info[self.active].id == id {
            return;
        }
        self.finding = None;
        if let Some(page) = self.page(id) {
            report(page.find(""));
        }
    }

    /// The page of the tab with this id.
    fn page(&self, id: u64) -> Option<&Page> {
        let i = self.info.iter().position(|t| t.id == id)?;
        self.pages[i].as_ref()
    }

    fn full_screen(&self) -> bool {
        self.titlebar.as_ref().is_some_and(|t| t.full_screen())
    }

    /// Top, width and height of the page in pixels.
    fn placement(&self, ctx: &Context) -> [u32; 3] {
        let pixels = |points: f32| (points * ctx.pixels_per_point).round() as u32;
        let top = if self.full_screen() {
            0
        } else {
            pixels(toolbar::BAR)
        };
        let height = pixels(ctx.screen.height()).saturating_sub(top);
        [top, pixels(ctx.screen.width()), height]
    }

    /// Fits the active page below the toolbar, with holes for what covers it.
    fn place(&mut self, ctx: &Context) {
        let placement = self.placement(ctx);
        let Some(page) = &self.pages[self.active] else {
            return;
        };
        if placement != self.placed {
            self.placed = placement;
            self.toolbar.looked_behind = false;
            report(page.set_bounds(if self.arriving.is_some() {
                above(placement)
            } else {
                bounds(placement)
            }));
        }
        let pixels = |points: f32| (points * ctx.pixels_per_point).round() as i32;
        let mut holes = Vec::new();
        // Windows cuts whole pixels, which makes round corners rough. With a picture of the page, the
        // window draws what is next to them itself.
        let round = if self.toolbar.on_picture {
            0.0
        } else {
            toolbar::PANEL_RADIUS
        };
        for (panel, radius) in [
            (self.toolbar.panel, round),
            (self.toolbar.notice_area, toolbar::PANEL_RADIUS),
        ] {
            let Some(panel) = panel else { continue };
            let top = placement[0] as i32;
            let [left, y, right, bottom] =
                [panel.min.x, panel.min.y, panel.max.x, panel.max.y].map(pixels);
            let hole = [left, y - top, right, bottom - top];
            holes.push((hole, pixels(radius)));
        }
        if self.full_screen() {
            // While the bar is hidden, one row of pixels notices the pointer at the top.
            let reach = if self.revealed { toolbar::BAR } else { 1.0 };
            let page_menu = matches!(self.toolbar.overlay, Some(Overlay::Page { .. }));
            self.revealed = self.toolbar.busy() && !page_menu
                || self.toolbar.caption.hovered.is_some()
                || ctx.input.pointer.is_some_and(|p| p.y < reach);
            let height = if self.revealed {
                pixels(toolbar::BAR)
            } else {
                1
            };
            holes.push(([0, 0, placement[1] as i32, height], 0));
        }
        if holes != self.holes {
            report(page.set_holes(&holes));
            self.holes = holes;
        }
    }
}

/// The icon of the site that this address belongs to, as it is saved.
fn site_icon(history: &History, url: &str) -> Option<Vec<u8>> {
    let site = address::site(url)?.origin().ascii_serialization();
    report(history.icon(&site)).flatten()
}

/// Width and height of the icons of sites in pixels.
fn icon_size(ctx: &Context) -> u32 {
    (16.0 * ctx.pixels_per_point).round() as u32
}

/// Adds the icon of a site in color and in gray.
fn add_icon(ctx: &mut Context, color: Vec<u8>) -> [ImageId; 2] {
    let size = color.len().isqrt() as u32 / 2;
    let gray = gray(&color);
    [color, gray].map(|pixels| ctx.add_image(size, size, pixels))
}

fn look(settings: &Settings) -> Look {
    Look {
        tint: settings.glass(),
        ..Look::from_system(settings.get("theme"), settings.is("motion", "reduce"))
    }
}

/// Opens the history and reads the settings.
fn read(private: bool) -> (Option<History>, Settings, Look) {
    let history = report(engine::profile()).and_then(|folder| {
        report(std::fs::create_dir_all(&folder))?;
        report(History::open(&folder.join("history.db"), private))
    });
    let settings = history.as_ref().and_then(|h| report(h.settings()));
    let settings = settings.unwrap_or_default();
    let look = look(&settings);
    (history, settings, look)
}

/// Replaces the picture of a tab and frees the old one.
fn set_picture(ctx: &mut Context, tab: &mut TabInfo, picture: Picture) {
    if let Picture::Image(old, _) = std::mem::replace(&mut tab.picture, picture) {
        ctx.remove_image(old);
    }
}

/// The same picture without color.
fn gray(rgba: &[u8]) -> Vec<u8> {
    let gray = |p: &[u8]| {
        let level = (p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) / 256;
        [level as u8, level as u8, level as u8, p[3]]
    };
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| gray(p))
        .collect()
}

fn bounds([top, width, height]: [u32; 3]) -> wry::Rect {
    wry::Rect {
        position: PhysicalPosition::new(0, top).into(),
        size: PhysicalSize::new(width, height).into(),
    }
}

/// The same size above the window, where nobody sees the page but it is not hidden.
fn above([_, width, height]: [u32; 3]) -> wry::Rect {
    wry::Rect {
        position: PhysicalPosition::new(0, -(height as i32)).into(),
        size: PhysicalSize::new(width, height).into(),
    }
}

fn report<T, E: Display>(result: Result<T, E>) -> Option<T> {
    result.inspect_err(|error| eprintln!("{error}")).ok()
}

fn main() -> Result<(), String> {
    // Starting DirectX as well, as rust-glass does by default, adds about 150 ms before the window shows.
    let vulkan = std::env::var_os("SystemRoot")
        .is_some_and(|root| Path::new(&root).join("System32/vulkan-1.dll").exists());
    let vulkan_only = vulkan && std::env::var_os("WGPU_BACKEND").is_none();
    if vulkan_only {
        // SAFETY: no other thread is running yet.
        unsafe { std::env::set_var("WGPU_BACKEND", "vulkan") };
    }
    let open = update::hold();
    let warm_graphics = vulkan.then(system::warm_up_graphics);
    let private = std::env::args().skip(1).any(|arg| arg == PRIVATE);
    let warm = engine::warm_up(private);
    let read = thread::spawn(move || read(private));
    let options = Options {
        title: if private {
            "Surfast (private window)".into()
        } else {
            "Surfast".into()
        },
        // The integrated GPU can block the window for half a second, see "Two GPUs" in PLAN.md.
        // shortcut: keeps the fast GPU of a laptop awake, use that of the screen before shipping to other PCs
        low_power: false,
        ..Default::default()
    };
    let browser = Browser {
        start: std::env::args().skip(1).find(|arg| arg != PRIVATE),
        parent: None,
        titlebar: None,
        read: Some(read),
        toolbar: Toolbar::new(Look::new(true, Color::BLUE)),
        pages: Vec::new(),
        info: Vec::new(),
        active: 0,
        finishing: Vec::new(),
        next_id: 0,
        warm: Some(warm),
        warm_graphics,
        shared: Rc::default(),
        rules: Rc::new(Rules {
            private,
            ..Default::default()
        }),
        zoom: 1.0,
        version: 0,
        saved: Vec::new(),
        asking: Vec::new(),
        next_question: 0,
        waiting: Vec::new(),
        picked: channel(),
        verified: channel(),
        sent: Sent::default(),
        offered: channel(),
        popup: None,
        page_menu: None,
        pictures: channel(),
        // Not while the browser starts.
        look_at: 20.0,
        events: Rc::default(),
        pressed: Rc::default(),
        delayed: Vec::new(),
        placed: [0; 3],
        holes: Vec::new(),
        revealed: false,
        closed: Vec::new(),
        closing: VecDeque::new(),
        leaving: None,
        arriving: None,
        covering: None,
        fresh: None,
        spare: None,
        spare_at: 0.0,
        finding: None,
        shown: false,
    };
    browser.shared.private.set(private);
    let done = run(options, browser);
    drop(open);
    if vulkan_only && let Err(error) = &done {
        // Vulkan is there, but may have no working driver. A program can open its window only once.
        eprintln!("{error}, trying DirectX");
        let mut again = process::Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        let again = again.args(std::env::args_os().skip(1));
        again
            .env("WGPU_BACKEND", "dx12")
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    update::install();
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_pages_that_close() {
        let tab = |id, url: &str, group| TabInfo {
            id,
            url: url.into(),
            group,
            ..Default::default()
        };
        let mut tabs = [
            tab(1, "https://a.example/", None),
            tab(2, HOME, None),
            tab(3, "https://b.example/", Some(9)),
            tab(4, "https://c.example/", Some(9)),
            tab(5, "https://d.example/", None),
            tab(6, "https://e.example/", None),
        ];
        tabs[4].problem = Some(Problem::Crashed);
        // The last one was not loaded yet.
        let pages = [Some(()), Some(()), Some(()), Some(()), Some(()), None];
        for (target, expected) in [
            (Target::Tab(1), vec![1]),
            (Target::Tab(2), vec![]),
            (Target::Tab(5), vec![]),
            (Target::Tab(6), vec![]),
            (Target::Group(9), vec![3, 4]),
            (Target::Window, vec![1, 3, 4]),
            (Target::Update, vec![1, 3, 4]),
        ] {
            let mut closing = Closing {
                target,
                downloads: None,
                asked: Vec::new(),
                until: None,
                focused: false,
            };
            while let Some(i) = closing.next(&tabs, &pages) {
                closing.asked.push(tabs[i].id);
            }
            assert_eq!(closing.asked, expected);
        }
        // Downloads only stop if nothing stays open.
        let all = |target: Target, tabs: &[TabInfo]| tabs.iter().all(|tab| target.includes(tab));
        assert!(all(Target::Window, &tabs));
        assert!(!all(Target::Tab(1), &tabs) && !all(Target::Group(9), &tabs));
        assert!(all(Target::Tab(1), &tabs[..1]) && all(Target::Group(9), &tabs[2..4]));
    }
}
