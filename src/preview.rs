//! The picture and name of a background tab, shown while the pointer or the keyboard is on it.

use std::time::Duration;

use rust_glass::prelude::*;

use crate::{
    groups::{self, count_tabs},
    toolbar::{
        BAR, PANEL_RADIUS, SHIELD, TabInfo, Toolbar, display, fit, glyph, outline, tab_icon, title,
        url_has_host,
    },
};

const WIDTH: f32 = 248.0;
const PADDING: f32 = 5.0;
/// Size of the picture in points.
pub const PICTURE: Vec2 = vec2(238.0, 134.0);
const LINE: f32 = 17.0;

/// How a page looked when its tab was last selected.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Picture {
    #[default]
    None,
    /// The page asks for a password.
    Secret,
    /// The size is in pixels.
    Image(ImageId, [u32; 2]),
}

/// The tab, or the header of a group, that the pointer or the keyboard is on.
#[derive(Clone, Copy, PartialEq)]
pub struct Target {
    pub id: u64,
    /// The middle of the part in view.
    pub x: f32,
    /// Whether the tab shows its title.
    pub titled: bool,
}

#[derive(Default)]
pub struct Preview {
    /// Set by the tabs in every frame.
    pub target: Option<Target>,
    /// The tab that waits for its preview, and since when.
    waiting: Option<(u64, f64)>,
    /// The tab or group in the preview, also while it fades out.
    open: Option<Target>,
    leaving: bool,
    /// When the pointer left the last preview.
    left: Option<f64>,
    /// It follows another preview, so it appears in place.
    scanning: bool,
    /// The tab whose preview was dismissed. It has to be left first.
    dismissed: Option<u64>,
}

impl Preview {
    /// Hides the preview at once, until another tab is hovered. Returns whether there was one.
    pub fn dismiss(&mut self) -> bool {
        self.dismissed = self.target.or(self.open).map(|t| t.id);
        self.waiting = None;
        self.left = None;
        self.open.take().is_some()
    }

    /// Decides what to show at `time`. Returns how long to wait until that may change.
    fn step(&mut self, time: f64) -> Option<f64> {
        let target = self.target;
        if self.dismissed != target.map(|t| t.id) {
            self.dismissed = None;
        }
        let target = target.filter(|t| self.dismissed != Some(t.id));
        let same = |a: Option<Target>| a.map(|t| t.id) == target.map(|t| t.id);
        if self.open.is_some() && same(self.open) {
            self.open = target;
            self.leaving = false;
            self.waiting = None;
            return None;
        }
        if self.open.is_some() && !self.leaving {
            self.leaving = true;
            self.left = Some(time);
        }
        let Some(target) = target else {
            self.waiting = None;
            return None;
        };
        let since = match self.waiting {
            Some((id, since)) if id == target.id => since,
            _ => time,
        };
        self.waiting = Some((target.id, since));
        // Looking through neighboring tabs is quick.
        let scanning = self.left.is_some_and(|left| since - left < 0.35);
        let delay = match target.titled {
            _ if scanning => 0.055,
            true => 0.3,
            false => 0.16,
        };
        // Timers may be early by a little.
        let wait = since + delay - time;
        if wait > 0.001 {
            return Some(wait);
        }
        self.open = Some(target);
        self.leaving = false;
        self.scanning = scanning;
        self.waiting = None;
        None
    }
}

/// Breaks `text` into at most two lines of `width`.
fn two_lines(ctx: &mut Context, text: &str, width: f32) -> Vec<String> {
    let whole = |ctx: &mut Context, s: &str| ctx.measure(s, 13.0, Weight::Semibold).x <= width;
    let mut end = 0;
    for (space, _) in text.match_indices(' ').chain([(text.len(), "")]) {
        if !whole(ctx, &text[..space]) {
            break;
        }
        end = space;
    }
    let (first, rest) = text.split_at(end);
    let rest = fit(ctx, rest.trim_start(), 13.0, width, false);
    [first.to_string(), rest]
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect()
}

impl Toolbar {
    /// Shows the whole name of a group and how many tabs it has.
    fn show_group_name(&mut self, ctx: &mut Context, tabs: &[TabInfo], open: Target) {
        let Some(group) = self.group(open.id).filter(|_| !self.preview.leaving) else {
            self.preview.open = None;
            return;
        };
        let look = self.look;
        let count = groups::range(tabs, group.id).len();
        let (name, count) = (group.name.clone(), count_tabs(count));
        let name_width = ctx.measure(&name, 13.0, Weight::Semibold).x.ceil();
        let count_width = ctx.measure(&count, 12.0, Weight::Regular).x.ceil();
        let width = (name_width + 10.0 + count_width + 24.0).min(self.width - 16.0);
        let name = fit(ctx, &name, 13.0, width - count_width - 34.0, false);
        let x = (open.x - width / 2.0).clamp(8.0, self.width - 8.0 - width);
        let shown = self.glide(ctx, Id::new("preview"), 1.0, 0.12, false);
        let y = BAR - 3.0 * (1.0 - shown);
        let panel = rect(x, y, width, 32.0).snap(ctx.pixels_per_point);
        self.panel = Some(panel);
        let screen = ctx.screen;
        region(ctx, "group name", screen, |ui| {
            // The page is cut out along the corners, so fill what lies right next to them too.
            ui.clip = Rect {
                min: vec2(0.0, BAR),
                max: screen.max,
            };
            ui.painter().fill(panel, 0.0, look.panel);
            outline(ui, panel, Corner::Circular(PANEL_RADIUS), 0.12, &look);
            ui.opacity = shown.clamp(0.0, 1.0);
            let y = panel.center().y;
            let name = ui.layout_text(&name, &TextStyle::new(13.0).weight(Weight::Semibold));
            let at = vec2(panel.min.x + 12.0, y - name.size.y / 2.0);
            ui.painter().text(at, &name, look.ink);
            let count = ui.layout_text(&count, &TextStyle::new(12.0));
            let at = vec2(panel.max.x - 12.0 - count.size.x, y - count.size.y / 2.0);
            ui.painter().text(at, &count, look.suspended);
        });
    }

    /// Draws the preview, if any. Runs after everything else in the bar.
    pub(crate) fn show_preview(&mut self, ctx: &mut Context, tabs: &[TabInfo], resized: bool) {
        let input = &ctx.input;
        let used = input.pressed
            || input.down
            || input.secondary_clicked
            || input.scroll != Vec2::ZERO
            || self.middle_click.is_some()
            || resized
            || !self.caption.active
            || self.overlay.is_some()
            || self.editing.is_some()
            || self.panel.is_some();
        if used {
            self.preview.dismiss();
        }
        let before = self.preview.open.map(|t| t.id);
        if let Some(wait) = self.preview.step(ctx.time) {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        let id = Id::new("preview");
        let open = self.preview.open;
        if before != open.map(|t| t.id) {
            ctx.set(id, Spring::new(0.0));
        }
        if let Some(open) = open
            && self.group(open.id).is_some()
        {
            return self.show_group_name(ctx, tabs, open);
        }
        let Some((open, tab)) =
            open.and_then(|open| Some((open, tabs.iter().find(|t| t.id == open.id)?)))
        else {
            self.preview.open = None;
            return;
        };

        let (leaving, scanning) = (self.preview.leaving, self.preview.scanning);
        let still = self.look.reduce_motion;
        let seconds = match leaving {
            _ if still => 0.045,
            true => 0.085,
            false if scanning => 0.065,
            false => 0.12,
        };
        let shown = ctx.animate(id, !leaving as u8 as f32, Tuning::new(seconds, 1.0));
        let shown = shown.clamp(0.0, 1.0);
        if leaving && shown < 0.02 {
            self.preview.open = None;
            return;
        }
        let rise = match leaving {
            _ if still => 0.0,
            true => 2.0,
            false if scanning => 0.0,
            false => 3.0,
        };

        let look = self.look;
        let text_width = WIDTH - 2.0 * PADDING - 14.0 - 25.0;
        let lines = two_lines(ctx, title(tab), text_width);
        let caption = 8.0 + LINE * (lines.len() + 1) as f32 + 5.0;
        let half = WIDTH / 2.0;
        let x = open.x.min(self.width - 8.0 - half).max(8.0 + half) - half;
        let y = BAR - rise * (1.0 - shown);
        let height = PICTURE.y + caption + 2.0 * PADDING;
        let panel = rect(x, y, WIDTH, height).snap(ctx.pixels_per_point);
        self.panel = Some(panel);
        let screen = ctx.screen;
        region(ctx, "preview", screen, |ui| {
            // The page is cut out along the corners, so fill what lies right next to them too.
            ui.clip = Rect {
                min: vec2(0.0, BAR),
                max: screen.max,
            };
            ui.painter().fill(panel, 0.0, look.panel);
            outline(ui, panel, Corner::Circular(PANEL_RADIUS), 0.12, &look);
            ui.opacity = shown;

            let area = Rect::from_min_size(panel.min + vec2(PADDING, PADDING), PICTURE);
            ui.painter().fill(area, 8.0, look.tab);
            match tab.picture {
                Picture::Image(image, [w, h]) => {
                    // A wide and low window leaves some space below.
                    let size = vec2(PICTURE.x, PICTURE.x * h as f32 / w as f32);
                    let area = Rect::from_min_size(area.min, size).snap(ui.ctx.pixels_per_point);
                    let all = rect(0.0, 0.0, 1.0, 1.0);
                    ui.painter().image(area, 8.0, image, all, Color::WHITE);
                }
                Picture::Secret => glyph(ui, area.center(), 28.0, SHIELD, look.title),
                Picture::None => tab_icon(ui, area.center(), tab, tab.suspended, look.title),
            }

            let start = panel.min.x + PADDING + 7.0;
            let mut y = area.max.y + 8.0;
            let icon = vec2(start + 8.0, y + LINE / 2.0);
            tab_icon(ui, icon, tab, tab.suspended, look.title);
            for line in &lines {
                let text = ui.layout_text(line, &TextStyle::new(13.0).weight(Weight::Semibold));
                let at = vec2(start + 25.0, y + (LINE - text.size.y) / 2.0);
                ui.painter().text(at, &text, look.ink);
                y += LINE;
            }
            let host = match display(&tab.url) {
                none if none.is_empty() => tab.url.clone(),
                host => host,
            };
            let host = fit(ui.ctx, &host, 12.0, text_width, url_has_host(&tab.url));
            let text = ui.layout_text(&host, &TextStyle::new(12.0));
            let at = vec2(start + 25.0, y + (LINE - text.size.y) / 2.0);
            ui.painter().text(at, &text, look.suspended);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(id: u64, titled: bool) -> Option<Target> {
        Some(Target { id, x: 0.0, titled })
    }

    #[test]
    fn delays() {
        let mut p = Preview::default();
        let mut at = |target: Option<Target>, time: f64| {
            p.target = target;
            p.step(time);
            (p.open.map(|t| t.id), p.leaving)
        };
        assert_eq!(at(on(1, true), 0.0), (None, false));
        assert_eq!(at(on(1, true), 0.29), (None, false));
        assert_eq!(at(on(1, true), 0.3), (Some(1), false));
        // The next tab follows sooner.
        assert_eq!(at(on(2, true), 1.0), (Some(1), true));
        assert_eq!(at(on(2, true), 1.06), (Some(2), false));
        assert_eq!(at(None, 2.0), (Some(2), true));
        assert_eq!(at(on(2, true), 2.05), (Some(2), false), "back in time");
        assert_eq!(at(None, 3.0), (Some(2), true));
        p.open = None;

        let mut at = |target: Option<Target>, time: f64| {
            p.target = target;
            p.step(time);
            p.open.map(|t| t.id)
        };
        assert_eq!(at(on(3, false), 4.0), None);
        assert_eq!(at(on(3, false), 4.15), None, "too late to scan");
        assert_eq!(at(on(3, false), 4.16), Some(3), "sooner without a title");

        assert!(p.dismiss());
        let mut at = |target: Option<Target>, time: f64| {
            p.target = target;
            p.step(time);
            p.open.map(|t| t.id)
        };
        assert_eq!(at(on(3, false), 9.0), None, "until it was left");
        assert_eq!(at(None, 10.0), None);
        assert_eq!(at(on(3, false), 11.0), None);
        assert_eq!(at(on(3, false), 11.2), Some(3));
    }

    #[test]
    fn titles_take_two_lines_at_most() {
        let mut ctx = Context::new();
        ctx.begin_frame(vec2(800.0, 600.0), 1.0, 0.0, &[]);
        assert_eq!(two_lines(&mut ctx, "Short", 200.0), ["Short"]);
        let long = "A title that is much too long for one line ".repeat(5);
        let lines = two_lines(&mut ctx, &long, 200.0);
        assert!(
            lines.len() == 2 && lines[1].ends_with('\u{2026}'),
            "{lines:?}"
        );
        let word = two_lines(&mut ctx, &"x".repeat(200), 200.0);
        assert!(word.len() == 1 && word[0].ends_with('\u{2026}'));
    }
}
