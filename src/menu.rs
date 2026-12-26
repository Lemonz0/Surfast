//! What opens below the menu button: the menu, the list of tabs, the find field and the zoom level.

use rust_glass::{accessibility::Role, input::Key, prelude::*};

use crate::{
    address,
    groups::{self, Paint, count_tabs},
    panels::INFO,
    toolbar::{
        BAR, CLOCK, CLOSE, Command, EXTENSIONS, MUTED, PANEL_RADIUS, PLUS, POPUP_EDGE, SEARCH,
        SHIELD, TabInfo, Toolbar, WIDE, display, fit, glyph, has_focus, outline, picture, states,
        tab_icon, title,
    },
};

const WIDTH: f32 = 274.0;
const PADDING: f32 = 5.0;
const ROW: f32 = 33.0;
const TAB_MENU_WIDTH: f32 = 216.0;
const SHEET_WIDTH: f32 = 252.0;
const SHEET_PADDING: f32 = 13.0;
/// The page is cut out right along the panel, so a shadow would only show in its corners.
const GLASS: Material = Material {
    shadow: 0.0,
    ..Material::THICK
};
/// How much of the color of the panel is on its glass at both ends of `Look::tint`. Keeps the text
/// readable.
const VEIL: (f32, f32) = (0.1, 0.9);
/// How much the glass blurs at both ends.
const BLUR: (f32, f32) = (4.0, 18.0);
/// How far around the panel its glass may take the light from.
const REACH: f32 = 48.0;
/// How long the zoom level shows after a change, in seconds.
const ZOOM_SHOWS: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Overlay {
    Menu,
    Tabs,
    /// The actions for the tab with this id, below this place in the bar.
    Tab {
        id: u64,
        x: f32,
    },
    /// The actions for the group with this id.
    Group {
        id: u64,
        x: f32,
    },
    /// The menu that the page asked for, with its corner here.
    Page {
        x: f32,
        y: f32,
    },
    /// The groups that the tab with this id can go to.
    Groups {
        id: u64,
        x: f32,
    },
    /// To name and color a new group for the tab with this id, or to change the group with it.
    Sheet {
        id: u64,
        x: f32,
    },
    /// What is known about the site of the page.
    Site,
    /// The page asks for a permission.
    Question,
    /// To rename or remove the bookmark of the page, which may just have been saved.
    Bookmark {
        new: bool,
    },
    /// The extensions that have a pop-up.
    Extensions,
    /// The pop-up of an extension, with its size.
    Popup(Vec2),
    Find,
    Zoom {
        percent: u32,
        until: f64,
    },
}

impl Overlay {
    /// Which place in the bar it opens below, if it is about a tab or group there.
    pub fn below(self) -> Option<f32> {
        match self {
            Self::Tab { x, .. }
            | Self::Group { x, .. }
            | Self::Groups { x, .. }
            | Self::Sheet { x, .. } => Some(x),
            _ => None,
        }
    }
}

/// A row of the menu that a page asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageRow {
    pub id: i32,
    /// What the engine calls it, in any language.
    pub name: String,
    pub label: String,
    /// The shortcut.
    pub hint: String,
    pub enabled: bool,
    pub checked: bool,
    /// It starts a new part of the menu.
    pub line: bool,
    /// What it opens.
    pub rows: Vec<PageRow>,
}

impl PageRow {
    /// Whether this is for a spelling that the engine does not tell.
    pub fn is_untold(&self) -> bool {
        self.label.is_empty() && self.name.eq_ignore_ascii_case("spellcheck")
    }

    fn icon(&self) -> &'static str {
        if self.checked {
            return "\u{e73e}";
        }
        match &*self.name {
            "back" => "\u{e76b}",
            "forward" => "\u{e76c}",
            "reload" => "\u{e72c}",
            "saveAs" | "saveLinkAs" | "saveImageAs" => "\u{e74e}",
            "print" => "\u{e749}",
            "undo" => "\u{e7a7}",
            "redo" => "\u{e7a6}",
            "cut" => "\u{e8c6}",
            "copy" | "copyImage" => "\u{e8c8}",
            "paste" => "\u{e77f}",
            "selectAll" => "\u{e8b3}",
            "openLinkInNewWindow" => "\u{e8a7}",
            "copyLinkLocation" | "copyImageLocation" => "\u{e71b}",
            "inspectElement" => "\u{e943}",
            _ => "",
        }
    }
}

/// A label without the marks for the keys of Windows menus.
pub fn plain(label: &str) -> String {
    label
        .split("&&")
        .map(|part| part.replace('&', ""))
        .collect::<Vec<_>>()
        .join("&")
}

/// Rows of the menu that a page asked for.
fn page_menu(rows: &[PageRow]) -> Vec<Item> {
    let row = |(i, row): (usize, &PageRow)| {
        let more = !row.rows.is_empty();
        let command = if more {
            Command::PageMore(i)
        } else {
            Command::PageItem(row.id)
        };
        Item {
            hint: if more { "\u{203a}" } else { &row.hint }.into(),
            line: row.line,
            ..item(row.icon(), &row.label, row.enabled.then_some(command))
        }
    };
    rows.iter().enumerate().map(row).collect()
}

#[derive(Default)]
pub struct Item {
    pub icon: &'static str,
    /// Shown in place of `icon`.
    pub image: Option<ImageId>,
    /// The color of `icon`, if it has one of its own.
    pub paint: Option<Color>,
    pub label: String,
    /// The shortcut, or more about a tab.
    pub hint: String,
    /// `None` if it does nothing now.
    pub command: Option<Command>,
    /// Only says something, so it never does anything.
    pub info: bool,
    /// Closes or deletes a lot.
    pub destructive: bool,
    /// There is a line above it.
    pub line: bool,
}

const GROUP: &str = "\u{f168}";
const EDIT: &str = "\u{e70f}";

/// The row to collapse or expand a group.
fn fold(group: &groups::Group) -> Item {
    let (icon, label) = if group.collapsed {
        ("\u{e70d}", "Expand group")
    } else {
        ("\u{e70e}", "Collapse group")
    };
    item(icon, label, Some(Command::Collapse(group.id)))
}

/// Rows of the menu.
fn menu(can_reopen: bool, full_screen: bool, site: bool, reader: Option<bool>) -> Vec<Item> {
    let full = if full_screen {
        "Exit full screen"
    } else {
        "Full screen"
    };
    let read = if reader == Some(true) {
        "Exit reader view"
    } else {
        "Reader view"
    };
    [
        (PLUS, "New tab", "Ctrl+T", Command::NewTab),
        ("\u{e78b}", "New window", "Ctrl+N", Command::NewWindow),
        (
            SHIELD,
            "New private window",
            "Ctrl+Shift+N",
            Command::NewPrivateWindow,
        ),
        (CLOSE, "Close tab", "Ctrl+W", Command::CloseActive),
        (
            "\u{e7a7}",
            "Reopen closed tab",
            "Ctrl+Shift+T",
            Command::Reopen,
        ),
        ("\u{e8fd}", "Open tabs", "Ctrl+Shift+A", Command::OpenTabs),
        ("\u{e734}", "Bookmark page", "Ctrl+D", Command::Bookmark),
        (
            "\u{e728}",
            "Bookmarks",
            "Ctrl+Shift+O",
            Command::Library("bookmarks"),
        ),
        (CLOCK, "History", "Ctrl+H", Command::Library("history")),
        (
            "\u{e896}",
            "Downloads",
            "Ctrl+J",
            Command::Library("downloads"),
        ),
        (INFO, "Site information", "", Command::SiteInfo),
        ("\u{e736}", read, "F9", Command::Reader),
        (SEARCH, "Find in page", "Ctrl+F", Command::Find),
        ("\u{e8a3}", "Zoom in", "Ctrl+Plus", Command::Zoom(1)),
        ("\u{e71f}", "Zoom out", "Ctrl+Minus", Command::Zoom(-1)),
        ("\u{e9a6}", "Reset zoom", "Ctrl+0", Command::Zoom(0)),
        ("\u{e74e}", "Save page", "Ctrl+S", Command::Save),
        ("\u{e749}", "Print", "Ctrl+P", Command::Print),
        ("\u{e740}", full, "F11", Command::FullScreen),
        (EXTENSIONS, "Extensions", "", Command::Extensions),
        ("\u{e713}", "Settings", "", Command::Library("settings")),
        (
            "\u{e943}",
            "Developer tools",
            "F12",
            Command::DeveloperTools,
        ),
    ]
    .map(|(icon, label, hint, command)| Item {
        icon,
        label: label.into(),
        hint: hint.into(),
        command: Some(command).filter(|c| match c {
            Command::Reopen => can_reopen,
            Command::Reader => reader.is_some(),
            Command::Bookmark | Command::SiteInfo => site,
            _ => true,
        }),
        ..Default::default()
    })
    .into()
}

fn item(icon: &'static str, label: &str, command: Option<Command>) -> Item {
    Item {
        icon,
        label: label.into(),
        command,
        ..Default::default()
    }
}

impl Toolbar {
    /// Rows of the menu for tab `i`, below `x`. The first one says which tab it is.
    fn tab_menu(&self, tab: &TabInfo, i: usize, x: f32) -> Vec<Item> {
        let id = tab.id;
        let pin = if tab.pinned { "Unpin tab" } else { "Pin tab" };
        let (speaker, mute) = if tab.muted {
            ("\u{e767}", "Unmute tab")
        } else {
            (MUTED, "Mute tab")
        };
        let mut rows = vec![
            item("", title(tab), None),
            item("\u{e718}", pin, Some(Command::Pin(i))),
            item(speaker, mute, Some(Command::Mute(i))),
            item("\u{e8c8}", "Duplicate tab", Some(Command::Duplicate(i))),
        ];
        if tab.pinned {
            rows.push(item(GROUP, "Unpin to add to a group", None));
        } else {
            let sheet = |id| Some(Command::Show(Overlay::Sheet { id, x }));
            rows.push(item(GROUP, "New tab group", sheet(id)));
            if self.groups.iter().any(|g| tab.group != Some(g.id)) {
                let label = match tab.group {
                    Some(_) => "Move to another group",
                    None => "Add to group",
                };
                let list = Command::Show(Overlay::Groups { id, x });
                rows.push(item("\u{e72a}", label, Some(list)));
            }
            if let Some(group) = tab.group.and_then(|id| self.group(id)) {
                rows.extend([
                    item(EDIT, "Edit group", sheet(group.id)),
                    fold(group),
                    item("\u{e738}", "Remove from group", Some(Command::Leave(id))),
                ]);
            }
        }
        rows.push(item(CLOSE, "Close tab", Some(Command::Close(i))));
        rows
    }

    /// Rows of the menu for a group.
    fn group_menu(&self, id: u64, tabs: &[TabInfo], x: f32) -> Vec<Item> {
        let Some(group) = self.group(id) else {
            return Vec::new();
        };
        let sheet = Command::Show(Overlay::Sheet { id, x });
        let close = Item {
            hint: groups::range(tabs, id).len().to_string(),
            destructive: true,
            ..item(CLOSE, "Close all tabs", Some(Command::CloseGroup(id)))
        };
        vec![
            fold(group),
            item(EDIT, "Edit name and color", Some(sheet)),
            item(GROUP, "Ungroup tabs", Some(Command::Ungroup(id))),
            close,
        ]
    }

    /// Rows of the list of groups that a tab can go to.
    fn group_list(&self, tab: &TabInfo, tabs: &[TabInfo]) -> Vec<Item> {
        let mut others: Vec<_> = self.groups.iter().collect();
        others.retain(|g| tab.group != Some(g.id));
        others.sort_by_key(|g| groups::range(tabs, g.id).start);
        let row = |g: &&groups::Group| Item {
            paint: Some(g.paint.color(&self.look)),
            hint: count_tabs(groups::range(tabs, g.id).len()),
            ..item(GROUP, &g.name, Some(Command::Join(tab.id, g.id)))
        };
        others.iter().map(row).collect()
    }

    pub fn open(&mut self, overlay: Overlay) {
        self.stop_editing();
        if let Overlay::Sheet { id, .. } = overlay {
            self.sheet = match self.group(id) {
                Some(group) => (group.name.clone(), group.paint),
                None => {
                    let next = self.groups.len() % Paint::ALL.len();
                    (String::new(), Paint::ALL[next])
                }
            };
        }
        // The list of tabs starts at the selected one, which `overlay` fills in.
        self.overlay_chosen = None;
        self.overlay_scroll = 0.0;
        self.looked_behind = false;
        self.confirm = false;
        self.take_focus = matches!(
            overlay,
            Overlay::Find | Overlay::Bookmark { .. } | Overlay::Sheet { .. }
        );
        self.overlay = Some(overlay);
    }

    /// Whether something made of glass needs a picture of the page, also while it fades out.
    pub fn needs_picture(&self) -> bool {
        self.look.glass && (self.in_menu() || self.editing.is_some() || self.on_picture)
    }

    /// Fills a panel that covers the page. One of glass is solid until there is something to see
    /// through it. With a `problem` there is no page.
    pub(crate) fn fill_panel(
        &mut self,
        ui: &mut Ui,
        id: Id,
        panel: Rect,
        glass: bool,
        problem: bool,
    ) {
        let look = self.look;
        let glass = glass && look.glass;
        let behind = self.behind.filter(|_| glass && !problem);
        self.on_picture = behind.is_some();
        // Without a page, its place is a part of this window, which the glass sees by itself.
        let sees = behind.is_some() || glass && problem;
        let clear = self.glide(ui.ctx, id, sees as u8 as f32, 0.12, false);
        let clear = clear.clamp(0.0, 1.0);
        let corner = Corner::Circular(PANEL_RADIUS);
        let clip = ui.clip;
        ui.clip = Rect {
            min: vec2(0.0, BAR),
            max: ui.ctx.screen.max,
        }
        .intersect(panel.expand(REACH));
        if let Some((image, page)) = behind {
            let all = rect(0.0, 0.0, 1.0, 1.0);
            ui.painter().image(page, 0.0, image, all, Color::WHITE);
        }
        let at = |(from, to): (f32, f32)| from + (to - from) * look.tint;
        if clear > 0.0 {
            let material = Material {
                blur: at(BLUR),
                ..GLASS
            };
            let glass = Glass::new(panel, corner, material)
                .presence(clear)
                .darkness(look.dark as u8 as f32);
            ui.painter().glass(&glass);
        }
        ui.clip = clip;
        // Without a picture the page is cut out along the corners, so what lies right next to them is
        // filled too.
        let fill = if sees { corner } else { 0.0.into() };
        let veil = 1.0 - (1.0 - at(VEIL)) * clear;
        ui.painter().fill(panel, fill, look.panel.alpha(veil));
    }

    pub fn show_zoom(&mut self, factor: f64, time: f64) {
        // The find field stays.
        if self.overlay != Some(Overlay::Find) {
            self.overlay = Some(Overlay::Zoom {
                percent: (factor * 100.0).round() as u32,
                until: time + ZOOM_SHOWS,
            });
        }
    }

    /// Whether a menu, the list of tabs or a sheet is open. They close when anything else is used.
    pub fn in_menu(&self) -> bool {
        matches!(
            self.overlay,
            Some(
                Overlay::Menu
                    | Overlay::Tabs
                    | Overlay::Tab { .. }
                    | Overlay::Group { .. }
                    | Overlay::Page { .. }
                    | Overlay::Groups { .. }
                    | Overlay::Sheet { .. }
                    | Overlay::Bookmark { .. }
                    | Overlay::Site
                    | Overlay::Extensions
            )
        )
    }

    /// Whether the bar is in use and has to stay in view in full screen.
    pub fn busy(&self) -> bool {
        self.editing.is_some()
            || self.part.is_some()
            || self.in_menu()
            || self.dragging()
            || matches!(
                self.overlay,
                Some(Overlay::Find | Overlay::Question | Overlay::Popup(_))
            )
    }

    pub(crate) fn overlay(
        &mut self,
        ctx: &mut Context,
        tabs: &[TabInfo],
        active: usize,
        out: &mut Vec<Command>,
    ) {
        let id = Id::new("overlay");
        let Some(overlay) = self.overlay else {
            ctx.set(id, Spring::new(0.0));
            ctx.set(id.with("glass"), Spring::new(0.0));
            return;
        };
        if let Overlay::Zoom { until, .. } = overlay {
            if ctx.time >= until {
                self.overlay = None;
                return;
            }
            let wait = std::time::Duration::from_secs_f64(until - ctx.time);
            ctx.request_repaint_after(wait);
        }
        // The tab or group that it is about, which may be closed by now.
        let target = match overlay {
            Overlay::Tab { id, .. }
            | Overlay::Group { id, .. }
            | Overlay::Groups { id, .. }
            | Overlay::Sheet { id, .. } => {
                let of = |t: &TabInfo| t.id == id || t.group == Some(id);
                match tabs.iter().position(of) {
                    Some(i) => i,
                    None => {
                        self.overlay = None;
                        return;
                    }
                }
            }
            _ => active,
        };
        let look = self.look;
        let shown = self.glide(ctx, id, 1.0, 0.11, false).clamp(0.0, 1.0);
        let problem = tabs[active].problem.is_some();
        let glass = self.in_menu();
        let items = match overlay {
            Overlay::Page { .. } => page_menu(&self.page_rows),
            Overlay::Menu => menu(
                self.can_reopen,
                self.caption.full_screen,
                address::site(&tabs[active].url).is_some(),
                self.reader,
            ),
            Overlay::Tabs => (0..tabs.len())
                .map(|i| Item {
                    icon: "",
                    label: title(&tabs[i]).into(),
                    hint: match states(&tabs[i]) {
                        none if none.is_empty() => display(&tabs[i].url),
                        states => states,
                    },
                    command: Some(Command::Select(i)),
                    ..Default::default()
                })
                .collect(),
            Overlay::Tab { x, .. } => self.tab_menu(&tabs[target], target, x),
            Overlay::Group { id, x } => self.group_menu(id, tabs, x),
            Overlay::Groups { .. } => self.group_list(&tabs[target], tabs),
            Overlay::Site => self.site_rows(&tabs[active]),
            Overlay::Extensions => self.extension_rows(&tabs[active]),
            _ => Vec::new(),
        };

        let width = match overlay {
            Overlay::Zoom { .. } => 64.0,
            Overlay::Tab { .. } | Overlay::Group { .. } | Overlay::Groups { .. } => TAB_MENU_WIDTH,
            Overlay::Sheet { .. } => SHEET_WIDTH,
            Overlay::Site | Overlay::Question => 320.0,
            Overlay::Popup(size) => size.x + 2.0 * POPUP_EDGE,
            _ => WIDTH,
        };
        let edge = if matches!(overlay, Overlay::Sheet { .. }) {
            6.0
        } else {
            8.0
        };
        let right = match overlay.below() {
            Some(x) => (x + width / 2.0).clamp(width + edge, (self.width - edge).max(width + edge)),
            None if let Overlay::Page { x, .. } = overlay => (x + width).min(self.width - edge),
            None if self.below_address() => (self.width + width) / 2.0,
            None => self.width - if self.width < WIDE { 8.0 } else { 142.0 },
        };
        let rows = match overlay {
            Overlay::Bookmark { .. } | Overlay::Question => 3,
            _ => items.len().max(1),
        };
        let content = ROW * rows as f32;
        let mut height = content + 2.0 * PADDING;
        if let Overlay::Popup(size) = overlay {
            height = size.y + 2.0 * POPUP_EDGE;
        }
        if let Overlay::Sheet { id, .. } = overlay {
            let more = if self.group(id).is_some() { 34.0 } else { 0.0 };
            height = 139.0 + more + 2.0 * SHEET_PADDING;
        }
        let height = height.min(ctx.screen.height() - BAR - 8.0);
        let width = width.min(self.width - 16.0);
        let right = right.max(width + edge);
        let top = match overlay {
            Overlay::Page { y, .. } => y.min(ctx.screen.height() - height - 8.0).max(BAR),
            _ => BAR,
        };
        let panel = rect(right - width, top - 3.0 * (1.0 - shown), width, height)
            .snap(ctx.pixels_per_point);
        self.panel = Some(panel);
        let inner = panel.shrink(PADDING);

        let keyed = self.in_menu() && self.choose_item(ctx, overlay, &items, active);
        let overflow = (content - inner.height()).max(0.0);
        if let (true, Some(i)) = (keyed, self.overlay_chosen) {
            let top = ROW * i as f32;
            self.overlay_scroll = self
                .overlay_scroll
                .clamp((top + ROW - inner.height()).max(0.0), top);
        }

        let mut run = None;
        let screen = ctx.screen;
        region(ctx, "overlay", screen, |ui| {
            ui.clip = Rect {
                min: vec2(0.0, BAR),
                max: screen.max,
            };
            // Keeps the pointer from what is below.
            ui.interact(id, panel, Sense::Hover);
            self.fill_panel(ui, id.with("glass"), panel, glass, problem);
            outline(ui, panel, Corner::Circular(PANEL_RADIUS), 0.12, &look);
            ui.opacity = shown;
            match overlay {
                Overlay::Find => return self.find_field(ui, inner, out),
                Overlay::Question => return self.question(ui, inner, ROW, out),
                Overlay::Bookmark { new } => return self.bookmark_sheet(ui, inner, new, out),
                Overlay::Sheet { id, .. } => {
                    return self.group_sheet(ui, panel.shrink(SHEET_PADDING), id, out);
                }
                Overlay::Zoom { percent, .. } => {
                    let style = TextStyle::new(13.0).weight(Weight::Medium);
                    let text = ui.layout_text(&format!("{percent}%"), &style);
                    ui.painter().text_centered(inner, &text, look.ink, 1.0);
                    if let Some(node) = ui.access(id, Role::Label, inner) {
                        node.label(format!("Zoom {percent}%"));
                    }
                    return;
                }
                // The page of the extension is on top.
                Overlay::Popup(_) => return,
                Overlay::Menu
                | Overlay::Tabs
                | Overlay::Tab { .. }
                | Overlay::Group { .. }
                | Overlay::Page { .. }
                | Overlay::Groups { .. }
                | Overlay::Site
                | Overlay::Extensions => {}
            }

            let wheel = ui.scroll_wheel(id.with("scroll"), inner, false, true);
            self.overlay_scroll = (self.overlay_scroll - wheel.y).clamp(0.0, overflow);
            ui.clip = ui.clip.intersect(inner);
            for (i, item) in items.iter().enumerate() {
                let y = inner.min.y + ROW * i as f32 - self.overlay_scroll;
                let area = rect(inner.min.x, y, inner.width(), ROW);
                if !area.intersect(inner).is_positive() {
                    continue;
                }
                let tab = match overlay {
                    Overlay::Tabs => Some(&tabs[i]),
                    Overlay::Tab { .. } if i == 0 => Some(&tabs[target]),
                    _ => None,
                };
                if self.item(ui, id.with(i), area, item, tab, i, active) {
                    run = Some(i);
                }
            }
            if overflow > 0.0 {
                let length = inner.height() * inner.height() / content;
                let y = inner.min.y + self.overlay_scroll * inner.height() / content;
                ui.painter().fill(
                    rect(inner.max.x - 3.0, y, 3.0, length),
                    Corner::Capsule,
                    look.ink.alpha(0.28),
                );
            }
        });
        if self.in_menu() && self.overlay_chosen.is_some() && ctx.input.take_key(Key::Enter) {
            run = self.overlay_chosen;
        }
        let command = run.and_then(|i| items.into_iter().nth(i)?.command);
        if let Some(command) = command {
            // These change what the rows say.
            if command == Command::ForgetSite && !std::mem::replace(&mut self.confirm, true) {
                ctx.request_repaint();
                return;
            }
            if let Command::PageMore(i) = command {
                self.page_rows = std::mem::take(&mut self.page_rows[i].rows);
                self.overlay_chosen = None;
                self.overlay_scroll = 0.0;
                ctx.request_repaint();
                return;
            }
            if matches!(command, Command::Permit(_) | Command::BlockAds(_)) {
                out.push(command);
                return;
            }
            self.overlay = None;
            // The others move the keyboard themselves.
            if !matches!(
                command,
                Command::NewTab
                    | Command::OpenTabs
                    | Command::Bookmark
                    | Command::SiteInfo
                    | Command::Extensions
                    | Command::Popup(_)
                    | Command::Show(_)
                    | Command::Find
                    | Command::Select(_)
            ) {
                out.push(Command::FocusPage);
            }
            out.push(command);
        }
    }

    /// Handles the keys that move through `items`. Returns whether the choice changed.
    fn choose_item(
        &mut self,
        ctx: &mut Context,
        overlay: Overlay,
        items: &[Item],
        active: usize,
    ) -> bool {
        let before = self.overlay_chosen;
        if overlay == Overlay::Tabs && before.is_none() {
            self.overlay_chosen = Some(active);
        }
        let enabled = |i: &usize| items[*i].command.is_some();
        while let Some(down) = ctx
            .input
            .take_key(Key::Down)
            .then_some(true)
            .or_else(|| ctx.input.take_key(Key::Up).then_some(false))
        {
            let (n, at) = (items.len(), self.overlay_chosen);
            self.overlay_chosen = (1..=n)
                .map(|step| match at {
                    Some(i) if down => (i + step) % n,
                    Some(i) => (i + n - step) % n,
                    None if down => step - 1,
                    None => n - step,
                })
                .find(enabled);
        }
        self.overlay_chosen != before
    }

    /// Draws a row and returns whether it was clicked.
    #[allow(clippy::too_many_arguments)]
    fn item(
        &self,
        ui: &mut Ui,
        id: Id,
        area: Rect,
        item: &Item,
        tab: Option<&TabInfo>,
        i: usize,
        active: usize,
    ) -> bool {
        let look = self.look;
        let chosen = self.overlay_chosen == Some(i);
        let enabled = item.command.is_some();
        let sense = if enabled { Sense::Click } else { Sense::Hover };
        let r = ui.interact(id, area, sense);
        let role = if item.info {
            Role::Label
        } else if tab.is_some() {
            Role::ListItem
        } else {
            Role::MenuItem
        };
        if let Some(node) = ui.access(id, role, area) {
            let node = node
                .label(format!("{}, {}", item.label, item.hint))
                .selected(chosen);
            node.disabled = !enabled;
        }
        if item.line {
            let line = rect(area.min.x + 10.0, area.min.y, area.width() - 20.0, 1.0);
            let line = line.snap(ui.ctx.pixels_per_point);
            ui.painter().fill(line, 0.0, look.ink.alpha(0.14));
        }
        if chosen {
            ui.painter().fill(area, 8.0, look.accent.alpha(0.2));
        } else if r.hovered && enabled {
            ui.painter().fill(area, 8.0, look.hover);
        }
        let (ink, quiet) = if enabled || item.info || tab.is_some() {
            (look.ink, look.quiet())
        } else {
            (look.disabled, look.disabled)
        };
        let ink = if item.destructive { look.danger } else { ink };
        let y = area.center().y;
        let icon = vec2(area.min.x + 18.0, y);
        match (tab, item.image) {
            (Some(tab), ..) => tab_icon(ui, icon, tab, tab.suspended, look.title),
            (None, Some(image)) => picture(ui, icon, image, 1.0),
            (None, None) => glyph(ui, icon, 16.0, item.icon, item.paint.unwrap_or(ink)),
        }
        if tab.is_some() && enabled && i == active {
            let mark = rect(area.min.x, y - 7.0, 3.0, 14.0);
            ui.painter().fill(mark, Corner::Capsule, look.accent);
        }
        let hint = fit(ui.ctx, &item.hint, 12.0, 150.0, tab.is_some());
        let hint = ui.layout_text(&hint, &TextStyle::new(12.0));
        let room = area.width() - 54.0 - hint.size.x;
        let label = fit(ui.ctx, &item.label, 13.0, room, item.info);
        let label = ui.layout_text(&label, &TextStyle::new(13.0));
        let mut painter = ui.painter();
        let at = vec2(area.min.x + 34.0, y - label.size.y / 2.0);
        painter.text(at, &label, ink);
        let at = vec2(area.max.x - 10.0 - hint.size.x, y - hint.size.y / 2.0);
        painter.text(at, &hint, quiet);
        r.clicked
    }

    fn bookmark_sheet(&mut self, ui: &mut Ui, area: Rect, new: bool, out: &mut Vec<Command>) {
        let look = self.look;
        let row = |i: f32| rect(area.min.x, area.min.y + ROW * i, area.width(), ROW);
        let heading = if new { "Bookmark saved" } else { "Bookmark" };
        let text = ui.layout_text(heading, &TextStyle::new(13.0).weight(Weight::Semibold));
        let at = vec2(area.min.x + 10.0, row(0.0).center().y - text.size.y / 2.0);
        ui.painter().text(at, &text, look.ink);
        let id = ui.make_id("heading");
        if let Some(node) = ui.access(id, Role::Label, row(0.0)) {
            node.label(heading);
        }

        let field = row(1.0).shrink2(vec2(6.0, 1.0));
        ui.painter().fill(field, 8.0, look.lens);
        outline(ui, field, Corner::Circular(8.0), 0.14, &look);
        // As in the find field, only the text of the widget shows.
        let clip = field.shrink2(vec2(8.0, 7.0));
        let wide = field.expand2(vec2(-8.0 + 12.0, 0.0));
        let mut name = std::mem::take(&mut self.bookmark.1);
        let r = self.text_field(ui, "bookmark", wide, clip, &mut name, "Name");
        if r.is_some_and(|r| r.changed) {
            out.push(Command::RenameBookmark(name.clone()));
        }
        self.bookmark.1 = name;

        let mut done = ui.ctx.input.key(Key::Enter);
        for (i, label) in ["Remove", "Done"].into_iter().enumerate() {
            let x = [area.min.x + 6.0, area.max.x - 86.0][i];
            let button = rect(x, row(2.0).min.y + 5.0, 80.0, 26.0);
            let id = ui.make_id(label);
            let focused = has_focus(ui, id);
            let clicked = self.button(ui, id, button, label);
            if i == 0 && (clicked || focused && done) {
                out.push(Command::RemoveBookmark);
                done = true;
            }
            done |= clicked;
        }
        if done {
            self.overlay = None;
            out.push(Command::FocusPage);
        }
    }

    /// Asks for the name and color of a group.
    fn group_sheet(&mut self, ui: &mut Ui, area: Rect, id: u64, out: &mut Vec<Command>) {
        let look = self.look;
        let old = self.group(id).is_some();
        let text = ui.layout_text("Name", &TextStyle::new(12.0));
        ui.painter().text(area.min, &text, look.quiet());

        let field = rect(area.min.x, area.min.y + 21.0, area.width(), 32.0);
        ui.painter().fill(field, 8.0, look.lens);
        outline(ui, field, Corner::Circular(8.0), 0.14, &look);
        // As in the find field, only the text of the widget shows.
        let clip = field.shrink2(vec2(8.0, 7.0));
        let wide = field.expand2(vec2(-8.0 + 12.0, 0.0));
        let mut text = std::mem::take(&mut self.sheet.0);
        let ready = self.text_field(ui, "group name", wide, clip, &mut text, "Name of the group");
        self.sheet.0 = text;
        let name = groups::name(&self.sheet.0);

        // Enter is for what has the keyboard, and else for the whole sheet.
        let mut enter = ready.is_some() && ui.ctx.input.key(Key::Enter);
        let step = (area.width() - 27.0) / (Paint::ALL.len() - 1) as f32;
        for (i, paint) in Paint::ALL.into_iter().enumerate() {
            let button = rect(area.min.x + step * i as f32, field.max.y + 12.0, 27.0, 27.0);
            let id = ui.make_id(paint.name());
            let r = ui.interact(id, button, Sense::Click);
            ui.ctx.focusable(id);
            let chosen = self.sheet.1 == paint;
            if let Some(node) = ui.access(id, Role::RadioButton, button) {
                node.label(paint.name()).toggled(chosen);
            }
            let color = paint.color(&look);
            ui.painter()
                .fill(button.shrink(3.5), Corner::Capsule, color);
            if chosen {
                ui.painter()
                    .stroke(button.shrink(1.0), Corner::Capsule, 1.5, color);
                glyph(ui, button.center(), 11.0, "\u{e73e}", look.panel);
            } else if r.hovered {
                ui.painter()
                    .stroke(button.shrink(1.0), Corner::Capsule, 1.0, look.disabled);
            }
            if r.focused {
                let ring = button.expand(1.0);
                ui.painter().stroke(ring, Corner::Capsule, 2.0, look.accent);
            }
            if r.clicked || r.focused && enter {
                self.sheet.1 = paint;
                enter = false;
                ui.ctx.request_repaint();
            }
        }

        let mut y = field.max.y + 12.0 + 27.0 + 14.0;
        let mut done = None;
        let mut button = |ui: &mut Ui, area: Rect, label: &str, command: Option<Command>| {
            let id = ui.make_id(label);
            let focused = has_focus(ui, id);
            if self.button(ui, id, area, label) || focused && std::mem::take(&mut enter) {
                done = Some(command);
            }
        };
        if old {
            let row = rect(area.min.x, y, area.width(), 26.0);
            button(ui, row, "Ungroup tabs", Some(Command::Ungroup(id)));
            y += 34.0;
        }
        let half = (area.width() - 8.0) / 2.0;
        let [left, right] = [0.0, half + 8.0].map(|x| rect(area.min.x + x, y, half, 28.0));
        button(ui, left, "Cancel", None);
        let save = if old { "Save" } else { "Create group" };
        let commit = name.map(|name| {
            if old {
                Command::ChangeGroup(id, name, self.sheet.1)
            } else {
                Command::MakeGroup(id, name, self.sheet.1)
            }
        });
        match commit {
            Some(commit) => {
                button(ui, right, save, Some(commit.clone()));
                if enter {
                    done = Some(Some(commit));
                }
            }
            None => {
                let id = ui.make_id(save);
                if let Some(node) = ui.access(id, Role::Button, right) {
                    node.label(save).disabled = true;
                }
                ui.painter().fill(right, 8.0, look.tab);
                let text = ui.layout_text(save, &TextStyle::new(12.0));
                ui.painter().text_centered(right, &text, look.disabled, 1.0);
                if enter {
                    // The field gave up the keyboard.
                    self.take_focus = true;
                    ui.ctx.request_repaint();
                }
            }
        }
        if let Some(command) = done {
            self.overlay = None;
            out.push(Command::FocusPage);
            out.extend(command);
        }
    }

    fn find_field(&mut self, ui: &mut Ui, area: Rect, out: &mut Vec<Command>) {
        let look = self.look;
        let on_panel = ui.ctx.input.pressed
            && ui
                .ctx
                .input
                .pointer
                .is_some_and(|p| area.expand(PADDING).contains(p));
        if on_panel && !ui.ctx.input.focused {
            // The page has the keyboard.
            out.push(Command::Find);
        }
        // Taken from the field, which would give up the keyboard.
        if ui.ctx.input.take_key(Key::Enter) {
            out.push(Command::FindNext(!ui.ctx.input.modifiers.shift));
        }

        let y = area.center().y;
        glyph(ui, vec2(area.min.x + 18.0, y), 14.0, SEARCH, look.suspended);
        let buttons = area.max.x - 84.0;
        let mut text = std::mem::take(&mut self.find_text);
        let count = if text.is_empty() {
            String::new()
        } else {
            format!("{}/{}", self.found.0, self.found.1)
        };
        let count = ui.layout_text(&count, &TextStyle::new(12.0));
        let end = buttons - 8.0 - count.size.x;
        ui.painter()
            .text(vec2(end, y - count.size.y / 2.0), &count, look.suspended);
        // The widget has 12 points of its own around the text, and an outline that must not show.
        let clip = Rect {
            min: area.min + vec2(34.0, 7.0),
            max: vec2(end - 6.0, area.max.y - 7.0),
        };
        let field = Rect {
            min: vec2(clip.min.x - 12.0, area.min.y),
            max: vec2(clip.max.x + 12.0, area.max.y),
        };
        let r = self.text_field(ui, "find", field, clip, &mut text, "Find in page");
        if r.is_some_and(|r| r.changed) {
            out.push(Command::FindText(text.clone()));
        }
        self.find_text = text;

        for (i, (icon, label)) in [
            ("\u{e70e}", "Previous match"),
            ("\u{e70d}", "Next match"),
            (CLOSE, "Close find"),
        ]
        .into_iter()
        .enumerate()
        {
            let area = rect(buttons + 28.0 * i as f32, y - 14.0, 28.0, 28.0);
            let id = ui.make_id(("find", i));
            let r = ui.interact(id, area, Sense::Click);
            if let Some(node) = ui.access(id, Role::Button, area) {
                node.label(label);
            }
            if r.hovered {
                ui.painter().fill(area, Corner::Capsule, look.hover);
            }
            glyph(ui, area.center(), 12.0, icon, look.ink);
            if !r.clicked {
                continue;
            }
            if i == 2 {
                self.overlay = None;
                out.push(Command::FocusPage);
            } else {
                out.push(Command::FindNext(i == 1));
                // The click took the keyboard from the field.
                self.take_focus = true;
            }
        }
    }
}
