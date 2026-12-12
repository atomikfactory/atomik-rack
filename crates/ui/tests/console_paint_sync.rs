//! A console frame of a document that has not changed does not read the document again: a big
//! song paid its whole strip sync on every repainted frame.

mod support;

use atomik_ui::DisplayList;
use support::console::{console_doc, console_registry, console_view};

#[test]
fn a_frame_of_an_unchanged_document_skips_the_sync() {
    let (doc, reg) = (console_doc(), console_registry());
    let mut v = console_view(&doc, &reg);
    v.set_doc_revision(Some(7));
    v.paint(&mut DisplayList::new(), &doc, &reg);
    let after_first = v.sync_count();
    v.paint(&mut DisplayList::new(), &doc, &reg);
    v.set_meters(&[]);
    v.set_scroll_x(10.0);
    v.paint(&mut DisplayList::new(), &doc, &reg);
    assert_eq!(v.sync_count(), after_first, "an unchanged frame synced");
    // A new revision, a setter a sync reads, and a view told nothing all sync.
    v.set_doc_revision(Some(8));
    v.paint(&mut DisplayList::new(), &doc, &reg);
    assert_eq!(v.sync_count(), after_first + 1);
    v.set_selected_strips(&[]);
    v.paint(&mut DisplayList::new(), &doc, &reg);
    assert_eq!(v.sync_count(), after_first + 2);
    v.set_doc_revision(None);
    v.paint(&mut DisplayList::new(), &doc, &reg);
    v.paint(&mut DisplayList::new(), &doc, &reg);
    assert_eq!(v.sync_count(), after_first + 4);
}
