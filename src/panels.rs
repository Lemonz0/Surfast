//! What the browser says about a page: the site information, a question for a permission, and why the
//! page did not load.

use rust_glass::{accessibility::Role, prelude::*};

use crate::{
    extensions::Change,
    menu::{Item, Overlay},
    permission::{self, Access, Exception, Permission},
    store,
    toolbar::{
        BAR, CLOSE, Command, EXTENSIONS, PLUS, Part, SHIELD, TabInfo, Toolbar, display, fit, glyph,
        is_secure, outline, pressed_enter,
    },
};

pub const INFO: &str = "\u{e946}";
const WARNING: &str = "\u{e7ba}";
const TRASH: &str = "\u{e74d}";
/// So many blocked pop-ups are listed.
const BLOCKED: usize = 3;
/// A click this soon after the question appeared was meant for the page, in seconds.
const TOO_SOON: f64 = 0.5;

/// Why a tab shows no page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    Offline,
    NotFound,
    TimedOut,
    Unreachable,
    /// What is wrong with it.
    Certificate(&'static str),
    Crashed,
}

impl Problem {
    fn title(self) -> &'static str {
        match self {
            Self::Offline => "You are offline",
            Self::NotFound => "Site not found",
            Self::TimedOut => "The site takes too long to answer",
            Self::Unreachable => "The site can't be reached",
            Self::Certificate(_) => "The site can't prove who it is",
            Self::Crashed => "This page stopped working",
        }
    }

    fn reason(self) -> String {
        match self {
            Self::Offline => "Check the cable or Wi-Fi, then try again.",
            Self::NotFound => {
                "There is no site with this address. Check how it is written, or your connection."
            }
            Self::TimedOut => "It may be busy or switched off. Try again in a moment.",
            Self::Unreachable => {
                "It may be down, or it refused the connection. Try again in a moment."
            }
            Self::Certificate(why) => {
                return format!(
                    "Someone may pretend to be this site to read what you send. Its certificate is \
                     not valid: {why}"
                );
            }
            Self::Crashed => "Load it again to go on. What you typed there may be lost.",
        }
        .into()
    }
}

/// A page that waits for an answer.
#[derive(Clone)]
pub struct Question {
    pub number: u64,
    pub site: String,
    pub icon: &'static str,
    pub wish: String,
    /// The buttons for `Access::Block` and `Access::Allow`.
    pub answers: [&'static str; 2],
}

impl Toolbar {
    /// The answer that is kept for the site.
    fn access(&self, site: &str, permission: Permission) -> Access {
        let kept = self
            .kept
            .iter()
            .find(|e| e.permission == permission && e.site == site);
        kept.map_or(Access::Ask, |e| e.access)
    }

    /// Rows of the site information.
    pub fn site_rows(&self, tab: &TabInfo) -> Vec<Item> {
        let site = permission::site(&tab.url).unwrap_or_default();
        let info = |icon, label: &str| Item {
            icon,
            label: label.into(),
            hint: String::new(),
            command: None,
            info: true,
            ..Default::default()
        };
        let row = |icon, label: &str, hint: String, command| Item {
            icon,
            label: label.into(),
            hint,
            command: Some(command),
            ..Default::default()
        };
        let mut rows = vec![info("\u{e774}", &site)];
        if is_secure(tab) {
            rows.push(info(SHIELD, "The connection is secure"));
        } else if permission::is_local(&tab.url) {
            rows.push(info(INFO, "The site is on this PC"));
        } else {
            rows.push(info(WARNING, "The connection is not secure"));
            rows.push(info("", "Others may read or change this page"));
        }
        if let Some(block) = self.ads {
            let hint = if block { "Blocked" } else { "Allowed" };
            let command = Command::BlockAds(!block);
            rows.push(row("\u{e733}", "Ads and trackers", hint.into(), command));
        }
        for permission in Permission::ALL {
            let access = self.access(&site, permission);
            let (hint, next) = match access {
                Access::Ask if self.refused.contains(&permission) => {
                    ("Blocked for all sites", Access::Allow)
                }
                Access::Ask => ("Ask", Access::Allow),
                Access::Allow => ("Allowed", Access::Block),
                Access::Block => ("Blocked", Access::Ask),
            };
            let new = Exception {
                permission,
                site: site.clone(),
                access: next,
            };
            let command = Command::Permit(new);
            rows.push(row(
                permission.icon(),
                permission.name(),
                hint.into(),
                command,
            ));
        }
        for (i, url) in tab.blocked.iter().enumerate().take(BLOCKED) {
            let host = match display(url) {
                none if none.is_empty() => url.clone(),
                host => host,
            };
            let open = Command::OpenBlocked(i);
            rows.push(row("\u{e8a7}", "Open blocked pop-up", host, open));
        }
        let (label, hint) = if self.confirm {
            ("This signs you out", "Click again")
        } else {
            ("Delete cookies and site data", "")
        };
        rows.push(row(TRASH, label, hint.into(), Command::ForgetSite));
        rows.push(row(
            "\u{e713}",
            "Permissions of all sites",
            String::new(),
            Command::Library("settings#permissions"),
        ));
        rows
    }

    /// Rows of the list of extensions.
    pub fn extension_rows(&self, tab: &TabInfo) -> Vec<Item> {
        let row = |icon, label: &str, command| Item {
            icon,
            label: label.into(),
            command,
            ..Default::default()
        };
        let mut rows = Vec::new();
        if self.private {
            rows.push(row(INFO, "They do not run in private windows", None));
            rows[0].info = true;
            return rows;
        }
        if store::on_page(&tab.url).is_some() {
            let get = Command::Extension(Change::Get);
            rows.push(row(PLUS, "Add this extension", Some(get)));
        }
        rows.extend(self.extensions.iter().map(|e| {
            Item {
                image: e.icon.map(|images| images[0]),
                hint: if e.popup.is_some() {
                    ""
                } else {
                    "Has no window"
                }
                .into(),
                ..row(EXTENSIONS, &e.name, e.popup.clone().map(Command::Popup))
            }
        }));
        let manage = Command::Library("extensions");
        rows.push(row("\u{e713}", "Manage extensions", Some(manage)));
        rows
    }

    /// The question of a page for a permission.
    pub fn question(&mut self, ui: &mut Ui, area: Rect, row: f32, out: &mut Vec<Command>) {
        let look = self.look;
        let Some(question) = self.question.clone() else {
            return;
        };
        if self.asked.0 != Some(question.number) {
            self.asked = (Some(question.number), ui.ctx.time);
        }
        let rows = |i: f32| rect(area.min.x, area.min.y + row * i, area.width(), row);
        let icon = vec2(area.min.x + 18.0, rows(0.0).center().y);
        glyph(ui, icon, 16.0, question.icon, look.ink);
        let host = fit(ui.ctx, &question.site, 13.0, area.width() - 72.0, true);
        let host = ui.layout_text(&host, &TextStyle::new(13.0).weight(Weight::Semibold));
        let wish = fit(ui.ctx, &question.wish, 13.0, area.width() - 44.0, false);
        let wish = ui.layout_text(&wish, &TextStyle::new(13.0));
        let x = area.min.x + 34.0;
        let mut painter = ui.painter();
        let at = vec2(x, rows(0.0).center().y - host.size.y / 2.0);
        painter.text(at, &host, look.ink);
        let at = vec2(x, rows(1.0).min.y - 2.0);
        painter.text(at, &wish, look.ink);
        let id = ui.make_id("question");
        if let Some(node) = ui.access(id, Role::Label, rows(0.0)) {
            node.label(format!("{} {}", question.site, question.wish));
        }

        let width = (area.width() - 18.0) / 2.0;
        let y = rows(2.0).min.y + 4.0;
        let left = rect(area.min.x + 6.0, y, width, 26.0);
        let right = rect(left.max.x + 6.0, y, width, 26.0);
        let close = Rect::from_center_size(
            vec2(area.max.x - 16.0, rows(0.0).center().y),
            vec2(24.0, 24.0),
        );
        let late = ui.ctx.time >= self.asked.1 + TOO_SOON;
        for (label, area, access) in [
            (question.answers[0], left, Access::Block),
            (question.answers[1], right, Access::Allow),
            ("Not now", close, Access::Ask),
        ] {
            let id = ui.make_id(label);
            let clicked = if access == Access::Ask {
                let r = ui.interact(id, area, Sense::Click);
                ui.ctx.focusable(id);
                if let Some(node) = ui.access(id, Role::Button, area) {
                    node.label(label);
                }
                if r.hovered || r.focused {
                    ui.painter().fill(area, Corner::Capsule, look.hover);
                }
                glyph(ui, area.center(), 10.0, CLOSE, look.ink);
                r.clicked || r.focused && pressed_enter(ui.ctx, id)
            } else {
                self.button(ui, id, area, label)
            };
            if access == Access::Block && self.entered(Part::Question) {
                ui.ctx.set_focus(Some(id));
            }
            if clicked && late {
                self.overlay = None;
                self.part = None;
                self.question = None;
                out.extend([Command::Answer(access), Command::FocusPage]);
                return;
            }
        }
    }

    /// Draws a button and returns whether it was used.
    pub fn button(&self, ui: &mut Ui, id: Id, area: Rect, label: &str) -> bool {
        let look = self.look;
        let r = ui.interact(id, area, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(node) = ui.access(id, Role::Button, area) {
            node.label(label);
        }
        ui.painter().fill(area, 8.0, look.lens);
        if r.hovered {
            ui.painter().fill(area, 8.0, look.hover);
        }
        outline(ui, area, Corner::Circular(8.0), 0.14, &look);
        if r.focused {
            let ring = Corner::Circular(9.0);
            ui.painter()
                .stroke(area.expand(1.0), ring, 2.0, look.accent);
        }
        let text = ui.layout_text(label, &TextStyle::new(12.0));
        ui.painter().text_centered(area, &text, look.ink, 1.0);
        r.clicked || r.focused && pressed_enter(ui.ctx, id)
    }

    /// Shown in place of a page that did not load.
    /// `idle` says that nothing else in the bar has the keyboard.
    pub fn problem(
        &mut self,
        ctx: &mut Context,
        tab: &TabInfo,
        idle: bool,
        out: &mut Vec<Command>,
    ) {
        let Some(problem) = tab.problem else {
            self.shown_problem = None;
            return;
        };
        if !idle {
            // It gets the keyboard again afterwards.
            self.shown_problem = None;
        }
        let look = self.look;
        let area = Rect {
            min: vec2(0.0, BAR),
            max: ctx.screen.max,
        };
        let certificate = matches!(problem, Problem::Certificate(_));
        let action = match problem {
            Problem::Certificate(_) if tab.can_go_back => ("Back", Command::Back),
            Problem::Certificate(_) => ("New tab page", Command::Open(crate::address::HOME.into())),
            Problem::Crashed => ("Reload", Command::Reload),
            _ => ("Try again", Command::Reload),
        };
        region(ctx, "problem", area, |ui| {
            let width = (area.width() - 48.0).min(400.0);
            let style = |size| TextStyle::new(size).align(TextAlign::Center).wrap(width);
            let title = ui.layout_text(problem.title(), &style(20.0).weight(Weight::Semibold));
            let host = match display(&tab.url) {
                none if none.is_empty() => tab.url.clone(),
                host => host,
            };
            let host = fit(ui.ctx, &host, 13.0, width, true);
            let host = ui.layout_text(&host, &style(13.0).weight(Weight::Medium));
            let reason = ui.layout_text(&problem.reason(), &style(13.0));
            let details = (certificate && self.details && !tab.certificate.is_empty())
                .then(|| ui.layout_text(&tab.certificate, &style(12.0)));

            let x = (area.width() - width) / 2.0;
            let mut y = (area.center().y - 130.0).max(BAR + 20.0);
            glyph(
                ui,
                vec2(area.center().x, y + 16.0),
                32.0,
                WARNING,
                look.suspended,
            );
            y += 48.0;
            for (text, color, gap) in [
                (Some(&title), look.ink, 6.0),
                (Some(&host), look.ink, 12.0),
                (Some(&reason), look.suspended, 20.0),
                (details.as_ref(), look.suspended, 20.0),
            ] {
                if let Some(text) = text {
                    ui.painter().text(vec2(x, y), text, color);
                    y += text.size.y + gap;
                }
            }
            let id = ui.make_id("message");
            let all = rect(x, area.min.y, width, y - area.min.y);
            if let Some(node) = ui.access(id, Role::Label, all) {
                node.label(format!("{}. {}", problem.title(), problem.reason()));
            }

            let two = certificate && !tab.certificate.is_empty();
            let left = area.center().x - if two { 124.0 } else { 60.0 };
            let id = ui.make_id("action");
            let first = rect(left, y, 120.0, 32.0);
            // Ready for Enter, and Tab goes on from here.
            let shown = Some((tab.id, problem));
            if idle && std::mem::replace(&mut self.shown_problem, shown) != shown {
                ui.ctx.set_focus(Some(id));
            }
            let run = self.button(ui, id, first, action.0);
            if two {
                let id = ui.make_id("details");
                let label = if self.details {
                    "Hide details"
                } else {
                    "Details"
                };
                let second = rect(first.max.x + 8.0, y, 120.0, 32.0);
                if self.button(ui, id, second, label) {
                    self.details = !self.details;
                    ui.ctx.request_repaint();
                }
            }
            if run {
                out.push(action.1);
            }
        });
    }

    /// Whether the panel is about the page, and so belongs below its address.
    pub fn below_address(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Site | Overlay::Question))
    }
}
