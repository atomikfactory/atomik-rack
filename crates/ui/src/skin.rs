//! Optional skins of a device's front panel.
//!
//! A skin changes how a panel is drawn, never where its controls are: the layout, the hit areas,
//! the parameters and the sound are the same with and without it. Everything is drawn with vector
//! shapes, so a skin stays sharp at every zoom. A device names its skin by the text id of a
//! [`SkinId`]; an empty text is the standard panel.
//!
//! A skinned front panel is painted with a theme of its own ([`panel_theme`]): the colour tokens
//! are replaced so every painter stays legible without knowing about skins, and [`Theme::skin`]
//! carries the few differences of shape ([`PanelStyle`]), drawn by `skin_paint`. The back panel
//! and the rack around it keep the user's theme.

use crate::theme::Theme;
use vello::peniko::Color;

/// A skin a device can wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkinId {
    /// The instrument as a piece of gear of its own: painted metal, wood ends, skirted knobs and
    /// printed lettering.
    Hardware,
    /// An original mid-80s night drive: indigo to violet, a striped sun over a neon grid, pink
    /// and cyan lettering. A panel skin, unrelated to the app's Synthwave theme.
    Synthwave,
}

/// The device types that have the Hardware skin.
const HARDWARE_TYPES: [&str; 3] = ["atomik.mono-bass", "atomik.organ", "atomik.drum-machine"];
/// The device types that have the Synthwave skin.
const SYNTHWAVE_TYPES: [&str; 1] = ["atomik.mono-bass"];

impl SkinId {
    /// Every skin, in menu order.
    pub const ALL: [SkinId; 2] = [SkinId::Hardware, SkinId::Synthwave];

    /// The id a project or a setting stores.
    pub fn id(self) -> &'static str {
        match self {
            SkinId::Hardware => "hardware",
            SkinId::Synthwave => "synthwave",
        }
    }

    /// The name a menu shows (English; translated where it is drawn).
    pub fn label(self) -> &'static str {
        match self {
            SkinId::Hardware => "Hardware",
            SkinId::Synthwave => "Synthwave",
        }
    }

    /// The skin of a stored id; `None` for the standard panel (empty) and for an id this version
    /// does not know, which draws as the standard panel and is kept in the song.
    pub fn from_id(id: &str) -> Option<SkinId> {
        SkinId::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The device types that have this skin.
    pub(crate) fn types(self) -> &'static [&'static str] {
        match self {
            SkinId::Hardware => &HARDWARE_TYPES,
            SkinId::Synthwave => &SYNTHWAVE_TYPES,
        }
    }

    /// Whether the device type has this skin.
    pub fn fits(self, type_id: &str) -> bool {
        self.types().contains(&type_id)
    }

    /// The skin a device of `type_id` draws with for a stored id.
    pub fn resolve(id: &str, type_id: &str) -> Option<SkinId> {
        SkinId::from_id(id).filter(|s| s.fits(type_id))
    }
}

/// The skins a device type can wear, in menu order (empty for a type with only the standard panel).
pub fn skins_for(type_id: &str) -> impl Iterator<Item = SkinId> + '_ {
    SkinId::ALL.into_iter().filter(move |s| s.fits(type_id))
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// The rack ears of a skinned panel (the screws are always drawn over them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ears {
    /// Wooden ends.
    Wood,
    /// Metal, in the theme's ear colour.
    Metal,
    /// Dark metal with a thin lit edge of this colour.
    Neon(Color),
}

/// What is painted on the body of a skinned panel, over its gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Surface {
    /// Brushed metal.
    Brushed,
    /// A soft sheen on lacquer.
    Lacquer,
    /// A band of colour along the top.
    Band(Color),
    /// A striped sun over a perspective grid in the name column.
    NightDrive {
        /// The colour of the horizon and the grid.
        horizon: Color,
        /// The sun, top and bottom.
        sun: [Color; 2],
    },
}

/// The lettering of the name and the section titles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lettering {
    /// Printed in the text colour with a plain rule.
    Printed,
    /// A slanted name with an offset shadow, coloured titles with a rule fading between two
    /// colours.
    Neon {
        /// Section titles and the caption under the name.
        title: Color,
        /// The shadow of the name and the start of the rules (their end is the title colour).
        shadow: Color,
    },
}

/// The knobs and faders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knobs {
    /// Black skirt, fluted grip and metal cap inside printed ticks.
    Skirted,
    /// A dark body with a chrome rim inside a lit value arc.
    Rimmed,
}

/// The surround of a display window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Windows {
    /// A metal bezel.
    Bezel,
    /// A thin line of this colour.
    Outline(Color),
}

/// What a skin changes besides the colour tokens of the theme: which shape each part takes.
/// A new skin is a new set of parts and tokens in [`panel_theme`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelStyle {
    /// Rack ears.
    pub ears: Ears,
    /// Body.
    pub surface: Surface,
    /// Name and section titles.
    pub lettering: Lettering,
    /// Knobs and faders.
    pub knobs: Knobs,
    /// Display windows.
    pub windows: Windows,
    /// The bar of the name plate and the status lamp: the device's own colour, else the accent.
    pub bar: Color,
    /// Type in a display window.
    pub lcd_text: Color,
    /// Secondary type in a display window.
    pub lcd_muted: Color,
    /// Type on a push button.
    pub button_text: Color,
}

/// The theme and the accent a front panel of `type_id` wearing `skin` is painted with; `None`
/// when the type does not have the skin. It is built from the dark theme whatever theme the user
/// picked, so a skin looks the same under all of them. `color` is the device's own accent colour.
pub fn panel_theme(skin: SkinId, type_id: &str, color: Option<[u8; 3]>) -> Option<(Theme, Color)> {
    if !skin.fits(type_id) {
        return None;
    }
    let (mut t, accent, mut style) = match skin {
        SkinId::Hardware => hardware(type_id),
        SkinId::Synthwave => synthwave(),
    };
    style.bar = color.map_or(accent, |[r, g, b]| rgb(r, g, b));
    t.skin = Some(style);
    Some((t, accent))
}

/// The tokens, the accent and the parts of the Hardware skin of `type_id`.
fn hardware(type_id: &str) -> (Theme, Color, PanelStyle) {
    let bass = type_id == "atomik.mono-bass";
    let organ = type_id == "atomik.organ";
    let light = bass || organ;
    let (top, bottom, text, muted, ear, accent) = if bass {
        (
            rgb(0xcf, 0xd2, 0xd4),
            rgb(0xac, 0xb0, 0xb3),
            rgb(0x14, 0x15, 0x17),
            rgb(0x24, 0x26, 0x29),
            rgb(0x6d, 0x35, 0x17),
            rgb(0xa8, 0x24, 0x14),
        )
    } else if organ {
        (
            rgb(0xf0, 0xe5, 0xc9),
            rgb(0xdc, 0xcb, 0xa4),
            rgb(0x2b, 0x1a, 0x10),
            rgb(0x45, 0x30, 0x1f),
            rgb(0x6d, 0x35, 0x17),
            rgb(0x8c, 0x1f, 0x1a),
        )
    } else {
        (
            rgb(0x42, 0x45, 0x47),
            rgb(0x30, 0x33, 0x35),
            rgb(0xf6, 0xf1, 0xe6),
            rgb(0xdc, 0xd6, 0xca),
            rgb(0x2a, 0x2c, 0x2e),
            rgb(0xff, 0x8c, 0x42),
        )
    };
    let mut t = skin_base(top, bottom, text, muted, ear);
    t.plate = if light { top } else { bottom };
    t.screw_light = rgb(0xe4, 0xe5, 0xe6);
    t.screw_dark = rgb(0x6a, 0x6e, 0x72);
    t.bevel_light = Color::from_rgba8(255, 255, 255, if light { 190 } else { 50 });
    t.knob_top = rgb(0x3a, 0x3c, 0x40);
    t.knob_bottom = rgb(0x12, 0x13, 0x15);
    t.knob_track = rgb(0x1b, 0x17, 0x14);
    t.led_off = rgb(0x7a, 0x33, 0x28);
    t.lcd = rgb(0x17, 0x13, 0x10);
    t.button = rgb(0x26, 0x24, 0x22);
    if light {
        t.ink = rgb(0x14, 0x12, 0x10);
        t.dark = false;
        // The same meanings, deep enough to read on a light panel.
        t.warning = rgb(0x5c, 0x31, 0x00);
        t.cable_cv = rgb(0x06, 0x55, 0x8c);
    }
    t.name_size = 15.0;
    let style = PanelStyle {
        ears: if light { Ears::Wood } else { Ears::Metal },
        surface: if bass {
            Surface::Brushed
        } else if organ {
            Surface::Lacquer
        } else {
            Surface::Band(rgb(0xff, 0x7d, 0x2e))
        },
        lettering: Lettering::Printed,
        knobs: Knobs::Skirted,
        windows: Windows::Bezel,
        bar: accent,
        lcd_text: rgb(0xff, 0xb5, 0x5e),
        lcd_muted: rgb(0xd3, 0x9a, 0x5c),
        button_text: rgb(0xf4, 0xef, 0xe4),
    };
    (t, accent, style)
}

/// The tokens, the accent and the parts of the Synthwave skin: two neon colours, pink and cyan,
/// on indigo to violet.
fn synthwave() -> (Theme, Color, PanelStyle) {
    let pink = rgb(0xff, 0x3d, 0x9a);
    let cyan = rgb(0x45, 0xe4, 0xf0);
    let mut t = skin_base(
        rgb(0x17, 0x11, 0x3a),
        rgb(0x4c, 0x12, 0x52),
        rgb(0xf6, 0xf0, 0xff),
        rgb(0xd6, 0xca, 0xf2),
        rgb(0x0c, 0x09, 0x17),
    );
    t.plate = rgb(0x17, 0x11, 0x3a);
    t.screw_light = rgb(0xb9, 0xb4, 0xd4);
    t.screw_dark = rgb(0x48, 0x42, 0x68);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 46);
    t.knob_top = rgb(0x34, 0x2b, 0x60);
    t.knob_bottom = rgb(0x0e, 0x0a, 0x22);
    t.knob_track = rgb(0x0b, 0x07, 0x1c);
    t.led_off = rgb(0x4a, 0x1f, 0x45);
    t.lcd = rgb(0x07, 0x04, 0x0f);
    t.button = rgb(0x14, 0x0c, 0x2a);
    // Wider, so the name carries the panel.
    t.name_size = 18.0;
    let style = PanelStyle {
        ears: Ears::Neon(pink),
        surface: Surface::NightDrive {
            horizon: pink,
            sun: [rgb(0xff, 0xd4, 0x4a), rgb(0xff, 0x2f, 0x8e)],
        },
        lettering: Lettering::Neon {
            title: cyan,
            shadow: pink,
        },
        knobs: Knobs::Rimmed,
        windows: Windows::Outline(pink),
        bar: pink,
        lcd_text: cyan,
        lcd_muted: rgb(0x52, 0xbd, 0xca),
        button_text: rgb(0xe9, 0xfb, 0xff),
    };
    (t, pink, style)
}

/// The dark theme with the colours every skin sets.
fn skin_base(top: Color, bottom: Color, text: Color, muted: Color, ear: Color) -> Theme {
    let mut t = Theme::dark();
    t.panel_top = top;
    t.panel_bottom = bottom;
    t.text = text;
    t.text_muted = muted;
    t.section_line = muted.with_alpha(0.75);
    t.ear = ear;
    t.bevel_dark = Color::from_rgba8(0, 0, 0, 130);
    t.knob_pointer = rgb(0xff, 0xff, 0xff);
    t.ink = Color::WHITE;
    t.on_accent = top;
    t.dim = bottom.with_alpha(0.7);
    t.dark = true;
    // Printed labels are bold, so a little smaller to keep the same room.
    t.label_size = 8.0;
    t
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::theme::mix;

    /// The WCAG contrast ratio of two opaque colours.
    pub(crate) fn contrast(a: Color, b: Color) -> f64 {
        let lum = |c: Color| {
            let [r, g, b, _] = c.components.map(|v| {
                let v = f64::from(v);
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        x.max(y) / x.min(y)
    }

    pub(crate) fn skinned_themes() -> impl Iterator<Item = (&'static str, Theme, Color)> {
        SkinId::ALL.into_iter().flat_map(|skin| {
            skin.types().iter().map(move |t| {
                let (theme, accent) = panel_theme(skin, t, None).expect("skinned");
                (*t, theme, accent)
            })
        })
    }

    #[test]
    fn every_text_of_a_skin_reads_on_the_surface_it_is_written_on() {
        for (id, t, accent) in skinned_themes() {
            let style = t.skin.expect("style");
            let check = |name: &str, ink: Color, surface: Color| {
                let c = contrast(ink, surface);
                assert!(c >= 4.5, "{id}: {name} is {c:.2}");
            };
            // The body gradient, and on brushed metal the darkest and lightest stroke over it.
            let mut surfaces = vec![t.panel_top, t.panel_bottom];
            if style.surface == Surface::Brushed {
                surfaces.push(mix(t.panel_bottom, Color::BLACK, 0.07));
                surfaces.push(mix(t.panel_top, Color::WHITE, 0.2));
            }
            for surface in surfaces {
                check("text", t.text, surface);
                check("muted text", t.text_muted, surface);
            }
            // A linear gradient between two colours is lightest at one of its ends.
            for surface in [t.panel_top, t.panel_bottom] {
                check("warning", t.warning, surface);
                if let Lettering::Neon { title, .. } = style.lettering {
                    check("title", title, surface);
                }
            }
            check("display text", style.lcd_text, t.lcd);
            check("display secondary text", style.lcd_muted, t.lcd);
            check("button text", style.button_text, t.button);
            check(
                "button text on its highlight",
                style.button_text,
                mix(t.button, Color::WHITE, 0.08),
            );
            check("macro tag", t.plate, accent);
            check("group chip", t.on_accent, t.text_muted);
        }
    }

    #[test]
    fn only_the_types_with_the_skin_get_a_theme() {
        assert!(panel_theme(SkinId::Hardware, "atomik.reverb", None).is_none());
        assert!(panel_theme(SkinId::Synthwave, "atomik.organ", None).is_none());
        let bass: Vec<_> = skins_for("atomik.mono-bass").map(SkinId::id).collect();
        assert_eq!(bass, ["hardware", "synthwave"]);
    }

    #[test]
    fn a_stored_id_resolves_only_on_a_type_that_has_the_skin() {
        for s in SkinId::ALL {
            assert_eq!(SkinId::from_id(s.id()), Some(s));
        }
        let hw = Some(SkinId::Hardware);
        assert_eq!(SkinId::resolve("hardware", "atomik.organ"), hw);
        assert_eq!(SkinId::resolve("hardware", "atomik.reverb"), None);
        assert_eq!(SkinId::resolve("", "atomik.organ"), None);
        assert_eq!(SkinId::resolve("from-the-future", "atomik.organ"), None);
        assert_eq!(skins_for("atomik.reverb").count(), 0);
    }
}
