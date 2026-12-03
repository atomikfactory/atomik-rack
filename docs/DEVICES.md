# Device reference

Atomik Rack ships seventy-three original devices: the poly synth (with its mono bass and dual layer
variants), the semi-modular synth, the organ, the wavetable synth, the FM synth, the grain sampler, the graintable,
the physical model, line mixer and stereo delay, the Mod Source (LFOs and envelope as CV), the Macro
Bank (eight macro knobs that drive params of other devices), the MIDI Out (notes and controllers to
a hardware synth or a virtual port), the effects (reverb, space reverb, convolution reverb, vocoder, compressor, EQ,
distortion, clipper, saturation, bass amp, gated filter, crusher, ensemble, headphone correction, modulation,
mastering), the guitar amp (with its cabinet, effects and setups), the analysers (spectrum, phase meter, tonal
balance and loudness meter), the Character effect, the audio track, the sampler, the drum machine and the loop
slicer, the utility devices (gain tool, stereo tool,
gate, gate + compressor, sidechain tool, envelope filter, auto-filter, transient shaper, de-esser, dynamic EQ,
tuner, pitch correction, pitch shifter, rotary speaker, the CV utilities (CV math, CV quantizer, sample and hold,
slew limiter, gate processor and envelope follower) and the two spiders), the note players (step sequencer,
arpeggiator, note filter, key & chord, chord wheel, note repeater and note delay), the container and its
internal note split, and the console devices `atomik.channel`, `atomik.bus` and `atomik.master`. The
tables below are taken from the static descriptors in [crates/devices/src](../crates/devices/src). Where this
document and the code differ, the code wins.

Conventions used throughout:

- **Keys** are the stable names used in patch files (`"params": { "filter.cutoff": 1200 }`,
  `"from": "synth:out_l"`). Always refer to params and sockets by key. Ids follow the table order
  from 0, but that order is an implementation detail.
- **Plain values** are what you write in a patch. Out-of-range values are clamped with a warning.
  **Discrete** params (choices, toggles, counts) are rounded to the nearest integer.
- **Choice** params take the index of the choice, starting at 0. **Toggle** params are 0 (off) or 1 (on).
- **Taper** is the curve used to map a 0..1 control to the range (for a future user interface).
  *Exp* is exponential, and *dB* is linear in decibels with the minimum meaning silence.
- **Audio** is nominally ±1.0. **CV** is nominally −1..+1. Stereo is a pair of mono sockets `*_l` and `*_r`.

## Master tune

The project has one reference pitch, a shift of -100 to +100 cents around A = 440 Hz (Audio > Settings,
the Master tune chips; saved with the song as the root field `tune_cents`, written only when it is not
0). It reaches every device the same way: the engine puts the value of the batch in `TimeInfo::tune_cents`
(a change glides over about 20 ms, so held notes do not step), so a bounce of the song is what was heard
and is the same for every block size. A project at 0 bounces bit for bit as it did before the setting
existed. Where each pitched path stands:

| Path | Master tune |
|---|---|
| Poly synth, Mono Bass, Dual Layer (both layers) | Shifts both oscillators (note, bend, LFO and CV all add to it) |
| Wavetable synth | Shifts both oscillators and the sub oscillator |
| FM synth | Shifts the key frequency every ratio operator follows; a fixed-frequency operator keeps its own Hz |
| Sampler | Adds to the playback ratio with the zone and global tune |
| Drum machine | Adds to every pad's playback ratio with the pad's tune, fine tune and the zone's cents |
| Loop slicer | Adds to every slice's playback ratio, with the slice's own tune and the global tune |
| Grain Sampler | Adds to every grain's ratio |
| Audio track tuner | Its A4 is the track's `tuner_ref` shifted by the master tune; the readout shows that A4 |
| Audio tracks (clips, recording), plugins, effects, the note players | Not affected |
| Audio-to-notes conversion | Not affected: it reads the pitch of a recording against A = 440 Hz |

---

## Poly Synth: `atomik.poly-synth` (Instrument)

A subtractive synthesizer with up to 16 voices. Each voice has two band-limited oscillators (or
additive wave tables, with ring, FM and sync) plus noise, a 12 dB/oct state-variable filter or a 24 dB
ladder, a second filter, an amp, a filter and a mod envelope. Two global LFOs modulate pitch, cutoff and
level; there is glide, legato, a stereo spread, drift and an in-device chorus and echo (see
"Expansion"). Source:
[crates/devices/src/poly_synth.rs](../crates/devices/src/poly_synth.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Note on, note off, all-notes-off, pitch bend, the mod wheel (CC 1), sustain (CC 64), volume (CC 7), expression (CC 11), pressure and RPN 0 (see "MIDI") |
| `cutoff_cv_in` | CV | in | Clamped to −1..+1. +1 raises the cutoff by `cv.cutoff_amount` octaves. Reads 0 when unconnected. |
| `pitch_cv_in` | CV | in | Raises the pitch of every voice by `pitch_cv_trim` × 24 semitones at CV +1 (see "CV inputs: the trim convention"). |
| `resonance_cv_in` | CV | in | Adds `filter.resonance_cv_trim` × CV to the normalised resonance (result clamped to 0..1). |
| `level_cv_in` | CV | in | Scales the output by `master.level_cv_trim` × 24 × CV decibels. |
| `pan_cv_in` | CV | in | Balances the output by `pan_cv_trim` × CV (−1 = left, +1 = right). |
| `out_l` | Audio | out | Left output |
| `out_r` | Audio | out | Right output: identical to `out_l` unless `pan_cv_in` is cabled (see below) |
| `lfo_cv_out` | CV | out | The global LFO, bipolar −1..+1, written every sample (an idle device with no cable here does not evaluate it) |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `osc1.wave` | 0–3: saw, square, triangle, sine | 0 (saw) | choice | Linear | yes |
| `osc2.wave` | 0–3: saw, square, triangle, sine | 1 (square) | choice | Linear | yes |
| `osc1.octave` | −3 to 3 | 0 | octaves | Linear | yes |
| `osc2.octave` | −3 to 3 | 0 | octaves | Linear | yes |
| `osc1.semi` | −12 to 12 | 0 | semitones | Linear | yes |
| `osc2.semi` | −12 to 12 | 0 | semitones | Linear | yes |
| `osc1.fine` | −50 to 50 | 0 | cents | Linear | no |
| `osc2.fine` | −50 to 50 | 7 | cents | Linear | no |
| `osc.mix` | 0 to 1 (0 = osc 1 only) | 0.5 | percent | Linear | no |
| `noise.level` | 0 to 1 | 0 | percent | Linear | no |
| `filter.mode` | 0–2: LP12, BP12, HP12 | 0 (LP12) | choice | Linear | yes |
| `filter.cutoff` | 20 to 20 000 | 4000 | Hz | Exp | no |
| `filter.resonance` | 0 to 1 | 0.2 | percent | Linear | no |
| `filter.env_amount` | −1 to 1 (±6 octaves) | 0.3 | none | Linear | no |
| `filter.key_track` | 0 to 1 | 0.5 | percent | Linear | no |
| `env.amp.attack` | 0.5 to 10 000 | 2 | ms | Exp | no |
| `env.amp.decay` | 0.5 to 10 000 | 200 | ms | Exp | no |
| `env.amp.release` | 0.5 to 10 000 | 300 | ms | Exp | no |
| `env.amp.sustain` | 0 to 1 | 0.7 | percent | Linear | no |
| `env.filter.attack` | 0.5 to 10 000 | 2 | ms | Exp | no |
| `env.filter.decay` | 0.5 to 10 000 | 400 | ms | Exp | no |
| `env.filter.release` | 0.5 to 10 000 | 300 | ms | Exp | no |
| `env.filter.sustain` | 0 to 1 | 0 | percent | Linear | no |
| `lfo.wave` | 0–4: sine, triangle, saw, square, sample&hold | 0 (sine) | choice | Linear | yes |
| `lfo.rate` | 0.05 to 30 | 2 | Hz | Exp | no |
| `lfo.to_pitch` | 0 to 12 | 0 | semitones | Linear | no |
| `lfo.to_cutoff` | 0 to 4 | 0 | octaves | Linear | no |
| `velocity.amp` | 0 to 1 | 0.5 | percent | Linear | no |
| `cv.cutoff_amount` | 0 to 4 | 2 | octaves | Linear | no |
| `voices` | 1 to 16 | 16 | none | Linear | yes |
| `master.level` | −60 to 6 (−60 = silent) | −6 | dB | dB | no |
| `pitch_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `filter.resonance_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `master.level_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `pan_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `bend.range` | 0 to 24 | 2 | semitones | Linear | no |
| `osc1.table` | 0–32: `wave`, then the 32 additive waves (see "Wave bank") | 0 (`wave`) | choice | Linear | yes |
| `osc2.table` | as `osc1.table` | 0 (`wave`) | choice | Linear | yes |
| `osc2.mode` | 0–3: normal, ring, fm, sync | 0 (normal) | choice | Linear | yes |
| `osc2.amount` | 0 to 1 | 0 | percent | Linear | no |
| `filter.type` | 0–1: svf (12 dB), ladder (24 dB) | 0 (svf) | choice | Linear | yes |
| `filter.drive` | 0 to 1 | 0 | percent | Linear | no |
| `filter2.mode` | 0–3: off, LP12, BP12, HP12 | 0 (off) | choice | Linear | yes |
| `filter2.cutoff` | 20 to 20 000 | 4000 | Hz | Exp | no |
| `filter2.resonance` | 0 to 1 | 0.2 | percent | Linear | no |
| `filter.link` | 0 to 1 | 1 | percent | Linear | no |
| `filter2.routing` | 0–1: series, parallel | 0 (series) | choice | Linear | yes |
| `lfo2.wave` | 0–4: sine, triangle, saw, square, sample&hold | 0 (sine) | choice | Linear | yes |
| `lfo2.rate` | 0.05 to 30 | 0.5 | Hz | Exp | no |
| `lfo2.to_pitch` | 0 to 12 | 0 | semitones | Linear | no |
| `lfo2.to_cutoff` | 0 to 4 | 0 | octaves | Linear | no |
| `lfo2.to_level` | 0 to 1 | 0 | percent | Linear | no |
| `env.mod.attack` | 0.5 to 10 000 | 2 | ms | Exp | no |
| `env.mod.decay` | 0.5 to 10 000 | 400 | ms | Exp | no |
| `env.mod.sustain` | 0 to 1 | 0 | percent | Linear | no |
| `env.mod.release` | 0.5 to 10 000 | 300 | ms | Exp | no |
| `env.mod.amount` | −1 to 1 | 0 | none | Linear | no |
| `env.mod.dest` | 0–4: pitch, osc 2 pitch, osc mix, osc 2 amount, filter 2 cutoff | 0 (pitch) | choice | Linear | yes |
| `glide` | 0 to 2000 (0 = off) | 0 | ms | Linear | no |
| `legato` | 0–1: off, on | 0 (off) | choice | Linear | yes |
| `spread` | 0 to 1 | 0 | percent | Linear | no |
| `drift` | 0 to 1 | 0 | percent | Linear | no |
| `chorus.mix` | 0 to 1 | 0 | percent | Linear | no |
| `chorus.rate` | 0.05 to 5 | 0.6 | Hz | Exp | no |
| `chorus.depth` | 0 to 1 | 0.4 | percent | Linear | no |
| `delay.mix` | 0 to 1 | 0 | percent | Linear | no |
| `delay.time` | 10 to 1000 | 300 | ms | Exp | no |
| `delay.feedback` | 0 to 0.95 | 0.35 | percent | Linear | no |

### Behaviour (as built)

- **Voices.** A voice goes Idle → Attack → Decay → Sustain → Release → Idle. A note-on for a key
  that is already sounding retriggers the same voice from its current level.
- **Voice stealing.** When every allowed voice is busy, the oldest started voice is stolen. It fades
  out linearly over 2 ms, and the new note starts after the fade. `AllOff` releases every voice.
- **Velocity.** Amp gain = envelope × (1 − `velocity.amp` × (1 − velocity)).
- **Filter.**
  - Cutoff = `filter.cutoff` × 2^(`env_amount`·6·filter env + `key_track`·(key − 60)/12 +
    `lfo.to_cutoff`·LFO + `cv.cutoff_amount`·CV). It is clamped to 20 Hz … 0.45 × sample rate.
  - Cutoff and pitch are updated every 16 samples per voice, with the filter coefficient interpolated in between.
  - Resonance maps to Q = 0.5·40^r (Q = 20 at r = 1). The filter stays stable at full resonance and
    does not self-oscillate into blow-up.
- **Output level.**
  - The output is the sum of voices × 0.5 × the master gain (smoothed over 5 ms).
  - **Soft limiter:** the signal then passes through a limiter that is linear up to ±2 and saturates
    smoothly towards ±4. Output is always finite and |x| < 4, whatever the params.
- **Mono output.** `out_l` **equals** `out_r` while `pan_cv_in` is not cabled and `spread` is 0.
- **CV inputs (pitch, resonance, level, pan).** Each is applied only while its socket is cabled;
  with all of them open the output is bit for bit what it was before they existed. Every CV sample
  is sanitised, clamped to −1..+1 and multiplied by the signed trim and the fixed range of its
  target (a negative trim inverts the CV). All four act on the whole instrument, not per voice.
  - *Pitch:* semitones (`pitch_cv_trim` × 24 × CV), added to every oscillator of every voice (key +
    offsets + LFO·`lfo.to_pitch` + CV term), read at the 16-sample control rate like the cutoff.
  - *Resonance:* the normalised resonance becomes clamp(`filter.resonance` +
    `filter.resonance_cv_trim`·CV, 0, 1); the filter damping ramps over each 16-sample control step.
  - *Level:* the master gain is multiplied per sample by 10^(24·`master.level_cv_trim`·CV/20),
    before the soft limiter. There is no extra smoothing, so a stepped CV gives a stepped gain.
  - *Pan:* per sample, the mono sum is balanced by `pan_cv_trim`·CV after the limiter: unity on both
    sides at the centre, the far side falls as cos(|pan|·π/2), the near side stays at 1.
- **Randomness.** The noise and the sample & hold LFO are seeded from the patch seed and the device
  instance, so renders are reproducible.
- **Idle.** With no voice active or waiting to start (a releasing voice and a steal fade count as active), no cable
  on `lfo_cv_out`, the master gain and the volume and expression gain on their targets and, for each effect that
  is on, its lines holding only zeros (the chorus: 30 ms of silence; the echo: its whole ring of 65,536 samples,
  1.4 s at 48 kHz, and the repeats flushed to zero, which takes about 43 repeats at the default feedback), the
  synth says it is quiescent and the engine leaves it uncalled while it gets no note, controller or parameter
  message. It only moves the LFOs on, with the same additions and wraps as a processed silent batch: LFO 1 (its
  shape is not evaluated, as `process` does when nothing reads it), LFO 2 only while it has a destination (its
  phase waits otherwise, so a stretch skipped before a destination is set leaves it where it was) and the chorus
  LFO. The noise, the drift and the start angles belong to the voices and are drawn only while one runs or starts.
  A cable on the level, pan or resonance CV does not keep it awake. The default patch rests 217 batches (its
  release) after the last key is released. The Mono Bass is this engine and rests the same way (96 batches with
  its defaults). The Dual Layer is not skipped: it asks for none of this and is processed every batch. The audio is
  bit for bit the same.

### Expansion (appended params)

Every param after `bend.range` was appended, and each default leaves the sound above bit for bit as it
was (a test pins a render of a busy patch). They add the following; the same voice runs the
[Mono Bass](#mono-bass-atomikmono-bass-instrument) and the [Dual Layer](#dual-layer-atomikdual-layer-instrument).

- **Wave bank.** `osc1.table` and `osc2.table` pick one of 32 additive waves instead of the PolyBLEP
  `wave` (0 keeps `wave`). The waves are written down as harmonics in
  [crates/dsp/src/wavetable.rs](../crates/dsp/src/wavetable.rs) and built by inverse FFT on first use,
  so they are the same bits on every platform. Each wave is stored once per octave of bandwidth and
  read at the richest level whose top harmonic stays under Nyquist, so a table never aliases. Names, in
  order: sine, saw, square, triangle, pulse 25, pulse 10, octave saw, soft saw, soft square, bright saw,
  hollow, organ 1, organ 2, organ 3, sine 2nd, sine 3rd, vowels a e i o u, peak 4, peak 8, peak 16,
  triple, pairs, bell, random a to d (seeded spectra), buzz.
- **Oscillator 2 mode.** `normal`: as before. `ring`: oscillator 2's output is the product of the two
  oscillators. `fm`: oscillator 1 modulates the frequency of oscillator 2, which deviates by up to
  `osc2.amount` × 2 times its own frequency each way. `sync`: oscillator 2 restarts at every cycle of
  oscillator 1, and `osc2.amount` raises its pitch by up to 24 semitones; the reset step is softened with
  a one-sided BLEP. `osc.mix` still crossfades the two outputs.
- **Filters.** `filter.type` `ladder` replaces the state-variable filter with a 24 dB/oct ladder lowpass
  (`filter.mode` is ignored): four TPT stages with the feedback solved without a delay, `f64` state, a
  loop gain of 3.9 at full resonance (strong ringing, never self-oscillation). `filter.drive` clips in
  front of it with an anti-aliased cubic clipper (0 is exact bypass). `filter2.mode` adds a second 12 dB
  filter, in `series` after the first or in `parallel` (the two outputs averaged). Its cutoff is
  `filter2.cutoff` × 2^(`filter.link` × the first filter's modulation in octaves: envelope, key
  tracking, both LFOs and the CV, plus the mod envelope when it targets filter 2).
- **LFO 2.** A second global LFO (not written to a socket) to pitch (`lfo2.to_pitch`), the cutoff of the
  first filter and filter 2 (through the link), and the level (`lfo2.to_level`: a tremolo that is unity at
  the LFO's top and `1 - to_level` at its bottom). It runs only while it has a destination (its phase
  waits otherwise).
- **Mod envelope.** A third ADSR per voice. `env.mod.amount` (bipolar) scales it onto `env.mod.dest`:
  pitch or osc 2 pitch by up to 24 semitones, osc mix by up to half the range, osc 2 amount by up to 1, or
  filter 2's cutoff by up to 4 octaves. The envelope advances only while the amount is not 0, so a
  mod envelope enabled in a held note starts its attack then.
- **Glide and legato.** `glide` is the time constant in ms of an exponential slide to a new key, from
  the last key played; a stolen voice slides from where it was. `legato` on makes the synth monophonic
  (it releases the other voices): a key played while another is held changes the pitch only, the
  envelopes run on, and releasing the top key returns to the key still held.
- **Stereo spread.** `spread` pans each voice by its key (middle C centred, 36 semitones away at the
  edge, low left and high right) and the outputs become a true pair. At 0 `out_l` equals `out_r`.
- **Drift.** `drift` detunes every voice by up to 20 cents. A note draws its detune from a seeded random
  stream, and a new random target is drawn every 0.6 s that the detune moves to over about 0.4 s.
- **Effects.** After the pan and the limiter, `chorus.*` (a stereo chorus with the right side's sweep
  inverted: `rate`, `depth`) and `delay.*` (a ping-pong echo: the two sides summed to mono enter the left
  line, every echo feeds the other side; `time`, `feedback`) run on the output, then the limiter bounds the
  sum again. A mix of 0 skips the effect and clears its memory.
- **Modulation matrix.** Eight slots (`mod1_amount` to `mod8_amount` and the internal source, target and via
  params of each) route a source to a target, summed per voice at the control rate (see
  [EXTENDING.md](EXTENDING.md#modulation-matrix) for the framework and
  [ARCHITECTURE.md](ARCHITECTURE.md#modulation-matrix) for how it is saved). Sources, by id: `amp_env`, `filter_env`
  and `mod_env` (the envelope levels, 0 to 1), `lfo1` and `lfo2` (-1 to 1; LFO 2 runs while a slot is in use),
  `velocity` (0 to 1), `key` (-1 to 1: C4 is 0, five octaves each way), `mod_wheel` and `pressure` (0 to 1, the
  pressure on the voice's key, the larger of channel and poly pressure). Targets: `cutoff` (the sum times 6 octaves,
  also moving filter 2 through its link), `pitch` (times 24 semitones, both oscillators) and `level` (the voice gain
  times 1 plus the sum, between 0 and 2). The mod envelope advances while a slot is in use. A synth with no slot in
  use takes none of these paths and renders bit for bit as before (a test compares). The slot params are the last
  32 of the table (68 to 99); the dual layer does not expose them and the generated panel does not show them.

### Start phase (appended params)

Two params after the slot block (ids 100 and 101) say where a new note starts its oscillators. A note that
starts a voice always restarted both oscillators at phase 0; that is now the default, so a project from before
the params plays the same bits.

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `osc.phase` | 0–1: reset, free | 0 (reset) | choice | Linear | yes |
| `osc.phase_start` | 0 to 360 (degrees; used when the phase is `reset`) | 0 | none | Linear | no |

- **Reset** starts both oscillators at `osc.phase_start` at every note start, so every kick or bass note
  begins with the same first cycle. A retriggered voice (the same key struck again, or a legato change of
  key) keeps running and is not restarted. A sine at 0 degrees starts on its zero crossing, which also keeps
  a sub from clicking at the start of a note.
- **Free** starts every note at a seeded random angle (one stream per voice, derived from the patch seed, so a
  bounce is the same every time).
- The dual layer does not expose the two params; both layers start at 0.

**Clean Up Bass.** Right-click the patch name of a Poly Synth, Mono Bass or Wavetable Synth: the first row of
the pop-up is Clean Up Bass. It sets, in one undo step and only where they differ: `osc.phase` to reset and
`osc.phase_start` to 0, `voices` to 1, `env.amp.release` to 12 ms when it is outside 5 to 20 ms, and
`filter.key_track` to 0.5 when it is under 0.1. The status line names what it changed, or says the device
already starts every note the same. (Polarity is in the Stereo Tool: `invert_l` and `invert_r`.)

**Start phase of the other instruments.** The Semi-Modular and the FM synth restart the phases of a note at the
start of a voice (the FM synth spreads its unison copies by a fixed step); the Wavetable Synth starts its first
unison copy at phase 0 and the others at seeded random phases (now with the two params above); the Organ's
tonewheels free-run, phase-locked to each other, from phases that follow the device seed; the Grain Sampler has
no oscillator. No param was added for those.

---

## Mono Bass: `atomik.mono-bass` (Instrument)

A monophonic bass synthesizer on the [Poly Synth](#poly-synth-atomikpoly-synth-instrument)'s voice: the
same params, sockets and sound engine under other defaults, so a patch of one carries over to the other
by key. Source: [crates/devices/src/mono_bass.rs](../crates/devices/src/mono_bass.rs).

What differs, all of it defaults (the ranges and tapers are the poly synth's):

| Key | Default here | Poly synth |
|---|---|---|
| `voices` | 1 | 16 |
| `legato` | 1 (on) | 0 |
| `glide` | 60 ms | 0 |
| `filter.type` | 1 (ladder, 24 dB) | 0 |
| `filter.drive` | 0.25 | 0 |
| `filter.cutoff`, `filter.resonance` | 450 Hz, 0.35 | 4000 Hz, 0.2 |
| `filter.env_amount`, `filter.key_track` | 0.6, 0.35 | 0.3, 0.5 |
| `env.filter.decay`, `env.filter.sustain` | 220 ms, 0.1 | 400 ms, 0 |
| `env.amp.attack/decay/sustain/release` | 1 ms, 250 ms, 0.8, 90 ms | 2 ms, 200 ms, 0.7, 300 ms |
| `osc2.octave`, `osc2.fine`, `osc.mix` | −1, 0, 0.4 | 0, 7, 0.5 |
| `chorus.mix` | 0.15 | 0 |

The sockets are the poly synth's. A key played while another is held changes the pitch only and
`glide` slides it; the first key after silence glides from the last one played. The in-device `chorus.*`
and `delay.*` (see the poly synth's "Expansion") are the bass's effects.
The modulation matrix is the poly synth's too (the same sources and targets).

**Split Sub.** Edit > Split Sub on a selected Mono Bass track (or the same row on the pop-up of the patch name)
puts the bass in a container with a mono sine sub layer, in one undo step. The sub layer is a Poly Synth with one
voice, two sines at the pitches of the bass's oscillators (no detune, the phase reset at every note) balanced like
their fundamentals, the bass's amp envelope, glide and legato, and a 12 dB low-pass at 1.25 times the split
frequency (120 Hz). The bass keeps all its params and goes through an EQ with its low cut on at 24 dB per octave
at the split, so its unison, width and chorus stay above the sub. A Line Mixer sums the two at +3.0103 dB per
channel (the centred pan takes 3 dB off each). With the bass's filter open the sum is within 1 dB of the level of
the bass; a strong resonance or drive on the bass moves it by up to about 3 dB, and the sub layer's `master.level`
is the trim.

---

## Dual Layer: `atomik.dual-layer` (Instrument)

Two poly synth layers played together. Each layer is a whole [Poly Synth](#poly-synth-atomikpoly-synth-instrument)
voice engine with its own oscillators, filters, envelopes and LFOs; both hear the same notes, bend, wheel
and pedal. Source: [crates/devices/src/dual_layer.rs](../crates/devices/src/dual_layer.rs).

### Sockets

`notes_in`, `cutoff_cv_in`, `pitch_cv_in`, `resonance_cv_in`, `level_cv_in` and `pan_cv_in` (each reaches
both layers, with the poly synth's meaning), and `out_l`, `out_r`. There is no `lfo_cv_out`.

### Params

| Key | Range | Default | Notes |
|---|---|---|---|
| `layer.mode` | 0–1: stack, morph | 1 (morph) | How `layer.morph` weighs the layers |
| `layer.morph` | 0 to 1 | 0.5 | 0 is layer A alone, 1 is layer B alone |
| `layer.age` | 0 to 1 | 0 | The `drift` of both layers (a seeded slow random detune, up to 20 cents) |
| `voices`, `master.level`, `bend.range`, `glide`, `legato`, `spread` | as the poly synth | as the poly synth | Shared by both layers (`voices` counts per layer) |
| `a.*`, `b.*` | as the poly synth | as the poly synth, except layer B starts as a triangle against a sine | Every other poly synth param under the prefix of its layer (`a.osc1.wave`, `b.filter2.mode`, ...) |

Not exposed: the CV trims keep their defaults, `drift` is `layer.age`, and the chorus and delay stay
with the poly synth and mono bass.

### Behaviour (as built)

- **Morph.** In `morph` mode the layer gains are `1 − m` and `m`. In `stack` mode both play at full level
  from the middle: `min(1, 2(1 − m))` and `min(1, 2m)`. At both ends the output is exactly one layer,
  bit for bit as that layer sounds alone as a poly synth (a test compares the bits for each end and mode).
- **Limiting.** The layers are not limited by themselves: the sum is passed once through the poly
  synth's soft limiter, so every output is bounded by 4.
- **Seeds.** Layer A uses the device seed and layer B a stream derived from it, so their noise, sample &
  hold LFOs and drift differ and are reproducible.
- **Cost.** Both layers always run (a gain of 0 does not stop one hearing the notes), so the device costs
  about two poly synths.

---

## Semi-Modular: `atomik.semi-modular` (Instrument)

A synthesizer built from slots: three oscillator slots, three filter slots and a shaper per voice, the
eight-slot modulation bus and a sixteen-step sequencer that plays the voices from the keys. Source:
[crates/devices/src/semi_modular.rs](../crates/devices/src/semi_modular.rs).

### Sockets

`notes_in`, `pitch_cv_in`, `cutoff_cv_in`, `level_cv_in` (CV in), `out_l`, `out_r` (audio out),
`lfo_cv_out` (LFO 1), `seq_gate_cv_out` and `seq_pitch_cv_out` (the sounding step: gate, and
`(key - 60) / 24`).

### Params

| Key | Range | Default | Notes |
|---|---|---|---|
| `voices` | 1 to 8 | 4 | Poly voices; the other play modes use one |
| `play.mode`, `play.glide` | poly, mono, legato; 0 to 2000 ms | poly, 0 | See "Play" below |
| `bend.range` | 0 to 24 st | 2 | Pitch-bend range each way (RPN 0 too) |
| `master.level`, `master.spread` | -60 to 6 dB, 0 to 1 | -6 dB, 25 % | Spread pans low keys left, high right |
| `wheel.to_cutoff` | 0 to 4 oct | 1.5 | What a full mod wheel (CC 1) opens every filter slot |
| `osc1.*` to `osc3.*` | | | `type`, `wave`, `octave`, `coarse`, `fine`, `level`, `shape` of each slot |
| `filter1.*` to `filter3.*` | | | `mode`, `cutoff`, `resonance`, `env`, `track`, `mix` of each slot |
| `filter.routing` | series, parallel, split | series | |
| `shaper.type`, `shaper.drive`, `shaper.mix` | off, soft, asymmetric, hard, fold; 0 to 36 dB; 0 to 1 | off, 6 dB, 1 | |
| `env.amp.*`, `env.filter.*`, `env.mod.*` | ADSR | | The filter envelope drives each slot's `env` octaves |
| `lfo1.wave`, `lfo1.rate`, `lfo2.wave`, `lfo2.rate` | 0.05 to 30 Hz | sine 2 Hz, triangle 0.5 Hz | |
| `seq.run`, `seq.rate`, `seq.length`, `seq.swing`, `seq.gate` | | off, 1/16, 16, 0, 60 % | |
| `seq.on.1` to `seq.on.16`, `seq.pitch.n`, `seq.vel.n` | on/off; -24 to 24 st; 0 to 1 | on, a bass line, accents | |
| `cv.pitch_amount`, `cv.cutoff_amount`, `cv.level_amount` | | 24 st, 2 oct, 24 dB | Scale of the three CV inputs |
| `mod1_amount` to `mod8_amount` | -1 to 1 | 0 | The matrix; its source, target and via are set from the matrix panel |

Oscillator `type` is one of saw, pulse, triangle, sine, wave, table, fm and noise.

### Behaviour (as built)

- **Oscillators.** Saw, pulse and triangle are PolyBLEP/PolyBLAMP (the pulse is the difference of two saws, so
  it has no DC; `shape` narrows it from a square to 5 %). `wave` reads one of the 32 additive waves of the
  wavetable bank, `table` one of the 12 factory tables (`wave` picks it, `shape` moves through its 16 frames);
  both read the mip level that keeps every harmonic under Nyquist. `fm` is a sine phase-modulated by a sine at
  the ratio `0.5 + wave / 4`, up to 6 radians at `shape` 1, and the index is scaled down on a high key so the
  highest sideband stays under 0.4 of the sample rate (a test measures the energy off the harmonics for each
  type at 2.9 kHz). Noise is white and ignores the key. A voice that starts restarts the phases at 0.
- **Filters.** A slot is off, a 12 dB state-variable filter (low-pass, band-pass, high-pass or notch), the 24 dB
  ladder or a comb (resonance is its feedback up to 0.9, the cutoff is the reciprocal of the delay, gain 1 at
  the peaks). The cutoff moves by `env` times the filter envelope, `track` octaves per octave of key, the wheel,
  the cutoff CV and the matrix (6 octaves at full amount), and is held between 20 Hz and 0.45 of the sample
  rate. `mix` blends the slot with its input (0 is the dry signal bit for bit). Series runs 1, 2, 3; parallel
  averages the slots that are on; split runs 1, then averages 2 and 3. Changing a slot's mode clears its state.
- **Shaper.** After the filters, anti-aliased (first-order antiderivative); `mix` 0 is the dry signal bit
  for bit.
- **Modulation bus.** Eleven sources (the three envelopes, both LFOs, velocity, key, mod wheel, pressure, the
  sounding step as its pitch over 24 semitones and a random value drawn for every note) and fifteen targets
  (pitch, the level and shape of each oscillator, the cutoff and resonance of each filter, the shaper drive
  and the voice level). Pitch moves by 24 semitones at full amount, drive by 24 dB, level scales the voice by
  `1 + sum`. Slots are summed every 16 samples with `+ - * /` only, in slot order. With no slot in use the
  voices do not run any of it, and a device with every slot idle renders the same bits as without them.
- **Play.** `poly` allocates a free voice, else steals the oldest with a 2 ms fade. `mono` is one voice that
  retriggers its envelopes on every key and returns to the key still held; `legato` changes the pitch only when
  a key is played over a held one. `glide` slides the pitch in the mono modes. The cost is one voice's in the
  mono modes and `voices` times that in poly; no voice runs while it is idle.
- **Sequencer.** With `seq.run` on, a key does not play itself: the first key down starts the pattern at
  step 1 at that frame, the last key pressed is the root the pattern is transposed to, and the pattern stops
  when the last key is released (or on `AllOff`; switching `seq.run` off ends the notes). The clock is the
  device's own, at the transport tempo: the step is the `seq.rate` grid of the note players (1/4 to 1/32 and
  triplets) and `seq.swing` delays odd steps, so the starts are the same frames whatever the batch boundaries.
  A step plays when its `seq.on.n` is set, `seq.pitch.n` semitones above the root with `seq.vel.n`, for
  `seq.gate` percent of the step; 100 % ties it to the next, which the mono modes glide into. The sustain pedal
  does not hold sequencer notes.
- **Controllers.** The helper `ControllerState` gives it pitch bend and its range, sustain, volume,
  expression and pressure as in the MIDI chart below.
- **Realtime.** Eight voices are built in `prepare` (the comb lines depend on the sample rate), nothing
  allocates on the audio thread, the noise, the random source and the sample and hold LFO are seeded from the
  patch seed, every output is bounded by 4 (the poly synth's soft limiter) and a render is the same bit for bit
  however it is cut into batches.

---

## Organ: `atomik.organ` (Instrument)

A drawbar organ: a tone generator with one sine wheel per semitone, nine drawbars, percussion, key click, a
vibrato and chorus scanner and an overdrive. Source: [crates/devices/src/organ.rs](../crates/devices/src/organ.rs).
It is polyphonic (16 keys), deterministic and allocation-free, and its stereo output goes straight into
the [Rotary Speaker](#rotary-speaker-atomikrotary-speaker-effect).

### Sockets

`notes_in` (notes in), `out_l`, `out_r` (audio out), `wheel_cv_out` (CV out, the mod wheel while `wheel.target` is
Rotary, else 0).

### Params

| Key | Name | Range | Default | Notes |
|---|---|---|---|---|
| `sound` | Sound | 0-6 | 0 | A factory sound (see Sounds); the device ignores it |
| `drawbar.16` | 16' | 0-8 | 8 | Footage 16', 12 semitones below the key |
| `drawbar.5_1_3` | 5 1/3' | 0-8 | 8 | 7 semitones above the key |
| `drawbar.8` | 8' | 0-8 | 8 | The key itself |
| `drawbar.4` | 4' | 0-8 | 0 | 12 semitones above |
| `drawbar.2_2_3` | 2 2/3' | 0-8 | 0 | 19 semitones above |
| `drawbar.2` | 2' | 0-8 | 0 | 24 semitones above |
| `drawbar.1_3_5` | 1 3/5' | 0-8 | 0 | 28 semitones above |
| `drawbar.1_1_3` | 1 1/3' | 0-8 | 0 | 31 semitones above |
| `drawbar.1` | 1' | 0-8 | 0 | 36 semitones above; silent while percussion is on |
| `perc.mode` | Percussion | Off, 2nd, 3rd | Off | The harmonic added at a key strike |
| `perc.decay` | Decay | Fast, Slow | Fast | 60 dB in 0.2 s or 0.9 s |
| `perc.level` | Perc level | Soft, Normal | Normal | Soft is 6 dB lower |
| `key.click` | Key click | 0 to 1 | 0.3 | The burst at a key press and release |
| `scanner.type` | Scanner | Off, V1-V3, C1-C3 | Off | Vibrato or chorus, by depth |
| `scanner.rate` | Scan rate | 4 to 9 Hz | 6.8 | |
| `out.drive` | Drive | 0 to 1 | 0 | Overdrive; 0 is bit-exact off |
| `out.level` | Level | -24 to +6 dB | 0 | A gain after the drive |
| `tone.leak` | Leakage | 0 to 1 | 0 | Crosstalk of the wheels a semitone either side of each partial, up to -30 dB; 0 is bit-exact off |
| `tone.fold` | Foldback | Off, On | Off | Partials above the top wheel fold down by octaves, the 16' of a low key folds up |
| `wheel.target` | Mod wheel | Off, Scanner, Rotary | Off | What CC 1 does: the scanner depth, or the speed of a rotary speaker patched to `wheel_cv_out` |
| `split.point` | Split point | 0 to 127 | 0 | The lowest key of the upper manual; the keys below it play the lower manual. 0 is off |
| `lower.drawbar.16`, `.5_1_3`, `.8`, `.4`, `.2_2_3`, `.2`, `.1_3_5`, `.1_1_3`, `.1` | 16' to 1' | 0 to 8 | 0, 0, 8, 5, 0, 0, 0, 0, 0 | The nine drawbars of the lower manual (ids 22 to 30) |
| `pedal.point` | Pedal top | 0 to 127 | 0 | The keys below it play the pedal bass. 0 is off |
| `pedal.16` | Pedal 16' | 0 to 8 | 8 | The pedal's 16' (the wheel an octave below the key) |
| `pedal.8` | Pedal 8' | 0 to 8 | 0 | The pedal's 8' (the wheel of the key) |
| `pedal.level` | Pedal level | -24 to +6 dB | 0 | The volume of the pedal |

### Behaviour (as built)

- **Tone generator.** One sine wheel for each semitone from 12 below key 0 to 36 above key 127, all
  phase-locked (rotating phasors, advanced with additions and multiplications only, so every platform
  makes the same bits) and started at phases that follow the device seed. Wheels above 45 % of the sample
  rate are left out: a high key loses its highest drawbars rather than aliasing. Keys that land on one
  pitch share a wheel (the 4' of key 60 and the 8' of key 72), so such partials add in phase.
- **Drawbars.** Footages 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3' and 1' at -12, +7, 0, +12, +19, +24,
  +28, +31 and +36 semitones from the key, in equal temperament. Position 0 is off, every step up is 3 dB
  louder and 8 is full level. A move glides over 10 ms.
- **Keys.** An organ key is on or off (velocity is ignored); its envelope opens in about 1 ms and closes in
  about 4 ms. A key struck again while it sounds keeps its voice; with all 16 voices taken the quietest
  released voice (else the oldest key) is reused. Sustain (CC 64), volume (CC 7) and expression (CC 11)
  work as in the [MIDI](#midi) chart; the bend and pressure are ignored, and so is the wheel unless
  `wheel.target` says otherwise. The master tune moves every wheel.
- **Manuals and pedal.** With `split.point` above 0 the organ has a second manual: a key below the split plays the
  nine `lower.drawbar.*` drawbars instead of the main ones, which now are the upper manual's. With `pedal.point`
  above 0 it has a pedal bass: a key below it plays only a 16' (an octave below the key) and an 8' (the key), nine
  positions each, at `pedal.level`. A key is a pedal key before it is a lower key, and its manual is decided
  when it is struck. The manuals share the one tone generator, the sixteen voices, the key click, the scanner and
  the output; the percussion belongs to the upper manual (a lower or pedal key does not strike it and has none).
  With both points at 0 every key is on the upper manual and the sound is bit for bit what it was. The panel draws
  the lower manual's nine drawbars in a row under the upper ones, in the same colours and with the same gestures, and
  the two pedal drawbars with a PEDAL block beside them; the split key, the pedal's top key and its level are knobs
  in the sections SPLIT KEY and PEDAL BASS.
- **Percussion.** The 2nd or 3rd harmonic (the 4' or the 2 2/3' wheel) of every sounding key of the upper manual,
  under one envelope that restarts only when an upper key is struck while none is held. The 1' drawbar is silent while
  percussion is on.
- **Key click.** A burst of high-passed noise at a key press (and a smaller one, 0.4 of it, at a release),
  4 ms to -60 dB. The noise follows the device seed.
- **Scanner.** A delay of 0.7 ms swung by a sine. V1 to V3 swing it by 0.12, 0.24 and 0.42 ms and use only
  the delayed signal; C1 to C3 mix the delayed and the direct signal half and half, with the right output
  a quarter turn behind for width. A change of type glides over 30 ms; Off passes the signal bit for bit.
- **Leakage and foldback.** `tone.leak` adds the wheels a semitone below and above every partial, each up to
  3 % (-30 dB) of it, under the partial's drawbar level and key envelope. `tone.fold` keeps the partials in the
  range of a 91-wheel generator (pitches 24 to 114, 32.7 Hz to 5.9 kHz): a partial above it folds down by
  octaves, the 16' of a key that would fall below it folds up by octaves. A change reaches sounding keys at once.
- **Mod wheel.** Scanner: the wheel scales the swing of the chosen scanner type from none to full (nothing to
  act on while the scanner is Off). Rotary: the wheel is sent on `wheel_cv_out`; patched to a rotary speaker's
  `speed_cv_in`, a wheel above half forces fast and below 0.3 gives back the speaker's own knob. The speaker needs
  no change and works alone as before.
- **Output.** The drawbar sum is scaled by 0.15 (one key at full registration stays below 1), then the
  scanner, the drive (a rational soft clipper with up to 18 dB of gain in front), the level and a soft
  limit that keeps every sample below 2, then volume and expression.
- **Idle.** With no key down or releasing, the key click spent and nothing that still has to glide (the drawbars,
  the scanner, the volume), the scan lines holding only zeros and the tone wheels settled (the per-batch
  normalisation changes no phasor), the organ says it is quiescent and the engine leaves it uncalled while it gets
  no note, controller or parameter message. It only moves the scanner phase and the fall of the percussion
  envelope on, with the same additions as a processed batch (the percussion decay multiplies a sum of nothing,
  so it does not keep the organ awake), and every output is `+0.0` either way. A mod wheel above zero on the
  rotary speed holds a value on `wheel_cv_out` and keeps the organ awake. The default patch rests 28 batches
  after the last key is released (about 37 ms). The audio is bit for bit the same.

### Sounds

`sound` selects a factory sound, a value for every param but `sound`
([organ/sounds.rs](../crates/devices/src/organ/sounds.rs), listing what differs from the init sound). As
for the FM synth, the device ignores the param and the app turns a `SetParam` of `sound` into one
`Command::Batch`, so one undo brings back everything it changed.

| Sound | Registration | Idea |
|---|---|---|
| Init | 888 000 000 | The three lowest footages, nothing else |
| Jazz | 888 000 000 | Fast third-harmonic percussion, full chorus, a little drive |
| Full | 888 888 888 | Every drawbar out, a deep vibrato and some overdrive |
| Rock | 888 800 000 | Bright and driven, a medium vibrato, a firm key click |
| Mellow | 008 603 000 | A soft flute-like tone with a light chorus |
| Church | 608 604 002 | A pipe-like stack of octaves and fifths, no scanner |
| Vintage | 868 400 006 | A worn tonewheel sound: leakage, foldback, a medium chorus and a little drive |

### Tests

The unit tests measure each drawbar at its equal-tempered frequency and amplitude, the 3 dB steps, shared
wheels, chords, the wheel limit at 44.1, 48 and 96 kHz, the voice limit and stealing (against a render
without the stolen key), release to exact silence, percussion (harmonic, decay times, level, trigger rule),
key click, the scanner sidebands against the Bessel values, drive, level, master tune, leakage at the neighbouring
wheel frequencies, foldback at the top and bottom wheel, the mod wheel on the scanner depth and on a rotary
speaker, the pedal and volume contracts, determinism and reset, every param at its extremes and the
factory sounds. A proptest in
[bounded_tests.rs](../crates/devices/src/bounded_tests.rs) drives random params and notes at 44.1, 48, 88.2,
96 and 192 kHz, and
[crates/render/tests/organ.rs](../crates/render/tests/organ.rs) bounces the organ into the rotary speaker at
every host block size.

---

## Plucked Strings: `atomik.plucked` (Instrument)

A physical-model instrument for guitars, basses, banjos, mandolins and harps: each key plucks a waveguide
string that rings, bends and is damped like one, and the sum goes through the body of the chosen instrument.
Source: [crates/devices/src/plucked.rs](../crates/devices/src/plucked.rs); the string, the pick and the
bodies are in [crates/dsp/src/pluck.rs](../crates/dsp/src/pluck.rs) and
[pluck/body.rs](../crates/dsp/src/pluck/body.rs). It is polyphonic (16 keys), deterministic and
allocation-free. Playing techniques reach it through the per-note expression of the notes (see below), so a
bend, a slide, a vibrato, a palm mute or a harmonic that a clip carries sounds without any other cable.

### Sockets

`notes_in` (notes in), `out_l`, `out_r` (audio out).

### Params

| Key | Name | Range | Default | Notes |
|---|---|---|---|---|
| `body` | Body | None, Steel, Nylon, Electric, Bass, Upright, Ukulele, Banjo, Mandolin, Resonator, Harp | Steel | The instrument body the sum goes through |
| `brightness` | Brightness | 0 to 1 | 0.55 | The loop low-pass, 4 to 256 times the pitch |
| `pick.position` | Pick position | 0 to 1 | 0.3 | Where the string is struck, 3 % to 50 % of its length |
| `pick.hardness` | Pick hardness | 0 to 1 | 0.5 | The excitation's cutoff, 1.2 to 15 kHz |
| `decay` | Decay | 100 ms to 20 s | 3 s | 60 dB fall of the fundamental at A3, shorter for higher keys |
| `sustain` | Sustain | 0 to 1 | 0.35 | The release: 0 is a quick finger mute, 1 is let-ring |
| `palm_mute` | Palm mute | 0 to 1 | 0 | Short, dark notes; the slide expression of a note adds to it |
| `stiffness` | Stiffness | 0 to 1 | 0.2 | Dispersion: the higher partials run sharp (bell-like at 1) |
| `course.mode` | Course | Single, Unison, Octave | Single | A second string per key |
| `course.detune` | Course detune | 0 to 50 cents | 6 | Spread of a unison pair; detune of the octave string |
| `body.mix` | Body mix | 0 to 1 | 0.6 | How much of the body's filtering is heard |
| `out.gain` | Output gain | -24 to +12 dB | 0 | After the body |
| `stereo.width` | Stereo width | 0 to 1 | 0.4 | Spreads the keys and the strings of a course |
| `vel.sens` | Velocity | 0 to 1 | 0.7 | How much the velocity sets level and brightness |
| `bend.range` | Bend range | 0 to 24 semitones | 2 | The pitch-bend range (RPN 0 changes it) |

### Behaviour (as built)

- **String.** A delay line closed on itself through a loop filter (an extended Karplus-Strong waveguide). Each
  sample reads the line with a four-point Lagrange interpolator, runs through up to four first-order allpass
  sections (dispersion) and a one-pole low-pass, and is scaled by the loop gain. The gain gives the decay: the
  fundamental falls by 60 dB in `decay` (scaled by `(220 Hz / f)^0.35`, so higher keys die sooner). The low-pass
  cutoff is `f * 2^(2 + 6 * brightness)`, so a note keeps its character over the keyboard. The line is shortened
  by the exact phase delay of the low-pass and of the allpass chain at the fundamental (computed in `f64` with a
  deterministic arctangent), so the pitch is within a fraction of a cent of the key at 44.1, 48 and 96 kHz over
  MIDI 28 to 100 (tested with the tuner's detector and an exact spectral fit). The allpass coefficient is
  `-0.95 * stiffness`; where the line would get too short for it (high keys) it is halved until it fits.
- **Pick.** A burst of noise as long as the string's period, through a one-pole low-pass (the cutoff is
  `1.2 kHz * 2^(3.6 * hardness)`, lowered for a soft strike) and a feed-forward comb at the pick position (the
  partials with a node at the plucked point are cancelled). The noise is a function of the device seed, the key
  and a note counter. `vel.sens` takes the level from `1 - sens + sens * velocity` and dulls a soft strike.
- **Voices.** 16. A key takes a free voice; with none free the quietest released voice (else the oldest) is
  stolen and fades out over 2 ms before the new note starts. A key struck again while its string still rings
  plucks the same string again (no click, no voice used). Sustain (CC 64), volume (CC 7), expression (CC 11),
  pitch bend and its range (`bend.range` or RPN 0) work as in the [MIDI](#midi) chart; the mod wheel and
  pressure are ignored. The master tune shifts every string.
- **Release.** A key-off damps the string like a finger: the fall of 60 dB takes `50 ms * (decay / 50 ms)^sustain`.
  A released voice is freed when it is inaudible.
- **Palm mute.** `palm_mute` (or the larger of it and the note's slide expression) divides the decay by up to 10
  (`2^(-3.3 * amount)`) and darkens the loop by up to 75 %.
- **Course.** Unison adds a second string, `course.detune` cents apart, half of it either side (both at 0.707);
  Octave adds one an octave up (level 0.5) detuned by `course.detune`. The mode is read when a note starts.
- **Body.** A cascade of up to six peaking, shelving and pass sections per body, run on both channels and mixed
  in parallel with the dry sum by `body.mix`; None is a bit-exact bypass.
- **Output.** The sum goes through volume and expression, a DC blocker (8 Hz), the body, the output gain and a
  soft limit (linear up to 2). `stereo.width` places a key between left (low) and right (high), up to 60 % of
  the width, and the two strings of a course 15 % either side.

### Per-note expression

How the expression lanes of a note reach the strings (see also
[Per-note expression (MPE)](#per-note-expression-mpe)):

- **Tuning** (semitones) adds to the pitch beside the bend. A change glides over 6 ms (the delay length ramps
  linearly), so a bend curve with sparse points does not click; in the first 64 samples of a note it applies at
  once, so a pre-bend starts on pitch.
- **Slide** (0 to 1) is the palm-mute amount of that note.
- **Pressure** is a technique code, read when the note starts: below 0.25 a normal note, 0.25 to 0.75 a
  harmonic, above that a dead note. The constants `EXPR_HARMONIC` (0.5) and `EXPR_DEAD` (1.0) in
  [plucked.rs](../crates/devices/src/plucked.rs) are the values to send. A harmonic is struck with a pick
  limited to 2.5 times the pitch of the note and a loop at 35 % of the brightness: the pitch is the tuning of
  the note (the octave, fifth or other partial the technique renderer adds) and it rings nearly pure. A dead
  note is a noise burst into a string damped to a 45 ms fall: a short, unpitched click. Both ignore the pick
  position. Channel and key pressure are not used.

### Panel

The panel is the generated one with its own sections, in the order a string is played: STRING (decay,
sustain, brightness, stiffness, palm mute), PLUCK (position, hardness), COURSE (mode, detune), BODY (the body
as a pick list of its eleven names, and the mix), OUTPUT (gain, width) and PLAY (velocity sensitivity, bend
range). The device has nothing to draw, so it has no display of its own, the way the effects and the organ have
none; a custom panel would only have repeated what the sections already say. See
[plucked_panel.rs](../crates/ui/src/plucked_panel.rs).

### Factory patches

Fourteen patches of the category Plucked, each a table of params in the app's factory tables:

| Patch | Body | Character |
|---|---|---|
| Steel Acoustic | Steel | Medium pick, bright, 3.5 s ring |
| Nylon Classical | Nylon | Fingertips, dark and round |
| Clean Electric | Electric | Hard pick, long even ring; follow it with the Guitar Amp |
| Muted Electric | Electric | Palm mute 0.8, a short chug |
| Electric Bass Finger | Bass | Soft attack, round |
| Electric Bass Pick | Bass | Hard, bright attack |
| Upright Bass | Upright | Woody thump, stops on release |
| Ukulele | Ukulele | Light and bright, short ring |
| Banjo | Banjo | Hardest pick, brightest, a little stiffness |
| Mandolin | Mandolin | Unison pair, 12 cents apart |
| 12-String | Steel | Octave course, wide |
| Bouzouki | Mandolin | Octave course |
| Dobro | Resonator | Stiffness 0.4, bend range 12 |
| Harp Pluck | Harp | Soft, 6 s ring |

Each peaks between -6 and -1 dBFS at full velocity on a phrase in its own range (a test checks it) and falls
by 30 dB within eight seconds. `atomik_devices::plucked::factory_patch_for(instrument_id)` names the patch for
an instrument of the tab catalogue (`guitar6`, `bass4`, `banjo5`, ...; an unknown id gets Steel Acoustic), and
`INSTRUMENT_PATCHES` is the whole table.

Importing a tab file (File > Import > Tab or Score File..., the file browser, a drop) puts every fretted track on a
new Plucked Strings device that has the patch of its instrument loaded, in the same undo step as the tracks: a bass
is Electric Bass Finger, a banjo Banjo, a ukulele Ukulele, a 12-string guitar 12-String. Percussion tracks keep
the plain import instrument. Changing a clip's instrument in the Tab Editor changes the tab, not the device.

### Tests

The unit tests in [plucked/tests.rs](../crates/devices/src/plucked/tests.rs) and
[pluck/tests.rs](../crates/dsp/src/pluck/tests.rs) measure the pitch over MIDI 28 to 100 at 44.1, 48 and
96 kHz (an exact spectral fit under 1 cent, the tuner's detector within its own resolution), the fall of 60 dB
against `decay`, the finger mute and let-ring release, palm mute by param and by slide expression, a bend by
expression (no step larger than the plain note's, and the final pitch to a cent), a pre-bend, harmonics (pitch
and purity), dead notes, velocity, hardness, brightness, stiffness (sharp partials, tuned fundamental), the pick
comb, the bodies and their bypass, the course, the stereo spread, the voice limit with stealing and its fade, a
repeated key, the pedal, volume, expression and bend-range contracts, a note shifted by whole batches, bit
identical repeats and the seed, denormal-free tails, every param at its extremes and a storm of random notes and
expression at two sample rates, all under the allocation guard. A proptest in
[bounded_tests.rs](../crates/devices/src/bounded_tests.rs) drives random params and notes at 44.1, 48, 88.2,
96 and 192 kHz, and [crates/render/tests/plucked.rs](../crates/render/tests/plucked.rs) bounces a strummed patch at
every host block size.

---

## Physical Model: `atomik.physical` (Instrument)

A physical-modelling instrument made of two parts that a key brings together: a **resonator** that the key tunes
and an **exciter** that sets it going. The resonators are a string, a struck bar and a pipe; the exciters are a
pluck, a strike, a bow, a breath and the sound on the device's own audio input. Every pair makes a sound, and the
pairs that are real instruments (a plucked or bowed string, a mallet on a bar, a reed pipe or a flute) are the
ones that have a model of their own behind them. Source:
[crates/devices/src/physical.rs](../crates/devices/src/physical.rs); the blocks are in
[crates/dsp/src/physical.rs](../crates/dsp/src/physical.rs) and, for the string and the pick,
[pluck.rs](../crates/dsp/src/pluck.rs). It is polyphonic (up to 16 keys), deterministic and allocation-free.
An original design from the textbook of digital waveguides and modal synthesis; Plucked Strings above stays as it
is.

### Sockets

`notes_in` (notes in), `in_l` and `in_r` (the audio the input exciter plays; a mono input on `in_l` alone feeds
both sides, with both cabled the input is their mean), `out_l`, `out_r` (audio out).

### Params

The ids are the indices in this order.

| Key | Name | Range | Default | Notes |
|---|---|---|---|---|
| `voices` | Voices | 1 to 16 | 8 | Keys that can sound at once |
| `model` | Resonator | String, Struck bar, Pipe | String | The resonator; read when a note starts |
| `exciter` | Exciter | Pluck, Strike, Bow, Breath, Input | Pluck | What sets it going; read when a note starts |
| `res.decay` | Decay | 50 ms to 20 s | 2.5 s | 60 dB fall of the fundamental at A3, shorter for higher keys (a pipe: as set) |
| `res.brightness` | Brightness | 0 to 1 | 0.55 | The loss of the loop (string, pipe) or of the higher modes (bar) |
| `res.release` | Release | 20 ms to 20 s | 600 ms | The most a 60 dB fall may take once the key is up (the damper) |
| `exc.position` | Position | 0 to 1 | 0.3 | Where a pluck or a strike lands, or a bow sits (see below) |
| `exc.hardness` | Hardness | 0 to 1 | 0.5 | The pick's cutoff, or how short the mallet's contact is |
| `exc.attack` | Attack | 5 ms to 2 s | 60 ms | How long a bow, a breath and the input take to rise |
| `vel.sens` | Velocity | 0 to 1 | 0.7 | How much the velocity sets level and strength |
| `press.amount` | Pressure | 0 to 1 | 0.5 | How much key pressure adds to the bow pressure and the breath pressure |
| `string.stiffness` | Stiffness | 0 to 1 | 0.2 | Dispersion: the higher partials run sharp (bell-like at 1) |
| `bar.tuning` | Bar tuning | Free bar, Marimba, Bell, Harmonic | Marimba | The partials of the bar |
| `bar.material` | Bar material | 0 to 1 | 0.6 | Wood (0: the higher modes die at once) to metal (1: they ring) |
| `pipe.type` | Pipe type | Reed, Flute | Reed | Closed at one end with a reed, or open at both with a jet |
| `breath.pressure` | Breath pressure | 0 to 1 | 0.65 | The blowing pressure; a reed sounds above about 0.35 |
| `breath.noise` | Breath noise | 0 to 1 | 0.2 | The noise of the breath |
| `breath.stiffness` | Reed / jet | 0 to 1 | 0.5 | The stiffness of the reed, or how much the jet amplifies |
| `bow.pressure` | Bow pressure | 0 to 1 | 0.5 | Light (0, a squeaky bow) to heavy (1, a grinding one) |
| `bow.speed` | Bow speed | 0 to 1 | 0.5 | The speed of the bow |
| `input.level` | Input level | -60 to +12 dB | 0 | The level of the input exciter |
| `body` | Body | None, Steel, Nylon, Electric, Bass, Upright, Ukulele, Banjo, Mandolin, Resonator, Harp | None | The instrument body the sum goes through |
| `body.mix` | Body mix | 0 to 1 | 0.6 | How much of the body's filtering is heard |
| `out.gain` | Output gain | -24 to +12 dB | 0 | After the body |
| `out.width` | Stereo width | 0 to 1 | 0.4 | Spreads the keys, low to the left and high to the right |
| `bend.range` | Bend range | 0 to 24 semitones | 2 | The pitch-bend range (RPN 0 changes it) |

### Behaviour (as built)

- **String.** The loop of Plucked Strings (`PluckString` in [pluck.rs](../crates/dsp/src/pluck.rs)): a delay line
  read with a four-point Lagrange interpolator, up to four allpass sections (`string.stiffness`) and a one-pole
  low-pass (`res.brightness`), scaled by a loop gain that gives the decay. The line is shortened by the exact phase
  delay of the loss and of the dispersion at the fundamental, so the pitch is within a fraction of a cent at every
  sample rate. A bowed string is a different loop, in two parts: a line from the nut to the bow and one from the
  bow to the bridge (the loss and the dispersion are in the bridge path), with the friction at the bow; the bow
  sits at `0.04 + 0.3 * exc.position` of the string from the bridge. The sound of a bowed string is the wave on its
  way to the bridge.
- **Bar.** Twelve two-pole resonators (`Bar` in [physical.rs](../crates/dsp/src/physical.rs)) at the ratios of
  `bar.tuning`: the free bar of the uniform beam (1, 2.756, 5.404, 8.933...), a marimba bar (1 : 4 : 10 : 18...), a
  bell without its hum (1, 1.19, 1.5, 2...) and the harmonic series. The first mode is at the pitch of the key.
  Each mode decays at the rate of `res.decay` plus a loss that grows with the square of its frequency and that
  `bar.material` and `res.brightness` set; its level follows where the bar is struck (`exc.position`: 0 at an end,
  1 in the middle, which loses the even modes) and falls with the square root of its ratio. The coefficients and
  states are `f64`, so a low bar is in tune at 192 kHz, and modes above 45 % of the sample rate or 20 kHz are left
  out, so the sound does not depend on the sample rate.
- **Pipe.** The string's loop closed as a pipe (`Bore` in [physical.rs](../crates/dsp/src/physical.rs)). A **Reed**
  pipe is closed at one end: half a period round the loop, the sign turned, so the odd partials. A **Flute** is open
  at both ends: a whole period, with a jet delay of 30 % of it in the loop. The line is shortened by the exact delay
  of the loss and of the jet. Blown (the Breath exciter), the reed is the pressure-difference table of Smith with a
  slope of `0.1 + 0.4 * breath.stiffness` and the jet is a cubic whose gain grows with the breath; the breath rises
  over `exc.attack` and has its noise from `breath.noise` (a flute always has a little, so that it starts). The
  value in the loop is held to +-4 and the pipe's output has its own DC blocker.
- **Exciters.** *Pluck*: a burst of noise as long as the period through a low-pass (`1.2 kHz * 2^(3.6 *
  hardness)`, lowered for a soft strike) and a comb at the position (string and pipe: `0.03 + 0.47 * position` of
  the length, which cancels the partials with a node there). *Strike*: a half-sine pulse of the mallet's contact
  time (`0.3 ms * 2^(4.5 * (1 - hardness))`, 7 ms soft to 0.3 ms hard, shorter for a harder blow) whose sum is the
  same whatever the hardness, so a hard mallet is brighter and not louder. *Bow*: the stick-slip friction
  `d * (|slope * d| + 0.75)^-4` of the difference `d` between the speed of the bow and of the resonator, the slope
  going from 5 (light) to 1 (heavy) with `bow.pressure`; the bow takes up only a share of the difference so the
  loop cannot grow. On a bar the bow reads the speed of the lowest three modes. *Breath*: on a pipe the reed or the
  jet, on a string or a bar a band of noise that the resonator rings with. *Input*: the audio on `in_l` and
  `in_r` (limited to +-4 and scaled by `input.level` and the velocity) drives the resonator of every key held. A
  bow, a breath and the input rise over `exc.attack` while a key is held and fall over `res.release` after it.
- **Release.** A key-off damps the resonator: the fall of 60 dB takes at most `res.release` (a long release lets it
  ring), and the bow, the breath and the input fall away over the same time. A released voice is freed when it is
  inaudible.
- **Voices.** Up to `voices`. A key takes a free voice; with none free the quietest released voice (else the oldest)
  is stolen and fades out over 2 ms before the new note starts. A key struck again while its voice sounds excites
  that resonator again (no click, no voice used). Sustain (CC 64), volume (CC 7), expression (CC 11), pitch bend and
  its range (`bend.range` or RPN 0) work as in the [MIDI](#midi) chart; the mod wheel is ignored. The master tune
  shifts every key.
- **Tuning.** Within a cent for a plucked or struck string and for a struck bar over MIDI 28 to 100 at 44.1, 48, 96
  and 192 kHz (an exact spectral fit); a blown reed within 1 cent and a blown flute within 5 cents (the jet's
  nonlinearity pulls it a little); a bowed string within 8 cents (the stick-slip pulls it a little at the top of
  the keyboard).
- **Body.** A cascade of up to six peaking, shelving and pass sections per body (the bodies of Plucked Strings),
  mixed in parallel with the dry sum by `body.mix`; None is a bit-exact bypass.
- **Output.** The sum goes through volume and expression, a DC blocker (8 Hz), the body, the output gain and a soft
  limit (|x| < 4 whatever the params and the input are). `out.width` places a key between left (low) and right
  (high), up to 60 % of the width.
- **Idle.** With no voice taken or waiting and nothing sounded for 0.6 s (the body and the DC blocker are cleared
  then, so the output is exactly zero from there), the device says it is quiescent and the engine leaves it
  uncalled while its inputs are silent and nothing reaches it; a skipped batch is bit for bit a processed one.
- **Deterministic.** Each note seeds its noise from the patch seed, the key and a note counter, so two renders of
  the same notes are the same samples at every host block size, with the plugin sandbox on or off.

### Per-note expression

- **Tuning** (semitones) adds to the pitch beside the bend. A change glides over 6 ms, so a bend curve with sparse
  points does not click; in the first 64 samples of a note it applies at once, so a pre-bend starts on pitch.
- **Slide** (0 to 1) moves the strike or pluck position of that note towards the middle.
- **Pressure** (and channel and key pressure: the larger of the three) adds `press.amount` of itself to the bow
  pressure and to the breath pressure, so a swell on a key is a crescendo of a bow or a breath. A plucked or
  struck note does not read it.

### Panel

The panel is the generated one with its own sections, in the order a sound is made: INSTRUMENT (voices, resonator,
exciter), RESONATOR (decay, brightness, release), EXCITER (position, hardness, attack), then STRING (stiffness),
BAR (tuning, material), PIPE (type), BREATH (pressure, noise, reed / jet), BOW (pressure, speed) and INPUT (level),
BODY, OUTPUT (gain, width) and PLAY (velocity, pressure, bend range). See
[physical_panel.rs](../crates/ui/src/physical_panel.rs).

### Tests

The unit tests in [physical/tests.rs](../crates/devices/src/physical/tests.rs) and
[the blocks' tests](../crates/dsp/src/physical/tests.rs) measure the pitch of every resonator over the keyboard at
44.1, 48, 96 and 192 kHz, the fall of the decay, the damper, the strike position and hardness, the material and
tunings of the bar, the bow (held, then stopped; its pressure), the breath (the threshold of a reed, the noise),
the input exciter (on and off the pitch of the key), a bend and a pre-bend, velocity, the body, the stereo spread,
the voice limit with stealing and its fade, the pedal, volume, expression and bend-range contracts, the rest and
its bit-identical skip, determinism, and every param at its extremes under the allocation guard for every pair. A
proptest in [qa_devices.rs](../crates/devices/tests/qa_devices.rs) drives random params, notes, pressure and loud
input at 44.1, 48, 96 and 192 kHz and [bounded_tests.rs](../crates/devices/src/bounded_tests.rs) at three rates;
[crates/render/tests/physical_demo.rs](../crates/render/tests/physical_demo.rs) bounces patches at every host block
size and [idle_instruments.rs](../crates/render/tests/idle_instruments.rs) bounces with the skip on and off.

---

## Wavetable Synth: `atomik.wavetable-synth` (Instrument)

A wavetable synthesizer with up to 16 voices. Each voice has two wavetable oscillators (each reads
one of twelve factory tables, or a table imported from a sample, at a frame position you can morph, and
each can morph between two tables), a sub sine and noise, up to seven unison copies of each oscillator spread
across the stereo field (oscillator 2 can have its own unison settings), a stereo pair of 12 dB/oct state-variable
filters, an amp envelope and a mod envelope. One global LFO and the mod envelope can move both frame
positions, both morphs, the cutoff and the pitch. An imported or drawn table can have 16, 32 or 64
frames. Source:
[crates/devices/src/wavetable_synth.rs](../crates/devices/src/wavetable_synth.rs); the tables are in
[crates/dsp/src/wavetable.rs](../crates/dsp/src/wavetable.rs).

### Tables

Every table is a row of 16 frames; `position` 0 is the first frame and 1 the last, and between two
frames the output is their linear blend, so a sweep of the position is continuous. The tables are
generated in code (nothing is read from a file) and are band-limited: each frame is stored once per
octave of bandwidth (1023, 512, 256, ... 1 harmonics), and the oscillator reads the richest level
whose top harmonic stays below Nyquist for its highest frequency (the pitch with its modulation,
plus the detune of the widest unison copy), so the output does not alias. Each frame is scaled to a
peak of 1.

| Index | Name | The 16 frames |
|---|---|---|
| 0 | `saw>square` | A falling saw whose even harmonics fade out, ending as a square |
| 1 | `pulse width` | A pulse narrowing from 50 % to 5 % |
| 2 | `sine>saw` | A sine that gains one harmonic per frame (1/h amplitudes), ending as a saw |
| 3 | `sine>hollow` | The same with the odd harmonics only, ending as a square |
| 4 | `triangle>saw` | A triangle blended into a falling saw |
| 5 | `vowels` | Three formant peaks sliding through a, e, i, o, u (written for a 110 Hz cycle) |
| 6 | `harmonic sweep` | A resonant peak climbing from the fundamental to the 32nd harmonic |
| 7 | `sync sweep` | A saw synced to a master cycle, the slave running 1 to 8 times per cycle |
| 8 | `fm 1:2` | Phase modulation, modulator at twice the carrier, index 0 to 6 |
| 9 | `fm 1:3` | Phase modulation, modulator at three times the carrier, index 0 to 5 |
| 10 | `digital` | Four seeded random spectra (harmonics 1 to 48) crossfaded |
| 11 | `organ` | Drawbar partials 1, 2, 3, 4, 5, 6 and 8 whose levels swell in turn |
| 12 | `imported` | The sample dropped on the device, cut into frames (see "Imported table") |

The table choice opens a pick list on a click (a right-click steps back). A change of table does
not click: every sounding voice keeps reading the old table and fades it out over 12 ms while the
new one fades in, at the same phase.

### Morph between two tables

Each oscillator has a second table (`oscN.table_b`, any of the 13 choices) and a `oscN.morph` from 0 (table A
alone) to 1 (table B alone). The oscillator reads both tables at the same frame position and phase and blends the
two readings linearly by the morph, so the frame position and the morph are two independent sweeps: the position
moves through the frames of both tables, the morph moves from one table to the other. The morph of a voice is
`oscN.morph` + `env.mod.to_morphN` × mod envelope + `lfo.to_morphN` × LFO, clamped to 0..1, evaluated every 16
samples and ramped between (as the position is). A change of table B crossfades over 12 ms like a change of
table A. At a morph of 0 the second table is not read at all and the output is bit for bit what it was before
the morph existed (the default, so old patches sound the same); with a morph above 0 the oscillator costs about
twice as much.

### Imported table

Drop a WAV (or any sample file the sampler reads) on the panel, or choose it in the file browser,
and the `imported` table plays it. The device takes one sample: a second drop replaces the first
(one undo step), a second file of a multi-file drop is named and left out. The sample reaches the
device through its sample map like the convolver's impulse; it is saved with the project's audio and
its trim (`start` and `end` of the zone, as set in the sample editor) picks the part that is used.
The channels are averaged. The part is cut into frames of 2048 samples (a remainder shorter than a
frame is dropped): a sample of one frame or less is one cycle of any length, stretched to the frame
length; a sample of more frames than the table has contributes that many evenly spaced frames, and one
with fewer repeats the nearest frame. The table has 16 frames unless `table.frames` says 32 or 64 (a choice
of the device; the factory tables always have 16), so `position` morphs through them. Each frame is
analysed, scaled to a peak of 1 and stored once per octave of bandwidth like the factory tables, so
an imported table does not alias either. The table is built where the sample map is built (off
the audio thread, a few hundred small FFTs), live and in a bounce alike. While the device has no
sample, the imported table is silent and its display asks for one. A new sample replaces the table
at once, without a fade. A change of `table.frames` builds the table again from the same sample. A table of
64 frames holds about 2.6 MB, held by the sample map.

### Table editor

A click on a table display of the panel opens the editor (a panel over the window; Escape closes it).
It edits the device's one table as up to 16, 32 or 64 **key frames** (as many as the table has frames: the
`table.frames` choice). The list shows sixteen rows and scrolls with the wheel and with the selection. Every
finished gesture stores the table
as the device's sample in one undo step, so an edit saves with the project, reloads, undoes and
redoes like a dropped sample; while the panel is open it follows undo and redo.

- **Stored form.** The key frames are baked into the 16 (or 32, or 64) frames of 2048 samples that the synth cuts
  a sample into: key frame `i` of `n` sits at frame `round(i * (frames - 1) / (n - 1))` and the frames between two
  keys are their linear blend (the blend the synth plays between stored frames), so a table of four
  key frames morphs over the whole position range. The result is one mono asset of 32768 samples (for 16
  frames), named `Table frames N aligned` (or `plain`) so that reopening the editor shows the `N` key frames
  again and not their blends. Each frame still plays at full level, as for every imported table.
  A device with no sample starts the editor from four frames of the table oscillator 1 shows; the
  first edit stores them.
- **Draw.** A press and a drag in the box set the samples under the pointer along straight lines;
  Escape during a stroke puts the frame back. The BRUSH button steps through four brushes. **Pencil** is the
  line above. **Smooth** moves the samples near the stroke towards the mean of their neighbours (13 samples), more
  where the stroke passes, falling away to nothing 64 samples from it: dragging back and forth over a place
  smooths it further. **Harmonic** draws the stroke as the pencil would, keeps the first 12 harmonics of that
  drawing and puts them in near the stroke, so the stroke comes out as a clean, rounded curve and the rest of the
  frame stays as it was. **Noise** adds noise near the stroke, as loud as the stroke is far from the middle line
  (a stroke on the line adds nothing, one at the top or bottom adds the most) and fading with the distance; each
  step of a stroke draws different noise, and the same sequence of strokes always draws the same.
  Smooth, harmonic and noise act on the 64 samples either side of the stroke, round the cycle (the end meets
  the start); nothing farther moves.
- **Harmonics.** One bar per harmonic 1 to 64 sets its level (0 to 1.5) and a dot under it its phase
  (in cycles of that harmonic). A drag across several bars sets each. Only the harmonic you touch
  changes; the others, also those above 64, stay as they were. A frame can be rebuilt from harmonics
  alone with the additive code the bars use (`rebuild`).
- **Frame list and processes.** ADD puts the blend of the selected frame and the next after it, DUP a
  copy, DEL removes a frame (one stays), UP and DOWN move it. NORM scales the frame to peak 1, DC takes
  the offset out, INV flips the polarity, REV plays the cycle backwards, SMOOTH rounds it off; the
  ALL toggle applies them to every frame.
- **Phase-safe morph.** Two frames whose fundamentals are out of phase cancel it half way through a
  blend. With PHASE-SAFE on, every frame is shifted in time when the table is stored until its
  fundamental has phase 0 (harmonic `h` turns by `h` times as much, so the shape is the same and so
  is the sound of the frame alone). The line under the controls names the pairs of frames whose
  fundamental cancels by more than 3 dB without it, names a frame with no fundamental (which cannot
  be aligned), and otherwise shows the worst level dip of the morph between neighbouring frames (the
  RMS of the blend against the straight line between the RMS of the two ends). The alignment is
  plain arithmetic on the harmonics, so the stored table is the same on every platform. The drawn
  shape of a frame is shifted when the table is stored with PHASE-SAFE on.
- **Cleanup of a dropped sample.** For a table made from a sample the panel shows the length of one
  cycle (the first strong peak of the normalised autocorrelation of the middle of the sample, 16 to
  4096 samples) and its pitch. CUT cuts the sample again with one cycle per frame (each cycle
  stretched to a frame with a four-point Hermite read, at most 16 evenly spaced) and drops silent and
  near-identical frames (a difference under 5 % of the louder frame's RMS, after both are aligned),
  one undo step. DEDUPE does the same drop on the frames the panel holds. EDGE makes the end of each
  cycle meet its start: the chosen number of samples (32 to 512, the number beside the button cycles
  it) are blended into the start, and the shorter cycle is stretched back to a frame. USE OSC 1 sets
  the table choice of oscillator 1 to `imported`.

The maths is in [crates/dsp/src/wavetable/edit.rs](../crates/dsp/src/wavetable/edit.rs), the panel in
[crates/ui/src/wavetable_editor.rs](../crates/ui/src/wavetable_editor.rs) and the storing in
[crates/app/src/app_core_wavetable.rs](../crates/app/src/app_core_wavetable.rs). Three factory
patches use a drawn table: Drawn Bell Morph, Aligned Saw Pad and Table Sub Morph.

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Note on, note off, all-notes-off, pitch bend, the mod wheel (CC 1), sustain (CC 64), volume (CC 7), expression (CC 11), pressure and RPN 0 (see "MIDI") |
| `cutoff_cv_in` | CV | in | Clamped to −1..+1. +1 raises the cutoff by `cv.cutoff_amount` octaves. |
| `pitch_cv_in` | CV | in | Raises the pitch of every voice by `pitch_cv_trim` × 24 semitones at CV +1. |
| `position_cv_in` | CV | in | Adds `cv.position_amount` × CV to the frame position of both oscillators (result clamped to 0..1). |
| `resonance_cv_in` | CV | in | Adds `filter.resonance_cv_trim` × CV to the normalised resonance (result clamped to 0..1). |
| `level_cv_in` | CV | in | Scales the output by `master.level_cv_trim` × 24 × CV decibels. |
| `pan_cv_in` | CV | in | Balances the stereo output by `pan_cv_trim` × CV (−1 = left, +1 = right). |
| `out_l` | Audio | out | Left output |
| `out_r` | Audio | out | Right output: identical to `out_l` unless `unison.spread` moves copies apart or `pan_cv_in` is cabled |
| `lfo_cv_out` | CV | out | The global LFO, bipolar −1..+1, written every sample (an idle device with no cable here does not evaluate it) |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `osc1.table` | 0–12: the table names above | 0 (`saw>square`) | choice | Linear | yes |
| `osc1.position` | 0 to 1 | 0 | percent | Linear | no |
| `osc1.octave` | −3 to 3 | 0 | octaves | Linear | yes |
| `osc1.semi` | −12 to 12 | 0 | semitones | Linear | yes |
| `osc1.fine` | −50 to 50 | 0 | cents | Linear | no |
| `osc1.level` | 0 to 1 | 0.7 | percent | Linear | no |
| `osc2.table` | 0–12 | 1 (`pulse width`) | choice | Linear | yes |
| `osc2.position` | 0 to 1 | 0.25 | percent | Linear | no |
| `osc2.octave` | −3 to 3 | 0 | octaves | Linear | yes |
| `osc2.semi` | −12 to 12 | 0 | semitones | Linear | yes |
| `osc2.fine` | −50 to 50 | 7 | cents | Linear | no |
| `osc2.level` | 0 to 1 | 0.5 | percent | Linear | no |
| `mix.sub` | 0 to 1 (a sine one octave below the key) | 0 | percent | Linear | no |
| `mix.noise` | 0 to 1 (white noise) | 0 | percent | Linear | no |
| `unison.voices` | 1 to 7 copies of each oscillator (of oscillator 1 when the mode is `separate`) | 1 | none | Linear | yes |
| `unison.detune` | 0 to 100 (the widest copy, each way) | 20 | cents | Linear | no |
| `unison.spread` | 0 to 1 (the widest copy, each way) | 0.5 | percent | Linear | no |
| `filter.mode` | 0–2: LP12, BP12, HP12 | 0 (LP12) | choice | Linear | yes |
| `filter.cutoff` | 20 to 20 000 | 8000 | Hz | Exp | no |
| `filter.resonance` | 0 to 1 | 0.2 | percent | Linear | no |
| `filter.env_amount` | −1 to 1 (±6 octaves) | 0.3 | none | Linear | no |
| `filter.key_track` | 0 to 1 | 0.5 | percent | Linear | no |
| `env.amp.attack` | 0.5 to 10 000 | 2 | ms | Exp | no |
| `env.amp.decay` | 0.5 to 10 000 | 200 | ms | Exp | no |
| `env.amp.sustain` | 0 to 1 | 0.7 | percent | Linear | no |
| `env.amp.release` | 0.5 to 10 000 | 300 | ms | Exp | no |
| `env.mod.attack` | 0.5 to 10 000 | 2 | ms | Exp | no |
| `env.mod.decay` | 0.5 to 10 000 | 600 | ms | Exp | no |
| `env.mod.sustain` | 0 to 1 | 0 | percent | Linear | no |
| `env.mod.release` | 0.5 to 10 000 | 300 | ms | Exp | no |
| `env.mod.to_pos1` | −1 to 1 (fraction of the table) | 0.3 | none | Linear | no |
| `env.mod.to_pos2` | −1 to 1 | 0 | none | Linear | no |
| `env.mod.to_pitch` | −24 to 24 | 0 | semitones | Linear | no |
| `lfo.wave` | 0–4: sine, triangle, saw, square, sample&hold | 0 (sine) | choice | Linear | yes |
| `lfo.rate` | 0.05 to 30 | 2 | Hz | Exp | no |
| `lfo.to_pitch` | 0 to 12 | 0 | semitones | Linear | no |
| `lfo.to_cutoff` | 0 to 4 | 0 | octaves | Linear | no |
| `lfo.to_pos1` | −1 to 1 (fraction of the table) | 0 | none | Linear | no |
| `lfo.to_pos2` | −1 to 1 | 0 | none | Linear | no |
| `velocity.amp` | 0 to 1 | 0.5 | percent | Linear | no |
| `cv.cutoff_amount` | 0 to 4 | 2 | octaves | Linear | no |
| `cv.position_amount` | −1 to 1 | 0.5 | none | Linear | no |
| `voices` | 1 to 16 | 8 | none | Linear | yes |
| `master.level` | −60 to 6 (−60 = silent) | −6 | dB | dB | no |
| `pitch_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `filter.resonance_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `master.level_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `pan_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `bend.range` | 0 to 24 | 2 | semitones | Linear | no |
| `unison.mode` | 0–1: shared, separate | 0 (shared) | choice | Linear | yes |
| `osc2.unison_voices` | 1 to 7 (used when the mode is `separate`) | 1 | none | Linear | yes |
| `osc2.unison_detune` | 0 to 100 (the widest copy, each way) | 20 | cents | Linear | no |
| `osc2.unison_spread` | 0 to 1 (the widest copy, each way) | 0.5 | percent | Linear | no |
| `osc.phase` | 0–1: reset, free | 0 (reset) | choice | Linear | yes |
| `osc.phase_start` | 0 to 360 (degrees; used when the phase is `reset`) | 0 | none | Linear | no |
| `osc1.table_b` | 0–12: the table names above | 0 (`saw>square`) | choice | Linear | yes |
| `osc1.morph` | 0 to 1 (table A to table B) | 0 | percent | Linear | no |
| `osc2.table_b` | 0–12 | 1 (`pulse width`) | choice | Linear | yes |
| `osc2.morph` | 0 to 1 | 0 | percent | Linear | no |
| `env.mod.to_morph1` | −1 to 1 | 0 | none | Linear | no |
| `env.mod.to_morph2` | −1 to 1 | 0 | none | Linear | no |
| `lfo.to_morph1` | −1 to 1 | 0 | none | Linear | no |
| `lfo.to_morph2` | −1 to 1 | 0 | none | Linear | no |
| `table.frames` | 0–2: 16, 32, 64 (frames of an imported or drawn table) | 0 (16) | choice | Linear | yes |

The params from `unison.mode` to `osc.phase_start` and the nine after them were added after the first release,
appended so that the ids of the older params stay put; a project that does not have them plays as before (the
unison mode is `shared`, so both oscillators use `unison.*`; every morph is 0, so table B is never read; the
imported table has 16 frames). `osc.phase` and `osc.phase_start` choose the start
phase: reset at 0 degrees is what the synth always did. With reset, copy 0 of each oscillator and the sub
start at `osc.phase_start` and the other copies at their seeded random offsets from it; with free, every copy
starts at a seeded random angle. Clean Up Bass (see the Poly Synth) works on it too.

### Behaviour (as built)

- **Voices, stealing, velocity and channel messages** are the poly synth's: Idle → Attack → Decay →
  Sustain → Release → Idle; a same-key note-on retriggers the voice from its current level; with
  every allowed voice busy the oldest started voice fades out over 2 ms and the new note starts
  after it; amp gain = envelope × (1 − `velocity.amp` × (1 − velocity)); pitch bend moves every
  voice by up to `bend.range` semitones (default 2) and the mod wheel adds up to one semitone of LFO
  vibrato; both survive `AllOff` and `reset` clears them; the sustain pedal, volume, expression and
  pressure are the shared performance controllers described under "MIDI".
- **Frame position** of oscillator *n* = `oscN.position` + `env.mod.to_posN` × mod envelope +
  `lfo.to_posN` × LFO + `cv.position_amount` × `position_cv_in`, clamped to 0..1. It is evaluated
  every 16 samples per voice and ramps linearly in between.
- **Morph** of oscillator *n* = `oscN.morph` + `env.mod.to_morphN` × mod envelope + `lfo.to_morphN` × LFO,
  clamped to 0..1 (see "Morph between two tables"); evaluated every 16 samples and ramped in between.
- **Pitch** (semitones) = key + the oscillator's octave, semitone and cents + `env.mod.to_pitch` ×
  mod envelope + LFO × (`lfo.to_pitch` + mod wheel) + bend + `pitch_cv_trim` × 24 × `pitch_cv_in`.
- **Filter.** Cutoff = `filter.cutoff` × 2^(`env_amount`·6·mod envelope + `key_track`·(key −
  60)/12 + `lfo.to_cutoff`·LFO + `cv.cutoff_amount`·CV), clamped to 20 Hz … 0.45 × sample rate.
  There is one filter per channel, so the unison spread survives it.
- **Unison.** With *n* copies, copy *i* sits at x = 2i/(n − 1) − 1 (0 for a lone copy): detuned by x
  × `unison.detune` cents and balanced by x × `unison.spread` (unity at the centre, as the pan CV
  does). Each copy has its own phase: the first starts at phase 0 (or `osc.phase_start`), the others at
  seeded random phases (offset by the start angle). The copies are scaled by 1/√n. With `unison.mode` at `shared` both oscillators use the
  three `unison.*` settings; at `separate` oscillator 2 uses `osc2.unison_voices`,
  `osc2.unison_detune` and `osc2.unison_spread` and oscillator 1 keeps `unison.*`. The band limit
  follows each oscillator's own widest copy.
- **Position display.** The device publishes two values through `meter_values`: the modulated frame
  position (0 to 1, the knob plus the envelope, LFO and CV) of oscillator 1 and of oscillator 2 in
  the newest sounding voice, or −1 for both while no voice sounds. The panel draws that frame (and
  lights its ticks) in place of the knob's while a voice sounds, and keeps the knob's frame as a
  faint curve.
- **Output level.** The sum of voices × 0.5 × the master gain (smoothed over 5 ms), then the poly
  synth's soft limiter (linear up to ±2, saturating towards ±4): the output is always finite and |x|
  ≤ 4.
- **Cost and start-up.** The 12 tables are built once per process, the first time a wavetable synth
  is created (a fraction of a second); every later instance shares them (about 8 MB). `process`
  allocates nothing. A table change is an ordinary param change; the voices crossfade to the new
  table over 12 ms (the old table is read as well for that long, so those samples cost about twice
  as much). An imported table adds about 650 kB per sample, held by the sample map.
- **Randomness.** The noise, the unison phases and the sample & hold LFO come from the patch seed
  and the device instance, so renders are reproducible.
- **Idle.** With no voice active or waiting to start (a releasing voice and a steal fade count as active), no cable
  on `lfo_cv_out`, and the master gain and the volume and expression gain on their targets, the synth says it is
  quiescent and the engine leaves it uncalled while it gets no note, controller or parameter message. It only moves
  the device LFO on, with the same phase steps and sample & hold draws as a processed silent batch (which does not
  evaluate the shape either), so the position sweep, the vibrato and the filter sweep of the next note start where
  they would have. The noise, the unison phases and the sub oscillator belong to the voices and are drawn or
  stepped only while one runs or starts; the published position is already the idle value (-1, -1). A cable on the
  level, pan or resonance CV does not keep it awake. The default patch rests 217 batches (its release) after the
  last key is released. The audio is bit for bit the same.

---

## FM Synth: `atomik.fm-synth` (Instrument)

A four-operator FM synthesizer with up to 16 voices. Each voice has four operators (a sine, or one
of five other waves) that phase-modulate each other through one of twelve routings (algorithms),
each with its own frequency ratio (or a fixed frequency), envelope with a delay, velocity
sensitivity and key scaling; a damped feedback path on operator 4; a pitch envelope, an LFO, the
mod wheel on the modulation index, poly (with voice stealing), mono and legato play with glide
(poly too, when asked), a chorus, an optional 2x or 4x oversampling, a unison stage (up to seven
detuned copies of every voice), a slope stage after each envelope's decay and ten factory sounds.
There is no filter: an FM voice shapes its own spectrum. An original design from the public textbook of phase-modulation
synthesis. The routings, the frequency rule and the bandwidth limiter are in
[dsp/src/fm.rs](../crates/dsp/src/fm.rs).

### Operators and algorithms

Operator *n* is a wave (a sine unless `opN.wave` says otherwise) whose phase is moved by the outputs
of the operators the algorithm routes
into it, always from higher numbers to lower, so a voice computes operator 4 first. An operator that
modulates another is a *modulator*, one that reaches the output a *carrier*; its `level` is the
volume of a carrier and the modulation depth of a modulator (full level at index 1 is 8 radians).
The carriers are summed with the gain 1/√(carriers).

| Index | Name | Modulation (a→b: a modulates b) | Carriers |
|---|---|---|---|
| 0 | Stack | 4→3, 3→2, 2→1 | 1 |
| 1 | Twin stack | 4→3, 2→1 | 3, 1 |
| 2 | Y | 4→2, 3→2, 2→1 | 1 |
| 3 | Fork | 4→1, 4→2, 4→3 | 1, 2, 3 |
| 4 | Three into one | 4→1, 3→1, 2→1 | 1 |
| 5 | Stack and one | 4→3, 3→2 | 2, 1 |
| 6 | Branch | 4→3, 3→2, 3→1 | 2, 1 |
| 7 | Two chains | 4→3, 3→1, 2→1 | 1 |
| 8 | Pair into pair | 4→1, 4→2, 3→1, 3→2 | 1, 2 |
| 9 | Stack and two | 4→3 | 3, 2, 1 |
| 10 | Tapped stack | 4→3, 3→2, 2→1 | 2, 1 |
| 11 | Additive | none | 1, 2, 3, 4 |

In every routing operator 4 is the feedback operator.

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Note on, note off, all-notes-off, pitch bend, the mod wheel (CC 1), sustain (CC 64), volume (CC 7), expression (CC 11), pressure and RPN 0 (see "MIDI") |
| `pitch_cv_in` | CV | in | Raises the pitch of every voice by `pitch_cv_trim` × 24 semitones at CV +1. |
| `index_cv_in` | CV | in | Adds `cv.index_amount` × CV to the modulation index. |
| `level_cv_in` | CV | in | Scales the output by `master.level_cv_trim` × 24 × CV decibels (when cabled). |
| `pan_cv_in` | CV | in | Balances the stereo output by `pan_cv_trim` × CV (−1 = left, +1 = right; when cabled). |
| `out_l` | Audio | out | Left output |
| `out_r` | Audio | out | Right output: identical to `out_l` unless `spread` pans the keys or `pan_cv_in` is cabled |
| `lfo_cv_out` | CV | out | The global LFO, bipolar −1..+1, written every sample (an idle device with no cable here does not evaluate it) |

### Params

Global params (ids 0 to 3), then the four operators (`op1.*` to `op4.*`, twelve params each, ids 4
to 51), then the rest (ids 52 to 68), then the params added later (ids 69 to 85: the operator waves,
poly glide, the chorus, oversampling, the unison and the four slopes), appended so that older
patches load unchanged. The ids are the indices.

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `sound` | 0–9: Init, E. Piano, Bell, Bass, Brass, Pad, Marimba, Wide Keys, Glide Lead, Square Keys | 0 | choice | Linear | yes |
| `algorithm` | 0–11: the names above | 0 (Stack) | choice | Linear | yes |
| `feedback` | 0 to 1 | 0 | percent | Linear | no |
| `index` | 0 to 2 | 1 | none | Linear | no |
| `opN.fixed` (N = 1–4) | 0 to 1 | 0 | toggle | Linear | yes |
| `opN.coarse` | 0 to 31 | 1, 2, 1, 1 | none | Linear | yes |
| `opN.fine` | 0 to 0.99 | 0 | none | Linear | no |
| `opN.detune` | −50 to 50 | 0 | cents | Linear | no |
| `opN.level` | 0 to 1 | 0.8, 0.3, 0, 0 | percent | Linear | no |
| `opN.velocity` | 0 to 1 | 0.4, 0.6, 0, 0 | percent | Linear | no |
| `opN.key_scale` | −1 to 1 | 0 | none | Linear | no |
| `opN.delay` | 0 to 2000 | 0 | ms | Linear | no |
| `opN.attack` | 0.5 to 10000 | 2 | ms | Exponential | no |
| `opN.decay` | 0.5 to 10000 | 400 | ms | Exponential | no |
| `opN.sustain` | 0 to 1 | 0.7 | percent | Linear | no |
| `opN.release` | 0.5 to 10000 | 300 | ms | Exponential | no |
| `pitch.env_amount` | −48 to 48 | 0 | semitones | Linear | no |
| `pitch.env_decay` | 1 to 5000 | 80 | ms | Exponential | no |
| `lfo.wave` | 0–4: sine, triangle, saw, square, sample&hold | 0 | choice | Linear | yes |
| `lfo.rate` | 0.05 to 30 | 5 | Hz | Exponential | no |
| `lfo.to_pitch` | 0 to 12 | 0 | semitones | Linear | no |
| `lfo.to_amp` | 0 to 1 | 0 | percent | Linear | no |
| `lfo.to_index` | 0 to 1 | 0 | none | Linear | no |
| `wheel.to_index` | 0 to 2 | 0.5 | none | Linear | no |
| `play.mode` | 0–2: poly, mono, legato | 0 | choice | Linear | yes |
| `play.glide` | 0 to 2000 | 0 | ms | Linear | no |
| `voices` | 1 to 16 | 8 | none | Linear | yes |
| `spread` | 0 to 1 | 0 | percent | Linear | no |
| `master.level` | −60 to 6 | −6 | dB | Decibel | no |
| `pitch_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `cv.index_amount` | −2 to 2 | 1 | none | Linear | no |
| `master.level_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `pan_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `bend.range` | 0 to 24 | 2 | semitones | Linear | no |
| `opN.wave` (ids 69 to 72) | 0–5: sine, half, abs, pulse, triangle, soft sq | 0 | choice | Linear | yes |
| `play.poly_glide` | 0 to 1 | 0 | toggle | Linear | yes |
| `chorus.mix` | 0 to 1 | 0 | percent | Linear | no |
| `chorus.rate` | 0.05 to 5 | 0.8 | Hz | Exponential | no |
| `chorus.depth` | 0 to 1 | 0.5 | percent | Linear | no |
| `oversample` | 0–2: off, 2x, 4x | 0 | choice | Linear | yes |
| `unison.voices` | 1 to 7 | 1 | none | Linear | yes |
| `unison.detune` | 0 to 100 | 20 | cents | Linear | no |
| `unison.spread` | 0 to 1 | 0.5 | percent | Linear | no |
| `opN.slope` (ids 82 to 85) | 0 to 20000 | 0 | ms | Linear | no |

### Behaviour (as built)

- **Frequency.** Ratio mode: the played pitch × (`coarse` + `fine`), where coarse step 0 is the
  ratio 0.5 and step *n* is *n*; `detune` adds cents. Fixed mode (`fixed` on): 10^((`coarse` +
  `fine`) / 8) Hz whatever the key, 1 Hz at step 0 and a decade every eight steps (about 9.9 kHz at
  the top); pitch bend, the pitch envelope, the LFO and the pitch CV do not move it (nor does the
  unison detune). Operator frequencies are held under 0.45 of the sample rate. The phase
  accumulators are `f64`.
- **Waves.** `opN.wave` picks the shape one operator runs: a sine (0, the original sound, bit for bit),
  a half sine (1), the rectified sine (2), a full sine squeezed into the first half of the cycle
  (3), a triangle (4) and a sine pushed towards a square (5). Every shape stays within ±1 and has
  no DC offset, so a carrier goes silent when it stops and a modulator only moves the phase. The
  shapes are richer than the sine; the bandwidth limiter below counts the partials of a sine, so a
  patch built on them can still alias a little at the plain rate: turn `oversample` on.
- **Envelope.** Each operator has an ADSR and a `delay` in ms before its attack starts. A voice
  sounds until the envelopes of its carriers are idle; a note off during a carrier's delay cancels
  the note. A same-key retrigger restarts every envelope from its current level and ignores the
  delays.
- **Slope.** `opN.slope` adds a fifth stage after the decay: while the key is held and the envelope
  sits at its sustain level, the level keeps falling, by 60 dB over that many ms (0, the default,
  holds the sustain as before, bit for bit). The fall stops at the key release, which takes over
  from where the level is; a key struck again brings the level back in about 3 ms rather than
  jumping. It multiplies the operator's envelope, so on a modulator it closes the sound over a
  held note and on a carrier it fades the note. The panel draws it in the envelope shape.
- **Velocity and key scaling.** The operator level is `level` × (1 − `velocity` × (1 − key
  velocity)) × the key scaling gain. Key scaling lowers the level on one side of middle C (key 60):
  `key_scale` > 0 above it, < 0 below it, by 0.4 dB per semitone × |`key_scale`|.
- **Modulation index.** `index` + mod wheel × `wheel.to_index` + LFO × `lfo.to_index` +
  `cv.index_amount` × `index_cv_in`, clamped to 0..3, scales every modulator.
- **Feedback.** The average of the last two outputs of operator 4 moves its own phase by up to 1.8
  radians (`feedback` 1): a sine at 0, a saw-like tone as it rises. The average damps the loop; the
  range stops short of the point (about 2 radians) where a one-sample-late loop turns to noise. The
  output is a sine, so it is bounded whatever the setting.
- **Aliasing.** A modulation index puts partials out to about the swing of the instantaneous
  frequency plus a few sidebands, and what passes Nyquist folds back. Every 16 samples the voice
  asks `atomik_dsp::fm::limits` for the scales that keep the highest partial of every operator under
  0.4 of the sample rate (the estimate follows the swing through a stack of operators), and ramps
  the indices to them; the feedback is eased back by how many of its harmonics fit under the limit.
  A bright patch therefore plays duller on a high key instead of aliasing, continuously in the
  pitch. The bounce test measures the worst non-harmonic partial of a patch with everything open at
  keys 84 to 112: under −55 dB below the strongest partial.
- **Oversampling.** With `oversample` on, the voices run at twice the sample rate (envelope and delay
  times, glide, the pitch envelope and the limiter all follow) and their sum goes through a
  linear-phase halfband decimator ([dsp/src/oversample.rs](../crates/dsp/src/oversample.rs)). What
  the doubled rate carries past the output's Nyquist is filtered away instead of folding back, so
  the limiter lets the highest partial reach 1.25 times as far (0.5 of the output rate, short of the
  filter's transition band): a bright patch keeps more of its index on a high key. The cost is about
  twice the voice CPU and the filter's 29 frames of latency, which the device reports (so the
  engine can align it with the other tracks). Switching it fades the sounding voices out, since a
  rate change cannot be click free. `4x` runs the voices at four times the rate through two
  halfband stages (35 frames of latency, about four times the voice CPU). The limiter reaches no
  further than at 2x, since the output filter's transition band is what bounds it, so 4x helps
  where the richer waves and the feedback loop fold back at the doubled rate; with sine operators
  it sounds like 2x.
- **Unison.** `unison.voices` copies of each voice sound for a key. They share the voice's
  envelopes, level and pan law, so a copy costs the operators' CPU and nothing else, and the
  voice allocation, the steal fade and the play modes are those of one voice. The copies are
  spread evenly from −`unison.detune` to +`unison.detune` cents around the pitch (the
  fixed-frequency operators do not detune), start from different phases, and are panned from left
  to right by `unison.spread` around the key pan. They add in power (a gain of 1/√copies), and the
  index limiter looks at the widest copy. At 1 voice the output is the plain voice, bit for bit.
  Changing the count while notes sound steps their level.
- **Pitch.** Semitones = key (gliding in the mono modes) + bend + `pitch.env_amount` ×
  e^(−t/`pitch.env_decay`) (restarted at each note) + LFO × `lfo.to_pitch` + `pitch_cv_trim` × 24 ×
  `pitch_cv_in`.
- **Play.** `poly`: up to `voices` voices; a note with no free voice steals the oldest, which fades
  out over 2 ms. `mono`: one voice, the last key wins, every key retriggers the envelopes, and
  releasing a key returns to the key still held. `legato`: as mono, but a key played while another
  is held changes the pitch only. `play.glide` is the time constant in ms of the slide to the new
  pitch (0 is none). Switching to a mono mode releases the other voices. With `play.poly_glide` on,
  the glide also works in poly: a note that starts a voice (a stolen one too) slides in from the key
  played before it; the voices that already sound keep their pitch.
- **Chorus.** `chorus.mix` crossfades the stereo output into a chorus: a modulated delay centred at
  12 ms and swung by `chorus.depth` × 6 ms at `chorus.rate`, the two sides sweeping against each
  other. It follows the master level and the soft limiter. At 0 the stage is skipped and the output
  is the dry signal bit for bit.
- **Stereo.** `spread` pans a voice by its key (middle C centre, 36 semitones away is the edge); the
  tremolo is `lfo.to_amp` × (1 − LFO)/2 of the amplitude.
- **Output level.** The sum of voices × 0.5 × the master gain (smoothed over 5 ms), then the poly
  synth's soft limiter: the output is always finite and |x| ≤ 4.
- **Randomness.** Only the sample & hold LFO is random, seeded by the patch seed and the device
  instance, so renders are reproducible.
- **Idle.** With no voice active or waiting to start (a releasing voice, a steal fade and an operator still
  waiting for its delay count as active), no cable on `lfo_cv_out`, the master gain and the volume and expression
  gain on their targets, the oversampler's decimators holding only zeros (a block of silence empties them) and, with
  the chorus on, both chorus lines holding only zeros (30 ms of silence), the synth says it is quiescent and the
  engine leaves it uncalled while it gets no note, controller or parameter message. It only moves the device LFO and
  the chorus LFO on, with the same additions and wraps as a processed silent batch (the device LFO's shape is not
  evaluated, as `process` does when nothing reads it), so the vibrato, the tremolo, the index and the chorus sweep of
  the next note start where they would have. A cable on the level or pan CV does not keep it awake. The default patch
  rests 220 batches (its release) after the last key is released, one batch more at 2x or 4x and 22 more with the
  chorus on. The audio is bit for bit the same.

### Sounds

`sound` selects a factory sound. A sound is a value for every param but `sound`
([fm_synth/sounds.rs](../crates/devices/src/fm_synth/sounds.rs), listing what differs from the init
sound). **The device ignores the param**: the app turns a `SetParam` of `sound` on an FM synth into
one `Command::Batch` (the same mechanism as the guitar amp's setups), so one undo brings back
everything it changed; the player tweaks from there and the project file holds plain param values.

| Sound | Idea |
|---|---|
| Init | A two-operator stack: operator 2 (ratio 2) modulating operator 1. |
| E. Piano | Twin stack: a soft body (ratio 1 over ratio 1) and a short bright tine (ratio 14 over ratio 1) that fades first; harder keys are brighter; a little tremolo and key spread. |
| Bell | Twin stack at the inharmonic ratios 3.5, 2.76 and 5.4 with decays of 1 to 4.5 s and no sustain. |
| Bass | Mono with a 30 ms glide: a stack with feedback, bright for a moment at each note. |
| Brass | Y routing whose index opens over 90 ms, a light vibrato, the mod wheel brightens it. |
| Pad | Two detuned pairs (±7 cents) with attacks of 0.7 to 1.2 s; a slow triangle LFO breathes the index. |
| Marimba | A short sine carrier struck by a ratio-4 modulator that dies within 110 ms. |
| Wide Keys | Two detuned carriers under a short bright tine, widened by the chorus. |
| Glide Lead | A triangle-wave lead with poly glide: each note slides in from the last (70 ms) and a light chorus. |
| Square Keys | Additive routing: four carriers at the ratios 1 to 4 in soft-square, triangle and half-sine waves, with chorus. |

### Tests

The synth's tests render each algorithm and compare it to a naive `f64` reference computation (phase
accumulators, the routing as written out in the test); and cover the ratios, fixed frequencies and
detune to a fraction of a hertz, the feedback (against the reference, bounded, tonal at its maximum
on five registers), voice stealing and the voice limit, the envelopes and their delays, velocity and
key scaling, the index from the wheel, the LFO and the CV, the mono modes and the glide, aliasing of
a bright patch on high keys (with an unlimited reference that does alias), determinism and reset,
every param at its extremes, the factory sounds, the waves (bounded, periodic, no DC, the harmonics
of the triangle and the soft square), poly glide (also through a steal), the chorus (off at zero,
tail, restart), the oversampling (pitch, level and timing kept at 2x and 4x, a brighter patch without
aliasing, a switch during a note, the reported latency), the unison (beating, level and pitch kept,
the stereo spread, a full chord bounded and freed, fixed operators not detuned), the slope (a fall of
60 dB over its time at every oversampling, continuity on a retrigger, the release) and the plain
defaults (every factory sound renders bit for bit as before the stages existed, pinned on Windows).
A proptest (`qa_devices`) drives random params, CVs and notes at 44.1, 48, 88.2, 96 and 192 kHz. The panel is
tested in
[crates/ui/tests/fm_panel.rs](../crates/ui/tests/fm_panel.rs) and the demo patch
`examples/patches/fm-demo.json` bounces in
[crates/render/tests/fm_demo.rs](../crates/render/tests/fm_demo.rs).


## Six-Op FM: `atomik.fm6-synth` (Instrument)

A six-operator FM synthesizer with up to 16 voices. Each voice has six sine operators that phase-modulate each other
through one of twelve routings (algorithms), each with its own frequency ratio (or a fixed frequency), a four-stage
envelope (four levels and four times), velocity sensitivity, key level scaling and key rate scaling; a damped feedback
path on operator 6; a pitch envelope, an LFO, the mod wheel on the modulation index, and poly (with voice stealing),
mono and legato play with glide. There is no filter and no sound list: the device starts from its init patch, a
two-operator stack (operator 2 modulating operator 1). An original design from the public textbook of
phase-modulation synthesis, built on the same plan as the FM Synth above, which stays as it is.
Source: [crates/devices/src/fm6_synth.rs](../crates/devices/src/fm6_synth.rs).

### Operators and algorithms

Operator *n* is a sine whose phase is moved by the outputs of the operators the algorithm routes into it, always from
higher numbers to lower, so a voice computes operator 6 first. A modulator's `level` is its modulation depth (full level
at index 1 is 8 radians), a carrier's its volume; the carriers are summed with the gain 1/√(carriers). An operator whose
level or envelope is exactly zero at a sample is not computed (its phase still advances).

| Index | Name | Carriers |
|---|---|---|
| 0 | 6>5>4>3>2>1 | 1 |
| 1 | 3>2>1 + 6>5>4 | 1, 4 |
| 2 | 2>1 + 4>3 + 6>5 | 1, 3, 5 |
| 3 | six carriers | 1 to 6 |
| 4 | 6>1+2+3+4+5 | 1 to 5 |
| 5 | 6>5>4>1+2+3 | 1, 2, 3 |
| 6 | 2+3+4>1, 5>2, 6>3 | 1 |
| 7 | 3>1+2, 4+5+6>3 | 1, 2 |
| 8 | 2>1 + 6>5>4>3 | 1, 3 |
| 9 | 4+5+6>3>2>1 | 1 |
| 10 | 3+4>1 + 5+6>2 | 1, 2 |
| 11 | 5>1+2, 6>3+4 | 1 to 4 |

(`a>b` is "a modulates b"; `+` joins operators that modulate the same one.) In every routing operator 6 is the feedback
operator.

### Envelopes

Each operator has four levels `l1` to `l4` and four times `t1` to `t4`. A note starts at level 4, moves to level 1 in
time 1, to level 2 in time 2 and to level 3 in time 3, and holds level 3 while the key is down; letting go moves to
level 4 in time 4, and the voice ends when its carriers have got there. A time is how long a stage takes to cover the
whole level range, so a smaller move takes proportionally less. The gain is the level squared. With level 4 at 0 and
level 1 at 1 this is an attack, a decay to a held level and a release; levels 1 to 3 can also swell, dip and rise
again. A key struck again continues from the level the envelope has reached. `rate_scale` runs the envelope faster on
the keys above middle C and slower below, up to a factor of two per octave (limited to sixteen times each way).

### Sockets

The same eight as the FM Synth: `notes_in` (Notes in), `pitch_cv_in` (raises the pitch by `pitch_cv_trim` x 24 semitones
at CV +1), `index_cv_in` (adds `cv.index_amount` x CV to the modulation index), `level_cv_in` (scales the output by
`master.level_cv_trim` x 24 x CV decibels, when cabled), `pan_cv_in` (balances the pair, when cabled), `out_l`, `out_r`
(identical unless `spread` pans the keys or `pan_cv_in` is cabled) and `lfo_cv_out` (the global LFO, written every sample;
an idle device with no cable here does not evaluate it).

### Panel

The panel is hand-made ([crates/ui/src/fm6_panel.rs](../crates/ui/src/fm6_panel.rs), input in
[crates/ui/src/rack/fm6_input.rs](../crates/ui/src/rack/fm6_input.rs)), 8 rack units tall. The front has the
**algorithm diagram** (the twelve routings drawn as operator boxes and lines, a bar under each carrier, a loop on
operator 6; a click on a box switches that operator on or off, a click on the arrows, on the free space (right click:
back) or the wheel steps through the routings, each one undo step), the global sections (feedback, index and wheel; the
pitch envelope; the play mode and glide; the LFO; the master level) and one row per operator: its switches (`on`,
`fixed`), ratio, fine, detune, level, velocity, key and rate scaling and its **envelope display**. The display draws
the four stages (the start at level 4, the breakpoints of levels 1 to 3, a stretch for the held key, the release
breakpoint); a stage's width is its time on a logarithmic scale (0.5 ms to 10 s) and its height its level. Dragging a
breakpoint sets its level and its time together (two params in one batch under one merge id, so a drag is one undo
step; Escape puts the values of the press back), and a double click resets the two to their defaults. The back has
the sockets, the 48 envelope knobs (`opN.l1` to `opN.t4`) and the rarely touched controls (`algorithm`, `voices`,
`spread`, `bend.range` and the four CV trims). Every param is reachable on one of the two faces.

### Params

Global params (ids 0 to 2), then the six operators (`op1.*` to `op6.*`, sixteen params each, ids 3 to 98), then the rest
(ids 99 to 116), then the six operator switches `op1.on` to `op6.on` (ids 117 to 122, added later so that the older ids
keep their places). The ids are the indices.

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `algorithm` | 0 to 11: the names above | 0 | choice | Linear | yes |
| `feedback` | 0 to 1 | 0 | percent | Linear | no |
| `index` | 0 to 2 | 1 | none | Linear | no |
| `opN.fixed` (N = 1 to 6) | 0 to 1 | 0 | toggle | Linear | yes |
| `opN.coarse` | 0 to 31 | 1, 2, 1, 1, 1, 1 | none | Linear | yes |
| `opN.fine` | 0 to 0.99 | 0 | none | Linear | no |
| `opN.detune` | -50 to 50 | 0 | cents | Linear | no |
| `opN.level` | 0 to 1 | 0.8, 0.3, 0, 0, 0, 0 | percent | Linear | no |
| `opN.velocity` | 0 to 1 | 0.4, 0.6, 0, 0, 0, 0 | percent | Linear | no |
| `opN.key_scale` | -1 to 1 | 0 | none | Linear | no |
| `opN.rate_scale` | 0 to 1 | 0 | percent | Linear | no |
| `opN.l1`, `opN.l2`, `opN.l3`, `opN.l4` | 0 to 1 | 1, 0.85, 0.7, 0 | percent | Linear | no |
| `opN.t1`, `opN.t2`, `opN.t3`, `opN.t4` | 0.5 to 10000 | 3, 350, 600, 300 | ms | Exponential | no |
| `pitch.env_amount` | -48 to 48 | 0 | semitones | Linear | no |
| `pitch.env_decay` | 1 to 5000 | 80 | ms | Exponential | no |
| `lfo.wave` | 0 to 4: sine, triangle, saw, square, sample&hold | 0 | choice | Linear | yes |
| `lfo.rate` | 0.05 to 30 | 5 | Hz | Exponential | no |
| `lfo.to_pitch` | 0 to 12 | 0 | semitones | Linear | no |
| `lfo.to_amp` | 0 to 1 | 0 | percent | Linear | no |
| `lfo.to_index` | 0 to 1 | 0 | none | Linear | no |
| `wheel.to_index` | 0 to 2 | 0.5 | none | Linear | no |
| `play.mode` | 0 to 2: poly, mono, legato | 0 | choice | Linear | yes |
| `play.glide` | 0 to 2000 | 0 | ms | Linear | no |
| `voices` | 1 to 16 | 8 | none | Linear | yes |
| `spread` | 0 to 1 | 0 | percent | Linear | no |
| `master.level` | -60 to 6 | -6 | dB | Decibel | no |
| `pitch_cv_trim`, `master.level_cv_trim`, `pan_cv_trim` | -1 to 1 | 1 | none | Linear | no |
| `cv.index_amount` | -2 to 2 | 1 | none | Linear | no |
| `bend.range` | 0 to 24 | 2 | semitones | Linear | no |
| `opN.on` | 0 to 1 | 1 | toggle | Linear | yes |

- **Operator switches.** An operator whose `on` is 0 has the level 0 (silent as a carrier, no modulation as a modulator);
  its envelope still runs, so switching it back on does not change the length of a note. A patch that never sets the
  switches sounds exactly as before.
- **Frequency.** In ratio mode an operator runs at the played pitch times `coarse + fine` (coarse step 0 is the ratio 0.5)
  plus `detune`; with `opN.fixed` on at 10^((coarse + fine) / 8) Hz whatever the key, ignoring the bend, the pitch
  envelope, the LFO and the CV.
- **Velocity and key scaling.** `velocity` is how much the key velocity scales the operator's level (on a modulator: a
  brighter tone for a harder hit). `key_scale` lowers the level on one side of middle C by 0.4 dB per semitone at full
  scale: positive on the keys above, negative on the keys below.
- **Modulation index.** `index` scales every modulator; the mod wheel (`wheel.to_index`), the LFO (`lfo.to_index`),
  the index CV (`cv.index_amount`) and a note's slide add to it; the total is held to 0..=3. Every control step (16
  samples) each modulator's depth is brought in as far as keeps its highest partial under 0.4 of the sample rate,
  so a bright patch plays duller on a high key instead of aliasing (continuous in the pitch). The feedback is
  limited the same way. Operator frequencies are held under 0.45 of the sample rate.
- **Voices.** `poly` plays up to `voices` notes; a note that finds none free steals the oldest, which fades over 2 ms
  before the new note starts. A key struck again retriggers its voice. `mono` plays one voice, every key retriggers the
  envelopes and releasing a key returns to the one still held; `legato` does the same but a key played while another is
  held changes the pitch only. `play.glide` is the time in the mono modes to cover most of the way to the new key.
- **Controllers.** Pitch bend and its range (`bend.range` or RPN 0), the mod wheel (CC 1, on the index), sustain
  (CC 64), volume (CC 7) and expression (CC 11), and a note's own tuning, pressure (a gain of 1 + pressure) and slide
  (up to 1 on the index).
- **Idle.** A device with no voice active, the LFO output not cabled and its gains on their targets is skipped by the
  engine; the LFO is moved on with `idle_advance`.
- **Not in this device.** Factory sounds: the device ships its init patch only (a sound list needs listening checks and
  there are none). No unison, oversampling or chorus.
- Tests: `crates/devices/src/fm6_synth/tests.rs` (the descriptor, ratios and fixed frequencies, every routing, the
  sidebands of a stack, the feedback, the index, the bandwidth limit, the four stages against the level squared, level 4
  as a start level, rate scaling, velocity and key scaling, voice stealing, retrigger, the mono modes and glide, the
  controller contracts, the CV, the LFO shortcut, a silent operator bit for bit, determinism, bounds, idle skip), a
  bounded property test in `bounded_tests` and `qa_devices`, the skipped-or-not render in
  `crates/render/tests/idle_instruments.rs` and a bounce in `crates/render/tests/fm6_demo.rs`.

---

---

## Grain Sampler: `atomik.granular` (Instrument)

A sample played as a cloud of short grains, with up to 16 voices. Each voice starts `grain.density`
grains a second, each a windowed read of the sample at a position (a knob, a scan through the sample
and a random spray), a pitch (the key, transpose, a random scatter per grain) and a direction, then
runs through a filter and the amp envelope. With no sample loaded it plays a **built-in vowel pad**
(three seconds at middle C that glide through "ah, oh, eh, ee" along the position, made in code), so
a new device sounds at once. An original design from the textbook of granular synthesis; the blocks
are in [dsp/src/grain.rs](../crates/dsp/src/grain.rs) and the voice in
[granular.rs](../crates/devices/src/granular.rs).

**The sample.** Registered like the sampler (`takes_samples`): drop a file on the panel or load it
from the browser, and the device holds **one** sample: a drop replaces the zone in one undo step
(extra files are named in the status message and ignored). Project files keep the reference, relink
works as for the sampler, and EDIT opens the sample editor on the zone. The first zone whose key and
velocity range match a note plays (`zone.mode` first, the default); its start and end are the
**window** the grains read (position 0 to 100 % is that window), and its root key, transpose, tune,
gain and pan apply; its loop and trigger fields are ignored. With a map that has no zone for a note,
that note is silent. A sample swap allocates nothing and fades a voice that loses its zone in 5 ms,
as the sampler does. **Several zones** are built on the panel by dropping with the copy modifier
held (Ctrl on Windows and Linux, Alt on macOS, as for copying in the arrangement): the drop adds a
zone for each file (a single file covers the keyboard, files named after notes spread over it, as
for the sampler) and keeps the zones it has, in one undo step; the sample editor then sets their key
and velocity ranges. A plain drop still replaces the sample. The copy modifier is read from the
modifiers the window last reported, so on a system that does not report them during a file drag the
drop replaces; a map can also come from a project or patch file.

| Param | Range | Default | Meaning |
|---|---|---|---|
| `sound` | choice | Init | Factory sound (see below). |
| `voices` | 1 to 16 | 8 | Notes at once; the oldest is stolen (2 ms fade). |
| `voice.mode` | poly, mono, legato (a pick list) | poly | Poly gives every key a voice; mono plays one note (the last key, back to a held key on release); legato also keeps the grains and envelopes running under a held key and changes the pitch only. |
| `voice.glide` | 0 to 2000 ms | 0 | Time a pitch takes to cover most of the way to a new key in the mono modes. |
| `zone.mode` | first, layered (a pick list) | first | First plays the first matching zone. Layered plays every matching zone (at most 8, one voice each) with round-robin slots and velocity crossfades as the sampler has them; the mono modes play the first of them. |
| `master.level` | -60 to 6 dB | -6 | Output level. |
| `grain.density` | 1 to 200 Hz | 24 | Grains started a second per voice. |
| `grain.size` | 5 to 500 ms | 90 | Grain length. |
| `grain.window` | Hann, Tukey, Percussive | Hann | Grain shape. |
| `grain.timing` | 0 to 100 % | 30 | Randomness of the spacing; the mean rate is unchanged. |
| `grain.reverse` | 0 to 100 % | 0 | Share of grains played backwards. |
| `grain.spread` | 0 to 100 % | 50 | Random pan per grain. |
| `grain.limit` | 1 to 64 | 48 | Grains one voice holds; past it the grain nearest its end is replaced. |
| `pos.position` | 0 to 100 % | 20 | Where in the window grains start. |
| `pos.spray` | 0 to 100 % | 8 | Width of the random offset around the position (reflected at the ends). |
| `pos.scan` | -4 to 4 | 0 | Speed of the position through the window in times real time; 0 freezes, negative runs back, wraps round. |
| `pitch.transpose`, `pitch.fine` | ±24 st, ±100 ct | 0 | Tuning. |
| `pitch.random` | 0 to 1200 ct | 0 | Random pitch offset per grain, either way. |
| `pitch.key_track` | 0 to 100 % | 100 | How far the pitch follows the key. |
| `env.amp.*`, `velocity.amp` | | A 30 ms, D 400 ms, S 1, R 400 ms, 50 % | Amp ADSR and velocity sensitivity. |
| `filter.enabled`, `filter.mode`, `filter.cutoff`, `filter.resonance`, `filter.key_track`, `filter.env_amount` | | off, LP12, 8 kHz | A 12 dB state-variable filter per voice; the mod envelope opens it. |
| `env.mod.*` | | A 5 ms, D 600 ms, S 0, R 300 ms | The mod envelope, with `to_position` (fraction), `to_size`, `to_density` (octaves), `to_pitch` (semitones). |
| `lfo.wave`, `lfo.rate`, `lfo.scope` | | sine, 0.5 Hz, shared | The LFO, with `to_position`, `to_size`, `to_density`, `to_pitch`, `to_cutoff`. Shared is one free-running LFO for every voice; voice gives each note its own, restarted at the note and seeded by it (so a sample-and-hold LFO draws a different stream per note). |
| `wheel.to_position`, `wheel.to_spray` | | 0, 50 % | Mod wheel (CC 1); by default it opens the spray. |
| `bend.range` | 0 to 24 st | 2 | Pitch-bend range each way. The sustain pedal, volume, expression and pressure are described under "MIDI". |
| `cv.pitch_amount`, `cv.position_amount`, `cv.density_amount`, `cv.cutoff_amount`, `master.level_cv_trim` | | 12 st, 50 %, 2 oct, 2 oct, 1 | Scale of the CV inputs. |

Sockets: `notes_in`, `pitch_cv_in`, `position_cv_in`, `density_cv_in`, `cutoff_cv_in`, `level_cv_in`, `out_l`, `out_r`.

- **Grains.** A grain starts at `fold(position + scan + spray·u/2)` of the window, `u` uniform in -1
  to 1, moved so that a grain that fits the window does not straddle its end (no splice inside a
  grain; a grain longer than the window wraps round it). It reads `2^(semitones/12)` source frames
  per output frame (limited to 1/32 to 8) with a four-point Hermite.
- **Aliasing.** Above a step of 1 the read averages `2n+1` linear taps over ±step frames with
  triangular weights (response sinc², blended in over steps 1 to 1.25): a 9 kHz tone two octaves up
  comes out under 20 % of the level it would have aliased at, a 1 kHz tone keeps its level to 1.5 dB
  (both are tests).
- **Level.** Grains are scaled by 1/√overlap (density × size scaled by the window's power, at most
  `grain.limit`, at least 1), then amp envelope, velocity, master (5 ms smoothing) and the poly
  synth's soft limiter: the output is finite and |x| ≤ 4.
- **Randomness.** Each note seeds its own stream from the patch seed and the note's start number
  (reset by `reset`), so two renders of the same notes are identical, at any host block size.
- **Panel.** The sample strip names the sample or the built-in source; the waveform of the window
  shows the position, the spray band and the live grains from the device's published values (63
  meter values: source, position, spray, grain and voice counts, the last 29 grains as position and
  life). A click or a drag on the waveform sets `pos.position` to the place under the pointer (one
  undo step per drag; Escape puts the start value back). The two edges of the spray band carry short
  handles in the lower half of the display: a press on one drags `pos.spray` instead, the band
  following the pointer (its width is twice the distance from the position; on a band so narrow
  that its edges lie on the position line, only a press in the lower half takes an edge).
- **Idle.** With no voice active or waiting to start (a releasing voice, a voice fading out after a steal or a map
  swap and a note waiting for such a fade all count as active; a voice that has ended has dropped its grains) and
  the master gain and the volume and expression gain on their targets, the synth says it is quiescent and the engine
  leaves it uncalled while it gets no note, controller or parameter message and no new map. It only moves the device
  LFO on (the same phase steps and sample & hold draws as a processed silent batch), the frame counter the grain
  trail is read against and the panel's "newest voice" view, so every one of the 63 meter values is what a processed
  silent batch would publish; the voices' own LFOs and random streams belong to voices that are not running and are
  seeded again by each note. A cable on the level CV does not keep it awake. The default patch rests 300 batches
  (the 400 ms release) after the last key is released. The audio is bit for bit the same.

### Sounds

`sound` selects a factory sound; like the FM synth's, a change is one `Command::Batch` and the
device ignores the param ([granular/sounds.rs](../crates/devices/src/granular/sounds.rs)). The
sounds are made for the built-in source.

| Sound | Idea |
|---|---|
| Init | 90 ms Hann grains, 24 a second, near the start, a little spray, filter off. |
| Frozen Pad | Position frozen on the "oh", long dense grains, slow swell and release, a low-pass that breathes; the wheel opens the spray. |
| Shimmer | An octave up, short Tukey grains, a third reversed, 30 cents of scatter, wide, high-passed, a slow scan. |
| Stutter | Percussive 55 ms grains at 9 a second, no timing scatter or spray: the same slice repeats; a square LFO jumps between two slices and each note starts faster. |
| Texture | A half-speed scan with wide spray, half the grains reversed, 45 cents of scatter, an LFO on the size and a filter that opens with each note. |
| Legato Lead | One legato voice with a 90 ms glide, short Tukey grains on the "eh", a low-pass that follows the key and vibrato from a per-voice LFO. |
| Wobble Pad | A slow swelling pad whose position sweeps on a per-voice triangle LFO, so every note starts the sweep from the same place; wide spread. |

---

## Graintable: `atomik.graintable` (Instrument)

A sample-based instrument with two sound engines per voice. Each voice runs two **engine slots**, A and B, and a
`mix` control crossfades between them (0 is A alone, 1 is B alone, the middle has both at full level). A slot plays
one of the engines below, has its own source, position, table, transpose and pan, and the grain settings are shared by
the engines that read a source. The voice then runs through one stereo filter and the amp envelope, with a mod
envelope, two LFOs and an eight-slot modulation matrix; up to 16 voices, with stealing, and per-note expression. An
original design built from the textbook blocks of the Grain Sampler and the Wavetable Synth above, which stay as they
are: the grain blocks are in [dsp/src/grain.rs](../crates/dsp/src/grain.rs), the spectral and pitch-synchronous ones
in [dsp/src/spectral_grain.rs](../crates/dsp/src/spectral_grain.rs) and [dsp/src/psync.rs](../crates/dsp/src/psync.rs),
the tables in [dsp/src/wavetable.rs](../crates/dsp/src/wavetable.rs) (read only) and the voice in
[graintable.rs](../crates/devices/src/graintable.rs). A new device starts with slot A on the grain engine (the
built-in vowel pad of the Grain Sampler) and slot B on the wavetable engine, with the mix on A.

### Engines and sources

| Index | Engine | What the slot plays |
|---|---|---|
| 0 | off | Nothing. |
| 1 | grain | A source as a cloud of grains. |
| 2 | wavetable | One of the twelve factory tables as a band-limited oscillator at the key's pitch. |
| 3 | spectral | Frames of the short-time spectrum of a source, with a blur and a frequency shift. |
| 4 | pitch sync | Grains one pitch period long, started in step with the pitch of the source. |

The grain, spectral and pitch-sync engines read a **source** (`slot_a.source`, `slot_b.source`): the loaded **sample** (0) or the
**live** window of the device's audio input (1). The wavetable engine reads neither. Position, transpose, pan and the
grain settings below apply to the three that read a source.

**Sample.** Registered like the Grain Sampler (`takes_samples`): drop a file on the device or load it from the browser,
the device holds one sample (a drop replaces it, the copy modifier adds zones as the Grain Sampler does), the first
zone that matches a note plays, its start and end are the window the engines read (position 0 to 100 % is that
window) and its root key, transpose, tune, gain and pan apply. With no map the built-in source plays; with a map that
has no zone for a note, an engine that reads the sample is silent for that note and the other slot still sounds. A
sample swap allocates nothing and fades a voice that loses its zone in 5 ms.

**Live.** The device's two audio inputs are written into a ring of 6.1 seconds that `prepare` allocates (the audio
path allocates nothing; a mono input on `in_l` alone feeds both sides). The engines read a window of the newest
`live.length` ms of it (100 ms to 4 s, or what the ring holds so far): position 0 is the oldest sound of the window
and 1 the newest, and a key plays the window at its pitch with middle C at the pitch it was heard. `live.freeze` stops
the writing: the window is then what it was when the freeze was set, and the notes keep playing it while the input
goes on or stops; setting the freeze off resumes the writing. A grain or frame never starts so near the newest sound
that it would read past it. A skipped (idle) device writes silence into the ring while it is not frozen, so the ring is
what it would have been. Not finite input values are written as zero. The panel's live view reads the peaks of the
input from the device's scope tap: one frame per 8 ms (the loudest sample of that stretch, `LIVE_BIN_MS`),
written only while the tap is live and observed and the input is not frozen, so a panel nobody looks at costs two
relaxed loads per batch; the tap's ring is made by the interface when it asks for it and the audio path allocates
nothing. The sound is the same with the tap on or off.

**Grain.** A voice starts `grain.density` grains a second, each lasting `grain.size`, shaped by `grain.window`,
starting at the slot's position plus the scan (`grain.scan`, window lengths per second) plus a random spray
(`grain.spray`), with a share `grain.reverse` read backwards, a random pan up to `grain.spread` and a random pitch up
to `pitch.random` cents. The grain pitch is `pitch.key_track` of the distance from the source's root key, the slot's
`transpose`, `pitch.fine`, the bend and the other pitch sources. A grain that fits in the window is kept inside it. A
lane holds at most `grain.limit` grains per voice, the one closest to its end making room for a new one; the level is
scaled by 1/√overlap so density and size change the texture rather than the loudness.

**Wavetable.** Reads one of the twelve factory tables (`slot_a.table`, `slot_b.table`) at the frame position of the slot, with
the mip level that keeps every harmonic under Nyquist, at the key's pitch plus the slot's transpose. The imported
table of the Wavetable Synth is not offered here. The level is 0.5.

**Spectral.** A stream of frames of 1024 samples (2048 above 60 kHz) every quarter of a frame, each a *spectral
grain*: the magnitudes of the source's spectrum at the lane's position (the position, scan and spray of the grain
engine move it, frame by frame), with phases that a phase vocoder keeps running from frame to frame, so a position
held still is a steady tone and not a buzz of repeated grains. The pitch is a transposition (the source is read at that
speed, the spectrum moves with it). `spectral.shift` adds a number of hertz to every partial (rounded to whole bins of
rate / frame: 46.9 Hz at 48 kHz), which breaks the harmonic series, and `spectral.blur` smooths the magnitudes over up
to 24 bins either side and from frame to frame, which turns the partials into a wash. The engine analyses the sum of
the two channels and pans the result by the slot's pan; `grain.density`, `grain.size`, `grain.window`,
`grain.reverse`, `grain.spread` and `pitch.random` do not apply. Only `+ - * /` and `sqrt` touch the audio, so the
output is the same on every platform. The frames and the transform tables are allocated by `prepare`.

**Pitch sync.** For a voice or a played note that must keep its pitch while the position scans. The engine finds the
period of the source around the lane's position (a normalised square-difference search over the range `psync.range`:
low 50 to 250 Hz, medium 80 to 500 Hz, high 150 to 1000 Hz; repeated when the position has moved 4 ms; 10 ms when the
sound has no period), centres a Hann grain two periods long on the nearest pitch mark (the highest sample within half a
period) and starts one every period of the pitch asked for, so the pitch is the source's pitch times the key's
ratio, and the grain itself is read at the source's own speed, which leaves the formants where they are. Scan, spray,
`grain.reverse`, `grain.spread` and `grain.window` apply. A pitch above the source's overlaps the grains more and
lowers their level to match. Well below an octave under the source the grains no longer overlap and the source's own
partials show. The analysis only reads the source; nothing allocates.

### Modulation matrix

Eight slots, each a source, a target, an amount and an optional `via` source that scales it, as in the Poly Synth
(`internal.modN_source`, `internal.modN_target`, `internal.modN_via` and `modN_amount`, N = 1 to 8). Sources, by id:
0 amp envelope, 1 mod envelope, 2 LFO 1, 3 LFO 2, 4 velocity, 5 key (C4 is 0, one unit is five octaves), 6 mod wheel,
7 pressure. Targets, by id: 0 position A, 1 position B (added to the position), 2 grain size and 3 grain density (two
octaves at amount 1), 4 pitch (24 semitones), 5 cutoff (6 octaves), 6 level (the gain is 1 plus the sum, not below
0), 7 mix and 8 spray (added). A device with no slot does not run the matrix at all.

### Sockets

`notes_in` (Notes in), `in_l` and `in_r` (the audio the live source records), `pitch_cv_in` (adds `cv.pitch_amount`
semitones at CV +1), `position_cv_in` (adds `cv.position_amount` x CV to both positions), `cutoff_cv_in` (adds
`cv.cutoff_amount` octaves), `level_cv_in` (scales the output by up to `cv.level_amount` x 24 dB, when cabled),
`out_l` and `out_r`.

### Params

The ids are the indices in this order; the matrix slots come last (ids 57 to 88).

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `voices` | 1 to 16 | 8 | none | Linear | yes |
| `master.level` | -60 to 6 | -6 | dB | dB | no |
| `mix` | 0 to 1 | 0 | percent | Linear | no |
| `slot_a.engine` | 0 to 4: the engines above | 1 | choice | Linear | yes |
| `slot_a.position` | 0 to 1 | 0.2 | percent | Linear | no |
| `slot_a.table` | 0 to 11: the factory tables | 0 | choice | Linear | yes |
| `slot_a.transpose` | -24 to 24 | 0 | semitones | Linear | yes |
| `slot_a.pan` | -1 to 1 | 0 | none | Linear | no |
| `slot_b.engine` | 0 to 4 | 2 | choice | Linear | yes |
| `slot_b.position` | 0 to 1 | 0 | percent | Linear | no |
| `slot_b.table` | 0 to 11 | 0 | choice | Linear | yes |
| `slot_b.transpose` | -24 to 24 | 0 | semitones | Linear | yes |
| `slot_b.pan` | -1 to 1 | 0 | none | Linear | no |
| `grain.density` | 1 to 200 | 24 | Hz | Exp | no |
| `grain.size` | 5 to 500 | 90 | ms | Exp | no |
| `grain.window` | 0 to 2: Hann, Tukey, Percussive | 0 | choice | Linear | yes |
| `grain.timing` | 0 to 1 | 0.3 | percent | Linear | no |
| `grain.reverse` | 0 to 1 | 0 | percent | Linear | no |
| `grain.spread` | 0 to 1 | 0.5 | percent | Linear | no |
| `grain.limit` | 1 to 64 | 32 | none | Linear | yes |
| `grain.spray` | 0 to 1 | 0.08 | percent | Linear | no |
| `grain.scan` | -4 to 4 | 0 | none | Linear | no |
| `live.length` | 100 to 4000 | 1000 | ms | Exp | no |
| `live.freeze` | 0 to 1 | 0 | toggle | Linear | yes |
| `pitch.key_track` | 0 to 1 | 1 | percent | Linear | no |
| `pitch.fine` | -100 to 100 | 0 | cents | Linear | no |
| `pitch.random` | 0 to 1200 | 0 | cents | Linear | no |
| `filter.enabled` | 0 to 1 | 0 | toggle | Linear | yes |
| `filter.mode` | 0 to 2: LP12, BP12, HP12 | 0 | choice | Linear | yes |
| `filter.cutoff` | 20 to 20000 | 8000 | Hz | Exp | no |
| `filter.resonance` | 0 to 1 | 0.2 | percent | Linear | no |
| `filter.key_track` | 0 to 1 | 0 | percent | Linear | no |
| `filter.env_amount` | -1 to 1 | 0 | none | Linear | no |
| `env.amp.attack`, `.decay`, `.release` | 0.5 to 10000 | 30, 400, 400 | ms | Exp | no |
| `env.amp.sustain` | 0 to 1 | 1 | percent | Linear | no |
| `velocity.amp` | 0 to 1 | 0.5 | percent | Linear | no |
| `env.mod.attack`, `.decay`, `.release` | 0.5 to 10000 | 5, 600, 300 | ms | Exp | no |
| `env.mod.sustain` | 0 to 1 | 0 | percent | Linear | no |
| `lfo1.wave`, `lfo2.wave` | 0 to 4: sine, triangle, saw, square, sample&hold | 0, 1 | choice | Linear | yes |
| `lfo1.rate`, `lfo2.rate` | 0.05 to 30 | 0.5, 3 | Hz | Exp | no |
| `cv.pitch_amount` | 0 to 24 | 12 | semitones | Linear | no |
| `cv.position_amount` | 0 to 1 | 0.5 | percent | Linear | no |
| `cv.cutoff_amount` | 0 to 4 | 2 | octaves | Linear | no |
| `cv.level_amount` | 0 to 1 | 1 | percent | Linear | no |
| `bend.range` | 0 to 24 | 2 | semitones | Linear | yes |
| `wheel.spray` | 0 to 1 | 0.5 | percent | Linear | no |
| `slot_a.source`, `slot_b.source` | 0 to 1: sample, live | 0 | choice | Linear | yes |
| `spectral.blur` | 0 to 1 | 0 | percent | Linear | no |
| `spectral.shift` | -2000 to 2000 | 0 | Hz | Linear | no |
| `psync.range` | 0 to 2: low, medium, high | 1 | choice | Linear | yes |

### Behaviour (as built)

- **Voices.** Up to `voices` notes sound; a note that finds none free takes the oldest, which fades out over 2 ms.
  A change of a slot's engine or table under a sounding voice fades that slot out in 2 ms, switches and fades it in.
- **Filter.** Off by default; when on, a stereo pair of 12 dB state-variable filters per voice, cutoff
  `filter.cutoff` x 2^(`filter.env_amount` x 6 x mod envelope + `filter.key_track` x (key - 60) / 12 + the matrix
  target x 6 + `cv.cutoff_amount` x CV).
- **Expression.** A note's tuning adds its semitones to that voice's pitch, its slide adds to both positions and its
  pressure raises the gain by up to 6 dB. Pitch bend moves every voice by up to `bend.range` semitones; the mod
  wheel opens the spray by `wheel.spray` and is also a matrix source; sustain pedal, volume and expression act as in
  the other instruments.
- **Output.** The sum of the voices x `master.level` (5 ms smoothing), through the Poly Synth's soft limiter
  (|x| <= 4 whatever the params and the input are).
- **Idle.** With no voice active or waiting to start and the gains on their targets the device says it is quiescent
  and the engine leaves it uncalled while its inputs are silent and nothing reaches it; the skip moves the two LFOs
  on and writes silence into the live ring (unless frozen), so the audio is bit for bit what a processed batch gives.
- **Deterministic.** Each note seeds its own random streams from the patch seed and the note's start number, so two
  renders of the same notes are the same samples at every host block size, with the plugin sandbox on or off.
- **Panel.** A panel of its own (`crates/ui/src/graintable_panel.rs`): the two slots as columns, the live input with a
  big FREEZE button, the grain, pitch sync, filter, pitch and spectral sections, the two envelopes drawn and draggable
  and the LFOs on the front, controls no engine uses dimmed; the envelope knobs, voices, bend, wheel spray and the CV
  trims on the back beside the sockets; and the generic modulation matrix panel.

### Tests

The unit tests are in [graintable/tests.rs](../crates/devices/src/graintable/tests.rs) (the engines and the mix, the
key and transposition, the live window and its freeze, the sample map and its swap, the matrix, the expression, the
voices, determinism, the allocation guard, the idle skip for three engine pairs and the LFO shortcut), the blocks in
`psync` and `spectral_grain` of the dsp crate, the bounds in `qa_devices.rs` and `bounded_tests.rs`, the idle render
in `crates/render/tests/idle_instruments.rs` and a bounce at every host block size in
`crates/render/tests/graintable_demo.rs`.

---

## Line Mixer: `atomik.line-mixer` (Mixer)

Six stereo channels into a stereo master. Source:
[crates/devices/src/line_mixer.rs](../crates/devices/src/line_mixer.rs).

### Sockets

For each channel *n* = 1 to 6, in this order:

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `ch{n}_in_l` | Audio | in | Left input |
| `ch{n}_in_r` | Audio | in | Right input |
| `ch{n}_level_cv_in` | CV | in | When connected, multiplies the channel gain by the CV clamped to 0..1. Unconnected means gain × 1. |

Then:

| Key | Kind | Direction |
|---|---|---|
| `master_l` | Audio | out |
| `master_r` | Audio | out |

### Params

For each channel *n* = 1 to 6, in this order:

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `ch{n}.level` | −60 to 6 (−60 = silent) | 0 | dB | dB | no |
| `ch{n}.pan` | −1 (left) to 1 (right) | 0 | none | Linear | no |
| `ch{n}.mute` | 0 or 1 | 0 | toggle | Linear | yes |
| `ch{n}.solo` | 0 or 1 | 0 | toggle | Linear | yes |

Then:

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `master.level` | −60 to 6 (−60 = silent) | 0 | dB | dB | no |
| `ch{n}.aux` (six, after `master.level`) | −60 to 6 (−60 = off) | −60 | dB | dB | no |
| `aux.pre` | 0 or 1 | 0 | toggle | Linear | yes |
| `aux.return.level` | −60 to 6 (−60 = silent) | 0 | dB | dB | no |

Sockets after `master_r`: `aux_send_l` and `aux_send_r` (audio out), `aux_return_l` and
`aux_return_r` (audio in).

**Aux.** Each channel sends its signal times `ch{n}.aux` to the aux outputs. A post-fader send
(default) follows the channel's level, pan, CV, mute and solo; with `aux.pre` the send takes the
input before level, pan and CV but is still silenced by mute and by another channel's solo.
`aux_return_l` and `aux_return_r` come back into the master sum at `aux.return.level`, before the
master level; an unconnected return adds nothing, so a mixer without an aux sums exactly as before.

### Behaviour (as built)

- **Pan law.** Pan is constant power with −3 dB at the centre: gain L = cos θ and gain R = sin θ,
  with θ = (pan + 1)·π/4. Stereo channels use the same law: left × cos θ, right × sin θ.
- **Mono channels.** If only one input of a channel is connected, the channel is mono and that input
  feeds both sides before panning. This applies to `_l` only (as specified) and also to `_r` only
  (an as-built extension).
- **Solo and mute.** If any channel is soloed, only soloed, un-muted channels are heard. Mute always
  silences the channel.
- **Smoothing.** Channel and master gain changes are smoothed over 5 ms.

---

## Stereo Delay: `atomik.stereo-delay` (Effect)

A stereo delay with free or tempo-synced time, feedback, dry/wet mix and ping-pong. Source:
[crates/devices/src/stereo_delay.rs](../crates/devices/src/stereo_delay.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | |
| `in_r` | Audio | in | |
| `out_l` | Audio | out | |
| `out_r` | Audio | out | |
| `time_cv_in` | CV | in | When connected: clamped to −1..+1, and the delay time is multiplied by 2^CV (then clamped to 1–4000 ms) |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `time.mode` | 0–1: ms, sync | 1 (sync) | choice | Linear | yes |
| `time.ms` | 1 to 4000 | 375 | ms | Exp | no |
| `time.sync` | 0–11: 1/32, 1/16T, 1/16, 1/16D, 1/8T, 1/8, 1/8D, 1/4T, 1/4, 1/4D, 1/2, 1/1 | 6 (1/8D) | choice | Linear | yes |
| `feedback` | 0 to 0.95 | 0.4 | percent | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 0.3 | percent | Linear | no |
| `ping_pong` | 0 or 1 | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Delay time.** The time is `time.ms`, or the `time.sync` note value at the patch tempo (1/4 at
  120 BPM = 0.5 s). It is then scaled by the time CV and clamped to 1–4000 ms.
- **Time changes.** A change glides the read position with interpolated reads. Small changes take 50
  ms. The glide speed is capped (the read head stays between standstill and 2× speed), so large
  jumps take longer, about 1 s per second of change. They are heard as a bounded pitch sweep and
  never click.
- **Feedback and mix.** Both are smoothed over 5 ms. Output = dry × (1 − mix) + wet × mix.
- **First batch.** The first batch after `prepare` or `reset` starts at the target values with no glide.
- **Ping-pong.** The input is summed to mono, **(L + R) / 2, into the left line**, and the feedback
  crosses L → R → L. The echoes therefore alternate sides and the stereo image of the input is not
  kept. When ping-pong is off, the two lines are independent.
- **Idle.** Once both lines hold only zeros (4 s of silence after the last repeat), the feedback and mix
  have arrived, the glide has landed and no CV is connected, the device says it is quiescent and the
  engine leaves it uncalled while its inputs stay silent; sound, a note, a parameter, tempo or transport
  change, or a new cabling wakes it. The audio is bit for bit the same either way.


---

## Echo: `atomik.echo` (Effect)

A stereo echo whose repeats can be coloured, wobbled, diffused, crushed and ducked, with a normal,
a triggered and a roll mode. Source: [crates/devices/src/echo.rs](../crates/devices/src/echo.rs),
the delay line in [crates/dsp/src/echo.rs](../crates/dsp/src/echo.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l`, `in_r` | Audio | in | |
| `out_l`, `out_r` | Audio | out | |
| `trigger_in` | CV | in | Gate for the `triggered` mode (high above 0.5); unconnected, the repeats are always heard |
| `loop_send_l`, `loop_send_r` | Audio | out | The repeats about to be fed back, after the loop's colour, crush and diffusion (stage 1) |
| `loop_return_l`, `loop_return_r` | Audio | in | Takes the signal that is fed back instead (stage 2); patch a device between the sends and the returns to put it in the feedback loop |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `time.mode` | 0–1: ms, sync | 1 (sync) | choice | Linear | yes |
| `time.ms` | 1 to 4000 | 375 | ms | Exp | no |
| `time.sync` | 0–11 as the stereo delay | 5 (1/8) | choice | Linear | yes |
| `feedback` | 0 to 0.95 | 0.4 | percent | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 0.3 | percent | Linear | no |
| `mode` | 0–2: normal, triggered, roll | 0 | choice | Linear | yes |
| `color.drive` | 0 to 1 (up to +12 dB into a soft saturator in the loop) | 0 | percent | Linear | no |
| `color.low` | 20 to 2000 (high-pass in the loop; off at 20) | 20 | Hz | Exp | no |
| `color.high` | 500 to 20000 (low-pass in the loop; off at 20000) | 20000 | Hz | Exp | no |
| `diffusion` | 0 to 1 (two allpass sections in the loop) | 0 | percent | Linear | no |
| `wobble.depth` | 0 to 1 (up to 8 ms of time modulation) | 0 | percent | Linear | no |
| `wobble.rate` | 0.1 to 8 | 0.6 | Hz | Exp | no |
| `crush.bits` | 2 to 16 (16 is off) | 16 | none | Linear | yes |
| `duck` | 0 to 1 | 0 | percent | Linear | no |
| `ping_pong` | 0 or 1 | 0 | choice | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Loop breakout.** A device cabled from `loop_send_l/r` to `loop_return_l/r` (a filter, a pitch shifter, a reverb)
  sits in the feedback loop. The returns are the echo's second processing stage, so the engine runs the echo, then
  the patched device, then the return, and the model does not see the cable as a loop. A device in the loop adds one
  engine batch (64 frames) to the trip, so while a cable is in a return the line is 64 frames shorter and the input is
  written one batch late: the repeats stay at exact multiples of the echo time (`feedback` to the power of the repeat,
  times whatever the device does to each pass), and the time cannot be shorter than 66 frames. Connecting or
  disconnecting a return glides the time like any other change of it. The sends are copies of the loop signal and
  cost nothing unconnected; with nothing in the returns the echo is bit for bit what it was before the jacks
  existed. An engaged bypass runs the effect's second stage as well while the effect runs, and stops it with the
  rest of the effect.
- **Time.** `time.ms`, or the `time.sync` note value at the patch tempo. A change glides by at most
  0.25 samples per sample, so a jump bends the pitch of the repeats by at most 25 %. The line holds
  4 s and is allocated in `prepare`. Latency is 0.
- **The loop.** Every pass through the loop goes through the colour saturator
  (`u/√(1+u²)/g`, unity small-signal gain), the one-pole low and high filters, the bit crusher and
  the diffusers, then the feedback gain. No stage has a gain above 1, so the loop is stable at the
  largest feedback, and a held roll stays bounded. The diffusers add a few milliseconds to each
  pass; at 0 they are skipped.
- **Wobble.** The line's own sine modulation, inverted between the channels. It is deterministic
  (the phase restarts on reset).
- **Duck.** The wet gain is `1 − duck × min(1, 4 × env)`, `env` a follower of the louder input
  channel (5 ms attack, 150 ms release); the loop keeps running underneath.
- **Modes.** Normal; triggered: the repeats are heard only while `trigger_in` is high (2 ms fade);
  roll: the input is cut and the feedback is 100 %, so what the line holds repeats without decay
  (with colour, crush or diffusion on it evolves).
- **Mix.** Output = dry × (1 − mix) + wet × duck × gate × mix; `mix` 0 is the dry input bit for bit.
  Feedback and mix are smoothed over 5 ms.
- **Idle.** Once both lines hold only zeros (every write of the last 2^18 samples was `+0.0`: about 5.5 s of silence
  after the last repeat at 48 kHz), the loop filters that are on, the diffusers and the trigger gate have settled,
  the glide and the smoothers sit on their targets and no trigger cable is connected, the device says it is
  quiescent and the engine leaves it uncalled while its inputs stay silent; it then only moves the wobble phase and
  the duck follower on, as a processed silent batch would. Sound, a note, a parameter, tempo or transport change,
  or a new cabling wakes it. A loop at full feedback (roll) holding sound never rests. The audio is bit for bit
  the same either way.
- **Not built.** The loop send and return breakout jacks (they need a staged device, which
  the bypass wrapper does not support).

---

## Reverb: `atomik.reverb` (Effect)

A stereo algorithmic reverb with three algorithms. Source:
[crates/devices/src/reverb.rs](../crates/devices/src/reverb.rs), building blocks in
[crates/dsp/src](../crates/dsp/src) (`fdn`, `mod_delay`, `allpass`, `parabolic_lfo`,
`block_smoother`, `det_math`).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | |
| `in_r` | Audio | in | |
| `out_l` | Audio | out | |
| `out_r` | Audio | out | |
| `mix_cv_in` | CV | in | added to `mix` through `mix_cv_trim` |
| `sc_in_l` | Audio | in | the key of the duck and the gate (see below) |
| `sc_in_r` | Audio | in | |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `algorithm` | 0–2: room, hall, plate | 1 (hall) | choice | Linear | yes |
| `predelay` | 0 to 250 | 20 | ms | Linear | no |
| `size` | 0 to 1 | 0.5 | percent | Linear | no |
| `decay` | 0.2 to 20 (seconds) | 2 | none | Exp | no |
| `damping` | 0 to 1 | 0.4 | percent | Linear | no |
| `lowcut` | 20 to 1000 | 80 | Hz | Exp | no |
| `early` | 0 to 1 (0 = late only, 0.5 = balanced, 1 = early only) | 0.5 | percent | Linear | no |
| `width` | 0 (mono) to 1 | 1 | percent | Linear | no |
| `modulation` | 0 to 1 | 0.5 | percent | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 0.3 | percent | Linear | no |
| `freeze` | 0 or 1 | 0 | toggle | Linear | yes |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `mix_cv_trim` | −1 to 1 | 1 | percent | Linear | no |
| `duck` | 0 to 1 | 0 (off) | percent | Linear | no |
| `duck_release` | 20 to 2000 | 300 | ms | Exp | no |
| `duck_mode` | 0–2: broadband, low band, band | 0 | choice | Linear | yes |
| `duck_freq` | 60 to 8000 | 250 | Hz | Exp | no |
| `duck_threshold` | −60 to 0 | −30 | dB | Linear | no |
| `key_gate` | 0 or 1 | 0 | toggle | Linear | yes |
| `key_gate_hold` | 0 to 500 | 80 | ms | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Duck and key gate (the key).** The reverb can be ducked, and gated, by the level of another
  signal, on the wet path only: the dry signal is never touched, bit for bit. The key is `sc_in_l`
  and `sc_in_r` when one of them is cabled (a lone side feeds both) and the main input otherwise.
  Its level is the larger of the two channels, followed by a peak follower with a 5 ms attack and
  a `duck_release` fall. Both read the same `duck_threshold`. The duck engages linearly between
  half the threshold (6 dB under) and the threshold; at full engagement it takes the share `duck`
  out of the part it works on. *Broadband* turns the whole wet signal down; with the duck at 0 or
  the key silent the wet signal is untouched. *Low band* splits the wet signal at `duck_freq` with
  a 24 dB per octave Linkwitz-Riley pair and turns the part under it down (the halves add up to
  an allpass of the wet signal, so this mode shifts the phase around `duck_freq` while the duck is
  on). *Band* cuts a bell of Q 2 at `duck_freq` (at most 40 dB at its centre). The key gate
  (`key_gate`) closes the wet output `key_gate_hold` ms after the key last exceeded the threshold,
  with a 12 ms fade, and opens within 1 ms: the tail stops when the dry track stops. A hold of 0
  keeps it open. The reverb of the Add Reverb Send wizard cables the track's channel to the key
  and turns the duck on.
- **Structure.** Pre-delay, a one-pole low cut, six early-reflection taps per side from a tapped
  delay, and a late tail from an 8-line feedback route network (Hermite-interpolated delay lines, a
  damping lowpass, a feedback gain and an in-loop allpass per line, mixed by an orthonormal 8×8
  Hadamard matrix). Two allpass diffusers per side feed the network. The left and right tails are
  taken with two orthogonal Hadamard sign rows, so they are uncorrelated at `width` 1; `width` 0
  collapses the wet signal to mono.
- **Algorithms.** *Room*: lines 17–44 ms, dense early taps (3–30 ms), brighter damping range (14 kHz
  at `damping` 0), little modulation. *Hall*: lines 33–94 ms, late and widely spaced early taps
  (7–62 ms), darker (10 kHz), full modulation. *Plate*: lines 11–44 ms, very dense, weak early taps
  (2–17 ms), brightest (16 kHz), most modulation. All delay times are multiplied by
  `0.25 + 1.5 × size`.
- **Decay.** Line *i* has loop time T_i = d_i + a_i samples (its delay plus its allpass delay) and
  gain g_i = 10^(−3 · 0.93 · T_i / (sr · `decay`)). Every line therefore loses 60 dB in about
  `decay` seconds, and so does the whole tail; 0.93 is an empirical factor found by measuring the
  impulse response. The damping lowpass has unity gain at DC: `decay` is the low and mid frequency
  RT60, and `damping` shortens the high end. A level compensation of (2 / `decay`)^¼ on the late
  signal keeps the wet level within a few dB over the decay range.
- **Damping.** Cutoff = `fc_top` × 2^(−6 × `damping`); at `damping` 0 the filter is bypassed.
- **Modulation.** Each line has its own parabolic LFO (0.2–1.3 Hz) with a start phase and rate taken
  from the device seed; the delay excursion is at most about 0.5 ms. It breaks up metallic ringing
  and is fully deterministic (no libm in the per-sample path).
- **Smoothing and clicks.** All controls are smoothed per batch and ramped across it. Line lengths,
  early tap times and tap gains use 250 ms / 100 ms smoothing, so changing `size` or `algorithm`
  bends the delays slowly (a gentle pitch glide of the tail) and never clicks. Decay, damping, low
  cut, width, mix, output and balance use 20–60 ms. The first batch after `prepare` or `reset`
  starts at the target values.
- **Freeze.** Fades over 25 ms: feedback gains go to 1, damping is bypassed and the input is muted,
  so the tail's energy circulates unchanged (about 3 dB lost over 8 s, from interpolation).
  Unfreezing lets it decay again.
- **Mix and latency.** Output = dry × (1 − `mix`) + wet × `mix` × output gain. The dry signal is
  never delayed and `output` applies to the wet signal only; at `mix` 0 the input is copied bit for
  bit. Latency is 0. `predelay` delays only the wet signal.
- **Safety.** Feedback state flushes values below 1e-20 to exactly 0 (no denormals; a decayed tail
  is exactly 0). Non-finite input samples are treated as 0 on the wet path. The wet signal is
  clamped to ±32.
- **Meter values.** `[output peak L, output peak R, tail RMS]`, linear, of the last batch.
- **Buffers** are allocated in `prepare` for the largest size at the sample rate (about 0.17 s per
  FDN line, 0.25 s for the pre-delay).
- **Idle.** Once every delay has been written nothing but `+0.0` for as long as its longest ring (the pre-delay,
  a third of a second), the low cut, the damping filters and the allpasses hold exact zeros (the tail decays
  until the 1e-20 flush: 400 dB down, about 13 s at a decay of 2 s), every smoothed control sat on its target
  when the batch began (a size change takes a few seconds to settle) and the key duck and gate are off and no mix
  CV is connected, the device says it is quiescent and the engine leaves it uncalled while its inputs stay
  silent; it then only moves the eight modulation LFOs on and zeroes the meter values, as a processed silent
  batch does. Sound, a note, a parameter, tempo or transport change, or a new cabling wakes it. A frozen tail
  holds its sound and never rests, and a reverb with the key duck or gate on is always processed. The audio is
  bit for bit the same either way.

---

## Space Reverb: `atomik.space-reverb` (Effect)

A stereo algorithmic reverb for large and unusual spaces. It runs the same engine as the
[reverb](#reverb-atomikreverb-effect) (feedback network, early taps, RT60-calibrated decay, damping,
freeze, mix behaviour, buffers) with four other algorithms and two extra output stages. Source:
[crates/devices/src/space_reverb.rs](../crates/devices/src/space_reverb.rs) around
[crates/devices/src/reverb.rs](../crates/devices/src/reverb.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | |
| `in_r` | Audio | in | |
| `out_l` | Audio | out | |
| `out_r` | Audio | out | |
| `mix_cv_in` | CV | in | added to `mix` through `mix_cv_trim`, as in the reverb |
| `sc_in_l` | Audio | in | the key of the duck and the gate, as in the reverb |
| `sc_in_r` | Audio | in | |

### Params

The first thirteen params are those of the reverb with the same meaning; `decay` defaults to 3 s.
The last seven before `bypass` (`duck` to `key_gate_hold`) are the reverb's keyed duck and gate.

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `algorithm` | 0–3: arena, cathedral, spring, echoverb | 0 (arena) | choice | Linear | yes |
| `predelay` | 0 to 250 | 20 | ms | Linear | no |
| `size` | 0 to 1 | 0.5 | percent | Linear | no |
| `decay` | 0.2 to 20 (seconds) | 3 | none | Exp | no |
| `damping` | 0 to 1 | 0.4 | percent | Linear | no |
| `lowcut` | 20 to 1000 | 80 | Hz | Exp | no |
| `early` | 0 to 1 | 0.5 | percent | Linear | no |
| `width` | 0 (mono) to 1 | 1 | percent | Linear | no |
| `modulation` | 0 to 1 | 0.5 | percent | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 0.3 | percent | Linear | no |
| `freeze` | 0 or 1 | 0 | toggle | Linear | yes |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `mix_cv_trim` | −1 to 1 | 1 | percent | Linear | no |
| `highcut` | 1000 to 20000 | 20000 | Hz | Exp | no |
| `gate` | 0 (off) to 500 | 0 | ms | Linear | no |
| `gate_level` | −60 to 0 | −40 | dB | Linear | no |
| `duck` | 0 to 1 | 0 (off) | percent | Linear | no |
| `duck_release` | 20 to 2000 | 300 | ms | Exp | no |
| `duck_mode` | 0–2: broadband, low band, band | 0 | choice | Linear | yes |
| `duck_freq` | 60 to 8000 | 250 | Hz | Exp | no |
| `duck_threshold` | −60 to 0 | −30 | dB | Linear | no |
| `key_gate` | 0 or 1 | 0 | toggle | Linear | yes |
| `key_gate_hold` | 0 to 500 | 80 | ms | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Algorithms.** *Arena*: lines 47–134 ms, widely spaced early reflections (12–90 ms). *Cathedral*:
  lines 62–181 ms, late soft early reflections, dark (7 kHz at `damping` 0). *Spring*: lines 8–24 ms
  with a high allpass coefficient (0.78): the highs arrive behind the lows, the chirp of a sprung tank.
  *Echoverb*: lines 83–311 ms with little diffusion behind evenly spaced early repeats (61–485 ms), an
  echo that melts into a tail. Delay times scale with `size` as in the reverb.
- **High cut.** A one-pole lowpass on the wet signal, smoothed like the other controls.
- **Gate.** `gate` is the hold time and `gate_level` the input level that keeps the gate open. The
  wet output fades out over 12 ms `gate` ms after the input last exceeded the level, and opens again
  within 1 ms. `gate` 0 keeps it open. This gate listens to the reverb's own input; the key gate
  (see the reverb) listens to the key.
- **Duck and key gate.** As the reverb, after the high cut and the gate.
- **Mix and latency.** As the reverb: latency 0, and at `mix` 0 the input is copied bit for bit.
- **Meter values.** `[output peak L, output peak R, tail RMS]`.
- **Idle.** The rule of the reverb (every delay empty for its whole ring, the largest algorithm's early-reflection
  ring being 1.4 s at 48 kHz; filters, allpasses and controls settled; no key duck or gate, no mix CV), and in
  addition the high cut holds exact zeros and the gate does not move on another silent sample: with a hold set it
  has closed (about half a second after the hold ran out), with no hold it is open. The device then says it is
  quiescent and the engine leaves it uncalled while its inputs stay silent; the modulation oscillators and the
  meters are moved on, so the audio is bit for bit the same either way.

---

## Convolution Reverb: `atomik.convolver` (Effect)

Convolves the input with an impulse response (IR) taken from an audio file of the project. Source:
[crates/devices/src/convolver.rs](../crates/devices/src/convolver.rs), the engine is
[crates/dsp/src/convolver.rs](../crates/dsp/src/convolver.rs). No impulse files ship with Atomik: drop
your own `.wav` on the device (a new drop replaces the old one).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | |
| `in_r` | Audio | in | |
| `out_l` | Audio | out | |
| `out_r` | Audio | out | |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `predelay` | 0 to 250 | 0 | ms | Linear | no |
| `lowcut` | 20 to 1000 | 20 | Hz | Exp | no |
| `highcut` | 1000 to 20000 (20000 is off) | 20000 | Hz | Exp | no |
| `width` | 0 (mono) to 1 | 1 | percent | Linear | no |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 0.3 | percent | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Impulse response.** The first zone of the device sample map, from its `start` to its `end`
  frame, at the session rate. A mono IR convolves both channels; a stereo IR convolves the left input
  with its left channel and the right input with its right channel. IRs longer than 5 seconds are cut
  with a short fade. Without an IR the wet signal is silent.
- **Level.** The IR is normalised to unit energy (the louder channel), so white noise keeps its power at
  `mix` 1 and `output` 0 dB, and swapping IRs does not change the level.
- **Zero latency.** The first 256 samples of the IR are convolved directly; the rest in uniform
  256-sample partitions in the frequency domain (overlap-save). `latency_frames()` is 0 and the result
  equals the direct convolution to float rounding. The sums run in a fixed order, so a bounce is
  bit-identical at every host block size.
- **Loading.** The partitions are sized for the IR the device holds when it is prepared (about 0.25 MiB
  with none, 2.4 MiB for 1 s, 6.8 MiB for 3 s and 11 MiB for 5 s at 48 kHz). A longer IR gets larger
  convolvers made off the audio thread, which the engine installs just before the sample map
  (`Device::reserver`, `Device::install_spare`): the input history, the loaded IR and a build in
  progress move over, so the output is bit for bit the same as with convolvers made for 5 s, except that
  the input of the moments before a longer IR replaces a shorter one was not recorded for the longer
  reach (the first IR of a device, and every IR loaded with a project, are exact). Installing a sample
  map only stores it; the partitions are transformed a few per batch, which takes a few hundred
  milliseconds for the longest IR. The first IR of a device is exact from the first sample. A later IR
  is built while the old one keeps sounding and is crossfaded in over 256 samples, so a swap never clicks.
- **Mix.** Output = dry × (1 − `mix`) + wet × `mix` × output gain; at `mix` 0 the input is copied bit for
  bit. `predelay`, `width`, `lowcut` and `highcut` shape the wet signal only.

---

## Vocoder: `atomik.vocoder` (Effect)

A 4 to 32 band channel vocoder: the carrier, band by band, scaled by the level of the modulator in
the same band; or, in its spectral mode, the carrier's spectrum shaped by the modulator's spectral
envelope. Source: [crates/devices/src/vocoder.rs](../crates/devices/src/vocoder.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | modulator (L and R are summed) |
| `in_r` | Audio | in | |
| `carrier_l` | Audio | in | carrier; with neither carrier cabled an internal white noise is used |
| `carrier_r` | Audio | in | |
| `out_l` | Audio | out | |
| `out_r` | Audio | out | |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `bands` | 4 to 32 | 16 | none | Linear | yes |
| `low` | 40 to 500 | 100 | Hz | Exp | no |
| `high` | 2000 to 16000 | 8000 | Hz | Exp | no |
| `bandwidth` | 0.5 to 2 | 1 | none | Linear | no |
| `attack` | 0.1 to 50 | 2 | ms | Exp | no |
| `release` | 1 to 500 | 40 | ms | Exp | no |
| `hiss` | 0 to 1 | 0.3 | percent | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 1 | percent | Linear | no |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `mode` | `band`, `spectral` | band | choice | Linear | yes |
| `resolution` | 0 to 1 (spectral mode: how much detail of the modulator's envelope is kept) | 0.6 | percent | Linear | no |
| `formant` | −12 to 12 (spectral mode: moves the envelope) | 0 | semitones | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Bands.** Centres are log-spaced from `low` to `high`. Each band is two cascaded 12 dB bandpass
  filters of unit peak gain, in the analysis path and in the synthesis path (per carrier channel).
  `bandwidth` scales the overlap of neighbours. Changing a band parameter retunes at the next batch.
- **Followers.** One follower per band tracks the rectified analysis output with `attack` and
  `release`; its value times 1.57 (the peak to mean-rectified ratio of a sine) is the band gain, so a
  sine modulator of amplitude *a* at a band centre scales a carrier tone there by about *a*.
- **Hiss.** The modulator highpassed at 6 kHz drives a follower that scales the internal noise by
  `hiss`, which keeps consonants audible above the top band.
- **Mix and latency.** In the band mode the latency is 0 and at `mix` 0 the input is copied bit for bit. The
  wet signal is clamped to ±32.
- **Spectral mode.** `mode` `spectral` runs an FFT engine instead of the bands
  (`crates/dsp/src/spectral_vocoder.rs`): frames of 1024 samples at 48 kHz (longer at higher rates, so a frame spans about the same time) with a hop of a
  quarter frame. The modulator's log magnitude is smoothed by cepstral liftering (`resolution` runs from 8 to a
  quarter of the frame cepstral coefficients on a log scale: few give a broad vowel-like envelope, many follow the
  modulator's detail; two passes, the second on the larger of the spectrum and the first smoothing, so the envelope
  rides the harmonics of a voice); the `formant` shift reads that envelope at `f / 2^(shift/12)`; each bin has a
  follower with `attack` and `release` (one step per frame); the carrier's bins are scaled by the result and the
  frames are overlap-added. The gain is the envelope in white-noise units: a white noise modulator with an rms of
  *s* scales the carrier by about *s* at every frequency. `bands`, `low`, `high`, `bandwidth` and `hiss` do nothing in
  this mode. It reports a latency of one frame to the song, the dry signal of `mix` is delayed by the same, and at
  `mix` 0 the delayed input is copied bit for bit. No allocation in `process` (the buffers are made in `prepare`);
  the log and exponential are the deterministic ones, so a bounce is bit-identical on every platform. The band mode
  is untouched: the default patch and every older project sound as before.

---

## Compressor: `atomik.compressor` (Effect)

A stereo feed-forward compressor with a sidechain input. Source:
[crates/devices/src/compressor.rs](../crates/devices/src/compressor.rs); the static curve is
`atomik_dsp::static_gain_reduction_knee_db`, the level maths use `log2_det` / `exp2_det` (no libm
per sample).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l`, `in_r` | Audio | in | |
| `sc_in_l`, `sc_in_r` | Audio | in | Sidechain key; used when `sc_enable` is on and at least one is cabled (a lone side feeds both channels) |
| `out_l`, `out_r` | Audio | out | |
| `gr_cv_out` | Cv | out | `1 - g`, `g` the smaller channel gain before makeup and mix (0 at rest; the console's convention) |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `threshold` | -60 to 0 | -18 | dB | Linear | no |
| `ratio` | 1 to 20 | 4 | none | Exp | no |
| `limit` | 0 or 1 (infinite ratio) | 0 | toggle | Linear | yes |
| `knee` | 0 to 24 (soft knee width, centred on the threshold) | 6 | dB | Linear | no |
| `attack` | 0.1 to 200 | 10 | ms | Exp | no |
| `release` | 5 to 2000 | 150 | ms | Exp | no |
| `auto_release` | 0 or 1 | 0 | toggle | Linear | yes |
| `lookahead` | 0 to 5 | 0 | ms | Linear | no |
| `makeup` | 0 to 24 | 0 | dB | Linear | no |
| `auto_makeup` | 0 or 1 | 0 | toggle | Linear | yes |
| `mix` | 0 (dry) to 1 (compressed) | 1 | percent | Linear | no |
| `sc_enable` | 0 or 1 | 0 | toggle | Linear | yes |
| `sc_hp` | 20 to 1000 (20 = off) | 20 | Hz | Exp | no |
| `sc_lp` | 1000 to 20000 (20000 = off) | 20000 | Hz | Exp | no |
| `stereo_link` | 0 (independent) to 1 (linked) | 1 | percent | Linear | no |
| `detector` | 0 peak, 1 RMS | 0 | choice | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Detector.** *Peak*: `|x|` per channel. *RMS*: one-pole mean square (10 ms), sine-calibrated so a
  sine of peak A reads A in both modes. The key is first filtered by a 2nd-order Butterworth
  high-pass (`sc_hp`) and low-pass (`sc_lp`), whatever the key source.
- **Stereo link.** Channel level in dB `l_c`; the detector level is
  `l_c + link × (max(l_L, l_R) − l_c)`. With `stereo_link` 1 both channels get the same reduction;
  with 0 they are independent.
- **Gain computer.** Soft knee of width `knee`: no reduction below `T − W/2`, a quadratic
  `(1 − 1/R)(x − T + W/2)² / (2W)` inside, `(1 − 1/R)(x − T)` above. `limit` makes the slope 1 (an
  infinite ratio). Measured against this analytic curve on 1 kHz sine steps (peak and RMS detector,
  2 thresholds × 3 ratios incl. limit × 3 knees × 9 levels): worst error 0.03 dB.
- **Ballistics, in dB.** Release with peak hold `y1 = max(c, a_r·y1 + (1 − a_r)·c)`, then attack
  `gr = a_a·gr + (1 − a_a)·y1` while `y1 > gr`, else `gr = y1`, with `a = exp(−1/(τ·sr))`. **The
  attack and release times are one-pole time constants**: attack is the time for the gain reduction
  to reach 63.2 % of a step, release the time to fall to 36.8 % of its starting value. Measured at
  5/100, 20/300 and 50/800 ms: within 0.1 % of the setting (the RMS detector adds its own 10 ms
  window to the attack).
- **Auto release.** `release` becomes the slow constant; the fast one is `max(release / 8, 2 ms)`. A
  fast peak-hold stage and a slow stage (fed by an integrated GR that follows the fast stage with a
  `release / 2` constant on the way up and at once on the way down) run in parallel and are combined
  with `max`: short peaks release fast, sustained compression slowly (measured with release 800 ms:
  the GR halves in 69 ms after a 30 ms burst, in 657 ms after 2 s of compression).
- **Lookahead and latency.** The audio path and the dry path are delayed by
  `round(lookahead × sr / 1000)` samples (at most 5 ms; the buffer is allocated in `prepare`) while
  the detector sees the undelayed key. `latency_frames()` is that **current** value (dynamic
  latency): the engine publishes device latencies after every batch boundary's parameter changes and
  bumps `latency_epoch`, so a host that recompiles on the epoch re-aligns PDC after the knob moves.
  Moving `lookahead` changes the delay at once (a click on programme material, as with any delay
  time). The tests check the impulse delay at 44.1, 48 and 96 kHz.
- **Makeup.** `makeup` plus, with `auto_makeup`, the reduction a 0 dBFS input would get with the
  current threshold, ratio and knee; the total is capped at 36 dB and smoothed per batch.
- **Mix.** `out = dry × (1 − mix) + wet × mix` with the dry path delayed by the lookahead: `mix` 0
  is the (delayed) input bit for bit.
- **Meter values** (3): input peak (linear, L/R max), output peak (linear), gain reduction in dB
  (largest of either channel in the batch).
- **Safety.** Non-finite input is treated as 0; `f64` state with denormal flushes.

---

## EQ: `atomik.eq` (Effect)

A seven-band stereo parametric EQ with selectable band shapes, 6 to 48 dB/oct cuts with resonance,
Mid/Side modes, CV on every band, and a scope tap for the spectrum behind its curve. Source:
[crates/devices/src/eq.rs](../crates/devices/src/eq.rs), filters from `atomik_dsp::SmoothedBiquad`;
panel: [crates/ui/src/eq_panel.rs](../crates/ui/src/eq_panel.rs).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out), and 19 CV inputs: `bandN_freq_cv_in` and
`bandN_q_cv_in` for every band N = 1 to 7 (the Q input is the resonance of a cut), and
`bandN_gain_cv_in` for the middle bands N = 2, 3, 4, 5, 7.

### The bands

The panel shows the bands in the order **LCF, 1, 2, 3, 4, 5, HCF**. The keys keep the numbers they
had before the seventh band was added, so band 4 on the panel is `band7`:

| Panel | Keys | Kind |
|---|---|---|
| LCF | `band1.on` / `.freq` / `.q`, `lowcut.slope` | low cut (high-pass) |
| 1 | `band2.on` / `.freq` / `.gain` / `.q` / `.shape` | middle, a low shelf by default |
| 2 | `band3.*` | middle, a bell by default |
| 3 | `band4.*` | middle, a bell by default |
| 4 | `band7.*` | middle, a bell by default (new; 0 dB, so off until it is used) |
| 5 | `band5.*` | middle, a high shelf by default |
| HCF | `band6.on` / `.freq` / `.q`, `highcut.slope` | high cut (low-pass) |

### Params

| Key | Range | Default | Unit | Discrete |
|---|---|---|---|---|
| `band1.on` / `.freq` / `.q` (LCF) | 0 or 1 / 20 to 2000 Hz / 0.3 to 4 (resonance) | 0 / 80 / 0.707 | toggle / Hz / none | on: yes |
| `lowcut.slope`, `highcut.slope` | 0 to 4: 12, 24, 48, 6, 36 dB/oct (shown 6, 12, 24, 36, 48) | 0 | choice | yes |
| `bandN.on` / `.freq` / `.gain` / `.q` (N = 2, 3, 4, 7, 5) | 0 or 1 / 20 to 20000 Hz (band2 to 5000, band5 from 500) / −24 to 24 dB / 0.1 to 18 | see the table above | toggle / Hz / dB / none | on: yes |
| `bandN.shape` (N = 2, 3, 4, 7, 5) | 0 to 3: Bell, Low shelf, High shelf, Notch | 1 (band2), 2 (band5), else 0 | choice | yes |
| `band6.on` / `.freq` / `.q` (HCF) | 0 or 1 / 1000 to 20000 Hz / 0.3 to 4 (resonance) | 0 / 16000 / 0.707 | toggle / Hz / none | on: yes |
| `output` | −24 to 24 | 0 | dB | no |
| `stereo.mode` | 0 to 4: Stereo, Mid, Side, Mid solo, Side solo | 0 | choice | yes |
| `spectrum.on` | 0 or 1: the spectrum behind the curve (a display setting) | 1 | toggle | yes |
| `display.range` | 0 to 2: ±6, ±12, ±24 dB (a display setting) | 1 | choice | yes |
| `bandN.freq_cv_trim`, `bandN.q_cv_trim` (N = 1 to 7), `bandN.gain_cv_trim` (N = 2, 3, 4, 5, 7) | −1 to 1 | 1 | percent | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | yes |

Frequencies and Q use the exponential taper, gains and `output` the linear one. `internal.analyser_live`
(never stored, default 0) is not set by the app for the EQ. Projects saved before the upgrade keep
their sound: the old keys mean what they meant, the shapes default to the old fixed types and the new params default to
"off" or "flat".

### Behaviour (as built)

- **Filters.** RBJ cookbook sections with `f64` coefficients and state. Frequency (log₂ Hz), Q (ln
  Q) and gain (dB) are smoothed with a 10 ms one-pole and the coefficients are recomputed every 16
  samples while a parameter moves, so sweeps do not zipper.
- **Shapes.** A middle band is a bell, a low shelf, a high shelf or a notch. A bell or shelf with
  exactly 0 dB counts as off; a notch ignores the gain and is active whenever the band is on.
  Shelves use a Q of 0.3 to 2, bells and notches 0.1 to 18. A shape change fades the band out
  (3 ms), rebuilds it and fades it in (10 ms), so it does not click.
- **Cut slopes.** 6 dB/oct is one first-order section, 12 dB/oct one 2nd-order section (Q = `q`),
  24, 36 and 48 dB/oct are 4th, 6th and 8th-order Butterworths. `q` of a cut (its resonance)
  scales the highest-Q section by `q / 0.7071`, so the default is the exact Butterworth (−3.01 dB
  at the corner) and a larger `q` adds resonance. A slope change is faded like a shape change.
- **Off bands are bit-transparent.** A band that is off, and a bell or shelf with exactly 0 dB gain,
  is skipped, so with every band off and `output` 0 dB the output equals the input bit for bit.
- **Stereo mode.** Stereo runs L and R through the bands. Mid and Side run the bands on `M = (L +
  R) / 2` or `S = (L − R) / 2` and leave the other part as it was; Mid solo and Side solo send the
  EQ'd part to both outputs. A change fades the output for one batch and clears the filter state.
- **CV.** Each CV is the batch mean clamped to −1..+1 times its trim: gain adds `cv · trim · 24` dB,
  frequency is multiplied by `2^(cv · trim · 4)`, Q by `2^(cv · trim · 2)`. Unconnected: bit-identical.
- **Spectrum tap.** The device owns a scope tap with the output after the output gain; the app keeps
  it live only while the panel is on screen with `spectrum.on` set and the device not bypassed, runs
  an FFT on it on the UI thread and draws the trace behind the curve.
- **Analyser.** It runs only while `internal.analyser_live` is set (the app leaves it off: the
  panel reads only the peaks). The mono mix of the output feeds a fixed bank of 16 RBJ band-pass
  biquads (Q 2.485, centres log-spaced from 40 Hz to 16 kHz).
  `meter_values` (18): `[0..16)` band energies (linear power), `[16]` output peak L, `[17]` output
  peak R (the panel's L/R meters).
- **Latency** 0. Non-finite input is treated as 0.

### The panel

A 7 U panel. The top is the response graph (the dB range is `display.range`): the spectrum of the
output, each active band tinted in its colour, the summed curve and a numbered handle per band (a
cut's handle is a pill on its own curve at the corner, a notch sits on the 0 dB line, a band that is
off has a hollow handle). The curve is computed with the same biquad designs as the DSP, so it matches
the sound for every shape and slope. Below it is one strip per band (ON, shape or slope, FREQ, GAIN,
Q or RESO, each with its value) and, at the right, OUTPUT with the L/R level meters, the stereo mode,
the SPECTRUM switch and the range.

- **Drag a handle:** frequency and gain together (a cut or a notch: the frequency), one undo step;
  Alt-drag changes the Q (the resonance of a cut); Esc cancels.
- **Wheel over a handle:** steps its Q.
- **Double-click a handle:** resets the band (frequency, gain, Q).
- **Double-click on the empty graph:** switches on the nearest middle band that is not in use and puts
  it there.
- **Right-click a handle:** the shape (middle bands) or the slope (cuts), Band on, Reset band.

The back is a grid of the CV inputs: the rows FREQ, GAIN and Q/RESO, the columns LCF, 1 to 5, HCF; each
cell is a jack with its trim knob under it (no GAIN cell for the cuts). The audio sockets are at the
right.

---

## Distortion: `atomik.distortion` (Effect)

Oversampled saturation, waveshaping and bitcrushing. Source:
[crates/devices/src/distortion.rs](../crates/devices/src/distortion.rs), oversampler in
[crates/dsp/src/oversample.rs](../crates/dsp/src/oversample.rs).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `curve` | 0–9: soft clip, hard clip, tube, foldback, bitcrush, tape, fuzz, modulate, warp, scream | 0 | choice | Linear | yes |
| `drive` | 0 to 48 | 12 | dB | Linear | no |
| `bias` | −1 to 1 | 0 | none | Linear | no |
| `tone` | −1 (dark) to 1 (bright), tilt of ±6 dB around 1 kHz | 0 | none | Linear | no |
| `output` | −24 to 12 (wet signal only) | 0 | dB | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 1 | percent | Linear | no |
| `crush.bits` | 1 to 16 | 8 | none | Linear | yes |
| `crush.rate` | 500 to 96000 (hold rate; at or above the sample rate no hold) | 96000 | Hz | Exp | no |
| `oversample` | 0–2: off, 2x, 4x | 2 | choice | Linear | yes |
| `drive_cv_trim`, `mix_cv_trim` | −1 to 1 | 1 | percent | Linear | no |
| `cut.low` | 20 to 2000 (12 dB/octave high-pass on the wet signal; off at 20) | 20 | Hz | Exp | no |
| `cut.high` | 1000 to 20000 (12 dB/octave low-pass on the wet signal; off at 20000) | 20000 | Hz | Exp | no |
| `body.mode` | 0–2: off, resonant, cabinet | 0 | choice | Linear | yes |
| `body.amount` | 0 to 1 (blend of the body bank into the wet signal) | 0.5 | percent | Linear | no |
| `body.size` | 0 to 1 (scales every corner by 2^(1 − 2 size); larger is lower) | 0.5 | percent | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Curves.** Soft clip `u/√(1+u²)`; hard clip `clamp(u, ±1)`; tube: `u/√(1+u²)` for `u ≥ 0` and
  `u/√(1+(1.25u)²)` below (the negative ceiling is −0.8, so it makes even harmonics: 2nd harmonic
  −30 dBc at +18 dB drive against −197 dBc for the soft clip); foldback `|((u+3) mod 4) − 2| − 1`
  (identity inside ±1, reflects at ±1); bitcrush `round(clamp(u) × 2^(bits−1)) / 2^(bits−1)`
  followed by a sample-and-hold at `crush.rate`. `u = x × drive + bias`; the curve value at zero
  input is subtracted so a bias is not a step, and a DC blocker (8 Hz one-pole high-pass) always
  follows.
- **Tape, fuzz, modulate, warp, scream** (appended after bitcrush, ceiling 1, all in
  [crates/dsp/src/shaper.rs](../crates/dsp/src/shaper.rs)): tape is the cubic knee `1.5u − 0.5u³`
  up to ±1; fuzz an asymmetric clip with a pre-gain of 4 and ceilings +1 and −0.6; modulate
  `u/(1+a²u²)^1.5` (the gain collapses after its peak at 1, so a loud signal folds back); warp the
  plateau `c(15 − 10c² + 3c⁴)/8` on `c = clamp(u, ±1)`; scream `clamp(3u, −0.5, 1)`. Each runs with
  first-order antiderivative anti-aliasing between the oversampler's stages (half an oversampled
  sample of delay, independent of the drive; the reported latency does not change).
- **Cut and body** (wet signal, after the DC blocker and before the tone tilt; all off by default
  so older patches render identically). `cut.low` and `cut.high` are 12 dB/octave sections.
  `body.mode` resonant is three peaks (110, 380, 1500 Hz, Q 4, +9, +8, +7 dB) times the size
  factor; cabinet is a high-pass at 75 Hz, a +5 dB peak at 120 Hz, a +4 dB presence peak at 2.4 kHz
  and a 5.2 kHz low-pass, all times the size factor. `body.amount` blends the bank in.
- **Oversampling.** The three nonlinear curves run between the halfband stages (see below).
  **Bitcrush and its sample-and-hold run at the base rate, without oversampling** (its aliasing is
  the effect); the signal still goes through the oversampler with an identity curve so the timing is
  identical for every curve.
- **Alias reduction** (5 kHz sine at 48 kHz, +24 dB drive on a 0.5 amplitude, alias power measured
  from 20 Hz to 19.2 kHz excluding the tone's harmonics): hard clip −14.2 dBc off, −29.2 dBc at 2x
  (15.0 dB lower), **−39.0 dBc at 4x (24.7 dB lower)**; soft clip 38.7 dB lower and tube 35.3 dB
  lower at 4x; foldback 22.5 dB lower; at +12 dB drive soft clip is 74 dB lower and tube 67 dB
  lower. A hard clip keeps a 1/k² harmonic tail, which limits what oversampling can do.
- **Tone** is a tilt: low shelf `−6 × tone` dB and high shelf `+6 × tone` dB at 1 kHz (RBJ, Q 0.707,
  smoothed); skipped at exactly 0.
- **Mix and latency (dynamic).** `latency_frames()` is the oversampler's latency for the current
  `oversample`: 0 (off), 29 (2x) or 35 samples at every sample rate, independent of the curve; the
  engine republishes it after parameter changes and bumps `latency_epoch`. Switching the setting
  clears the oversampler filters (a short transient). The dry path is delayed by the same latency,
  so `mix` 0 is the **input delayed by the latency, bit for bit** (the input itself with
  oversampling off). Drive, bias, output and mix are smoothed per batch (20 ms).
- **Meter values** (2): input peak, output peak (linear, last batch). Non-finite input is treated as
  0; the curves are bounded by 1, so the output stays bounded at any drive.

### Oversampler (`atomik_dsp::oversample`)

Mono 1x / 2x / 4x / 8x polyphase halfband oversampler, shared with the planned limiter. Linear-phase FIR
halfband stages (centre tap 0.5, Kaiser-windowed sinc with the coefficients computed in `new` from
IEEE `+ − × ÷ sqrt` only, so they are identical on every platform): stage 1 (base ⇄ 2x) 59 taps,
stage 2 (2x ⇄ 4x) 23 taps padded to 25 so the delay is a whole number of base samples.
Allocation-free after `Oversampler::new(max_block)`. A block goes through one stage at a time, in passes of at
most 64 base-rate samples over a linear history, with the taps as the outer loop; every output gets the additions of
the same products in the same order as a sample-by-sample filter, so the bits do not depend on how the stream is cut
into blocks. Latency (up and down, base samples): 2x **29**,
4x **35**, 8x **37** (a third stage, 4x to 8x, of 15 taps padded to 17: two base samples), 1x 0
(measured as the impulse delay; the response is symmetric). Measured: passband
deviation below 0.0005 dB (2x) and 0.0011 dB up to 0.4 fs; image and alias rejection at least 90 dB
for the 2x chain, **84.7 dB for the 4x chain** and 84 dB for the 8x chain (the transition band is
0.4–0.6 fs).

---

## Guitar Amp: `atomik.guitar-amp` (Effect)

A guitar amplifier with a cabinet, chorus, delay and reverb, and five factory setups. An original
design that follows the general topology of a valve amp (cascaded gain stages, a tone stack between
them, a power stage, a speaker in a box with a microphone), not the circuit or the voicing of a
product. Sources: [crates/devices/src/guitar_amp.rs](../crates/devices/src/guitar_amp.rs), the
setups in [guitar_amp/setups.rs](../crates/devices/src/guitar_amp/setups.rs), the blocks in
[crates/dsp/src/amp](../crates/dsp/src/amp).

```text
in L/R -> mono -> x input -> gate -> tight high-pass, mid boost
  -> [ up 4x -> preamp: stage 1 -> stage 2 -> tone stack -> stage 3 -> fizz low-pass -> power amp -> down ]
  -> cabinet -> chorus -> delay (ping-pong) -> reverb -> x level -> out L/R
```

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out). The amp is mono: it plays the sum of the
two inputs, or the one input that is cabled; the cabinet is mono and the chorus, delay and reverb
make the stereo image (with every effect off the two outputs are the same signal). There are no CV
inputs.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `setup` | 0–4: Clean, Crunch, Industrial Rhythm, 80s Lead, Synthwave (a label, see Setups) | 0 | choice | Linear | yes |
| `input` | −24 to 24 | 0 | dB | Linear | no |
| `gate` | −80 (off) to −20 | −80 | dB | Linear | no |
| `tight` | 20 (open) to 500 | 20 | Hz | Exp | no |
| `boost` | 0 to 18 | 0 | dB | Linear | no |
| `gain` | 0 to 10 | 2.5 | none | Linear | no |
| `bass`, `mid`, `treble` | 0 to 10 | 5, 5.5, 5.5 | none | Linear | no |
| `presence`, `depth` | 0 to 10 | 4, 3 | none | Linear | no |
| `sag` | 0 to 10 | 3 | none | Linear | no |
| `master` | 0 to 10 | 6 | none | Linear | no |
| `level` | −24 to 12 | −1.5 | dB | Linear | no |
| `cab` | 0–3: 1x12 open, 2x12, 4x12 closed, off | 1 | choice | Linear | yes |
| `mic` | 0 (centre of the cone) to 1 (its edge) | 0.35 | percent | Linear | no |
| `chorus.on` | 0 or 1 | 0 | toggle | Linear | yes |
| `chorus.mix`, `chorus.depth` | 0 to 1 | 0.4, 0.4 | percent | Linear | no |
| `chorus.rate` | 0.1 to 6 | 0.8 | Hz | Exp | no |
| `delay.on` | 0 or 1 | 0 | toggle | Linear | yes |
| `delay.time` | 20 to 1000 | 380 | ms | Exp | no |
| `delay.sync` | 0–12: free, 1/32, 1/16T, 1/16, 1/16D, 1/8T, 1/8, 1/8D, 1/4T, 1/4, 1/4D, 1/2, 1/1 | 0 | choice | Linear | yes |
| `delay.feedback` | 0 to 0.9 | 0.3 | percent | Linear | no |
| `delay.tone` | 500 to 12000 | 5000 | Hz | Exp | no |
| `delay.mix` | 0 to 1 | 0.25 | percent | Linear | no |
| `reverb.on` | 0 or 1 | 0 | toggle | Linear | yes |
| `reverb.size` | 0 to 1 | 0.4 | percent | Linear | no |
| `reverb.decay` | 0.3 to 8 (seconds) | 1.2 | none | Exp | no |
| `reverb.mix` | 0 to 1 | 0.2 | percent | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

The defaults are the Clean setup's (a test pins that).

### Behaviour (as built)

- **Gate.** `gate` is the threshold of a noise gate on the input (after `input`): 50 dB deep, 0.5 ms
  attack, 30 ms hold, 80 ms release. At −80 dB (up to −79.9) the gate is off and does not touch the
  signal.
- **Input stage.** `tight` is the corner of a second-order high-pass in front of the gain (the
  tight, percussive low end of a palm-muted chug on a down-tuned guitar); `boost` a peaking boost at
  780 Hz (Q 0.7), like a booster pedal.
- **Preamp.** Three cascaded stages. A stage is `x · gain + bias`, an asymmetric algebraic soft clip
  (the positive half `u/√(1+u²)`, the negative half `u/√(1+(1.35u)²)`, saturating at −0.74 so it
  makes even harmonics), a coupling high-pass (20, 90, 140 Hz) and a second-order low-pass (7.5,
  5.8, 5 kHz). `gain` 0..10 sets the three stage gains together (the first takes the most): 2 + 28k,
  26k and 6 + 14k² dB for `k = gain / 10`, 8 dB at 0 and 76 dB at 10, each gliding over 10 ms. After
  the third stage two low-pass sections at 7.5 kHz take the fizz off.
- **Tone stack.** `bass`, `mid`, `treble` (0..10) are a passive-style stack between the second and
  third stages: a low shelf at 110 Hz, a scoop at 480 Hz and a high shelf at 2.8 kHz, with the
  interaction of a passive network (a high `mid` loads the shelves and fills the scoop, raised
  shelves deepen it, and a loss of 9 dB at the middle position that the next stage makes up). It is
  built from three biquads, not from a circuit solution.
- **Power amp.** `master` (0..10) is the drive into the power stage, −24 to +12 dB, so it sets how
  hard the stage works as well as how loud it is. The stage is a symmetric algebraic soft clip (odd
  harmonics, ceiling 1). `sag` (0..10) lowers the gain by up to `1/(1 + 0.9 env)` and the ceiling by
  `0.2 env`, with `env` a 30 ms attack, 250 ms release envelope of the signal. `presence` (0 to 10
  dB, a high shelf at 3.4 kHz) and `depth` (0 to 9 dB, a low shelf at 95 Hz) follow the clip.
- **Oversampling and aliasing.** Preamp and power amp run at four times the sample rate between the
  halfband stages of `atomik_dsp::oversample::Oversampler`, and every clip is first-order
  antiderivative anti-aliased (`(F(u) − F(u₁)) / (u − u₁)`, `F` the exact antiderivative of the
  curve, in `f64`). A 5.86 kHz sine at gain 10 through the device with the cabinet off has
  everything that is not one of its harmonics below −53 dB of the fundamental; the preamp and power
  amp alone measure −49.7 dB at 4x against −37.4 dB at 1x.
- **Latency.** `latency_frames()` is the oversampler's round trip, 35 samples at every sample rate
  and for every param; the cabinet, the effects and the other filters add none. The engine's PDC
  delays the other paths by it and a bypassed amp delays its dry path by it (the bounce test pins
  both).
- **Cabinet.** `cab` selects a designed filter cascade (no recorded response): 1x12 open (high-pass
  92 Hz, resonance 130 Hz, upper mid 2.8 kHz, low-pass 6.0 and 7.2 kHz, 12 % box reflection), 2x12
  (82 Hz, 115 Hz, 2.5 kHz, 5.6 and 6.7 kHz, 17 %), 4x12 closed (72 Hz, 105 Hz +5 dB, 2.3 kHz, 5.2
  and 6.2 kHz, 22 %) or off (a wire). The box reflection is one echo 0.37 ms later. `mic` moves the
  microphone: a high shelf at 3.2 kHz from +4 dB (centre) to −5 dB (edge), a low shelf at 180 Hz
  from −1 dB to +2 dB and the second low-pass down by up to 30 %. The types have a trim so they are
  about equally loud; switching glides all the coefficients over 15 ms.
- **Effects.** The chorus is a wet blend of `atomik_dsp::Chorus` (10 ms centre, 0.4 to 4 ms of
  sweep, the right side inverted). The delay is a ping-pong of two `DelayLine`s: the mono sum goes
  into the left line, the repeats cross, and a one-pole low-pass at `delay.tone` darkens each trip;
  the time is `delay.time` in ms or a note value of `delay.sync` at the project tempo (the note
  values of the stereo delay), up to 1.5 s, and it glides by at most 0.25 samples per sample so a
  change bends the repeats instead of clicking. The reverb is `atomik_dsp::Room` (large range,
  damping 0.35, seeded by the patch seed) with `reverb.size` and `reverb.decay`. The delay and the
  reverb add to the dry signal. Each section's `on` switch and mix glide over 15 ms; a section whose
  mix has reached zero is not run, so `mix = 0` or `on = 0` leaves the signal bit for bit as it was,
  and a section switched on again starts from an empty line.
- **Level and bounds.** `level` is the last gain; the output is clamped to ±16 as a last bound.
  Non-finite input samples are treated as 0 and every param is clamped, so the output is finite for
  any params (a property test runs random params at 44.1, 48 and 96 kHz). Nothing allocates, locks
  or blocks in `process`, `reset` and `set_param`; the delay lines and the reverb are allocated in
  `prepare`.
- **Meter values** (3): input peak, output peak (linear, last batch) and the gate's reduction in dB.

### Setups

`setup` selects a factory setup. A setup is a value for every param but `setup` and `bypass`
([guitar_amp/setups.rs](../crates/devices/src/guitar_amp/setups.rs), one row per setup). **The
device ignores the param**: the app turns a `SetParam` of `setup` on a guitar amp into one
`Command::Batch` that sets `setup` and every param of the setup (`AppCore::expand_setup`). Choosing
a setup is therefore **one undo step** (one undo brings back every value), it works from the rack
panel, from MIDI and from the MCP tools alike, and a project file only holds plain param values. The
player tweaks freely afterwards and the selector keeps showing the last setup; choosing the same one
again restores its values. A `bypass` is not part of a setup. A patch rendered by `atomik-render`
that sets `setup` alone does not load the setup: write the params.

| Setup | gain | tone (bass, mid, treble) | tight, boost | gate | cab, mic | effects |
|---|---|---|---|---|---|---|
| Clean | 2.5 | 5, 5.5, 5.5 | open, 0 | off | 2x12, 0.35 | none |
| Crunch | 6.5 | 4.5, 6.5, 6 | 80 Hz, 3 dB | off | 2x12, 0.3 | a small room |
| Industrial Rhythm | 9 | 6.5, 3.5, 6.5 (presence 7, depth 6, sag 1.5) | 150 Hz, 9 dB | −52 dB | 4x12 closed, 0.25 | none |
| 80s Lead | 8 | 5.5, 7.5, 6 (sag 6) | 90 Hz, 6 dB | −56 dB | 4x12 closed, 0.35 | 380 ms ping-pong delay (feedback 0.38, tone 4.2 kHz, mix 0.28), plate-like reverb (1.8 s, mix 0.22) |
| Synthwave | 3.5 | 4.5, 5, 7 (presence 6) | 40 Hz, 0 | off | 1x12 open, 0.1 | wide chorus (0.7 Hz, depth 0.7, mix 0.5), dotted-eighth delay at the project tempo (feedback 0.45, tone 6 kHz, mix 0.3), 4.5 s reverb (size 0.8, mix 0.35) |

The levels (`level` −1.5, −8, −10, −4.5 and −2.5 dB) are matched on a played guitar: the bounce test
of the synthesised guitar DI measures the five within half a decibel of each other.

### Tests

`crates/dsp/src/amp` (the blocks: tone interaction, aliasing against 1x, even and odd harmonics,
sag, presence and depth, the cabinets), `crates/devices/src/guitar_amp/tests.rs` (descriptor, setup
table, gain staging, aliasing, gate, cabinet and mic, tone, effects and tempo sync, exact bypass of
a zero mix, mono input, determinism, extreme and non-finite params), the
`qa_guitar_amp_any_params_bounded_at_every_sample_rate` property test,
`crates/app/src/app_core_setups_tests.rs` (a setup is one undo step),
`crates/ui/tests/guitar_amp_panel.rs` with the goldens of `fx_panels.rs`, and in `atomik-render` the
PDC case of `fx_pdc.rs` and `guitar_amp_demo.rs`: a synthesised Karplus-Strong guitar DI bounced
through every setup (bit-identical at every host block, the gate, the delay tail, the width and a
fingerprint golden within 0.5 dB).

## Modulation: `atomik.modulation` (Effect)

Chorus, flanger and phaser with tempo sync. Source:
[crates/devices/src/modulation.rs](../crates/devices/src/modulation.rs).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `mode` | 0–2: chorus, flanger, phaser | 0 | choice | Linear | yes |
| `rate` | 0.02 to 20 (free-running LFO) | 0.5 | Hz | Exp | no |
| `sync` | 0–7: off, 1/16, 1/8, 1/4, 1/2, 1 bar, 2 bars, 4 bars (4/4) | 0 | choice | Linear | yes |
| `depth` | 0 to 1 | 0.5 | percent | Linear | no |
| `feedback` | −0.95 to 0.95 | 0 | none | Linear | no |
| `delay` | 0.1 to 30 (chorus and flanger base delay; unused by the phaser) | 7 | ms | Exp | no |
| `stages` | 2 to 12, even (phaser; odd values round to the next even number) | 4 | none | Linear | yes |
| `spread` | 0 to 180 (right LFO phase offset, degrees) | 90 | none | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 0.5 | percent | Linear | no |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **Chorus.** Three Hermite-interpolated modulated delays per side (`atomik_dsp::ModDelay`), base
  delays `delay × [1.0, 1.27, 0.79]`, LFO phases offset by a third of a cycle, instantaneous delay
  `base × (1 + 0.5 × depth × lfo)`; the voices are averaged and `feedback` feeds the average back.
- **Flanger.** One delay per side, `delay × (1 + 0.9 × depth × lfo)`, positive or negative feedback.
  The line reads before it writes, so the delay is exact (a 2 ms flanger at depth 0 returns an
  impulse at exactly 96 samples at 48 kHz).
- **Phaser.** `stages` first-order allpasses `(a + z⁻¹)/(1 + a z⁻¹)` in `f64`; the corner sweeps
  `1 kHz × 2^(3 × depth × lfo)` (125 Hz to 8 kHz at full depth) with `tan` from a [5/4] Padé
  approximation (error below 1e-5 up to 0.7 rad, so no libm in the per-sample path). Feedback takes
  the last stage's previous output (one sample of delay in the loop). With depth 0 and no feedback
  the magnitude is flat within 0.01 dB at any frequency.
- **LFO.** The parabolic sine-like wave of `atomik_dsp::ParabolicLfo` (`4u(1 − |u|)`), no libm. The
  right channel runs `spread/360` cycles ahead.
- **Tempo sync (documented choice).** With `sync` not off and the transport **playing**, the LFO
  phase is `frac(frame / (beats × sr × 60 / bpm))` computed in `f64` from the absolute frame of each
  sample, so it depends only on the frame index and the tempo, never on the batch layout; the period
  is exact (the phase matches the closed form to 1e-9 for all seven divisions at 44.1, 48 and 96
  kHz, and a device started at a later frame matches one that ran from 0 bit for bit). A tempo
  change moves the phase. With the transport **stopped** the LFO free-runs at the synced rate from
  its last phase (the frame is ignored). With `sync` off it free-runs at `rate`.
- **Safety and latency.** Latency 0. `mix` 0 is the input bit for bit. `mix`, `output`, `depth`,
  `feedback` and the delay time are smoothed per batch (20 ms); a `mode` change clears the lines.
  The feedback signal is clamped to ±8 and state is flushed below 1e-20: at feedback ±0.95, depth 1,
  12 stages and 30 s of full-scale noise the output stays finite and below 25 (all three modes), and
  the feedback tails decay to silence after the input stops. Delay times never leave the allocated
  line (at most 1.9 × `delay` for the flanger, 1.905 × `delay` for the chorus; the line holds 57.2
  ms plus margin).
- **Idle.** Chorus and flanger are at rest once both delay lines hold only zeros (every write of the last ring,
  about 2,760 samples or 43 batches at 48 kHz, was `+0.0`), the phaser once its allpass states and its feedback
  state are exactly zero; the five smoothed controls must sit on their targets, no mix CV may be connected and the
  LFO must not be locked to a playing transport. The device then says it is quiescent and the engine leaves it
  uncalled while its inputs stay silent; it only moves the free-running LFO phase on, with the same additions
  and wraps as a processed batch, so the sweep is where it would have been when sound returns. An LFO synced to a
  playing transport takes its phase from the frame and is always processed; synced to a stopped transport it
  free-runs at the synced rate and rests like an unsynced one. The audio is bit for bit the same either way.

---

## Mod Source: `atomik.mod-source` (Utility)

Two LFOs and an ADSR envelope as control-voltage sources. It makes no sound and has only CV sockets
besides the notes input, so adding it to a rack creates no cables. Source:
[crates/devices/src/mod_source.rs](../crates/devices/src/mod_source.rs), shapes and envelope in
[crates/dsp/src/mod_source.rs](../crates/dsp/src/mod_source.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Key sync of the LFOs and trigger of the envelope |
| `gate_cv_in` | CV | in | Envelope gate: high above 0.5 (exactly 0.5 is low) |
| `lfo1_rate_cv_in`, `lfo2_rate_cv_in` | CV | in | Sanitised (non-finite is 0), clamped to −1..+1, times `lfoN_rate_cv_trim` and 4 octaves. No effect when unconnected. |
| `lfo1_amount_cv_in`, `lfo2_amount_cv_in` | CV | in | Clamped to 0..1 and multiplies the amount. Unconnected means ×1; connected and 0 means silence. |
| `lfo1_cv_out`, `lfo2_cv_out` | CV | out | −1..+1 (0..1 unipolar) |
| `env_cv_out` | CV | out | 0..1 |

The CV convention of the project (`<target>_cv_in` with a bipolar `<target>_cv_trim`, default +1)
applies to the rate CV. Two inputs are documented exceptions with no trim: the amount CV (a
multiplier, clamped to 0..1) and `gate_cv_in` (a gate, high above 0.5).

### Params

Each LFO has ten params with the prefix `lfo1_` or `lfo2_` (LFO 2 defaults to a 0.5 Hz triangle, the table shows LFO 1).

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `lfoN_shape` | 0–6: sine, triangle, saw up, saw down, pulse, sample & hold, smooth random | 0 (LFO 2: 1) | choice | Linear | yes |
| `lfoN_morph` | −1 to 1 (0 is neutral) | 0 | none | Linear | no |
| `lfoN_rate` | 0.01 to 1000 (free rate) | 1 (LFO 2: 0.5) | Hz | Exp | no |
| `lfoN_sync` | 0 (free) or 1 (tempo-synced) | 0 | toggle | Linear | yes |
| `lfoN_div` | 0–29: 1/64 to 8 bars, each as triplet, straight and dotted | 13 (1/4) | choice | Linear | yes |
| `lfoN_phase` | 0 to 1 (cycles) | 0 | none | Linear | no |
| `lfoN_amount` | 0 to 1 | 1 | percent | Linear | no |
| `lfoN_polarity` | 0–1: bipolar, unipolar | 0 | choice | Linear | yes |
| `lfoN_key_sync` | 0 or 1 | 0 | toggle | Linear | yes |
| `lfoN_rate_cv_trim` | −1 to 1 (negative inverts) | 1 | none | Linear | no |
| `env_attack` | 1 to 10000 | 10 | ms | Exp | no |
| `env_decay` | 1 to 10000 | 200 | ms | Exp | no |
| `env_sustain` | 0 to 1 | 0.7 | percent | Linear | no |
| `env_release` | 1 to 10000 | 300 | ms | Exp | no |
| `env_amount` | 0 to 1 | 1 | percent | Linear | no |
| `env_mode` | 0–1: retrigger, legato | 0 | choice | Linear | yes |
| `lfo2_to_lfo1_rate` | −1 to 1 | 0 | none | Linear | no |
| `lfo2_to_lfo1_level` | −1 to 1 | 0 | none | Linear | no |
| `lag` | 0 to 2000 | 0 | ms | Linear | no |
| `key_follow` | 0 to 1 | 0 | percent | Linear | no |

### Behaviour (as built)

- **Shapes and morph.** Sine and triangle start at 0 and rise; saw up runs −1 to +1, saw down +1 to
  −1; pulse starts high. `morph` is 0 at the neutral setting of every shape. Sine and triangle:
  *skew*, the positive half-cycle takes `0.5 + 0.48 × morph` of the cycle. Saws: *curve*,
  `q = p (1−k)/(1−k p)` with `k = 0.95 × morph` (positive is slow-start). Pulse: width
  `0.5 + 0.45 × morph`. Sample & hold: *glide*, the first `max(morph, 0)` of each cycle slides
  linearly from the previous value to the new one. Smooth random: the curve between this cycle's
  value and the next (negative towards linear, positive towards smootherstep).
- **Output.** `shape × amount × amount CV` (unipolar maps the shape to `(v + 1)/2` first), so the
  output never leaves −1..+1 (envelope 0..1).
- **Rate.** Free: `lfoN_rate × 2^(4 × rate CV × lfoN_rate_cv_trim)`, the CV sanitised (non-finite
  is 0) and clamped to ±1 (up to 4 octaves). Synced: one cycle lasts the division (bars follow the
  time signature), bent by the rate CV in the same way.
- **Sync.** While the transport plays, a synced LFO's phase is `tick / ticks_per_cycle`: it follows
  locates, loops (also a wrap inside a batch) and tempo changes. With a rate CV connected (and a
  non-zero `lfoN_rate_cv_trim`) the phase is integrated at the bent rate and re-aligned to the song
  at every jump. While the transport is stopped a synced LFO free-runs at the synced rate from its
  last phase. A free LFO ignores the transport.
- **Cross-modulation.** LFO 2 is computed first and can move LFO 1: `lfo2_to_lfo1_rate` bends the
  rate of LFO 1 by LFO 2's output times that amount times 4 octaves (like a rate CV), and
  `lfo2_to_lfo1_level` dips LFO 1's level by up to the amount's size: the sign picks the side of
  LFO 2 at which LFO 1 stays at full level (positive: the top). Both at 0 change nothing.
- **Lag.** `lag` smooths all three outputs with a one-pole of that time constant (0 is off and
  leaves the signal untouched); a smoothed output never leaves its range.
- **Key follow.** `key_follow` moves the rate of a free-running LFO by that many octaves per octave
  from the latest note-on (key 60 is neutral), at the rate of a batch. A tempo-locked LFO ignores
  it.
- **Key sync.** Each note-on restarts the LFO at phase 0 (plus `lfoN_phase`) at its sample offset;
  random shapes draw new values after each restart.
- **Random.** Sample & hold and smooth random values are `hash64(seed, lfo, cycle)`: reproducible
  for a seed, across locates and bounces.
- **Envelope.** Curves of the poly synth's ADSR, computed without libm. The gate is high while a
  note is held or `gate_cv_in` is above 0.5. **Retrigger** (default): every note-on and every rising
  gate edge restarts the attack from the current level (no click). **Legato**: a trigger while the
  gate is already high does nothing. The release starts when the last note is off and the gate CV is
  low. Notes and gate edges act at their sample.
- **Meter values (32 floats, for the front panel scope).** `0..3` latest lfo1, lfo2, env; `3..5` LFO
  phases (0..1); `5` envelope stage (0 idle, 1 attack, 2 decay, 3 sustain, 4 release); `6` push
  counter modulo 4096; `7..15`, `15..23`, `23..31` the last 8 history points of lfo1, lfo2, env,
  oldest first, one point every 2.5 ms; `31` the spacing in ms.
- **Determinism.** No libm call in the output path (deterministic sine, `exp2`, integer hashes):
  bit-identical on every platform. The example
  [mod-source-demo.json](../examples/patches/mod-source-demo.json) drives the poly synth's cutoff
  from a tempo-synced saw.

---

## Macro Bank: `atomik.macro-bank` (Utility)

Eight macro knobs that drive params of other devices. It makes no sound and the engine does nothing
with its params: the model turns each assignment into a plain value of the target before the engine
sees the project (see "Macro banks" in [ARCHITECTURE.md](ARCHITECTURE.md)). It is in the device
browser with the utilities, or comes into being when a param is assigned to a macro with no bank to
take it. Source: [crates/devices/src/macro_bank.rs](../crates/devices/src/macro_bank.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Ignored. It exists so that the song can give the bank a track and the track automation lanes. |

### Params

| Key | Name | Range | Default | Notes |
|---|---|---|---|---|
| `macro1` ... `macro8` | Macro 1 ... Macro 8 | 0..1 | 0 | The value of the macro. What it drives is the project's list of assignments, not a param of the device. |

### Behaviour (as built)

- **No processing.** `process`, `reset` and `set_param` do nothing; there is no latency and no
  output. A project with a bank that drives nothing renders bit for bit like the project without it.
- **Names and assignments** are project data (`"macros"`), not params: a macro has an optional name
  of up to 24 characters, and each assignment carries a range in plain values of its target and an
  invert flag.

## MIDI Out: `atomik.midi-out` (Utility)

Sends notes and controllers to a MIDI output port, so a hardware synth (or any program listening on
a virtual port) plays what a track holds. It makes no sound and has no audio sockets. A track can
play it like an instrument (Create Effect lists it with the utilities), and a note player can feed
it. Source: [crates/devices/src/midi_out.rs](../crates/devices/src/midi_out.rs).

The destination port is not a param: it is a name, kept on the device in the project (format 37,
`"midi_out": { "port": "..." }`, written only once a port is chosen). Right-click the device and
choose Choose MIDI Out Port to pick one of the ports the system lists, or leave it on the default,
which is the MIDI Out device port of the Settings (Surfaces tab). A device with neither sends
nothing. A project that names a port that is not plugged in keeps the name and sends nothing until
the port is back (the app tries again once a second).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Notes, controllers, bend and pressure to send. |
| `cv1` ... `cv8` | CV | in | Each drives one controller (see the CC params); an unconnected input sends nothing. |

### Params

| Key | Name | Range | Default | Notes |
|---|---|---|---|---|
| `channel` | Channel | 1..16 | 1 | The MIDI channel of every message. |
| `program` | Program | -1..127 | -1 | The program change to send; -1 sends none. |
| `bank` | Bank | -1..16383 | -1 | The bank (14 bits: CC 0 holds the upper seven, CC 32 the lower seven) sent before the program; -1 sends none. |
| `transpose` | Transpose | -48..48 | 0 | Semitones added to the keys of notes and key pressure. |
| `latency_ms` | Latency | -200..200 ms | 0 | Moves every message in time: positive sends later, negative earlier. |
| `cc1.number` ... `cc8.number` | CC 1 number ... | 0..127 | 1, 7, 10, 11, 71, 74, 91, 93 | The controller a CV input drives. |
| `cc1.scale` ... `cc8.scale` | CC 1 scale ... | -4..4 | 1 | The value sent is `127 * (cv * scale + offset)`, rounded and clamped to 0..127. |
| `cc1.offset` ... `cc8.offset` | CC 1 offset ... | -1..1 | 0 | See `scale`. |
| `mpe.zone` | MPE | Off, Lower zone, Upper zone | Off | Speak MPE: notes go out on member channels with their expression (see below). |
| `mpe.members` | MPE members | 1..15 | 15 | The number of member channels of the zone. |

### Behaviour (as built)

- **Time.** The device stamps every message with the engine frame it belongs to (the batch frame
  plus the offset of the event, plus the latency). The app's MIDI output thread (`atomik-midi-out`)
  turns frames into wall-clock times with the audio callback's published clock and the output
  latency, so a message leaves when its frame is heard, then sends it to the port. midir has no
  timestamps: the thread polls the queue every millisecond, sleeps until a message is nearly due
  and spins for the last 0.3 ms. A message leaves within about a millisecond of its time when it
  was produced less than a millisecond ahead, and within tens of microseconds otherwise; the
  driver of the port adds its own latency (1 to 3 ms for a USB class-compliant device, more for a
  5-pin DIN interface at 31250 baud, where a chord is a few milliseconds long on the wire). Use
  `latency_ms` to line a synth's audio up with the rest.
- **Notes.** The device remembers the key and channel every sounding note went out on, so changing
  `transpose` or `channel` while a key is held still releases the note that was started, and a
  note on for a key that is still down releases it first. A key that transposes out of 0..127 is
  dropped, with its note off.
- **MPE.** With `mpe.zone` on a lower or an upper zone the device speaks MPE, see
  [Per-note expression](#per-note-expression-mpe): every note goes out on a member channel of its own, the curves
  of a note become that channel's pitch bend, pressure and CC 74, the controllers, pitch bend, channel pressure and
  program change that mean the whole device go to the zone's master channel, and `channel` is not used. The
  MPE Configuration Message goes out when the zone is set, when the device starts and each time playback starts.
  Switching the zone off releases the member notes and switches the zone off at the receiver.
- **Controllers from CV.** The value at the end of each batch is sent when its 7-bit value changes,
  at most 100 times a second per input; the newest value is never held back longer than that.
- **Program and bank** go out when the device starts and whenever either param changes.
- **Never a stuck note.** The `AllOff` the engine sends on stop, on a locate and at a loop wrap
  releases every note the device started (one note off each) and sends All Notes Off on the
  channels it used. When the device is deleted, its port changes or the session ends, the output
  thread releases what it sent itself. The queue between the device and the thread holds 4 096
  messages and keeps its last 256 slots for messages that release a note; if one is lost anyway,
  the thread silences the port.
- **Bounces.** A bounce never sends MIDI: nothing reads the queue offline (a device told it runs
  offline, `RunMode::Offline`, also stops queueing), and the device has no audio output, so a
  project with and without it renders the same bits (`crates/render/tests/midi_out_bounce.rs`). The
  device is live only.
- **No latency.** It has no audio path and reports no processing latency to the rest of the rack.

## Mastering: `atomik.mastering` (Effect)

Multiband compressor, stereo width, true-peak limiter and a BS.1770 loudness meter in one device.
Source: [crates/devices/src/mastering.rs](../crates/devices/src/mastering.rs), with
`mastering/limiter.rs` and `mastering/loudness.rs`.

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out), `gr_cv_out` (CV out: `1 − g`, `g` the
limiter gain times the smallest band compression gain).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `input` | −24 to 24 | 0 | dB | Linear | no |
| `multiband.on` | 0 or 1 (0 bypasses crossovers and band compressors) | 1 | toggle | Linear | yes |
| `xover.low` | 40 to 2000 | 200 | Hz | Exp | no |
| `xover.high` | 500 to 12000 (effective value `max(xover.high, 1.25 × xover.low)`) | 3000 | Hz | Exp | no |
| `band1.threshold`, `band2.threshold`, `band3.threshold` | −60 to 0 | −18 | dB | Linear | no |
| `bandN.ratio` | 1 to 20 | 2 | none | Exp | no |
| `bandN.attack` | 0.5 to 200 | 30 / 15 / 5 (low / mid / high) | ms | Exp | no |
| `bandN.release` | 10 to 2000 | 300 / 200 / 100 | ms | Exp | no |
| `bandN.gain` | −12 to 12 (static band gain, after the compressor) | 0 | dB | Linear | no |
| `bandN.on` | 0 or 1 (0 bypasses the compression of the band; its gain still applies) | 1 | toggle | Linear | yes |
| `width` | 0 to 2 (0 to 200 %) | 1 | percent | Linear | no |
| `mono_below` | 0 (off) to 500: high-pass on the side signal | 0 | Hz | Linear | no |
| `ceiling` | −12 to 0 (true-peak ceiling of the limiter) | −1 | dB (dBTP) | Linear | no |
| `release` | 10 to 2000 (limiter) | 150 | ms | Exp | no |
| `output` | −24 to 12 (after the limiter) | 0 | dB | Linear | no |
| `meter.reset` | momentary toggle: a rising edge clears the loudness and true-peak meters | 0 | toggle | Linear | yes |
| `softclip` | 0 (off) to 1: soft clip before the limiter, ceiling `2^(1 - 2 amount)` (1 to 0.5) | 0 | percent | Linear | no |
| `lookahead` | 0–2: 0.5 ms, 1.5 ms, 4 ms | 1 (1.5 ms) | choice | Linear | yes |
| `width.split` | 0 or 1: split-band width (replaces `width`) | 0 | toggle | Linear | yes |
| `width.freq` | 40 to 2000 (split frequency, LR4) | 250 | Hz | Exp | no |
| `width.lo`, `width.hi` | 0 to 2 (width of the side below and above the split) | 1 | percent | Linear | no |
| `width.solo` | 0–2: off, low, high (hear one band while the split is on) | 0 | choice | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

The param ids run in this order (`input` 0 … `meter.reset` 27); the band params are grouped per band
(threshold, ratio, attack, release, gain, on).

### Behaviour (as built)

- **Chain.** input gain → multiband → width → limiter → output gain; the loudness and true-peak
  meter read the output; the optional soft clip sits between the width and the limiter.
- **Soft clip.** `softclip` above 0 runs `x / √(1 + (x/c)²)` on each channel before the limiter,
  `c = 2^(1 − 2 amount)` (the knee ceiling, 1 down to 0.5): unity gain for small signals, peaks
  rounded towards `c`. It uses first-order antiderivative anti-aliasing (half a sample of delay,
  not reported); at 0 the stage is skipped and the output is unchanged bit for bit.
- **Look-ahead.** `lookahead` picks one of three limiters built in `prepare` (0.5, 1.5 or 4 ms),
  so the latency is `17 + round(look-ahead × sample rate)` samples (41, 89 or 209 at 48 kHz) and
  changing the choice moves the reported latency (and the delay-compensation epoch). The ceiling
  guarantee holds at every look-ahead; a switch starts the new limiter from rest (a short
  transient). A longer look-ahead gives a gentler gain ramp.
- **Split-band width.** With `width.split` on, the mid and the side are each split at `width.freq`
  by a Linkwitz-Riley 4th-order pair; the side's low and high bands are scaled by `width.lo` and
  `width.hi` (the plain `width` is not used) and `mono_below` still applies to the side first.
  With both widths at 100 % the bands recombine to a flat magnitude. `width.solo` keeps only the
  low or the high band of mid and side, to hear what each does.
- **Crossovers.** Two Linkwitz-Riley 4th-order crossovers (two cascaded Butterworth 2nd-order
  sections per branch). The low crossover splits the input into `L1`/`H1`, the high crossover splits
  `H1` into mid and high, and `L1` is passed through the high crossover's own low-pass plus
  high-pass (an allpass), so the bands sum to `AP_high(AP_low(x))`: **flat magnitude** (the measured
  deviation of the sum, ratio 1, over 16 frequencies from 30 Hz to 17 kHz and four crossover
  settings, including a swapped high < low setting, is below 1e-6 dB) with the **phase of two
  cascaded LR4 allpasses** (an impulse is smeared). The low crossover has priority: the effective
  high frequency is `max(xover.high, 1.25 × xover.low)`, capped at 0.45 sr. Crossover changes are
  not smoothed (the biquad state is continuous, but a sweep during playback can click).
- **Band compressors.** Per band the peak `max(|L|, |R|)` of the band signal (stereo-linked) drives
  the gain computer `atomik_dsp::static_gain_reduction_knee_db` (6 dB soft knee) and the same
  ballistics as `atomik.compressor` (release with peak hold, then attack; one-pole time constants of
  the GR in dB; the formulas are repeated in the device, the compressor itself is unchanged).
  `bandN.gain` is smoothed per batch.
- **Width.** `m = (l + r)/2`, `s = (l − r)/2 × width`, `l = m + s`, `r = m − s`. Width 0 gives
  bit-identical channels; **width 100 % with `mono_below` off skips the matrix, so the signal is
  bit-exact** (with the multiband off, the whole device is then a bit-exact delay as long as the
  limiter does not act). `mono_below` above 0 puts an LR4 high-pass (−6 dB at the corner, −24 dB one
  octave below, −48 dB two octaves below) on the side signal only: mono content is untouched, side
  content below the frequency disappears.
- **Limiter.** 4x oversampled true-peak detection per channel (`atomik_dsp::oversample` halfband
  stages, up path only, plus a parabolic refinement of local maxima capped at +10 %), channels
  linked. Required gain `min(1, ceiling / peak)`; a sliding minimum over `LA + 2` samples (`LA` =
  1.5 ms) averaged over `LA` samples gives a linear attack ramp that reaches the required gain when
  the peak leaves the delay line; the release is an exponential with the `release` time constant
  (`env ≤ g`, so the guarantee holds), instant when the required gain falls. The output is finally
  clamped to ±ceiling (a last resort that only acts if the detector missed a peak). At rest the gain
  is exactly 1 and the audio is untouched. `output` is applied **after** the limiter, so the final
  ceiling is `ceiling + output`; keep it at 0 dB to guarantee the ceiling.
- **Loudness meter** (BS.1770-4 / EBU R128): K-weighting (high-shelf pre-filter and RLB high-pass)
  with coefficients computed for the actual sample rate (at 48 kHz they equal the published values
  to 1e-9); 100 ms sub-blocks; **momentary** = last 400 ms, **short-term** = last 3 s, both updated
  every 100 ms and starting from a zero-filled window; **integrated** with the −70 LUFS absolute
  gate and the −10 LU relative gate over 400 ms blocks at 75 % overlap. Gating storage is a fixed
  **histogram of 801 bins of 0.1 LU (−70 to +10 LUFS, the last bin catches louder blocks)** holding
  per bin a block count (`u64`) and the exact sum of mean squares (`f64`), so any programme length
  runs without allocation; the relative-gate membership is quantised to half a bin (0.05 LU), which
  moves a result on programme material by well under 0.01 LU. Silence and "no data" read −120.
  **True peak** is the 4x oversampled maximum (unrefined, as in BS.1770 Annex 2) of the output, held
  until reset. **`meter.reset`** (a rising edge from 0 to 1) clears the integrated loudness, both
  windows and the true-peak maximum, and `reset()` does too; the transport does not. Note that the
  output still carries the last `latency` samples of the audio from before the reset.
- **Observed flag.** The loudness and the true-peak maximum are for the panel alone: the sound never reads
  them. The device carries an observed flag (on a tap that is never written; it is not a parameter, so it is
  not saved, automated or undone) that the windowed app clears while no panel of the device is on screen
  (folded, scrolled out, in a closed container, or its window minimized). Cleared, the loudness meter and the
  two true-peak passes are skipped and the four values read -120, the state right after a reset. Set again,
  they measure from that moment: the momentary and short-term windows fill again, and the integrated loudness
  and the true-peak maximum cover the time since the panel came back, not the time it was hidden, so the
  panel shows what it shows after a reset until the windows have filled. The limiter, its detector, the band
  compressors and the four gain-reduction values never depend on the flag. The default is observed: an
  offline render, a bounce, the headless readings and the tests never clear it and read exactly what they
  read before.
- **Latency** (set in `prepare`, moved by `lookahead`; shown for the default 1.5 ms):
  `17 + round(1.5 ms × sr)` samples = **89 at 48 kHz, 83 at 44.1 kHz, 161 at 96 kHz**: 17 is the
  group delay of the oversampler's up path (a
  sample `n` lands in detector group `n + 17`), the rest is the lookahead; the audio never passes
  through the oversampler. The tests measure the impulse delay (multiband off).
- **Meter values** (8):
  `[momentary LUFS, short-term LUFS, integrated LUFS, true peak dBTP, GR band 1, GR band 2, GR band 3 (dB, largest in the batch), limiter GR (dB)]`.
- **Measured** (48 kHz unless stated; all in `crates/devices/src/mastering/tests.rs`):
  - Integrated loudness of stereo 1 kHz sines: −23 dBFS reads −22.993 LUFS, −33 dBFS −32.993, −20
    dBFS −19.993 (a stereo sine reads its peak level in LUFS: both channels at −20 dBFS give −20
    LUFS, not −23); 44.1 kHz −22.991, 96 kHz −23.011. One channel only, 997 Hz at 0 dBFS: −3.010
    LUFS (−3.01 expected). EBU Tech 3341 cases 1 and 2 (stereo −23 and −33 LUFS, 20 s), case 3 (10 s
    at −36, 60 s at −23, 10 s at −36: −23.014) and case 4 (the same with 10 s of −72 LUFS at both
    ends: −23.014) are synthesised with a 1 kHz sine.
  - Gating: 20 s of tone followed by 20 s of silence reads −23.026 against −22.993 for the tone
    alone (difference 0.033 LU, the transition blocks); alternating 5 s tone / 10 s silence reads
    0.19 LU lower (every edge adds three partly filled blocks, which the standard keeps).
  - Momentary/short-term on a 1 s burst at −23 dBFS: window half full (0.2 s in) −26 ± 0.4, full
    −23.0 ± 0.1, back to −120 0.4 s (momentary) and 3 s (short-term) after the end; a long tone
    reads −26 at 1.5 s and −23 at 3.1 s in the short-term window.
  - True peak meter on the fs/4, 45° sine with a −6 dBFS sample peak: −2.91 dBTP (−3.01 expected, error 0.10 dB).
  - Limiter (ceiling −1 dBTP unless stated), true peak measured on the output with an independent
    16x windowed-sinc reference (steady state, the first 3000 samples and the last 64 excluded; the
    device's own BS.1770 meter, which includes the onset, agrees to 0.01 dB): the fs/4, 45° sine
    pushed +3 dBTP reads −1.003 / −3.004 / −6.003 dBTP for ceilings −1 / −3 / −6; 997 Hz −1.000;
    11.5 kHz −1.003; 19 kHz −1.004; band-limited (0.35 fs) noise at 0 dBFS and +12 dB gain −0.996
    and −0.989 (the largest overshoot, **+0.011 dB**), and through the whole default chain with
    width 150 % −0.991. **Limitation:** white noise has energy between 0.4 and 0.5 fs, which the 4x
    halfband stage attenuates, so the 16x reference of full-band white noise overshoots the ceiling
    by **0.90 to 1.03 dB** (the 4x BS.1770 reading stays at −0.976 / −0.980 dBTP, within 0.03 dB of
    the ceiling); programme material with little above 18 kHz is unaffected.
  - Sustained tones: with ceiling −1 and +6 dB over, the residual after removing the fitted tone is
    −52.7 dB at 100 Hz (the gain follows the peaks; 150 ms release) and −146.6 dB at 1 kHz and 5
    kHz. Release: the gain reaches 63.2 % of its way back after 101.3 ms for a 100 ms setting.
  - Band compressors: a 100 Hz tone only reduces band 1, 6 kHz only band 3; a −10 dBFS 1 kHz tone
    with threshold −30 dB and ratio 4 gets 15 ± 0.3 dB GR in band 2.

---

## Spectrum: `atomik.spectrum` (Effect)

A spectrum analyser that passes the audio through untouched. Source:
[crates/devices/src/spectrum.rs](../crates/devices/src/spectrum.rs); the analysis is
[crates/dsp/src/spectrum.rs](../crates/dsp/src/spectrum.rs), run by the app on the UI side
([crates/app/src/app_core_analysers.rs](../crates/app/src/app_core_analysers.rs)). It appears in the
device browser with the effects.

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out). An unconnected input reads silence.

### Params

Apart from `stats.reset` and `clip_level` (below), all of them are display settings: the device stores
them (they are saved with the project and can be automated or preset like any param) and the UI reads them
from the document; none of them reaches the audio, and neither do those two.

The same spectrum and phase meter are also available as **meter panels** without a device: Show
Spectrum and Show Phase Meter in the right-click menu of a console strip (a channel, a bus, the master)
and of a plugin device open a floating panel of the same drawing, larger. The strip's output after its
fader (a plugin device: its output after the bypass) is tapped only while a panel is open. The chip
beside the size arrows (and under the readouts of the phase panel) switches between POST, the default, and
PRE, the signal before the fader (a plugin device: what goes into the plugin). The point belongs to the
strip's tap, so a strip is PRE while any of its panels asks for it; the audio thread reads the live flag
once per block and the point flag only while the tap is live. A strip has a 32 768 frame ring, enough for
windows up to 16384 points. The sizes 32768 and 65536 ask the tap for a second ring of 131 072 frames
(1 MiB): the interface allocates it when a panel picks such a size, once per strip and engine, and
stores it in a `OnceLock` that the audio thread reads without a lock or an allocation, so only a strip
that someone looks at with a large window pays the megabyte. Until the large ring has filled, the window
holds the frames it has. The spectrum panel has a REF list that draws a second curve over the trace:
another strip, or the reference track (its long-term average spectrum, moved by the matched gain and the
trim). The panels are not saved.

**Second curve in the device.** The spectrum device has the same REF button in the top right corner of its
plot, with the name of the chosen source beside it, and the same list: Off, every console strip, and the
reference track when the song has one. The curve is a line in the warning colour over the trace (not over
the spectrogram, which has no level axis for it). The choice is kept with the device in the project, as
the optional root field `spectrum_curves` of format 45 (ignorable: an older reader plays the project as
before), one undo step per choice; a strip that is deleted clears it. The strip is read through its own
tap at the device's `size`, so a size above 16384 asks that tap for its large ring too. It is a display
setting: the audio of the device is untouched and a bounce is the same to the bit.

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `size` | 0 to 6: 1024, 2048, 4096, 8192, 16384, 32768, 65536 points | 2 (4096) | choice | Linear | yes |
| `window` | 0 to 1: Hann, B-Harris (Blackman-Harris) | 0 | choice | Linear | yes |
| `channel` | 0 to 6: Left, Right, Mid, Side, Sum, L + R, M + S (the last two overlay two traces) | 4 (Sum) | choice | Linear | yes |
| `mode` | 0 to 2: Fine (log-frequency trace), 1/3 oct (31 bands), Spectrogram | 0 | choice | Linear | yes |
| `averaging` | 0 to 2000 | 150 | ms | Linear | no |
| `hold` | 0 to 5000 (0 = no peak hold) | 1000 | ms | Linear | no |
| `decay` | 1 to 60 (how fast a released peak falls) | 15 | dB per second | Linear | no |
| `range` | 30 to 120 (dB shown below 0 dB) | 90 | dB | Linear | no |
| `tilt` | 0 to 2: 0 dB, 3 dB, 4.5 dB per octave about 1 kHz | 0 | choice | Linear | yes |
| `smoothing` | 0 to 3: Off, 1/12, 1/6, 1/3 octave (the fine trace averaged across bins) | 0 | choice | Linear | yes |
| `weighting` | 0 to 1: Flat, K-weighted | 0 | choice | Linear | yes |
| `reference` | 0 to 2: Off, Stored, Stored with its level matched to the signal | 0 | choice | Linear | yes |
| `reference.capture` | momentary toggle: a rising edge stores the bands on screen as the reference curve | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |
| `stats.reset` | momentary toggle (id 14): a rising edge clears the peaks and the clip count | 0 | toggle | Linear | yes |
| `clip_level` | -12 to 0 (id 15): a sample at or over this level counts as a clip | 0 | dB | Linear | no |

Params added later were put before `bypass`, which moved from id 9 to id 13; the two last ones come after
it (ids 14 and 15), and the choices added to `channel` come at its end, so no stored value changes
meaning. A project stores params by key, so older projects load as they were, with the new ones at their
defaults (no overlay, a clip level of 0 dBFS).

### Behaviour (as built)

- **Audio path.** Each batch the device copies `in_l`/`in_r` to `out_l`/`out_r` **bit for bit**
  (non-finite samples included), with **no latency**, and pushes the same 64 frames into its
  `ScopeTap` (`atomik_device_sdk::ScopeTap`): a lock-free ring of the last 131 072 stereo frames made
  of `AtomicU32`s (1 MiB: an analysis of 65536 points needs a ring twice its size), 128 relaxed
  stores and one release store per batch. It never allocates (the ring
  is made when the device is built), locks or computes a transform, and nothing in the output
  depends on a param, so a bounce with the device is bit-identical to a bounce without it. See
  [ARCHITECTURE.md](ARCHITECTURE.md#6k-analysers-the-scope-tap-spectrum-and-phase-meter).
- **Analysis (UI side).** Every UI frame the app reads the newest `size` frames from the tap and
  `atomik_dsp::spectrum` does the rest: a Hann or Blackman-Harris window, an FFT with the in-house
  radix-2 transform (deterministic twiddles), the power of `channel` (left, right, mid `(L+R)/2`,
  side `(L-R)/2`, or the mean of the two power spectra), a one-pole average of the bin power with
  the `averaging` time constant measured in frames of audio (not frames of the display), and the
  trace: 240 columns evenly spaced in log frequency from 20 Hz to 20 kHz (a column narrower than a
  bin interpolates in dB between bins, one wider shows its loudest bin), or the 31 one-third-octave
  bands 20 Hz to 20 kHz (exact centres `1 kHz * 10^((n - 30) / 10)`; each band is the bin power
  inside its edges, a straddling bin in proportion, divided by the window's noise bandwidth). Peaks
  keep each column's highest value for `hold` and then fall `decay` dB per second; `tilt` adds
  `tilt * log2(f / 1 kHz)` dB to the display.
- **Larger transform and smoothing.** `size` goes up to 65536 points (0.73 Hz per bin at 48 kHz; 16384
  points are 2.9 Hz). The FFT runs in the UI on the newest frames of the tap, never on the audio
  thread, so the size costs the audio nothing; the one thing it costs is the larger ring above, which
  the spectrum device has from the start and a strip tap gets on request. A large size reads a bass tone
  to a fraction of a bin, moves slowly (65536 frames are 1.4 s) and shows ragged noise. `smoothing`
  averages the power of the bins over a twelfth, a sixth or a third of an octave around each bin before the
  fine trace is drawn (a window that grows with the frequency, so the bass keeps its detail and the
  treble is smooth); the bands and the loudest-bin readout are never smoothed.
- **K-weighting.** `weighting` K multiplies every bin by the response of the BS.1770-4
  K-weighting (about -20 dB at 20 Hz, +4 dB above 4 kHz; the filter is the loudness meters' own,
  `atomik_dsp::k_weighting`), so the display shows what the loudness meter hears. It applies to the
  trace, the bands, the peaks and the readout.
- **Spectrogram.** With `mode` 2 the plot shows the fine trace as a scrolling image: frequency
  across on the same log axis, time downwards with the newest row on top, one row for every 75 ms
  of audio and 80 rows (6 seconds), brighter for louder, over the dB `range`. It scrolls with the
  audio, not with the display, so a paused engine stops it. The image is 120 columns by 80 rows of
  8-bit levels (`atomik_dsp::spectrogram`) and is drawn as runs of equal colour.
  A panel that is not on screen (folded, scrolled out of the rack, in a closed container, or in a window
  that is minimized) is not analysed, so the image has no rows for that time and carries on when the
  panel is shown again.
- **Reference curve.** A rising edge of `reference.capture` stores the 31 one-third-octave band
  levels on screen (with the weighting in force, without the tilt) as the reference curve. It is
  kept in `spectrum-reference.json` beside the library file, not in the project, so every spectrum
  device of every project can compare against it; a damaged file is ignored until the next
  capture and a file from a newer version is never overwritten. `reference` Stored draws it as an
  orange line through the band centres over the trace or the bands (with the current tilt), and
  Stored, level matched shifts it so that its mean equals the mean of the bands now, to compare
  shapes rather than levels. Capturing silence stores nothing and says so in the status line. The
  curve is not drawn on the spectrogram. Comparing against a second device is not built.
- **Presets.** The display settings are params like any other, so the patch strip of the device
  saves them as a user patch and applies it to another spectrum (and a reset puts them back).
- **Calibration.** 0 dB is a full-scale sine; a sine on a bin reads its own level, a sine between
  bins reads up to 1.4 dB (Hann) or 0.8 dB (Blackman-Harris) low (scalloping), white noise reads 3
  dB above its RMS (the sine convention). The loudest-bin readout (`PEAK 1.00 kHz  -20.1 dB`) is the
  maximum bin from 20 Hz to 20 kHz refined by a parabola through its neighbours in dB, so a tone is
  found within a small fraction of a bin. The lowest bands at 1024 points are narrower than a bin:
  they read the power density times their width, which under-reads a pure tone; use 4096 or 8192 for
  the bass.
- **Bypass.** The `bypass` wrapper keeps the device's audio path (the dry path is the same signal).
  The panel shows `BYPASSED` and the app stops updating it, so it keeps the last picture.
- **Overlaid channels.** `channel` L + R draws the left and the right spectrum together, M + S the
  mid and the side: two traces over the same axes in two colours of the theme (blue for the first,
  green for the second) with a small legend (`L` `R` or `M` `S`) under the loudest-bin readout. The
  app runs the analysis twice (the second one for the right or the side channel) with the same size,
  window, averaging, smoothing, weighting and tilt. In the 1/3 oct mode each band has two thin bars,
  the first on its left half and the second on its right half. The spectrogram has room for one image
  and shows the sum of the two channels. The held peaks, the loudest-bin readout and the reference
  curve belong to the first trace. The audio is untouched either way.
- **Measurements, exact.** The device sees every sample, so what has to be exact is measured on the
  audio side, not read back from the tap, and published as meter values: the stereo correlation (the
  `atomik_dsp::stereo_meter` of the phase meter) averaged over about 300 ms and over 3 s; the sample
  peak and the true peak of each channel since the reset in dBFS (the true peak is 4x oversampled, the
  detector of the limiter and the phase meter, `atomik_devices::mastering::loudness::PeakDetector`,
  BS.1770-4 Annex 2 style, no refinement); and the number of clipped samples since the reset, a sample
  counting when its magnitude reaches `clip_level` (0 dBFS: a magnitude of 1.0 or more), both channels
  together, saturating at 2^24 so that it stays exact as an `f32`. A non-finite sample counts as
  silence in all of them (it still passes through). Everything since the reset is cleared by the device
  being prepared and by a rising edge of `stats.reset`, not by a transport reset, so the peaks of a
  whole mix survive a stop and a restart. The headroom is 0 dBFS minus the largest of the four peaks,
  worked out by the UI. Nothing here changes the output: a bounce with the device is still the same to
  the bit.
- **The strip under the plot.** Under the axis labels the panel has a strip: the correlation as a
  centre bar (green from 0 to +1, amber from 0 to -0.5, red below) with its number and the 3 s value
  as a tick on the bar and `3s +0.95` beside it; then PEAK (left and right), TRUE (the larger true
  peak), HEADROOM (`--` before any signal; red at 0 dB or under) and CLIP, a lamp that lights from the
  first clipped sample, with the count. A click anywhere on the strip is the RESET: it sends the
  device a pulse of `stats.reset` through the engine (a momentary param, like the gain
  tool's RESET: nothing is stored and there is no undo step). The RESET also works from the
  `stats.reset` switch in the PEAKS section. With the engine stopped the pulse waits for the next
  block, so the readout clears when playback starts.
- **Meter values** ([`METER_COUNT`](../crates/devices/src/spectrum.rs) = 9): 0 and 1 the peak of the last
  16 batches (about 21 ms) of `in_l` and `in_r`, linear (the two bars next to the plot); 2 the
  correlation over about 300 ms; 3 the correlation over about 3 s (-1 to +1, 0 for silence or one
  silent side); 4 and 5 the sample peak since the reset, left and right, dBFS; 6 and 7 the true peak
  since the reset, left and right, dBFS (-120 for none); 8 the clipped samples. The MCP
  `session_meters` tool reports them by name (`correlation`, `correlation_long`, `sample_peak_l_db`,
  `sample_peak_r_db`, `true_peak_l_db`, `true_peak_r_db`, `headroom_db`, `clips`).
- **Panel height.** The strip and the PEAKS section make the panel taller than before.

---

## Tonal Balance: `atomik.tonal-balance` (Effect)

A tonal balance meter that passes the audio through untouched. Put it on the master bus: it compares the
spectral balance of the mix with a target and shows, for four regions, whether each is too loud or too
quiet. Source: [crates/devices/src/tonal_balance.rs](../crates/devices/src/tonal_balance.rs); the maths is
[crates/dsp/src/tonal.rs](../crates/dsp/src/tonal.rs), run by the app on the UI side
([crates/app/src/app_core_tonal.rs](../crates/app/src/app_core_tonal.rs)); the saved targets are
[crates/app/src/tonal_targets.rs](../crates/app/src/tonal_targets.rs). It appears in the device browser with
the effects.

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out). An unconnected input reads silence.

### Params

All of them are display settings: the device stores them (they are saved with the project and can be
automated or preset like any param) and the UI reads them from the document; none of them reaches the audio.

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `response` | 0 to 2: Fast (1.5 s), Medium (4 s), Slow (10 s) averaging | 1 | choice | Linear | yes |
| `view` | 0 to 2: Bands (the four meters), Curve (the detailed curve), Both | 2 | choice | Linear | yes |
| `channel` | 0 to 2: Sum (mean of the left and right power), Mid, Side | 0 | choice | Linear | yes |
| `learn` | toggle: on while the live signal is learned | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |
| `hidden.target` | 0 to 1000: 0 to 3 a built-in target, 4 the learned one not saved yet, 10 + n a saved target | 0 | none | Linear | yes |

### Behaviour (as built)

- **Audio path.** As the spectrum analyser's: each batch the device copies `in_l`/`in_r` to `out_l`/`out_r`
  **bit for bit** with **no latency** and pushes the same 64 frames into its `ScopeTap` (32 768 frames,
  room for the 16 384-point analysis). Nothing in the output depends on a param, so a bounce with the device
  is bit-identical to a bounce without it. Meter values (2): the recent peaks of the two inputs.
- **Analysis (UI side).** While the panel is on screen and the device is not bypassed, the app reads the
  newest 16 384 frames of the tap every UI frame (the tap costs the audio thread nothing more) and runs
  the spectrum analyser's FFT (`atomik_dsp::spectrum`: Hann window, the `channel`, a one-pole average over
  the `response` time measured in frames of audio) to the 31 one-third-octave band levels. The reading is
  not made for a device whose panel is folded, scrolled out or on the back face, or that is bypassed.
- **Regions.** The four regions group the one-third-octave bands by their centre frequency:

  | Region | Crossover | Bands |
  |---|---|---|
  | LOW | below 150 Hz | 20 Hz to 125 Hz (9 bands) |
  | LOW-MID | 150 Hz to 1 kHz | 160 Hz to 800 Hz (8 bands) |
  | HIGH-MID | 1 kHz to 5 kHz | 1 kHz to 4 kHz (7 bands) |
  | HIGH | 5 kHz and above | 5 kHz to 20 kHz (7 bands) |

  A region's level is the energy of its bands, in dB.
- **Shape, not level.** The band powers are divided by the K-weighted energy of the core bands, 160 Hz to
  4 kHz (the BS.1770 K-weighting at each band centre), where the loudness of a mix is decided. A louder or
  quieter version of the same mix reads the same. Anchoring on the core keeps an excess of bass or treble on
  its own meter instead of pulling the others down. A region's deviation is the mix's level minus the
  target's, in dB: positive is too loud, negative too quiet.
- **Meters and range.** Each region has a vertical meter around the target's level (0 dB at its middle),
  over plus and minus 9 dB. The shaded range is the target plus or minus its tolerance; the marker is the
  mix. The marker is in the OK colour while it is inside the range and in the warning colour outside, and the
  number beside it is the deviation in dB. The curve view draws the target's curve with its range and the
  mix's band curve over it, 20 Hz to 20 kHz.
- **Built-in targets.** Our own shapes on the one-third-octave band levels: with `x = log2(f / 1 kHz)`,
  `L(f) = tilt * x + low / (1 + (f / f_low)^2) + high * f^2 / (f^2 + f_high^2)` dB, then normalised as above.
  A flat band level is pink noise (equal energy per octave); the usual mix falls about 4.5 dB per octave.

  | Target | tilt (dB/oct) | low shelf | high shelf |
  |---|---|---|---|
  | Balanced | -4.5 | +2 dB, corner 100 Hz | none |
  | Bright | -4.0 | none | +3 dB, corner 5 kHz |
  | Warm | -5.0 | +1.5 dB, corner 150 Hz | -2 dB, corner 6 kHz |
  | Bass-heavy | -4.5 | +6 dB, corner 200 Hz | none |

  The range of a built-in is plus and minus 3 dB (4.5 dB on the three outermost bands at each end of the
  curve). No third-party curve data is used.
- **Learned targets.** The balance of the reference is observed in stretches of about 3 s of a file (2 s of
  the live signal): each stretch is the power average of half-overlapping 16 384-point windows, normalised
  as above. The target's curve is the power mean of the stretches, normalised again; its tolerance, per band
  and per region, is half the standard deviation of the stretches' dB values, kept between 2 and 6 dB (3 dB
  from a single stretch). Several files are analysed one after the other into the same set of stretches, so
  the spread between songs widens the range. Silent stretches are skipped.
  - **From files.** The Learn from files… entry of the target menu opens a file dialog (one or several
    audio files); the files are decoded and analysed on a worker thread, off the audio thread and the UI,
    with a progress readout on the panel.
  - **From the live signal.** The LEARN switch accumulates the balance of what plays while the panel is
    shown; switching it off ends the learn. The result is the learned target, shown at once, not yet saved.
  - **Saving.** Save learned target… asks for a name and keeps the learned target with the user's settings, in
    `tonal-targets.json` beside the library file (the same place as `spectrum-reference.json`), not in the
    project. The menu lists the built-ins, the learned one and the saved ones; a saved one can be renamed
    or deleted. A damaged file is ignored and a file from a newer version is never overwritten.
  - **In the project.** The device stores the `hidden.target` value. A project opened where the saved target does
    not exist reads Balanced, and the panel says the target is missing.
- **Panel.** A 3 U panel on the usual effect layout: across the top a TARGET button (the name of the target
  in force and a list under it) with a status line beside it (ANALYSING FILES, LEARNING, LEARNED, NOT SAVED,
  TARGET MISSING, NO SIGNAL), the four meters on the left and the curve on the right (the `view` choice
  shows either or both); under it RESPONSE and CHANNEL, VIEW and the LEARN switch. The list has the
  built-in targets, the learned one while there is one, the saved ones, and the entries Learn from files…,
  Save learned target…, Rename target… and Delete target. Save and Rename type the name in place of the
  button (Enter keeps it, Escape drops it). The back has audio in and audio out.

---

## Phase Meter: `atomik.phase-meter` (Effect)

A stereo and level meter that passes the audio through untouched: goniometer, correlation, balance,
width, peak and RMS bars with hold, and BS.1770 loudness. Source:
[crates/devices/src/phase_meter.rs](../crates/devices/src/phase_meter.rs), with
[crates/dsp/src/stereo_meter.rs](../crates/dsp/src/stereo_meter.rs) and the loudness meter of
`atomik.mastering` (`mastering/loudness.rs`).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `corr_time` | 50 to 2000 (the correlation average) | 300 | ms | Exp | no |
| `hold` | 0 to 4: Off, 1 s, 3 s, 10 s, Infinite | 1 (1 s) | choice | Linear | yes |
| `scope` | 0 to 1: M/S (goniometer), L/R (Lissajous) | 0 | choice | Linear | yes |
| `scope_gain` | -12 to 24 | 0 | dB | Linear | no |
| `loudness` | 0 or 1 (K-weighted loudness and true peak) | 1 | toggle | Linear | yes |
| `meter.reset` | momentary toggle: a rising edge clears the integrated loudness, the loudness windows, the peak maxima and the holds | 0 | toggle | Linear | yes |
| `loudness_view` | 0 to 1: Readouts (the numbers), History (the graph) | 0 | choice | Linear | yes |
| `target` | -36 to -6 (the line of the history graph) | -14 | LUFS | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

`loudness_view` and `target` are display settings (the device stores them and does not use them)
and were put before `bypass`, which moved from id 6 to id 8.

### Behaviour (as built)

- **Audio path.** The outputs are the inputs, bit for bit, with no latency, and every batch also
  goes into the device's `ScopeTap` (as for the spectrum). The meters only read; everything is
  allocation-free after `prepare` and a bounce with the device equals a bounce without it (the
  render tests compare the bits).
- **Levels.** The peak of the last 16 batches; a held peak that stays for `hold` and then drops to
  what is playing; RMS of each channel over 300 ms; the sample peak since the last reset in dBFS.
- **Stereo image** (`atomik_dsp::stereo_meter`, one-pole averages of `L^2`, `R^2` and `L*R`):
  correlation `lr / sqrt(ll * rr)` over `corr_time` (+1 identical, -1 inverted, about 0 for
  unrelated noise or a quarter-cycle shift; 0 for silence or one silent channel); balance
  `(R_rms - L_rms) / (R_rms + L_rms)`; mid `(L+R)/2` and side `(L-R)/2` RMS; width
  `S_rms / (M_rms + S_rms)` (0 mono, 0.5 unrelated channels of equal level, 1 opposite polarity).
  Non-finite samples count as 0.
- **Loudness** (`loudness` on): the BS.1770-4 / R128 meter of the mastering device (K-weighting
  designed for the actual sample rate, 100 ms sub-blocks, momentary 400 ms, short-term 3 s,
  integrated with the -70 LUFS and -10 LU gates over a fixed histogram), and the true peak (4x
  oversampled, unrefined, as in Annex 2) since the last reset in dBTP. A stereo 1 kHz sine at -23
  dBFS peak reads -22.99 LUFS (tested to 0.15 dB, and through the headless meter probe). Off, they
  read -120 and cost nothing.
- **Observed flag.** What only the panel reads is measured only while the panel is on screen: the windowed
  app clears the device's observed flag (on its scope tap; not a parameter, so not saved or automated) while
  no panel of the device is shown. Cleared, the stereo image (correlation, balance, width, mid and side), the
  RMS levels, the loudness and the true peak are not measured and read as after a reset (0 for the image and
  the RMS, -120 for the loudness and the true peak); set again, they measure from that moment, so the
  integrated loudness and the true peak cover the time since the panel came back. The recent and held peaks
  and the sample peak since the last reset (the latched clip history) run always, as do the audio and the
  scope tap. The default is observed: an offline render, the headless readings and the tests never clear it.
- **Loudness history.** With `loudness_view` History the loudness box shows the short-term loudness
  of the last five minutes (one value a second, newest at the right, -70 LUFS and below left as a
  gap) over a span of 12 LU above the `target` line to 30 LU below it, with the line in orange,
  the short-term loudness now, the integrated loudness, and the loudness range (LRA) of the
  programme since the last reset. The range is EBU Tech 3342: the short-term values above -70
  LUFS go into a histogram of 0.1 LU bins, the relative gate is 20 LU below their mean energy, and
  the range is the 95th minus the 10th percentile of what passes (a steady tone reads 0 LU). The
  UI keeps the history (`atomik_dsp::loudness_history`) from the published short-term values by
  the audio's own clock, skips the first three seconds after a start or a reset while the meter's
  windows fill, and starts over when the integrated loudness falls back to silence (a reset). The
  last ten minutes are kept; the range covers everything.
  While the panel is not on screen the history is not fed, so the graph and the range cover the time
  it was shown.
- **Scope.** The panel draws the goniometer from the newest 2048 frames of the tap, every second
  one: mid up and side across (`M/S`: mono is a vertical line, the left channel alone a line up and
  to the left), or the plain Lissajous figure (`L/R`: left across, right up), `scope_gain` dB larger
  and clamped to the frame.
- **Bypass.** As for the spectrum: the audio path stays, the panel freezes with `BYPASSED`.
- **Meter values** (16, `atomik_devices::phase_meter::value`):
  `[recent peak L, recent peak R, held peak L, held peak R, RMS L, RMS R]` (linear),
  `[sample peak dBFS, true peak dBTP]`, `[correlation, balance, width]`, `[mid RMS, side RMS]`
  (linear), `[momentary, short-term, integrated LUFS]`; -120 for silence or loudness off.

---

## Loudness Meter: `atomik.loudness-meter` (Effect)

A loudness meter with a target that passes the audio through untouched: momentary, short-term and
integrated loudness, the loudness range, true peak per channel, the ratios between peak and loudness,
a history of the short-term loudness and a distribution of it, judged against a preset target. Source:
[crates/devices/src/loudness_meter.rs](../crates/devices/src/loudness_meter.rs), with the loudness
meter and the true-peak detector of `atomik.mastering` (`mastering/loudness.rs`) and the range code of
[crates/dsp/src/loudness_history.rs](../crates/dsp/src/loudness_history.rs) that the phase meter's
history uses.

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `preset` | 0 to 6: Streaming -14 LUFS / -1 dBTP, Streaming -16 LUFS, Broadcast EBU R128 -23 LUFS, Broadcast ATSC A/85 -24 LKFS, Podcast -16 LUFS, Club / loud master -9 LUFS, Custom | 0 | choice | Linear | yes |
| `target_lufs` | -40 to 0 (the target when `preset` is Custom) | -14 | LUFS | Linear | no |
| `max_tp` | -12 to 0 (the true-peak limit when `preset` is Custom) | -1 | dB | Linear | no |
| `history_span` | 0 to 3: 30 s, 1 min, 5 min, 15 min (the span the graph shows) | 1 (1 min) | choice | Linear | yes |
| `reset` | momentary toggle: a rising edge clears everything that accumulates | 0 | toggle | Linear | yes |
| `hold` | 0 or 1: pause the accumulation | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

The presets are `(target, true-peak limit)` = (-14, -1), (-16, -1), (-23, -1), (-24, -2), (-16, -1)
and (-9, -1); the names carry the numbers. `history_span` is a display setting (the device stores it
and does not use it).

### Behaviour (as built)

- **Audio path.** The outputs are the inputs, bit for bit, with no latency. The meters only read;
  everything is allocation-free after `prepare`, and a bounce with the device equals a bounce without
  it (the render tests compare the bits).
- **Loudness.** BS.1770-4 / EBU R128, the code of the mastering device: K-weighting designed for the
  actual sample rate, momentary (400 ms), short-term (3 s) and integrated loudness gated at -70 LUFS
  and 10 LU below the mean. A stereo 1 kHz sine at -23 dBFS peak reads -23.0 LUFS in all three.
- **LRA** (EBU Tech 3342): the short-term loudness once a second goes into a histogram of 0.1 LU bins;
  the relative gate is 20 LU below the mean energy of the values above -70 LUFS, and the range is the
  95th minus the 10th percentile of what passes. A steady tone reads 0 LU; a programme that spends
  half its time at -33 and half at -23 reads 10 LU. A fade into silence adds the few values it passes
  through, and the silence itself counts for nothing.
- **True peak** (4x oversampled) per channel and overall in dBTP, and the **sample peak** in dBFS,
  all since the last reset.
- **Ratios**, in dB, `-120` (shown as `--`) while there is nothing to compare:
  - **PLR** (peak to loudness ratio) = true peak since reset - integrated loudness. A programme
    property: how much headroom its loudness leaves.
  - **PSR** (peak to short-term ratio) = the largest true peak of the last 3 s - the short-term
    loudness now. It follows the signal, so a loud transient raises it for three seconds.
  - **DR**, the crest factor of the programme = sample peak since reset - the RMS level of
    everything since reset (both channels together, unweighted, in dBFS). A full-scale sine reads
    3.0 dB, a sine in one channel only 6.0 dB; dense, limited masters read a few dB, open
    recordings 15 or more. It is a plain crest factor, not a loudness measure, so it needs no gate.
- **Distribution.** The short-term loudness once a second, counted in 1 LU bins from -46 to 0 LUFS
  (quieter and louder values land in the first and the last bin, silence below -70 LUFS is not
  counted), published as each bin's share of the tallest one.
- **History.** Every half second the short-term and the momentary loudness go into the device's
  `ScopeTap` (a frame whose left value is short-term and whose right value is momentary, in LUFS);
  the tap keeps the 15 minutes of the longest span and the UI draws the newest points of the span the
  panel asks for.
- **Accumulation.** Like the phase meter, the device measures what flows through it, so nothing
  accumulates while the engine is stopped. The integrated loudness, the LRA, the peaks, the ratios,
  the distribution and the history start from nothing after a reset (the `reset` rising edge,
  `reset()`, `prepare`); the distribution, the LRA and the history also leave out the first 3 s
  after that, while the short-term window fills. There is no reset at the start of the transport:
  press RESET or let the device start over with the project, as the phase meter does.
- **`hold`** pauses the accumulation: the integrated loudness, the LRA, the peaks, the ratios, the
  distribution, the history and the programme time stay where they are, while the momentary and
  short-term loudness go on following the signal. Letting go resumes from there.
- **Target.** The preset (or `target_lufs` and `max_tp` for Custom) names the target loudness and the
  maximum true peak. The programme is **on target** when its integrated loudness is within 1 LU of
  the target (both ends included), **too loud** above that and **too quiet** below; its true peak
  **fails** only when it is above the maximum. The target in force is published.
- **Meter values** (62, `atomik_devices::loudness_meter::value`): `[momentary, short-term,
  integrated LUFS]`, `[LRA LU]`, `[true peak, true peak L, true peak R dBTP]`, `[sample peak dBFS]`,
  `[PLR, PSR, DR dB]`, `[target LUFS, max true peak dBTP]`, `[reset counter, history points since
  reset, programme seconds]`, then 46 distribution bins. The counter changes at every reset (it never
  goes back to 0), so a reader knows the history started over.

### Panel

A custom 4 U panel (`crates/ui/src/loudness_panel.rs`). Top row, left to right: LOUDNESS (the integrated
loudness as the biggest number, short-term and momentary under it), RANGE AND PEAKS (LRA, true peak, PLR,
PSR, DR and the sample peak) and TARGET (the target in force, then the loudness line: ON TARGET in green
within 1 LU of it, TOO LOUD or TOO QUIET with the distance in amber outside that; then the true-peak line:
OK in green or FAIL with the overshoot in red; the true peak in the middle box turns red too). Middle row:
the HISTORY graph (the short-term loudness as a line, the momentary loudness fainter, a line at the target,
36 LU drawn with the target 10 LU under the top, the newest value at the right edge; a click on the graph
steps the span, a right click steps back, the wheel steps too) and the DISTRIBUTION (one bar per LU from
-46 to 0 LUFS as tall as the share of the tallest, the target line and a mark at the short-term loudness
now). Bottom row: the TARGET PRESET selector, the two CUSTOM TARGET knobs (the target and the true-peak
limit used with the preset Custom), RESET (momentary: it stores nothing, the app pulses the device) and
HOLD, and the PROGRAMME TIME. The back has AUDIO IN and AUDIO OUT.

---

## Character: `atomik.character` (Effect)

A stereo insert with 16 character presets in a 4 x 4 matrix, an input gain, a macro **Transform**
morph, dry/wet and volume, and CV inputs with trims for Transform and Dry/Wet. An original design
with its own preset names. Source:
[crates/devices/src/character.rs](../crates/devices/src/character.rs) and its folder (`chain`,
`rack`, `stages`, `voicing`, `row1` to `row4`); tables in
[crates/devices/data](../crates/devices/data). All 16 presets are voiced; the voicing was set by ear
and checked with analytic tests.

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | |
| `in_r` | Audio | in | Unconnected: `in_l` feeds both channels |
| `transform_cv_in` | CV | in | Bipolar, added to `transform` through its trim; reads 0 when unconnected |
| `mix_cv_in` | CV | in | Bipolar, added to `mix` through its trim; reads 0 when unconnected |
| `out_l`, `out_r` | Audio | out | Stereo, mono sum or dual mono, per preset |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `gain` | 0 to 1 (knob position; gain = `4 x^2`, 0 dB at 0.5, +12 dB at 1, silence at 0) | 0.5 | none | Linear | no |
| `preset` | 0–15: reel, loudness, sparkle, low-end, wide, pocket-radio, camcorder, dusty-groove, lossy, swirl, torn-cone, tin-robot, bit-bender, spin-cycle, ion-sweep, ghost-pipes | 0 | choice | Linear | yes |
| `transform` | 0 to 1 | 0.5 | percent | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 1 | percent | Linear | no |
| `volume` | 0 to 1 (same law as `gain`) | 0.5 | none | Linear | no |
| `transform_cv_trim` | 0 to 1 | 1 | percent | Linear | no |
| `mix_cv_trim` | 0 to 1 | 1 | percent | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

`gain` and `volume` are linear knob positions; the dB display is the UI's job
(`atomik_devices::character::knob_gain_db`), because the shared param model has no square taper.

**Panel** ([crates/ui/src/character_panel.rs](../crates/ui/src/character_panel.rs),
[character_screen.rs](../crates/ui/src/character_screen.rs)): a 3 U panel with the 4 x 4 preset
matrix (one glyph per preset, the active button lit, one `SetParam` per click, arrow keys, Home and
End when the matrix is focused), a screen with the active preset's animated scene and a latency
class badge (`LAT SHORT`, `LAT LONG` for `lossy`), a meter strip (input peak, output peak, activity
from `meter_values`), the knobs Input Gain, Transform, Dry/Wet and Volume with their values (gain
and volume in dB through the `4 x^2` law, `-inf dB` at the bottom) and, while a CV input is cabled,
a ring on the Transform and Dry/Wet knobs showing the range the CV sweeps (knob plus or minus its
trim). The back has the six sockets and the two CV trim knobs under their jacks.

### Behaviour (as built)

- **Signal path.** `in` is tapped for the **dry path before the input gain** and delayed by the
  active preset's latency; the wet path is input gain (second-order smoother, 5 ms) → chain → linear
  dry/wet crossfade → volume (50 ms smoother) → a transparent safety that acts beyond ±4.0 only and
  bounds the output at 8. Input gain therefore drives the wet path only: `mix` 0 at volume 0 dB is
  the **input delayed by the latency, bit for bit**, for any input gain. Non-finite input is treated
  as 0.
- **Control rate.** The engine batch of 64 frames runs as four blocks of 16: per block the device
  smooths the CV values (8 ms 90 % rise, second order), resolves the **Transform morph** of the
  active preset (up to 8 values; `lin`, `log`, `square`, `exp` or `step` between the table points at
  Transform 0, 0.5 and 1) and runs the chain. `T = clamp(transform + trim × cv, 0, 1)` and
  `mix = clamp(mix + trim × cv, 0, 1)`.
- **Presets** are original chains built from `atomik-dsp` blocks: a generic **rack** (stages with
  sends, gains per send morphable, lazy evaluation of stages that no active route reaches, load-time
  acyclic and reachability checks, automatic alignment of parallel paths) for every preset except
  `wide`, which is hand-wired (mid/side with a decorrelator); rows 3 and 4 use the stage kinds
  `Spectral`, `Phaser`, `AutoPan`, `Echo`, `RingMod`, `Comb`, `BandPass`, `Crush`, `Tremolo`,
  `SweepLp`, `Hum`, `Bursts`, `Rattle`, `Modal` and `Room` (see the table below). Every number is
  data: `data/character-voicing.csv` (one row per stage parameter, with the three Transform points
  and the interpolation), `data/character-routes.csv` (the sends). Each preset has a
  `target_gain_db` row that level-matches it (about 0 dB at Transform 0.5 on −20 dBFS pink noise,
  within ±1.5 dB; at the ends within ±6 dB).
- **Generated noise** (hiss, rumble, crackle, pops, head-switch clicks) is synthesised and
  deterministic from the device seed (output depends on the seed and the sample index only), lives
  in the wet path, does **not** follow the input gain unless the table row `noise_follows_gain` says
  so, and is gated by a **programme-presence detector on the dry input**: an idle device is silent,
  the noise fades out after the programme stops (hold and fade are table rows, default 3 s and 2 s).
- **Oversampling and latency (tiered).** The saturating stages run 2x oversampled (the 29-frame
  halfband round trip; bypassed at 88.2 kHz and above behind a 29-frame pad). Every preset without
  the spectral stage reports the **short class latency** `29 + wobble centre` frames (the wobble
  centre is `ceil(0.3 ms × fs) + 2`: **45, 46 and 60 frames** at 44.1, 48 and 96 kHz); chains
  without an oversampled region or a wobble are padded up to it, parallel branches are aligned, so
  all short presets report the same value and a switch between them never changes it. `lossy`, the
  one preset with the spectral stage, is in the **long class**: the short class latency plus the
  spectral frame (1024 frames at 44.1 and 48 kHz, 2048 at 96 kHz, so the frame spans the same time),
  that is **1069, 1070 and 2108 frames** at 44.1, 48 and 96 kHz; its parallel and dry paths are
  aligned to it. `latency_frames` changes **only when a preset change across the two classes
  finishes its fade** (one bump of the engine's latency epoch, one PDC re-alignment).
- **Preset switch.** A change of `preset` starts a 30 ms crossfade (smoothstep weight, rounded up to
  whole 16-frame blocks) from the outgoing chain to the incoming one, which starts from reset state;
  the outgoing chain is reset when the fade ends. A request during a fade is queued and the last
  wins (at most 60 ms to the final preset). When the two chains have different latencies the dry
  path crossfades between the two delays with the same weight.
- **Meter values** (4): `in_peak` (after the input gain, larger of the two channels, last batch),
  `out_peak`, `transform_eff` (0..1) and `activity` (0..1, a 150 ms peak follower of the wet
  signal).
- **Aliasing.** The saturation curves (soft, asymmetric, hard, hard asymmetric) run at 2x with
  **first-order antiderivative anti-aliasing** (`Shaper::set_adaa`) and a band-limit ahead of every
  saturator that sees wideband input (a low-pass at 7 kHz ahead of `sparkle`'s exciter and one at 12
  kHz after it, a low-pass at 12 kHz ahead of `pocket-radio`'s saturation). With Transform 1, input
  gain +12 dB and a −3 dBFS sine at 5 kHz and 18 kHz, all non-harmonic components of `reel`,
  `sparkle`, `low-end`, `pocket-radio` and `torn-cone` are below **−71 dBFS** at 44.1 and 48 kHz
  (worst: `torn-cone` at 18 kHz and 44.1 kHz, −71.0; `reel` −73.4; the others −78 to −130) and below
  −87 dBFS at 96 kHz, where the oversampler is bypassed. (Without the ADAA, with the same
  band-limits, the worst cases were −51.9 dBFS for `torn-cone` and −54.3 for `reel` at 18 kHz and
  44.1 kHz and −59.0 at 96 kHz.) The test sets Volume to −24 dB: the output **safety beyond ±4.0 is
  itself a nonlinearity**, and at the default Volume the chain's +12 dB of gain with `sparkle`'s +9
  dB shelf drives the output past that knee, where the safety aliases (a test measures it: more than
  25 dB above the chain's own level); Volume is the user's compensation for a high input gain by
  design. **Cost of the ADAA:** it acts as a two-tap average at the 2x rate, so the small-signal
  response of the five saturating presets droops by `cos(pi f / (2 fs))`: 0.3 dB at 8 kHz, 0.7 dB at
  12 kHz and 1.6 dB at 18 kHz at 48 kHz (the analytic tests include the term), and it adds a quarter
  of a frame to the latency of the saturating stages (not counted in the declared latency; the dry
  path is off by that fraction of a sample).

### In the app, the bounce and the examples

- **Meter feed.** The app feeds the Character panel like the other six effects: the four
  `meter_values` (input peak, output peak, `transform_eff`, `activity`) are read once per frame by
  `AppCore::feed_device_meters` for every device whose `FxKind` has meters, inside containers by
  path key; a recording-sink test covers all seven `FxKind`s and a real offline engine feeds the
  four values while music plays.
- **Latency live and in a bounce.** The engine publishes the class latency (45, 46 or 60 frames
  short, 1069, 1070 or 2108 long, at 44.1, 48 and 96 kHz) and bumps its latency epoch only when a
  preset change across the classes finishes its fade; the app recompiles the routing on the next
  frame (`AppCore::frame`), and the bounce does the same after every 64-frame batch
  (`atomik_render::plugin_pass::render_song_following_latency`). With compensation on, a click
  through Character at `mix` 0 starts with the dry click in both classes, and with compensation off
  it starts later by exactly the latency (`render/tests/character_pdc.rs`). A song lane reaches an
  effect only through a container macro, so a preset or Transform lane is a container with the
  Character inside and a macro on `preset` (min 0, max 15; a discrete target rounds each lane point)
  or `transform`.
- **Live equals bounce.** For `examples/projects/character-demo` (below) the live path, played at
  host blocks 64, 480 and 512, equals the bounce bit for bit (after the engine's one-batch output
  delay), also after a preset change across the classes made through the app, after undo and redo,
  and after an engine restart (`app_core_character_tests.rs`). A live session that has already run a
  while is not a cold start: the devices' free-running state has advanced (measured: a live engine
  that rendered only 256 idle frames before Play already differs from the bounce of the demo from
  frame 311), so only a cold engine matches a bounce bit for bit; the tests therefore edit before
  the first render and step the engine one batch per frame like the bounce loop does.
- **Example.** `examples/projects/character-demo/character-demo.atomik` (README beside it): a synth
  through a Character inside a container with preset and Transform lanes, a bass line with a
  Character on `ion-sweep` whose Transform is moved by the sequencer's note CV, and a pad with a
  Character on `lossy`; generated by `render/tests/character_demo.rs`, bit-identical across host
  blocks 64, 333, 480 and 512 and workers 0, 2 and 3.
- **Stress.** `--stress-character` adds 8 containers, each a poly synth into a Character whose
  preset steps every bar through all 16 presets (container `n` starts on preset `2 n`, so eight
  different presets sound at any time and `lossy` is crossed all the time) with a Transform lane, on
  top of the busy stress song; it combines with the other stress flags
  (`stress::add_stress_character`).

### Rows 3 and 4 (original voicings)

Stage kinds in signal order; the Transform column lists the morph values (at most 8 per preset);
`chain` rows (level trim, presence gate times) are not listed. All numbers are in
`data/character-voicing.csv`.

| Idx | Preset | Stages | Transform morph | Latency class |
|---|---|---|---|---|
| 8 | `lossy` | top bell lift, **spectral stage** (gate with hold, coarse level quantiser, seeded dropouts of four-bin bands per frame), top bell dip, resonant low-pass edge | gate threshold rises, hold shortens, quantiser step and dropout grow, low-pass edge falls | **long** |
| 9 | `swirl` | six-pole phaser, wow and flutter wobble, rotating constant-power auto-pan, feedback echo (120 ms) | phaser rate, depth and feedback; wobble depth; pan rate (follows the phaser) and depth; echo feedback | short |
| 10 | `torn-cone` | high-pass, 2x hard asymmetric clip, cone peak (+8 dB, Q 3), low-pass, rattle keyed by the input envelope, output compressor; mono | drive (12 to 42 dB) and its make-up, low-pass edge, rattle amount | short |
| 11 | `tin-robot` | normalised comb (6 to 1.5 ms, right channel detuned, slow seeded wander), band from a high-pass and a low-pass, two formant-like peaks, ring modulation (55 Hz) | comb delay and feedback, ring amount | short |
| 12 | `bit-bender` | bit and hold-rate reduction at the **base rate** (floor quantiser, no dither, no oversampling) with seeded stepped random modulation per channel, DC blocker; gated pops | bit depth (12 to 2), hold rate (24 kHz to 1.5 kHz), random rate and depth, make-up, pop rate | short |
| 13 | `spin-cycle` | drum tremolo (phase-offset channels, level compensated), sloshing swept low-pass, a resonant box (small room) and a long echo wash in parallel; motor hum and water bursts added | tremolo rate and depth, slosh depth, hum level, burst rate, echo send gain | short |
| 14 | `ion-sweep` | comb flanger (9 to 0.3 ms, 7 % channel offset) and resonant band-pass (400 Hz to 8 kHz), faint ring tone | **Transform is the sweep position**: comb delay and band-pass centre | short |
| 15 | `ghost-pipes` | high-pass on the excitation, twelve-mode inharmonic resonator bank (mono-sum excitation, even modes left and odd modes right, seeded detune, per-mode decay, level limiter after the bank) | root pitch (110 to 880 Hz), decay (0.2 to 4 s), detune spread, active mode count (4 to 12), level | short |

- **Level.** Each preset is level-matched with its `target_gain_db` row: within ±1.5 dB at Transform
  0.5 and ±6 dB at the ends on −20 dBFS pink noise (`ghost-pipes`' resonators capture little of a
  broadband signal, so its bank gain is high and a limiter after the bank keeps loud tones bounded).
- **Reset.** A `reset` restores the start state of every preset, the wobble presets included
  (`Wobble::restart` re-seeds the modulation); a render after a reset equals the first render.
- **Determinism.** Every random stage (dropouts, wander, stepped random, bursts, rattle noise, mode
  detune) draws from the device seed and the sample index only.
- **Phaser sign (fixed).** The phaser block's all-pass coefficient had the wrong sign, which
  mirrored its sweep around fs/2 (the notches sat near 23 kHz instead of the centre frequency); the
  coefficient and its test (a two-pole sum notches at its centre) were corrected, and `swirl` is
  voiced on the corrected block.

---

## Audio Track: `atomik.audio-track` (Instrument)

The player device of an audio track. It has no sound of its own: the engine renders the track's
audio clips (start, offset, trim, gain and fades) and hands the result to the device, which adds the
monitored input and writes the outputs. Because it is an Instrument, it gets a console channel like
any other source. You do not add it by hand: the arrangement's add-track row, File > Import > Import Audio
and dropping files create it with its track and its input cables. Source:
[crates/devices/src/audio_track.rs](../crates/devices/src/audio_track.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `in_l` | Audio | in | Left input, cabled from `interface:in_k` (the track's input selector makes these cables). Reads 0 when unconnected. |
| `in_r` | Audio | in | Right input. A mono track has the same channel on both, or only one of the two cabled. |
| `out_l` | Audio | out | Left output |
| `out_r` | Audio | out | Right output |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `monitor` | 0 off, 1 auto, 2 on | 1 | choice | Linear | yes |
| `internal.monitor_live` | 0 or 1 | 0 | toggle | Linear | yes |
| `rec_gain` | -60..+24 dB (the bottom is off) | 0 | dB | Decibel | no |
| `rec_clip_safe` | 0 or 1 | 0 | toggle | Linear | yes |
| `internal.tuner_live` | 0 or 1 | 0 | toggle | Linear | yes |
| `tuner_mute` | 0 or 1 | 1 | toggle | Linear | yes |
| `tuner_ref` | 415..466 Hz | 440 | Hz | Linear | yes |
| `rec_source` | 0..2000 | 0 | none | Linear | yes |
| `rec_stretch` | 0 off, 1 beats, 2 tonal, 3 repitch | 0 | choice | Linear | yes |

`internal.monitor_live` is set by the app (1 while the track is armed). The UI hides it and it is
neither saved nor undoable, like `internal.solo_silence`.

`internal.tuner_live` is set by the app (1 while the track's tuner shows), like
`internal.monitor_live`: hidden, neither saved nor undoable. `tuner_mute` and `tuner_ref` are the
**tuner** settings: ordinary stored, undoable params, additive like the input settings, so a project
written before them loads with the reference at 440 Hz and mute on (which does nothing while no
tuner shows).

`rec_gain` and `rec_clip_safe` are the track's **recording input** settings: ordinary stored,
undoable params, set from the transport bar while the track is armed (see below). A project written
before they existed has neither stored and loads at 0 dB with clip-safe off, which records and
monitors exactly as it did.

`rec_source` says what a take records: 0 the cabled inputs, otherwise the stereo output of a console
strip (1..=999 a channel in console order, 1001..=1999 a bus, 2000 the master; the track header's
input menu sets it). The device ignores it: the app reads it when a take starts, and the engine's
record tap copies the strip's output at the end of every batch. A track cannot record a strip it
feeds. Additive and stored like the other settings; a project written before it records the inputs.

`rec_stretch` is the stretch type new recordings on the track get: 0 leaves the clip as recorded, 1 to 3
turn warp on for it with the Beats, Tonal or Repitch engine at the tempo the take was recorded at, so
the clip follows later tempo changes. The device ignores it: the app reads it when a take is placed
(the track's Record Stretch command, or its header menu, sets it). Additive and stored like the other
settings; a project written before it records clips as before.

### Behaviour (as built)

- **Output.** `out = playback + input × monitor_gain`, per channel. Without playback (transport
  stopped, or no song) only the monitored input is heard.
- **Monitoring.** `monitor_gain` is 1 when `monitor` is on, or when it is auto and
  `internal.monitor_live` is 1; otherwise 0. With off the input never passes, even while armed.
- **Input gain.** `rec_gain` scales the monitored input (`monitor_gain` is the linear gain when the
  monitor is on, 0 when it is off), so the performer hears the level that is recorded. The app
  applies the same gain to the signal written to the take (the engine's record tap, see
  ARCHITECTURE.md 2.6), before it is written. 0 dB is bit-exact: a track at the default plays and
  records as before.
- **Clip-safe.** `rec_clip_safe` does nothing in the device: it switches the limiter of the *take*
  (ARCHITECTURE.md 2.6). The monitor is never limited.
- **Smoothing.** A change of the monitor gain, including a turn of `rec_gain`, is a 5 ms linear
  crossfade. The first batch after the device is prepared or reset snaps without a ramp.
- **Tuner.** The device pushes its input after `rec_gain` into a scope tap every batch (two 64-frame
  copies: the same lock-free ring the analysers use), armed or not, monitored or not, so the tuner
  works whenever the input is cabled. With `internal.tuner_live` and `tuner_mute` both on, the whole
  output (playback and monitor) is faded out over 5 ms and back in when the tuner is hidden; the tap
  is not muted. The first batch snaps like the other gains, and at the defaults the output is
  bit-exact as before.
- **Clips.** Clip audio is not stretched when the tempo changes unless the clip is warped (Audio >
  Warp, see ARCHITECTURE.md 2.18); a clip's start follows the tempo map and an unwarped clip's audio
  plays in real time. Fades are linear or equal power; mono assets play on both channels, and for
  more than two channels the first two are played.
- **Latency.** None (a single stage). The 64-frame engine FIFO and the interface latencies are
  accounted for by recording, not by the device.

### The tuner panel

The audio track's rack panel (an effect-style layout, `FxKind::AudioTrack`) has a **TUNER** switch
on its name plate, on the left under the name, and holds the input settings (monitor, gain, clip
safe). The switch shows or hides the tuner of that track: the display and the tuner's own settings
(mute and A4 reference) appear only while it is on, and the panel is one rack unit shorter without
them. The shown state is view state (not saved, not an undo step), so a project always opens with
the tuner hidden. The switch does not move when the panel opens or closes, and like the other plate
buttons it is not in the Tab order. The app reads the track's tap at the display rate and analyses
it off the audio thread ([ARCHITECTURE.md](ARCHITECTURE.md), section 2.6):

- **Display.** The note and its octave (`E2`), a needle strip from -50 to +50 cents with a tick
  every 10 cents, the frequency in Hz, the deviation in cents (`+3.2 ct`), the reference
  (`A4 = 440 Hz`) and a state word: `IN TUNE` (within 3 cents, the lamp lights and the needle is
  green), `FLAT` or `SHARP` (amber within 15 cents, red beyond), `PLAY A NOTE` while the signal is
  too quiet or has no clear pitch, `HOLD` when the last note stays on screen for 0.8 s after the
  signal is gone (drawn dim).
- **Pitch.** 28 Hz to 1.6 kHz (the low B of a five-string bass to above the 24th fret of a guitar's
  top string), within a cent for a steady tone and within a few cents for a plucked string. A frame
  below about -56 dBFS (after the input gain) is silent; raise `rec_gain` for a weak pickup. The
  louder of the two input channels is analysed.
- **Needle.** The pitch is smoothed with a 70 ms time constant; a jump of more than half a semitone
  (a new string) replaces it at once.
- **Mute while tuning.** On by default (`tuner_mute`): the track is silent while its tuner shows, so
  you can tune on stage or against a click. Turn it off to hear the track.
- **Reference.** `tuner_ref` is A4 in whole hertz, 415 to 466 (Baroque 415, 432, 440, 442, 466...).

---

## Sampler: `atomik.sampler` (Instrument)

A multi-zone sampler. It plays a **sample map** (shared sample buffers plus zones) that the app
installs from the song's asset pool; the map is not a param and is not part of the descriptor. Every
zone that matches a note sounds, so zones layer. Each voice has a cubic Hermite sample reader, an
amp envelope, an optional 12 dB state-variable filter with its own envelope, and a shared LFO.
Source: [crates/devices/src/sampler.rs](../crates/devices/src/sampler.rs), playback maths in
[crates/dsp/src/sample_read.rs](../crates/dsp/src/sample_read.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Note on, note off, all-notes-off, pitch bend, the mod wheel (CC 1), sustain (CC 64), volume (CC 7), expression (CC 11), pressure and RPN 0 (see "MIDI") |
| `pitch_cv_in` | CV | in | Clamped to −1..+1. +1 raises the pitch by `cv.pitch_amount` semitones. Reads 0 when unconnected. |
| `cutoff_cv_in` | CV | in | Clamped to −1..+1. +1 raises the cutoff by `cv.cutoff_amount` octaves (only with the filter on). |
| `resonance_cv_in` | CV | in | Adds `filter.resonance_cv_trim` × CV to the normalised resonance (only with the filter on). |
| `level_cv_in` | CV | in | Scales the output by `master.level_cv_trim` × 24 × CV decibels. |
| `pan_cv_in` | CV | in | Adds `pan_cv_trim` × CV to the pan of every voice. |
| `out_l` | Audio | out | Left output |
| `out_r` | Audio | out | Right output |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `voices` | 1 to 64 | 32 | none | Linear | yes |
| `master.level` | −60 to 6 (−60 = silent) | −6 | dB | dB | no |
| `tune.semi` | −24 to 24 | 0 | semitones | Linear | yes |
| `tune.fine` | −100 to 100 | 0 | cents | Linear | no |
| `env.amp.attack` | 0.5 to 10 000 | 1 | ms | Exp | no |
| `env.amp.decay` | 0.5 to 10 000 | 200 | ms | Exp | no |
| `env.amp.sustain` | 0 to 1 | 1 | percent | Linear | no |
| `env.amp.release` | 0.5 to 10 000 | 150 | ms | Exp | no |
| `velocity.amp` | 0 to 1 | 0.5 | percent | Linear | no |
| `filter.enabled` | 0 or 1 | 0 (off) | toggle | Linear | yes |
| `filter.mode` | 0–2: LP12, BP12, HP12 | 0 (LP12) | choice | Linear | yes |
| `filter.cutoff` | 20 to 20 000 | 8000 | Hz | Exp | no |
| `filter.resonance` | 0 to 1 | 0.2 | percent | Linear | no |
| `filter.env_amount` | −1 to 1 (±6 octaves) | 0 | none | Linear | no |
| `filter.key_track` | 0 to 1 | 0 | percent | Linear | no |
| `filter.velocity` | 0 to 1 (0 to 4 octaves down at velocity 0) | 0 | percent | Linear | no |
| `env.filter.attack` | 0.5 to 10 000 | 2 | ms | Exp | no |
| `env.filter.decay` | 0.5 to 10 000 | 400 | ms | Exp | no |
| `env.filter.sustain` | 0 to 1 | 0 | percent | Linear | no |
| `env.filter.release` | 0.5 to 10 000 | 300 | ms | Exp | no |
| `lfo.wave` | 0–4: sine, triangle, saw, square, sample&hold | 0 (sine) | choice | Linear | yes |
| `lfo.rate` | 0.05 to 30 | 2 | Hz | Exp | no |
| `lfo.to_pitch` | 0 to 12 | 0 | semitones | Linear | no |
| `lfo.to_cutoff` | 0 to 4 | 0 | octaves | Linear | no |
| `lfo.to_amp` | 0 to 1 | 0 | percent | Linear | no |
| `cv.pitch_amount` | 0 to 24 | 12 | semitones | Linear | no |
| `cv.cutoff_amount` | 0 to 4 | 2 | octaves | Linear | no |
| `filter.resonance_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `master.level_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `pan_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `bend.range` | 0 to 24 | 2 | semitones | Linear | no |
| `wheel.to_pitch` | 0 to 12 | 1 | semitones | Linear | no |
| `wheel.to_cutoff` | 0 to 4 | 1 | octaves | Linear | no |

The **mod wheel** (CC 1, from a keyboard or a controller lane) adds `wheel` × `wheel.to_pitch` semitones of
LFO vibrato (the LFO's wave and rate; the depth is the wheel's, so the LFO does nothing audible until the wheel
moves) and `wheel` × `wheel.to_cutoff` octaves to the filter cutoff (with the filter on, a zone's own filter
included). With the wheel at rest, or never sent, both terms are zero and the sound is bit for bit what it
was; a stop or a locate returns the wheel to rest. The two params were appended, so a project saved before
them plays the same until a wheel lane or a keyboard wheel is used on the sampler.

### Zones (the sample map)

A zone has a key range, a velocity range (1–127; a note velocity `v` maps to round(`v`·127), at
least 1), a root key, transpose (−48 to 48 semitones), fine tune (±100 cents), gain (−60 to 12 dB),
pan (−1 to 1), sample start and end, a loop (off, forward or ping-pong, with start and end), a
crossfade length, a trigger mode (gate or one-shot) and a **reverse** flag. The map is validated
when it is built, off the audio thread. A reversed zone plays from `end − 1` down to `start` through
the same playhead, with the end fade at `start`; its loop and crossfade fields are ignored and not
validated (the loop rules apply only when the loop is on and the zone is not reversed).

**Groups, crossfades, round-robin and own synthesis.** A zone also has a **group** (0 to 31), a
**velocity crossfade** width, a **round-robin** cycle length and slot, and optionally its own
amplitude envelope and its own filter. With a crossfade of N the zone fades in over the N
velocities above its lowest and out over the N below its highest on a quarter-sine curve, so two
neighbours whose ranges overlap by N sum to constant power (a range edge at velocity 1 or 127 stays
hard, and a zone at a silent edge starts no voice). A round-robin zone (cycle length above one)
sounds when the number of notes played so far on that key in its group, modulo the cycle length, is
its slot; the counters clear on every reset, so a bounce and a locate repeat the same cycle. A zone
envelope replaces the device amp envelope for that zone; a zone filter (low-pass, band-pass or
high-pass, cutoff, resonance, key tracking, envelope amount using the device filter envelope) runs
even when `filter.enabled` is off. Filter state restarts whenever a voice changes zone, so stealing
and map swaps never carry state across. The sample editor's SYNTH page edits all of it; an
envelope or filter edit reaches every zone of the same non-zero group. Project files write these
fields only when they are set, so older zone data is unchanged.

**Instrument files (SFZ and SoundFont).** Dropping an `.sfz` or `.sf2` file on the sampler (its panel
or its sample editor, or the editor's Load button) loads it as a whole instrument: its samples are
converted to the session rate and stored in the project, its regions become zones, and the sampler's
zones are replaced in one undo step (audio files dropped with it, and further instrument files, are
ignored; other devices refuse the file). Frame positions in the file scale with the converted length.
Anything that cannot be played is left out and named in one message, never an error.
- *SFZ*: the `<control>` `default_path`; `<global>`, `<master>`, `<group>` and `<region>` with their
  inheritance; `sample` (relative paths only; spaces are fine; `.wav`, `.flac`, `.ogg`, `.aif`, `.mp3`);
  `key`, `lokey`, `hikey`, `lovel`, `hivel` (note names such as `c#4` are read, C4 is 60) and
  `pitch_keycenter`; `transpose`, `tune`, `volume`, `pan`; `offset`, `end`, `loop_mode`, `loop_start`,
  `loop_end`, `direction`; `ampeg_attack`, `ampeg_decay`, `ampeg_sustain`, `ampeg_release` as the zone
  envelope; `cutoff`, `resonance`, `fil_type`, `fil_keytrack`, `fileg_depth` as the zone filter;
  `seq_length` and `seq_position` as round-robin; `xfin_lovel`, `xfin_hivel`, `xfout_lovel`, `xfout_hivel`
  as the velocity crossfade (one width, the larger of the two); the `<group>` headers become zone groups
  (beyond 31 they share ids); `#define` variables. `#include` is not followed. An opcode that is not read
  is listed once for the file; regions that sound on release, built-in generators and sample formats the
  decoder does not read are left out.
- *SoundFont 2*: the first preset, its zones walked through their instruments: key and velocity ranges,
  root key, coarse and fine tune, attenuation, pan, start, end and loop offsets, loop mode, the volume
  envelope and the low-pass filter. Generators of the preset add to those of the instrument. Modulators, the
  hold stage, the modulation envelope, LFOs and ROM samples are not read; a stereo sample is two mono samples
  placed by their own pan.
- *Limits*: an SFZ file up to 8 MiB, a SoundFont up to 1 GiB, at most 4096 regions and 512 samples; the
  readers never panic on a damaged file (a fuzz target covers them).

### Behaviour (as built)

- **Pitch.** The playback ratio is 2^((key − root + transpose + `tune.semi` + pitch bend)/12 + (zone
  cents + `tune.fine`)/1200 + (LFO·`lfo.to_pitch` + CV·`cv.pitch_amount`)/12). The ratio is updated
  every 16 samples. A root-key note without modulation reads every frame of the asset bit for bit;
  an octave up reads every second frame. Assets are already at the session rate, so there is no rate
  conversion.
- **Interpolation.** 4-point, third-order Hermite. The four frames are clamped to the buffer, so a read never leaves it.
- **Position.** The playhead is a whole frame plus an `f64` fraction. It advances by the ratio with
  integer carries, so a loop wraps on the exact frame and nothing drifts.
- **Loops.** A forward loop plays `loop_start`..`loop_end` and wraps. A ping-pong loop plays
  `loop_start`..`loop_end − 1` forwards and backwards, each end frame once per turn. A loop only
  starts once the playhead reaches `loop_start`, so a run-in before it plays once. A loop of one
  frame holds that frame.
- **Crossfade.** For a forward loop with a crossfade of N frames, the last N frames before
  `loop_end` blend the tail with the audio one loop length earlier (just before `loop_start`) with
  equal-power gains, so the wrap has no step. Ping-pong loops ignore the crossfade.
- **Voices.** A note-on starts one voice per matching zone. Gate zones release on note-off. One-shot
  zones ignore note-off and play to `end` (with a loop they play until stolen or `AllOff`). `AllOff`
  releases every voice. With the loop off, the last frames before `end` fade out linearly to zero
  (the fade is the smaller of 64 source frames and 1.5 ms at the session rate, and never longer than
  the zone), so the voice is silent at `end` and then goes idle; this avoids a click when the sample
  does not end at zero. Looped zones have no end fade. Notes start at the sample offset of their
  event.
- **Voice stealing.** When every allowed voice is busy, the oldest started voice is stolen (a start
  counter, one count per zone started, orders the voices, so stealing is deterministic). It fades
  out linearly over 2 ms, then the new note starts. A note-off for a note still waiting for its
  voice cancels it (gate zones).
- **Level.** Voice gain = zone gain × amp envelope × (1 − `velocity.amp` × (1 − velocity)) ×
  tremolo, where tremolo is 1 − `lfo.to_amp` × (1 − LFO)/2. A mono sample goes through a
  constant-power pan (−3 dB at the centre). A stereo sample is balanced by the pan: unity at the
  centre, the far side falls as cos(|pan|·π/2). The sum times `master.level` (5 ms smoothing) passes
  through the soft limiter of the poly-synth (linear to ±2, below ±4 always).
- **Filter.** With `filter.enabled` at 0 (the default) the signal is not filtered at all. When on,
  each voice filters its left and right channels with 12 dB state-variable filters. Cutoff =
  `filter.cutoff` × 2^(`env_amount`·6·filter env + `key_track`·(key − 60)/12 + `lfo.to_cutoff`·LFO +
  `cv.cutoff_amount`·CV + 4·`filter.velocity`·(velocity − 1)), clamped to 20 Hz … 0.45 × sample
  rate, updated every 16 samples with the coefficient interpolated in between.
- **CV inputs (resonance, level, pan).** Each is applied only while its socket is cabled; with all
  of them open the output is bit for bit what it was before they existed. Every CV sample is
  sanitised, clamped to −1..+1 and multiplied by the signed trim and the fixed range of its target.
  - *Resonance:* per voice, the normalised resonance becomes clamp(`filter.resonance` +
    `filter.resonance_cv_trim`·CV, 0, 1) at the 16-sample control rate, the damping ramped in
    between. Only audible with `filter.enabled` on.
  - *Level:* the master gain is multiplied per sample by 10^(24·`master.level_cv_trim`·CV/20),
    before the soft limiter, for all voices. No extra smoothing.
  - *Pan:* per voice and per sample, the pan is the zone pan + `pan_cv_trim`·CV (clamped to ±1 by
    the pan law), through the usual law (constant power for a mono sample, balance for a stereo
    one).
- **No map or no matching zone:** silence. `reset` silences the voices and keeps the maps. There is no latency.
- **Map swaps.** The device holds the current map and at most one *draining* map, and never frees a
  map itself: `swap_samples` hands one back to the caller, which drops it off the audio thread.
  - A voice whose zone index exists in the new map, with a buffer that is the same `Arc`, moves to
    the new zone (it takes the zone's parameters and keeps its position). Every other voice keeps
    playing from the old map with a 5 ms fade-out; the old map becomes the draining map.
  - A second swap while voices still drain cuts those voices (no fade) and hands the draining map
    back. When no voice needs the old map and nothing is held as draining, the old map itself is
    handed back. When no voice needs it but a stale draining map is still held (all its voices
    ended), the stale one is handed back and the replaced map is kept as the draining map until the
    next swap. At most one map is returned per swap.
  - A note that waits for a steal fade survives a swap only if the new map has a zone at the same
    index that still matches it.
- **Voice count.** `voices` is the polyphony limit, changeable at any time; voices above a lowered
  limit fade out over 2 ms. All 64 voices are allocated when the device is created and prepared.
- **Idle.** With no voice active or waiting to start (a releasing voice, a voice fading out after a steal, a
  lowered voice limit or a map swap, and a note waiting for such a fade all count as active) and the master gain and
  the volume and expression gain on their targets, the sampler says it is quiescent and the engine leaves it
  uncalled while it gets no note, controller or parameter message and no new map. It only moves the LFO on, with the
  same phase steps and sample & hold draws as a processed silent batch (which does not evaluate the shape either), so
  the vibrato, the filter sweep and the tremolo of the next note start where they would have. A cable on the level
  CV does not keep it awake: a silent CV scales by exactly one. The default patch rests 113 batches (150 ms) after
  the last key is released. The audio is bit for bit the same.

---

## Drum machine: `atomik.drum-machine` (Instrument)

A 16-pad sample player. Like the sampler it plays a **sample map** installed by the app (not a
param). Pad *n* (1 to 16) sits on key 35 + *n* (36 to 51, GM). A pad's sound is the zones whose key
range is exactly its key (`key_lo == key_hi == pad key`); their velocity ranges make velocity layers
(overlapping ranges layer). Zones on other keys and notes on other keys are ignored. A hit with no
zone for its velocity does nothing (no choke, no retrigger). Source:
[crates/devices/src/drum_machine.rs](../crates/devices/src/drum_machine.rs), playback maths in
[crates/dsp/src/sample_read.rs](../crates/dsp/src/sample_read.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Note on, note off and all-notes-off |
| `out_l`, `out_r` | Audio | out | Main mix of every pad whose individual output is not cabled |
| `pad1_out_l`, `pad1_out_r` … `pad16_out_l`, `pad16_out_r` | Audio | out | Individual stereo output of pad *n* (sockets 3 to 34 in this order) |
| `level_cv_in` | CV | in | Level of all pads: `master.level_cv_trim` × 24 × CV decibels (socket 35). |
| `pitch_cv_in` | CV | in | Pitch of all pads: `pitch_cv_trim` × 24 × CV semitones (socket 36). |
| `pad1_gate_cv_in`, `pad1_gate_cv_out` … `pad16_gate_cv_in`, `pad16_gate_cv_out` | CV | in, out | Gate in (triggers pad *n*) and gate out (high while pad *n* is triggered); sockets 37 to 68, in, out per pad in this order. |
| `send1_l`, `send1_r`, `send2_l`, `send2_r` | Audio | out | The two shared send outputs: the sum of every pad times its `padN.send1` or `padN.send2`, after the pad's effects (sockets 69 to 72). Not limited, not scaled by `master.level`. |

### Params

`master.level` first, then eight params per pad *N* = 1 to 16 in this order, then
`master.level_cv_trim` and `pitch_cv_trim`, then six effect params per pad, then four module
params per pad (291 params; ids follow the order):

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `master.level` | −60 to 6 (−60 = silent) | −6 | dB | dB | no |
| `padN.level` | −60 to 6 (−60 = silent) | 0 | dB | dB | no |
| `padN.pan` | −1 to 1 | 0 | none | Linear | no |
| `padN.tune` | −24 to 24 | 0 | semitones | Linear | yes |
| `padN.fine` | −100 to 100 | 0 | cents | Linear | no |
| `padN.decay` | 5 to 10 000 | 500 | ms | Exp | no |
| `padN.mode` | 0–1: gate, one-shot | 1 (one-shot) | choice | Linear | yes |
| `padN.choke` | 0 to 4 (0 = none) | 0 | none | Linear | yes |
| `padN.velocity` | 0 to 1 | 0.7 | percent | Linear | no |
| `master.level_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `pitch_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `padN.tone` | −1 to 1 | 0 | none | Linear | no |
| `padN.lowcut` | 20 to 2000 (20 = off) | 20 | Hz | Exp | no |
| `padN.highcut` | 500 to 20000 (20000 = off) | 20000 | Hz | Exp | no |
| `padN.drive` | 0 to 1 | 0 | percent | Linear | no |
| `padN.send1` | 0 to 1 | 0 | percent | Linear | no |
| `padN.send2` | 0 to 1 | 0 | percent | Linear | no |
| `padN.module` | 0–6: sample, kick, snare, hat, tom, tone, noise | 0 (sample) | choice | Linear | yes |
| `padN.body` | 0 to 1 | 0.5 | percent | Linear | no |
| `padN.snap` | 0 to 1 | 0.5 | percent | Linear | no |
| `padN.sweep` | 0 to 1 | 0.5 | percent | Linear | no |

### Behaviour (as built)

- **Synthesised pads.** With `padN.module` on anything but *sample* a pad plays a small synthesis
  voice instead of its zones; it needs no sample map. The voice shares the 32 voices, the envelope
  (`padN.decay`, `padN.mode`), choke groups, retrigger, stealing, level, pan, velocity, the CV
  inputs, the individual outputs and the effect chain with the sample pads, and `padN.tune`,
  `padN.fine` and the master tune move its pitch. The base pitches are fixed: kick 52 Hz, tom 110 Hz,
  tone middle C; the snare and hat are banks of resonant modes (three around 190 Hz, six from
  2.4 kHz) excited by a short noise burst, and the snare and hat add band-passed and high-passed
  noise. The three knobs mean, per module:

  | Module | `padN.body` | `padN.snap` | `padN.sweep` |
  |---|---|---|---|
  | kick | saturation of the sine | click | depth of the pitch fall |
  | snare | level of the shell | level of the noise | unused |
  | hat | level of the metallic modes | level of the high noise | unused |
  | tom | level of the second partial | click | depth of the pitch fall |
  | tone | upper partials | click | depth of the pitch fall |
  | noise | filter cutoff | filter resonance | depth of the cutoff fall |

  The sines and the noise filter follow tune and the pitch CV live; the resonant modes take the
  tune at the hit. The noise of a hit is seeded from the voice start counter, so a render is the
  same bit for bit every time. A pad left on *sample* renders exactly as it did before the modules
  existed. The pad label on the rack panel shows the module name in place of the sample file name.

- **Pad zones.** `swap_samples` scans the map once and keeps, per pad, the indices of its first 8
  zones in map order in fixed arrays (no allocation). Zones past the eighth of a pad are never
  played.
- **Voices.** 32 voices, all preallocated, not a param. A hit starts one voice per matching zone.
  When none is free, the oldest started voice is stolen (a voice that is already fading out for a
  choke or retrigger goes first): it fades out linearly over 2 ms, then the new hit starts. A start
  counter orders the voices, so stealing is deterministic.
- **Envelope.** Every voice has a 0.5 ms linear attack (click protection). *Gate* mode holds at 1
  while the key is down; note-off starts the decay. *One-shot* mode starts the decay right after the
  attack and ignores note-off. The decay is exponential, 10^(−3·t/`decay`), so it is −60 dB after
  `padN.decay` ms; the voice goes idle at −80 dB. `padN.mode` decides: the zone's own trigger mode
  is ignored. A looped zone loops while held (gate) or until the decay ends. Without a loop the
  sample plays to `end` with the sampler's end fade (64 frames or 1.5 ms) and the voice goes idle.
  The mode is read at the hit; level, pan, tune, fine, decay and choke are read live (no smoothing,
  they change at the next event or batch boundary).
- **Reverse.** A zone with `reverse` plays backwards (`end − 1` down to `start`, no loop, the end
  fade is at `start`), exactly as in the sampler.
- **Pitch.** Ratio 2^((pad key − root + zone transpose + `padN.tune` + (`padN.fine` + zone
  cents)/100)/12): unity when the zone root is the pad key. Cubic Hermite read with the shared
  playhead (zone start/end and loops as in the sampler).
- **Level and pan.** Voice gain = envelope × 10^(`padN.level`/20) × zone gain × (1 − `padN.velocity`
  × (1 − velocity)). Pan is `padN.pan` plus the zone pan, clamped: constant power for a mono sample
  (−3 dB at the centre), balance for a stereo sample (unity at the centre).
- **CV input (level, global).** Applied only while `level_cv_in` is cabled; with every new CV socket
  open the output is bit for bit what it was before. The CV is sanitised, clamped to −1..+1 and
  multiplied by `master.level_cv_trim` and 24 dB: the gain of every voice is multiplied per sample
  by 10^(24·trim·CV/20). It acts on all pads and on their individual outputs, before the main mix's
  `master.level` and soft limiter. No extra smoothing; a negative trim inverts.
- **CV input (pitch, global).** Applied only while `pitch_cv_in` is cabled. The batch mean of the CV
  (sanitised, clamped to −1..+1) times `pitch_cv_trim` and 24 semitones is the target offset; the
  playback ratio of every voice is multiplied by 2^(offset/12), and the offset glides linearly from
  the previous batch's target over the 64 samples of the batch (no zipper noise; the first batch
  after a (re)connect starts at its target). It acts on **voices that are already sounding** as well
  as on new hits (so a pitch envelope or LFO bends a ringing drum), on all pads, on top of
  `padN.tune` and `padN.fine`. A negative trim inverts.
- **Gate in (per pad).** `padN_gate_cv_in` is read sample by sample. A rise through 0.5 (above 0.5
  is high) triggers the pad exactly like a note-on on its key at that sample, with velocity
  `(gate − 0.5) × 2` clamped to 0..1 (so a plain 1.0 gate is full velocity, 0.75 is half velocity).
  The fall to 0.5 or below is the note-off: it only matters for a pad in *gate* mode (it starts the
  decay); a one-shot pad ignores it as it ignores a note-off. Each rise is a new hit (retriggering
  the pad). A gate that is high when the cable is pulled counts as the fall. Gate in and notes can
  be used together.
- **Gate out (per pad).** `padN_gate_cv_out` is 0 while the pad is released and `0.5 + velocity/2`
  (0.504 at least, 1.0 at velocity 1) from every trigger of the pad, whether it came from a note,
  from the step sequencer or from its own gate in, until the matching note-off or the falling
  gate-in edge, sample accurate. The encoding is the inverse of gate in, so a gate out can be cabled
  straight to another pad's (or any device's) gate in and keeps the velocity, and the level is above
  0.5 so every gate consumer sees it as high. The length is the note's length, also for a one-shot
  pad that ignores the note-off for its sound; the gate does not follow how long the sample rings. A
  hit with no zone for its velocity, or without a map, still raises the gate. All-notes-off and
  `reset` lower every gate; a source that never sends a note-off keeps the gate high until then. The
  step sequencer's own `gate_cv_out` is 1.0/0.0 with the velocity on a separate CV; the drum machine
  has no separate velocity CV, hence the combined encoding.
- **Front panel.** Seven rack units. The 4x4 pad grid takes the whole width and height the knob
  columns leave it (pad 1 bottom left, 16 top right). A pad with samples is lit in the accent
  colour and shows its sample's file name (without the extension) on up to two lines, with the pad
  number small in a corner; an empty pad is dark and says "empty". The selected pad has an accent
  outline, and a file dragged over a pad lights that pad. A pad also flashes when it plays, whatever
  sent the note (a harder hit flashes brighter, and it fades out in a quarter of a second): the device
  publishes a hit counter and the last velocity of each pad as display values, 32 in all, and counts
  only hits that start a sound. Under the grid a readout shows the
  selected pad, its note and its file name, beside the EDIT, SAMPLE and TO CH buttons. The 18 knobs
  of the selected pad and the master level run down two columns at the right. A pad on a synthesised
  module shows the module name in place of the file name.
- **Back panel.** The panel is eight rack units tall: the notes input and main outputs, a CV section with the two
  global jacks each next to its trim knob, and one section per pad with its four jacks (out L, out
  R, gate in, gate out).
- **Choke and retrigger.** A hit on a pad in choke group *g* (1 to 4) fades every sounding voice of
  the other pads in group *g* to zero over 2 ms and cancels their pending hits. A hit also
  retriggers its own pad: its previous voices fade over 2 ms while the new ones start at once. Group
  0 chokes nothing and is never choked. All-notes-off fades every voice over 2 ms.
- **Outputs.** A pad whose `padN_out_l` or `padN_out_r` is connected writes both channels only to
  its individual pair and leaves the main mix; the other pads are in `out_l`/`out_r`. `master.level`
  and the soft limiter of the poly-synth apply to the main mix only. Individual outputs are neither
  scaled nor limited (non-finite values become 0).
- **Pad effects.** A pad with an effect or a send set runs its voices through, in order, a 12
  dB/oct low cut (`padN.lowcut`), a 12 dB/oct high cut (`padN.highcut`), a tilt around 1 kHz of
  up to ±6 dB (`padN.tone`, positive brightens) and a level-compensated soft-clip drive of up to
  30 dB (`padN.drive`). A stage at its default is skipped, so a pad with every effect at its
  default is not touched and the device renders as it did before the effects existed. The
  processed pair goes to the pad's individual outputs when they are cabled, else into the main
  mix, and, times `padN.send1` and `padN.send2`, into the shared send outputs. The filters use
  deterministic coefficients; their state is cleared by `reset`.
- **Map swaps.** Exactly as the sampler (see above): the device holds the current and at most one
  draining map and hands one back per swap. A voice whose zone index exists in the new map with a
  pointer-equal buffer moves to that zone (it keeps its pad and position and adopts the zone's
  start/end/loop/gain/root, so it keeps playing the same buffer even if the pad's zone list
  changed); other voices drain with a 5 ms fade; a second swap cuts voices that still drain. A
  pending hit survives only if the new map has a zone of its pad at the same index that still
  matches its velocity.
- **No map or no matching zone:** silence. `reset` silences the voices and keeps the maps.

---

## Loop slicer: `atomik.loop-slicer` (Instrument)

Plays the slices of one loop from keys. Like the sampler it plays a **sample map** installed by the
app (not a param). Slice *n* (1 to 64) sits on key 23 + *n* (C1 = 24 up to 87). A slice is a zone
with `key_lo == key_hi == its key`; its `start..end` is the slice, and its gain, pan, transpose,
tune and **reverse** are the per-slice settings. Zones on other keys and notes on other keys are
ignored; with several zones on one key the first in map order is the slice. A note on a key without
a slice does nothing. Source:
[crates/devices/src/loop_slicer.rs](../crates/devices/src/loop_slicer.rs), playback maths in
[crates/dsp/src/sample_read.rs](../crates/dsp/src/sample_read.rs). The transient detector that
proposes slice points is [crates/dsp/src/onset.rs](../crates/dsp/src/onset.rs)
(`atomik_dsp::onset::detect_onsets`).

### Sockets

| Key | Name | Kind | Direction |
|---|---|---|---|
| `notes_in` | Notes in | Notes | in |
| `pitch_cv_in` | Pitch CV | CV | in |
| `cutoff_cv_in` | Cutoff CV | CV | in |
| `level_cv_in` | Level CV | CV | in |
| `out_l` | Out L | Audio | out |
| `out_r` | Out R | Audio | out |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `master.level` | −60 to 6 | −6 | dB | dB | no |
| `voices` | 1 to 16 | 16 | none | Linear | yes |
| `tune.semi` | −24 to 24 | 0 | semitones | Linear | yes |
| `env.attack` | 0.5 to 50 | 0.5 | ms | Exp | no |
| `env.decay` | 5 to 10000 | 2000 | ms | Exp | no |
| `env.mode` | 0 to 1 | 1 | gate / one-shot | Linear | yes |
| `velocity.amp` | 0 to 1 | 0.5 | percent | Linear | no |
| `loop.beats` | 1 to 64 | 4 | none | Linear | yes |
| `cv.pitch_amount` | 0 to 24 | 12 | semitones | Linear | no |
| `filter.cutoff` | 20 to 20 000 | 20 000 | Hz | Exp | no |
| `filter.cutoff_cv_trim` | −1 to 1 | 1 | none | Linear | no |
| `master.level_cv_trim` | −1 to 1 | 1 | none | Linear | no |

### Behaviour (as built)

- **Voices.** 16 voices, all preallocated; `voices` limits how many may sound (voices above a
  lowered limit fade over 2 ms). One hit starts one voice. When none is free, the oldest started
  voice is stolen (one already fading out goes first): it fades out linearly over 2 ms, then the new
  hit starts. A start counter orders the voices, so stealing is deterministic.
- **Retrigger.** A new hit of a slice fades its previous voices over 2 ms (and cancels their pending
  hits) while the new voice starts at once. Different slices overlap. All-notes-off fades every
  voice over 2 ms.
- **Envelope.** A linear attack of `env.attack` ms, then in *gate* mode the amp holds at 1 while the
  key is down and note-off starts the exponential decay; in *one-shot* mode (the default) the decay
  starts right after the attack and note-off is ignored. The decay is 10^(−3·t/`env.decay`), −60 dB
  after `env.decay` ms; the voice goes idle at −80 dB. The zone's trigger and loop fields are
  ignored: a slice plays once. The mode is read at the hit; `env.decay` is read live.
- **End of slice.** The sampler's end fade (64 frames or 1.5 ms) is at `end`, or at `start` for a
  reversed slice, then the voice goes idle.
- **Reverse.** A reversed slice plays from `end − 1` down to `start` (see the sampler's Zones section).
- **Pitch.** Ratio 2^((key − root + transpose + `tune.semi`)/12 + zone cents/1200 +
  CV·`cv.pitch_amount`/12), CV clamped to ±1 and updated every 16 samples. Slices normally have
  their key as root: unity ratio, so a slice is reproduced bit for bit once the attack is over.
- **Level and pan.** Voice gain = envelope × zone gain × (1 − `velocity.amp` × (1 − velocity)). A
  mono loop goes through a constant-power pan by the zone pan (−3 dB at the centre), a stereo loop
  is balanced (unity at the centre). The sum times `master.level` (5 ms smoothing) passes through
  the soft limiter of the poly-synth.
- **Filter and CV inputs (cutoff, level).** The slicer had no filter; it now has one global 12 dB
  low-pass (Butterworth, Q = 1/√2) over the summed voices, placed before `master.level`. It is
  engaged only while `cutoff_cv_in` is cabled or `filter.cutoff` is below its maximum of 20 kHz;
  otherwise the signal is not touched, so a patch that does not use either is bit for bit what it
  was before. Each CV is sanitised, clamped to −1..+1 and multiplied by the signed trim and the
  fixed range of its target.
  - *Cutoff:* `filter.cutoff` × 2^(4·`filter.cutoff_cv_trim`·CV), clamped to 20 Hz … 0.45 × sample
    rate, updated every 16 samples with the coefficient ramped in between. It acts on all voices
    together, not per voice.
  - *Level:* the master gain is multiplied per sample by 10^(24·`master.level_cv_trim`·CV/20),
    before the soft limiter. No extra smoothing.
- **`loop.beats`** is stored but unused by the audio; the app and the editor use it for grid slicing
  and for writing the loop as a note clip.
- **Map swaps.** Exactly as the sampler and the drum machine; a pending hit survives only if the new
  map has a slice zone of its key at the same index that still matches its velocity.
- **No map or no matching zone:** silence. `reset` silences the voices and keeps the maps.

---

## Step sequencer: `atomik.step-sequencer` (Utility, "Players")

A transport-synced, monophonic pattern player. Like the sampler it plays data installed by the app
(not params): the **pattern data** (`StepSeqData`, up to 8 patterns of 1 to 64 steps, each with a
resolution 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32 or 1/32T, a swing of 0 to 75 % and, per step, on/off,
key, velocity 1 to 127, gate 1 to 100 % of the step, probability 0 to 100 % and tie). It is
registered with `register_with_player_data`. Sources:
[crates/devices/src/step_sequencer.rs](../crates/devices/src/step_sequencer.rs), shared clock in
[crates/devices/src/note_clock.rs](../crates/devices/src/note_clock.rs).

### Sockets

| Key | Kind | Direction | Notes |
|---|---|---|---|
| `notes_in` | Notes | in | Held keys transpose the pattern when `follow` is on; `AllOff` closes the sounding note |
| `notes_out` | Notes | out | On and Off at sample-accurate offsets |
| `gate_cv_out` | CV | out | 1 while a note sounds (a tie keeps it high), else 0 |
| `pitch_cv_out` | CV | out | (key − 60) / 24 clamped to ±1, held after the note; with `cv.pitch_amount` 24 it is exact semitones |
| `velocity_cv_out` | CV | out | velocity / 127, held |
| `trig_cv_out` | CV | out | A 1 ms pulse at every played step start (ties retrigger it too) |

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `pattern` | 1 to 8 | 1 | none | Linear | yes |
| `pattern.switch` | 0–1: now, at-end | 1 (at-end) | choice | Linear | yes |
| `transpose` | −24 to 24 | 0 | semitones | Linear | yes |
| `follow` | 0–1: off, transpose | 0 (off) | choice | Linear | yes |
| `probability.amount` | 0 to 1 | 1 | percent | Linear | no |
| `random.seed` | 0 to 999 | 0 | none | Linear | yes |
| `mute` | 0 to 1 | 0 | toggle | Linear | yes |
| `velocity.scale` | 0 to 2 | 1 | none | Linear | no |
| `gate.scale` | 0.25 to 2 | 1 | none | Linear | no |
| `bypass` | 0 or 1 (see [Player bypass](#player-bypass)) | 0 | toggle | Linear | yes |
| `step.offset` | 0 to 63 (steps) | 0 | none | Linear | yes |

### Behaviour (as built)

- **Position.** The device reads the musical position from the engine (`TimeInfo.tick`,
  `ticks_per_frame`, `loop_wrap`) and derives the step every batch: step *k* = floor(tick / *s*)
  with *s* the step length in ticks (1/4 = 15 360, 1/8 = 7 680, 1/8T = 5 120, 1/16 = 3 840, 1/16T =
  2 560, 1/32 = 1 920, 1/32T = 1 280). Step *k* starts at *k*·*s* plus, for odd *k*, the swing shift
  (swing·*s* + 100) / 200 ticks (integer division). The pattern step is *k* mod length, so a loop
  whose length is a multiple of the pattern repeats it in phase and a locate lands on the step a
  continuous run would have reached. Without a song the transport always plays.
- **Step offset.** `step.offset` (0 to 63, 0 by default) is added to *k* before the modulo: the pattern is
  rotated, and with a pattern that starts on a bar line an offset of *n* plays step *n* first. The timing,
  the swing and the probability hash stay those of *k*. An `at-end` pattern switch is adopted where *k* +
  offset is a multiple of the pattern length. A pattern clip of the arrangement sets it for the time the
  clip plays (the clip inspector's PATTERN OFFSET); with 0 everywhere nothing changes.
- **Frames.** A step is due at the first frame ceil((start − batch tick) / ticks per frame); a value
  within 1e-6 frame above an integer counts as that integer (the f64 tick accumulates noise).
  Arithmetic is f64 `+ − × ÷`, `floor`, `ceil` only: bit-identical on every platform and independent
  of the host block size.
- **Notes.** One note per step: On at the step start, Off at start + max(1, floor(*s* × gate% /
  100)), never past the next step's start; 100 % ends exactly at the next step (legato, the Off goes
  before the next On at the same frame). `gate.scale` scales the step's gate (result clamped to the
  step); `velocity.scale` scales the velocity (rounded, clamped to 1…127); `transpose` and the
  `follow` offset (held key on `notes_in` − 60, the most recent key wins, none = 0) shift the key
  (clamped to 0…127).
- **Tie.** A tied step holds its note into the next step: the same key continues without On or Off
  (the trig still fires), a different key emits the new On before the old Off at the same frame
  (legato), and a next step that does not play (off, probability, mute, no data) ends the note at
  that step's start. A tied step ignores `gate.scale`.
- **Probability.** A step plays when hash64(seed ⊕ `random.seed`, global step number, slot 0) maps
  below prob × `probability.amount`: 0 % never, 100 % × 1 always. No running RNG, so a bounce, a
  live run, a locate and a second loop pass agree.
- **Patterns.** `pattern` selects the playing pattern. `at-end` adopts a change at the start of the
  next pass (global step a multiple of the playing pattern's length) and, when stopped or after a
  jump, at once; `now` adopts it at the next batch. A pattern with another resolution or swing
  re-grids the clock at that point.
- **Note safety.** The sounding note is closed (Off at the first frame, or at the wrap offset) on
  stop, locate, loop wrap, `mute` and `AllOff`; a `reset` makes the next batch start with an
  `AllOff` if a note was sounding. A pattern-data swap never touches a sounding note (its end is
  already scheduled). A tempo change inside a batch is not a jump: the jump test accepts a tick that
  differs from the prediction by up to 64 × |ticks-per-frame change|.
- **No data:** nothing plays (the clock still runs). **Meter values:** pattern index (0-based), step
  index of the last started step, 1 while the transport runs.

---

## Arpeggiator: `atomik.arpeggiator` (Utility, "Players")

Turns the held keys on `notes_in` into a tempo-synced figure on `notes_out`. No pattern data.
Source: [crates/devices/src/arpeggiator.rs](../crates/devices/src/arpeggiator.rs).

### Sockets

The same six as the step sequencer, in the same order: `notes_in`, `notes_out`, `gate_cv_out`,
`pitch_cv_out`, `velocity_cv_out`, `trig_cv_out`.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `mode` | 0–5: up, down, up-down, random, as-played, chord | 0 (up) | choice | Linear | yes |
| `rate` | 0–6: 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/32T | 3 (1/16) | choice | Linear | yes |
| `octaves` | 1 to 4 | 1 | none | Linear | yes |
| `gate` | 5 to 100 (percent of the step, 100 = legato) | 80 | none | Linear | no |
| `swing` | 0 to 75 (percent) | 0 | none | Linear | no |
| `hold` | 0 to 1 | 0 | toggle | Linear | yes |
| `velocity.mode` | 0–1: input, fixed | 0 (input) | choice | Linear | yes |
| `velocity.fixed` | 1 to 127 | 100 | none | Linear | yes |
| `run` | 0–1: transport, always | 1 (always) | choice | Linear | yes |
| `random.seed` | 0 to 999 | 0 | none | Linear | yes |
| `bypass` | 0 or 1 (see [Player bypass](#player-bypass)) | 0 | toggle | Linear | yes |
| `pattern.on` | 0 or 1 (play the step pattern) | 0 | toggle | Linear | yes |
| `step.1` to `step.16` | 0–3: rest, on, tie, accent | 1 (on) | choice | Linear | yes |
| `insert` | 0–3: off, low, high, low+oct | 0 | choice | Linear | yes |
| `rate.mode` | 0–1: synced, free | 0 | choice | Linear | yes |
| `rate.hz` | 0.25 to 32 (steps per second in free mode) | 8 | none | Linear | no |
| `shift` | −24 to 24 (semitones, folded by octaves into 0..127) | 0 | none | Linear | yes |
| `input.low` | 0 to 127 | 0 | none | Linear | yes |
| `input.high` | 0 to 127 | 127 | none | Linear | yes |
| `repeat` | 1 to 4 (times each note of the figure plays) | 1 | none | Linear | yes |
| `source` | 0-2: held, song chord, held + song chord | 0 (held) | choice | Linear | yes |
| `chord.octave` | 0-3: C2, C3, C4, C5 (the song chord, `gate.keys` off) | 1 (C3) | choice | Linear | yes |
| `gate.keys` | 0 or 1 (with a song chord source, run only while a key is held) | 1 | toggle | Linear | yes |

**Step pattern.** With `pattern.on` the global step number modulo 16 picks one of the sixteen
`step.N` values: a rest is silent, a tie extends the note before it to the end of the tie, an accent
plays at full velocity; rests and ties do not advance the figure. **Insert** plays the lowest key,
the highest key or the lowest key an octave up between every two notes of the figure (chord mode
takes no inserts). **Free rate** makes a step 1 / `rate.hz` seconds at the current tempo (rounded to
ticks). **Input range:** keys outside `input.low` to `input.high` are not arpeggiated but passed to
`notes_out` as played (their Off follows; `AllOff`, bypass and a `reset` close them).

### Behaviour (as built)

- **Order.** The held set is sorted by key for up, down, up-down and random and kept in press order
  for as-played. `octaves` stacks transposed copies (key + 12 × octave; a key above 127 is folded
  down by octaves). Up-down does not repeat its end points (set of 3 keys: 60 64 67 64 60 64 …).
  Random draws a uniform index of the pooled notes with hash64(seed ⊕ `random.seed`, global step
  number, slot 1). Chord plays the whole held set at every step, shifted by one octave per step
  cycling through `octaves`.
- **Time.** Same grid, integer tick rule and swing as the step sequencer. A key pressed mid-step
  waits for the next step boundary (a key at the boundary frame counts). The cycle restarts from its
  first note when the set goes from empty to non-empty (or is replaced by a fresh hold set).
- **Gate.** Off at start + max(1, floor(*s* × `gate`% / 100)), never past the next step; 100 % ends
  exactly at the next step. Releasing a key does not cut a sounding note: its scheduled end closes
  it.
- **Hold.** Released keys stay in the set; the next press after every physical key is up starts a
  fresh set; turning `hold` off drops the latched keys that are not held.
- **Run.** With `always` and the transport stopped the arpeggiator uses an internal clock that
  advances at the current tempo from the last playhead tick; `transport` is silent while stopped
  (sounding notes are closed). Starting or stopping the transport changes the clock source, which
  counts as a jump (notes closed, no hang).
- **Velocity.** The key's input velocity, or `velocity.fixed` / 127. **CV outs** as the sequencer
  (pitch CV of the last note of a step).
- **Note safety.** Notes are closed on a jump (locate, loop wrap, start or stop), `AllOff` (which
  also clears the set); the pending-off table (64 notes) closes the oldest note if a chord overflows
  it; a `reset` leaves an `AllOff` for the next batch.
- **Meter values:** the held key count, then the next 8 keys it will play (0 = none; in chord mode
  the lowest key of the chord).
- **Song chords.** `source` song chord arpeggiates the chord of the song's chord lane at each step
  (a slash chord's bass first, below the root), from the octave of the lowest held key, or from
  `chord.octave` when `gate.keys` is off. With `gate.keys` on the figure runs only while a key is
  held (the held keys give the register and the velocity); off, it runs whenever the transport plays
  over a chord, with no key needed. `held + song chord` moves each held key to the nearest chord tone
  (ties down). A step with no chord plays the held keys as they are. The set is read at every step:
  a chord change takes effect at the next step without restarting the figure, and a change on a step
  boundary plays the new chord on that step. The panel shows a **SONG** tag with the chord at the
  playhead while it follows the lane.

## How harmony reaches the devices

The song key, the key changes and the chord lane are compiled with the song into a sorted, shared
harmony that the engine swaps with the song (a harmony edit reaches the engine with the next song
swap, like any song edit). Every batch, the player hands each device the key and the chord at each
frame of the batch where one of them changes (`ProcessContext::harmony`, a fixed-size copy inside
the batch's time info, at most eight changes per batch). A change lands on the frame where a note of
the same tick is emitted, so a note and the chord starting under it agree. With the transport
stopped the batch holds the harmony at the playhead (what the arpeggiator's internal clock reads).
Nothing allocates or locks, and a bounce sees exactly the same harmony at every block size and
worker count. A song without key and chords gives devices no harmony at all. See
[DECISIONS AB](DECISIONS.md#ab-the-song-harmony-reaches-devices-compiled-with-the-song-looked-up-per-batch).

### Song scales

The song also holds up to 16 **named scales**: a name and a set of the twelve pitch classes, saved in
the song (the optional `"scales"` field, ignorable like the key and the chords) and edited in the
scale picker that the NEW and EDIT buttons of a CV Quantizer panel open. They are part of the harmony,
so an edit is one undo step and reaches
the engine with the next song swap. They do not change along the song, so every batch carries the
whole table (`HarmonyNow::scale_mask(id)`, a fixed array: nothing allocates). The CV Quantizer picks
one with `scale.source` named and `scale.id`; any number of quantizers can name the same scale and
all follow its edits. A device saves the scale's id, so a rename keeps every link; a scale that was
deleted leaves a quantizer on its own scale.

## Note Filter: `atomik.note-filter` (Utility, "Players")

Transposes and filters the notes of `notes_in` onto `notes_out`: one stateless per-event map.
Source: [crates/devices/src/note_filter.rs](../crates/devices/src/note_filter.rs).

### Sockets

`notes_in` (id 0, input) and `notes_out` (id 1, output). No CV sockets, no pattern data.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `transpose` | -48 to 48 | 0 | semitones | Linear | yes |
| `octave` | -4 to 4 | 0 | octaves | Linear | yes |
| `key.low` | 0 to 127 | 0 | none | Linear | yes |
| `key.high` | 0 to 127 | 127 | none | Linear | yes |
| `key.mode` | 0-2: inside, outside, fold | 0 (inside) | choice | Linear | yes |
| `velocity.low` | 1 to 127 | 1 | none | Linear | yes |
| `velocity.high` | 1 to 127 | 127 | none | Linear | yes |
| `velocity.scale` | 0 to 2 (shown 0 to 200 %) | 1 | percent | Linear | no |
| `velocity.offset` | -127 to 127 | 0 | none | Linear | yes |
| `velocity.curve` | -1 to 1 | 0 | none | Linear | no |
| `velocity.fixed` | 0 to 127 (0 = off) | 0 | none | Linear | yes |
| `pass.bend` | 0 or 1 | 1 | toggle | Linear | yes |
| `pass.cc` | 0 or 1 | 1 | toggle | Linear | yes |
| `pass.pressure` | 0 or 1 | 1 | toggle | Linear | yes |
| `bypass` | 0 or 1 | 0 | toggle | Linear | yes |
| `length.mode` | 0–1: input, fixed | 0 (input) | choice | Linear | yes |
| `length.ms` | 1 to 5000 | 250 | none | Linear | no |
| `poly.limit` | 0 to 16 (0 = no limit) | 0 | none | Linear | yes |
| `poly.mode` | 0–1: steal oldest, ignore new | 0 | choice | Linear | yes |
| `hold` | 0 or 1 | 0 | toggle | Linear | yes |

**Shaping stage** (after the key map; off by default, then every event passes unchanged). With
`length.mode` fixed a note ends `length.ms` after its start whatever the input key does (the input
Off is ignored; pressing the key again restarts it). With a polyphony limit the next note either
closes the oldest sounding note or is dropped with its Off. `hold` keeps notes until it is turned
off: an Off only latches the key, `AllOff` and a `reset` release everything, and a latched key
pressed again is retriggered. The lengths run on a device frame clock, so a bounce is a pure
function of the batch sequence; the table holds one slot per key and cannot overflow.

`key.low` and `key.high` swap their roles when `key.low` is the larger, and so do the two velocity limits.

### Behaviour

- **Order of the stages.** Event filter, key range, velocity range, transpose, velocity shaping, output range.
- **Key range** tests the *input* key. `inside` passes `key.low..=key.high`, `outside` passes every
  other key, `fold` passes every key and folds the *output* key by octaves into the range (a range
  narrower than an octave drops the keys that no octave lands in).
- **Transpose** adds `transpose + 12 * octave` semitones to the key. A result outside 0..=127 is
  **dropped**, not clamped, because clamping would merge keys. The Off of a dropped note is dropped
  with it.
- **Velocity range** tests the input velocity on the 1..=127 scale; notes outside it, and their Offs, vanish.
- **Velocity shaping.** With `curve`, `scale`, `offset` and `fixed` at their defaults the velocity
  passes unchanged (no rounding to a MIDI step). Otherwise `v` in 0..1 goes through
  `f = v / (v + (1 - v) * e)` with `e = 2^(-2 * curve)` (a positive curve lifts soft notes), then
  `round(127 * f * scale + offset)` clamped to 1..=127; `velocity.fixed` above 0 replaces the
  result.
- **Other events.** Pitch bend, controllers and channel pressure pass unless `pass.bend`, `pass.cc`
  or `pass.pressure` is off (which also covers polyphonic pressure). Polyphonic pressure and
  per-note expressions follow the *output* key of their input key and are dropped when that key is
  not sounding. Offsets are kept.
- **Param changes while keys are held** never leave a stuck or doubled note: the device remembers
  which key each input key sent, so the Off releases the pitch the On used, whatever `transpose` is
  now. Two input keys that land on one output key retrigger it and only the last Off closes it. The
  new values apply to the next On.
- **Note safety.** `AllOff` closes everything and passes on. A `reset` that finds a note sounding
  leaves an `AllOff` for the next batch. When more events arrive than the output buffer holds, an On
  is dropped before an Off ever is.
- **Bypass.** The common [player bypass](#player-bypass).
- **Starting points.** *Octave up* (`octave` 1), *Kick only* (`key.low` and `key.high` 36), *Soft
  layer* (`velocity.high` 80), *Velocity flatten* (`velocity.fixed` 100).

---

## Key & Chord: `atomik.key-chord` (Utility, "Players")

Locks the notes of `notes_in` to a scale and plays chords from single notes onto `notes_out`: one
stateless per-event map. Source:
[crates/devices/src/key_chord.rs](../crates/devices/src/key_chord.rs).

### Sockets

`notes_in` (id 0, input) and `notes_out` (id 1, output). No CV sockets, no pattern data.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `scale.root` | 0-11: C, C#, D, D#, E, F, F#, G, G#, A, A#, B | 0 (C) | choice | Linear | yes |
| `scale.kind` | 0-15, the scale kinds in the piano roll's order (Chromatic, Major, Natural Minor, Harmonic Minor, Melodic Minor, Dorian, Phrygian, Lydian, Mixolydian, Locrian, Major Pentatonic, Minor Pentatonic, Blues, Whole Tone, Phrygian Dominant, Hungarian Minor) | 1 (Major) | choice | Linear | yes |
| `scale.mode` | 0-2: off, snap, filter | 1 (snap) | choice | Linear | yes |
| `scale.snap` | 0-2: nearest, up, down | 0 (nearest) | choice | Linear | yes |
| `chord` | 0-24: Off, Triad, 7th, 9th (diatonic), then the 21 chord kinds of the piano roll's chord menu (Major, Minor, Diminished, Augmented, Sus2, Sus4, 6, m6, 7, maj7, m7, m7b5, dim7, 9, maj9, m9, add9, 11, 13, Power (5), Octave) | 0 (Off) | choice | Linear | yes |
| `chord.inversion` | 0 to 3 | 0 | none | Linear | yes |
| `chord.voicing` | 0-3: close, open, drop-2, bass | 0 (close) | choice | Linear | yes |
| `chord.octave` | -2 to 2 | 0 | octaves | Linear | yes |
| `chord.velocity` | 0 to 1 (shown 0 to 100 %) | 1 | percent | Linear | no |
| `bypass` | 0 or 1 | 0 | toggle | Linear | yes |
| `scale.custom` | 0 or 1 (use the twelve toggles below instead of `scale.kind`) | 0 | toggle | Linear | yes |
| `scale.note.0` to `scale.note.11` | 0 or 1 (pitch classes C to B) | 1 for C D E F G A B (C major) | toggle | Linear | yes |
| `chord.alter` | 0–5: off, major 3rd, minor 3rd, sus4, flat 5, sharp 5 | 0 | choice | Linear | yes |
| `chord.notes` | 0 to 5 (0 = the whole chord, else the lowest *n* notes) | 0 | none | Linear | yes |
| `scale.source` | 0-1: device, song (the song key at the note) | 0 (device) | choice | Linear | yes |
| `chord.source` | 0-1: device, song chord (the chord lane) | 0 (device) | choice | Linear | yes |
| `chord.follow` | 0-1: stamp, snap (with `chord.source` song chord) | 0 (stamp) | choice | Linear | yes |
| `chord.retrigger` | 0 or 1 (re-voice held keys at a change of the song key or chord) | 1 | toggle | Linear | yes |

A custom scale with no note switched on restricts nothing; diatonic chords on a custom scale stack
the major shapes like on the chromatic scale. `chord.alter` moves the chord's third or fifth by
semitones before voicing (a chord without that interval is unchanged).

The choice labels are the labels of `atomik_core::theory` (`ScaleKind::label`,
`DiatonicSize::label`, `ChordKind::label`); a test pins them equal, so the device, the piano roll
and the panel read the same scales and chords.

### Behaviour

- **Order of the stages.** Scale, chord, voicing, octave shift.
- **Scale.** `off` leaves the key alone. `snap` moves it into the scale: `nearest` takes the nearest
  in-scale key and ties go **down** (the piano roll's rule), `up` and `down` take the first in-scale
  key at or above or below it, and fall back to the other side when the range ends first (a note is
  never lost to the range). `filter` drops an out-of-scale note, and its Off with it. The chromatic
  scale never restricts anything.
- **Chord.** `Triad`, `7th` and `9th` stack scale degrees 1, 3, 5 (, 7, 9) on the (snapped) key, so
  the chord follows the key of the scale. A chromatic scale has no degrees: the three choices then
  stack the major, major seventh and major ninth shapes on the key. The 21 fixed kinds stack their
  semitone intervals on the key. `chord.inversion` moves the lowest note up an octave per step, at
  most `notes - 1` steps, and only for chords of three or more notes (a power chord or an octave
  keeps its position).
- **Voicing**, on the sorted keys: `open` raises the second, fourth, ... note an octave; `drop-2`
  lowers the second highest note an octave (chords of three or more notes); `bass` adds the chord
  root an octave below. With `chord` off, `bass` doubles the note an octave below and the others do
  nothing.
- **Octave.** `chord.octave` shifts the whole chord by octaves. Any note outside 0..=127 is
  **dropped**, not clamped; keys that land on one pitch are one note; at most eight notes sound per
  key.
- **Velocity.** Every note on the root's pitch class keeps the played velocity exactly (the played
  note, an inverted root, the `bass` note). The other notes get `chord.velocity` times that, at
  least 1/127; at 0 they are not played at all.
- **Other events.** Pitch bend, controllers and channel pressure pass. Polyphonic pressure and
  per-note expressions follow the lowest note the input key sounded and are dropped when it sounds
  nothing. Offsets are kept: every note of a chord starts and ends at the offset of the input event.
- **Param changes while keys are held** release the old chord exactly: the device remembers the
  notes each input key sent, so the Off releases those, whatever the scale, chord or voicing are
  now. Chords of different keys that share a pitch keep it sounding until the last of them is
  released (a key struck again while it sounds is closed and started again). The new values apply to
  the next On.
- **Note safety.** `AllOff` closes everything and passes on. A `reset` that finds a note sounding
  leaves an `AllOff` for the next batch. When more events arrive than the output buffer holds, an On
  is dropped before an Off ever is.
- **Bypass.** The common [player bypass](#player-bypass).
- **FROM CLIP.** The panel has a FROM CLIP button: it sets `scale.root` and `scale.kind` to the
  scale of the clip open in the piano roll, as one undo step. It is dim, and does nothing, while no
  clip is open or the clip has no scale. The scale is the clip's own (`Clip.scale`), so a scale
  edited in the piano roll reaches the device with one click.
- **Starting points.** *Lock to minor* (`scale.kind` Natural Minor, `scale.mode` filter), *Triads in
  key* (`chord` Triad), *Stabs (7th, open)* (`chord` 7th, `chord.voicing` open, `chord.velocity`
  0.7).
- **Following the song.** The four last params read the song's key and chord lane, live and in
  bounces (see [How harmony reaches the devices](#how-harmony-reaches-the-devices)); their defaults
  follow nothing, so older songs play as before.
  - `scale.source` song: the scale root and kind are the song key at the note (key changes
    included); `scale.mode` and `scale.snap` still apply. With no song key the notes pass, as with
    `off`, and the diatonic chords stack the major shapes.
  - `chord.source` song chord with `chord.follow` stamp: any key plays the chord of the lane at the
    note, from its root at or below the key (the key picks the register), and a slash chord's bass
    below its lowest tone; inversion, voicing, octave, velocity (on the chord root's pitch class)
    and `chord.notes` still apply. With no chord in the lane the key passes unchanged.
  - With `chord.follow` snap: each key moves to the nearest chord tone (ties down), then the
    `chord` stage applies; with no chord the scale stage applies instead.
  - `chord.retrigger`: when what the device follows changes while keys are held (a chord or key
    change, a loop wrap, a locate), the held keys are re-voiced on that frame: the old notes Off and
    the new ones On, with the held velocities. Off, the held notes keep sounding until released.
  - While the device follows the song, the panel shows a **SONG** tag at the bottom of the FROM CLIP
    strip with the chord (or the key) at the playhead.

---

## Chord Wheel: `atomik.chord-wheel` (Utility, "Players")

A chord progression player: eight slots hold a chord and a length, and the progression plays in time
with the transport through a rhythm style, with a bass, a strum and a humanize. The progression is
made by hand or by the mood-based generator of `atomik_core::progression` (run by the app, never by
the audio thread). Source: [crates/devices/src/chord_wheel.rs](../crates/devices/src/chord_wheel.rs),
theory and generator in [crates/core/src/progression.rs](../crates/core/src/progression.rs).
Everything is stored in params (no pattern data, no project format change).

### Sockets

`notes_in` (id 0, input) and `notes_out` (id 1, output). No CV sockets.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `key.root` | 0-11: C to B | 0 (C) | choice | Linear | yes |
| `key.mode` | 0-1: major, minor | 0 | choice | Linear | yes |
| `key.source` | 0-1: device, song | 0 | choice | Linear | yes |
| `slots` | 1 to 8 (active slots) | 4 | none | Linear | yes |
| `slot.N.root` (N = 1 to 8) | 0-11: C to B | C, G, A, F for slots 1-4, C after | choice | Linear | yes |
| `slot.N.quality` | 0-20: the 21 chord kinds of the piano roll's chord menu | Major (Minor for slot 3) | choice | Linear | yes |
| `slot.N.bass` | 0-12: root, or the slash bass C to B | 0 (root) | choice | Linear | yes |
| `slot.N.beats` | 0-7: 1, 2, 3, 4, 6, 8, 12, 16 beats | 3 (4 beats) | choice | Linear | yes |
| `slot.N.lock` | 0 or 1 (kept by Generate) | 0 | toggle | Linear | yes |
| `gen.mood` | 0-11: Pop, Uplifting, Melancholy, Dark, Dreamy, Jazz, Neo Soul, Lo-fi, Cinematic, Anthem, Blues, Modal | 0 | choice | Linear | yes |
| `gen.spice` | 0 to 1 (shown 0 to 100 %) | 0.3 | percent | Linear | no |
| `gen.seed` | 0 to 9999 | 0 | none | Linear | yes |
| `voice.lead` | 0 or 1 | 1 | toggle | Linear | yes |
| `voice.register` | 0-3: low (C2), mid-low (C3), mid (C4), high (C5) | 2 | choice | Linear | yes |
| `voice.spread` | 0-2: close, open, wide | 0 | choice | Linear | yes |
| `voice.extend` | 0-2: as written, 7ths, 9ths | 0 | choice | Linear | yes |
| `style` | 0-7: sustain, pulse 1/4, pulse 1/8, offbeat, push, strum, broken, 3-3-2 | 0 | choice | Linear | yes |
| `gate` | 0.05 to 1 | 0.9 | percent | Linear | no |
| `strum` | 0 to 1 (0 to 60 ms across the notes) | 0 | percent | Linear | no |
| `velocity` | 0 to 1 | 0.8 | percent | Linear | no |
| `accent` | 0 to 1 | 0.3 | percent | Linear | no |
| `humanize` | 0 to 1 | 0 | percent | Linear | no |
| `bass` | 0-2: off, root, pulse | 1 | choice | Linear | yes |
| `play.mode` | 0-2: transport, held, step | 0 | choice | Linear | yes |
| `thru` | 0 or 1 | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 | 0 | toggle | Linear | yes |

The default progression is C, G, Am, F, four beats each (slots 5 to 8 are C major, unused). The
quality labels are the labels of `atomik_core::theory::ChordKind::label` and the mood labels those of
`atomik_core::progression::MOOD_LABELS` (tests pin both). `bypass` is last, like on the other
players. The generator params (`gen.*`) and the locks do nothing on the audio thread; the app reads
them.

### Behaviour

- **Time.** In `transport` mode the cycle is the sum of the active slot lengths and slot 1 starts
  every cycle from song tick 0, so bar 1 is slot 1 and it loops. Everything is a pure function of
  the transport tick and the params: a live run, a bounce, a locate and a loop pass agree at any
  block size. Starting in the middle of a slot plays that chord from the next hit; `sustain`, `push`
  and `strum` start it at once, and a `root` bass starts at once.
- **Styles.** `sustain`: one chord per slot. `pulse 1/4` and `pulse 1/8`: the chord on every beat or
  eighth. `offbeat`: stabs on the off eighths. `push`: the changes come an eighth early. `strum`: the
  chord rolls low to high over at least 25 ms. `broken`: low, high, middle, high in eighths. `3-3-2`:
  hits of three, three and two eighths per bar. `gate` is the fraction of a hit's length that sounds
  (a hit never outlasts its slot). `accent` lowers every hit but the first of a chord by up to 45 %.
- **Voicing.** `atomik_core::progression::voice`: close, open (drop-2) or wide (open with the root
  doubled below) around the register; with `voice.lead` each chord takes the inversion nearest to the
  one before it (slot 1 is voiced alone). `voice.extend` makes triads sevenths or ninths in the key
  (a dominant on V and on a secondary dominant). The voicings are built when a param changes, never
  while playing.
- **Bass.** `root`: the root (or the slash bass of the slot) well below the register for the length
  of the chord; `pulse`: on every hit that plays the low note. With the bass off a slash bass sits
  below the chord.
- **Humanize.** Every note moves up to 10 ms either way and its velocity up to 12 %, from a hash of
  the device seed, the nominal tick and the key: the same notes on every run and at every block size.
- **Play modes.** `transport` plays by itself and with `thru` passes `notes_in` through. `held` is
  the same but only sounds while a key is held on `notes_in` (the keys are not passed on). `step`
  plays the next slot's chord at every key press for as long as the key is held, at the key's
  velocity, without the transport.
- **Song key.** `key.source` song moves the progression by the distance from `key.root` to the song
  key at the start of the batch; a song key of the other mode maps to its relative key. With no song
  key it plays as written. A change of the song key re-voices the playing chord.
- **Note safety.** Every note it starts it closes: on stop, locate, loop wrap, bypass, a change of
  the playing slot or of the cycle (the length of an earlier slot, the style, the mode), and
  `AllOff`. A change of a slot that is not playing leaves the sound alone. At most 16 notes sound;
  a key that sounds is closed before it starts again.
- **Bypass.** As on the other players: what it sent is closed and `notes_in` passes through.
- **Meter values.** The playing slot (1 to 8, 0 = none) and up to eight sounding keys.

### Generator

`atomik_core::progression` holds the pure functions: `Chord`, `roman` and `symbol`, `voice`,
`generate`, `suggest_next`, `vocabulary` and `song_key_shift`.

- **Model.** A weighted transition model per mood and mode. The weight of a move is the function pair
  (tonic, predominant, dominant, colour) times the root motion times the mood's idioms times the
  affinity of the chord. The first chord favours the tonic, the last one the mood's cadence and a
  lead back into the first chord; a locked chord is fixed and its neighbours lead into and out of
  it; a chord never repeats immediately. About half of the results are a mood's signature
  progression (I V vi IV, ii V I vi, the twelve-bar blues, the Andalusian fall ...), and eight chords
  are often a phrase of four played twice with a new ending. Chord lengths: most moods keep four
  beats, Jazz, Neo Soul and Lo-fi share a bar between a predominant and a dominant (2 + 2), some end
  on eight.
- **Spice.** At 0 only a mood's core chords sound; the colour chords (borrowed, secondary dominants,
  tritone substitutes, chromatic mediants, sus and add colour) come in with the spice.
- **Determinism.** Integer arithmetic and a splitmix generator seeded by the caller: the same key,
  mood, spice, seed, slot count and locks give the same chords and lengths on every platform, and a
  progression in another key is the same one transposed.
- **Suggestions.** `suggest_next` ranks what the model offers after a chord: strong (the mood's core),
  colour or surprise.

### Commands

App core, [crates/app/src/app_core_chord_wheel.rs](../crates/app/src/app_core_chord_wheel.rs). They act
on the Chord Wheel selected in the rack, or the one in the player stack of a selected track, and are in
Track > Players and the rack's right-click menu (greyed with no Chord Wheel selected). They have no
default key. Slots are numbered from 0 in the app core API. Every edit is a param edit (or one
`SetHarmony`), so each press is one undo step.

- **Generate Progression** (`rack.wheel_generate`). Advances `gen.seed` (past 9999 it starts again
  at 0, so each press differs), runs `generate` with the device key, `gen.mood`, `gen.spice`, `slots`
  and the chords of the locked slots, and writes root, quality, bass and length of the active slots
  that are not locked. Slots past `slots` are left alone.
- **Set a slot** (`wheel_set_chord`, for the panel). Writes root, quality and slash bass of one slot;
  consecutive sets of one slot merge into one undo step like a value drag. `wheel_toggle_lock` and
  `wheel_set_slots` change a lock and the slot count.
- **Send Progression to Chord Lane** (`rack.wheel_to_chord_lane`). Writes the active slots as chord
  lane chords (root, quality, slash bass), a slot lasting its `beats` quarter notes, from the left
  locator (the loop start). With the loop on the progression repeats to fill the loop and the last
  chord is cut at the loop end; with it off it is written once. The chords of the lane inside the span
  are replaced (a chord that runs through an end keeps the part outside). With `key.source` song each
  chord moves by the distance from `key.root` to the song key at that chord (`song_key_shift`). A
  song with no key gets the device key. The menu command also shows the chord lane.
- **Send Progression to Clip** (`rack.wheel_to_clip`). Send Players to Track for the track of the
  player: the offline render of the track's stack ([crates/render/src/players.rs](../crates/render/src/players.rs))
  becomes a clip on a new note lane named "Chord Wheel". The render is of one pass of the progression
  from song tick 0 and is repeated over the span of Send Progression to Chord Lane, so the clip holds
  the same chords as the lane whatever the phase of the left locator (the clip starts at the left
  locator and ends at the loop end, or one pass later with the loop off). It needs the `transport`
  play mode (the other modes play no notes without keys).
- **Audition** (`wheel_audition`, for the panel). Plays one chord for a moment through what the
  wheel's `notes_out` is cabled to, voiced at the device's register, spread and extension (root
  position, a slash bass below), with the chord audition of the chord lane. It does nothing while the
  song plays. The chord is not moved by the song key.

### Panel

The panel is five rack units, [crates/ui/src/chord_wheel_panel.rs](../crates/ui/src/chord_wheel_panel.rs)
(input in `crates/ui/src/rack/wheel_input.rs`), with the wheel at the left and the progression and the
controls at the right. The BYPASS switch and the play button of the name strip are the common player
ones.

- **The wheel.** Three rings of twelve wedges in fifths order with C at the top: the major chords outside,
  their relative minors in the middle and the diminished chord on each major's leading tone inside. The seven
  triads of the home key (`key.root`, `key.mode`) are tinted with their roman numeral, and the hub names the
  key. The wedges are spelled like a circle of fifths whatever the key is (outside C G D A E B F# Db Ab
  Eb Bb F, in the middle Am Em Bm F#m C#m G#m D#m Bbm Fm Cm Gm Dm, inside B° F#° C#° G#° D#° A#° F° C° G°
  D° A° E°), while the cards, the readout and the wedge menu spell a chord for the home key (flats in a
  flat key). A wedge stands for a triad: a chord with a seventh or an extension is marked on the wedge of
  its root and family. The selected slot's wedge is outlined, the sounding slot's wedge (the first meter value) is lit
  and a small numbered tag on a wedge shows which slots hold it.
  - A click sets the selected slot to the wedge's chord, plays it (stopped transport only, the audition
    above) and selects the next slot, wrapping past the last active one. One undo step.
  - A right click opens a menu of qualities for the wedge's root (a major wedge: major, 7, maj7, 6, add9, 9,
    maj9, sus2, sus4, aug; a minor wedge: minor, m7, m6, m9, sus2, sus4; a diminished wedge: dim, m7b5, dim7)
    and a Slash Bass submenu (no slash, the chord tones, then the other notes of the key). A row sets the
    selected slot and plays it (the `rack.wheel_pick` command, which has no key).
  - A click with the range-select role held (Shift by default, remappable in Settings) makes the wedge's
    chord the home key: `key.root` and `key.mode` from the major or minor ring, in one undo step. The
    diminished ring has no key.
  - **SUGGEST** tints the wedges by `suggest_next` after the chord of the slot before the selected one
    (strong, colour or surprise, folded onto the triad wedges by the best strength) and puts 1, 2 and 3 on
    the three best.
- **The progression.** Eight cards, two rows of four: slot number, padlock, chord symbol, roman numeral and
  length. A click selects the slot; the padlock toggles `slot.N.lock`; a vertical drag or the mouse wheel on the
  length steps `slot.N.beats` (a drag is one merged undo step); `-` and `+` change `slots`. Slots past `slots`
  are dimmed and cannot be selected.
- **Controls.** GENERATE (`rack.wheel_generate` for this device), the mood, SPICE, SUGGEST, the key root and
  mode, follow song, style, gate, strum, velocity, accent, humanize, bass, play mode, thru, voice lead,
  register, spread and extend are the generated controls and buttons of the panel; TO LANE and TO CLIP run
  `rack.wheel_to_chord_lane` and `rack.wheel_to_clip` for this device. `gen.seed` has no control (GENERATE
  advances it). While the device follows the song a SONG tag names the song key.

The selected slot and the SUGGEST switch are view state of the rack, kept per device and not saved with the
project.

### Factory patches

Sixteen patches of the Chord Wheel are in the Factory root (category Chords, author Atomik), each a
complete setup: key, slots, chords, lengths, mood, spice, rhythm style and voicing. They come from the
factory generator ([crates/app/src/app_core_factory_build.rs](../crates/app/src/app_core_factory_build.rs));
a patch lists only the params that differ from a new device.

| Patch | Key | Chords | Style |
|---|---|---|---|
| Four Chord Pop | C | I V vi IV | pulse 1/8 |
| Sad Ballad | C | vi IV I V | strum, open |
| Two-Five-One | C | ii7 V7 Imaj7 (two bars) | offbeat stabs |
| Neo Soul Loop | C | Imaj9 iii7 vi9 IVmaj7/V | 3-3-2, open |
| Lo-fi Sevenths | E flat | Imaj7 vi7 IVmaj7 V7 | sustain, soft strum, humanized |
| Epic Minor | C minor | i bVI bIII bVII | push, wide |
| Andalusian Fall | A minor | i bVII bVI V | strum |
| Twelve-Bar Blues | E | the twelve bars as seven chords | pulse 1/8 |
| Dorian Vamp | D minor | i7 IV7 | offbeat stabs |
| Dreamy Lydian | F | Imaj7 IIadd9 | sustain, open |
| Cinematic Mediants | C | I bVI III Vsus4 | sustain, wide |
| Anthem Rise | C | IV V vi I | push |
| Canon Steps | D | I V vi iii IV I IV V (eight slots) | pulse 1/8 |
| Gospel Plagal | A flat | I IVadd9 iv I/3 | sustain, open |
| Minor Pulse | E minor | i iv VII III | pulse 1/8, pulse bass |
| Broken Ballad | G | I V/3 vi IVadd9 | broken, open |

Space on a patch of a player in the browser plays it without loading it: the player is cabled into a
built-in synth in a scratch project and the transport plays one pass of the progression (at least two
bars, at most 16 seconds at 120 BPM). A test loads every patch, checks every param against its range,
the slots and the lengths (whole bars, no two patches with the same key and chords) and renders it.

### Tests

`crates/core/src/progression/tests.rs` (names, voice leading never moving more than root position,
every mood x 200 seeds inside its vocabulary at spice 0, locks, determinism and transposition, pinned
progressions, V resolving first in the suggestions) and `crates/devices/src/chord_wheel/tests.rs`
(style timing, slot changes, locate, stop, loop wrap, bypass, the play modes, the song key, humanize,
a property test that no note hangs). A bounce test in `crates/render/tests/note_tools.rs` pins the bit
identity across block sizes and workers. `crates/ui/tests/chord_wheel_panel.rs` covers the panel (wedge geometry and
ring boundaries, the actions of the wheel, cards, padlocks and lengths, the menu, display-list goldens and pixel
goldens in dark and light at 1x and 2x) and `crates/app/src/shell_chord_wheel_tests.rs` the clicks through the shell.

---

## Note Repeater: `atomik.note-repeater` (Utility, "Players")

An echo for notes: every note passes as played and adds repeats. Source:
[crates/devices/src/note_repeater.rs](../crates/devices/src/note_repeater.rs); the queue it shares
with the Note Delay is [crates/devices/src/note_queue.rs](../crates/devices/src/note_queue.rs).

### Sockets

`notes_in` (id 0, input) and `notes_out` (id 1, output). No CV sockets, no pattern data.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `time.sync` | 0-7: 1/4, 1/8D, 1/8, 1/8T, 1/16D, 1/16, 1/16T, 1/32 | 1 (1/8D) | choice | Linear | yes |
| `time.mode` | 0-1: sync, free | 0 (sync) | choice | Linear | yes |
| `time.ms` | 10 to 2000 | 250 | ms | Exponential | no |
| `repeats` | 1 to 16 | 3 | none | Linear | yes |
| `velocity.decay` | 0 to 1 (shown 0 to 100 %) | 0.25 | percent | Linear | no |
| `pitch.step` | -12 to 12 | 0 | semitones | Linear | yes |
| `pitch.scale` | 0-1: off, in key | 0 (off) | choice | Linear | yes |
| `scale.root` | 0-11, as Key & Chord | 0 (C) | choice | Linear | yes |
| `scale.kind` | 0-15, as Key & Chord | 1 (Major) | choice | Linear | yes |
| `gate` | 0.05 to 1 (shown 5 to 100 %) | 0.5 | percent | Linear | no |
| `dry` | 0 or 1 | 1 | toggle | Linear | yes |
| `bypass` | 0 or 1 | 0 | toggle | Linear | yes |
| `repeat.mask` | 0 to 65535 (bit *n* − 1 set: repeat *n* plays) | 65535 | none | Linear | yes |
| `time.chord` | 0 or 1 (repeats start together with the note: a chord) | 0 | toggle | Linear | yes |

The scale choices are the tables of Key & Chord (one place, pinned to the core theory by a test there).

### Behaviour

- **Time.** The distance *D* between repeats is a note value (`time.sync`, converted to frames when
  the note arrives: `ticks / ticks per frame`, rounded half up) or free (`time.ms`:
  `ms * sample rate / 1000`, rounded half up). A tempo change later does **not** move repeats that
  are already scheduled.
- **Repeats.** Repeat *n* of a note on at frame *f* starts at *f + n D* with the key
  `key + n * pitch.step`, or with `pitch.scale` in key, `n * pitch.step` scale degrees from the key
  (the rule of the core theory's `Scale::step`). A key outside 0..=127 is dropped. The velocity is
  the previous repeat's times `1 - velocity.decay`, iterated; repeats stop below 1/127. A repeat
  lasts `max(1, D * gate)` frames.
- **Dry.** The original note passes as played; with `dry` off only the repeats sound. Turning it off
  while a key is held still ends that key's note.
- **Independent echoes.** A repeat is its own note: the input Off does not touch it. Repeats ring
  out after the key is released, across a loop wrap (the Offs the engine sends there are ordinary
  Offs) and while the transport is stopped. Notes chased at play are echoed like played notes.
- **Frame clock and queue.** The device counts frames itself (64 per batch), so it behaves the same
  playing or stopped. Repeats wait in a fixed queue of 512 entries ordered by frame, then insertion
  order. A note is scheduled only when there is room for its end; when the queue is full, notes (and
  their repeats) are dropped, never an Off. A dry note keeps a slot for its Off.
- **Same key twice.** A repeat on a key that already sounds (for instance the dry note, with
  `pitch.step` 0) closes it and starts it again; the key is closed when the last of them ends.
- **Other events.** Pitch bend, controllers and pressure pass at their offsets (expressions of keys
  that do not sound are dropped). `AllOff` (stop, locate) clears the queue, closes what sounds and
  passes on. A `reset` that finds a note sounding leaves an `AllOff` for the next batch.
- **Bypass.** The common [player bypass](#player-bypass); it also clears the queue.
- **Starting points.** *Dotted eighth* (the defaults), *Rising fifths* (`pitch.step` 7, `repeats`
  4), *Short tail* (`time.sync` 1/16, `repeats` 2, `gate` 0.3), *Out of key* (`pitch.scale` in key,
  `pitch.step` 2).

---

## Note Delay: `atomik.note-delay` (Utility, "Players")

Moves every note event later in time and never adds a note. Source:
[crates/devices/src/note_delay.rs](../crates/devices/src/note_delay.rs).

### Sockets

`notes_in` (id 0, input) and `notes_out` (id 1, output). No CV sockets, no pattern data.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `delay.mode` | 0-1: sync, free | 0 (sync) | choice | Linear | yes |
| `delay.sync` | 0-8: 0, 1/64, 1/32T, 1/32, 1/16T, 1/16, 1/8T, 1/8, 1/4 | 5 (1/16) | choice | Linear | yes |
| `delay.ms` | 0 to 1000 | 0 | ms | Linear | no |
| `swing` | 0 to 75 | 0 | none | Linear | no |
| `swing.grid` | 0-1: 1/8, 1/16 | 1 (1/16) | choice | Linear | yes |
| `humanize.time` | 0 to 20 | 0 | ms | Linear | no |
| `humanize.velocity` | 0 to 32 | 0 | none | Linear | yes |
| `random.seed` | 0 to 999 | 0 | none | Linear | yes |
| `bypass` | 0 or 1 | 0 | toggle | Linear | yes |

### Behaviour

- **Delay.** Every event is delayed by `delay.sync` (rounded to frames when the event arrives, as
  the Note Repeater; the first choice is no delay) or, in free mode, `delay.ms`. A later tempo
  change does not move events already scheduled.
- **Swing** (only while the transport plays): a note whose position lies in the first half of an
  **odd** step of `swing.grid` is delayed by the swing shift of that grid,
  `(swing * step + 100) / 200` ticks (the rule of the step players). Notes on even steps or in the
  second half of a step do not move. While stopped nothing swings.
- **Humanize.** `humanize.time` delays a note by up to that many milliseconds (late only: there is
  no look-ahead for early notes). `humanize.velocity` moves the velocity by up to that many steps of
  127, either way (1..=127). Both are drawn from a hash of the device seed, `random.seed`, the
  note's transport tick (the device frame while stopped) and its key: a bounce is the same every
  time, at any block size.
- **Lengths kept.** An Off gets the delay its On got (remembered per key), so a note keeps its
  length even when a param moves while it is held. Bend, controllers and pressure get the base
  delay.
- **Queue and frame clock, note safety and bypass** as the Note Repeater: 512 entries, an On
  scheduled only when its Off fits, `AllOff` clears the queue and closes what sounds, bypass clears
  the queue.
- **Starting points.** *Late swing 16ths* (`delay.sync` 0, `swing` 60, `swing.grid` 1/16), *Flam*
  (`delay.sync` 1/64), *Loose hands* (`delay.sync` 0, `humanize.time` 12, `humanize.velocity` 10),
  *Behind the beat* (`delay.sync` 1/32).

---

## CV Sequencer: `atomik.cv-sequencer` (Utility, "Players")

The step sequencer's note row plus two rows of control voltage, with patterns that can be chained.
It takes the **same pattern data** as the step sequencer (the rack panel, the grid editor, the
pattern clipboard and the pattern commands work unchanged; COPY also keeps the curve rows and PASTE
writes steps and curves as one undo step) and, per pattern, two **curve rows** A
and B of 64 steps: a value from -100 to 100 % and a slide flag (`CvSeqData`, registered with
`register_with_curves`; the document side is `RackDevice.curves`, `"curves"` in the project file,
project format 32). Sources:
[crates/devices/src/cv_sequencer.rs](../crates/devices/src/cv_sequencer.rs),
[crates/devices/src/chain_clock.rs](../crates/devices/src/chain_clock.rs), the shared note rules in
[crates/devices/src/note_clock.rs](../crates/devices/src/note_clock.rs).

### Sockets

The six of the step sequencer (`notes_in`, `notes_out`, `gate_cv_out`, `pitch_cv_out`,
`velocity_cv_out`, `trig_cv_out`) and `curve_a_cv_out` (id 6) and `curve_b_cv_out` (id 7): CV
outputs of the two rows (-1 to 1 bipolar, 0 to 1 unipolar, times the amount).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `pattern` | 1 to 32 | 1 | none | Linear | yes |
| `pattern.switch` | 0-1: now, at-end | 1 (at-end) | choice | Linear | yes |
| `chain` | 1 to 32 | 1 | none | Linear | yes |
| `transpose` | -24 to 24 | 0 | semitones | Linear | yes |
| `follow` | 0-1: off, transpose | 0 (off) | choice | Linear | yes |
| `probability.amount` | 0 to 1 | 1 | percent | Linear | no |
| `random.seed` | 0 to 999 | 0 | none | Linear | yes |
| `velocity.scale` | 0 to 2 | 1 | none | Linear | no |
| `gate.scale` | 0.25 to 2 | 1 | none | Linear | no |
| `curve_a.polarity` | 0-1: bipolar, unipolar | 0 | choice | Linear | yes |
| `curve_b.polarity` | 0-1: bipolar, unipolar | 0 | choice | Linear | yes |
| `curve_a.amount` | 0 to 1 | 1 | percent | Linear | no |
| `curve_b.amount` | 0 to 1 | 1 | percent | Linear | no |
| `mute` | 0 to 1 | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Player bypass](#player-bypass)) | 0 | toggle | Linear | yes |
| `step.offset` | 0 to 63 (steps) | 0 | none | Linear | yes |

### Behaviour (as built)

- **Step offset.** `step.offset` (0 to 63, 0 by default) rotates the chain: step *k* plays the notes and the
  curves of chain step *k* + offset, with the timing of *k*. A chain of one pattern rotates like the step
  sequencer's pattern; a chain of patterns with different step sizes keeps the timing of the unrotated chain.
- **Notes.** Played by the step sequencer's rules (one shared function): gate, tie, probability,
  `transpose`, `follow`, `velocity.scale`, `gate.scale`, the same CV outputs. For a chain of one
  pattern with an even length the note row is the step sequencer's, event for event.
- **Patterns.** Up to 32 (four banks of eight), curves included; a step sequencer keeps its 8.
  The rack panel shows eight slots at a time and has four bank buttons (A to D) in the name line:
  a click on a bank shows its eight patterns and selects the same slot in it (or its last pattern
  when the bank is short), ADD and DUP go on up to 32, and the grid editor's slot row follows the
  bank of the edited pattern.
- **Chain.** `chain` patterns play in order from `pattern`, wrapping at the pattern count (3
  patterns, `pattern` 3, `chain` 3: 3, 1, 2), each in its own resolution and swing, then the chain
  repeats. The position is a pure function of the tick: the chain repeats every *P* ticks (the sum
  of each pattern's length times its step size), step *k* of a pass starts at its pattern's origin
  plus the swing rule counted from the pattern's first step. A locate or a loop wrap therefore lands
  on the step a continuous run would have reached, in any block size. A pattern of odd length
  restarts its swing at each pass (the step sequencer continues it). A change of `pattern` or
  `chain` with `at-end` is adopted at the start of the next pass of the running chain (at once when
  stopped or after a jump); `now` at the next batch.
- **Curves.** A row holds its step's value for the whole step; a step with *slide* ramps linearly to
  the next step's value (the first step of the next pattern at the end of a pattern, of the chain
  pass at its end) over its own length. Each sample's value is computed from that sample's tick,
  nothing accumulates. -100..100 % is output as -1..1 (`bipolar`) or (v + 1) / 2 (`unipolar`), times
  `curve_x.amount`. A pattern without stored curves, or data without curves, outputs the flat zero
  row (0 bipolar, 0.5 unipolar).
- **Stop, mute, bypass.** On stop the gate drops (notes close) and the curves **hold their last
  value**; the held value follows `polarity` and `amount` changes. `mute` silences the notes only;
  the curves keep running. **Bypassed**, notes pass through as in the other players and the curves
  hold their last value; before anything has played they output 0.
- **Note safety, RT.** As the step sequencer: notes close on stop, jump, mute, `AllOff`, bypass and
  `reset`; nothing allocates in `process`.
- **Meter values:** the pattern of the last started step (0-based), its step index, 1 while the transport runs.

### Panel and editor

The panel is the step sequencer's, three rack units high, with a strip of each curve row under the
preview. The grid editor shows two more lanes, CURVE A and CURVE B: press sets the step's value
(centre line = 0), drag paints columns, **Alt-click** toggles the step's slide.

### Starting points

- **Filter sweep.** Curve A a ramp from -100 to 100 over 16 steps with slides, `curve_a_cv_out`
  cabled to a synth's `cutoff_cv_in` (the `player-demo` project does this).
- **Acid line.** Slides on every other step of curve B and `curve_b_cv_out` to `pitch_cv_in` at 24
  semitones, with `gate` 100 % on the note row.
- **Gate pump.** Curve B a 4-step square (60 / -60), unipolar, to a synth's `level_cv_in`.

---

## Drum Generator: `atomik.drum-generator` (Utility, "Players")

A drum pattern player that varies what is written. It plays up to 32 patterns of 16 lanes (one key
each, by default the 16 pads of the [drum machine](#drum-machine-atomikdrum-machine-instrument),
keys 36 to 51) and 1 to 64 steps, on the step sequencer's clock, and adds density, variation, fills
and accents on top of the written hits. The data is `DrumData` (`PlayerData::Drums`, registered with
`register_with_drums`); the document side is `RackDevice.drums` (`"drums"` in the project file,
project format 33). A drum generator has no step patterns (`steps`). Sources:
[crates/devices/src/drum_generator.rs](../crates/devices/src/drum_generator.rs), the rules in
[crates/devices/src/drum_generator/algo.rs](../crates/devices/src/drum_generator/algo.rs), the
pattern writer in
[crates/devices/src/drum_generator/generate.rs](../crates/devices/src/drum_generator/generate.rs).

### Sockets

The six of the step sequencer: `notes_in` (id 0), `notes_out` (1), `gate_cv_out` (2), `pitch_cv_out`
(3), `velocity_cv_out` (4), `trig_cv_out` (5). The gate is high while a hit sounds, the trig pulses
at every step that hits, pitch and velocity follow the loudest hit of that step.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `pattern` | 1 to 32 | 1 | none | Linear | yes |
| `pattern.switch` | 0-1: now, at-end | 1 (at-end) | choice | Linear | yes |
| `density` | -1 to 1 | 0 | percent | Linear | no |
| `variation` | 0 to 1 | 0 | percent | Linear | no |
| `fill.every` | 0-4: off, 1, 2, 4, 8 bars | 0 (off) | choice | Linear | yes |
| `fill.amount` | 0 to 1 | 0.5 | percent | Linear | no |
| `velocity.scale` | 0 to 2 | 1 | none | Linear | no |
| `accent` | 0 to 1 | 0 | percent | Linear | no |
| `gate` | 0.05 to 1 | 0.25 | percent | Linear | no |
| `random.seed` | 0 to 999 | 0 | none | Linear | yes |
| `style` | 0-3: four on the floor, broken beat, half time, straight | 0 | choice | Linear | yes |
| `mute` | 0 to 1 | 0 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Player bypass](#player-bypass)) | 0 | toggle | Linear | yes |
| `map.on` | 0 or 1 | 0 | toggle | Linear | yes |
| `map.x` | 0 to 1 | 0 | percent | Linear | no |
| `map.y` | 0 to 1 | 0 | percent | Linear | no |
| `map.density` | 0 to 1 (0 = silent) | 1 | percent | Linear | no |
| `mirror` | 0 or 1 | 0 | toggle | Linear | yes |
| `lock.kick`, `lock.snare`, `lock.clap`, `lock.closed-hat`, `lock.open-hat`, `lock.tom-low`, | 0 or 1 | 0 | toggle | Linear | yes |
| `lock.tom-mid`, `lock.tom-high`, `lock.cymbal`, `lock.percussion` (ten params, in this order) | 0 or 1 | 0 | toggle | Linear | yes |
| `step.offset` | 0 to 63 (steps) | 0 | none | Linear | yes |

**Map mode** (`map.on`, off by default: the generator then plays the playing pattern as before). The
first four patterns are the corners of an XY map: pattern 1 at the origin, 2 at x = 1, 3 at y = 1 and
4 at both (a missing pattern is an empty corner). A corner contributes the hit its own pattern would
play (written step, movement and probability) with its bilinear weight; a hit plays when
hash64(seed, global step, 0x900 + lane) is below the summed weight of the corners that hit times
`map.density`, with the weighted mean velocity of those corners. At a corner the weight is 0 or 1, so
the hits are that pattern's own; `map.density` 0 silences the map. The lanes (keys, roles, mutes)
come from the playing pattern, and the rest of the rules (density, variation, fills, accent) still
apply on top. A `lock.<role>` toggle keeps every lane of that role on the playing pattern instead of
the map. `mirror` reads the map from the other side (x becomes 1 − x). All of it is a pure function
of the step, so a locate or a different block size plays the same hits.

### Behaviour (as built)

- **Clock.** As the step sequencer: the step number comes from the transport tick, so a locate lands
  on the right step and a loop whose length is a multiple of the pattern repeats it in phase. A
  pattern has its own length, resolution (1/4 to 1/32T) and swing. `pattern.switch` at-end adopts a
  changed `pattern` when the global step is a multiple of the playing pattern's length (at once when
  stopped or after a jump), `now` at the next batch.
- **Step offset.** `step.offset` (0 to 63, 0 by default) rotates the pattern: what the generator plays at step
  *k* is what it plays at *k* + offset (the position in the bar moves too, so the density weights, the
  accents and the fills move with it), with the timing of *k*. An `at-end` switch is adopted where *k* +
  offset is a multiple of the pattern length.
- **Hits.** A lane hits at a step when its written velocity is above 0 and its probability passes,
  at that velocity (`velocity.scale` multiplies it, 1 to 127), for `gate` of a step (never past the
  next step). Every lane plays its own key; a muted lane plays nothing. Two lanes on one key close
  each other's hit first, so a receiver never sees two Ons of one key.
- **Flam and ratchet.** A step may carry a flam (0 to 50 % of the step) or a ratchet (2 to 8 hits).
  With a flam the step plays a soft grace hit (half the velocity) when it starts and the full hit
  that many percent of the step later; the grace hit ends where the full hit starts. With a
  ratchet of *n* the hit repeats *n* times evenly across the step, each for `gate` of its share
  (at `gate` 1 each ends where the next starts); a ratchet replaces a flam. The later hits wait in
  a fixed table of 256 slots (a hit that does not fit is dropped) and sound when due; every one has
  its note end scheduled when it starts, and a jump, `mute`, `AllOff`, bypass and `reset` drop the
  hits still to come, so every On has its Off. A ratchet or flam on a hit that density or fills
  add does not exist; they follow the written step. Each hit fires the trig output.
- **Patterns.** Up to 32 patterns (four banks of eight in the rack panel); the panel's RES and
  SHUF steppers set the edited pattern's resolution and swing.
- **A pure function of the position.** What a lane plays at a step depends only on the step, the
  pattern, the params, the seed and the time signature, never on what played before, so a bounce is
  bit-identical at any block size and worker count. Every chance is `hash64(seed, step, slot)`;
  `random.seed` mixes into it.
- **Role weights.** Each lane has a role (kick, snare, clap, closed hat, open hat, tom low / mid /
  high, cymbal, percussion; by default the role of the lane's key in the usual kit layout). A weight
  from 0 to 1 says how much a role belongs at a bar position: the kick on the beat starts, snare and
  clap on the backbeats (beats 2 and 4 of 4/4), the hats on every eighth and sixteenth, the toms
  late in the bar, a cymbal on the downbeat. The table is in `algo.rs`.
- **Density.** Above 0, an empty step gains a hit with chance `density x weight`; below 0, a hit is
  removed with chance `|density| x (1 - weight)`. Density never changes the velocity of a written
  hit, never adds a hit when negative and never removes one when positive.
- **Variation.** A bar is varied with chance `variation` (drawn per bar). In a varied bar a hit of
  any lane but the kick may move one step later (when that step is empty) and an empty snare or hat
  step may gain a ghost note at 30 to 50 % velocity.
- **Fill.** Bars are counted from tick 0 with the time signature of the batch (3/4 bars are 3 beats
  long); a meter change mid-song shifts the count. The last bar of each `fill.every` group has a
  fill in its last `fill.amount` part: snare, clap and toms gain hits of rising velocity, hats and
  cymbals are thinned, and the kick hits on the bar's last beat.
- **Accent.** A hit on a position where its role's weight is 0.8 or more is boosted by up to 50 % (`accent`).
- **Mute, bypass, note safety.** `mute` closes everything and plays nothing while the clock runs;
  bypassed, `notes_in` passes through as in the other players. Hits close on stop, jump, mute,
  bypass, `AllOff` and `reset`; a swap of the pattern data never cuts a sounding hit. Nothing
  allocates in `process`.
- **Meter values:** the playing pattern (0-based), the step index of the last started step, 1 while the transport runs.

### Generate and Randomise

`style` is only used by the panel's **GENERATE** button (the device itself ignores it): it writes
the steps of the edited pattern from the role templates of the style (kick, snare or clap, hats and
open hats on a bar of sixteenths; only the first lane of each role gets the template). The seed
then varies the rhythm at any density, inside the style: ghost notes on the snare and clap, extra
kicks on weak sixteenths (not in four on the floor), hat, open hat and percussion embellishments,
an odd weak hit dropped, accented hats, and on some seeds a short fill of snare and toms on the
last sixteenths of the pattern. The kick on the one, the strong kicks of the style and the
backbeats always stay. `density` then thins or thickens the result and `random.seed` jitters the
velocities (`atomik_devices::drum_generator::generate_pattern`, a pure function: the same style,
density and seed write the same pattern).

Every press of GENERATE picks a new seed (never the one the device holds), writes it to
`random.seed` and writes the pattern, so each press gives another rhythm. **RANDOMISE** also draws
the character first: `style`, `density` (-0.3 to 0.5), `variation` (0 to 0.6), `accent` (0 to 0.5)
and the swing of the edited pattern (0 to 28 percent), then a new seed. The params, the seed and
the pattern are one undo step, and the lanes, length, resolution and name of the pattern stay. The
draws start from the clock when the app starts, so every launch differs; a project stores the
written steps and the params, never the draws, so a saved project loads and plays exactly as it
was saved. The live `density` also applies on top of what is written.

### Panel

Four rack units: eight pattern slots (click edits, Ctrl/Cmd-click also plays it, double-click
renames), the name line, ADD / DUP / DEL / COPY / PASTE / CLEAR, GENERATE and RANDOMISE, the twelve
knobs, and the grid of 16 lanes by 16 steps with a page selector (1-16, 17-32, 33-48 and 49-64, the
pages beyond the length are dim) and a length stepper (Shift steps by four). A click on a cell
toggles the step, a vertical drag sets its velocity (one undo step), the small square at the left of
a lane mutes it, and the column of the playing step is lit from the meter values. The lane labels
are the pad names of the drum machine the generator is cabled to (directly or through other players)
for the keys 36 to 51, else the note names. Resolution and swing of a pattern are stored but have no
control yet.

### Starting points

Press GENERATE after choosing them (a pattern is written from the style and a new seed each press, so
every press gives another take of the same style):

- **Four on the floor.** `style` four on the floor (the default).
- **Broken beat.** `style` broken beat, `density` 0.2, `variation` 0.4.
- **Half time.** `style` half time, `fill.every` 4 bars, `accent` 0.5.

---

## Container: `atomik.container` (Container, "Containers")

A device whose inside is another rack. Source:
[crates/devices/src/container.rs](../crates/devices/src/container.rs). It has **no DSP**: the model
flattens it into its inner devices before the engine sees it, so the engine never instantiates one.
The registered factory builds a pass-through (`in_l` to `out_l`, `in_r` to `out_r`, notes ignored)
only for descriptor-only users such as patch files and registry tests; the render patch builder
rejects the type with a message.

### Sockets

| Key | Kind | Direction |
|---|---|---|
| `in_l`, `in_r` | Audio | In |
| `notes_in` | Notes | In |
| `out_l`, `out_r` | Audio | Out |
| `cv1` to `cv4` | CV | In |

Inside, the pseudo-device `boundary` mirrors them: its outputs `in_l`, `in_r` carry what arrives at
the container, its CV outputs `cv1` to `cv4` carry what is cabled to the container's CV inputs of the
same name (one cable per input, any number of inner inputs), its inputs `out_l`, `out_r` leave
through it (it has no notes socket: notes enter through the note splits).

### Params

| Key | Id | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|---|
| `macro1` to `macro8` | 0 to 7 | 0 to 1 | 0 | none | Linear | no |
| `bypass` | 8 | 0 to 1 | 0 | toggle | Linear | yes |
| `macro9` to `macro16` | 9 to 16 | 0 to 1 | 0 | none | Linear | no |

The macro values are applied to inner params outside the engine (one `set_param` per mapped target;
linear `min + (max - min) * m`, then clamp and rounding of discrete and choice params). A macro may
be a switch (set in the container editor): its targets get `min` below 0.5 and `max` from 0.5 up.

`bypass` is carried by the container's internal `~split` device (the note split of the container, which
is also its bypass mix): the expansion cables what feeds `in_l`, `in_r` to the split's dry inputs and what
the inside sends to its outputs to the wet inputs, and the split's `out_l`, `out_r` feed whatever the
container's outputs feed. At 0.5 or more the output crossfades to the dry signal over 5 ms (the same ramp as an
effect's bypass, in both directions; at rest the output is the wet or the dry signal bit for bit). The inside
stays in the flat graph and keeps running under the fade, so a toggle never clicks and a quick switch back
finds it warm. Like a bypassed plugin effect, a container that has been fully bypassed for ten seconds without a
break is parked: the engine stops running its inside (zero CPU, notes sent to it are dropped), resets it, and
runs it again, cold, when the bypass goes off, while the split fades from the dry signal to the inside over 5 ms
(a tail that was still ringing after the ten seconds is gone). The ten seconds are counted in processing
batches, so live playback and offline renders park at the same frame. With Mixer > Align Returns on, the engine
delays the dry signal by the latency of the inside, so a toggle keeps the timing; with it off the dry
signal is not delayed and a container whose inside has latency steps in time by that latency at the fade.

**Seeds.** A device that draws on the project seed gets its seed from its place in the flat device list,
which runs through the inside of every container. Combining devices into a container, or uncombining one,
moves the place of the seeded devices after it, so their random patterns (noise, drift, free phases, sample
and hold) are reshuffled; the sound is the same kind but not the same bits.

### Behaviour (as built, device half)

- The container can be an instrument or an effect; it has no console channel at creation (TO CH adds
  one). The latency of the flattened inside is the sum along the paths of the inner devices,
  compensated at summing inputs by the ordinary delay compensation (tested with a hand-built flat
  graph in `crates/engine/tests/flat_container.rs`).
- **Latency limit (as at the rack level):** with return alignment off (the project flag, see the
  architecture notes) only cables into **summing** inputs are delay compensated, so
  two inner paths with different latencies that meet in a plain input (for example the inputs
  of a line mixer inside) stay apart by the difference; align them yourself, turn the flag on, or
  end them in a console channel. The engine latency itself is the fixed batch FIFO; device latency
  is not trimmed from the output.

### In the rack (as built, UI half)

- **BYPASS** is in the container's name strip, as on the built-in effects: one click switches
  `bypass`, the body of the panel is veiled while it is on, and it is locked while a macro drives
  it. A container inside a container has it too.
- **Combine** and **Uncombine** are in the Edit menu and in the device context menu
  (`Ctrl+Shift+G` and `Ctrl+Shift+U`, `Cmd` on macOS). Combine takes the selected top-level
  devices (a mixer strip or an audio track stays in the rack; two devices that each have a song
  track or mixer channel are refused), Uncombine the selected container. An item the model would refuse
  is dimmed in both menus; running one anyway (key) shows the refusal in the status toast, with
  the cables that have no socket on the container.
- **Fold and unfold.** The arrow on the title strip of a container's panel, or a double-click on
  the panel outside its controls, unfolds the inside in place: the container's devices are drawn
  under its panel in the same column, in a frame in the container's colour, between a thin INPUT
  strip and a thin OUTPUT strip. A container nested in it unfolds the same way inside its own
  frame. Everything works on those devices as on the ones of the rack (knobs, patch strips,
  selection, delete, duplicate, rename, mapping a control to a macro, Tab for the back panel and
  its cables, the container's own jacks being on the two strips); the selection stays inside one
  container, and a cable joins two jacks of the same container only. Whether it is unfolded is
  saved with the project and is an undo step. A Combine leaves the new container unfolded. OPEN
  (the button next to EDIT) still shows the inside in a view of its own.
- **Move Out of Container** is in the context menu while a container is open or unfolded: the
  selected device goes back to the rack right after the container.
- **Drag in and out.** Drag a device of the rack into the frame of an unfolded container, or drop
  it on the body of a container's panel, to move it inside (the panel or the frame is outlined
  while you hold it there; the top and bottom edge of the panel still place a device above or
  below it). Drag an inner device out of its frame to move it back to the rack, in the column of
  its container; inside the frame it reorders (a group moves together). While a container is open
  in a view of its own, drop a device on **Project** or Back in the breadcrumb to move it out. A
  group of devices is placed like any other move, not moved in or out. A device of a nested
  container stays in it: only the containers of the rack take devices from the rack and give them
  back. When the model refuses a move the toast says why.

## Note split: `atomik.note-split` (Utility, internal)

Routes one notes input to up to eight outputs by key and velocity range. **Internal**: listed in
`atomik_devices::INTERNAL_TYPE_IDS`, never shown in the browser or offered by an add menu, and
created only by the model's container expansion (one per container, keyed `<container path>/~split`,
its params set from the container's splits). Source:
[crates/devices/src/note_split.rs](../crates/devices/src/note_split.rs).

### Sockets

`notes_in` (Notes in), then `out_1` to `out_8` (Notes out).

### Params

Six per slot *k* = 1 to 8, ids `6(k-1)` to `6(k-1)+5`, all discrete, in this order:

| Key | Range | Default | Unit |
|---|---|---|---|
| `sK.on` | 0 to 1 | 0 | toggle |
| `sK.key_lo` | 0 to 127 | 0 | none |
| `sK.key_hi` | 0 to 127 | 127 | none |
| `sK.vel_lo` | 1 to 127 | 1 | none |
| `sK.vel_hi` | 1 to 127 | 127 | none |
| `sK.transpose` | -48 to 48 | 0 | semitones |

Then three per slot, ids 48 to 71 (slot *k* has them at `48 + 3(k-1)`), all discrete toggles that
default to on: `sK.pass_bend`, `sK.pass_cc`, `sK.pass_pressure`. They say whether the slot passes
pitch bend, controller changes and pressure (channel and per-key) to its output; a slot that is on
and has a flag off still plays and releases its notes.

### Behaviour (as built)

- A Note-On goes to **every** slot that is on and whose key range and velocity range (velocity as
  `round(v * 127)`, at least 1) contain it, both ends inclusive. Overlapping slots layer. The On is
  sent with the key transposed and clamped to 0..=127 and the velocity unchanged.
- **Route table.** Each slot keeps, per input key, the output key it sent, and which input key owns
  the open note on each output key. The matching Off (and any later Off of that key) goes to the
  same output with the same output key, whatever the zone params are by then (the same rule as the
  sampler's voices); an Off without an open On is dropped. Zone params affect new Ons only.
- **Balance.** Every output stays balanced: a repeated On of a key still open on that slot is
  preceded by an Off of the old output key, and when two input keys land on one output key
  (transpose clamping) the newer one takes the note over, closing the old one first. A proptest over
  random event and param-change scripts leaves no hung note.
- `AllOff` is forwarded to every output and clears the tables. `reset` clears them and, if any note
  was open, leaves an `AllOff` on every output for the next batch.
- Offsets are preserved and non-decreasing per output. An output that is not connected simply drops
  its events. Latency 0. `process`, `set_param` and `reset` never allocate (fixed 8 x 128 tables).

---

## Clipper: `atomik.clipper` (Effect)

A stereo clipper: the signal is driven into a ceiling through a curve that runs from a hard clip to
a soft knee, with an optional asymmetry, oversampling, a multiband mode and a delta switch.
Source: [crates/devices/src/clipper.rs](../crates/devices/src/clipper.rs), curve in
[crates/dsp/src/clipper.rs](../crates/dsp/src/clipper.rs).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out). The two channels are processed
independently (a loud left does not pull the right down).

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `gain` | −24 to 36 (input gain, in front of the curve) | 0 | dB | Linear | no |
| `ceiling` | −24 to 0 | −1 | dB | Linear | no |
| `curve` | 0 (hard) to 1 (soft) | 0 | percent | Linear | no |
| `symmetry` | −1 to 1 (lowers the negative or the positive ceiling) | 0 | none | Linear | no |
| `oversample` | 0–3: off, 2x, 4x, 8x | 1 | choice | Linear | yes |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `mix` | 0 (dry) to 1 (wet) | 1 | percent | Linear | no |
| `delta` | 0 or 1 (play what the clipper removes) | 0 | toggle | Linear | yes |
| `bands` | 0–2: off, 2 bands, 3 bands | 0 | choice | Linear | yes |
| `xover.low` | 40 to 2000 | 150 | Hz | Exp | no |
| `xover.high` | 500 to 12000 (never below 1.25 times `xover.low`) | 3000 | Hz | Exp | no |
| `band1.drive`, `band2.drive`, `band3.drive` | −12 to 24 (per band, in front of its curve) | 0 | dB | Linear | no |
| `guard` | 0 or 1 (hold the ceiling after the oversampling filters) | 1 | toggle | Linear | yes |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **The curve.** With `c` the linear ceiling and `k = 1 − curve`, an input of magnitude `a` at or
  below `k·c` passes untouched. Above it a hard curve (`k = 1`) gives `c`, and a soft one gives
  `k·c + (1 − k)·c·t / √(1 + t²)` with `t = (a − k·c) / ((1 − k)·c)`: slope 1 where the knee
  starts, no corner, and it settles on `c` without passing it. At `curve` 1 the knee is at 0 and
  the curve is the plain sigmoid `c·u / √(1 + u²)`, `u = x / c`. The sign of the input is kept.
  Only `+ − × ÷ √` are used, so the result is the same on every platform. The panel draws this
  transfer curve.
- **Symmetry.** The positive (symmetry above 0) or the negative (below 0) ceiling drops to
  `c·(1 − |symmetry| / 2)`; the other half keeps `c`. A curve that treats the halves differently
  adds even harmonics to the odd ones a symmetric curve makes, and a DC offset: a one-pole 8 Hz
  high-pass takes the offset out after the curve (it is in the path only while `symmetry` is not 0).
- **Oversampling** runs the curve between the halfband stages of the oversampler (one per channel
  and band): 2x, 4x or 8x. The reported latency is that of the filters, **0** (off), **29**,
  **35** or **37** samples, and it changes with the setting, so the host re-aligns the delay
  compensation. The dry path and the delta reference are delayed by the same amount, so `mix` and
  `delta` stay aligned. Measured with a 10 kHz tone at 12 dB over a −6 dB ceiling: the alias at
  18 kHz falls from 0.20 (off) to 0.007 (2x), 0.005 (4x) and 0.0002 (8x) of full scale, with
  `guard` off.
- **Guard.** In the single-band mode `guard` holds the wet signal to the ceiling with a hard clamp
  after the oversampling filters (which overshoot by up to several percent after a long hard
  clip) and the DC block, so the ceiling is a hard limit on the output. The clamp runs at the base
  rate and brings back a little of the aliasing on heavy clipping of a high tone; switch it off to
  let the overshoot through. In the multiband mode there is no guard: each band holds the ceiling
  on its own and the sum can pass it by what the other bands carry at that moment.
- **Multiband.** `bands` 2 splits at `xover.low`, `bands` 3 adds a split at `xover.high`. The
  splits are the 24 dB per octave Linkwitz-Riley crossovers of the mastering device (two
  Butterworth sections cascaded per branch), with the low band passed through an allpass made of
  the high split, so the bands add up to an allpass: with nothing clipped the magnitude is flat
  within 0.05 dB (tested from 60 Hz to 8 kHz) and the phases agree. Each band has its own drive in
  front of its own curve (all the bands share `gain`, `ceiling`, `curve`, `symmetry` and the
  oversampling); `band3.drive` does nothing with 2 bands. Changing `bands` clears the crossover
  state.
- **Bit-transparent settings.** With `curve` 0 (hard), `oversample` 0 (off), `symmetry` 0, `bands`
  0, `mix` 1, `delta` 0 and `gain` and `output` at 0 dB, every sample below the ceiling leaves
  exactly as it came in and every sample above it leaves at the ceiling, bit for bit (tested on
  random input at a −6 dB ceiling). A soft `curve` leaves everything below its knee
  `(1 − curve)·c` untouched in the same way.
- **Delta** plays what the clipper removes: the driven signal (input gain applied, delayed by the
  latency) minus the clipped signal, times `output`. Below the ceiling it is exactly 0 with the
  transparent settings; clipped plus delta gives back the driven signal. `mix` does not apply to it.
- **Clip activity.** A sample counts as clipped when either channel (any band, in the multiband
  mode) is beyond the ceiling of its side before the curve. Over the last one to two seconds the
  device reports the share of clipped samples and the longest run of consecutive clipped samples in
  milliseconds, the number to judge audibility by: a run of a millisecond or less is a click that
  adds density, a longer one is heard as distortion. A 997 Hz sine 12 dB over the ceiling reports a
  share within 1 % of the analytic value and a longest run within 0.06 ms of it.
- **Meter values** (the panel reads them): the peak of the driven signal and of the output
  (linear), the clipped share in percent and the longest clipped run in ms.
- Gains, ceiling, mix and the band drives are smoothed per batch (10 ms). Non-finite input samples
  count as 0. `process`, `set_param` (the oversampling too) and `reset` never allocate.

### Suits

A transparent clipper in front of a limiter (hard, 4x, a ceiling a decibel or two under the
limiter) takes the short peaks that would make it pump. Chained clippers (a soft one first for
density, a hard one after to catch the peaks it raises), one per drum bus and one on the master
are the classic ways to gain loudness in small steps. A little asymmetry on a bass or a drum adds
even harmonics.

## Bass Amp: `atomik.bass-amp` (Effect)

A bass amplifier voicing: pre-gain, a compressor stage, a character stage with a drive, a three-band tone control with a
sweepable mid, a cabinet that can be switched out, a blend between the clean direct signal and the amp, and an output
level. Source: [crates/devices/src/bass_amp.rs](../crates/devices/src/bass_amp.rs).

Sockets: `in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out). The panel is the device's generic one.

| Key | Range | Default | Unit |
|---|---|---|---|
| `pre_gain` | -12 to 24 | 0 | dB |
| `character` | 0 to 2 (Clean, Tube, Fuzz) | 1 | choice |
| `drive` | 0 to 1 | 0.3 | percent |
| `bass` | -12 to 12 | 0 | dB |
| `mid` | -12 to 12 | 0 | dB |
| `mid_freq` | 200 to 2500 | 650 | Hz (exponential) |
| `treble` | -12 to 12 | 0 | dB |
| `compression` | 0 to 1 | 0.3 | percent |
| `cabinet` | 0 or 1 | 1 | toggle |
| `blend` | 0 to 1 | 1 | percent |
| `output` | -24 to 12 | 0 | dB |
| `bypass` | 0 or 1 | 0 | toggle |

- **The two paths.** The pre-gained input is the DI signal. The amp path runs it through the compressor, the
  character stage, a 30 Hz high-pass (it takes out the offset an asymmetric curve makes), the tone control and the
  cabinet. `blend` 0 is the DI alone, bit for bit the pre-gained input; `blend` 1 is the amp alone.
- **Compression.** A feed-forward compressor, ratio 4:1, with one detector on the louder of the two channels (attack
  8 ms, release 150 ms). The threshold falls from -6 dB to -36 dB as `compression` rises and a make-up of up to
  +8 dB follows it; at 0 the stage is skipped.
- **Character and drive.** Clean is a gentle odd soft clip (0 to 12 dB of drive), Tube an asymmetric soft curve with
  even harmonics (0 to 30 dB), Fuzz a hard asymmetric clip (6 to 36 dB). The curves are anti-aliased with a first-order
  antiderivative method at the host rate: no oversampling and no latency, at the price of a gentle roll-off of the top
  octave (about -2 dB at 10 kHz at 48 kHz). A change of character crossfades over 128 samples.
- **Tone.** A low shelf at 100 Hz (`bass`), a bell (`mid`, centre `mid_freq`, Q 1) and a high shelf at 3.5 kHz
  (`treble`), in series. A band at 0 dB is skipped, so a flat tone changes nothing.
- **Cabinet.** A 40 Hz high-pass and a 4.2 kHz low-pass, two poles each. Switching it crossfades over 10 ms.
- Gains, drive, tone, compression, the cabinet switch and the blend are smoothed per batch (10 ms). Non-finite input
  samples count as 0, no latency is reported and nothing allocates. The device is idle (the engine skips it) once every
  filter, the curve and the detector have run down to zero in silence.
- Tests: `crates/devices/src/bass_amp/tests.rs` (tone bands and their centre, the mid sweep, the cabinet, harmonics,
  compression, DI bit-exactness, bounds, determinism, idle skip), a bounded property test, the bypass tests and the
  patch bounce in `crates/render/tests/utility_devices.rs` at three host block sizes.

## Gated Filter: `atomik.gated-filter` (Effect)

A three-band filter whose bands are gated: the input is split into a low, a mid and a high band, and each band has its
own envelope follower and gate, driven by the band itself or by a sidechain, and its own mix between the open and the
gated sound. Source: [crates/devices/src/gated_filter.rs](../crates/devices/src/gated_filter.rs).

Sockets: `in_l`, `in_r`, `sc_l`, `sc_r` (Audio in; the sidechain is `sc_l` and `sc_r`), `out_l`, `out_r` (Audio out),
`low_env_out`, `mid_env_out`, `high_env_out` (CV out). The panel is the device's generic one.

| Key | Range | Default | Unit |
|---|---|---|---|
| `crossover.low` | 40 to 1000 | 200 | Hz (exponential) |
| `crossover.high` | 600 to 12000 | 2500 | Hz (exponential) |
| `low.threshold`, `mid.threshold`, `high.threshold` | -60 to 0 | -30 | dB |
| `low.range`, `mid.range`, `high.range` | 0 to 60 | 40 | dB |
| `low.attack`, `mid.attack`, `high.attack` | 0.1 to 200 | 2 | ms (exponential) |
| `low.release`, `mid.release`, `high.release` | 5 to 2000 | 120 | ms (exponential) |
| `low.source`, `mid.source`, `high.source` | 0 to 1 (Input, Sidechain) | 0 | choice |
| `low.mix`, `mid.mix`, `high.mix` | 0 to 1 | 1 | percent |
| `output` | -24 to 12 | 0 | dB |
| `bypass` | 0 or 1 | 0 | toggle |

- **Split.** Two 24 dB per octave crossovers. The low band also passes the upper crossover (both of its outputs
  added), so the three bands add up to a flat magnitude: with every `mix` at 0 the device is a phase-shifted copy of the
  input at the same level, not the input bit for bit. The upper corner is kept at least a quarter of an octave above
  the lower one.
- **Detector and gate.** A band with `source` Input follows the louder channel of that band; with `source` Sidechain
  it follows the mono sum of `sc_l` and `sc_r` split at the same corners, and when no sidechain cable is connected it
  follows the input. The follower rises at once and falls over 30 ms. The gate opens when the follower reaches
  `threshold` and closes 3 dB below it. A closed gate lowers the band by `range` dB (0 never gates); `attack` is how
  fast the gain opens and `release` how fast it closes. The two channels share one gate per band.
- **Mix** blends the ungated band with the gated one (`band * (1 - mix * (1 - gain))`). Mix, output and the crossover
  corners are smoothed per batch (10 ms).
- **CV out.** Each band's follower level, limited to 0 to 1, one value per sample.
- No latency; non-finite input samples count as 0; nothing allocates. The device is idle (the engine skips it) once
  the filters have run down, the followers are empty, every gate is closed and the smoothers have arrived.
- Tests: `crates/devices/src/gated_filter/tests.rs` (the flat sum, closing and opening, the other bands left alone,
  range, mix, sidechain and its fallback, attack, the envelope outputs, bounds, determinism, idle skip), a bounded
  property test, the bypass tests and the patch bounce in `crates/render/tests/utility_devices.rs`.

## Crusher: `atomik.crusher` (Effect)

A four-stage effect for hard, moving sounds: squash, distort, filter and follow. A squashing compressor, one of five
distortions, a resonant multimode filter, and an envelope follower and an LFO that move the filter's cutoff.
Source: [crates/devices/src/crusher.rs](../crates/devices/src/crusher.rs).

Sockets: `in_l`, `in_r` (Audio in), `cutoff_cv_in`, `drive_cv_in` (CV in), `out_l`, `out_r` (Audio out), `env_cv_out`,
`lfo_cv_out` (CV out). The panel is the device's generic one.

| Key | Range | Default | Unit |
|---|---|---|---|
| `input` | -24 to 24 | 0 | dB |
| `squash` | 0 to 1 | 0.4 | percent |
| `distortion` | 0 to 4 (Overdrive, Fold, Crush, Rectify, Fuzz) | 0 | choice |
| `drive` | 0 to 1 | 0.4 | percent |
| `filter_type` | 0 to 3 (Lowpass, Bandpass, Highpass, Notch) | 0 | choice |
| `cutoff` | 20 to 20000 | 2000 | Hz (exponential) |
| `resonance` | 0 to 1 | 0.3 | percent |
| `follow_amount` | -1 to 1 | 0 | percent |
| `follow_attack` | 0.1 to 100 | 5 | ms (exponential) |
| `follow_release` | 5 to 2000 | 150 | ms (exponential) |
| `lfo_depth` | 0 to 1 | 0 | percent |
| `lfo_rate` | 0.05 to 20 | 1 | Hz (exponential) |
| `lfo_shape` | 0 to 3 (Sine, Triangle, Saw, Square) | 0 | choice |
| `cutoff_cv_trim`, `drive_cv_trim` | -1 to 1 | 1 | percent |
| `mix` | 0 to 1 | 1 | percent |
| `output` | -24 to 12 | 0 | dB |
| `bypass` | 0 or 1 | 0 | toggle |

- **Squash.** A feed-forward compressor with one detector on the louder channel (attack 1 ms, release 120 ms). The
  ratio rises from 1:1 to 20:1 and the threshold falls from -4 dB to -40 dB as `squash` rises, and half of the
  reduction at a 0 dB peak is made up. At 0 the stage is skipped.
- **Distortion and drive.** Overdrive is a soft odd clip, Fold a triangle folder, Crush a bit depth falling from 16 to
  3 with a sample rate divided by up to 16, Rectify a blend from the signal to its absolute value (an octave up) and
  Fuzz a hard asymmetric clip. `drive` (plus `drive_cv_in` times its trim) gives up to 36 dB of drive. The curves are
  anti-aliased where they have an antiderivative; Crush aliases on purpose. A change of type crossfades over 64
  samples, and a 20 Hz high-pass after the stage takes out the offset of the asymmetric curves.
- **Filter.** A 12 dB per octave state-variable filter; `resonance` runs from no peak to a Q of 20 and never
  self-oscillates; the bandpass has unity gain at its centre. The cutoff moves in octaves: `follow_amount` times four
  times the follower's level (the follower reads the input with `follow_attack` and `follow_release`), `lfo_depth`
  times three times the LFO, and `cutoff_cv_trim` times `cutoff_cv_in` times four (the batch mean). The cutoff is worked
  out every sample.
- **CV out.** `env_cv_out` is the follower's level limited to 0 to 1 and `lfo_cv_out` the LFO, one value per sample.
- `mix` blends the input with the processed signal; at 0 the input passes bit for bit. Gains, squash, drive and mix are
  smoothed per batch (10 ms). No latency; nothing allocates. The LFO runs free, so the device is never skipped as idle.
- Tests: `crates/devices/src/crusher/tests.rs` (bit-exact mix 0, squash, every distortion, rectify, the four filter
  types, resonance, follower, LFO, both CV inputs, the envelope output, the type crossfade, bounds, determinism), a
  bounded property test, the bypass tests and the patch bounce in `crates/render/tests/utility_devices.rs`.

## Ensemble: `atomik.ensemble` (Effect)

A multi-voice chorus: one to eight voices read one modulated delay line of the mono sum, each with its own LFO phase and
a slightly different rate, spread across the stereo field, with the shape of the modulation bent by two curve controls.
Source: [crates/devices/src/ensemble.rs](../crates/devices/src/ensemble.rs).

Sockets: `in_l`, `in_r` (Audio in), `depth_cv_in` (CV in), `out_l`, `out_r` (Audio out). The panel is the device's
generic one.

| Key | Range | Default | Unit |
|---|---|---|---|
| `voices` | 1 to 8 | 4 | count |
| `rate` | 0.05 to 10 | 0.6 | Hz (exponential) |
| `depth` | 0 to 1 | 0.5 | percent |
| `delay` | 2 to 30 | 12 | ms (exponential) |
| `spread` | 0 to 1 | 1 | percent |
| `shape` | 0 to 1 | 0 | percent |
| `skew` | -1 to 1 | 0 | percent |
| `detune` | 0 to 1 | 0.3 | percent |
| `tone` | 1000 to 20000 | 12000 | Hz (exponential) |
| `mix` | 0 to 1 | 0.5 | percent |
| `depth_cv_trim` | -1 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- **Voices.** Voice `i` starts at phase `i` times 0.382 (the golden-ratio step, so any number of voices is spread over
  the cycle) and runs at `rate` times `1 + 0.08 * detune * o`, with `o` from -1 to +1 across the eight voices, so the
  voices drift against each other. Each reads the line at `delay` plus `depth` times 8 ms times its curve value, with a
  gain of `1 / sqrt(voices)`. With `spread` the voices are panned evenly (centre for one voice, constant power); a
  change of the voice count or of the spread crossfades over 10 ms. The wet signal is built from the mono sum of the two
  inputs; the dry signal stays stereo.
- **Curve.** The phase is bent by `skew` (`p - 0.15 * skew * sin(2 pi p)`, always increasing: the sweep hurries through
  one half of the cycle and lingers in the other), and the modulation is a blend of a sine and a triangle: `shape` 0 is
  the sine, 1 the triangle.
- **Depth CV.** `depth_cv_in` (the batch mean) times `depth_cv_trim` is added to `depth`.
- **Tone** is a one-pole low-pass on the wet signal and is out of the path at 20 kHz. `mix` 0 is the dry input bit for
  bit. Rate, depth, delay, the voice gains and the mix are smoothed per batch (10 ms). No latency.
- The device is idle (the engine skips it) once its line holds only zeros and the smoothers have arrived; the voice
  phases then move on with `idle_advance`, as `process` would move them.
- Tests: `crates/devices/src/ensemble/tests.rs` (bit-exact mix 0, one voice as a plain delay, the level swing of a tone,
  the CV, the spread, the voice-count level, the tone, the curve maths, bounds, determinism, idle skip), a bounded
  property test, the bypass tests and the patch bounce in `crates/render/tests/utility_devices.rs`.

## Saturation: `atomik.saturation` (Effect)

A one-knob stereo saturator: a smooth, slightly asymmetric tanh curve adds warmth and mostly odd
harmonics, a three-way `type` decides which part of the spectrum it works on, and an auto-level law
keeps the loudness where it was, so the knob changes the colour and not the volume. Source:
[crates/devices/src/saturation.rs](../crates/devices/src/saturation.rs).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out), `saturation_cv_in` (CV in). The two
channels are processed independently.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `saturation` | 0 (off) to 1 | 0 | percent | Linear | no |
| `type` | 0–2: keep high, neutral, keep low | 1 | choice | Linear | yes |
| `auto_level` | 0 or 1 (compensate the loudness the curve adds) | 1 | toggle | Linear | yes |
| `mix` | 0 (dry) to 1 (wet) | 1 | percent | Linear | no |
| `oversampling` | 0–2: off, 2x, 4x | 1 | choice | Linear | yes |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `saturation_cv_trim` | −1 to 1 | 0 | percent | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Behaviour (as built)

- **The knob and the curve.** `saturation` sets a drive gain `g = 15.85·(16^k − 1) / 15`: 0 at the
  bottom (a straight line) and about +24 dB into the curve at the top. The curve is the tanh
  `f(u) = (tanh(u + 0.1) − tanh 0.1) / (1 − tanh² 0.1)` applied as `f(g·x) / g`, so its slope at 0
  is 1 for every drive: a quiet signal passes untouched and a loud one is rounded off first. The
  small bias makes it asymmetric, which adds second and fourth harmonics beside the odd ones (a
  1 kHz tone at 0.3 peak and full knob shows its third harmonic well above its second). The offset
  the bias leaves is removed by an 8 Hz high-pass on the nonlinear part only (the curve's output
  minus its input), so the linear part of the signal is never filtered.
- **Off is transparent.** With `saturation` at 0 (after the CV and the 10 ms smoothing) the output
  is the dry path, at any `mix`: in neutral the input bit for bit when `oversampling` is off and
  `output` is 0 dB, and the input delayed by the latency, bit for bit, when it is on (in the keep
  types the crossover all-pass, see Type). The output settles onto the dry path through a one-batch
  crossfade once the curve's DC-blocker tail is below -140 dBFS, so there is no step; leaving 0
  does not click either.
- **Type** is a split at 400 Hz (the 24 dB per octave Linkwitz-Riley crossover of the mastering
  device: a low band and a high band that sum to an all-pass). The part that goes through the curve
  is `a·low + b·high`, and the part that passes clean is the other band of the same crossover
  (`b·low + a·high` for the keep types), never the input minus the saturated band: both LR bands
  are 6 dB down at the split, so that difference would not be the other band and the auto-level
  gain would open a notch there. With matched bands the linear sum is the all-pass whatever the
  gain, and the gain scales only the saturated band. *Neutral* saturates the whole band as one
  signal, intermodulation included, and the crossover is not in its path; *keep low* (saturated
  band: high; clean band: low) leaves the lows clean and saturates what is above 400 Hz, so its
  harmonics land above it; *keep high* (saturated: low; clean: high) leaves the highs clean and
  saturates the lows and low mids. In the keep types the dry signal for `mix` goes through the same
  all-pass (low plus high), so the mix never combs; OFF and `mix` 0 there are that all-pass signal
  (flat magnitude, not the input bit for bit). A low sine at 80 Hz makes a third harmonic in keep
  high and neutral and almost none (under 5 % of neutral's) in keep low; a 3 kHz sine is the other
  way round. The weights glide over 20 ms, so a switch is a crossfade.
- **Auto level.** With `auto_level` on, the curved part is multiplied by a gain that depends only
  on the knob and the type, never on the signal (no pumping). A table built when the device is
  created holds the gain that gives back the RMS of a sine of a reference level through the curve
  (0.18 RMS, about −15 dBFS, for neutral; for keep low and keep high the share of a typical
  programme above and below 400 Hz). Measured over the whole knob, a 997 Hz sine at that level
  stays within 0.1 dB of its value at knob 0 and pink noise (high-passed at 40 Hz) at that level
  within 1 dB. A much quieter signal stays almost linear under the curve and comes out louder at a
  high knob, a much louder one comes out quieter: the compensation is for the reference level, by
  design. Off, the gain is 1 and the level falls with the knob (the curve rounds the peaks off).
- **Oversampling** runs the curve between the halfband stages of the shared oversampler: off, 2x
  or 4x. The reported latency is **0**, **29** or **35** samples and changes with the setting, so
  the host re-aligns the delay compensation; the dry path and the clean part are delayed by the
  same amount, so `mix` stays aligned (`mix` 0 in neutral is the input delayed by the latency, bit
  for bit). Changing it while playing crossfades the old and the new path over one batch, so there
  is no dropout, and the drive lamp is left alone for that batch.
  On a 10 kHz sine at 0.5 and full knob the alias at 18 kHz is more than ten times lower at 4x
  than with oversampling off.
- **CV.** `saturation_cv_in` adds `saturation_cv_trim · cv` (the batch mean, clamped to −1..+1) to
  the knob in 0..1 and clamps the sum to 0..1. The trim is 0 until you turn it up.
- **Meter values** (the panel reads them): `drive` 0..1 (how hard the curve is working: one minus
  the ratio of the RMS after and before the curve, doubled and clamped, with a 150 ms release; 0
  when off and for a quiet signal), the peak of the input and the peak of the output (linear).
- Knob, mix, output and the auto-level gain are smoothed per batch (10 ms). Non-finite input
  samples count as 0. `process`, `set_param` (the oversampling too) and `reset` never allocate.

### Panel

A custom 1 U panel, left to right: the big SATURATION knob (eleven ticks, the ones up to the value lit,
and OFF at the minimum), a DRIVE lamp beside it that reads the `drive` meter (dark at 0, then brighter
with a wider glow), the vertical SATURATION TYPE switch (KEEP HIGH on top, NEUTRAL, KEEP LOW at the
bottom), then MIX, OUTPUT, the AUTO LEVEL toggle and the OVERSAMPLING selector. Every knob takes a drag
(one undo step, Shift for fine, Esc to restore), the wheel, a double click to reset and a right click for
the MIDI menu. On the type switch a press on a label or a position picks it, a drag steps through the
three (up is up), and the wheel and the arrow keys step without wrapping. The back has AUDIO IN, CV IN
(the `saturation_cv_in` jack with its trim knob beside it: a 1 U panel has no room under it) and AUDIO
OUT. Source: [crates/ui/src/saturation_panel.rs](../crates/ui/src/saturation_panel.rs).

### Suits

A little on the master or a drum bus in neutral thickens it; keep low on a bass or a kick adds
bite without loosening the low end; keep high on a vocal or a pad adds body without making it
harsh. Leave `auto_level` on to judge by ear, off to feel how much the curve raises the level.

## Headphone Correction: `atomik.headphone-correction` (Effect)

The last device on the master bus while you mix on headphones: it flattens the response of **your own**
headphones so the mix is heard against a neutral reference. Bypass it (or remove it) before the export: it is a
monitoring correction, not part of the mix. The device ships with no headphone data and with no target curve but
its own two; you import a file of your own. Source:
[crates/devices/src/headphone_correction.rs](../crates/devices/src/headphone_correction.rs) and
[curve.rs](../crates/devices/src/headphone_correction/curve.rs); the file reader is
[crates/device-sdk/src/headphone.rs](../crates/device-sdk/src/headphone.rs).

### Sockets

`in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out). There is no CV input. The reported latency is 0.

### Params

| Key | Range | Default | Unit | Taper | Discrete |
|---|---|---|---|---|---|
| `amount` | 0 to 2 (0 to 200 % of the correction in dB) | 1 | percent | Linear | no |
| `target` | 0–1: flat, studio | 0 | choice | Linear | yes |
| `file_kind` | 0–1: measured response, correction curve ("Data is") | 0 | choice | Linear | yes |
| `simulate` | 0 or 1 (apply the inverse) | 0 | toggle | Linear | yes |
| `auto_gain` | 0 or 1 (take the largest boost off as a preamp) | 1 | toggle | Linear | yes |
| `output` | −24 to 12 | 0 | dB | Linear | no |
| `bypass` | 0 or 1 (see [Effect bypass](#effect-bypass)) | 0 | toggle | Linear | yes |

### Meter values

Four values (`atomik_devices::headphone_correction::METERS`): `loaded` (1 when data is installed), `preamp` (the
preamp the filter applies, in dB), `boost` (the largest boost of the correction before the preamp, in dB) and
`busy` (1 while a filter is being built).

### Importing data

Right-click the device in the rack and choose **Import Headphone Data...**, then pick a file; **Remove Headphone
Data** takes it away again. Both are one undo step. In a headless session (the MCP) `session_command` with the id
`rack.headphone_import` and the file's path as `arg` does the same. The project keeps the numbers that were read, not
the path (the file name is a display name only), so a project opens on another computer with its correction. The
numbers are the root `headphone` field of the project file (format 45, ignorable, written only when a device has
data). Two formats are read, told apart by their lines:

- **A frequency response** (CSV or plain text): one `frequency, dB` pair per line, separated by a comma, a semicolon,
  a tab or spaces (with a semicolon a comma is a decimal comma). Text lines before the first number are a header;
  lines that start with `#`, `*`, `//` or `%` are comments; frequencies must rise (1 Hz to 200 kHz, levels within
  ±200 dB). A third column is read as the right channel (the second is the left), unless the header names it `phase`.
  A file of more than 4096 rows is averaged down onto a 1/96-octave grid. The numbers may be absolute (an SPL) or
  relative: the response is levelled at 1 kHz.
- **Parametric EQ text**: an optional `Preamp: -6.2 dB` line and one line per band, for example
  `Filter 1: ON PK Fc 105 Hz Gain -3.2 dB Q 0.70`. The types are `PK` (peak), `LSC`, `LS` (low shelf), `HSC`, `HS`
  (high shelf), `LP` and `HP` (second-order low and high pass). A shelf or peak without a Q takes 0.71; `OFF` bands are
  skipped; up to 64 bands. A parametric file already is a correction: `Data is` and `Target` do not apply to it.

A file that cannot be read is refused with a message that names the line, and nothing changes.

### Behaviour (as built)

- **The correction curve.** On a dB grid of 96 points per octave from 20 Hz to 20.48 kHz (held at its end values
  beyond): the response is read at the grid frequencies (linear in dB over log frequency) and smoothed over 1/12 octave
  (a parametric file is not smoothed: it is the sum of the cookbook magnitude responses of its bands at the device's
  sample rate). With `Data is` = measured response the correction is `target − (response − response at 1 kHz)`; with
  correction curve the data is the correction. The correction in dB is multiplied by `amount`, negated by `simulate`
  and limited to ±20 dB.
- **The studio target** is a gentle tilt of our own, `T(f) = 3 / (1 + (f / 120)²) − clamp(log2(f / 1000), 0, log2 10)`
  dB: a low shelf of +3 dB at the bottom (+1.5 dB at 120 Hz, under +0.3 dB above 400 Hz) and a slope of −1 dB per
  octave above 1 kHz that reaches −3.3 dB at 10 kHz and stays there. The flat target is 0 dB. No other target curve is
  built in.
- **Simulate** applies the inverse of the correction: the headphone's own deviation from the target instead of its
  correction. Heard on other headphones or on speakers it gives a rough idea of how the mix would sound on the
  imported ones. It is an approximation (a magnitude-only inverse of a smoothed curve, limited to ±20 dB; it does not
  model distortion, fit or the ear).
- **Preamp.** With `auto_gain` on, the preamp is minus the largest boost of the curve, so the correction never exceeds
  0 dB and cannot clip on its own; the applied value is the `preamp` meter. Off, the preamp is the parametric file's own
  `Preamp` (times `amount`, negated by `simulate`) and 0 dB for a response. `output` adds gain on top, smoothed over 30
  ms.
- **The filter.** The curve becomes a 4096-tap minimum-phase FIR by the real-cepstrum method on a 16384-point FFT
  (inverse FFT of the log magnitude, fold, FFT, exponential, inverse FFT; the last eighth is faded out), for either
  format, scaled by the preamp, and runs in the zero-latency partitioned convolver of the convolution reverb. A
  minimum-phase filter has the least phase shift a magnitude can have and no pre-ringing. A flat curve (amount 0, a
  response that already is the target) is an exact unit impulse.
- **Rebuilds** (new data, `amount`, `target`, `Data is`, `simulate`, `auto_gain`, a sample-rate change) take a few
  steps, at most one FFT or eight partitions per channel per batch, never a long stall; the old filter keeps sounding
  and the convolver crossfades to the new one over 256 samples, so a change does not click. The steps are counted in
  batches, so a bounce is bit-identical at any host block size, and a knob that is dragged finishes one rebuild before
  starting the next.
- **First filter and removal.** The first filter after a project opens or after the data was removed fades in over 10
  ms from the dry signal (the convolver starts from silence); removing the data fades out the same way and the device
  is the exact passthrough again, bit for bit at `output` 0 dB.
- **Stereo.** Both channels use the same curve, unless the response file has a third column: then the left and the
  right have their own.
- **Without data** the device copies its input (bit for bit at `output` 0 dB). Non-finite input samples count as 0.
  `process`, `set_param` and `reset` never allocate.
- **The curve for a panel.** `atomik_devices::headphone_correction::curve::snapshot` returns the response (levelled),
  the target, the correction and the preamp at any number of log-spaced frequencies from the stored data, a pure
  function a panel can call to draw them.

### Panel

A custom 2 U panel. On the left, under HEADPHONES, a strip names the imported data (the file's name, as stored in
the project) and its format (frequency response with its number of points, and left and right when the file has
both; or parametric EQ with its number of bands), says `building...` while a filter is being designed (meter
`busy`), and carries an IMPORT button (it always works, to pick another file) and a REMOVE (x) button (dim without
data). Under it, the graph runs 20 Hz to 20 kHz on a log axis with a dB grid whose range follows the curves (6, 12 or
24 dB each way). It draws the headphone's own RESPONSE (grey) and the TARGET (dashed), both only for a measured
response, and the CORRECTION (highlighted, with a soft fill to 0 dB): the curve the device applies, so AMOUNT
scales it, `simulate` inverts it (the curve and the legend turn to the warning colour and read SIMULATION) and the
+-20 dB limit shows. A legend names what is drawn. With no data the graph says "Import headphone data..." and a
click on it runs the import, as the IMPORT button and `rack.headphone_import` do. The curves come from
`curve::snapshot` for the data and the settings, computed when either changes (not while painting) and kept with
the panel. The line under the graph reads "MONITOR ONLY - bypass before export": a reminder only, nothing happens
automatically.

On the right, AMOUNT (0 to 200 %, the 100 % mark on its ring), OUTPUT, the AUTO GAIN toggle with the preamp the
device applies (meter `preamp`, in dB; a dash until the engine has built a filter), then the TARGET and DATA IS
selectors and the SIMULATE toggle, lit in the warning colour because it colours the sound. For parametric data
TARGET and DATA IS do not apply and are drawn dimmed (they still take a value, kept for the next response). The
knobs take drag (one merged undo step, Shift for fine, Esc restores), the wheel, a double-click for the default and
a right-click for the MIDI menu, like every control. The back has AUDIO IN and AUDIO OUT. Source:
[crates/ui/src/headphone_panel.rs](../crates/ui/src/headphone_panel.rs); the test is
[crates/ui/tests/headphone_panel.rs](../crates/ui/tests/headphone_panel.rs).

### Suits

Put it last on the master bus, import the response of the headphones you mix on (or a parametric correction made for
them), leave `auto_gain` on, and bypass it for the bounce. `simulate` is for a quick check of how the mix may translate
to those headphones from another listening position.

## Dynamic EQ: `atomik.dynamic-eq` (Effect)

A five-band stereo equaliser whose bands move with the level of the signal, or of a key signal, in
their own frequency range: a resonance is cut only while it sounds, a band is lifted only when it is
loud. Source: [crates/devices/src/dynamic_eq.rs](../crates/devices/src/dynamic_eq.rs).

### Sockets

`in_l`, `in_r` (Audio in), `sc_in_l`, `sc_in_r` (Audio in, the key; a lone connected side feeds both
channels, as on the compressor), `out_l`, `out_r` (Audio out).

### Params

Every band has the same eleven params, `bandN.<name>` for N = 1 to 5. Band 1 is a low shelf, bands 2
to 4 are bells, band 5 is a high shelf. The param ids run band by band (`band1.on` is 0,
`band2.on` is 11).

| Key (`bandN.`) | Range | Default | Unit |
|---|---|---|---|
| `on` | 0 or 1 | 0 | toggle |
| `freq` | shelves 20 to 5000 Hz (low) and 500 to 20000 Hz (high), bells 20 to 20000 Hz | 120 / 400 / 1500 / 4000 / 8000 | Hz |
| `q` | shelves 0.3 to 2, bells 0.1 to 18 | 0.707 (shelves), 1 (bells) | none |
| `gain` (static) | -24 to 24 | 0 | dB |
| `threshold` | -60 to 0 | -24 | dB |
| `range` | -24 to 24 (negative cuts, positive lifts) | -6 | dB |
| `ratio` | 1.5 to 20 | 4 | none |
| `attack` | 0.1 to 200 | 10 | ms |
| `release` | 5 to 2000 | 100 | ms |
| `source` | 0 to 1: band, key | 0 | choice |
| `channel` | 0 to 2: stereo, mid, side | 0 | choice |

Shared: `output` (-24 to 24 dB, default 0, id 55), `delta` (0 or 1, default 0, id 56: listen to what the
bands take out), `bypass` (0 or 1, id 57, see [Effect bypass](#effect-bypass)), the never-stored
`internal.analyser_live` (0 or 1, id 58) that the rack view sets for the panels on screen, and the hidden
never-stored `internal.match` (id 59) of the loudness match. Frequencies, Q, ratio,
attack and release use the exponential taper.

### Behaviour (as built)

- **A band.** A band-pass at the band's frequency (unity gain at the centre, width `q` kept between
  0.5 and 8) feeds a level follower of the rectified signal (`attack` rising, `release` falling),
  scaled by pi/2 so a sine of peak A reads A when attack and release are equal. The overshoot above
  `threshold` goes through a soft-knee curve (6 dB knee) with slope `1 - 1/ratio` and stops at
  `|range|`; with a negative `range` the band's gain falls by that much, with a positive one it rises.
  The band's gain is the static `gain` plus that dynamic part, limited to 36 dB.
- **Source.** `band` listens to the device input (not to what the other bands did), `key` to the
  key sockets band-passed at the band's own frequency; with no cable in the key sockets a band set to
  `key` listens to its input. A shelf listens around its corner frequency.
- **Channel.** `stereo` filters left and right and the detector follows the louder side, so the image
  does not move. `mid` and `side` filter one signal, `(L + R) / 2` or `(L - R) / 2`, add the change
  back (the same on both sides for mid, opposite on the two for side) and listen to that signal.
- **Smoothing.** The static gain, the frequency and the Q follow a 10 ms one-pole; the coefficients
  are RBJ sections with `f64` state, recomputed every 16 samples while something moves.
- **Delta.** With `delta` on the device plays the input minus the output of the bands (before `output`): a cut
  is heard as the part of the sound that was taken out, a lift as the same part with the opposite sign. The switch
  crossfades over 10 ms. With every band off, or with bands that have no gain and no range, the delta is exactly
  0.0, so a neutral device is silent. It covers all five bands together; to hear one band, switch the others
  off. The meter values and peaks follow what is played.
- **Bit-transparent when idle.** A band that is off, or on with a static gain and a range of exactly
  0 dB, fades out over 10 ms and is skipped with its state reset. With every band off and `output`
  at 0 dB the input is copied bit for bit (the default state). A band that comes on starts clean and
  fades in over 10 ms.
- **No latency**, no look-ahead. Non-finite input counts as 0; nothing allocates on the audio thread.
- **Meter values** (40): `[0..5)` the gain each band applies now in dB (0 for a band that is off),
  `[5..21)` the energies of 16 band-pass filters over the mono mix of the INPUT (centres from
  `atomik_devices::eq::analyser_centres`, linear power, smoothed over 50 ms), `[21..37)` the same for
  the KEY (0 without a cable), `[37]`, `[38]` the output peaks, `[39]` 1 when a cable is in the key
  sockets. The two analyser banks run only while `internal.analyser_live` is 1; the audio is the same
  either way.
- **Panel.** A plot across the top draws the spectrum of the input (and, while a cable is in the key
  sockets, of the key in another colour), the static curve (every band at its own gain, thin), the
  live curve (every band at the gain it has now, from the meter values, thick and filled), a bar from
  each handle over the reach of its range, and a numbered handle per band with a white dot where the
  band's live gain is. A handle drags its frequency (sideways) and static gain (up and down), the wheel
  over it steps the Q, a double click switches the band; every control has a tooltip. The panel is nine
  rack units tall.
- **Resonance finder (panel buttons FIND and CUT).** It is a function of this device, not a device of its own:
  the cuts it makes are ordinary bands that can be edited, switched off or automated, so nothing is gained by a
  second device that would hold the same five bands. FIND renders the range between the locators (at most 30
  seconds from its start) offline, with the renderer of a bounce, on a worker, with one tap on whatever feeds
  `in_l` and `in_r` ([crates/render/src/device_input.rs](../crates/render/src/device_input.rs)): the device hears
  exactly what it hears in playback and its own settings change nothing in it. The audio goes through
  [crates/dsp/src/resonance.rs](../crates/dsp/src/resonance.rs): the average power spectrum (Hann windows of 8192
  points, 16384 from 88.2 kHz, half-window hop, silent windows skipped), a trend of that spectrum in dB smoothed
  over a third of an octave (at least 13 bins wide, a second pass clipped to 3 dB above the first so a peak does
  not lift its own trend), and the local maxima between 50 Hz and 16 kHz that stand at least 6 dB above it. A
  peak's frequency is refined with a parabola through its three bins, its Q is its frequency over its width 3 dB
  under the top (half the prominence for a lower peak), kept within 0.7 and 18; peaks closer than a sixth of an
  octave to a stronger one are dropped and at most 12 are kept, strongest first (by height over the trend). The
  result is the same on every platform: the maths is the deterministic FFT and dB of the spectrum analyser. A
  stationary tone is found within a bin and 2 % of its frequency (the tests use 2 % or one bin, whichever is
  larger). The panel marks each resonance with a line at its frequency, a bar as wide as its Q and its rank. The
  search changes nothing in the song and is not an undo step; a plugin that cannot be built offline sounds as a
  silent stand-in. CUT takes the strongest resonances in order and sets the bells (bands 2 to 4) that are off, one
  each, in one undo step: the band on, `freq` at the resonance, `q` its Q within 1 to 18, `gain` 0, `range` minus
  its height over the trend within 3 to 12 dB, `threshold` a quarter of the way from the trend's level to the
  peak's level in the detector's scale, `ratio` 20, `attack` 8 ms, `release` 120 ms, `source` the input and
  `channel` stereo. So each cut acts only while the sound at its frequency is above the trend. A bell that is on
  is never touched; with none free CUT says so. The device itself has no find mode: `delta` is its listening aid.
- **Not built:** the EQ's low and high cut, a hold time and a look-ahead.

---

## Utility devices

Eight small devices for gain staging, stereo work, dynamics, ducking, routing and CV. Six are
effects (they end with the `bypass` param, see [Effect bypass](#effect-bypass)); the two spiders
are plain utilities. None adds latency, none allocates after construction, and all treat
non-finite input samples as 0. The maths that decides a level, a gain or a time constant is the
deterministic `log2_det` / `exp2_det`, so a bounce is bit-identical on every platform. Sources:
[tool_support.rs](../crates/devices/src/tool_support.rs) and one module per device.

### Gain Tool: `atomik.gain-tool` (Effect)

A channel-strip style utility: polarity, mono, dual pan, width, gain (a trim or a VCA fader), balance and
mute with an optional long fade, a second stereo input to add or cross-fade in, and the meters of its
panel. Source: [gain_tool.rs](../crates/devices/src/gain_tool.rs); its panel is
[gain_panel.rs](../crates/ui/src/gain_panel.rs).

Sockets: `in_l`, `in_r`, `aux_l`, `aux_r` (Audio in), `out_l`, `out_r` (Audio out), `gain_cv_in`,
`pan_cv_in`, `mute_cv_in` (CV in).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mode` | 0 to 2: gain, mix, xfade | 0 | choice |
| `gain` | -60 to 24 | 0 | dB |
| `pan` | -1 to 1 (balance) | 0 | none |
| `width` | 0 to 2 | 1 | none |
| `blend` | 0 to 1 | 0.5 | percent |
| `mute` | 0 or 1 | 0 | toggle |
| `gain_cv_trim` | -1 to 1 | 1 | percent |
| `pan_cv_trim` | -1 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |
| `fade` | 0 to 60000 (shown in seconds) | 0 | ms |
| `invert_l`, `invert_r` | 0 or 1 | 0 | toggle |
| `mono` | 0 or 1 | 0 | toggle |
| `pan_l` | -1 to 1 | -1 | none |
| `pan_r` | -1 to 1 | 1 | none |
| `pan_law` | 0 to 3: 0 dB, -3 dB, -4.5 dB, -6 dB | 1 | choice |
| `fader_mode` | 0 to 1: Trim, VCA | 0 | choice |
| `peak_reset` | 0 or 1 (momentary) | 0 | toggle |
| `peak_auto` | 0 or 1 | 0 | toggle |

- **Order.** Polarity, mono, the aux input, dual pan, width, then gain, balance and the mute fade. Every
  stage that is neutral is skipped or multiplies by exactly 1, so a project saved before the upgrade
  sounds bit for bit the same. Polarity, mono, gain, balance, width, blend and the pan matrix are
  smoothed per batch over 10 ms, so switching never clicks.
- **Modes.** gain: the input. mix: the input plus the aux input at the `blend` level. xfade: a linear
  cross-fade from the input to the aux input.
- **Polarity and mono.** `invert_l` and `invert_r` flip the sign of that input channel. `mono` replaces
  both channels by `(L + R) / 2`.
- **Dual pan.** The left input is placed at `pan_l` and the right input at `pan_r`; the default (hard
  left, hard right) is the identity. `pan_law` sets the level at the centre: 0 dB (unity), -3 dB
  (constant power, the default), -4.5 dB, -6 dB (linear). At the extremes every law is exactly hard left
  or right. **Width** is mid/side width and is skipped at exactly 1.
- **Gain** is `gain` plus the CV (`gain_cv_trim` times the CV times 24 dB). **Trim** uses it as it is,
  -60 to +24 dB. **VCA** uses only the -inf to 0 dB half: `gain` at -60 is silence (the CV is ignored)
  and anything above it is `min(gain + CV, 0 dB)`, so the fader never boosts. **Balance** is unity at
  the centre and lowers the far side linearly to silence; its CV adds to `pan` as in
  [the CV trim convention](#cv-inputs-the-trim-convention).
- **Mute** is `mute` or a gate on `mute_cv_in` (above 0.5 mutes, below 0.3 releases). With `fade` at 0
  the gain ramps to 0 over 10 ms. With `fade` above 0 the gain falls in equal dB steps over exactly
  `fade` milliseconds to -90 dB and then to exact silence, and a fade reversed half way takes half as
  long.
- **Meters** (`meter_values`, 8 values): input peak L and R and output peak L and R (linear, the peak of
  the last 16 batches), the held output peak in dB (the maximum since the last reset, -120 when none),
  signal present (input above -60 dBFS), CV active (a connected CV input moved in the last 16 batches)
  and fading (1 during a mute fade). A rising edge of `peak_reset` clears the hold; `peak_auto` also
  clears it every 3 s of audio.
- **Panel.** A 3 U strip (see [gain_panel.rs](../crates/ui/src/gain_panel.rs)): the SIGNAL, CV and FADING
  lamps, MUTE and its FADE knob, the input meter, the big horizontal gain fader, the output meter, the
  mode and BLEND knob (only while the mode blends) and the TRIM / VCA switch, the polarity and MONO
  switches, the peak hold readout with RESET and AUTO, PAN L, PAN R, the pan law, BALANCE and WIDTH. The
  fader scale follows `fader_mode`: Trim marks -60 to +24 dB, VCA -inf to 0 dB with -inf at the left end.
  A drag is one undo step, Shift is fine, a double click puts it back to 0 dB. RESET does not store
  anything: the app sends the device 1 and, two frames later, 0, so there is no undo step. The back has
  the audio in, the aux in, the three CV jacks (with the two trims under their jacks) and the audio out.
- No latency, no allocation after construction; non-finite input samples count as 0.

### Stereo Tool: `atomik.stereo-tool` (Effect)

A dual-band stereo imager: polarity, phase rotation, a width for the lows and one for the highs, solo, balance,
mono and mid/side conversion, with correlation meters, CV and an output per band.
Source: [stereo_tool.rs](../crates/devices/src/stereo_tool.rs).

Sockets: `in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out), `lo_width_cv`, `hi_width_cv`, `xover_cv` (CV in),
`lo_out_l`, `lo_out_r`, `hi_out_l`, `hi_out_r` (Audio out, each band after its width).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mode` | 0 to 2: stereo, encode, decode | 0 | choice |
| `invert_l`, `invert_r` | 0 or 1 | 0 | toggle |
| `width` (the high band) | 0 to 2 | 1 | none |
| `low_bypass` (X-over) | 20 to 6000 (20 = no split) | 20 | Hz |
| `balance` | -1 to 1 | 0 | none |
| `mono` | 0 or 1 | 0 | toggle |
| `rotate` | 0 to 180 (degrees) | 0 | none |
| `rotate_hz` | 20 to 1000 | 100 | Hz |
| `bypass` | 0 or 1 | 0 | toggle |
| `lo_width` | 0 to 2 | 1 | none |
| `solo` | 0 to 2: normal, lo, hi | 0 | choice |
| `lo_width_cv_trim`, `hi_width_cv_trim`, `xover_cv_trim` | -1 to 1 | 0 | percent |

- **Order:** polarity, rotation, the split at the X-over, the width of each band, the sum, solo, balance, the
  mid/side mode, then mono. Encode writes `(L + R) / 2` to `out_l` and `(L - R) / 2` to `out_r`; decode reads them
  back as mid and side.
- **Mono** is the last stage: both outputs become `(L + R) / 2` of what the mode produced (10 ms
  ramp), so the output is mono in every mode, an encoded signal included.
- **Two bands.** Above 20.5 Hz the signal is split by a fourth-order Linkwitz-Riley crossover at the X-over
  frequency. `width` widens the band above it, `lo_width` the band below it; at 1 a band is left as it was, so the
  bass stays centred when the high width grows. At 20.5 Hz or below there is no split: the whole signal is the
  high band, `width` applies to all of it, `lo_width` does nothing and the low outputs are silent. Both widths at 1
  skip the stage, which is the input bit for bit. The key `low_bypass` is the one of the first release, where the
  knob was called Low bypass.
- **Solo** plays the low band alone or the high band alone (each after its width), after the sum and before
  balance. With no split solo lo is silence and solo hi is everything. A switch ramps over 10 ms.
- **Meters.** Per band, after its width: a correlation from -1 (opposite) through 0 to +1 (mono), smoothed over
  about 300 ms at any sample rate and 0 when the band is silent, and an ACTIVE flag that is on while the band has
  signal (above about -60 dBFS) and a width other than 1. Meter values, in order: low correlation, high
  correlation, low active, high active, split on.
- **CV.** `lo_width_cv` and `hi_width_cv` add `trim * cv * 2` to a width (the sum clamped to 0 to 2);
  `xover_cv` multiplies the X-over by `2^(trim * cv * 4)`, smoothed over 20 ms and kept within 20.6 Hz to 6 kHz.
  The trims default to 0, so a CV does nothing until it is turned up. The X-over CV needs a split: it neither
  creates nor ends one. CV is read as the mean of each 64-sample batch.
- **Rotation.** `rotate` turns the phase of both channels by that angle at `rotate_hz` with a first-order
  all-pass: the level is the same at every frequency, the turn is smaller below `rotate_hz` and larger above
  it (up to 180 degrees), and 180 is a polarity inversion (`-x` exactly). It reshapes the waveform of a bass
  or a kick without changing what it sounds like alone, and so changes how it adds to the other one (the
  Kick and Bass Check in the Analyze menu uses it, and finds an angle for you). At 0 the stage is skipped.
  The angle and the frequency switch at once, like the mode, so set them with the signal stopped.
- The rotation and band params and sockets were added after the first release, after the original ones and
  (for ids 10 and up) after `bypass`: a project from before them plays the same bits.
- **Panel.** A 3 U panel of its own (see [stereo_panel.rs](../crates/ui/src/stereo_panel.rs)). The top row reads
  left to right: LO BAND (a big width knob with a MONO, ORIGINAL (top) and WIDE scale, an ACTIVE lamp and a
  correlation bar from -1 to +1 with the centre marked), X-OVER (a big knob from 20 Hz, where it reads `off`, to
  6 kHz, with a SPLIT lamp), HI BAND (the same, for `width`) and SOLO (three radio buttons: SOLO HI BAND, SOLO LO
  BAND, NORMAL). The row under it has POLARITY (the two switches), ROTATE and its frequency, BALANCE, M/S MODE and
  the MONO switch. The lamps and bars read the meter values above. Every knob follows the usual gestures: a drag
  is one undo step, Shift is fine, Esc puts it back, the wheel steps it, a double click resets it and a right
  click opens its MIDI menu; a press on a SOLO button picks it. The back has AUDIO IN, AUDIO OUT, CV IN (three
  jacks, each with its trim knob under it, on the back only) and BAND OUTPUTS (low L and R, high L and R).
- Both widths 1, balance 0, polarity and mono off, rotation 0, mode stereo, solo normal: the output is the
  input bit for bit.

### Gate: `atomik.gate` (Effect)

A stereo gate and downward expander with a sidechain key.
Source: [gate.rs](../crates/devices/src/gate.rs).

Sockets: `in_l`, `in_r`, `sc_in_l`, `sc_in_r` (Audio in), `out_l`, `out_r` (Audio out),
`gr_cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `threshold` | -80 to 0 | -40 | dB |
| `range` | 0 to 90 | 60 | dB |
| `hold` | 0 to 2000 | 50 | ms |
| `attack` | 0.1 to 100 | 1 | ms |
| `release` | 5 to 2000 | 150 | ms |
| `expander` | 0 or 1 (2:1 downward expansion instead of a fixed range) | 0 | toggle |
| `sc_enable` | 0 or 1 | 0 | toggle |
| `sc_hp` | 20 to 1000 | 20 | Hz |
| `sc_lp` | 1000 to 20000 | 20000 | Hz |
| `bypass` | 0 or 1 | 0 | toggle |

- The key is the sidechain input (with `sc_enable` and a cable) or the input, filtered by the
  two key filters, then linked over both channels. It is the gate of `atomik_dsp` in its
  deterministic mode (the channel strip keeps its own maths and its golden renders).
- `gr_cv_out` is `1 - gain`: 0 while open. Meter values: input peak, output peak, attenuation (dB).

### Gate + Compressor: `atomik.dynamics` (Effect)

A gate followed by a compressor, with input gain, makeup and mix.
Source: [dynamics.rs](../crates/devices/src/dynamics.rs).

Sockets: `in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out), `gr_cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `in_gain` | -24 to 24 | 0 | dB |
| `gate_threshold` | -80 to 0 (-80 = gate off) | -80 | dB |
| `gate_range` | 0 to 90 | 40 | dB |
| `gate_release` | 5 to 2000 | 150 | ms |
| `threshold` | -60 to 0 | 0 | dB |
| `ratio` | 1 to 20 | 1 | none |
| `knee` | 0 to 24 | 6 | dB |
| `attack` | 0.1 to 200 | 10 | ms |
| `release` | 5 to 2000 | 150 | ms |
| `makeup` | 0 to 24 | 0 | dB |
| `mix` | 0 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- Signal: input gain, gate (fixed 20 ms hold, 1 ms attack), stereo-linked peak compressor with
  the soft-knee curve and dB-domain ballistics, makeup; the mix blends with the input before the
  input gain. `gr_cv_out` is the compressor's `1 - gain`. At the defaults the output is the input
  bit for bit.

### Sidechain Tool: `atomik.duck` (Effect)

Pumping and ducking from the song position, from the hits of a key, from the key's level, or along a
hand-drawn curve. Source: [duck.rs](../crates/devices/src/duck.rs); the curve maths is in
[duck_curve.rs](../crates/dsp/src/duck_curve.rs), the learning in
[duck_learn.rs](../crates/dsp/src/duck_learn.rs) and the panel in
[duck_panel.rs](../crates/ui/src/duck_panel.rs).

Sockets: `in_l`, `in_r`, `sc_in_l`, `sc_in_r` (Audio in), `out_l`, `out_r` (Audio out),
`duck_cv_out` (CV out), `notes_in` (Notes in, starts the curve).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mode` | 0 to 3: pump, trigger, classic, curve | 0 | choice |
| `rate` | 0 to 3: 1/2, 1/4, 1/8, 1/16 (pump) | 1 | choice |
| `depth` | 0 to 1 | 0.8 | percent |
| `attack` | 0.1 to 50 | 2 | ms |
| `time` | 10 to 2000 | 250 | ms |
| `curve` | 0.25 to 4 | 1 | none |
| `threshold` | -60 to 0 (trigger, classic, curve) | -30 | dB |
| `send` | 0 or 1 (audio untouched, only the CV moves) | 0 | toggle |
| `length` | 0 to 4: 1/16, 1/8, 1/4, 1/2, 1 bar (curve) | 2 | choice |
| `trigger` | 0 to 2: key, notes, key or notes (curve) | 2 | choice |
| `band` | 0 or 1 (duck only the low band) | 0 | toggle |
| `band_freq` | 30 to 600 (band) | 120 | Hz |
| `bypass` | 0 or 1 | 0 | toggle |
| `hidden.curve_n` | 0 to 8 points, 0 for the built-in curve | 0 | none |
| `hidden.curve_pN_x`, `_y`, `_bend` | N = 1 to 8: position 0 to 1, dip 0 to 1, bend -64 to 64 | 0 | none |

- The audio is multiplied by `1 - depth * dip`. The dip falls to 1 over `attack`, then recovers
  over `time`, bent by `curve` (1 is a straight line, above 1 it hangs low).
- **pump** restarts the curve every `rate` of the song, computed from the transport position of
  the batch alone, so a locate and a bounce give the same gain; it is open while stopped.
  **trigger** restarts it when the key (the sidechain, else the input) crosses `threshold` (a hit
  during a curve continues from the current dip). **classic** follows the key level, 12 dB over
  the threshold ducking the full depth.
- **curve** plays a drawn curve of up to eight points over `length` (a note value, or one bar of the
  meter at that moment, counted in song time, so it follows tempo changes) from every trigger: a hit
  on the key as in trigger mode, a note-on at `notes_in`, or either, as `trigger` says. With the
  trigger on notes the key is not read, so the ducked signal never triggers itself. Between two points
  the line runs `y0 + (y1 - y0) * shape`, with the shape of the first point's `bend` (the bend of an
  automation segment: 0 is straight, a positive bend eases in, a negative one eases out). Before the
  first point and after the last the curve holds the end values, so after its end it holds its last
  value until the next hit. The first and last point sit at the left and right edge and `y` is the
  dip: 0 is no ducking, 1 the full `depth`. The panel draws the gain, with the top as no ducking.
- **Retrigger.** A hit during a curve enters the new curve where it first reaches the dip that is
  playing, so a double kick never lifts the gain: the gain only moves down, or on along the curve. A
  curve that never gets as high as the dip fades the difference out over the rest of its length.
- **band** ducks only the part of the signal under `band_freq`: a Linkwitz-Riley split (24 dB per
  octave), the low band times `1 - depth * dip`, the bands added again. Added back unducked the pair
  is an allpass, so the level of every frequency is the input's and only the phase turns around the
  split; with `band` off the output at rest is the input bit for bit. A tone several octaves above
  the split changes by the leak of the low-pass only (under -80 dB at five octaves). It works in
  every mode.
- **Hidden params.** The points are stored in the `hidden.*` params, which belong to the panel's
  editor: they are saved and undone with the device and its patches, but no knob, macro, automation
  lane, MIDI mapping or search result offers them (`atomik_model::console::is_hidden_param`). A
  device with no stored points draws and plays the built-in curve (a fall to full over four percent
  of the length, then a smooth recovery); the first edit on the panel writes the points out.
- **Panel.** The curve is drawn across the top of the panel. Drag a point; drag the line between two
  points to bend that segment so the line follows the pointer; click on empty plot to add a point (up
  to eight); double-click a point that is not the first or last to remove it. Escape puts a drag
  back. A running curve shows its position and the dip as a line and a dot. LEARN listens to the
  range between the locators (at most 30 s) at the key (the sidechain cable, else the input), finds
  the hits, averages their envelopes over `length` and puts the curve and the curve mode into the
  device in one undo step. Four factory patches draw curves of their own.
- `duck_cv_out` is `depth * dip`. In pump, trigger and classic mode the curve is set by `attack`,
  `time` and `curve`. The meter values are the dip and the position along the curve (1 when idle or
  in another mode).

### Envelope Filter: `atomik.env-filter` (Effect)

A state-variable filter whose cutoff an ADSR sweeps, started by a gate, notes or the input level.
Source: [env_filter.rs](../crates/devices/src/env_filter.rs).

Sockets: `in_l`, `in_r` (Audio in), `notes_in` (Notes in), `gate_cv_in` (CV in), `out_l`,
`out_r` (Audio out), `env_cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mode` | 0 to 3: lowpass, bandpass, highpass, notch | 0 | choice |
| `cutoff` | 20 to 20000 | 400 | Hz |
| `resonance` | 0 to 1 | 0.3 | percent |
| `amount` | -6 to 6 | 3 | octaves |
| `attack` | 0.1 to 2000 | 5 | ms |
| `decay` | 1 to 5000 | 250 | ms |
| `sustain` | 0 to 1 | 0 | percent |
| `release` | 1 to 5000 | 250 | ms |
| `trigger` | 0 to 1: gate or notes, input level | 0 | choice |
| `threshold` | -60 to 0 (input level trigger) | -30 | dB |
| `mix` | 0 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- The cutoff is `cutoff * 2^(amount * envelope)`, refreshed every 8 samples. The gate is the
  CV (high above 0.5, low under 0.3) or any held note; with `trigger` on the input level, the
  input peak against `threshold` (re-arming 6 dB lower). `env_cv_out` is the envelope, 0 to 1.
- A step-gated variant is not a mode: the step sequencer and CV sequencer gate it through
  `gate_cv_in`.

### Auto-Filter: `atomik.auto-filter` (Effect)

A state-variable filter whose cutoff an LFO and the input level sweep.
Source: [auto_filter.rs](../crates/devices/src/auto_filter.rs).

Sockets: `in_l`, `in_r` (Audio in), `cutoff_cv_in`, `depth_cv_in`, `rate_cv_in` (CV in), `out_l`,
`out_r` (Audio out), `lfo_cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mode` | 0 to 3: lowpass, bandpass, highpass, notch | 0 | choice |
| `slope` | 0 to 1: 12 dB, 24 dB | 0 | choice |
| `cutoff` | 20 to 20000 | 800 | Hz |
| `resonance` | 0 to 1 | 0.35 | percent |
| `depth` | 0 to 1 | 0.5 | percent |
| `rate` | 0.02 to 20 | 1 | Hz |
| `sync` | 0 or 1 | 0 | toggle |
| `division` | 0 to 11: 1/32 up to 1/1 (triplets and dotted values between) | 8 (1/4) | choice |
| `shape` | 0 to 4: sine, triangle, saw, square, sample and hold | 0 | choice |
| `spread` | 0 to 1 | 0 | percent |
| `follow` | -1 to 1 | 0 | percent |
| `mix` | 0 to 1 | 1 | percent |
| `cutoff_cv_trim`, `depth_cv_trim`, `rate_cv_trim` | -1 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- The cutoff is `cutoff * 2^(4 * (depth * lfo + follow * level + trim * cutoff_cv))`, refreshed
  every 8 samples; `slope` 24 dB runs a second filter behind the first. `notch` is the sum of the
  low-pass and high-pass outputs, `bandpass` has unity gain at the centre.
- With `sync` on, a playing transport sets the LFO phase from the song position (a locate and a
  bounce give the same sweep); stopped, it runs free at the note value of the tempo. `spread` puts
  the right channel up to half a cycle behind. `follow` reads the input peak from -50 dBFS (0) to
  0 dBFS (1). `rate_cv_in` multiplies the free rate by up to 8 either way.
- The output is soft-limited above +-4 (12 dB over full scale) and unchanged below it.
  `lfo_cv_out` is the left LFO, -1 to 1. No latency.

### Transient Shaper: `atomik.transient-shaper` (Effect)

Raises or lowers the attack and the sustain of a signal whatever its level.
Source: [transient_shaper.rs](../crates/devices/src/transient_shaper.rs).

Sockets: `in_l`, `in_r` (Audio in), `attack_cv_in`, `sustain_cv_in` (CV in), `out_l`, `out_r`
(Audio out), `transient_cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `attack` | -1 to 1 | 0 | percent |
| `sustain` | -1 to 1 | 0 | percent |
| `fast` | 0.5 to 30 | 5 | ms |
| `slow` | 10 to 500 | 50 | ms |
| `threshold` | -90 to -20 | -70 | dB |
| `output` | -24 to 12 | 0 | dB |
| `mix` | 0 to 1 | 1 | percent |
| `attack_cv_trim`, `sustain_cv_trim` | -1 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- Two followers of the stereo-linked power, one with the `fast` and one with the `slow` time
  constant, give a difference `d` in dB. An onset makes `d` positive, a decaying tail negative and a
  steady tone zero, so the same settings work at any level. The gain in dB is
  `attack * clamp(d, 0, 12) + sustain * clamp(-d, 0, 12) + output`, never more than +18 dB. Power
  under `threshold` reads as `threshold`, so a noise floor does not move the gain.
- The CV inputs add `trim * cv` to `attack` and `sustain` (the batch mean). `transient_cv_out`
  is the attack part of `d` scaled to 0 to 1. With both amounts at 0 and `output` at 0 the signal
  passes bit for bit. No latency: the first milliseconds of an onset are shaped as the fast
  follower rises.

### De-esser: `atomik.de-esser` (Effect)

Turns down sibilance in its own band, or across the whole signal.
Source: [de_esser.rs](../crates/devices/src/de_esser.rs).

Sockets: `in_l`, `in_r` (Audio in), `freq_cv_in` (CV in), `out_l`, `out_r` (Audio out), `gr_cv_out`
(CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `freq` | 1000 to 16000 | 6500 | Hz |
| `q` | 0.5 to 8 | 2 | none |
| `threshold` | -60 to 0 | -30 | dB |
| `ratio` | 1.5 to 20 | 6 | none |
| `range` | 0 to 24 | 12 | dB |
| `attack` | 0.05 to 20 | 0.5 | ms |
| `release` | 5 to 500 | 40 | ms |
| `mode` | 0 to 1: split, wideband | 0 | choice |
| `listen` | 0 or 1 | 0 | toggle |
| `freq_cv_trim` | -1 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- A band-pass at `freq` with unity gain at the centre feeds a level follower (the louder channel
  wins, so the image stays put). The reduction is `(level - threshold) * (1 - 1/ratio)` dB, at
  most `range`. In `split` mode the band is subtracted by the share that is turned down, so
  nothing outside the band moves and a quiet signal passes bit for bit; `wideband` turns the whole
  signal down; `listen` plays the band the detector hears.
- `freq_cv_in` moves the centre by `trim * cv * 2` octaves. `gr_cv_out` is `1 - gain`. No latency.

### Tuner: `atomik.tuner` (Effect)

A chromatic tuner that passes the audio through. The panel shows the note, the deviation in cents
on a needle scale and the frequency, as the audio track's tuner does.
Source: [tuner.rs](../crates/devices/src/tuner.rs).

Sockets: `in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mute` | 0 or 1 | 0 | toggle |
| `ref` | 415 to 466 | 440 | Hz |
| `bypass` | 0 or 1 | 0 | toggle |

- The outputs are the inputs bit for bit, with no latency; with `mute` on they ramp to silence
  over 5 ms, so an instrument can be tuned in silence. The device keeps the newest frames in a scope
  tap and the app runs the pitch analysis from it on its own thread (the same two-stage tracker as
  the audio track's tuner), against `ref` shifted by the project's master tune. A bypassed tuner
  freezes its display.
- The panel analyses the louder of the two channels and reads the note of a single clear pitch;
  a chord or noise reads nothing, and the last note stays on the display, dimmed, for a moment
  after the signal fades.

### Pitch Shifter: `atomik.pitch-shifter` (Effect)

A real-time pitch shifter of up to an octave either way with a fixed, reported latency.
Source: [pitch_shifter.rs](../crates/devices/src/pitch_shifter.rs).

Sockets: `in_l`, `in_r` (Audio in), `pitch_cv_in` (CV in), `out_l`, `out_r` (Audio out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `semitones` | -12 to 12 | 0 | semitones |
| `cents` | -50 to 50 | 0 | cents |
| `quality` | 0 to 4: fast, balanced, smooth, voice, studio | 1 | choice |
| `mix` | 0 to 1 | 1 | percent |
| `pitch_cv_trim` | -1 to 1 | 1 | percent |
| `formant` | -12 to 12 | 0 | semitones |
| `preserve` | 0 or 1 | 1 | toggle |
| `range` | 0 to 2: low, mid, high | 1 | choice |
| `bypass` | 0 or 1 | 0 | toggle |

The first three qualities are the time-domain shifter described next; `voice` and `studio` are two engines with
formant control, described after the latency table.

- A read head runs through a ring buffer at `2^(shift / 12)` input samples per output sample. Before
  it runs into the write head (a shift up) or too far from it (a shift down) it jumps by about
  `2 X` samples and the old and new heads are cross-faded over `X` samples with a raised cosine.
  The landing is searched within `X` samples either side with the normalised cross-correlation of the
  mono sum (a coarse pass at every fourth sample, a fine pass around the best), so the two signals
  are in phase during the fade; both channels jump together, so the image is kept. Pitched
  sounds shift cleanly; a dense mix shifts with some roughness at the jumps.
- `semitones` and `cents` add up (clamped to +-12 semitones); `pitch_cv_in` adds
  `pitch_cv_trim * cv * 12` semitones. `mix` blends the dry input, delayed by the latency so it stays
  aligned.
- **Latency.** The delay stays between `X + 4` and `4 X + 4` samples. `latency_frames` is the
  middle, `5 X / 2 + 4`, which is exactly the delay at a shift of zero: the head then stands still
  and the output is the input delayed by that many samples, bit for bit. With a shift the delay
  moves around that value, so the delay compensation lines the device up on average. A shift that
  returns to zero while the head is away from the middle brings it home with one more cross-fade
  (without the search), so the output is exact again within `2 X` samples.

| `quality` | `X` | Latency at 48 kHz |
|---|---|---|
| fast | 3 ms | 364 samples (7.6 ms) |
| balanced | 6 ms | 724 samples (15.1 ms) |
| smooth | 10 ms | 1204 samples (25.1 ms) |

The latency follows `quality` (the device reports a variable latency); changing the quality
restarts the device with empty buffers.

**Formants: the `voice` and `studio` engines.** Shifting a voice by resampling moves its formants (the spectral
envelope that makes a vowel) with the pitch, and it turns into a chipmunk or a giant. These two qualities keep the
envelope where it was while the pitch moves, or move it on its own. `preserve` (on by default) keeps the formants
where they were while the pitch moves; off, they follow the pitch like a transposed recording. `formant` moves them
on top of that, from an octave down to an octave up. The three time-domain qualities ignore `preserve`, `formant`
and `range`.

- **`voice`.** Pitch-synchronous overlap-add grains for a single voice or instrument: the engine of the
  [Pitch Correction](#pitch-correction-atomikpitch-correction-effect), driven with the fixed ratio of `semitones` and
  `cents`. `range` (low 70 to 700 Hz, mid 110 to 1000 Hz, high 200 to 1600 Hz) names the pitches looked for and
  sets the latency: 2130, 1382 and 792 samples at 48 kHz. The formants move at most 1.5 times up and an octave
  down. Sound that is not voiced (breath, consonants) passes unshifted. Source:
  [psola_rt.rs](../crates/dsp/src/psola_rt.rs).
- **`studio`.** A phase vocoder for any material, a chord or a full mix included: frames of 2048 samples at 48 kHz
  (a frame is about 43 ms) at a hop of a quarter frame, a bin's frequency found from its phase advance, each bin
  moved to `round(bin * ratio)` with its frequency scaled, and, to keep the formants, each bin multiplied first by
  `E(k r / s) / E(k)` for the spectral envelope `E` found by cepstral liftering (`r` the pitch ratio, `s` the
  formant factor: 1 with `preserve`, `r` without, times the `formant` move). The latency is one frame, 2048 samples
  at 48 kHz (43 ms), whatever the shift. The two channels are shifted on their own, so a very wide stereo image
  can blur a little. Source: [pv_rt.rs](../crates/dsp/src/stretch/pv_rt.rs).
- In both, `mix` blends the dry input delayed by the engine's latency so it stays aligned, and a shift of zero with
  the formants unmoved sends the sound through unchanged (delayed, to rounding). Both are deterministic and
  allocation-free after `prepare`.
- Tests: `crates/devices/src/pitch_shifter/tests.rs` (the reported latency against the measured one, the pitch, the
  formants kept, followed and moved, the dry mix, repeatability, bounds), `crates/dsp/src/stretch/pv_rt/tests.rs`,
  and the delay compensation in `crates/render/tests/fx_pdc.rs`.

### Pitch Correction: `atomik.pitch-correction` (Effect)

Real-time pitch correction of a voice or a monophonic instrument: it follows the pitch of the input, finds the nearest
note of a scale (or a note you play) and moves the sound there while keeping its formants, with a reported latency.
Source: [pitch_correction.rs](../crates/devices/src/pitch_correction.rs); the engine is
[psola_rt.rs](../crates/dsp/src/psola_rt.rs) and its pitch tracker [pitch_rt.rs](../crates/dsp/src/pitch_rt.rs).

Sockets: `in_l`, `in_r` (Audio in), `notes_in` (Notes in), `out_l`, `out_r` (Audio out). The panel is the device's
generic one.

| Key | Range | Default | Unit |
|---|---|---|---|
| `scale` | 0 to 15: the piano roll's scale list | 0 (Chromatic) | choice |
| `root` | 0 to 11: C to B | 0 | choice |
| `scale.source` | 0 to 3: device, song, chord, named | 0 | choice |
| `scale.id` | 0 to 255 | 0 | count |
| `retune` | 1 to 1000 | 40 | ms (exponential) |
| `amount` | 0 to 1 | 1 | percent |
| `humanize` | 0 to 1 | 0.3 | percent |
| `formant` | 0 to 1 | 1 | percent |
| `range` | 0 to 2: low, mid, high | 1 | choice |
| `mix` | 0 to 1 | 1 | percent |
| `ref` | 415 to 466 | 440 | Hz (A4) |
| `bypass` | 0 or 1 | 0 | toggle |

- **How it works.** A tracker reads the period of the mono sum of the input every 5 ms (a two-stage tracker: a
  normalised difference at 12 kHz to find the period, a normalised correlation at the full rate to refine it; a
  harmonic of a strong resonance is not taken for the pitch, and a jump of an octave is believed only when the next
  reading agrees). One mark per period is laid on the positive peaks of the low-passed sound. The sound is cut into
  Hann grains two periods long around the marks and overlap-added at marks spaced `period / ratio` apart, the grain
  of the nearest mark each time (pitch-synchronous overlap-add). Both channels take the same grains. At a ratio of 1
  the sound comes back as it went in.
- **Target.** The sung pitch is a fractional key (A4 is `ref`). The target is the key of the scale nearest to it, with
  a hysteresis of 0.2 semitone so a pitch on the border of two notes does not chatter. `scale` and `root` are the
  device's own scale; `scale.source` song uses the song key at the playhead, chord the tones of the song's chord at the
  playhead (the key where no chord holds), named the song scale with the id `scale.id`; a source that holds nothing
  leaves the device on its own scale.
- **Notes.** Notes on `notes_in` narrow the scale to the pitch classes held: one held note is the target in whatever
  octave you play it (the voice goes to the nearest octave of it), a chord offers its tones. With no note held the scale
  applies again. A note acts at the frame of the sound it arrives on, so a played line follows a sung line.
- **Retune** is the time the correction takes to follow its target: 1 ms is hard, instant tuning, a slow setting lets
  the pitch glide into the note. **Amount** scales the correction (0 passes the pitch unchanged).
- **Humanize** splits the deviation from the target into a slow part (the note's own centre, followed over about 150 ms)
  and a fast part (vibrato, scoops). The output keeps `humanize` of the fast part: 0 flattens the pitch onto the target,
  1 moves only the centre of the note and leaves the vibrato alone.
- **Formant.** At 1 the grains are not resampled, so the spectral envelope (the vowel) stays where it was while the
  harmonics move. Below 1 the grains are read at the speed `ratio^(1 - formant)`: at 0 the envelope follows the pitch
  as in a transposed recording.
- **Range** names the pitches looked for: low 70 to 700 Hz, mid 110 to 1000 Hz, high 200 to 1600 Hz. The sound is
  delayed by 3 periods of the lowest pitch plus a block and a margin, which is the **latency**:
  2130, 1382 and 792 samples at 48 kHz (44, 29 and 16.5 ms). It is reported to the song's delay compensation
  (`variable_latency`), and a change of `range` restarts the device. Sound that is not voiced (breath, consonants,
  silence) passes unchanged with the same delay, and fades in and out of the corrected sound over 5 ms. `mix` blends the
  dry input, delayed to line up.
- Deterministic (the same input gives the same bits at any block size); allocation-free after `prepare`.
- Tests: `crates/dsp/src/pitch_rt.rs` and `crates/dsp/src/psola_rt/tests.rs` (the tracker, the engine on synthetic voiced
  sounds: pitch, formants, identity at ratio 1, repeatability) and `crates/devices/src/pitch_correction/tests.rs` (notes
  of the scale, chromatic, amount, retune, held notes, song key and chord, humanize, formants, the reported latency
  against the measured one for each range, the dry mix, bounds), a bounded property test, the bypass tests, the patch
  bounce in `crates/render/tests/utility_devices.rs` and the delay compensation in `crates/render/tests/fx_pdc.rs`.

### Rotary Speaker: `atomik.rotary-speaker` (Effect)

A rotating-speaker cabinet: a horn rotor and a drum rotor in front of two microphones.
Source: [rotary_speaker.rs](../crates/devices/src/rotary_speaker.rs).

Sockets: `in_l`, `in_r` (Audio in), `speed_cv_in` (CV in), `out_l`, `out_r` (Audio out),
`horn_cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `speed` | 0 to 2 (Stop, Slow, Fast) | 1 | choice |
| `horn_slow`, `horn_fast` | 0.3 to 2, 3 to 10 | 0.8, 6.7 | Hz |
| `drum_slow`, `drum_fast` | 0.2 to 1.5, 3 to 8 | 0.7, 5.8 | Hz |
| `horn_ramp` | 50 to 3000 | 600 | ms |
| `drum_ramp` | 200 to 8000 | 2500 | ms |
| `crossover` | 200 to 1600 | 800 | Hz |
| `drive` | 0 to 1 | 0.2 | percent |
| `doppler` | 0 to 1 | 0.6 | percent |
| `tremolo` | 0 to 1 | 0.5 | percent |
| `spread` | 0 to 1 | 1 | percent |
| `mix` | 0 to 1 | 1 | percent |
| `bypass` | 0 or 1 | 0 | toggle |

- The two inputs are summed to one source, driven through a soft clipper (`drive` 0 is bit-exact
  off), split at `crossover` (24 dB per octave, the bands add up flat) and fed to the two rotors:
  the high band to the horn, the low band to the drum.
- Each rotor turns at the speed `speed` picks. A change of speed runs up or down with a one-pole
  approach of `horn_ramp` or `drum_ramp` milliseconds, so the heavier drum follows the horn.
  A `speed_cv_in` above 0.5 (back to the knob below 0.3) forces Fast: a gate is a speed switch.
  After a reset the rotors start at their target speed. `horn_cv_out` is the sine of the horn
  angle.
- At each microphone the rotor gives a Doppler delay (a fixed 0.4 ms, moved by up to half of
  0.6 ms for the horn and 0.8 ms for the drum times `doppler`, so the pitch rises as the rotor
  comes toward the microphone) and a level that is full while it faces the microphone and falls
  by `tremolo` (0.6 of it for the drum) while it faces away. `spread` puts the microphones 0 to
  180 degrees apart; at 0 both outputs are equal.
- The wet path is not delayed to match the dry path, and no latency is reported. `mix` 0 passes
  the input bit for bit.

### Feedback Route: `atomik.feedback` (Utility)

The supported way to send audio back on itself. Source: [feedback.rs](../crates/devices/src/feedback.rs).

Sockets: `in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `time` | 0 to 1000 | 0 | ms |
| `gain` | -60 to 0 | 0 | dB |

- **A loop through this device is legal.** Every other loop is still refused ("would create a cycle").
  Cable the end of the chain that should feed back into `in_l`/`in_r`, and `out_l`/`out_r` to where
  the fed-back signal should enter (the input of an effect earlier in the loop, a mixer input, the
  device itself for a plain repeating delay). A loop may pass through several of them. The outputs
  belong to the first processing stage of the device and the inputs to the second, so the engine
  runs the outputs first and the inputs last in each batch; the plan stays acyclic and the model
  checks a cable per (device, stage) like any other.
- **The delay is at least one engine batch (64 frames).** `time` 0 is that shortest delay; a larger
  `time` is rounded to a whole number of frames, up to one second. The delay is counted in engine
  batches, never in host buffers, so a bounce or a live run gives the same samples at every
  buffer size and with any number of workers, and the n-th frame out is exactly the (n - delay)-th
  frame in, multiplied by `gain`. The first delay's worth of output is silence.
- **No latency is reported**: the delay is part of the sound, so the plugin delay compensation
  leaves the loop alone and a path that joins it is not delayed to match.
- `gain` scales what comes back (0 dB: a loop with no gain of its own rings for ever). What enters
  is clamped to plus or minus 16 and denormals are flushed, so a loop with too much gain
  saturates and stays finite.
- A change of `time` or `gain` glides over about 50 ms: the delay moves like a tape delay and
  never clicks. At rest the read is the exact frame, bit for bit.
- It has no bypass (a bypassed device could not keep a loop acyclic). It allocates only when
  prepared (a line of one second per side at the sample rate); reset clears it.
- A project that holds a loop through it saves and loads like any other; the cable that closes the
  loop is an ordinary cable. A loop that does not pass through it is refused when you cable it
  and when a file is read.

### Audio Split/Merge: `atomik.spider-audio` (Utility)

Four stereo merge inputs and a four-way stereo split.
Source: [spider.rs](../crates/devices/src/spider.rs).

Sockets: `m1_l`, `m1_r` to `m4_l`, `m4_r` (Audio summing inputs: any number of cables each),
`merge_out_l`, `merge_out_r` (the sum of the four pairs, added in order 1 to 4), `split_in_l`,
`split_in_r` (Audio in), `split1_out_l`, `split1_out_r` to `split4_out_l`, `split4_out_r`
(copies of the split input). No params. A summing input adds its cables in the order of their
source endpoints, so the sum is the same for every block size; the delay compensation aligns
the merged cables like those of a console bus.

### CV Split/Merge: `atomik.spider-cv` (Utility)

Four trimmed CV merge inputs and two split-and-invert inputs.
Source: [spider.rs](../crates/devices/src/spider.rs).

Sockets: `in1` to `in4` (CV summing inputs), `sum_out`, `split1_in`, `split2_in` (CV in),
`split1_out`, `split1_inv_out`, `split2_out`, `split2_inv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `trim1` to `trim4` | -1 to 1 | 1 | percent |
| `split1_level`, `split2_level` | -1 to 1 | 1 | percent |

`sum_out` is the sum of the four inputs, each times its trim (a negative trim inverts, a small one
attenuates). Each split output is `in * level`, its inverted twin is `-in * level`.

### CV Math: `atomik.cv-math` (Utility)

Arithmetic on two control voltages, with a scale and an offset on the result.
Source: [cv_math.rs](../crates/devices/src/cv_math.rs).

Sockets: `a_in`, `b_in` (CV in), `out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `op` | 0 to 5: add, subtract, multiply, minimum, maximum, absolute | 0 | choice |
| `b` | -1 to 1 | 0 | none |
| `scale` | -4 to 4 | 1 | none |
| `offset` | -1 to 1 | 0 | none |
| `clip` | 0 or 1 | 0 | toggle |

- `out = op(a, b) * scale + offset`. `subtract` is `a - b`; `absolute` is `|a|` and ignores b.
- With a cable on `b_in` the second operand follows it sample by sample. Without one it is the `b`
  knob, so one input plus a constant covers adding an offset, applying a gain or taking the larger
  of a CV and a floor.
- Each input is limited to +-8 (a non-finite sample counts as 0); the output is limited to +-8, or
  to +-1 with `clip` on. No latency, no state.

### CV Quantizer: `atomik.cv-quantizer` (Utility)

Snaps a pitch CV to the nearest note of a scale.
Source: [cv_quantizer.rs](../crates/devices/src/cv_quantizer.rs).

Sockets: `pitch_cv_in` (CV in), `pitch_cv_out`, `trig_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `scale` | 0 to 15, the 16 scales of the piano roll (chromatic first) | 1 (major) | choice |
| `root` | 0 to 11: C to B | 0 | choice |
| `transpose` | -24 to 24 | 0 | semitones |
| `scale.custom` | off, on | off | toggle |
| `scale.note.0` to `scale.note.11` | off, on: one per pitch class from C | C major | toggle |
| `hysteresis` | 0 to 1 | 0 | semitones (shown as percent) |
| `scale.source` | device, song, named | device | choice |
| `scale.id` | 0 to 255: the id of a song scale (the panel shows its name) | 0 | none |

- The pitch CV is the one of the sequencers, `(key - 60) / 24`: 0 is middle C, +-1 two octaves
  either way, one semitone 1/24. An input beyond +-1 still quantizes (limited to +-8).
- The result is the scale key nearest to the input (the nearer of the highest key at or below it and
  the lowest one above; an exact tie goes down), then moved by `transpose`. The scale list is the
  one of the piano roll, `ScaleKind` in `atomik_core::theory`, each on the chosen root. A chromatic
  scale rounds to the nearest semitone.
- `scale.custom` swaps the scale kind and root for the twelve `scale.note.N` toggles, saved with the
  device in the project. A custom scale with no note on restricts nothing.
- `hysteresis` keeps the quantizer on its key until the input has moved that many semitones past
  the middle between two scale keys (at 0 it is the plain nearest key; a key that is not in the
  scale any more is never held), so a wobbling input does not chatter.
- `trig_out` is a 1 ms pulse at every change of the quantized key (the first sample after a start
  only sets the key). No latency.
- `scale.source` song quantizes to the song key at the playhead (key changes included, see
  [How harmony reaches the devices](#how-harmony-reaches-the-devices)); with no song key every
  semitone passes.
- `scale.source` named quantizes to the song scale with the id `scale.id`: a set of notes with a name
  that belongs to the song (up to 16, see [Song scales](#song-scales)), shared by every quantizer
  that names it, so editing the scale moves them all. A quantizer saves the id, not the name. With
  no song, or after the scale was deleted, it keeps its own scale.

### Sample and Hold: `atomik.sample-hold` (Utility)

Samples a CV (or noise) at each clock tick and holds it.
Source: [sample_hold.rs](../crates/devices/src/sample_hold.rs).

Sockets: `cv_in`, `trig_in` (CV in), `cv_out`, `clock_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `clock` | 0 to 2: trigger, free, tempo | 0 | choice |
| `rate` | 0.1 to 200 | 4 | Hz |
| `division` | 0 to 11: 1/32 to 1/1 with triplets and dotted values | 5 (1/8) | choice |
| `level` | -1 to 1 | 1 | percent |
| `mode` | 0 to 1: sample, track | 0 | choice |
| `track.length` | 0 to 2: half, ms, note | 0 (half) | choice |
| `track.ms` | 1 to 2000 | 100 | ms |
| `track.note` | 0 to 23: 1/64T to 1/1D, 1 bar, 2 bars, 4 bars | 7 (1/16) | choice |

- `trigger` ticks at every rising edge of `trig_in` (high above 0.5, low below 0.3). `free` ticks at
  `rate`. `tempo` ticks at the note value `division` of the transport tempo; while the transport
  plays it takes its position from the song (a locate and a bounce tick at the same places) and
  while stopped it runs freely at the tempo. The two internal clocks tick at the first sample after
  a start, so a value is held at once.
- At a tick the held value becomes `cv_in` limited to +-1 (a non-finite sample counts as 0). With no
  cable on `cv_in` it becomes noise, uniform in -1..+1 from a generator seeded by the project
  seed, so a bounce repeats.
- `cv_out` is the held value times `level` (applied to the output, so a change is heard at once; a
  negative level inverts). It is 0 before the first tick. `clock_out` is a 1 ms pulse at every
  tick. No latency.
- `mode` `track` follows `cv_in` while the clock is on and holds the last value while it is off:
  with the `trigger` clock it tracks while `trig_in` is high, with `free` and `tempo` for the first
  half of each cycle. `clock_out` still pulses at the start of every tracking stretch.
- `track.length` sets how long track mode follows the input from each tick: `half` is the half cycle
  above, `ms` follows for `track.ms` and `note` for the note value `track.note` of the transport
  tempo (the note values of the Gate Processor, bars of the time signature). The next tick starts the
  stretch again, and a length longer than the cycle tracks all the time. With the `trigger` clock the
  stretch starts at the rising edge and no longer depends on how long the gate stays high. The length
  is counted in samples from the tick (at least one), so a locate and a bounce count it alike. A
  project saved before these params loads with `half` and plays as it did.

### Slew Limiter: `atomik.slew-limiter` (Utility)

Limits how fast a CV may rise and fall, with a separate time for each direction.
Source: [slew_limiter.rs](../crates/devices/src/slew_limiter.rs).

Sockets: `cv_in` (CV in), `cv_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `rise` | 0.1 to 10000 | 100 | ms |
| `fall` | 0.1 to 10000 | 100 | ms |
| `shape` | 0 to 1: linear, exponential | 0 | choice |

- **Linear** moves the output toward the input by at most `1 / time` per sample, so a swing of 1
  takes the set time, a swing of 0.5 half of it, and the output arrives exactly. **Exponential**
  is a one-pole smoother whose time constant is the set time (it covers 63 % of a jump in that
  time) and snaps to the input when the gap is below 1e-9.
- `rise` applies while the input is above the output, `fall` while it is below. The input is limited
  to +-8 (a non-finite sample counts as 0); the output starts at 0 and `reset` returns it there.
  No latency.

### Gate Processor: `atomik.gate-processor` (Utility)

Gate and trigger conversion, division, delay, length and logic.
Source: [gate_processor.rs](../crates/devices/src/gate_processor.rs).

Sockets: `gate_in`, `gate_b_in` (CV in), `gate_out`, `trig_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `logic` | 0 to 5: a, and, or, xor, nand, nor | 0 | choice |
| `divide` | 1 to 16 | 1 | none |
| `delay` | 0 to 2000 | 0 | ms |
| `length` | 0 to 2000 | 0 | ms |
| `delay.sync` | off, on | off | toggle |
| `delay.note` | 0 to 23: 1/64T to 1/1D, 1 bar, 2 bars, 4 bars | 10 (1/8) | choice |
| `length.sync` | off, on | off | toggle |
| `length.note` | 0 to 23: the same note values | 10 (1/8) | choice |

- The chain is logic, divide, delay, length. Gates have hysteresis (high above 0.5, low below 0.3).
- `logic` combines `gate_in` (A) with `gate_b_in` (B; unconnected counts as low); `a` ignores B. A
  gate that is already high at the first sample after a start is the starting state, not an edge.
- `divide` passes the first of every N rising edges together with its gate and drops the rest.
- `delay` shifts the result later by up to two seconds, edges and length together. It is a
  deliberate delay, not a latency. A change takes effect at once.
- `delay.sync` makes the delay the note value `delay.note` of the transport tempo instead of `delay`.
  The note values run from 1/64 to 1/1 as triplet (`T`), plain and dotted (`D`), then `1 bar`,
  `2 bars` and `4 bars` of the time signature at the batch (a whole note is four beats). The time is
  worked out for every batch from the tempo and the meter, rounded to a whole number of samples, so
  a tempo ramp moves it; it is cut to the delay line, which holds a minute. A bounce and the live
  engine read the same tempo map, so they agree.
- `length` 0 keeps the gate as long as it was; above 0 each rising edge makes a gate of exactly that
  many ms (at least one sample), and an edge inside a running gate restarts it, so a trigger
  becomes a gate of a set length.
- `length.sync` makes the length the note value `length.note` (the same table) instead of `length`;
  a note value is never zero, so a synced length always replaces the gate. A project saved before
  these params loads with both switches off and plays exactly as it did.
- `trig_out` is a 1 ms pulse at every rising edge of `gate_out`, a gate to trigger converter.

### Envelope Follower: `atomik.envelope-follower` (Utility)

Turns the level of an audio signal into a CV and a gate, passing the audio through.
Source: [envelope_follower.rs](../crates/devices/src/envelope_follower.rs).

Sockets: `in_l`, `in_r` (Audio in), `out_l`, `out_r` (Audio out), `cv_out`, `gate_out` (CV out).

| Key | Range | Default | Unit |
|---|---|---|---|
| `mode` | 0 to 1: peak, rms | 0 | choice |
| `attack` | 0.1 to 500 | 5 | ms |
| `release` | 1 to 5000 | 100 | ms |
| `gain` | -24 to 48 | 0 | dB |
| `curve` | 0 to 1: linear, db | 0 | choice |
| `threshold` | -60 to 0 | -30 | dB |

- `peak` follows the louder channel sample by sample; `rms` follows the mean power of both and
  takes the square root (a steady sine reads 0.707 of its amplitude). Attack and release are
  one-pole time constants: the level covers 63 % of a jump in that time.
- `gain` scales the level before the curve and the gate. `linear` outputs the level (limited to 8);
  `db` maps -60 dB and below to 0 and 0 dB to 1, linearly in dB.
- `gate_out` opens when the level reaches `threshold` and closes 3 dB below it.
- The audio passes through bit for bit (a non-finite sample counts as 0). No latency.

---

## MIDI

Note events carry more than notes: pitch bend, controllers (CC), channel pressure and polyphonic
pressure reach an instrument from a keyboard, a recorded or drawn controller lane, a note player
above it, or a patch. The chart lists what each instrument does with them. A `yes` is checked by
rendering: the test sends the message to a fresh device and compares the output with a render
without it (`cargo test -p atomik-devices midi_chart`), so this table cannot drift from the code.

| Device | Pitch bend | Bend range (RPN 0) | Mod wheel (CC 1) | Sustain (CC 64) | Volume (CC 7) | Expression (CC 11) | Pressure source |
|---|---|---|---|---|---|---|---|
| `atomik.poly-synth` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.mono-bass` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.dual-layer` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.semi-modular` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.organ` | no | no | no | yes | yes | yes | no |
| `atomik.plucked` | yes | yes | no | yes | yes | yes | no |
| `atomik.physical` | yes | yes | no | yes | yes | yes | yes |
| `atomik.wavetable-synth` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.fm-synth` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.fm6-synth` | yes | yes | yes | yes | yes | yes | no |
| `atomik.granular` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.graintable` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.sampler` | yes | yes | yes | yes | yes | yes | yes |
| `atomik.audio-track` | no | no | no | no | no | no | no |
| `atomik.drum-machine` | no | no | no | no | no | no | no |
| `atomik.loop-slicer` | no | no | no | no | no | no | no |

The ten melodic instruments (poly synth, mono bass, dual layer, semi-modular, wavetable synth, FM synth,
grain sampler, graintable, physical model and sampler) share one helper, `ControllerState`
([crates/devices/src/controller_state.rs](../crates/devices/src/controller_state.rs)); the organ uses it
for the pedal, volume and expression only. What it does, identically in each:

- **Sustain (CC 64).** A value of 64 or more is the pedal down. While it is down a note-off is held
  back and the voice keeps sounding; when the pedal goes up every held-back key is released at the
  frame of the pedal event. A note-on of a held-back key forgets the hold (the key is down again), a
  same-key retrigger works as usual, and `AllOff` (stop, a locate) releases everything and forgets
  the holds. In the FM synth's mono modes the held keys stay in the key stack until the pedal goes
  up. A one-shot zone of the sampler ignores note-offs, so the pedal changes nothing for it. A
  device that has never received the controller behaves exactly as before.
- **Volume (CC 7) and expression (CC 11).** Both start at full. The output is scaled by (volume ×
  expression)², smoothed over 5 ms and applied per sample after the soft limiter and the level CV,
  so a change lands at its event frame and ramps without a click. At full the gain is exactly 1 and
  the output is bit for bit the old one. The controllers are device state: `reset` (and so a stop of
  the engine) returns them to full.
- **Pitch bend and its range.** The bend moves every voice by up to the bend range each way,
  `bend.range` semitones (0 to 24, default 2). The registered parameter 0 changes the range from the
  keyboard or a lane: CC 101 = 0 and CC 100 = 0 select it, CC 6 sets the semitones and CC 38 the
  cents (a data entry with no selection, or after another parameter or the null parameter 127/127,
  does nothing). Setting the param also sets the range; `reset` returns to the param's value. The
  sampler plays the bend as a change of the playback ratio of every voice.
- **Pressure.** Channel pressure and the polyphonic pressure of each key are kept per instrument as
  one modulation source (`0..=1`, the larger of the channel value and the key's value). No parameter
  reads it yet: it is the input a modulation matrix will route, and the MIDI chart marks only that
  the source exists. `reset` clears it.
- **Real-time safety and determinism.** The hold list is two words, the pressure table is a fixed
  array of 128 values and nothing is allocated on the audio thread. Every change takes effect at the
  frame of its event, so a render does not depend on how the engine cuts the blocks.

The mod wheel (CC 1) and the other controllers keep the per-instrument meaning in each device's
table; in the sampler the wheel deepens the LFO vibrato and opens the filter cutoff (see its
params). Controllers an instrument does not list are ignored.

## Per-note expression (MPE)

A note can carry its own tuning, pressure and slide (the third MPE dimension) as `NoteExpr` events for its key:
from an MPE keyboard, from the curves recorded with a note, or from a note player above the instrument. Each
instrument that reads them keeps the values per key in `ControllerState` and applies them to the voice of that
key; a new note on a key starts from rest, and a note without expression is bit for bit the old sound
(`cargo test -p atomik-devices note_` renders it).

| Device | Tuning (semitones, up to 96 each way) | Pressure (0 to 1) | Slide (0 to 1) |
|---|---|---|---|
| `atomik.poly-synth` | Added to the voice's pitch beside the bend | The voice's Pressure modulation source (with channel and key pressure) | Opens the voice's filter cutoff by up to 3 octaves |
| `atomik.mono-bass` | As the poly synth | As the poly synth | As the poly synth |
| `atomik.dual-layer` | Both layers, as the poly synth | Both layers | Both layers |
| `atomik.wavetable-synth` | Added to the voice's pitch beside the bend | Raises the voice's gain by up to 6 dB (a gain of 1 + pressure, followed at the control rate) | Adds to the frame position of both oscillators (held to 0..=1) |
| `atomik.fm-synth` | Added to the voice's pitch beside the bend | Raises the voice's gain by up to 6 dB (ramped over a control step) | Adds up to 1 to the modulation index before its clamp to 0..=3 |
| `atomik.fm6-synth` | As the FM synth | As the FM synth | As the FM synth |
| `atomik.plucked` | Added to the pitch of the string beside the bend, gliding over 6 ms | A technique code: below 0.25 normal, up to 0.75 a harmonic, above that a dead note | The palm-mute amount of the note |
| `atomik.physical` | Added to the pitch beside the bend, gliding over 6 ms | Adds to the bow pressure and the breath pressure (with channel and key pressure) | Moves the strike or pluck position towards the middle |

The other melodic instruments (the grain sampler, the sampler, the semi-modular synth) take a note's pressure
as their pressure source and ignore its tuning and slide; the organ and the drum devices ignore all three.
Plucked Strings uses all three, but reads its pressure as a technique code and not as a level (see its section).
A CLAP or VST3 plugin gets them as note expression events (tuning, pressure and brightness).

### What goes out

The expression of a note goes out in three ways, by where the notes go:

- **To a plugin that takes note expression** (CLAP note expressions, VST3 note expression events): as note
  expression events, as above. Nothing to switch on.
- **To a plugin that takes plain MIDI:** the plugin device has a `mpe.send` param (the MPE button of its panel,
  "Send MPE (channels 2-16)", off by default, the last param of the device). With it on the device sends a lower
  MPE zone of 15 member channels to the plugin as raw MIDI messages, replacing its note events: the MPE
  Configuration Message when the option is switched on, when playback starts and after the plugin restarted; every
  note on a member channel; the curves of a note as that channel's pitch bend, channel pressure and CC 74; the
  controllers, pitch bend and channel pressure of the track on the master channel (channel 1). It works for a CLAP
  plugin that takes MIDI. A VST3 plugin has no raw MIDI input and keeps getting note expression events.
- **To the MIDI Out device:** with its `mpe.zone` set (above), as MPE on the port. With the zone off the output is
  as it always was and the expression is dropped (MIDI 1.0 has no message for it outside MPE).

The same encoder serves both ([mpe_out.rs](../crates/core/src/mpe_out.rs)):

- **Channels.** A note takes a member channel that is free: one never used yet first (nearest the master first),
  then the one released longest ago, so a channel rests as long as it can before another note reuses it. With every
  member sounding, the oldest note is released and its channel taken. A note off goes on the channel the note went out
  on with the key it started on (a changed transpose cannot strand it).
- **A fresh note starts clean.** The first values of a note (the expression events at the same frame as its note on)
  go out just before the note on; a channel that still holds a bend, pressure or slide of the note before is reset
  to rest first. A message that repeats what the channel holds is not sent.
- **Pitch.** The bend is the note's pitch offset over the member range of 48 semitones (the range the configuration
  message sets), held to the ends of the wheel. Pressure is channel pressure and timbre is CC 74, both `0..=1` as
  7-bit values.
- **Real time.** The encoder works on fixed arrays and fills fixed lists: nothing allocates on the audio thread.
- **Stopping.** An all-notes-off releases every member note and sends CC 123 on the channels used, the master
  included.

The pitch, pressure and timbre curves can be drawn and edited in the piano roll (see
[README.md](README.md)).

## Third-party plugin devices: `clap.<id>` and `vst3.<id>`

A CLAP or VST3 plugin the scanner found is a device type of its own: `clap.<the plugin's CLAP id>`
(for example `clap.atomik.test.synth`) or `vst3.<the 32 hex digits of its class id>`. The two
formats work the same way in the rack (cables, console, containers, automation, state, bounce) and
each device shows its format badge, CLAP or VST3; the browser filter also matches the format name.
The prefixes `clap.` and `vst3.` are reserved; the device is added from the browser's **Plugins**
group (`PluginCommand::Add`), never by the generic add command. Plugins are **off until you enable
them** in Audio > Plugins (a warning explains that a plugin is native code with the same access as
the app); a project never stores a path, it finds its plugins by id in your scan cache
(`plugins.json` in the config folder, filled by the out-of-process scanner `atomik-plugin-scan`).

### Sockets

Built from the plugin's ports, in this order: `in_l`, `in_r` (when it has a main input), `sc_in_l`,
`sc_in_r` (a sidechain input), `notes_in`, `out_l`, `out_r` (a main output), `notes_out`; then, on
every plugin device, the eight CV inputs `cv_in_1` to `cv_in_8`; then, when the plugin has more
stereo output buses than the main one, a pair of `out_aux_<k>_l/r` sockets for each (up to seven,
so eight stereo pairs with the main output). The kind is Instrument (notes in and audio out, and the
plugin says so), Utility (a note effect: notes out, no audio) or Effect. A mono main bus is mapped
(input = (L + R) / 2, the output copied to both sides); a mono aux output is copied to both sides of
its pair. Surround buses, a second aux input and aux outputs past the seventh are disabled. The CV
and aux sockets come last, so the cables of a project saved before they existed still find their
sockets (the descriptor version is 3).

### Params

`bypass` (index 0, discrete 0 or 1, host-owned) and `p<id>` for every visible, writable plugin param
(the plugin's own 32-bit id in decimal, stable across sessions), in the plugin's order, at most
2 048. A value is the plugin's own plain value (CLAP: the plugin's value; VST3: the normalised value
0 to 1, or the step index of a stepped param); a stepped param is rounded. Params are saved sparsely
(only the ones you set) next to the plugin's opaque **state** blob, and edits reach the plugin as
events at the start of each 64-frame batch. The panel pins up to 16 params as knobs; PARAMS opens
the searchable list with every param (also the editor for a plugin without a window). After the
plugin's params come the 16 params of the CV programmer, see below, and the last param `mpe.send` (0 or 1, off by
default: send the notes as MPE to a plugin that takes MIDI, see [Per-note expression](#per-note-expression-mpe)).

A VST3 plugin that publishes a parameter for every MIDI channel and controller number ("MIDI CC 9 Chan 12") has
those left out: a parameter that `IMidiMapping` gives to exactly one channel and controller pair, where the same
controller goes to another parameter on another channel, is a stand-in and is not listed (the controllers still reach
the plugin). A parameter the project uses (a stored value, a lane of a track or of a note clip, a macro target, a
pin or a learned MIDI control) is listed anyway, after the plugin's own in id order, so a project made when the
stand-ins were listed keeps every lane and control. A plugin that is slow to answer the mapping is listed in full,
up to the 2 048 limit. See decision AS in [DECISIONS.md](DECISIONS.md).

### CV programmer and aux outputs

Every plugin device has eight CV inputs, so a cable from an LFO, an envelope or a sequencer curve
can move a plugin's parameters. Each input has two params after the plugin's own: `cv.dest_<k>`
(discrete, 0 for none, else the position of the destination in the plugin's param list, 1 for the
first) and `cv.amount_<k>` (-1 to +1, default 0). Once per 64-frame batch the device reads the
mean of each cabled CV input (cleaned and clamped to -1..+1, as the built-in devices do) and sends
the destination `value + amount x cv x range` as an ordinary param event at the start of that
same batch, where `value` is the one set in the rack and `range` the destination's whole plain
range. Several inputs on one destination add; the sum is clamped to the range and rounded for a
stepped param. When an input loses its cable, its amount is set to 0 or its destination changes, the
old destination goes back to the value set in the rack. The result is the same in process and in the
sandbox, and for every host block size.

The panel (3 U) has a **CV programmer** under the pinned knobs: a chip for each input naming its
destination (click it to open PARAMS) and a knob for the amount. In the PARAMS pane the **CV**
button of a row offers `Drive from CV 1..8` (and `Clear`), so the same search finds the
destination. The destination is a position in the plugin's param list: a plugin update that
reorders its params moves the assignment with the position, not with the param.

A plugin with several stereo output buses (a multi-output sampler or drum machine) gets one aux
socket pair per extra bus, in the bus order of the plugin. The pairs are wet only: a bypassed
device fades them out like the main output, and a batch with no wet signal leaves them silent.
CLAP and VST3 plugins are both mapped, in process and in the sandbox (the shared block carries the
aux channels). In a project the layout of a plugin saves `aux_out` (the number of pairs) only when
it is not 0, so a project saved before aux outputs loads with none.

### Behaviour (as built)

- **64 frames.** The plugin is always called with exactly 64 frames, so the live path, a bounce and
  every host block size feed it the same blocks.
- **Instances.** Opening a project (or adding a device) inserts a silent stand-in at once and
  creates the real instance one per frame, with "Loading plugins 3/8" in the status bar. An audio
  restart keeps the instances (they are only re-activated at the new rate). Plugins that are ready
  come up as they finish, one per frame, so a slow one does not hold the others; while a device says
  LOADING its RELOAD button reads SKIP (also the command Skip Loading Plugin), which stops that load
  and leaves a SKIPPED stand-in with its saved state until RELOAD. A removed device's
  plugin is destroyed on the UI thread after the engine let go of it.
- **State.** The plugin's state is captured before every save, when its editor closes, a quiet
  second after the plugin says it changed, before an engine restart or the removal of its device,
  and stored in the project (never an undo step). A state that failed to restore is kept as it was
  and shown as FAILED until RELOAD.
- **Presets.** The PARAMS pane shows a preset bar (`<`, the name, `>`; the name opens the list) for
  a plugin that offers presets. Loading one, or stepping with the arrows (round the list), puts the
  plugin in that state as one undo step; undo gives the previous state back to the plugin. VST3
  presets are the `.vstpreset` files under `Documents/VST3 Presets/<vendor>/<plugin>` (Windows),
  `~/Library/Audio/Presets/...` (macOS) and `~/.vst3/presets/...` (Linux), also the system
  folders; `ATOMIK_VST3_PRESET_DIRS` replaces the list. CLAP presets come from the plugin's preset
  discovery (the presets inside the plugin and the files in the folders it declares, for this
  plugin only) and load through the plugin's own preset-load. A sandboxed plugin lists and loads
  them through the same protocol. VST3 program lists are not listed yet. After a preset loads, or a
  patch is changed in the plugin's window, the rack knobs show the values the plugin now holds, and
  undo puts the knobs back together with the state (one step). With the patch browser aimed at a
  plugin device (Browse on the device), the file browser also lists the plugin's presets as rows
  (kind `preset`, sorted by name with the patches); Enter or a double-click loads one as an undo
  step and the browser stays aimed.
- **Missing plugins.** A plugin that is not installed, disabled, or on a machine without plugins
  enabled opens as a stand-in (an instrument is silent, an effect passes its dry input) with MISSING
  and the reason; cables, console channel, track, automation, macro targets, pins and state are kept
  and the project saves unchanged. After a rescan finds the plugin, or with RELOAD, it is created
  with its saved state.
- **Editor.** OPEN GUI opens the plugin's own window (a separate native window per plugin, never
  inside the rack window). Parameter changes made there are one undo step per gesture; a patch
  change made inside the plugin (a preset picked in its window) becomes one undo step too, when the
  state is next captured, when the window closes or before an undo. A window opens where the last
  window of the same plugin was (position and size, kept in `ui-state.json`, only on a screen that
  still exists). VST3 editors are hosted the same way (`HWND`, `NSView`,
  an X11 window id) and follow the window's size both ways. On a Wayland session a sandboxed
  plugin's editor runs through XWayland (needs `DISPLAY`); an in-process plugin, or a session
  without `DISPLAY`, has no embedding: use PARAMS there (or run Atomik under XWayland). On Linux the
  host's run loop pumps both timers and file-descriptor handlers, so a VST3 editor that needs either
  works.
- **Latency and PDC.** The latency the plugin reports is compensated like any device latency. A
  plugin announces a latency change (CLAP `latency.changed` and a restart request, VST3
  `restartComponent(kLatencyChanged)`); the host restarts it, reads the latency again after the
  re-activation (VST3 also after every `setActive` and every state restore) and the other channels
  are re-aligned, with the one-click discontinuity of the new delay lines. A plugin that
  announces a latency that is the one it already has, or announces it from inside its own
  activation, is not restarted: the host restarts only for a latency that differs. A latency that comes from
  a saved param (or from a container macro the song automates) is therefore followed live once the
  plugin has applied the value, and by a bounce from its first frame (see below).
- **Crashes.** By default (Settings > Plugins, the sandbox option, on) each plugin instance runs in
  its own `atomik-plugin-host` process, so a native crash or hang takes only that instance down:
  its device shows CRASHED and RELOAD starts it again from its last saved state. With the option
  off the plugin runs inside the app and a native crash takes the app with it. Either way the app
  lists the loaded plugins in a journal (`plugins-in-use.json`) and, while a plugin is loaded,
  writes a recovery snapshot of the project every 60 s to `recovery/` (the last three are kept,
  never over your file). After an unclean exit it offers to disable those plugins and to open the
  newest snapshot.
- **Bounce and determinism.** `atomik-render` refuses a project with plugins unless
  `--allow-plugins` is given, reads the same `plugins.json` (or `--plugin-cache`), builds the
  plugins through the same code as the app (state, then params, then 64-frame blocks) and prints
  `plugins: N (determinism not guaranteed)`. The host gives a plugin the same inputs for every
  `--block` and `--workers`, so the output is bit-identical across blocks, workers and runs **only
  for plugins that are deterministic functions of those inputs** (the in-repo test plugins are).
  Many real synths, choruses and analog-modelled reverbs use time, random seeds or threads and are
  not; a bounce is also not bit-identical to live playback. Compare real plugins with a null test.
  `--plugin-mode realtime` runs the plugins in their live mode (the default is offline mode),
  `--missing-plugins stand-in` bounces with stand-ins instead of failing.
- **How a bounce treats restarts and latency.** A plugin can ask the host to restart it, and a
  restart is how a changed latency reaches delay compensation, so a bounce that only rendered would
  lose the compensation a project has live. A bounce of a project with plugins therefore does what
  the app does once per frame, once per **64-frame batch** instead of once per frame: before the
  song starts it renders silent batches with the transport stopped until no plugin has restarted or
  changed its latency for 8 batches in a row (at most 256), polling the plugin manager and
  recompiling the routing with the published latencies after every batch; then it renders the song
  in 64-frame batches with the same poll and recompile after each one. The cadence is counted in
  batches, never in wall-clock time, so the output does not depend on the worker count and a restart
  lands on the same batch in every run; because the engine is driven in batches, `--block` has no
  effect on a plugin project. A latency that changes mid-song (a container macro automated by the
  song moving a plugin's latency param) is followed the way live follows it. A change of a plugin's
  param table during a bounce is not followed (the bounce keeps its devices) and a plugin that fails
  or cannot restart is reported as a warning. Projects without real plugins use the plain offline
  loop, unchanged.
- **Patches.** A patch file cannot hold a plugin: exporting a rack with plugin devices is refused.

Try it with the test plugins:
[../examples/projects/plugin-demo](../examples/projects/plugin-demo/README.md) (CLAP) and
[../examples/projects/plugin-demo-vst3](../examples/projects/plugin-demo-vst3/README.md) (both
formats in one project).

VST is a trademark of Steinberg Media Technologies GmbH, registered in Europe and other countries.
Atomik Rack uses no VST logo; the name VST3 only says which plugin format is hosted.

## Stacking players

A note player can sit **above an instrument** and play through it for the instrument's own track:
the clips, the recorded takes and the live keyboard enter the top of the stack, each player hands
its notes to the next, and the last one plays the instrument. The track stays the instrument's (its
mixer channel, its automation, its freeze).

- **Make a stack.** Select an instrument (or a player of its stack) and choose a player in the
  device browser: Enter or a double click on its row, in the normal browser or the Create Effect
  browser (the library's device rows too). The new player goes **above the head of the stack** in
  the same rack column, its `notes_out` is cabled to the head's `notes_in`, a cable that fed the
  head is taken over (`source -> new player -> head`), and the track's entry moves to the new
  player. All of it is one undo step, and the new player is selected. A second player goes above the
  first, a third above the second, and the order is the rack's order from the top. **Shift** adds
  the player unrouted, as a plain add after the selection (the Workflow setting `auto_route` inverts
  this, as for instruments and effects); a player dropped at a rack slot, or created inside a
  container, is a plain add too.
- **What the stack is.** Ordinary note cables, `notes_out -> notes_in`, one per input: you can build
  or change a stack by hand. The track's `notes_to` (project format 31, below) names where its notes
  enter; without it they enter the instrument itself, which is every project made before stacks.
- **Delete a player.** Deleting a player (with auto-route on) cables its note source to what its
  notes went to, so the rest of the stack keeps playing, and the entry of a track that entered at it
  moves to the next device down (the instrument itself when it was the last player). Removing it
  without bridging moves the entry the same way and leaves the cables gone.
- **Hand cabling and new tracks.** A track always enters at the top of the player chain that feeds
  its instrument. Cabling a player's Notes output into the device a track enters at (the instrument,
  or the top player of its stack) moves the entry up to the top of the chain now feeding the
  instrument, and cutting a note cable so that the entry no longer reaches the instrument moves the
  entry back to the top of what still feeds it (the instrument itself when nothing does), each in
  the same undo step as the cable. Creating a track for an instrument that already has players
  cabled into it (a new track, a lane of automation that makes the track, the auto-route) enters at
  the top too. A player dropped on a rack slot is still a plain add; the entry moves when you cable
  it. A project saved before this keeps its entries as they are: an old hand-cabled stack with no
  `notes_to` plays the instrument directly until you cable or cut a note cable again.
- **Audition and the keyboard.** The live keyboard on an armed track, and the audition of the
  instrument, play through the stack.
- **Recording.** A take records what is played into the entry, the **input** notes before the
  players, and lands on the instrument's track; on playback the stack plays them back. (Recording
  the output of a stack into a clip is not part of this.)
- **Bounce and freeze.** The notes of a track enter at its entry and its automation lanes stay with
  the instrument (they are an engine track of the instrument's own, as a macro lane is). A freeze
  renders the instrument through the stack, so the frozen audio is what the stack plays. A bounce is
  bit for bit the same at any block size and any number of workers. A player that has a track of its
  own and is also the entry of another track plays both lists (the engine takes one track per
  device; a controller lane or an automation lane of the second track that the first has already is
  dropped, and the first track's chase flag applies).
- **A frozen instrument** refuses a new player (it would cable into the frozen device); unfreeze first.
- **A stale entry.** A `notes_to` that names a device that is not in the project (a hand-edited
  file) or one that takes no notes plays the track's own device: nothing goes silent, and nothing
  panics.
- **File.** Project format 31: a track may carry `"notes_to": "<device key>"` after its
  `"no_chase"`, omitted when its notes enter its own device (the module docs of
  [project/mod.rs](../crates/model/src/project/mod.rs)). The loader checks the shape, not the reference.
  Copying a track with its devices keeps the entry only when the player is copied along with it.
- **Tests.** `crates/model/tests/player_stack.rs` (create, second player, delete, undo, the file),
  `crates/render/tests/player_stack.rs` (track notes to the entry and automation to the instrument,
  bounce, freeze, stale entry, two tracks at one player), the app tests in
  `app_core_players_tests.rs` (live keyboard, audition, the song the engine gets, recording, status
  text) and `crates/ui/tests/workflow_create.rs` (the browser).

## Player bypass

The step sequencer, the arpeggiator, the note filter, Key & Chord, the Note Repeater and the Note
Delay end their param table with `bypass` (key `bypass`, 0 or 1, default 0, toggle, discrete), the
same key as the effects'; older projects load with it off. Every note player added later does the
same. The code is `PlayerBypass` in
[crates/devices/src/note_fx.rs](../crates/devices/src/note_fx.rs).

- **Bypassed (>= 0.5).** `notes_in` is copied to `notes_out` at the same offsets, every event kind
  (notes, bend, controllers, pressure, `AllOff`). The player plays nothing, its CV outs stay at 0
  and it holds no state.
- **The switch.** A change of the param is adopted at the start of the next batch: the notes the
  player sent are closed at frame 0 (leaving the bypass also closes the keys that went through), the
  player's own state (the held set, the pattern position) is cleared, and a key that is held at the
  switch is **not retriggered**: it is ignored until its own Off, so nothing hangs and nothing
  doubles on either side.
- **The strip switch.** A player panel has the same small **BYPASS** LED button in the name strip as
  an effect, and the panel body is veiled while it is on. The [play button](#player-preview) of the
  player sits just left of it.

## Player preview

Every note player has a small **play button** on its name strip, in the same place on all eight: the
left of the row of the BYPASS switch (folded, just before the switch). It runs the player so that
its notes can be heard through the instrument of its track **without playing the song**.

- **What runs.** Pressed while the song transport is stopped, the player and the players after it in
  the stack, down to the instrument, run on a clock of their own at the song tempo, starting at the
  player's pattern start (tick 0), whatever the song position. The notes go through the stack to the
  track's instrument and its mixer channel, so what you hear is what the track would play. Nothing
  else in the song plays, the song position does not move, and nothing is saved or put in the undo
  history. The players above it in the stack do not run. A player that is not in a stack runs alone
  (a player inside a container too, with the players after it left out).
- **Stopping.** A second press of the button stops it; so does **Play** on the transport (the song
  takes over at once and a recording starts the same way), a followed MIDI clock starting, opening or
  restarting the audio engine and opening another song. Deleting the previewed player stops it and
  sends an all notes off to the devices that take notes, because the player can no longer close what
  it had sounding. Stopping puts the players back on the stopped transport, which makes each of them
  close the notes it holds: no note hangs. Only one preview runs: pressing another player's button
  stops the first and starts the new one from its pattern start. While the song plays, the button
  does nothing but say so (the players already run with the song).
- **The command.** `rack.preview_player` ("Preview Player", "Stop Player Preview" while one runs) is
  in the context menu of a device and acts on the selected player; it has no default key. The
  button selects its player, which is what sends live notes to it.
- **Generating players.** The step sequencer, the drum generator and the CV sequencer play their
  pattern on the preview clock by themselves (the CV sequencer's curves run too, and the drum
  generator's hits go to the drum machine it is cabled to).
- **Note-processing players.** The arpeggiator, the note repeater, the note delay, Key & Chord and
  the note filter work on the notes they are given: with the player selected (the button does it),
  the notes played on the Piano Keys or a MIDI keyboard go to it as they do with the transport
  stopped, and its output is what you hear. What the preview does for each: the arpeggiator takes
  the preview clock as its position, so its steps, rate and pattern line up from tick 0 as they do
  when the song plays (with its `run` set to always it also runs by itself while the song is
  stopped, and keeps doing so after the preview ends); the note delay applies the swing of its grid,
  which it only does while the transport runs; the note repeater, Key & Chord and the note filter
  need no clock (their timing comes from the notes), so the preview changes nothing for them and
  they can be played with the song stopped, as they already are.
- **Engine.** One flag per device on the control path (`EngineHandle::preview_player`), a plain
  value on the engine's node of the device: no allocation, lock or wait on the audio thread. The
  clock is `PreviewClock` in `crates/engine/src/preview_clock.rs`: the song's time with the transport
  playing from the clock's own tick, advanced by one batch of ticks at the song tempo per batch, and
  without the loop. The song transport starting makes the node drop the clock by itself. A bounce
  never previews. A new plan (`submit_plan`) or a rebuilt engine drops every clock. Tests:
  `crates/engine/tests/player_preview.rs` (exact frames at any block size and worker count, the note
  off at the stop, the restart, the song starting), the unit tests of the clock, the app tests in
  `app_core_preview.rs` and `crates/ui/tests/player_preview.rs` (the button).

## Effect bypass

Every built-in effect (`DeviceKind::Effect`: the stereo delay, reverb, compressor, EQ, distortion,
the guitar amp, modulation, mastering, Character, the spectrum, the phase meter and the utility
effects gain tool, stereo tool, gate, gate + compressor, sidechain tool and envelope filter) ends its param
table with `bypass` (key `bypass`, name "Bypass", 0 or 1, default 0, toggle, discrete), the same key
and shape a plugin device uses, so the model, automation, undo, projects, patches and the panels
treat it like any other param. It is appended last, so no existing param id moves, and a project or
patch saved before it existed loads with bypass off (params are stored sparsely and a missing one
takes its default); the descriptor `version` is unchanged. It is one wrapper,
[`Bypassable`](../crates/devices/src/bypass.rs), that every effect factory registers; the DSP
modules know nothing about it.

- **Bypassed (>= 0.5).** `out_l` / `out_r` carry the main inputs `in_l` / `in_r` **delayed by the
  device's current `latency_frames()`**, bit for bit, so plugin delay compensation stays right and a
  bypassed latent effect (compressor lookahead, oversampled distortion and modulation, mastering,
  Character) stays time-aligned. The dry ring holds 100 ms at the prepared rate and is allocated in
  `prepare`; a latency that changes at run time (Character across its two latency classes) moves the
  dry tap at the next batch boundary.
- **The effect runs, then stops.** While the bypass fades in and for two seconds after it is fully
  engaged the effect runs and its CV outs and meters keep coming from it. Then it is reset once and
  skipped: its CV outs read 0, its meters the reset state, only the delayed dry signal is written, and
  it costs almost nothing. Un-bypassing runs it again from the reset state, so a tail that was still
  ringing after the two seconds is gone. The rule counts batches, so live and offline stop together.
- **Crossfade.** Switching fades per sample over 5 ms (`1 / round(sr * 0.005)` per sample,
  `wet * (1 - m) + dry * m`, as for plugins). Fully un-bypassed the output is exactly the effect's
  own output (bit-identical to a device without the param); fully bypassed it is exactly the delayed
  input. The first batch after `prepare` or `reset` starts at the param's value without a fade, so a
  project saved bypassed opens bypassed.
- **The strip switch.** Each built-in effect panel has a small **BYPASS** LED button in its left
  name strip, under the name and the type label and above the fold chevron, in the same place on all
  eleven effects (a one-unit panel such as the stereo delay sets its name smaller to make room). One
  click sets `bypass` to 1, another sets it back to 0, each one an ordinary undoable `SetParam`; the
  LED is lit while the effect is bypassed. While it is, the panel body (everything right of the
  strip) is veiled, so a bypassed effect is easy to spot in a long rack; the controls stay usable
  underneath. The `bypass` param is never a knob of the panel (the switch is its control), and, like
  a plugin's, it has no per-control macro or automation menu there. A folded panel keeps the switch
  at the end of its strip, and the veil is not drawn since the body is hidden. Plugins keep their
  own BYPASS button inside their panel.
- **Plugins.** A plugin effect's bypass is the same switch with the same fade, and its dry signal is
  also the input delayed by the plugin's reported latency (a 100 ms ring), so bypassing a latent
  plugin does not move the channel against the others.
  A plugin effect bypassed for 10 seconds without a break is parked (it uses no CPU): comparing with
  the bypass on and off a few seconds apart keeps calling it. Switching the bypass off after a park
  clears the plugin and runs it for 20 ms (or its latency) with the output still dry before the usual
  5 ms fade; a value set meanwhile reaches the plugin within 50 ms. A bounce parks the same way.
  Plugins that have nothing to do also rest: a plugin is not called while its input has been silent
  for its reported tail and its own output for a second (a plugin that answers "continue" in CLAP,
  declares an infinite tail in VST3, or whose output never goes quiet, is always called).
- **Console inserts.** The console's BYP ALL button and the B of an insert slot set this `bypass` on
  the effects of the chain, so the delay compensation holds (see Channel strip upgrades in
  [ARCHITECTURE.md](ARCHITECTURE.md)). A channel's own `insert.bypass` is a separate switch that is
  not delay compensated.
- **Loudness match.** The wrapper also carries a hidden last param, `internal.match` (0 or 1, default 0, "Match
  loudness"), added to every built-in effect's descriptor. Like the other `internal.` params the app sets it from
  a per-device setting (Match Loudness in the device's context menu): it is never stored in a project or patch,
  not an undo step, and offline renders and exports, which use the document, never have it on. While it is on the
  wrapper measures the K-weighted short-term loudness of the main inputs and of the effect's own output (before the
  gain) with the Mastering filters, in 100 ms blocks over a 3 s window that starts zero-filled on both sides. Every
  block it sets the target to `loudness(in) - loudness(out)` in dB, limited to +-24 dB; a window under about -70 LUFS
  on either side holds the last target. The applied gain follows the target with a 0.7 s time constant, one step per
  batch, ramped linearly per sample inside the batch, and multiplies the effect's `out_l` / `out_r` before the bypass
  crossfade, so the bypassed signal is the plain delayed input. Switching it off ramps the gain back to 1; a gain of
  exactly 1 is not applied, so with the match off the output is bit-identical to a wrapper without it. The measuring
  uses fixed arrays only and nothing allocates. The applied gain is published at the end of the effect's meter
  values (the gain in dB, then the marker 4242), only while the match is on or still ramping; the rack strip shows
  it as `MATCH +x.x dB`. A +6 dB gain stage reads within 0.5 dB of its input once settled (a test checks it).
- **Blind A/B test.** Right-click an effect, Blind A/B Test (`rack.blind_ab`), opens a panel for it. Each of the
  ten trials has two sounds, X and Y, one with the effect on and one bypassed, in an order drawn for every trial from
  a seeded generator and never shown. LISTEN X and LISTEN Y set the effect's `bypass` on the engine; PREFER X and
  PREFER Y (allowed once both were heard) judge the trial. The panel's MATCH LEVEL switch sets the match for the
  test only. After the last trial the panel shows how often the effect won and the exact two-sided binomial
  probability (success chance one half) of a split at least that lopsided; under 5 % it says the preference is
  reliable, either way. The test never changes the project (no undo step); on its end, on Close and when the
  device is removed the effect gets its saved `bypass` and the match setting back.

## CV inputs: the trim convention

Added with the Mod Source work, one convention for every device (instruments, effects and console
channels). Every input is a CV socket `<target>_cv_in` with a bipolar amount param
`<target>_cv_trim` (−1..+1, default +1, shown as "CV trim" on the front panel next to its knob). The
CV is clamped to −1..+1, scaled by the trim and added to the target as listed below, then the sum is
clamped to the target's range. With the socket unconnected nothing changes: the output is
bit-identical to a device without the input, and old patches and projects load unchanged (new params
take their defaults). Where the device smooths per batch (reverb, modulation, distortion, EQ,
console channel) the CV is its mean over the 64-sample batch and goes through the target's existing
smoother; the stereo delay reads it per sample through its 5 ms smoothers. Sources:
[cv_in.rs](../crates/devices/src/cv_in.rs) and each device module.

| Device | Socket | Trim param | Mapping |
|---|---|---|---|
| Stereo delay | `mix_cv_in` | `mix_cv_trim` | `mix + trim·cv`, 0..1 |
| Stereo delay | `feedback_cv_in` | `feedback_cv_trim` | `0.95 · (feedback/0.95 + trim·cv)`, normalised, 0..0.95 |
| Reverb | `mix_cv_in` | `mix_cv_trim` | `mix + trim·cv`, 0..1 |
| Modulation | `mix_cv_in` | `mix_cv_trim` | `mix + trim·cv`, 0..1 |
| Distortion | `mix_cv_in` | `mix_cv_trim` | `mix + trim·cv`, 0..1 |
| Distortion | `drive_cv_in` | `drive_cv_trim` | `48 dB · (drive/48 + trim·cv)`, normalised, 0..48 dB |
| EQ | `band2_gain_cv_in` … `band5_gain_cv_in` (low shelf, peak 1, peak 2, high shelf) | `band2.gain_cv_trim` … `band5.gain_cv_trim` | `gain + trim·cv·24 dB`, −24..+24 dB (a band whose effective gain is exactly 0 dB is off, as before) |
| Console channel | `fader_cv_in` | `fader_cv_trim` | fader gain × 10^(trim·cv·24/20): ±24 dB around the fader position |
| Console master | `fader_cv_in` | `fader_cv_trim` | fader gain × 10^(trim·cv·24/20), like the channel's |
| Console channel | `pan_cv_in` | `pan_cv_trim` | `pan + trim·cv`, −1..+1 |
| Console channel | `send1_level_cv_in` … `send8_level_cv_in` | `send1.level_cv_trim` … `send8.level_cv_trim` | `level + trim·cv·66 dB`, clamped to −60..+6 dB (−60 = off); a send that is switched off stays off |
| Poly synth | `pitch_cv_in` | `pitch_cv_trim` | pitch of every voice + `trim·cv·24` semitones |
| Poly synth | `resonance_cv_in` | `filter.resonance_cv_trim` | `resonance + trim·cv`, 0..1 |
| Poly synth | `level_cv_in` | `master.level_cv_trim` | output gain × 10^(trim·cv·24/20) |
| Poly synth | `pan_cv_in` | `pan_cv_trim` | balance `trim·cv`, −1..+1 |
| Sampler | `resonance_cv_in` | `filter.resonance_cv_trim` | `resonance + trim·cv`, 0..1 (filter on) |
| Sampler | `level_cv_in` | `master.level_cv_trim` | output gain × 10^(trim·cv·24/20) |
| Sampler | `pan_cv_in` | `pan_cv_trim` | per voice: zone pan + `trim·cv` |
| Drum machine | `level_cv_in` | `master.level_cv_trim` | gain of all pads × 10^(trim·cv·24/20) |
| Drum machine | `pitch_cv_in` | `pitch_cv_trim` | pitch of all pads, also sounding voices, + `trim·cv·24` semitones (per batch, glided) |
| Loop slicer | `cutoff_cv_in` | `filter.cutoff_cv_trim` | `filter.cutoff` × 2^(trim·cv·4), global low-pass |
| Loop slicer | `level_cv_in` | `master.level_cv_trim` | output gain × 10^(trim·cv·24/20) |

The console channel's CV sockets are stage 1 sockets (they feed the fader, pan and sends) and appear
on the back of the channel's rack device like any other socket. The trims show in the console
strip's MORE section. The console and auto-routing code only creates the audio cables of a channel,
so the extra CV sockets do not affect it.

## CV activity indicators

On the back of the rack, every CV cable shows whether it carries signal and roughly how much. The
cable glows and a lit disc appears behind both of its jacks (also when the cables are hidden),
brighter for a stronger signal; a silent cable shows nothing extra.

- **Engine.** Nothing new runs on the audio thread. The app registers the source endpoint of each CV
  cable as a read-only meter (`Topology::add_meter`, the same lock-free bank that serves the console
  and Audio I/O meters: an atomic peak per 64-frame batch, no locks, no allocation, no change to a
  sample). The output is bit-identical with and without the meters
  (`crates/engine/tests/cv_activity.rs`).
- **View.** `AppCore::feed_cv_activity` reads the peaks once per frame while the back shows and
  hands them to `RackView::set_cv_activity`, which keeps a displayed level per cable: it rises at
  once, falls with a 180 ms time constant (so a pulse stays visible and a steady modulation does not
  flicker), and uses a square-root scale so a small modulation (peak 0.05) is still visible. The
  level is drawn in 8 brightness steps and the view repaints only when a step changes.
- **Containers.** Inside a container the back shows the container's own cables, and they glow too.
  The expansion names an inner device by its path (`layer/lead`), the view by its local key
  (`lead`); `atomik_model::scoped_cable` maps a flat cable back to the view's scope and form, and
  the feed hands the view only the cables of the scope it shows. A CV cable never crosses a
  container boundary (the boundary carries audio only).
- **Shared readings.** A meter read resets the peak, so an endpoint two consumers want is read once
  per frame, in `AppCore::frame`, into a small cache. The console strips (including a compressor's
  `gr_cv_out` on a channel or the master) and the Audio I/O panel take their values from it, and so
  does the CV feed; the console meters read exactly what they read without the indicators. Two
  cables from one output share one meter.
- **Capacity.** The engine publishes at most 512 meters (`METER_CAPACITY`). The console and Audio
  I/O meters are registered first and keep their slots; the CV indicators use only the free ones, in
  cable order. Past that the remaining cables show no activity (no error, no panic).

---

## Console master: `atomik.master` (Mixer)

The master section of the console. Source:
[crates/devices/src/master.rs](../crates/devices/src/master.rs). The console creates it; you do not
add it from the browser. Eight send buses and eight FX returns, a bus compressor with a key input,
an insert loop, the fader, the main output and the control-room (`monitor_*`) output.

- **Send level.** `send1.level` to `send8.level` (ids appended after `monitor.source`, so every
  older id and key is unchanged): -60 to 6 dB (-60 = off), default 0 dB, decibel taper, the same as
  `return{k}.level`; automatable. `fx_send{k}_*` = `send_bus{k}_*` times the level, at stage 0. At 0
  dB the signal is copied untouched (bit-exact, the same bits as before the param existed). A level
  at its default is not written to the project file, so a project that never touched it saves the
  same bytes and an older project opens at 0 dB.
- **Control-room source.** `monitor.source` is a pick list of 18 entries: `Main` (0, the post-fader
  main mix), `FX returns` (1, the returns sum alone), then appended `Send 1` to `Send 8` (2 to 9,
  the `fx_send{k}` signal after the send level) and `Return 1` to `Return 8` (10 to 17, the return
  after its fader and pan, before it joins the main sum). Stored values keep their meaning; an
  out-of-range value clamps to the last entry. Changing from one tap to another crossfades over 5 ms
  and settles bit-exactly on the new tap. Dim (-20 dB) and the control-room level apply to every
  source and never touch `main_*`.
- **Release Auto.** `comp.auto` (a switch appended after `internal.tap_live`, off by default, an
  AUTO button beside the release knob; automatable) makes the bus compressor's release follow the
  program: a one-pole average of the gain reduction (500 ms) blends the release between 60 ms and
  1.2 s, fully slow once the average reaches 6 dB. `comp.release` is not used while it is on. Off, the
  compressor and the saved project are as before.
- **Level CV.** `fader_cv_in` (a control input read in stage 2, after `gr_cv_out`) and `fader_cv_trim` (-1 to 1,
  default 1, appended after `comp.auto`) add `trim * cv * 24` dB to the fader, `cv` being the batch mean clamped
  to -1..+1. Not cabled, the master is bit-identical to one without it.
- **Settings.** A click on the name plate in the console selects the master; Mixer > Channel Strip >
  Copy Channel Settings, Paste, Reset Channel and Clear Inserts then act on it. Its copy pastes onto the master
  only (of this song or another).
- **Lock.** The master can be locked like a strip (the padlock on its name plate): its params, inserts and return
  slots are then refused every edit; adding a track still works (the summing cables are not part of the lock).
- **Taps.** The send and return taps are copies the master keeps per block in its own state (written
  in stages 0 and 1, read in stage 2); the stages, sockets and cables of the device did not change,
  and the audio thread still does not allocate.
- **Key.** `comp.key` selects the `key_in` side-chain; adding a cable into `key_in` through a
  command also switches it on in the same undo step . Removing the cable leaves the switch on;
  loading a project never changes a param. A channel or a bus does the same with `key.on`.
- **In a new project.** File, New starts with Audio I/O on top and this device, named "Master",
  right under it, locked: it cannot be deleted, cut, copied or moved, and nothing can be dragged
  above it (older projects open as they are). `main_l/r` are cabled to Audio I/O outputs 1 and 2.
  The channels' links to it are shown as "Output: Master" on the channel instead of as cables ("Show
  Console Links" in the View menu draws them).
- **Panel.** Per send bus a level fader and the name of the effect on the slot; per return the
  effect's name (or `free`) and an EDIT button that selects the effect and scrolls the rack to it;
  the source is a pick list of the 18 entries; the key switch has a lamp that is lit while a cable
  ends at `key_in`.
- **Use as Send Effect.** Creating an effect with the master selected (Ctrl+E) patches it into the
  first free send and return in one undo step (`fx_send{k}` to the effect to `return{k}`); the
  right-click entry "Use as Send Effect" does the same for an existing, unrouted stereo effect and
  is disabled for one that is already routed. With all eight slots used the effect is added unrouted
  and the status line says "All 8 send and return slots are in use".
- **Dropping an effect from the browser.** On the master section's panel in the rack, a browser row that is an
  effect becomes the next free FX send, like creating it with the master selected (one undo step; with all
  eight slots used the status line says so). On the master's insert area ("drop or create an effect here") it
  becomes a master insert effect instead: at the end of the chain when dropped on the drop row or under the last
  insert, after the insert above the pointer when dropped between two, and first in an empty area. The insert area
  of every mix channel and output bus takes a dropped effect the same way.
- **Add Send Effect and Add Insert Effect.** In the rack, the right-click menu of the master section has Add Send
  Effect... and Add Insert Effect..., and the menu of a mix channel or an output bus has Add Insert Effect.... They
  open the effect browser bound to that strip: the choice becomes the master's next free FX send, or the last insert
  of the strip's chain, whatever is selected, in one undo step (the mixer's menu does not have them).
- **Master chain patch.** Save Master Chain as Patch... (master section menu) asks for a name, starting in the
  library's Patches folder, and writes the master's insert effects in order and the effects of each used send (with
  settings, bypass, names, plugin states and the return level, mute and pan of the send, not the channels' send
  levels). A file inside the library is filed in the category Master Chains. Load Master Chain Patch... asks for a
  file; a double click in the browser, or a drop on the master section, loads it as well. Loading replaces the
  master's insert and send effects (the old ones and their cables go) in one undo step; the sends the patch does
  not use end up free and Undo brings the old chain back. A patch can hold at most eight sends, so it always fits.
- **Automation.** Every param of the master, of a channel strip and of a bus (not the internal ones)
  can have an automation lane: right-click the control in the console or the rack and choose **Edit
  Automation**. The lane lives on an automation track of the strip's device (see ARCHITECTURE.md,
  2.6b); the strip and the master draw the automation mark on the control and follow the lane while
  the song plays, and a bounce plays it like an instrument's lane.

- **Rack panels of the console devices.** A console channel and an output bus draw as a one-unit mix channel
  panel and the master as a four-unit master section panel; the sockets and params that a panel does not
  draw stay in the descriptor and keep working. Channel and bus back: Input L/R (`in_l/r`, or `bus_l/r` on a
  bus), Insert FX TO DEVICE (`insert_send_l/r`), Insert FX FROM DEVICE (`insert_return_l/r`) and Output L/R
  (`out_l/r`). Master back: FX SEND 1-8 (`fx_send{k}_l/r`), FX RETURN 1-8 (`return{k}_l/r`), Insert FX TO and
  FROM DEVICE, Master Out (`main_l/r`) and Control Room Out (`monitor_l/r`). Master front: `fader`, the eight
  `return{k}.level` sliders and the insert switches; the bus compressor, the control-room source and level,
  the key input and the send levels are edited in the console view.

## Console output bus: `atomik.bus` (Mixer)

A console strip that mixes other strips: the same strip as `atomik.channel`, fed by a stereo summing
input. Source: [crates/devices/src/bus.rs](../crates/devices/src/bus.rs) (descriptor and factory)
and [crates/devices/src/channel.rs](../crates/devices/src/channel.rs) (the one strip implementation
both device types run). The console creates buses; you do not add one from the browser.

- **Same strip, same keys.** The input trim and polarity (`input.gain`, `input.phase`, `input.phase_r`), the
  compressor auto make-up (`comp.auto_makeup`: the reduction a full-scale signal gets, up to 24 dB, added to the
  output; the meter keeps reading the reduction alone), the EQ E mode (`eq.e_mode`: every bell's Q is multiplied
  by 1 + |gain| / 18, so a large boost or cut is narrower; shelves and 0 dB bells are unchanged),
  compressor look-ahead (`comp.lookahead`, which the bus reports as latency), the dynamics and EQ bypass
  (`dyn.bypass`, `eq.bypass`) and the
  parallel compressor (`pcomp.on`, `pcomp.threshold`, `pcomp.ratio`, `pcomp.attack`,
  `pcomp.release`, `pcomp.makeup`, `pcomp.mix`, `pcomp.peak`, `pcomp.key`, `pcomp.pre`; off by default) are the channel's too. Params, ids,
  defaults, internal params (`internal.solo_silence`, `internal.tap_live`, the VCA feed `internal.vca_db`,
  `internal.vca_mute` and `internal.vca_solo`, the CV trims), the 8 sends (`send{k}.on/level/pre`),
  insert loop, key input, `gr_cv_out`, CV inputs, stages and latency adjust are exactly the
  channel's, so settings copy across both types. The channel's tables are in the module docs of
  `channel.rs`.
- **Input.** `in_l`/`in_r` are replaced by `bus_l`/`bus_r`, `Direction::SummingInput` like the
  master's: any number of strip outputs can be cabled in, and they are summed by the engine. A
  single connected side feeds both, as on a channel. With default params a bus fed a signal on
  `bus_l`/`bus_r` is bit-identical to a channel fed the same signal on `in_l`/`in_r` (tested).
- **Outputs.** `out_l/r` (to the master's or another bus's `bus_l/r`), `send{k}_l/r` (to the
  master's `send_bus{k}_l/r`), `insert_send_l/r`, `gr_cv_out`. Sends are independent of the bus
  fader unless set pre/post as on a channel.
- **Stages and latency.** The same two stages as the channel (`bus_l`, `bus_r`, `key_in` and
  `insert_send_*` in stage 0, everything else in stage 1). A negative `latency.adjust` is reported
  as latency exactly as on a channel, so delay compensation treats buses like channels.
  The range is up to 480,000 samples (10 s at 48 kHz) either way; a strip holds 4,800 samples of
  history and a larger positive value gets longer lines, made off the audio thread and installed
  before the value is applied (`Device::reserver`), starting from silence. A strip that did not
  receive them clamps the delay to the lines it has.
- **Follow gain.** `follow_out` (a control output, stage 0) is the gain the bus applies to its
  signal: the fader with the VCA offset times the mute and the solo silence, sample by sample,
  times the gain of the bus above when `follow_in` is cabled. The strips that play into the bus
  take it on their `follow_in` and scale the post-fader part of their sends by it, so a send
  moves with the bus fader and mute (see the Mixer menu's Sends Follow Bus). The gain is
  computed ahead of the audio stages from copies of the bus's smoothers, in a stage of its own
  that reads no audio, so cabling it back to the feeders is not a loop; the send and the main
  signal stay sample-aligned, and a fader CV (applied in the audio stage) reaches the follow
  gain one batch late. Nothing is computed while `follow_out` is not cabled. With the stage the
  bus has three stages: the follow gain (`follow_in`, `follow_out`), then the channel's two.
- **Parallel output.** `parallel_out_l/r`, as on a channel.
- **Browser.** Not listed in the device browser.

## Audio I/O: the `interface` pseudo-device

Called **Audio I/O** everywhere you read it (panel title, rack caption, menus, tooltips, status
text); the reserved device key `interface` and the type id are unchanged. Its sockets are the host
inputs `in_1..in_N` (outputs of the device, N = `input_channels`) and the host outputs
`out_1..out_M` (inputs, M = `output_channels`), up to 32 each.

- **Lamp per socket.** Green: a cable ends or starts there and the host audio device has that
  channel. Yellow: no cable. Red: a cable exists but the selected audio device has fewer channels
  than the socket number (the audio still routes and is silent on the device). With no stream (audio
  off, the offline sink) every channel counts as present.
- **Meter and clip lamp per socket.** A peak meter on every socket and a clip lamp that lights when
  the peak went above 0 dBFS since the last reset; a click on the lamp resets it, a click on the
  panel's plate resets all. Inputs show the host signal; an output shows the peak of whatever is
  cabled to it (the master's `main`, a channel).
- **Audio tracks.** The input choice in an audio track's header makes real
  `interface:in_k -> track in_l/in_r` cables (visible on the back of the rack), as before.

---

## Robustness notes

- **Non-finite audio.** The channel strip and the master read every audio input through one guard
  (`finite` in [crates/devices/src/channel.rs](../crates/devices/src/channel.rs)); the line mixer, the
  audio track (its playback too) and the stereo delay use the same one. A NaN or infinite sample reads as
  silence, so one bad source cannot silence the mix, and the later audio is exactly what it would have
  been with a 0 there. The guard is a select per sample without allocation, and a finite sample passes
  bit for bit, so renders of finite audio are unchanged. Plugin output is checked in the plugin host,
  and audio decoded from a file is cleaned when it is read.
- **Event overflow.** A note player queues up to 512 note-ons (`QUEUE_CAP` in
  [note_queue.rs](../crates/devices/src/note_queue.rs)) and closes at most 64 notes at a time (the
  pending-off table). A note-on past the limit is refused or dropped; a note-off is never dropped, and
  when the pending-off table is full the oldest note is closed. A note-on is refused while fewer than 129
  slots (a note-off for each of the 128 keys, plus one) are free in the output buffer, so a flood of
  note-ons cannot leave a key hanging.
- **Sample map swaps.** A sampler, drum machine, grain sampler or loop slicer hands one map back per
  swap and drains the voices of the map it left over 5 ms. The engine therefore spaces two swaps of one
  device by at least 5 ms: a second swap inside that time is held, a newer one replaces it, and the
  held one is applied when the drain has run, so no voice is cut. Other control messages are not held.
- **Built-in grain source.** The built-in source is made once for each of the standard rates (44.1,
  48, 88.2, 96 and 192 kHz); any other rate gets its own buffer, freed with the device.
- **Arpeggiator and step sequencer with `run` set to always.** With the transport stopped they follow an
  internal clock, so starting or stopping the transport is a clock jump: the notes close and the
  pattern restarts from the playhead.
- **EQ.** A change of the sample rate (a new `prepare`) restarts the filters from silence, as a hard
  restart; a parameter change never does.
- **Character voicing.** If the embedded voicing tables were ever rejected, the device would pass audio
  through unchanged. `Character::voicing_failed` reports it (a test asserts it is false) and debug
  builds panic at creation.
- **Bypass wrapper.** `Bypassable::try_new` returns a `BypassError` for a descriptor that lacks the
  `bypass` param or a main stereo socket, or that has stages; `new` is the same call for the built-in
  effects, whose descriptors the registry tests check.

## How to verify these tables

The descriptors are plain `static` tables, so you can read them directly:

```sh
grep -n -A7 'param($' crates/devices/src/poly_synth.rs     # synth params: id, key, name, (min, max, default), taper, unit, discrete
grep -n -A9 'ParamDescriptor {' crates/devices/src/stereo_delay.rs
grep -n -A9 'ParamDescriptor {' crates/devices/src/reverb.rs
grep -n -A9 'ParamDescriptor {' crates/devices/src/compressor.rs crates/devices/src/distortion.rs
grep -n 'static PARAMS' -A27 crates/devices/src/eq.rs   # EQ params use small const constructors (on, freq, gain, q, slope)
grep -n -A10 'const fn level\|const fn pan\|const fn toggle' crates/devices/src/line_mixer.rs
```

These tests check the keys, their order and descriptor validity (ids equal indices, unique keys, defaults in range):

```sh
cargo test -p atomik-devices descriptor_validates
cargo test -p atomik-devices register_all_registers_nine_devices_in_sorted_order
```

They do not check ranges or defaults against this page. If you change a descriptor, update this page by hand.
