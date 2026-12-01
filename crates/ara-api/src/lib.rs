//! A hand translation of the ARA 2.3 plug-in interface into Rust: the types, the structs and
//! the function tables a host and a plug-in exchange, in the order and with the layout the
//! interface fixes.
//!
//! The crate has no dependency and no `unsafe` block. Nothing here downloads, builds or reads the
//! interface's own sources: `tests/layout.rs` holds the size and offset of every member as data,
//! per architecture family, and checks the Rust structs against it.
//!
//! # Licence of the interface
//!
//! The interface definitions in this crate are a translation into Rust of the ARA API header. The
//! ARA API is Copyright (c) 2012-2025, Celemony Software GmbH, All Rights Reserved, and is
//! licensed under the Apache License, Version 2.0 (<http://www.apache.org/licenses/LICENSE-2.0>);
//! the software is distributed on an "AS IS" basis, without warranties or conditions of any kind.
//! The translation is part of Atomik Rack, which is GPL-3.0-or-later; the notice also goes with
//! every release (see `docs/DEPENDENCIES.md`).
//!
//! # Layout rules
//!
//! - Every interface struct is `repr(C)`; on x86 and x86-64 it is also packed to one byte (the
//!   interface's historical choice), on ARM it has natural alignment. On x86 a pointer to a struct
//!   from the other side may therefore be unaligned: read members by value
//!   ([`read_member!`]), never through a reference to the struct or to a member.
//! - A versioned struct starts with `structSize`. The side that fills it puts
//!   [`implemented_struct_size!`] of its last member there; the side that reads it tests a member
//!   with [`implements_field`] before using it. A received struct may be larger than this crate
//!   knows, and never smaller than the `MinSize` constant of its type.
//! - Function members are `Option<unsafe extern "C" fn(..)>`: a null member is `None`.
//! - Enumerations are `i32` constants named as in the interface (`kARA...`).
//! - Opaque references are pointer newtypes, one per kind of object and one per side, so a host
//!   reference cannot be passed where a plug-in reference is expected.
//! - `ARAAPIGeneration` values 1 to 3 do not exist on ARM in the interface; the constants exist
//!   on every target, and a host never asks for less than 4.

#![allow(non_upper_case_globals)]

mod base;
mod host;
mod model;
mod plugin;

pub use base::*;
pub use host::*;
pub use model::*;
pub use plugin::*;

/// The VST3 binding of ARA: class category, interface ids and entry points.
pub mod vst3 {
    /// The class category of the main factory class in a VST3 factory.
    pub const MAIN_FACTORY_CLASS: &str = "ARA Main Factory Class";
    /// Interface id of the main factory interface (`getFactory`), as four 32-bit words in the
    /// order a VST3 class id is written.
    pub const IMAIN_FACTORY_IID: [u32; 4] = [0xDB2A_1669, 0xFAFD_42A5, 0xA82F_864F, 0x7B68_72EA];
    /// Interface id of the first entry point interface (`getFactory`, the deprecated
    /// `bindToDocumentController`).
    pub const IPLUGIN_ENTRY_POINT_IID: [u32; 4] =
        [0x1281_4E54, 0xA1CE_4076, 0x82B9_6813, 0x1695_0BD6];
    /// Interface id of the second entry point interface (`bindToDocumentControllerWithRoles`).
    pub const IPLUGIN_ENTRY_POINT2_IID: [u32; 4] =
        [0xCD9A_5913, 0xC9EB_46D7, 0x96CA_53AD, 0xD1DB_89F5];
}

/// The CLAP binding of ARA: the extension ids, the feature strings and the two function tables
/// (the factory extension of the library and the extension of a plugin instance).
///
/// The two tables hold nothing but function pointers, so they have no padding and the same
/// layout whatever the packing of the rest of the interface; `tests/clap.rs` pins sizes and
/// offsets in pointer units. A plugin pointer is `*const c_void` here (the interface passes a
/// `clap_plugin_t`), so this crate needs no CLAP types.
pub mod clap {
    use crate::{
        ARADocumentControllerRef, ARAFactory, ARAPlugInExtensionInstance,
        ARAPlugInInstanceRoleFlags,
    };
    use core::ffi::{CStr, c_char, c_void};

    /// Id of the factory extension: asked of the library entry (`get_factory`).
    pub const EXT_ARA_FACTORY: &CStr = c"org.ara-audio.ara.factory/2";
    /// The factory id of the first drafts of the binding; the header says it may be removed.
    pub const EXT_ARA_FACTORY_COMPAT: &CStr = c"org.ara-audio.ara.factory.draft/2";
    /// Id of the plug-in extension: asked of a plugin instance (`get_extension`).
    pub const EXT_ARA_PLUGINEXTENSION: &CStr = c"org.ara-audio.ara.pluginextension/2";
    /// The plug-in extension id of the first drafts of the binding; the header says it may be
    /// removed.
    pub const EXT_ARA_PLUGINEXTENSION_COMPAT: &CStr = c"org.ara-audio.ara.pluginextension.draft/2";
    /// The plugin feature that says the plugin supports ARA.
    pub const FEATURE_ARA_SUPPORTED: &CStr = c"ara:supported";
    /// The plugin feature that says the plugin needs ARA.
    pub const FEATURE_ARA_REQUIRED: &CStr = c"ara:required";

    /// The factory extension: the ARA-capable plugins of a library. The list can differ in count
    /// and order from the plugin factory's; a host maps an entry to a plugin by the plugin id.
    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(non_snake_case)]
    pub struct ClapARAFactory {
        /// How many ARA factories (ARA-capable plugins) there are.
        // SAFETY: the pointer type only; calling one is the caller's `unsafe` block.
        pub get_factory_count: Option<unsafe extern "C" fn(*const ClapARAFactory) -> u32>,
        /// The `ARAFactory` of the plugin at an index; valid until the entry's `deinit`.
        // SAFETY: as above.
        pub get_ara_factory:
            Option<unsafe extern "C" fn(*const ClapARAFactory, u32) -> *const ARAFactory>,
        /// The id of the CLAP plugin the factory at an index belongs to; valid until `deinit`.
        // SAFETY: as above.
        pub get_plugin_id:
            Option<unsafe extern "C" fn(*const ClapARAFactory, u32) -> *const c_char>,
    }

    /// The extension of a plugin instance: its factory and the binding to a document controller.
    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(non_snake_case)]
    pub struct ClapARAPlugInExtension {
        /// The `ARAFactory` of the plugin (the argument is the `clap_plugin_t`).
        // SAFETY: as above.
        pub get_factory: Option<unsafe extern "C" fn(*const c_void) -> *const ARAFactory>,
        /// Binds the instance to a document controller with the roles it is assigned: once in the
        /// life of the instance, before its first activation, state load or editor.
        // SAFETY: as above.
        pub bind_to_document_controller: Option<
            unsafe extern "C" fn(
                *const c_void,
                ARADocumentControllerRef,
                ARAPlugInInstanceRoleFlags,
                ARAPlugInInstanceRoleFlags,
            ) -> *const ARAPlugInExtensionInstance,
        >,
    }
}
