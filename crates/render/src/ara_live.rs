//! The renders of ARA edits that are newer than the saved ones: what the live song plays.
//!
//! The model's playing-source rule ([`atomik_model::AraDoc::playing_source`]) knows the saved
//! render of an edit. The app keeps, in memory, buffers that were rendered since (and have not
//! been saved yet). [`AraLive`] carries them to the song builder
//! ([`crate::project::song_input_live_ara`]): [`AraLive::overlay`] gives the document's ARA data
//! with each live edit's render pointing at a pool key of its own, and [`AraLive::asset`] finds
//! the buffer under that key. The rule, the flattening and the warp jobs then run unchanged, so
//! a clip plays the live buffer exactly as it would play a file that holds the same audio.
//!
//! The pool key names the edit, the generation and the buffer's revision, so a warp job of an
//! ARA clip (whose key hashes the asset name) is made again whenever the buffer changed.

use atomik_engine::SongAsset;
use atomik_model::{AraDoc, AraEditId, AraRender};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// One live buffer: source frames `start .. start + frames` of the edit's asset.
#[derive(Debug, Clone)]
pub struct LiveRender {
    /// The first source frame the buffer holds (the first frame of [`LiveRender::asset`]).
    pub start: u64,
    /// How many source frames of the buffer hold sound a clip may read: the buffer may be
    /// longer, a clip that reads past `start + frames` plays what the saved data say.
    pub frames: u64,
    /// The generation of the edit the buffer was made at.
    pub generation: u64,
    /// Counts the changes of the buffer (every patch), so the pool key is new each time.
    pub revision: u64,
    /// The samples, in source time, immutable (a patch makes a new one).
    pub asset: SongAsset,
}

impl LiveRender {
    /// The pool key the buffer is played under.
    pub fn key(&self, edit: AraEditId) -> String {
        format!(
            "ara:{:016x}:{:016x}:{:016x}",
            edit.0, self.generation, self.revision
        )
    }
}

/// The live buffers of a song by edit.
#[derive(Debug, Clone, Default)]
pub struct AraLive {
    renders: BTreeMap<AraEditId, LiveRender>,
    assets: BTreeMap<String, SongAsset>,
}

impl AraLive {
    /// No live buffer: the saved renders play.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the live buffer of `edit`.
    pub fn insert(&mut self, edit: AraEditId, render: LiveRender) {
        self.assets.insert(render.key(edit), render.asset.clone());
        self.renders.insert(edit, render);
    }

    /// Every live buffer by its pool key.
    pub fn assets(&self) -> impl Iterator<Item = (&String, &SongAsset)> {
        self.assets.iter()
    }

    /// Whether there is no live buffer.
    pub fn is_empty(&self) -> bool {
        self.renders.is_empty()
    }

    /// The live buffer of `edit`.
    pub fn get(&self, edit: AraEditId) -> Option<&LiveRender> {
        self.renders.get(&edit)
    }

    /// The buffer played under the pool key `key`, with the key as stored.
    pub fn asset(&self, key: &str) -> Option<(&String, &SongAsset)> {
        self.assets.get_key_value(key)
    }

    /// `ara` with the render of every live edit replaced by its live buffer. Borrowed as it is
    /// when nothing is live, so a project without ARA edits builds exactly what it always did.
    /// An edit the document no longer has is ignored.
    pub fn overlay<'a>(&self, ara: &'a AraDoc) -> Cow<'a, AraDoc> {
        if self.renders.keys().all(|id| !ara.edits.contains_key(id)) {
            return Cow::Borrowed(ara);
        }
        let mut out = ara.clone();
        for (id, live) in &self.renders {
            if let Some(edit) = out.edits.get_mut(id) {
                edit.render = Some(AraRender {
                    asset: live.key(*id),
                    start: live.start,
                    frames: live.frames.min(live.asset.frames()),
                    generation: live.generation,
                });
            }
        }
        Cow::Owned(out)
    }
}

thread_local! {
    static SCOPE: RefCell<AraLive> = RefCell::new(AraLive::new());
}

/// Runs `f` with `live` as the live ARA buffers of every render this thread makes meanwhile (an
/// export, a freeze, the stems): a render that is not given buffers of its own plays them, so it
/// bounces what the session plays and not the last saved renders. The scope ends with `f`,
/// whatever way it ends; scopes nest, the inner one wins. Nothing here depends on time: the same
/// buffers give the same bits.
pub fn with_live<R>(live: AraLive, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<AraLive>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(old) = self.0.take() {
                SCOPE.with(|s| *s.borrow_mut() = old);
            }
        }
    }
    let _restore = Restore(Some(SCOPE.with(|s| s.replace(live))));
    f()
}

/// The buffers of the scope of this thread ([`with_live`]), empty outside one.
pub(crate) fn scoped() -> AraLive {
    SCOPE.with(|s| s.borrow().clone())
}
