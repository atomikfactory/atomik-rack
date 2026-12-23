//! The Spleeter U-Net of one stem, built on `tract-core` from the variables of the checkpoint.
//!
//! The network takes the magnitude spectrogram of the mix, `[1, frames, bins, 2]` (time, then
//! frequency, then the two channels), and gives back the magnitude of the stem (the sigmoid mask
//! times the input). Six strided 5x5 convolutions go down, six transposed ones come back up with
//! the skip connections of the encoder, and a last dilated 4x4 convolution with a sigmoid makes
//! the mask. The shape of the network was read from the checkpoint's graph:
//!
//! * encoder, six times: `conv (5x5, stride 2, SAME) + bias`, then `batch norm`, then `ELU`; the
//!   convolution's output before the norm is kept as the skip of that level (the sixth has no
//!   norm and activation of its own: the decoder starts from the raw convolution);
//! * decoder, five times: `transposed conv (5x5, stride 2, SAME) + bias`, `ELU`, `batch norm`
//!   (the first three also have a dropout that does nothing when the model runs), then the
//!   skip of the level is concatenated in front; a sixth transposed convolution makes one
//!   channel (`ELU`, then `batch norm`);
//! * the mask: `conv (4x4, dilation 2, SAME) + bias` to two channels, `sigmoid`.
//!
//! The batch norms use the moving averages, so each one is a per-channel multiply and add.

use crate::checkpoint::{Checkpoint, CheckpointError, Tensor32};
use tract_core::internal::*;
use tract_core::ops::array::TypedConcat;
use tract_core::ops::cnn::{Conv, Deconv, KernelFormat, PaddingSpec, PoolSpec};
use tract_core::ops::math;
use tract_core::ops::nn::{DataFormat, sigmoid};

/// The epsilon of the batch norms of the checkpoint's graph.
const BN_EPSILON: f32 = 1e-3;

/// The size of a network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    /// The frames of time in one patch (a multiple of 64).
    pub frames: usize,
    /// The bins of frequency (a multiple of 64).
    pub bins: usize,
    /// The channels of the six encoder levels.
    pub channels: [usize; 6],
}

impl Spec {
    /// Spleeter's networks: 512 frames of 1024 bins (11 kHz), 16 to 512 channels.
    pub const SPLEETER: Spec = Spec {
        frames: 512,
        bins: 1024,
        channels: [16, 32, 64, 128, 256, 512],
    };

    /// The shape of the input, `[1, frames, bins, 2]`.
    pub fn input_shape(&self) -> [usize; 4] {
        [1, self.frames, self.bins, 2]
    }

    /// The values in one input or output.
    pub fn cells(&self) -> usize {
        self.frames * self.bins * 2
    }

    /// The (in, out) channels of encoder level `i`.
    pub(crate) fn encoder(&self, i: usize) -> (usize, usize) {
        (
            if i == 0 { 2 } else { self.channels[i - 1] },
            self.channels[i],
        )
    }

    /// The (in, out) channels of decoder level `i`.
    pub(crate) fn decoder(&self, i: usize) -> (usize, usize) {
        let out = if i == 5 { 1 } else { self.channels[4 - i] };
        let input = if i == 0 {
            self.channels[5]
        } else {
            2 * self.decoder(i - 1).1
        };
        (input, out)
    }
}

/// How the variables of stem `stem` are named: TensorFlow numbered the layers of the four
/// networks one after the other (`conv2d`, `conv2d_1`, ...), vocals first.
pub(crate) struct Names {
    stem: usize,
}

impl Names {
    pub(crate) fn new(stem: usize) -> Self {
        Self { stem }
    }

    fn numbered(base: &str, n: usize) -> String {
        if n == 0 {
            base.to_owned()
        } else {
            format!("{base}_{n}")
        }
    }

    /// The encoder convolutions (0..6) and the mask convolution (6).
    pub(crate) fn conv(&self, i: usize) -> String {
        Self::numbered("conv2d", 7 * self.stem + i)
    }

    /// The transposed convolutions (0..6).
    pub(crate) fn deconv(&self, i: usize) -> String {
        Self::numbered("conv2d_transpose", 6 * self.stem + i)
    }

    /// The batch norms: the encoder's (0..6), then the decoder's (6..12).
    pub(crate) fn norm(&self, i: usize) -> String {
        Self::numbered("batch_normalization", 12 * self.stem + i)
    }
}

/// A U-Net ready to run.
pub struct Unet {
    plan: Arc<TypedSimplePlan>,
    spec: Spec,
}

impl std::fmt::Debug for Unet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Unet").field("spec", &self.spec).finish()
    }
}

/// Why a network could not be built or run.
#[derive(Debug, thiserror::Error)]
pub enum NetError {
    /// A variable is missing or has the wrong shape.
    #[error(transparent)]
    Checkpoint(#[from] CheckpointError),
    /// The graph could not be built, optimised or run.
    #[error("the network failed: {0}")]
    Graph(String),
}

fn graph(e: impl std::fmt::Display) -> NetError {
    NetError::Graph(e.to_string())
}

/// The model being built.
struct Builder<'a> {
    model: TypedModel,
    ck: &'a Checkpoint,
    names: Names,
    counter: usize,
}

impl Builder<'_> {
    fn name(&mut self, what: &str) -> String {
        self.counter += 1;
        format!("{what}.{}", self.counter)
    }

    fn constant(&mut self, what: &str, t: Tensor) -> Result<OutletId, NetError> {
        let name = self.name(what);
        self.model.add_const(name, t).map_err(graph)
    }

    fn wire(
        &mut self,
        what: &str,
        op: impl Into<Box<dyn TypedOp>>,
        inputs: &[OutletId],
    ) -> Result<OutletId, NetError> {
        let name = self.name(what);
        Ok(self.model.wire_node(name, op, inputs).map_err(graph)?[0])
    }

    /// A rank-4 constant holding one value (broadcast by the element-wise ops).
    fn scalar(&mut self, what: &str, v: f32) -> Result<OutletId, NetError> {
        let t = Tensor::from_shape(&[1, 1, 1, 1], &[v]).map_err(graph)?;
        self.constant(what, t)
    }

    /// `ELU(x) = max(x, 0) + (exp(min(x, 0)) - 1)`.
    fn elu(&mut self, x: OutletId) -> Result<OutletId, NetError> {
        let zero = self.scalar("zero", 0.0)?;
        let one = self.scalar("one", 1.0)?;
        let pos = self.wire("elu.pos", math::max(), &[x, zero])?;
        let neg = self.wire("elu.neg", math::min(), &[x, zero])?;
        let e = self.wire("elu.exp", math::exp(), &[neg])?;
        let e1 = self.wire("elu.sub", math::sub(), &[e, one])?;
        self.wire("elu.add", math::add(), &[pos, e1])
    }

    /// The batch norm `i` as a per-channel multiply and add over the last axis.
    fn norm(&mut self, x: OutletId, i: usize, channels: usize) -> Result<OutletId, NetError> {
        let base = self.names.norm(i);
        let get = |what: &str| -> Result<Tensor32, NetError> {
            Ok(self
                .ck
                .tensor_shaped(&format!("{base}/{what}"), &[channels])?)
        };
        let (gamma, beta) = (get("gamma")?, get("beta")?);
        let (mean, var) = (get("moving_mean")?, get("moving_variance")?);
        let scale: Vec<f32> = gamma
            .data
            .iter()
            .zip(&var.data)
            .map(|(g, v)| g / (v + BN_EPSILON).sqrt())
            .collect();
        let shift: Vec<f32> = beta
            .data
            .iter()
            .zip(&mean.data)
            .zip(&scale)
            .map(|((b, m), s)| b - m * s)
            .collect();
        let scale = self.constant(
            "bn.scale",
            Tensor::from_shape(&[1, 1, 1, channels], &scale).map_err(graph)?,
        )?;
        let shift = self.constant(
            "bn.shift",
            Tensor::from_shape(&[1, 1, 1, channels], &shift).map_err(graph)?,
        )?;
        let y = self.wire("bn.mul", math::mul(), &[x, scale])?;
        self.wire("bn.add", math::add(), &[y, shift])
    }

    /// An encoder or mask convolution: TensorFlow's `[h, w, in, out]` kernel is tract's `HWIO`.
    #[allow(clippy::too_many_arguments)]
    fn conv(
        &mut self,
        x: OutletId,
        var: &str,
        kernel: usize,
        stride: usize,
        dilation: usize,
        (cin, cout): (usize, usize),
    ) -> Result<OutletId, NetError> {
        let k = self
            .ck
            .tensor_shaped(&format!("{var}/kernel"), &[kernel, kernel, cin, cout])?;
        let b = self.ck.tensor_shaped(&format!("{var}/bias"), &[cout])?;
        let spec = PoolSpec::new(
            DataFormat::NHWC,
            tvec![kernel, kernel],
            PaddingSpec::SameUpper,
            Some(tvec![dilation, dilation]),
            Some(tvec![stride, stride]),
            cin,
            cout,
        );
        let k = self.constant(
            "kernel",
            Tensor::from_shape(&k.shape, &k.data).map_err(graph)?,
        )?;
        let b = self.constant("bias", Tensor::from_shape(&[cout], &b.data).map_err(graph)?)?;
        self.wire(
            "conv",
            Conv::with_default_compute(spec, KernelFormat::HWIO, 1, f32::datum_type()),
            &[x, k, b],
        )
    }

    /// A transposed convolution that doubles both axes. TensorFlow stores its kernel as
    /// `[h, w, out, in]`; tract wants `[h, w, in, out]`.
    fn deconv(
        &mut self,
        x: OutletId,
        var: &str,
        (cin, cout): (usize, usize),
    ) -> Result<OutletId, NetError> {
        let k = self
            .ck
            .tensor_shaped(&format!("{var}/kernel"), &[5, 5, cout, cin])?;
        let b = self.ck.tensor_shaped(&format!("{var}/bias"), &[cout])?;
        let mut swapped = vec![0f32; k.data.len()];
        for hw in 0..25 {
            for o in 0..cout {
                for i in 0..cin {
                    swapped[(hw * cin + i) * cout + o] = k.data[(hw * cout + o) * cin + i];
                }
            }
        }
        // The padding of the convolution this one is the transpose of (5x5, stride 2, SAME):
        // one before and two after.
        let spec = PoolSpec::new(
            DataFormat::NHWC,
            tvec![5, 5],
            PaddingSpec::Explicit(tvec![1, 1], tvec![2, 2]),
            Some(tvec![1, 1]),
            Some(tvec![2, 2]),
            cin,
            cout,
        );
        let k = self.constant(
            "dkernel",
            Tensor::from_shape(&[5, 5, cin, cout], &swapped).map_err(graph)?,
        )?;
        let b = self.constant(
            "dbias",
            Tensor::from_shape(&[cout], &b.data).map_err(graph)?,
        )?;
        self.wire(
            "deconv",
            Deconv::with_default_compute(
                spec,
                KernelFormat::HWIO,
                tvec![0, 0],
                1,
                f32::datum_type(),
            ),
            &[x, k, b],
        )
    }
}

impl Unet {
    /// Builds the network of stem `stem` (0 vocals, 1 drums, 2 bass, 3 other) of `spec`.
    ///
    /// # Errors
    /// A variable is missing or does not have the shape the network needs, or the graph cannot
    /// be built.
    pub fn build(ck: &Checkpoint, stem: usize, spec: &Spec) -> Result<Self, NetError> {
        if !spec.frames.is_multiple_of(64) || !spec.bins.is_multiple_of(64) {
            return Err(graph("the patch size must be a multiple of 64"));
        }
        let mut b = Builder {
            model: TypedModel::default(),
            ck,
            names: Names::new(stem),
            counter: 0,
        };
        let input = b
            .model
            .add_source("magnitude", f32::fact(spec.input_shape()))
            .map_err(graph)?;
        // Encoder.
        let mut skips = Vec::new();
        let mut x = input;
        for i in 0..6 {
            let var = b.names.conv(i);
            let raw = b.conv(x, &var, 5, 2, 1, spec.encoder(i))?;
            skips.push(raw);
            if i < 5 {
                let n = b.norm(raw, i, spec.channels[i])?;
                x = b.elu(n)?;
            } else {
                x = raw;
            }
        }
        // Decoder.
        for i in 0..6 {
            let var = b.names.deconv(i);
            let up = b.deconv(x, &var, spec.decoder(i))?;
            let act = b.elu(up)?;
            let out_channels = spec.decoder(i).1;
            let normed = b.norm(act, 6 + i, out_channels)?;
            x = if i < 5 {
                // The skip of the level above, in front of the decoder's own channels.
                b.wire("concat", TypedConcat::new(3), &[skips[4 - i], normed])?
            } else {
                normed
            };
        }
        // The mask.
        let var = b.names.conv(6);
        let logit = b.conv(x, &var, 4, 1, 2, (1, 2))?;
        let mask = b.wire("sigmoid", sigmoid(), &[logit])?;
        let out = b.wire("apply", math::mul(), &[mask, input])?;
        b.model.select_output_outlets(&[out]).map_err(graph)?;
        let plan = b
            .model
            .into_optimized()
            .map_err(graph)?
            .into_runnable()
            .map_err(graph)?;
        Ok(Self {
            plan,
            spec: spec.clone(),
        })
    }

    /// The size this network was built for.
    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    /// Runs the network on one patch: `input` is the magnitude spectrogram `[frames, bins, 2]`
    /// (time, frequency, channel); the result is the magnitude of the stem, same layout.
    ///
    /// # Errors
    /// The input has the wrong length, or the graph fails.
    pub fn run(&self, input: &[f32]) -> Result<Vec<f32>, NetError> {
        if input.len() != self.spec.cells() {
            return Err(graph(format!(
                "the patch has {} values, expected {}",
                input.len(),
                self.spec.cells()
            )));
        }
        let tensor = Tensor::from_shape(&self.spec.input_shape(), input).map_err(graph)?;
        let out = self.plan.run(tvec![tensor.into()]).map_err(graph)?;
        let view = out[0].to_plain_array_view::<f32>().map_err(graph)?;
        Ok(view.iter().copied().collect())
    }
}
