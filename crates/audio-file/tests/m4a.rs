//! Import of M4A files. The file is made by the test: an ALAC stream whose frames hold the
//! samples uncompressed (a form the format allows), in an MP4 container written here, so the
//! container reading, the codec and the sample counts are exercised without a third-party file.
//! An AAC file is made by FFmpeg when it is installed, and the test is skipped otherwise.
#![allow(missing_docs)]

mod common;

use atomik_audio_file::{decode_file, probe_file};
use common::*;

/// Writes bits most significant first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        for i in (0..count).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let bit = ((value >> i) & 1) as u8;
            *self.bytes.last_mut().unwrap() |= bit << (7 - self.used % 8);
            self.used += 1;
        }
    }
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

fn full(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    boxed(kind, &[&[0u8; 4][..], body].concat())
}

/// The packets of `pcm` (planar, 16-bit) as uncompressed ALAC frames of `frame_len` samples.
fn alac_packets(pcm: &[Vec<i16>], frame_len: usize) -> Vec<Vec<u8>> {
    let frames = pcm[0].len();
    let mut packets = Vec::new();
    for start in (0..frames).step_by(frame_len) {
        let n = frame_len.min(frames - start);
        let mut bits = Bits::default();
        bits.put(u32::from(pcm.len() == 2), 3); // a channel pair, or a single channel
        bits.put(0, 4); // instance tag
        bits.put(0, 12); // unused
        bits.put(u32::from(n != frame_len), 1); // partial frame: the length follows
        bits.put(0, 2); // no shifted-out bytes
        bits.put(1, 1); // uncompressed
        if n != frame_len {
            bits.put(n as u32, 32);
        }
        for i in start..start + n {
            for ch in pcm {
                bits.put(u32::from(ch[i] as u16), 16);
            }
        }
        bits.put(7, 3); // the end of the frame
        packets.push(bits.bytes);
    }
    packets
}

/// An M4A file holding `pcm` as uncompressed ALAC frames of `frame_len` samples.
fn alac_file(pcm: &[Vec<i16>], rate: u32, frame_len: usize) -> Vec<u8> {
    let channels = pcm.len();
    let frames = pcm[0].len();
    let packets = alac_packets(pcm, frame_len);
    let mut cookie = Vec::new();
    cookie.extend((frame_len as u32).to_be_bytes());
    cookie.extend([0, 16, 40, 10, 14, channels as u8]);
    cookie.extend(255u16.to_be_bytes());
    cookie.extend(0u32.to_be_bytes());
    cookie.extend(0u32.to_be_bytes());
    cookie.extend(rate.to_be_bytes());
    let mut entry = vec![0u8; 6];
    entry.extend(1u16.to_be_bytes()); // data reference
    entry.extend([0u8; 8]);
    entry.extend((channels as u16).to_be_bytes());
    entry.extend(16u16.to_be_bytes());
    entry.extend([0u8; 4]);
    entry.extend((rate << 16).to_be_bytes());
    entry.extend(full(b"alac", &cookie));
    let mut stsd = 1u32.to_be_bytes().to_vec();
    stsd.extend(boxed(b"alac", &entry));
    let mut runs = vec![((frames / frame_len) as u32, frame_len as u32)];
    if !frames.is_multiple_of(frame_len) {
        runs.push((1, (frames % frame_len) as u32));
    }
    let mut stts = (runs.len() as u32).to_be_bytes().to_vec();
    for (count, delta) in runs {
        stts.extend(count.to_be_bytes());
        stts.extend(delta.to_be_bytes());
    }
    let mut stsc = 1u32.to_be_bytes().to_vec();
    for v in [1u32, packets.len() as u32, 1] {
        stsc.extend(v.to_be_bytes());
    }
    let mut stsz = 0u32.to_be_bytes().to_vec();
    stsz.extend((packets.len() as u32).to_be_bytes());
    for p in &packets {
        stsz.extend((p.len() as u32).to_be_bytes());
    }
    let identity = [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
    let moov = |offset: u32| {
        let stco = [1u32.to_be_bytes(), offset.to_be_bytes()].concat();
        let stbl = boxed(
            b"stbl",
            &[
                full(b"stsd", &stsd),
                full(b"stts", &stts),
                full(b"stsc", &stsc),
                full(b"stsz", &stsz),
                full(b"stco", &stco),
            ]
            .concat(),
        );
        let url = full(b"url ", &[]);
        let dref = full(b"dref", &[&1u32.to_be_bytes()[..], &url[..]].concat());
        let minf = boxed(
            b"minf",
            &[full(b"smhd", &[0u8; 4]), boxed(b"dinf", &dref), stbl].concat(),
        );
        let mut mdhd = vec![0u8; 8];
        mdhd.extend(rate.to_be_bytes());
        mdhd.extend((frames as u32).to_be_bytes());
        mdhd.extend([0x55, 0xC4, 0, 0]);
        let mut hdlr = vec![0u8; 4];
        hdlr.extend(b"soun");
        hdlr.extend([0u8; 12]);
        hdlr.push(0);
        let mdia = boxed(
            b"mdia",
            &[full(b"mdhd", &mdhd), full(b"hdlr", &hdlr), minf].concat(),
        );
        let mut tkhd = vec![0, 0, 0, 3];
        tkhd.extend([0u8; 8]);
        tkhd.extend(1u32.to_be_bytes()); // track id
        tkhd.extend([0u8; 4]);
        tkhd.extend((frames as u32).to_be_bytes());
        tkhd.extend([0u8; 16]);
        tkhd.extend(0x0100u16.to_be_bytes());
        tkhd.extend([0u8; 2]);
        for v in identity {
            tkhd.extend(v.to_be_bytes());
        }
        tkhd.extend([0u8; 8]);
        let trak = boxed(b"trak", &[boxed(b"tkhd", &tkhd), mdia].concat());
        let mut mvhd = vec![0u8; 8];
        mvhd.extend(rate.to_be_bytes());
        mvhd.extend((frames as u32).to_be_bytes());
        mvhd.extend(0x0001_0000u32.to_be_bytes());
        mvhd.extend(0x0100u16.to_be_bytes());
        mvhd.extend([0u8; 10]);
        for v in identity {
            mvhd.extend(v.to_be_bytes());
        }
        mvhd.extend([0u8; 24]);
        mvhd.extend(2u32.to_be_bytes());
        boxed(b"moov", &[full(b"mvhd", &mvhd), trak].concat())
    };
    let ftyp = boxed(
        b"ftyp",
        &[&b"M4A "[..], &[0u8; 4], b"M4A ", b"isom"].concat(),
    );
    // The chunk offset is the place of the first packet: after the two boxes and the mdat header.
    let offset = (ftyp.len() + moov(0).len() + 8) as u32;
    [ftyp, moov(offset), boxed(b"mdat", &packets.concat())].concat()
}

#[test]
fn an_alac_m4a_file_decodes_to_the_samples_it_holds() {
    for stereo in [true, false] {
        let pcm = source_pcm(stereo);
        let dir = tmp_dir(if stereo { "m4a-stereo" } else { "m4a-mono" });
        let path = dir.join("a.m4a");
        // 4410 frames in frames of 1024: four whole ones and a partial one.
        std::fs::write(&path, alac_file(&pcm, RATE, 1024)).unwrap();
        let info = probe_file(&path).unwrap();
        assert_eq!(info.sample_rate, RATE);
        assert_eq!(usize::from(info.channels), pcm.len());
        let d = decode_file(&path).unwrap();
        assert_eq!(d.sample_rate, RATE);
        assert_eq!(d.channel_count(), pcm.len());
        assert_eq!(d.frames(), FRAMES);
        for (got, want) in d.channels.iter().zip(&pcm) {
            for (g, w) in got.iter().zip(want) {
                assert_eq!(g.to_bits(), (f32::from(*w) / 32_768.0).to_bits());
            }
        }
    }
}

#[test]
fn a_cut_or_damaged_m4a_file_is_an_error_not_a_panic() {
    let pcm = source_pcm(true);
    let bytes = alac_file(&pcm, RATE, 1024);
    let dir = tmp_dir("m4a-damaged");
    for (i, cut) in [0usize, 7, 40, bytes.len() / 3, bytes.len() - 5]
        .into_iter()
        .enumerate()
    {
        let path = dir.join(format!("cut{i}.m4a"));
        std::fs::write(&path, &bytes[..cut]).unwrap();
        let _ = decode_file(&path);
    }
    let mut flipped = bytes;
    for i in (60..flipped.len()).step_by(97) {
        flipped[i] ^= 0x5A;
    }
    let path = dir.join("flipped.m4a");
    std::fs::write(&path, flipped).unwrap();
    let _ = decode_file(&path);
}

#[test]
fn an_aac_m4a_file_made_by_ffmpeg_decodes_when_ffmpeg_is_installed() {
    let Ok(version) = std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
    else {
        eprintln!("ffmpeg is not installed: the AAC file is not made, the test is skipped");
        return;
    };
    if !version.status.success() {
        return;
    }
    let dir = tmp_dir("m4a-aac");
    let wav = dir.join("a.wav");
    std::fs::copy(fixture("stereo_wav16.wav"), &wav).unwrap();
    let out = dir.join("a.m4a");
    let made = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "aac", "-b:a", "128k"])
        .arg(&out)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("this ffmpeg cannot write AAC: the test is skipped");
        return;
    }
    let d = decode_file(&out).unwrap();
    assert_eq!(d.sample_rate, RATE);
    assert_eq!(d.channel_count(), 2);
    // The encoder's priming adds up to two codec frames of padding.
    assert!(
        d.frames() >= FRAMES && d.frames() <= FRAMES + 4096,
        "{}",
        d.frames()
    );
}
