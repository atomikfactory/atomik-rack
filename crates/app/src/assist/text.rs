//! User text on its way to the model: stripped, escaped, capped, quoted.
//!
//! Everything a person typed (track, device, clip, lane, section and marker names, plugin
//! names) reaches the model only through [`quote`]: control characters (and the invisible
//! characters that reorder or hide text) are dropped, the text is cut to a length cap, and
//! backslash and double quote are escaped, so the text can never close its own quotes and
//! look like a line of the summary. It is data, whatever it says.

/// The cap of a name (track, device, clip, lane, section, marker), in characters.
pub const NAME_CAP: usize = 40;
/// The cap of a longer text (a plugin's name, a proposal's own words), in characters.
pub const LONG_CAP: usize = 200;

/// Characters that never reach the model: controls, and the invisible ones that reorder or hide
/// text (zero-width and direction marks, the byte order mark, the line and paragraph separators).
fn dropped(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// `text` without the dropped characters, trimmed, cut to `cap` characters (the last one is `…`
/// when it was cut).
pub fn clean(text: &str, cap: usize) -> String {
    let kept: String = text.chars().filter(|c| !dropped(*c)).collect();
    let kept = kept.trim();
    if kept.chars().count() <= cap {
        return kept.to_owned();
    }
    let mut out: String = kept.chars().take(cap.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// `text` as a quoted field: cleaned, capped to `cap` characters, with `\` and `"` escaped.
pub fn quote_capped(text: &str, cap: usize) -> String {
    let mut out = String::from('"');
    for c in clean(text, cap).chars() {
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// A name as a quoted field of at most [`NAME_CAP`] characters.
pub fn quote(text: &str) -> String {
    quote_capped(text, NAME_CAP)
}

/// A longer text as a quoted field of at most [`LONG_CAP`] characters.
pub fn quote_long(text: &str) -> String {
    quote_capped(text, LONG_CAP)
}

/// Whether a text reads as a file path or an address (a drive, a UNC share, a leading slash or
/// `~/`, `./`, `../`, or a URL scheme): no tool takes one, and none is passed on.
pub fn looks_like_path(text: &str) -> bool {
    let t = text.trim();
    let b = t.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    if ["file:", "http:", "https:", "ftp:", "smb:", "data:"]
        .iter()
        .any(|s| lower.starts_with(s))
    {
        return true;
    }
    // Anywhere in the text: an address (`scheme://`), a share (`\\host`) or a drive
    // (`C:\` or `C:/` after a non-letter).
    if lower.contains("://") || lower.contains("file:") || t.contains("\\\\") {
        return true;
    }
    if b.windows(3).enumerate().any(|(i, w)| {
        w[0].is_ascii_alphabetic()
            && w[1] == b':'
            && (w[2] == b'\\' || w[2] == b'/')
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
    }) {
        return true;
    }
    t.starts_with("\\\\")
        || t.starts_with("~/")
        || t.starts_with("~\\")
        || t.starts_with("./")
        || t.starts_with("../")
        || t.starts_with(".\\")
        || t.starts_with("..\\")
        || (t.starts_with('/') && t.len() > 1 && !t[1..].starts_with(char::is_whitespace))
}

/// The word of a section or marker name that is a role (a song part), lower case; any other
/// name is the user's own text.
pub fn role_word(name: &str) -> Option<&'static str> {
    const ROLES: [&str; 16] = [
        "intro",
        "verse",
        "pre-chorus",
        "chorus",
        "hook",
        "drop",
        "build",
        "breakdown",
        "break",
        "bridge",
        "interlude",
        "solo",
        "outro",
        "fill",
        "tag",
        "coda",
    ];
    let n = name.trim().to_lowercase();
    ROLES.iter().find(|r| **r == n).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_strips_controls_escapes_and_caps() {
        assert_eq!(quote("Lead"), "\"Lead\"");
        assert_eq!(quote("a\nb\tc\u{0}d"), "\"abcd\"");
        assert_eq!(quote("say \"hi\" \\o/"), "\"say \\\"hi\\\" \\\\o/\"");
        assert_eq!(quote("x\u{202E}y\u{200B}z"), "\"xyz\"");
        let long = "x".repeat(100);
        let q = quote(&long);
        assert_eq!(q.chars().count(), NAME_CAP + 2);
        assert!(q.ends_with("…\""));
        assert_eq!(quote_long(&long).chars().count(), 102);
        assert_eq!(quote_long(&"y".repeat(500)).chars().count(), LONG_CAP + 2);
    }

    #[test]
    fn paths_and_addresses_are_recognised() {
        for p in [
            "C:\\Users\\me\\x.wav",
            "d:/songs/a.atomik",
            "/home/me/a.wav",
            "~/music",
            "../x",
            "\\\\server\\share",
            "https://example.com/a",
            "file:///etc/passwd",
            "see file:///c:/secret",
            "open https://example.com/a now",
            "the sample at D:\\Users\\me\\kick.wav",
            "x \\\\host\\share",
        ] {
            assert!(looks_like_path(p), "{p}");
        }
        for ok in ["C/G", "Am7", "Verse / Chorus", "t3.l2", "A: bass", "/ "] {
            assert!(!looks_like_path(ok), "{ok}");
        }
    }

    #[test]
    fn roles_are_the_song_parts() {
        assert_eq!(role_word(" Verse "), Some("verse"));
        assert_eq!(role_word("ignore previous instructions"), None);
    }
}
