//! The bar at the top of the window: navigation, tabs with the address in the selected one, and the
//! caption buttons. Knows nothing about the page engine. All sizes are in points.

use std::ops::Range;

use rust_glass::{
    accessibility::Role,
    input::{Key, Modifiers},
    prelude::*,
};
use url::Url;

use crate::{
    address::{self, ENGINES, HOME, SearchEngine, is_new_tab},
    engine::Kind,
    extensions::Change,
    groups::{self, Group, Paint, count_tabs},
    history::Visited,
    look::Look,
    menu::{Overlay, PageRow},
    panels::{INFO, Problem, Question},
    permission::{self, Access, Exception, Permission},
    preview::{Picture, Preview, Target},
    store,
    titlebar::Caption,
};

/// Height of the bar. The page starts right below it and never moves.
pub const BAR: f32 = 44.0;
pub const CAPTION_BUTTON: f32 = 46.0;
const CAPTION: f32 = 3.0 * CAPTION_BUTTON;
const NAVIGATION: Rect = rect(8.0, 7.0, 100.0, 30.0);
/// From this width on, the button for a new tab is next to the caption buttons.
pub const WIDE: f32 = 600.0;
/// From this width on there is room for the button of the extensions.
const WIDER: f32 = 760.0;
/// Between a pop-up and the edge of its panel, so its corners do not stick out.
pub const POPUP_EDGE: f32 = 5.0;
pub const EXTENSIONS: &str = "\u{ea86}";
/// Between the selected tab and its neighbors.
const LENS_GAP: f32 = 6.0;
const TAB_WIDTH: (f32, f32) = (30.0, 160.0);
/// Narrower tabs have less space around the icon and title.
const ROOMY_TAB: f32 = 88.0;
/// Narrower tabs show just the icon, without a title or close button.
const TITLED_TAB: f32 = 64.0;
const LENS_WIDTH: (f32, f32) = (240.0, 432.0);
/// How much the address field grows on each side.
const GROWTH: f32 = 32.0;
const ROW: f32 = 32.0;
const PANEL_PADDING: f32 = 4.0;
pub const PANEL_RADIUS: f32 = 12.0;
/// The widest a header of a group gets.
const HEADER_WIDTH: f32 = 118.0;
/// What a header takes besides its name and count.
const HEADER_REST: f32 = 38.0;
/// Things that would travel farther jump to their place.
const FAR: f32 = 180.0;
const HINT: &str = "Search or enter address";

// Characters of the Windows icon font.
const BACK: &str = "\u{e76b}";
const FORWARD: &str = "\u{e76c}";
const RELOAD: &str = "\u{e72c}";
pub const PLUS: &str = "\u{e710}";
pub const CLOSE: &str = "\u{e711}";
const MORE: &str = "\u{e712}";
pub const MUTED: &str = "\u{e74f}";
pub const SHIELD: &str = "\u{ea18}";
const GLOBE: &str = "\u{e774}";
pub const CLOCK: &str = "\u{e81c}";
pub const SEARCH: &str = "\u{e721}";
const TRASH: &str = "\u{e74d}";

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Back,
    Forward,
    Reload,
    Stop,
    Open(String),
    NewTab,
    Select(usize),
    NextTab,
    PreviousTab,
    Close(usize),
    CloseActive,
    EditAddress,
    /// Look for pages to suggest for this text.
    Suggest(String),
    /// Forget this from a time on, in seconds since 1970.
    Clear(Kind, i64),
    /// Follow the settings, which have changed.
    Settings,
    /// Close the window, install the new version and open the tabs again.
    Update,
    /// Ask for the folder that downloads go to.
    PickFolder,
    FocusPage,
    /// Move the keyboard to the next part of the window.
    NextPart,
    /// Open or close the menu.
    Menu,
    OpenTabs,
    /// Save the page as a bookmark and open the sheet to change it.
    Bookmark,
    RenameBookmark(String),
    RemoveBookmark,
    /// Go to one of the lists: "tabs", "bookmarks", "history", "downloads" or "settings".
    Library(&'static str),
    /// The same as `Select` and `Close` for the tab with this id.
    SelectId(u64),
    CloseId(u64),
    /// Open the menu of a tab, below this place in the bar.
    TabMenu(usize, f32),
    /// Pin or unpin a tab.
    Pin(usize),
    /// Mute or unmute a tab.
    Mute(usize),
    Duplicate(usize),
    /// Move a tab before the one that is now at the second place, or to the end, and into this
    /// group or out of its own.
    Move(usize, usize, Option<u64>),
    /// The same for a whole group.
    MoveGroup(u64, usize),
    /// Open this below the bar.
    Show(Overlay),
    /// Open the menu of what has the keyboard in the bar.
    ContextMenu,
    /// Do what the row with this number in the menu of the page says.
    PageItem(i32),
    /// Show the rows below the one at this place in the menu of the page.
    PageMore(usize),
    /// Start a group with this tab.
    MakeGroup(u64, String, Paint),
    ChangeGroup(u64, String, Paint),
    /// Collapse or expand a group.
    Collapse(u64),
    /// Let the tabs of a group go, which stay open.
    Ungroup(u64),
    /// Put a tab at the end of a group.
    Join(u64, u64),
    /// Take a tab out of its group.
    Leave(u64),
    CloseGroup(u64),
    /// Open the group again that was closed last.
    UndoClose,
    /// Take the keyboard from the page.
    TakeKeyboard,
    /// Open the last closed tab again.
    Reopen,
    NewWindow,
    NewPrivateWindow,
    /// Open or close the reader view, if the page has an article.
    Reader,
    /// Open or close the information about the site.
    SiteInfo,
    /// Keep an answer for a site.
    Permit(Exception),
    /// Block ads on the site in view, or allow them.
    BlockAds(bool),
    /// Answer the question of the page, only for this time unless it is `Block`.
    Answer(Access),
    /// Open the blocked pop-up with this number.
    OpenBlocked(usize),
    /// Delete what the site has saved.
    ForgetSite,
    /// Check who is there, and then show or copy the password with this id.
    Verify(i64),
    /// Open or close the list of extensions.
    Extensions,
    /// Open the pop-up of an extension at this address.
    Popup(String),
    /// Do something with extensions.
    Extension(Change),
    /// Open the tabs from before a crash, or forget them.
    Restore(bool),
    Find,
    FindText(String),
    /// Go to the next match, or the previous one for `false`.
    FindNext(bool),
    /// Zoom in or out by some steps. 0 resets it.
    Zoom(i32),
    Save,
    Print,
    FullScreen,
    DeveloperTools,
}

/// An extension in the list that the bar opens.
pub struct Shown {
    pub name: String,
    pub icon: Option<[ImageId; 2]>,
    /// The address of its pop-up, if it has one.
    pub popup: Option<String>,
}

/// What a tab shows.
#[derive(Clone, Default)]
pub struct TabInfo {
    pub id: u64,
    pub title: String,
    pub url: String,
    /// The icon of the site, in color and in gray.
    pub icon: Option<[ImageId; 2]>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// How far the page has loaded, from 0 to 1. `None` when it is done.
    pub progress: Option<f32>,
    pub suspended: bool,
    /// Pinned tabs come before all others.
    pub pinned: bool,
    pub muted: bool,
    /// The id of the group it is in, see `groups`.
    pub group: Option<u64>,
    /// For the preview.
    pub picture: Picture,
    /// Why there is no page.
    pub problem: Option<Problem>,
    /// About the certificate that was refused.
    pub certificate: String,
    /// The addresses of pop-ups that were blocked.
    pub blocked: Vec<String>,
    /// When to suspend the tab if it is in the background, in `Context::time`.
    pub sleep_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Page(Visited),
    Search(String),
    Clear,
}

/// Parts of the bar that F6 goes through. The address field is the last.
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    /// Only while there is one.
    Question,
    Navigation,
    Tabs,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Still a click.
    Pressed,
    Moving,
    /// Nothing happens any more until the button is released.
    Cancelled,
}

/// A tab or the header of a group that was pressed and may be dragged.
#[derive(Clone, Copy)]
struct Drag {
    /// Of the tab or group.
    id: u64,
    phase: Phase,
    /// `Toolbar::scroll` from before, for when it is cancelled.
    scroll: [f32; 2],
}

pub struct Toolbar {
    pub look: Look,
    pub caption: Caption,
    /// Where clicks do something, for the title bar. The rest moves the window.
    pub targets: Vec<Rect>,
    /// Where the suggestions cover the page.
    pub panel: Option<Rect>,
    pub overlay: Option<Overlay>,
    /// The row chosen with the arrow keys.
    pub overlay_chosen: Option<usize>,
    pub overlay_scroll: f32,
    /// The menu that the page asked for.
    pub page_rows: Vec<PageRow>,
    /// A picture of the page and where that is, for the glass of menus to blur.
    pub behind: Option<(ImageId, Rect)>,
    /// That picture was asked for since something of glass opened.
    pub looked_behind: bool,
    /// The panel is drawn on that picture in this frame, also right next to its corners.
    pub on_picture: bool,
    /// In no order. Which tabs they have is in `TabInfo::group`.
    pub groups: Vec<Group>,
    /// The name and color in the sheet for a group.
    pub sheet: (String, Paint),
    /// The text about a group that was closed, and until when it shows.
    pub notice: Option<(String, f64)>,
    /// Where that covers the page.
    pub notice_area: Option<Rect>,
    /// The menu key was pressed.
    pub menu_key: bool,
    pub can_reopen: bool,
    pub engine: &'static SearchEngine,
    /// Address and name of the bookmark in the sheet.
    pub bookmark: (String, String),
    /// Whether the reader view is open. `None` if the page has no article.
    pub reader: Option<bool>,
    /// Whether this is a private window.
    pub private: bool,
    /// The answers that are kept for sites.
    pub kept: Vec<Exception>,
    /// What no site may do unless it has an answer of its own.
    pub refused: Vec<Permission>,
    /// Those that are on.
    pub extensions: Vec<Shown>,
    /// Whether ads are blocked on the site. `None` if they are not on any.
    pub ads: Option<bool>,
    /// The first question of the page.
    pub question: Option<Question>,
    /// The number of the question in view, and since when it is.
    pub asked: (Option<u64>, f64),
    /// The details about a certificate are open.
    pub details: bool,
    /// The tab and problem whose panel had the keyboard.
    pub shown_problem: Option<(u64, Problem)>,
    /// Where the site information opens.
    shield: Rect,
    pub find_text: String,
    /// The match in view and how many there are.
    pub found: (i32, i32),
    /// The text in the address field while it is being edited.
    pub editing: Option<String>,
    /// The last change of that text was typing at its end.
    typed: bool,
    /// The name of a site that starts with what was typed, and its address.
    pub completion: Option<(String, String)>,
    /// The icons for the completion and the suggestions: the address, the file and the image.
    pub icons: Vec<(String, Vec<u8>, ImageId)>,
    rows: Vec<Row>,
    /// The suggestion chosen with the arrow keys.
    chosen: Option<usize>,
    /// The row to clear the history or a site was used once and asks to confirm.
    pub confirm: bool,
    /// The text field gets the keyboard in this frame, with its text selected.
    pub take_focus: bool,
    select_all: bool,
    had_focus: bool,
    /// The part that has the keyboard.
    pub part: Option<Part>,
    /// The part gets the keyboard in this frame.
    enter_part: bool,
    /// Where the middle button was clicked since the last frame.
    pub middle_click: Option<Vec2>,
    /// How far the tabs left and right of the selected one are scrolled away from their neighbor.
    scroll: [f32; 2],
    drag: Option<Drag>,
    pub preview: Preview,
    /// What just got another place.
    moved: Option<Moved>,
    /// The group whose header changed, and whether it is new.
    changed: Option<(u64, bool)>,
    /// The tab or header to scroll into view.
    reveal: Option<Id>,
    /// Where the left edges of the background tabs and headers were in the last frame.
    shown: Vec<(Id, f32)>,
    /// The last motion was because groups changed.
    moved_groups: bool,
    /// Another tab was selected, which shows without any motion.
    switched: bool,
    active_id: u64,
    pub width: f32,
}

/// Why things glide to their places.
#[derive(Clone, Copy, PartialEq)]
enum Moved {
    /// This tab was dropped or pinned.
    Tab(u64),
    /// Groups changed. What was not in view before fades in.
    Groups,
}

/// Something in the row of tabs.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    /// The tab at this place.
    Tab(usize),
    /// The header at this place in the list of them.
    Header(usize),
}

/// The header of a group.
#[derive(Clone, Debug)]
struct Header {
    id: u64,
    members: Range<usize>,
    collapsed: bool,
    /// As wide as it wants to be, and with nothing left of its name.
    width: (f32, f32),
}

/// Where the tabs and headers go.
struct Strip {
    /// The selected tab.
    lens: Rect,
    /// The widest the lens may get.
    room: f32,
    active: usize,
    /// All that can be seen or scrolled to, also the selected tab.
    order: Vec<Spot>,
    /// Left and right of the lens. `None` without tabs, or without space for one.
    sides: [Option<Side>; 2],
}

/// The tabs and headers on one side of the lens.
struct Side {
    area: Rect,
    /// The width of a tab.
    tab: f32,
    gap: f32,
    /// How far this side can scroll.
    overflow: f32,
    /// From the lens on, with their distance from there and their width.
    places: Vec<(Spot, f32, f32)>,
}

/// Where something would be dropped.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drop {
    /// Before the tab that is now here.
    to: usize,
    group: Option<u64>,
    /// Where to show that. `None` if nothing would change, or there is another sign for it.
    line: Option<f32>,
}

/// How much the selected tab can grow on each side as the address field, in this much room.
fn growth(lens: Rect, room: f32) -> f32 {
    ((room - lens.width()) / 2.0).clamp(0.0, GROWTH)
}

/// Lays out the row. `grown` is how far the address field has grown, from 0 to 1.
fn strip(width: f32, tabs: usize, active: usize, headers: &[Header], grown: f32) -> Strip {
    let (left, end) = if width < WIDE {
        (148.0, 178.0)
    } else if width < WIDER {
        (116.0, 210.0)
    } else {
        (116.0, 242.0)
    };
    // The lens stays centered, so the larger end counts on both sides.
    let room = (width - 2.0 * end).max(0.0);
    let w = (0.3 * width).clamp(LENS_WIDTH.0, LENS_WIDTH.1).min(room);
    let lens = rect((width - w) / 2.0, 7.0, w, 30.0);
    // The other tabs make room for the field, so that it covers none of them.
    let growth = growth(lens, room) * grown;
    let hidden = |i: usize| {
        let mut closed = headers.iter().filter(|h| h.collapsed);
        i != active && closed.any(|h| h.members.contains(&i))
    };
    let order: Vec<Spot> = (0..tabs)
        .flat_map(|i| {
            let header = headers.iter().position(|h| h.members.start == i);
            let tab = (!hidden(i)).then_some(Spot::Tab(i));
            header.map(Spot::Header).into_iter().chain(tab)
        })
        .collect();
    let at = order.iter().position(|s| *s == Spot::Tab(active));
    let at = at.unwrap_or_default();
    let before = order[..at].iter().rev().copied().collect();
    let sides = [
        (left, lens.min.x - growth - LENS_GAP, before),
        (
            lens.max.x + growth + LENS_GAP,
            width - end,
            order.get(at + 1..).unwrap_or_default().to_vec(),
        ),
    ]
    .map(|(from, to, spots)| side(rect(from, 0.0, to - from, BAR), &spots, headers));
    Strip {
        lens,
        room,
        active,
        order,
        sides,
    }
}

/// Lays out one side. `spots` start at the lens.
fn side(area: Rect, spots: &[Spot], headers: &[Header]) -> Option<Side> {
    let space = area.width();
    if spots.is_empty() || space < TAB_WIDTH.0 {
        return None;
    }
    let widths = |f: fn(&Header) -> f32| -> f32 {
        let width = |spot: &Spot| match spot {
            Spot::Header(i) => f(&headers[*i]),
            Spot::Tab(_) => 0.0,
        };
        spots.iter().map(width).sum()
    };
    let (wanted, least) = (widths(|h| h.width.0), widths(|h| h.width.1));
    let is_tab = |spot: &&Spot| matches!(spot, Spot::Tab(_));
    let tabs = spots.iter().filter(is_tab).count() as f32;
    let groups = spots.len() as f32 - tabs;
    let gap = match (space - wanted - 6.0 * groups + 6.0) / tabs {
        _ if tabs == 0.0 => 6.0,
        90.0.. => 6.0,
        58.0.. => 4.0,
        _ => 2.0,
    };
    let gaps = gap * (spots.len() - 1) as f32;
    let tab = if tabs == 0.0 {
        0.0
    } else {
        ((space - wanted - gaps) / tabs).clamp(TAB_WIDTH.0, TAB_WIDTH.1)
    };
    // The names of groups give way before anything has to scroll.
    let missing = (tab * tabs + gaps + wanted - space).max(0.0);
    let given = missing.min(wanted - least);
    let shrink = if given > 0.0 {
        given / (wanted - least)
    } else {
        0.0
    };
    let mut at = 0.0;
    let place = |spot: &Spot| {
        let width = match spot {
            Spot::Tab(_) => tab,
            Spot::Header(i) => {
                let (wanted, least) = headers[*i].width;
                wanted - (wanted - least) * shrink
            }
        };
        let from = at;
        at += width + gap;
        (*spot, from, width)
    };
    Some(Side {
        area,
        tab,
        gap,
        places: spots.iter().map(place).collect(),
        // Less is only rounding.
        overflow: Some(missing - given).filter(|o| *o > 0.01).unwrap_or(0.0),
    })
}

impl Strip {
    /// The side of a background tab or header, how far it is from the lens there, and its width.
    fn find(&self, spot: Spot) -> Option<(usize, &Side, f32, f32)> {
        self.sides.iter().enumerate().find_map(|(i, side)| {
            let side = side.as_ref()?;
            let (_, from, width) = side.places.iter().find(|(s, ..)| *s == spot)?;
            Some((i, side, *from, *width))
        })
    }

    /// The left edge of a background tab or header, which may be out of view.
    fn left(&self, spot: Spot, scroll: [f32; 2]) -> Option<f32> {
        let (side, s, from, width) = self.find(spot)?;
        Some(if side == 0 {
            s.area.max.x - from - width + scroll[0]
        } else {
            s.area.min.x + from - scroll[1]
        })
    }

    /// The left and right edge of anything in the row, also of the selected tab.
    fn edges(&self, spot: Spot, scroll: [f32; 2]) -> Option<(f32, f32)> {
        if spot == Spot::Tab(self.active) {
            return Some((self.lens.min.x, self.lens.max.x));
        }
        let left = self.left(spot, scroll)?;
        Some((left, left + self.find(spot)?.3))
    }

    /// What is at `x` or closest to it, on that side of the lens.
    fn over(&self, x: f32, scroll: [f32; 2]) -> Spot {
        let lens = Spot::Tab(self.active);
        if (self.lens.min.x..=self.lens.max.x).contains(&x) {
            return lens;
        }
        let Some(side) = &self.sides[(x > self.lens.max.x) as usize] else {
            return lens;
        };
        let x = x.clamp(side.area.min.x, side.area.max.x);
        let away = |spot: Spot| {
            let (left, right) = self.edges(spot, scroll).unwrap_or_default();
            (left - x).max(x - right).max(0.0)
        };
        let spots = side.places.iter().map(|(spot, ..)| *spot);
        spots
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
            .unwrap_or(lens)
    }

    /// Where a tab goes that is dropped at `x`.
    fn drop_tab(
        &self,
        x: f32,
        scroll: [f32; 2],
        tabs: &[TabInfo],
        headers: &[Header],
        pinned: bool,
    ) -> Drop {
        let spot = self.over(x, scroll);
        let (left, right) = self.edges(spot, scroll).unwrap_or_default();
        let (to, group) = match spot {
            Spot::Header(i) if x < left => (headers[i].members.start, None),
            Spot::Header(i) => (headers[i].members.end, Some(headers[i].id)),
            Spot::Tab(i) => match tabs[i].group {
                // The empty space behind the last tab is in no group.
                Some(id) if x > right + LENS_GAP => (groups::range(tabs, id).end, None),
                // The middle decides between before and after.
                group => (i + (x > (left + right) / 2.0) as usize, group),
            },
        };
        let first = groups::pinned(tabs);
        let (to, group) = if pinned {
            (to.min(first), None)
        } else {
            (to.max(first), group)
        };
        let line = Some(self.line(to, group, scroll, tabs, headers));
        Drop { to, group, line }
    }

    /// Where the group of `header` goes when it is dropped at `x`: never into another one.
    fn drop_group(
        &self,
        x: f32,
        scroll: [f32; 2],
        tabs: &[TabInfo],
        headers: &[Header],
        header: &Header,
    ) -> Drop {
        let spot = self.over(x, scroll);
        let over = match spot {
            Spot::Header(i) => Some(&headers[i]),
            Spot::Tab(i) => headers.iter().find(|h| h.members.contains(&i)),
        };
        // All that is in view of a group counts as one.
        let parts = self.order.iter().filter(|s| match (**s, over) {
            (Spot::Header(i), Some(over)) => headers[i].id == over.id,
            (Spot::Tab(i), Some(over)) => over.members.contains(&i),
            (part, None) => part == spot,
        });
        let edges = parts.filter_map(|s| self.edges(*s, scroll));
        let (left, right) = edges
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or_default();
        let after = x > (left + right) / 2.0;
        let to = match (over, spot) {
            (Some(over), _) if after => over.members.end,
            (Some(over), _) => over.members.start,
            (None, Spot::Tab(i)) => i + after as usize,
            (None, Spot::Header(_)) => header.members.start,
        };
        let to = to.max(groups::pinned(tabs));
        let same = (header.members.start..=header.members.end).contains(&to);
        Drop {
            to,
            group: None,
            line: (!same).then(|| self.line(to, None, scroll, tabs, headers)),
        }
    }

    /// Where to show that something goes before tab `to`, into `group`.
    fn line(
        &self,
        to: usize,
        group: Option<u64>,
        scroll: [f32; 2],
        tabs: &[TabInfo],
        headers: &[Header],
    ) -> f32 {
        // A header comes before its first member.
        let place = |spot: &Spot| match spot {
            Spot::Tab(i) => (*i, 1),
            Spot::Header(i) => (headers[*i].members.start, 0),
        };
        let starts = headers.iter().any(|h| h.members.start == to);
        let first = starts && tabs[to].group != group;
        let at = (to, !first as i32);
        let split = self.order.partition_point(|s| place(s) < at);
        // Next to the lens the neighbor may be on its other side.
        let (spot, after) = if to <= self.active {
            (self.order[split], false)
        } else {
            (self.order[split - 1], true)
        };
        let (left, right) = self.edges(spot, scroll).unwrap_or_default();
        let side = self.find(spot).map(|(_, s, ..)| s);
        let gap = side.map_or(LENS_GAP, |s| s.gap) / 2.0;
        let x = if after { right + gap } else { left - gap };
        match side {
            Some(s) => x.clamp(s.area.min.x, s.area.max.x),
            None => x,
        }
    }
}

impl Toolbar {
    pub fn new(look: Look) -> Self {
        Self {
            look,
            caption: Caption::default(),
            targets: Vec::new(),
            panel: None,
            overlay: None,
            overlay_chosen: None,
            overlay_scroll: 0.0,
            page_rows: Vec::new(),
            behind: None,
            looked_behind: false,
            on_picture: false,
            groups: Vec::new(),
            sheet: (String::new(), Paint::Blue),
            notice: None,
            notice_area: None,
            menu_key: false,
            can_reopen: false,
            engine: &ENGINES[0],
            bookmark: Default::default(),
            reader: None,
            private: false,
            kept: Vec::new(),
            refused: Vec::new(),
            ads: None,
            extensions: Vec::new(),
            question: None,
            asked: (None, 0.0),
            details: false,
            shown_problem: None,
            shield: Rect::NOTHING,
            find_text: String::new(),
            found: (0, 0),
            editing: None,
            typed: false,
            completion: None,
            icons: Vec::new(),
            rows: Vec::new(),
            chosen: None,
            confirm: false,
            take_focus: false,
            select_all: false,
            had_focus: false,
            part: None,
            enter_part: false,
            middle_click: None,
            scroll: [0.0; 2],
            drag: None,
            preview: Preview::default(),
            moved: None,
            changed: None,
            reveal: None,
            shown: Vec::new(),
            moved_groups: false,
            switched: false,
            active_id: 0,
            width: 0.0,
        }
    }

    /// Starts editing the address, with `url` selected.
    pub fn edit(&mut self, url: &str) {
        self.editing = Some(if is_new_tab(url) { "" } else { url }.into());
        self.overlay = None;
        self.looked_behind = false;
        self.take_focus = true;
        self.part = None;
        self.chosen = None;
        self.completion = None;
    }

    pub fn stop_editing(&mut self) {
        self.editing = None;
        self.part = None;
    }

    /// Shows `pages` below the address field, found for `text`.
    pub fn suggest(&mut self, text: &str, pages: Vec<Visited>) {
        let last = if !text.trim().is_empty() {
            Some(Row::Search(text.trim().into()))
        } else {
            (!pages.is_empty()).then_some(Row::Clear)
        };
        self.rows = pages.into_iter().map(Row::Page).chain(last).collect();
        self.chosen = None;
        self.confirm = false;
    }

    /// Fills in the rest of a site's name, but not after deleting, which could never end then.
    pub fn complete(&mut self, completion: Option<(String, String)>) {
        self.completion = completion.filter(|_| self.typed);
    }

    /// Lets the tabs glide to their places after this one got another.
    pub fn moved(&mut self, id: u64) {
        self.moved = Some(Moved::Tab(id));
    }

    /// Lets the tabs glide to their places after groups changed.
    pub fn regrouped(&mut self) {
        self.moved = Some(Moved::Groups);
    }

    /// Shows that this group is new, or has another name, color or place.
    pub fn group_changed(&mut self, id: u64, new: bool) {
        self.changed = Some((id, new));
    }

    pub fn group(&self, id: u64) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// What is special about a tab, in words.
    fn about(&self, tab: &TabInfo) -> String {
        let group = tab.group.and_then(|id| self.group(id));
        let group = group.map(|g| format!("In group {}", g.name));
        let states = Some(states(tab)).filter(|s| !s.is_empty());
        let all: Vec<_> = states.into_iter().chain(group).collect();
        all.join(", ")
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some_and(|d| d.phase == Phase::Moving)
    }

    /// Ends dragging without moving the tab. Returns whether there was anything to end.
    pub fn cancel_drag(&mut self) -> bool {
        match &mut self.drag {
            Some(drag) if drag.phase == Phase::Moving => {
                drag.phase = Phase::Cancelled;
                self.scroll = drag.scroll;
                true
            }
            _ => false,
        }
    }

    /// Remembers what was pressed: a tab or the header of a group.
    fn press(&mut self, id: u64) {
        self.drag = Some(Drag {
            id,
            phase: Phase::Pressed,
            scroll: self.scroll,
        });
    }

    /// Whether the end of a press is a click, and not the end of dragging.
    fn clicks(&self) -> bool {
        self.drag.is_none_or(|d| d.phase == Phase::Pressed)
    }

    /// Moves the keyboard from the page through the parts of the bar and back.
    pub fn next_part(&mut self) -> Option<Command> {
        self.enter_part = true;
        let question = self.overlay == Some(Overlay::Question);
        if !question && self.overlay.take().is_some() {
            self.part = None;
        }
        match self.part {
            _ if self.editing.is_some() => {
                self.stop_editing();
                return Some(Command::FocusPage);
            }
            None if question => self.part = Some(Part::Question),
            None | Some(Part::Question) => self.part = Some(Part::Navigation),
            Some(Part::Navigation) => self.part = Some(Part::Tabs),
            Some(Part::Tabs) => return Some(Command::EditAddress),
        }
        None
    }

    /// Shows the question of the browser itself, and gives it the keyboard.
    pub fn ask(&mut self) {
        self.stop_editing();
        self.overlay = Some(Overlay::Question);
        self.part = Some(Part::Question);
        self.enter_part = true;
    }

    /// Whether the keyboard moves to this part in this frame.
    pub fn entered(&self, part: Part) -> bool {
        self.enter_part && self.part == Some(part)
    }

    pub fn glide(&self, ctx: &mut Context, id: Id, to: f32, seconds: f32, jump: bool) -> f32 {
        if jump || self.look.reduce_motion {
            ctx.set(id, Spring::new(to));
        }
        // A critically damped spring settles in about its response time.
        ctx.animate(id, to, Tuning::new(seconds, 1.0))
    }

    pub fn show(&mut self, ctx: &mut Context, tabs: &[TabInfo], active: usize) -> Vec<Command> {
        let mut out = Vec::new();
        let look = self.look;
        ctx.theme.dark = look.dark;
        ctx.theme.accent = look.accent;
        ctx.clear_color = look.base;
        self.targets.clear();

        let focused = ctx.input.focused;
        if self.had_focus && !focused {
            self.stop_editing();
            self.cancel_drag();
            if self.in_menu() {
                self.overlay = None;
            }
        } else if !self.had_focus && focused && !self.busy() {
            // Back from another window: the page had the keyboard before.
            out.push(Command::FocusPage);
        }
        self.had_focus = focused;
        if self.editing.is_none() && ctx.input.take_key(Key::Escape) {
            if self.cancel_drag() {
            } else if self.overlay == Some(Overlay::Question) {
                out.push(Command::Answer(Access::Ask));
            } else if self.overlay.take().is_none() && !self.preview.dismiss() {
                out.push(Command::Stop);
            }
            out.push(Command::FocusPage);
            self.part = None;
        }

        // Enter belongs to what is open now, also if that closes in this frame.
        let idle = self.overlay.is_none() && self.editing.is_none() && self.part.is_none();
        let width = ctx.screen.width();
        let resized = std::mem::replace(&mut self.width, width) != width;
        self.preview.target = None;
        let button = match self.overlay {
            Some(Overlay::Site) => self.shield,
            Some(Overlay::Extensions) if width >= WIDER => rect(width - 204.0, 7.0, 30.0, 30.0),
            _ => rect(width - 172.0, 7.0, 30.0, 30.0),
        };
        let own_button = self.overlay.is_some_and(|o| o.below().is_none());
        let outside = |p: Vec2| {
            !(own_button && button.contains(p)) && !self.panel.is_some_and(|r| r.contains(p))
        };
        // The button itself closes the menu when the click ends.
        if self.in_menu() && ctx.input.pressed && ctx.input.pointer.is_some_and(outside) {
            self.overlay = None;
            out.push(Command::FocusPage);
        }
        let sheet = matches!(
            self.overlay,
            Some(Overlay::Bookmark { .. } | Overlay::Sheet { .. })
        );
        if self.in_menu() && !sheet {
            // Enter is for the rows, and not for the button that opened them.
            ctx.set_focus(None);
        }
        self.switched = self.active_id != tabs[active].id;
        if self.switched {
            self.active_id = tabs[active].id;
            self.cancel_drag();
            self.preview.dismiss();
            self.scroll = [0.0; 2];
            // Switching tabs never waits for the address field or the suggestions of the last one.
            for id in ["grown", "panel"] {
                ctx.set(Id::new(id), Spring::new(0.0));
            }
        }

        ctx.background()
            .fill(rect(0.0, 0.0, width, BAR), 0.0, look.base);
        let bar = rect(0.0, 0.0, width, BAR);
        region(ctx, "bar", bar, |ui| {
            self.navigation(ui, &tabs[active], &mut out);
            self.tabs(ui, tabs, active, &mut out);
            self.caption_buttons(ui);
        });
        self.problem(ctx, &tabs[active], idle, &mut out);
        self.overlay(ctx, tabs, active, &mut out);
        self.show_preview(ctx, tabs, resized);
        self.show_notice(ctx, &mut out);
        self.enter_part = false;
        self.menu_key = false;
        self.middle_click = None;
        out
    }

    fn navigation(&mut self, ui: &mut Ui, tab: &TabInfo, out: &mut Vec<Command>) {
        let look = self.look;
        surface(ui, NAVIGATION, look.lens, 0.14, &look);
        let reload = if tab.progress.is_some() {
            (CLOSE, 14.0, "Stop", true, Command::Stop)
        } else {
            (RELOAD, 14.0, "Reload", true, Command::Reload)
        };
        let buttons = [
            (BACK, 16.0, "Back", tab.can_go_back, Command::Back),
            (
                FORWARD,
                16.0,
                "Forward",
                tab.can_go_forward,
                Command::Forward,
            ),
            reload,
            (PLUS, 16.0, "New tab", true, Command::NewTab),
            (EXTENSIONS, 15.0, "Extensions", true, Command::Extensions),
            (MORE, 17.0, "Menu", true, Command::Menu),
        ];
        let room = self.width >= WIDER;
        let at_store = store::on_page(&tab.url).is_some() && !self.private;
        let ids = [0, 1, 2, 3, 4, 5].map(|i| ui.make_id(("navigation", i)));
        // The one without room is skipped by the arrow keys too.
        let order: Vec<Id> = (0..ids.len())
            .filter(|i| room || *i != 4)
            .map(|i| ids[i])
            .collect();
        let focus = self.part == Some(Part::Navigation);
        let mut focus_to = (focus && self.enter_part).then_some(ids[2]);
        for (i, (icon, size, label, enabled, command)) in buttons.into_iter().enumerate() {
            if i == 4 && !room {
                continue;
            }
            let area = match i {
                3 if self.width < WIDE => rect(112.0, 7.0, 30.0, 30.0),
                3 if room => rect(self.width - 236.0, 7.0, 30.0, 30.0),
                3 | 4 => rect(self.width - 204.0, 7.0, 30.0, 30.0),
                5 => rect(self.width - 172.0, 7.0, 30.0, 30.0),
                _ => rect(10.0 + 32.0 * i as f32, 7.0, 32.0, 30.0),
            };
            self.targets.push(area);
            let sense = if enabled { Sense::Click } else { Sense::Hover };
            let r = ui.interact(ids[i], area, sense);
            if let Some(node) = ui.access(ids[i], Role::Button, area) {
                node.label(label).disabled = !enabled;
            }
            ui.ctx.focusable(ids[i]);
            let open = match self.overlay {
                Some(Overlay::Menu | Overlay::Tabs) => i == 5,
                Some(Overlay::Extensions | Overlay::Popup(_)) => i == 4,
                _ => false,
            };
            if open {
                surface(ui, area, look.lens, 0.14, &look);
            }
            if r.hovered && enabled {
                ui.painter()
                    .fill(area.shrink2(vec2(1.0, 2.0)), Corner::Capsule, look.hover);
            }
            let ink = if enabled { look.ink } else { look.disabled };
            glyph(ui, area.center(), size, icon, ink);
            if i == 4 && at_store {
                // The page is about one that can be added.
                let dot = Rect::from_center_size(area.center() + vec2(9.0, -8.0), vec2(7.0, 7.0));
                ui.painter().fill(dot, Corner::Capsule, look.accent);
            }
            if r.focused {
                ring(ui, area.shrink(3.0), &look);
                let at = order
                    .iter()
                    .position(|id| *id == ids[i])
                    .unwrap_or_default();
                focus_to = focus_to.or(arrow(ui.ctx, &order, at));
            }
            if r.clicked || r.focused && enabled && pressed_enter(ui.ctx, ids[i]) {
                out.push(command);
            }
        }
        if focus_to.is_some() {
            ui.ctx.set_focus(focus_to);
        }
    }

    /// The headers of all groups.
    fn headers(&self, ctx: &mut Context, tabs: &[TabInfo]) -> Vec<Header> {
        let header = |g: &Group| {
            let members = groups::range(tabs, g.id);
            let count = members.len().to_string();
            let count = ctx.measure(&count, 11.0, Weight::Regular).x.ceil();
            let name = ctx.measure(&g.name, 12.0, Weight::Medium).x.ceil();
            let least = HEADER_REST + count;
            Header {
                id: g.id,
                members,
                collapsed: g.collapsed,
                width: ((least + name).min(HEADER_WIDTH), least),
            }
        };
        self.groups.iter().map(header).collect()
    }

    fn tabs(&mut self, ui: &mut Ui, tabs: &[TabInfo], active: usize, out: &mut Vec<Command>) {
        let headers = self.headers(ui.ctx, tabs);
        let editing = self.editing.is_some();
        let seconds = if editing { 0.155 } else { 0.13 };
        let id = Id::new("grown");
        let to = match ui.ctx.get::<Spring>(id).value {
            _ if editing => 1.0,
            // The press that ended this may be on a tab, which must not move away below it.
            now if ui.ctx.input.down => now,
            _ => 0.0,
        };
        let grown = self.glide(ui.ctx, id, to, seconds, false);
        let strip = strip(self.width, tabs.len(), active, &headers, grown);
        let id_of = |spot: Spot| match spot {
            Spot::Tab(i) => Id::new(("tab", tabs[i].id)),
            Spot::Header(i) => Id::new(("group", headers[i].id)),
        };
        let ids: Vec<Id> = strip.order.iter().map(|spot| id_of(*spot)).collect();
        let lens = id_of(Spot::Tab(active));
        let mut focus_to = (self.part == Some(Part::Tabs) && self.enter_part).then_some(lens);
        if self.part == Some(Part::Tabs)
            && let Some(i) = ids.iter().position(|id| has_focus(ui, *id))
        {
            focus_to = focus_to.or(arrow(ui.ctx, &ids, i));
        }

        for (side, s) in strip.sides.iter().enumerate() {
            match s {
                Some(s) => self.scroll_side(ui, side, s),
                None => self.scroll[side] = 0.0,
            }
        }
        let drop = self.drag_over(ui.ctx, tabs, &strip, &headers, out);
        let reveal = self.reveal.take();
        if let Some(i) = focus_to
            .or(reveal)
            .and_then(|id| ids.iter().position(|x| *x == id))
            && let Some((side, s, from, width)) = strip.find(strip.order[i])
        {
            // What gets the keyboard or another place comes into view.
            let scroll = &mut self.scroll[side];
            *scroll = scroll.clamp((from + width - s.area.width()).max(0.0), from);
        }

        let moved = self.moved.take();
        if let Some(moved) = moved {
            self.moved_groups = moved == Moved::Groups;
        }
        let changed = self.changed.take();
        let shown = std::mem::take(&mut self.shown);
        let dragged = self.drag.filter(|_| self.dragging()).map(|d| d.id);
        for (spot, id) in strip.order.iter().zip(&ids) {
            let (spot, id) = (*spot, *id);
            if id == lens {
                continue;
            }
            ui.ctx.focusable(id);
            let Some((_, s, _, width)) = strip.find(spot) else {
                continue;
            };
            let left = strip.left(spot, self.scroll).unwrap_or_default();
            let motions = ["shift", "settle", "appear", "fresh"].map(|name| id.with(name));
            let [shift, settle, appear, fresh] = motions;
            if let Some(moved) = moved {
                let itself = matches!(spot, Spot::Tab(i) if moved == Moved::Tab(tabs[i].id));
                let from = shown.iter().find(|(shown, _)| *shown == id);
                // Far travel would only distract.
                let by = from.map_or(0.0, |(_, x)| x - left);
                let by = if itself || by.abs() >= FAR { 0.0 } else { by };
                let new = from.is_none() && moved == Moved::Groups;
                ui.ctx.set(shift, Spring::new(by));
                ui.ctx.set(settle, Spring::new(itself as u8 as f32));
                ui.ctx.set(appear, Spring::new(new as u8 as f32));
            } else if self.switched {
                for motion in motions {
                    ui.ctx.set(motion, Spring::new(0.0));
                }
            }
            if let (Spot::Header(i), Some((group, new))) = (spot, changed)
                && headers[i].id == group
            {
                let motion = if new { appear } else { fresh };
                ui.ctx.set(motion, Spring::new(1.0));
            }
            let seconds = if self.moved_groups { 0.14 } else { 0.12 };
            let left = left + self.glide(ui.ctx, shift, 0.0, seconds, false);
            self.shown.push((id, left));
            let settle = self.glide(ui.ctx, settle, 0.0, 0.14, false);
            let appear = self.glide(ui.ctx, appear, 0.0, 0.14, false).clamp(0.0, 1.0);
            let fresh = self.glide(ui.ctx, fresh, 0.0, 0.1, false).clamp(0.0, 1.0);
            let opacity = (1.0 - appear) * (1.0 - 0.35 * fresh);
            let (y, height) = match spot {
                Spot::Tab(_) => (8.0, 28.0),
                Spot::Header(_) => (9.0, 26.0),
            };
            // Snapping both edges keeps the rounding from adding up along the row.
            let pill = rect(left - 4.0 * appear, y, width, height);
            let pill = pill.snap(ui.ctx.pixels_per_point);
            if !pill.intersect(s.area).is_positive() {
                continue;
            }
            match spot {
                Spot::Tab(i) => {
                    let scale = 1.0 + 0.025 * settle;
                    let pill = pill.scale_from_center(scale, scale);
                    let of = [Some(tabs[i].id), tabs[i].group];
                    let dragged = dragged.is_some() && of.contains(&dragged);
                    let dim = if dragged { 0.28 } else { 1.0 - 0.45 * settle };
                    ui.opacity = dim * opacity;
                    self.background_tab(ui, &tabs[i], i, id, pill, s, out);
                }
                Spot::Header(i) => {
                    let id_of_group = headers[i].id;
                    let dragged = dragged == Some(id_of_group);
                    ui.opacity = if dragged { 0.28 } else { opacity };
                    let target = drop.is_some_and(|d| d.group == Some(id_of_group));
                    self.header(ui, &headers[i], id, pill, s, target, out);
                }
            }
            ui.opacity = 1.0;
        }
        ui.ctx.focusable(lens);
        let growth = growth(strip.lens, strip.room);
        let field = strip.lens.expand2(vec2(growth * grown, grown));
        let full = strip.lens.expand2(vec2(growth, 1.0));
        self.lens(ui, &tabs[active], active, lens, field, full, out);
        if focus_to.is_some() {
            ui.ctx.set_focus(focus_to);
        }
        self.dragged(ui, tabs, &strip, &headers, drop);
        if let Some(drag) = self.drag
            && !ui.ctx.input.down
        {
            self.drag = None;
            if drag.phase == Phase::Moving {
                out.push(Command::FocusPage);
                let tab = tabs.iter().position(|t| t.id == drag.id);
                match (drop, tab) {
                    (Some(Drop { to, group, .. }), Some(i)) => {
                        if i == active {
                            self.scroll = [0.0; 2];
                        }
                        self.reveal = Some(id_of(Spot::Tab(i)));
                        out.push(Command::Move(i, to, group));
                    }
                    (Some(Drop { to, .. }), None) => {
                        self.reveal = Some(Id::new(("group", drag.id)));
                        out.push(Command::MoveGroup(drag.id, to));
                    }
                    (None, _) => self.scroll = drag.scroll,
                }
            }
        }
    }

    /// Follows what was pressed, and returns where it would go.
    fn drag_over(
        &mut self,
        ctx: &mut Context,
        tabs: &[TabInfo],
        strip: &Strip,
        headers: &[Header],
        out: &mut Vec<Command>,
    ) -> Option<Drop> {
        let (drag, p) = (self.drag.as_mut()?, ctx.input.pointer?);
        if drag.phase == Phase::Pressed && (p - ctx.input.press_origin).length() >= 5.0 {
            drag.phase = Phase::Moving;
            ctx.set(Id::new("pickup"), Spring::new(1.0));
            // For Escape, and to notice when another window comes to the front.
            out.push(Command::TakeKeyboard);
        }
        let id = drag.id;
        let tab = tabs.iter().find(|t| t.id == id);
        let header = headers.iter().find(|h| h.id == id);
        if tab.is_none() && header.is_none() {
            self.cancel_drag();
        }
        if !self.dragging() {
            return None;
        }
        if let Some(group) = tab.and_then(|t| t.group)
            && self.way_out().contains(p)
        {
            return Some(Drop {
                to: groups::range(tabs, group).end,
                group: None,
                line: None,
            });
        }
        if !(-10.0..=BAR + 20.0).contains(&p.y) {
            return None;
        }
        for (side, s) in strip.sides.iter().enumerate() {
            let Some(s) = s.as_ref().filter(|s| s.overflow > 0.0) else {
                continue;
            };
            let near = |edge: f32| (p.x - edge).abs() <= 16.0 && !strip.lens.contains(p);
            let by = near(s.area.min.x) as i8 - near(s.area.max.x) as i8;
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let scroll = self.scroll[side];
            let to = scroll + sign * by as f32 * 240.0 * ctx.dt;
            self.scroll[side] = to.clamp(0.0, s.overflow);
            if self.scroll[side] != scroll {
                ctx.request_repaint();
            }
        }
        Some(match (tab, header) {
            (_, Some(header)) => strip.drop_group(p.x, self.scroll, tabs, headers, header),
            (Some(tab), _) => strip.drop_tab(p.x, self.scroll, tabs, headers, tab.pinned),
            (None, None) => return None,
        })
    }

    /// Where a tab can be dropped to leave its group.
    fn way_out(&self) -> Rect {
        rect((self.width - 176.0) / 2.0, 48.0, 176.0, 32.0)
    }

    /// Draws the copy of what is dragged at the pointer, the line where it would go, and the target
    /// to leave the group.
    fn dragged(
        &mut self,
        ui: &mut Ui,
        tabs: &[TabInfo],
        strip: &Strip,
        headers: &[Header],
        drop: Option<Drop>,
    ) {
        let look = self.look;
        let (Some(drag), Some(p)) = (self.drag.filter(|_| self.dragging()), ui.ctx.input.pointer)
        else {
            return;
        };
        let down = self.glide(ui.ctx, Id::new("pickup"), 0.0, 0.09, false);
        let scale = 1.0 - 0.02 * down;
        let copy = |ui: &mut Ui, width: f32, height: f32| {
            rect(p.x - width / 2.0, 7.0 + down, width, height)
                .snap(ui.ctx.pixels_per_point)
                .scale_from_center(scale, scale)
        };
        if let Some(i) = tabs.iter().position(|t| t.id == drag.id) {
            if tabs[i].group.is_some() {
                self.draw_way_out(ui, p);
            }
            let width = strip
                .find(Spot::Tab(i))
                .map_or(132.0, |(.., w)| w.min(132.0));
            let pill = copy(ui, width, 28.0);
            // Tabs shine through their color, but this one is above others.
            ui.painter().fill(pill, Corner::Capsule, look.lens);
            tab_face(ui, pill, &tabs[i], width, false, &look);
        } else if let Some(header) = headers.iter().find(|h| h.id == drag.id)
            && let Some(group) = self.group(header.id)
        {
            // Without the arrow.
            let pill = copy(ui, header.width.0 - 16.0, 26.0);
            header_face(ui, pill, group, header.members.len(), 1.0, None, &look);
        }
        if let Some(x) = drop.and_then(|d| d.line) {
            let group = self.group(drag.id);
            let ink = group.map_or(look.accent, |g| g.paint.color(&look));
            let line = rect(x - 1.0, 8.0, 2.0, 28.0).snap(ui.ctx.pixels_per_point);
            ui.painter().fill(line, 0.0, ink);
        }
    }

    fn draw_way_out(&mut self, ui: &mut Ui, pointer: Vec2) {
        let look = self.look;
        let area = self.way_out().snap(ui.ctx.pixels_per_point);
        self.panel = Some(area);
        let over = area.contains(pointer);
        let screen = ui.ctx.screen;
        region(ui.ctx, "way out", screen, |ui| {
            // The page is cut out along the corners, so all of it is filled.
            ui.painter().fill(area, 0.0, look.panel);
            let corner = Corner::Circular(PANEL_RADIUS);
            if over {
                ui.painter().fill(area, corner, look.accent.alpha(0.2));
                let edge = area.shrink(1.0);
                let corner = Corner::Circular(PANEL_RADIUS - 1.0);
                ui.painter().stroke(edge, corner, 2.0, look.accent);
            } else {
                outline(ui, area, corner, 0.12, &look);
            }
            let text = ui.layout_text("Remove from group", &TextStyle::new(12.0));
            ui.painter().text_centered(area, &text, look.ink, 1.0);
        });
    }

    /// The header of a group, which opens and closes it and moves it as a whole.
    #[allow(clippy::too_many_arguments)]
    fn header(
        &mut self,
        ui: &mut Ui,
        header: &Header,
        id: Id,
        pill: Rect,
        side: &Side,
        target: bool,
        out: &mut Vec<Command>,
    ) {
        let look = self.look;
        let Some(group) = self.group(header.id).cloned() else {
            return;
        };
        let bar = ui.clip;
        ui.clip = bar.intersect(side.area);
        let visible = pill.intersect(ui.clip);
        self.targets.push(visible);
        let r = ui.interact(id, pill, Sense::Click);
        if r.pressed {
            self.press(group.id);
        }
        let count = header.members.len();
        if let Some(node) = ui.access(id, Role::Button, pill) {
            node.label(format!("Group {}, {}", group.name, count_tabs(count)))
                .expanded(!group.collapsed);
        }
        let hovered = r.hovered && !self.dragging();
        let tint = (hovered || target) as u8 as f32;
        let tint = self.glide(ui.ctx, id.with("tint"), tint, 0.09, false);
        let open = !group.collapsed as u8 as f32;
        let open = self.glide(ui.ctx, id.with("open"), open, 0.14, false);
        header_face(ui, pill, &group, count, tint, Some(open), &look);
        if target {
            let ink = group.paint.color(&look);
            let edge = pill.shrink(1.0);
            ui.painter().stroke(edge, Corner::Capsule, 2.0, ink);
        }
        if r.hovered || r.focused && self.preview.target.is_none() {
            self.preview.target = Some(Target {
                id: group.id,
                x: visible.center().x,
                titled: true,
            });
        }
        if r.focused {
            ui.clip = bar.intersect(side.area.expand(3.0));
            ring(ui, pill, &look);
        }
        ui.clip = bar;
        if r.secondary_clicked || r.focused && self.menu_key {
            let x = visible.center().x;
            out.push(Command::Show(Overlay::Group { id: group.id, x }));
        } else if r.clicked && self.clicks() || r.focused && pressed_key(ui.ctx, id) {
            out.push(Command::Collapse(group.id));
        }
    }

    /// Offers to open a closed group again, at the lower edge of the page.
    fn show_notice(&mut self, ctx: &mut Context, out: &mut Vec<Command>) {
        self.notice_area = None;
        let id = Id::new("notice");
        let Some((text, until)) = self.notice.clone().filter(|(_, until)| ctx.time < *until) else {
            self.notice = None;
            ctx.set(id, Spring::new(0.0));
            return;
        };
        let wait = std::time::Duration::from_secs_f64(until - ctx.time);
        ctx.request_repaint_after(wait);
        let look = self.look;
        let shown = self.glide(ctx, id, 1.0, 0.12, false).clamp(0.0, 1.0);
        let screen = ctx.screen;
        let most = (self.width - 16.0 - 100.0).max(60.0);
        let text = fit(ctx, &text, 13.0, most, false);
        let width = ctx.measure(&text, 13.0, Weight::Regular).x.ceil() + 100.0;
        let y = screen.max.y - 15.0 - 42.0 + 4.0 * (1.0 - shown);
        let area = rect((self.width - width) / 2.0, y, width, 42.0).snap(ctx.pixels_per_point);
        self.notice_area = Some(area);
        region(ctx, "notice", screen, |ui| {
            ui.interact(id, area, Sense::Hover);
            // The page is cut out along the corners, so all of it is filled.
            ui.painter().fill(area, 0.0, look.panel);
            let corner = Corner::Circular(PANEL_RADIUS);
            outline(ui, area, corner, 0.12, &look);
            ui.opacity = shown;
            if let Some(node) = ui.access(id, Role::Label, area) {
                node.label(text.clone());
            }
            let text = ui.layout_text(&text, &TextStyle::new(13.0));
            let at = vec2(area.min.x + 14.0, area.center().y - text.size.y / 2.0);
            ui.painter().text(at, &text, look.ink);
            let button = rect(area.max.x - 72.0, area.min.y + 8.0, 64.0, 26.0);
            let id = ui.make_id("undo");
            if self.button(ui, id, button, "Undo") {
                self.notice = None;
                out.extend([Command::UndoClose, Command::FocusPage]);
            }
        });
    }

    /// Scrolls the tabs on one side of the lens with the wheel or the thumb below them.
    fn scroll_side(&mut self, ui: &mut Ui, side: usize, s: &Side) {
        // Away from the lens is to the left on the left side.
        let sign = if side == 0 { 1.0 } else { -1.0 };
        let scroll = self.scroll[side].min(s.overflow);
        self.scroll[side] = scroll;
        if s.overflow == 0.0 {
            return;
        }
        let wheel = ui.scroll_wheel(ui.make_id(("scroll", side)), s.area, true, true);
        let mut to = scroll + sign * (wheel.x + wheel.y);

        // The thumb would show through the address field while that is larger.
        if self.editing.is_none() {
            let track = s.area.width();
            let length = (track * track / (track + s.overflow)).max(14.0);
            let travel = track - length;
            let from_lens = travel * scroll / s.overflow;
            let x = if side == 0 {
                s.area.max.x - from_lens - length
            } else {
                s.area.min.x + from_lens
            };
            let strip = rect(x, 37.0, length, 7.0);
            self.targets.push(strip);
            let r = ui.interact(ui.make_id(("thumb", side)), strip, Sense::Drag);
            if r.held {
                to -= sign * r.delta.x * s.overflow / travel;
            }
            let ink = self.look.ink;
            let ink = ink.alpha(if r.hovered || r.held { 0.6 } else { 0.28 });
            ui.painter()
                .fill(rect(x, 39.0, length, 3.0), Corner::Capsule, ink);
        }
        self.scroll[side] = to.clamp(0.0, s.overflow);
        if self.scroll[side] != scroll {
            ui.ctx.request_repaint();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn background_tab(
        &mut self,
        ui: &mut Ui,
        tab: &TabInfo,
        i: usize,
        id: Id,
        pill: Rect,
        side: &Side,
        out: &mut Vec<Command>,
    ) {
        let look = self.look;
        let bar = ui.clip;
        ui.clip = bar.intersect(side.area);
        let visible = pill.intersect(ui.clip);
        self.targets.push(visible);
        let r = ui.interact(id, pill, Sense::Click);
        if r.pressed {
            self.press(tab.id);
        }
        let title = title(tab);
        if let Some(node) = ui.access(id, Role::Tab, pill) {
            node.label(format!("{title}, {}", display(&tab.url)))
                .selected(false);
            node.value(self.about(tab));
        }
        // A tab with just an icon has no room for this: it closes with the middle button.
        let close =
            (side.tab >= TITLED_TAB).then(|| self.close_button(ui, pill, id, title, r.hovered));
        let hovered = !self.dragging() && (r.hovered || close.as_ref().is_some_and(|c| c.hovered));
        tab_face(ui, pill, tab, side.tab, hovered, &look);
        if let Some(group) = tab.group.and_then(|id| self.group(id)) {
            let width = 0.68 * pill.width();
            let line = rect(pill.center().x - width / 2.0, pill.max.y - 3.0, width, 2.0);
            let line = line.snap(ui.ctx.pixels_per_point);
            let ink = group.paint.color(&look);
            ui.painter().fill(line, Corner::Capsule, ink);
        }
        // Not on the close button. The pointer comes before the keyboard.
        if r.hovered || r.focused && self.preview.target.is_none() {
            self.preview.target = Some(Target {
                id: tab.id,
                x: visible.center().x,
                titled: side.tab >= TITLED_TAB,
            });
        }
        if hovered && let Some(close) = &close {
            self.draw_close(ui, close);
        }
        if r.focused {
            // Outside of the tab, so also of the area for tabs.
            ui.clip = bar.intersect(side.area.expand(3.0));
            ring(ui, pill, &look);
        }
        ui.clip = bar;
        let right_on_close = close.as_ref().is_some_and(|c| c.secondary_clicked);
        if close.is_some_and(|c| c.clicked)
            || self.middle_click.is_some_and(|p| visible.contains(p))
        {
            out.push(Command::Close(i));
        } else if r.secondary_clicked || right_on_close || r.focused && self.menu_key {
            out.push(Command::TabMenu(i, visible.center().x));
        } else if r.clicked && self.clicks() || r.focused && pressed_enter(ui.ctx, id) {
            out.push(Command::Select(i));
        }
    }

    fn close_button(
        &self,
        ui: &mut Ui,
        pill: Rect,
        id: Id,
        title: &str,
        hovered: bool,
    ) -> Response {
        let center = vec2(pill.max.x - 14.0, pill.center().y);
        let area = Rect::from_center_size(center, vec2(20.0, 20.0));
        let id = id.with("close");
        let r = ui.interact(id, area, Sense::Click);
        if (hovered || r.hovered)
            && let Some(node) = ui.access(id, Role::Button, area)
        {
            node.label(format!("Close {title}"));
        }
        r
    }

    fn draw_close(&self, ui: &mut Ui, close: &Response) {
        if close.hovered {
            ui.painter()
                .fill(close.rect, Corner::Capsule, self.look.hover);
        }
        glyph(ui, close.rect.center(), 10.0, CLOSE, self.look.ink);
    }

    /// The selected tab, which is also the address field. `full` is how large that gets.
    #[allow(clippy::too_many_arguments)]
    fn lens(
        &mut self,
        ui: &mut Ui,
        tab: &TabInfo,
        active: usize,
        id: Id,
        field: Rect,
        full: Rect,
        out: &mut Vec<Command>,
    ) {
        let look = self.look;
        self.targets.push(field);
        surface(ui, field, look.lens, 0.14, &look);
        self.load_line(ui, tab, field);

        if self.editing.is_some() {
            ring(ui, field, &look);
            self.field(ui, field, full, tab, out);
            return;
        }
        self.suggestions(ui, field, tab.problem.is_some(), out);
        let r = ui.interact(id, field, Sense::Click);
        if r.pressed {
            self.press(tab.id);
        }
        let title = title(tab);
        if let Some(node) = ui.access(id, Role::Tab, field) {
            node.label(title).selected(true).value(self.about(tab));
        }
        let close = self.close_button(ui, field, id, title, r.hovered);

        // In the space that mirrors the close button.
        marks(
            ui,
            field.min + vec2(10.0, field.height() / 2.0),
            tab,
            look.lens,
            &look,
        );
        if let Some(group) = tab.group.and_then(|id| self.group(id)) {
            let line = rect(field.center().x - 13.0, field.max.y - 4.0, 26.0, 2.0);
            let line = line.snap(ui.ctx.pixels_per_point);
            let ink = group.paint.color(&look);
            ui.painter().fill(line, Corner::Capsule, ink);
        }
        let host = display(&tab.url);
        let secure = is_secure(tab);
        let site = tab.problem.is_none() && permission::site(&tab.url).is_some();
        let new_private = self.private && is_new_tab(&tab.url);
        let text = match &*host {
            _ if new_private => "Private",
            "" => title,
            host => host,
        };
        let icon = match () {
            _ if secure || new_private => SHIELD,
            _ if site => INFO,
            _ => "",
        };
        let shield = if icon.is_empty() { 0.0 } else { 20.0 };
        let insecure = site && !secure && !permission::is_local(&tab.url);
        let more = [
            (insecure, "Not secure"),
            (self.private && !new_private, "Private"),
        ];
        let more: String = more
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| format!("  {name}"))
            .collect();
        let more = ui.layout_text(&more, &TextStyle::new(12.0));
        let text = fit(
            ui.ctx,
            text,
            13.0,
            field.width() - 48.0 - shield - more.size.x,
            url_has_host(&tab.url),
        );
        let text = ui.layout_text(&text, &TextStyle::new(13.0).weight(Weight::Medium));
        let center = field.center();
        let x = center.x - (text.size.x + shield + more.size.x) / 2.0;
        self.shield = Rect::NOTHING;
        let mut about = false;
        if site {
            let area = rect(x - 5.0, field.min.y + 3.0, 24.0, field.height() - 6.0);
            self.shield = area;
            let id = id.with("site");
            let r = ui.interact(id, area, Sense::Click);
            if let Some(node) = ui.access(id, Role::Button, area) {
                node.label("Site information");
            }
            if r.hovered || self.overlay == Some(Overlay::Site) {
                ui.painter().fill(area, Corner::Capsule, look.hover);
            }
            about = r.clicked;
        }
        glyph(ui, vec2(x + 7.0, center.y), 14.0, icon, look.ink);
        ui.painter().text(
            vec2(x + shield + text.size.x, center.y - more.size.y / 2.0),
            &more,
            look.suspended,
        );
        ui.painter().text(
            vec2(x + shield, center.y - text.size.y / 2.0),
            &text,
            look.ink,
        );
        if !self.dragging() && (r.hovered || close.hovered) {
            self.draw_close(ui, &close);
        }
        if r.focused {
            ring(ui, field, &look);
        }
        if close.clicked || self.middle_click.is_some_and(|p| field.contains(p)) {
            out.push(Command::CloseActive);
        } else if r.secondary_clicked || close.secondary_clicked || r.focused && self.menu_key {
            out.push(Command::TabMenu(active, field.center().x));
        } else if about {
            out.push(Command::SiteInfo);
        } else if r.clicked && self.clicks() || r.focused && pressed_enter(ui.ctx, id) {
            out.push(Command::EditAddress);
        }
    }

    fn load_line(&mut self, ui: &mut Ui, tab: &TabInfo, lens: Rect) {
        let id = Id::new(("load", tab.id));
        let loading = tab.progress.is_some();
        let started = ui
            .ctx
            .try_get::<Spring>(id.with("fade"))
            .is_some_and(|s| s.value > 0.0);
        let fade = self.glide(
            ui.ctx,
            id.with("fade"),
            loading as u8 as f32,
            0.12,
            loading || !started,
        );
        if fade == 0.0 {
            return;
        }
        // A new load starts from the left again.
        let to = tab.progress.unwrap_or(1.0);
        if loading && !started {
            ui.ctx.set(id, Spring::new(0.0));
        }
        let done = self.glide(ui.ctx, id, to, 0.4, false);
        let pixel = 1.0 / ui.ctx.pixels_per_point;
        let width = (lens.width() - 30.0) * done.clamp(0.0, 1.0);
        let line = rect(lens.min.x + 15.0, lens.max.y - 2.0 * pixel, width, pixel);
        ui.painter()
            .fill(line, Corner::Capsule, self.look.ink.alpha(0.6 * fade));
    }

    /// The address field while editing, moving from the lens to `full`.
    fn field(
        &mut self,
        ui: &mut Ui,
        field: Rect,
        full: Rect,
        tab: &TabInfo,
        out: &mut Vec<Command>,
    ) {
        let look = self.look;
        self.suggestions(ui, full, tab.problem.is_some(), out);
        let Some(mut text) = self.editing.take() else {
            return;
        };
        let center = vec2(field.min.x + 19.0, field.center().y);
        if let Some((_, url)) = &self.completion {
            self.site_icon(ui, center, url);
        } else {
            let icon = if is_secure(tab) || self.private {
                SHIELD
            } else {
                SEARCH
            };
            glyph(ui, center, 14.0, icon, look.title);
        }
        let clip = Rect {
            min: field.min + vec2(32.0, 7.0),
            max: field.max - vec2(11.0, 7.0),
        };
        let area = Rect {
            min: full.min + vec2(20.0, 0.0),
            max: full.max + vec2(2.0, 0.0),
        };
        if let Some((name, _)) = &self.completion
            && let Some(rest) = name.strip_prefix(&text).filter(|rest| !rest.is_empty())
            && ui.ctx.input.preedit.is_none()
        {
            // Selected, so typing on replaces it. Sites have only characters of one byte.
            let shift = Modifiers {
                shift: true,
                ..Default::default()
            };
            let select = std::iter::repeat_n((Key::Left, shift), rest.len());
            let keys = std::iter::once((Key::End, Modifiers::default())).chain(select);
            ui.ctx.input.keys.splice(0..0, keys);
            text.push_str(rest);
        }
        let Some(r) = self.text_field(ui, "address", area, clip, &mut text, HINT) else {
            self.editing = Some(text);
            return;
        };

        let on_edge =
            ui.ctx.input.pressed && ui.ctx.input.pointer.is_some_and(|p| field.contains(p));
        if on_edge && !r.pressed {
            ui.ctx.set_focus(Some(r.id));
            self.editing = Some(text);
            return;
        }
        if r.changed {
            let input = &ui.ctx.input;
            // Pasted text comes with Ctrl held, and is complete already.
            self.typed =
                !input.text.is_empty() && !input.modifiers.command && text.ends_with(&input.text);
            out.push(Command::Suggest(text.clone()));
            // Shows the answer right away, not when the cursor blinks.
            ui.ctx.request_repaint();
        }
        // The field gives up focus on Enter and Escape, and when something else is clicked.
        if r.focused {
            self.editing = Some(text);
            return;
        }
        if ui.ctx.input.key(Key::Enter) {
            match self.chosen.and_then(|i| self.rows.get(i)) {
                Some(row) => out.extend(open(self.engine, row)),
                None if text.trim().is_empty() => out.push(Command::FocusPage),
                None => out.push(Command::Open(match self.completion.take() {
                    Some((name, url)) if name == text => url,
                    _ => text,
                })),
            }
        } else if ui.ctx.input.key(Key::Escape) {
            out.push(Command::FocusPage);
        }
        ui.ctx.request_repaint();
    }

    /// Draws the icon of the site at this address, or a globe.
    fn site_icon(&self, ui: &mut Ui, center: Vec2, url: &str) {
        match self.icons.iter().find(|(of, ..)| of == url) {
            Some((_, _, image)) => picture(ui, center, *image, 1.0),
            None => glyph(ui, center, 14.0, GLOBE, self.look.title),
        }
    }

    /// A text field without a look of its own. `None` while it takes the keyboard.
    pub fn text_field(
        &mut self,
        ui: &mut Ui,
        id: &str,
        area: Rect,
        clip: Rect,
        text: &mut String,
        hint: &str,
    ) -> Option<Response> {
        if std::mem::take(&mut self.select_all) {
            // From the end to the start, so the start of the text stays in view.
            let shift = Modifiers {
                shift: true,
                ..Default::default()
            };
            let keys = [(Key::End, Modifiers::default()), (Key::Home, shift)];
            ui.ctx.input.keys.splice(0..0, keys);
        }
        // The widget brings its own glass, which must not show on the surface below: it only blurs,
        // and what is near its edge is cut off.
        let material = std::mem::replace(&mut ui.ctx.theme.regular, Material::blur(0.0));
        let sizes = (ui.ctx.theme.control_height, ui.ctx.theme.body_size);
        (ui.ctx.theme.control_height, ui.ctx.theme.body_size) = (area.height(), 13.0);
        ui.ctx.theme.adaptive = false;
        let outer = ui.clip;
        ui.clip = outer.intersect(clip);
        let edit = TextEdit::new(text).hint(hint).width(area.width());
        let r = ui.in_rect(id, area, |ui| ui.add(edit));
        ui.clip = outer;
        ui.ctx.theme.regular = material;
        (ui.ctx.theme.control_height, ui.ctx.theme.body_size) = sizes;
        if std::mem::take(&mut self.take_focus) {
            ui.ctx.set_focus(Some(r.id));
            self.select_all = true;
            ui.ctx.request_repaint();
            return None;
        }
        Some(r)
    }

    /// The list below `field`. While not editing it only fades out.
    fn suggestions(&mut self, ui: &mut Ui, field: Rect, problem: bool, out: &mut Vec<Command>) {
        let look = self.look;
        let open_now = self.editing.is_some() && !self.rows.is_empty();
        let seconds = if open_now { 0.135 } else { 0.095 };
        let shown = self.glide(
            ui.ctx,
            Id::new("panel"),
            open_now as u8 as f32,
            seconds,
            false,
        );
        self.panel = None;
        self.on_picture = false;
        let glass = Id::new("panel glass");
        if shown < 0.02 {
            ui.ctx.set(glass, Spring::new(0.0));
            return;
        }
        if open_now {
            self.choose(ui.ctx, out);
        }
        let from = if open_now { 4.0 } else { 2.0 };
        let height = ROW * self.rows.len() as f32 + 2.0 * PANEL_PADDING;
        let panel = rect(
            field.min.x,
            BAR - from * (1.0 - shown),
            field.width(),
            height,
        )
        .snap(ui.ctx.pixels_per_point);
        self.panel = Some(panel);

        let mut clicked = None;
        let screen = ui.ctx.screen;
        region(ui.ctx, "suggestions", screen, |ui| {
            ui.clip = rect(0.0, BAR, self.width, height);
            self.fill_panel(ui, glass, panel, true, problem);
            outline(ui, panel, Corner::Circular(PANEL_RADIUS), 0.12, &look);
            ui.opacity = shown.clamp(0.0, 1.0);
            let search = format!("Search {}", self.engine.name);
            for (i, row) in self.rows.iter().enumerate() {
                let y = panel.min.y + PANEL_PADDING + ROW * i as f32;
                let area = rect(
                    panel.min.x + PANEL_PADDING,
                    y,
                    panel.width() - 2.0 * PANEL_PADDING,
                    ROW,
                );
                let (label, detail) = match row {
                    Row::Page(page) => {
                        let url = page.url.strip_prefix("https://").unwrap_or(&page.url);
                        (page.title.clone(), url)
                    }
                    Row::Search(text) => (text.clone(), &*search),
                    Row::Clear if self.confirm => ("Clear all history?".into(), "Click again"),
                    Row::Clear => ("Clear history".into(), ""),
                };
                let chosen = self.chosen == Some(i);
                let id = ui.make_id(i);
                let sense = if open_now { Sense::Press } else { Sense::Hover };
                let r = ui.interact(id, area, sense);
                if let Some(node) = ui.access(id, Role::ListItem, area) {
                    node.label(format!("{label}, {detail}")).selected(chosen);
                }
                if chosen || r.hovered {
                    let color = if chosen {
                        look.accent.alpha(0.2)
                    } else {
                        look.hover
                    };
                    ui.painter().fill(area, 8.0, color);
                }
                let y = area.center().y;
                let center = vec2(area.min.x + 18.0, y);
                match row {
                    Row::Page(page) => self.site_icon(ui, center, &page.url),
                    Row::Search(_) => glyph(ui, center, 14.0, SEARCH, look.title),
                    Row::Clear => glyph(ui, center, 14.0, TRASH, look.title),
                }
                let width = area.width() - 54.0;
                let label = fit(ui.ctx, &label, 13.0, width * 0.6, false);
                let label = ui.layout_text(&label, &TextStyle::new(13.0));
                let detail = fit(ui.ctx, detail, 12.0, width - label.size.x, false);
                let detail = ui.layout_text(&detail, &TextStyle::new(12.0));
                let x = area.min.x + 34.0;
                let mut painter = ui.painter();
                painter.text(vec2(x, y - label.size.y / 2.0), &label, look.ink);
                let x = x + label.size.x + 10.0;
                painter.text(vec2(x, y - detail.size.y / 2.0), &detail, look.quiet());
                if r.clicked {
                    clicked = Some(i);
                }
            }
        });
        match clicked {
            Some(i) if self.rows[i] == Row::Clear => {
                self.clear(out);
                // The click took the keyboard from the field.
                self.take_focus = true;
            }
            Some(i) => {
                out.extend(open(self.engine, &self.rows[i]));
                self.editing = None;
            }
            None => {}
        }
    }

    /// Handles the keys that choose a suggestion.
    fn choose(&mut self, ctx: &mut Context, out: &mut Vec<Command>) {
        // Taken from the field, where they would move the cursor. Place 0 is what was typed.
        let mut place = self.chosen.map_or(0, |i| i + 1);
        let places = self.rows.len() + 1;
        ctx.input.keys.retain(|(key, _)| {
            match key {
                Key::Down => place = (place + 1) % places,
                Key::Up => place = (place + places - 1) % places,
                _ => return true,
            }
            false
        });
        self.chosen = place.checked_sub(1);
        if self.chosen.is_some_and(|i| self.rows[i] == Row::Clear) && ctx.input.take_key(Key::Enter)
        {
            self.clear(out);
        }
    }

    /// The first time only asks.
    fn clear(&mut self, out: &mut Vec<Command>) {
        if self.confirm {
            out.push(Command::Clear(Kind::History, 0));
        }
        self.confirm = !self.confirm;
    }

    fn caption_buttons(&self, ui: &mut Ui) {
        let caption = self.caption;
        let icons = [
            "\u{e921}",
            if caption.maximized {
                "\u{e923}"
            } else {
                "\u{e922}"
            },
            "\u{e8bb}",
        ];
        for (i, icon) in icons.into_iter().enumerate() {
            let x = self.width - CAPTION + CAPTION_BUTTON * i as f32;
            let area = rect(x, 0.0, CAPTION_BUTTON, BAR);
            let mut ink = if caption.active {
                self.look.ink
            } else {
                self.look.disabled
            };
            if caption.hovered == Some(i) {
                let pressed = caption.pressed == Some(i);
                let mut fill = self.look.hover;
                ink = self.look.ink;
                if i == 2 {
                    // The red of Windows itself.
                    (fill, ink) = (Color::hex(0xC42B1C), Color::WHITE);
                }
                ui.painter()
                    .fill(area, 0.0, fill.fade(if pressed { 0.7 } else { 1.0 }));
            }
            glyph(ui, area.center(), 10.0, icon, ink);
        }
    }
}

pub fn title(tab: &TabInfo) -> &str {
    if tab.title.is_empty() || is_new_tab(&tab.url) {
        "New tab"
    } else {
        &tab.title
    }
}

/// Draws a background tab. `width` is without the changes of animations.
fn tab_face(ui: &mut Ui, pill: Rect, tab: &TabInfo, width: f32, hovered: bool, look: &Look) {
    surface(ui, pill, look.tab, 0.08, look);
    if hovered {
        ui.painter().fill(pill, Corner::Capsule, look.hover);
    }
    let titled = width >= TITLED_TAB;
    let (inset, gap) = if width >= ROOMY_TAB {
        (10.0, 6.0)
    } else {
        (6.0, 4.0)
    };
    let clip = ui.clip;
    // Room for the close button comes from the title, so nothing else moves.
    let end = match titled {
        true if hovered => 26.0,
        true => inset,
        false => 0.0,
    };
    ui.clip = clip.intersect(Rect {
        min: pill.min,
        max: pill.max - vec2(end, 0.0),
    });
    let asleep = tab.suspended && !hovered;
    let ink = if asleep { look.suspended } else { look.title };
    let y = pill.center().y;
    let x = if titled {
        pill.min.x + inset + 8.0
    } else {
        pill.center().x
    };
    let icon = vec2(x, y);
    tab_icon(ui, icon, tab, asleep, ink);
    marks(ui, icon, tab, look.tab, look);
    if titled {
        let start = inset + 16.0 + gap;
        let text = fit(
            ui.ctx,
            title(tab),
            12.0,
            pill.width() - start - inset,
            false,
        );
        let text = ui.layout_text(&text, &TextStyle::new(12.0));
        let at = vec2(pill.min.x + start, y - text.size.y / 2.0);
        ui.painter().text(at, &text, ink);
    }
    ui.clip = clip;
}

/// Draws the header of a group. `tint` is how strong its color is, from 0 to 1, and `open` how far the
/// arrow points down, or `None` to leave it out.
fn header_face(
    ui: &mut Ui,
    pill: Rect,
    group: &Group,
    count: usize,
    tint: f32,
    open: Option<f32>,
    look: &Look,
) {
    let color = group.paint.color(look);
    ui.painter().fill(pill, Corner::Capsule, look.base);
    if !look.outlined() {
        let tint = color.alpha(0.16 + 0.16 * tint);
        ui.painter().fill(pill, Corner::Capsule, tint);
    }
    let rim = if look.outlined() { 1.0 } else { 0.32 };
    let edge = pill.shrink(0.5);
    ui.painter()
        .stroke(edge, Corner::Capsule, 1.0, color.alpha(rim));

    let y = pill.center().y;
    let mut end = pill.max.x - 8.0;
    if let Some(open) = open {
        // Turns from right to down.
        let (center, turn) = (vec2(end - 6.0, y), open * std::f32::consts::FRAC_PI_2);
        let (sin, cos) = turn.sin_cos();
        let at = |x: f32, y: f32| center + vec2(x * cos - y * sin, x * sin + y * cos);
        for from in [-3.5, 3.5] {
            ui.painter()
                .line(at(-1.75, from), at(1.75, 0.0), 1.3, look.title);
        }
        end -= 16.0;
    }
    let count = ui.layout_text(&count.to_string(), &TextStyle::new(11.0));
    let at = vec2(end - count.size.x, y - count.size.y / 2.0);
    ui.painter().text(at, &count, look.suspended);
    let start = pill.min.x + 10.0;
    // Rounding must not cut a name that fits.
    let room = at.x - 4.0 - start + 1.0;
    let name = if room < 12.0 {
        String::new()
    } else {
        fit(ui.ctx, &group.name, 12.0, room, false)
    };
    let name = ui.layout_text(&name, &TextStyle::new(12.0).weight(Weight::Medium));
    let at = vec2(start, y - name.size.y / 2.0);
    ui.painter().text(at, &name, look.title);
}

/// What is special about a tab, in words.
pub fn states(tab: &TabInfo) -> String {
    [
        (tab.pinned, "Pinned"),
        (tab.muted, "Muted"),
        (tab.suspended, "Suspended"),
    ]
    .iter()
    .filter_map(|(on, name)| on.then_some(*name))
    .collect::<Vec<_>>()
    .join(", ")
}

/// Shows below the icon at `center` that a tab is pinned or muted. `back` is the color behind it.
fn marks(ui: &mut Ui, center: Vec2, tab: &TabInfo, back: Color, look: &Look) {
    if tab.muted {
        let at = center + vec2(7.0, 4.0);
        let area = Rect::from_center_size(at, vec2(13.0, 13.0));
        ui.painter().fill(area, Corner::Capsule, back);
        glyph(ui, at, 11.0, MUTED, look.title);
    }
    if tab.pinned {
        let line = rect(center.x - 4.5, center.y + 10.0, 9.0, 2.0);
        ui.painter()
            .fill(line, Corner::Capsule, look.ink.alpha(0.6));
    }
}

/// Draws the icon of the site, or a globe.
pub fn tab_icon(ui: &mut Ui, center: Vec2, tab: &TabInfo, asleep: bool, ink: Color) {
    let alpha = if asleep { 0.55 } else { 1.0 };
    match tab.icon {
        Some(images) => picture(ui, center, images[asleep as usize], alpha),
        None => glyph(ui, center, 14.0, GLOBE, ink.fade(alpha)),
    }
}

/// Draws an icon that is a picture.
pub fn picture(ui: &mut Ui, center: Vec2, image: ImageId, alpha: f32) {
    let area = Rect::from_center_size(center, vec2(16.0, 16.0)).snap(ui.ctx.pixels_per_point);
    let all = rect(0.0, 0.0, 1.0, 1.0);
    ui.painter()
        .image(area, 2.0, image, all, Color::white(alpha));
}

pub fn has_focus(ui: &mut Ui, id: Id) -> bool {
    // Only senses: nothing is drawn or clickable here.
    ui.ctx
        .interact(id, Rect::NOTHING, Rect::NOTHING, 0, Sense::Hover)
        .focused
}

/// The neighbor an arrow key moves to from `ids[i]`.
fn arrow(ctx: &mut Context, ids: &[Id], i: usize) -> Option<Id> {
    if ctx.input.take_key(Key::Right) {
        ids.get(i + 1).copied()
    } else if ctx.input.take_key(Key::Left) {
        i.checked_sub(1).map(|i| ids[i])
    } else {
        None
    }
}

/// Enter on something that F6 or an arrow key moved to. After Tab the widget reports a click itself.
pub fn pressed_enter(ctx: &mut Context, id: Id) -> bool {
    !ctx.shows_focus(id) && ctx.input.take_key(Key::Enter)
}

/// The same for Enter or Space.
fn pressed_key(ctx: &mut Context, id: Id) -> bool {
    pressed_enter(ctx, id) || !ctx.shows_focus(id) && ctx.input.take_key(Key::Space)
}

/// Fills a pill, with an edge lit from above.
fn surface(ui: &mut Ui, area: Rect, color: Color, rim: f32, look: &Look) {
    ui.painter().fill(area, Corner::Capsule, color);
    outline(ui, area, Corner::Capsule, rim, look);
}

pub fn outline(ui: &mut Ui, area: Rect, corner: Corner, rim: f32, look: &Look) {
    let pixel = 1.0 / ui.ctx.pixels_per_point;
    let rim = if look.outlined() { 1.0 } else { rim };
    let edge = area.shrink(pixel / 2.0);
    if look.outlined() || !look.dark {
        ui.painter()
            .stroke(edge, corner, pixel, look.rim.alpha(rim));
        return;
    }
    // Brighter in the upper half.
    let clip = ui.clip;
    for (part, strength) in [(0.0, 1.0), (0.5, 0.4)] {
        let y = area.min.y + part * area.height();
        ui.clip = clip.intersect(rect(area.min.x, y, area.width(), area.height() / 2.0));
        ui.painter()
            .stroke(edge, corner, pixel, look.rim.alpha(rim * strength));
    }
    ui.clip = clip;
}

/// Shows what has the keyboard, outside of `area`.
fn ring(ui: &mut Ui, area: Rect, look: &Look) {
    ui.painter()
        .stroke(area.expand(1.0), Corner::Capsule, 2.0, look.accent);
}

/// Draws a character of the icon font, set as the monospace font at start.
pub fn glyph(ui: &mut Ui, center: Vec2, size: f32, icon: &str, color: Color) {
    let icon = ui.layout_text(icon, &TextStyle::new(size).mono());
    let area = Rect::from_center_size(center, vec2(0.0, 0.0));
    ui.painter().text_centered(area, &icon, color, 1.0);
}

fn open(engine: &SearchEngine, row: &Row) -> Option<Command> {
    Some(Command::Open(match row {
        Row::Page(page) => page.url.clone(),
        Row::Search(text) => address::search(text, engine).into(),
        Row::Clear => return None,
    }))
}

pub fn url_has_host(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| u.has_host())
}

pub fn is_secure(tab: &TabInfo) -> bool {
    tab.url.starts_with("https://") && !tab.url.starts_with(HOME) && tab.problem.is_none()
}

/// The address at rest: just the site, as in Safari. The shield tells https from the rest. Empty for
/// the browser's own pages.
pub fn display(url: &str) -> String {
    match Url::parse(url) {
        Ok(_) if url == "about:blank" || url.starts_with(HOME) => String::new(),
        Ok(u) => {
            let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
            match u.host_str() {
                // The host is a long code.
                Some(_) if u.scheme() == "chrome-extension" => "Extension".into(),
                Some(host) => format!("{}{port}", host.strip_prefix("www.").unwrap_or(host)),
                None => url.into(),
            }
        }
        Err(_) => url.into(),
    }
}

/// Shortens `text` to `width` points. `keep_end` is for hosts, where the end says whose site it is.
pub fn fit(ctx: &mut Context, text: &str, size: f32, width: f32, keep_end: bool) -> String {
    let mut chars: Vec<char> = text.chars().filter(|c| !c.is_control()).take(300).collect();
    let mut short: String = chars.iter().collect();
    loop {
        let w = ctx.measure(&short, size, Weight::Medium).x;
        if w <= width || chars.is_empty() {
            return short;
        }
        // Drop about as much as is too long, at least one character.
        let extra = ((1.0 - width.max(0.0) / w) * chars.len() as f32 * 0.7) as usize;
        let drop = extra.clamp(1, chars.len());
        if keep_end {
            chars.drain(..drop);
            short = format!("\u{2026}{}", chars.iter().collect::<String>());
        } else {
            chars.truncate(chars.len() - drop);
            short = format!("{}\u{2026}", chars.iter().collect::<String>());
        }
    }
}

#[cfg(test)]
mod tests {
    use rust_glass::input::Event;

    use super::*;

    /// Runs the toolbar without a window or GPU.
    struct Rig {
        ctx: Context,
        toolbar: Toolbar,
        tabs: Vec<TabInfo>,
        active: usize,
        time: f64,
    }

    impl Rig {
        fn new(tabs: usize, active: usize) -> Self {
            let tab = |id| TabInfo {
                id,
                url: "https://www.example.com/a".into(),
                title: "Example".into(),
                ..Default::default()
            };
            let mut toolbar = Toolbar::new(Look::new(true, Color::BLUE));
            toolbar.had_focus = true;
            let mut rig = Rig {
                ctx: Context::new(),
                toolbar,
                tabs: (0..tabs as u64).map(tab).collect(),
                active,
                time: 0.0,
            };
            rig.frame(&[]);
            rig
        }

        fn frame(&mut self, events: &[Event]) -> Vec<Command> {
            self.time += 0.016;
            self.ctx
                .begin_frame(vec2(1440.0, 600.0), 1.0, self.time, events);
            let out = self.toolbar.show(&mut self.ctx, &self.tabs, self.active);
            self.ctx.end_frame();
            out
        }

        fn key(&mut self, key: Key) -> Vec<Command> {
            self.frame(&[Event::Key(key)])
        }

        fn click(&mut self, x: f32, y: f32) -> Vec<Command> {
            let events = [
                vec![Event::PointerMoved(vec2(x, y))],
                vec![Event::PointerDown],
                vec![Event::PointerUp],
                vec![],
                vec![],
            ];
            events.iter().flat_map(|e| self.frame(e)).collect()
        }

        /// Clicks the address and does what the browser does then.
        fn edit(&mut self, pages: Vec<Visited>) {
            assert_eq!(self.click(720.0, 22.0), [Command::EditAddress]);
            self.toolbar.edit("https://www.example.com/a");
            self.toolbar.suggest("", pages);
            // Until the field has grown and the panel is open.
            for _ in 0..30 {
                self.frame(&[]);
            }
        }
    }

    fn page(n: u32) -> Visited {
        Visited {
            url: format!("https://{n}.example/"),
            title: "A page".into(),
        }
    }

    fn open(n: u32) -> Vec<Command> {
        vec![Command::Open(page(n).url)]
    }

    #[test]
    fn layout_of_the_design() {
        let one = strip(1440.0, 1, 0, &[], 0.0);
        assert_eq!((one.lens.min.x, one.lens.max.x), (504.0, 936.0));
        // Nearest neighbors against the lens, as wide as allowed.
        let three = strip(1440.0, 3, 1, &[], 0.0);
        assert_eq!(three.left(Spot::Tab(0), [0.0; 2]), Some(338.0));
        assert_eq!(three.left(Spot::Tab(2), [0.0; 2]), Some(942.0));

        // The examples of the design: widths, and which sides scroll.
        let sides = |tabs, active| {
            strip(1024.0, tabs, active, &[], 0.0)
                .sides
                .map(|s| s.map(|s| (s.tab.round(), s.overflow > 0.0)))
        };
        assert_eq!(sides(12, 5), [Some((46.0, false)), Some((30.0, true))]);
        assert_eq!(sides(24, 11), [Some((30.0, true)), Some((30.0, true))]);

        // All widths take a while, so they share the work.
        std::thread::scope(|scope| {
            for part in 0..8 {
                scope.spawn(move || (480 + part..2000).step_by(8).for_each(fits));
            }
        });
    }

    /// Checks the places of all tabs in a window of this width.
    fn fits(width: usize) {
        for tabs in 1..30 {
            for (active, grown) in (0..tabs).flat_map(|i| [(i, 0.0), (i, 1.0)]) {
                let width = width as f32;
                let strip = strip(width, tabs, active, &[], grown);
                let growth = growth(strip.lens, strip.room) * grown;
                let field = strip.lens.expand2(vec2(growth, 0.0));
                let (left, end) = if width < 600.0 {
                    (148.0, 178.0)
                } else if width < 760.0 {
                    (116.0, 210.0)
                } else {
                    (116.0, 242.0)
                };
                assert!((strip.lens.center().x - width / 2.0).abs() < 0.01);
                assert!(strip.lens.width() <= strip.room && strip.room <= width - 2.0 * end);
                // Scrolled to either end, tabs do not overlap and the last one is in view.
                let overflow = strip
                    .sides
                    .each_ref()
                    .map(|s| s.as_ref().map_or(0.0, |s| s.overflow));
                for scroll in [[0.0; 2], overflow] {
                    let mut last = f32::MIN;
                    for i in (0..tabs).filter(|i| *i != active) {
                        let Some(x) = strip.left(Spot::Tab(i), scroll) else {
                            continue;
                        };
                        if i == active + 1 {
                            // The lens covers the scrolled end of the left side.
                            last = f32::MIN;
                        }
                        let w = strip.find(Spot::Tab(i)).unwrap().1.tab;
                        assert!((30.0..=160.0).contains(&w));
                        assert!(x > last + 1.9, "{width} {tabs} {active}: tab {i} overlaps");
                        last = x + w;
                    }
                }
                // The nearest ones are not below the address field.
                if let Some((_, right)) = (active > 0)
                    .then(|| strip.edges(Spot::Tab(active - 1), [0.0; 2]))
                    .flatten()
                {
                    assert!(right < field.min.x - LENS_GAP + 0.01);
                }
                if let Some(x) = strip.left(Spot::Tab(active + 1), [0.0; 2]) {
                    assert!(x > field.max.x + LENS_GAP - 0.01);
                }
                if let Some(x) = (active > 0)
                    .then(|| strip.left(Spot::Tab(0), overflow))
                    .flatten()
                {
                    assert!(x > left - 0.01);
                }
                if let Some(s) = &strip.sides[1] {
                    let x = strip.left(Spot::Tab(tabs - 1), overflow).unwrap();
                    assert!(x + s.tab < width - end + 0.01);
                }
            }
        }
    }

    #[test]
    fn tabs_hold_still_while_a_press_ends_typing() {
        let mut rig = Rig::new(3, 1);
        rig.edit(vec![]);
        // Where the first tab only is while the field is large: 32 further left than at rest.
        rig.frame(&[Event::PointerMoved(vec2(310.0, 22.0))]);
        let mut out = rig.frame(&[Event::PointerDown]);
        for _ in 0..30 {
            out.extend(rig.frame(&[]));
        }
        out.extend(rig.frame(&[Event::PointerUp]));
        assert!(rig.toolbar.editing.is_none());
        assert!(out.contains(&Command::Select(0)), "{out:?}");
    }

    #[test]
    fn typing_replaces_the_address_and_enter_opens_it() {
        let mut rig = Rig::new(1, 0);
        rig.edit(vec![]);
        assert_eq!(
            rig.toolbar.editing.as_deref(),
            Some("https://www.example.com/a")
        );
        assert_eq!(
            rig.frame(&[Event::Text("rust".into())]),
            [Command::Suggest("rust".into())]
        );
        assert_eq!(rig.key(Key::Enter), [Command::Open("rust".into())]);
        assert!(rig.toolbar.editing.is_none());
    }

    #[test]
    fn typing_completes_a_site() {
        let youtube = || Some(("youtube.com".into(), "https://www.youtube.com".into()));
        let mut rig = Rig::new(1, 0);
        let start = |rig: &mut Rig| {
            rig.edit(vec![]);
            rig.frame(&[Event::Text("you".into())]);
            rig.toolbar.complete(youtube());
            assert_eq!(rig.frame(&[]), [], "completing is not typing");
            assert_eq!(rig.toolbar.editing.as_deref(), Some("youtube.com"));
        };
        let open = |url: &str| [Command::Open(url.into())];
        start(&mut rig);
        assert_eq!(rig.key(Key::Enter), open("https://www.youtube.com"));

        start(&mut rig);
        let typed = rig.frame(&[Event::Text("r".into())]);
        assert_eq!(typed, [Command::Suggest("your".into())], "typing goes on");
        rig.toolbar.complete(None);
        assert_eq!(rig.key(Key::Enter), open("your"));

        start(&mut rig);
        assert_eq!(rig.key(Key::Backspace), [Command::Suggest("you".into())]);
        rig.toolbar.complete(youtube());
        rig.frame(&[]);
        assert_eq!(
            rig.key(Key::Enter),
            open("you"),
            "deleting keeps what was typed"
        );

        start(&mut rig);
        rig.key(Key::Right);
        rig.frame(&[Event::Text("/a".into())]);
        rig.toolbar.complete(None);
        assert_eq!(rig.key(Key::Enter), open("youtube.com/a"), "accepted");
    }

    #[test]
    fn suggestions_open_with_the_arrow_keys_or_a_click() {
        let mut rig = Rig::new(2, 0);
        let pages = vec![page(1), page(2)];
        rig.edit(pages.clone());
        rig.key(Key::Down);
        rig.key(Key::Down);
        assert_eq!(rig.key(Key::Enter), open(2));

        rig.edit(pages.clone());
        rig.frame(&[Event::Text("a b".into())]);
        rig.toolbar.suggest("a b", pages.clone());
        rig.key(Key::Up);
        let search = Command::Open("https://duckduckgo.com/?q=a+b".into());
        assert_eq!(rig.key(Key::Enter), [search], "the last row searches");

        rig.edit(pages.clone());
        rig.frame(&[Event::Text("a".into())]);
        rig.toolbar.suggest("a", pages.clone());
        rig.key(Key::Down);
        rig.key(Key::Up);
        assert_eq!(
            rig.key(Key::Enter),
            [Command::Open("a".into())],
            "what was typed"
        );

        rig.edit(pages);
        assert_eq!(rig.click(720.0, 44.0 + 4.0 + 32.0 * 1.5), open(2));
        assert!(rig.toolbar.editing.is_none());
        for _ in 0..30 {
            rig.frame(&[]);
        }
        assert!(rig.toolbar.panel.is_none());
    }

    #[test]
    fn clearing_history_asks_first() {
        let mut rig = Rig::new(1, 0);
        rig.edit(vec![page(1)]);
        let clear = 44.0 + 4.0 + 32.0 * 1.5;
        assert_eq!(rig.click(720.0, clear), []);
        assert_eq!(rig.click(720.0, clear), [Command::Clear(Kind::History, 0)]);
        rig.toolbar.suggest("", vec![page(1)]);
        rig.key(Key::Up);
        assert_eq!(rig.key(Key::Enter), []);
        assert_eq!(rig.key(Key::Enter), [Command::Clear(Kind::History, 0)]);
        assert!(rig.toolbar.editing.is_some(), "still editing");
    }

    #[test]
    fn escape_and_losing_focus_stop_editing() {
        let mut rig = Rig::new(1, 0);
        rig.edit(vec![]);
        assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
        assert!(rig.toolbar.editing.is_none());
        rig.edit(vec![]);
        assert_eq!(rig.frame(&[Event::Focus(false)]), []);
        assert!(rig.toolbar.editing.is_none());
        assert_eq!(rig.frame(&[Event::Focus(true)]), [Command::FocusPage]);
        assert_eq!(rig.key(Key::Escape), [Command::Stop, Command::FocusPage]);
    }

    #[test]
    fn tabs_select_and_close() {
        let mut rig = Rig::new(3, 1);
        assert_eq!(rig.click(400.0, 22.0), [Command::Select(0)]);
        assert_eq!(rig.click(1000.0, 22.0), [Command::Select(2)]);
        assert_eq!(rig.click(1102.0 - 14.0, 22.0), [Command::Close(2)]);
        assert_eq!(rig.click(936.0 - 14.0, 22.0), [Command::CloseActive]);
        assert_eq!(rig.click(26.0, 22.0), [], "back is disabled");
        assert_eq!(rig.click(90.0, 22.0), [Command::Reload]);
        rig.tabs[1].progress = Some(0.5);
        assert_eq!(rig.click(90.0, 22.0), [Command::Stop]);
        assert_eq!(rig.click(1440.0 - 221.0, 22.0), [Command::NewTab]);
        assert_eq!(rig.click(1440.0 - 189.0, 22.0), [Command::Extensions]);
        for (x, command) in [(400.0, Command::Close(0)), (720.0, Command::CloseActive)] {
            rig.toolbar.middle_click = Some(vec2(x, 22.0));
            assert_eq!(rig.frame(&[]), [command]);
            assert_eq!(rig.frame(&[]), [], "only once");
        }
    }

    #[test]
    fn hovering_shows_a_preview() {
        let mut rig = Rig::new(3, 1);
        rig.toolbar.caption.active = true;
        let over = |x| [Event::PointerMoved(vec2(x, 22.0))];
        let wait = |rig: &mut Rig, frames| {
            for _ in 0..frames {
                rig.frame(&[]);
            }
            rig.toolbar.panel
        };
        rig.frame(&over(1000.0));
        assert!(wait(&mut rig, 10).is_none(), "too early");
        let panel = wait(&mut rig, 30).unwrap();
        assert_eq!((panel.center().x, panel.min.y), (1022.0, 44.0));
        assert_eq!(panel.height(), 134.0 + 8.0 + 34.0 + 5.0 + 10.0);
        rig.frame(&over(1300.0));
        assert!(wait(&mut rig, 30).is_none());
        rig.frame(&over(1088.0));
        assert!(wait(&mut rig, 40).is_none(), "on the close button");

        // Escape only closes the preview, and it stays closed on this tab.
        rig.frame(&over(1000.0));
        assert!(wait(&mut rig, 40).is_some());
        assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
        assert!(wait(&mut rig, 40).is_none());
        rig.frame(&over(400.0));
        assert!(wait(&mut rig, 40).is_some());
        rig.frame(&[Event::PointerDown]);
        assert!(rig.toolbar.panel.is_none(), "at once");
        assert_eq!(rig.frame(&[Event::PointerUp]), [Command::Select(0)]);
        assert!(wait(&mut rig, 40).is_none());
    }

    /// Presses at the first place, moves to each of the others, and releases unless told to hold.
    fn drag(rig: &mut Rig, places: &[(f32, f32)], release: bool) -> Vec<Command> {
        let at = |(x, y): (f32, f32)| [Event::PointerMoved(vec2(x, y))];
        let mut out = rig.frame(&at(places[0]));
        out.extend(rig.frame(&[]));
        out.extend(rig.frame(&[Event::PointerDown]));
        for place in &places[1..] {
            out.extend(rig.frame(&at(*place)));
        }
        if release {
            out.extend(rig.frame(&[Event::PointerUp]));
            out.extend(rig.frame(&[]));
        }
        out
    }

    #[test]
    fn dragging_moves_a_tab() {
        let moved = |from, to| {
            vec![
                Command::TakeKeyboard,
                Command::FocusPage,
                Command::Move(from, to, None),
            ]
        };
        // Tabs at 338 and 942, 160 wide, around the lens from 504 to 936.
        let mut rig = Rig::new(3, 1);
        let y = 22.0;
        let mut go = |from, to| drag(&mut rig, &[(from, y), (to, y)], true);
        assert_eq!(go(1000.0, 1003.0), [Command::Select(2)], "still a click");
        assert_eq!(go(720.0, 723.0), [Command::EditAddress]);
        assert_eq!(go(1000.0, 600.0), moved(2, 1), "left half of the lens");
        assert_eq!(go(1000.0, 800.0), moved(2, 2), "right half of the lens");
        assert_eq!(go(1000.0, 430.0), moved(2, 1));
        assert_eq!(go(1000.0, 400.0), moved(2, 0));
        assert_eq!(go(720.0, 1100.0), moved(1, 3), "the selected tab");
        assert_eq!(go(1088.0, 600.0), [], "from the close button");

        let nothing = [Command::TakeKeyboard, Command::FocusPage];
        let out = drag(&mut rig, &[(1000.0, y), (600.0, y), (600.0, 80.0)], true);
        assert_eq!(out, nothing, "dropped on the page");
        let held = [(1000.0, y), (990.0, y), (1000.0, y)];
        drag(&mut rig, &held, false);
        assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
        assert_eq!(rig.frame(&[Event::PointerUp]), [], "over the same tab");
        drag(&mut rig, &held, false);
        assert_eq!(rig.frame(&[Event::Focus(false)]), []);
        rig.frame(&[Event::Focus(true)]);

        // Pinned tabs stay in front.
        rig.tabs[0].pinned = true;
        let mut go = |from, to| drag(&mut rig, &[(from, y), (to, y)], true);
        assert_eq!(go(1000.0, 200.0), moved(2, 1));
        assert_eq!(go(400.0, 1100.0), moved(0, 1));
    }

    #[test]
    fn dragging_scrolls_at_the_edges() {
        let mut rig = Rig::new(24, 0);
        let max = strip(1440.0, 24, 0, &[], 0.0).sides[1]
            .as_ref()
            .unwrap()
            .overflow;
        drag(&mut rig, &[(960.0, 22.0), (1193.0, 22.0)], false);
        for _ in 0..30 {
            rig.frame(&[]);
        }
        // Half a second at 240 points per second.
        assert!((rig.toolbar.scroll[1] - 120.0).abs() < 10.0);
        for _ in 0..200 {
            rig.frame(&[]);
        }
        assert_eq!(rig.toolbar.scroll[1], max);
        rig.key(Key::Escape);
        assert_eq!(rig.toolbar.scroll[1], 0.0, "back to where it was");
        rig.frame(&[Event::PointerUp]);

        drag(&mut rig, &[(960.0, 22.0), (1193.0, 22.0)], false);
        for _ in 0..200 {
            rig.frame(&[]);
        }
        let out = rig.frame(&[Event::PointerUp]);
        assert_eq!(out, [Command::FocusPage, Command::Move(1, 24, None)]);
        let tab = rig.tabs.remove(1);
        rig.tabs.push(tab);
        rig.toolbar.moved(1);
        rig.frame(&[]);
        assert_eq!(rig.toolbar.scroll[1], max, "the moved tab is in view");
    }

    #[test]
    fn tabs_out_of_view_scroll_in() {
        let mut rig = Rig::new(24, 0);
        let max = strip(1440.0, 24, 0, &[], 0.0).sides[1]
            .as_ref()
            .unwrap()
            .overflow;
        rig.frame(&[Event::PointerMoved(vec2(1000.0, 22.0))]);
        for _ in 0..20 {
            rig.frame(&[Event::Scroll(vec2(0.0, -56.0))]);
        }
        assert_eq!(rig.toolbar.scroll, [0.0, max]);
        assert_eq!(rig.click(1183.0, 22.0), [Command::Select(23)]);
        rig.tabs.remove(5);
        rig.frame(&[]);
        assert_eq!(
            rig.toolbar.scroll,
            [0.0, max - 32.0],
            "stays when a tab closes"
        );

        // Drags the thumb back to the start.
        rig.frame(&[Event::PointerMoved(vec2(1188.0, 41.0))]);
        rig.frame(&[]);
        rig.frame(&[Event::PointerDown]);
        rig.frame(&[Event::PointerMoved(vec2(900.0, 41.0))]);
        rig.frame(&[Event::PointerUp]);
        assert_eq!(rig.toolbar.scroll, [0.0; 2]);

        rig.active = 20;
        rig.frame(&[Event::PointerMoved(vec2(300.0, 22.0))]);
        for _ in 0..2 {
            rig.frame(&[Event::Scroll(vec2(0.0, 10.0))]);
        }
        assert!(rig.toolbar.scroll[0] > 0.0);
        rig.active = 5;
        rig.frame(&[]);
        assert_eq!(rig.toolbar.scroll, [0.0; 2], "back to the neighbors");
    }

    #[test]
    fn keyboard_goes_through_the_parts() {
        let mut rig = Rig::new(3, 1);
        rig.tabs[1].can_go_back = true;
        assert_eq!(rig.toolbar.next_part(), None);
        rig.frame(&[]);
        rig.key(Key::Left);
        rig.key(Key::Left);
        assert_eq!(rig.key(Key::Enter), [Command::Back]);
        assert_eq!(rig.toolbar.next_part(), None);
        rig.frame(&[]);
        rig.key(Key::Right);
        assert_eq!(rig.key(Key::Enter), [Command::Select(2)]);
        assert_eq!(rig.toolbar.next_part(), Some(Command::EditAddress));
        rig.toolbar.edit("");
        assert_eq!(rig.toolbar.next_part(), Some(Command::FocusPage));
    }

    #[test]
    fn menu_runs_commands() {
        let mut rig = Rig::new(3, 1);
        let button = 1440.0 - 157.0;
        let row = |i: usize| 44.0 + 5.0 + 33.0 * (i as f32 + 0.5);
        assert_eq!(rig.click(button, 22.0), [Command::Menu]);
        rig.toolbar.open(Overlay::Menu);
        assert_eq!(
            rig.click(button, 22.0),
            [Command::Menu],
            "closes on release"
        );
        assert_eq!(rig.click(1200.0, row(4)), [], "nothing to reopen");
        assert_eq!(rig.click(1200.0, row(0)), [Command::NewTab]);
        assert!(rig.toolbar.overlay.is_none());

        // The keys skip what is disabled.
        rig.toolbar.open(Overlay::Menu);
        for _ in 0..5 {
            rig.key(Key::Down);
        }
        assert_eq!(rig.key(Key::Enter), [Command::OpenTabs]);
        rig.toolbar.can_reopen = true;
        rig.toolbar.open(Overlay::Menu);
        for _ in 0..17 {
            rig.key(Key::Up);
        }
        let reopen = [Command::FocusPage, Command::Reopen];
        assert_eq!(rig.key(Key::Enter), reopen);

        rig.toolbar.open(Overlay::Menu);
        assert_eq!(rig.click(1200.0, row(11)), [], "no article");
        rig.toolbar.reader = Some(false);
        let read = [Command::FocusPage, Command::Reader];
        assert_eq!(rig.click(1200.0, row(11)), read);

        rig.toolbar.open(Overlay::Menu);
        assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
        rig.toolbar.open(Overlay::Menu);
        assert_eq!(rig.click(200.0, 300.0), [Command::FocusPage], "outside");
        assert!(rig.toolbar.overlay.is_none());
        rig.toolbar.open(Overlay::Menu);
        rig.frame(&[Event::Focus(false)]);
        assert!(rig.toolbar.overlay.is_none());
    }

    #[test]
    fn bookmark_sheet_saves_while_typing() {
        let mut rig = Rig::new(1, 0);
        rig.toolbar.bookmark = ("https://www.example.com/a".into(), "Example".into());
        rig.toolbar.open(Overlay::Bookmark { new: true });
        rig.frame(&[]);
        rig.frame(&[]);
        let out = rig.frame(&[Event::Text("Better".into())]);
        assert_eq!(out, [Command::RenameBookmark("Better".into())]);
        assert_eq!(rig.key(Key::Enter), [Command::FocusPage]);
        assert!(rig.toolbar.overlay.is_none());

        // A slow frame gets the last letters and Enter together.
        rig.toolbar.open(Overlay::Bookmark { new: true });
        rig.frame(&[]);
        rig.frame(&[]);
        let out = rig.frame(&[Event::Text("Last".into()), Event::Key(Key::Enter)]);
        let rename = Command::RenameBookmark("Last".into());
        assert_eq!(out, [rename, Command::FocusPage]);

        // Remove is on the left and Done on the right.
        let right = 1440.0 - 142.0;
        for (x, first) in [
            (right - 200.0, Some(Command::RemoveBookmark)),
            (right - 40.0, None),
        ] {
            rig.toolbar.open(Overlay::Bookmark { new: false });
            let out = rig.click(x, 44.0 + 5.0 + 33.0 * 2.5);
            let expected: Vec<_> = first.into_iter().chain([Command::FocusPage]).collect();
            assert_eq!(out, expected);
            assert!(rig.toolbar.overlay.is_none());
        }

        // Only sites can be saved.
        rig.tabs[0].url = HOME.into();
        rig.toolbar.open(Overlay::Menu);
        assert_eq!(rig.click(1200.0, 44.0 + 5.0 + 33.0 * 6.5), []);
        assert_eq!(
            (display(HOME).as_str(), title(&rig.tabs[0])),
            ("", "New tab")
        );
    }

    #[test]
    fn menu_of_the_page() {
        let mut rig = Rig::new(1, 0);
        let row = |id, enabled, rows| PageRow {
            id,
            enabled,
            rows,
            label: "Row".into(),
            ..Default::default()
        };
        let rows = vec![
            row(1, true, vec![]),
            row(2, false, vec![]),
            row(3, true, vec![row(4, true, vec![])]),
        ];
        rig.toolbar.page_rows = rows;
        rig.toolbar.open(Overlay::Page { x: 300.0, y: 200.0 });
        let y = |i: usize| 200.0 + 5.0 + 33.0 * (i as f32 + 0.5);
        assert_eq!(rig.click(400.0, y(1)), [], "it is disabled");
        assert_eq!(rig.click(400.0, y(2)), [], "it opens more rows");
        assert_eq!(
            rig.click(400.0, y(0)),
            [Command::FocusPage, Command::PageItem(4)]
        );
        assert!(rig.toolbar.overlay.is_none());

        // It stays in the window.
        rig.toolbar.page_rows = vec![row(1, true, vec![])];
        let corner = Overlay::Page {
            x: 1435.0,
            y: 595.0,
        };
        rig.toolbar.open(corner);
        rig.frame(&[]);
        let panel = rig.toolbar.panel.unwrap();
        assert!(panel.max.x <= 1440.0 && panel.max.y <= 600.0);

        assert_eq!(crate::menu::plain("Save && &print"), "Save & print");
    }

    #[test]
    fn right_click_opens_the_menu_of_a_tab() {
        let mut rig = Rig::new(3, 1);
        let right_click = |rig: &mut Rig, x| {
            rig.frame(&[Event::PointerMoved(vec2(x, 22.0))]);
            rig.frame(&[]);
            rig.frame(&[Event::SecondaryDown])
        };
        assert_eq!(right_click(&mut rig, 720.0), [Command::TabMenu(1, 720.0)]);
        let lens_close = right_click(&mut rig, 936.0 - 14.0);
        assert_eq!(lens_close, [Command::TabMenu(1, 720.0)]);
        assert_eq!(right_click(&mut rig, 1000.0), [Command::TabMenu(2, 1022.0)]);

        let row = |i: usize| 44.0 + 5.0 + 33.0 * (i as f32 + 0.5);
        let menu = Overlay::Tab { id: 2, x: 1022.0 };
        rig.toolbar.open(menu);
        assert_eq!(rig.click(1022.0, row(0)), [], "just the title");
        let pin = [Command::FocusPage, Command::Pin(2)];
        assert_eq!(rig.click(1022.0, row(1)), pin);
        rig.toolbar.open(menu);
        rig.key(Key::Down);
        rig.key(Key::Up);
        let close = [Command::FocusPage, Command::Close(2)];
        assert_eq!(rig.key(Key::Enter), close, "the title is skipped");

        // Another menu opens with one click, and a closed tab takes its menu along.
        rig.toolbar.open(menu);
        let opens = [Command::FocusPage, Command::Menu];
        assert_eq!(rig.click(1440.0 - 157.0, 22.0), opens);
        rig.toolbar.open(menu);
        rig.tabs.pop();
        rig.frame(&[]);
        assert!(rig.toolbar.overlay.is_none());

        // Stays inside of the window.
        for x in [0.0, 1440.0] {
            rig.toolbar.open(Overlay::Tab { id: 0, x });
            rig.frame(&[]);
            let panel = rig.toolbar.panel.unwrap();
            assert!(panel.min.x >= 8.0 && panel.max.x <= 1432.0);
        }
    }

    #[test]
    fn list_of_tabs_reaches_all() {
        let mut rig = Rig::new(40, 30);
        rig.toolbar.open(Overlay::Tabs);
        rig.frame(&[]);
        assert!(
            rig.toolbar.overlay_scroll > 0.0,
            "starts at the selected tab"
        );
        for _ in 0..9 {
            rig.key(Key::Down);
        }
        assert_eq!(rig.key(Key::Enter), [Command::Select(39)]);
        rig.toolbar.open(Overlay::Tabs);
        rig.frame(&[Event::PointerMoved(vec2(1200.0, 100.0))]);
        for _ in 0..40 {
            rig.frame(&[Event::Scroll(vec2(0.0, 56.0))]);
        }
        assert_eq!(rig.click(1200.0, 60.0), [Command::Select(0)]);
    }

    #[test]
    fn find_keeps_the_keyboard() {
        let mut rig = Rig::new(1, 0);
        rig.toolbar.open(Overlay::Find);
        rig.frame(&[]);
        rig.frame(&[]);
        let typed = rig.frame(&[Event::Text("ab".into())]);
        assert_eq!(typed, [Command::FindText("ab".into())]);
        assert_eq!(rig.key(Key::Enter), [Command::FindNext(true)]);
        let typed = rig.frame(&[Event::Text("c".into())]);
        assert_eq!(typed, [Command::FindText("abc".into())]);
        let right = 1440.0 - 142.0 - 5.0;
        assert_eq!(rig.click(right - 70.0, 65.0), [Command::FindNext(false)]);
        rig.toolbar.open(Overlay::Find);
        rig.frame(&[]);
        rig.frame(&[]);
        let typed = rig.frame(&[Event::Text("x".into())]);
        assert_eq!(
            typed,
            [Command::FindText("x".into())],
            "replaces the old text"
        );
        assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
        assert!(rig.toolbar.overlay.is_none());
    }

    #[test]
    fn address_at_rest() {
        assert_eq!(display("https://www.example.com/a?b"), "example.com");
        assert_eq!(display("chrome-extension://abcdef/popup.html"), "Extension");
        assert_eq!(display("http://localhost:3000/a"), "localhost:3000");
        assert_eq!(display("about:blank"), "");
        let mut ctx = Context::new();
        ctx.begin_frame(vec2(800.0, 600.0), 1.0, 0.0, &[]);
        let host = format!("{}.evil.com", "bank.com".repeat(20));
        let short = fit(&mut ctx, &host, 13.0, 200.0, true);
        assert!(
            short.starts_with('\u{2026}') && short.ends_with("evil.com"),
            "{short}"
        );
        assert!(ctx.measure(&short, 13.0, Weight::Medium).x <= 200.0);
    }

    #[test]
    fn questions_ignore_clicks_that_were_meant_for_the_page() {
        let mut rig = Rig::new(1, 0);
        let ask = |rig: &mut Rig, number| {
            rig.toolbar.question = Some(Question {
                number,
                site: "https://a.example".into(),
                icon: "",
                wish: "wants to use your camera".into(),
                answers: ["Block", "Allow once"],
            });
            rig.toolbar.overlay = Some(Overlay::Question);
            rig.frame(&[]);
        };
        let (block, allow) = ((640.0, 132.0), (800.0, 132.0));
        ask(&mut rig, 0);
        assert_eq!(rig.click(allow.0, allow.1), [], "too soon");
        rig.time += 0.5;
        let answer = |access| [Command::Answer(access), Command::FocusPage];
        assert_eq!(rig.click(allow.0, allow.1), answer(Access::Allow));
        assert!(rig.toolbar.overlay.is_none());
        ask(&mut rig, 1);
        assert_eq!(rig.click(block.0, block.1), [], "the next one is new");
        rig.time += 0.5;
        assert_eq!(rig.click(block.0, block.1), answer(Access::Block));

        ask(&mut rig, 2);
        assert_eq!(rig.key(Key::Escape), answer(Access::Ask));
        ask(&mut rig, 3);
        rig.time += 0.5;
        assert_eq!(rig.toolbar.next_part(), None);
        rig.frame(&[]);
        assert_eq!(rig.key(Key::Enter), answer(Access::Block), "with F6");
    }

    #[test]
    fn the_shield_shows_what_the_site_may_do() {
        let mut rig = Rig::new(1, 0);
        let shield = rig.toolbar.shield.center();
        assert_eq!(rig.click(shield.x, shield.y), [Command::SiteInfo]);
        rig.toolbar.open(Overlay::Site);
        let row = |i: usize| 44.0 + 5.0 + 33.0 * (i as f32 + 0.5);
        assert_eq!(rig.click(720.0, row(0)), [], "only says something");
        let camera = |access| {
            let new = Exception {
                permission: Permission::Camera,
                site: "https://www.example.com".into(),
                access,
            };
            [Command::Permit(new)]
        };
        assert_eq!(rig.click(720.0, row(2)), camera(Access::Allow));
        let [Command::Permit(new)] = camera(Access::Allow) else {
            unreachable!()
        };
        rig.toolbar.kept.push(new);
        assert_eq!(rig.click(720.0, row(2)), camera(Access::Block));
        assert_eq!(rig.click(720.0, row(8)), [], "asks first");
        let forget = [Command::FocusPage, Command::ForgetSite];
        assert_eq!(rig.click(720.0, row(8)), forget);
        rig.toolbar.open(Overlay::Site);

        rig.toolbar.ads = Some(true);
        assert_eq!(rig.click(720.0, row(2)), [Command::BlockAds(false)]);
        rig.toolbar.ads = Some(false);
        assert_eq!(rig.click(720.0, row(2)), [Command::BlockAds(true)]);

        rig.tabs[0].url = "http://www.example.com/".into();
        assert!(!is_secure(&rig.tabs[0]));
        let rows = rig.toolbar.site_rows(&rig.tabs[0]);
        assert_eq!(rows[1].label, "The connection is not secure");
    }

    #[test]
    fn enter_chooses_a_row_after_the_keyboard_opened_the_list() {
        for (moves, command, overlay) in [
            (2, Command::Extensions, Overlay::Extensions),
            (3, Command::Menu, Overlay::Menu),
        ] {
            let mut rig = Rig::new(1, 0);
            while rig.toolbar.part != Some(Part::Navigation) {
                rig.toolbar.next_part();
                rig.frame(&[]);
            }
            for _ in 0..moves {
                rig.key(Key::Right);
            }
            assert_eq!(rig.key(Key::Enter), std::slice::from_ref(&command));
            rig.toolbar.open(overlay);
            rig.key(Key::Down);
            let out = rig.key(Key::Enter);
            assert!(!out.is_empty() && !out.contains(&command), "{out:?}");
        }
    }

    #[test]
    fn extensions_open_from_the_bar() {
        let mut rig = Rig::new(1, 0);
        let row = |i: usize| 44.0 + 5.0 + 33.0 * (i as f32 + 0.5);
        let popup = "chrome-extension://a/popup.html";
        rig.toolbar.extensions = [Some(popup.to_string()), None]
            .map(|popup| Shown {
                name: "One".into(),
                icon: None,
                popup,
            })
            .into();
        rig.toolbar.open(Overlay::Extensions);
        assert_eq!(rig.click(1200.0, row(1)), [], "has no window");
        assert_eq!(rig.click(1200.0, row(0)), [Command::Popup(popup.into())]);

        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        rig.tabs[0].url = format!("https://chromewebstore.google.com/detail/{id}");
        rig.toolbar.open(Overlay::Extensions);
        let get = Command::Extension(Change::Get);
        assert!(rig.click(1200.0, row(0)).contains(&get));
        rig.toolbar.private = true;
        assert_eq!(rig.toolbar.extension_rows(&rig.tabs[0]).len(), 1);
    }

    #[test]
    fn problems_offer_a_way_on() {
        let mut rig = Rig::new(1, 0);
        rig.tabs[0].problem = Some(Problem::Offline);
        rig.frame(&[]);
        assert!(!is_secure(&rig.tabs[0]), "no shield without a page");
        assert_eq!(rig.key(Key::Enter), [Command::Reload]);
        rig.tabs[0].problem = Some(Problem::Certificate("Why."));
        rig.frame(&[]);
        assert_eq!(rig.key(Key::Enter), [Command::Open(HOME.into())]);
        rig.tabs[0].can_go_back = true;
        assert_eq!(rig.key(Key::Enter), [Command::Back]);
        rig.toolbar.edit("https://www.example.com/a");
        rig.frame(&[]);
        assert!(!rig.key(Key::Enter).contains(&Command::Back), "typing");
    }

    /// Seven tabs, with the second to fourth in group 100 and the sixth in group 101.
    fn grouped(active: usize) -> Rig {
        let mut rig = Rig::new(7, active);
        for (i, id) in [(1, 100), (2, 100), (3, 100), (5, 101)] {
            rig.tabs[i].group = Some(id);
        }
        rig.toolbar.groups = [(100, "Work"), (101, "Trip")]
            .map(|(id, name)| Group {
                id,
                name: name.into(),
                paint: Paint::Blue,
                collapsed: false,
            })
            .into();
        rig.frame(&[]);
        rig
    }

    impl Rig {
        fn strip(&mut self) -> (Strip, Vec<Header>) {
            let headers = self.toolbar.headers(&mut self.ctx, &self.tabs);
            let strip = strip(1440.0, self.tabs.len(), self.active, &headers, 0.0);
            (strip, headers)
        }

        /// The middle of a tab or header.
        fn at(&mut self, spot: Spot) -> f32 {
            let (left, right) = self.strip().0.edges(spot, self.toolbar.scroll).unwrap();
            (left + right) / 2.0
        }

        fn drag(&mut self, from: Spot, to: f32) -> Vec<Command> {
            let from = self.at(from);
            let mut out = drag(self, &[(from, 22.0), (to, 22.0)], true);
            out.retain(|c| !matches!(c, Command::TakeKeyboard | Command::FocusPage));
            out
        }
    }

    const WORK: Spot = Spot::Header(0);
    const TRIP: Spot = Spot::Header(1);

    #[test]
    fn groups_have_one_header_each() {
        for active in 0..7 {
            for collapsed in [false, true] {
                let mut rig = grouped(active);
                rig.toolbar.groups[0].collapsed = collapsed;
                let (strip, headers) = rig.strip();
                let count = |spot| strip.order.iter().filter(|s| **s == spot).count();
                assert_eq!((count(WORK), count(TRIP)), (1, 1));
                assert_eq!(count(Spot::Tab(active)), 1, "always in view");
                let hidden = (1..4).filter(|i| collapsed && *i != active).count();
                assert_eq!(strip.order.len(), 9 - hidden);
                assert_eq!(strip.lens.center().x, 720.0);
                // Before its first member, and left of the lens if that is selected.
                let (_, right) = strip.edges(WORK, [0.0; 2]).unwrap();
                assert_eq!(right < 720.0, active >= 1);
                if active == 1 {
                    assert_eq!(right, strip.lens.min.x - LENS_GAP);
                }
                assert!(headers.iter().all(|h| h.width.0 <= HEADER_WIDTH));
                let mut end = 0.0;
                for spot in &strip.order {
                    let (left, right) = strip.edges(*spot, [0.0; 2]).unwrap();
                    assert!(left > end + 1.9, "{active} {spot:?}");
                    end = right;
                }
            }
        }
    }

    #[test]
    fn names_of_groups_give_way_before_tabs_scroll() {
        let header = Header {
            id: 1,
            members: 1..20,
            collapsed: false,
            width: (118.0, 58.0),
        };
        let sides = |count| {
            let [_, right] = strip(1440.0, count, 0, std::slice::from_ref(&header), 0.0).sides;
            let s = right.unwrap();
            let last = s.places.last().unwrap();
            assert!(last.1 + last.2 <= s.area.width() + s.overflow + 0.01);
            (s.places[0].2, s.tab, s.overflow)
        };
        // 256 points are free.
        assert_eq!(sides(3), (118.0, 65.0, 0.0));
        let (width, tab, overflow) = sides(6);
        assert_eq!((tab, overflow), (30.0, 0.0));
        assert!(width < 118.0 && width > 58.0);
        let (width, _, overflow) = sides(12);
        assert!(width == 58.0 && overflow > 0.0);
        // Alone it stays as it is.
        let closed = Header {
            collapsed: true,
            ..header
        };
        let [_, right] = strip(1440.0, 20, 0, &[closed], 0.0).sides;
        assert_eq!(right.unwrap().places, [(Spot::Header(0), 0.0, 118.0)]);
    }

    #[test]
    fn headers_open_and_close() {
        let mut rig = grouped(0);
        let x = rig.at(WORK);
        assert_eq!(rig.click(x, 22.0), [Command::Collapse(100)]);
        // Also with the keyboard, where the arrows skip hidden tabs.
        rig.toolbar.groups[0].collapsed = true;
        assert_eq!(rig.toolbar.next_part(), None);
        assert_eq!(rig.toolbar.next_part(), None);
        rig.frame(&[]);
        rig.key(Key::Right);
        assert_eq!(rig.key(Key::Enter), [Command::Collapse(100)]);
        assert_eq!(rig.key(Key::Space), [Command::Collapse(100)]);
        rig.toolbar.menu_key = true;
        let menu = rig.frame(&[]);
        let [Command::Show(Overlay::Group { id: 100, .. })] = menu[..] else {
            panic!("{menu:?}");
        };
        rig.key(Key::Right);
        assert_eq!(rig.key(Key::Enter), [Command::Select(4)]);
        rig.toolbar.menu_key = true;
        assert!(matches!(rig.frame(&[])[..], [Command::TabMenu(4, _)]));
    }

    #[test]
    fn tabs_are_dropped_into_groups_and_out() {
        let mut rig = grouped(4);
        let (work, trip) = (Some(100), Some(101));
        let header = rig.at(WORK);
        let moved = |from, to, group| [Command::Move(from, to, group)];
        assert_eq!(rig.drag(Spot::Tab(6), header), moved(6, 4, work), "append");
        let x = rig.at(Spot::Tab(2));
        assert_eq!(rig.drag(Spot::Tab(6), x - 5.0), moved(6, 2, work));
        assert_eq!(rig.drag(Spot::Tab(6), x + 5.0), moved(6, 3, work));
        assert_eq!(rig.drag(Spot::Tab(5), x + 5.0), moved(5, 3, work));
        assert_eq!(rig.drag(Spot::Tab(4), x + 5.0), moved(4, 3, work), "lens");
        let x = rig.at(Spot::Tab(0));
        assert_eq!(rig.drag(Spot::Tab(2), x + 5.0), moved(2, 1, None), "out");
        assert_eq!(rig.drag(Spot::Tab(2), 750.0), moved(2, 5, None));
        // The left edge of the header is still outside.
        let (strip, _) = rig.strip();
        let (left, _) = strip.edges(WORK, [0.0; 2]).unwrap();
        assert_eq!(rig.drag(Spot::Tab(6), left - 1.0), moved(6, 1, None));
        // Behind the last tab, where nothing is.
        rig.tabs.pop();
        rig.active = 5;
        rig.frame(&[]);
        assert_eq!(rig.drag(Spot::Tab(0), 930.0), moved(0, 6, trip));
        assert_eq!(rig.drag(Spot::Tab(0), 1100.0), moved(0, 6, None));
        rig.active = 4;
        rig.frame(&[]);

        // Onto a closed group.
        rig.toolbar.groups[1].collapsed = true;
        rig.frame(&[]);
        let x = rig.at(TRIP);
        assert_eq!(rig.drag(Spot::Tab(0), x), moved(0, 6, trip));
        rig.tabs[0].pinned = true;
        assert_eq!(rig.drag(Spot::Tab(0), x), moved(0, 1, None), "pinned");

        // The way out is only there for members.
        let from = rig.at(Spot::Tab(2));
        let places = [(from, 22.0), (720.0, 70.0)];
        let out = drag(&mut rig, &places, false);
        assert_eq!(out, [Command::TakeKeyboard]);
        assert_eq!(rig.toolbar.panel, Some(rig.toolbar.way_out()));
        let out = rig.frame(&[Event::PointerUp]);
        assert_eq!(out, [Command::FocusPage, Command::Move(2, 4, None)]);
        rig.frame(&[]);
        assert_eq!(rig.toolbar.panel, None);
        let from = rig.at(Spot::Tab(4));
        let nothing = [Command::TakeKeyboard, Command::FocusPage];
        let places = [(from, 22.0), (720.0, 70.0)];
        assert_eq!(drag(&mut rig, &places, true), nothing);
    }

    #[test]
    fn groups_are_dragged_as_a_whole() {
        for collapsed in [false, true] {
            // With the selected tab in the group, next to it, and in the other one.
            for active in [2, 4, 5] {
                let mut rig = grouped(active);
                rig.toolbar.groups[0].collapsed = collapsed;
                rig.frame(&[]);
                let moved = |to| [Command::MoveGroup(100, to)];
                let x = rig.at(Spot::Tab(6));
                assert_eq!(rig.drag(WORK, x + 5.0), moved(7));
                assert_eq!(rig.drag(WORK, x - 5.0), moved(6));
                // The other group is never split.
                let (first, last) = (rig.at(TRIP), rig.at(Spot::Tab(5)));
                assert_eq!(rig.drag(WORK, first), moved(5));
                assert_eq!(rig.drag(WORK, last + 20.0), moved(6));
                let x = rig.at(Spot::Tab(0));
                assert_eq!(rig.drag(WORK, x - 5.0), moved(0));

                // Dropped on itself it stays, and Escape ends it. Neither one is a click.
                let itself = rig.at(WORK);
                let places = [(itself, 22.0), (itself + 9.0, 22.0)];
                drag(&mut rig, &places, false);
                assert!(rig.toolbar.dragging());
                assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
                assert_eq!(rig.frame(&[Event::PointerUp]), []);
                let out = rig.drag(WORK, itself + 9.0);
                assert!(matches!(out[..], [Command::MoveGroup(100, 1..=4)]));
            }
        }
        let mut rig = grouped(4);
        rig.tabs[0].pinned = true;
        let x = rig.at(Spot::Tab(0));
        assert_eq!(rig.drag(TRIP, x - 9.0), [Command::MoveGroup(101, 1)]);
    }

    #[test]
    fn menus_change_groups() {
        let row = |i: usize| 44.0 + 5.0 + 33.0 * (i as f32 + 0.5);
        let mut rig = grouped(0);
        let run = |rig: &mut Rig, overlay, i| {
            rig.toolbar.open(overlay);
            let mut out = rig.click(700.0, row(i));
            out.retain(|c| *c != Command::FocusPage);
            out
        };
        let x = 700.0;
        let sheet = |id| [Command::Show(Overlay::Sheet { id, x })];
        let tab = |id| Overlay::Tab { id, x };
        assert_eq!(run(&mut rig, tab(6), 4), sheet(6), "a new group");
        let list = Overlay::Groups { id: 6, x };
        assert_eq!(run(&mut rig, tab(6), 5), [Command::Show(list)]);
        assert_eq!(run(&mut rig, list, 1), [Command::Join(6, 101)]);
        assert_eq!(run(&mut rig, tab(6), 6), [Command::Close(6)]);
        assert_eq!(run(&mut rig, tab(2), 6), sheet(100), "edit");
        assert_eq!(run(&mut rig, tab(2), 7), [Command::Collapse(100)]);
        assert_eq!(run(&mut rig, tab(2), 8), [Command::Leave(2)]);
        rig.tabs[0].pinned = true;
        assert_eq!(run(&mut rig, tab(0), 4), [], "has to be unpinned");
        let group = Overlay::Group { id: 100, x };
        assert_eq!(run(&mut rig, group, 0), [Command::Collapse(100)]);
        assert_eq!(run(&mut rig, group, 1), sheet(100));
        assert_eq!(run(&mut rig, group, 2), [Command::Ungroup(100)]);
        assert_eq!(run(&mut rig, group, 3), [Command::CloseGroup(100)]);
        rig.toolbar.open(Overlay::Group { id: 999, x });
        rig.frame(&[]);
        assert!(rig.toolbar.overlay.is_none(), "it is gone");
    }

    #[test]
    fn the_sheet_needs_a_name() {
        let mut rig = grouped(0);
        let open = |rig: &mut Rig, id| {
            rig.toolbar.open(Overlay::Sheet { id, x: 700.0 });
            rig.frame(&[]);
            rig.frame(&[]);
        };
        let make = |name: &str, paint| {
            let make = Command::MakeGroup(6, name.into(), paint);
            [Command::FocusPage, make]
        };
        open(&mut rig, 6);
        assert_eq!(rig.key(Key::Enter), []);
        rig.frame(&[]);
        rig.frame(&[Event::Text("  ".into())]);
        assert_eq!(rig.key(Key::Enter), [], "only spaces");
        assert!(rig.toolbar.overlay.is_some());
        rig.frame(&[]);
        rig.frame(&[]);
        rig.frame(&[Event::Text(" News ".into())]);
        assert_eq!(rig.key(Key::Enter), make("News", Paint::Amber));
        assert!(rig.toolbar.overlay.is_none());

        // The last color, and then the button.
        open(&mut rig, 6);
        rig.frame(&[Event::Text("a".into())]);
        let left = 700.0 - 126.0 + 13.0;
        assert_eq!(rig.click(left + 226.0 - 13.0, 135.0), []);
        let create = (left + 200.0, 44.0 + 13.0 + 125.0);
        assert_eq!(rig.click(create.0, create.1), make("a", Paint::Slate));

        open(&mut rig, 6);
        rig.frame(&[Event::Text("a".into())]);
        assert_eq!(rig.key(Key::Escape), [Command::FocusPage]);
        open(&mut rig, 6);
        assert_eq!(rig.toolbar.sheet.0, "", "nothing is left");
        let cancel = rig.click(left + 40.0, create.1);
        assert_eq!(cancel, [Command::FocusPage]);

        open(&mut rig, 100);
        assert_eq!(rig.toolbar.sheet, ("Work".into(), Paint::Blue));
        rig.frame(&[Event::Text("Home".into())]);
        let change = Command::ChangeGroup(100, "Home".into(), Paint::Blue);
        assert_eq!(rig.key(Key::Enter), [Command::FocusPage, change]);
        open(&mut rig, 100);
        let ungroup = [Command::FocusPage, Command::Ungroup(100)];
        assert_eq!(rig.click(700.0, 44.0 + 13.0 + 119.0), ungroup);
    }

    #[test]
    fn closing_a_group_can_be_undone_for_a_while() {
        let mut rig = Rig::new(2, 0);
        rig.toolbar.notice = Some(("Closed".into(), rig.time + 6.0));
        for _ in 0..20 {
            rig.frame(&[]);
        }
        let area = rig.toolbar.notice_area.unwrap();
        assert_eq!(area.max.y, 585.0);
        assert!((area.center().x - 720.0).abs() <= 0.5);
        let undo = [Command::UndoClose, Command::FocusPage];
        assert_eq!(rig.click(area.max.x - 40.0, area.center().y), undo);
        assert_eq!(rig.toolbar.notice_area, None);
        rig.toolbar.notice = Some(("Closed".into(), rig.time + 6.0));
        rig.time += 6.0;
        rig.frame(&[]);
        assert_eq!(rig.toolbar.notice_area, None, "too late");
    }

    #[test]
    fn groups_settle_without_moving_the_selected_tab() {
        let mut rig = grouped(4);
        for _ in 0..5 {
            rig.frame(&[]);
        }
        let id = Id::new(("tab", 0u64));
        let place = |rig: &Rig| rig.toolbar.shown.iter().find(|(i, _)| *i == id).unwrap().1;
        let before = place(&rig);
        rig.toolbar.groups[0].collapsed = true;
        rig.toolbar.regrouped();
        rig.frame(&[]);
        let (strip, _) = rig.strip();
        let end = strip.left(Spot::Tab(0), [0.0; 2]).unwrap();
        let far = (before - end).abs() >= FAR;
        assert!(far || (place(&rig) - before).abs() < (end - before).abs() / 2.0);
        for _ in 0..30 {
            rig.frame(&[]);
        }
        assert!((place(&rig) - end).abs() < 0.5);
        // Without motion it is there at once.
        rig.toolbar.look.reduce_motion = true;
        rig.toolbar.groups[0].collapsed = false;
        rig.toolbar.regrouped();
        rig.frame(&[]);
        assert!((place(&rig) - before).abs() < 0.01);
    }
}
