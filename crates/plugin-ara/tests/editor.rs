//! The editor of an ARA document against the strict ARA test plugin, loaded as a VST3 library in
//! the test process: the editor renderer is told which region sequences it may preview, the
//! editor view is told what the host has selected, and the plug-in's own checks (a sequence held
//! twice, a selection of something that is not in the document, a call from the wrong thread)
//! report nothing.

mod support;

use atomik_plugin_ara::*;
use atomik_plugin_host::{
    AraRoles, AraSelection, AraSequenceRef, BackendError, PluginEvent, PluginEventKind,
};
use atomik_test_ara_core::instance::params;
use support::*;

fn param(id: u32, value: f64) -> PluginEvent {
    PluginEvent {
        offset: 0,
        kind: PluginEventKind::Param { id, value },
    }
}

/// The editor's trigger for the host's selection: the edit goes to what is selected, not to
/// everything.
fn apply_to_selection(editor: &mut Bound, span: (u64, u64)) {
    editor.block(&[
        param(params::SEL_START, span.0 as f64),
        param(params::SEL_END, span.1 as f64),
        param(params::GAIN, 500.0),
        param(params::FLIP, 0.0),
        param(params::APPLY, 0.0),
    ]);
    editor.block(&[param(params::APPLY, 1.0)]);
}

/// The modifications the plug-in reported changed, once it has reported at least `at_least`.
fn changed(doc: &mut DocumentController, at_least: usize) -> Vec<u64> {
    let events = poll_until(doc, "the plug-in to report the edit", |events| {
        events
            .iter()
            .filter(|e| matches!(e, AraEvent::ModificationChanged { .. }))
            .count()
            >= at_least
    });
    let mut out: Vec<u64> = events
        .iter()
        .filter_map(|e| match e {
            AraEvent::ModificationChanged { modification, .. } => Some(modification.0),
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[test]
fn the_editor_renderer_holds_exactly_the_sequences_it_is_told() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (_host, mut doc) = open_document(&rig, "Atomik Test ARA", files());
    go(&mut doc, &base());
    let mut editor = Bound::new(&rig, &doc, AraRoles::ALL);
    let handle = |n: u64| doc.sequence_handle(SequenceId(n)).expect("a sequence");
    assert_eq!(doc.sequence_handle(SequenceId(99)), None);

    // Added, then one let go of, then the same list again (nothing to add or remove: held twice
    // would be reported), then none, then both again; the editor may be active meanwhile.
    editor.activate();
    for scope in [
        vec![handle(1), handle(2)],
        vec![handle(2)],
        vec![handle(2)],
        vec![],
        vec![handle(2), handle(1)],
    ] {
        editor
            .instance
            .ara_set_editor_scope(&scope)
            .expect("the editor renderer takes its scope");
    }
    rig.assert_clean();
}

#[test]
fn the_editor_view_is_told_the_selection_and_an_edit_goes_to_what_is_selected() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (_host, mut doc) = open_document(&rig, "Atomik Test ARA", files());
    let mut graph = base();
    go(&mut doc, &graph);
    let mut editor = Bound::new(&rig, &doc, AraRoles::ALL);
    editor.activate();
    let region3 = doc.region_handle(RegionId(3)).expect("a region");
    let sequence1 = doc.sequence_handle(SequenceId(1)).expect("a sequence");

    // One region: region 3 is the only one of modification 2.
    editor
        .instance
        .ara_select(&AraSelection {
            regions: vec![region3],
            sequences: vec![],
            range: None,
        })
        .expect("the editor view takes the selection");
    apply_to_selection(&mut editor, (100, 900));
    assert_eq!(
        changed(&mut doc, 1),
        vec![2],
        "only the selected clip's edit"
    );

    // A track: regions 1 and 2 are on it, of modifications 1 and 3. A time range may come with
    // it.
    editor
        .instance
        .ara_select(&AraSelection {
            regions: vec![],
            sequences: vec![sequence1],
            range: Some((1.0, 2.0)),
        })
        .expect("the editor view takes the selection");
    apply_to_selection(&mut editor, (100, 900));
    assert_eq!(changed(&mut doc, 2), vec![1, 3], "every clip of the track");

    // The empty selection replaces the last one: an edit made for the selection changes
    // nothing. The plug-in reports from its model update, which an edit cycle of the host runs.
    editor
        .instance
        .ara_select(&AraSelection::default())
        .expect("the editor view takes an empty selection");
    apply_to_selection(&mut editor, (100, 900));
    graph.sequences.get_mut(&SequenceId(2)).unwrap().name = "Renamed".into();
    go(&mut doc, &graph);
    let events = doc.poll().expect("the document polls");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AraEvent::ModificationChanged { .. })),
        "nothing was selected: {events:?}"
    );
    rig.assert_clean();
}

#[test]
fn an_instance_without_the_role_refuses() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (_host, mut doc) = open_document(&rig, "Atomik Test ARA", files());
    go(&mut doc, &base());

    // A playback renderer has neither an editor renderer nor an editor view.
    let sequence = doc.sequence_handle(SequenceId(1)).unwrap();
    let mut renderer = Bound::new(&rig, &doc, AraRoles::PLAYBACK);
    assert!(matches!(
        renderer.instance.ara_set_editor_scope(&[sequence]),
        Err(BackendError::Unsupported(_))
    ));
    assert!(matches!(
        renderer.instance.ara_select(&AraSelection::default()),
        Err(BackendError::Unsupported(_))
    ));

    // An editor view alone has no editor renderer.
    let editor_only = Bound::new(&rig, &doc, AraRoles::EDITOR_VIEW);
    assert!(matches!(
        editor_only.instance.ara_roles(),
        Some(roles) if roles.contains(AraRoles::EDITOR_VIEW)
    ));
    let mut editor_only = editor_only;
    assert!(matches!(
        editor_only
            .instance
            .ara_set_editor_scope(&[AraSequenceRef(1)]),
        Err(BackendError::Unsupported(_))
    ));
    rig.assert_clean();
}
