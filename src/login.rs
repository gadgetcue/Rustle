//! Signing in to YouTube Music and Spotify.
//!
//! On Windows a small window opens the service's own sign-in page (`login_window`).
//! Where there's no such window, and for whoever prefers it, the listener signs in with
//! their own browser and gives the app that session's cookie, pasted (a `Cookie:`
//! header, a whole block of request headers, or a "Copy as cURL" command) or as a
//! Netscape `cookies.txt` file; reading that only reads the text handed over.

use std::path::Path;

/// Which sign-in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Site {
    /// youtube.com, for YouTube Music.
    Google,
    /// open.spotify.com, for the Spotify transfer.
    Spotify,
}

impl Site {
    /// The page to sign in on, opened in the listener's own browser.
    pub fn page(self) -> &'static str {
        match self {
            Site::Google => "https://music.youtube.com/",
            Site::Spotify => "https://open.spotify.com/",
        }
    }

    /// The cookie that only a signed-in session has.
    fn session_cookie(self) -> &'static str {
        match self {
            Site::Google => "SAPISID",
            Site::Spotify => "sp_dc",
        }
    }

    fn domain(self) -> &'static str {
        match self {
            Site::Google => "youtube.com",
            Site::Spotify => "spotify.com",
        }
    }
}

/// How a sign-in window ended.
pub enum Outcome {
    /// Google: the `Cookie` header value for youtube.com. Spotify: the `sp_dc` cookie's value.
    Cookie(String),
    Cancelled,
    Failed(String),
}

/// What the app needs out of `text`: for Google the `Cookie` header value, for Spotify
/// the `sp_dc` cookie's value. `None` when there's no signed-in session in it.
pub fn parse_pasted(site: Site, text: &str) -> Option<String> {
    let text = text.trim();
    let pairs = netscape_pairs(site, text).or_else(|| header_pairs(text)).unwrap_or_default();
    let session = pairs.iter().find(|(name, value)| name == site.session_cookie() && !value.is_empty());
    match (site, session) {
        (Site::Google, Some(_)) => Some(pairs.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; ")),
        (Site::Spotify, Some((_, v))) => Some(v.clone()),
        // Just the sp_dc value, as copied from the browser's cookie list.
        (Site::Spotify, None) if text.len() > 40 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') => Some(text.to_owned()),
        _ => None,
    }
}

/// The site's cookies out of a Netscape `cookies.txt` (tab-separated, seven fields).
fn netscape_pairs(site: Site, text: &str) -> Option<Vec<(String, String)>> {
    let mut found = false;
    let mut pairs: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        // HttpOnly cookies are written behind this prefix; other `#` lines are comments.
        let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [domain, _, _, _, _, name, value] = fields[..] else { continue };
        found = true;
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        if domain != site.domain() && !domain.ends_with(&format!(".{}", site.domain())) {
            continue;
        }
        pairs.retain(|(n, _)| n != name);
        pairs.push((name.to_owned(), value.trim_end().to_owned()));
    }
    found.then_some(pairs)
}

/// `name=value` pairs out of a cookie header, wherever in the pasted text it is.
fn header_pairs(text: &str) -> Option<Vec<(String, String)>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut header = None;
    for (i, line) in lines.iter().enumerate() {
        // curl: -H 'cookie: …' or -b '…' (quoted for bash or for cmd).
        let bare = line.trim_end_matches(['\\', '^']).trim_end();
        let bare = bare.strip_prefix("-H ").or_else(|| bare.strip_prefix("-b ")).unwrap_or(bare);
        let bare = bare.trim_start_matches(['^', '\'', '"', '$']).trim_end_matches(['^', '\'', '"']);
        if let Some((name, value)) = bare.split_once(':')
            && name.trim().eq_ignore_ascii_case("cookie")
        {
            // Chrome's header list copies the name and the value on separate lines.
            header = Some(if value.trim().is_empty() { lines.get(i + 1).copied().unwrap_or_default() } else { value.trim() });
            break;
        }
        if bare.eq_ignore_ascii_case("cookie") {
            header = lines.get(i + 1).copied();
            break;
        }
        if line.starts_with("-b ") {
            header = Some(bare);
            break;
        }
    }
    // Otherwise the cookie value on its own.
    let header = header.or_else(|| (lines.len() == 1).then(|| lines[0]))?;
    let pairs: Vec<(String, String)> = header
        .split(';')
        .filter_map(|kv| kv.trim().split_once('='))
        .filter(|(n, _)| !n.is_empty() && !n.contains(char::is_whitespace))
        .map(|(n, v)| (n.to_owned(), v.replace('^', "").trim().to_owned()))
        .collect();
    (!pairs.is_empty()).then_some(pairs)
}

/// Delete a sign-in window's profile folder. The web view's processes can hold its
/// files for a moment after the window closes, so it tries again for a few seconds.
pub fn forget(profile_dir: &Path) {
    for tries in 1..=10 {
        match std::fs::remove_dir_all(profile_dir) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) if tries == 10 => log::warn!("couldn't delete {}: {e}", profile_dir.display()),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(500)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Site, parse_pasted};

    const WANT: &str = "SID=a; SAPISID=b/c";

    #[test]
    fn google_cookie_in_each_shape() {
        for text in [
            "SID=a; SAPISID=b/c",
            "Cookie: SID=a; SAPISID=b/c",
            "accept: */*\ncookie: SID=a; SAPISID=b/c\norigin: https://music.youtube.com",
            "accept\n*/*\ncookie\nSID=a; SAPISID=b/c",
            "curl 'https://music.youtube.com/' \\\n  -H 'cookie: SID=a; SAPISID=b/c' \\\n  -H 'accept: */*'",
            "curl 'https://music.youtube.com/' \\\n  -b 'SID=a; SAPISID=b/c'",
        ] {
            assert_eq!(parse_pasted(Site::Google, text).as_deref(), Some(WANT), "{text}");
        }
    }

    #[test]
    fn netscape_file_keeps_only_the_site() {
        let file = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t0\tSID\ta\n#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tb/c\n.example.com\tTRUE\t/\tTRUE\t0\tX\ty\n";
        assert_eq!(parse_pasted(Site::Google, file).as_deref(), Some(WANT));
    }

    #[test]
    fn signed_out_text_is_refused() {
        assert_eq!(parse_pasted(Site::Google, "SID=a; PREF=b"), None);
        assert_eq!(parse_pasted(Site::Google, "hello"), None);
        assert_eq!(parse_pasted(Site::Google, ""), None);
    }

    #[test]
    fn spotify_value() {
        let v = "AQD0123456789012345678901234567890123456789-_x";
        assert_eq!(parse_pasted(Site::Spotify, v).as_deref(), Some(v));
        assert_eq!(parse_pasted(Site::Spotify, &format!("sp_dc={v}; sp_key=z")).as_deref(), Some(v));
    }
}
