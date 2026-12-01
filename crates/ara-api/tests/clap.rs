//! Layout of the two function tables of the CLAP binding, and its id strings.
//!
//! Both tables hold nothing but function pointers, so every member sits at a multiple of the
//! pointer size and there is no padding on any architecture (the interface's packing does not
//! change that). The numbers are pinned in pointer units; the 64-bit sizes are spelled out.

use atomik_ara_api::clap::*;
use core::mem::{offset_of, size_of};

const PTR: usize = size_of::<usize>();

#[test]
fn the_factory_extension_is_three_pointers() {
    assert_eq!(size_of::<ClapARAFactory>(), 3 * PTR);
    assert_eq!(offset_of!(ClapARAFactory, get_factory_count), 0);
    assert_eq!(offset_of!(ClapARAFactory, get_ara_factory), PTR);
    assert_eq!(offset_of!(ClapARAFactory, get_plugin_id), 2 * PTR);
    // SAFETY: a function pointer type only; nothing is called.
    assert_eq!(size_of::<Option<unsafe extern "C" fn()>>(), PTR);
    if cfg!(target_pointer_width = "64") {
        assert_eq!(size_of::<ClapARAFactory>(), 24);
    }
}

#[test]
fn the_plugin_extension_is_two_pointers() {
    assert_eq!(size_of::<ClapARAPlugInExtension>(), 2 * PTR);
    assert_eq!(offset_of!(ClapARAPlugInExtension, get_factory), 0);
    assert_eq!(
        offset_of!(ClapARAPlugInExtension, bind_to_document_controller),
        PTR
    );
    if cfg!(target_pointer_width = "64") {
        assert_eq!(size_of::<ClapARAPlugInExtension>(), 16);
    }
}

#[test]
fn the_ids_are_the_ones_the_interface_fixes() {
    assert_eq!(EXT_ARA_FACTORY.to_str(), Ok("org.ara-audio.ara.factory/2"));
    assert_eq!(
        EXT_ARA_FACTORY_COMPAT.to_str(),
        Ok("org.ara-audio.ara.factory.draft/2")
    );
    assert_eq!(
        EXT_ARA_PLUGINEXTENSION.to_str(),
        Ok("org.ara-audio.ara.pluginextension/2")
    );
    assert_eq!(
        EXT_ARA_PLUGINEXTENSION_COMPAT.to_str(),
        Ok("org.ara-audio.ara.pluginextension.draft/2")
    );
    assert_eq!(FEATURE_ARA_SUPPORTED.to_str(), Ok("ara:supported"));
    assert_eq!(FEATURE_ARA_REQUIRED.to_str(), Ok("ara:required"));
}
