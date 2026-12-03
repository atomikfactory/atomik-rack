//! The pinned file, and the store that checks it, through the fake fetcher: no network.

use atomik_download::{
    DownloadError, FakeFetcher, ModelFile, ModelStore, Progress, Status, StoreError, sha256_hex,
};
use atomik_stems_ml::model::{ARCHIVE, MODEL_FILES, store, verified_archive};
use atomik_stems_ml::testing::synthetic_archive;
use atomik_stems_ml::{Spec, Spleeter};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atomik-stems-ml-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A file entry for `body`, served by a fake fetcher at an address that redirects nowhere.
fn fake(test: &str, body: &[u8], size: u64) -> (ModelStore, FakeFetcher, PathBuf, &'static str) {
    let dir = temp_dir(test);
    let url = "https://example.invalid/4stems.tar.gz";
    let mut fetcher = FakeFetcher::new();
    fetcher.serve(url, body.to_vec());
    let sha: &'static str = Box::leak(sha256_hex(body).into_boxed_str());
    let file = ModelFile {
        name: "4stems.tar.gz",
        url,
        size,
        sha256: sha,
        redirect_hosts: &["release-assets.githubusercontent.com"],
    };
    (
        ModelStore::with_files(dir.join("models"), vec![file]),
        fetcher,
        dir,
        sha,
    )
}

#[test]
fn the_pinned_file_is_deezers_release_asset_with_its_size_and_hash() {
    assert_eq!(MODEL_FILES, &[ARCHIVE]);
    assert_eq!(
        ARCHIVE.url,
        "https://github.com/deezer/spleeter/releases/download/v1.4.0/4stems.tar.gz"
    );
    assert_eq!(ARCHIVE.size, 146_308_147);
    assert_eq!(ARCHIVE.sha256.len(), 64);
    assert!(
        ARCHIVE
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    // The one redirect GitHub makes goes to its release asset host, and to nothing else.
    assert_eq!(
        ARCHIVE.redirect_hosts,
        &["release-assets.githubusercontent.com"]
    );
}

#[test]
fn the_store_lives_in_the_model_folder_of_the_app_data() {
    let s = store(std::path::Path::new("data-dir"));
    assert_eq!(
        s.dir(),
        std::path::Path::new("data-dir")
            .join("models")
            .join("spleeter-4stems")
    );
    assert_eq!(s.total_bytes(), ARCHIVE.size);
    // Nothing is there: missing, and refused when asked for the path.
    assert_eq!(s.status(), Status::Missing);
    assert_eq!(verified_archive(&s), Err(StoreError::Missing));
}

#[test]
fn a_download_is_checked_and_the_archive_loads() {
    let spec = Spec {
        frames: 64,
        bins: 64,
        channels: [2, 2, 2, 2, 2, 2],
    };
    let body = synthetic_archive(&spec, 9);
    let (store, fetcher, dir, _) = fake("loads", &body, body.len() as u64);
    assert_eq!(store.status(), Status::Missing);
    let mut last = None;
    store
        .download(
            &fetcher,
            &mut |p: Progress| last = Some(p),
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(last.map(|p| p.received), Some(body.len() as u64));
    assert_eq!(store.status(), Status::Ready);
    let path = verified_archive(&store).unwrap();
    assert!(Spleeter::load_spec(&path, &spec).is_ok());
    // A second download fetches nothing.
    store
        .download(&fetcher, &mut |_: Progress| {}, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(fetcher.requests(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_does_not_match_its_hash_is_refused_and_leaves_nothing() {
    let body = synthetic_archive(
        &Spec {
            frames: 64,
            bins: 64,
            channels: [2, 2, 2, 2, 2, 2],
        },
        9,
    );
    let (store, mut fetcher, dir, _) = fake("hash", &body, body.len() as u64);
    // The server sends the right number of bytes, one of them changed.
    let mut tampered = body.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 1;
    fetcher.serve("https://example.invalid/4stems.tar.gz", tampered);
    let result = store.download(&fetcher, &mut |_: Progress| {}, &AtomicBool::new(false));
    assert_eq!(
        result,
        Err(DownloadError::HashMismatch {
            name: "4stems.tar.gz".to_owned()
        })
    );
    assert!(!store.dir().join("4stems.tar.gz").exists());
    assert!(!store.dir().join("4stems.tar.gz.part").exists());
    assert_eq!(store.status(), Status::Missing);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_changed_on_disk_after_the_download_is_refused_before_it_is_loaded() {
    let body = synthetic_archive(
        &Spec {
            frames: 64,
            bins: 64,
            channels: [2, 2, 2, 2, 2, 2],
        },
        4,
    );
    let (store, fetcher, dir, _) = fake("disk", &body, body.len() as u64);
    store
        .download(&fetcher, &mut |_: Progress| {}, &AtomicBool::new(false))
        .unwrap();
    // Damaged before the first check of this run: the check refuses it.
    let path = store.dir().join("4stems.tar.gz");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[100] ^= 0xff;
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(store.status(), Status::Corrupt);
    assert_eq!(verified_archive(&store), Err(StoreError::Corrupt));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_wrong_size_is_refused_whatever_the_bytes() {
    let body = synthetic_archive(
        &Spec {
            frames: 64,
            bins: 64,
            channels: [2, 2, 2, 2, 2, 2],
        },
        2,
    );
    // The pinned size says one byte less than the server sends.
    let (store, fetcher, dir, _) = fake("size", &body, body.len() as u64 - 1);
    let result = store.download(&fetcher, &mut |_: Progress| {}, &AtomicBool::new(false));
    assert!(
        matches!(result, Err(DownloadError::WrongSize { .. })),
        "{result:?}"
    );
    assert!(!store.dir().join("4stems.tar.gz.part").exists());
    let _ = std::fs::remove_dir_all(dir);
}
