//! The network built on tract against a plain Rust reference of the same layers, on a tiny
//! checkpoint made by the test: the padding of the strided and dilated convolutions, the
//! transposed convolutions, the norms, the ELU, the skips and the mask are all checked, and so is
//! the shape and the time of one run.

use atomik_stems_ml::testing::synthetic_checkpoint;
use atomik_stems_ml::{Checkpoint, Spec, Unet};

/// A tensor of `[h, w, c]` (one batch item).
#[derive(Clone)]
struct Map {
    h: usize,
    w: usize,
    c: usize,
    v: Vec<f32>,
}

impl Map {
    fn at(&self, y: usize, x: usize, c: usize) -> f32 {
        self.v[(y * self.w + x) * self.c + c]
    }
}

/// TensorFlow's `SAME` padding: the total, and the part before.
fn same(input: usize, kernel: usize, stride: usize, dilation: usize) -> (usize, usize) {
    let out = input.div_ceil(stride);
    let eff = (kernel - 1) * dilation + 1;
    let total = ((out - 1) * stride + eff).saturating_sub(input);
    (out, total / 2)
}

/// `Conv2D` + bias, `SAME`, kernel `[k, k, cin, cout]`.
fn conv(
    x: &Map,
    k: &[f32],
    b: &[f32],
    ksize: usize,
    stride: usize,
    dilation: usize,
    cout: usize,
) -> Map {
    let (oh, pad_y) = same(x.h, ksize, stride, dilation);
    let (ow, pad_x) = same(x.w, ksize, stride, dilation);
    let mut out = Map {
        h: oh,
        w: ow,
        c: cout,
        v: vec![0.0; oh * ow * cout],
    };
    for oy in 0..oh {
        for ox in 0..ow {
            for o in 0..cout {
                let mut acc = b[o];
                for ky in 0..ksize {
                    for kx in 0..ksize {
                        let iy = (oy * stride + ky * dilation) as isize - pad_y as isize;
                        let ix = (ox * stride + kx * dilation) as isize - pad_x as isize;
                        if iy < 0 || ix < 0 || iy >= x.h as isize || ix >= x.w as isize {
                            continue;
                        }
                        for i in 0..x.c {
                            acc += x.at(iy as usize, ix as usize, i)
                                * k[((ky * ksize + kx) * x.c + i) * cout + o];
                        }
                    }
                }
                out.v[(oy * ow + ox) * cout + o] = acc;
            }
        }
    }
    out
}

/// `Conv2DTranspose` + bias that doubles the size: the gradient of the `SAME` 5x5 stride 2
/// convolution from the doubled size. TensorFlow's kernel is `[5, 5, cout, cin]`.
fn deconv(x: &Map, k: &[f32], b: &[f32], cout: usize) -> Map {
    let (oh, ow) = (x.h * 2, x.w * 2);
    let (_, pad_y) = same(oh, 5, 2, 1);
    let (_, pad_x) = same(ow, 5, 2, 1);
    let mut out = Map {
        h: oh,
        w: ow,
        c: cout,
        v: vec![0.0; oh * ow * cout],
    };
    for y in 0..x.h {
        for xx in 0..x.w {
            for ky in 0..5 {
                for kx in 0..5 {
                    let oy = (y * 2 + ky) as isize - pad_y as isize;
                    let ox = (xx * 2 + kx) as isize - pad_x as isize;
                    if oy < 0 || ox < 0 || oy >= oh as isize || ox >= ow as isize {
                        continue;
                    }
                    for o in 0..cout {
                        for i in 0..x.c {
                            out.v[(oy as usize * ow + ox as usize) * cout + o] +=
                                x.at(y, xx, i) * k[((ky * 5 + kx) * cout + o) * x.c + i];
                        }
                    }
                }
            }
        }
    }
    for px in out.v.chunks_mut(cout) {
        for (v, b) in px.iter_mut().zip(b) {
            *v += b;
        }
    }
    out
}

fn elu(x: &mut Map) {
    for v in &mut x.v {
        if *v < 0.0 {
            *v = v.exp() - 1.0;
        }
    }
}

fn norm(x: &mut Map, ck: &Checkpoint, base: &str) {
    let get = |w: &str| ck.tensor(&format!("{base}/{w}")).unwrap().data;
    let (g, b, m, v) = (
        get("gamma"),
        get("beta"),
        get("moving_mean"),
        get("moving_variance"),
    );
    for px in x.v.chunks_mut(x.c) {
        for c in 0..px.len() {
            px[c] = (px[c] - m[c]) / (v[c] + 1e-3).sqrt() * g[c] + b[c];
        }
    }
}

fn concat(a: &Map, b: &Map) -> Map {
    let mut v = Vec::new();
    for (pa, pb) in a.v.chunks(a.c).zip(b.v.chunks(b.c)) {
        v.extend_from_slice(pa);
        v.extend_from_slice(pb);
    }
    Map {
        h: a.h,
        w: a.w,
        c: a.c + b.c,
        v,
    }
}

/// The reference network of `stem`, from the variables only.
fn reference(ck: &Checkpoint, spec: &Spec, stem: usize, input: &[f32]) -> Vec<f32> {
    let n = |base: &str, i: usize| {
        if i == 0 {
            base.to_owned()
        } else {
            format!("{base}_{i}")
        }
    };
    let var = |name: String| ck.tensor(&name).unwrap().data;
    let x0 = Map {
        h: spec.frames,
        w: spec.bins,
        c: 2,
        v: input.to_vec(),
    };
    let mut skips = Vec::new();
    let mut x = x0.clone();
    for i in 0..6 {
        let name = n("conv2d", 7 * stem + i);
        let raw = conv(
            &x,
            &var(format!("{name}/kernel")),
            &var(format!("{name}/bias")),
            5,
            2,
            1,
            spec.channels[i],
        );
        skips.push(raw.clone());
        if i < 5 {
            let mut a = raw;
            norm(&mut a, ck, &n("batch_normalization", 12 * stem + i));
            elu(&mut a);
            x = a;
        } else {
            x = raw;
        }
    }
    for i in 0..6 {
        let name = n("conv2d_transpose", 6 * stem + i);
        let cout = if i == 5 { 1 } else { spec.channels[4 - i] };
        let mut up = deconv(
            &x,
            &var(format!("{name}/kernel")),
            &var(format!("{name}/bias")),
            cout,
        );
        elu(&mut up);
        norm(&mut up, ck, &n("batch_normalization", 12 * stem + 6 + i));
        x = if i < 5 {
            concat(&skips[4 - i], &up)
        } else {
            up
        };
    }
    let name = n("conv2d", 7 * stem + 6);
    let logit = conv(
        &x,
        &var(format!("{name}/kernel")),
        &var(format!("{name}/bias")),
        4,
        1,
        2,
        2,
    );
    logit
        .v
        .iter()
        .zip(input)
        .map(|(l, m)| m / (1.0 + (-l).exp()))
        .collect()
}

fn input(spec: &Spec) -> Vec<f32> {
    (0..spec.cells())
        .map(|i| ((i * 7919 % 1000) as f32 / 1000.0) * 2.0)
        .collect()
}

fn check(spec: &Spec) {
    let ck = synthetic_checkpoint(spec, 11);
    let x = input(spec);
    for stem in 0..4 {
        let net = Unet::build(&ck, stem, spec).unwrap();
        let got = net.run(&x).unwrap();
        let want = reference(&ck, spec, stem, &x);
        assert_eq!(got.len(), want.len());
        let worst = got
            .iter()
            .zip(&want)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 2e-4,
            "stem {stem}: the network differs from the reference by {worst}"
        );
    }
}

#[test]
fn the_tract_network_equals_the_plain_reference_on_a_small_size() {
    check(&Spec {
        frames: 64,
        bins: 64,
        channels: [2, 3, 3, 4, 4, 5],
    });
}

#[test]
fn it_also_holds_for_a_patch_that_is_longer_than_it_is_wide() {
    // Non-square: the time and frequency axes must not be mixed up.
    check(&Spec {
        frames: 128,
        bins: 64,
        channels: [2, 2, 3, 3, 4, 4],
    });
}

#[test]
fn a_run_gives_the_shape_of_the_input_and_is_repeatable() {
    let spec = Spec {
        frames: 64,
        bins: 128,
        channels: [2, 2, 2, 2, 2, 2],
    };
    let ck = synthetic_checkpoint(&spec, 3);
    let net = Unet::build(&ck, 2, &spec).unwrap();
    let x = input(&spec);
    let a = net.run(&x).unwrap();
    assert_eq!(a.len(), spec.cells());
    assert_eq!(
        a,
        net.run(&x).unwrap(),
        "the same input gives the same output"
    );
    // The output is a share of the input: never more than it (the mask is a sigmoid).
    assert!(a.iter().zip(&x).all(|(o, i)| *o >= 0.0 && *o <= *i + 1e-6));
    // A wrong input size is an error, not a panic.
    assert!(net.run(&x[..10]).is_err());
}

#[test]
fn a_checkpoint_of_another_size_is_refused_with_the_name_of_the_variable() {
    let small = Spec {
        frames: 64,
        bins: 64,
        channels: [2, 2, 2, 2, 2, 2],
    };
    let wider = Spec {
        frames: 64,
        bins: 64,
        channels: [3, 2, 2, 2, 2, 2],
    };
    let ck = synthetic_checkpoint(&small, 1);
    let err = Unet::build(&ck, 0, &wider).unwrap_err().to_string();
    assert!(err.contains("conv2d"), "{err}");
    // A size that is not a multiple of 64 cannot be built either.
    assert!(
        Unet::build(
            &ck,
            0,
            &Spec {
                frames: 65,
                ..small
            }
        )
        .is_err()
    );
}

#[test]
fn the_latency_of_a_tiny_network_is_small() {
    // A shape and latency check of the pipeline on a tiny model: one patch of 64 x 128 cells
    // takes well under a second, even in a debug build.
    let spec = Spec {
        frames: 64,
        bins: 128,
        channels: [2, 2, 2, 2, 2, 2],
    };
    let ck = synthetic_checkpoint(&spec, 3);
    let net = Unet::build(&ck, 0, &spec).unwrap();
    let x = input(&spec);
    net.run(&x).unwrap(); // the first run builds the kernels
    let started = now();
    for _ in 0..5 {
        net.run(&x).unwrap();
    }
    assert!(started.elapsed().as_secs_f64() < 5.0);
}

#[allow(clippy::disallowed_methods)]
// Justification: a test bound on how long a run takes.
fn now() -> std::time::Instant {
    std::time::Instant::now()
}
