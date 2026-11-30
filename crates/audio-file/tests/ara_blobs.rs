//! The `Ara/` folder of a bundle: blobs named by the hash of their bytes, written atomically,
//! carried by Save As and Collect, and cleaned up as orphans.

use atomik_audio_file::{AudioFileError, Bundle, is_valid_hash};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir()
        .join("atomik-audio-file-ara")
        .join(format!("{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_blob_is_stored_by_its_hash_and_read_back() {
    let d = dir("rw");
    let b = Bundle::create(&d).unwrap();
    let hash = b.write_blob(b"the plugin's archive").unwrap();
    assert!(is_valid_hash(&hash));
    assert_eq!(
        b.blob_path(&hash),
        d.join("Ara").join(format!("{hash}.ara"))
    );
    assert!(b.blob_exists(&hash));
    assert_eq!(b.read_blob(&hash).unwrap(), b"the plugin's archive");
    // The same bytes are the same file, written once.
    let again = b.write_blob(b"the plugin's archive").unwrap();
    assert_eq!(again, hash);
    assert_eq!(fs::read_dir(d.join("Ara")).unwrap().count(), 1);
    // No temporary file is left.
    assert!(
        fs::read_dir(d.join("Ara")).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with("tmp~"))
    );
}

#[test]
fn empty_blobs_malformed_names_and_damaged_files_are_refused() {
    let d = dir("refuse");
    let b = Bundle::create(&d).unwrap();
    assert!(matches!(
        b.write_blob(&[]),
        Err(AudioFileError::InvalidData(_))
    ));
    assert!(matches!(
        b.read_blob("../../etc/passwd"),
        Err(AudioFileError::InvalidData(_))
    ));
    // A malformed hash never maps outside Ara/.
    assert_eq!(b.blob_path("../x").parent().unwrap(), d.join("Ara"));
    assert!(!b.blob_exists("../x"));
    let hash = b.write_blob(b"abc").unwrap();
    fs::write(b.blob_path(&hash), b"abd").unwrap();
    assert!(matches!(
        b.read_blob(&hash),
        Err(AudioFileError::InvalidData(m)) if m.contains("does not match")
    ));
}

#[test]
fn save_as_collect_and_orphans_carry_the_blobs() {
    let d = dir("copy");
    let from = Bundle::create(&d.join("a")).unwrap();
    let keep = from.write_blob(b"keep me").unwrap();
    let drop = from.write_blob(b"drop me").unwrap();
    // Save As copies Ara/ with Audio/.
    let to = Bundle::copy_bundle(from.root(), &d.join("b")).unwrap();
    assert_eq!(to.read_blob(&keep).unwrap(), b"keep me");
    // A project without blobs gets no Ara/ folder.
    let plain = Bundle::create(&d.join("plain")).unwrap();
    let copy = Bundle::copy_bundle(plain.root(), &d.join("plain2")).unwrap();
    assert!(!copy.ara_dir().exists());
    // Collect brings what is wanted from the sources and reports what no source has.
    let target = Bundle::create(&d.join("c")).unwrap();
    let wanted: BTreeSet<String> = [keep.clone(), "0".repeat(64)].into();
    let report = target
        .collect_blobs_from(&[from.root().to_path_buf()], &wanted)
        .unwrap();
    assert_eq!((report.copied.len(), report.missing.len()), (1, 1));
    assert!(target.blob_exists(&keep));
    let report = target
        .collect_blobs_from(&[from.root().to_path_buf()], &wanted)
        .unwrap();
    assert_eq!(report.present, vec![keep.clone()]);
    // Orphans: the blobs nothing refers to, and stale temporary files.
    let referenced: BTreeSet<String> = [keep.clone()].into();
    assert_eq!(from.blob_orphans(&referenced), vec![drop.clone()]);
    fs::write(from.ara_dir().join("x.ara.tmp~"), b"half").unwrap();
    let mut from = from;
    from.remove_orphans(&referenced).unwrap();
    assert!(
        !from.ara_dir().join("x.ara.tmp~").exists(),
        "a crashed write is cleaned"
    );
    assert!(from.blob_exists(&drop), "remove_orphans is for assets");
    assert_eq!(
        from.remove_blob_orphans(&referenced).unwrap(),
        vec![drop.clone()]
    );
    assert!(!from.blob_exists(&drop) && from.blob_exists(&keep));
}
