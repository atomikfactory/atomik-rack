//! Project format 48: a plugin state above 1 MiB is a state file of the bundle, named by its
//! SHA-256. The text names it, loads read it through a source, and an older reader refuses a
//! project that uses one.

mod common;

use atomik_device_sdk::{PluginStateBlob, Registry};
use atomik_model::{
    Command, Document, INLINE_STATE_BYTES, MAX_INLINE_STATE_BYTES, MAX_PLUGIN_STATE_BYTES,
    ModelError, PROJECT_VERSION, PluginCommand, RackDoc, StateFileError, StateFileRef, StateFiles,
    empty_doc, load_project, load_project_with_state_files, save_project, save_project_collecting,
    state_bytes_hash, state_hash,
};
use common::plugin::*;
use common::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

fn big(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add((i % 249) as u8))
        .collect()
}

/// A project with two plugins: `lead` holds `lead_state`, `verb` a small one.
fn project(r: &Registry, lead_state: &[u8]) -> RackDoc {
    let mut d = Document::new(empty_doc());
    run(
        &mut d,
        r,
        [
            add_plugin(1, &synth_ref(), &synth_layout(), Some("lead")),
            add_plugin(2, &fx_ref(), &fx_layout(), Some("verb")),
            sync_state("verb", b"small"),
        ],
    );
    d.apply(
        Command::Plugin(PluginCommand::SyncState {
            device: key("lead"),
            state: PluginStateBlob(lead_state.to_vec()),
        }),
        r,
    )
    .unwrap();
    d.doc().clone()
}

type Files = Rc<RefCell<BTreeMap<String, Vec<u8>>>>;

/// A source over `files` (by hash) that counts its reads.
fn source(files: &Files, reads: &Rc<RefCell<usize>>, memory_limit: u64) -> StateFiles {
    let (files, reads) = (Rc::clone(files), Rc::clone(reads));
    StateFiles {
        read: Box::new(move |r: &StateFileRef| {
            *reads.borrow_mut() += 1;
            files
                .borrow()
                .get(&r.hash)
                .cloned()
                .ok_or(StateFileError::Missing)
        }),
        memory_limit,
    }
}

fn saved_files(doc: &RackDoc) -> (String, Files) {
    let (text, list) = save_project_collecting(doc);
    let files: Files = Rc::default();
    for f in list {
        files.borrow_mut().insert(f.name.hash, f.blob.0.clone());
    }
    (text, files)
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn plugin_json(v: &Value, index: usize) -> &Value {
    &v["devices"][index]["plugin"]
}

#[test]
fn the_format_is_48_and_a_small_state_stays_inline_in_the_same_text_as_before() {
    assert_eq!(PROJECT_VERSION, 48);
    let r = plugin_registry();
    let state = big(INLINE_STATE_BYTES as usize, 1);
    let d = project(&r, &state);
    let (text, files) = saved_files(&d);
    assert!(
        files.borrow().is_empty(),
        "nothing is a file at the inline size"
    );
    let v = json_of(&text);
    assert!(plugin_json(&v, 0).get("state").is_some());
    assert!(!text.contains("state_file"));
    // A project that uses no file differs from its version 47 file in the version line alone: it
    // still says an older reader may open it.
    assert!(text.contains("\"version\": 48,"), "{}", &text[..120]);
    assert!(text.contains("\"compat\": 44,"), "{}", &text[..120]);
    // And loads without any source.
    assert_eq!(load_project(&text, &r).unwrap(), d.compacted());
}

#[test]
fn a_state_above_the_inline_size_is_a_file_named_by_its_hash_and_not_in_the_text() {
    let r = plugin_registry();
    let state = big(INLINE_STATE_BYTES as usize + 1, 7);
    let d = project(&r, &state);
    let (text, list) = save_project_collecting(&d);
    assert_eq!(list.len(), 1);
    let hash = state_bytes_hash(&state);
    assert_eq!(list[0].name.hash, hash);
    assert_eq!(list[0].name.bytes, state.len() as u64);
    assert_eq!(list[0].blob.0, state);
    // The text is small however large the state, names the file and has no base64 of it.
    assert!(text.len() < 20_000, "{} bytes of text", text.len());
    let v = json_of(&text);
    let plugin = plugin_json(&v, 0);
    assert_eq!(
        plugin["state_file"],
        json!({"hash": hash, "bytes": state.len()})
    );
    assert!(plugin.get("state").is_none());
    // An older reader must refuse it: no compat, so the version 48 is above what it reads.
    assert!(text.contains("\"version\": 48,"));
    assert!(!text.contains("\"compat\""), "no older reader may open it");
    // The other plugin's small state is inline.
    assert!(plugin_json(&v, 1).get("state").is_some());
    // The same document saves to the same bytes, with the same single file.
    let (again, again_list) = save_project_collecting(&d);
    assert_eq!(again, text);
    assert_eq!(again_list.len(), 1);
    assert_eq!(save_project(&d), text);
}

#[test]
fn the_hash_of_a_shared_state_is_taken_once_and_is_the_content_hash() {
    let state = Arc::new(PluginStateBlob(big(2 << 20, 3)));
    let first = state_hash(&state);
    assert_eq!(first, state_bytes_hash(&state.0));
    assert_eq!(state_hash(&Arc::clone(&state)), first);
}

#[test]
fn a_project_with_a_state_file_loads_through_a_source_to_an_equal_document() {
    let r = plugin_registry();
    let state = big(3 * INLINE_STATE_BYTES as usize + 11, 5);
    let d = project(&r, &state);
    let (text, files) = saved_files(&d);
    let reads = Rc::new(RefCell::new(0));
    let (loaded, warnings) =
        load_project_with_state_files(&text, &r, source(&files, &reads, u64::MAX)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(*reads.borrow(), 1);
    assert_eq!(loaded, d.compacted());
    assert_eq!(
        plugin_of(&loaded, "lead").state.as_ref().map(|s| s.0.len()),
        Some(state.len())
    );
    // Saved again it is the same text, and the load remembered the hash: the file list matches.
    let (again, list) = save_project_collecting(&loaded);
    assert_eq!(again, text);
    assert_eq!(list.len(), 1);
}

#[test]
fn reading_a_project_that_names_a_state_file_without_a_source_is_refused_with_its_path() {
    let r = plugin_registry();
    let d = project(&r, &big(2 << 20, 2));
    let (text, _) = saved_files(&d);
    let e = load_project(&text, &r).unwrap_err();
    let ModelError::Load { path, message } = &e else {
        panic!("{e:?}");
    };
    assert_eq!(path, "devices[0].plugin.state_file");
    assert!(message.contains("bundle"), "{message}");
}

#[test]
fn a_missing_file_is_a_warning_and_the_plugin_has_no_state() {
    let r = plugin_registry();
    let d = project(&r, &big(2 << 20, 9));
    let (text, _) = saved_files(&d);
    let empty: Files = Rc::default();
    let reads = Rc::new(RefCell::new(0));
    let (loaded, warnings) =
        load_project_with_state_files(&text, &r, source(&empty, &reads, u64::MAX)).unwrap();
    assert_eq!(plugin_of(&loaded, "lead").state, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("devices[0].plugin.state_file"),
        "{warnings:?}"
    );
    assert!(warnings[0].contains("without its state"), "{warnings:?}");
    // The small state is untouched.
    assert!(plugin_of(&loaded, "verb").state.is_some());
}

#[test]
fn a_file_that_cannot_be_used_or_has_the_wrong_size_refuses_the_project() {
    let r = plugin_registry();
    let state = big(2 << 20, 4);
    let d = project(&r, &state);
    let (text, files) = saved_files(&d);
    // The source says the file is bad.
    let bad = StateFiles {
        read: Box::new(|_| Err(StateFileError::Bad("does not match its name".into()))),
        memory_limit: u64::MAX,
    };
    let e = load_project_with_state_files(&text, &r, bad).unwrap_err();
    assert!(e.to_string().contains("does not match its name"), "{e}");
    // The source gives other bytes than the project says.
    let hash = state_bytes_hash(&state);
    files.borrow_mut().get_mut(&hash).unwrap().pop();
    let reads = Rc::new(RefCell::new(0));
    let e = load_project_with_state_files(&text, &r, source(&files, &reads, u64::MAX)).unwrap_err();
    assert!(e.to_string().contains("holds"), "{e}");
}

#[test]
fn a_memory_limit_below_the_states_refuses_before_any_file_is_read() {
    let r = plugin_registry();
    let state = big(2 << 20, 6);
    let d = project(&r, &state);
    let (text, files) = saved_files(&d);
    let reads = Rc::new(RefCell::new(0));
    let e =
        load_project_with_state_files(&text, &r, source(&files, &reads, state.len() as u64 - 1))
            .unwrap_err();
    assert!(e.to_string().contains("memory"), "{e}");
    assert_eq!(*reads.borrow(), 0, "nothing was read");
    // At exactly the size it loads.
    load_project_with_state_files(&text, &r, source(&files, &reads, state.len() as u64)).unwrap();
}

fn with_plugin_field(text: &str, edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> String {
    let mut v = json_of(text);
    let plugin = v["devices"][0]["plugin"].as_object_mut().unwrap();
    edit(plugin);
    serde_json::to_string_pretty(&v).unwrap()
}

#[test]
fn a_malformed_state_file_entry_is_a_load_error_with_a_path() {
    let r = plugin_registry();
    let d = project(&r, &big(2 << 20, 8));
    let (text, files) = saved_files(&d);
    let hash = files.borrow().keys().next().unwrap().clone();
    let reads = Rc::new(RefCell::new(0));
    let load = |t: &str| load_project_with_state_files(t, &r, source(&files, &reads, u64::MAX));
    let cases: [(Value, &str); 6] = [
        (json!({"hash": "../../x", "bytes": 5}), "state_file.hash"),
        (
            json!({"hash": hash.to_uppercase(), "bytes": 5}),
            "state_file.hash",
        ),
        (json!({"hash": hash, "bytes": 0}), "state_file.bytes"),
        (
            json!({"hash": hash, "bytes": MAX_PLUGIN_STATE_BYTES + 1}),
            "state_file.bytes",
        ),
        (json!({"hash": hash}), "state_file.bytes"),
        (
            json!({"hash": hash, "bytes": 5, "extra": 1}),
            "state_file.extra",
        ),
    ];
    for (entry, at) in cases {
        let t = with_plugin_field(&text, |p| {
            p.insert("state_file".into(), entry.clone());
        });
        let e = load(&t).unwrap_err();
        let ModelError::Load { path, .. } = &e else {
            panic!("{e:?}");
        };
        assert!(path.contains(at), "{entry}: {path}");
    }
    assert_eq!(*reads.borrow(), 0, "a malformed entry reads nothing");
    // A state both inline and as a file is refused.
    let t = with_plugin_field(&text, |p| {
        p.insert("state".into(), json!("AAAA"));
    });
    let e = load(&t).unwrap_err();
    assert!(e.to_string().contains("not both"), "{e}");
}

#[test]
fn an_inline_state_is_read_up_to_16_mib_as_before_and_no_further() {
    let r = plugin_registry();
    let d = project(&r, b"x");
    let (text, _) = saved_files(&d);
    let inline = |len: usize| {
        with_plugin_field(&text, |p| {
            let bytes = big(len, 1);
            p.insert("state".into(), json!(base64(&bytes)));
        })
    };
    // A file of version 47 held up to 16 MiB inline.
    let ok = load_project(&inline(MAX_INLINE_STATE_BYTES as usize), &r).unwrap();
    assert_eq!(
        plugin_of(&ok, "lead").state.as_ref().map(|s| s.0.len()),
        Some(MAX_INLINE_STATE_BYTES as usize)
    );
    let e = load_project(&inline(MAX_INLINE_STATE_BYTES as usize + 1), &r).unwrap_err();
    assert!(e.to_string().contains("state file"), "{e}");
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[test]
fn the_state_a_command_stores_and_an_undo_step_share_one_allocation() {
    let r = plugin_registry();
    let mut d = Document::new(empty_doc());
    run(
        &mut d,
        &r,
        [add_plugin(1, &synth_ref(), &synth_layout(), Some("lead"))],
    );
    let first = big(3 << 20, 1);
    d.apply(
        Command::Plugin(PluginCommand::SetState {
            device: key("lead"),
            state: PluginStateBlob(first),
            merge: None,
        }),
        &r,
    )
    .unwrap();
    let held = Arc::clone(plugin_of(d.doc(), "lead").state.as_ref().unwrap());
    // The document and the undo step hold the one blob: a second state and a third replace it
    // without a copy of the first.
    d.apply(
        Command::Plugin(PluginCommand::SetState {
            device: key("lead"),
            state: PluginStateBlob(big(3 << 20, 2)),
            merge: None,
        }),
        &r,
    )
    .unwrap();
    // `held`, and the step that replaced it (its `old`).
    // The document no longer holds it: the history does (a step keeps what it replaced), and
    // nothing holds a copy of its bytes (the count would be one more for every copy).
    assert!(
        Arc::strong_count(&held) <= 3,
        "{}",
        Arc::strong_count(&held)
    );
    d.undo().unwrap();
    let back = plugin_of(d.doc(), "lead").state.as_ref().unwrap();
    assert!(
        Arc::ptr_eq(back, &held),
        "undo gives back the very allocation"
    );
}
