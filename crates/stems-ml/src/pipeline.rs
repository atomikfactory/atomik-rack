//! The separation: the STFT, the four networks, the masks and the inverse transform, one patch of
//! the song at a time.
//!
//! The framing is Spleeter's: a 4096-point periodic Hann window, a hop of 1024, frames that are
//! not centred, the magnitude of the first 1024 bins (up to 11 kHz) in patches of 512 frames
//! (about 11.9 seconds). The song is front-padded with three hops of silence so that every
//! sample is covered by four frames, which makes the inverse exact; Spleeter itself does not pad
//! and loses the first 70 ms to the window.
//!
//! * The four networks give the magnitude of the vocals, drums, bass and other stems. Each
//!   stem's mask is its share of the power, `(m_s^2 + e/4) / (sum m^2 + e)` with `e = 1e-10`
//!   (the ratio mask of the checkpoint's graph, no Wiener filter), applied to the complex
//!   spectrum of the mix, for the 1024 bins the networks see. Above them a stem's mask is zero,
//!   as in the checkpoint's own setting.
//! * The inverse transform of the vocals, drums and bass overlap-adds into a buffer that moves
//!   on with the patches, so the memory follows the patch and not the song; finished samples are
//!   given to the sink at once.
//! * **Other** is the mix minus the three: the four stems add up to the mix to the rounding of a
//!   float, and everything above 11 kHz (cymbals, air) and every sample the masks do not take
//!   lands there.
//!
//! The four networks run on four threads (or one after the other), each one the same on whatever
//! thread runs it. The output depends on the CPU's float kernels, so it is the same on one
//! computer and close, not identical, on another.

use crate::checkpoint::{Checkpoint, CheckpointError};
use crate::unet::{NetError, Spec, Unet};
use atomik_stems::{Stem, StemError, StemSink};
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The points of the transform.
pub const N_FFT: usize = 4096;
/// The hop between frames.
pub const HOP: usize = 1024;
/// The sample rate the networks were trained at.
pub const RATE: u32 = 44_100;
/// The silence put in front of the song so every sample has four frames.
const LEAD: usize = N_FFT - HOP;
/// The extra gain of the checkpoint's inverse transform: the squared window adds up to 1.5.
const OVERLAP_GAIN: f32 = 2.0 / 3.0;
/// The `e` of the mask.
const MASK_EPSILON: f32 = 1e-10;

/// The magnitudes the four networks give for one patch, or why they could not.
type Outputs = Result<Vec<Vec<f32>>, StemError>;

/// Why the model could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// The checkpoint file.
    #[error(transparent)]
    Checkpoint(#[from] CheckpointError),
    /// A network.
    #[error(transparent)]
    Net(#[from] NetError),
}

/// The four networks, loaded.
pub struct Spleeter {
    nets: Vec<Unet>,
    spec: Spec,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    parallel: bool,
}

impl std::fmt::Debug for Spleeter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spleeter")
            .field("spec", &self.spec)
            .field("parallel", &self.parallel)
            .finish()
    }
}

impl Spleeter {
    /// Loads the model from the `.tar.gz` of the checkpoint.
    ///
    /// # Errors
    /// The file cannot be read or does not hold the four networks.
    pub fn load(path: &Path) -> Result<Self, LoadError> {
        Self::load_spec(path, &Spec::SPLEETER)
    }

    /// [`Spleeter::load`] for networks of another size (the tests use tiny ones).
    ///
    /// # Errors
    /// As [`Spleeter::load`].
    pub fn load_spec(path: &Path, spec: &Spec) -> Result<Self, LoadError> {
        let ck = Checkpoint::open(path)?;
        Self::from_checkpoint(&ck, spec)
    }

    /// Builds the four networks of `spec` from a checkpoint.
    ///
    /// # Errors
    /// A variable is missing or has the wrong shape.
    pub fn from_checkpoint(ck: &Checkpoint, spec: &Spec) -> Result<Self, LoadError> {
        let nets = (0..4)
            .map(|stem| Unet::build(ck, stem, spec))
            .collect::<Result<Vec<_>, _>>()?;
        let mut planner = FftPlanner::<f32>::new();
        let window = (0..N_FFT)
            .map(|i| {
                (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N_FFT as f64).cos()) as f32
            })
            .collect();
        Ok(Self {
            nets,
            spec: spec.clone(),
            forward: planner.plan_fft_forward(N_FFT),
            inverse: planner.plan_fft_inverse(N_FFT),
            window,
            parallel: std::thread::available_parallelism().map_or(1, usize::from) >= 4,
        })
    }

    /// Whether the four networks run on four threads at once (they do on a computer with four
    /// cores or more); they use more memory that way.
    pub fn set_parallel(&mut self, parallel: bool) {
        self.parallel = parallel;
    }

    /// The size of the networks.
    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    /// The number of patches a song of `samples` samples takes.
    pub fn patches_for(&self, samples: usize) -> usize {
        (samples + LEAD)
            .div_ceil(HOP)
            .div_ceil(self.spec.frames)
            .max(1)
    }

    /// The bytes a separation of `samples` samples per channel needs on top of the model, as an
    /// estimate: the song and the stems it hands over (about fourteen song-sized buffers with the
    /// copies the app makes around it) and the networks' activations, which are four times as
    /// much when the four run at once.
    pub fn working_bytes_for(samples: usize, parallel: bool) -> u64 {
        let patch = (Spec::SPLEETER.cells() * 4) as u64;
        let nets = if parallel { 4 } else { 1 };
        (samples as u64) * 4 * 14 + nets * 14 * patch + 12 * patch
    }

    /// Separates a stereo song at [`RATE`]. See the module documentation for the method.
    ///
    /// `wanted` stems are given to `sink` in order, piece by piece, each stem covering the song
    /// once; `progress` goes from 0 to 1; `cancel` stops the run between patches (the result is
    /// then `Err(Cancelled)` and the sink holds a prefix only). Non-finite samples count as
    /// silence; the longer channel is cut to the shorter.
    ///
    /// # Errors
    /// `NothingWanted`, `Cancelled`, the sink's error, or `Unavailable` when a network fails.
    pub fn separate(
        &self,
        left: &[f32],
        right: &[f32],
        wanted: &[Stem],
        sink: &mut dyn StemSink,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<(), StemError> {
        self.separate_with(left, right, wanted, sink, cancel, progress, &|m| {
            self.run_nets(m)
        })
    }

    /// [`Spleeter::separate`] with the four networks replaced by `nets`, which turns the
    /// magnitude of a patch into the four stems' magnitudes (tests use it to check the transform
    /// and the masks on their own).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn separate_with(
        &self,
        left: &[f32],
        right: &[f32],
        wanted: &[Stem],
        sink: &mut dyn StemSink,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
        nets: &dyn Fn(&[f32]) -> Outputs,
    ) -> Result<(), StemError> {
        if wanted.is_empty() {
            return Err(StemError::NothingWanted);
        }
        let check = || {
            if cancel.load(Ordering::Relaxed) {
                Err(StemError::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        let len = left.len().min(right.len());
        progress(0.0);
        if len == 0 {
            progress(1.0);
            return Ok(());
        }
        let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
        let sample = |channel: &[f32], padded: usize| -> f32 {
            padded
                .checked_sub(LEAD)
                .filter(|&i| i < len)
                .map_or(0.0, |i| clean(channel[i]))
        };
        let frames = self.spec.frames;
        let bins = self.spec.bins;
        let total_frames = (len + LEAD).div_ceil(HOP);
        let patches = total_frames.div_ceil(frames);
        let core = frames * HOP;
        let mut ola: Vec<[Vec<f32>; 2]> = (0..3)
            .map(|_| [vec![0f32; core + LEAD], vec![0f32; core + LEAD]])
            .collect();
        let mut spectrum = vec![Complex32::new(0.0, 0.0); frames * 2 * bins];
        let mut magnitude = vec![0f32; self.spec.cells()];
        let mut buf = vec![Complex32::new(0.0, 0.0); N_FFT];
        for patch in 0..patches {
            check()?;
            let first = patch * frames;
            let count = frames.min(total_frames - first);
            // Analysis.
            magnitude.fill(0.0);
            for t in 0..count {
                let start = (first + t) * HOP;
                for (n, z) in buf.iter_mut().enumerate() {
                    let w = self.window[n];
                    *z = Complex32::new(sample(left, start + n) * w, sample(right, start + n) * w);
                }
                self.forward.process(&mut buf);
                for k in 0..bins {
                    let zk = buf[k];
                    let zc = buf[(N_FFT - k) % N_FFT].conj();
                    let l = (zk + zc) * 0.5;
                    let r = (zk - zc) * Complex32::new(0.0, -0.5);
                    spectrum[(t * 2) * bins + k] = l;
                    spectrum[(t * 2 + 1) * bins + k] = r;
                    magnitude[(t * bins + k) * 2] = l.norm();
                    magnitude[(t * bins + k) * 2 + 1] = r.norm();
                }
            }
            // The networks.
            let outputs = nets(&magnitude)?;
            check()?;
            // Masks and synthesis.
            for buffers in &mut ola {
                for channel in buffers.iter_mut() {
                    // Move the tail of the last patch to the front.
                    channel.copy_within(core.., 0);
                    channel[LEAD..].fill(0.0);
                }
            }
            for t in 0..count {
                for (s, stem_ola) in ola.iter_mut().enumerate() {
                    buf.fill(Complex32::new(0.0, 0.0));
                    for k in 0..bins {
                        let mut mine = [0f32; 2];
                        for (ch, share) in mine.iter_mut().enumerate() {
                            let cell = (t * bins + k) * 2 + ch;
                            let others: f32 = outputs.iter().map(|o| o[cell] * o[cell]).sum();
                            *share = (outputs[s][cell] * outputs[s][cell] + MASK_EPSILON / 4.0)
                                / (others + MASK_EPSILON);
                        }
                        let yl = spectrum[(t * 2) * bins + k] * mine[0];
                        let yr = spectrum[(t * 2 + 1) * bins + k] * mine[1];
                        let z = yl + yr * Complex32::new(0.0, 1.0);
                        buf[k] = z;
                        if k > 0 {
                            buf[N_FFT - k] = yl.conj() + yr.conj() * Complex32::new(0.0, 1.0);
                        }
                    }
                    self.inverse.process(&mut buf);
                    let scale = OVERLAP_GAIN / N_FFT as f32;
                    let at = t * HOP;
                    for n in 0..N_FFT {
                        let w = self.window[n] * scale;
                        stem_ola[0][at + n] += buf[n].re * w;
                        stem_ola[1][at + n] += buf[n].im * w;
                    }
                }
            }
            // Hand over the finished samples: padded positions [patch * core, (patch + 1) * core).
            let from = (patch * core).max(LEAD) - LEAD;
            let to = ((patch + 1) * core).saturating_sub(LEAD).min(len);
            if to > from {
                let skip = (patch * core).max(LEAD) - patch * core;
                let piece = |s: usize, ch: usize| &ola[s][ch][skip..skip + (to - from)];
                for &stem in wanted {
                    let (l, r): (Vec<f32>, Vec<f32>) = match stem {
                        Stem::Vocals | Stem::Drums | Stem::Bass => {
                            let s = stem.index();
                            (piece(s, 0).to_vec(), piece(s, 1).to_vec())
                        }
                        Stem::Other => {
                            let rest = |channel: &[f32], ch: usize| -> Vec<f32> {
                                (from..to)
                                    .map(|i| {
                                        clean(channel[i])
                                            - piece(0, ch)[i - from]
                                            - piece(1, ch)[i - from]
                                            - piece(2, ch)[i - from]
                                    })
                                    .collect()
                            };
                            (rest(left, 0), rest(right, 1))
                        }
                    };
                    sink.write(stem, &l, &r)?;
                }
            }
            progress((patch + 1) as f32 / patches as f32);
        }
        Ok(())
    }

    /// Runs the four networks on one patch.
    fn run_nets(&self, magnitude: &[f32]) -> Result<Vec<Vec<f32>>, StemError> {
        let fail = |e: NetError| StemError::Unavailable(e.to_string());
        if !self.parallel {
            return self
                .nets
                .iter()
                .map(|n| n.run(magnitude))
                .collect::<Result<_, _>>()
                .map_err(fail);
        }
        std::thread::scope(|scope| {
            let handles: Vec<_> = self
                .nets
                .iter()
                .map(|n| scope.spawn(move || n.run(magnitude)))
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err(NetError::Graph("a network panicked".to_owned())))
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(fail)
    }
}

#[cfg(test)]
mod tests;
