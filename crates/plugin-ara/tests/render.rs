//! The render helper against the strict ARA test plugin, loaded as a VST3 library in the test
//! process and driven through `plugin-vst3` (the identity and the edited render also over a CLAP
//! library, through `plugin-clap`): a playback renderer bound to the document holds one
//! region at a time and `render_patch` drives it block by block with the song's transport.
//!
//! * Identity: with no edit the plug-in says it preserves the signal (so no buffer would be made);
//!   rendered anyway, the buffer is the asset's own samples, bit for bit, for a clip that starts
//!   at frame 0, at an odd frame, after a tempo step and inside a ramp, and for a mono source.
//! * With edits made in the plug-in's editor, the buffer is `ara_core::reference` of those edits,
//!   bit for bit, and a patch of a sub-range leaves every sample outside it untouched.

mod support;

use atomik_ara_api::kARAContentUpdateSignalScopeRemainsUnchanged;
use atomik_plugin_ara::*;
use atomik_plugin_host::AraRoles;
use support::*;

/// Each region of the bed, as `(region id, the source frames it plays)`.
fn regions(song: &Song) -> Vec<(u64, std::ops::Range<u64>)> {
    bed_regions(song)
        .into_iter()
        .map(|(id, _, _, start, frames, _)| (id, start..start + frames))
        .collect()
}

#[test]
fn without_edits_the_plugin_preserves_the_signal_and_a_forced_render_is_the_asset_bit_for_bit() {
    let _t = turn();
    identity_render(Rig::open(ARA));
}

#[test]
fn over_clap_without_edits_the_plugin_preserves_the_signal_and_a_forced_render_is_the_asset_bit_for_bit()
 {
    let _t = turn();
    identity_render(Rig::open_clap(ARA_CLAP));
}

fn identity_render(rig: Rig) {
    let mut bed = Bed::open(&rig, Song::stepped_and_ramped(), Start::Fresh);
    // The plug-in has no edit: it says so, and a host would make no buffer.
    for m in [1, 2] {
        assert_eq!(
            bed.doc.preserving(ModificationId(m)).unwrap(),
            Some(true),
            "modification {m} preserves the signal"
        );
    }
    // A clip at frame 0, at an odd frame, after the tempo step, inside the ramp: all the asset.
    let song = Song::stepped_and_ramped();
    let starts: Vec<u64> = bed_regions(&song).iter().map(|r| r.5).collect();
    assert_eq!(starts[0], 0);
    assert_eq!(starts[1] % 2, 1);
    assert!(starts[2] > song.frame_of_quarter(16.0));
    assert!(
        (song.frame_of_quarter(32.0)..song.frame_of_quarter(48.0)).contains(&starts[3]),
        "region 4 starts inside the ramp"
    );
    for (id, span) in regions(&song) {
        let patch = bed.render(id, None);
        let want = bed.expected(id, None, &[]);
        assert_eq!(patch.start, span.start);
        assert_eq!(
            patch.channels.len(),
            if id == 5 { 1 } else { 2 },
            "a mono source gives one channel when both are the same"
        );
        assert!(
            same_bits(&patch.channels, &want),
            "region {id}: the render is not the asset"
        );
        // A range that starts at an odd frame in the middle of the clip and stops short of its end.
        let inner = span.start + 17..span.end - 3;
        let patch = bed.render(id, Some(inner.clone()));
        assert!(same_bits(
            &patch.channels,
            &bed.expected(id, Some(inner), &[])
        ));
    }
    drop(bed);
    rig.assert_clean();
}

#[test]
fn with_edits_the_buffer_equals_the_reference_bit_for_bit_and_a_patch_touches_only_its_range() {
    let _t = turn();
    edited_render(Rig::open(ARA));
}

#[test]
fn over_clap_with_edits_the_buffer_equals_the_reference_bit_for_bit_and_a_patch_touches_only_its_range()
 {
    let _t = turn();
    edited_render(Rig::open_clap(ARA_CLAP));
}

fn edited_render(rig: Rig) {
    let mut bed = Bed::open(&rig, Song::stepped_and_ramped(), Start::Fresh);

    // The first edit: half the gain over frames 1 000 to 9 000 of every source.
    let first = ((1_000, 9_000), 500, false);
    bed.edit(first.0, first.1, first.2);
    let edits_1 = [edit_of(first.0, first.1, first.2)];
    for m in [1, 2] {
        assert_eq!(
            bed.doc.preserving(ModificationId(m)).unwrap(),
            Some(false),
            "an edit made the plug-in stop preserving the signal"
        );
    }
    let song = Song::stepped_and_ramped();
    for (id, _) in regions(&song) {
        let patch = bed.render(id, None);
        assert!(
            same_bits(&patch.channels, &bed.expected(id, None, &edits_1)),
            "region {id} after the first edit"
        );
    }
    // The part of region 1 the edit touches really differs from the asset.
    let touched = bed.render(1, None);
    assert!(!same_bits(&touched.channels, &bed.expected(1, None, &[])));

    // The whole buffer of region 1 as it is now; then a second edit (inverted, frames 3 000 to
    // 4 000), and a patch of a sub-range of the buffer only.
    let mut buffer = touched.channels.clone();
    let second = ((3_000, 4_000), 1_000, true);
    bed.edit(second.0, second.1, second.2);
    let edits_2 = [edits_1[0], edit_of(second.0, second.1, second.2)];
    let sub = 2_500..4_500u64;
    let patch = bed.render(1, Some(sub.clone()));
    assert!(same_bits(
        &patch.channels,
        &bed.expected(1, Some(sub.clone()), &edits_2)
    ));
    patch
        .apply(0, &mut buffer)
        .expect("the patch lies inside the buffer");
    let now = bed.expected(1, None, &edits_2);
    let before = bed.expected(1, None, &edits_1);
    for c in 0..2 {
        for i in 0..buffer[c].len() {
            let want = if sub.contains(&(i as u64)) {
                now[c][i]
            } else {
                before[c][i]
            };
            assert_eq!(
                buffer[c][i].to_bits(),
                want.to_bits(),
                "channel {c} frame {i}: inside the patch the new render, outside the old one"
            );
        }
    }
    // The second edit changed something inside the patch, so the check above means something.
    assert!(
        (3_000..4_000).any(|i| now[0][i].to_bits() != before[0][i].to_bits()),
        "the second edit changes the frames it covers"
    );
    // Every region, whole, equals the reference of both edits.
    for (id, _) in regions(&song) {
        let patch = bed.render(id, None);
        assert!(
            same_bits(&patch.channels, &bed.expected(id, None, &edits_2)),
            "region {id} after both edits"
        );
    }
    drop(bed);
    rig.assert_clean();
}

#[test]
fn the_plugin_tells_the_host_the_signal_changed_when_an_edit_is_made() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let mut bed = Bed::open(&rig, Song::stepped_and_ramped(), Start::Fresh);
    let events = bed
        .editor
        .edit(&mut bed.doc, (100, 900), 250, false, &[1, 2]);
    let signal_changed = |m: u64| {
        events.iter().any(|e| {
            matches!(e, AraEvent::ModificationChanged { modification, flags, .. }
                if modification.0 == m && flags & kARAContentUpdateSignalScopeRemainsUnchanged == 0)
        })
    };
    assert!(signal_changed(1) && signal_changed(2));
    drop(bed);
    rig.assert_clean();
}

#[test]
fn a_renderer_takes_its_regions_only_while_inactive_and_only_with_the_role() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let mut bed = Bed::open(&rig, Song::stepped_and_ramped(), Start::Fresh);
    let handle = bed.doc.region_handle(RegionId(1)).unwrap();
    // The editor instance is active (it holds its processor): a playback renderer's regions may
    // not change then.
    assert!(
        bed.editor
            .instance
            .ara_set_playback_regions(&[handle])
            .is_err()
    );
    // An instance with no playback role has no playback renderer to give regions to.
    let mut view_only = Bound::new(&rig, &bed.doc, AraRoles::EDITOR_VIEW);
    assert!(
        view_only
            .instance
            .ara_set_playback_regions(&[handle])
            .is_err()
    );
    // The renderer takes none, then one, then another: each time exactly the ones given.
    for regions in [vec![], vec![1], vec![1, 2], vec![2], vec![]] {
        let handles: Vec<_> = regions
            .iter()
            .map(|r| bed.doc.region_handle(RegionId(*r)).unwrap())
            .collect();
        bed.renderer
            .instance
            .ara_set_playback_regions(&handles)
            .expect("the inactive renderer takes its regions");
    }
    drop(view_only);
    drop(bed);
    rig.assert_clean();
}
