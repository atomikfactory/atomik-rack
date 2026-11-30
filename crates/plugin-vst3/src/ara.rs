//! ARA (Audio Random Access) in the VST3 backend: finding a plugin's ARA side at scan time and
//! binding an instance to an ARA document.
//!
//! * **Discovery.** A VST3 factory lists an ARA main factory class beside each audio class that
//!   has an ARA side; the two have the same class name, and that name is the plugin's name in the
//!   ARA factory. [`ara_classes`] lists those classes, [`scan_class`] pairs one with an audio
//!   class and reads the plugin's static `ARAFactory` description into an [`AraInfo`]. The scan
//!   reads the description only: it does not initialise ARA and creates no document. An ARA class
//!   that misbehaves (it cannot be created, its factory is shorter than the first version of the
//!   interface, a required member is missing, a string is not terminated, it speaks no generation
//!   this host can) gives no [`AraInfo`] and a reason for the scan log; the plugin is still listed
//!   as a plain plugin.
//! * **Binding.** [`bind`] is called right after the component initialised, before anything else
//!   is asked of the plugin (no activation, no state, no controller, no view): it asks the
//!   component for the ARA entry point, binds it to the document controller registered under the
//!   binding's document id with the roles of the binding, checks that the plugin gave a renderer
//!   or view for each assigned role, and keeps the extension instance the plugin returned in a
//!   [`Bound`]. The instance drops its [`Bound`] before the component is terminated: the extension
//!   instance belongs to the plugin and is never used after that.
//!
//! The interface structs may be unaligned (they are packed on x86), so every member is read by
//! value through [`read_member!`]; no reference to an interface struct is ever formed.

use atomik_ara_api::vst3 as ids;
use atomik_ara_api::{
    ARAContentTimeRange, ARAEditorRendererInterface, ARAEditorViewInterface, ARAFactory,
    ARAPlaybackRegionRef, ARAPlaybackRendererInterface, ARAPlugInExtensionInstance,
    ARARegionSequenceRef, ARAViewSelection, implements_field, kARAAPIGeneration_2_0_Final,
    kARAAPIGeneration_2_3_Final, kARAEditorRendererInterfaceMinSize,
    kARAEditorViewInterfaceMinSize, kARAFactoryMinSize, kARAPlaybackRendererInterfaceMinSize,
    kARAPlugInExtensionInstanceMinSize, kARAViewSelectionMinSize, read_member,
};
use atomik_plugin_host::{
    AraBinding, AraInfo, AraRoles, AraSelection, AraSequenceRef, BackendError, ara_controller,
    assert_main_thread,
};
use std::ffi::{c_char, c_void};
use std::ptr::NonNull;
use vst3::Steinberg::{
    FUnknown, FUnknownVtbl, IPluginFactory, IPluginFactoryTrait, PClassInfo, TUID, kResultOk,
};
use vst3::{ComPtr, uid};

use crate::util::c_array_text;

/// The category of the class that is a plugin's ARA main factory.
const MAIN_FACTORY_CATEGORY: &str = ids::MAIN_FACTORY_CLASS;

/// The longest text the scan reads from the plugin's static description, in bytes.
const MAX_TEXT: usize = 1024;
/// The most older archive ids the scan reads.
const MAX_COMPATIBLE_IDS: usize = 64;
/// The most analysable content types the scan reads.
const MAX_CONTENT_TYPES: usize = 256;

/// The highest ARA API generation this host speaks.
const HIGHEST_GENERATION: i32 = kARAAPIGeneration_2_3_Final;
/// The lowest ARA API generation this host speaks: 2.0 final, the first with the whole of the
/// interface (the archive functions) a host needs.
const LOWEST_GENERATION: i32 = kARAAPIGeneration_2_0_Final;

/// The function type of `getFactory` on the main factory and on the entry point interface.
// SAFETY: a pointer type only; every call is inside an `unsafe` block that says why it is valid.
type GetFactoryFn = unsafe extern "system" fn(*mut c_void) -> *const c_void;
/// The function type of `bindToDocumentControllerWithRoles`.
// SAFETY: as above.
type BindWithRolesFn =
    unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32) -> *const c_void;

/// The vtable of `ARA::IMainFactory`: `FUnknown` and `getFactory`.
#[repr(C)]
struct MainFactoryVtbl {
    base: FUnknownVtbl,
    get_factory: GetFactoryFn,
}

/// The vtable of `ARA::IPlugInEntryPoint2` as far as the host uses it: `FUnknown` and the one
/// method of this interface (`bindToDocumentControllerWithRoles`).
#[repr(C)]
struct EntryPoint2Vtbl {
    base: FUnknownVtbl,
    bind_with_roles: BindWithRolesFn,
}

/// An ARA main factory class of a VST3 factory.
#[derive(Debug, Clone)]
pub(crate) struct AraClass {
    pub cid: TUID,
    pub name: String,
}

/// The ARA main factory classes of a factory, in the factory's order.
pub(crate) fn ara_classes(factory: &ComPtr<IPluginFactory>) -> Vec<AraClass> {
    // SAFETY: a live factory.
    let count = unsafe { factory.countClasses() };
    let mut out = Vec::new();
    for i in 0..count {
        // SAFETY: a zeroed PClassInfo is valid; the call fills it.
        let mut info: PClassInfo = unsafe { std::mem::zeroed() };
        // SAFETY: a live factory and a valid out pointer.
        if unsafe { factory.getClassInfo(i, &mut info) } != kResultOk {
            continue;
        }
        if c_array_text(&info.category) == MAIN_FACTORY_CATEGORY {
            out.push(AraClass {
                cid: info.cid,
                name: c_array_text(&info.name),
            });
        }
    }
    out
}

/// What the scan makes of the ARA side of the audio class named `audio_name`: the plugin's ARA
/// description, or the reason it is left out. `(None, None)` for a plugin without an ARA class.
pub(crate) fn scan_class(
    factory: &ComPtr<IPluginFactory>,
    classes: &[AraClass],
    audio_name: &str,
) -> (Option<AraInfo>, Option<String>) {
    let Some(class) = classes.iter().find(|c| c.name == audio_name) else {
        return (None, None);
    };
    match read_class(factory, class) {
        Ok(info) => (Some(info), None),
        Err(reason) => (None, Some(format!("the ARA class is not used: {reason}"))),
    }
}

/// Creates the main factory object of `class`, takes its `ARAFactory`, reads it and lets go of
/// the object.
fn read_class(factory: &ComPtr<IPluginFactory>, class: &AraClass) -> Result<AraInfo, String> {
    let main = MainObject::create(factory, class)?;
    // SAFETY: the factory is the plugin's static description, valid while its module is loaded
    // (the object that gave it is alive here).
    unsafe { info_of(main.factory) }
}

/// The ARA main factory object of a class and the `ARAFactory` it gave: held for as long as a
/// host uses the factory, and released before the module is unloaded.
pub(crate) struct MainObject {
    obj: NonNull<c_void>,
    factory: *const ARAFactory,
}

impl MainObject {
    /// Creates the object of `class` and asks it for the factory.
    fn create(factory: &ComPtr<IPluginFactory>, class: &AraClass) -> Result<Self, String> {
        let iid = uid(
            ids::IMAIN_FACTORY_IID[0],
            ids::IMAIN_FACTORY_IID[1],
            ids::IMAIN_FACTORY_IID[2],
            ids::IMAIN_FACTORY_IID[3],
        );
        let mut obj: *mut c_void = std::ptr::null_mut();
        // SAFETY: a live factory; the ids are 16 bytes; the out pointer is valid.
        let made = unsafe {
            factory.createInstance(
                class.cid.as_ptr().cast::<c_char>(),
                iid.as_ptr().cast::<c_char>(),
                &mut obj,
            )
        };
        let Some(obj) = answered(made, obj) else {
            return Err("the class cannot be created as the ARA main factory".to_string());
        };
        // SAFETY: `obj` answered `ARA::IMainFactory`, whose table is `FUnknown` and `getFactory`;
        // the table of a live object is valid for reads.
        let ara_factory = unsafe {
            let table = obj.cast::<*const MainFactoryVtbl>().read();
            ((*table).get_factory)(obj.as_ptr())
        }
        .cast::<ARAFactory>();
        Ok(Self {
            obj,
            factory: ara_factory,
        })
    }

    /// The address of the plugin's `ARAFactory`.
    pub(crate) fn factory(&self) -> usize {
        self.factory as usize
    }
}

impl Drop for MainObject {
    fn drop(&mut self) {
        // SAFETY: the one reference `createInstance` gave, released once.
        unsafe { release(self.obj) };
    }
}

/// The object a COM call wrote into its out pointer, when the call succeeded and the pointer is
/// not null: past this check the pointer is typed as non-null.
fn answered(result: vst3::Steinberg::tresult, out: *mut c_void) -> Option<NonNull<c_void>> {
    if result == kResultOk {
        NonNull::new(out)
    } else {
        None
    }
}

/// Lets go of one reference of a live COM object.
///
/// # Safety
/// `obj` is a live COM object and the caller owns the reference it gives up.
unsafe fn release(obj: NonNull<c_void>) {
    // SAFETY: a live COM object starts with its `FUnknown` table (the caller's contract).
    unsafe {
        let table = obj.cast::<*const FUnknownVtbl>().read();
        ((*table).release)(obj.as_ptr().cast::<FUnknown>());
    }
}

/// Finds the ARA main factory of the audio class named `audio_name`, reads its description and
/// returns it with the object that must stay alive while the factory is used.
pub(crate) fn open_factory(
    factory: &ComPtr<IPluginFactory>,
    audio_name: &str,
) -> Result<(MainObject, AraInfo), String> {
    let classes = ara_classes(factory);
    let class = classes
        .iter()
        .find(|c| c.name == audio_name)
        .ok_or_else(|| "the plugin has no ARA class".to_string())?;
    let main = MainObject::create(factory, class)?;
    // SAFETY: the factory is the plugin's static description, valid while its module is loaded
    // and the object is alive.
    let info = unsafe { info_of(main.factory) }?;
    Ok((main, info))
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

/// Binds the initialised `component` to the ARA document of `binding` with its roles. The caller
/// terminates the component when this fails.
///
/// # Errors
/// The binding is invalid (no role, an unknown role), its document is not registered, the
/// plugin has no ARA entry point, it refused the binding, or it gave no renderer or view for an
/// assigned role.
pub(crate) fn bind<I: vst3::Interface>(
    component: &ComPtr<I>,
    binding: &AraBinding,
) -> Result<Bound, BackendError> {
    assert_main_thread("binding a VST3 plugin to an ARA document");
    if let Some(problem) = binding.problem() {
        return Err(BackendError::Failed(problem.to_string()));
    }
    let controller = ara_controller(binding.document).ok_or_else(|| {
        BackendError::Failed("the ARA document the instance is bound to is not open".to_string())
    })?;
    let unknown = component
        .cast::<FUnknown>()
        .ok_or_else(|| BackendError::Failed("the plugin component has no FUnknown".to_string()))?;
    let iid = uid(
        ids::IPLUGIN_ENTRY_POINT2_IID[0],
        ids::IPLUGIN_ENTRY_POINT2_IID[1],
        ids::IPLUGIN_ENTRY_POINT2_IID[2],
        ids::IPLUGIN_ENTRY_POINT2_IID[3],
    );
    let mut entry: *mut c_void = std::ptr::null_mut();
    // SAFETY: a live component; the id is 16 bytes; the out pointer is valid.
    let asked = unsafe {
        let raw = unknown.as_ptr();
        ((*(*raw).vtbl).queryInterface)(raw, &iid, &mut entry)
    };
    let Some(entry) = answered(asked, entry) else {
        return Err(BackendError::Unsupported(
            "the plugin has no ARA entry point".to_string(),
        ));
    };
    // SAFETY: `entry` answered `ARA::IPlugInEntryPoint2`, whose table is `FUnknown` and
    // `bindToDocumentControllerWithRoles`; the controller is the one the document's owner
    // registered and keeps alive longer than this instance.
    let block = unsafe {
        let table = entry.cast::<*const EntryPoint2Vtbl>().read();
        ((*table).bind_with_roles)(
            entry.as_ptr(),
            controller as *mut c_void,
            binding.known.bits() as i32,
            binding.assigned.bits() as i32,
        )
    }
    .cast::<ARAPlugInExtensionInstance>();
    // SAFETY: the reference `queryInterface` gave; the extension instance belongs to the
    // component, not to this interface reference.
    unsafe { release(entry) };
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
