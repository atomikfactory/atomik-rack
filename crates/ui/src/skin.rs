//! Optional skins of a device's front panel.
//!
//! A skin changes how a panel is drawn, never where its controls are: the layout, the hit areas,
//! the parameters and the sound are the same with and without it. Everything is drawn with vector
//! shapes, so a skin stays sharp at every zoom. A device names its skin by the text id of a
//! [`SkinId`]; an empty text is the standard panel.
//!
//! A skinned front panel is painted with a theme of its own ([`panel_theme`]): the colour tokens
//! are replaced so every painter stays legible without knowing about skins, and [`Theme::skin`]
//! carries the differences of shape ([`PanelStyle`]), drawn by `skin_paint`. The back panel and
//! the rack around it keep the user's theme.
//!
//! Each instrument and effect has its own module under `skins/` with the palette, the style and the picture
//! of each of its skins. A part the shared toolkit does not draw is a function of that module,
//! given to the style as a hook (`Surface::Custom`, `Knobs::Custom`, `PanelStyle::picture`, …).

// A style is compared to tell whether a panel has to be recorded again. Two hooks taken for
// equal or for different by the address of their function only cost a wasted or a skipped
// recording of an identical picture.
#![allow(unpredictable_function_pointer_comparisons)]

use crate::autolayout::Section;
use crate::canvas::TextRun;
use crate::display_list::DisplayList;
use crate::skins;
use crate::theme::{self, Theme};
use vello::kurbo::{Point, Rect};
use vello::peniko::Color;

/// Declares [`SkinId`] with its stored ids, menu names and the device types that have each one.
/// The menu order of a type is the order of this table.
macro_rules! skins {
    ($($(#[$doc:meta])* $variant:ident = $id:literal, $label:literal, [$($type:ident),+];)+) => {
        /// A skin a device can wear.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum SkinId {
            $($(#[$doc])* $variant,)+
        }

        impl SkinId {
            /// Every skin, in menu order.
            pub const ALL: [SkinId; [$($id),+].len()] = [$(SkinId::$variant),+];

            /// The id a project or a setting stores.
            pub fn id(self) -> &'static str {
                match self {
                    $(SkinId::$variant => $id,)+
                }
            }

            /// The name a menu shows (English; translated where it is drawn).
            pub fn label(self) -> &'static str {
                match self {
                    $(SkinId::$variant => $label,)+
                }
            }

            /// The device types that have this skin.
            pub(crate) fn types(self) -> &'static [&'static str] {
                match self {
                    $(SkinId::$variant => &[$(skins::$type::TYPE),+],)+
                }
            }
        }

        /// The values of the Set Skin command: the standard panel and every skin id.
        pub(crate) const SKIN_ARGS: &[&str] = &["standard", $($id),+];
        /// The names of those values in the command palette.
        pub(crate) const SKIN_CHOICES: &[(&str, &str)] =
            &[("standard", "Skin: Standard"), $(($id, concat!("Skin: ", $label))),+];
    };
}

skins! {
    /// The device as a piece of gear of its own: no two share a look.
    Hardware = "hardware", "Hardware", [
        poly_synth, mono_bass, dual_layer, semi_modular, wavetable, fm, fm6, granular,
        graintable, organ, plucked, physical, sampler, drum_machine, loop_slicer, auto_filter,
        env_filter, gated_filter, modulation, ensemble, rotary_speaker, vocoder, pitch_shifter,
        reverb, space_reverb, convolver, echo, stereo_delay, pitch_correction,
        headphone_correction, gain_tool, compressor, dynamics, gate, duck, de_esser,
        transient_shaper, clipper, bass_amp, distortion, saturation, character, crusher,
        guitar_amp, mastering, eq, dynamic_eq, stereo_tool, spectrum, phase_meter,
        loudness_meter, tonal_balance, tuner];
    /// Neon on a mid-80s night, with a picture of its own on each device that has it. A panel skin,
    /// unrelated to the app's Synthwave theme.
    Synthwave = "synthwave", "Synthwave", [
        poly_synth, mono_bass, wavetable, fm, drum_machine, loop_slicer, auto_filter,
        gated_filter, modulation, vocoder, echo, stereo_delay, duck, eq, spectrum];
    /// Northern lights over dark mountains.
    Aurora = "aurora", "Aurora", [poly_synth];
    /// Blue to black water, sonar rings and a lantern fish.
    DeepSea = "deep-sea", "Deep Sea", [mono_bass];
    /// Coral and blue print on off-white paper.
    Duotone = "duotone", "Duotone", [dual_layer];
    /// Cut earth layers in ochre, rust and slate.
    Strata = "strata", "Strata", [dual_layer];
    /// A green circuit board with gold traces.
    Circuit = "circuit", "Circuit", [semi_modular];
    /// Cream enamel of a 60s laboratory, with a round gauge.
    Laboratory = "laboratory", "Laboratory", [semi_modular];
    /// Map paper with contour lines.
    Contour = "contour", "Contour", [wavetable];
    /// A black cabinet with chunky pixel art.
    Arcade = "arcade", "Arcade", [fm];
    /// Six linked stars on a night sky.
    Constellation = "constellation", "Constellation", [fm6];
    /// A matte black aviation panel.
    Cockpit = "cockpit", "Cockpit", [fm6];
    /// A warm desert at dusk.
    Dunes = "dunes", "Dunes", [granular];
    /// A particle cloud in violet and rose.
    Nebula = "nebula", "Nebula", [granular];
    /// Ink drops blooming in water on white paper.
    Ink = "ink", "Ink", [graintable];
    /// Slate clouds, rain and one lightning line.
    Storm = "storm", "Storm", [graintable];
    /// Dark stone and a stained-glass window.
    Cathedral = "cathedral", "Cathedral", [organ];
    /// Burgundy velvet, brass and a stage light.
    JazzClub = "jazz-club", "Jazz Club", [organ];
    /// Amber to black burst lacquer.
    Sunburst = "sunburst", "Sunburst", [plucked];
    /// Red and black, an open fan and a lace edge.
    Fiesta = "fiesta", "Fiesta", [plucked];
    /// Pale ice-glass with facets.
    Crystal = "crystal", "Crystal", [physical];
    /// Old bell bronze with a green patina.
    Bronze = "bronze", "Bronze", [physical];
    /// A tape cassette with its reels.
    Cassette = "cassette", "Cassette", [sampler];
    /// A black record with its tone arm.
    Vinyl = "vinyl", "Vinyl", [sampler];
    /// A concrete wall with sprayed shapes.
    Street = "street", "Street", [drum_machine];
    /// Layered cut paper in teal, coral and cream.
    PaperCut = "paper-cut", "Paper Cut", [loop_slicer];
    /// Layered wet leaves, deep greens and an orchid accent.
    Rainforest = "rainforest", "Rainforest", [auto_filter];
    /// Curved stripes of the seventies, brown, orange and cream.
    Funk = "funk", "Funk", [env_filter];
    /// Lime skin, black bands and a red-orange accent.
    TreeFrog = "tree-frog", "Tree Frog", [env_filter];
    /// Slats of blind light on dark grey, in pale ink.
    FilmNoir = "film-noir", "Film Noir", [gated_filter];
    /// Mirrored facets in jewel colours.
    Kaleidoscope = "kaleidoscope", "Kaleidoscope", [modulation];
    /// Milky iridescent bands.
    Opal = "opal", "Opal", [ensemble];
    /// A flock of birds at dusk.
    Murmuration = "murmuration", "Murmuration", [ensemble];
    /// Fairground stripes and bulbs in red and cream.
    Carousel = "carousel", "Carousel", [rotary_speaker];
    /// A spiral cloud in slate and ice blue.
    Cyclone = "cyclone", "Cyclone", [rotary_speaker];
    /// Painted tin-toy plates and rivets, red and sky blue.
    TinRobot = "tin-robot", "Tin Robot", [vocoder];
    /// Isometric steps in three flat tones.
    Staircase = "staircase", "Staircase", [pitch_shifter];
    /// Hot-air balloons in a pale morning sky.
    Balloon = "balloon", "Balloon", [pitch_shifter];
    /// A moon path on still water.
    MoonlitLake = "moonlit-lake", "Moonlit Lake", [reverb];
    /// Rows of columns in warm sandstone.
    Temple = "temple", "Temple", [reverb];
    /// A tilted spiral of stars on indigo.
    Galaxy = "galaxy", "Galaxy", [space_reverb];
    /// Grey dust and domes under a black sky.
    MoonBase = "moon-base", "Moon Base", [space_reverb];
    /// Drafting blue with the white plan of a hall.
    Blueprint = "blueprint", "Blueprint", [convolver];
    /// Stalactites in lantern light.
    Cavern = "cavern", "Cavern", [convolver];
    /// Mountain ridges fading into mist.
    Alpine = "alpine", "Alpine", [echo];
    /// A green table, white lines and an orange ball.
    PingPong = "ping-pong", "Ping Pong", [stereo_delay];
    /// Cream paper, staves and black ink.
    SheetMusic = "sheet-music", "Sheet Music", [pitch_correction];
    /// Emerald and ruby feathers.
    Hummingbird = "hummingbird", "Hummingbird", [pitch_correction];
    /// A sepia engraving of an ear.
    Anatomy = "anatomy", "Anatomy", [headphone_correction];
    /// Quiet blue-white with slow flakes.
    Snowfall = "snowfall", "Snowfall", [headphone_correction];
    /// Mahogany and a brass dial.
    Barometer = "barometer", "Barometer", [gain_tool];
    /// A blackboard with chalk lettering.
    Chalk = "chalk", "Chalk", [gain_tool];
    /// An oil-dark press with pistons and warning red.
    Hydraulic = "hydraulic", "Hydraulic", [compressor];
    /// Folded planes in indigo and white.
    Origami = "origami", "Origami", [compressor];
    /// A round door with bolts, in steel and brass.
    Vault = "vault", "Vault", [dynamics];
    /// Iron scrolls on a dusk green.
    WroughtIron = "wrought-iron", "Wrought Iron", [dynamics];
    /// A portcullis in a stone arch.
    Castle = "castle", "Castle", [gate];
    /// A paper screen with a dark wooden lattice.
    Shoji = "shoji", "Shoji", [gate];
    /// Pale sand and lines of foam.
    Tide = "tide", "Tide", [duck];
    /// Folds of champagne satin.
    Silk = "silk", "Silk", [de_esser];
    /// Emerald scales and a gold eye.
    Serpent = "serpent", "Serpent", [de_esser];
    /// A burst and halftone dots in four flat inks.
    Comic = "comic", "Comic", [transient_shaper];
    /// Dark stone and struck sparks.
    Flint = "flint", "Flint", [transient_shaper];
    /// Cold steel with one clean cut.
    Razor = "razor", "Razor", [clipper];
    /// Flat-topped mesas in orange and plum.
    Canyon = "canyon", "Canyon", [clipper];
    /// White tiles and a deep blue band.
    Subway = "subway", "Subway", [bass_amp];
    /// Bark and heartwood.
    Redwood = "redwood", "Redwood", [bass_amp];
    /// A black slope with molten streams.
    Volcano = "volcano", "Volcano", [distortion];
    /// Torn paper and pins, black and hot pink.
    Punk = "punk", "Punk", [distortion];
    /// Glowing coals.
    Ember = "ember", "Ember", [saturation];
    /// Wet washes on white paper.
    Watercolour = "watercolour", "Watercolour", [saturation];
    /// Valve outlines in warm amber on black.
    TubeGlow = "tube-glow", "Tube Glow", [character];
    /// White stone with grey and gold veins.
    Marble = "marble", "Marble", [character];
    /// Shifted colour bars on black.
    Glitch = "glitch", "Glitch", [crusher];
    /// Small terracotta and blue tiles.
    Mosaic = "mosaic", "Mosaic", [crusher];
    /// Spotlights and haze, black and chrome.
    Stage = "stage", "Stage", [guitar_amp];
    /// Rust, heat and a long road.
    DesertRoad = "desert-road", "Desert Road", [guitar_amp];
    /// A dome and brass on night blue.
    Observatory = "observatory", "Observatory", [mastering];
    /// Black stone with gold veins.
    Onyx = "onyx", "Onyx", [mastering];
    /// Pressed leaves on cream paper.
    Botanical = "botanical", "Botanical", [eq];
    /// Woven threads.
    Loom = "loom", "Loom", [dynamic_eq];
    /// Corals and small fish on teal.
    Reef = "reef", "Reef", [dynamic_eq];
    /// Symmetric wings.
    Butterfly = "butterfly", "Butterfly", [stereo_tool];
    /// Facets and spots of light.
    MirrorBall = "mirror-ball", "Mirror Ball", [stereo_tool];
    /// A cluster of crystals scattering soft patches of light.
    Prism = "prism", "Prism", [spectrum];
    /// Planets on crossed orbits.
    Orbit = "orbit", "Orbit", [phase_meter];
    /// A sea chart and a compass rose.
    Compass = "compass", "Compass", [phase_meter];
    /// A beam over a night sea.
    Lighthouse = "lighthouse", "Lighthouse", [loudness_meter];
    /// Colour blocks and circles of our own design.
    TestCard = "test-card", "Test Card", [loudness_meter];
    /// Cut wood in warm browns.
    TreeRings = "tree-rings", "Tree Rings", [tonal_balance];
    /// Heaps of ground colour.
    SpiceMarket = "spice-market", "Spice Market", [tonal_balance];
    /// Turning stripes, black and white, in amber.
    Strobe = "strobe", "Strobe", [tuner];
    /// A workbench with shavings and spruce.
    Luthier = "luthier", "Luthier", [tuner];
}

impl SkinId {
    /// The skin of a stored id; `None` for the standard panel (empty) and for an id this version
    /// does not know, which draws as the standard panel and is kept in the song.
    pub fn from_id(id: &str) -> Option<SkinId> {
        SkinId::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Whether several devices have the skin, so it can be asked of any new device.
    pub fn shared(self) -> bool {
        self.types().len() > 1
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

/// An opaque colour.
pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// What is painted over the gradient of the body, from the body's rectangle.
pub type SurfaceHook = fn(&mut DisplayList, &Theme, Rect);
/// The picture in the name column, from the area it may use (the drawing is clipped to it).
pub type PictureHook = fn(&mut DisplayList, &Theme, Rect);
/// A rack ear, from its rectangle; `true` for the left one. The screws are drawn over it.
pub type EarHook = fn(&mut DisplayList, &Theme, Rect, bool);
/// A knob: its centre, its normalized value, whether it is bipolar, the accent.
pub type KnobHook = fn(&mut DisplayList, &Theme, Point, f64, bool, Color);
/// A fader: its cell, its normalized value, the accent.
pub type FaderHook = fn(&mut DisplayList, &Theme, Rect, f64, Color);
/// The face of a push button or of a toggle; the lettering and the lamp go over it.
pub type FaceHook = fn(&mut DisplayList, &Theme, Rect);
/// The surround of a display window, from the window's rectangle.
pub type WindowHook = fn(&mut DisplayList, &Theme, Rect);
/// A device's name.
pub type NameHook = fn(&mut DisplayList, &Theme, TextRun);
/// A section title with its rule.
pub type TitleHook = fn(&mut DisplayList, &Theme, &Section);
/// A drum pad.
pub type PadHook = fn(&mut DisplayList, &Theme, Rect, PadState<'_>);
/// An organ drawbar.
pub type DrawbarHook = fn(&mut DisplayList, &Theme, Rect, Drawbar<'_>);

/// What a drum pad shows.
#[derive(Debug, Clone, Copy)]
pub struct PadState<'a> {
    /// The pad, 1 to 16.
    pub pad: u8,
    /// Its sample's name; empty for an empty pad.
    pub name: &'a str,
    /// The pad being edited.
    pub selected: bool,
    /// The flash of a pad just played, 0 to 1.
    pub lit: f32,
}

/// What a drawbar shows.
#[derive(Debug, Clone, Copy)]
pub struct Drawbar<'a> {
    /// Its place in the registration, from 0.
    pub n: usize,
    /// How far it is pulled, 0 to 1.
    pub pos: f64,
    /// The figure written over it.
    pub number: i32,
    /// The footage written under it.
    pub label: &'a str,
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
    /// The instrument's own.
    Custom(EarHook),
}

/// The material painted on the body of a skinned panel, over its gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Surface {
    /// The gradient alone.
    Plain,
    /// Brushed metal.
    Brushed,
    /// A soft sheen on lacquer.
    Lacquer,
    /// A band of colour along the top.
    Band(Color),
    /// Sprayed paint: a fine speckle.
    Painted,
    /// Enamel: a gloss along the top.
    Enamel,
    /// Paper: short fibres.
    Paper,
    /// Glass: slanted reflections.
    Glass,
    /// The instrument's own.
    Custom(SurfaceHook),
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
    /// The instrument's own.
    Custom {
        /// The colour of the caption under the name.
        caption: Color,
        /// Draws the name.
        name: NameHook,
        /// Draws a section title.
        section: TitleHook,
    },
}

/// The knobs, and the look of the faders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Knobs {
    /// Black skirt, fluted grip and metal cap inside printed ticks; black fader caps.
    Skirted,
    /// A dark body with a chrome rim inside a lit value arc; chrome fader caps.
    Rimmed,
    /// The instrument's own.
    Custom(KnobHook),
}

/// The surround of a display window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Windows {
    /// A metal bezel.
    Bezel,
    /// A thin line of this colour.
    Outline(Color),
    /// The instrument's own.
    Custom(WindowHook),
}

/// The colours of what is drawn inside a display window, on the theme's `lcd`: curves,
/// waveforms, algorithm diagrams.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    /// One per data series: the first is the main one (waveforms, the first oscillator, slot or
    /// operator), then the second, and so on to the sixth operator.
    pub series: [Color; 6],
    /// Axis and guide lines.
    pub rule: Color,
}

/// What a skin changes besides the colour tokens of the theme: which shape each part takes.
/// A new skin is a set of parts and tokens in its instrument's module.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelStyle {
    /// Rack ears.
    pub ears: Ears,
    /// Material of the body.
    pub surface: Surface,
    /// The picture under the name.
    pub picture: Option<PictureHook>,
    /// Name and section titles.
    pub lettering: Lettering,
    /// Knobs and faders.
    pub knobs: Knobs,
    /// Faders, when the knobs' own look does not suit.
    pub fader: Option<FaderHook>,
    /// The face of push buttons and toggles.
    pub button: Option<FaceHook>,
    /// Drum pads.
    pub pad: Option<PadHook>,
    /// Organ drawbars.
    pub drawbar: Option<DrawbarHook>,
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
    /// Data drawn in a display window.
    pub display: Display,
}

/// The tokens, the accent and the parts of one skin of one instrument.
#[derive(Debug, Clone)]
pub(crate) struct Look {
    pub(crate) theme: Theme,
    pub(crate) accent: Color,
    pub(crate) style: PanelStyle,
}

impl Look {
    pub(crate) fn new(theme: Theme, accent: Color, style: PanelStyle) -> Self {
        Look {
            theme,
            accent,
            style,
        }
    }
}

/// The theme and the accent a front panel of `type_id` wearing `skin` is painted with; `None`
/// when the type does not have the skin. It is built from the dark theme whatever theme the user
/// picked, so a skin looks the same under all of them. `color` is the device's own accent colour.
pub fn panel_theme(skin: SkinId, type_id: &str, color: Option<[u8; 3]>) -> Option<(Theme, Color)> {
    if !skin.fits(type_id) {
        return None;
    }
    let Look {
        mut theme,
        accent,
        mut style,
    } = skins::look(skin, type_id)?;
    style.bar = color.map_or(accent, |[r, g, b]| rgb(r, g, b));
    theme.skin = Some(style);
    Some((theme, accent))
}

/// The dark theme with the colours every skin sets.
pub(crate) fn skin_base(top: Color, bottom: Color, text: Color, muted: Color, ear: Color) -> Theme {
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

/// The hardware of a panel: screws, black knobs and buttons, dark display windows.
pub(crate) fn gear_tokens(t: &mut Theme) {
    t.screw_light = rgb(0xe4, 0xe5, 0xe6);
    t.screw_dark = rgb(0x6a, 0x6e, 0x72);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 50);
    t.knob_top = rgb(0x3a, 0x3c, 0x40);
    t.knob_bottom = rgb(0x12, 0x13, 0x15);
    t.knob_track = rgb(0x1b, 0x17, 0x14);
    t.led_off = rgb(0x7a, 0x33, 0x28);
    t.lcd = rgb(0x17, 0x13, 0x10);
    t.button = rgb(0x26, 0x24, 0x22);
    t.name_size = 15.0;
}

/// What a light panel changes: dark type and lines, deeper meaning colours.
pub(crate) fn light_tokens(t: &mut Theme) {
    t.ink = rgb(0x14, 0x12, 0x10);
    t.dark = false;
    t.bevel_light = Color::from_rgba8(255, 255, 255, 190);
    // The same meanings, deep enough to read on a light panel.
    t.warning = rgb(0x5c, 0x31, 0x00);
    t.cable_cv = rgb(0x06, 0x55, 0x8c);
}

/// The parts of a plain piece of gear: the base a style changes.
pub(crate) fn gear_style() -> PanelStyle {
    let lcd_muted = rgb(0xd3, 0x9a, 0x5c);
    PanelStyle {
        ears: Ears::Metal,
        surface: Surface::Plain,
        picture: None,
        lettering: Lettering::Printed,
        knobs: Knobs::Skirted,
        fader: None,
        button: None,
        pad: None,
        drawbar: None,
        windows: Windows::Bezel,
        bar: Color::BLACK,
        lcd_text: rgb(0xff, 0xb5, 0x5e),
        lcd_muted,
        button_text: rgb(0xf4, 0xef, 0xe4),
        display: Display {
            series: [
                rgb(0xff, 0xb5, 0x5e),
                rgb(0x6c, 0xd0, 0xf0),
                rgb(0x9e, 0xdc, 0x75),
                rgb(0xdc, 0x94, 0xf5),
                rgb(0xf5, 0x85, 0x85),
                rgb(0xf2, 0xe2, 0x70),
            ],
            rule: lcd_muted.with_alpha(0.45),
        },
    }
}

/// The look of a skin that is not drawn yet: a legible panel from its two body colours and its
/// accent, on the plain parts. A light body gets dark lettering; `light_window` also makes the
/// display windows light.
#[allow(dead_code, reason = "unused once every skin is drawn")]
pub(crate) fn placeholder(top: Color, bottom: Color, accent: Color, light_window: bool) -> Look {
    let [r, g, b, _] = bottom.components;
    let light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.4;
    let (text, muted) = if light {
        (rgb(0x10, 0x10, 0x12), rgb(0x1e, 0x1f, 0x22))
    } else {
        (rgb(0xf8, 0xf6, 0xf2), rgb(0xe4, 0xe0, 0xda))
    };
    let mut t = skin_base(
        top,
        bottom,
        text,
        muted,
        theme::mix(bottom, Color::BLACK, 0.35),
    );
    t.plate = top;
    gear_tokens(&mut t);
    if light {
        light_tokens(&mut t);
    } else {
        t.on_accent = rgb(0x10, 0x10, 0x10);
    }
    let mut style = gear_style();
    if light_window {
        let ink = rgb(0x1c, 0x1a, 0x18);
        t.lcd = rgb(0xf4, 0xf1, 0xe6);
        style.lcd_text = ink;
        style.lcd_muted = rgb(0x4c, 0x46, 0x3e);
        style.display = Display {
            series: [
                rgb(0x8c, 0x2a, 0x0a),
                rgb(0x0a, 0x4a, 0x8c),
                rgb(0x1c, 0x5c, 0x1c),
                rgb(0x6c, 0x1c, 0x7c),
                rgb(0x8c, 0x0c, 0x3c),
                rgb(0x5c, 0x46, 0x00),
            ],
            rule: style.lcd_muted.with_alpha(0.45),
        };
    }
    Look::new(t, accent, style)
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
            for series in style.display.series {
                check("display series", series, t.lcd);
            }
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
        assert!(panel_theme(SkinId::Hardware, "atomik.line-mixer", None).is_none());
        assert!(panel_theme(SkinId::Synthwave, "atomik.organ", None).is_none());
        let bass: Vec<_> = skins_for("atomik.mono-bass").map(SkinId::id).collect();
        assert_eq!(bass, ["hardware", "synthwave", "deep-sea"]);
    }

    #[test]
    fn a_stored_id_resolves_only_on_a_type_that_has_the_skin() {
        for s in SkinId::ALL {
            assert_eq!(SkinId::from_id(s.id()), Some(s));
        }
        let hw = Some(SkinId::Hardware);
        assert_eq!(SkinId::resolve("hardware", "atomik.organ"), hw);
        assert_eq!(SkinId::resolve("hardware", "atomik.line-mixer"), None);
        assert_eq!(SkinId::resolve("", "atomik.organ"), None);
        assert_eq!(SkinId::resolve("from-the-future", "atomik.organ"), None);
        assert_eq!(skins_for("atomik.line-mixer").count(), 0);
    }

    /// Every instrument and effect has three skins, listed in the order of the line-up, and its
    /// module draws exactly those the table gives it.
    #[test]
    fn the_table_and_the_instrument_modules_agree() {
        let line_up: [(&str, [&str; 3]); 53] = [
            ("atomik.poly-synth", ["hardware", "synthwave", "aurora"]),
            ("atomik.mono-bass", ["hardware", "synthwave", "deep-sea"]),
            ("atomik.dual-layer", ["hardware", "duotone", "strata"]),
            ("atomik.semi-modular", ["hardware", "circuit", "laboratory"]),
            (
                "atomik.wavetable-synth",
                ["hardware", "synthwave", "contour"],
            ),
            ("atomik.fm-synth", ["hardware", "synthwave", "arcade"]),
            ("atomik.fm6-synth", ["hardware", "constellation", "cockpit"]),
            ("atomik.granular", ["hardware", "dunes", "nebula"]),
            ("atomik.graintable", ["hardware", "ink", "storm"]),
            ("atomik.organ", ["hardware", "cathedral", "jazz-club"]),
            ("atomik.plucked", ["hardware", "sunburst", "fiesta"]),
            ("atomik.physical", ["hardware", "crystal", "bronze"]),
            ("atomik.sampler", ["hardware", "cassette", "vinyl"]),
            ("atomik.drum-machine", ["hardware", "synthwave", "street"]),
            ("atomik.loop-slicer", ["hardware", "synthwave", "paper-cut"]),
            // The effects.
            (
                "atomik.auto-filter",
                ["hardware", "synthwave", "rainforest"],
            ),
            ("atomik.env-filter", ["hardware", "funk", "tree-frog"]),
            (
                "atomik.gated-filter",
                ["hardware", "synthwave", "film-noir"],
            ),
            (
                "atomik.modulation",
                ["hardware", "synthwave", "kaleidoscope"],
            ),
            ("atomik.ensemble", ["hardware", "opal", "murmuration"]),
            ("atomik.rotary-speaker", ["hardware", "carousel", "cyclone"]),
            ("atomik.vocoder", ["hardware", "synthwave", "tin-robot"]),
            ("atomik.pitch-shifter", ["hardware", "staircase", "balloon"]),
            ("atomik.reverb", ["hardware", "moonlit-lake", "temple"]),
            ("atomik.space-reverb", ["hardware", "galaxy", "moon-base"]),
            ("atomik.convolver", ["hardware", "blueprint", "cavern"]),
            ("atomik.echo", ["hardware", "synthwave", "alpine"]),
            (
                "atomik.stereo-delay",
                ["hardware", "synthwave", "ping-pong"],
            ),
            (
                "atomik.pitch-correction",
                ["hardware", "sheet-music", "hummingbird"],
            ),
            (
                "atomik.headphone-correction",
                ["hardware", "anatomy", "snowfall"],
            ),
            ("atomik.gain-tool", ["hardware", "barometer", "chalk"]),
            ("atomik.compressor", ["hardware", "hydraulic", "origami"]),
            ("atomik.dynamics", ["hardware", "vault", "wrought-iron"]),
            ("atomik.gate", ["hardware", "castle", "shoji"]),
            ("atomik.duck", ["hardware", "synthwave", "tide"]),
            ("atomik.de-esser", ["hardware", "silk", "serpent"]),
            ("atomik.transient-shaper", ["hardware", "comic", "flint"]),
            ("atomik.clipper", ["hardware", "razor", "canyon"]),
            ("atomik.bass-amp", ["hardware", "subway", "redwood"]),
            ("atomik.distortion", ["hardware", "volcano", "punk"]),
            ("atomik.saturation", ["hardware", "ember", "watercolour"]),
            ("atomik.character", ["hardware", "tube-glow", "marble"]),
            ("atomik.crusher", ["hardware", "glitch", "mosaic"]),
            ("atomik.guitar-amp", ["hardware", "stage", "desert-road"]),
            ("atomik.mastering", ["hardware", "observatory", "onyx"]),
            ("atomik.eq", ["hardware", "synthwave", "botanical"]),
            ("atomik.dynamic-eq", ["hardware", "loom", "reef"]),
            (
                "atomik.stereo-tool",
                ["hardware", "butterfly", "mirror-ball"],
            ),
            ("atomik.spectrum", ["hardware", "synthwave", "prism"]),
            ("atomik.phase-meter", ["hardware", "orbit", "compass"]),
            (
                "atomik.loudness-meter",
                ["hardware", "lighthouse", "test-card"],
            ),
            (
                "atomik.tonal-balance",
                ["hardware", "tree-rings", "spice-market"],
            ),
            ("atomik.tuner", ["hardware", "strobe", "luthier"]),
        ];
        for (type_id, ids) in line_up {
            let listed: Vec<_> = skins_for(type_id).map(SkinId::id).collect();
            assert_eq!(listed, ids, "{type_id}");
            for skin in SkinId::ALL {
                assert_eq!(
                    skins::look(skin, type_id).is_some(),
                    skin.fits(type_id),
                    "{type_id} {skin:?}"
                );
            }
        }
        let used: usize = SkinId::ALL.map(|s| s.types().len()).iter().sum();
        assert_eq!(used, 159);
        let shared: Vec<_> = SkinId::ALL.into_iter().filter(|s| s.shared()).collect();
        assert_eq!(shared, [SkinId::Hardware, SkinId::Synthwave]);
    }

    /// Two skins of one device, and the Hardware skins of two devices, are not the same
    /// palette: the body, the type or the accent differ plainly.
    #[test]
    fn no_two_skins_share_a_palette() {
        let apart = |a: &(Theme, Color), b: &(Theme, Color)| {
            let far = |x: Color, y: Color| {
                let d: f32 = (0..3)
                    .map(|i| (x.components[i] - y.components[i]).powi(2))
                    .sum();
                d.sqrt()
            };
            [
                far(a.0.panel_top, b.0.panel_top),
                far(a.0.panel_bottom, b.0.panel_bottom),
                far(a.1, b.1),
            ]
            .into_iter()
            .fold(0.0, f32::max)
        };
        let all: Vec<_> = SkinId::ALL
            .into_iter()
            .flat_map(|s| s.types().iter().map(move |t| (s, *t)))
            .map(|(s, t)| (s, t, panel_theme(s, t, None).expect("skinned")))
            .collect();
        for (i, (s, t, a)) in all.iter().enumerate() {
            for (s2, t2, b) in &all[i + 1..] {
                let hardware = *s == SkinId::Hardware && *s2 == SkinId::Hardware;
                if t == t2 || hardware {
                    let d = apart(a, b);
                    assert!(d >= 0.1, "{t} {s:?} and {t2} {s2:?} are {d:.3} apart");
                }
            }
        }
    }
}
