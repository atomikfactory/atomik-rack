//! Optional learned stem separation: Deezer's Spleeter 4-stem model, run in Rust.
//!
//! The weights are **not** in the repository and not in the installer. The user downloads
//! Deezer's own `4stems.tar.gz` once, after a dialog that says what it is, where it comes from,
//! how big it is and under which licence (see [`model`]); the SHA-256 and the size are pinned in
//! this crate and checked after the download and before every load.
//!
//! * [`checkpoint`] reads the TensorFlow 1 checkpoint inside the archive (tar, gzip, and the
//!   table of variables) without TensorFlow.
//! * [`unet`] builds the network of one stem on `tract-core` from those variables.
//! * [`pipeline`] runs the STFT, the four networks, the masks and the inverse transform patch by
//!   patch and streams the stems to the same [`atomik_stems::StemSink`] the signal-processing
//!   split uses, with progress and cancel.
//!
//! The built-in signal-processing separator of `atomik-stems` stays the default; this crate is
//! only reached when the user chose the model and downloaded it.

pub mod checkpoint;
pub mod model;
pub mod pipeline;
pub mod unet;

#[doc(hidden)]
pub mod testing;

pub use checkpoint::{Checkpoint, CheckpointError, Tensor32};
pub use pipeline::{LoadError, Spleeter};
pub use unet::{NetError, Spec, Unet};
