//! Helpers for the tests of this crate and of the app: a tiny TensorFlow checkpoint made from
//! random numbers (the table, the data file and the `.tar.gz` around them) with the variables of
//! the four U-Nets of a chosen size. The real weights are never in the repository; the tests use
//! these instead. Not part of the public interface.

use crate::checkpoint::Checkpoint;
use crate::unet::{Names, Spec};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;

/// A variable to put in a checkpoint.
#[derive(Debug, Clone)]
pub struct Var {
    /// The name.
    pub name: String,
    /// The shape.
    pub shape: Vec<usize>,
    /// The values.
    pub data: Vec<f32>,
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn field_varint(out: &mut Vec<u8>, number: u64, v: u64) {
    varint(out, number << 3);
    varint(out, v);
}

fn field_bytes(out: &mut Vec<u8>, number: u64, bytes: &[u8]) {
    varint(out, (number << 3) | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// One block of a table: the entries with a restart point every `restart` entries.
fn block(entries: &[(Vec<u8>, Vec<u8>)], restart: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut restarts = vec![0u32];
    let mut last: Vec<u8> = Vec::new();
    for (i, (key, value)) in entries.iter().enumerate() {
        let shared = if i % restart == 0 {
            if i > 0 {
                restarts.push(out.len() as u32);
            }
            0
        } else {
            key.iter().zip(&last).take_while(|(a, b)| a == b).count()
        };
        varint(&mut out, shared as u64);
        varint(&mut out, (key.len() - shared) as u64);
        varint(&mut out, value.len() as u64);
        out.extend_from_slice(&key[shared..]);
        out.extend_from_slice(value);
        last.clone_from(key);
    }
    for r in &restarts {
        out.extend_from_slice(&r.to_le_bytes());
    }
    out.extend_from_slice(&(restarts.len() as u32).to_le_bytes());
    out
}

/// A table of the entries (sorted by key), `per_block` entries to a data block.
fn table(entries: &[(Vec<u8>, Vec<u8>)], per_block: usize, restart: usize) -> Vec<u8> {
    let mut file = Vec::new();
    let mut index = Vec::new();
    for chunk in entries.chunks(per_block.max(1)) {
        let offset = file.len();
        let body = block(chunk, restart);
        let size = body.len();
        file.extend_from_slice(&body);
        file.extend_from_slice(&[0, 0, 0, 0, 0]); // no compression, a zero checksum
        let mut handle = Vec::new();
        varint(&mut handle, offset as u64);
        varint(&mut handle, size as u64);
        index.push((chunk[chunk.len() - 1].0.clone(), handle));
    }
    let meta_offset = file.len();
    let meta = block(&[], 1);
    file.extend_from_slice(&meta);
    file.extend_from_slice(&[0, 0, 0, 0, 0]);
    let index_offset = file.len();
    let index_block = block(&index, 1);
    file.extend_from_slice(&index_block);
    file.extend_from_slice(&[0, 0, 0, 0, 0]);
    let mut footer = Vec::new();
    varint(&mut footer, meta_offset as u64);
    varint(&mut footer, meta.len() as u64);
    varint(&mut footer, index_offset as u64);
    varint(&mut footer, index_block.len() as u64);
    footer.resize(40, 0);
    footer.extend_from_slice(&0xdb47_7524_8b80_fb57u64.to_le_bytes());
    file.extend_from_slice(&footer);
    file
}

/// The index file and the data file of a checkpoint that holds `vars` (all `float32`).
/// `per_block` and `restart` shape the table (a small `per_block` makes several data blocks).
pub fn bundle(vars: &[Var], per_block: usize, restart: usize) -> (Vec<u8>, Vec<u8>) {
    bundle_typed(vars, per_block, restart, 1)
}

/// [`bundle`] with the type code written for every variable (1 is `float32`, 3 `int32`).
pub fn bundle_typed(
    vars: &[Var],
    per_block: usize,
    restart: usize,
    dtype: u64,
) -> (Vec<u8>, Vec<u8>) {
    let mut sorted: Vec<&Var> = vars.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut data = Vec::new();
    let mut entries = vec![(Vec::new(), {
        let mut h = Vec::new();
        field_varint(&mut h, 1, 1);
        field_bytes(&mut h, 3, &[0x08, 0x01]);
        h
    })];
    for v in sorted {
        let mut shape = Vec::new();
        for &d in &v.shape {
            let mut dim = Vec::new();
            field_varint(&mut dim, 1, d as u64);
            field_bytes(&mut shape, 2, &dim);
        }
        let mut e = Vec::new();
        field_varint(&mut e, 1, dtype);
        field_bytes(&mut e, 2, &shape);
        field_varint(&mut e, 4, data.len() as u64);
        field_varint(&mut e, 5, (v.data.len() * 4) as u64);
        e.extend_from_slice(&[0x35, 0, 0, 0, 0]); // a checksum field (ignored)
        for x in &v.data {
            data.extend_from_slice(&x.to_le_bytes());
        }
        entries.push((v.name.clone().into_bytes(), e));
    }
    (table(&entries, per_block, restart), data)
}

fn octal(field: &mut [u8], v: u64) {
    let text = format!("{v:0width$o}", width = field.len() - 1);
    field[..text.len()].copy_from_slice(text.as_bytes());
}

/// A `.tar.gz` of the members (name, body), as `tar` writes them (with a `./` in front of the
/// names, and one more file the reader has to skip).
pub fn tar_gz(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = Vec::new();
    let mut all: Vec<(&str, &[u8])> = vec![("._checkpoint", b"not used")];
    all.extend_from_slice(members);
    for (name, body) in all {
        let mut header = [0u8; 512];
        let full = format!("./{name}");
        header[..full.len()].copy_from_slice(full.as_bytes());
        octal(&mut header[100..108], 0o644);
        octal(&mut header[124..136], body.len() as u64);
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar ");
        tar.extend_from_slice(&header);
        tar.extend_from_slice(body);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.extend_from_slice(&[0u8; 1024]);
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(&tar).expect("write to memory");
    gz.finish().expect("finish")
}

/// A small deterministic random number generator for the weights.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

/// The variables of the four U-Nets of `spec` with random weights (the norms near the identity,
/// so the activations stay in range).
pub fn synthetic_vars(spec: &Spec, seed: u64) -> Vec<Var> {
    let mut rng = Rng(seed | 1);
    let mut vars = Vec::new();
    fn weights(rng: &mut Rng, name: String, shape: Vec<usize>, fan_in: usize) -> Var {
        let scale = 1.0 / (fan_in as f32).sqrt();
        let n: usize = shape.iter().product();
        let data = (0..n).map(|_| rng.next() * scale).collect();
        Var { name, shape, data }
    }
    for stem in 0..4 {
        let names = Names::new(stem);
        for i in 0..6 {
            let (cin, cout) = spec.encoder(i);
            vars.push(weights(
                &mut rng,
                format!("{}/kernel", names.conv(i)),
                vec![5, 5, cin, cout],
                25 * cin,
            ));
            vars.push(weights(
                &mut rng,
                format!("{}/bias", names.conv(i)),
                vec![cout],
                8,
            ));
            let (cin, cout) = spec.decoder(i);
            vars.push(weights(
                &mut rng,
                format!("{}/kernel", names.deconv(i)),
                vec![5, 5, cout, cin],
                25 * cin,
            ));
            vars.push(weights(
                &mut rng,
                format!("{}/bias", names.deconv(i)),
                vec![cout],
                8,
            ));
        }
        vars.push(weights(
            &mut rng,
            format!("{}/kernel", names.conv(6)),
            vec![4, 4, 1, 2],
            16,
        ));
        vars.push(weights(
            &mut rng,
            format!("{}/bias", names.conv(6)),
            vec![2],
            1,
        ));
        for i in 0..12 {
            let c = if i < 6 {
                spec.channels[i]
            } else {
                spec.decoder(i - 6).1
            };
            let base = names.norm(i);
            let n = |v: f32, jitter: f32, rng: &mut Rng| -> Vec<f32> {
                (0..c).map(|_| v + jitter * rng.next()).collect()
            };
            for (what, value, jitter) in [
                ("gamma", 1.0, 0.2),
                ("beta", 0.0, 0.1),
                ("moving_mean", 0.0, 0.1),
                ("moving_variance", 1.0, 0.2),
            ] {
                vars.push(Var {
                    name: format!("{base}/{what}"),
                    shape: vec![c],
                    data: n(value, jitter, &mut rng),
                });
            }
        }
    }
    vars
}

/// A checkpoint of the four networks of `spec`, in memory.
///
/// # Panics
/// Never, for a valid `spec`.
pub fn synthetic_checkpoint(spec: &Spec, seed: u64) -> Checkpoint {
    let (index, data) = bundle(&synthetic_vars(spec, seed), 17, 4);
    Checkpoint::from_parts(&index, data).expect("a synthetic checkpoint is valid")
}

/// The `.tar.gz` of a synthetic checkpoint of `spec`, as the archive the real model comes in.
pub fn synthetic_archive(spec: &Spec, seed: u64) -> Vec<u8> {
    let (index, data) = bundle(&synthetic_vars(spec, seed), 17, 4);
    tar_gz(&[
        ("checkpoint", b"model_checkpoint_path: \"model\"\n"),
        ("model.data-00000-of-00001", &data),
        ("model.index", &index),
        ("model.meta", b"graph"),
    ])
}
