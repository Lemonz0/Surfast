use url::{Host, Url};

/// Where the browser's own pages are, see `home`. The new tab page is right there. No https address, as
/// extensions may use those of all sites.
pub const HOME: &str = "rust-browser://browser/";

pub struct SearchEngine {
    pub id: &'static str,
    pub name: &'static str,
    /// Takes the text as `q`.
    url: &'static str,
}

/// The first one is used without a choice.
pub const ENGINES: [SearchEngine; 4] = [
    SearchEngine {
        id: "duckduckgo",
        name: "DuckDuckGo",
        url: "https://duckduckgo.com/",
    },
    SearchEngine {
        id: "google",
        name: "Google",
        url: "https://www.google.com/search",
    },
    SearchEngine {
        id: "bing",
        name: "Bing",
        url: "https://www.bing.com/search",
    },
    SearchEngine {
        id: "brave",
        name: "Brave Search",
        url: "https://search.brave.com/search",
    },
];

/// Sites that are completed while typing, even if they were never visited. The first match wins.
pub const POPULAR: [&str; 24] = [
    "youtube.com",
    "google.com",
    "gmail.com",
    "facebook.com",
    "instagram.com",
    "whatsapp.com",
    "wikipedia.org",
    "reddit.com",
    "amazon.com",
    "netflix.com",
    "twitch.tv",
    "twitter.com",
    "tiktok.com",
    "github.com",
    "linkedin.com",
    "spotify.com",
    "stackoverflow.com",
    "discord.com",
    "chatgpt.com",
    "claude.ai",
    "ebay.com",
    "paypal.com",
    "pinterest.com",
    "microsoft.com",
];

pub fn engine(id: &str) -> &'static SearchEngine {
    let found = ENGINES.iter().find(|e| e.id == id);
    found.unwrap_or(&ENGINES[0])
}

pub fn is_new_tab(url: &str) -> bool {
    url == HOME || url == "about:blank"
}

/// The address of a site that can be saved as a bookmark.
pub fn site(input: &str) -> Option<Url> {
    as_address(input.trim())
        .filter(|u| matches!(u.scheme(), "http" | "https") && !u.as_str().starts_with(HOME))
}

/// Turns what was typed in the address bar into a URL: an address if it looks like one, else a search.
pub fn to_url(input: &str, engine: &SearchEngine) -> Url {
    let input = input.trim();
    as_address(input).unwrap_or_else(|| search(input, engine))
}

pub fn search(text: &str, engine: &SearchEngine) -> Url {
    Url::parse_with_params(engine.url, [("q", text)]).expect("the search URL is valid")
}

fn as_address(input: &str) -> Option<Url> {
    if input.contains("://") || input.starts_with("about:") || input.starts_with("data:") {
        return Url::parse(input).ok();
    }
    if input.contains(char::is_whitespace) {
        return None;
    }
    let mut url = Url::parse(&format!("http://{input}")).ok()?;
    match url.host()? {
        // Local servers rarely have https.
        Host::Domain("localhost") | Host::Ipv6(_) => {}
        // "42" and "3.14" also parse as IPv4 addresses, but were meant as searches.
        Host::Ipv4(ip) if input.starts_with(&ip.to_string()) => {}
        Host::Domain(name) if name.contains('.') => url.set_scheme("https").ok()?,
        _ => return None,
    }
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::{ENGINES, engine, to_url};

    #[test]
    fn addresses_and_searches() {
        for (input, expected) in [
            (" example.com ", "https://example.com/"),
            ("example.com:8080/a?b=c", "https://example.com:8080/a?b=c"),
            ("http://example.com", "http://example.com/"),
            ("localhost:3000", "http://localhost:3000/"),
            ("127.0.0.1:80/x", "http://127.0.0.1/x"),
            ("[::1]:3000", "http://[::1]:3000/"),
            ("about:blank", "about:blank"),
            ("rust", "https://duckduckgo.com/?q=rust"),
            (
                "what is node.js",
                "https://duckduckgo.com/?q=what+is+node.js",
            ),
            ("c++ & c#", "https://duckduckgo.com/?q=c%2B%2B+%26+c%23"),
            ("42", "https://duckduckgo.com/?q=42"),
            ("3.14", "https://duckduckgo.com/?q=3.14"),
            (
                "javascript:alert(1)",
                "https://duckduckgo.com/?q=javascript%3Aalert%281%29",
            ),
            (
                "what is http://",
                "https://duckduckgo.com/?q=what+is+http%3A%2F%2F",
            ),
        ] {
            assert_eq!(to_url(input, &ENGINES[0]).as_str(), expected, "{input}");
        }
        let google = to_url("a b", engine("google"));
        assert_eq!(google.as_str(), "https://www.google.com/search?q=a+b");
    }
}
