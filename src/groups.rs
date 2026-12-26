//! Named groups of tabs. The members of a group are neighbors in the one list of tabs, behind the
//! pinned ones, which are in no group.

use std::ops::Range;

use rust_glass::Color;

use crate::{look::Look, toolbar::TabInfo};

/// How many characters a name may have.
const LENGTH: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Blue,
    Green,
    Amber,
    Rose,
    Clay,
    Slate,
}

impl Paint {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Green,
        Self::Amber,
        Self::Rose,
        Self::Clay,
        Self::Slate,
    ];

    /// Also what `history` keeps.
    pub fn name(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Amber => "Amber",
            Self::Rose => "Rose",
            Self::Clay => "Clay",
            Self::Slate => "Slate",
        }
    }

    pub fn color(self, look: &Look) -> Color {
        if look.outlined() {
            return look.ink;
        }
        let (dark, light) = match self {
            Self::Blue => (0x87B8EF, 0x2664A8),
            Self::Green => (0x86C7A6, 0x237451),
            Self::Amber => (0xE2B974, 0x945D07),
            Self::Rose => (0xE398AD, 0xAA395C),
            Self::Clay => (0xEC9E7A, 0xA14623),
            Self::Slate => (0xABB6C6, 0x51647B),
        };
        Color::hex(if look.dark { dark } else { light })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// No tab has the same id.
    pub id: u64,
    pub name: String,
    pub paint: Paint,
    pub collapsed: bool,
}

/// The name to keep for this text. `None` if it can't be one.
pub fn name(text: &str) -> Option<String> {
    let text = text.trim();
    let length = text.chars().count();
    (1..=LENGTH).contains(&length).then(|| text.into())
}

pub fn count_tabs(count: usize) -> String {
    format!("{count} tab{}", if count == 1 { "" } else { "s" })
}

/// Where the members of a group are. Empty if there are none.
pub fn range(tabs: &[TabInfo], group: u64) -> Range<usize> {
    let member = |t: &TabInfo| t.group == Some(group);
    let start = tabs.iter().position(member).unwrap_or(tabs.len());
    start..start + tabs[start..].iter().take_while(|t| member(t)).count()
}

/// How many tabs are pinned.
pub fn pinned(tabs: &[TabInfo]) -> usize {
    tabs.iter().filter(|t| t.pinned).count()
}

/// The place for something that belongs to no group and should go before tab `to`: behind the pinned
/// tabs, and behind a group that it would split.
pub fn between(tabs: &[TabInfo], to: usize) -> usize {
    let to = to.clamp(pinned(tabs), tabs.len());
    let of = |i: usize| tabs.get(i).and_then(|t| t.group);
    match of(to) {
        Some(group) if to > 0 && of(to - 1) == Some(group) => range(tabs, group).end,
        _ => to,
    }
}

/// Moves the items in `from` before the one that is now at `to`, or to the end.
fn shift<T>(list: &mut [T], from: Range<usize>, to: usize) {
    if to < from.start {
        list[to..from.end].rotate_right(from.len());
    } else if to > from.end {
        list[from.start..to].rotate_left(from.len());
    }
}

/// Moves the tabs in `from`, and their pages with them, as close before tab `to` as they may go, and
/// makes them members of `group`. Pinned tabs stay pinned and without a group.
pub fn regroup<P>(
    tabs: &mut [TabInfo],
    pages: &mut [P],
    from: Range<usize>,
    to: usize,
    group: Option<u64>,
) {
    let fixed = tabs[from.start].pinned;
    let group = group.filter(|_| !fixed);
    let members = group.map_or(0..0, |id| range(tabs, id));
    let to = if fixed {
        to.min(pinned(tabs))
    } else if members.is_empty() || members == from {
        between(tabs, to)
    } else {
        to.clamp(members.start, members.end)
    };
    tabs[from.clone()].iter_mut().for_each(|t| t.group = group);
    shift(tabs, from.clone(), to);
    shift(pages, from, to);
}

/// Starts the group `new` with tab `i`, which leaves its old one. A pinned tab stays as it is.
pub fn make<P>(
    tabs: &mut [TabInfo],
    pages: &mut [P],
    groups: &mut Vec<Group>,
    i: usize,
    new: Group,
) {
    let tab = tabs[i].id;
    regroup(tabs, pages, i..i + 1, i, None);
    if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab && !t.pinned) {
        tab.group = Some(new.id);
        groups.push(new);
    }
    tidy(tabs, groups);
}

/// Forgets the groups that have no tabs left.
pub fn tidy(tabs: &[TabInfo], groups: &mut Vec<Group>) {
    groups.retain(|g| tabs.iter().any(|t| t.group == Some(g.id)));
}

/// Whether pinned tabs come first, and each group exists once, in one piece and with members.
pub fn in_order(tabs: &[TabInfo], groups: &[Group]) -> bool {
    let first = pinned(tabs);
    let members: usize = groups.iter().map(|g| range(tabs, g.id).len()).sum();
    tabs[..first].iter().all(|t| t.pinned && t.group.is_none())
        && groups.iter().all(|g| !range(tabs, g.id).is_empty())
        // Members outside of the first piece of their group, or of no known one, are missing here.
        && members == tabs.iter().filter(|t| t.group.is_some()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Digits are pinned, small letters are in no group, and capital ones are in the group of theirs.
    fn tabs(all: &str) -> Vec<TabInfo> {
        let tab = |(i, c): (usize, char)| TabInfo {
            id: i as u64,
            pinned: c.is_ascii_digit(),
            group: c.is_ascii_uppercase().then_some(c as u64),
            title: c.into(),
            ..Default::default()
        };
        all.chars().enumerate().map(tab).collect()
    }

    fn groups(tabs: &[TabInfo]) -> Vec<Group> {
        let mut ids: Vec<u64> = tabs.iter().filter_map(|t| t.group).collect();
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .map(|id| Group {
                id,
                name: "Group".into(),
                paint: Paint::Blue,
                collapsed: false,
            })
            .collect()
    }

    /// The order after a move: the old places, with a letter behind those in a group.
    fn after(all: &str, from: Range<usize>, to: usize, group: Option<char>) -> String {
        let mut tabs = tabs(all);
        let mut pages: Vec<u64> = tabs.iter().map(|t| t.id).collect();
        regroup(&mut tabs, &mut pages, from, to, group.map(u64::from));
        assert!(in_order(&tabs, &groups(&tabs)), "{all} {to} {group:?}");
        assert!(tabs.iter().map(|t| t.id).eq(pages), "pages follow");
        let show = |t: &TabInfo| {
            let group = t.group.and_then(|g| char::from_u32(g as u32));
            format!("{}{}", t.id, group.map(String::from).unwrap_or_default())
        };
        tabs.iter().map(show).collect()
    }

    #[test]
    fn tabs_join_and_leave_groups() {
        assert_eq!(after("aAAb", 0..1, 2, Some('A')), "1A0A2A3");
        assert_eq!(after("aAAb", 3..4, 4, Some('A')), "01A2A3A", "at the end");
        assert_eq!(after("aAAb", 1..2, 3, None), "02A13", "right behind it");
        assert_eq!(after("aAAAb", 2..3, 2, None), "01A3A24", "splits nothing");
        assert_eq!(after("AABB", 0..1, 3, Some('B')), "1A2B0B3B");
        assert_eq!(after("aAb", 1..2, 0, None), "102", "the last one");
        assert_eq!(after("AAAb", 0..1, 3, Some('A')), "1A2A0A3");
        assert_eq!(after("ab", 0..1, 0, Some('A')), "0A1", "a new group");
    }

    #[test]
    fn groups_move_in_one_piece() {
        assert_eq!(after("aAAb", 1..3, 0, Some('A')), "1A2A03");
        assert_eq!(after("aAAb", 1..3, 4, Some('A')), "031A2A");
        assert_eq!(after("aAAb", 1..3, 2, Some('A')), "01A2A3", "onto itself");
        assert_eq!(after("AABBB", 0..2, 3, Some('A')), "2B3B4B0A1A");
        assert_eq!(after("AABBB", 2..5, 1, Some('B')), "0A1A2B3B4B");
        assert_eq!(after("12aAA", 3..5, 0, Some('A')), "013A4A2", "pinned");
    }

    #[test]
    fn pinned_tabs_stay_in_front_without_a_group() {
        assert_eq!(after("12AA", 0..1, 4, Some('A')), "102A3A");
        assert_eq!(after("12ab", 3..4, 0, None), "0132");
    }

    #[test]
    fn no_move_breaks_the_order() {
        for start in ["", "1", "12"] {
            for rest in ["AABbCCC", "aAb", "AAA", "ABC", "aAAbBBc"] {
                let all = format!("{start}{rest}");
                let before = tabs(&all);
                let ids: Vec<_> = groups(&before).iter().map(|g| g.id).collect();
                for to in 0..=all.len() {
                    for i in 0..all.len() {
                        for id in ids
                            .iter()
                            .map(|id| char::from_u32(*id as u32))
                            .chain([None])
                        {
                            after(&all, i..i + 1, to, id);
                        }
                    }
                    for id in &ids {
                        let from = range(&before, *id);
                        after(&all, from, to, char::from_u32(*id as u32));
                    }
                }
            }
        }
        assert!(!in_order(&tabs("AbA"), &groups(&tabs("AbA"))));
        assert!(!in_order(&tabs("a1"), &[]));
        assert!(!in_order(&tabs("a"), &groups(&tabs("A"))), "empty group");
    }

    #[test]
    fn new_groups_start_with_one_tab() {
        for (all, i, expected) in [
            ("ab", 1, "ab"),
            ("AAA", 1, "AAA"),
            ("aAb", 1, "aAb"),
            ("1A", 0, "1A"),
        ] {
            let mut tabs = tabs(all);
            let mut pages: Vec<u64> = tabs.iter().map(|t| t.id).collect();
            let mut groups = groups(&tabs);
            let new = Group {
                id: 7,
                name: "New".into(),
                paint: Paint::Rose,
                collapsed: false,
            };
            make(&mut tabs, &mut pages, &mut groups, i, new);
            assert!(in_order(&tabs, &groups), "{all}");
            assert!(tabs.iter().map(|t| t.id).eq(pages));
            let made = tabs.iter().find(|t| t.group == Some(7));
            let made = made.map(|t| t.id as usize);
            assert_eq!(made, (all != "1A").then_some(i));
            assert_eq!(groups.iter().any(|g| g.id == 7), made.is_some());
            let titles: String = tabs.iter().map(|t| &*t.title).collect();
            assert_eq!(titles, expected);
        }
    }

    #[test]
    fn names_have_a_length() {
        assert_eq!(name("  Work "), Some("Work".into()));
        assert_eq!(name("   "), None);
        assert_eq!(name(&"ä".repeat(32)).map(|n| n.chars().count()), Some(32));
        assert_eq!(name(&"a".repeat(33)), None);
    }
}
