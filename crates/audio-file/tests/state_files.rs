//! The `PluginState/` folder of a bundle: plugin states too large for the project text, named by
//! the hash of their bytes, written atomically, copied by Save As and cleaned up as orphans.

use atomik_audio_file::{AudioFileError, Bundle, MAX_STATE_FILE_BYTES, is_valid_hash};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir()
        .join("atomik-audio-file-state")
        .join(format!("{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn hash_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn a_state_file_is_stored_by_its_hash_written_once_and_read_back() {
    let d = dir("rw");
    let b = Bundle::create(&d).unwrap();
    let bytes = vec![5u8; 3 << 20];
    let hash = hash_of(&bytes);
    assert!(is_valid_hash(&hash));
    b.write_state_file(&hash, &bytes).unwrap();
    assert_eq!(
        b.state_path(&hash),
        d.join("PluginState").join(format!("{hash}.state"))
    );
    assert!(b.state_exists(&hash));
    assert!(b.read_state_file(&hash, bytes.len() as u64).unwrap() == bytes);
    // Written again, nothing changes: the file is kept (its modification time stays).
    let before = fs::metadata(b.state_path(&hash))
        .unwrap()
        .modified()
        .unwrap();
    b.write_state_file(&hash, &bytes).unwrap();
    assert_eq!(
        fs::metadata(b.state_path(&hash))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
    assert_eq!(fs::read_dir(d.join("PluginState")).unwrap().count(), 1);
    assert!(
        fs::read_dir(d.join("PluginState")).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with("tmp~")),
        "no temporary file is left"
    );
}

#[test]
fn a_malformed_name_an_empty_file_a_wrong_size_and_a_damaged_file_are_refused() {
    let d = dir("refuse");
    let b = Bundle::create(&d).unwrap();
    let hash = hash_of(b"abc");
    assert!(matches!(
        b.write_state_file(&hash, &[]),
        Err(AudioFileError::InvalidData(_))
    ));
    assert!(matches!(
        b.write_state_file("../../etc/passwd", b"abc"),
        Err(AudioFileError::InvalidData(_))
    ));
    assert!(matches!(
        b.read_state_file("../../etc/passwd", 3),
        Err(AudioFileError::InvalidData(_))
    ));
    // A malformed name never maps outside PluginState/.
    assert_eq!(
        b.state_path("../x").parent().unwrap(),
        d.join("PluginState")
    );
    assert!(!b.state_exists("../x"));
    assert!(!d.join("x.state").exists());
    b.write_state_file(&hash, b"abc").unwrap();
    // The project says another size.
    assert!(matches!(
        b.read_state_file(&hash, 4),
        Err(AudioFileError::InvalidData(m)) if m.contains("the project says")
    ));
    // Nothing is read for a size above what a state may be.
    assert!(matches!(
        b.read_state_file(&hash, MAX_STATE_FILE_BYTES + 1),
        Err(AudioFileError::InvalidData(_))
    ));
    // The same size with other bytes: the name does not match.
    fs::write(b.state_path(&hash), b"abd").unwrap();
    assert!(matches!(
        b.read_state_file(&hash, 3),
        Err(AudioFileError::InvalidData(m)) if m.contains("does not match")
    ));
    // A file that is not there is a not-found I/O error (the project opens without it).
    let other = hash_of(b"zzz");
    assert!(matches!(
        b.read_state_file(&other, 3),
        Err(AudioFileError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound
    ));
}

#[test]
fn save_as_copies_the_state_files_and_orphans_go() {
    let d = dir("copy");
    let from = Bundle::create(&d.join("a")).unwrap();
    let (keep, drop) = (hash_of(b"keep me"), hash_of(b"drop me"));
    from.write_state_file(&keep, b"keep me").unwrap();
    from.write_state_file(&drop, b"drop me").unwrap();
    let to = Bundle::copy_bundle(from.root(), &d.join("b")).unwrap();
    assert_eq!(to.read_state_file(&keep, 7).unwrap(), b"keep me");
    // A project without state files gets no PluginState/ folder.
    let plain = Bundle::create(&d.join("plain")).unwrap();
    let copy = Bundle::copy_bundle(plain.root(), &d.join("plain2")).unwrap();
    assert!(!copy.state_dir().exists());
    // Orphans: the files nothing names, and stale temporary files; other files stay.
    let named: BTreeSet<String> = [keep.clone()].into();
    assert_eq!(from.state_orphans(&named), vec![drop.clone()]);
    fs::write(from.state_dir().join("x.state.tmp~"), b"half").unwrap();
    fs::write(from.state_dir().join("notes.txt"), b"mine").unwrap();
    let mut from = from;
    from.remove_orphans(&named).unwrap();
    assert!(
        !from.state_dir().join("x.state.tmp~").exists(),
        "a crashed write is cleaned"
    );
    assert!(from.state_exists(&drop), "remove_orphans is for assets");
    assert_eq!(
        from.remove_state_orphans(&named).unwrap(),
        vec![drop.clone()]
    );
    assert!(!from.state_exists(&drop) && from.state_exists(&keep));
    assert!(
        from.state_dir().join("notes.txt").exists(),
        "other files stay"
    );
}
