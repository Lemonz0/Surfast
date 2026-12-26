//! Saved passwords: when to offer to save one and to fill it in. `history` keeps them encrypted.

use std::time::{Duration, Instant};

use rust_glass::Context;
use url::form_urlencoded;

use crate::{
    Browser, Wait,
    engine::PageEvent,
    permission::{is_local, site},
    report, system,
};

/// How long a login may take until the password field is gone, in seconds.
const LOGIN_TAKES: f64 = 30.0;
/// How often to look for that.
const LOOK_AGAIN: f64 = 2.0;
/// An offer to save stays while a login goes through several pages, for so many seconds.
const OFFER_STAYS: f64 = 10.0;
/// How long the page may take to get what the identity check was for.
const GRANTED: Duration = Duration::from_secs(10);

/// What a page did with a login form. Pages can make this up, but only for their own site.
pub enum Form {
    /// The keyboard went to an empty field.
    Field,
    /// The user types it.
    Typed,
    /// Only a name was sent, as the password is asked for next.
    Name(String),
    Sent {
        name: String,
        password: String,
    },
}

impl Form {
    /// Reads a message from login.js.
    pub fn read(message: &str) -> Option<Self> {
        let (kind, fields) = message.split_once('?')?;
        let field = |name| {
            let mut all = form_urlencoded::parse(fields.as_bytes());
            let value = all.find(|(key, _)| key == name)?.1.into_owned();
            // Nobody has longer ones, so this is not a login.
            (value.len() <= 1000).then_some(value)
        };
        Some(match kind {
            "field" => Self::Field,
            "typed" => Self::Typed,
            "name" => Self::Name(field("name")?),
            "login" => Self::Sent {
                name: field("name")?,
                password: field("password").filter(|p| !p.is_empty())?,
            },
            _ => return None,
        })
    }
}

pub struct Login {
    pub site: String,
    pub name: String,
    pub password: String,
}

/// Reads the CSV file that Firefox, Chrome, Edge and Brave export passwords to. Also returns how many
/// could not be used, as they have no site or password. `None` if it is another file.
pub fn read_export(file: &str) -> Option<(Vec<Login>, usize)> {
    let mut rows = csv(file).into_iter();
    let names = rows.next()?;
    let column = |name| names.iter().position(|n| n == name);
    let columns = [column("url")?, column("username")?, column("password")?];
    let (mut logins, mut skipped) = (Vec::new(), 0);
    for row in rows.filter(|row| row.iter().any(|cell| !cell.is_empty())) {
        let [url, name, password] = columns.map(|i| row.get(i).cloned().unwrap_or_default());
        match site(&url) {
            Some(site) if !password.is_empty() => logins.push(Login {
                site,
                name,
                password,
            }),
            _ => skipped += 1,
        }
    }
    Some((logins, skipped))
}

/// The cells of each row. A cell in quotes can have commas, line breaks and doubled quotes.
fn csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let (mut row, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted => match chars.next_if_eq(&'"') {
                Some(quote) => cell.push(quote),
                None => quoted = false,
            },
            c if quoted => cell.push(c),
            '"' if cell.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows
}

/// Logins that were just sent.
#[derive(Default)]
pub struct Sent {
    /// With their tab, when to look whether they worked, and when to give up.
    logins: Vec<(u64, Login, f64, f64)>,
    /// The name that a tab sent before the password, and to which site.
    names: Vec<(u64, String, String)>,
    /// Tabs where nothing should be filled in until they show another page.
    pub quiet: Vec<u64>,
}

/// The password that the passwords page asked for, and how the identity check went.
pub struct Grant {
    pub id: i64,
    /// Copies it instead of showing it.
    pub copy: bool,
    /// `None` until the check is done.
    pub result: Option<(Instant, Result<(), String>)>,
}

impl Grant {
    /// Whether the password may be used now. `None` while the check goes on.
    pub fn allows(&self) -> Option<Result<(), String>> {
        let (at, result) = self.result.as_ref()?;
        Some(if at.elapsed() < GRANTED {
            result.clone()
        } else {
            Err("That took too long.".into())
        })
    }
}

impl Browser {
    /// Follows what the page of a tab does with a login form.
    pub(crate) fn on_form(&mut self, ctx: &Context, tab: u64, site: String, form: Form) {
        // Others could read the password on the way.
        if !site.starts_with("https://") && !is_local(&site) {
            return;
        }
        match form {
            Form::Field => self.offer_to_fill(tab, site),
            Form::Typed => self.remove_fill(tab),
            Form::Name(name) => {
                self.sent.names.retain(|(id, ..)| *id != tab);
                self.sent.names.push((tab, site, name));
            }
            Form::Sent { mut name, password } => {
                let before = self.sent.names.iter();
                let mut before = before.filter(|(id, from, _)| *id == tab && *from == site);
                if let (true, Some((.., earlier))) = (name.is_empty(), before.next()) {
                    name.clone_from(earlier);
                }
                if self.private() || !self.is("passwords", "on") {
                    return;
                }
                let login = Login {
                    site,
                    name,
                    password,
                };
                self.sent.logins.retain(|(id, ..)| *id != tab);
                let (look, end) = (ctx.time + LOOK_AGAIN, ctx.time + LOGIN_TAKES);
                self.sent.logins.push((tab, login, look, end));
            }
        }
    }

    fn remove_fill(&mut self, tab: u64) {
        self.asking
            .retain(|(_, id, wait)| *id != tab || !matches!(wait, Wait::Fill { .. }));
    }

    fn offer_to_fill(&mut self, tab: u64, site: String) {
        self.remove_fill(tab);
        let history = self.shared.history.get();
        let found = history.and_then(|h| report(h.logins(Some(&site))));
        let logins: Vec<_> = found
            .unwrap_or_default()
            .into_iter()
            .map(|login| (login.id, login.name))
            .collect();
        if !logins.is_empty() && !self.sent.quiet.contains(&tab) {
            self.wait_for_answer(tab, Wait::Fill { site, logins });
        }
    }

    /// Looks whether logins worked, which is when their page has no password field any more.
    pub(crate) fn check_logins(&mut self, ctx: &mut Context, loaded: Option<u64>) {
        self.sent.logins.retain(|(.., end)| ctx.time < *end);
        for i in 0..self.sent.logins.len() {
            let (tab, _, look, _) = &mut self.sent.logins[i];
            if ctx.time >= *look || loaded == Some(*tab) {
                *look = ctx.time + LOOK_AGAIN;
                let tab = *tab;
                if let Some(page) = self.page(tab) {
                    report(page.asks_for_password(self.on_event(ctx, tab)));
                }
            }
            let wait = self.sent.logins[i].2 - ctx.time;
            ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.0)));
        }
    }

    /// Offers to save the login that a tab has sent, as it seems to have worked.
    pub(crate) fn offer_to_save(&mut self, ctx: &Context, tab: u64) {
        let (Some(i), Some(history)) = (
            self.sent.logins.iter().position(|(id, ..)| *id == tab),
            self.shared.history.get(),
        ) else {
            return;
        };
        let (_, login, ..) = self.sent.logins.remove(i);
        if report(history.never_saves(&login.site)).unwrap_or(true) {
            return;
        }
        let saved = report(history.logins(Some(&login.site))).unwrap_or_default();
        let saved = saved.into_iter().find(|s| s.name == login.name);
        let known = saved.as_ref().and_then(|s| self.password(s.id));
        if known.is_some_and(|(_, _, password)| password == login.password) {
            return;
        }
        self.asking
            .retain(|(_, id, wait)| *id != tab || !matches!(wait, Wait::Save { .. }));
        let wait = Wait::Save {
            login,
            replaces: saved.is_some(),
            until: ctx.time + OFFER_STAYS,
        };
        self.wait_for_answer(tab, wait);
    }

    /// The site, name and password of a saved login.
    fn password(&self, id: i64) -> Option<(String, String, String)> {
        let (site, name, secret) = report(self.shared.history.get()?.secret(id))?;
        let password = report(system::unprotect(&secret, &site))?;
        Some((site, name, password))
    }

    pub(crate) fn save_login(&self, login: &Login) {
        if let Some(history) = self.shared.history.get()
            && let Some(secret) = report(system::protect(&login.password, &login.site))
        {
            report(history.save_login(&login.site, &login.name, &secret));
        }
    }

    /// Fills in a saved login, if the active tab still shows its site.
    pub(crate) fn fill(&self, id: i64) {
        let Some((from, name, password)) = self.password(id) else {
            return;
        };
        if let Some(page) = &self.pages[self.active]
            && site(&self.info[self.active].url).as_ref() == Some(&from)
        {
            report(page.fill([&from, &name, &password]));
            if let Some(history) = self.shared.history.get() {
                report(history.use_login(id));
            }
        }
    }

    /// Lets Windows check who is there before a password is shown or copied.
    pub(crate) fn verify(&self, ctx: &Context, id: i64) {
        let Some(window) = self.window() else { return };
        let (sender, waker) = (self.verified.0.clone(), ctx.waker());
        system::verify(window, move |result| {
            // The window may be closed by now.
            let _ = sender.send((id, result));
            if let Some(waker) = waker {
                waker.wake();
            }
        });
    }

    pub(crate) fn use_verified(&self, id: i64, mut result: Result<(), String>) {
        let mut grant = self.shared.grant.borrow_mut();
        let Some(grant) = grant.as_mut().filter(|g| g.id == id) else {
            return;
        };
        if grant.copy && result.is_ok() {
            let copied =
                self.password(id)
                    .zip(self.window())
                    .and_then(|((_, _, password), window)| {
                        report(system::copy_secret(window, &password))
                    });
            result = copied.ok_or("It could not be copied.".into());
        }
        grant.result = Some((Instant::now(), result));
    }

    /// Whether this event is about a login. Then it was handled.
    pub(crate) fn login_event(
        &mut self,
        ctx: &Context,
        tab: u64,
        event: PageEvent,
    ) -> Option<PageEvent> {
        match event {
            PageEvent::Form(site, form) => self.on_form(ctx, tab, site, form),
            PageEvent::AsksForPassword(false) => self.offer_to_save(ctx, tab),
            PageEvent::AsksForPassword(true) => {}
            event => return Some(event),
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_messages_of_pages() {
        let sent = |message| match Form::read(message) {
            Some(Form::Sent { name, password }) => Some((name, password)),
            _ => None,
        };
        let expected = ("a b".to_string(), "x&y=?\u{fc}".to_string());
        let message = "login?name=a+b&password=x%26y%3D%3F%C3%BC";
        assert_eq!(sent(message), Some(expected));
        assert_eq!(sent("login?name=a&password="), None);
        assert_eq!(sent("login?name=a"), None);
        assert_eq!(
            sent(&format!("login?name=a&password={}", "x".repeat(1001))),
            None
        );
        assert!(matches!(Form::read("field?"), Some(Form::Field)));
        assert!(Form::read("call").is_none() && Form::read("else?").is_none());
    }

    #[test]
    fn reads_exported_passwords() {
        let read = |file| {
            let (logins, skipped) = read_export(file)?;
            let logins = logins.into_iter().map(|l| [l.site, l.name, l.password]);
            Some((logins.collect::<Vec<_>>(), skipped))
        };
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\"\r\n\
            \"https://a.example\",\"ann\",\"x,\"\"y\"\"\nz\",\"\"\r\n\
            \"chrome://FirefoxAccounts\",\"ann\",\"key\",\r\n\
            \"https://b.example\",\"\",\"\"\"\",\r\n";
        let expected = vec![
            ["https://a.example", "ann", "x,\"y\"\nz"].map(String::from),
            ["https://b.example", "", "\""].map(String::from),
        ];
        assert_eq!(read(firefox), Some((expected, 1)));
        let chrome = "name,url,username,password,note\na,https://a.example/login?x,ann,p\"q,\nb,https://b.example,bob,,";
        let expected = vec![["https://a.example", "ann", "p\"q"].map(String::from)];
        assert_eq!(read(chrome), Some((expected, 1)));
        assert_eq!(read(""), None);
        assert_eq!(read("<html>, a page"), None);
    }

    #[test]
    fn a_grant_needs_the_check() {
        let mut grant = Grant {
            id: 1,
            copy: false,
            result: None,
        };
        assert_eq!(grant.allows(), None);
        grant.result = Some((Instant::now(), Err("No.".into())));
        assert_eq!(grant.allows(), Some(Err("No.".into())));
        grant.result = Some((Instant::now(), Ok(())));
        assert_eq!(grant.allows(), Some(Ok(())));
        let Some(earlier) = Instant::now().checked_sub(GRANTED) else {
            return;
        };
        grant.result = Some((earlier, Ok(())));
        assert!(grant.allows().unwrap().is_err(), "too late");
    }
}
