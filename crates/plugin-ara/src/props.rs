//! The property structs the host hands the plug-in with its calls, built from the graph's specs.
//!
//! A properties struct is valid only for the call that receives it, and its strings and colour
//! are pointers: each builder here owns the `CString`s and the colour the struct points at, so
//! the pointer from `as_ptr` is good for as long as the builder lives. Times are frames at the
//! document's rate divided into seconds.

use crate::graph::{Color, ModificationSpec, RegionSpec, SequenceSpec, SourceSpec};
use atomik_ara_api::{
    ARAAudioModificationProperties, ARAAudioSourceProperties, ARAColor, ARADocumentProperties,
    ARAMusicalContextHostRef, ARAMusicalContextProperties, ARAMusicalContextRef,
    ARAPlaybackRegionProperties, ARARegionSequenceProperties, ARARegionSequenceRef,
    implemented_struct_size, kARAChannelArrangementUndefined, kARAFalse,
    kARAPlaybackTransformationNoChanges,
};
use std::ffi::CString;

/// A C string from text: a NUL inside the text cannot be passed, so it is dropped.
pub(crate) fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn color(c: Option<Color>) -> Option<Box<ARAColor>> {
    c.map(|[r, g, b]| {
        Box::new(ARAColor {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
        })
    })
}

fn color_ptr(c: &Option<Box<ARAColor>>) -> *const ARAColor {
    c.as_deref().map_or(std::ptr::null(), std::ptr::from_ref)
}

/// Frames at `rate` as seconds.
pub(crate) fn seconds(frames: u64, rate: u32) -> f64 {
    frames as f64 / f64::from(rate)
}

/// The document's properties.
pub(crate) struct DocumentProps {
    _name: CString,
    props: ARADocumentProperties,
}

impl DocumentProps {
    pub fn new(name: &str) -> Self {
        let name = cstring(name);
        let props = ARADocumentProperties {
            structSize: atomik_ara_api::kARADocumentPropertiesMinSize,
            name: name.as_ptr(),
        };
        Self { _name: name, props }
    }

    pub fn as_ptr(&self) -> *const ARADocumentProperties {
        &raw const self.props
    }
}

/// A musical context's properties.
pub(crate) struct ContextProps {
    _name: CString,
    props: ARAMusicalContextProperties,
}

impl ContextProps {
    pub fn new(name: &str) -> Self {
        let name = cstring(name);
        let props = ARAMusicalContextProperties {
            structSize: implemented_struct_size!(ARAMusicalContextProperties, color),
            name: name.as_ptr(),
            orderIndex: 0,
            color: std::ptr::null(),
        };
        Self { _name: name, props }
    }

    pub fn as_ptr(&self) -> *const ARAMusicalContextProperties {
        &raw const self.props
    }
}

/// A region sequence's properties.
pub(crate) struct SequenceProps {
    _name: CString,
    _color: Option<Box<ARAColor>>,
    props: ARARegionSequenceProperties,
}

impl SequenceProps {
    pub fn new(spec: &SequenceSpec, context: ARAMusicalContextRef) -> Self {
        let name = cstring(&spec.name);
        let col = color(spec.color);
        let props = ARARegionSequenceProperties {
            structSize: implemented_struct_size!(ARARegionSequenceProperties, color),
            name: name.as_ptr(),
            orderIndex: spec.order,
            musicalContextRef: context,
            color: color_ptr(&col),
        };
        Self {
            _name: name,
            _color: col,
            props,
        }
    }

    pub fn as_ptr(&self) -> *const ARARegionSequenceProperties {
        &raw const self.props
    }
}

/// An audio source's properties.
pub(crate) struct SourceProps {
    _name: CString,
    _id: CString,
    props: ARAAudioSourceProperties,
}

impl SourceProps {
    pub fn new(spec: &SourceSpec) -> Self {
        let name = cstring(&spec.name);
        let id = cstring(&spec.persistent);
        let props = ARAAudioSourceProperties {
            structSize: implemented_struct_size!(ARAAudioSourceProperties, channelArrangement),
            name: name.as_ptr(),
            persistentID: id.as_ptr(),
            sampleCount: i64::try_from(spec.frames).unwrap_or(i64::MAX),
            sampleRate: f64::from(spec.rate),
            channelCount: i32::from(spec.channels),
            merits64BitSamples: kARAFalse,
            channelArrangementDataType: kARAChannelArrangementUndefined,
            channelArrangement: std::ptr::null(),
        };
        Self {
            _name: name,
            _id: id,
            props,
        }
    }

    pub fn as_ptr(&self) -> *const ARAAudioSourceProperties {
        &raw const self.props
    }
}

/// An audio modification's properties.
pub(crate) struct ModificationProps {
    _name: CString,
    _id: CString,
    props: ARAAudioModificationProperties,
}

impl ModificationProps {
    pub fn new(spec: &ModificationSpec) -> Self {
        let name = cstring(&spec.name);
        let id = cstring(&spec.persistent);
        let props = ARAAudioModificationProperties {
            structSize: atomik_ara_api::kARAAudioModificationPropertiesMinSize,
            name: name.as_ptr(),
            persistentID: id.as_ptr(),
        };
        Self {
            _name: name,
            _id: id,
            props,
        }
    }

    pub fn as_ptr(&self) -> *const ARAAudioModificationProperties {
        &raw const self.props
    }
}

/// A playback region's properties: the same length in the modification and in the song (no time
/// stretch), the deprecated musical context reference null.
pub(crate) struct RegionProps {
    _name: CString,
    _color: Option<Box<ARAColor>>,
    props: ARAPlaybackRegionProperties,
}

impl RegionProps {
    pub fn new(spec: &RegionSpec, sequence: ARARegionSequenceRef, rate: u32) -> Self {
        let name = cstring(&spec.name);
        let col = color(spec.color);
        let length = seconds(spec.frames, rate);
        let props = ARAPlaybackRegionProperties {
            structSize: implemented_struct_size!(ARAPlaybackRegionProperties, color),
            transformationFlags: kARAPlaybackTransformationNoChanges,
            startInModificationTime: seconds(spec.mod_start, rate),
            durationInModificationTime: length,
            startInPlaybackTime: seconds(spec.play_start, rate),
            durationInPlaybackTime: length,
            musicalContextRef: ARAMusicalContextRef::NULL,
            regionSequenceRef: sequence,
            name: name.as_ptr(),
            color: color_ptr(&col),
        };
        Self {
            _name: name,
            _color: col,
            props,
        }
    }

    pub fn as_ptr(&self) -> *const ARAPlaybackRegionProperties {
        &raw const self.props
    }
}

/// The host reference of the musical context: a token.
pub(crate) fn context_host_ref(token: usize) -> ARAMusicalContextHostRef {
    ARAMusicalContextHostRef(token as *mut std::ffi::c_void)
}
