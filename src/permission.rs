//! What sites may ask for, and the answers.

use url::Url;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Permission {
    Camera,
    Microphone,
    Location,
    Notifications,
    Clipboard,
    Downloads,
}

impl Permission {
    pub const ALL: [Self; 6] = [
        Self::Camera,
        Self::Microphone,
        Self::Location,
        Self::Notifications,
        Self::Clipboard,
        Self::Downloads,
    ];

    /// Also the name of the setting for all sites.
    pub fn id(self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Location => "location",
            Self::Notifications => "notifications",
            Self::Clipboard => "clipboard",
            Self::Downloads => "downloads",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Camera => "Camera",
            Self::Microphone => "Microphone",
            Self::Location => "Location",
            Self::Notifications => "Notifications",
            Self::Clipboard => "Clipboard",
            Self::Downloads => "Several downloads",
        }
    }

    /// What a site wants, after its address.
    pub fn wish(self) -> &'static str {
        match self {
            Self::Camera => "wants to use your camera",
            Self::Microphone => "wants to use your microphone",
            Self::Location => "wants to know your location",
            Self::Notifications => "wants to show notifications",
            Self::Clipboard => "wants to read what you copied",
            Self::Downloads => "wants to download several files",
        }
    }

    /// A character of the Windows icon font.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Camera => "\u{e722}",
            Self::Microphone => "\u{e720}",
            Self::Location => "\u{e707}",
            Self::Notifications => "\u{ea8f}",
            Self::Clipboard => "\u{e77f}",
            Self::Downloads => "\u{e896}",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access {
    Ask,
    Allow,
    Block,
}

impl Access {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Allow, Self::Block];

    pub fn id(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Allow => "allow",
            Self::Block => "block",
        }
    }
}

/// An answer that is kept for a site.
#[derive(Clone, Debug, PartialEq)]
pub struct Exception {
    pub permission: Permission,
    /// Such as `https://example.com`.
    pub site: String,
    pub access: Access,
}

/// Replaces the answer for a site, or removes it for `Ask`.
pub fn keep(all: &mut Vec<Exception>, new: Exception) {
    all.retain(|e| (e.permission, &e.site) != (new.permission, &new.site));
    if new.access != Access::Ask {
        all.push(new);
    }
}

/// The site that the page at this address belongs to.
pub fn site(url: &str) -> Option<String> {
    Some(crate::address::site(url)?.origin().ascii_serialization())
}

/// Whether others can neither read nor change what goes to a server on this very PC.
pub fn is_local(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| match url.host() {
        Some(url::Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_answer_for_each_site() {
        let new = |site: &str, permission, access| Exception {
            permission,
            site: site.into(),
            access,
        };
        let mut all = Vec::new();
        keep(&mut all, new("a", Permission::Camera, Access::Allow));
        keep(&mut all, new("a", Permission::Location, Access::Block));
        keep(&mut all, new("b", Permission::Camera, Access::Allow));
        keep(&mut all, new("a", Permission::Camera, Access::Block));
        assert_eq!(all.len(), 3);
        assert_eq!(all[2], new("a", Permission::Camera, Access::Block));
        keep(&mut all, new("a", Permission::Camera, Access::Ask));
        assert_eq!(all.len(), 2, "back to asking");
    }

    #[test]
    fn sites() {
        assert_eq!(
            site("https://a.example:444/x?y").as_deref(),
            Some("https://a.example:444")
        );
        assert_eq!(site(crate::address::HOME), None);
        assert!(is_local("http://localhost:3000/") && is_local("http://127.0.0.1/"));
        assert!(!is_local("http://localhost.example/") && !is_local("http://10.0.0.1/"));
    }
}
