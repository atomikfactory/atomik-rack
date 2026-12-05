//! The conversation of a project: what the pane shows ([`Entry`]) and what the model has been
//! told ([`Chat::messages`]), and where it is kept.
//!
//! A conversation is kept per project in the application's data folder, keyed by the project
//! file's path ([`ChatStore`]), or not at all (the setting "keep none"). An untitled song's
//! conversation lasts for this run. It is **never** in the project file, and it never holds a key:
//! a key is read by the transport when a request is sent and goes nowhere else.

use super::ends::EndKind;
use atomik_ai::{Message, Part, Role};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The most entries a saved conversation keeps (the oldest go first).
pub const MAX_ENTRIES: usize = 400;
/// The most messages a saved conversation keeps (cut at the start of a turn).
pub const MAX_MESSAGES: usize = 240;

/// One line of the conversation as the pane shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Entry {
    /// What the user wrote.
    User(String),
    /// What the model wrote (grows while it streams).
    Assistant(String),
    /// The quiet line of the tools used: "Read the song", "Drafted a proposal".
    Activity(Vec<String>),
    /// A proposal card.
    Card {
        /// The proposal (`p3`).
        proposal: String,
        /// Its title, for a card whose proposal is gone (an earlier run).
        title: String,
    },
    /// What a request cost.
    Cost {
        /// Input tokens.
        input: u64,
        /// Output tokens.
        output: u64,
        /// Dollars, when the model has a price.
        cost: Option<f64>,
        /// The provider is this computer.
        local: bool,
    },
    /// How the request ended, when there is something to say.
    End(EndKind),
}

/// A project's conversation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chat {
    /// What the pane shows.
    pub entries: Vec<Entry>,
    /// What the model has been told, for the next request.
    pub messages: Vec<Message>,
    revision: u64,
}

impl Chat {
    /// A count that changes whenever something the pane shows changed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Notes a change.
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.messages.is_empty()
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.messages.clear();
        self.touch();
    }

    /// Adds a line.
    pub fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
        self.touch();
    }

    /// Adds a tool's quiet line, merged into the one before it when that is one too.
    pub fn push_activity(&mut self, label: &str) {
        if let Some(Entry::Activity(labels)) = self.entries.last_mut() {
            if labels.last().map(String::as_str) != Some(label) {
                labels.push(label.to_owned());
            }
        } else {
            self.entries.push(Entry::Activity(vec![label.to_owned()]));
        }
        self.touch();
    }

    /// Adds streamed text to the answer being written, or starts one.
    pub fn push_text(&mut self, text: &str, continuing: bool) {
        match self.entries.last_mut() {
            Some(Entry::Assistant(t)) if continuing => t.push_str(text),
            _ => self.entries.push(Entry::Assistant(text.to_owned())),
        }
        self.touch();
    }

    /// Cuts the conversation to what is worth keeping: the last [`MAX_ENTRIES`] entries and the
    /// last [`MAX_MESSAGES`] messages, the latter from the start of a turn.
    pub fn compact(&mut self) {
        if self.entries.len() > MAX_ENTRIES {
            let cut = self.entries.len() - MAX_ENTRIES;
            self.entries.drain(..cut);
        }
        if self.messages.len() > MAX_MESSAGES {
            let from = self.messages.len() - MAX_MESSAGES;
            let start = self.messages[from..]
                .iter()
                .position(|m| {
                    m.role == Role::User && m.parts.iter().any(|p| matches!(p, Part::Text(_)))
                })
                .map_or(self.messages.len(), |i| from + i);
            self.messages.drain(..start);
        }
    }
}

/// The file of one conversation.
#[derive(Debug, Serialize, Deserialize)]
struct ChatFile {
    version: u32,
    /// The project it belongs to (to tell a hash clash apart).
    project: String,
    entries: Vec<Entry>,
    messages: Vec<Message>,
}

const VERSION: u32 = 1;

/// Where the conversations are kept: one file per project in a folder of the application's data.
#[derive(Debug, Clone, Default)]
pub struct ChatStore {
    dir: Option<PathBuf>,
}

/// A stable 64-bit hash of a text (FNV-1a): the same project path gives the same file name on
/// every run.
fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

impl ChatStore {
    /// A store in `dir` (`None`: nothing is read or written).
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    fn file_of(&self, project: &Path) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        Some(dir.join(format!("{:016x}.json", fnv(&project.to_string_lossy()))))
    }

    /// The saved conversation of `project`, if there is a readable one.
    pub fn load(&self, project: &Path) -> Option<Chat> {
        let path = self.file_of(project)?;
        let text = std::fs::read_to_string(path).ok()?;
        let file: ChatFile = serde_json::from_str(&text).ok()?;
        if file.version != VERSION || file.project != project.to_string_lossy() {
            return None;
        }
        Some(Chat {
            entries: file.entries,
            messages: file.messages,
            revision: 0,
        })
    }

    /// Keeps `chat` for `project`. An empty conversation removes the file.
    ///
    /// # Errors
    /// The file could not be written (in words).
    pub fn save(&self, project: &Path, chat: &Chat) -> Result<(), String> {
        let Some(path) = self.file_of(project) else {
            return Ok(());
        };
        if chat.is_empty() {
            let _ = std::fs::remove_file(path);
            return Ok(());
        }
        let mut chat = chat.clone();
        chat.compact();
        let file = ChatFile {
            version: VERSION,
            project: project.to_string_lossy().into_owned(),
            entries: chat.entries,
            messages: chat.messages,
        };
        let text = serde_json::to_string(&file).map_err(|e| e.to_string())?;
        atomik_ai::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("atomik-chat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_conversation_round_trips_per_project() {
        let d = dir("round");
        let store = ChatStore::new(Some(d.clone()));
        let a = Path::new("C:/songs/a.atomik");
        let b = Path::new("C:/songs/b.atomik");
        let mut chat = Chat::default();
        chat.push(Entry::User("hello".into()));
        chat.messages.push(Message::user_text("hello"));
        store.save(a, &chat).unwrap();
        assert_eq!(store.load(a).unwrap().entries, chat.entries);
        assert_eq!(store.load(a).unwrap().messages, chat.messages);
        assert!(store.load(b).is_none(), "another project has its own");
        store.save(a, &Chat::default()).unwrap();
        assert!(
            store.load(a).is_none(),
            "an empty conversation leaves no file"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_store_without_a_folder_keeps_nothing() {
        let store = ChatStore::new(None);
        let mut chat = Chat::default();
        chat.push(Entry::User("x".into()));
        store.save(Path::new("a"), &chat).unwrap();
        assert!(store.load(Path::new("a")).is_none());
    }

    #[test]
    fn activity_lines_merge_and_text_streams_into_one_entry() {
        let mut c = Chat::default();
        c.push_activity("Read the song");
        c.push_activity("Read the song");
        c.push_activity("Drafted a proposal");
        assert_eq!(
            c.entries,
            vec![Entry::Activity(vec![
                "Read the song".into(),
                "Drafted a proposal".into()
            ])]
        );
        c.push_text("Hel", false);
        c.push_text("lo", true);
        assert_eq!(c.entries[1], Entry::Assistant("Hello".into()));
        c.push_text("again", false);
        assert_eq!(c.entries.len(), 3);
    }

    #[test]
    fn compacting_cuts_messages_at_a_turn_start() {
        let mut c = Chat::default();
        for i in 0..MAX_MESSAGES {
            c.messages.push(Message::user_text(format!("u{i}")));
            c.messages.push(Message::assistant_text(format!("a{i}")));
        }
        c.compact();
        assert!(c.messages.len() <= MAX_MESSAGES);
        assert_eq!(c.messages[0].role, Role::User);
    }
}
