//! The model file the user may download, and everything the consent dialog says about it.
//!
//! The address, the size and the SHA-256 are constants here and nowhere else. The file is
//! Deezer's own `4stems.tar.gz` of the Spleeter v1.4.0 release, unchanged: it is not converted,
//! not re-hosted and not part of the repository. The program only ever reads it from the model
//! folder of the app data, after checking its size and SHA-256.

use atomik_download::{ModelFile, ModelStore};
use std::path::Path;

/// The one file: the TensorFlow checkpoint of the four networks (vocals, drums, bass, other).
pub const ARCHIVE: ModelFile = ModelFile {
    name: "4stems.tar.gz",
    url: "https://github.com/deezer/spleeter/releases/download/v1.4.0/4stems.tar.gz",
    size: 146_308_147,
    sha256: "3adb4a50ad4eb18c7c4d65fcf4cf2367a07d48408a5eb7d03cd20067429dfaa8",
    // GitHub answers with one redirect to a signed address on its release asset host.
    redirect_hosts: &["release-assets.githubusercontent.com"],
};

/// Every file the model needs.
pub const MODEL_FILES: &[ModelFile] = &[ARCHIVE];

/// Where the file is published.
pub const SOURCE_NAME: &str = "Deezer Research, Spleeter 4stems (GitHub release v1.4.0)";

/// The page of the project, shown in the dialog.
pub const SOURCE_PAGE: &str = "https://github.com/deezer/spleeter";

/// The licence of the code and models, as the authors state it.
pub const LICENCE: &str = "MIT";

/// What the authors' paper (Hennequin et al., Journal of Open Source Software, 2020) says.
pub const LICENCE_STATEMENT: &str =
    "source code and pre-trained models ... distributed under a MIT license";

/// What the project's README says about the licence.
pub const README_STATEMENT: &str = "The code of Spleeter is MIT-licensed";

/// What is known about the training data.
pub const TRAINING_DATA_NOTE: &str =
    "The models were trained on Deezer's internal datasets, whose terms are not published.";

/// The bytes on disk once downloaded (the archive is read in place, nothing is unpacked).
pub const DISK_BYTES: u64 = ARCHIVE.size;

/// The store of the model in the app's data folder: `<data>/models/spleeter-4stems/`.
pub fn store(data_dir: &Path) -> ModelStore {
    ModelStore::in_data_dir(data_dir, "spleeter-4stems", MODEL_FILES)
}

/// The path of the verified archive in `store`.
///
/// # Errors
/// The file is missing or does not match its size and SHA-256.
pub fn verified_archive(
    store: &ModelStore,
) -> Result<std::path::PathBuf, atomik_download::StoreError> {
    store
        .verified_paths()?
        .into_iter()
        .next()
        .ok_or(atomik_download::StoreError::Missing)
}
