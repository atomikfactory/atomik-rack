//! The checkpoint reader on small checkpoints made by the tests (never the real weights).

use atomik_stems_ml::testing::{Var, bundle, bundle_typed, tar_gz};
use atomik_stems_ml::{Checkpoint, CheckpointError};

fn vars() -> Vec<Var> {
    let mut v = Vec::new();
    for i in 0..40 {
        // Names that share long prefixes, so the table compresses their keys.
        v.push(Var {
            name: format!("conv2d_{i}/kernel"),
            shape: vec![2, 3, 2],
            data: (0..12).map(|k| (i * 100 + k) as f32 * 0.25 - 3.0).collect(),
        });
        v.push(Var {
            name: format!("conv2d_{i}/bias"),
            shape: vec![2],
            data: vec![i as f32, -(i as f32)],
        });
    }
    v.push(Var {
        name: "scalar".to_owned(),
        shape: vec![],
        data: vec![42.5],
    });
    v
}

#[test]
fn every_variable_comes_back_whatever_the_table_layout() {
    let all = vars();
    // One big block, many small blocks, restarts every entry and every 16.
    for (per_block, restart) in [(1000, 16), (1000, 1), (3, 4), (1, 1), (7, 16)] {
        let (index, data) = bundle(&all, per_block, restart);
        let ck = Checkpoint::from_parts(&index, data).unwrap();
        assert_eq!(ck.names().count(), all.len(), "{per_block}/{restart}");
        for v in &all {
            let t = ck.tensor(&v.name).unwrap();
            assert_eq!(t.shape, v.shape, "{}", v.name);
            assert_eq!(t.data, v.data, "{}", v.name);
        }
    }
}

#[test]
fn shapes_are_checked_and_a_missing_name_is_named() {
    let (index, data) = bundle(&vars(), 8, 4);
    let ck = Checkpoint::from_parts(&index, data).unwrap();
    assert_eq!(ck.shape("conv2d_3/kernel"), Some(&[2, 3, 2][..]));
    assert!(ck.tensor_shaped("conv2d_3/kernel", &[2, 3, 2]).is_ok());
    assert!(matches!(
        ck.tensor_shaped("conv2d_3/kernel", &[3, 2, 2]),
        Err(CheckpointError::Mismatch { .. })
    ));
    assert_eq!(
        ck.tensor("nope"),
        Err(CheckpointError::MissingTensor("nope".to_owned()))
    );
    assert_eq!(ck.shape("nope"), None);
}

#[test]
fn the_archive_is_read_past_files_it_does_not_need() {
    let all = vars();
    let (index, data) = bundle(&all, 8, 4);
    // The data file comes first and a file the reader skips sits in between, as in Deezer's.
    let archive = tar_gz(&[
        ("model.data-00000-of-00001", &data),
        ("model.meta", &vec![7u8; 5000]),
        ("model.index", &index),
    ]);
    let ck = Checkpoint::from_tar_gz(archive.as_slice()).unwrap();
    assert_eq!(ck.tensor("scalar").unwrap().data, vec![42.5]);
    assert_eq!(ck.names().count(), all.len());
}

#[test]
fn an_archive_without_the_index_or_the_data_is_refused() {
    let (index, data) = bundle(&vars(), 8, 4);
    let no_index = tar_gz(&[("model.data-00000-of-00001", &data)]);
    assert_eq!(
        Checkpoint::from_tar_gz(no_index.as_slice()).unwrap_err(),
        CheckpointError::MissingMember("model.index")
    );
    let no_data = tar_gz(&[("model.index", &index)]);
    assert_eq!(
        Checkpoint::from_tar_gz(no_data.as_slice()).unwrap_err(),
        CheckpointError::MissingMember("model.data-00000-of-00001")
    );
}

#[test]
fn damaged_input_is_an_error_and_never_a_panic() {
    let all = vars();
    let (index, data) = bundle(&all, 8, 4);
    // Not gzip at all, and gzip cut short.
    assert!(Checkpoint::from_tar_gz(&b"this is not an archive"[..]).is_err());
    let archive = tar_gz(&[
        ("model.data-00000-of-00001", &data),
        ("model.index", &index),
    ]);
    for cut in [0, 10, archive.len() / 3, archive.len() - 30] {
        assert!(
            Checkpoint::from_tar_gz(&archive[..cut]).is_err(),
            "cut {cut}"
        );
    }
    // A table that is too short, has a wrong magic number, or a flipped byte anywhere.
    assert!(Checkpoint::from_parts(&index[..20], data.clone()).is_err());
    let mut wrong_magic = index.clone();
    let last = wrong_magic.len() - 1;
    wrong_magic[last] ^= 0xff;
    assert!(Checkpoint::from_parts(&wrong_magic, data.clone()).is_err());
    for at in (0..index.len()).step_by(7) {
        let mut broken = index.clone();
        broken[at] ^= 0xa5;
        // Whatever happens, it returns: an error, or a checkpoint whose reads are checked.
        if let Ok(ck) = Checkpoint::from_parts(&broken, data.clone()) {
            for name in ck.names().map(str::to_owned).collect::<Vec<_>>() {
                let _ = ck.tensor(&name);
            }
        }
    }
    // A data file shorter than the index says: refused when the index is read.
    assert!(Checkpoint::from_parts(&index, data[..data.len() / 2].to_vec()).is_err());
}

#[test]
fn a_variable_that_is_not_float32_or_does_not_fit_its_shape_is_a_mismatch() {
    let v = vec![Var {
        name: "x".to_owned(),
        shape: vec![2],
        data: vec![1.0, 2.0],
    }];
    let (index, data) = bundle(&v, 8, 4);
    let (int32_index, _) = bundle_typed(&v, 8, 4, 3);
    let ck = Checkpoint::from_parts(&int32_index, data.clone()).unwrap();
    assert!(matches!(
        ck.tensor("x"),
        Err(CheckpointError::Mismatch { .. })
    ));
    // The same file with the right type reads fine.
    let ck = Checkpoint::from_parts(&index, data).unwrap();
    assert_eq!(ck.tensor("x").unwrap().data, vec![1.0, 2.0]);
}
