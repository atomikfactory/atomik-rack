//! Pictures of the skinned panels for a human to look at. Not a test of anything: run with
//! `ATOMIK_SKIN_SHOTS=<folder> cargo test -p atomik-ui --test skin_shots -- --ignored`.
//!
//! `ATOMIK_SKIN_INSTRUMENT` keeps one instrument (`poly`, `bass`, `dual`, `semi`, `wavetable`,
//! `fm`, `fm6`, `grain`, `graintable`, `organ`, `plucked`, `physical`, `sampler`, `drums`,
//! `slicer`) and `ATOMIK_SKIN` one skin id (or `std`); both take a comma-separated list. For
//! every instrument and skin: `<instrument>-<skin>-1x.png`, `-3x.png` and `-folded-2x.png`; for
//! every instrument, `<instrument>-sheet.png` with the standard panel over its three skins.

mod support;

use atomik_model::{Lane, RackDoc};
use atomik_ui::kurbo::Affine;
use atomik_ui::skin::skins_for;
use atomik_ui::{Canvas, RackView, SkinId, TextEngine};
use std::path::{Path, PathBuf};
use support::cpu::CpuCanvas;
use support::drum::drum_doc_with;
use support::skin::*;
use support::*;

/// A rendered panel: its size in pixels and its RGBA bytes.
struct Picture {
    width: u16,
    height: u16,
    bytes: Vec<u8>,
}

impl Picture {
    fn save(&self, dir: &Path, name: &str) {
        let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(
            std::io::BufWriter::new(file),
            u32::from(self.width),
            u32::from(self.height),
        );
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&self.bytes)
            .unwrap();
    }
}

fn render(v: &mut RackView, doc: &RackDoc, id: &str, scale: f64) -> Picture {
    let reg = registry();
    let mut text = TextEngine::new();
    v.sync(doc, &reg);
    let r = v.device_rect(&key(id)).expect("device");
    let a = v.rack_to_view(r.origin());
    let (w, h) = (r.width() * v.zoom(), r.height() * v.zoom());
    let (width, height) = ((w * scale) as u16, (h * scale) as u16);
    let mut c = CpuCanvas::new(width, height, &mut text);
    c.push_transform(Affine::scale(scale) * Affine::translate(-a.to_vec2()));
    v.paint(&mut c, doc, &reg);
    c.pop_transform();
    let pixels = c.finish();
    Picture {
        width,
        height,
        bytes: pixels.data_as_u8_slice().to_vec(),
    }
}

fn dressed(doc: &RackDoc, skin: Option<SkinId>) -> RackView {
    let mut v = view(doc, &registry());
    feed(&mut v);
    v.force_skin(skin);
    v
}

/// The pictures of one width stacked with a gap between them.
fn stack(pictures: &[Picture]) -> Picture {
    const GAP: usize = 8;
    let width = pictures.iter().map(|p| p.width).max().unwrap_or(1);
    let row = usize::from(width) * 4;
    let mut bytes = Vec::new();
    for (i, p) in pictures.iter().enumerate() {
        if i > 0 {
            bytes.extend(std::iter::repeat_n(0, row * GAP));
        }
        for line in p.bytes.chunks_exact(usize::from(p.width) * 4) {
            bytes.extend_from_slice(line);
            bytes.extend(std::iter::repeat_n(0, row - line.len()));
        }
    }
    Picture {
        width,
        height: (bytes.len() / row) as u16,
        bytes,
    }
}

/// Whether the list in the variable `name` keeps `value` (everything when it is not set).
fn wanted(name: &str, value: &str) -> bool {
    std::env::var(name).map_or(true, |list| list.split(',').any(|v| v.trim() == value))
}

#[test]
#[ignore = "writes pictures; see the module doc"]
fn render_skin_shots() {
    let dir = PathBuf::from(std::env::var("ATOMIK_SKIN_SHOTS").expect("ATOMIK_SKIN_SHOTS"));
    std::fs::create_dir_all(&dir).unwrap();
    for (id, doc) in instruments() {
        if !wanted("ATOMIK_SKIN_INSTRUMENT", id) {
            continue;
        }
        let mut folded = doc.clone();
        folded.devices[0].folded = true;
        let skins: Vec<_> = std::iter::once(None)
            .chain(skins_for(&doc.devices[0].type_id).map(Some))
            .collect();
        let mut sheet = Vec::new();
        for skin in skins {
            let tag = skin.map_or("std", SkinId::id);
            // The sheet always has all four.
            sheet.push(render(&mut dressed(&doc, skin), &doc, id, 1.0));
            if !wanted("ATOMIK_SKIN", tag) {
                continue;
            }
            for scale in [1.0, 3.0] {
                let name = format!("{id}-{tag}-{scale}x");
                render(&mut dressed(&doc, skin), &doc, id, scale).save(&dir, &name);
            }
            let name = format!("{id}-{tag}-folded-2x");
            render(&mut dressed(&doc, skin), &folded, id, 2.0).save(&dir, &name);
        }
        stack(&sheet).save(&dir, &format!("{id}-sheet"));
    }
}

/// The marks a panel can carry: the user's colour, automated controls, empty and struck pads.
#[test]
#[ignore = "writes pictures; see the module doc"]
fn render_skin_extras() {
    let dir = PathBuf::from(std::env::var("ATOMIK_SKIN_SHOTS").expect("ATOMIK_SKIN_SHOTS"));
    let (id, mut doc) = organ();
    doc.devices[0].color = Some([0x2e, 0x7d, 0xd1]);
    let track = support::song::track(
        "organ",
        vec![
            Lane::automation("drawbar.8"),
            Lane::automation("out.level"),
            Lane::automation("perc.mode"),
        ],
    );
    doc.song_mut().tracks = vec![track];
    let mut v = view(&doc, &registry());
    v.force_skin(Some(SkinId::Hardware));
    render(&mut v, &doc, id, 2.0).save(&dir, "organ-hw-marks-2x");
    // The CPU figure written on the plate by the rack, unfolded and folded.
    let loads = std::collections::BTreeMap::from([(key(id), 31.0)]);
    v.set_cpu_loads(Some(&loads));
    render(&mut v, &doc, id, 2.0).save(&dir, "organ-hw-cpu-2x");

    let doc = single(drum_doc_with(None), "drums");
    let mut v = view(&doc, &registry());
    v.force_skin(Some(SkinId::Hardware));
    v.set_device_meter_values(&key("drums"), &[0.0; 32]);
    let mut meters = [0.0; 32];
    meters[1] = 1.0;
    meters[17] = 1.0;
    v.set_device_meter_values(&key("drums"), &meters);
    render(&mut v, &doc, "drums", 2.0).save(&dir, "drums-hw-empty-2x");
}
