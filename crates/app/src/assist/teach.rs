//! Teaching and explaining: what the assistant knows about the program, and how it cites it.
//!
//! The grounding is the program's own text, all compiled in: the manual ([`crate::manual`], in
//! English and French), the long help of controls and the about line of each device
//! ([`crate::help`]), and the device reference `docs/DEVICES.md`, which is far too long to send
//! whole and is cut into sections instead ([`device_doc`]).
//!
//! * [`search`] finds the sections of the manual that answer a question: the words of a plain
//!   question are reduced to its keywords, and sections that have all of them come first, then
//!   the ones that have the most.
//! * [`section`] reads one section by its anchor, capped.
//! * [`device_doc`] gives a device's reference text, section by section.
//! * [`resolve_citations`] turns the `[Manual: <heading>]` marks of an answer into links that
//!   open the built-in manual, and leaves a mark whose section does not exist as plain text.
//!
//! Nothing here changes anything; the tools of [`crate::assist::tools`] and the pane use it.

use atomik_ui::Manual;
use atomik_ui::i18n::Lang;
use atomik_ui::manual::Location;
use atomik_ui::manual::markdown::{Block, plain, slug};
use std::sync::OnceLock;

/// The most characters of a manual section one call returns.
pub const SECTION_CAP: usize = 6_000;
/// The most characters of a device's text one call returns.
pub const DEVICE_CAP: usize = 8_000;
/// The most characters of one section of a device's text.
pub const DEVICE_SECTION_CAP: usize = 3_000;
/// The most sections one search returns.
pub const MAX_FOUND: usize = 10;

// ---------------------------------------------------------------------- search

/// Words that carry no meaning for a search: said in a question, never a topic.
#[rustfmt::skip]
const STOP_WORDS: &[&str] = &[
    "a", "about", "am", "an", "and", "any", "are", "as", "at", "au", "aux", "be", "been", "by",
    "can", "ce", "ces", "cet", "cette", "comment", "could", "dans", "de", "des", "did", "do",
    "does", "du", "elle", "en", "est", "et", "faire", "fait", "fonctionne", "for", "from",
    "get", "give", "how", "i", "if", "il", "in", "into", "is", "it", "its", "je", "la", "le",
    "les", "ma", "make", "marche", "marchent", "me", "mean", "means", "mes", "mon", "my", "ne",
    "nous", "of", "on", "or", "ou", "par", "pas", "peut", "peux", "please", "pour", "quand",
    "que", "quel", "quelle", "quelles", "quels", "qui", "quoi", "sa", "se", "sert", "ses",
    "should", "show", "so", "son", "sont", "sur", "ta", "te", "tell", "tes", "that", "the",
    "their", "them", "then", "there", "these", "this", "those", "to", "ton", "tu", "un", "une",
    "up", "use", "using", "veut", "veux", "vous", "was", "we", "what", "when", "where", "which",
    "who", "why", "will", "with", "work", "working", "works", "would", "you", "your",
];

/// The keywords of a question: its words without the filler words, without a trailing plural
/// mark, in the order written (at most six; the manual's search reads no more).
pub fn keywords(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
    {
        let lower = word.to_lowercase();
        if STOP_WORDS.contains(&lower.as_str()) {
            continue;
        }
        let stem = if lower.chars().count() > 4 && (lower.ends_with('s') || lower.ends_with('x')) {
            lower[..lower.len() - 1].to_owned()
        } else {
            lower
        };
        if !out.contains(&stem) {
            out.push(stem);
        }
    }
    if out.is_empty() {
        // A question made only of filler words: search the words as they are.
        out = query
            .split_whitespace()
            .take(6)
            .map(str::to_lowercase)
            .collect();
    }
    out.truncate(6);
    out
}

/// One section of the manual that matches a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The heading.
    pub title: String,
    /// The anchor of the heading (`the-main-window`); empty for the top of a document that
    /// starts without one.
    pub anchor: String,
    /// The file of the document (`README.md`).
    pub file: String,
    /// The name the manual shows for the document.
    pub doc: String,
    /// A line of the section around the match.
    pub snippet: String,
}

fn found_of(manual: &Manual, hit: &atomik_ui::manual::Hit) -> Found {
    let anchor = manual
        .heading_at(hit.at)
        .map(|(_, _, a)| a.to_owned())
        .unwrap_or_default();
    let file = manual
        .pages()
        .get(hit.at.page)
        .and_then(|p| manual.docs().get(p.doc))
        .map(|d| d.file.clone())
        .unwrap_or_default();
    Found {
        title: hit.title.clone(),
        anchor,
        file,
        doc: hit.doc.clone(),
        snippet: hit.snippet.clone(),
    }
}

/// The sections of `manual` that answer `query`, best first, at most `limit` (and
/// [`MAX_FOUND`]). Sections that have every keyword come first (a heading match above a body
/// match); then the sections that have the most of them.
pub fn search(manual: &Manual, query: &str, limit: usize) -> Vec<Found> {
    let limit = limit.clamp(1, MAX_FOUND);
    let terms = keywords(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Found> = Vec::new();
    let mut seen: Vec<Location> = Vec::new();
    for hit in manual.search(&terms.join(" ")) {
        if seen.len() >= limit {
            break;
        }
        seen.push(hit.at);
        out.push(found_of(manual, &hit));
    }
    if out.len() >= limit || terms.len() < 2 {
        return out;
    }
    // Not enough sections have every word: rank the others by how many words they have.
    let mut partial: Vec<(Location, usize, u32, Found)> = Vec::new();
    for term in &terms {
        for hit in manual.search(term) {
            if seen.contains(&hit.at) {
                continue;
            }
            match partial.iter_mut().find(|p| p.0 == hit.at) {
                Some(p) => {
                    p.1 += 1;
                    p.2 += hit.score;
                }
                None => partial.push((hit.at, 1, hit.score, found_of(manual, &hit))),
            }
        }
    }
    partial.sort_by_key(|p| (std::cmp::Reverse(p.1), std::cmp::Reverse(p.2)));
    for (_, _, _, found) in partial {
        if out.len() >= limit {
            break;
        }
        out.push(found);
    }
    out
}

// ---------------------------------------------------------------------- one section

/// One section of the manual, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The heading.
    pub title: String,
    /// Its anchor.
    pub anchor: String,
    /// The text: the blocks under the heading until the next heading of the same or a higher
    /// level.
    pub text: String,
    /// The text was cut at the cap.
    pub cut: bool,
    /// The headings of the sections inside it (a cut section can be read part by part).
    pub inner: Vec<(String, String)>,
}

/// Where the heading `anchor` of `manual` is. The anchor may carry its document
/// (`KEYBOARD.md#global`); without one every document is tried in reading order. A heading's
/// own words are tried as a last resort (the way a citation names it).
pub fn locate(manual: &Manual, anchor: &str) -> Option<Location> {
    let anchor = anchor.trim();
    if anchor.is_empty() {
        return None;
    }
    let (file, rest) = match anchor.split_once('#') {
        Some((f, a)) => (Some(f.trim_start_matches("./")), a),
        None => (None, anchor),
    };
    let wanted = rest.trim_start_matches('#').to_lowercase();
    for (d, doc) in manual.docs().iter().enumerate() {
        if file.is_some_and(|f| !doc.file.eq_ignore_ascii_case(f)) {
            continue;
        }
        if let Some(at) = manual.anchor_location(d, &wanted) {
            return Some(at);
        }
    }
    if file.is_some() {
        return None;
    }
    manual
        .find_heading(anchor)
        .or_else(|| manual.find_heading(&slug(anchor)))
}

/// The section at `at`, capped at [`SECTION_CAP`] characters.
pub fn section_at(manual: &Manual, at: Location) -> Option<Section> {
    let page = manual.pages().get(at.page)?;
    let Block::Heading {
        level,
        runs,
        anchor,
    } = page.blocks.get(at.block)?
    else {
        return None;
    };
    let mut text = String::new();
    let mut inner = Vec::new();
    for block in &page.blocks[at.block + 1..] {
        match block {
            Block::Heading {
                level: l,
                runs,
                anchor,
            } => {
                if l <= level {
                    break;
                }
                inner.push((plain(runs), anchor.clone()));
                text.push_str(&format!(
                    "{} {}\n",
                    "#".repeat(usize::from(*l)),
                    plain(runs)
                ));
            }
            Block::Paragraph(runs) => {
                text.push_str(&plain(runs));
                text.push('\n');
            }
            Block::Item {
                depth,
                number,
                runs,
            } => {
                let mark = number.map_or_else(|| "-".to_owned(), |n| format!("{n}."));
                text.push_str(&format!(
                    "{}{mark} {}\n",
                    "  ".repeat(usize::from(*depth)),
                    plain(runs)
                ));
            }
            Block::Code { lines, .. } => {
                for l in lines {
                    text.push_str("    ");
                    text.push_str(l);
                    text.push('\n');
                }
            }
            Block::Table { head, rows } => {
                let row = |cells: &[Vec<atomik_ui::manual::markdown::Run>]| {
                    cells
                        .iter()
                        .map(|c| plain(c))
                        .collect::<Vec<_>>()
                        .join(" | ")
                };
                text.push_str(&row(head));
                text.push('\n');
                for r in rows {
                    text.push_str(&row(r));
                    text.push('\n');
                }
            }
            Block::Quote(runs) => {
                text.push_str("> ");
                text.push_str(&plain(runs));
                text.push('\n');
            }
            Block::Rule => {}
        }
    }
    let (text, cut) = cap(&text, SECTION_CAP);
    Some(Section {
        title: plain(runs),
        anchor: anchor.clone(),
        text,
        cut,
        inner,
    })
}

/// The section of `manual` named by `anchor` (see [`locate`]).
pub fn section(manual: &Manual, anchor: &str) -> Option<Section> {
    section_at(manual, locate(manual, anchor)?)
}

/// `text` cut to `max` characters at a line end when it is longer; whether it was cut.
pub fn cap(text: &str, max: usize) -> (String, bool) {
    let text = text.trim_end();
    if text.chars().count() <= max {
        return (text.to_owned(), false);
    }
    let cut: String = text.chars().take(max).collect();
    let end = cut
        .rfind('\n')
        .filter(|i| *i > max / 2)
        .unwrap_or(cut.len());
    (cut[..end].trim_end().to_owned(), true)
}

/// The edit distance between two short texts (insertions, deletions and replacements of a
/// character each count one).
pub fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(diag + usize::from(ca != *cb));
            diag = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// The manual in the language `code` (`en` or `fr`).
pub fn manual_for(lang: Lang) -> std::sync::Arc<Manual> {
    crate::manual::manual_in(lang)
}

/// The language of a code (`en`, `fr`); English for anything else.
pub fn lang_of(code: &str) -> Lang {
    Lang::from_code(code).unwrap_or(Lang::English)
}

// ---------------------------------------------------------------------- device reference

/// The device reference, compiled in.
const DEVICES_DOC: &str = include_str!("../../../../docs/DEVICES.md");

/// One section (`### Params`) of a device's reference text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSection {
    /// The heading.
    pub heading: String,
    /// Its text.
    pub text: String,
}

/// A device's part of the reference: the text under its heading, then its sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceDoc {
    /// The type id (`atomik.drum-machine`).
    pub type_id: String,
    /// The heading (`Drum machine: `atomik.drum-machine` (Instrument)`).
    pub title: String,
    /// The text before the first section.
    pub intro: String,
    /// The sections.
    pub sections: Vec<DeviceSection>,
}

/// The type id between the first pair of backticks of a heading.
fn type_id_of(heading: &str) -> Option<&str> {
    let start = heading.find('`')? + 1;
    let len = heading[start..].find('`')?;
    let id = &heading[start..start + len];
    id.starts_with("atomik.").then_some(id)
}

fn parse_devices(doc: &str) -> Vec<DeviceDoc> {
    let mut out: Vec<DeviceDoc> = Vec::new();
    let mut current: Option<DeviceDoc> = None;
    let mut fenced = false;
    for line in doc.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let heading = (!fenced).then(|| line.strip_prefix("## ")).flatten();
        if let Some(h) = heading {
            if let Some(done) = current.take() {
                out.push(done);
            }
            current = type_id_of(h).map(|id| DeviceDoc {
                type_id: id.to_owned(),
                title: h.trim().to_owned(),
                intro: String::new(),
                sections: Vec::new(),
            });
            continue;
        }
        let Some(dev) = current.as_mut() else {
            continue;
        };
        if !fenced && let Some(h) = line.strip_prefix("### ") {
            dev.sections.push(DeviceSection {
                heading: h.trim().to_owned(),
                text: String::new(),
            });
            continue;
        }
        let target = match dev.sections.last_mut() {
            Some(s) => &mut s.text,
            None => &mut dev.intro,
        };
        target.push_str(line);
        target.push('\n');
    }
    if let Some(done) = current {
        out.push(done);
    }
    out
}

/// Every device that has a part of the reference, parsed once.
fn devices() -> &'static [DeviceDoc] {
    static DOCS: OnceLock<Vec<DeviceDoc>> = OnceLock::new();
    DOCS.get_or_init(|| parse_devices(DEVICES_DOC))
}

/// The reference text of device `type_id`.
pub fn device_doc(type_id: &str) -> Option<&'static DeviceDoc> {
    devices().iter().find(|d| d.type_id == type_id)
}

/// The sections of `doc` that match `query`, best first, at most `limit`: a section ranks by
/// the keywords of the query it holds (a heading match counts double).
pub fn device_sections<'a>(
    doc: &'a DeviceDoc,
    query: &str,
    limit: usize,
) -> Vec<&'a DeviceSection> {
    let terms = keywords(query);
    let mut scored: Vec<(usize, &DeviceSection)> = doc
        .sections
        .iter()
        .filter_map(|s| {
            let head = s.heading.to_lowercase();
            let body = s.text.to_lowercase();
            let score: usize = terms
                .iter()
                .map(|t| 2 * usize::from(head.contains(t)) + usize::from(body.contains(t)))
                .sum();
            (score > 0).then_some((score, s))
        })
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().take(limit).map(|(_, s)| s).collect()
}

// ---------------------------------------------------------------------- citations

/// A piece of an answer: words, or a citation of a manual section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Words.
    Text(String),
    /// A `[Manual: <heading>]` mark: the heading as written.
    Cite(String),
}

/// The longest heading a citation names, in characters.
const MAX_HEADING: usize = 100;

/// The heading of a citation written as `Manual: <heading>` or `Manuel : <heading>` (the label
/// in either language, a space before the colon or not).
fn cite_heading(inner: &str) -> Option<&str> {
    let inner = inner.trim_start();
    let label = inner.get(..6)?;
    if !(label.eq_ignore_ascii_case("manual") || label.eq_ignore_ascii_case("manuel")) {
        return None;
    }
    let rest = inner[6..].trim_start().strip_prefix(':')?.trim();
    (!rest.is_empty() && rest.chars().count() <= MAX_HEADING).then_some(rest)
}

/// Splits an answer into its words and its `[Manual: <heading>]` citations. A bracket that is
/// not a citation, or is not closed, stays in the words.
pub fn split_citations(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut words = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let close = after.find([']', '[', '\n']);
        let cite = close
            .filter(|i| after.as_bytes()[*i] == b']')
            .and_then(|i| cite_heading(&after[..i]).map(|h| (h, i)));
        match cite {
            Some((heading, i)) => {
                words.push_str(&rest[..open]);
                if !words.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut words)));
                }
                out.push(Piece::Cite(heading.to_owned()));
                rest = &after[i + 1..];
            }
            None => {
                words.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    words.push_str(rest);
    if !words.is_empty() {
        out.push(Piece::Text(words));
    }
    out
}

/// A link to a section of the manual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiteLink {
    /// What the pane shows (`Manual: Help Mode`, `Manuel : Le mode aide`).
    pub label: String,
    /// What opens it: the anchor of the heading.
    pub section: String,
}

/// An answer with its citations resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cited {
    /// The words: a citation that exists stays in the sentence as its label (and is gone when
    /// it stood on a line of its own, the links below carry it); one that does not exist stays
    /// as plain text.
    pub body: String,
    /// The sections cited that exist, once each, in the order cited.
    pub links: Vec<CiteLink>,
}

/// `Manual: <title>` in the language of the interface.
pub fn cite_label(title: &str) -> String {
    if atomik_ui::i18n::language() == Lang::French {
        format!("Manuel : {title}")
    } else {
        format!("Manual: {title}")
    }
}

/// Resolves the citations of `text` with `exists`, which says whether the manual has a section
/// named by a heading, and gives its title and anchor.
pub fn resolve_with(text: &str, exists: &dyn Fn(&str) -> Option<(String, String)>) -> Cited {
    let pieces = split_citations(text);
    let mut body = String::new();
    let mut links: Vec<CiteLink> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Text(t) => body.push_str(t),
            Piece::Cite(heading) => match exists(heading) {
                Some((title, anchor)) => {
                    let label = cite_label(&title);
                    if !links.iter().any(|l| l.section == anchor) {
                        links.push(CiteLink {
                            label: label.clone(),
                            section: anchor,
                        });
                    }
                    // On a line of its own the link below says it; in a sentence it stays.
                    let before_blank = body.rsplit('\n').next().is_none_or(|l| l.trim().is_empty());
                    let after_blank = match pieces.get(i + 1) {
                        Some(Piece::Text(t)) => {
                            t.split('\n').next().is_none_or(|l| l.trim().is_empty())
                        }
                        Some(Piece::Cite(_)) => false,
                        None => true,
                    };
                    if !(before_blank && after_blank) {
                        body.push_str(&label);
                    }
                }
                None => body.push_str(&cite_label(heading)),
            },
        }
    }
    // Tidy the lines the removed citations left empty.
    let mut tidy = String::new();
    let mut blank = 0;
    for line in body.lines() {
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        tidy.push_str(line.trim_end());
        tidy.push('\n');
    }
    Cited {
        body: tidy.trim().to_owned(),
        links,
    }
}

/// Resolves the citations of `text` against the manual of the interface language, then the
/// other language's (a model may cite a heading in either).
pub fn resolve_citations(text: &str) -> Cited {
    let first = atomik_ui::i18n::language();
    let mut manuals = vec![manual_for(first)];
    for lang in Lang::ALL {
        if lang != first {
            manuals.push(manual_for(lang));
        }
    }
    resolve_with(text, &|heading| {
        let anchor = manuals.iter().find_map(|m| {
            let at = locate(m, heading)?;
            m.heading_at(at).map(|(_, _, anchor)| anchor.to_owned())
        })?;
        // The link says the heading as the interface language's manual has it.
        let title = manuals.iter().find_map(|m| {
            let at = locate(m, &anchor)?;
            m.heading_at(at).map(|(_, title, _)| title)
        })?;
        Some((title, anchor))
    })
}

/// Whether `anchor` names a heading of the manual (in either language).
pub fn anchor_exists(anchor: &str) -> bool {
    Lang::ALL
        .iter()
        .any(|l| locate(&manual_for(*l), anchor).is_some())
}

#[cfg(test)]
mod tests;
