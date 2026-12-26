//! What can be chosen on the settings page. `history` keeps it.

use std::collections::BTreeMap;

use crate::{address::ENGINES, weather};

/// The settings that are a list of sites, see [`Settings::lists`].
const SITES: [&str; 2] = ["awake", "ads-allowed"];
/// Where the weather on Home is for, see [`weather::check`]. Empty for no weather.
const PLACE: &str = "place";

/// Each setting with its values, the first one being what it is without a choice.
const CHOICES: [(&str, &[&str]); 26] = [
    // Whether to start with the setup page, which is until it was finished or skipped once.
    ("setup", &["due", "done"]),
    ("startup", &["new", "restore"]),
    ("ask", &["off", "on"]),
    (
        "theme",
        &[
            "system",
            "light",
            "dark",
            "dusk",
            "evergreen",
            "atlantic",
            "merlot",
            "sandstone",
            "sage",
        ],
    ),
    // How tinted the glass of menus is, in percent.
    (
        "glass",
        &[
            "50", "0", "10", "20", "30", "40", "60", "70", "80", "90", "100",
        ],
    ),
    (
        "zoom",
        &[
            "100", "50", "67", "75", "80", "90", "110", "125", "150", "175", "200",
        ],
    ),
    ("favorites", &["on", "off"]),
    ("report", &["on", "off"]),
    ("recent", &["on", "off"]),
    // How many days the privacy report is about.
    ("report-days", &["30", "7"]),
    ("suggestions", &["on", "off"]),
    ("ads", &["block", "allow"]),
    ("tracking", &["balanced", "off", "basic", "strict"]),
    ("popups", &["block", "allow"]),
    // Whether to offer to save them, and whether the engine remembers other forms.
    ("passwords", &["on", "off"]),
    ("autofill", &["on", "off"]),
    ("extension-updates", &["on", "off"]),
    // Minutes.
    ("sleep", &["1", "5", "15", "60", "never"]),
    ("motion", &["system", "reduce"]),
    // For sites without an answer of their own, by `Permission::id`.
    ("camera", &["ask", "block"]),
    ("microphone", &["ask", "block"]),
    ("location", &["ask", "block"]),
    ("notifications", &["ask", "block"]),
    ("clipboard", &["ask", "block"]),
    ("downloads", &["ask", "block"]),
    (
        "search",
        &[ENGINES[0].id, ENGINES[1].id, ENGINES[2].id, ENGINES[3].id],
    ),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings(pub BTreeMap<String, String>);

impl Settings {
    /// Empty for those that are not a choice and were never set.
    pub fn get(&self, name: &str) -> &str {
        let choice = CHOICES.iter().find(|(n, _)| *n == name);
        self.0
            .get(name)
            .map_or(choice.map_or("", |(_, values)| values[0]), |v| v)
    }

    pub fn is(&self, name: &str, value: &str) -> bool {
        self.get(name) == value
    }

    /// All choices, the lists of sites and the place.
    pub fn all(&self) -> impl Iterator<Item = (&str, &str)> {
        let names = CHOICES.iter().map(|(name, _)| *name).chain(SITES);
        let names = names.chain([PLACE]);
        names.map(|name| (name, self.get(name)))
    }

    /// How long a tab stays awake in the background, in seconds. `None` for ever.
    pub fn sleep_after(&self) -> Option<f64> {
        self.get("sleep").parse().ok().map(|m: f64| m * 60.0)
    }

    /// Whether this site, or one it belongs to, is in the list `name`.
    pub fn lists(&self, name: &str, host: &str) -> bool {
        self.get(name).lines().any(|site| covers(site, host))
    }

    /// The list `name` with this site, or without all that cover it.
    pub fn change_list(&self, name: &str, host: &str, add: bool) -> String {
        let mut sites: Vec<_> = self.get(name).lines().collect();
        sites.retain(|site| !covers(site, host));
        if add {
            sites.push(host.strip_prefix("www.").unwrap_or(host));
        }
        sites.join("\n")
    }

    /// How tinted the glass of menus is, from 0 to 1.
    pub fn glass(&self) -> f32 {
        self.get("glass").parse().map_or(0.5, |g: f32| g / 100.0)
    }

    /// The default zoom as a factor.
    pub fn zoom(&self) -> f64 {
        self.get("zoom").parse().map_or(1.0, |z: f64| z / 100.0)
    }
}

/// Whether `host` is this site or belongs to it.
fn covers(site: &str, host: &str) -> bool {
    let rest = host.strip_suffix(site);
    rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// What to keep for this value from the settings page. `None` if there is no such choice.
pub fn check(name: &str, value: &str) -> Option<String> {
    if SITES.contains(&name) {
        let hosts = value.split([',', '\n', ' ']).filter_map(|site| {
            let url = crate::address::site(site)?;
            let host = url.host_str()?;
            Some(host.strip_prefix("www.").unwrap_or(host).to_string())
        });
        return Some(hosts.collect::<Vec<_>>().join("\n"));
    }
    if name == PLACE {
        return weather::check(value);
    }
    let (_, values) = CHOICES.iter().find(|(n, _)| *n == name)?;
    values.contains(&value).then(|| value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_keeps_what_can_be_chosen() {
        assert_eq!(check("theme", "dark").as_deref(), Some("dark"));
        assert_eq!(check("theme", "dusk").as_deref(), Some("dusk"));
        assert_eq!(check("theme", "pink"), None);
        assert_eq!(check("folder", "C:\\"), None, "only the browser sets it");
        assert_eq!(check("glass", "30").as_deref(), Some("30"));
        assert_eq!(check("glass", "101"), None);
        let awake = check("awake", "https://www.a.example/x\n\nb.example, nothing").unwrap();
        assert_eq!(awake, "a.example\nb.example");

        let mut settings = Settings::default();
        assert!(
            settings.is("setup", "due"),
            "also in a profile from before it"
        );
        assert_eq!((settings.sleep_after(), settings.zoom()), (Some(60.0), 1.0));
        assert_eq!(settings.glass(), 0.5);
        settings.0.insert("glass".into(), "100".into());
        assert_eq!(settings.glass(), 1.0);
        assert!(!settings.lists("awake", "a.example"));
        settings.0.insert("awake".into(), awake);
        settings.0.insert("sleep".into(), "never".into());
        assert_eq!(settings.sleep_after(), None);
        assert!(settings.lists("awake", "a.example") && settings.lists("awake", "m.b.example"));
        assert!(!settings.lists("awake", "nota.example"));
        let list = settings.change_list("awake", "m.b.example", false);
        assert_eq!(list, "a.example", "also the one above it");
        let list = settings.change_list("awake", "www.c.example", true);
        assert_eq!(list, "a.example\nb.example\nc.example");
    }
}
