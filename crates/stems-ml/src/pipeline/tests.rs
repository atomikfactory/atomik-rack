use super::*;
use crate::testing::synthetic_checkpoint;

/// A model with tiny networks and short patches (64 frames, 1.5 s), for the transform tests.
fn small() -> Spleeter {
    let spec = Spec {
        frames: 64,
        bins: 1024,
        channels: [2, 2, 2, 2, 2, 2],
    };
    Spleeter::from_checkpoint(&synthetic_checkpoint(&spec, 5), &spec).unwrap()
}

struct Collect {
    parts: Vec<(Stem, [Vec<f32>; 2])>,
}

impl Collect {
    fn new(wanted: &[Stem]) -> Self {
        Self {
            parts: wanted
                .iter()
                .map(|&s| (s, [Vec::new(), Vec::new()]))
                .collect(),
        }
    }
    fn get(&self, stem: Stem) -> &[Vec<f32>; 2] {
        &self.parts.iter().find(|(s, _)| *s == stem).unwrap().1
    }
}

impl StemSink for Collect {
    fn write(&mut self, stem: Stem, l: &[f32], r: &[f32]) -> Result<(), StemError> {
        let (_, [pl, pr]) = self.parts.iter_mut().find(|(s, _)| *s == stem).unwrap();
        pl.extend_from_slice(l);
        pr.extend_from_slice(r);
        Ok(())
    }
}

type Outputs = Result<Vec<Vec<f32>>, StemError>;

/// Fades the ends of a signal over 8000 samples (an abrupt start has content at every frequency,
/// which a band-limited transform cannot give back).
fn fade(mut x: Vec<f32>) -> Vec<f32> {
    let n = x.len();
    for i in 0..n.min(8000) {
        let g = (i as f32 / 8000.0).min(1.0);
        let g = g * g * (3.0 - 2.0 * g);
        x[i] *= g;
        x[n - 1 - i] *= g;
    }
    x
}

/// Sines that stay under 8 kHz, different in the two channels.
fn song(len: usize) -> [Vec<f32>; 2] {
    let tone = |f: f64, a: f64, i: usize| {
        (a * (2.0 * std::f64::consts::PI * f * i as f64 / 44_100.0).sin()) as f32
    };
    [
        fade(
            (0..len)
                .map(|i| tone(220.0, 0.3, i) + tone(3_100.0, 0.2, i))
                .collect(),
        ),
        fade(
            (0..len)
                .map(|i| tone(330.0, 0.3, i) + tone(5_300.0, 0.1, i))
                .collect(),
        ),
    ]
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

fn run(
    m: &Spleeter,
    song: (&[f32], &[f32]),
    wanted: &[Stem],
    nets: &dyn Fn(&[f32]) -> Outputs,
) -> Collect {
    let mut sink = Collect::new(wanted);
    m.separate_with(
        song.0,
        song.1,
        wanted,
        &mut sink,
        &AtomicBool::new(false),
        &mut |_| {},
        nets,
    )
    .unwrap();
    sink
}

#[test]
fn a_mask_of_one_gives_the_mix_back_through_every_patch_boundary() {
    let m = small();
    // 5 seconds: four patches of 1.5 s, the last one partial.
    let [l, r] = song(220_500);
    // The first network keeps all the power, the others none: the vocals mask is 1.
    let nets = |mag: &[f32]| -> Outputs {
        Ok(vec![
            mag.to_vec(),
            vec![0.0; mag.len()],
            vec![0.0; mag.len()],
            vec![0.0; mag.len()],
        ])
    };
    let sink = run(&m, (&l, &r), &Stem::ALL, &nets);
    let [vl, vr] = sink.get(Stem::Vocals);
    assert_eq!(vl.len(), l.len());
    assert_eq!(vr.len(), r.len());
    // Both ends and every boundary: the transform is exact for a band-limited signal.
    assert!(worst(vl, &l) < 2e-3, "left {}", worst(vl, &l));
    assert!(worst(vr, &r) < 2e-3, "right {}", worst(vr, &r));
    // The other stem is what is left, so it is silent here.
    let [ol, _] = sink.get(Stem::Other);
    assert!(ol.iter().all(|v| v.abs() < 2e-3));
}

#[test]
fn equal_networks_split_the_mix_evenly_and_the_four_add_up() {
    let m = small();
    let [l, r] = song(100_000);
    let nets = |mag: &[f32]| -> Outputs {
        Ok(vec![
            mag.to_vec(),
            mag.to_vec(),
            vec![0.0; mag.len()],
            mag.to_vec(),
        ])
    };
    let sink = run(&m, (&l, &r), &Stem::ALL, &nets);
    // Three equal shares: vocals and drums are a third of the mix each.
    let third: Vec<f32> = l.iter().map(|v| v / 3.0).collect();
    assert!(worst(&sink.get(Stem::Vocals)[0], &third) < 2e-3);
    assert!(worst(&sink.get(Stem::Drums)[0], &third) < 2e-3);
    // Bass has no share.
    assert!(sink.get(Stem::Bass)[0].iter().all(|v| v.abs() < 2e-3));
    // The four always add up to the mix, whatever the masks.
    let sum: Vec<f32> = (0..l.len())
        .map(|i| Stem::ALL.iter().map(|&s| sink.get(s)[0][i]).sum())
        .collect();
    assert!(worst(&sum, &l) < 1e-4, "{}", worst(&sum, &l));
}

#[test]
fn the_mask_never_touches_what_the_networks_do_not_see() {
    // A signal above 11 kHz is outside the 1024 bins: no stem but "other" gets any of it.
    let m = small();
    let hf = fade(
        (0..60_000)
            .map(|i| {
                (0.5 * (2.0 * std::f64::consts::PI * 15_000.0 * f64::from(i) / 44_100.0).sin())
                    as f32
            })
            .collect(),
    );
    let nets = |mag: &[f32]| -> Outputs { Ok(vec![mag.to_vec(); 4]) };
    let sink = run(&m, (&hf, &hf), &Stem::ALL, &nets);
    for s in [Stem::Vocals, Stem::Drums, Stem::Bass] {
        assert!(sink.get(s)[0].iter().all(|v| v.abs() < 1e-3), "{s:?}");
    }
    assert!(worst(&sink.get(Stem::Other)[0], &hf) < 1e-3);
}

#[test]
fn progress_goes_up_to_one_and_only_wanted_stems_are_written() {
    let m = small();
    let [l, r] = song(150_000);
    let nets = |mag: &[f32]| -> Outputs { Ok(vec![mag.to_vec(); 4]) };
    let mut sink = Collect::new(&[Stem::Drums]);
    let mut seen = Vec::new();
    m.separate_with(
        &l,
        &r,
        &[Stem::Drums],
        &mut sink,
        &AtomicBool::new(false),
        &mut |p| seen.push(p),
        &nets,
    )
    .unwrap();
    assert_eq!(seen.first(), Some(&0.0));
    assert_eq!(seen.last(), Some(&1.0));
    assert!(seen.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(seen.len(), m.patches_for(150_000) + 1);
    assert_eq!(sink.get(Stem::Drums)[0].len(), 150_000);
}

#[test]
fn a_cancel_stops_between_patches_and_a_short_or_empty_song_is_fine() {
    let m = small();
    let [l, r] = song(300_000);
    let cancel = AtomicBool::new(false);
    let nets = |mag: &[f32]| -> Outputs {
        cancel.store(true, Ordering::Relaxed); // the user cancels during the first patch
        Ok(vec![mag.to_vec(); 4])
    };
    let mut sink = Collect::new(&[Stem::Vocals]);
    let result = m.separate_with(
        &l,
        &r,
        &[Stem::Vocals],
        &mut sink,
        &cancel,
        &mut |_| {},
        &nets,
    );
    assert_eq!(result, Err(StemError::Cancelled));
    assert!(sink.get(Stem::Vocals)[0].len() < 300_000);
    // Nothing wanted.
    let none = m.separate(
        &l,
        &r,
        &[],
        &mut Collect::new(&[]),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(none, Err(StemError::NothingWanted));
    // Empty and very short songs.
    let nets = |mag: &[f32]| -> Outputs { Ok(vec![mag.to_vec(); 4]) };
    for len in [0usize, 1, 700] {
        let sink = run(&m, (&l[..len], &r[..len]), &Stem::ALL, &nets);
        for s in Stem::ALL {
            assert_eq!(sink.get(s)[0].len(), len);
        }
    }
}

#[test]
fn non_finite_samples_count_as_silence() {
    let m = small();
    let mut l = song(50_000)[0].clone();
    l[100] = f32::NAN;
    l[200] = f32::INFINITY;
    let r = l.clone();
    let nets = |mag: &[f32]| -> Outputs { Ok(vec![mag.to_vec(); 4]) };
    let sink = run(&m, (&l, &r), &Stem::ALL, &nets);
    assert!(
        Stem::ALL
            .iter()
            .all(|&s| sink.get(s)[0].iter().all(|v| v.is_finite()))
    );
}

#[test]
fn the_real_networks_of_a_tiny_checkpoint_run_end_to_end_and_the_four_add_up() {
    // The whole pipeline, networks included, on random weights: the shape and the sum are
    // right (the values are meaningless).
    let mut m = small();
    let [l, r] = song(120_000);
    for parallel in [false, true] {
        m.set_parallel(parallel);
        let mut sink = Collect::new(&Stem::ALL);
        m.separate(
            &l,
            &r,
            &Stem::ALL,
            &mut sink,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
        for s in Stem::ALL {
            assert_eq!(sink.get(s)[0].len(), l.len());
            assert!(sink.get(s)[1].iter().all(|v| v.is_finite()));
        }
        let sum: Vec<f32> = (0..l.len())
            .map(|i| Stem::ALL.iter().map(|&s| sink.get(s)[1][i]).sum())
            .collect();
        assert!(worst(&sum, &r) < 1e-4);
    }
}
