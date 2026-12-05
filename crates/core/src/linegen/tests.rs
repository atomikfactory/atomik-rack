//! Tests of the bassline and melody generators: the musical rules as properties over random
//! seeds, keys and chord timelines, and goldens of a few seeded results written as notes.

use super::*;
use crate::theory::{ChordKind, Scale, ScaleKind};
use proptest::prelude::*;

const SPB: u32 = 16;

fn chord(root: u8, kind: ChordKind) -> Chord {
    Chord::new(root, kind)
}

fn span(start: u32, len: u32, c: Chord) -> ChordSpan {
    ChordSpan {
        start,
        len,
        chord: c,
    }
}

/// Am F C G, two bars each.
fn pop_timeline() -> Vec<ChordSpan> {
    vec![
        span(0, 32, chord(9, ChordKind::Minor)),
        span(32, 32, chord(5, ChordKind::Major)),
        span(64, 32, chord(0, ChordKind::Major)),
        span(96, 32, chord(7, ChordKind::Major)),
    ]
}

fn bass_opts(pattern: BassPattern, density: f32, seed: u64, total: u32) -> BassOptions {
    BassOptions {
        pattern,
        low: 28,
        high: 52,
        density,
        seed,
        steps_per_bar: SPB,
        total_steps: total,
        kick: (0..total).step_by(8).collect(),
    }
}

fn melody_opts(scale: Scale, seed: u64, total: u32) -> MelodyOptions {
    MelodyOptions {
        scale,
        low: 60,
        high: 84,
        contour: Contour::Arch,
        density: 0.5,
        motif_bars: 2,
        chord_tone_weight: 0.7,
        feel: Feel::Straight,
        seed,
        steps_per_bar: SPB,
        total_steps: total,
    }
}

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// A line as text, one note per line: `bar.beat.16th key len vel` (bar and beat from 1).
fn text(notes: &[LineNote]) -> String {
    let mut out = String::new();
    for n in notes {
        let bar = n.start / SPB + 1;
        let beat = n.start % SPB / 4 + 1;
        let sixteenth = n.start % 4 + 1;
        out.push_str(&format!(
            "{bar}.{beat}.{sixteenth} {}{} {} {}\n",
            NAMES[usize::from(n.key % 12)],
            i32::from(n.key / 12) - 1,
            n.len,
            n.vel
        ));
    }
    out
}

fn golden(name: &str, actual: &str) {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/linegen")
        .join(name);
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| {
            panic!(
                "missing golden {}; run with ATOMIK_UPDATE_GOLDEN=1",
                path.display()
            )
        })
        .replace("\r\n", "\n");
    assert!(
        expected == actual,
        "{} differs (regenerate with ATOMIK_UPDATE_GOLDEN=1)\n--- expected\n{expected}\n--- actual\n{actual}",
        path.display()
    );
}

fn well_formed(notes: &[LineNote], total: u32) {
    for w in notes.windows(2) {
        assert!(
            w[0].start + w[0].len <= w[1].start,
            "overlap: {:?} {:?}",
            w[0],
            w[1]
        );
    }
    for n in notes {
        assert!(n.len >= 1 && n.start + n.len <= total, "{n:?} over {total}");
        assert!((1..=127).contains(&n.vel));
    }
}

fn arb_chords() -> impl Strategy<Value = Vec<ChordSpan>> {
    proptest::collection::vec((0u8..12, 0usize..21, 0u32..200, 1u32..80), 0..7).prop_map(|v| {
        v.into_iter()
            .map(|(root, kind, start, len)| {
                span(
                    start,
                    len,
                    chord(root, ChordKind::ALL[kind % ChordKind::ALL.len()]),
                )
            })
            .collect()
    })
}

fn arb_pattern() -> impl Strategy<Value = BassPattern> {
    (0usize..6).prop_map(|i| BassPattern::ALL[i])
}

fn arb_scale() -> impl Strategy<Value = Scale> {
    (0u8..12, 0usize..16).prop_map(|(r, k)| Scale::new(r, ScaleKind::ALL[k]))
}

// ------------------------------------------------------------------------------ the bassline

#[test]
fn ids_round_trip() {
    for p in BassPattern::ALL {
        assert_eq!(BassPattern::from_id(p.id()), Some(p));
    }
    for c in Contour::ALL {
        assert_eq!(Contour::from_id(c.id()), Some(c));
    }
    for f in Feel::ALL {
        assert_eq!(Feel::from_id(f.id()), Some(f));
    }
    assert_eq!(BassPattern::from_id("nope"), None);
}

#[test]
fn the_timeline_is_sorted_cut_and_gap_kept() {
    let c = chord(0, ChordKind::Major);
    let spans = normalise_chords(
        &[
            span(20, 40, c),
            span(0, 30, c),
            span(5, 0, c),
            span(90, 10, c),
        ],
        96,
    );
    assert_eq!(
        spans.iter().map(|s| (s.start, s.len)).collect::<Vec<_>>(),
        [(0, 20), (20, 40), (90, 6)]
    );
}

#[test]
fn root_patterns_start_every_chord_on_its_root() {
    for pattern in [
        BassPattern::Root,
        BassPattern::RootFifth,
        BassPattern::Octave,
        BassPattern::Syncopated,
        BassPattern::FollowKick,
        BassPattern::Walking,
    ] {
        for density in [0.0, 0.5, 1.0] {
            let notes = bassline(&pop_timeline(), &bass_opts(pattern, density, 3, 128));
            for sp in pop_timeline() {
                let first = notes.iter().find(|n| n.start == sp.start).unwrap();
                assert_eq!(first.key % 12, sp.chord.root, "{pattern:?} {density}");
            }
        }
    }
}

#[test]
fn a_slash_chord_puts_its_bass_note_down() {
    let timeline = [span(0, 32, chord(0, ChordKind::Major).over(4))];
    let notes = bassline(&timeline, &bass_opts(BassPattern::Root, 0.5, 1, 32));
    assert_eq!(notes[0].key % 12, 4);
}

#[test]
fn nothing_crosses_a_chord_change_and_a_gap_is_a_rest() {
    let timeline = [
        span(0, 20, chord(2, ChordKind::Minor)),
        span(40, 24, chord(7, ChordKind::Major)),
    ];
    for pattern in BassPattern::ALL {
        let notes = bassline(&timeline, &bass_opts(pattern, 1.0, 9, 64));
        well_formed(&notes, 64);
        for n in &notes {
            let sp = timeline
                .iter()
                .find(|s| n.start >= s.start && n.start < s.end())
                .expect("a note outside every chord");
            assert!(n.start + n.len <= sp.end(), "{pattern:?} {n:?}");
        }
    }
}

#[test]
fn follow_kick_plays_on_the_kick_and_on_chord_changes_only() {
    let mut o = bass_opts(BassPattern::FollowKick, 1.0, 4, 128);
    o.kick = vec![0, 6, 10, 32, 38, 64, 70, 96, 102];
    let notes = bassline(&pop_timeline(), &o);
    assert!(!notes.is_empty());
    for n in &notes {
        assert!(o.kick.contains(&n.start), "{n:?}");
    }
    let none = bassline(
        &pop_timeline(),
        &BassOptions {
            kick: Vec::new(),
            ..o
        },
    );
    assert_eq!(none.len(), 4, "only the chord changes");
}

#[test]
fn walking_leads_into_the_next_chord_by_a_semitone() {
    let timeline = pop_timeline();
    let mut checked = 0;
    for seed in 0..40 {
        let notes = bassline(&timeline, &bass_opts(BassPattern::Walking, 0.5, seed, 128));
        for (i, sp) in timeline.iter().enumerate().take(3) {
            let last = notes
                .iter()
                .rev()
                .find(|n| n.start < sp.end() && n.start >= sp.start)
                .unwrap();
            let next = timeline[i + 1].chord.root;
            let d = (i32::from(last.key % 12) - i32::from(next)).rem_euclid(12);
            assert!(d == 1 || d == 11, "seed {seed} chord {i}: {last:?}");
            checked += 1;
        }
    }
    assert_eq!(checked, 120);
}

#[test]
fn walking_on_the_beats_plays_chord_tones() {
    let timeline = pop_timeline();
    for seed in 0..20 {
        let notes = bassline(&timeline, &bass_opts(BassPattern::Walking, 0.5, seed, 128));
        for sp in &timeline {
            let mask = chord_mask(sp.chord);
            let body: Vec<&LineNote> = notes
                .iter()
                .filter(|n| n.start >= sp.start && n.start < sp.end())
                .collect();
            // Every beat but the approach note is a chord tone.
            for n in &body[..body.len() - 1] {
                assert!(mask & (1 << (n.key % 12)) != 0, "seed {seed} {n:?}");
            }
        }
    }
}

#[test]
fn goldens_of_the_basslines() {
    for (name, pattern, density) in [
        ("bass_root_fifth.txt", BassPattern::RootFifth, 0.5),
        ("bass_walking.txt", BassPattern::Walking, 0.5),
        ("bass_syncopated.txt", BassPattern::Syncopated, 0.5),
        ("bass_follow_kick.txt", BassPattern::FollowKick, 0.8),
    ] {
        let notes = bassline(&pop_timeline(), &bass_opts(pattern, density, 7, 128));
        golden(name, &text(&notes));
    }
}

proptest! {
    #[test]
    fn bass_stays_in_range_and_is_well_formed(
        chords in arb_chords(),
        pattern in arb_pattern(),
        low in 0u8..120,
        high in 0u8..127,
        density in 0.0f32..=1.0,
        seed in any::<u64>(),
        total in 0u32..300,
        spb in 1u32..80,
    ) {
        let mut o = bass_opts(pattern, density, seed, total);
        o.low = low;
        o.high = high;
        o.steps_per_bar = spb;
        let notes = bassline(&chords, &o);
        let (lo, hi) = (low.min(high), low.max(high));
        well_formed(&notes, total);
        for n in &notes {
            prop_assert!((lo..=hi).contains(&n.key), "{n:?} outside {lo}..={hi}");
        }
        let spans = normalise_chords(&chords, total);
        for n in &notes {
            let sp = spans.iter().find(|s| n.start >= s.start && n.start < s.end());
            prop_assert!(sp.is_some_and(|s| n.start + n.len <= s.end()), "{n:?} crosses a change");
        }
    }

    #[test]
    fn bass_roots_land_on_chord_changes_for_the_root_patterns(
        chords in arb_chords(),
        pattern in 0usize..3,
        low in 20u8..50,
        density in 0.0f32..=1.0,
        seed in any::<u64>(),
    ) {
        let mut o = bass_opts(BassPattern::ALL[pattern], density, seed, 300);
        o.low = low;
        o.high = low + 12;
        let notes = bassline(&chords, &o);
        for sp in normalise_chords(&chords, 300) {
            let first = notes.iter().find(|n| n.start == sp.start).expect("a note on the change");
            prop_assert_eq!(first.key % 12, sp.chord.bass.unwrap_or(sp.chord.root));
        }
    }

    #[test]
    fn bass_is_deterministic_per_seed(
        chords in arb_chords(),
        pattern in arb_pattern(),
        density in 0.0f32..=1.0,
        seed in any::<u64>(),
    ) {
        let o = bass_opts(pattern, density, seed, 256);
        prop_assert_eq!(bassline(&chords, &o), bassline(&chords, &o));
    }

    #[test]
    fn a_higher_bass_density_never_has_fewer_notes(
        chords in arb_chords(),
        pattern in arb_pattern(),
        a in 0.0f32..=1.0,
        b in 0.0f32..=1.0,
        seed in any::<u64>(),
    ) {
        let (lo, hi) = (a.min(b), a.max(b));
        let few = bassline(&chords, &bass_opts(pattern, lo, seed, 256)).len();
        let many = bassline(&chords, &bass_opts(pattern, hi, seed, 256)).len();
        prop_assert!(few <= many, "{pattern:?} {lo} gave {few}, {hi} gave {many}");
    }
}

#[test]
fn bass_density_changes_the_count() {
    for pattern in [
        BassPattern::Root,
        BassPattern::Walking,
        BassPattern::Syncopated,
    ] {
        let low = bassline(&pop_timeline(), &bass_opts(pattern, 0.0, 5, 128)).len();
        let high = bassline(&pop_timeline(), &bass_opts(pattern, 1.0, 5, 128)).len();
        assert_eq!(low, 4, "{pattern:?}: a note per chord at density 0");
        assert!(high > 16, "{pattern:?}: {high}");
    }
}

#[test]
fn no_chords_or_no_time_is_silence_and_one_chord_works() {
    for pattern in BassPattern::ALL {
        assert!(bassline(&[], &bass_opts(pattern, 0.5, 1, 64)).is_empty());
        let one = [span(0, 64, chord(4, ChordKind::MinorSeventh))];
        assert!(bassline(&one, &bass_opts(pattern, 0.5, 1, 0)).is_empty());
        let notes = bassline(&one, &bass_opts(pattern, 0.5, 1, 64));
        assert!(!notes.is_empty(), "{pattern:?}");
        well_formed(&notes, 64);
    }
}

// ------------------------------------------------------------------------------- the melody

fn degrees(scale: Scale, a: u8, b: u8) -> i32 {
    scale.degrees_between(a, b)
}

#[test]
fn goldens_of_the_melodies() {
    let c_major = Scale::new(0, ScaleKind::Major);
    let a_minor = Scale::new(9, ScaleKind::NaturalMinor);
    let arch = melody(&pop_timeline_in_c(), &melody_opts(c_major, 11, 128));
    golden("melody_arch_c_major.txt", &text(&arch));
    let mut o = melody_opts(a_minor, 5, 128);
    o.contour = Contour::Rising;
    o.feel = Feel::Syncopated;
    o.motif_bars = 1;
    golden(
        "melody_rising_a_minor.txt",
        &text(&melody(&pop_timeline(), &o)),
    );
    let mut o = melody_opts(a_minor, 2, 64);
    o.contour = Contour::Wave;
    o.density = 0.2;
    golden("melody_wave_sparse.txt", &text(&melody(&[], &o)));
}

fn pop_timeline_in_c() -> Vec<ChordSpan> {
    vec![
        span(0, 32, chord(0, ChordKind::Major)),
        span(32, 32, chord(9, ChordKind::Minor)),
        span(64, 32, chord(5, ChordKind::Major)),
        span(96, 32, chord(7, ChordKind::Major)),
    ]
}

#[test]
fn a_melody_ends_its_phrases_on_stable_degrees_and_the_last_on_the_tonic() {
    for scale in [
        Scale::new(0, ScaleKind::Major),
        Scale::new(9, ScaleKind::NaturalMinor),
        Scale::new(2, ScaleKind::Dorian),
    ] {
        for seed in 0..30 {
            let o = melody_opts(scale, seed, 128);
            let notes = melody(&pop_timeline(), &o);
            let phrase = 4 * SPB;
            for p in 0..2u32 {
                let last = notes
                    .iter()
                    .rev()
                    .find(|n| n.start / phrase == p)
                    .expect("a phrase with a note");
                let degree = scale.degree(last.key).unwrap();
                if p == 1 {
                    assert_eq!(degree, 0, "{scale:?} seed {seed}: {last:?}");
                } else {
                    assert!(
                        [0, 2, 4].contains(&degree),
                        "{scale:?} seed {seed}: {last:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn chord_tone_weight_one_puts_every_bar_start_on_a_chord_tone() {
    let scale = Scale::new(0, ScaleKind::Major);
    for seed in 0..40 {
        for motif_bars in [0, 1, 2, 4] {
            let mut o = melody_opts(scale, seed, 128);
            o.chord_tone_weight = 1.0;
            o.motif_bars = motif_bars;
            let timeline = pop_timeline_in_c();
            let notes = melody(&timeline, &o);
            for n in &notes {
                if n.start % SPB != 0 {
                    continue;
                }
                // A phrase's last note is chosen for stability first.
                let ends = !notes
                    .iter()
                    .any(|m| m.start > n.start && m.start / (4 * SPB) == n.start / (4 * SPB));
                if ends {
                    continue;
                }
                let sp = chord_at(&timeline, n.start).unwrap();
                assert!(
                    chord_mask(sp.chord) & (1 << (n.key % 12)) != 0,
                    "seed {seed} motif {motif_bars}: {n:?} over {:?}",
                    sp.chord
                );
            }
        }
    }
}

#[test]
fn steps_beat_leaps_and_a_leap_is_followed_by_a_step_back() {
    let scale = Scale::new(0, ScaleKind::Major);
    let (mut moves, mut steps) = (0, 0);
    for seed in 0..60 {
        let mut o = melody_opts(scale, seed, 256);
        o.chord_tone_weight = 0.0;
        o.motif_bars = [0, 1, 2, 3, 4][seed as usize % 5];
        let notes = melody(&[], &o);
        let phrase_bars = match o.motif_bars {
            0 | 1 | 2 | 4 => 4,
            _ => 6,
        };
        let phrase = |n: &LineNote| n.start / (phrase_bars * SPB);
        let ends = |i: usize| {
            notes
                .get(i + 1)
                .is_none_or(|m| phrase(m) != phrase(&notes[i]))
        };
        for i in 1..notes.len() {
            let d = degrees(scale, notes[i - 1].key, notes[i].key);
            moves += 1;
            steps += usize::from(d.abs() <= 2);
            if i >= 2 && phrase(&notes[i - 2]) == phrase(&notes[i]) && !ends(i) {
                let before = degrees(scale, notes[i - 2].key, notes[i - 1].key);
                if before.abs() >= 3 {
                    assert!(
                        d.signum() == -before.signum() && d.abs() <= 2,
                        "seed {seed} motif {}: leap {before} then {d} at note {i}",
                        o.motif_bars
                    );
                }
            }
        }
    }
    assert!(steps * 100 >= moves * 70, "{steps} steps of {moves} moves");
}

#[test]
fn contours_shape_the_register() {
    let scale = Scale::new(0, ScaleKind::Major);
    let mean = |notes: &[&LineNote]| {
        notes.iter().map(|n| f64::from(n.key)).sum::<f64>() / notes.len().max(1) as f64
    };
    let (mut rising, mut falling, mut arch) = (0, 0, 0);
    for seed in 0..20 {
        let thirds = |c: Contour| {
            let mut o = melody_opts(scale, seed, 16 * 16);
            o.contour = c;
            o.motif_bars = 1;
            o.chord_tone_weight = 0.0;
            o.low = 48;
            o.high = 84;
            let notes = melody(&[], &o);
            let part = |a: u32, b: u32| -> Vec<&LineNote> {
                notes
                    .iter()
                    .filter(|n| n.start >= a * 16 * 16 / 3 && n.start < b * 16 * 16 / 3)
                    .collect()
            };
            let (f, m, l) = (mean(&part(0, 1)), mean(&part(1, 2)), mean(&part(2, 3)));
            (f, m, l)
        };
        let (f, _, l) = thirds(Contour::Rising);
        rising += usize::from(l > f + 3.0);
        let (f, _, l) = thirds(Contour::Falling);
        falling += usize::from(f > l + 3.0);
        let (f, m, l) = thirds(Contour::Arch);
        arch += usize::from(m > f + 2.0 && m > l + 2.0);
    }
    assert!(
        rising >= 18 && falling >= 18 && arch >= 18,
        "{rising} {falling} {arch}"
    );
}

#[test]
fn the_motif_comes_back_with_variation() {
    let scale = Scale::new(0, ScaleKind::Major);
    let mut o = melody_opts(scale, 21, 8 * SPB);
    o.motif_bars = 2;
    o.chord_tone_weight = 0.0;
    o.density = 0.6;
    let notes = melody(&[], &o);
    let rhythm = |from_bar: u32| -> Vec<u32> {
        notes
            .iter()
            .filter(|n| n.start / SPB >= from_bar && n.start / SPB < from_bar + 2)
            .map(|n| n.start - from_bar * SPB)
            .collect()
    };
    let first = rhythm(0);
    assert!(first.len() >= 4);
    for later in [2, 4, 6] {
        let r = rhythm(later);
        // Only notes can be dropped: the rhythm of a repetition is part of the motif's.
        assert!(
            r.iter().all(|s| first.contains(s)),
            "bars {later}: {r:?} vs {first:?}"
        );
        assert!(
            r.len() * 10 >= first.len() * 6,
            "bars {later}: {r:?} vs {first:?}"
        );
    }
}

#[test]
fn a_melody_without_chords_or_room_is_fine() {
    let scale = Scale::new(0, ScaleKind::Major);
    assert!(melody(&[], &melody_opts(scale, 1, 0)).is_empty());
    let notes = melody(&[], &melody_opts(scale, 1, 16));
    assert!(!notes.is_empty());
    well_formed(&notes, 16);
    // A range with no key of the scale.
    let mut o = melody_opts(scale, 1, 64);
    o.low = 61;
    o.high = 61;
    assert!(melody(&[], &o).is_empty());
    // One chord, one key.
    o.low = 60;
    o.high = 60;
    let one = [span(0, 64, chord(0, ChordKind::Major))];
    let notes = melody(&one, &o);
    assert!(notes.iter().all(|n| n.key == 60));
}

proptest! {
    #[test]
    fn melody_is_in_scale_and_range(
        chords in arb_chords(),
        scale in arb_scale(),
        low in 0u8..120,
        high in 0u8..127,
        density in 0.0f32..=1.0,
        weight in 0.0f32..=1.0,
        motif_bars in 0u32..6,
        contour in 0usize..5,
        syncopated in any::<bool>(),
        seed in any::<u64>(),
        total in 0u32..300,
        spb in 1u32..80,
    ) {
        let o = MelodyOptions {
            scale,
            low,
            high,
            contour: Contour::ALL[contour],
            density,
            motif_bars,
            chord_tone_weight: weight,
            feel: if syncopated { Feel::Syncopated } else { Feel::Straight },
            seed,
            steps_per_bar: spb,
            total_steps: total,
        };
        let notes = melody(&chords, &o);
        let (lo, hi) = (low.min(high), low.max(high));
        well_formed(&notes, total);
        for n in &notes {
            prop_assert!((lo..=hi).contains(&n.key), "{n:?} outside {lo}..={hi}");
            prop_assert!(scale.contains(n.key), "{n:?} outside {scale:?}");
        }
    }

    #[test]
    fn melody_is_deterministic_per_seed(
        chords in arb_chords(),
        scale in arb_scale(),
        density in 0.0f32..=1.0,
        seed in any::<u64>(),
    ) {
        let o = melody_opts(scale, seed, 192);
        let o = MelodyOptions { density, ..o };
        prop_assert_eq!(melody(&chords, &o), melody(&chords, &o));
    }

    #[test]
    fn a_higher_melody_density_never_has_fewer_notes(
        chords in arb_chords(),
        scale in arb_scale(),
        a in 0.0f32..=1.0,
        b in 0.0f32..=1.0,
        motif_bars in 0u32..5,
        syncopated in any::<bool>(),
        seed in any::<u64>(),
    ) {
        let base = MelodyOptions {
            motif_bars,
            feel: if syncopated { Feel::Syncopated } else { Feel::Straight },
            ..melody_opts(scale, seed, 192)
        };
        let few = melody(&chords, &MelodyOptions { density: a.min(b), ..base }).len();
        let many = melody(&chords, &MelodyOptions { density: a.max(b), ..base }).len();
        prop_assert!(few <= many, "{few} then {many}");
    }
}
