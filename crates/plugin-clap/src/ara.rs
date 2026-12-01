//! ARA (Audio Random Access) in the CLAP backend: finding a plugin's ARA side at scan time and
//! binding an instance to an ARA document.
//!
//! * **Discovery.** A CLAP library offers an ARA factory (the factory extension of the library
//!   entry, asked of `get_factory`) that lists the ARA-capable plugins of the library. The list can
//!   differ in count and order from the plugin factory's, so an entry is paired with a plugin by
//!   the plugin id the entry states. [`entries`] lists them, [`scan_plugin`] reads the static
//!   `ARAFactory` description of one into an [`AraInfo`]. The scan reads the description only: it
//!   does not initialise ARA and creates no document. An entry that misbehaves (its factory is
//!   shorter than the first version of the interface, a required member is missing, a string is
//!   not terminated, it speaks no generation this host can) gives no [`AraInfo`] and a reason for
//!   the scan log; the plugin is still listed as a plain plugin.
//! * **Binding.** [`bind`] is called right after the plugin initialised, before anything else is
//!   asked of it (no activation, no state, no port or parameter table, no editor): it asks the
//!   plugin for its ARA extension, binds it to the document controller registered under the
//!   binding's document id with the roles of the binding, checks that the plugin gave a renderer
//!   or view for each assigned role, and keeps the extension instance the plugin returned in a
//!   [`Bound`]. The extension instance belongs to the plugin and is never used after it is
//!   destroyed: the instance drops its [`Bound`] first.
//!
//! The interface structs may be unaligned (they are packed on x86), so every member is read by
//! value through [`read_member!`]; no reference to an interface struct is ever formed. The two
//! function tables of the CLAP binding hold pointers only and are read by value too.

use atomik_ara_api::clap as ids;
use atomik_ara_api::{
    ARAContentTimeRange, ARADocumentControllerRef, ARAEditorRendererInterface,
    ARAEditorViewInterface, ARAFactory, ARAPlaybackRegionRef, ARAPlaybackRendererInterface,
    ARAPlugInExtensionInstance, ARARegionSequenceRef, ARAViewSelection, implements_field,
    kARAAPIGeneration_2_0_Final, kARAAPIGeneration_2_3_Final, kARAEditorRendererInterfaceMinSize,
    kARAEditorViewInterfaceMinSize, kARAFactoryMinSize, kARAPlaybackRendererInterfaceMinSize,
    kARAPlugInExtensionInstanceMinSize, kARAViewSelectionMinSize, read_member,
};
use atomik_plugin_host::{
    AraBinding, AraInfo, AraRoles, AraSelection, AraSequenceRef, BackendError, ara_controller,
    assert_main_thread,
};
use clack_host::prelude::PluginEntry;
use clap_sys::plugin::clap_plugin;
use std::ffi::{c_char, c_void};
use std::ptr::NonNull;

/// The longest text the scan reads from the plugin's static description, in bytes.
const MAX_TEXT: usize = 1024;
/// The most older archive ids the scan reads.
const MAX_COMPATIBLE_IDS: usize = 64;
/// The most analysable content types the scan reads.
const MAX_CONTENT_TYPES: usize = 256;
/// The most entries the scan reads from a library's ARA factory.
const MAX_ENTRIES: u32 = 4096;

/// The highest ARA API generation this host speaks.
const HIGHEST_GENERATION: i32 = kARAAPIGeneration_2_3_Final;
/// The lowest ARA API generation this host speaks: 2.0 final, the first with the whole of the
/// interface (the archive functions) a host needs.
const LOWEST_GENERATION: i32 = kARAAPIGeneration_2_0_Final;

/// One entry of a library's ARA factory: the id of the CLAP plugin it belongs to and the plugin's
/// static `ARAFactory` (valid until the library entry is deinitialised).
#[derive(Debug, Clone)]
pub(crate) struct AraEntry {
    pub plugin_id: String,
    pub factory: *const ARAFactory,
}

/// The factory extension of the library entry, when it offers one: the current id first, then the
/// id of the first drafts.
fn raw_factory(entry: &PluginEntry) -> Option<NonNull<ids::ClapARAFactory>> {
    let get_factory = entry.raw_entry().get_factory?;
    [ids::EXT_ARA_FACTORY, ids::EXT_ARA_FACTORY_COMPAT]
        .into_iter()
        .find_map(|id| {
            // SAFETY: a loaded, initialised entry (a `PluginEntry` is both) and a NUL-terminated
            // factory id; the answer is null or a table that lives until `deinit`.
            let table = unsafe { get_factory(id.as_ptr()) };
            NonNull::new(table.cast_mut().cast::<ids::ClapARAFactory>())
        })
}

/// The entries of the library's ARA factory, in the factory's order; empty for a library without
/// one or with a factory that lacks a function. An entry with no plugin id is left out.
pub(crate) fn entries(entry: &PluginEntry) -> Vec<AraEntry> {
    let Some(table) = raw_factory(entry) else {
        return Vec::new();
    };
    // SAFETY: the table is the library's static data, valid until `deinit` (the entry is alive);
    // it holds function pointers only, so a by-value read is aligned and complete.
    let funcs = unsafe { table.as_ptr().read() };
    let (Some(count), Some(factory_at), Some(id_at)) = (
        funcs.get_factory_count,
        funcs.get_ara_factory,
        funcs.get_plugin_id,
    ) else {
        return Vec::new();
    };
    // SAFETY: the library's own function with its own table.
    let count = unsafe { count(table.as_ptr()) }.min(MAX_ENTRIES);
    let mut out = Vec::new();
    for index in 0..count {
        // SAFETY: as above, for an index below the count the library gave.
        let (id, factory) = unsafe {
            (
                id_at(table.as_ptr(), index),
                factory_at(table.as_ptr(), index),
            )
        };
        // SAFETY: a plugin id is a NUL-terminated string the library keeps until `deinit`, or
        // null.
        let id = unsafe { text(id, "a plugin id") }.unwrap_or_default();
        if !id.is_empty() {
            out.push(AraEntry {
                plugin_id: id,
                factory,
            });
        }
    }
    out
}

/// What the scan makes of the ARA side of the plugin `plugin_id`: the plugin's ARA description,
/// or the reason it is left out. `(None, None)` for a plugin without an entry in `entries`.
pub(crate) fn scan_plugin(
    entries: &[AraEntry],
    plugin_id: &str,
) -> (Option<AraInfo>, Option<String>) {
    let Some(found) = entries.iter().find(|e| e.plugin_id == plugin_id) else {
        return (None, None);
    };
    // SAFETY: the factory is the plugin's static description, valid while its library is loaded
    // (the entry the list came from is alive in the caller).
    match unsafe { info_of(found.factory) } {
        Ok(info) => (Some(info), None),
        Err(reason) => (None, Some(format!("the ARA factory is not used: {reason}"))),
    }
}

/// Finds the ARA factory of the plugin `plugin_id` and reads its description. Returns the
/// factory's address, which stays valid for as long as `entry` (a clone of the library's entry)
/// is alive.
pub(crate) fn open_factory(
    entry: &PluginEntry,
    plugin_id: &str,
) -> Result<(usize, AraInfo), String> {
    let found = entries(entry)
        .into_iter()
        .find(|e| e.plugin_id == plugin_id)
        .ok_or_else(|| "the plugin has no ARA factory".to_string())?;
    // SAFETY: the factory is the plugin's static description, valid while the entry is alive.
    let info = unsafe { info_of(found.factory) }?;
    Ok((found.factory as usize, info))
}

/// The text behind a persistent id or UTF-8 string of the plugin's static description, at most
/// [`MAX_TEXT`] bytes. A null pointer is an empty text; a text that is not terminated within the
/// bound is an error.
///
/// # Safety
/// `p` is null or points at readable memory up to its NUL or [`MAX_TEXT`] bytes, whichever comes
/// first.
unsafe fn text(p: *const c_char, what: &str) -> Result<String, String> {
    if p.is_null() {
        return Ok(String::new());
    }
    let mut len = 0;
    // SAFETY: the caller promises the bytes up to the NUL or the bound are readable.
    while len < MAX_TEXT && unsafe { p.add(len).read() } != 0 {
        len += 1;
    }
    if len == MAX_TEXT {
        return Err(format!("{what} is not terminated within {MAX_TEXT} bytes"));
    }
    // SAFETY: `len` bytes up to a NUL were just read.
    let bytes = unsafe { std::slice::from_raw_parts(p.cast::<u8>(), len) };
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

/// A persistent id: 7-bit ASCII, not empty.
fn persistent(text: String, what: &str) -> Result<String, String> {
    if text.is_empty() {
        Err(format!("{what} is empty"))
    } else if !text.is_ascii() {
        Err(format!("{what} is not 7-bit ASCII"))
    } else {
        Ok(text)
    }
}

/// Reads the plugin's static `ARAFactory` description, or says why it is not usable.
///
/// # Safety
/// `factory` is null or points at an `ARAFactory` the plugin published, valid for reads of its
/// `structSize` bytes (and of the strings and tables it points at) while this runs.
unsafe fn info_of(factory: *const ARAFactory) -> Result<AraInfo, String> {
    if factory.is_null() {
        return Err("the main factory gave no factory".to_string());
    }
    // SAFETY: a non-null factory is readable for its first member.
    let size = unsafe { read_member!(factory, ARAFactory, structSize) };
    if size < kARAFactoryMinSize {
        return Err(format!(
            "the factory is {size} bytes, shorter than the {kARAFactoryMinSize} of its first version"
        ));
    }
    // SAFETY: the struct reaches every member up to `supportedPlaybackTransformationFlags`
    // (checked above), and the strings and tables are the plugin's static data.
    unsafe {
        let lowest = read_member!(factory, ARAFactory, lowestSupportedApiGeneration);
        let highest = read_member!(factory, ARAFactory, highestSupportedApiGeneration);
        if lowest > highest {
            return Err(format!(
                "the factory's generations are the wrong way round ({lowest} to {highest})"
            ));
        }
        if highest < LOWEST_GENERATION || lowest > HIGHEST_GENERATION {
            return Err(format!(
                "the plugin speaks ARA API generation {lowest} to {highest}, this host needs one \
                 between {LOWEST_GENERATION} and {HIGHEST_GENERATION}"
            ));
        }
        for (present, name) in [
            (
                read_member!(factory, ARAFactory, initializeARAWithConfiguration).is_some(),
                "initializeARAWithConfiguration",
            ),
            (
                read_member!(factory, ARAFactory, uninitializeARA).is_some(),
                "uninitializeARA",
            ),
            (
                read_member!(factory, ARAFactory, createDocumentControllerWithDocument).is_some(),
                "createDocumentControllerWithDocument",
            ),
        ] {
            if !present {
                return Err(format!("the factory has no {name}"));
            }
        }
        let factory_id = persistent(
            text(
                read_member!(factory, ARAFactory, factoryID),
                "the factory id",
            )?,
            "the factory id",
        )?;
        let archive_id = persistent(
            text(
                read_member!(factory, ARAFactory, documentArchiveID),
                "the archive id",
            )?,
            "the archive id",
        )?;
        let name = text(read_member!(factory, ARAFactory, plugInName), "the name")?;
        if name.is_empty() {
            return Err("the factory has no name".to_string());
        }
        let compatible_count = read_member!(factory, ARAFactory, compatibleDocumentArchiveIDsCount);
        let compatible = read_member!(factory, ARAFactory, compatibleDocumentArchiveIDs);
        if compatible_count > MAX_COMPATIBLE_IDS {
            return Err(format!(
                "the factory lists {compatible_count} older archive ids (at most {MAX_COMPATIBLE_IDS})"
            ));
        }
        if compatible_count > 0 && compatible.is_null() {
            return Err("the factory counts older archive ids and lists none".to_string());
        }
        let mut compatible_archive_ids = Vec::with_capacity(compatible_count);
        for i in 0..compatible_count {
            compatible_archive_ids.push(persistent(
                text(compatible.add(i).read_unaligned(), "an older archive id")?,
                "an older archive id",
            )?);
        }
        let type_count = read_member!(factory, ARAFactory, analyzeableContentTypesCount);
        let types = read_member!(factory, ARAFactory, analyzeableContentTypes);
        if type_count > MAX_CONTENT_TYPES {
            return Err(format!(
                "the factory lists {type_count} content types (at most {MAX_CONTENT_TYPES})"
            ));
        }
        if type_count > 0 && types.is_null() {
            return Err("the factory counts content types and lists none".to_string());
        }
        let content_types = (0..type_count)
            .map(|i| types.add(i).read_unaligned() as u32)
            .collect();
        Ok(AraInfo {
            factory_id,
            name,
            vendor: text(
                read_member!(factory, ARAFactory, manufacturerName),
                "the maker's name",
            )?,
            version: text(read_member!(factory, ARAFactory, version), "the version")?,
            url: text(
                read_member!(factory, ARAFactory, informationURL),
                "the information url",
            )?,
            generation: (
                u32::try_from(lowest).unwrap_or(0),
                u32::try_from(highest).unwrap_or(0),
            ),
            archive_id,
            compatible_archive_ids,
            transformations: read_member!(factory, ARAFactory, supportedPlaybackTransformationFlags)
                as u32,
            content_types,
        })
    }
}

// ----- binding ------------------------------------------------------------------------------------

/// What an instance holds of its ARA binding: the roles the plugin reports for it and the
/// extension instance the plugin returned. The extension instance is the plugin's: it is valid
/// while the component lives and is never used after the component is terminated, so the
/// instance drops this before it terminates.
#[derive(Debug)]
pub(crate) struct Bound {
    roles: AraRoles,
    extension: *const ARAPlugInExtensionInstance,
    /// The regions the playback renderer holds now (the plugin's region references).
    playback: Vec<usize>,
    /// The region sequences the editor renderer holds now (the plugin's sequence references).
    editor_sequences: Vec<usize>,
}

impl Bound {
    /// The roles the plugin reports: one for each renderer or view it gave a reference for.
    pub(crate) fn roles(&self) -> AraRoles {
        self.roles
    }

    /// Makes the playback renderer hold exactly `regions`: the ones it holds that are not wanted
    /// are removed first, then the new ones are added. The caller checks the instance is not
    /// active (the interface allows these calls only then) and is on the main thread.
    ///
    /// # Errors
    /// The instance has no playback renderer role, or the plugin's extension instance does not
    /// reach the playback renderer's functions.
    pub(crate) fn set_playback_regions(&mut self, regions: &[usize]) -> Result<(), BackendError> {
        if !self.roles.contains(AraRoles::PLAYBACK) {
            return Err(BackendError::Unsupported(
                "the instance has no ARA playback renderer role".to_string(),
            ));
        }
        // SAFETY: the extension instance is the plugin's, valid while the component lives (the
        // instance drops this binding before it terminates the component) and for reads of its
        // `structSize`, which the binding checked reaches the first version; the renderer's table
        // is read the same way, by value.
        let (renderer, add, remove) = unsafe {
            let size = read_member!(self.extension, ARAPlugInExtensionInstance, structSize);
            if !implements_field!(size, ARAPlugInExtensionInstance, playbackRendererInterface) {
                return Err(BackendError::Failed(
                    "the extension instance has no playback renderer".to_string(),
                ));
            }
            let renderer = read_member!(
                self.extension,
                ARAPlugInExtensionInstance,
                playbackRendererRef
            );
            let table = read_member!(
                self.extension,
                ARAPlugInExtensionInstance,
                playbackRendererInterface
            );
            if renderer.is_null() || table.is_null() {
                return Err(BackendError::Failed(
                    "the plugin gave no playback renderer".to_string(),
                ));
            }
            let table_size = read_member!(table, ARAPlaybackRendererInterface, structSize);
            if table_size < kARAPlaybackRendererInterfaceMinSize {
                return Err(BackendError::Failed(
                    "the playback renderer's table is shorter than its first version".to_string(),
                ));
            }
            (
                renderer,
                read_member!(table, ARAPlaybackRendererInterface, addPlaybackRegion),
                read_member!(table, ARAPlaybackRendererInterface, removePlaybackRegion),
            )
        };
        let (Some(add), Some(remove)) = (add, remove) else {
            return Err(BackendError::Failed(
                "the playback renderer lacks its region functions".to_string(),
            ));
        };
        let held = std::mem::take(&mut self.playback);
        for region in held.iter().filter(|r| !regions.contains(r)) {
            // SAFETY: the plugin's own function with its renderer and a region it was given and
            // still holds; the instance is inactive, on the main thread.
            unsafe { remove(renderer, ARAPlaybackRegionRef(*region as *mut c_void)) };
        }
        let mut now: Vec<usize> = held.into_iter().filter(|r| regions.contains(r)).collect();
        for region in regions {
            if !now.contains(region) {
                // SAFETY: as above, for a region of the document the instance is bound to.
                unsafe { add(renderer, ARAPlaybackRegionRef(*region as *mut c_void)) };
                now.push(*region);
            }
        }
        self.playback = now;
        Ok(())
    }

    /// Makes the editor renderer hold exactly `sequences` (sequences only: the interface asks a
    /// host not to mix region calls and sequence calls on one editor renderer). Allowed at any
    /// time; the caller is on the main thread.
    ///
    /// # Errors
    /// The instance has no editor renderer role, or the plugin's extension instance does not
    /// reach the editor renderer's functions.
    pub(crate) fn set_editor_scope(
        &mut self,
        sequences: &[AraSequenceRef],
    ) -> Result<(), BackendError> {
        if !self.roles.contains(AraRoles::EDITOR_RENDERER) {
            return Err(BackendError::Unsupported(
                "the instance has no ARA editor renderer role".to_string(),
            ));
        }
        // SAFETY: the extension instance is the plugin's, valid while the component lives and for
        // reads of its `structSize`; the renderer's table is read the same way, by value.
        let (renderer, add, remove) = unsafe {
            let size = read_member!(self.extension, ARAPlugInExtensionInstance, structSize);
            if !implements_field!(size, ARAPlugInExtensionInstance, editorRendererInterface) {
                return Err(BackendError::Failed(
                    "the extension instance has no editor renderer".to_string(),
                ));
            }
            let renderer = read_member!(
                self.extension,
                ARAPlugInExtensionInstance,
                editorRendererRef
            );
            let table = read_member!(
                self.extension,
                ARAPlugInExtensionInstance,
                editorRendererInterface
            );
            if renderer.is_null() || table.is_null() {
                return Err(BackendError::Failed(
                    "the plugin gave no editor renderer".to_string(),
                ));
            }
            let table_size = read_member!(table, ARAEditorRendererInterface, structSize);
            if table_size < kARAEditorRendererInterfaceMinSize {
                return Err(BackendError::Failed(
                    "the editor renderer's table is shorter than its first version".to_string(),
                ));
            }
            (
                renderer,
                read_member!(table, ARAEditorRendererInterface, addRegionSequence),
                read_member!(table, ARAEditorRendererInterface, removeRegionSequence),
            )
        };
        let (Some(add), Some(remove)) = (add, remove) else {
            return Err(BackendError::Failed(
                "the editor renderer lacks its sequence functions".to_string(),
            ));
        };
        let wanted: Vec<usize> = sequences.iter().map(|s| s.0).collect();
        let held = std::mem::take(&mut self.editor_sequences);
        for sequence in held.iter().filter(|s| !wanted.contains(s)) {
            // SAFETY: the plugin's own function with its renderer and a sequence it was given and
            // still holds; on the main thread.
            unsafe { remove(renderer, ARARegionSequenceRef(*sequence as *mut c_void)) };
        }
        let mut now: Vec<usize> = held.into_iter().filter(|s| wanted.contains(s)).collect();
        for sequence in wanted {
            if !now.contains(&sequence) {
                // SAFETY: as above, for a sequence of the document the instance is bound to.
                unsafe { add(renderer, ARARegionSequenceRef(sequence as *mut c_void)) };
                now.push(sequence);
            }
        }
        self.editor_sequences = now;
        Ok(())
    }

    /// Tells the editor view what is selected (`notifySelection`): the selection replaces the
    /// last one, an empty one included. The caller is on the main thread.
    ///
    /// # Errors
    /// The instance has no editor view role, or the plugin's extension instance does not reach
    /// the editor view's function.
    pub(crate) fn select(&mut self, selection: &AraSelection) -> Result<(), BackendError> {
        if !self.roles.contains(AraRoles::EDITOR_VIEW) {
            return Err(BackendError::Unsupported(
                "the instance has no ARA editor view role".to_string(),
            ));
        }
        // SAFETY: as in `set_editor_scope`, for the editor view's reference and table.
        let (view, notify) = unsafe {
            let size = read_member!(self.extension, ARAPlugInExtensionInstance, structSize);
            if !implements_field!(size, ARAPlugInExtensionInstance, editorViewInterface) {
                return Err(BackendError::Failed(
                    "the extension instance has no editor view".to_string(),
                ));
            }
            let view = read_member!(self.extension, ARAPlugInExtensionInstance, editorViewRef);
            let table = read_member!(
                self.extension,
                ARAPlugInExtensionInstance,
                editorViewInterface
            );
            if view.is_null() || table.is_null() {
                return Err(BackendError::Failed(
                    "the plugin gave no editor view".to_string(),
                ));
            }
            let table_size = read_member!(table, ARAEditorViewInterface, structSize);
            if table_size < kARAEditorViewInterfaceMinSize {
                return Err(BackendError::Failed(
                    "the editor view's table is shorter than its first version".to_string(),
                ));
            }
            (
                view,
                read_member!(table, ARAEditorViewInterface, notifySelection),
            )
        };
        let Some(notify) = notify else {
            return Err(BackendError::Failed(
                "the editor view lacks notifySelection".to_string(),
            ));
        };
        let regions: Vec<ARAPlaybackRegionRef> = selection
            .regions
            .iter()
            .map(|r| ARAPlaybackRegionRef(r.0 as *mut c_void))
            .collect();
        let sequences: Vec<ARARegionSequenceRef> = selection
            .sequences
            .iter()
            .map(|s| ARARegionSequenceRef(s.0 as *mut c_void))
            .collect();
        let range = selection
            .range
            .map(|(start, duration)| ARAContentTimeRange { start, duration });
        let block = ARAViewSelection {
            structSize: kARAViewSelectionMinSize,
            playbackRegionRefsCount: regions.len(),
            playbackRegionRefs: regions.as_ptr(),
            regionSequenceRefsCount: sequences.len(),
            regionSequenceRefs: sequences.as_ptr(),
            timeRange: range.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
        };
        // SAFETY: the plugin's own function with its view and a selection struct that, with the
        // arrays and the range it points at, lives until the call returns; the plugin copies what
        // it keeps.
        unsafe { notify(view, &raw const block) };
        Ok(())
    }
}

/// The roles a returned extension instance reports, read by value.
///
/// # Safety
/// `block` points at the extension instance the plugin returned, valid for reads of its
/// `structSize` bytes.
unsafe fn roles_of(block: *const ARAPlugInExtensionInstance) -> Result<AraRoles, String> {
    // SAFETY: a non-null block is readable for its first member.
    let size = unsafe { read_member!(block, ARAPlugInExtensionInstance, structSize) };
    if size < kARAPlugInExtensionInstanceMinSize {
        return Err(format!(
            "the extension instance is {size} bytes, shorter than the {kARAPlugInExtensionInstanceMinSize} of its first version"
        ));
    }
    // SAFETY: each reference is read only when `structSize` reaches it.
    let (playback, editor, view) = unsafe {
        (
            implements_field!(size, ARAPlugInExtensionInstance, playbackRendererRef)
                && !read_member!(block, ARAPlugInExtensionInstance, playbackRendererRef).is_null(),
            implements_field!(size, ARAPlugInExtensionInstance, editorRendererRef)
                && !read_member!(block, ARAPlugInExtensionInstance, editorRendererRef).is_null(),
            implements_field!(size, ARAPlugInExtensionInstance, editorViewRef)
                && !read_member!(block, ARAPlugInExtensionInstance, editorViewRef).is_null(),
        )
    };
    let mut roles = AraRoles::NONE;
    if playback {
        roles = roles | AraRoles::PLAYBACK;
    }
    if editor {
        roles = roles | AraRoles::EDITOR_RENDERER;
    }
    if view {
        roles = roles | AraRoles::EDITOR_VIEW;
    }
    Ok(roles)
}

/// The plugin's ARA extension, when it has one: the current id first, then the id of the first
/// drafts.
fn raw_extension(plugin: &clap_plugin) -> Option<NonNull<ids::ClapARAPlugInExtension>> {
    let get_extension = plugin.get_extension?;
    [
        ids::EXT_ARA_PLUGINEXTENSION,
        ids::EXT_ARA_PLUGINEXTENSION_COMPAT,
    ]
    .into_iter()
    .find_map(|id| {
        // SAFETY: the plugin's own function with its own pointer and a NUL-terminated
        // extension id; the answer is null or a table that lives as long as the plugin.
        let table = unsafe { get_extension(std::ptr::from_ref(plugin), id.as_ptr()) };
        NonNull::new(table.cast_mut().cast::<ids::ClapARAPlugInExtension>())
    })
}

/// Binds the initialised `plugin` to the ARA document of `binding` with its roles. The caller
/// drops the plugin when this fails.
///
/// # Errors
/// The binding is invalid (no role, an unknown role), its document is not registered, the
/// plugin has no ARA extension, it refused the binding, or it gave no renderer or view for an
/// assigned role.
pub(crate) fn bind(plugin: &clap_plugin, binding: &AraBinding) -> Result<Bound, BackendError> {
    assert_main_thread("binding a CLAP plugin to an ARA document");
    if let Some(problem) = binding.problem() {
        return Err(BackendError::Failed(problem.to_string()));
    }
    let controller = ara_controller(binding.document).ok_or_else(|| {
        BackendError::Failed("the ARA document the instance is bound to is not open".to_string())
    })?;
    let Some(extension) = raw_extension(plugin) else {
        return Err(BackendError::Unsupported(
            "the plugin has no ARA extension".to_string(),
        ));
    };
    // SAFETY: the plugin's static extension table, valid as long as the plugin; it holds function
    // pointers only, so a by-value read is aligned and complete.
    let table = unsafe { extension.as_ptr().read() };
    let Some(bind_fn) = table.bind_to_document_controller else {
        return Err(BackendError::Failed(
            "the plugin's ARA extension has no bind function".to_string(),
        ));
    };
    // SAFETY: the plugin's own function with its own pointer; the controller is the one the
    // document's owner registered and keeps alive longer than this instance.
    let block = unsafe {
        bind_fn(
            std::ptr::from_ref(plugin).cast::<c_void>(),
            ARADocumentControllerRef(controller as *mut c_void),
            binding.known.bits() as i32,
            binding.assigned.bits() as i32,
        )
    };
    if block.is_null() {
        return Err(BackendError::Failed(
            "the plugin refused to bind to the ARA document".to_string(),
        ));
    }
    // SAFETY: a non-null block the plugin returned from the binding.
    let roles = unsafe { roles_of(block) }.map_err(BackendError::Failed)?;
    if !roles.contains(binding.assigned) {
        return Err(BackendError::Failed(format!(
            "the plugin gave roles {} for the roles {} it was assigned",
            roles.bits(),
            binding.assigned.bits()
        )));
    }
    Ok(Bound {
        roles,
        extension: block,
        playback: Vec::new(),
        editor_sequences: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_ara_api::{
        ARAContentType, ARAFactory, ARAPersistentID, ARAUtf8String, implemented_struct_size,
        kARAPlaybackTransformationNoChanges,
    };

    // SAFETY: stand-ins for the plugin's functions; the scan only tests that they are present.
    unsafe extern "C" fn init(_c: *const atomik_ara_api::ARAInterfaceConfiguration) {}
    // SAFETY: as above.
    unsafe extern "C" fn uninit() {}
    // SAFETY: as above.
    unsafe extern "C" fn create(
        _h: *const atomik_ara_api::ARADocumentControllerHostInstance,
        _p: *const atomik_ara_api::ARADocumentProperties,
    ) -> *const atomik_ara_api::ARADocumentControllerInstance {
        std::ptr::null()
    }

    static TYPES: [ARAContentType; 2] = [0, 3];

    // A raw pointer to a static string is not `Sync`; a test wrapper says it is.
    struct Shared<T>(T);
    // SAFETY: the wrapped pointers are to string literals, never written.
    unsafe impl<T> Sync for Shared<T> {}
    static IDS: Shared<[ARAPersistentID; 2]> = Shared([c"older.1".as_ptr(), c"older.2".as_ptr()]);

    fn good() -> ARAFactory {
        ARAFactory {
            structSize: implemented_struct_size!(ARAFactory, supportsStoringAudioFileChunks),
            lowestSupportedApiGeneration: 4,
            highestSupportedApiGeneration: 6,
            factoryID: c"org.example.ara".as_ptr(),
            initializeARAWithConfiguration: Some(init),
            uninitializeARA: Some(uninit),
            plugInName: c"Example".as_ptr(),
            manufacturerName: c"Maker".as_ptr(),
            informationURL: c"https://example.invalid".as_ptr(),
            version: c"1.2".as_ptr(),
            createDocumentControllerWithDocument: Some(create),
            documentArchiveID: c"example.archive.2".as_ptr(),
            compatibleDocumentArchiveIDsCount: 2,
            compatibleDocumentArchiveIDs: IDS.0.as_ptr(),
            analyzeableContentTypesCount: 2,
            analyzeableContentTypes: TYPES.as_ptr(),
            supportedPlaybackTransformationFlags: kARAPlaybackTransformationNoChanges,
            supportsStoringAudioFileChunks: 0,
        }
    }

    fn read(f: &ARAFactory) -> Result<AraInfo, String> {
        // SAFETY: a factory built here, valid for reads, whose strings are literals.
        unsafe { info_of(f) }
    }

    #[test]
    fn a_complete_factory_is_read_member_by_member() {
        let info = read(&good()).expect("a good factory");
        assert_eq!(info.factory_id, "org.example.ara");
        assert_eq!(info.name, "Example");
        assert_eq!(info.vendor, "Maker");
        assert_eq!(info.version, "1.2");
        assert_eq!(info.url, "https://example.invalid");
        assert_eq!(info.generation, (4, 6));
        assert_eq!(info.archive_id, "example.archive.2");
        assert_eq!(info.compatible_archive_ids, ["older.1", "older.2"]);
        assert_eq!(info.content_types, [0, 3]);
        assert_eq!(info.transformations, 0);
    }

    #[test]
    fn a_misbehaving_factory_is_refused_with_its_reason() {
        let mut f = good();
        f.structSize = kARAFactoryMinSize - 1;
        assert!(read(&f).unwrap_err().contains("shorter"));

        let mut f = good();
        f.highestSupportedApiGeneration = 2;
        f.lowestSupportedApiGeneration = 1;
        assert!(read(&f).unwrap_err().contains("generation 1 to 2"));

        let mut f = good();
        f.lowestSupportedApiGeneration = 5;
        f.highestSupportedApiGeneration = 4;
        assert!(read(&f).unwrap_err().contains("wrong way round"));

        let mut f = good();
        f.uninitializeARA = None;
        assert!(read(&f).unwrap_err().contains("uninitializeARA"));

        let mut f = good();
        f.createDocumentControllerWithDocument = None;
        assert!(read(&f).unwrap_err().contains("createDocumentController"));

        let mut f = good();
        f.factoryID = std::ptr::null() as ARAUtf8String;
        assert!(read(&f).unwrap_err().contains("factory id is empty"));

        let mut f = good();
        f.documentArchiveID = c"arch\u{e9}".as_ptr();
        assert!(read(&f).unwrap_err().contains("not 7-bit ASCII"));

        let mut f = good();
        f.plugInName = c"".as_ptr();
        assert!(read(&f).unwrap_err().contains("no name"));

        let mut f = good();
        f.compatibleDocumentArchiveIDsCount = 3;
        f.compatibleDocumentArchiveIDs = std::ptr::null();
        assert!(read(&f).unwrap_err().contains("lists none"));

        let mut f = good();
        f.compatibleDocumentArchiveIDsCount = 1_000_000;
        assert!(read(&f).unwrap_err().contains("older archive ids"));

        let mut f = good();
        f.analyzeableContentTypesCount = 1_000_000;
        assert!(read(&f).unwrap_err().contains("content types"));

        // SAFETY: a null factory is refused before it is read.
        let none = unsafe { info_of(std::ptr::null()) };
        assert!(none.is_err());
    }

    #[test]
    fn a_text_that_never_ends_is_refused_before_it_is_read_past_its_bound() {
        let long = vec![b'a'; MAX_TEXT + 8];
        // SAFETY: the buffer is longer than the bound, so the read stops at the bound.
        let r = unsafe { text(long.as_ptr().cast::<c_char>(), "the name") };
        assert!(r.unwrap_err().contains("not terminated"));
        // SAFETY: a null pointer is an empty text.
        assert_eq!(unsafe { text(std::ptr::null(), "x") }, Ok(String::new()));
    }
}
