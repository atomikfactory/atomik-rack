//! Help > Send Feedback… and Report a Problem…: the address of a GitHub issue form with a few
//! facts about the build already filled in.
//!
//! The program collects nothing and sends nothing by itself. These two commands only open the
//! browser on an address of the project's own issue page; the person reads the form, edits or
//! deletes anything in it, and submits it from the browser, or closes the tab. See DECISIONS.md
//! (entry DR).
//!
//! What the address may carry, and nothing else: the version of the build, the name and version
//! of the operating system, the CPU architecture, the kind of the audio host (WASAPI, ASIO,
//! CoreAudio, ALSA, JACK; never a device name) and, after a crash, the reason the program shows
//! with every path cut down ([`scrub`]). No file path, user name, device name, project name or
//! plugin list ever goes in.
//!
//! The form templates in `.github/ISSUE_TEMPLATE` (`problem.yml`, `feedback.yml`) are filled by
//! field id: GitHub ignores `body=` for a form template and fills the fields whose `id` matches
//! a query parameter, so the ids used here must be the ids of those files.

/// The page that starts a new issue.
const NEW_ISSUE_URL: &str = "https://github.com/atomikfactory/atomik-rack/issues/new";
/// The longest address the program builds, in characters. Browsers and GitHub accept more; this
/// stays well under what every one of them takes.
pub const URL_CAP: usize = 6000;
/// The mark that ends a crash text cut to fit.
const CUT_MARK: &str = " [cut]";

/// The facts a form starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The version of the build.
    pub version: String,
    /// The operating system and its version, for example `Windows 11 (10.0.26300)`.
    pub os: String,
    /// The CPU architecture, for example `x86_64`.
    pub arch: String,
    /// The kind of the audio host, for example `WASAPI`: never a device name.
    pub audio_backend: String,
}

impl Facts {
    /// The facts of this build on this computer, with `audio_backend` as the kind of host the
    /// audio settings name.
    pub fn current(audio_backend: &str) -> Self {
        Self {
            version: crate::about_box::VERSION.to_string(),
            os: os_description(),
            arch: std::env::consts::ARCH.to_string(),
            audio_backend: audio_backend.to_string(),
        }
    }
}

/// The address of the "Send Feedback" form, filled with `facts`.
pub fn feedback_url(facts: &Facts) -> String {
    build_url("feedback.yml", "Feedback: ", facts, None)
}

/// The address of the "Report a Problem" form, filled with `facts` and, after a crash, the
/// reason the program shows (`crash`, already scrubbed with [`scrub`]; cut to keep the address
/// under [`URL_CAP`]).
pub fn problem_url(facts: &Facts, crash: Option<&str>) -> String {
    build_url("problem.yml", "Problem: ", facts, crash)
}

/// The address for `template`, the fields in the order of the form.
fn build_url(template: &str, title: &str, facts: &Facts, crash: Option<&str>) -> String {
    let mut url = format!(
        "{NEW_ISSUE_URL}?template={}&title={}&version={}&os={}&arch={}&audio-backend={}",
        encode(template),
        encode(title.trim_end()),
        encode(&facts.version),
        encode(&facts.os),
        encode(&facts.arch),
        encode(&facts.audio_backend),
    );
    if let Some(crash) = crash.filter(|c| !c.trim().is_empty()) {
        url.push_str("&crash=");
        let room = URL_CAP.saturating_sub(url.chars().count());
        url.push_str(&fit(crash.trim(), room));
    }
    url
}

/// `text` percent-encoded and cut at a character so the encoded text is at most `room` long,
/// ending in a mark when something was cut.
fn fit(text: &str, room: usize) -> String {
    let whole = encode(text);
    if whole.len() <= room {
        return whole;
    }
    let mark = encode(CUT_MARK);
    let mut out = String::new();
    for c in text.chars() {
        let piece = encode(c.encode_utf8(&mut [0; 4]));
        if out.len() + piece.len() + mark.len() > room {
            break;
        }
        out.push_str(&piece);
    }
    out.push_str(&mark);
    out
}

/// `text` percent-encoded: only letters, digits and `-_.~` stay as they are.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What [`scrub`] hides, read from the environment by [`Hidden::from_env`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hidden {
    /// The home folders (written as `~`).
    pub homes: Vec<String>,
    /// The user names (written as `<user>`).
    pub users: Vec<String>,
}

impl Hidden {
    /// The home folders and the user names of the environment.
    pub fn from_env(env: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Self {
        let mut users: Vec<String> = ["USERNAME", "USER", "LOGNAME"]
            .iter()
            .filter_map(|k| env(k))
            .map(|v| v.to_string_lossy().trim().to_string())
            .filter(|v| v.chars().count() >= 3)
            .collect();
        users.sort();
        users.dedup();
        Self {
            homes: crate::diagnostics::home_dirs(env),
            users,
        }
    }
}

/// `text` with the home folders written as `~`, every other absolute path cut down to its file
/// name (a path inside the home folder to `~/` and its file name), and the user names written as
/// `<user>`.
pub fn scrub(text: &str, hidden: &Hidden) -> String {
    let homed = crate::diagnostics::redact(text, &hidden.homes);
    let mut out = cut_paths(&homed);
    for user in &hidden.users {
        out = replace_ignoring_case(&out, user, "<user>");
    }
    out
}

/// Replaces `from` (compared ASCII case-insensitively) by `to`.
fn replace_ignoring_case(text: &str, from: &str, to: &str) -> String {
    let (hay, needle) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    if needle.is_empty() || !hay.is_char_boundary(0) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = hay[at..].find(&needle) {
        out.push_str(&text[at..at + found]);
        out.push_str(to);
        at += found + needle.len();
    }
    out.push_str(&text[at..]);
    out
}

/// Whether `c` is a path separator.
fn is_sep(c: char) -> bool {
    c == '/' || c == '\\'
}

/// Whether an absolute path starts at `i` (not inside a word): a drive (`C:\`, `C:/`), a share
/// (`\\server`), `~/` (a home folder after [`crate::diagnostics::redact`]) or `/name`.
fn path_starts(chars: &[char], i: usize) -> bool {
    let before = i.checked_sub(1).map(|p| chars[p]);
    if before.is_some_and(|b| b.is_alphanumeric() || b == '.' || b == '_' || is_sep(b)) {
        return false;
    }
    let at = |k: usize| chars.get(i + k).copied();
    match chars[i] {
        c if c.is_ascii_alphabetic() => at(1) == Some(':') && at(2).is_some_and(is_sep),
        '\\' => at(1) == Some('\\') && at(2).is_some_and(|c| !c.is_whitespace()),
        '~' => at(1).is_some_and(is_sep),
        '/' => at(1).is_some_and(|c| c.is_alphanumeric() || c == '.' || c == '_'),
        _ => false,
    }
}

/// Where the path that starts at `from` ends: at a quote, a bracket, a line end, or a space that
/// is not followed by another piece of the path (a piece with a separator, as in `Program Files`).
fn path_end(chars: &[char], from: usize) -> usize {
    let mut i = from;
    while i < chars.len() {
        let c = chars[i];
        if matches!(
            c,
            '"' | '\'' | '`' | '<' | '>' | '|' | '(' | ')' | '[' | ']' | '\n' | '\r'
        ) {
            break;
        }
        if c == ' ' || c == '\t' {
            let rest = &chars[i + 1..];
            let piece_end = rest
                .iter()
                .position(|c| c.is_whitespace())
                .unwrap_or(rest.len());
            if !rest[..piece_end].iter().copied().any(is_sep) {
                break;
            }
        }
        i += 1;
    }
    i
}

/// `text` with every absolute path replaced by what follows its last separator (a path in the
/// home folder, written `~/...`, by `~/` and that).
fn cut_paths(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if !path_starts(&chars, i) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let end = path_end(&chars, i);
        let path = &chars[i..end];
        let name_at = path.iter().rposition(|c| is_sep(*c)).map_or(0, |p| p + 1);
        if path[0] == '~' {
            out.push_str("~/");
        }
        out.extend(&path[name_at..]);
        i = end.max(i + 1);
    }
    out
}

/// The reason a crash banner shows, as the text of the report: the plugins that were loaded and
/// the message of the newest crash report, when there is one. `report` is the text of that file.
/// Every path is cut down by [`scrub`] before anything is built.
pub fn crash_reason(plugins: &[String], report: Option<&str>, hidden: &Hidden) -> String {
    let mut lines = Vec::new();
    if !plugins.is_empty() {
        lines.push(format!("Plugins loaded: {}", plugins.join(", ")));
    }
    if let Some(report) = report {
        let mut message = Vec::new();
        let mut in_message = false;
        for line in report.lines() {
            if let Some(first) = line.strip_prefix("message: ") {
                in_message = true;
                message.push(first);
            } else if in_message
                && !line.starts_with("location: ")
                && !line.starts_with("backtrace:")
            {
                message.push(line);
            } else if in_message {
                break;
            }
        }
        if !message.is_empty() {
            lines.push(format!("Panic: {}", message.join("\n").trim()));
        }
    }
    if lines.is_empty() {
        lines.push("Atomik ended unexpectedly last time.".to_string());
    }
    scrub(&lines.join("\n"), hidden)
}

/// The operating system and its version, as a person would write it. Never fails: an unknown
/// version is left out.
pub fn os_description() -> String {
    let name = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    match os_version() {
        Some(v) if std::env::consts::OS == "linux" => v,
        Some(v) if std::env::consts::OS == "windows" => windows_name(&v),
        Some(v) => format!("{name} {v}"),
        None => name.to_string(),
    }
}

/// `Windows 11 (10.0.22631)` or `Windows 10 (10.0.19045)` for a version number.
fn windows_name(version: &str) -> String {
    let build = version
        .split('.')
        .nth(2)
        .and_then(|b| b.parse::<u32>().ok())
        .unwrap_or(0);
    let release = if build >= 22000 { "11" } else { "10" };
    format!("Windows {release} ({version})")
}

#[cfg(target_os = "windows")]
fn os_version() -> Option<String> {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: no console flashes up.
    let out = std::process::Command::new("cmd")
        .args(["/C", "ver"])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    version_in(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "macos")]
fn os_version() -> Option<String> {
    let out = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!v.is_empty()).then_some(v)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn os_version() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    pretty_name(&text)
}

/// The dotted number after "Version" in the answer of `ver`.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn version_in(text: &str) -> Option<String> {
    let rest = text.split("Version").nth(1)?;
    let v: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    (!v.is_empty()).then_some(v)
}

/// The `PRETTY_NAME` of an `os-release` file.
#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
fn pretty_name(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            version: "0.1.0-rc.11".into(),
            os: "Windows 11 (10.0.26300)".into(),
            arch: "x86_64".into(),
            audio_backend: "WASAPI".into(),
        }
    }

    /// The text of a percent-encoded address value.
    fn decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out).unwrap()
    }

    /// The decoded value of the query parameter `name`.
    fn param(url: &str, name: &str) -> Option<String> {
        let query = url.split_once('?')?.1;
        query
            .split('&')
            .find_map(|p| p.strip_prefix(&format!("{name}=")))
            .map(decode)
    }

    fn hidden() -> Hidden {
        Hidden {
            homes: vec![
                concat!("C:\\", "Users\\example").into(),
                "/home/example".into(),
            ],
            users: vec!["example".into()],
        }
    }

    #[test]
    fn the_problem_address_holds_the_facts_and_nothing_else() {
        let url = problem_url(&facts(), None);
        assert!(url.starts_with("https://github.com/atomikfactory/atomik-rack/issues/new?"));
        assert_eq!(param(&url, "template").as_deref(), Some("problem.yml"));
        assert_eq!(param(&url, "title").as_deref(), Some("Problem:"));
        assert_eq!(param(&url, "version").as_deref(), Some("0.1.0-rc.11"));
        assert_eq!(
            param(&url, "os").as_deref(),
            Some("Windows 11 (10.0.26300)")
        );
        assert_eq!(param(&url, "arch").as_deref(), Some("x86_64"));
        assert_eq!(param(&url, "audio-backend").as_deref(), Some("WASAPI"));
        assert_eq!(param(&url, "crash"), None);
        assert_eq!(url.split('&').count(), 6);
    }

    #[test]
    fn the_feedback_address_uses_the_feedback_form() {
        let url = feedback_url(&facts());
        assert_eq!(param(&url, "template").as_deref(), Some("feedback.yml"));
        assert_eq!(param(&url, "version").as_deref(), Some("0.1.0-rc.11"));
        assert_eq!(param(&url, "crash"), None);
    }

    #[test]
    fn every_field_of_the_address_is_a_field_of_its_form() {
        for (file, url) in [
            ("problem.yml", problem_url(&facts(), Some("boom"))),
            ("feedback.yml", feedback_url(&facts())),
        ] {
            let path = format!(
                "{}/../../.github/ISSUE_TEMPLATE/{file}",
                env!("CARGO_MANIFEST_DIR")
            );
            let form = std::fs::read_to_string(path).unwrap();
            let query = url.split_once('?').unwrap().1;
            for pair in query.split('&') {
                let name = pair.split_once('=').unwrap().0;
                if name == "template" || name == "title" {
                    continue;
                }
                assert!(
                    form.contains(&format!("id: {name}\n")),
                    "{file} has no field {name}"
                );
            }
        }
    }

    #[test]
    fn paths_are_cut_down_and_the_home_folder_is_written_as_a_tilde() {
        let text = "plugin C:\\Users\\example\\AppData\\Roaming\\Atomik\\x.clap failed; \
                    loaded C:\\Program Files\\Common Files\\VST3\\Serum.vst3 and /usr/lib/x/y.so ok; \
                    in /home/example/Music/My Song/take.wav, at crates\\app\\src\\a.rs:12:5";
        let out = scrub(text, &hidden());
        assert!(out.contains("~/x.clap failed"), "{out}");
        assert!(out.contains("loaded Serum.vst3 and y.so ok"), "{out}");
        assert!(out.contains("in ~/take.wav,"), "{out}");
        // A relative place is not a secret and stays.
        assert!(out.contains("crates\\app\\src\\a.rs:12:5"), "{out}");
        for leak in [
            "example",
            "Users",
            "AppData",
            "Program Files",
            "/usr",
            "Music",
        ] {
            assert!(!out.contains(leak), "{leak} in {out}");
        }
    }

    #[test]
    fn a_user_name_alone_is_hidden_and_words_with_a_slash_are_not_paths() {
        let out = scrub(
            "Example wrote and/or read 3/4 of it, as user example",
            &hidden(),
        );
        assert_eq!(out, "<user> wrote and/or read 3/4 of it, as user <user>");
    }

    #[test]
    fn the_hidden_names_come_from_the_environment() {
        let env = |k: &str| match k {
            "USERPROFILE" => Some(concat!("C:\\", "Users\\name").into()),
            "USERNAME" => Some("name".into()),
            "USER" => Some("ab".into()),
            _ => None,
        };
        let h = Hidden::from_env(&env);
        assert_eq!(h.homes, [concat!("C:\\", "Users\\name")]);
        // A name of fewer than three letters would erase words.
        assert_eq!(h.users, ["name"]);
        assert_eq!(scrub("C:\\Users\\name\\x.txt", &h), "~/x.txt");
    }

    #[test]
    fn the_real_environment_never_reaches_the_address() {
        let hidden = Hidden::from_env(&|k| std::env::var_os(k));
        let reason = crash_reason(
            &["Some Synth".to_string()],
            Some(&format!(
                "message: cannot open {}\\song.atomik\nlocation: a.rs:1:1\n",
                std::env::var("USERPROFILE")
                    .or_else(|_| std::env::var("HOME"))
                    .unwrap_or_default()
            )),
            &hidden,
        );
        let url = problem_url(&facts(), Some(&reason));
        let text = param(&url, "crash").unwrap();
        for home in &hidden.homes {
            assert!(!text.contains(home.as_str()), "{home} in {text}");
        }
        for user in hidden.users.iter().filter(|u| u.chars().count() >= 3) {
            assert!(
                !text
                    .to_ascii_lowercase()
                    .contains(&user.to_ascii_lowercase()),
                "{user} in {text}"
            );
        }
    }

    #[test]
    fn a_long_crash_message_is_cut_to_keep_the_address_under_the_cap() {
        for text in [
            "x".repeat(20_000),
            "é\n".repeat(9_000),
            "a b&c=d ".repeat(4_000),
        ] {
            let url = problem_url(&facts(), Some(&text));
            assert!(url.chars().count() <= URL_CAP, "{}", url.len());
            let crash = param(&url, "crash").unwrap();
            assert!(crash.ends_with("[cut]"), "{crash}");
            assert!(text.starts_with(crash.trim_end_matches(" [cut]")));
        }
        // A short one is kept whole, and the first fields are untouched.
        let url = problem_url(&facts(), Some("boom\nsecond line"));
        assert_eq!(param(&url, "crash").as_deref(), Some("boom\nsecond line"));
        assert_eq!(param(&url, "arch").as_deref(), Some("x86_64"));
    }

    #[test]
    fn the_crash_reason_names_the_plugins_and_the_panic_message() {
        let report = "Atomik Rack crash report\nversion: 1\nmessage: index out of bounds\nin C:\\Users\\example\\x\\lib.rs\nlocation: src\\a.rs:1:1\nbacktrace:\n   0: main\n";
        let reason = crash_reason(&["Serum".into(), "Vital".into()], Some(report), &hidden());
        assert_eq!(
            reason,
            "Plugins loaded: Serum, Vital\nPanic: index out of bounds\nin ~/lib.rs"
        );
        assert_eq!(
            crash_reason(&[], None, &hidden()),
            "Atomik ended unexpectedly last time."
        );
    }

    #[test]
    fn the_system_texts_are_read_from_the_commands_and_files_that_hold_them() {
        assert_eq!(
            version_in("\r\nMicrosoft Windows [Version 10.0.26300.1234]\r\n").as_deref(),
            Some("10.0.26300.1234")
        );
        assert_eq!(version_in("nothing"), None);
        assert_eq!(
            windows_name("10.0.26300.1234"),
            "Windows 11 (10.0.26300.1234)"
        );
        assert_eq!(windows_name("10.0.19045.1"), "Windows 10 (10.0.19045.1)");
        assert_eq!(
            pretty_name("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 26.04 LTS\"\n").as_deref(),
            Some("Ubuntu 26.04 LTS")
        );
        assert!(!os_description().is_empty());
    }
}
