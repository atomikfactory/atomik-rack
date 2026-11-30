//! The JSON shape of scan results and cache entries. Private: the public types are the plain
//! data of the SDK and the host; this module is the only place that knows the text format.

use crate::ara::AraInfo;
use crate::backend::ScannedPlugin;
use atomik_device_sdk::{
    Channels, PluginCategory, PluginFormat, PluginKindHint, PluginLayout, PluginParamInfo,
    PluginRef,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct ParamDto {
    id: u32,
    name: String,
    #[serde(default)]
    module: String,
    min: f64,
    max: f64,
    default: f64,
    #[serde(default)]
    stepped: bool,
    #[serde(default)]
    steps: u32,
}

/// The ARA side of a plugin as the scan cache keeps it.
#[derive(Serialize, Deserialize)]
pub(crate) struct AraDto {
    factory_id: String,
    name: String,
    vendor: String,
    version: String,
    url: String,
    generation: [u32; 2],
    archive_id: String,
    #[serde(default)]
    compatible_archive_ids: Vec<String>,
    #[serde(default)]
    transformations: u32,
    #[serde(default)]
    content_types: Vec<u32>,
}

impl AraDto {
    fn from_info(a: &AraInfo) -> Self {
        Self {
            factory_id: a.factory_id.clone(),
            name: a.name.clone(),
            vendor: a.vendor.clone(),
            version: a.version.clone(),
            url: a.url.clone(),
            generation: [a.generation.0, a.generation.1],
            archive_id: a.archive_id.clone(),
            compatible_archive_ids: a.compatible_archive_ids.clone(),
            transformations: a.transformations,
            content_types: a.content_types.clone(),
        }
    }

    fn into_info(self) -> AraInfo {
        AraInfo {
            factory_id: self.factory_id,
            name: self.name,
            vendor: self.vendor,
            version: self.version,
            url: self.url,
            generation: (self.generation[0], self.generation[1]),
            archive_id: self.archive_id,
            compatible_archive_ids: self.compatible_archive_ids,
            transformations: self.transformations,
            content_types: self.content_types,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PluginDto {
    id: String,
    name: String,
    vendor: String,
    version: String,
    kind: String,
    main_in: Option<String>,
    main_out: Option<String>,
    sidechain: bool,
    notes_in: bool,
    notes_out: bool,
    #[serde(default)]
    aux_out: u8,
    params: Vec<ParamDto>,
    #[serde(default)]
    unsupported: Option<String>,
    #[serde(default)]
    params_truncated: bool,
    /// The declared category (`effect:reverb`); absent in entries scanned before it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    /// The plugin's ARA side; absent for a plugin without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ara: Option<AraDto>,
    /// Why a plugin that declares an ARA side is listed without one (a line for the scan log).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ara_note: Option<String>,
}

fn finite(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

fn channels(c: Option<Channels>) -> Option<String> {
    c.map(|c| match c {
        Channels::Mono => "mono".to_string(),
        Channels::Stereo => "stereo".to_string(),
    })
}

fn parse_channels(s: Option<&str>) -> Result<Option<Channels>, String> {
    match s {
        None => Ok(None),
        Some("mono") => Ok(Some(Channels::Mono)),
        Some("stereo") => Ok(Some(Channels::Stereo)),
        Some(other) => Err(format!("unknown channel layout `{other}`")),
    }
}

pub(crate) fn format_name(f: PluginFormat) -> String {
    f.name().to_string()
}

pub(crate) fn parse_format(s: &str) -> Result<PluginFormat, String> {
    match s {
        "clap" => Ok(PluginFormat::Clap),
        "vst3" => Ok(PluginFormat::Vst3),
        other => Err(format!("unknown plugin format `{other}`")),
    }
}

impl PluginDto {
    pub(crate) fn from_scanned(p: &ScannedPlugin) -> Self {
        let l = &p.layout;
        Self {
            id: p.plugin.id.clone(),
            name: l.name.clone(),
            vendor: l.vendor.clone(),
            version: l.version.clone(),
            kind: match l.kind_hint {
                PluginKindHint::Instrument => "instrument",
                PluginKindHint::Effect => "effect",
                PluginKindHint::NoteEffect => "note_effect",
            }
            .to_string(),
            main_in: channels(l.main_in),
            main_out: channels(l.main_out),
            sidechain: l.sidechain,
            notes_in: l.notes_in,
            notes_out: l.notes_out,
            aux_out: l.aux_out,
            params: l
                .params
                .iter()
                .map(|r| {
                    let min = finite(r.min, 0.0);
                    ParamDto {
                        id: r.id,
                        name: r.name.clone(),
                        module: r.module.clone(),
                        min,
                        max: finite(r.max, min + 1.0),
                        default: finite(r.default, min),
                        stepped: r.stepped,
                        steps: r.steps,
                    }
                })
                .collect(),
            unsupported: p.unsupported.clone(),
            params_truncated: p.params_truncated,
            category: Some(p.category.to_text()),
            ara: p.ara.as_ref().map(AraDto::from_info),
            ara_note: p.ara_note.clone(),
        }
    }

    pub(crate) fn into_scanned(self, format: PluginFormat) -> Result<ScannedPlugin, String> {
        let kind_hint = match self.kind.as_str() {
            "instrument" => PluginKindHint::Instrument,
            "effect" => PluginKindHint::Effect,
            "note_effect" => PluginKindHint::NoteEffect,
            other => return Err(format!("unknown plugin kind `{other}`")),
        };
        if self.id.is_empty() {
            return Err("a plugin has an empty id".to_string());
        }
        Ok(ScannedPlugin {
            plugin: PluginRef {
                format,
                id: self.id,
            },
            layout: PluginLayout {
                name: self.name,
                vendor: self.vendor,
                version: self.version,
                kind_hint,
                main_in: parse_channels(self.main_in.as_deref())?,
                main_out: parse_channels(self.main_out.as_deref())?,
                sidechain: self.sidechain,
                notes_in: self.notes_in,
                notes_out: self.notes_out,
                aux_out: self.aux_out,
                params: self
                    .params
                    .into_iter()
                    .map(|p| PluginParamInfo {
                        id: p.id,
                        name: p.name,
                        module: p.module,
                        min: p.min,
                        max: p.max,
                        default: p.default,
                        stepped: p.stepped,
                        steps: p.steps,
                    })
                    .collect(),
            },
            category: self
                .category
                .as_deref()
                .map_or(PluginCategory::UNKNOWN, PluginCategory::from_text),
            unsupported: self.unsupported,
            params_truncated: self.params_truncated,
            ara: self.ara.map(AraDto::into_info),
            ara_note: self.ara_note,
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ResultDto {
    pub(crate) path: String,
    pub(crate) format: String,
    pub(crate) plugins: Vec<PluginDto>,
    #[serde(default)]
    pub(crate) error: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct FileDto {
    pub(crate) path: String,
    pub(crate) format: String,
    pub(crate) size: u64,
    pub(crate) mtime_ns: i64,
    pub(crate) scanner_version: u32,
    /// When the file was scanned, seconds since the Unix epoch (0: not recorded).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) scanned: u64,
    pub(crate) plugins: Vec<PluginDto>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize)]
pub(crate) struct BlacklistDto {
    pub(crate) path: String,
    pub(crate) format: String,
    pub(crate) size: u64,
    pub(crate) mtime_ns: i64,
    pub(crate) reason: String,
    pub(crate) date: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct CacheDto {
    pub(crate) version: u32,
    pub(crate) files: Vec<FileDto>,
    pub(crate) blacklist: Vec<BlacklistDto>,
}
