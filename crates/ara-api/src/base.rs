//! Basic types, opaque references, the enums and the struct-size helpers.

use core::ffi::{c_char, c_void};

/// One byte.
pub type ARAByte = u8;
/// A signed 32-bit integer.
pub type ARAInt32 = i32;
/// A signed 64-bit integer.
pub type ARAInt64 = i64;
/// A size in bytes (the platform's `size_t`).
pub type ARASize = usize;
/// A boolean as a 32-bit integer: [`kARATrue`] or [`kARAFalse`].
pub type ARABool = ARAInt32;
/// A UTF-8 string, null-terminated, valid for the duration of the call that hands it over.
pub type ARAUtf8String = *const c_char;
/// A persistent identifier: 7-bit ASCII, null-terminated, compared with `strcmp`.
pub type ARAPersistentID = *const c_char;
/// A point in time in seconds.
pub type ARATimePosition = f64;
/// A length of time in seconds.
pub type ARATimeDuration = f64;
/// A position in audio samples.
pub type ARASamplePosition = i64;
/// A number of audio samples.
pub type ARASampleCount = i64;
/// A position in quarter notes.
pub type ARAQuarterPosition = f64;
/// A length in quarter notes.
pub type ARAQuarterDuration = f64;
/// A sample rate in hertz.
pub type ARASampleRate = f64;
/// A number of audio channels.
pub type ARAChannelCount = i32;

/// The boolean true.
pub const kARATrue: ARABool = 1;
/// The boolean false.
pub const kARAFalse: ARABool = 0;

/// A pointer to a function in a table of the interface. The table member is null when the
/// function is not provided.
///
/// `ARA_CALL` of the header is the C calling convention of the platform.
#[macro_export]
macro_rules! ara_fn {
    (($($arg:ty),* $(,)?)) => {
        // SAFETY: the pointer type only; calling one is the caller's `unsafe` block.
        Option<unsafe extern "C" fn($($arg),*)>
    };
    (($($arg:ty),* $(,)?) -> $ret:ty) => {
        // SAFETY: the pointer type only; calling one is the caller's `unsafe` block.
        Option<unsafe extern "C" fn($($arg),*) -> $ret>
    };
}

/// Declares an interface struct: `repr(C)` with the 1-byte packing the header uses on x86 and
/// x86-64 and the natural packing it uses on ARM. Every member is public and `Copy`; a member
/// of a packed struct is only read by value.
macro_rules! ara_struct {
    ($(#[$meta:meta])* $name:ident { $( $(#[$fmeta:meta])* $field:ident : $ty:ty, )* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy)]
        #[cfg_attr(any(target_arch = "x86", target_arch = "x86_64"), repr(C, packed))]
        #[cfg_attr(not(any(target_arch = "x86", target_arch = "x86_64")), repr(C))]
        #[allow(non_snake_case)]
        pub struct $name {
            $( $(#[$fmeta])* pub $field: $ty, )*
        }
    };
}
pub(crate) use ara_struct;

/// Declares opaque reference types: a pointer newtype per kind of object, one for the side that
/// owns the object and one for the other side, so the two cannot be mixed up.
macro_rules! ara_refs {
    ($( $(#[$meta:meta])* $name:ident; )*) => {
        $(
            $(#[$meta])*
            #[repr(transparent)]
            #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
            pub struct $name(pub *mut c_void);

            impl $name {
                /// The null reference.
                pub const NULL: Self = Self(core::ptr::null_mut());

                /// True for the null reference.
                pub fn is_null(self) -> bool {
                    self.0.is_null()
                }
            }
        )*
    };
}

ara_refs! {
    /// A plug-in's document controller.
    ARADocumentControllerRef;
    /// A plug-in's musical context.
    ARAMusicalContextRef;
    /// The host's musical context.
    ARAMusicalContextHostRef;
    /// A plug-in's region sequence.
    ARARegionSequenceRef;
    /// The host's region sequence.
    ARARegionSequenceHostRef;
    /// A plug-in's audio source.
    ARAAudioSourceRef;
    /// The host's audio source.
    ARAAudioSourceHostRef;
    /// A plug-in's audio modification.
    ARAAudioModificationRef;
    /// The host's audio modification.
    ARAAudioModificationHostRef;
    /// A plug-in's playback region.
    ARAPlaybackRegionRef;
    /// The host's playback region.
    ARAPlaybackRegionHostRef;
    /// A plug-in's content reader.
    ARAContentReaderRef;
    /// The host's content reader.
    ARAContentReaderHostRef;
    /// The host's audio access controller.
    ARAAudioAccessControllerHostRef;
    /// The host's audio reader.
    ARAAudioReaderHostRef;
    /// The host's archiving controller.
    ARAArchivingControllerHostRef;
    /// The host's archive reader.
    ARAArchiveReaderHostRef;
    /// The host's archive writer.
    ARAArchiveWriterHostRef;
    /// The host's content access controller.
    ARAContentAccessControllerHostRef;
    /// The host's model update controller.
    ARAModelUpdateControllerHostRef;
    /// The host's playback controller.
    ARAPlaybackControllerHostRef;
    /// A plug-in's playback renderer.
    ARAPlaybackRendererRef;
    /// A plug-in's editor renderer.
    ARAEditorRendererRef;
    /// A plug-in's editor view.
    ARAEditorViewRef;
    /// A plug-in's extension (the first API generation's per-instance object, no longer used).
    ARAPlugInExtensionRef;
}

/// How the channels of an audio source are arranged, and so what the arrangement pointer of the
/// source's properties points at.
pub type ARAChannelArrangementDataType = ARAInt32;
/// Not given.
pub const kARAChannelArrangementUndefined: ARAChannelArrangementDataType = 0;
/// A VST3 speaker arrangement value.
pub const kARAChannelArrangementVST3SpeakerArrangement: ARAChannelArrangementDataType = 1;
/// A CoreAudio channel layout.
pub const kARAChannelArrangementCoreAudioChannelLayout: ARAChannelArrangementDataType = 2;
/// An AAX stem format.
pub const kARAChannelArrangementAAXStemFormat: ARAChannelArrangementDataType = 3;
/// A CLAP channel map.
pub const kARAChannelArrangementCLAPChannelMap: ARAChannelArrangementDataType = 4;
/// CLAP ambisonic information.
pub const kARAChannelArrangementCLAPAmbisonicInfo: ARAChannelArrangementDataType = 5;

/// The version of the interface two sides agree to speak.
pub type ARAAPIGeneration = ARAInt32;
/// First draft of version 1 (absent from the ARM header).
pub const kARAAPIGeneration_1_0_Draft: ARAAPIGeneration = 1;
/// Final version 1 (absent from the ARM header).
pub const kARAAPIGeneration_1_0_Final: ARAAPIGeneration = 2;
/// Draft of version 2 (absent from the ARM header).
pub const kARAAPIGeneration_2_0_Draft: ARAAPIGeneration = 3;
/// Final version 2.0: the lowest generation on ARM.
pub const kARAAPIGeneration_2_0_Final: ARAAPIGeneration = 4;
/// Draft of the 2.x extensions.
pub const kARAAPIGeneration_2_X_Draft: ARAAPIGeneration = 5;
/// Final version 2.3.
pub const kARAAPIGeneration_2_3_Final: ARAAPIGeneration = 6;

/// What kind of misuse an assert reports.
pub type ARAAssertCategory = ARAInt32;
/// Something else.
pub const kARAAssertUnspecified: ARAAssertCategory = 0;
/// An argument is not valid.
pub const kARAAssertInvalidArgument: ARAAssertCategory = -1;
/// The call is not valid in the current state.
pub const kARAAssertInvalidState: ARAAssertCategory = -2;
/// The call came from a thread it must not come from.
pub const kARAAssertInvalidThread: ARAAssertCategory = -3;

/// The function both sides may call to report a misuse of the interface:
/// `(category, the offending argument or null, a diagnosis)`.
// SAFETY: the pointer type only; calling one is the caller's `unsafe` block.
pub type ARAAssertFunction = unsafe extern "C" fn(ARAAssertCategory, *const c_void, *const c_char);

ara_struct! {
    /// A colour: red, green and blue from 0 to 1 (API generation 2.0 draft).
    ARAColor {
        /// Red.
        r: f32,
        /// Green.
        g: f32,
        /// Blue.
        b: f32,
    }
}

/// Offset of a member plus the size of the member: the value an implementer puts in
/// `structSize` for a table that ends at that member. Never `size_of` of the struct, which
/// counts members a version did not know.
///
/// `implemented_struct_size!(ARAFactory, supportedPlaybackTransformationFlags)`.
#[macro_export]
macro_rules! implemented_struct_size {
    ($t:ty, $last:ident) => {
        ::core::mem::offset_of!($t, $last) + $crate::size_of_member(|s: &$t| s.$last)
    };
}

/// The size of the member a closure reads by value. Only used by [`implemented_struct_size!`]
/// (a const function cannot name a member's type, and a reference into a packed struct is not
/// allowed, so the member is read by value and its type measured).
pub const fn size_of_member<T, F>(_read: fn(&T) -> F) -> usize {
    core::mem::size_of::<F>()
}

/// True when a struct received from the other side is large enough to hold the member at
/// `member_offset`: `structSize > offset`. The sender may have a newer, larger struct; it may
/// never have a smaller one than its generation's `MinSize`.
///
/// `implements_field!(size, ARAFactory, supportsStoringAudioFileChunks)` is the same test with
/// the offset taken from the type.
pub const fn implements_field(struct_size: ARASize, member_offset: usize) -> bool {
    struct_size > member_offset
}

/// [`implements_field()`] with the offset of the named member of `$t`.
#[macro_export]
macro_rules! implements_field {
    ($size:expr, $t:ty, $member:ident) => {
        $crate::implements_field($size, ::core::mem::offset_of!($t, $member))
    };
}

/// Reads a member of a struct behind a raw pointer by value, whatever the packing: the one way
/// to read a struct a plug-in or host handed over, which may be unaligned on x86. It needs an
/// `unsafe` block at the call site: the pointer must be valid for reading the member.
///
/// `read_member!(ptr, ARAFactory, plugInName)`.
#[macro_export]
macro_rules! read_member {
    ($ptr:expr, $t:ty, $member:ident) => {
        ::core::ptr::read_unaligned(::core::ptr::addr_of!((*($ptr as *const $t)).$member))
    };
}
