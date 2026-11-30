//! The project's `"ara"` object (format 47): the plugin sessions and the ARA edits of audio
//! clips (see [`crate::ara`]).
//!
//! ```text
//! "ara": { "next_edit": 4,
//!          "sessions": [ { "plugin": { "format": "vst3", "id": "<32 hex>" },
//!                          "name": "…", "vendor": "…", "version": "…", "url": "…",
//!                          "archive_id": "…",
//!                          "archive": { "hash": "<64 hex>", "bytes": 1234567 }?,
//!                          "view_state": "<base64>"? }… ],
//!          "edits": [ { "id": 3, "plugin": 0, "asset": "<64 hex>", "source": 1,
//!                       "name": "Lead take 2"?, "gen": 12,
//!                       "render": { "asset": "<64 hex>", "start": 96000, "frames": 480000,
//!                                   "gen": 12 }? }… ] }
//! ```
//!
//! The object sits between `"assets"` and `"song"` and is written only when the project has a
//! session or an edit; a clip's `"audio"` object names its edit with `"ara": 3`. Sessions are
//! sorted by plugin (format, then id) and unique; edits are sorted by id; an edit's `"plugin"` is
//! the index of its session. `"archive"` names a file of the bundle's `Ara/` folder (no more than
//! 256 MiB); `"view_state"` is a plugin state in canonical base64. Every id of an edit is below
//! `"next_edit"`. A render must fit: its asset is in the pool at the source's rate, holds at least
//! `frames` frames, and `start + frames` lies inside the source asset. Violations are load errors
//! naming their JSON path.
//!
//! The fields are not ignorable: a version that does not know them would drop the edits. A project
//! that uses them is written without `"compat"` (only this version reads it); a project that does
//! not differs from its version 46 file in the version line alone.

use super::*;
use crate::ara::{
    AraBlob, AraDoc, AraEdit, AraEditId, AraRender, AraSessionDoc, AraSessionInfo,
    MAX_ARA_ARCHIVE_BYTES, MAX_ARA_EDITS, MAX_ARA_SESSIONS, MAX_ARA_TEXT,
};
use crate::plugin::MAX_PLUGIN_STATE_BYTES;
use crate::plugin_io::{base64_decode, base64_encode};
use atomik_device_sdk::{PluginFormat, PluginRef, PluginStateBlob};

/// The largest id, counter and frame number: what a JSON number holds exactly.
const MAX_ID: u64 = (1 << 53) - 1;

// -------------------------------------------------------------------------------- writing

/// Writes the root `"ara"` field (with its trailing `,\n`) when the document has any ARA data.
pub(crate) fn write_ara(w: &mut String, ara: &AraDoc) {
    if !ara.has_data() {
        return;
    }
    let _ = write!(
        w,
        "  \"ara\": {{\"next_edit\": {}, \"sessions\": [",
        ara.next_edit
    );
    for (i, s) in ara.sessions.iter().enumerate() {
        let sep = if i == 0 { "" } else { "," };
        let _ = write!(
            w,
            "{sep}\n    {{\"plugin\": {{\"format\": {}, \"id\": {}}}, \"name\": {}, \"vendor\": {}, \"version\": {}, \"url\": {}, \"archive_id\": {}",
            json_str(s.plugin.format.name()),
            json_str(&s.plugin.id),
            json_str(&s.info.name),
            json_str(&s.info.vendor),
            json_str(&s.info.version),
            json_str(&s.info.url),
            json_str(&s.info.archive_id),
        );
        if let Some(a) = &s.archive {
            let _ = write!(
                w,
                ", \"archive\": {{\"hash\": {}, \"bytes\": {}}}",
                json_str(&a.hash),
                a.bytes
            );
        }
        if let Some(v) = &s.view_state {
            let _ = write!(w, ", \"view_state\": {}", json_str(&base64_encode(&v.0)));
        }
        w.push('}');
    }
    let _ = write!(
        w,
        "{}], \"edits\": [",
        if ara.sessions.is_empty() { "" } else { "\n  " }
    );
    for (i, (id, e)) in ara.edits.iter().enumerate() {
        let sep = if i == 0 { "" } else { "," };
        let session = ara
            .sessions
            .iter()
            .position(|s| s.plugin == e.plugin)
            .unwrap_or(0);
        let _ = write!(
            w,
            "{sep}\n    {{\"id\": {}, \"plugin\": {session}, \"asset\": {}, \"source\": {}",
            id.0,
            json_str(&e.asset),
            e.source
        );
        if let Some(name) = &e.name {
            let _ = write!(w, ", \"name\": {}", json_str(name));
        }
        let _ = write!(w, ", \"gen\": {}", e.generation);
        if let Some(r) = &e.render {
            let _ = write!(
                w,
                ", \"render\": {{\"asset\": {}, \"start\": {}, \"frames\": {}, \"gen\": {}}}",
                json_str(&r.asset),
                r.start,
                r.frames,
                r.generation
            );
        }
        w.push('}');
    }
    let _ = writeln!(w, "{}]}},", if ara.edits.is_empty() { "" } else { "\n  " });
}

// -------------------------------------------------------------------------------- reading

fn text(
    o: &serde_json::Map<String, Value>,
    path: &JsonPath,
    name: &str,
    required: bool,
) -> Result<String, ModelError> {
    let Some(v) = o.get(name) else {
        debug_assert!(!required);
        return Ok(String::new());
    };
    let p = path.field(name);
    let s = string(v, &p)?;
    if s.len() > MAX_ARA_TEXT {
        return Err(p.error(format!(
            "{} bytes is above the {MAX_ARA_TEXT} allowed",
            s.len()
        )));
    }
    if s.chars().any(char::is_control) {
        return Err(p.error("a control character is not allowed"));
    }
    Ok(s.to_owned())
}

fn pool_asset<'a>(
    doc: &'a RackDoc,
    v: &Value,
    path: &JsonPath,
) -> Result<(&'a str, &'a AssetMeta), ModelError> {
    let asset = string(v, path)?;
    let (key, meta) = doc
        .assets
        .get_key_value(asset)
        .ok_or_else(|| path.error(format!("asset {asset:?} is not in the assets pool")))?;
    Ok((key.as_str(), meta))
}

fn load_blob(v: &Value, path: &JsonPath) -> Result<AraBlob, ModelError> {
    let o = schema::object(v, path, Obj::AraBlob, u64::from(PROJECT_VERSION))?;
    let hash_path = path.field("hash");
    let hash = string(&o["hash"], &hash_path)?;
    if !crate::is_valid_asset_hash(hash) {
        return Err(hash_path.error(format!(
            "{hash:?} is not a valid archive id (64 lowercase hex digits)"
        )));
    }
    let bytes_path = path.field("bytes");
    let bytes = uint(&o["bytes"], &bytes_path, MAX_ARA_ARCHIVE_BYTES)?;
    if bytes == 0 {
        return Err(bytes_path.error("an archive holds at least one byte"));
    }
    Ok(AraBlob {
        hash: hash.to_owned(),
        bytes,
    })
}

fn load_session(v: &Value, path: &JsonPath) -> Result<AraSessionDoc, ModelError> {
    let o = schema::object(v, path, Obj::AraSession, u64::from(PROJECT_VERSION))?;
    let pp = path.field("plugin");
    let p = schema::object(
        &o["plugin"],
        &pp,
        Obj::AraPlugin,
        u64::from(PROJECT_VERSION),
    )?;
    let format_path = pp.field("format");
    let format = match string(&p["format"], &format_path)? {
        "clap" => PluginFormat::Clap,
        "vst3" => PluginFormat::Vst3,
        other => {
            return Err(
                format_path.error(format!("expected \"clap\" or \"vst3\", found {other:?}"))
            );
        }
    };
    let id_path = pp.field("id");
    let id = string(&p["id"], &id_path)?;
    if id.is_empty() || id.len() > MAX_ARA_TEXT || id.chars().any(char::is_control) {
        return Err(id_path.error("expected the plugin's id"));
    }
    let archive = match o.get("archive") {
        Some(a) => Some(load_blob(a, &path.field("archive"))?),
        None => None,
    };
    let view_state = match o.get("view_state") {
        Some(s) => {
            let sp = path.field("view_state");
            let text = string(s, &sp)?;
            let bytes = base64_decode(text).ok_or_else(|| {
                sp.error("expected standard base64 with padding and no line breaks")
            })?;
            if bytes.len() as u64 > MAX_PLUGIN_STATE_BYTES {
                return Err(sp.error(format!(
                    "{} bytes is above the {MAX_PLUGIN_STATE_BYTES} allowed",
                    bytes.len()
                )));
            }
            Some(Arc::new(PluginStateBlob(bytes)))
        }
        None => None,
    };
    Ok(AraSessionDoc {
        plugin: PluginRef {
            format,
            id: id.to_owned(),
        },
        info: AraSessionInfo {
            name: text(o, path, "name", true)?,
            vendor: text(o, path, "vendor", true)?,
            version: text(o, path, "version", true)?,
            url: text(o, path, "url", true)?,
            archive_id: text(o, path, "archive_id", true)?,
        },
        archive,
        view_state,
    })
}

fn load_render(
    v: &Value,
    path: &JsonPath,
    doc: &RackDoc,
    (source, source_meta): (&str, &AssetMeta),
) -> Result<AraRender, ModelError> {
    let o = schema::object(v, path, Obj::AraRender, u64::from(PROJECT_VERSION))?;
    let asset_path = path.field("asset");
    let (asset, meta) = pool_asset(doc, &o["asset"], &asset_path)?;
    let start = uint(&o["start"], &path.field("start"), MAX_ID)?;
    let frames_path = path.field("frames");
    let frames = uint(&o["frames"], &frames_path, MAX_ID)?;
    let generation = uint(&o["gen"], &path.field("gen"), MAX_ID)?;
    if meta.sample_rate != source_meta.sample_rate {
        return Err(asset_path.error(format!(
            "the render is at {} Hz and its source {source:?} at {} Hz",
            meta.sample_rate, source_meta.sample_rate
        )));
    }
    if frames > meta.frames {
        return Err(frames_path.error(format!(
            "the render of {frames} frames is longer than its asset's {} frames",
            meta.frames
        )));
    }
    if start.saturating_add(frames) > source_meta.frames {
        return Err(frames_path.error(format!(
            "the render of {frames} frames from {start} ends beyond its source's {} frames",
            source_meta.frames
        )));
    }
    Ok(AraRender {
        asset: asset.to_owned(),
        start,
        frames,
        generation,
    })
}

/// Reads the root `"ara"` object. The assets of `doc` must be loaded.
pub(crate) fn load_ara(v: &Value, path: &JsonPath, doc: &RackDoc) -> Result<AraDoc, ModelError> {
    let o = schema::object(v, path, Obj::Ara, u64::from(PROJECT_VERSION))?;
    let next_edit = uint(&o["next_edit"], &path.field("next_edit"), MAX_ID)?;
    let sp = path.field("sessions");
    let items = array(&o["sessions"], &sp)?;
    if items.len() > MAX_ARA_SESSIONS {
        return Err(sp.error(format!(
            "{} sessions is above the {MAX_ARA_SESSIONS} allowed",
            items.len()
        )));
    }
    let mut sessions: Vec<AraSessionDoc> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let ip = sp.index(i);
        let s = load_session(item, &ip)?;
        if sessions.last().is_some_and(|prev| prev.plugin >= s.plugin) {
            return Err(ip
                .field("plugin")
                .error("sessions must be sorted by plugin, one session each"));
        }
        sessions.push(s);
    }
    let ep = path.field("edits");
    let items = array(&o["edits"], &ep)?;
    if items.len() > MAX_ARA_EDITS {
        return Err(ep.error(format!(
            "{} edits is above the {MAX_ARA_EDITS} allowed",
            items.len()
        )));
    }
    let mut edits: BTreeMap<AraEditId, AraEdit> = BTreeMap::new();
    // The asset each source number of a plugin stands for.
    let mut sources: BTreeMap<(usize, u64), &str> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        let ip = ep.index(i);
        let e = schema::object(item, &ip, Obj::AraEdit, u64::from(PROJECT_VERSION))?;
        let id_path = ip.field("id");
        let id = uint(&e["id"], &id_path, MAX_ID)?;
        if id >= next_edit {
            return Err(id_path.error(format!("edit id {id} is not below next_edit ({next_edit})")));
        }
        if edits.last_key_value().is_some_and(|(last, _)| last.0 >= id) {
            return Err(id_path.error("edits must be sorted by id, one edit each"));
        }
        let plugin_path = ip.field("plugin");
        let index = uint(&e["plugin"], &plugin_path, MAX_ID)? as usize;
        let session = sessions.get(index).ok_or_else(|| {
            plugin_path.error(format!(
                "names session {index} but the project has {}",
                sessions.len()
            ))
        })?;
        let asset_path = ip.field("asset");
        let (asset, meta) = pool_asset(doc, &e["asset"], &asset_path)?;
        let source_path = ip.field("source");
        let source = uint(&e["source"], &source_path, MAX_ID)?;
        if let Some(prior) = sources.insert((index, source), asset)
            && prior != asset
        {
            return Err(source_path.error(format!(
                "source {source} already stands for another asset of this plugin"
            )));
        }
        let name = match e.get("name") {
            Some(n) => {
                let np = ip.field("name");
                let s = string(n, &np)?;
                if s.len() > MAX_ARA_TEXT || s.chars().any(char::is_control) {
                    return Err(np.error("a name of at most 256 bytes without control characters"));
                }
                Some(s.to_owned())
            }
            None => None,
        };
        let generation = uint(&e["gen"], &ip.field("gen"), MAX_ID)?;
        let render = match e.get("render") {
            Some(r) => Some(load_render(r, &ip.field("render"), doc, (asset, meta))?),
            None => None,
        };
        edits.insert(
            AraEditId(id),
            AraEdit {
                plugin: session.plugin.clone(),
                asset: asset.to_owned(),
                source,
                name,
                generation,
                render,
            },
        );
    }
    Ok(AraDoc {
        sessions,
        edits,
        next_edit,
    })
}

/// Checks a clip's `"ara"` against the document's edits: the edit exists, was made from the
/// clip's asset, and the clip has no pitch edits.
pub(super) fn check_clip_edit(
    v: &Value,
    path: &JsonPath,
    doc: &RackDoc,
    asset: &str,
    has_pitch_edits: bool,
) -> Result<AraEditId, ModelError> {
    let id = uint(v, path, MAX_ID)?;
    let edit = doc.ara.edits.get(&AraEditId(id)).ok_or_else(|| {
        path.error(format!(
            "names ARA edit {id}, which the project does not have"
        ))
    })?;
    if edit.asset != asset {
        return Err(path.error(format!(
            "ARA edit {id} was made from another asset than the clip's"
        )));
    }
    if has_pitch_edits {
        return Err(path.error("a clip with an ARA edit takes no pitch edits"));
    }
    Ok(AraEditId(id))
}
