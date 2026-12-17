//! Small files for tests, built in code: a zip, a WAV and a DAWproject song. The song files of
//! other DAWs are not in the repository (they are made in those programs), so the readers' tests
//! and the app's import tests build theirs here.

use crate::dawproject::DawProjectFile;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A zip archive of `files` (name, contents), every entry stored.
pub fn stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut dir = Vec::new();
    for (name, data) in files {
        let at = out.len() as u32;
        let crc = crc32(data);
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        dir.extend_from_slice(b"PK\x01\x02");
        dir.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        dir.extend_from_slice(&crc.to_le_bytes());
        dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        dir.extend_from_slice(&(name.len() as u16).to_le_bytes());
        dir.extend_from_slice(&[0; 12]);
        dir.extend_from_slice(&at.to_le_bytes());
        dir.extend_from_slice(name.as_bytes());
    }
    let dir_at = out.len() as u32;
    out.extend_from_slice(&dir);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
    out.extend_from_slice(&dir_at.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

/// A mono 16-bit WAV file of `frames` frames of a quiet sine at `rate` Hz.
pub fn tiny_wav(frames: u32, rate: u32) -> Vec<u8> {
    let data_len = frames * 2;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..frames {
        let s = (f64::from(i) * 440.0 * std::f64::consts::TAU / f64::from(rate)).sin();
        out.extend_from_slice(&((s * 8000.0) as i16).to_le_bytes());
    }
    out
}

/// The VST3 class id of the sample song's lead plugin.
pub const SAMPLE_CLASS: &str = "56534558667350736572756d20320000";

/// A DAWproject file with `project.xml` `xml` and the other files `files`.
pub fn dawproject(xml: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut all: Vec<(&str, &[u8])> = vec![
        ("metadata.xml", b"<MetaData/>".as_slice()),
        ("project.xml", xml.as_bytes()),
    ];
    all.extend_from_slice(files);
    stored_zip(&all)
}

/// A song in the shape Bitwig Studio writes: tempo 120 then a ramp to 140 and a step to 100, a
/// 3/4 change, a VST3 "Lead" with a state file and a two-clip note track (the second looped), a
/// "Pads" track on a built-in device the importer cannot know, and a "Drums" audio track whose
/// clip plays an embedded WAV through a warp (the file is 0.5 s at 48 kHz, played at 120 BPM:
/// one beat).
pub fn sample_dawproject() -> Vec<u8> {
    let xml = format!(
        r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project version="1.0">
  <Application name="Bitwig Studio" version="5.0"/>
  <Transport>
    <Tempo max="666" min="20" unit="bpm" value="120" id="id0" name="Tempo"/>
    <TimeSignature denominator="4" numerator="4" id="id1"/>
  </Transport>
  <Structure>
    <Track contentType="notes" loaded="true" id="t1" name="Lead" color="#a2eabf">
      <Channel audioChannels="2" role="regular" solo="false" id="c1">
        <Devices>
          <Vst3Plugin deviceID="{SAMPLE_CLASS}" deviceName="Serum 2" deviceRole="instrument" loaded="true" id="d1" name="Serum 2">
            <State path="plugins/lead.vstpreset"/>
          </Vst3Plugin>
          <BuiltinDevice deviceName="Reverb" deviceRole="audioFX" id="d2"/>
        </Devices>
        <Mute value="false" id="m1" name="Mute"/>
        <Volume max="2" min="0" unit="linear" value="0.8" id="v1" name="Volume"/>
      </Channel>
    </Track>
    <Track contentType="notes" loaded="true" id="t2" name="Pads">
      <Channel audioChannels="2" role="regular" solo="false" id="c2">
        <Devices>
          <BuiltinDevice deviceName="Polymer" deviceRole="instrument" id="d3"/>
        </Devices>
      </Channel>
    </Track>
    <Track contentType="audio" loaded="true" id="t3" name="Drums">
      <Channel audioChannels="2" role="regular" solo="false" id="c3"/>
    </Track>
    <Track contentType="audio notes" loaded="true" id="t4" name="Master">
      <Channel audioChannels="2" role="master" solo="false" id="c4"/>
    </Track>
  </Structure>
  <Arrangement id="a1">
    <TempoAutomation unit="bpm" timeUnit="beats">
      <RealPoint time="0" value="120" interpolation="hold"/>
      <RealPoint time="8" value="120" interpolation="linear"/>
      <RealPoint time="16" value="140" interpolation="hold"/>
      <RealPoint time="24" value="100" interpolation="hold"/>
    </TempoAutomation>
    <TimeSignatureAutomation>
      <TimeSignaturePoint time="0" numerator="4" denominator="4"/>
      <TimeSignaturePoint time="28" numerator="3" denominator="4"/>
    </TimeSignatureAutomation>
    <Lanes timeUnit="beats" id="l0">
      <Lanes track="t1" id="l1">
        <Clips id="k1">
          <Clip time="0" duration="8" playStart="0">
            <Notes id="n1">
              <Note time="0" duration="1" channel="0" key="60" vel="0.5" rel="0.5"/>
              <Note time="1" duration="1" channel="0" key="64" vel="1" rel="1"/>
              <Note time="4" duration="2" channel="0" key="67" vel="0.25" rel="0.25"/>
            </Notes>
          </Clip>
          <Clip time="8" duration="8" playStart="0" loopStart="0" loopEnd="2">
            <Notes id="n2">
              <Note time="0" duration="1" channel="0" key="72" vel="0.8" rel="0.8"/>
            </Notes>
          </Clip>
        </Clips>
      </Lanes>
      <Lanes track="t2" id="l2">
        <Clips id="k2">
          <Clip time="4" duration="4" playStart="0">
            <Notes id="n3">
              <Note time="0" duration="4" channel="0" key="48" vel="0.7" rel="0.7"/>
            </Notes>
          </Clip>
        </Clips>
      </Lanes>
      <Lanes track="t3" id="l3">
        <Clips id="k3">
          <Clip time="4" duration="2" playStart="0" loopStart="0" loopEnd="2" fadeTimeUnit="beats" fadeInTime="0" fadeOutTime="0" name="Loop">
            <Clips id="k4">
              <Clip time="0" duration="2" contentTimeUnit="beats" playStart="0">
                <Warps contentTimeUnit="seconds" timeUnit="beats" id="w1">
                  <Audio algorithm="stretch" channels="1" duration="0.5" sampleRate="48000" id="au1">
                    <File path="audio/loop.wav"/>
                  </Audio>
                  <Warp time="0" contentTime="0"/>
                  <Warp time="1" contentTime="0.5"/>
                </Warps>
              </Clip>
            </Clips>
          </Clip>
        </Clips>
      </Lanes>
    </Lanes>
  </Arrangement>
  <Scenes/>
</Project>"##
    );
    dawproject(
        &xml,
        &[
            (
                "plugins/lead.vstpreset",
                b"VST3 not a real preset".as_slice(),
            ),
            ("audio/loop.wav", &tiny_wav(24_000, 48_000)),
        ],
    )
}

/// Reads the sample song (a check that the sample parses, for tests of the readers' callers).
///
/// # Panics
/// When the sample does not read: a bug in this crate.
pub fn sample_song() -> crate::reason::Song {
    DawProjectFile::from_reader(
        std::io::Cursor::new(sample_dawproject()),
        None,
        Default::default(),
    )
    .expect("the sample song reads")
    .song
}
