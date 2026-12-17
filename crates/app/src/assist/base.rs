//! The base song: the song as it was before a preview.
//!
//! While a proposal is previewed the document holds the preview as an open trial, but the model
//! must read, and proposals must be drafted against, the song without it. This module owns that
//! pre-preview snapshot. [`BaseCache`] builds it once per document revision (and per preview) and
//! hands it out as a cheap [`BaseSong`]; with no preview showing, a read borrows the live
//! document and clones nothing.

use atomik_model::{Document, RackDoc};
use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::sync::Arc;

/// The song the assistant reads and proposes against, with the revision it had before any
/// preview. It reads as the song itself ([`Deref`] to [`RackDoc`]).
#[derive(Debug, Clone)]
pub struct BaseSong<'a> {
    doc: Held<'a>,
    revision: u64,
}

/// Where the base song's document lives.
#[derive(Debug, Clone)]
enum Held<'a> {
    /// No preview shows: the live document.
    Live(&'a Document),
    /// The snapshot the cache holds, shared.
    Snapshot(Arc<Document>),
}

impl<'a> BaseSong<'a> {
    /// The live document as the base song (no preview shows).
    pub(crate) fn live(doc: &'a Document) -> Self {
        Self {
            revision: doc.revision(),
            doc: Held::Live(doc),
        }
    }

    /// The document with its history, for what applies commands to a copy.
    pub(crate) fn document(&self) -> &Document {
        match &self.doc {
            Held::Live(d) => d,
            Held::Snapshot(d) => d,
        }
    }

    /// The song itself.
    pub fn rack(&self) -> &RackDoc {
        self.document().doc()
    }

    /// The revision the song had before any preview (what a proposal's base revision names).
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl Deref for BaseSong<'_> {
    type Target = RackDoc;

    fn deref(&self) -> &RackDoc {
        self.rack()
    }
}

/// What a held snapshot was built for: the live document's revision and the revision the open
/// preview began at (`None` with no preview). Revisions are never reused, so an equal key is an
/// equal song.
type Key = (u64, Option<u64>);

/// The snapshot of the last request, kept until the document or the preview changes.
#[derive(Debug, Default)]
pub(crate) struct BaseCache {
    held: RefCell<Option<(Key, Arc<Document>, u64)>>,
    /// How many snapshots were built (the tests read it).
    builds: Cell<u32>,
}

impl BaseCache {
    /// The snapshot for `key`: the held one, or the one `build` makes (the document and its
    /// revision), which is then held.
    pub(crate) fn get(
        &self,
        key: Key,
        build: impl FnOnce() -> (Document, u64),
    ) -> BaseSong<'static> {
        let mut held = self.held.borrow_mut();
        if let Some((k, doc, revision)) = held.as_ref()
            && *k == key
        {
            return BaseSong {
                doc: Held::Snapshot(Arc::clone(doc)),
                revision: *revision,
            };
        }
        let (doc, revision) = build();
        let doc = Arc::new(doc);
        self.builds.set(self.builds.get() + 1);
        *held = Some((key, Arc::clone(&doc), revision));
        BaseSong {
            doc: Held::Snapshot(doc),
            revision,
        }
    }

    /// How many snapshots were built so far.
    #[cfg(test)]
    pub(crate) fn builds(&self) -> u32 {
        self.builds.get()
    }
}
