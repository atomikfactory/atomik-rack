//! Pictures of the skinned panels for a human to look at. Not a test of anything: run with
//! `ATOMIK_SKIN_SHOTS=<folder> cargo test -p atomik-ui --test skin_shots -- --ignored`.

mod support;

use atomik_model::{Lane, RackDoc};
use atomik_ui::kurbo::Affine;
use atomik_ui::{Canvas, RackView, SkinId, TextEngine};
use std::path::{Path, PathBuf};
use support::cpu::CpuCanvas;
use support::drum::drum_doc_with;
use support::skin::*;
use support::*;

fn shoot(dir: &Path, name: &str, v: &mut RackView, doc: &RackDoc, id: &str, scale: f64) {
    let reg = registry();
    let mut text = TextEngine::new();
    v.sync(doc, &reg);
    let r = v.device_rect(&key(id)).expect("device");
    let a = v.rack_to_view(r.origin());
    let (w, h) = (r.width() * v.zoom(), r.height() * v.zoom());
    let mut c = CpuCanvas::new((w * scale) as u16, (h * scale) as u16, &mut text);
    c.push_transform(Affine::scale(scale) * Affine::translate(-a.to_vec2()));
    v.paint(&mut c, doc, &reg);
    c.pop_transform();
    let pixels = c.finish();
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(file),
        u32::from(pixels.width()),
        u32::from(pixels.height()),
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(pixels.data_as_u8_slice())
        .unwrap();
}

#[test]
#[ignore = "writes pictures; see the module doc"]
fn render_skin_shots() {
    let dir = PathBuf::from(std::env::var("ATOMIK_SKIN_SHOTS").expect("ATOMIK_SKIN_SHOTS"));
    for (id, doc) in [bass(), organ(), drums()] {
        for (tag, skin) in [("std", None), ("hw", Some(SkinId::Hardware))] {
            for scale in [1.0, 3.0] {
                let mut v = view(&doc, &registry());
                v.force_skin(skin);
                shoot(
                    &dir,
                    &format!("{id}-{tag}-{scale}x"),
                    &mut v,
                    &doc,
                    id,
                    scale,
                );
            }
        }
        let mut v = view(&doc, &registry());
        v.force_skin(Some(SkinId::Hardware));
        let mut folded = doc.clone();
        folded.devices[0].folded = true;
        shoot(
            &dir,
            &format!("{id}-hw-folded-2x"),
            &mut v,
            &folded,
            id,
            2.0,
        );
        if SkinId::Synthwave.fits(&doc.devices[0].type_id) {
            v.force_skin(Some(SkinId::Synthwave));
            let name = format!("{id}-synthwave-folded-2x");
            shoot(&dir, &name, &mut v, &folded, id, 2.0);
            for scale in [1.0, 3.0] {
                let mut v = view(&doc, &registry());
                v.force_skin(Some(SkinId::Synthwave));
                let name = format!("{id}-synthwave-{scale}x");
                shoot(&dir, &name, &mut v, &doc, id, scale);
            }
        }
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
    shoot(&dir, "organ-hw-marks-2x", &mut v, &doc, id, 2.0);
    // The CPU figure written on the plate by the rack, unfolded and folded.
    let loads = std::collections::BTreeMap::from([(key(id), 31.0)]);
    v.set_cpu_loads(Some(&loads));
    shoot(&dir, "organ-hw-cpu-2x", &mut v, &doc, id, 2.0);

    let doc = single(drum_doc_with(None), "drums");
    let mut v = view(&doc, &registry());
    v.force_skin(Some(SkinId::Hardware));
    v.set_device_meter_values(&key("drums"), &[0.0; 32]);
    let mut meters = [0.0; 32];
    meters[1] = 1.0;
    meters[17] = 1.0;
    v.set_device_meter_values(&key("drums"), &meters);
    shoot(&dir, "drums-hw-empty-2x", &mut v, &doc, "drums", 2.0);
}
