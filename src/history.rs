//! The pages that were visited, bookmarks, downloads and the icons of sites.

use std::{collections::HashSet, path::Path};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Result, Transaction, TransactionBehavior, params,
    params_from_iter,
};
use url::Url;

use crate::{
    address::{self, HOME, POPULAR},
    extensions::Extension,
    groups::{Group, Paint},
    settings::Settings,
};

/// As many pages as on the home page. The row after them is for searching or clearing.
const SUGGESTIONS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Visited {
    pub url: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// Empty for none.
    pub folder: String,
}

/// A download, as far as it got.
#[derive(Clone, Debug, PartialEq)]
pub struct Transfer {
    pub url: String,
    pub path: String,
    /// One of those in pages/downloads.js.
    pub state: String,
    pub received: i64,
    /// 0 if the server did not say.
    pub total: i64,
}

/// A tab of a window, to open it again another time.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub url: String,
    pub pinned: bool,
    pub muted: bool,
    pub active: bool,
    pub group: Option<Group>,
}

/// A saved login without its password.
#[derive(Debug, PartialEq)]
pub struct SavedLogin {
    pub id: i64,
    pub site: String,
    pub name: String,
}

pub struct KeptExtension {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// The version that it wants to be updated to, but that may do more.
    pub asks: Option<String>,
}

/// A request that was blocked, for the privacy report.
pub struct Blocked {
    /// In seconds since 1970.
    pub at: i64,
    /// The origin of the page that made it.
    pub site: String,
    /// Else it was for an ad.
    pub tracker: bool,
    /// How much was probably not loaded because of that, if that can be told.
    pub bytes: Option<u64>,
}

pub struct History(Connection);

impl History {
    /// A private window gets lists of its own, which are only in memory. It shares the settings and
    /// bookmarks.
    pub fn open(file: &Path, private: bool) -> Result<Self> {
        let db = Connection::open(file)?;
        let new = !db.table_exists(None, "settings")?;
        // With these two, saving a visit does not wait for the disk.
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS pages (
                 url TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 visits INTEGER NOT NULL DEFAULT 1,
                 last INTEGER NOT NULL DEFAULT (unixepoch())
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS bookmarks (
                 url TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 folder TEXT NOT NULL,
                 place INTEGER NOT NULL
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS icons (
                 origin TEXT PRIMARY KEY,
                 png BLOB NOT NULL
             );
             CREATE TABLE IF NOT EXISTS downloads (
                 id INTEGER PRIMARY KEY,
                 url TEXT NOT NULL,
                 path TEXT NOT NULL,
                 state TEXT NOT NULL,
                 received INTEGER NOT NULL,
                 total INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS settings (
                 name TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             ) WITHOUT ROWID;
             -- The secrets come from `system::protect`.
             CREATE TABLE IF NOT EXISTS logins (
                 id INTEGER PRIMARY KEY,
                 site TEXT NOT NULL,
                 name TEXT NOT NULL,
                 secret BLOB NOT NULL,
                 saved INTEGER NOT NULL,
                 used INTEGER NOT NULL,
                 UNIQUE (site, name)
             );
             CREATE TABLE IF NOT EXISTS never_save (
                 site TEXT PRIMARY KEY
             ) WITHOUT ROWID;
             -- `folder` has the files of the extension.
             CREATE TABLE IF NOT EXISTS extensions (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 folder TEXT NOT NULL
             ) WITHOUT ROWID;
             -- Updates that the user has to agree to first.
             CREATE TABLE IF NOT EXISTS extension_asks (
                 id TEXT PRIMARY KEY,
                 version TEXT NOT NULL
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS tabs (
                 window INTEGER NOT NULL,
                 place INTEGER NOT NULL,
                 url TEXT NOT NULL,
                 pinned INTEGER NOT NULL,
                 muted INTEGER NOT NULL,
                 active INTEGER NOT NULL,
                 PRIMARY KEY (window, place)
             ) WITHOUT ROWID;
             -- The group of each of these tabs that is in one.
             CREATE TABLE IF NOT EXISTS tab_groups (
                 window INTEGER NOT NULL,
                 place INTEGER NOT NULL,
                 id INTEGER NOT NULL,
                 name TEXT NOT NULL,
                 paint TEXT NOT NULL,
                 collapsed INTEGER NOT NULL,
                 PRIMARY KEY (window, place)
             ) WITHOUT ROWID;
             -- What was blocked on each local day. `unsized` is how many of these requests are not in
             -- `bytes`. A day without data has no row.
             CREATE TABLE IF NOT EXISTS blocked (
                 day TEXT PRIMARY KEY,
                 ads INTEGER NOT NULL DEFAULT 0,
                 trackers INTEGER NOT NULL DEFAULT 0,
                 bytes INTEGER NOT NULL DEFAULT 0,
                 unsized INTEGER NOT NULL DEFAULT 0
             ) WITHOUT ROWID;
             -- On which sites, see `site_id`.
             CREATE TABLE IF NOT EXISTS blocked_sites (
                 day TEXT NOT NULL,
                 site BLOB NOT NULL,
                 PRIMARY KEY (day, site)
             ) WITHOUT ROWID;",
        )?;
        if new {
            // Another window may have done this just now.
            db.execute("INSERT OR IGNORE INTO settings VALUES ('setup', 'due')", [])?;
        }
        // Tabs from last time, from before the browser's own pages moved.
        db.execute(
            "UPDATE tabs SET url = replace(url, ?1, ?2) WHERE url GLOB ?1 || '*'",
            ["https://rust-browser.localhost/", HOME],
        )?;
        if private {
            // A temporary table hides the one with the same name in the file.
            db.execute_batch("PRAGMA temp_store = MEMORY")?;
            for name in ["pages", "icons", "downloads", "blocked", "blocked_sites"] {
                let table: String = db.query_row(
                    "SELECT sql FROM main.sqlite_schema WHERE type = 'table' AND name = ?1",
                    [name],
                    |row| row.get(0),
                )?;
                db.execute_batch(&table.replacen("CREATE TABLE", "CREATE TEMP TABLE", 1))?;
            }
        }
        Ok(Self(db))
    }

    pub fn settings(&self) -> Result<Settings> {
        self.0
            .prepare("SELECT name, value FROM settings")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_>>()
            .map(Settings)
    }

    pub fn set(&self, name: &str, value: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO settings VALUES (?1, ?2)",
            [name, value],
        )?;
        Ok(())
    }

    pub fn extensions(&self) -> Result<Vec<KeptExtension>> {
        self.0
            .prepare("SELECT id, name, folder, version FROM extensions LEFT JOIN extension_asks USING (id)
                 ORDER BY name COLLATE NOCASE, id")?
            .query_map([], |row| {
                Ok(KeptExtension {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    folder: row.get(2)?,
                    asks: row.get(3)?,
                })
            })?
            .collect()
    }

    /// Returns the folder that the extension had before, if it is another one.
    pub fn add_extension(&self, new: &Extension, folder: &Path) -> Result<Option<String>> {
        let folder = folder.to_string_lossy();
        let old = self.extension_folder(&new.id)?;
        self.0.execute(
            "INSERT OR REPLACE INTO extensions VALUES (?1, ?2, ?3)",
            [&*new.id, &*new.name, &*folder],
        )?;
        self.forget_question(&new.id)?;
        Ok(old.filter(|old| *old != folder))
    }

    /// Returns its folder.
    pub fn remove_extension(&self, id: &str) -> Result<Option<String>> {
        let folder = self.extension_folder(id)?;
        self.0
            .execute("DELETE FROM extensions WHERE id = ?1", [id])?;
        self.forget_question(id)?;
        Ok(folder)
    }

    fn extension_folder(&self, id: &str) -> Result<Option<String>> {
        let folder = "SELECT folder FROM extensions WHERE id = ?1";
        let folder = self.0.query_row(folder, [id], |row| row.get(0));
        folder.optional()
    }

    /// Remembers that this version of an extension needs an answer.
    pub fn ask_for_extension(&self, id: &str, version: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO extension_asks VALUES (?1, ?2)";
        self.0.execute(sql, [id, version])?;
        Ok(())
    }

    fn forget_question(&self, id: &str) -> Result<usize> {
        let sql = "DELETE FROM extension_asks WHERE id = ?1";
        self.0.execute(sql, [id])
    }

    /// Whether this window should do now what all windows together do every so many seconds. `name` is
    /// the setting that says when that was.
    pub fn claim(&self, name: &str, every: i64) -> Result<bool> {
        // The clock may have been wrong before.
        let changed = self.0.execute(
            "INSERT INTO settings VALUES (?1, unixepoch())
             ON CONFLICT (name) DO UPDATE SET value = excluded.value
             WHERE value + 0 NOT BETWEEN unixepoch() - ?2 AND unixepoch()",
            params![name, every],
        )?;
        Ok(changed == 1)
    }

    /// The logins of a site with the one used last first, or all by site.
    pub fn logins(&self, site: Option<&str>) -> Result<Vec<SavedLogin>> {
        self.0
            .prepare(
                "SELECT id, site, name FROM logins WHERE ?1 IS NULL OR site = ?1
                 ORDER BY iif(?1 IS NULL, replace(site, '://www.', '://'), -used), name",
            )?
            .query_map([site], |row| {
                Ok(SavedLogin {
                    id: row.get(0)?,
                    site: row.get(1)?,
                    name: row.get(2)?,
                })
            })?
            .collect()
    }

    /// The site, name and encrypted password of a login.
    pub fn secret(&self, id: i64) -> Result<(String, String, Vec<u8>)> {
        self.0.query_row(
            "SELECT site, name, secret FROM logins WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    pub fn save_login(&self, site: &str, name: &str, secret: &[u8]) -> Result<()> {
        self.0.execute(
            "INSERT INTO logins (site, name, secret, saved, used)
             VALUES (?1, ?2, ?3, unixepoch(), unixepoch())
             ON CONFLICT DO UPDATE SET secret = ?3, saved = unixepoch(), used = unixepoch()",
            params![site, name, secret],
        )?;
        Ok(())
    }

    /// Adds those whose site and name are not saved yet, all or none. Returns how many.
    pub fn import_logins(&self, new: &[(String, String, Vec<u8>)]) -> Result<usize> {
        let all = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let mut added = 0;
        for (site, name, secret) in new {
            // Those that were used here are offered first.
            added += self.0.execute(
                "INSERT OR IGNORE INTO logins (site, name, secret, saved, used)
                 VALUES (?1, ?2, ?3, unixepoch(), 0)",
                params![site, name, secret],
            )?;
        }
        all.commit()?;
        Ok(added)
    }

    pub fn use_login(&self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE logins SET used = unixepoch() WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn remove_login(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM logins WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Removes the logins that were saved from this time on.
    pub fn clear_logins(&self, since: i64) -> Result<()> {
        self.0
            .execute("DELETE FROM logins WHERE saved >= ?1", [since])?;
        Ok(())
    }

    /// Sets whether the passwords of a site are never saved.
    pub fn never_save(&self, site: &str, never: bool) -> Result<()> {
        self.0.execute(
            if never {
                "INSERT OR IGNORE INTO never_save VALUES (?1)"
            } else {
                "DELETE FROM never_save WHERE site = ?1"
            },
            [site],
        )?;
        Ok(())
    }

    pub fn never_saves(&self, site: &str) -> Result<bool> {
        Ok(self.never_saved()?.iter().any(|s| s == site))
    }

    pub fn never_saved(&self) -> Result<Vec<String>> {
        self.0
            .prepare("SELECT site FROM never_save ORDER BY site")?
            .query_map([], |row| row.get(0))?
            .collect()
    }

    /// Changes whenever another window has saved something.
    pub fn version(&self) -> Result<i64> {
        self.0
            .query_row("PRAGMA data_version", [], |row| row.get(0))
    }

    /// Keeps the tabs of a window, by the id of its process.
    pub fn save_tabs(&self, window: u32, tabs: &[SavedTab]) -> Result<()> {
        let all = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        for table in ["tabs", "tab_groups"] {
            let sql = format!("DELETE FROM {table} WHERE window = ?1");
            self.0.execute(&sql, [window])?;
        }
        let mut insert = self
            .0
            .prepare("INSERT INTO tabs VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
        let mut insert_group = self
            .0
            .prepare("INSERT INTO tab_groups VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
        for (i, tab) in tabs.iter().enumerate() {
            let place = i as i64;
            insert.execute(params![
                window, place, tab.url, tab.pinned, tab.muted, tab.active
            ])?;
            if let Some(g) = &tab.group {
                let (id, paint) = (g.id as i64, g.paint.name());
                insert_group.execute(params![window, place, id, g.name, paint, g.collapsed])?;
            }
        }
        drop((insert, insert_group));
        all.commit()
    }

    /// Gives this window the tabs of all that are not open any more, pinned ones first. The ids of
    /// their groups are only different from each other.
    pub fn take_tabs(&self, window: u32, is_open: &dyn Fn(u32) -> bool) -> Result<Vec<SavedTab>> {
        let all = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let mut closed = self.windows()?;
        closed.retain(|w| !is_open(*w));
        // Its own come first, if the id was used before, as the others are added to them.
        closed.sort_by_key(|w| *w != window);
        let mut tabs = Vec::new();
        for closed in closed {
            let mut of_window = self.0.prepare(
                "SELECT url, pinned, muted, active, id, name, paint, collapsed
                 FROM tabs LEFT JOIN tab_groups USING (window, place)
                 WHERE window = ?1 ORDER BY place",
            )?;
            for tab in of_window.query_map([closed], |row| {
                let id: Option<i64> = row.get(4)?;
                let group = id.map(|id| -> Result<Group> {
                    let paint: String = row.get(6)?;
                    let paint = Paint::ALL.into_iter().find(|p| p.name() == paint);
                    Ok(Group {
                        // Each window counts for itself.
                        id: u64::from(closed) << 32 | id as u64 & u64::from(u32::MAX),
                        name: row.get(5)?,
                        paint: paint.unwrap_or(Paint::Blue),
                        collapsed: row.get(7)?,
                    })
                });
                Ok(SavedTab {
                    url: row.get(0)?,
                    pinned: row.get(1)?,
                    muted: row.get(2)?,
                    active: row.get(3)?,
                    group: group.transpose()?,
                })
            })? {
                tabs.push(tab?);
            }
            // They belong to this window from now on, so nothing is lost if it ends early.
            for table in ["tab_groups", "tabs"] {
                let sql = format!(
                    "UPDATE {table} SET window = ?2,
                         place = place + (SELECT count(*) FROM tabs WHERE window = ?2)
                     WHERE window = ?1 AND ?1 <> ?2"
                );
                self.0.execute(&sql, [closed, window])?;
            }
        }
        all.commit()?;
        tabs.sort_by_key(|tab| !tab.pinned);
        Ok(tabs)
    }

    /// Forgets the tabs of a window that is closed, unless it is the last one and `keep` is set.
    pub fn end_window(&self, window: u32, keep: bool, is_open: &dyn Fn(u32) -> bool) -> Result<()> {
        if !keep
            || self
                .windows()?
                .into_iter()
                .any(|w| w != window && is_open(w))
        {
            self.save_tabs(window, &[])?;
        }
        Ok(())
    }

    /// How many tabs there are of windows that are not open any more.
    pub fn count_closed(&self, is_open: &dyn Fn(u32) -> bool) -> Result<u32> {
        let mut count = 0;
        for window in self.windows()?.into_iter().filter(|w| !is_open(*w)) {
            count += self.0.query_row(
                "SELECT count(*) FROM tabs WHERE window = ?1",
                [window],
                |row| row.get::<_, u32>(0),
            )?;
        }
        Ok(count)
    }

    /// Forgets the tabs of windows that are not open any more.
    pub fn forget_closed(&self, is_open: &dyn Fn(u32) -> bool) -> Result<()> {
        for window in self.windows()?.into_iter().filter(|w| !is_open(*w)) {
            self.save_tabs(window, &[])?;
        }
        Ok(())
    }

    fn windows(&self) -> Result<Vec<u32>> {
        self.0
            .prepare("SELECT DISTINCT window FROM tabs")?
            .query_map([], |row| row.get(0))?
            .collect()
    }

    /// The last title of this page, empty if it is not in the history.
    pub fn title(&self, url: &str) -> Result<String> {
        self.0
            .query_row("SELECT title FROM pages WHERE url = ?1", [url], |row| {
                row.get(0)
            })
            .optional()
            .map(Option::unwrap_or_default)
    }

    /// The bookmarks in the file where Chrome, Edge and Brave keep theirs, with the folder that each
    /// one is directly in.
    pub fn read_bookmarks(&self, file: &str) -> Result<Vec<Bookmark>> {
        self.0
            .prepare(
                "SELECT value ->> 'url', coalesce(value ->> 'name', ''),
                     CASE WHEN path GLOB '*.children*.children'
                         THEN coalesce(json_extract(?1, substr(path, 1, length(path) - 9) || '.name'), '')
                         ELSE '' END
                 FROM json_tree(?1, '$.roots')
                 WHERE type = 'object' AND value ->> 'type' = 'url'
                     AND value ->> 'url' IS NOT NULL",
            )?
            .query_map([file], |row| {
                Ok(Bookmark {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    folder: row.get(2)?,
                })
            })?
            .collect()
    }

    /// Adds the bookmarks and pages in the file where Firefox keeps both. Returns how many of each
    /// were new.
    pub fn import_firefox(&self, file: &Path) -> Result<(usize, usize)> {
        // Only reads, as Firefox may be running.
        let firefox = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let bookmarks = firefox
            .prepare(
                // Tags are kept as folders with a second bookmark for each page.
                "SELECT page.url, coalesce(mark.title, page.title, ''),
                     iif(folder.guid IN ('menu________', 'toolbar_____', 'unfiled_____', 'mobile______'),
                         '', coalesce(folder.title, ''))
                 FROM moz_bookmarks mark
                 JOIN moz_places page ON page.id = mark.fk
                 JOIN moz_bookmarks folder ON folder.id = mark.parent
                 WHERE mark.type = 1 AND folder.parent NOT IN (
                     SELECT id FROM moz_bookmarks WHERE guid = 'tags________'
                 )
                 ORDER BY folder.guid != 'toolbar_____', folder.id, mark.position",
            )?
            .query_map([], |row| {
                let url: String = row.get(0)?;
                let (title, folder) = (row.get(1)?, row.get(2)?);
                Ok(address::site(&url).map(|url| Bookmark {
                    url: url.into(),
                    title,
                    folder,
                }))
            })?
            .filter_map(Result::transpose)
            .collect::<Result<_>>()?;

        let all = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let count = || {
            self.0
                .query_row("SELECT count(*) FROM main.pages", [], |row| {
                    row.get::<_, u32>(0)
                })
        };
        let before = count()?;
        // In the file also from a private window. Doing it twice counts no visit twice.
        let mut insert = self.0.prepare(
            "INSERT INTO main.pages VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT DO UPDATE SET visits = max(visits, ?3), last = max(last, ?4)",
        )?;
        let mut pages = firefox.prepare(
            "SELECT url, coalesce(title, ''), visit_count, last_visit_date / 1000000
             FROM moz_places
             WHERE visit_count > 0 AND NOT hidden AND last_visit_date IS NOT NULL
                 AND (url LIKE 'https://%' OR url LIKE 'http://%')",
        )?;
        let mut pages = pages.query([])?;
        while let Some(row) = pages.next()? {
            let (url, title): (String, String) = (row.get(0)?, row.get(1)?);
            let (visits, last): (i64, i64) = (row.get(2)?, row.get(3)?);
            insert.execute(params![url, title, visits, last])?;
        }
        let added = count()? - before;
        all.commit()?;
        Ok((self.import(bookmarks)?, added as usize))
    }

    pub fn visit(&self, url: &str, title: &str) -> Result<()> {
        let site = url.starts_with("https://") || url.starts_with("http://");
        if !site || url.starts_with(HOME) {
            return Ok(());
        }
        self.0
            .prepare(
                "INSERT INTO pages (url, title) VALUES (?1, ?2)
                 ON CONFLICT DO UPDATE SET visits = visits + 1, last = unixepoch()",
            )?
            .execute([url, title])?;
        Ok(())
    }

    /// Takes back a visit to an address that turned out not to work.
    pub fn forget(&self, url: &str) -> Result<()> {
        self.0
            .execute("UPDATE pages SET visits = visits - 1 WHERE url = ?1", [url])?;
        self.0
            .execute("DELETE FROM pages WHERE url = ?1 AND visits < 1", [url])?;
        Ok(())
    }

    /// Deletes the pages visited at this time or later, in seconds since 1970, also from the free
    /// space and the log of the file.
    pub fn clear(&self, since: i64) -> Result<()> {
        self.0
            .execute("DELETE FROM pages WHERE last >= ?1", [since])?;
        self.clear_report(since)?;
        self.erase()
    }

    /// Adds blocked requests to the privacy report, all or none, and drops what is too old for it.
    /// Without any it notes that today has data.
    pub fn count(&self, now: i64, blocked: &[Blocked]) -> Result<()> {
        let all = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        self.0.execute(
            "INSERT OR IGNORE INTO blocked (day) VALUES (date(?1, 'unixepoch', 'localtime'))",
            [now],
        )?;
        self.0.execute(
            "INSERT OR IGNORE INTO settings VALUES ('report-salt', hex(randomblob(16)))",
            [],
        )?;
        let salt: String = self.0.query_row(
            "SELECT value FROM settings WHERE name = 'report-salt'",
            [],
            |row| row.get(0),
        )?;
        let mut add = self.0.prepare(
            "INSERT INTO blocked VALUES (date(?1, 'unixepoch', 'localtime'), ?2, ?3, ?4, ?5)
             ON CONFLICT DO UPDATE SET ads = ads + excluded.ads,
                 trackers = trackers + excluded.trackers,
                 bytes = bytes + excluded.bytes,
                 unsized = unsized + excluded.unsized",
        )?;
        let mut add_site = self.0.prepare(
            "INSERT OR IGNORE INTO blocked_sites
             VALUES (date(?1, 'unixepoch', 'localtime'), ?2)",
        )?;
        for b in blocked {
            let bytes = b.bytes.unwrap_or_default() as i64;
            add.execute(params![
                b.at,
                !b.tracker,
                b.tracker,
                bytes,
                b.bytes.is_none()
            ])?;
            add_site.execute(params![b.at, site_id(&salt, &b.site)])?;
        }
        drop((add, add_site));
        for table in ["blocked", "blocked_sites"] {
            let sql = format!(
                "DELETE FROM {table} WHERE day < date(?1, 'unixepoch', 'localtime', '-29 days')"
            );
            self.0.execute(&sql, [now])?;
        }
        all.commit()
    }

    /// The last 30 local days as JSON, today last: the date, ads, trackers, bytes and how many
    /// requests are not in these. They are `null` without data. Also on how many sites that was, in
    /// 30 and in 7 days.
    pub fn report(&self, now: i64) -> Result<String> {
        self.0.query_row(
            "WITH RECURSIVE ago(n) AS (VALUES (29) UNION ALL SELECT n - 1 FROM ago WHERE n > 0),
             days(d, n) AS (
                 SELECT date(?1, 'unixepoch', 'localtime', '-' || n || ' days'), n FROM ago
             )
             SELECT json_object(
                 'days', json((SELECT json_group_array(
                     json_array(d, ads, trackers, bytes, unsized) ORDER BY d
                 ) FROM days LEFT JOIN blocked ON day = d)),
                 'sites', json((SELECT json_object(
                     '30', count(DISTINCT site), '7', count(DISTINCT iif(n < 7, site, NULL))
                 ) FROM days JOIN blocked_sites ON day = d))
             )",
            [now],
            |row| row.get(0),
        )
    }

    /// Deletes the days of the privacy report from the one of this time on, in seconds since 1970. A
    /// day has no parts, so all of the first one goes too.
    pub fn clear_report(&self, since: i64) -> Result<()> {
        for table in ["blocked", "blocked_sites"] {
            let sql =
                format!("DELETE FROM {table} WHERE day >= date(?1, 'unixepoch', 'localtime')");
            self.0.execute(&sql, [since])?;
        }
        Ok(())
    }

    /// Deletes one page.
    pub fn remove(&self, url: &str) -> Result<()> {
        self.0.execute("DELETE FROM pages WHERE url = ?1", [url])?;
        self.erase()
    }

    /// Leaves nothing of deleted pages. Icons say which sites were visited, so they go too, if no
    /// other page or bookmark needs them.
    fn erase(&self) -> Result<()> {
        // '0' comes right after '/', so this finds the addresses that start with the site.
        self.0.execute_batch(
            "WITH starts(start) AS (
                 VALUES ('https://'), ('https://www.'), ('http://'), ('http://www.')
             )
             DELETE FROM icons WHERE NOT EXISTS (
                 SELECT 1 FROM starts JOIN bookmarks
                 ON url >= start || origin || '/' AND url < start || origin || '0'
             ) AND NOT EXISTS (
                 SELECT 1 FROM starts JOIN pages
                 ON url >= start || origin || '/' AND url < start || origin || '0'
             );
             VACUUM;
             PRAGMA wal_checkpoint(TRUNCATE);",
        )
    }

    /// The latest `limit` pages with every word of `text`, as JSON.
    pub fn list(&self, text: &str, limit: u32) -> Result<String> {
        let (words, matches) = words(text);
        let sql = format!(
            "SELECT json_group_array(
                 json_object('url', url, 'title', title, 'last', last) ORDER BY last DESC
             ) FROM (SELECT * FROM pages WHERE {matches} ORDER BY last DESC LIMIT {limit})"
        );
        self.0
            .query_row(&sql, params_from_iter(words), |row| row.get(0))
    }

    /// Returns the id of the new entry.
    pub fn add_download(&self, new: &Transfer) -> Result<i64> {
        self.0.execute(
            "INSERT INTO downloads (url, path, state, received, total) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![new.url, new.path, new.state, new.received, new.total],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn update_download(&self, id: i64, now: &Transfer) -> Result<()> {
        self.0.execute(
            "UPDATE downloads SET path = ?2, state = ?3, received = ?4, total = ?5 WHERE id = ?1",
            params![id, now.path, now.state, now.received, now.total],
        )?;
        Ok(())
    }

    /// The latest first, with their ids.
    pub fn downloads(&self) -> Result<Vec<(i64, Transfer)>> {
        self.0
            .prepare(
                "SELECT id, url, path, state, received, total FROM downloads ORDER BY id DESC",
            )?
            .query_map([], |row| {
                let transfer = Transfer {
                    url: row.get(1)?,
                    path: row.get(2)?,
                    state: row.get(3)?,
                    received: row.get(4)?,
                    total: row.get(5)?,
                };
                Ok((row.get(0)?, transfer))
            })?
            .collect()
    }

    /// Forgets a download. The file stays.
    pub fn remove_download(&self, id: i64) -> Result<()> {
        self.0
            .execute("DELETE FROM downloads WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Keeps the icon of a site, such as `https://example.com`.
    pub fn set_icon(&self, origin: &str, png: &[u8]) -> Result<()> {
        self.0
            .prepare(
                "INSERT INTO icons VALUES (?1, ?2)
                 ON CONFLICT DO UPDATE SET png = excluded.png WHERE png <> excluded.png",
            )?
            .execute(params![site(origin), png])?;
        Ok(())
    }

    pub fn icon(&self, origin: &str) -> Result<Option<Vec<u8>>> {
        self.0
            .query_row(
                // Private windows have none of their own for bookmarks.
                "SELECT png FROM icons WHERE origin = ?1
                 UNION ALL SELECT png FROM main.icons WHERE origin = ?1 LIMIT 1",
                [site(origin)],
                |row| row.get(0),
            )
            .optional()
    }

    /// All bookmarks and the three latest pages as JSON.
    pub fn json(&self) -> Result<String> {
        self.0.query_row(
            "SELECT json_object(
                 'bookmarks', json((SELECT json_group_array(
                     json_object('url', url, 'title', title, 'folder', folder) ORDER BY place
                 ) FROM bookmarks)),
                 'recent', json((SELECT json_group_array(
                     json_object('url', url, 'title', title) ORDER BY last DESC
                 ) FROM (SELECT * FROM pages ORDER BY last DESC LIMIT 3)))
             )",
            [],
            |row| row.get(0),
        )
    }

    pub fn bookmark(&self, url: &str) -> Result<Option<Bookmark>> {
        Ok(self.bookmarks()?.into_iter().find(|b| b.url == url))
    }

    fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        self.0
            .prepare("SELECT url, title, folder FROM bookmarks ORDER BY place")?
            .query_map([], |row| {
                Ok(Bookmark {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    folder: row.get(2)?,
                })
            })?
            .collect()
    }

    /// Saves a bookmark, in place of those with the same address or the address `old`. It goes
    /// before the one with the address `before`, or to the end if there is none. Without `before`
    /// it stays where it was.
    pub fn save(&self, new: Bookmark, old: &str, before: Option<&str>) -> Result<()> {
        self.change(|all| {
            let same = |b: &Bookmark| b.url == old || b.url == new.url;
            let was = all
                .iter()
                .position(|b| b.url == old)
                .or(all.iter().position(same));
            // Without the ones that go.
            let was = was.map(|i| i - all[..i].iter().filter(|b| same(b)).count());
            all.retain(|b| !same(b));
            let to = match before {
                Some(url) => all.iter().position(|b| b.url == url),
                None => was,
            };
            all.insert(to.unwrap_or(all.len()), new);
        })
    }

    /// Adds those whose address is not saved yet. Returns how many.
    pub fn import(&self, new: Vec<Bookmark>) -> Result<usize> {
        self.change(|all| {
            let mut known: HashSet<String> = all.iter().map(|b| b.url.clone()).collect();
            let before = all.len();
            all.extend(new.into_iter().filter(|b| known.insert(b.url.clone())));
            all.len() - before
        })
    }

    pub fn rename(&self, url: &str, title: &str) -> Result<()> {
        self.0.execute(
            "UPDATE bookmarks SET title = ?2 WHERE url = ?1",
            [url, title.trim()],
        )?;
        Ok(())
    }

    pub fn unsave(&self, url: &str) -> Result<()> {
        self.0
            .execute("DELETE FROM bookmarks WHERE url = ?1", [url])?;
        Ok(())
    }

    /// Changes the list of bookmarks as a whole, or not at all. Other windows wait meanwhile.
    fn change<T>(&self, f: impl FnOnce(&mut Vec<Bookmark>) -> T) -> Result<T> {
        let all = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let mut bookmarks = self.bookmarks()?;
        let result = f(&mut bookmarks);
        self.0.execute("DELETE FROM bookmarks", [])?;
        let mut insert = self
            .0
            .prepare("INSERT INTO bookmarks VALUES (?1, ?2, ?3, ?4)")?;
        for (i, b) in bookmarks.iter().enumerate() {
            insert.execute(params![b.url, b.title, b.folder, i as i64])?;
        }
        all.commit()?;
        Ok(result)
    }

    pub fn set_title(&self, url: &str, title: &str) -> Result<()> {
        self.0
            .prepare("UPDATE pages SET title = ?2 WHERE url = ?1")?
            .execute([url, title])?;
        Ok(())
    }

    /// Pages with every word of `text` in the address or title: first those whose site starts with
    /// it, then the most visited. Without words the latest pages.
    // shortcut: reads the whole table and only ignores the case of a-z, use SQLite's FTS5 if typing ever lags
    pub fn search(&self, text: &str) -> Result<Vec<Visited>> {
        let (words, matches) = words(text);
        let order = if words.is_empty() {
            ""
        } else {
            "instr(url, '://' || lower(?1)) OR instr(url, '://www.' || lower(?1)) DESC,
             visits DESC,"
        };
        let sql = format!(
            "SELECT url, title FROM pages WHERE {matches}
             ORDER BY {order} last DESC LIMIT {SUGGESTIONS}"
        );
        self.0
            .prepare(&sql)?
            .query_map(params_from_iter(words), |row| {
                Ok(Visited {
                    url: row.get(0)?,
                    title: row.get(1)?,
                })
            })?
            .collect()
    }

    /// Completes the start of a site's name, from the most visited page or else a popular site.
    /// Returns the whole name and the address to open, which for a whole name is just that.
    pub fn complete(&self, text: &str) -> Result<Option<(String, String)>> {
        let typed = text.to_lowercase();
        let start = typed.strip_prefix("www.").unwrap_or(&typed);
        if start.is_empty() {
            return Ok(None);
        }
        let visited: Option<String> = self
            .0
            .prepare(
                // Ranges, as these use the index. No address has a character after the last one.
                "SELECT url FROM pages
                 WHERE url >= 'https://' || ?1 AND url < 'https://' || ?1 || char(0x10FFFF)
                         AND url NOT LIKE 'https://www.%'
                     OR url >= 'https://www.' || ?1 AND url < 'https://www.' || ?1 || char(0x10FFFF)
                     OR url >= 'http://' || ?1 AND url < 'http://' || ?1 || char(0x10FFFF)
                         AND url NOT LIKE 'http://www.%'
                     OR url >= 'http://www.' || ?1 AND url < 'http://www.' || ?1 || char(0x10FFFF)
                 ORDER BY visits DESC, last DESC LIMIT 1",
            )?
            .query_row([start], |row| row.get(0))
            .optional()?;
        let popular = || POPULAR.iter().find(|name| name.starts_with(start));
        let url = visited.or_else(|| popular().map(|name| format!("https://{name}")));
        Ok(url.and_then(|url| {
            let origin = Url::parse(&url).ok()?.origin().ascii_serialization();
            // No match if the text goes on after the name.
            let rest = site(&origin).strip_prefix(start)?;
            let address = if rest.is_empty() { &typed } else { &origin };
            Some((format!("{text}{rest}"), address.clone()))
        }))
    }
}

/// The name of a site, which icons are saved under. Many sites send example.com to
/// https://www.example.com, so those count as one.
fn site(origin: &str) -> &str {
    let host = origin.split_once("://").map_or(origin, |(_, host)| host);
    host.strip_prefix("www.").unwrap_or(host)
}

/// Tells sites apart in the privacy report without naming them. `salt` is different on each PC.
fn site_id(salt: &str, origin: &str) -> Vec<u8> {
    let id = crate::store::sha256(format!("{salt}{}", site(origin)).as_bytes());
    // Hashing only fails if Windows is broken. Such sites count as one.
    id.unwrap_or_default()[..16].into()
}

/// The words of `text` and the condition for a page to have them all.
fn words(text: &str) -> (Vec<&str>, String) {
    let words: Vec<&str> = text.split_whitespace().collect();
    // LIKE ignores case without making a copy of every address and title.
    let has = |n| {
        let word = format!(r"replace(replace(replace(?{n}, '\', '\\'), '%', '\%'), '_', '\_')");
        let like = format!(r"LIKE '%' || {word} || '%' ESCAPE '\'");
        format!("(url {like} OR title {like}) AND ")
    };
    let all: String = (1..=words.len()).map(has).collect();
    (words, all + "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins_belong_to_one_site() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let (a, b) = ("https://a.example", "https://b.example");
        for (site, name, secret) in [(a, "x", "1"), (a, "y", "2"), (b, "x", "3"), (a, "x", "4")] {
            history.save_login(site, name, secret.as_bytes()).unwrap();
        }
        let names = |site| {
            let logins = history.logins(site).unwrap();
            logins.into_iter().map(|l| l.name).collect::<Vec<_>>()
        };
        assert_eq!(names(Some(a)), ["x", "y"]);
        assert_eq!(names(None).len(), 3);
        assert_eq!(names(Some("https://sub.a.example")), [""; 0]);
        let first = &history.logins(Some(a)).unwrap()[0];
        assert_eq!(history.secret(first.id).unwrap().2, b"4", "replaced");
        history.remove_login(first.id).unwrap();
        assert_eq!(names(Some(a)), ["y"]);
        let year = 31_536_000;
        let now: i64 = history
            .0
            .query_row("SELECT unixepoch()", [], |row| row.get(0))
            .unwrap();
        history.clear_logins(now + year).unwrap();
        assert_eq!(names(None).len(), 2);
        history.clear_logins(0).unwrap();
        assert_eq!(names(None).len(), 0);

        history.never_save(b, true).unwrap();
        assert!(history.never_saves(b).unwrap() && !history.never_saves(a).unwrap());
        history.never_save(b, false).unwrap();
        assert!(!history.never_saves(b).unwrap());
    }

    #[test]
    fn finds_and_ranks_pages() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        for (url, title, visits) in [
            ("https://news.example/rust", "Rust news", 3),
            ("https://www.rust-lang.org/", "Rust", 1),
            ("https://shop.example/100%_off", "Sale", 1),
            ("about:blank", "Rust blank", 9),
        ] {
            for _ in 0..visits {
                history.visit(url, title).unwrap();
            }
        }
        let find = |text| -> Vec<String> {
            let found = history.search(text).unwrap();
            found.into_iter().map(|v| v.url).collect()
        };
        let (news, rust) = ("https://news.example/rust", "https://www.rust-lang.org/");
        assert_eq!(find("RUST"), [rust, news], "the site's own name wins");
        assert_eq!(find("news rust"), [news]);
        assert_eq!(find("example"), [news, "https://shop.example/100%_off"]);
        assert_eq!(find("0%_o").len(), 1, "no wildcards");
        assert!(find("a%b").is_empty() && find("' OR 1").is_empty());
        assert!(find("0__o").is_empty() && find(r"0\%_o").is_empty());
        assert_eq!(find(" ").len(), 3, "the latest pages");

        history.set_title(rust, "Crab").unwrap();
        history.visit(rust, "title of the page before").unwrap();
        assert_eq!(find("crab"), [rust], "visiting again keeps the title");

        history.forget(rust).unwrap();
        assert_eq!(find("crab"), [rust], "it worked before");
        history.forget(rust).unwrap();
        assert!(find("crab").is_empty());
        history.clear(0).unwrap();
        assert!(find("example").is_empty());
    }

    #[test]
    fn completes_sites() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let complete = |text| history.complete(text).unwrap();
        let found = |text: &str, url: &str| Some((text.to_string(), url.to_string()));
        assert_eq!(complete("you"), found("youtube.com", "https://youtube.com"));
        for (url, visits) in [
            ("https://www.young.example/a?to=https://www.zoo.example", 2),
            ("https://youth.example/", 1),
            ("http://localhost:3000/x", 1),
            ("http://www.plain.example/", 1),
        ] {
            for _ in 0..visits {
                history.visit(url, "you").unwrap();
            }
        }
        let young = "https://www.young.example";
        assert_eq!(complete("You"), found("Young.example", young), "visited");
        assert_eq!(complete("www.yo"), found("www.young.example", young));
        assert_eq!(
            complete("yout"),
            found("youth.example", "https://youth.example")
        );
        let whole = found("Youth.example", "youth.example");
        assert_eq!(complete("Youth.example"), whole, "opens what was typed");
        let local = found("localhost:3000", "http://localhost:3000");
        assert_eq!(
            complete("loc"),
            local,
            "opens what was visited, without https"
        );
        let plain = found("plain.example", "http://www.plain.example");
        assert_eq!(complete("pl"), plain);
        for text in ["", "ww", "www.", "zoo", "you are", "youth.example/", "%"] {
            assert_eq!(complete(text), None, "{text}");
        }
    }

    fn mark(n: u32, title: &str) -> Bookmark {
        Bookmark {
            url: format!("https://{n}.example/"),
            title: title.into(),
            folder: String::new(),
        }
    }

    #[test]
    fn bookmarks_keep_their_order() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let titles = || {
            let all = history.bookmarks().unwrap();
            all.into_iter().map(|b| b.title).collect::<String>()
        };
        for (n, title) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
            history.save(mark(n, title), "", None).unwrap();
        }
        assert_eq!(titles(), "abcd");
        history.save(mark(2, "B"), "", None).unwrap();
        assert_eq!(titles(), "aBcd", "the same address again");
        let (one, three) = (mark(1, "").url, mark(3, "").url);
        history.save(mark(3, "C"), &three, Some(&one)).unwrap();
        assert_eq!(titles(), "CaBd", "moved to the front");
        history.save(mark(3, "C"), &three, Some("")).unwrap();
        assert_eq!(titles(), "aBdC", "moved to the end");
        history.save(mark(1, "D"), &mark(4, "").url, None).unwrap();
        assert_eq!(titles(), "BDC", "d got the address of a");
        let new = vec![mark(1, "x"), mark(7, "e"), mark(7, "y")];
        assert_eq!(history.import(new).unwrap(), 1);
        assert_eq!(titles(), "BDCe", "what is saved stays as it is");
        history.unsave(&one).unwrap();
        assert_eq!(titles(), "BCe");
    }

    #[test]
    fn clearing_keeps_bookmarks_and_their_icons() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        history.visit(HOME, "Home").unwrap();
        history.visit("https://9.example/", "Nine").unwrap();
        history.save(mark(1, "One"), "", None).unwrap();
        for n in [1, 9] {
            let site = format!("https://{n}.example");
            history.set_icon(&site, b"old").unwrap();
            history.set_icon(&site, b"new").unwrap();
        }
        assert_eq!(
            history.json().unwrap(),
            r#"{"bookmarks":[{"url":"https://1.example/","title":"One","folder":""}],"recent":[{"url":"https://9.example/","title":"Nine"}]}"#
        );
        history.clear(0).unwrap();
        assert!(history.json().unwrap().ends_with(r#""recent":[]}"#));
        let icon = |n| history.icon(&format!("https://{n}.example")).unwrap();
        assert_eq!(icon(1).as_deref(), Some(&b"new"[..]));
        assert_eq!(icon(9), None);

        // Bookmarked without www, but the site is with it.
        history.set_icon("https://www.1.example", b"www").unwrap();
        history.clear(0).unwrap();
        assert_eq!(icon(1).as_deref(), Some(&b"www"[..]));
    }

    #[test]
    fn reports_the_last_30_days() {
        const DAY: i64 = 86_400;
        // Noon, so that no time zone makes days begin here.
        let now = 20_000 * DAY + DAY / 2;
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let count = |ago: i64, site: &str, tracker, bytes| {
            let at = now - ago * DAY;
            let site = format!("https://{site}.example");
            let new = Blocked {
                at,
                site,
                tracker,
                bytes,
            };
            history.count(at, &[new]).unwrap();
        };
        let sum = |column: &str| -> i64 {
            let sql = format!("SELECT coalesce(sum({column}), 0) FROM blocked");
            history.0.query_row(&sql, [], |row| row.get(0)).unwrap()
        };
        let days = || {
            let json = history.report(now).unwrap();
            let (days, sites) = json.split_once(r#"],"sites":"#).unwrap();
            let days = days.split_once("[[").unwrap().1.trim_end_matches(']');
            let numbers = |day: &str| day.split_once(',').unwrap().1.to_string();
            let days: Vec<_> = days.split("],[").map(numbers).collect();
            (days, sites.trim_end_matches('}').to_string())
        };
        const NONE: &str = "null,null,null,null";

        let (all, sites) = days();
        assert_eq!((all.len(), &*sites), (30, r#"{"30":0,"7":0"#));
        assert!(all.iter().all(|day| day == NONE), "no data is not zero");
        history.count(now, &[]).unwrap();
        assert_eq!(days().0[29], "0,0,0,0", "and zero is data");

        count(30, "old", false, Some(1));
        count(29, "a", false, Some(100_000_000));
        count(7, "b", true, Some(86_300_000));
        count(6, "a", false, None);
        count(0, "a", true, Some(60_000));
        count(0, "www.a", true, Some(40_000));
        let (all, sites) = days();
        assert_eq!(all[0], "1,0,100000000,0", "the first day");
        assert_eq!(all[22], "0,1,86300000,0");
        assert_eq!(all[23], "1,0,0,1", "no estimate");
        assert_eq!(all[24], NONE);
        assert_eq!(all[29], "0,2,100000,0");
        assert_eq!(sites, r#"{"30":2,"7":1"#, "each site once");
        assert_eq!(sum("bytes"), 186_400_000, "the old day is gone");

        let names = "SELECT count(*) FROM blocked_sites WHERE instr(site, 'example')";
        let names: i64 = history.0.query_row(names, [], |row| row.get(0)).unwrap();
        assert_eq!(names, 0, "sites are not named");

        history.clear(now - 7 * DAY + 3600).unwrap();
        let (all, sites) = days();
        assert_eq!((&*all[0], &*all[22]), ("1,0,100000000,0", NONE));
        assert_eq!(sites, r#"{"30":1,"7":0"#);
        history.clear(0).unwrap();
        assert_eq!(sum("ads") + sum("trackers"), 0);
    }

    #[test]
    fn a_failed_count_adds_nothing() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let new = |bytes| Blocked {
            at: 1_000_000,
            site: "https://a.example".into(),
            tracker: false,
            bytes,
        };
        let fail = "CREATE TEMP TRIGGER fail BEFORE INSERT ON blocked_sites
                    BEGIN SELECT raise(ABORT, 'full'); END";
        history.0.execute_batch(fail).unwrap();
        assert!(history.count(1_000_000, &[new(Some(5))]).is_err());
        history.0.execute_batch("DROP TRIGGER fail").unwrap();
        history.count(1_000_000, &[new(Some(5))]).unwrap();
        let json = history.report(1_000_000).unwrap();
        assert!(json.contains(",1,0,5,0]]"), "once: {json}");
    }

    #[test]
    fn clears_from_a_time_on() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        for (n, last) in [(1, 100), (2, 200), (3, 300)] {
            for page in ["a", "b"] {
                let url = format!("https://{n}.example/{page}");
                history.visit(&url, "Page").unwrap();
                history
                    .0
                    .execute(
                        "UPDATE pages SET last = ?1 WHERE url = ?2",
                        params![last, url],
                    )
                    .unwrap();
            }
            let site = format!("https://{n}.example");
            history.set_icon(&site, b"png").unwrap();
        }
        let icons = || {
            [1, 2, 3].map(|n| {
                let site = format!("https://{n}.example");
                history.icon(&site).unwrap().is_some()
            })
        };
        let count = |text, limit| history.list(text, limit).unwrap().matches("url").count();
        assert_eq!(
            (count("", 9), count("", 4), count("2.ex page", 9)),
            (6, 4, 2)
        );
        assert_eq!(history.list("nothing", 9).unwrap(), "[]");
        history.clear(200).unwrap();
        assert_eq!(count("", 9), 2);
        assert_eq!(icons(), [true, false, false]);
        history.remove("https://1.example/a").unwrap();
        assert_eq!((count("", 9), icons()[0]), (1, true), "another page has it");
        history.remove("https://1.example/b").unwrap();
        assert!(!icons()[0]);
    }

    #[test]
    fn reopens_the_tabs_of_closed_windows() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let tab = |url: &str, pinned| SavedTab {
            url: url.into(),
            pinned,
            muted: false,
            active: url == "b",
            group: None,
        };
        let urls = |tabs: Vec<SavedTab>| tabs.into_iter().map(|t| t.url).collect::<String>();
        history.save_tabs(1, &[tab("x", false)]).unwrap();
        history
            .save_tabs(1, &[tab("a", true), tab("b", false)])
            .unwrap();
        history.save_tabs(2, &[tab("c", true)]).unwrap();
        history.save_tabs(3, &[tab("d", false)]).unwrap();

        history.end_window(3, true, &|w| w == 1).unwrap();
        let take = |window, open| history.take_tabs(window, &|w| w == open).unwrap();
        assert_eq!(urls(take(4, 1)), "c", "1 is open and 3 was closed before");
        assert_eq!(urls(take(5, 0)), "acb", "pinned ones first");
        assert_eq!(urls(take(6, 5)), "", "5 has them now");
        history.end_window(5, true, &|_| false).unwrap();
        assert_eq!(urls(take(5, 0)), "acb", "also if the id is used again");
        assert_eq!(history.count_closed(&|w| w == 5).unwrap(), 0);
        assert_eq!(history.count_closed(&|_| false).unwrap(), 3);
        history.forget_closed(&|_| false).unwrap();
        assert_eq!(urls(take(7, 0)), "");
        history.save_tabs(7, &[tab("e", false)]).unwrap();
        history.end_window(7, false, &|_| false).unwrap();
        assert_eq!(urls(take(8, 0)), "", "closed without wanting them back");
    }

    #[test]
    fn keeps_the_groups_of_tabs() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let tab = |url: &str, group: Option<(u64, bool)>| SavedTab {
            url: url.into(),
            pinned: url == "p",
            muted: false,
            active: false,
            group: group.map(|(id, collapsed)| Group {
                id,
                name: "Work".into(),
                paint: Paint::Rose,
                collapsed,
            }),
        };
        let first = [tab("a", None), tab("b", Some((7, true)))];
        let second = [tab("p", None), tab("c", Some((7, false))), tab("d", None)];
        history.save_tabs(1, &first).unwrap();
        history.save_tabs(2, &second).unwrap();
        let tabs = history.take_tabs(3, &|_| false).unwrap();
        let urls: String = tabs.iter().map(|t| &*t.url).collect();
        assert_eq!(urls, "pabcd");
        let groups: Vec<_> = tabs.iter().map(|t| t.group.as_ref()).collect();
        let [None, None, Some(b), Some(c), None] = groups[..] else {
            panic!("{groups:?}");
        };
        assert_eq!(
            (&*b.name, b.paint, b.collapsed),
            ("Work", Paint::Rose, true)
        );
        assert!(!c.collapsed && b.id != c.id, "one of each window");
        history.save_tabs(3, &[tab("a", None)]).unwrap();
        let tabs = history.take_tabs(4, &|_| false).unwrap();
        assert_eq!(tabs[0].group, None, "nothing is left of the old ones");
    }

    #[test]
    fn reads_bookmarks_of_other_browsers() {
        let history = History::open(Path::new(":memory:"), false).unwrap();
        let file = r#"{"roots": {
            "bookmark_bar": {"type": "folder", "name": "Bar", "children": [
                {"type": "url", "name": "One", "url": "https://1.example/"},
                {"type": "folder", "name": "News", "children": [
                    {"type": "url", "name": "Two", "url": "https://2.example/"},
                    {"type": "folder", "name": "\"Deep\"", "children": [
                        {"type": "url", "url": "https://3.example/"}]}]}]},
            "other": {"type": "folder", "name": "Other", "children": []}}, "version": 1}"#;
        let found = history.read_bookmarks(file).unwrap();
        let found: Vec<_> = found.iter().map(|b| (&*b.title, &*b.folder)).collect();
        assert_eq!(found, [("One", ""), ("Two", "News"), ("", "\"Deep\"")]);
        assert!(history.read_bookmarks("not JSON").is_err());
    }

    #[test]
    fn takes_bookmarks_and_pages_from_firefox() {
        let file = std::env::temp_dir().join(format!("rust-browser-places-{}", std::process::id()));
        let firefox = Connection::open(&file).unwrap();
        firefox
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url, title, visit_count, hidden, last_visit_date);
                 CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type, fk, parent, position, title, guid);
                 INSERT INTO moz_places VALUES
                     (1, 'https://1.example/', 'One', 5, 0, 2000000000),
                     (2, 'https://2.example/', NULL, 1, 0, 3000000000),
                     (3, 'https://frame.example/', 'Frame', 1, 1, 3000000000),
                     (4, 'https://never.example/', 'Never', 0, 0, NULL),
                     (5, 'about:config', 'Config', 2, 0, 3000000000),
                     (6, 'place:sort=8', NULL, 0, 0, NULL);
                 INSERT INTO moz_bookmarks VALUES
                     (1, 2, NULL, 0, 0, '', 'root________'),
                     (2, 2, NULL, 1, 0, 'menu', 'menu________'),
                     (3, 2, NULL, 1, 1, 'toolbar', 'toolbar_____'),
                     (4, 2, NULL, 1, 2, 'tags', 'tags________'),
                     (5, 2, NULL, 2, 0, 'News', 'a'),
                     (6, 2, NULL, 4, 0, 'a tag', 'b'),
                     (7, 1, 4, 5, 0, 'In news', 'c'),
                     (8, 1, 2, 3, 1, 'Second', 'd'),
                     (9, 1, 1, 3, 0, NULL, 'e'),
                     (10, 1, 1, 6, 0, NULL, 'f'),
                     (11, 1, 6, 3, 2, 'Most visited', 'g');",
            )
            .unwrap();
        let history = History::open(Path::new(":memory:"), false).unwrap();
        history.visit("https://1.example/", "Mine").unwrap();
        // `firefox` is still open, like when it is running.
        assert_eq!(history.import_firefox(&file).unwrap(), (3, 1));
        assert_eq!(history.import_firefox(&file).unwrap(), (0, 0));
        let marks = history.bookmarks().unwrap();
        let marks: Vec<_> = marks.iter().map(|b| (&*b.title, &*b.folder)).collect();
        assert_eq!(marks, [("One", ""), ("Second", ""), ("In news", "News")]);
        let page = |url: &str| -> (String, i64, bool) {
            let sql = "SELECT title, visits, last > 3000 FROM pages WHERE url = ?1";
            let get = |row: &rusqlite::Row| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
            history.0.query_row(sql, [url], get).unwrap()
        };
        assert_eq!(page("https://1.example/"), ("Mine".into(), 5, true));
        assert_eq!(page("https://2.example/"), (String::new(), 1, false));
        drop(firefox);
        std::fs::remove_file(&file).unwrap();
        assert!(history.import_firefox(&file).is_err());
        assert!(!file.exists(), "only reads");
    }

    #[test]
    fn only_a_new_profile_starts_with_the_setup() {
        let file = std::env::temp_dir().join(format!("rust-browser-setup-{}", std::process::id()));
        let due = || {
            let history = History::open(&file, false).unwrap();
            history.settings().unwrap().is("setup", "due")
        };
        assert!(due() && due(), "until it is done");
        // As in a profile from before there was a setup.
        let db = Connection::open(&file).unwrap();
        db.execute("DELETE FROM settings", []).unwrap();
        drop(db);
        assert!(!due());
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", file.display()));
        }
    }

    #[test]
    fn private_windows_leave_nothing_in_the_file() {
        let file = std::env::temp_dir().join(format!("rust-browser-{}.db", std::process::id()));
        let normal = History::open(&file, false).unwrap();
        normal.visit("https://1.example/", "One").unwrap();
        normal.set_icon("https://1.example", b"1").unwrap();
        let private = History::open(&file, true).unwrap();
        assert!(private.search("").unwrap().is_empty(), "nor see the others");
        private.visit("https://2.example/", "Two").unwrap();
        private.set_icon("https://2.example", b"2").unwrap();
        let transfer = Transfer {
            url: "https://2.example/f".into(),
            path: "f".into(),
            state: "done".into(),
            received: 1,
            total: 1,
        };
        private.add_download(&transfer).unwrap();
        let blocked = Blocked {
            at: 1_000_000,
            site: "https://1.example".into(),
            tracker: true,
            bytes: None,
        };
        normal.count(1_000_000, &[blocked]).unwrap();
        let report = |history: &History| history.report(1_000_000).unwrap();
        assert!(report(&private).ends_with(r#"{"30":0,"7":0}}"#));
        private.save(mark(3, "Kept"), "", None).unwrap();
        private.set("theme", "dark").unwrap();
        assert_eq!(private.search("two").unwrap().len(), 1);
        assert!(private.icon("https://1.example").unwrap().is_some());

        assert!(normal.search("two").unwrap().is_empty());
        assert!(normal.icon("https://2.example").unwrap().is_none());
        assert!(normal.downloads().unwrap().is_empty());
        assert_eq!(normal.bookmarks().unwrap().len(), 1);
        assert!(normal.settings().unwrap().is("theme", "dark"));
        private.clear(0).unwrap();
        assert_eq!(
            normal.search("one").unwrap().len(),
            1,
            "clears only its own"
        );
        assert!(report(&normal).ends_with(r#"{"30":1,"7":1}}"#));
        drop((normal, private));
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", file.display()));
        }
    }
}
