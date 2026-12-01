//! The plug-in side of ARA for the Atomik Rack test plugins: a real ARA plug-in written in Rust
//! over `atomik-ara-api`, with no VST3 in it (`atomik-test-vst3-ara` wraps it as a VST3 library).
//!
//! It is the specification of what a host must do, because it is strict: it records every misuse
//! of the interface as a [`Violation`] and reports it through the assert function the host
//! registered, so a host test fails on it. The rules it checks are the interface's: the thread of
//! every call; graph changes only inside an edit cycle and storing only outside one; an instance
//! bound once, before it is activated or given a state; a playback renderer's regions set only
//! while the instance is inactive; an editor renderer given regions or sequences, never both;
//! sample access switched only outside an edit cycle; objects destroyed children first; ids unique;
//! every struct as long as the first version of its type.
//!
//! # Licence of the interface
//!
//! The interface definitions it uses (`atomik-ara-api`) are a translation of the ARA API header,
//! Copyright (c) 2012-2025, Celemony Software GmbH, All Rights Reserved, licensed under the
//! Apache License, Version 2.0 (<http://www.apache.org/licenses/LICENSE-2.0>).
//!
//! # The plug-in
//!
//! A modification holds a list of [`model::Edit`]s (a Q15 gain and an optional inversion over a
//! span of source frames). The playback renderer renders the edited signal of the regions it holds
//! from `projectTimeSamples`, reading each source through an ARA audio reader on a prefetch thread
//! of its own; [`model::reference`] is the pure twin tests compare with, bit for bit. The editor
//! instance has parameters ([`instance::params`]) that make an edit from the host's selection
//! when a trigger rises; the edit lands at the next `notifyModelUpdates`, where the plug-in tells
//! the host what changed. Its analysis reads a whole source in chunks on a thread and reports
//! progress. Its archive ([`archive`]) is a versioned binary by persistent id; a second flavor
//! writes the older version, and the misbehaving flavors ([`Flavor`]) crash, hang or lie.

/// Defines one `unsafe extern "C" fn` entry point: the one place that says why that is sound.
macro_rules! entry {
    ($(#[$m:meta])* fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? $body:block) => {
        $(#[$m])*
        // SAFETY: a C entry point the host calls with the arguments the interface fixes; every
        // dereference of a host pointer is inside a helper that says why it is valid.
        unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? $body
    };
}

pub mod archive;
mod check;
mod controller;
mod doc;
mod factory;
mod host;
pub mod instance;
pub mod model;

pub use check::{Violation, take_violations, violations};
pub use controller::{live_documents, snapshot};
pub use doc::{
    ContextSnapshot, DocSnapshot, Flavor, ModificationSnapshot, SourceSnapshot,
    set_analysis_delay_ms,
};
pub use factory::{archive_ids, factory, init_count, persistent_id_text};
pub use instance::{AraInstance, Transport};
pub use model::{Edit, UNITY_Q15, preserves_signal, reference, reference_planar};
