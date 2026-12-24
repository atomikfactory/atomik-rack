# Decision log

Design questions that shape several pieces of work, with the options, what each one implies, and where the project stands. Roadmap items and pull requests cite an entry here instead of re-arguing it.

**Status values.**

- **Decided**: the maintainer chose; build to it.
- **Open**: the maintainer deferred it; nothing changes until it is decided.
- **Default (not yet confirmed)**: no review yet. The recommended default is the working assumption, so work can start, but it is not a commitment and may change. Say so in the pull request when you rely on one.
- **Confirmed**: the owner reviewed a default and kept it as shipped. Build to it like a decided entry.

All entries below were recorded on 2026-10-30 and decided (or deferred, or defaulted) by the maintainer. To change an entry, add a dated note under it; do not rewrite history.

| Entry | Topic | Status |
|---|---|---|
| [A](#a-large-batch-plugin-mode) | Large-batch plugin mode | Confirmed by the owner on 2026-12-02 |
| [B](#b-asio-sdk-licensing-for-official-builds) | ASIO SDK licensing for official builds | Open (deferred) |
| [C](#c-delay-compensation-for-fx-returns-and-sidechain-keys) | Delay compensation for effect returns and sidechain keys | Decided |
| [D](#d-device-patch-format) | Device patch format | Decided |
| [E](#e-modulation-framework) | Modulation framework | Confirmed by the owner on 2026-12-02 |
| [F](#f-block-based-arrangement) | Block-based arrangement | Confirmed by the owner on 2026-12-02 |
| [G](#g-middle-c-naming) | Middle C naming | Decided |
| [H](#h-stable-note-and-point-identity) | Stable note and point identity | Confirmed by the owner on 2026-12-02 |
| [I](#i-cross-platform-bit-identity-of-the-older-dsp-primitives) | Cross-platform bit identity of the older DSP | Confirmed by the owner on 2026-12-02 |
| [J](#j-bypass-tail-policy) | Bypass tail policy | Confirmed by the owner on 2026-12-02 |
| [K](#k-undo-history-budget) | Undo history budget | Confirmed by the owner on 2026-12-02 |
| [L](#l-format-version-cadence) | Project format version cadence | Decided (already applied) |
| [M](#m-warp-on-import-default) | Warp on import default | Decided |
| [N](#n-video-through-the-users-ffmpeg) | Video through the user's FFmpeg | Confirmed by the owner on 2026-12-02 |
| [O](#o-the-video-of-a-song-and-its-time) | The video of a song and its time | Confirmed by the owner on 2026-12-02 |
| [R](#r-controller-profiles) | Controller profiles | Confirmed by the owner on 2026-12-02 |
| [Y](#y-the-pitch-keeping-preview-of-a-warped-clip-is-a-real-time-wsola) | Pitch-keeping preview of warped clips | Confirmed by the owner on 2026-12-02 |

---

## A. Large-batch plugin mode

**Question.** Hosted plugins are called in fixed batches of 64 frames whatever the audio card's buffer size. Should a plugin be allowed to run once per several batches at the card's buffer size?

**Options.**

1. Keep the fixed 64-frame batch.
2. Opt in per plugin: call it once per N batches at the card's buffer size.

**Implications.** Option 1 is what keeps a live render and a bounce bit-identical (the determinism invariant in [ARCHITECTURE.md](ARCHITECTURE.md)); the cost is plugin CPU at large buffers. Option 2 saves CPU for heavy plugins, but the live output would then differ from the bounce for those plugins (already true for plugins that are not deterministic themselves, see [DEVICES.md](DEVICES.md)), and the sandbox protocol would need to change.

**Decision.** Working assumption: option 1. Revisit only if a measured sandbox CPU problem makes a case for it.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30 as the working assumption.

## B. ASIO SDK licensing for official builds

**Question.** Should official release binaries support ASIO, and under what licence terms?

**Options.**

1. Keep ASIO an opt-in build feature that is never in releases (today; see [RELEASING.md](RELEASING.md#asio)).
2. Ship a separate ASIO build under the SDK's GPLv3 option.
3. Ask users to bring ASIO4ALL or FlexASIO and use WASAPI otherwise.

**Implications.**

- Since October 2025 the ASIO SDK is also offered under GPLv3, which is compatible with this project's GPL-3.0-or-later. An ASIO binary would then be GPLv3-only, and the SDK sources would have to be provided as corresponding source. The repository policy that the SDK is never bundled would have to change for that artifact. The current Steinberg terms must be read and confirmed before anything ships.
- ASIO4ALL and FlexASIO are drivers, not SDKs: a host still needs the SDK to speak ASIO to them.
- WASAPI exclusive mode is the licence-free low-latency alternative on Windows; shared mode keeps the larger latency.
- Option 1 leaves the Windows latency story as it is; option 3 is free but a poor first experience.

**Decision.** Open. The maintainer deferred it. Nothing changes for now: ASIO stays an opt-in feature and official builds are made without it. If the SDK terms are confirmed as GPL-compatible, the natural next step is a separate, signed ASIO artifact; otherwise document FlexASIO and WASAPI exclusive mode. Needs a maintainer legal judgement and a read of the current SDK terms, which should be attached here as evidence when it is reopened.

**Status.** Open (deferred by the maintainer, 2026-10-30).

## C. Delay compensation for FX returns and sidechain keys

**Question.** When a send feeds a return, or a key feeds a sidechain input, through a device that adds latency, which paths are aligned?

**Options.**

1. Keep returns and sidechain keys as plain inputs, not aligned (today).
2. Align them by summing inputs, the same way the master and the plan already align.
3. Stage-level delay lines.

**Implications.** Option 2 changes the output bits of projects that use a latent device on a send or a key, so it must not change old projects silently. Option 3 is more machinery for little gain. A return is modelled as the input of a single device, which any change here must keep true.

**Decision.** Option 2, behind a project flag. The flag is off for projects saved before the change, so they keep sounding exactly as before; new projects have it on. The behaviour needs a hand check with a latent device on a send and with a latent sidechain key, rendered live and bounced, before it ships; attach the result here.

**Status.** Decided. Decided by: maintainer, 2026-10-30.

**Implementation note, 2026-10-30.** Built as a console project flag, `align_returns` (the Mixer menu's *Align Returns*, one undo step). With it on, every audio cable of a stage, plain inputs included, is delayed to the slowest one: send returns, sidechain keys and split paths line up, and the dry strips wait for a latent send; the metronome waits for the output latency. Format 37 holds the field; a file without it (and every file before 37) loads with it off, so old bounces are unchanged bit for bit, and a new project writes it on. Still to do before this ships, as the decision requires: the hand check with a latent device on a send and with a latent sidechain key, live and bounced (result to be attached here).

## D. Device patch format

**Question.** How is a single device's sound saved and applied?

**Options.**

1. Keep project-embedded sound tables and library patch bundles, with no way to apply a patch to one device.
2. A documented single-device patch (parameters, zones, steps, curves, drums, plugin state, sample references) applied in place.

**Implications.** Today a patch that sets only `setup` silently does nothing (see [DEVICES.md](DEVICES.md)), and the MCP server and the renderer cannot use the app-side factory tables. Option 2 is additive: existing patch files and library bundles keep loading unchanged, with an optional patch name field.

**Decision.** Option 2. A single-device patch is applied in place as one undo step; existing library patch bundles keep working; a patch may carry an optional name.

**Status.** Decided. Decided by: maintainer, 2026-10-30.

## E. Modulation framework

**Question.** What shape does general modulation routing take?

**Options.**

1. None: the Mod Source device and CV cables stay the only routing.
2. A device-level modulation bus helper: each device declares modulation slots (source, amount, destination), computed inside the device, with no engine change.
3. An engine-level modulation graph.

**Implications.** Option 2 keeps real-time safety and determinism local to each device and adds no engine concept. Option 3 is a rewrite of the engine's routing.

**Decision.** Working assumption: option 2, with the operators `+ - * /` only. Not yet reviewed.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30 as the working assumption.

*Note, 2026-11-01.* Built on the working default, so it stands or changes with the review: device-level slots (eight per device), the operators `+ - * /` only, no engine change. The shape of the framework (slot count, source and target tables by id, `via` as a 0..1 scale on the amount) is in [EXTENDING.md](EXTENDING.md#modulation-matrix); the poly synth and the mono bass are the first devices to use it, and project format 41 stores the slot structure. The matrix panel is a modal view opened from the device's context menu (Modulation Matrix), built from the tables.

## F. Block-based arrangement

**Question.** Should the arrangement support blocks, reusable sections that own a set of clips per lane?

**Options.**

1. Not implemented.
2. Block-owned clips per lane, with a song-level block list and a format change.

**Implications.** Option 2 is a very large change to the song model, the arrangement UI and the flatten step, and is not on the roadmap today.

**Decision.** Working assumption: defer. Decide after the next phase of work ships.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30 as the working assumption.

## G. Middle C naming

**Question.** Is MIDI note 60 shown as C4 or C3?

**Options.**

1. Keep C4 = 60.
2. Switch globally to C3 = 60.
3. A preference.

**Implications.** A global switch changes every displayed note name and any text the MCP server returns. A preference is cheap and does not touch the project format.

**Decision.** A preference, "Middle C = C3 / C4", defaulting to C4 (today's naming). Format-free: it lives in the settings, not in the project.

**Status.** Decided. Decided by: maintainer, 2026-10-30.

## H. Stable note and point identity

**Question.** How does the editor keep a selection pointing at the same note or automation point after the data changes?

**Options.**

1. Accept index-based selection (it retargets after undo, quantize or an MCP edit).
2. Select by (tick, key) and re-resolve after each change.
3. Model-level ids (a format change that touches flatten, clip content edits and MIDI import).

**Implications.** Option 2 is cheap and removes most wrong-note edits. Option 3 is the clean fix and a prerequisite for per-note automation and editing several lanes at once.

**Decision.** Working assumption: option 2 now, option 3 when the undo and model work that needs it starts.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30 as the working assumption.

## I. Cross-platform bit identity of the older DSP primitives

**Question.** Must bounces be bit-identical across Windows, macOS and Linux for the older primitives (sine oscillators and LFOs, filter cutoff mapping, dynamics, pan, biquad design), which call the system math library?

**Options.**

1. Bit-identical on every platform: replace those calls with the project's own deterministic functions and regenerate the golden files once.
2. Per-platform goldens only.

**Implications.** Option 1 makes a bounce portable and strengthens the determinism invariant, at the price of one deliberate golden regeneration that must be reviewed on Windows x86-64. Option 2 leaves the invariant weaker on those primitives.

**Decision.** Working assumption: option 1, in one regeneration batch.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30 as the working assumption.

## J. Bypass tail policy

**Question.** What happens to the tail of an effect that is bypassed?

**Options.**

1. Keep the tail forever (today: a bypassed device costs full price).
2. Stop the inner effect after a decay window, or once it reports that it is quiet.

**Implications.** Option 2 changes the output only if the tail was still audible, and offline renders must use the same rule as live, so the determinism invariant holds.

**Decision.** Working assumption: option 2; skip the effect after its reported tail, with a flush threshold of 1e-30 in energy.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30 as the working assumption.

## K. Undo history budget

**Question.** Is the undo history bounded?

**Options.**

1. Unbounded (today).
2. Capped by number of steps.
3. Capped by bytes, releasing assets held by evicted steps.

**Implications.** An unbounded history grows with every destructive audio edit. A byte budget bounds memory regardless of the kind of edit, and needs a visible note that older steps were dropped.

**Decision.** Working assumption: both caps, whichever is hit first. 1,000 steps and an estimated
512 MiB (`MAX_UNDO_STEPS`, `MAX_UNDO_BYTES`); the oldest steps go first, the latest step always
stays, and the assets only dropped steps held leave the pool (and their audio memory) when the history lets
go of the step, unless the clipboard still holds a copy, and at the latest at the next prune. There is no
"history trimmed" note yet.

**Status.** Confirmed by the owner on 2026-12-02, as shipped. Recorded 2026-10-30; implemented with these numbers on 2026-10-31.

**Owner's answer, 2026-12-02.** The two caps (1,000 steps and 512 MiB) stay as shipped. The one-time "history trimmed" note this entry said was missing is built: the first time the history drops its oldest steps, the user is told once, so the note exists now.

## L. Format version cadence

**Question.** How often does the project format version change?

**Options.**

1. One bump per feature.
2. One batched bump per release, with every new optional field marked ignorable by older readers.

**Implications.** Batching keeps the number of versions small and the upgrade story simple; ignorable optional fields keep older readers working where they can.

**Decision.** Option 2. One batched bump per release; new optional fields are ignorable. Already applied: format 35 (note tails) followed this.

**Status.** Decided (already applied). Decided by: maintainer, 2026-10-30.

*Note, 2026-10-30.* The reader side is built. Every field is one row of the table in `crates/model/src/project/schema.rs`, and a row marked `ignorable` is the mechanism for "new optional fields are ignorable": a file newer than the reader opens when its root carries `"compat"` (the oldest version that can read it) and an `"ignorable"` list of the fields to skip, and the reader drops those with a warning each. The writer adds the two root fields when the newest changes are all ignorable; no format change has used it yet, so no file carries them. The first batched bump to use it should mark its new optional fields `ignorable` in the table. See [ARCHITECTURE.md](ARCHITECTURE.md#22-project-open-edit-and-live-sync).

*Note, 2026-10-30.* Format 37 is the first batched bump. Its one new field, a MIDI Out device's `"midi_out"` port, is on a device object, and a device may sit inside a container, so no path can name it and the table cannot mark it `ignorable` (the table test refuses that). It is therefore a field an older reader cannot skip: a version 37 file with one is not opened by a build that reads 36, which says so, and a file without one differs from its version 36 file in the version line alone.

## M. Warp on import default

**Question.** Are audio files warped to the song tempo when imported?

**Options.**

1. Off (today).
2. Loops only.
3. All files.

**Implications.** Stretching a one-shot or a long recording on import is surprising and costs time; leaving loops unwarped makes the first thing a user does a manual step.

**Decision.** Loops only: a file detected as a loop (tempo metadata, or a clean bar length) is warped on import; one-shots and long recordings are not.

**Status.** Decided. Decided by: maintainer, 2026-10-30.

Applied: Settings, Workflow, **Warp on import** (Off, Loops only by default, All files); see [ARCHITECTURE.md](ARCHITECTURE.md) section 2.18.

## N. Video through the user's FFmpeg

**Question.** How does Atomik Rack decode video for video tracks?

**Options.**

1. Link a decoder library (a codec crate or FFmpeg itself) into the program.
2. Ship an FFmpeg build beside the program.
3. Use the FFmpeg the user installed, through its command-line programs, and read only a small proxy of the film.

**Implications.** Linking or shipping a decoder makes the program (and its licence terms, patents and size) answer for
every codec, and an FFmpeg build with the common codecs is GPL or LGPL with its own obligations. The user's own
FFmpeg already decodes what the user has; the cost is that video needs an install, so the program must find it,
say clearly when it is missing and never fail without it. Reading frames of a long film in the player with an
external process per frame is too slow, so the picture is turned once into a low-resolution file of independent
frames that is one seek away at any frame.

**Decision.** Option 3. No codec and no FFmpeg is bundled; `atomik-video` finds `ffmpeg` and `ffprobe` (Settings
folder, then `PATH`, then the usual package folders on macOS), needs release 4 or later, and runs them only through
one trait with a fake for tests. The proxy is JPEG (every frame intra-coded; about 360 lines), packed in one indexed
file per film in a per-user cache that is pruned to 2 GiB. JPEG decoding is a small pure-Rust dependency that comes
with the viewer; the first item adds none (the viewer added it, see P).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## O. The video of a song and its time

**Question.** How does a song hold a film, and in which unit are its start and trim kept, given that the song is in
ticks and the tempo can change?

**Options.**

1. Ticks, like clips: the film's start and length are song ticks, converted with the tempo map.
2. Seconds as floating point.
3. Integer microseconds.

**Implications.** A film runs on the clock. In ticks, a tempo change would move the film in time and shrink or
stretch it against the picture, which is never what a user wants for sync (the tempo of a song is edited long after
the film is placed). Floating-point seconds do not compare or round-trip exactly, so an undo or a save and load
could move a start by a rounding error and the golden files would depend on the printer. Integers are exact; a
microsecond is far finer than a frame (a frame of 30000/1001 fps is 33 366.7 microseconds and has no exact integer
form in any unit, so no unit would be exact for frames: the viewer rounds to a frame, the model never counts them).
The tick of a position is still needed for the ruler; it is computed from the tempo map and moves with the tempo,
the stored start does not. The film is linked by path and never copied (a film is gigabytes); the cost is that a
moved film is missing until it is relinked, which the app marks and offers, comparing the length and frame rate with
the facts the project kept.

**Decision.** Option 3. `RackDoc::video` is one optional clip with a path, the probe facts, a start and a trim in
microseconds. It is saved as an optional ignorable root field of format 44 (no bump: a reader that does not know it
drops it with a warning and plays the song, which is all it can do), and edited by `Command::Video`.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## P. The JPEG decoder of the viewer

**Question.** Which decoder turns a frame of the video proxy into pixels for the viewer window?

**Options.**

1. `zune-jpeg`: a pure-Rust baseline and progressive decoder, `MIT OR Apache-2.0 OR Zlib`, one small dependency.
2. `jpeg-decoder`: pure Rust and older, but no longer developed.
3. `image`: a framework with a decoder per format, many dependencies.
4. FFmpeg for every frame (a process per frame, or one long-running process asked for frames).

**Implications.** The viewer decodes a frame per video frame while the song plays, so it must be fast and must not
need the user's FFmpeg at that moment (the proxy exists so that it does not). A process per frame is far too slow and
a long-running one adds a protocol and a second thing to kill. `image` brings formats nobody uses here. `zune-jpeg`
is maintained, reads what FFmpeg's motion JPEG encoder writes, and decodes a 360-line frame in a few milliseconds.
Its licence (any of MIT, Apache-2.0 or Zlib) is on the allow list of `deny.toml`. Its SIMD paths are `unsafe`
inside the dependency; the build turns the default features off and keeps the portable code, which is fast enough
at this size and keeps the amount of third-party `unsafe` in the program as small as it can be.

**Decision.** Option 1, `default-features = false` with `std`. Decoding runs on a worker thread of the app
(`FrameDecoder`), never on the UI thread or the audio thread, with a byte-limited cache of decoded frames.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## Q. The film's sound and "keep with video"

**Question.** How does the film's own sound get into the song, how is it lined up with the picture, and where does
the link that makes it follow the film live?

**Options.**

1. Extract the sound to a WAV file with FFmpeg and use the song's import (any sample rate, the bundle, the peaks),
   placing a plain audio clip.
2. Ask FFmpeg for the song's rate and channel count directly, and place the clip from the file.
3. Keep the sound inside the film clip (no audio track), played by the engine from the film.

For the link: a field of the film (the audio clip's id, how late the sound starts, a flag), or a field of the audio
clip, or a second command the user runs after each move.

**Implications.** The song already imports audio files, hashes and stores them, resamples to the song's rate and
draws peaks; option 1 reuses all of that and the sound is an ordinary clip the user can edit, mute or bounce.
Option 2 would add a second resampler path (FFmpeg's) beside the song's. Option 3 would put the film's decoder in
the audio path, which video must never touch. A clip starts on a tick, a fraction of a beat that is a few dozen
samples at usual tempos, so a tick alone cannot place the sound under the first frame; the skip into the asset
(`source_offset`) absorbs the rest, and the arithmetic has to be done in frames of the song's rate from the film's
microseconds. The link belongs to the film because the film is what moves and trims (the edit has to be one undo
step of both, planned from the film's new state), and because an audio clip has no idea of a film; as an optional
part of the already ignorable `video` field it needs no format bump.

**Decision.** Option 1, extracted at the track's own rate and resampled by the import, surround mixed down to
stereo by FFmpeg. The link is `VideoClip::audio_link` (clip id, lead in microseconds, a keep flag); `Move`, `Trim`
and `Relink` plan the film and the clip together as one compound edit and a drag merges both. The clip is recomputed
from the film's state each time. Importing the film's audio is one undo step with the new track.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## R. Controller profiles

**Question.** How does a hardware controller that is set up once keep working: as mappings saved in each project, or as a driver of its own?

**Options.** (1) A set of mappings written into the project's MIDI maps. (2) A profile file with the controller's own surface driver.

**Implications.** Mappings address a concrete device and live in the project, so a controller set up in one song would have to be mapped again in the next, and a layout that follows the selected device (knobs on whatever device is selected, faders on the strips of a bank) is not something a mapping can say. A driver reads a layout by position, follows the selection like the existing surfaces, owns its bank and its feedback, and the profile is plain data that can be shared. It adds one more kind of surface driver but no new plumbing: the actions are the ones the console surfaces already use, plus one for a remote knob.

**Decision.** Option 2. A profile is a JSON file in the settings folder, found by its MIDI port name, and a surface of the settings runs it (`profile:<name>`). The project format does not change.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## S. The update check

**Question.** How does the program learn that a newer version exists without sending anything about the user or the
machine, without a heavy network stack, and without ever installing anything by itself?

**Options.**

1. No check: the user looks at the project page.
2. A menu item that only opens the releases page in the browser: the program makes no request of its own.
3. An optional check with a small HTTPS client inside the program: one request for the list of releases, a notice
   when a newer version exists, nothing downloaded or installed.

For the client: `reqwest` (an asynchronous framework with its own runtime), `ureq` (blocking, small, rustls), or
`rustls` used by hand with a hand-written HTTP exchange. For the cryptography under rustls: `ring` (small, widely
used, a few C and assembly files) or `aws-lc-rs` (a C library and a heavier build). For the root certificates: the
bundled `webpki-roots` (the same on every platform, a data licence of its own) or the system store through a
platform verifier (one code path per platform, more crates).

**Implications.** Option 1 and 2 keep the promise that the program never touches the network, at the price that
few users ever learn about a release. Option 3 is the only network code in the program, so it has to be easy to audit:
one fixed address, a User-Agent that is only the program name and version, no cookie, no query, no redirect, a
timeout and a size limit, behind a trait with a fake so that no test can reach the network. Consent has to come
first: until the user has answered the question, nothing is sent, and Help > Check for Updates shows the question
instead of making a request. A runtime or an asynchronous framework would be a large dependency for one request a day
on a worker thread. `ureq` with rustls does exactly that with a handful of crates, all pure Rust except `ring`'s
small native part. The bundled
roots make the behaviour the same on the three platforms and need no system call; their licence (CDLA-Permissive-2.0,
a permissive data licence) is added to the allowed ones in `deny.toml`. The cost is that a certificate authority
removed from the bundle is trusted until the next release: acceptable for a request that carries nothing private.

**Decision.** Option 3: `ureq` 3 with rustls on `ring` and the bundled roots, HTTPS only, in `crates/update` behind
the `HttpGet` trait. The address is the list of releases of the project's own repository; a pre-release is offered
only to a pre-release build; a draft never; the release page opened by "What's new" is made from the checked tag,
not taken from the answer. At most one request a day after a Yes; a check by hand never waits. A failure is silent
(logged at debug level) unless the user asked. The answer is the workflow preference `update_check` and the time of
the last request and the skipped version are in `updates.json`.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

**Owner's answer, 2026-12-02.** The update check stays as shipped.

## T. The clip launcher: the override model and the transport rule

**Question.** When a track plays a launcher slot, what happens to the clips the arrangement has for it, and what does
a launch do while the transport is stopped?

**Options.** For the arrangement: (1) a slot plays on top of it; (2) a slot replaces it for that track until the user
gives the track back; (3) a slot replaces it only while it plays. For a launch with the transport stopped: (a) the
launch is refused; (b) it waits for the user to press play; (c) it starts the transport.

**Implications.** Option 1 makes a launched loop and the track's own clips sound together, which is never what the
user wants from one instrument. Option 3 makes the arrangement jump in when a slot stops, so stopping a loop in a live
set changes the music in a way nobody asked for; option 2 keeps the track silent until a clear gesture, but a track
then needs a way back (Back to Arrangement, and stopping the slot). Launching is a performance gesture: a refusal
(a) is a dead button, (b) hides the effect of the click until a second action, and (c) is what a producer expects from
a play triangle. The launch still waits for its quantize boundary, so a position on a bar line launches at once and
any other waits for the next one.

**Decision.** Option 2 with a way back by two routes: Back to Arrangement gives every track back at the next tick, and
stopping a slot (a track's stop square, Stop All, or a scene launch with Scene Stops Empty Tracks on) gives that track
back at the next boundary of the launch quantize. A track has exactly two states, the arrangement and a slot, and the
engine holds them in the song snapshot, so a song edit keeps a playing slot playing. A launch with the transport stopped
starts the transport (c) from where it stands; the engine itself keeps a request until play, so the app's two messages
need no order. The launcher is saved as an optional, ignorable field of the song, so the format stays as it is.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

*Note, 2026-11-09.* Format 45 is a batched bump made so that a reader of 44 can open what this build saves. The reader
of 44 only honours `"compat"` and `"ignorable"` in a file whose version is above its own, and refuses an unknown field
in a file of version 44, so the fields added after the 44 reader shipped (the clip launcher and the per-note expression)
could not be skipped under 44. Their rows are now `since` 45 and `ignorable`, the writer says `"compat": 44`, and a
reader of 44 opens a 45 file and drops those parts with a warning each. Every file saved now carries the two header
fields; a file before version 37 that carries them is read as the older file it says.

## U. Linux packages: AppImage and Flatpak from the release programs

**Question.** How does the program reach Linux users on any distribution without a second build of the program for
each package, and what may the sandboxed package see?

**Options.** For the programs in the Flatpak: (1) compile inside `flatpak-builder` with the Rust SDK extension, from
the source archive; (2) take the five programs of the release tarball as the source, with its checksum. For the
AppImage: (a) bundle every library the programs load; (b) bundle only what a base system may lack and take the
sound, font, display and graphics libraries from the host. For the Flatpak's reach: (x) a minimal sandbox that sees
only the document and music folders; (y) read-only access to the home folder, with the plugin folders named.

**Implications.** Option 1 makes the Flatpak a second, slower build (the whole workspace, with a vendored copy of the
crates because the build has no network) whose programs differ from the ones tested and signed everywhere else. Option 2
puts the same binaries in the `.tar.gz`, the `.deb`, the AppImage and the Flatpak, and the build is one `install` per
file; the cost is that the programs are linked on the CI runner, so the Flatpak needs the C library of its runtime to be
at least as new as the runner's (the smoke check runs `ldd` inside the sandbox, so a mismatch fails the build, not a
user). For that reason the Rust SDK extension is not part of the manifest: nothing is compiled. Bundling the sound
libraries (a) breaks on hosts whose ALSA plug-ins sit elsewhere, and the font and graphics libraries must match the
host's configuration and drivers, so (b) is the usual AppImage rule; with the programs' present needs it bundles nothing
today and the image still carries the factory library and the desktop files, so it needs ALSA, fontconfig and a graphics
driver exactly like the archive. A song, a sample folder and a plugin live anywhere under the home folder: (x) would
make the file dialog useless for most of the work, so (y), read-only, with `~/.vst3` and `~/.clap` listed so the
list of what the program reads stays visible. Flatpak reserves `/usr`, so `/usr/lib/vst3` and `/usr/lib/clap` cannot be
granted; plugins installed system-wide are not seen by the Flatpak (the AppImage and the packages see them). The
update check keeps `--share=network`, the only network use, because it is the program's own optional request; inside a
Flatpak its notice says to update with the software centre instead of pointing at a download page.

**Decision.** Option 2, (b) and (y). One desktop entry, one AppStream file (its releases list made from the version)
and the icons are installed under the app id `io.github.atomikfactory.AtomikRack` by all three Linux packages
(`packaging/linux`, `scripts/release/linux-share.sh`); the program sets the same id as its window class so the desktop
shows the right name and icon. The AppImage is built with the official `appimagetool` at a pinned version and checksum,
the Flatpak by `flatpak-builder` against `org.freedesktop.Platform` 25.08; both are built only by the release and nightly
workflows, and pull requests check the scripts, the manifest and the metadata without building.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

---

## V. The Markdown reader of the built-in manual

**Question.** The built-in manual shows the user documents of `docs/` inside the app. Which Markdown reader draws
them, and which files does the manual hold?

**Options.** For the reader: (1) a pure-Rust Markdown crate with a permissive licence (pulldown-cmark is MIT and pure
Rust); (2) a small reader of the subset the documents use, written in the project. For the files: (a) the user
documents only (`docs/README.md` and the generated `docs/KEYBOARD.md`); (b) every document of `docs/`.

**Implications.** A crate reads all of CommonMark, and the manual would still need its own layout, because the app
draws everything itself: the events of the crate would be turned into the same blocks and styled runs either way, so
the crate saves only the parsing, a few hundred lines that a fixture test pins down. It adds a dependency to the UI
crate, a licence and advisory line to keep, and behaviour (HTML blocks, reference links, nesting rules) that the
documents do not use and the layout does not draw. The in-house reader covers headings with GitHub-style anchors,
paragraphs, lists, fenced code, tables, quotes, rules, bold, italic, code, links and images (shown as their alt text),
and reads anything else as plain text; it never fails. Its cost is that a document that starts to use a Markdown
feature it does not read shows it as text until the reader learns it; the coverage tests parse the real documents, so a
heading or a link that does not resolve fails the build. For the files, the manual of the architecture, the tests and
the decision log is for contributors and would triple the compiled-in text for little use inside the app, and the
device reference alone is longer than all the user documents together; the sections that explain the app are in
`README.md`, which says where the reference is and links to it on the project page.

**Decision.** Option 2 and (a). The reader is `atomik_ui::manual::markdown`, the manual and its search are in
`atomik_ui::manual`, and the app compiles the two files in with `include_str!` (`app/src/manual.rs`), so the manual
and the documentation are one text. A link to a file the manual does not hold opens the page of the repository it names,
one request to a fixed address like Help > Documentation, and nothing else is ever opened from the text.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## W. How the interface is translated

**Question.** The interface should be usable in French, and adding another language should be one file. Which way
do the texts reach the language: a call at every place a text is written (`t("Save")`), a key per text with a
catalogue of identifiers (`menu.file.save`), or one lookup at the place where text is drawn?

**Options.** (1) A call at each place, with the English text as the key: readable, but the program draws text in a few
thousand places (labels returned by functions, tables of choices, helpers that cut a label to its room), so every one
would need editing, and a text added later without the call would silently stay English. (2) Identifier keys with a
catalogue per language, as `fluent` or `gettext` do: the right answer for a program that starts with it, but it replaces
every text of the code by an identifier, which makes the code harder to read and the change enormous. (3) One lookup
where a [`TextRun`](../crates/ui/src/canvas.rs) is made, with the English text as the key, plus a lookup of the same
kind where text is not drawn by the program (the native menus, the tooltips, the width of a tab).

**Implications.** With (3) every label that is written as a text is translated where it is drawn, in every panel,
and a text with no entry shows in English, so the program is always complete and the catalogue can grow one entry at a
time. The cost is that the lookup cannot tell a word of the program from a word of the user: a track called `Bass`
would show as `Basse`. The places that draw the user's own words (track, clip, strip and device names, file and patch
names, plugin parameters) take the `verbatim` road (`TextRun::verbatim`, `fit_label_raw`), and the menus translate only
their fixed texts, never the song, template and track names they list; a place not yet on that road shows a name
translated only when it is exactly a word of the catalogue. Text built with `format!` is found by its shape: an entry
may name values in braces (`Added {name}`) and then matches any text of that shape and puts the values into the French.
A count has a singular and a plural entry, and French counts 0 and 1 as singular. The catalogue is one text file per
language, `English text => texte`, included with `include_str!` (no file is read at run time, nothing can be missing),
parsed once, searched by binary search, and never allocates for a text it knows.

**Decision.** Option 3. The catalogue is `crates/ui/locales/fr.txt` and the lookup is `atomik_ui::i18n` (`t`, `tr`,
`tf`, `tn`, `key_name`). The language is a setting (`language` of `workflow.json`: `system`, `en` or `fr`), shown in
Settings > Video under the update question, where there was room; System reads the language of the operating system
once at start (the `sys-locale` crate, see [DEPENDENCIES.md](DEPENDENCIES.md)) and falls back to English. A change
applies at once: the shell hands the views a fresh theme, which drops every cache of drawn text, and lays them out
again. The project format is unchanged, because the language belongs to the person and not to the song. The tests
never read the language of the machine: the process starts in English and a test that wants French scopes it to its
own thread. The manual (`docs/README.md` and `docs/KEYBOARD.md`), the texts of Help Mode (`help/*.json`) and the
names of devices stay in English for now. The French uses the glossary at the top of the catalogue (Piste, Clip,
Boucle, Calque, Table de mixage, Envois, Retours, Réglages, Annuler, Rétablir).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## X. Themes are JSON files

**Question.** The colours of the interface were two constructors in code, Light and Dark. Users want their own
themes, and a third look (a neon, 1980s one) should not need a change of the program. How are themes kept?

**Options.** (1) More constructors in code: nothing can be shared or edited, and each theme is a release. (2) A text
format of its own: one more parser to write and test. (3) JSON, which the program already reads and writes for its
settings, with a version field.

**Implications.** With (3) the built-in themes can be files too, compiled in with `include_str!`, so the built-in and the
user themes go through one loader and a built-in theme is an example of the format. The cost is that a file can be wrong,
so the loader checks the version, the name and each colour, skips a file that fails (one log line and one message
naming the files, never deleting anything) and lets a file leave colours out: they come from the built-in theme it is
based on, so a theme made for this version still opens when a later version adds a colour. The built-in Light and Dark
files give back the old palettes byte for byte (a test compares them with the former code), so no existing rendering
changes. A theme is a preference and not project data: it lives in `workflow.json` (`theme_id`, written only when a theme
other than Dark, Light or System is in use, so an older file with `"theme": "dark"` still gives Dark) and in the
`themes` folder next to `settings.json`, and the project format stays as it is.

**Decision.** Option 3. The format is described in [EXTENDING.md](EXTENDING.md#9-making-a-theme). A theme sets the colour
tokens of `Theme` (about sixty), a few numbers that were already in `Theme`, and nothing else: no new styling
dimension. A glow on the meters and the playhead was left out, since it would cost frame time for one theme.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## Y. The pitch-keeping preview of a warped clip is a real-time WSOLA

**Question.** A warped clip plays a buffer rendered by a worker. Until it is ready the engine plays an interim read
through the clip's time map, which was a resampling: the pitch moved with the stretch and a transposition was not
heard. What should play instead?

**Options.** (1) Keep the resampling. (2) A real-time phase vocoder like the Tonal mode: FFTs on the audio thread,
a heavier and more complex state per clip. (3) A streaming WSOLA like the body of the Beats mode: overlap-added
windowed pieces of the source, each moved a little to continue the previous one, and a resample for the transposition.

**Implications.** WSOLA needs no FFT and only a few small buffers, so it can be built once and run with no allocation;
its cost is bounded by limiting the similarity search (a quarter frame either way, on the sum of both channels, every
eighth sample over candidates four apart, then refined), which measured about 2.4 ms per second of stereo audio at
48 kHz per clip (16 tracks of transposed interim warps took 8.9 % of real time against 5.1 % for the resampled read, see
[perf/BASELINE.md](../perf/BASELINE.md)), about 8 % of one core for 32 clips. It is rougher than the Tonal buffer on
sustained chords and smears attacks more than the Beats buffer, which is acceptable for the second or two before the
buffer replaces it. At a ratio of 1 with no transposition it gives back the source bit for bit, so an unstretched clip
does not change. The stretchers are preallocated per audio track when the song is compiled: a fixed cap of four keeps
the memory bounded (each is sized for 192 kHz, about 150 KB), and regions take the slots in turn, so two that sound
together never share one. A region that finds its slot busy within one block falls back to the resampling and is
counted.

**Decision.** Option 3 for Beats, Tonal and transposed clips; a Repitch clip without transposition keeps the resampling,
which is its true sound. Reversed and streamed clips keep their behaviour (no interim warp). Offline renders never use
it.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## Z. Vocal pitch edits are pinned to source frames and rendered with TD-PSOLA

**Question.** The Vocal mode of the audio clip editor moves the notes of a monophonic clip in pitch, flattens their
drift and moves them in time. What is saved, and how is it rendered?

**Options.** Saving: (1) the notes and their edits in clip time (ticks), (2) per-note edits in the asset's own frames,
with the note analysis done again on open. Rendering: (a) the Tonal phase vocoder with a time-varying ratio, (b) a
resample per note, (c) TD-PSOLA driven by the monophonic tracker's pitch.

**Implications.** Edits in ticks move away from their audio whenever the tempo or a warp marker changes; edits in
source frames stay on the note whatever the time map does, survive a split and a join by their span, and keep the file
small (the analysis is not saved: it is quick and found again). A resample moves the formants with the pitch (a
chipmunk voice); the phase vocoder keeps the length but smears the voice and moves the formants too. PSOLA overlap-adds
one grain per period at the new spacing without resampling the grains, so the spectral envelope stays put; at a ratio
of 1 the grains add back to the source exactly. It needs a pitch mark per period, which the tracker gives, and only
suits one voice at a time. Applying it to the asset span before the time map lets the warp stretch run on the corrected
audio (one more pass, no new combined engine) and keeps the bounce bit-identical.

**Decision.** (2) and (c): `pitch_edits` on the audio clip, pinned to asset frames, an ignorable field of format 45;
`atomik_dsp::stretch::psola` applies them to the span a warp job reads, then the warp runs. Each note glides in and out
of its edit over 20 ms. A clip with edits is always rendered, through the 1:1 map when warp is off. Timing moves use
warp markers, not a new kind of edit.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AA. Chords from audio: a voice-folded chroma, triad-biased templates, Viterbi on the beats

**Question.** How does Detect Chords from Audio turn a recording into chord-lane chords, and how far can polyphonic
audio to notes go?

**Options.** Chroma: (1) fold the raw spectrum into twelve bins, (2) fold the pitches a multi-pitch search finds.
Recognition: (a) a trained model, (b) templates of each chord quality scored by cosine, frame by frame, (c) the same
templates over beat units with a Viterbi pass. Polyphonic notes: (i) a transcription model, (ii) the voices of the
multi-pitch search tracked into notes.

**Implications.** A raw chroma counts a note's third and fifth harmonics as the fifth and the major third of the
chord, so a lone C reads as C major and a minor chord leans major; folding the voices of a harmonic-sum search with
iterative cancellation (a smooth harmonic envelope taken out per voice, at most six voices) counts each note once. A
model needs training data and a dependency and cannot be checked offline against synthetic material; templates are a
few lines, deterministic and cover every lane quality. Frame-by-frame decisions flicker on passing notes; units on the
song's beat grid (a beat, half bar or bar) with a self-transition bonus make chords change only on beats, at most once
per unit, and a cached analysis lets the panel re-score instantly. Triads come first by a small penalty on sevenths and
sixths, so a seventh wins only when it is clearly there; a bass bonus tells Am7 from C6. A recording off A = 440 is
corrected from the circular mean of the voices' fundamentals. Tracking the same voices into notes gives usable
sketches of a piano or guitar part, but harmonics shared by notes an octave or a twelfth apart, dense mixes and
distortion still lose or add notes.

**Decision.** (2), (c) and (ii): `atomik_dsp::harmony` (whitened STFT peaks as fractional keys, multi-pitch with
cancellation, tuning, chroma and bass chroma), `chords` (templates of 13 qualities on 12 roots plus no chord, Viterbi
over units, slash basses), `poly` (voice tracks into notes snapped to onsets). The key from audio compares the summed
chroma with the key profiles of `key_detect`; on an exact tie the major key wins.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AB. The song harmony reaches devices: compiled with the song, looked up per batch

**Question.** How do note devices (Key & Chord, the Arpeggiator, the CV Quantizer) read the song key and the chord
lane on the audio thread, live and in bounces?

**Options.** (1) Devices get the model's harmony through a shared lock; (2) the app sends key and chord changes as
timed events into each device; (3) the harmony is compiled with the song into sorted shared slices that the engine
swaps with the song, and the player hands each batch a fixed-size view of what holds over the batch.

**Implications.** A lock on the audio thread is out. Timed events need a route per device and a chase on every locate
and loop wrap. A compiled harmony costs a binary search per batch, follows locates, loops, tempo maps and the clip
launcher for free, and is the same in a bounce. A view that borrows the compiled slices cannot live in the copyable
time info the workers receive; a small copy can: the key and chord at the first frame and at every frame where one
changes inside the batch (eight at most; a 64-frame batch never holds more in music).

**Decision.** (3). `atomik_core::harmony::SongHarmony` (in `SongInput::harmony`, built by `song_harmony` in the
renderer) and `HarmonyNow` in `TimeInfo::harmony`, read through `ProcessContext::harmony`. A change lands on the frame
where a note of the same tick is emitted. Stopped, the batch holds the harmony at the playhead. A harmony edit now
reports `SongChanged` so the engine gets it with the next song swap. The new device params are appended with defaults
that follow nothing, so older songs and patches play as before.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AC. The Learn strip of a plugin window is a docked window of its own

**Question.** Learn in the plugin window needs a thin app-drawn strip with the plugin's name and the LEARN AUTOMATION
and LEARN MIDI toggles at each plugin editor. Where does it go for each kind of editor: the embedded ones (our own
top-level window, with the plugin's view embedded in it) and the external ones (the window of a sandboxed plugin's own
process, the default)?

**Options.** (1) Inside the editor window: the window grows by the strip's height, the plugin's view goes into a native
child area below it and the app draws the strip above; (2) a borderless window of the app, docked to the editor
window's top edge and following its moves and resizes, for both kinds; (3) the strip only in the parameter pane.

**Implications.** (1) needs a native child window (a child `HWND`, an `NSView` subview, an X11 subwindow) between the
top-level window and the plugin's view, which the app can only make through `unsafe` platform calls (the workspace
denies `unsafe` outside the plugin backends), and it cannot reach into the window of a sandboxed plugin's process at
all. (2) never puts a surface over or beside the plugin's view inside one window, so it cannot cause the flicker and
focus bugs that made the editors top-level windows in the first place; it needs the editor's frame, which our own
windows give and which a plugin's process now reports (`GuiFrame`, on every move and resize and when the editor is
shown). (3) leaves the user's eyes on the rack instead of the plugin.

**Decision.** (2), with (3) as the fallback. The strip is an undecorated window with its own surface, shown without
being activated, owned on Windows by the editor window (embedded) or the app window (external) so it stays above them
and minimises with them, an X11 utility window on Linux; it docks right above the editor's frame, or below it when
the space above is off the screen. A Wayland session gives no window positions, so it has no strip; the parameter
pane's top bar has the same two toggles everywhere. The mode is view state per editor, never saved.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AD. Webcam hand tracking: the camera, the models, privacy and the gesture rules

**Question.** The webcam is to become a controller: pinch the thumb and index finger in front of the camera and
twist the wrist like a knob. How is the camera read on each system, how are the hand models run, where do the model
files come from, what happens to the pictures, and how is the gesture decided?

**Options.** Camera: (1) `nokhwa` on every system; (2) `nokhwa` on Windows and macOS and a pure Rust Video4Linux
client (`linuxvideo`) on Linux; (3) OpenCV; (4) the platform calls by hand. Inference: (1) `tract` reading the
official `.tflite` files; (2) `tract` on `.onnx` files converted from them; (3) ONNX Runtime or the TensorFlow Lite
C++ library through bindings. Model files: (1) bundled in the installer; (2) downloaded once after the user agrees;
(3) a bigger model that is downloaded every run. Gesture: a trained gesture network, or plain rules on the 21
landmarks.

**Implications.** `nokhwa` is Apache-2.0 and wraps Media Foundation and AVFoundation, but its Linux backend goes
through `v4l`, whose `v4l2-sys-mit` runs `bindgen` at build time (libclang and the kernel headers on every build
machine and in CI); its default JPEG decoder is a C library, and the program already has `zune-jpeg`, so the default
features are off and the frames are converted in `camera/convert.rs`. `linuxvideo` is 0BSD (added to the allowed
licences), has no `bindgen` and no system library, and reads Video4Linux with the plain kernel interface. OpenCV is a
huge C++ dependency. Platform calls by hand mean `unsafe` in our crates, which the workspace denies; the capture
crates use `unsafe` inside, ours does not. `tract` is pure Rust (MIT or Apache-2.0) and reads the official `.tflite`
files directly: both models load and run, so no conversion script, no extra hosting and no second copy of a file
whose licence is not ours to republish. Its build script only asks the C compiler of the machine which assembly it
can use (every macOS and Linux build machine has one). ONNX Runtime and TensorFlow Lite are C++ libraries with
downloads or a CMake build. The two models are 2.3 and 5.5 MB; bundling them makes every installer bigger for a
feature that not every user has a camera for, so they are downloaded once, after a dialog that says what, from where
and how big, from one fixed HTTPS address each (`ureq`, no redirect, nothing about the user or the machine), and are
checked against a SHA-256 written in the source at the download and again before each run. The camera picture is
the most private thing the program can touch: it is only used after a user action, only in memory (never written,
logged, sent or put in a project), only while the camera is on, and a lit indicator shows when it is (the
application side comes with the wiring). A twist read from the wrist angle needs no network: the gesture is the
angle of the wrist-to-knuckle line and the distance between two fingertips.

**Decision.** (2), (1), (2), plain rules. The crate is `atomik-vision`, with no dependency on the application. The
pinch is the thumb tip to index tip distance over the hand size (wrist to middle knuckle): it starts below 0.25 and
ends above 0.40, so a hand near one number does not flicker; the numbers come from the synthetic hands of the tests
and wait for hand checks. The twist is a ratchet: the angle of the wrist-to-knuckle line, unwrapped, smoothed with a
One Euro filter and measured from the angle at the moment the pinch began, so a user can open the hand, turn it back
and pinch again to keep turning; a change under 1.5 degrees is held back, so a still hand does not drift. *Revised
(Nov 14, from a hand check):* a wrist cannot turn half a turn, and a user turns a knob that faces the camera like a
bottle cap, fingers pointing at the lens, which leaves the wrist-to-knuckle line a few wandering pixels long. The
twist is now the turn of that line and of the knuckle line (index to little finger), each weighted by the square of
its length in the picture in this frame and the last; the hand size is never under the knuckle line over 0.85; and
the pinch distance counts the model's depth of the two fingertips, so loosening a grip towards the camera lets go. A hand that
is lost keeps its pinch for 150 ms, then the pinch ends. The palm detector runs only when no hand is followed (the
landmarks of one frame frame the next), so a followed hand costs one run of the landmark model. The capture is on its
own thread with a one-frame handoff (the newest frame wins, nothing queues).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

**Owner's answer, 2026-12-02.** The webcam hand tracking, with its camera, models, privacy and gesture rules, stays as shipped.

## AE. Webcam knob: the camera target, the gesture and the switch

**Question.** A pinch and twist of the hand must turn "a knob". Which one, how far does a twist move it, how does it
join the undo history and the automation, and when is the camera on?

**Options.** Target: (1) the control under a pointer that follows the hand (needs the camera to see the screen);
(2) the control last pressed with the mouse; (3) the selected device's first param. Move: (1) a position of the hand
sets the value; (2) a ratchet of the twist adds to it. History: (1) every twist is a step; (2) a pinch is one gesture
through the path a mapped controller uses. Switch: (1) a setting that starts with the app; (2) a switch the user turns
on each time.

**Implications.** (1) of the target would need the camera to find the screen and the pointer. (3) hides what will
move. (2) is what the user already sees and does with the mouse, and every press on a control already reaches the app as
one event (`ParamTouched`), so there is one place to set it and no second hit test. A plugin's own window is not
the app's: its touch detection (a gesture begin, or the first change after half a second) is reused, whether or not a
Learn mode is armed. A position of the hand (1) jumps the value when the pinch starts; the ratchet adds the twist to
the value the control has, so it never jumps. The gesture reuses the merge id and the held gesture of the mapped
controllers (`GestureKey`), so one pinch is one undo step, Touch automation writes while the fingers are together and a
plugin parameter moves like any other. A switch that starts with the app would put a camera in use without a user
action.

**Decision.** (2), (2), (2), (2). The camera target is the last control pressed, a `(device or strip, param key)` in
view state only: never saved, cleared when its device goes (a delete or the undo of its creation), marked with a ring
and a small lens while the camera is on. A twist of `d` radians adds `d / full_turn` of the normalised range, where
`full_turn` is the setting "Twist for full range" (30 to 360 degrees, default 150); with "Fine control by distance" the
hand size at the pinch scales it from 1 (a hand of 0.12 frame heights or smaller, far away) to 0.5 (0.30 or larger,
near), linearly in between. A stepped param counts steps from where the pinch began, one for each step width of turn,
and takes a step back only after a whole step width the other way. The turn is kept inside the range, so there is no
wind-up. A pinch with no target changes nothing and says "Click a knob first". The camera is off by default, on only
after the user turns it on (the CAM button, `camera.toggle`, View > Panels > Camera), and off when turned off, when the
app quits and on any camera error; the hand models download only after the consent dialog's Download. The settings
(camera, hand, full turn, dead zone, reverse, fine control, pinch sensitivity, preview) are workflow preferences in a
`camera` object of `workflow.json`, never in a project. The format is not changed.

**Calibration (added after the first hand check).** A wrist turns about 150 degrees from one side to the other, so the
first defaults (270 degrees, a quarter near the camera) asked for far more twist than a hand gives, and "Pinch
sensitivity" was read as a twist setting. The default is now 150 degrees, the near scale 0.5, the setting is called
"Pinch detection", and `camera.calibrate` measures the user: a held still pinch (1.5 s after 0.3 s to settle) gives
the jitter `j` (peak to peak), then the right end and the left end (each held 0.8 s within max(2, 2j) degrees, the
right at least 10 degrees from the start, the left at least 20 from the right). `full_turn` is the span between the
ends, the dead zone (a tracker setting, 0.5 to 6 degrees, default 1.5) is `0.75 j + 0.3`, and `reverse` is set when
the right end reads below the left. The angle is the tracker's, before `reverse`, so a calibration never depends on
the last one. Letting go starts again from the still step; 30 s without finishing, the command again or the camera
going off change nothing. A pinch turns no knob while it runs, and the result is saved to `workflow.json` at once.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AF. The camera as a virtual MIDI controller: how a mapping names it, and why the format is unchanged

**Question.** The webcam is to be a controller that MIDI Learn can map to anything, next to the knob it already turns.
How does a saved mapping say that its source is the camera, which controls does a hand have, and which notes may reach
an instrument?

**Options.** Source: (1) a new field on a mapping and a project format bump; (2) the `surface` field, with a reserved
surface name; (3) the `port` field, with a reserved input name. Controls: (1) a set the user defines; (2) a fixed set
per hand. Notes: (1) the camera is a keyboard like any port; (2) a controller whose notes feed mappings only, with a
switch to play an instrument.

**Implications.** (1) needs a bump and a migration for something the existing fields already say. (2) would make a
camera mapping look like a generic surface, which has its own lock and device logic, and a user may name a surface
"Camera". (3) is the field a mapping already uses for "this input only": a mapping with a port hears that port only, and
the camera goes through the same list of ports as the others in the MIDI Mappings panel. A user-defined set of controls
needs a place to edit them; a fixed set is documented once, has fixed channels (the right hand 1, the left hand 2) and
lets mappings, presets and the documentation agree. A keyboard that plays by default would put a note on the selected
instrument every time a finger touched, with the camera in front of a person who is talking, gesturing or just working.

**Decision.** (3), (2), (2). A camera source is `port = "atomik:camera"` (the reserved name, shown as Camera), on channel
1 or 2, with the fixed controller or note of its control: twist is controller 20 (a relative encoder in two's
complement; a learned twist starts as an endless encoder), the pinch is note 60, the palm height controller 21, left
and right controller 22, hand closeness controller 23 and the open palm note 61. Camera messages are heard only by
mappings whose port is the camera, and the camera's mappings are heard by nothing else, even a real port that is named
the same. Nothing changes in a saved project: a mapping that names the camera is an ordinary mapping with a port, the
format stays 45 and an older build reads such a mapping as one that listens to an input it does not have. The camera's
mode (Turn clicked knob, MIDI controller, Both) is a workflow setting; with MIDI Learn armed the camera sends in any mode
so a control can be learned without switching. The camera's notes play an instrument only with the setting "Camera notes
play the selected instrument", off by default: a note track on all inputs never hears them. The note tracks have no
per-track input choice yet, so that setting stands for choosing Camera as an input.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AG. Meter panels on strips and plugin devices: where the tap sits, what it costs, how big the FFT may be

**Question.** A console strip or a plugin device should be able to show a spectrum or a phase meter without a device
being inserted in a chain. Where does the panel get its signal, what does that cost while nobody looks, and how large an
FFT may it run?

**Options.** Signal: (1) an analyser device that the app inserts and hides; (2) a second tap in each strip with a switch
param of its own; (3) the tap the strips already have, with the point after the fader and a flag in the tap that the UI
sets. Cost: the flag is read once per block, or the tap always writes. Size: raise the ring of every tap, or give
the large ring to the spectrum device only.

**Implications.** (1) changes the graph, the latency report and every bounce, and has to be undone when the panel
closes. (2) adds a param to every strip and plugin (the plugin layout is versioned and part of its saved state) for
something that is not part of the sound. (3) adds nothing to a descriptor or the format: the flag lives in the
`ScopeTap` the engine already hands to the UI, `Arc` shared, so the UI sets it without a message to the audio thread
and the device checks it with one relaxed load per batch. A plugin device has no tap yet and gets one the same way. A
ring of 131 072 frames is 1 MiB: every strip and plugin would pay that for a size almost nobody uses, so the strips and
plugins keep 32 768 frames, which serves analyses up to 16384 points (a read is capped at half a ring so the writer can
never lap it), and only the spectrum device has the large ring and the sizes 32768 and 65536. The analysis is the UI's
already (`atomik_dsp::spectrum`), so the size is not a real-time question; a 65536-point FFT is about a millisecond.

**Decision.** (3), the flag read once per batch, the large ring on the spectrum device only. The point is after the fader and the
pan of a channel or bus, after the fader of the master and after the bypass mix of a plugin device; the pre-fader point of
the Spectrum EQ window wins on a strip it also shows. With the flag off nothing is written and the output is
bit-identical, with it on the output is still bit-identical, because the tap only copies. The panels are view state, not saved.
The second curve of a spectrum panel is another strip (its own tap, switched on too) or the reference track, whose
long-term average spectrum is measured with the file on the worker that decodes it and moved by the matched gain and the
trim. A trim is one more optional field of a reference in the `references` list, written only when it is not zero, so
the project format stays 45 and a build without it drops the field with the list.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AH. Webcam gestures: a fixed vocabulary, a table that is empty by default, and a per-project override

**Question.** The webcam should do more than turn one knob: a second hand, a few gestures that run app commands, and
camera settings that follow a project. Which gestures, how are they mapped to commands, what happens by default, and
where does a per-project choice live without a format bump?

**Options.** Vocabulary: (1) a set the user records; (2) a small fixed set found by plain code from the landmarks.
Mapping: (1) only MIDI Learn on notes; (2) a table of gesture to command (a picker like the keyboard editor's), with
the notes as well. Default: (1) a useful set on; (2) the table empty, with a Suggested button. Per project: (1) a
format bump with a new required field; (2) an optional ignorable root field.

**Implications.** A recorded gesture needs a classifier and training data the project does not have, and a false
positive stops or records the song in front of an audience, so the vocabulary is fixed and tested on synthesized hands
like the pinch: fist, thumbs up, point and peace (each from which fingers are extended or curled, held 300 ms), the open
palm that already existed (a second for a command, so an ordinary pause of the hand never plays) and a swipe (half a
frame height in 400 ms, mostly sideways, with a lockout). A command runs through the shell exactly as its key would, so
it asks whatever that key asks and no confirmation dialog is added. A gesture fires once per hold, re-arms only after the
hand changes pose, waits 500 ms after any command, and never fires while a hand pinches (a pinch is a knob or the pad);
a hold that is ready inside the cooldown stays silent rather than firing late, which is the predictable choice. The same
gestures are Camera notes 62 to 67, so MIDI Learn can map them with everything else. The two-hand pad is both hands
pinched: the middle between the palms and their distance are X, Y and spread (controllers 24 to 26 on a third channel,
or the last two clicked knobs, one undo step as a batch with one merge id). The per-project override is the optional root
field `camera` (the mode and the table, ignorable, written only when set), so the format stays 45 and an older build
plays the project as before.

**Decision.** A fixed vocabulary of fist, open palm, thumbs up, point, peace, swipe left and swipe right; a table of
gesture, hand (either, left or right) and command in Settings > Camera that is **empty by default**, with a Suggested
button (fist = Stop, open palm held for a second = Play, thumbs up = Record); the gestures also as notes 62 to 67; the
pad on channel 3; and the `camera` project field. The defaults are off because a gesture is the one input that fires
without the user touching anything: a wave at a friend, a stretch or a stopped hand must never stop, play or record, so
the user opts in, and sees what they chose.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AI. A clip that opts out of the song key: editor only, and a chord in Sound Match on the poly synth

**Question.** A note clip follows the song key unless it has a scale of its own. Should a clip be able to opt out of the
key without having a scale, and should the devices that follow the song key (Key and Chord, the CV Quantizer) skip its
notes too? And when a sound held to be matched is a chord, which synth plays it and how is the match measured?

**Options.** Opt-out: (1) editor only (no highlight and no snap from the key); (2) editor and devices, by tagging each
note event with the clip it came from. Chord in Sound Match: (1) keep one pitch and ignore the other notes; (2) the poly
synth plays every note, with the chord named; (3) the FM synth.

**Implications.** The engine hands a device bare note events (a frame offset, a key, a velocity): a note carries no clip
of origin, and adding one touches every event the devices copy on the audio thread, for one flag. A device reads the song
key at the frame it sits at, not for a clip. A chord has no single pitch and its partials do not line up as one note's do,
so the single-pitch curve and the harmonic kind mean nothing for it; the level and brightness curves still do.

**Decision.** Opt-out (1): the toggle `Follow song key` (the Scale menu of the piano roll) is a clip field written only
when off (ignorable, so the format stays 45), and it is limited to the editor: the clip is not highlighted or snapped by
the song key, and the devices keep following the song key for its notes. The document says so. Chord (2): the sound is
read with the multi-pitch analysis of the chord detection, a key counts as a note when it is in most of the loud frames
and at least a third as strong as the strongest, and fewer than two pitch classes is one note, which takes the single-note
path exactly as before. The poly synth plays all the notes on as many voices; the waveform and the envelopes come from the
profile as for one note; the pitch curve is left out of the match; the numbers show the chord and its notes in place of
the pitch.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AJ. Plugins that share a process, editors in the sandbox, and a quarantine that holds at load

**Question.** (1) Should several sandboxed plugin instances be able to share one child process, and what is the crash
domain? (2) Can a sandboxed editor be embedded in a window of the app, so that the Learn strip sits inside it? (3) A
plugin that failed three times in a row is quarantined: should a project that uses it still load it, and should the
manager say why?

**Options.** Sharing: (1) always one child per instance; (2) a setting with three levels, and a choice per plugin;
(3) a shared child with one thread for all instances. Embedding: (1) keep the companion window; (2) re-parent the
child's window into a window of the app, per platform. Quarantine: (1) hide only (as a disabled plugin); (2) do not load
it in a project until the user says so.

**Implications.** One child per instance isolates fully and costs a process each; a shared child costs less but a crash
or a hang of any plugin ends or stalls every plugin in it, and the plugins share the child's main thread (editors, timers,
licence dialogs). The audio path is the part that must stay real-time safe: each instance has its own shared block and
doorbell, and one thread serving two instances would let a slow plugin delay another's batch. Embedding across processes
is a platform matter: a Windows child can make its window a child of a window handle the app sends (the handle is the
same kind the owner already is), with focus and resize to manage between two threads of two processes, and the winit
call that does it is `unsafe`; X11 can re-parent a window with XEmbed; macOS has no embedding of a view of another
process without remote views. A quarantine that only hides leaves a project that uses the plugin to crash again and
again; one that blocks the load turns a device into a stand-in the user can decide about.

**Decision.** (1) The setting `plugin_process` (Settings > Plugins) has three levels: one child per plugin instance (the
default, today's behaviour, and the only wire traffic when it is chosen), one per plugin file, and one shared child
(always per plugin format). A plugin can ask for its own child or for the shared one in the plugin manager's PROCESS
column, kept in `plugins_user.json` and not in the project. A group child (`atomik-plugin-host --group`) holds at most 16
instances, and the 17th starts another child of the same kind. Each instance of a group has its own slot on the control
channel, its own shared audio block, its own doorbell and **its own audio thread**: the audio path of an instance is
exactly that of an ungrouped child, and no queue or lock is shared between instances on it. The crash domain is the
process: when it ends or is stopped (a crash, a hang, a call that was not answered, a broken protocol) every instance in it
is lost together, each reason names the group and its plugins, and RELOAD creates new instances, which start a new group.
A hang timeout of one instance stops the whole child. An instance that is closed leaves its group and the child goes on for
the others; one that does not answer is abandoned, not killed, so a slow close never punishes the others. A setting change
applies to instances created after it. (2) Windows was investigated and is not built: it needs the child to create its
window as a child of the app's handle (an `unsafe` winit call in the child crate, a resize and focus protocol between the
two processes, and the strip drawn by the app in the same window), and none of that can be tested without a window; the
app also keeps editors out of its own GPU window on purpose. The companion Learn strip stays on every platform. On Linux
an XEmbed re-parent is not cheap with winit (it needs the X11 window of the app's editor window and the plugin's own
window ids across processes) and stays a companion window; on macOS it is not possible across processes. (3) A quarantined
plugin is not loaded when a project opens: its devices stay stand-ins that say QUARANTINED with the reason of the last
failure, the rest of the project opens normally, and LOAD ANYWAY (the RELOAD button) loads that device, for this session,
without lifting the quarantine; TRY AGAIN in the manager lifts it. The project file is unchanged: it is a decision at load.
The reason (Crashed, Hung or Could not load, three times in a row, and the plugin's own words) is kept with the quarantine
in `plugins_user.json` and shown in the manager's status column and its tooltip.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AK. Stem separation: signal processing, because no model is free of non-commercial terms

**Question.** How does the program split a song into vocals, drums, bass and other, under the rule that a model whose
weights or training data carry non-commercial terms is not used?

**The rule.** A model whose weights OR training data carry non-commercial terms is a no-go, however permissive the
licence written on the weights is.

**Rejected.** Open-Unmix `umxhq` (MIT on the weights, but trained on MUSDB18-HQ, whose terms are non-commercial: a
licence on the weights does not remove the terms of the data); Open-Unmix `umxl` (CC BY-NC-SA 4.0); Demucs (the author
wrote that the weights "are not covered by the MIT license, and are provided only for scientific purposes"). Other
published separators were looked at and fail the same rule: they are trained on multitrack sets released for
non-commercial research (MUSDB18 and others under CC BY-NC-SA) or say nothing about their weights.

**Decision.** `atomik-stems` is a signal-processing separator with no model and no download, so there is no network
use, no file to host and no licence to carry. It is a 2048-point STFT with a hop of 512 (46 ms, 21.5 Hz bins). The
drums are the percussive part of a harmonic/percussive split: a median of 17 frames across time (about 200 ms) is the
harmonic estimate, a median of 17 bins across frequency (about 370 Hz) the percussive one, and the soft mask is the
percussive power over the sum of the two. The bass is the harmonic part under a smooth crossover (a smoothstep from 100
to 200 Hz, centred on 150 Hz). The vocals are the harmonic part above it that is centred in the stereo image (a mask
from the left/right similarity of each cell) with a weight that keeps the voice's range (to 5 kHz) at full strength; a
mono input has no image, so its vocals are the 200 Hz to 5 kHz harmonic band at a weight of 0.6, and the dialog says so.
The other stem is the mix minus the three, in the time domain, so the four add up to the mix to float rounding. A song
is cut into chunks of 20 s with 1 s of context and a linear crossfade, so memory depends on the chunk; the median passes
run on a few threads over frame ranges, and every cell is the same function of the same inputs, so the same input
gives the same bits whatever the thread count. A 3-minute stereo song takes a few seconds in a release build.

**Limits, said in the dialog and the README.** It is a fast split with bleed between stems, not a learned model: a
kick leaks into the bass, a snare tail into the other stem, a centred guitar or synth into the vocals, and reverb is
shared. It is a starting point to mix with.

**Later.** The `StemBackend` trait stays, so a model can be plugged in when one exists whose weights and training data
both allow commercial use and redistribution in a GPL-3.0 program. None is known today.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

**Owner's answer, 2026-12-02.** Signal processing stays the default for stem separation. A model the user downloads and opts into is planned for later; it is not built yet.

**Later, 2026-12-03.** The opt-in model was built: see CS (Spleeter 4-stem, downloaded by the user, the built-in split still the default).

## AL. Meter taps: a point flag and a large ring on request, and the device curve beside the device

**Question.** How can a meter panel show a strip before its fader, and a window of 65536 points, without a megabyte
per strip, a lock on the audio thread, or a change to what a bounce renders?

**Decision.** The tap (`ScopeTap`) gains a **point flag** next to its live flag: a strip writes the signal after its
EQ, inserts and parallel compressor (the point the Spectrum EQ window already used) when the flag says PRE, and its
output otherwise. The flag is read only while the tap is live, so a tap nobody shows still costs one relaxed load. The
point belongs to the tap, and a tap is shared by every panel of a strip, so the app sends PRE for a strip while any
panel of it asks for it; a strip drawn only as a second curve stays POST. The tap also gains a **large ring** of 131 072
frames that the UI allocates when a panel picks 32768 or 65536 points and stores in a `OnceLock`: the writer does one
`OnceLock::get` per block (an atomic load) and, once the ring exists, writes into both rings; no lock and no allocation
on the audio thread, and no `unsafe`. The history of the large ring starts at the first block written after it
appeared, and a read takes the ring that holds more, so the first second of a large window is short rather than wrong.
Nothing of this is in an offline render, so a bounce is the same to the bit.

**The second curve of the Spectrum device** is project data beside the device, not a parameter: a source is a strip or
the reference track, and a parameter is a number, which would tie the curve to the position of a strip in the console.
It is the optional root field `spectrum_curves` of format 45 (ignorable), with one undo step per choice, like the fold
state of the insert areas (`inserts_folded`). A key whose device is gone is not written.

**Rejected.** A large ring on every strip from the start (about 1 MiB times every channel and bus for a feature few
use); growing the ring on the audio thread; a per-panel tap (a second copy of the signal per panel, and an engine
change for each).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AM. Formant-preserving pitch shift in the Tonal engine, and where the comp is edited

**Question.** How does a transposed chord or a whole clip keep its formants, where does that run, and how does the
audio clip editor edit takes without a second comp?

**Decision.** The phase vocoder of the Tonal mode moves the envelope itself. A pitch shift is a stretch followed by a
resample, which moves every formant by the pitch ratio `r`. Before the resample, each synthesis frame's bins are
multiplied by `E(j * r / s) / E(j)`, where `E` is the smooth magnitude envelope of the analysis frame and `s` the
formant shift (1 for none); after the resample the envelope is `E(f / s)`. `E` comes from **cepstral liftering**: the
log magnitude spectrum is turned into a cepstrum, the quefrencies below about 1.25 ms are kept (a linear taper to
2.5 ms) and the result is transformed back. LPC was left out: it needs an order per sound and a stable filter, while
the lifter has one number that follows the sample rate. The gain is limited to a factor of 16. It uses only IEEE
arithmetic and the deterministic logarithm and exponential of the crate, so the render is bit-identical on every
platform, and a clip that does not use it takes the same path as before to the bit. It runs in the **rendered buffer
only**: the real-time stretcher (a streaming WSOLA) has no spectrum, so the preview of a clip that is still rendering
keeps the formants moving with the pitch until the buffer is ready. Adding an FFT stage to it would need its own
buffers and a latency; not done.

**Stereo link.** With the option on, the peaks and the phase rotations come from the mid (from the louder channel for
a frame whose mid is nearly empty) and both channels take the same rotation, so every bin keeps the phase relation of
the left and the right. It is a clip option, off for every existing clip, because turning it on changes the render;
no new-clip default was added (the Interface and Workflow tabs are full).

**Saved fields.** `keep_formants`, `formant` (cents) and `link_stereo` in the clip's `warp` object, written only when
set, ignorable at format 45: an older version drops them with a warning and plays the clip as before.

**Comp.** The comp stays the take group's `CompSegment` list, edited by commands on the group; the editor's Comp mode
is a larger view of it. `SetCompRange` is `SetCompSegment` with the crossfade at its two cuts in one step, so a drag
is one undo step; `FlattenComp` replaces the group and its compiled clips by one clip of a render the app made on the
freeze worker (the render path Join Clips of different files uses), also one step. Neither needed a saved field.

**Rejected.** A formant stage after the resample (it would need a second analysis of the shifted signal); LPC; a
second comp model for the editor; making the stereo link the default (it changes old renders).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AN. Plugin state is collected in the background in the live app; explicit saves still wait

**Question.** A plugin answers a request for its state on its own main thread, which is busy exactly when the state
has just changed (a patch loading in its window). The app asked on the UI thread, a second after each change, before
every command and when an editor closed, so a busy plugin froze the whole interface until it answered or was stopped
for taking too long.

**Decision.** In the live app the state is asked for without waiting and stored when it arrives. The request has a
slot of its own on the control link, so it can be out while other calls go on, and nothing times it out: a plugin
that is busy answers when it is free, and one that is gone is noticed by the process watch as before. At most one
request is out per instance. A request that comes while one is out only asks again when that one lands, and an
answer that was overtaken by a restore of the state is dropped. A late, failed or dropped answer never replaces a
stored state. The step in the undo history appears when the state arrives, and changes inside one request fold into
it as bursts already did.

A wait stays only where the stored state is about to be used: save, archive, share, templates, versions, an audio
restart and a preset load need the state now, and undo, redo and any command that could remove, replace or copy a
plugin device capture first, so the removal's undo and the copy carry the latest state. Those take
the request that is out instead of sending another. A recovery snapshot never asks: it is written from
the stored states, and a periodic one asks every plugin first and goes without those that have not
answered after two seconds.

**Rejected.** A shorter timeout (a working plugin is still stopped, and the freeze is only shorter); a thread that
waits for the plugin (a second place that can stall, and the answer still has to reach the document on the UI
thread); capturing on every parameter change (a plugin that flags itself dirty after a capture would loop).

**Open.** What a save does when the plugin does not answer in time: see AO.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AO. A plugin that is alive is never stopped by a timeout; the user decides

**Question.** A request to a sandboxed plugin that is not answered in time (ten seconds for the state, a restore,
an activation or the presets; twelve missed cosmetic calls in a row) stopped the plugin's process and marked it
crashed. In a real log this happened to a plugin that was working: its main thread was busy, its audio thread was
still running. Stopping it lost the user's sound and every setting made in its window since the last capture.

**Decision.** A timeout stops a plugin's process only when the process shows no sign of life. The sign of life is a
counter in the shared block that the process's audio thread bumps on every pass of its loop (one relaxed store, a
pass at least every ten milliseconds whatever the plugin's main thread does); a timed-out wait that sees it move in
its last half second leaves the process alone. The call fails, and the plugin is NOT RESPONDING: the app stops
waiting for it (every later call fails at once, without being sent, and a cosmetic call returns its neutral result),
asks it for nothing more, and the state ends by itself when the late answer arrives. The plugin is not marked
crashed, does not count toward the quarantine and keeps the last state stored for it. The user decides: RELOAD
stops the process and starts a new one from the stored state. A save, archive, share, template or version while a
plugin does not answer completes with the stored state and tells the user once; an audio restart and the removal of
the device go on the same way and write a line in the plugin log. A process with no sign of life is stopped as
before, with the same text, and offline rendering (a bounce, an export, a freeze) keeps its watchdog and stops on a
timeout, so a render never depends on the clock and never enters the state.

**Rejected.** Waiting without a limit (a wedged plugin would block a save forever); a longer timeout (a working plugin
is still stopped, later); a heartbeat written by the plugin's main thread (it stops exactly when the plugin is
busy); a thread in the app that pings the plugin (a second place that can stall); failing a save while a plugin does
not answer (the user loses the rest of the project to one busy plugin).

**Open.** Whether a plugin that stays NOT RESPONDING for minutes should offer to be stopped without the RELOAD
button; whether the notice after a save should offer to save again once the plugin answers.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AP. Render workers spin only inside a callback, and the automatic count follows the physical cores

**Question.** With an audio stream open, every render worker kept a core busy even with the transport stopped and
nothing sounding: the app's worker linger (500 000 spins, chosen so that workers are already awake when a callback
needs them) is longer than the gap between two callbacks, so workers never parked. A stopped 100-device rack cost
829 % of one core with 8 workers and 216 % with 2 (about 20 % with none), and a machine of two cores and four
threads was counted as four cores and given three workers.

**Decision.** The pool has an atomic "a callback is active" flag. The audio thread raises it at the start of every
render call that can use the pool (a plan with a level of two or more devices, a pool that is not empty), unparks
every live worker so the wake-up overlaps the first serial work of the call, and lowers it at the end of the call.
A worker spins while it has spun fewer than the linger **and** the flag is up; otherwise it parks. Inside a callback
nothing changes; between callbacks no worker spins. The audio thread uses atomics and `unpark` only. The linger
setting keeps its choices and its default (500 000 spins): it now bounds the spinning inside one callback, which is
bounded by the callback itself, so the long value costs nothing between callbacks and keeps workers awake through
a long callback. Offline rendering is unchanged in output (bit-identical for any worker count). The automatic worker
count is one per physical core but the audio thread's own, at most 8, one worker on two cores and none on one core;
the physical count comes from the `num_cpus` crate, with the old thread-count guess as the fallback when it reports
nothing or more cores than threads. An explicit worker count is never overridden.

**Evidence.** The paced benchmark (`bench_paced_callbacks_per_linger` in `crates/engine/tests/worker_linger.rs`,
release, 4 workers, a callback every 2.7 ms at 128 frames, no audio device; the table is in `perf/BASELINE.md`)
shows the process CPU falling from 420 to 450 % of a core with the long linger (flag forced up, the old behaviour) to
about 60 % at 128 frames, of which about 50 points are the benchmark's own pacing loop, and from 390 % to 14 % at 480
frames. The price is the OS wake-up of a parked worker at the start of each callback: at 128 frames the median
callback rose from about 42 to about 66 microseconds and the p99 from about 61 to about 140 microseconds (the p99 is
5 % of the 2.7 ms budget), against a p99 of 130 for the old behaviour with the short engine linger; at 480 frames the
p99 is about 260 to 330 microseconds against 200 to 260. The after rows are alike whatever the linger, so the
default does not change.

**Rejected.** Keeping workers spinning for a short time after a callback (the gap is 2.7 ms at 128 frames, longer
than any useful grace, and it would bring the idle cost back in proportion); lowering the default linger (it would
only make workers park inside long callbacks and wait for an OS wake-up between levels); a count of workers read
only from the thread count (it cannot tell two cores of four threads from four cores).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AQ. Cosmetic plugin answers never hold a frame: ask now, use later, and a slow plugin is judged by time

**Question.** The interface asks a sandboxed plugin for things that only polish it: the text of a parameter value
(one request per visible row of the parameter pane for every new value, all in one frame), the size of an editor
(one per resize event of a window or dock drag), the default pins, a layout change, closing the editor. Each waited up
to 250 ms on the interface thread for the plugin's main thread, which a plugin keeps busy exactly when it loads a
preset or builds a window. Three misses made the instance slow for a second, but one answer reset the count, so a
plugin that answered between its stalls cost three full waits again and again; twelve misses stopped the process
although it was alive (the rule of AO covered the important calls, not these).

**Decision.** A cosmetic request is sent at once and filed in a small table of the link; the reader thread files the
answer whenever it comes, and the app collects the late ones every frame (parameter texts and editor sizes) and puts
them to use: a text fills its row only if the row still shows the value it was asked for, and a parameter whose
text is not there shows its number, never the text of the previous value. The main thread waits for an answer only
for what is left of one allowance of 20 ms per frame shared by all instances, never longer than 250 ms for one
request, and not at all for an instance that was waited for in vain already in this frame. An instance is slow while
three of its answers within five seconds were late; one fast answer does not end that, time does. A slow instance is
waited for once a second at most (its requests still go out and their answers are still used), and the user gets one
warning per slow episode instead of one per recovery. Resizing keeps one request out per instance and only the
latest wanted size behind it, so a drag is two requests, not a backlog. Closing the editor keeps its single bounded
wait of 250 ms, since the window must not go while the plugin may still use it; the state is then asked for in the
background as before. Late cosmetic answers never stop or mark a plugin; a request that nothing answered for as
long as an activation takes (the `create` timeout, 10 s) is judged like any other unanswered call: NOT RESPONDING
when the process shows a sign of life, stopped when it does not. A bounce keeps a plain wait of 250 ms and no
allowance, so it does not depend on the frame. A plugin in this process still answers synchronously.

**Rejected.** Dropping the late answer (the pane stayed on the number although the plugin had answered); a thread
that asks the plugin on the app's behalf (another place that can stall, and the answer still has to reach the UI
thread); a shorter wait per call without a shared allowance (thirty rows still add up); keeping the last text up
while the plugin is busy (it is the text of another value); killing after a count of misses (a live plugin is
never stopped for being slow).

**Open.** The 20 ms allowance and the five-second window are not tuned against real plugins; the hand check is a
parameter pane open while a sampler plugin loads a large patch.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AR. The live interface never waits for a plugin to load, restart or end; offline rendering does

**Question.** After the state captures and the cosmetic calls, three more things still held the interface thread,
each for up to 10 s: creating a plugin (restoring its saved state and activating it ran in one frame, so a sampler
restoring a big library froze the app), a restart or an engine restart (every instance deactivated one after the
other, then activated one after the other, so K slow plugins cost K waits), and removing a device or closing a project
(the instance was deactivated and its process ended in a blocking drop of up to three and a half seconds).

**Decision.** In the live app the interface thread starts these calls and looks again on a later frame. A creation
goes through starting, restoring and activating as polled steps with the long load timeout and the sign-of-life
judgement; a restart re-activates the same way and the device plays dry meanwhile; an engine restart sends every
deactivation and then every activation without waiting, and a device is a stand-in until its plugin is active; an
instance that goes away is destroyed for the app at once and deactivated and ended by the next frames, with the
existing bounds (a process that does not end a second after it was asked is stopped). A plugin in this process
and everything offline keep the blocking calls: a bounce, an export and a freeze never depend on how long a plugin
takes, and its event stream never carries a time-dependent entry. The rule is "the live interface never waits for a
plugin; offline rendering does".

**Rejected.** Running the creation on a thread (a plugin needs the thread it was created on for some calls, and the
polled requests already exist); waiting for all deactivations together and then all activations together (the
interface still stands still for the slowest plugin); letting the old instance finish before an undo may create a new
one (the user would wait for a plugin that was removed on purpose); killing a plugin that is alive but slow to restore
(only the load timeout and the absence of a sign of life stop one).

**Open.** A sampler that restores for minutes is not yet tried against the real thing; the hand check is a project
whose sampler holds a large library, opened, restarted by a sample rate change and removed.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AS. A plugin's MIDI controller stand-ins are left out of its parameter list, unless the project uses them

**Question.** Many VST3 plugins publish one parameter for every MIDI channel and controller number, so that a host
without MIDI routing can still automate a controller. On a typical set of plugins most of all listed parameters
were such stand-ins, many plugins hit the 2 048-entry limit with them and had real parameters cut off behind them,
and each one was parsed at start, copied into every instance, written twice into the project's layout snapshot when
the plugin went live, saved and offered in every menu. A project must still load with every lane, learned control,
macro target and stored value intact, including the ones that name a stand-in, and a bounce must not change.

**Decision.** A VST3 parameter is a stand-in when `IMidiMapping` assigns it to exactly one channel and controller
pair, and that controller number goes to a different parameter on at least one other channel. The scan and every
instance (and every re-read after a restart) ask for all 16 channels and all 130 controller numbers once, with a
budget of half a second in total; a plugin that is slower, or has no mapping, keeps today's table. A parameter every
channel reaches through the same controller (a mod wheel, a volume), or only one channel reaches, is a real control
and stays. The stand-ins are left out of the table; the mapping itself is untouched, so controllers still reach the
plugin, and a stand-in's step count is kept so a value for it still converts. The scanner version is 4, so the next
scan rebuilds the plugin list file; an older file still loads and its entries are scanned again.

*Keep what the project uses.* The document is the authority on what must stay: a parameter is **used** when a stored
value, a track's automation lane, a note clip's parameter lane, a macro target or bank assignment, a panel pin or a
learned MIDI control names it (`RackDoc::plugin_param_usage`, which also decides which layout rows a save keeps; the
last two kinds were added to it, since the layout used to be recoverable from the scan and no longer is). The rows
of the used parameters, taken from the layout snapshot the document keeps (its rows are what a save writes), are
handed to the plugin host (`PluginHost::set_pinned_params`) before the descriptors are registered and before an
instance is made. The registry's descriptor of the plugin and the layout of every instance are then the plugin's
own table followed by those rows in id order (`merge_pinned`; the plugin's last parameters give way if the table
would pass the cap, a pinned row never does), so the two agree, the descriptor knows `p<id>` before and after the
plugin is live, and a rescan (which registers the descriptors again) and a reload (which pins what the loaded
project uses) give the same table. The layout snapshot stored in an existing project (it lists the rows the project
used when it was saved) loads unchanged; when the plugin goes live the live layout replaces it, which is the same
rows plus the plugin's own table, so a project saved afterwards writes the same used rows as before. Pins are
recomputed when a document is opened and before each instance is created, so a pasted device that uses a stand-in
is covered too. The bounce refuses a plugin whose table no longer matches the registry's (the time budget could
make the scan and a later instance differ), since a lane would then drive another parameter.

**Rejected.** Dropping every parameter `IMidiMapping` names (it would remove a real volume or mod wheel control that
a plugin maps to one controller); hiding the stand-ins in the menus only (the cost is the table, not the menu);
passing the used ids into the instance's own table read (the scan, the registry and the live layout would each
need the document, and a bounce needs the registry before the plugin is loaded); keeping a separate list of the
stand-ins in the scan cache (a second copy of what the document already holds for the parameters that matter).

**Open.** A referenced parameter the plugin no longer has at all (a newer plugin version dropped it) is pinned too
while the project holds a row for it, so it shows in the list and does nothing; before it was a dead key. A
stand-in's value is not read back from the plugin when a preset loads. The hand check is a project made with an
older version that automates a stand-in of a sampler or synth plugin, opened, saved and bounced.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AT. Plugins attach as they become ready, and a plugin that is loading can be skipped

**Question.** Up to eight plugins load at the same time, but the app followed and attached only the one at the front
of the queue: a plugin that waits for a licence dialog or reads a huge library for minutes left every later,
already loaded plugin a silent stand-in. A loading device offered no way out except waiting for the load timeout
or removing the device.

**Decision.** Every started creation is advanced each frame without being installed (`PluginManager::creation_ready`
stops at an active plugin, so nothing of it is listed or reported before the app takes it), and the oldest ready
one in queue order is attached, one per frame. Devices are keyed by their path, not by the order of attachment, and
an attach changes no audio of the others, so the project sounds the same whichever plugin finishes first. SKIP is
the RELOAD button while a device says LOADING, and the command Skip Loading Plugin for the selected device: it
cancels the creation (the process ends across frames), leaves the stand-in with the stored state untouched, and the
device says SKIPPED. A skipped device is not queued again by a rebuild, a rescan or a paste; RELOAD creates it. It
is not a crash and not a failed load, so neither the crashed settings nor the quarantine count change.

Making the child (the shared block, the doorbell and the process) took about 7 ms per plugin on the development
machine and 60 to 80 ms for the eight that start in one frame, which a virus scanner makes longer. The sandbox now
does it on a short-lived `plugin-spawn` thread per start, so the interface thread spends about 0.3 ms for eight;
the start says "not ready" until the child is handed over, and a start that is skipped before that ends its child as
soon as it is there. A child that cannot be made (the host program is missing or blocked, no memory, the shared block
or the doorbell could not be created) is the app's or the machine's fault, not the plugin's: it is its own error kind
(`BackendError::Spawn`, `is_spawn_failure`), the device says FAILED with the text and RELOAD retries, and nothing is
added to the crashed settings or counted towards the quarantine (a missing host program would otherwise quarantine
every plugin of a project). A creation that ends because it was skipped, cancelled by an engine rebuild, by removing
the device or by closing the project is never an error at all.

**Rejected.** Attaching every ready creation in one frame (an attach does real work and would lengthen the frame);
installing a creation in the manager as soon as it is ready and attaching it later (events of an instance the app
does not know yet would be dropped); a separate SKIP button (the panel has no room, and RELOAD is disabled while
loading anyway); treating a skip as a failure (a quarantine for a plugin the user chose not to wait for).

**Open.** Whether a plugin that stays LOADING for minutes should offer SKIP more prominently, for example in the
status line; the load timeout (ten minutes) still ends a load that nobody skips.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AU. A sandboxed plugin is waited for up to the callback's budget, and one that cannot keep up stops being spun for

**Question.** For every 64-frame batch the audio thread sent the request to the plugin process and spun until the
answer or one batch period (1.3 ms at 48 kHz). The real budget is the host buffer (10 ms at 480 frames), so a
plugin with bursty work (a block-based transform, look-ahead, a preset that has just loaded) missed the period
although it fitted the buffer easily: the batch was dropped (dry for an effect, silence for an instrument) and
heard. And since the parent spins while the child works, a sandboxed plugin cost about twice its own CPU.

**Decision.** The output callback publishes, at its start, the moment by which its plugins must have answered: its
start plus 70 % of the buffer duration (`CALLBACK_PLUGIN_BUDGET_PERCENT`; the rest is for the mix, the conversion
and the hand-over). It is one relaxed atomic store of a time in `CallbackDeadline` (`atomik-core`), a cell of the
process that the stream writes and every live processor reads, so the stream and the plugin layer need no wiring
between them (there is one live callback per process, and a restarted stream writes the same cell). A live batch
waits until the later of one period from now and the published moment, never longer than 100 ms from now and never
past the published moment: a callback with no slack, a stale value from an earlier callback and a missing value
all mean the plain period. Offline processors never read it, nor the clock for a decision. When a plugin has run
out of four full waits in a row, the next 24 batches (about three callbacks) are only polled once and are late at
once when the answer is not there, and then a full wait is tried again; one more miss starts the next cool-down,
and an answer ends the run. Only waits that were actually spent count (a batch that finds the previous request
still out is late at once without a wait and neither counts nor resets). The state is per processor; the render
workers that run plugin devices only read the published value, so several plugins may wait at once on different
threads.

A plugin that needs more than real time must not cost more than before, though: the first version spent 7 ms of every
10 ms callback on such a plugin (each callback holds a few answered batches, which reset the miss count, before the
wait that runs into the deadline), leaving the rest of the engine 30 % of the callback. So there is a second,
independent rule per processor (plain integers, audio thread only, no clock read of its own). A callback is
exhausted for a processor when one of its waits ran out at the published moment; a new callback is seen as the
published value changing. After three exhausted callbacks in a row (`EXHAUSTED_AFTER`) the processor falls back to
the old behaviour: its waits ignore the published value and last one batch period, for 100 callbacks
(`FALLBACK_CALLBACKS`, about a second; counted, not timed). Then the budget is tried again; if it is exhausted three
times again the next span is twice as long, up to 500 callbacks (`FALLBACK_MAX_CALLBACKS`, about five seconds). A
callback inside the budget resets the count and the span. The miss-based cool-down works in both modes. Three
callbacks are a short enough run to ignore one bad callback and a long one for a plugin that is simply too slow
(30 ms of extra spin before it stops); 100 callbacks keep the retry cost near 3 % of the fall-back, and the doubling
makes a plugin that never fits retry only a few times a minute. In a chain of plugins that fit alone but not
together, only the plugin whose wait runs into the deadline is exhausted: it falls back, the ones before it keep
the budget.

The hang guard is unchanged and still counts batches without progress, not time: the one wait that can last
several periods is that of the batch that submitted, and the other batches of the callback find the request still
out and are late at once, so a silent child is declared hung after the same number of batches, which the audio
callbacks deliver at the device's pace, as before (a test runs a silent child with and without a published budget
and compares the counts).

**Rejected.** Passing the deadline through the session, the engine and the manager to each instance (a dozen
signatures, and every stream restart would have to hand it over again); waiting for the whole buffer (the plugins
would leave nothing for the rest of the callback); a longer period for everything (a plugin that is truly late would
hold the callback longer, and the first batch of a callback could not use the slack of the others); pipelining by one
batch (it adds 64 frames of latency that the in-process path would have to copy to keep bounces identical); sharing
one wait between all plugins of a level (not in this change).

**Open.** The 70 %, the four misses and the 24 batches are measured on the test plugin only (`perf/BASELINE.md`),
not on real plugins; the hand check is a bursty third-party effect at a 480-frame buffer, counting the late
sandbox batches in the log before and after.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AV. A panic of the interface is contained and the app keeps running, with limits

**Decision.** The windowed event loop catches a panic in a window event, in the per-tick work and in a window's
redraw. It asks for a recovery snapshot of every open song, drops the gestures and menus in flight, repaints,
and shows a notice strip (Save, Dismiss) that stays until dismissed. The crash report is written as before. The
notice is raised once and not again within 30 s. After five panicking ticks or redraws in a row the content of
the window is paused (the notice alone is drawn, Save and Ctrl+S still work) rather than painting into a loop;
the pause lasts until the app is restarted. Exit is bounded the same way: the wait for the recovery writer and
the removal of the scratch folder give up after 5 s.

**Why.** The release profile unwinds so that faults can be contained, and the engine, the plugin calls and the
document's apply, undo and redo already are. The rest of the UI thread was the one place where a bug cost the
whole session, including everything since the last snapshot. Mainstream DAWs keep running after a contained
fault in a view and tell the user to save; the notice says the same and recommends restarting, because the
state after a panic may be inconsistent in ways the app cannot check.

**Limits.** The repair is the minimum that is safe: gestures, menus and the merge group are dropped; view state
beyond that is not rebuilt. The document is not touched (a command is planned before it changes anything). A
panic that keeps coming pauses the content instead of recovering. Only the windowed loop is guarded: the
headless shell, the QA server and the tests still see panics, so a test that expects one is unaffected. A panic
inside a plugin's own process or the engine keeps its own containment. A scripted run that contained a panic ends with a non-zero exit code. The autosave period is unchanged.

**Rejected.** Rebuilding the whole shell after a panic (loses more than it saves and could panic again);
catching inside every handler (hides the failing site and costs a guard per call); exiting after the first panic
with a recovery copy (what happened before: the work since the snapshot was lost).

**Open.** The five-in-a-row limit and the 30 s quiet period are judgement values; the hand check is a forced
panic in a long session (`ATOMIK_UI_PANIC`).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.


## AW. A plugin state that is too large is reported and never dropped silently, and never stops the plugin

**Decision.** A state the document refuses (over 16 MiB for a device, 128 MiB for the project) or that a
plugin in its own process cannot hand over (over the 64 MiB of one frame, or a reply over the 1 MiB JSON limit)
is not offered to the document again at every capture. The device carries a marker until a capture fits: its
panel shows `too large: <size> > <limit>` on the second line (the vendor line gives way), the plugin keeps its
status word, a save names the device once in its notice, and the log has one warning line per change of
situation. The project keeps the last state that fitted. The child answers `StateTooLarge` (with the size and the
limit) instead of ending, and the app never stops the plugin for it.

**Why.** The plugin is healthy and playing: calling that FAILED or CRASHED would be false and a reload would
restore the old state and repeat. Dropping the state silently makes a project that "saved fine" lose its
samples; every mainstream host that has a size limit tells the user at save time instead. A marker that stays
on the device is the part that is still true after the toast is gone.

**Limits.** Short term only: the project format is unchanged, so a state over the caps is still not stored.
Storing large states beside the audio assets and streaming them over the pipe in pieces is the real fix and is
not done. The panel line is short (the panel is narrow); the full words are in the notice and the log.

**Rejected.** A new status word (hides the real state); raising the caps (the document is one JSON text and every
capture copies the state); stopping the plugin at the limit (what happened before).

**Open.** A real sampler's state sizes against the two caps, by hand.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AX. A plugin fails after a run of bad blocks, not at the first one

**Decision.** A block in which a plugin's `process` returns an error, or writes a non-finite sample, is a bad
block: it is counted and replaced by what a late batch gets (the dry input for an effect, silence for the
rest), with a linear ramp over the block going into the fallback and over the first good block coming back, so
that the output does not click. The device fails, with the reason of the last bad block, only after
`bad_run_limit` (a quarter of a second of 64-frame blocks) in a row; a good block starts the count again. A
panic fails it at once; a late or refused batch is not a bad block and does not change the count; a plugin that
cannot start processing still fails at once.

**Why.** Plugins return an error or a NaN for a block while they load a preset, and on a denormal or a division
by zero, and are fine on the next one; hosts that stop the plugin for good make a glitch cost the user a RELOAD
and the take. The rule looks only at what the plugin returned, so a bounce, live playback, a plugin in the app
and one in its own process agree and the sandbox on and off render the same bytes; a project with no bad block is
untouched, because the ramp only exists around a bad block.

**Limits.** The ramp is one block (1.3 ms at 48 kHz), not the bypass crossfade's 5 ms: a ramp across blocks would
need state that outlives the block and the next block may be bad again. Aux outputs are cut. A late batch keeps its
hard cut (existing projects render the same). Finite garbage (1e20) is not detected.

**Rejected.** Failing after a fixed number of bad blocks whatever the rate (a quarter of a second is the same
audio at every rate); the 5 ms ramp (a bad block only reaches the fallback at its end); muting the plugin for a
while after a bad block (the plugin would miss the notes and parameters that follow).

**Open.** The quarter of a second is a judgement value; the hand check is a third-party plugin that glitches while
a preset loads.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AY. The free-space warning before a take is a floor of ten minutes of audio, twice over, and only a warning

**Decision.** When an audio take starts, the app asks the system how much room is left on the volume of the
project's `Audio` folder and shows a notice when it is less than ten minutes of the take's own audio, twice over
(`record_space::FREE_SPACE_MINUTES`; 460 MB for one stereo track at 48 kHz). The take starts anyway. The twice is
the stored copy: when a take ends, each lap is written again under its content hash before the in-progress file is
deleted. A take whose writer cannot write stops at once, keeps its files for the next start to recover, and says why;
the transport keeps running.

**Why.** Ten minutes is a song-length take and is a small part of any disk the app is installed on, so the warning
is rare and means something; a longer take on a nearly full disk is exactly the case the notice is for. A refusal
would be wrong because the number is an estimate (quotas, other programs writing, a volume that cannot say), and
because a short take on a small disk is a normal thing to do.

**Limits.** The check is made when the take starts, not when a track is armed, because that is where the folder is
chosen. A disk that fills up during a take is caught by the writer's error, not by the estimate. The system call
comes from the `fs4` crate (see [DEPENDENCIES.md](DEPENDENCIES.md)).

**Rejected.** Refusing to record below the floor; checking on every arm (the folder is not chosen yet, and the
notice would repeat); a floor in bytes whatever the sample rate and track count.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## AZ. A plugin's request for a restart is acted on only when it changes something, and a loop is cut off by counting polls

**Decision.** When a plugin asks the host to restart it, the host restarts it only if something differs. A latency
request restarts when the latency the plugin reports now is not the one its running activation was made with. A
param-table rescan restarts when what the host caches differs (the ids and their order, the ranges, the step
counts, the ports); when only titles or groups changed, nothing restarts and the app shows the new titles
(`ManagerEvent::ParamTitlesChanged`). An explicit restart request is honoured. What a plugin asks for while the host
is activating it is what that activation did and is dropped: the latency is read once after the activation. A
plugin that still asks again and again is honoured `RESTART_BURST` = 4 times in a row; the fifth request and the
ones after are ignored, one warning goes to the plugin's log, and the plugin keeps running in its last working
activation. The burst ends after `RESTART_QUIET_POLLS` = 200 manager polls in which the plugin was running and
did not ask (polls during a restart do not count, so a slow restart cannot end its own burst), and
the next request is honoured again. The comparison is made where the plugin lives: in the format backend's `poll`, which runs in the
plugin's own process when the plugin is sandboxed, so a plugin in this process and a sandboxed one agree and only a
request that matters crosses to the manager.

**Why.** Plugins often announce a latency change from inside their own activation, and a plugin that announces
unconditionally made every activation start the next one, for ever: dropouts, CPU, a stream of interface changes.
Mainstream hosts restart a plugin for the change it announced, not for the announcement. Four in a row is more than a
patch change or a sign-in needs (a latency change, then a layout change, then one more) and few enough that a loop
costs a fraction of a second. The window is counted in polls, never in time, because an offline render polls once
after every batch: a bounce does the same on every run, with the plugin sandbox on or off (200 polls are a few
seconds at the interface rate and about two seconds of audio in a bounce, far longer than a restart takes).

**Limits.** A plugin that asks for a restart once every few seconds for ever is honoured every time; that is a
plugin that restarts on purpose. A latency that changes by itself while the plugin is parked (deactivated) is read at
the next activation. A request ignored by the rule is lost, not queued: the plugin is not restarted later for it.

**Rejected.** Comparing in the manager only (a sandboxed plugin would need a call into its process for every
request, on the interface thread); a time window (a bounce would depend on the machine).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BA. The interface runs at full frame rate only while something moves, and a minimized window does almost nothing

**Decision.** The windowed event loop has three wake rates. At the full frame period (60 Hz) it runs while something
moves or is polled at that rate: the transport plays or records, a take, a deferred start or a momentary param
pulse is in flight, a live input analysis, a sampling or the camera runs, a control surface is open, MIDI was heard
in the last second, a worker or an import is busy, a menu or tooltip waits for the pointer, the rack scrolls, a
glide or a morph runs, a plugin loads or is captured, a plugin editor window is open, or a pointer button is held.
It also stays at the full rate for one second (`PAINT_TAIL`) after the last frame that painted something,
except a frame that only the status poll asked for and a frame painted again because it was not shown. With an
audio stream open (or a plugin loaded) and none of that, it wakes every 100 ms (`IDLE_STREAM_WAKE`). While every
window has no area and nothing animates it wakes every 250 ms (`MINIMIZED_WAKE`) and paints nothing; with something
animating it keeps the frame period and paints nothing, because the timed work of the frame (a snapshot recalled at
a marker, a glide, a momentary pulse, a preview note) runs there; a resize to no area is dropped
before the graphics target is reallocated and before the shell lays out. A project with no stream and no plugin
still sleeps until an event, and the tail applies only where a slow wake exists anyway. Live MIDI wakes the loop at
once (an event-loop proxy called from the MIDI thread when a message is queued), and the exact deadlines (quit time,
screenshot, submenu switch, graphics back-off) win over every rate.

The DSP figures of the status line are held steady for ten seconds while they move by less than two points
(`status::DspHold`): an idle engine's load jitters by a fraction of a point, which flipped the rounded figure and
repainted the whole window every couple of seconds for nothing. A real change shows at once.

**Why.** An open stream used to mean 60 wakes a second, each running the whole housekeeping frame, for a stopped
transport and an empty rack: a measurable share of a core, no deep CPU sleep, and the same while minimized. Mainstream
hosts drop their interface to a few updates a second when idle or hidden and go back to full rate on input or
playback. The second of tail is long enough for a meter's ballistics and a light to settle and for an animation that
repaints every few frames to keep itself going, so the tail covers what the list of causes does not name; the first
paint of anything that changes starts it. Painting nothing while minimized is the cheapest saving of all.

**Limits.** Work that is polled on the frame but is not in the list (engine garbage, the plugin event pumps of idle
plugins, the status poll, the recovery writer, the plugin cache writer, an idle plugin's notifications, the templates
folder, autosave timers) runs at most 100 ms late while idle, 250 ms while minimized and idle. A change that happens with
nothing awake is seen at the next slow wake, up to 100 ms later, and then runs at the full rate. A control surface
or an open plugin editor keeps the full rate for as long as it is open. A small move of the DSP figures in the status
line shows up to ten seconds late.

**Rejected.** Waking on every cause with a proxy (the causes live on many threads and in many places; the list plus
the paint tail is smaller and cannot miss a visible change for longer than the slow period); a longer idle period
(a mapped control or a worker's result would wait visibly); throttling by painting less often at the full rate (the
cost is the frame, not only the paint).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BB. Captured input waits for three buffers of the configured size, plus an allowance that grows on lumps and shrinks when the room is unused

**Decision.** The render callback keeps at most `3 * B + extra` frames of captured input in the ring, where `B` is the
buffer the stream was opened with or the largest callback of the last two windows, if larger (a window is 2000
callbacks), and `extra` starts at zero. `extra` grows by half a buffer (at least 16 frames) only when a counted trim
follows a lump: input that arrived in one callback exceeding a buffer by at least half a buffer and at least 32
frames. It lies between zero and two buffers, clamped to between 10 ms and 30 ms of audio. A trim after a steady
arrival is clock drift: it is counted as lost but changes nothing. At the end of a window `extra` shrinks by one step
only if no lump was trimmed in the window and the largest backlog the window saw (before its trim) would still have
fitted under the smaller threshold. The allowed backlog beyond one callback (`2 * B + extra`) is published as
`input_backlog_allowed_frames` (with `input_backlog_extra_frames`); Export Diagnostics and the debug trim line always
show it, the status line only while `extra` is above zero. Examples at 48 kHz, frames held including the read: a
buffer of 64 holds 192 (4 ms), at most 672 (14 ms); 256: 768 (16 ms), at most 1280 (27 ms); 512: 1536 (32 ms), at most
2560 (53 ms); 4096: 12288 (256 ms), at most 13728 (286 ms).

**Why.** The old rule measured three buffers of the callback that was running. Shared-mode drivers deliver callbacks
of uneven size, so after a short callback a burst of input looked like a backlog and was dropped: audio lost from takes
and monitoring with no clock drift at all. The configured buffer is what the interface promises on average; the extra
absorbs a driver that delivers packets (10 ms against a 64-frame buffer, say) and the cap keeps the latency bounded.
Growing only on lumps keeps drift between two devices from buying latency that cannot stop the loss; shrinking only
when the room was not used stops a steady packet driver from losing a packet every window; forgetting the largest
callback after a window keeps one freak callback from tripling the threshold for a session. Takes are placed with the
measured input latency, which already includes the frames the ring holds, and the allowance changes only what is
discarded, so a take does not move. All integers on the callback, counted in callbacks, so a bounce and the audio path
are untouched.

**Limits.** Two interfaces whose clocks drift still lose a frame now and then (counted); there is no resampling. A
packet driver loses the first packets while the allowance grows (a handful, one step each). A steady backlog left over
from a burst is room in use, so the allowance stays until the ring drains. An outlier callback is followed at once and
forgotten within two windows (about ten seconds at a 64-frame buffer).

**Rejected.** A fixed larger threshold (more latency for everyone); a threshold from the running average of callback
sizes (still tracks short callbacks); growing on every counted trim (drift pushes it to the ceiling for good); shrinking
by wall time (the audio thread has no clock it may read for this).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.


## BC. A plugin rests when its input was silent for its tail and its own output for a second

**Decision.** One rule for every plugin format and kind, decided per 64-frame block from batch content and from what the
plugin returned, never from a clock. A plugin is not called in a block when nothing wakes it (an event of any kind, a
param change included; a request of the plugin; a non-silent main or sidechain input; a change of the play state) and
all of this holds: its input has been silent, with no event, for at least the tail it reports; its own output (main,
aux, and the notes it emits) has been at or below -120 dB for the idle time of one second, counted in calls
(`IDLE_SECONDS`, 750 blocks at 48 kHz); no note is open; and either the format leaves the choice to the host and the
tail is not infinite (VST3), or the plugin last answered "continue if not quiet" (CLAP; what its tail extension says
does not matter then). A VST3 plugin that declares an infinite tail is never skipped by the host. A CLAP plugin that
answers "sleep" rests until woken, with no other condition; one that answers "tail" or "continue" is called every block.
A plugin that is new, restarted, reset or just un-parked is observed for the idle second before it can rest. A VST3
instrument that rests is also told to stop processing and is started before the block that wakes it, as before.

**Why.** The old rule skipped a VST3 plugin only for a tail of exactly zero, so a reverb that reports a tail ran for
ever on silence, and a plugin that reports none while it rings (a common framework default) was cut at the first silent
input block. The CLAP path rested only on "sleep", so plugins that answer the other quiet statuses never did. Requiring
the output to have been silent for a second is what makes a skipped call inaudible: a skipped plugin makes silence,
because it had been making silence. An infinite tail is the plugin saying it may sound with no input at any time (a
feedback delay set to three seconds is silent for three seconds and then echoes), and silence so far says nothing about
when; before this rule such a plugin was always called, and it still is. A CLAP plugin says for
itself, per block. Everything the rule looks at is in the batches or in the plugin's answers, so a live run, a bounce and a plugin in its own process agree, and
nothing on the audio path allocates, locks or reads a clock.

**Limits.** A plugin whose output never goes quiet (a constant offset, noise, a dither) never rests, which is the safe
side. A plugin that makes sound from the transport alone after a second of silence, with no event, is not woken
mid-play (a change of the play state wakes it), as already for instruments; a VST3 plugin that declares a finite tail
and then sounds on its own is cut, the declaration being its word. Any event, a param event of automation
included, restarts the idle second, so a plugin under continuous automation is always called. After a wake the plugin's
modulation phase and similar state are where the last call left them, not where silent calls would have taken them.
In a plugin's own process the tail it reports reaches the host one block late, which only matters if a plugin changes
its tail while it runs.

**Rejected.** Resting on the reported tail alone (cuts plugins that under-report); a fixed idle time with no output test
(cuts any ring longer than it); resting an infinite tail on output silence (loses a late echo); trusting "continue" and
"tail" to mean the plugin may rest (they mean the opposite in the CLAP specification); a wall-clock idle time (a bounce
would differ from playback).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BD. A bypassed effect is parked after ten seconds of bypass, and comes back cleared and pre-rolled

**Decision.** An effect (not an instrument or a note effect) is called as ever while its bypass is on, so comparing with
and without it (on, off, on, a few seconds apart) is seamless. When the bypass has been on without a break for
`PARK_AFTER_SECONDS` (10 s, 7500 blocks at 48 kHz, counted from the end of the 5 ms crossfade to the dry signal) the effect
is parked like a powered-off device: no `process` call, the dry ring and its delay compensation keep running, the end of
an open note is still delivered, new notes are held back. Pending param changes go to the plugin in one call, with silent
input and discarded output, at most every `PARK_FLUSH_SECONDS` (50 ms); the plugin is still parked afterwards and the call
counts for nothing else. The same call serves a powered-off device. The state shows as STOPPED. When the bypass is
switched off after a park the plugin is reset (`reset`), then called for the pre-roll with its output held at the dry
signal, then faded in over the usual 5 ms. The pre-roll is `PREROLL_SECONDS` (20 ms: 15 blocks at 48 kHz) or the plugin's
latency in frames if that is longer, so that a plugin with look-ahead has produced real output by the time its first wet
frame is used. The rule is the same live and in a bounce: it counts blocks.

**Why.** A user who bypasses a heavy plugin to save CPU saved nothing: the plugin was processed for ever after the fade.
But parking at once would clear the plugin on every return of a comparison (a compressor with no gain reduction, a reverb
with no tail, 20 ms late), so the plugin keeps running until the bypass has clearly become a decision. A parked plugin has
not heard the input for as long as it was bypassed, so without a reset a reverb would bring back the tail it had, and
without a pre-roll its filters and followers would start from stale state under the fade. A value set meanwhile must be in
the plugin when its state is saved; waiting for the next real block left it out of a project saved meanwhile, so it is
sent at once, rate-limited so that automation on a parked plugin costs one call in 38 blocks and not one per block.
A bounce and live playback must agree, so nothing depends on the run mode; a bounce whose effect is bypassed throughout,
or never, is what it was (the dry signal, or no change); only a bypass switched off after more than ten seconds
differs from the version before, and there it equals the live result.

**Limits.** After a park the plugin restarts from a cleared state (only audible for a plugin whose output depends on its
history). A plugin that dislikes `reset` gets one per return from a park. Instruments and note effects keep what bypass
meant for them (silence or no notes, still called). A value set in the plugin's own window reaches the plugin directly and
is not affected.

**Rejected.** Parking as soon as the fade ends (every comparison clears the plugin); pre-rolling for the plugin's whole
tail (unbounded cost on the audio thread); no reset (stale tails); parking live only (an export would differ from what was
heard); keeping parameter changes pending until the next real block (missing from a project saved meanwhile); running the
pre-roll with the output faded in (a clicking, half-formed wet signal).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

**Owner's answer, 2026-12-02.** Parking a bypassed effect after ten seconds stays as shipped.


## BE. A plugin file is scanned class by class, and the scan's time limit is per class

**Decision.** The scanner child prints one line when it knows the classes of a file (their ids and names, nothing created
yet) and one more as each class is finished, then the result line. The parent measures the time limit per class: the clock
starts with the child and starts again at every such line, so the limit of the plugin settings (30 s by default) is what one
class may take, not what a whole file may take. When the child hangs or crashes inside a class, the classes that answered
are kept, the first class without an answer is listed in the cache as unsupported with the reason, and the scanner is
started again for the classes after it with that class and the answered ones left out (`MAX_CLASS_RESTARTS`, 8, at most).
The file as a whole is blacklisted, as before, only when no class answered; two classes that fail before any answers also
end the attempt, because a file in which everything fails is the file's fault. Everything a scanner child starts lives in a
group that ends with it (a job object that kills on close on Windows, a process group elsewhere), so a timeout, a crash, a
cancel and a finished scan all leave no helper process; the scanner runs below normal priority and with the system error
dialogs off, so a crash is a crash at once. A machine with four logical CPUs or fewer runs one scanner at a time.
A group is signalled at most once, and on Unix only before its leader is reaped: a process group id is held only while the
group has a member or its leader is a zombie, so a later signal could kill an unrelated process that was given the number.
Every path therefore looks at the leader without reaping it (`waitid` with `WNOWAIT`), signals the group, then waits for the
child; a group dropped unsignalled is signalled in its drop, still before the child is waited for.

**Why.** A shell file with a hundred classes was judged by one limit for all of them and blacklisted whole when one was
slow, losing the ninety-nine that were fine. A limit per class is what a user sets the number for: how long one plugin may
take to wake up. Counting only the scanner's own lines, not whatever a plugin prints, keeps a plugin that talks while it is
stuck from keeping itself alive. The cache keeps no new field: a class that did not answer is an ordinary entry that is not
supported, with the reason, so an old cache reads as before and the scanner version did not change (the entries of plugins
that behave are the same bytes).

**Limits.** A class that times out costs a full limit, then a restart of the file's load; a file of many bad classes costs
up to nine limits before it is given up on. The retry with no time limit (NO TIME LIMIT in the plugin manager, NO LIMIT in the
plugin settings) runs one file alone with no limit, and is offered for a file that is blacklisted for a timeout, not for
one class listed as unsupported in a file that mostly worked; for that file a full rescan is the way to try again.

**Rejected.** One limit that grows with the number of classes (a file that is slow to load is not slow per class, and the
number is only known once the file is loaded); a limit per file with no restart (the old behaviour); keeping the answered
classes in a separate cache section (a format change for what a flag on an entry says).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BF. A plugin that crashed after a while is reloaded once by itself, and its death is noticed from its process

**Decision.** The app learns that a plugin process died from the process itself, not only from the end of its output pipe:
a watcher thread of the link waits on the child (a wait on the process handle on Windows, `waitid` with `WNOWAIT` on Unix,
which leaves the exit status to be collected as before; a group child has one watcher for all its members). A plugin that
started a helper process which inherited the pipes used to look alive until the hang guard or the helper ended; it is now
CRASHED when it dies. The pipe and the watcher lead to the same code, which does its work once, so there is one event and
one log line per death; a child the app asked to end is never reported. A bounce keeps its deterministic waits and the same
reporting as before.

A crashed plugin (not one the hang guard stopped, which has its own two reloads) is reloaded once, by itself, from the
document's last captured state, through the same path and load queue as RELOAD, when it had run for at least ten seconds
from the moment its instance was ready (`CRASH_RELOAD_MIN_ALIVE_SECS`): a plugin that dies while it loads would only die
again. The device says so in the plugin log and in a notice, once per crash. A second crash within five minutes of that
reload (`CRASH_RELOAD_WINDOW_SECS`) stays CRASHED until RELOAD, which gives the allowance back; so does a crash during an
export or a bounce, and a crash that quarantined the plugin. There is no setting for it: the hang reload has none either.

**Counting.** Every crash is counted toward the quarantine, as before, including the one that is reloaded; the reload counts
nothing and does not reset the count. A plugin that crashes after every reload is therefore quarantined by its third crash,
and a plugin that crashes at every load is not looped, since a crash before ten seconds is not reloaded.

**Why.** Ten seconds separates "died at load" from "died while working"; five minutes is long enough that a plugin that dies
on the same material each time shows the pattern within one attempt, and short enough that a one-off crash earlier in the
session does not use up the allowance of a plugin that has behaved since. Resting on the process rather than on traffic
matters because a parked or sleeping plugin sends nothing.

**Limits.** A helper process that outlives its plugin and holds the pipes keeps one blocked reader thread and the pipe
handles until the helper ends; dropping the dead instance does not wait for it (only threads that have ended are joined).
The app does not end a plugin's helper itself.

**Rejected.** Polling the process (a wake-up per child for nothing); one reload per session (a crash an hour ago would
cost a plugin its allowance); reloading again and again with a back-off (a plugin that crashes on its own state would
loop, and the user would learn of it late); a setting (nobody asked to switch it off, and the hang reload has none).

**Status.** Decided by the owner on 2026-11-21 (one automatic reload, then stay crashed).

## BG. The render workers are used only while the audio thread needs help

**Question.** The engine woke the render workers on every callback of a project that has a level of two or more
devices, and the workers spin through the whole callback. A stopped rack of 100 silent devices, which takes about a
seventh of the callback time on the audio thread, kept 76 to 86 % of a core busy with automatic workers and 30 % with two,
against 18 % with none. What a live engine needs to know is not whether spreading one level saves time but whether the
audio thread needs help to meet its deadline.

**Decision.** Each node keeps a smoothed cost in nanoseconds per batch (its stages added up; an integer written by the
thread that runs it and read by the audio thread between batches, like the CPU readout's total). Before each batch a
live engine (`EngineOptions::realtime`, set by the app's stream and `atomik-play`) sums the costs of the plan and compares
the sum with the batch budget. The plan is **busy** when the sum reaches 30 % of the budget and **calm** after a second
of audio under 20 %. Entering is immediate (the next batch after the smoothed cost crosses 30 %), leaving is slow, and
between the shares nothing changes: a wrong "busy" costs some CPU, a wrong "calm" on a heavy project is a missed deadline.
A calm plan runs every level inline and wakes no worker; a busy one hands every level over that has a device a worker can
take (a device pinned to the audio thread cannot be taken, so a level of pinned devices wakes nobody). Two loads are read:
the smoothed one (the sum of the smoothed per-node costs, set by batches that ran inline and only ever lowered by the
others) and the seen one (the sum of each node's raw time in the last timed batch, wherever it ran: an upper estimate of
the inline load, and the only figure that rises while the plan is busy). Entering uses the smoothed load; while busy,
a seen load at or over 50 % of the budget stops the inline probes and the calm count, because inflation cannot be told
from load without an inline batch and an inline batch at that load is not safe: staying busy is the safe side. The callback flag and
the wake-up at the start of a call follow the state, and a level that is handed over in the middle of a call raises the
flag itself. A plan whose nodes have no cost yet is busy, and so is the first second after the transport starts (the
stopped to playing edge): playback never begins inline and finds the load a batch late. The hold counts audio time.
Offline engines (a bounce, an export, the freeze and analysis workers) have no deadline and want throughput, so they never
use the rule and hand every level over, exactly as before; the choice is `EngineOptions::realtime`, false by default.

**Costs.** While the plan is calm every device is timed on every batch, so a rise is seen at once: the worst delay to
become busy is one batch plus the half-way smoothing (a jump to twice the enter share is seen in the first batch). That
costs two clock reads per device per batch (a few tens of nanoseconds a pair, an estimate that was not measured on its
own: the sampler's stopped-rack rows with the rule on show no difference from none). The app times every device call all the time already (its CPU readout), so the clock is the host's there;
`atomik-play` runs with the device timing off and uses the engine's own clock, on the same batches. A busy plan cannot be
timed where it runs: a node takes longer on a worker than at home (its data has moved to another core), which would read as a load over the leave share and keep a calm plan busy for
ever; the first version of the rule, timed where the nodes run, left the stopped stress rack with seven workers at 87 %
of a core in the sampler. So a
busy plan runs one batch in 64 inline and timed (never in the hold, never while a cost is unknown, and only if the batch
just before it, as timed where it ran, was under 50 % of the budget, so a probe batch is bounded by what was just
measured and not by an old figure; the first version of the rule bounded it by the last inline load, which is stale by
construction once the plan is busy, and ran one whole batch on the audio thread, a second after Play, for a project that
is light when stopped and takes 150 % of a batch when playing), and the batches it runs on workers can only lower a
smoothed cost, never raise it, so a plan that became light is seen without waiting for a probe. The sum counts each
device once, at its last stage, so a multi-stage device whose stages differ is read as their total.

**A plan that needed help while playing keeps the workers while it plays.** A song with a quiet section of more than a
second under 20 %, followed by a dense one, would go calm in the quiet part and take the dense onset inline: the first
batch of the onset on the audio thread alone, late at small buffers, at every such transition. So once the plan has
shown a need while the transport plays (the smoothed load at or over 30 %, or the seen load at or over 50 %, for 250 ms
of audio in a row: one noisy batch would otherwise make a light project heavy for good) the gate remembers it for the
life of the pool, and while the transport plays it stays busy: it never leaves and never probes. Stopped, it leaves as any
plan does (a second under 20 %); the next Play holds and then stays busy. A project that never showed a need while playing
plays inline. The memory is not cleared on a plan swap, only when the engine is rebuilt: a project made light by removing
devices keeps the workers while it plays until the engine is rebuilt. The workers' CPU in the quiet part of such a song is
small, since they spin only for the length of a callback, and the measured gain (the stopped rack, the light project) is
untouched.

**Paths that carry timing.** Playback start: the hold above, from the first playing batch. Live notes on a stopped
transport: no hold, but the plan is calm and timed on every batch, so voices that raise the cost are seen in the next batch
(at the enter share the audio thread alone carries 30 % of a batch before workers join; the paced benchmark's heaviest
patch carries 12 %). A preview clock (a note player previewing while the song stands still): its devices run and are
timed like any other. Audio streaming lanes and clips: they are part of the devices' cost; the streamer's own thread is not
the render workers. Sandboxed plugin devices: their measured cost includes the wait for their process, which is real time
the audio thread spends, so it counts towards busy (a plugin that waits long is a reason to have the other devices run
beside it). A device pinned to the audio thread counts in the load but is never handed over. A plan swap in the middle of
playback: the state lives in the pool, not in the plan; the devices that were in the arena keep their costs, a new device
has none and makes the plan busy for the batches until it is timed. MIDI out and the metronome do not go through the nodes.
Nothing the rule reads reaches the signal: a node's output does not depend on its thread, and a bounce is byte-identical
whichever rule decides (the tests render the same project under the live rule, the offline rule, forced inline and forced
dispatch, also while the busy state flips).

**Evidence.** `perf/BASELINE.md`, "Render workers used only while the audio thread needs them": the stopped stress rack falls
from 76 to 86 % to 16 to 19 % with automatic workers and from 30 to 34 % to 17 to 19 % with two, equal to the figure with no
workers; the empty project is unchanged; the heaviest patch of the paced benchmark, inline, has a p99 under a fifth of the
callback period. A rule that judged each level by the time spreading it would save (tried first, 7 us to dispatch) tied
with dispatching everything on a bounce (rack 0.73 against 0.71 of the workers 0 time, console-64 0.61 against 0.61,
lanes-200 1.04 against 0.96, lanes-2000 0.88 against 0.92) and could not lower the idle cost of the live rack, because as
long as one level goes to the workers they spin through the whole callback; it was removed.

**Rejected.** A per-level saved-time rule (above); timing every call on every batch in a bounce (nothing there needs the
costs); sampling one batch in 32 while calm (a rise could go unseen for 43 ms; the delay is the price of saving 5 us a
batch); a long dwell to enter (an inline plan that turns heavy would run on the audio thread alone for a long time);
measuring a busy plan where it runs (the feedback above); skipping silent devices (a later item that builds on the
per-node cost).

**Limits.** The shares are fixed numbers, not settings. A project that sits between 20 and 30 % of the budget keeps the
state it has. A plan whose seen load is at or over 50 % of the budget is never probed inline and leaves busy only when its
devices get lighter (their runs on workers lower the costs). A plan that has never been busy while playing and jumps from
under the enter share to over a whole batch within one batch runs that one batch inline, playing or stopped (a large chord
on a stopped transport, a dense onset in a song that has not needed help before): the rule bounds what an inline plan can
run up between two batches by the enter share and the growth of one batch, not that growth. The load is that of one engine: two engines in one process share the
device timing switch but each has its own rule state.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BH. The windows that present without waiting share one frame slot and are painted at most once in it

**Decision.** With two or more windows open every surface presents without waiting for the vertical blank, and the
loop paints them in turn on one thread. Time is cut into slots of the frame period, 60 Hz (`App::frame`, a field set by the Performance
level, 30 Hz at Low power: see decision BT; `App::frame_started` is where the current slot began), and a
window is painted at most once per slot. The rule is a pure function (`window_logic::paint_gate`) of how the window
presents, the time since the slot began, whether the window was already painted in it, and the reason for the paint. A
window with vsync is never held back. A paint of a window not yet painted in the slot is made at once, in that slot
(the first paint of a window too). A window already painted in it waits for the slot to end, and the paint made after
the end opens the next slot. Resize or scale change, focus change or uncover, a frame painted but not shown (the
retry), a redraw the system asks for while nothing is marked (an exposure) and the screenshot paths are painted at
once and do not move the slot: they only mark the window as painted in it, so a resize does not push the animation
phase around. A tick judges every window at its one time, not at the moment after another window's render. A held-back
paint changes nothing in the shell: the window stays marked, the reason is kept for the counters, and the loop's wake
deadline becomes the earlier of its own and the time the slot ends (`window_logic::loop_deadline`), also when no
stream or plugin would wake it. A paint that arrives by a timer counts as due when it is up to an eighth of the period
(about 2 ms) early; input counts as due only at the full period.

**Why.** A sweep of the pointer, a drag or a scroll delivers an event batch every millisecond or two, each marks the
window and each cost a full scene build and render, many times what any display shows. The tick already sets the
pace of animations; this puts the same bound on events. The vsync window is paced by its present call, and a timer
that beats against the blank would show every other frame. Resizes, exposures and retries are things the system or the
last frame is waiting for: a stale or stretched window during a live resize, or a frame that stays unshown, is worse
than one more paint. The tolerance exists because the tick's timer rounds to milliseconds: a tick that arrives a hair
early would be held and the cadence would slip. It is an eighth of the period because the cadence stays within 8 % of
60 Hz; input gets none so that a sweep never paints more often than the period allows.

**Why one slot for all windows.** The first form gave each window its own phase (gated on its own last paint). A paint
off the tick (an exposure, a focus change, a resize) then left two animating windows half a period apart for good: one
window was due at the tick and the other half a period later, and each wake-up runs the whole of the loop's tick, so
the loop woke twice per frame (120 a second instead of 60, in a model of the loop on the pure functions) and the change
that was meant to save CPU doubled the tick rate in the most common multi-window case. With one slot the windows are
painted by the same wake-up, a window painted off the tick only marks itself as painted in the slot, and the loop is
back to one wake-up per period within two periods of any such paint.

**Why the period is the app's and not the monitor's.** The windows can be on monitors of different rates and the app
paints them from one loop, so there is no single rate to read; the vsync window already follows its monitor. A later
low-power mode will lengthen the period, which is why it is a value the app holds and not a constant.

**Limits.** The period is 60 Hz even on a faster monitor, so an unpaced window on a 144 Hz screen shows at most 60
updates a second (the tick it replaces never did better). A held-back paint is delayed by at most one slot. The
counter of held-back paints counts each time a paint is asked for too early, not each distinct paint.

**Rejected.** A phase per window (above); pacing the vsync window as well (the timer beats against the blank and halves the rate); holding back
resizes (stretched content during a live resize); reading the monitor's rate (several monitors, one loop); a
tolerance for input too (a sweep could paint more often than the period allows).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BI. A sandboxed plugin's start, stop and reset are never waited for on the audio thread

**Question.** For a plugin in its own process, `start_processing`, `stop_processing` and `reset` were requests of
their own, and the audio thread spun for the answer for up to 50 ms (at least `LIVE_OP_DEADLINE`). That is a dropout
by construction (50 ms is 15 to 40 callbacks), and a start that took longer than the wait was a permanent failure of
the device ("the plugin could not start processing" until RELOAD), where the same plugin in this process just starts,
however long it takes. Since the sleep rule an instrument that goes quiet is told to stop and is started again by the
batch that wakes it, so a start happens on the audio thread whenever a sleeping instrument gets a note, and a reset
after every locate.

**Decision.** Live, the audio thread spends on a start, a stop or a reset no more than it spends on any batch, and a
slow start is late, not failed. The start and the reset ride on the batch that needs them: the request carries "stop
first", "start first" and "reset first" (bits above the op code in the request's op word), the child performs them in
that order inside the one request and then processes the batch, and the answer says whether the start succeeded
(`ProcessStatus::StartFailed`, no audio). The audio thread waits for the batch with the batch deadline, the cool-down
and the hang guard it already has. A stop is sent at once and not waited for; when a request is in flight it is owed and
rides on the next batch, ahead of its start. A start that was owed and not sent is dropped by a stop (the child never
heard of it). A refusal that arrives after a late batch is read before the next request overwrites the answer. The
same rule holds offline, where the batch is waited for up to the watchdog: there is no second, synchronous path, and
the child sees the same calls in the same order, so a bounce is byte-identical with the sandbox on and off.

**Why.** The batch already has everything a start needs: a deadline, a way to be late, a counter, a recovery when the
answer arrives, and a hang detection. A separate request would need its own state machine for "start pending", "start
late" and "events that arrived meanwhile". With the start on the batch no event is lost (the notes of the batch travel
with the request and are processed after the start, at their offsets), and the cost of the start shows as what it is:
time in that batch. In-process plugins keep calling the trait methods as before; the remote processor only records
what is owed.

**What a slow start costs now.** A start of 100 ms is one full wait (one batch period, or the callback's published
budget, at most 100 ms) that runs out, then the batches behind it are polled and late at once for the rest of the 100 ms,
counted in the `late` meter, dry for an effect and silent for an instrument; the plugin then plays. One miss is far from
the four that start a cool-down and an answered batch forgives it, so many slow starts in a row never look like a
broken plugin. A start slower than the hang limit (three seconds of batches with nothing completed) is a hung child
and is ended and reloaded by the existing rule.

**Limits.** The device believes the plugin started as soon as it asked, so a refusal fails it one batch later than
before (the batch that carried the start, or the first one after it when that one was late). A reset that is owed when
the plugin is stopped is not sent on its own: a stop supersedes it. A stop that cannot be sent because a request is in
flight and is followed by no start is left to the child, which stops its plugin itself when it gives it back.

**Rejected.** Submitting the start alone, playing dry or silence meanwhile, polling once per batch and delivering later
every event that arrived (a second state machine, and a note-on and its note-off could be split by it); keeping the
synchronous wait with a longer deadline (a longer dropout); a separate offline path (it would let a bounce and live
play follow different rules).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BJ. Only a parameter change or a log line can be lost on the way from a plugin to the app

**Question.** Everything a plugin or its device told the app went through one ring of 256 messages per instance, and
`post` dropped a message when the ring was full or another thread was posting at that instant. The VST3 processor
posted a change for every output parameter queue in every block. A stalled consumer plus a metering plugin filled the
ring, and two threads posting at once lost one message even with an empty ring. What was lost included messages that
must arrive: a request to save, a new latency, the end of a gesture (an undo gesture stays open), a failure, the news
that the plugin's process died (the single automatic reload depends on it).

**Decision.** Three roads, one order. (1) The five messages that carry no data (`StateDirty`, `LatencyChanged`,
`RescanParams`, `RequestRestart`, `RequestCallback`) are bits in an atomic: posting sets the bit from any thread and is
always accepted; the receiver takes them all at once and hands them out first, in a fixed order. (2) A thread that is
not inside `process` posts to a queue under a mutex it waits for, so two such threads never lose a message to each
other; a change that follows a change of the same parameter, with nothing posted since, replaces it (a drag in a
window is one message and its end still carries the last value); from 1 024 waiting messages a change and a log line
are dropped and counted, every other message is queued, and 65 536 is a cap against a plugin that never stops (only
a runaway stream of window-move or callback messages with a consumer gone for good could reach it). (3) A thread
inside `process` keeps the wait-free ring and its `try_lock`, with one rule added: a change is pushed only while more
than 64 slots are free, so a flood of changes cannot take the room of a begin or an end, a log line or a failure. Each
message of the ring and the queue is stamped from one counter and the receiver hands out the older head, locking the
queue before it looks at the ring so that a message posted later on the other road is never handed out first. The
device keeps a failure the ring refused in a plain field and says it again on the next blocks.

**Why a change may still be lost.** A change outside a gesture only feeds MIDI learn and the camera touch, and inside
a gesture the merger keeps the last value, so a later value of the same parameter makes an earlier one worthless. What
is done so that the latest value survives: a queued change is replaced by the next of the same parameter, the VST3
processor keeps the latest value of every parameter it reports and offers it again, also with nothing new written,
until the ring takes it, and the reserve keeps the ring from being full of changes. A change that is refused is
counted in the dropped counter.

**Output parameters of a VST3 plugin.** The processor builds the sorted list of the ids of the layout the app shows
when the plugin is activated, and reports a value written during `process` only for those ids, only when it differs
from the last one reported, and at most once every 15 blocks (about 20 ms at 48 kHz; blocks are counted, a clock is
never read, so a bounce and a live run report at the same blocks). A value the plugin wrote before the user edited the
same parameter in the plugin's window is not reported over the edit. For a parameter the plugin automates out while
the user drags it, the app sees the begin, the edits and the plugin's own values in the order they were posted, and
the gesture's last value is the last one posted.

**Limits.** Flags no longer keep their place among the other messages: the app's restart request is one boolean and
`StateDirty` only stamps a time, and the plugin process forwards each flag as it takes it. Log lines a plugin writes
from its audio thread still use the small ring (they can be shed there).

**Rejected.** A bigger ring (the same loss, later); waiting for the lock on the audio thread; one queue for every
thread (the audio thread would lock); counting each flag (the app does not need it).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BK. A VST3 plugin is brought up and taken down by the book

**Question.** A VST3 plugin whose controller is a class of its own is joined to its component through two proxies that
each hold their destination strongly, and the host disconnected both halves with null before it terminated them. A
plugin written the usual way ignores a null, so the ring kept both halves alive for ever; a component that initialised
and was then found not to be an audio processor was never terminated; a controller that refused to initialise was used
anyway; and the factory never got the host context it may ask for.

**Decision.** `disconnect` is called on each half with the proxy that half was connected with, never with null, and
both proxies are then cut (their destinations cleared) whatever the plugin answered; the order of teardown is
deactivate, disconnect, terminate the controller (when it is a class of its own), terminate the component. A separate
controller whose `initialize` does not return ok fails the plugin with an honest error (the controller is released
without `terminate`, the component is terminated) instead of the plugin going on without a working controller. When the
factory answers the controller class with the component's own object (compared as the `FUnknown` of each) the plugin is
a single object: one `initialize`, no proxies, one `terminate`. A factory that implements `IPluginFactory3` gets
`setHostContext` once, before anything is created from it, and the module keeps the context for as long as it keeps the
factory (the factory first, then the context, then the module's exit function, then the library). Every way out of
`create` after the component initialised terminates it, by a guard that is dropped armed.

**Why `disconnect` gets the proxy.** A plugin lets go of its peer in `disconnect(other)` only when `other` is the object
it stored (the reference hosting code does the same and a plugin may answer `kResultFalse` otherwise). The proxies hold
their destinations strongly, so component -> proxy -> controller -> proxy -> component is a ring that keeps both halves
alive for ever when the plugin ignores a null. Cutting the proxies after the call breaks the ring on the host's side
whatever the plugin does (nothing at all, or an error): the plugin never has to cooperate to be freed. A proxy takes a
destination out under its lock and releases it after the lock, because a release can run plugin code that calls `notify`
on the same proxy.

**Why a refusing controller fails the plugin.** A plugin with no parameters, no controller state and no editor is worse
than an honest error, and the format's reference hosting code fails the plugin too. The error is
`BackendError::Unsupported`: an instantiate (opening a project, adding the plugin) returns it, and a scan lists the
class as unsupported with the same reason, so it is never offered. A controller class the factory cannot create at all
is unchanged: the plugin loads without a controller.

**Rejected.** Disconnecting with null and also with the proxy (a null is meaningless to a strict plugin and harmless to
the others, but it hides a bug); keeping the proxies alive and clearing them at the next instance (a plugin would
outlive its removal); a second proxy per half.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BL. A bounce flushes every sandboxed plugin after every batch, and the flushes are waited for together

**Question.** A bounce polls the plugin manager after every 64-frame batch, and each sandboxed plugin answers a `Flush`
that carries every notification it queued, one plugin after the other. Could the round trip be skipped for a plugin that
has posted nothing, or at least shared?

**Decision.** Every sandboxed plugin is still flushed after every batch, as the sync point that makes a restart, a
latency change or a dirty state land on the same batch in every run. What changes is the waiting: `PluginManager::poll`
first sends the request to every instance (`PluginInstance::begin_poll`) and each instance takes its answer in its own
`poll`, so the plugin processes flush at the same time. A request that another call abandoned in between is simply sent
again by `poll`, as before.

**Why no "nothing to flush" flag.** What a plugin posts from its own main thread is not tied to a batch: it may do so
at any moment, so a flag read on the parent side would race with it and a bounce would depend on timing. The round trip
is the only thing that makes the notifications of a batch visible before the next one.

**Rejected.** Skipping the flush when the plugin reported nothing since the last one; flushing every few batches (a
restart would land on another batch than in a live run).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BM. A VST3 editor is told the size it asked for, whether or not the user may resize it

**Question.** A VST3 editor asks for a size with `resizeView` and the format expects the host to answer by telling the
view with `onSize`. The host only had `resize_gui`, which asks `canResize` first and refuses an editor of a fixed size,
so an editor that changes its own size (a zoom menu, a view that folds open) never heard that its window had followed.

**Decision.** `PluginInstance::plugin_resized_gui` (default: nothing) is called where the window has followed a size the
plugin asked for: in the app when it handles the plugin's resize message (for a plugin of the app's own process), and
in the plugin process right after its window followed (for a sandboxed one; the app's call is then a no-op). The VST3
instance calls `onSize` with that rectangle, without `canResize` and without `checkSizeConstraint` (the plugin chose
the size), only while the view is open, and not again for a size the view was told already (at the opening, by a user
resize or by this call). A resize by the user keeps its `canResize` check.

**Why no `canResize` check.** The question "may the user drag the frame" is not the question "did the window take the
size the plugin chose". An editor that can be resized is told by this call too, a moment before the platform's own
resize event reaches `resize_gui` with the same size: that second `onSize` carries the rectangle the view already
has, as the one it always got from that event did. `resize_gui` is left as it was, so a resize by the user reaches a
plugin exactly as before.

**Why from the poll and not from `resizeView`.** The plugin is inside its own call there, and answering a request with
a call back into the view from the same stack is the way a plugin loops or deadlocks. The message is handled at the next
poll, as before, and the call happens there.

**CLAP.** Unchanged: its host callback only posts the request, and the window's own size change reaches the plugin
through `set_size`, which is attempted only for an editor that reports it can be resized.

**Rejected.** Making `resize_gui` skip the `canResize` check (the user's drag of a fixed editor must stay refused);
calling `onSize` from inside `resizeView` (reentrancy).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BN. The MPE switch of a plugin device is ignored, and not offered, for a format without raw MIDI

**Question.** The `mpe.send` switch of a plugin device sends the notes as raw MIDI messages on member channels. VST3 has
no raw MIDI input, and the VST3 processor drops those messages on purpose, so a VST3 instrument on a device with the
switch on received no notes at all and stayed silent.

**Decision.** `PluginFormat::takes_raw_midi` says whether a format takes raw MIDI (CLAP: yes, VST3: no). The manager
tells each plugin device its format when it builds it (a device built without that call assumes a format that takes
raw MIDI), and a device of a format that does not take raw MIDI treats `mpe.send` as off whatever its value, so the
notes reach the plugin as note events, with the per-note expression the plain path already gives a VST3 plugin as note
expression events. The parameter stays in the descriptor and in saved projects (no descriptor change, no format change):
a project that has the value on keeps it, and its VST3 instrument now plays. The switch is hidden, not greyed out, on
the panel of such a plugin (the rack panel and its hit test share one visibility rule). A plugin of this format in its
own process takes the same path: the format comes from the request that names the plugin, not from where it runs.

**Rendered audio.** The one deliberate change of rendered audio of this work: a project with a VST3 instrument on a
device whose switch was on rendered silence from that device and now renders its notes. That case was broken.

**Rejected.** Translating the MPE messages into VST3 events (the plain path already carries the same per-note
information natively, with a note id); removing the parameter for such a plugin (a descriptor change, and a project
saved with the value would no longer match); greying the switch out (a control that cannot work is better absent).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BO. A delay line splits its delay without the library `floor` where the target has no rounding instruction

**Question.** A release build for baseline x86-64 has no SSE4.1, so `f32::floor` is a call into the C runtime there,
and every read of a delay line made one (a reverb reads about twenty lines per sample). On `aarch64`, or with `sse4.1`
enabled, `floor` is one instruction, and integer arithmetic in its place would be slower than what exists. The build
flags are not to change (the program must still start on any x86-64).

**Decision.** `DelayLine::read` and `ModDelay::read` split the delay into its whole part and the index of it with
`split_floor`, which gives the same bits as `floor` and a cast for every `f32`. It picks by `cfg(target_arch)` and
`cfg(target_feature)`, in one place and not at the call sites: with an instruction (`aarch64`, or `sse4.1`) it is the
expression itself, so the platform behaves as it did. Elsewhere a delay between 1 and 2^23 samples is cut out of its
bits by a shift (the integer is the floor, and converts back exactly) and every other value goes to the expression.
Both forms give the same bits, so a project renders identically on every platform, and the tests run the form for the
targets without the instruction on every platform (against the old bodies and against the expression, bit for bit;
once by hand against all 2^32 `f32` bit patterns).

**Rejected.** Building with `target-cpu` or `sse4.1` (excludes older machines); a truncating conversion or a rounding
add and compare (measured: the first costs a saturating cast, the second a branch taken at random for a random
fraction); the same code on every platform (slower on `aarch64`); the same replacement for the phase wraps of the
oscillators (`p - p.floor()`: measured on the FM synth, the wavetable synth, the organ, the rotary speaker, the semi
modular and the drum machine, none moved beyond the noise, see `perf/BASELINE.md`, so they keep the library call).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.


## BP. A device that has gone silent is not called: the `quiescent` and `idle_advance` contract

**Question.** Every routed device is called every batch, however silent its input, so an idle rack costs what a busy
one costs for the devices whose cost does not depend on the signal (the reverbs, the amp and character devices, the
delays: a few percent of a batch each). The engine cannot tell
from outside that a device has nothing left to do, and a rule that guesses changes rendered audio.

**Decision.** The `Device` trait gets two methods with defaults, so every existing device behaves as before.
`quiescent(&self) -> bool` (default `false`) is the device's own statement that, from its present state, a batch whose
audio and CV inputs are all `+0.0`, with no note, no parameter change and the transport merely advancing, would write
only `+0.0` to every output, emit no note, and leave it in exactly the state `idle_advance(BATCH)` leaves it in, in
which it would say so again. `idle_advance(&mut self, frames)` (default: nothing) advances what runs free (an LFO phase,
a counter) as `process` would have, step by step. A source never says `quiescent`. The engine asks after each `process`
of a single-stage device, and while the answer was true it does not call `process` for a batch in which: every audio and
CV input is bitwise `+0.0` (a `-0.0` or a NaN is sound); no note is in a note input; no playback batch is on; the
transport only advanced (the same tempo, playing state, time signature, loop, tune and harmony, the frame one batch on, the
position still or one batch of ticks on, no loop wrap); the node is not faulted and not on its own preview clock. It calls
`idle_advance(BATCH)` instead, on the thread that would have run the node; the gather and scatter run as always, so the
outputs are `+0.0` and the engine's own meters read zeros. Any call into the device that can change it (`set_param`, a
sample map or pattern data hand-off) and every routing swap (the device may see other `connected` flags) clears the answer,
which is asked again after the next `process`; a read of its meters or its latency does not. A multi-stage device is not
skipped. `Bypassable` is quiescent in the two states that only record the dry input (effect running at the wet end with
a silent dry ring and a quiescent effect, or stopped behind a settled bypass with a silent ring) and not while it
crosses, counts down to its stop or matches loudness; `DelayLine` and `ModDelay` know that they hold only zeros.
For the load rule (`crate::load_gate`): a skipped batch is not timed and feeds nothing to the smoothed cost, so a node keeps
the cost of its last real run and the gate stands where it would have stood. The hand-over of a level is decided after its
gather, counting only the nodes that really run: a level of idle devices wakes no worker, and the batch in which they wake
hands the same nodes over as without the skip. A test-only switch (`Engine::set_idle_skip`, never a setting, never saved)
turns the skip off; the default is on. The rule is a pure function of the node and of what the gather delivered, so live,
offline, any block size and any worker count skip the same batches of the same nodes.

**Rendered audio.** None changes: a render with the skip on is byte for byte the render with it off, checked per
condition, for a free-running device across silence (and a device with a wrong `idle_advance`, which the same check
catches), and for every worker count.

**Rejected.** Skipping on a measured level instead of exact zeros (a bounce would depend on a threshold); counting a
skipped node as free in the load rule (the batch in which it wakes would be decided as calm and run late, the trap
the rule exists to avoid); a skip decided by the engine for devices that never said so (the engine cannot know that a
device has no free-running state).

**Status.** Confirmed by the owner on 2026-12-02, as shipped (the two methods were already decided by the owner).


## BQ. The interface tells a device whether anything shows its display-only numbers: the observed flag

**Question.** The mastering device and the phase meter measure loudness and true peak (the phase meter also the
stereo image) on the audio thread every batch, for a panel that is often folded, scrolled out or in a minimized
window. The sound never reads those numbers. How does the interface say that nobody looks, without losing a value
that an offline report, a test or the QA server reads?

**Decision.** `ScopeTap` (`atomik-device-sdk`) gets a second flag next to `live`: `observed`, with `set_observed`
and `is_observed` (one relaxed load per batch), **on by default**. A device that carries it returns the tap from
`Device::scope_tap`; the mastering device, which has no samples to show, carries it on a tap that is never written
(`ScopeTap::flags_only`, the smallest ring). Only the windowed app clears it (`EngineSink::set_device_observed`,
sent when it changes and again for a device with a new engine id), for a device whose panel is not on screen, and
sets it again before the panel is, so the headless readers (an offline render, a bounce, the command-line tools,
the QA server's sessions, every test) never see it change. It is not a parameter: it is not saved, automated, undone
or routed through `set_param`.

What a device skips is exactly what only the display reads. The mastering device skips the loudness meter and the
two true-peak passes; the limiter, its detector and the gain-reduction values are never gated. The phase meter skips
the stereo image, the RMS levels, the loudness and the true peak; its recent and held peaks and the sample peak since
the last reset (a latched clip history, cheap) always run, and so do the audio and the scope tap. A skipped value
reads as after a reset (-120, or 0 for the image), and when the flag is set again the meters start from nothing at
that batch, so the integrated loudness and the true-peak maximum cover the time since the panel came back. The panel
shows what it shows after a reset; no new text, and no value is invented for the hidden time. The same rule, at the
view level, decides which analyser panels are analysed at all (`RackView::is_panel_visible`: unfolded, inside the
rack area, in an open container, front face up, the window neither minimized nor covered).

**Rejected.** A device parameter (it would be saved with the project and automated, and a project would sound the
same but read differently); a new engine-wide channel for flags (the tap already travels from the device to the
interface); keeping the meters running and only hiding the numbers (the cost is the point); gating the sample peak
(a clip that happened while the panel was folded would not show when it opened). Stopping the engine's own level
meters the same way was measured and left alone: the console strips, the track header meters and the record level
read them and keep a latched peak, clip lamps and a held maximum, so a hidden mixer would lose a clip.

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BR. The machine's memory is read in one file of the app, and three limits follow it

**Question.** On a machine with 4 GB, the undo history (512 MiB), an import (4 GiB decoded) and a bounce (every asset
decoded, the whole output held, twice) can each outgrow the memory, and an allocation that fails aborts the process.
The limits have to follow the machine, and the figure has to come from the system.

**Decision.** `crates/app/src/platform/memory.rs` is the one new file that may use `unsafe`: `GlobalMemoryStatusEx`
on Windows and `sysctlbyname("hw.memsize")` on macOS, each a few lines with a `SAFETY:` comment; Linux reads
`/proc/meminfo` as text and needs none. It gives the total (read once) and the memory that is available now. Every
limit is a pure function of those figures, so a test injects a machine (`AppCore::set_memory_info`): the undo budget
(`undo_bytes_for`: 128 MiB under 8 GiB), the import limit (`import_limits_for`: a quarter of the memory, never above
the old cap) and the estimate of a render (`atomik_render::estimate`). The model, audio-file and render crates stay
free of system calls: they take the limit or the figure as a parameter. Every limit leaves a machine with 16 GiB or
more, and a machine that does not tell its memory, exactly as before. The size compared is the reported memory
rounded up to a whole GiB, because a machine reports a little less than it is sold with. Below 16 GiB a file that has to be converted
to the song's rate counts twice, because the conversion holds a second copy; at 16 GiB and above the old cap is
kept as it was, so the doubling does not shrink what a large machine accepts.

A render that may not fit is a question, not a refusal: the estimate is rough and the system can page. The export
panel shows the two figures under the options and a second EXPORT goes on; a freeze or a preset export says it in a
message and goes on when asked again. The command-line tools and the QA server have no one to ask and never ask.

**Rejected.** Reading `/proc/meminfo` or the registry in the model crate (the model stays free of system calls);
refusing a render outright (a machine with a large page file can do it); a setting for each limit (no new
setting); a native confirmation dialog (a second EXPORT is the way the panel already confirms a replaced file).

**Status.** Confirmed by the owner on 2026-12-02, as shipped (the one `unsafe` file was already decided by the owner).

## BS. A session has a budget for the audio it keeps in memory, and an asset handed to the engine is never converted

**Question.** An audio asset up to 64 MiB decoded was loaded whole, and a larger one streamed from disk. The rule looks
at one asset, so forty five-minute mono stems (55 MiB each, 2.2 GiB) all stayed resident, muted and unused ones too,
on a machine with 4 GB.

**Decision.** The sum has a budget, a pure function of the machine's memory (`memory_limits::audio_budget_for`): a
quarter of the reported size (rounded up to a whole GiB, as the other limits), at least 256 MiB, and no budget when
the memory is not known. That is 1 GiB at 4 GiB, 2 GiB at 8, 4 GiB at 16, 8 GiB at 32 and 16 GiB at 64, so a machine
with 16 GiB or more only sees it for a session holding more than 4 GiB of audio. When the resident audio would
exceed it, the largest assets stream (`stream_source::plan`: size descending, ties by hash, so two opens agree),
except an asset of at most 4 MiB decoded (a streamed lane costs a ring of about 770 KiB and disk reads for too little
memory) and an asset a sampler zone uses (zones play from RAM; a streamed one would be read whole into a second copy).
The 64 MiB threshold stays as it was: the budget alone already does what a lower threshold under 8 GiB would, and
better, because it counts the sum and not the one file.

Every place that decides asks one `StreamRule` (`AppCore::stream_rule`: the threshold, the budget and the audio the
session holds at that moment, recounted from the assets it keeps). A project opening decides for the whole list
before it loads any, so a streamed asset is never decoded first, and writes one line in the log when the budget moved
files to the disk. An import, a recording, a paste, a freeze or a rate conversion decides for one asset: it streams
when keeping it would pass the budget. **An asset handed to the engine is never converted**, in either direction: a
deletion gives its memory back and the assets that stream keep streaming until the project is opened again, because
swapping an asset under a playing engine means a hand-over to the audio thread and a click risk for little gain.
The budget is hidden like the threshold: `stream_budget_bytes` in the settings, and the injected memory figure of a
test decides the default. A bounce, an export, a stem export and a freeze render never stream: the render crate loads
every file.

**Rejected.** A lower per-asset threshold under 8 GiB (the budget covers it); a visible setting (no new setting);
streaming the oldest or the quietest assets (the largest saves the most memory for the fewest rings and reads);
converting live assets when memory frees up; counting the reference track, a plugin's own sample memory and warp
renders (each is one object of its own, loaded on request).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BT. One Performance setting (Auto, Full, Low power) sets the frame rate, the render size and the automatic workers

**Decision.** The Interface tab has one setting, Performance, saved in `workflow.json` (`performance`: `auto`,
`full`, `low_power`; a file without it is Auto, the project format is untouched). Low power does three things and only
these. The shared frame slot is 30 Hz instead of 60 (the same `App::frame` the frame cap already used, now a value the
level sets, not a second pacing mechanism). A main window's graphics target is rendered at 0.75 of its physical size
and drawn to the surface by the existing blit, with linear filtering. And an automatic render worker count is cut to
one. **Auto** is Low power on a machine with 4 or fewer logical CPUs and Full otherwise, decided once at start and never
switched while the program runs; the button says which one it picked ("Auto (Low power)"). The frame rate and the render
size apply when the setting is applied; the worker count is read when an engine starts, so it applies from the next
start (no live change of the worker count exists, and a bounce never depends on it).

**Why.** A 4K panel costs four times the pixels of a 1080p one, and the UI is drawn whole at each paint, so rate and
render size are the two levers that cut the GPU and CPU cost without a rewrite; fewer workers cut the idle spin on a
small machine. 0.75 exists cleanly (1440 x 810 from 1920 x 1080, 2880 x 1620 from 4K) and keeps text readable under
a linear stretch; 0.5 would not. At Low power a lone window does not wait for the vertical blank either, because a
60 Hz monitor would let input paint it twice as often as the level says. Only a count that was automatic is made
conservative: a number the user fixed is theirs. The scene is scaled into the smaller target at render time, so layout,
hit testing, reported text positions and screenshots never see the scale.

**Rejected.** Switching Auto while the program runs (the frame rate and the picture would jump, and a laptop on
battery is not a smaller machine); 0.5 as the Low power scale; scaling the surface itself (the window would need a new
swap chain at every change); a lower worker count than one at Low power (a heavy rack would miss its deadline); a
separate setting per effect (three switches for one decision).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

**Owner's answer, 2026-12-02.** The one Performance setting (Auto, Full, Low power) stays as shipped.

## BU. The audio restarts by itself after a contained fault, only while stopped, at most once a minute and three times

**Decision.** When the engine reports a contained fault (a device that panicked, or a panic that halted the stream),
the shell rebuilds the engine by itself, with these limits: only while the transport is stopped (a fault during
playback waits for the stop), at least 60 seconds after the previous automatic restart, and at most three automatic
restarts in a session (a plain count, not a streak: the simplest rule that cannot loop). Before the rebuild the device
the fault names is bypassed in the model, as a normal undoable edit, so the new engine does not meet the same crash; a
fault that names no device bypasses nothing, and a device without a bypass switch (an instrument) is named in the
message and left in place. After the limit the user gets the manual message (Audio > Restart Audio), which keeps
working. A plugin whose process crashed keeps its own crash handling: it is not an engine fault, and a device that the
plugin path holds as crashed is never restarted from here. A message says what happened.

**Why.** One contained bug in an unattended or live session was permanent silence until someone found the menu. The
bypass first keeps the rebuild from repeating the crash; the stop and the minute keep a restart from cutting a take or
looping. Undo brings the device back, and if it panics again the same limits hold.

**Rejected.** Restarting during playback (it cuts the music and a take); an unlimited or per-streak count (a device that
always panics would restart for ever, or the streak would need its own reset rule); removing the faulted device (a
bypass is reversible); acting on a crashed sandboxed plugin here (it already has its reload).

**Status.** Decided by the owner on 2026-11-24 (restart automatically, as planned).

## BV. No software rendering: a machine without a graphics driver gets a message

**Decision.** The interface is drawn on the graphics card and nothing else. The app never runs on a software (CPU)
adapter unless the user names one with `WGPU_ADAPTER_NAME`, and when no hardware adapter is left it shows a native
message (a graphics driver with DirectX 12, Vulkan or Metal is needed, what was found, the log path) and exits with an
error code. The README's install section states the requirement. There is no CPU rendering mode.

**Why.** The Windows software rasteriser faults inside a system library a few seconds after start, which Rust cannot
catch, so it is not a fallback for this renderer. A spike measured the CPU renderer already in the tree (used for the
screenshots) at 16 to 29 ms per main-window frame for light scenes and 47 ms for a dense rack on a fast desktop, one
thread and no display-list cache: too slow for a usable interface, and a slower machine is the one that would need it.

**Rejected.** A "software rendering" mode on the CPU renderer (frame times above); falling back to the software
adapter silently (the crash above).

**Status.** Decided by the owner on 2026-11-24.

## BW. The audio stream opens and stops on a worker thread; the calls made meanwhile wait for the engine

**Decision.** Opening a stream (with its output-only retry and its fall back to the last working device) and stopping
one run on a worker thread, one job at a time per session. `EngineSink::reset` returns at once in the app (a headless
run and the tests keep the blocking form), the session is "starting" until the answer is taken at the next status
poll, and the status line says "Starting audio...". While it is starting there is no engine (`EngineSink::has_engine`
is false, as with audio off), so the plugins wait behind their stand-ins as they do then; the control calls (devices,
routing, song, tempo, transport, previews) are kept in order, the newest routing and song replace older ones, the
newest value of each parameter is kept, and all of it is sent when the stream is up, as far as the engine's queue has
room and the rest as the engine takes it. A new request replaces the one waiting; a stream that arrives for an older
request is stopped, never used. A stream stopped by a reset is stopped by the same job, before the next one is opened,
and a job that opens waits for the stops other sessions are running, so two songs that hand the audio over never fight
for a device. The engine a stopped stream hands back is dropped on the UI thread. A quit waits at most ten seconds for
the worker, then leaves it behind.

**Why.** The window froze for as long as a driver took to answer, up to 5 s per call and 10 s when a fixed buffer was
refused and retried, and a hung driver froze it for good. The blocking calls are the only part that waits; everything
else stays on the UI thread as before.

**Rejected.** Filling an engine made before the stream and attaching it later (the output-only retry and the fall back
each need a fresh engine, so the calls made meanwhile would be lost and the app would have to send the whole document
again); a time limit on the wait inside `reset` (a slow driver would still freeze the window for that long, and the
outcome would depend on the machine's speed); stopping on the UI thread and only opening on the worker (a hung stop is
as long as a hung open).

**Status.** Decided by the owner on 2026-11-25.

## BX. A loudness target for stems is one gain from the mix by default, with no limiter

**Decision.** Export Stems takes the same loudness choices as the song (a fixed target, a custom target, a guide) with
a true-peak ceiling of -1 dBTP, -2 dBTP or the user's. By default every stem is multiplied by the same gain, the one
that brings the mix the stems add up to onto the target: the master's stem when the export has one (it is rendered
first, so the gain is known before any file is written and no stem is held in memory), else the sum of the stems (a
dry export has no master; a first pass measures the sum, so that export renders twice). The gain is held back where the
mix's true peak would pass the ceiling and no limiter runs; the toast says how far short of the target that left it,
and a stem whose peaks pass full scale is flagged. The other choice is each stem brought to the target on its own with
the same limiter as the song export. A guide only measures, in both. With the loudness off nothing changes.

**Why.** Stems are delivered to be summed again (for a mix, a remix, a stem player): a common gain keeps them summing
to the mix, which is what a mixing delivery usually asks for. A limiter works on the signal it sees, so stems
limited one at a time would not add up to the limited mix; holding the gain at the ceiling gives up some loudness
instead, and says so. Each stem on its own is still offered because a set of
separate files (samples, loops) wants every file at the same level.

**Rejected.** A limiter on the master's stem with the same gain reduction applied to the others (it needs the whole
reduction curve of the master kept and followed sample for sample, and the stems would still not sum when a stem has
peaks the master does not); holding every stem in memory until the master is known (a long song with many strips would
cost memory in proportion to both); rendering twice for every together export (the master first order needs one pass).

**Status.** Confirmed by the owner on 2026-12-02, as shipped (the implementation chose it).

**Owner's answer, 2026-12-02.** The loudness target for stems stays one gain from the mix, with no limiter.

## BY. A theme's glow is a few stacked translucent shapes, off at Low power, and only a theme that says so has it

**Decision.** A theme file may have a `glow` section (enabled, `accent` or one colour, intensity 0 to 1, radius 0 to 16
pixels). The halo is four widening translucent rounded shapes drawn behind the thing that glows (`Glow::halo`): the lit
part of a level meter, or the playhead line. Light and Dark leave it off and a file without the section does not glow,
so their goldens did not change; Synthwave sets it on. The shell takes the glow out of the theme at Low power, before
any view gets the theme, so the views draw it only when it is on and never test the power level themselves. The
project format and the theme `version` are unchanged: an older file simply has no section, and a newer one is read by
a program that does not know the section (unknown sections are ignored like unknown colours).

**Why.** The renderers have no blur pass, and a real blur means an offscreen target per frame, which is the cost Low
power exists to avoid. Stacked shapes read as a soft glow at the sizes meters and playhead lines have, hold no heap
(a test counts the allocations of drawing one), and the same display list draws on the GPU and on the CPU canvas of the
screenshots. Skipping the glow at Low power is one place and one rule; a theme that draws without it at that level
looks as it does at Full minus the halo, nothing else moves. Accent glow (the colour of what glows) is the default
because it follows the meter zones and a recording playhead without more tokens.

**Rejected.** A blurred layer (an offscreen pass for every meter and line); drawing the halo as a gradient (a gradient
holds its stops and the CPU canvas cannot match it); a halo at Low power with fewer layers (two code paths to keep
equal for little); giving every theme based on Synthwave its glow (a theme file that wants it writes the section; a
copy made by the program writes it).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.

## BZ. The pictures on the start screen's cards are made on a worker thread and kept by the content of the file

**Decision.** A card picture is the song's arrangement seen from far away: one row per track, one block per clip, the
colours kept as "the clip's, the lane's, the track's, else the device type's accent" so the picture takes the theme in
use. It is made by a worker thread (`PictureWorker`) that reads the project file, loads it with the registry and keeps
only the shares of the song each clip covers. The picture is cached in a text file named by a hash of the project file's
content (FNV-1a over the bytes, and the length) in a `cards` folder beside the video proxies; past two hundred files the
oldest go. The interface thread asks once for each card (all the example cards, and the template card that shows) and
collects what is done in the frame step; a placeholder shows meanwhile, and a file that gives no picture leaves its
card without one.

**Why.** Loading a project belongs off the interface thread (a template with many devices takes noticeable time), and
a content hash is the one key that is right for a file edited in place, replaced by a newer factory file, or copied:
the same content has the same picture. A small text file needs no dependency and can be read and checked by hand; a
damaged or old-format file is simply made again. A hash that is not cryptographic is enough: a collision would show
the picture of another song on a card, nothing more, and the file is the user's own.

**Rejected.** A rendered bitmap of the arrangement (a second renderer to keep in step with the theme, and a file for
every theme); keying by modification time (a copy or a restore keeps the old picture); building the pictures in the
frame step in small slices (a slice of a project load cannot be cut); one cache file for all cards (a rewrite for each
change).

**Status.** Confirmed by the owner on 2026-12-02, as shipped.
## CA. Following a MIDI clock: a switch for the tempo alone and a lock strength, not an automatic guess

**Decision.** A sender that streams clocks with no Start and no Song Position Pointer is handled by an explicit
setting, Options > Sync > Follow Tempo Only: the song plays from its own position and takes the measured tempo. How
tightly the song is held to a sender that does send a position is a second setting, Clock Lock (Tight, Normal,
Loose), where Normal is the rule the lock always had. Both are app settings (Settings > Sync), not part of the
project, and a bounce never follows a clock.

**Why.** The two other senders look the same for the first moments: a sender that has not yet sent its Start also
streams clocks alone, so guessing "tempo only" from what has arrived would play the song when it should wait, or
wait when the sender never starts. A switch is what the other hosts offer, and it keeps the existing behaviour
unchanged when off. The lock strength changes one rule (how fast and how far a position error is closed), and the
default is the value it had.

**Rejected.** Detecting a sender with no Start after some seconds and switching by itself (the transport would
change owner without a word); a per-project setting (the sender belongs to the machine, not the song); a free
numeric lock time (three named strengths cover a steady, a normal and a wandering sender).

**Status.** Chosen by the implementer from common practice; open to the owner's review.
## CB. Song scales are part of the harmony, quantizers name them by id, and the format stays

**Question.** Where do scales shared between quantizers live, and how does a quantizer pick one by name?

**Decision.** The named scales (up to 16: an id, a name, twelve pitch classes) are a field of `Harmony`, saved as the
optional ignorable song field `scales` of the current format, so an edit is one `SetHarmony` (one undo step) and
reaches the engine with the song swap. The engine carries the whole table in every batch's `HarmonyNow`. A CV
Quantizer saves the scale's id (`scale.source` named, `scale.id`), so a rename keeps every link; an id the song lacks
leaves it on its own scale. A new scale takes the id after the highest in use. The delay line of the Gate Processor is
one bit per sample and a minute long so a synced delay of four bars fits at any tempo.

**Why.** Reusing the harmony command and compile path needs no new command, history entry or engine message. Ids keep
links through renames and edits.

**Rejected.** Storing the name in the device (a rename would break links, and the audio thread would need strings); a
separate song command for scales (more plumbing for the same undo behaviour); a format bump (the field is ignorable).

**Status.** Chosen by the implementing agent for review.

## CC. The ARA child: a document in its own process, silence is not a crash, and a render is not on its wire

**Question.** How does an ARA plugin's document live in the sandbox, what does the app do when it goes quiet or goes
away, and what crosses the process boundary?

**Decision.** One group child per song and plugin holds the document and every instance bound to it (the editor
instance and up to two render instances). It is a child of its own: the sharing setting does not apply, and an
ordinary instance never joins it. `AraOpen` is its first slot-0 message, and the two kinds of child refuse each
other's messages. The parent half is `RemoteAraDocument`, the same seam as the in-process document, so the app has one
code path. A document whose live process leaves a call unanswered past the call timeout is NOT RESPONDING and is never
stopped by a timeout (the owner may stop it); a document whose process ended is lost, every call fails with the
process's own reason, and the owner restores the archive it kept into a new child. A change the plugin reports is sent
before the answer of the request that caused it, and the parent hands it out first. An archive crosses in parts of at
most 32 MiB under a bound of 256 MiB and every bound is checked before anything is allocated. A render does not cross
this wire: a render instance's processor is served over its own shared block, like any sandboxed plugin's, and the
worker that drives it keeps the patch. A region is known to the child by the id the parent made it with, so the
handle a remote document gives is that id.

**Why.** A plugin that edits audio in its own thread must not take the app down, and a long analysis or a big restore
is not a hang. One seam keeps the app free of the sandbox switch; the order of notes and answers is what lets the
owner decide whether an archive it just stored is current.

**Rejected.** Sharing the child with ordinary instances or other songs (one crash would cost every song's edits); a
hard timeout on document calls (a restore can take minutes); sending renders over the control channel (a second copy
of what the shared block does without a copy); handles that are addresses of the plugin's objects (they mean nothing
to the parent).

**Status.** Chosen by the implementing agent for review.

## CD. The ARA editor: an instance with a thread of the app, a voice it only borrows, and a window under a key of its own

**Question.** What runs the plugin's editor instance while its window is open, how does the sound it makes reach the
speakers, and how does its window fit the machinery that plugin devices' editors use?

**Decision.** The editor instance is a detached instance bound with the editor renderer and editor view roles. While
its window is open a thread of the app (`atomik-ara-monitor`) calls its processor 64 frames at a time at the pace of
the wall clock with silence as input and the transport the app last published (the song position moves on by a block
between two publications). Its output reaches the preview voice only while the song is stopped (a song that plays is
heard through the clips, and the plugin's preview of the same audio would double it), and only when the voice is free:
the thread keeps its last three seconds of sound, the app starts a preview stream and hands over the feed, and the
buffered sound goes first. Two seconds of silence end the stream; a stream another preview took is dropped, and the
thread asks again when it makes sound. A bounce never starts the thread and the voice never reaches an offline
render. The editor renderer is told sequences only (the tracks of the plugin's graph), the editor view the
arrangement's selection when it changes (at most once a frame, and again each time the editor opens), and an edit
cycle that destroys a track or a clip is preceded by the editor letting go of it. The plugin's requests to start,
stop and move the transport are carried out after the sessions are polled and obey a setting (on by default).
The editor's window uses the plugin devices' window, dock and resize paths under a key of its own
(`ara-editor:<plugin id>`), with the manager's events for the instance routed to the editor first, so none of a
device's state (captures, reloads, quarantine) applies to it.

**Why.** A plugin's editor expects an audio thread, but a second audio engine for one window would be far more than
the plugin needs; a thread that paces itself and hands its sound to the one existing voice keeps the engine as it
is and makes the newest-user-wins rule of the file browser the rule here too. Selecting through the window machinery
that exists means a docked editor, an own window and a window of the app behave as every other editor does.

**Rejected.** A second preview voice (two sounds on the interface outputs with no rule for who wins); holding the
voice for as long as the editor is open (every browser preview would have to take it back); running the instance in
the engine (the plugin's output would be in every bounce); a synthetic device in the rack for the editor (every walk
of the rack, every capture and every reload would meet something that is not a device).

**Status.** Chosen by the implementing agent for review.

## CE. ARA is attached to clips, and copies inside one song share the edit

**Question.** What does an ARA edit belong to, and what happens when a clip that has one is split, duplicated or
copied?

**Decision.** "Edit with ARA Plugin" works on the selected audio clips, one clip at a time: each clip points at an ARA
edit, and clips of one file that go to the same plugin share one edit (one region of the document per clip). A split,
a duplicate or a copy inside the song shares the edit; "Make ARA Edit Unique" clones it, in the plugin too. A clip
that has an ARA edit takes no built-in vocal pitch edits and the other way round: the command that would add the
second says so.

**Why.** ARA describes the song as clips of audio files, so the clip is the unit the plugin knows; sharing on copy is
what the plugin does with a region that is cut. Two systems that rewrite the same audio would make a result that
neither shows.

**Rejected.** Per track (it makes an edit out of a pile of unrelated clips); every copy independent (the cost of an
archive for every split); pitch edits applied after the render (the clip would show two truths).

**Status.** Chosen by the owner (2026-11-26), recorded as built.

## CF. A plugin's archive is a file of the bundle, one per plugin and song, and edits stay inside the song

**Question.** Where does the plugin's own data go, what does it cover, and does it travel?

**Decision.** The plugin's archive is stored as `Ara/<sha256 of its bytes>.ara` in the project's bundle, like an asset;
the project file holds the hash, the size, the factory's identity and the editor's view state. There is one ARA
document per plugin and song, and it stores and restores everything (no filter). Save As, Collect Files, the project
archive, a share, a template and a recovery snapshot carry `Ara/` with `Audio/`; an archive entry that leaves its
folder or is not a hash with the `.ara` extension is refused before a byte is written. A clip pasted into another
song, saved to the library or kept in a template keeps its sound and loses the edit: it points at the render as a
plain clip.

**Why.** Archives are large and change seldom: a content-named file is written once and shared by every autosave, and
a second save without a change writes nothing. A whole-document archive is the one thing every plugin supports;
partial archives need a plugin that handles them well.

**Rejected.** Base64 in the project file (every autosave rewrites tens of megabytes); partial archives that follow a
clip between songs (a later plan).

**Status.** Chosen by the owner (2026-11-26), recorded as built.

## CG. Edits made in the plugin window are not steps of the app's undo

**Question.** Does an edit made inside the plugin's window join the app's undo history?

**Decision.** No. The plugin keeps its own undo, as in other hosts. The app's undo covers what the app does: adding
and removing an ARA edit, moving, splitting and making unique. A removed edit stays alive in the plugin, deactivated,
while the history can bring it back.

**Why.** A step per quiet period would hold an archive of tens of megabytes each against the undo budget, and two
undo stacks that both claim the same edits would disagree.

**Rejected.** An archive per quiet period as an undo step.

**Status.** Chosen by the owner (2026-11-26), recorded as built.

## CH. The host's warp stretches an ARA clip after the render, and a render has no tail

**Question.** Who stretches an ARA clip to the tempo, and how long is a render?

**Decision.** The host's warp, after the render: the plugin is never asked to stretch (it is told that nothing
changes in time), so a warped clip shows in the plugin at its unstretched length. A render covers exactly the source
span its clips use; the head and tail time the plugin reports is ignored.

**Why.** Every feature a clip has (gain, fades, envelope, crossfade, reverse, loop, warp) then applies to the render
exactly as it applies to a file, and the clip plays what a plain clip on the same audio plays.

**Rejected.** Asking a plugin that can stretch to do it; rendering and storing head and tail.

**Status.** Chosen by the owner (2026-11-26), recorded as built.

## CI. VST3 first: ARA is hosted for VST3 plugins, and CLAP follows

**Question.** Which plugin formats get ARA hosting first?

**Decision.** VST3 first, then CLAP. The interface is translated for both formats. Until CLAP was built, a CLAP
plugin with an ARA side was not offered by Edit with ARA Plugin; now both formats are, through the same host core,
child process and sessions, and only the format backends differ (the library's ARA factory and the plugin's ARA
extension for CLAP, the main factory class and the entry point interfaces for VST3).

**Why.** No shipping host or plugin used ARA over CLAP when the first path was built, so there was nothing to check
a CLAP path against. The in-repo CLAP test plugin (the same strict plug-in as the VST3 one) is what the CLAP path is
checked against, and a plugin that uses the draft ids of the binding is found too.

**Status.** Chosen by the owner (2026-11-26) for VST3, recorded as built; CLAP built later, recorded as built.

## CJ. The render store is bounded by the audio budget

**Question.** How much of the ARA renders does the session keep in memory?

**Decision.** One bound, shared with the session's audio budget (decision BS). Over it, the oldest saved renders go
back to being read from their file, and a render that was not saved yet is written to the scratch bundle early.

**Why.** A render is the length of its source, a few hundred megabytes for a long song with several edits; a fixed
figure would not follow the machine.

**Rejected.** A fixed 512 MiB like the warp cache.

**Status.** Chosen by the owner (2026-11-26), recorded as built.

## CK. ARA plugins may start, stop and move the transport, with a setting

**Question.** May a plugin that edits audio control the transport?

**Decision.** Yes: its requests to start, stop, move the playhead and set the loop are carried out after the sessions
are polled. Settings > Plugins has a switch for it, on by default.

**Why.** Following the playhead and playing from the plugin's own ruler is what an ARA editor is for; a user who
dislikes it turns it off.

**Rejected.** Off by default.

**Status.** Chosen by the owner (2026-11-26), recorded as built.

## CL. A crashed ARA session reloads once by itself, a few seconds after the crash

**Question.** After the plugin's process ends while editing, does the user have to press RELOAD?

**Decision.** The clip shows CRASHED and plays its last render at once. Three seconds on, the session starts again by
itself from the last captured archive, once; a crash within five minutes of that reload stays crashed until RELOAD,
which gives the allowance back. A crash while the session starts or restores is a failure and never reloads by itself.

**Why.** The same rule as the plugin devices (decision BF): one crash in a long session is often a fluke, and a plugin
that dies on the same material every time must not loop. The pause keeps the crash visible.

**Status.** Chosen by the implementing agent for review.

## CM. A render that is not the live engine plays the live ARA buffers of the thread that starts it

**Question.** A freeze, the stems and an audio export run on workers with a copy of the document; the ARA renders newer
than the last save are only in memory. Which sound do they bounce?

**Decision.** What the session plays. The app hands its live buffers to the worker, which runs the render inside
`atomik_render::ara_live::with_live`; a render that was given no buffers of its own plays the ones of that scope. The
clip launcher's audio slots take the buffers through `launch_input_ara`. A scope belongs to one thread, ends with the
closure, and is empty everywhere else, so `atomik-render` and every bounce of a saved project are unchanged.

**Why.** An export that equals what is heard live, not the last save. The
scope avoids a new parameter in a dozen signatures and in every request that is compared and cloned.

**Rejected.** The buffers in each request (a field in sixty literals, and requests are compared); writing the buffers
into the project before the render (it changes the document the user did not save).

**Status.** Chosen by the implementing agent for review.

## CN. The editor's view is kept with the archive

**Question.** Is the editor instance's own state (zoom, scroll, what is shown) saved?

**Decision.** Yes, in the field the project already has for it, with no change of the format: it is captured when the
editor closes and with every archive that is stored while it is open, and handed to the new editor instance when it is
made. A plugin that refuses it is asked again without it.

**Why.** Reopening the editor where the user left it costs one small state and nothing else.

**Status.** Chosen by the implementing agent for review.

## CO. Large plugin states are files of the project bundle, in chunks on the wire

**Question.** A plugin that embeds its samples (a sampler) can hold hundreds of megabytes of state. The project kept
every state inline as base64, capped at 16 MiB per plugin and 128 MiB per project, and the sandbox channel carried
one state in one frame of 64 MiB. Where does a state that large live, and how does it travel?

**Decision.** In the project file (format 48) a state up to 1 MiB stays inline, as before. A larger one is a file
`PluginState/<sha256>.state` of the bundle folder and the plugin object names it with `"state_file": {"hash", "bytes"}`.
The model's caps become 2 GiB per plugin and 8 GiB per project, and the app adds the memory of the machine: the states
of a project may take an eighth of the physical memory, at least 128 MiB (the old total) and at most 8 GiB
(`memory_limits::plugin_state_budget_for`). On the control channel a state that fits one frame travels as before; a
larger one (up to 2 GiB) is a head with the total and chunks of 16 MiB, put together by the reader, and a stream that
breaks a rule is refused with an error for its request and never ends the child. The state is shared by reference
from the capture to the document, every undo step and the save worker (`Arc<PluginStateBlob>`); a save writes the
file before the text, from memory, and does not write a file that is there.

**Why.** The text stays small and quick however large the state; a file named by its content is written once and shared
by every save, version and copy; and it is the same mechanism as the plugins' archives of ARA edits (`Ara/`), with the
same checks (a malformed name never leaves the folder, a file whose bytes do not hash to its name is refused). 1 MiB
keeps the usual states (a synth patch, a compressor) readable in the text, as they were. 2 GiB is the most one
sampler may need that a 64-bit process holds in one allocation with room to spare; the machine's memory, not a fixed
total, decides what a project may hold.

**Older readers.** A project that uses a state file is written without `"compat"`: a version before 48 refuses it
with "unsupported version 48 (it needs a reader of version 48 or later)" and never opens it without the state. A
project that uses none differs from its version 47 file in the version line alone.

**Rejected.** A larger inline cap (the text would be hundreds of megabytes, parsed and rewritten at every save and
every autosave); one frame of 2 GiB (the reader would hold a second copy while it waits); a blob store shared by
all projects (a project would not be a folder you can copy).

**Status.** Chosen by the implementing agent for review; the format bump was approved by the owner.

## CP. A pattern clip rotates its pattern by a number of steps, set by an automation lane the song builder adds

**Question.** The step sequencer, the CV sequencer and the drum generator take their step from the song position, so a
pattern clip (a clip of the `pattern` lane) cannot start its pattern part-way. Where does the start step live, and how
does the device get it?

**Decision.** A clip has `pattern_offset` (0 to 63 steps; project format 49, only on a clip of a pattern lane, saved
only while not zero, not ignorable). The three devices have a `step.offset` param (0 to 63, default 0) that is added
to the step number before the step is looked up in the pattern, so the pattern is rotated and the timing is
untouched: with a pattern that starts on a bar line an offset of *n* plays step *n* first. The song builder
(`render::project::song_input`) turns the offsets of a pattern lane's audible clips into an automation lane of
`step.offset` (`flatten_pattern_offsets`): the clip's offset while it plays, 0 where no clip plays. A song with no
offset has no such lane, so it plays and bounces as it always did.

**Why.** An offset relative to the song position (rotation) is a function of the step alone, so a locate, a loop pass
and any block size play the same steps, and 0 is exactly today's behaviour. The param path is the one the pattern
lane already uses, so playback, bounce and freeze share it and no engine change is needed. The engine applies a lane
once per batch at the batch's first tick, so a change is put one batch (at the song's fastest tempo, rounded up, and
under the shortest step) before the tick it is for; otherwise the first step of a clip that starts inside a batch
would play with the previous offset. A lane of `step.offset` that the track has itself, or a macro that drives it,
wins over the clips, like a track lane over a clip's parameter lane.

**Older readers.** A project that uses an offset says `"compat": 49`, so a version before 49 refuses it ("needs a
reader of version 49 or later"); one that does not differs from its version 48 file in the version line alone and has
`"compat": 44` as before, so a version 48 opens it. A project that uses ARA edits or a plugin state file is, as at
format 48, written without `"compat"`: a version 48 refuses it.

**Rejected.** An offset that counts from the clip's own start (a clip would start at its step 0 whatever bar it
sits on, so 0 would no longer be today's behaviour); a separate pattern clip type (the clip is the automation clip of
the pattern number); a device input that carries the start tick (an engine and device-interface change for what a
param already does).

**Status.** The format bump was approved by the owner; the rest chosen by the implementing agent for review.

## CQ. The project runs at 88.2 and 192 kHz, and a channel of the audio interface can be switched off in the project

**Question.** The rates were 44.1, 48 and 96 kHz, and the interface had no way to leave a channel out (a stream is
opened for every channel the project asks for). What changes, and what does it cost in the format?

**Decision.** `SAMPLE_RATES` is 44.1, 48, 88.2, 96 and 192 kHz. Nothing in the engine, the devices or the renders
was fixed to a rate (each device derives its coefficients, delay lines, oversampling and smoothing from the rate it is
prepared at), so the change is the list, the menus, the Export panel and the tests, which now run every rate loop at all
five rates. The project keeps `ChannelsOff` (two masks of 64 channels, `atomik-core`): `Command::SetChannelOff` is one
undo step, `EngineConfig::channels_off` makes a live engine read silence from an off input and send silence to an off
output, and the live session opens the stream with the channels up to the last one that is on (no input at all when
every input is off, at least one output). A bounce and an export build their engine from the flattened patch and
ignore the switches: a render is what the project makes, not what the interface plays.

**Format.** Both are format 50: the root `"disabled_inputs"` and `"disabled_outputs"` (ascending channel numbers, written
only while not empty) and the two new rates are not ignorable, so a project that uses one says `"compat": 50` and an
older version refuses it ("needs a reader of version 50 or later"); every other project differs from its version 49 file
in the version line alone and a project that uses a pattern offset or more than 32 channels says `"compat": 49`.

**Why.** Masks of a fixed width in the model keep the engine's check to a bit test per channel and nothing on the audio
path allocates. Greying the cell on the panel the user already patches from keeps the channel's state where its cables
are. Trimming the stream to the last channel that is on is what a backend can honour (a stream has a channel count, not a
set of channels), and the engine reads silence from the inputs the device does not send.

**Rejected.** A channel list in the settings (the choice belongs to the project: the same interface is a different
device in each song); a new rate row in the file format only for the rates (the compat already says what an older
reader cannot do); a masking stage inside the routing plan (the two loops in `render` cost less than the plan change).

**Status.** The rates and the channel switch were chosen by the owner; the rest by the implementing agent for review.

## CR. The lane split and the lane groove are saved, and an audio track has stacked lanes

**Question.** Batch 28 built a lane split (the rule that shares a take between two armed note lanes) and a lane groove
(Groove Lane) as session state and as a stand-in that wrote the groove to every clip, and Dub and Alt on an audio track
as takes inside its single lane, because each needed a format change. What does the format hold now?

**Decision.** Project format 51. A note track keeps `lane_split` (a rule and a point, undo as `SetLaneSplit`), a note lane
keeps `groove` (a template and a strength, `SetLaneGroove`, one undo step) and an audio track keeps one to 64 audio lanes
(`AddNoteLane`, `RemoveNoteLane`, `RenameLane`, `SetLaneMuted`, `SetLaneSolo` and `SetLaneColor` work on them as they do on
note lanes; `Track::stack_lanes` is the block of lanes that hold clips played together). A groove is looked up from the most
specific owner: the clip's, else the lane's, else the track's. The grooves never add up, so a lane groove and a track groove
do not move a note twice. Renaming or deleting a groove follows the lanes that use it, as it follows tracks and clips.

**Audio.** `flatten_audio_lane` gives the regions of one lane (the rules of `flatten_audio` hold inside it) and
`flatten_audio` those of the played lanes. The render hands the engine one `SongAudioTrack` per played lane, next to each
other for a device, and the engine adds the lanes' playback buffers into the device's before its strip. The first lane's
buffer is handed over as it always was, so a track with one lane renders the same bits and no project that does not stack
lanes changes. Muting or soloing a lane takes it out of the list, like a track mute. The launcher's slots silence every
lane of their track. Dub adds an audio lane to an armed audio track and the next pass records to it, Alt also mutes the lane
of the last pass (the note-track meaning), and the lane a take writes to is the one picked when the take starts. Takes and
comps stay inside a lane.

**Format.** All of it is `opt_in`: a project that uses any of it says `"compat": 51` and a version 50 reader (0.5.0-rc.7)
refuses it with "needs a reader of version 51 or later", because a reader that dropped a lane groove or a second audio lane
would play the song differently and save it that way. Every other project differs from its version 50 file in the version
line alone, the `"compat"` it had included.

**Rejected.** Making the split and the groove ignorable (every project would then carry an `"ignorable"` list, and the groove
changes the sound); one engine track with several lane lists (the segment search assumes at most two overlapping regions per
list, and the stream and stretch state are per list); a lane groove that writes the groove to the clips (a clip added later
would not have it).

**Status.** The format bump was approved by the owner; the rest chosen by the implementing agent for review. Open: Alt mutes
the lane of the last pass, as on note tracks, not every other lane; an audio take with several lanes armed goes to the first.

## CS. Optional learned stem separation: Spleeter 4-stem, downloaded by the user, with the built-in split still the default

**Question.** Rule AK left the built-in signal-processing split as the only separator because no model was known whose
weights and training data both allow commercial use. Can a learned separator be offered as an opt-in, and how?

**Owner's decision, 2026-12-03.** Offer Deezer's own Spleeter 4-stem file, downloaded by the user and run in Rust (the
other options studied were a converted copy of the weights hosted by us, a native runtime and a model that rule AK
rejects). The statement of the authors' JOSS paper that the source code and the pre-trained models are distributed
under a MIT license is accepted as enough, although the project's README says only that the code is MIT-licensed
(and the open question about the weights, issue 898, has no answer from the maintainers) and the training data are
Deezer's internal ones, whose terms are not published. The built-in split stays the default.

**Licence basis.** MIT on the code and the pre-trained models as the authors state it in their paper; training data
Deezer's own, not a known non-commercial set (not MUSDB18, which rule AK rejects). The consent dialog quotes the paper's
and the README's statements and says what is not published, so the user knows what they download. Nothing is
re-hosted, converted or shipped: the program only downloads the publisher's file.

**Decision.**
- **The file.** `4stems.tar.gz` of the Spleeter v1.4.0 release (146,308,147 bytes), SHA-256 pinned in
  `crates/stems-ml/src/model.rs` (and in DEPENDENCIES.md), fetched from the one fixed GitHub address, checked after the
  download and before every load (not once per run: it is 146 MB and the check takes about 0.3 s). The archive is read
  in place: no unpacking, so there is no second set of files to check and no second copy on disk.
- **The download.** `atomik-download` gained what this file needs and no more: a file may name the exact hosts its
  address may be redirected to (HTTPS only, no port, no credentials, at most two hops, here only
  `release-assets.githubusercontent.com`; any other redirect is refused), is read up to its own pinned size (not a
  global raise of the 64 MiB limit), and fails when no byte has arrived for 45 seconds, whatever the total time (a slow
  link can finish; a dead one cannot hold the dialog). A plain `fetch` and the hand models keep their rules (no
  redirect, 64 MiB, 600 s), and the redirect policy and the timeouts are tested against a server on this computer.
- **The model.** The checkpoint is a TensorFlow 1 file: `model.index` is a LevelDB-style table (uncompressed, one shard,
  `float32`) and `model.data-00000-of-00001` holds the bytes. The variables are named by layer in creation order, not
  by stem (`conv2d`, `conv2d_1`, ...): the four networks are, in order, vocals, drums, bass and other, 7 convolutions, 6
  transposed convolutions and 12 batch norms each (the layout was read from the file's index and its graph). Each
  U-Net is built on `tract-core`: strided 5x5 `Conv` (SAME), transposed `Deconv` with the padding of the convolution it
  inverts, a batch norm as a multiply and add, ELU as `max(x,0)+exp(min(x,0))-1`, the skip connections taken before the
  norm and activation as in the checkpoint's graph, a dilated 4x4 mask convolution and a sigmoid. A test checks the
  network on a tiny checkpoint against a plain Rust reference of the same layers; the real file is checked by an
  ignored test (set `ATOMIK_SPLEETER_ARCHIVE`).
- **The signal path.** 4096-point periodic Hann STFT, hop 1024, the first 1024 bins (11 kHz) in patches of 512 frames
  (about 12 s). The song is front-padded with three hops of silence so every sample has four frames and the inverse
  is exact (Spleeter itself loses the first 70 ms). The mask is the ratio mask of the checkpoint's graph,
  `(m_s^2 + e/4) / (sum m^2 + e)`, `e = 1e-10`, applied to the complex spectrum of the mix; above 11 kHz a stem's mask
  is zero, as in the checkpoint's own setting. All four networks always run (each mask needs the others), on four
  threads when the free memory allows, one after the other otherwise; the patches stream into a sliding overlap-add
  buffer, so the memory of the separation follows the patch and not the song.
- **Other.** The mix minus the vocals, drums and bass, in the time domain: the four stems add up to the mix to the
  rounding of a float, and everything above 11 kHz (cymbals, air) lands in Other, like the built-in split's residual.
  The alternative (spread the mask over the top bins, Spleeter's own `average` extension) was not taken: it is a
  taste decision to make by ear, and this one keeps the sum exact.
- **Memory.** The model needs about 0.9 GB for a 3-minute song with four networks at once (measured: 894 MB of working
  set in a release run that also held the test's own copies of the song and stems; 709 MB one network at a time). The
  plan reads `MemoryInfo`: the four networks run at once from about 1.5 GB free, one by one below that, and under
  about 0.7 GB (or what the song needs) the separation stops with a message that says why. The model is loaded when a
  separation starts and dropped when it ends.
- **Measured, 2026-12-03,** AMD Ryzen 9 3950X (16 cores), release build, a generated 3-minute mix: loading the model
  1.5 s, separating 12.6 s with four threads (14 times real time) and 33 s with one (5.4 times real time).
- **The UI.** Separate Stems offers Built-in (fast) and Spleeter 4-stem (download, ~146 MB), the default is the built-in
  split and the choice is remembered in `workflow.json`. The first Separate with the model and no file opens the
  consent: what, from where, how big, the licence as its authors state it, the training data; Download (progress,
  Cancel, then the separation goes on) or No (the built-in split). French for every text; the manual says what the
  model does and does not do.
- **Tests, with no network and no weights.** The downloader behind its fake and against a local server, the hash and
  size refusals, the consent flow in the core, the checkpoint reader on tables made by the test (several block and
  restart layouts, damaged files), the network against a plain reference, the transform and masks with the networks
  replaced, the whole run through the real store and loader on a tiny model, and (only with the real file, ignored
  otherwise) the layout, the pinned hash and a synthetic mix whose three stems each correlate best with their own
  source. The model is not bit-identical across computers, so the tests are tolerance-based.

**Rejected.** Another model: every other candidate fails rule AK (non-commercial data or terms) or is gated. A
third-party ONNX conversion (it relabels the weights Apache-2.0 and we would redistribute them): the user fetches the
publisher's own file instead. A native runtime (`ort`): a C++ library per platform to ship and sign. Unpacking the
archive after the download: a second copy and a second set of hashes for nothing. Checking the hash once per run, as
the hand models do: the file is the one thing here that is large and executed as weights, so it is checked every time.

**Limits, said in the dialog and the manual.** It hears up to about 11 kHz (the rest stays in Other); it is slower and
needs more memory than the built-in split; the result differs a little from one computer to another; a 2019 model is
cleaner than the built-in split but well short of current research systems, none of which passes rule AK.

**Status.** Chosen and accepted by the owner on 2026-12-03 (the publisher's own file, the paper's MIT statement as the basis); the
details above were chosen by the implementing agent for review. Hand checks left to the owner: the real download from
GitHub in the application window (the program's own client was tested against a local server and the pinned file was
fetched once by hand to pin the hash, but the real redirect was not exercised by it), the sound of the stems on real
music, and the dialog in the window.

## CT. Mixer groups inside groups, and a console of up to 256 snapshots (project format 52)

**Question.** A mixer group (a VCA group) is a flat set of strips. Folders of tracks nest, groups cannot, and a snapshot
lane that names ids past 64 is held back by the 64 snapshots a console keeps. What does the mixer hold now?

**Decision.** Project format 52. A group has an optional `parent` (`SetVcaParent`, one undo step; deleting a group lifts
the groups inside it to its own parent). A group can go at most 8 levels deep and never inside itself or a group inside
it. What a strip plays adds the levels of every group above it (in dB, off when one is off, clamped to the range), and
the mute and the solo of any group above count as the strip's own; the engine is fed the sum through the same
`internal.vca_*` params as before, so nothing in the engine or the bounce changed and a project without nesting renders the
same bytes. Routing is ordinary cables: a group that plays into a bus feeds that bus into the bus of the group above it, a
group without a bus has its members played by the route above it (`route_pool`, kept by the same `sync` that follows a
strip joining or leaving a group), and delay compensation through the nested buses is the engine's usual one. The console
draws the groups inside a group right after it, set in by a bar for each level, with a fold arrow (view state); the Mixer
menu and the plate menu nest and take out (`NestVca`, `UnnestVca`). The console holds up to 256 snapshots (`MAX_SNAPSHOTS`,
64 before). The snapshot lane already named ids to 9999 (an id is not reused while another is higher), so the limit that
mattered was the count of snapshots, not a bit mask: the lane's point value is a number.

**Format.** Both are `opt_in`: a project that nests a group or holds more than 64 snapshots says `"compat": 52`, so a reader
of 51 refuses it ("needs a reader of version 52 or later") instead of playing the groups flat or failing on the count; any
other project differs from its version 51 file in the version line alone.

**Rejected.** A group with a lane inside a nest: a lane replaces the level its members are fed, which would leave out
the other levels, so a nested group has no lane and a group with a lane cannot be nested (the alternative, a second
engine param for the sum of the levels above, would touch the engine and the bounce for a case nobody asked for);
storing the nesting in a snapshot (it is the structure of the mixer, like the order of the strips, and a recall would
have to build and tear down groups); a separate snapshot lane encoding for ids past 64 (the lane was not the limit); a
dedicated pattern clip type (below).

**Not done: a dedicated pattern clip.** A pattern clip stays an ordinary automation clip on the pattern-select lane. A
distinct clip type is a new clip kind in the song model, the arrangement, the clip commands, the clipboard, the flattening
and the file, and it does not share its fields with anything in this change, so it does not fit "only if it fits
cleanly" in this bump.

**Status.** The format bump was approved by the owner; the rest chosen by the implementing agent for review. Open: a group
with an automation lane cannot be nested; the fold state of the groups in the console is not saved with the project.

## CU. The assistant is the program's second network client: one request per model turn, to the address the user set up

**Question.** Rule S made the update check the only network request the program makes. An assistant that talks to a
language model needs a request of its own, with a body that holds the user's words and parts of the song. What is the
network rule now, and what keeps it as auditable as before?

**Options.**

1. No assistant, or an assistant that only works on this computer through a process the user starts by hand.
2. An assistant that talks to a service chosen by the program.
3. An assistant that talks only to the address the user set up (a cloud with the user's own key, or a server on this
   computer), behind the same kind of trait and fake as the update check.

For the client: the `ureq` already in the program (blocking, rustls), or an asynchronous framework with its own
runtime. For streaming: the answer is read as it arrives on the assistant's worker thread, so a blocking client is
enough.

**Implications.** Option 1 leaves the feature to those who run a server and wire it up themselves; option 2 would put the
program in the middle of a service and a bill, which is not what it is for. Option 3 keeps the program a client of what
the user already has: no model ships with the program, nothing is chosen for the user, and nothing is sent until the user
has picked a provider and said yes to what it receives. A blocking `ureq` on one worker is the reasoning of rule S again:
a small tree, no runtime. The new risk is the content of the request, not its existence, so the rule has to say what
goes and has to make it visible.

**Decision.** Option 3, in `crates/ai` (`atomik-ai`), which does not depend on the application and follows the shape of
`atomik-update` and `atomik-download`:

- Rule S stays as it was for the update check. The assistant is a second client with its own rules: one POST per model
  turn (and a read of the model list) to the address the user configured, HTTPS only, except `http` to `localhost`,
  `127.0.0.1` and `::1`, which the program treats as this computer; no redirect, no cookie, a generic User-Agent
  (`atomik-rack/<version>`), a connect time of 10 s, an idle time of 60 s between bytes of the answer, an answer cap of
  8 MiB and a request cap of 4 MiB.
- The assistant is off until a provider is set up and the user has agreed, once per provider and address, to what is sent;
  until then no request is made and no thread runs.
- Everything goes through the `HttpPost` trait. The way to it is a `Transport` that writes a send-log record for every
  request (time, provider, host, model, request id, bytes each way, tokens, cost, the kinds of content, and the request
  with the key replaced by dots), including a request that is refused or fails, so nothing can be sent without a record.
  The adapters cannot be built without a `Transport`. Tests use `FakeHttp` and never reach the network.
- A key is read from a `KeyStore` when a request is built. It is never stored in a record, a setting, a project, a log, a
  crash report or the clipboard; the type that holds it prints as dots.
- The cost of a request is shown (a price table for the models whose price is published, tokens only for the others,
  nothing for a provider on this computer); it is never used to stop a request.
- Providers are presets of two adapters: Claude's own API, and the OpenAI-compatible API for OpenAI, Ollama, LM Studio, a
  llama.cpp server and any other address. None is preselected.

**Project format.** No change: the conversation, the proposals and the send log are application data, not part of the
project.

**Status.** The design was approved by the owner on 2026-12-04.

## CV. A proposal of the assistant is a trial of the song, accepted as one undo step, and the project does not change

**Question.** The AI co-producer changes the song, so what is the thing the user accepts, and how does it sit with undo,
the engine and the project file?

**Decision.** The assistant never edits the song. It writes a **proposal**: titled items, each a few ops of a small
vocabulary (`AssistOp` in `atomik-model`: a new instrument or effect of a built-in type, parameters, tempo, key, chords,
markers and sections, a note lane, clips, notes, note tools, takes, mixer settings; connect, library items, fixes and
commands are reserved and answer "not available yet"). Things are named by short aliases of the conversation (`t3`, `d12`,
`c41`, `t3.l2`, never reused) or by a `$ref` an earlier op made; an unknown alias is an error. The ops compile to the same
commands a user's edit would have been, on a copy of the song, so a refused op comes back to the model as a sentence and
the card's diff is the existing song comparison.

The song itself only changes when the user acts. **Preview** applies the compiled commands as a trial of the document, the
mechanism the patch browser uses: the song really changes, so the views show it and the engine plays it, and nothing is on
the undo stack. **Accept** commits the trial as one undo step named `Assistant` (the app keeps the proposal's title for the
step: `Assistant: <title>`, in the history list). Accepting without a preview applies and commits at once; accepting
some items applies those and what they depend on, and leaves the rest open. **Reject** keeps the proposal and it can be
opened again. Any edit of the user's, an undo or redo, a patch audition, a stretch drag or a new recording ends the preview
first: the song and the redo history are put back and the proposal stays. When the song's revision is not the one the
proposal was drafted against, the ops are compiled again against the song as it is: they still apply (the card says so and
shows the fresh diff) or the proposal is stale, with the reason. Preview and accept are refused while recording and allowed
while playing. Notes that wait for a proposal (from a generator) are held by the proposal store, and generated material goes
on a new note lane named `AI: <part>` or a take over the clip it varies.

**Format.** None. Proposals, drafts, aliases and the titles of the steps are app data. The only trace in a project is
the name of the lane an accepted proposal made, which the user can rename. The model gains one method
(`Document::commit_trial_as`, a trial committed under a name of its own); nothing about how a project is written or read
moved.

**Rejected.** Making `Command` serialisable and letting the model send commands (a wire format that would have to stay
stable, with every internal change); applying a proposal to the song and undoing it on reject (an engine that plays the
change and then a step to unwind, and the redo history lost); a second history for the assistant's edits; an undo label that
carries the title in the model (labels are static text the interface translates, so the model names the step `Assistant` and
the app adds the title).

**Status.** Chosen by the implementing agent for review. The other lane of the same phase adds its own entry (CU); this one is CV.
Open: the Edit menu says `Undo Assistant` (the static label); the history list and `AppCore::assist_step_title` carry the
title, and a later part that builds the cards can put it in the menu.

## CW. The assistant's keys are in the system's key store, its agreements and settings in `assistant.json`, and a send to a host that was not agreed to is refused at the transport

**Question.** Item CU said a key is never written to a setting, a project, a log or the clipboard, and that the user agrees
once per provider and address. Where does a key live, where are the agreement and the settings kept, and what makes
"no request without an agreement" more than a promise of the code that builds the request?

**Options.**

1. Keys in the settings file (simple, and exactly what the rule forbids), or in a file of the program's own, encrypted
   with a secret kept beside it.
2. The operating system's credential store (Credential Manager, the Keychain, the Secret Service), through
   `keyring-core` and one store crate per system, with an in-memory store where there is none.
3. A prompt for the key on every start.

For the settings: a block in `settings.json` or `workflow.json`, or a file of their own. For the agreement: a check in
the code that builds the request, or a gate in the client that every request goes through.

**Implications.** Option 1 is a secret next to the thing that unlocks it. Option 3 is safe and tiresome enough that people
paste the key into a note. Option 2 is what each system offers for this; its cost is a dependency per system, and on
Linux the pure-Rust Secret Service client (`zbus-secret-service-keyring-store`, about 64 crates) fails the advisory check
today because `zbus`, `zvariant`, `zvariant_derive` and `zbus_names` are marked unmaintained, with no upgrade available
to `secret-service` 5. The libdbus variant is not an option (a C library, the kind of build rule the program avoids). A
file of its own for the assistant keeps the other two files and their goldens as they are, and holds the one list the
assistant needs (the providers, the agreements, the prices the user set, the retention) in one place. A gate in the
client makes "nothing is sent to a host that was not agreed to" true of every request the program can make, including
the ones written later.

**Decision.**

- Keys go to the system's credential store, as an entry of the service `atomik-rack` whose account is `provider:<id>`:
  Credential Manager on Windows, the Keychain on macOS. Where there is no store (Linux, until the advisory is
  resolved or a reviewed ignore is added) the keys are held in memory for the run, and Settings > Assistant says so.
  The key field is write-only (it shows dots once a key is stored; there is no copy, and cut and copy are ignored in
  the field), and a provider that is removed takes its key with it.
- The assistant's settings are `assistant.json` next to `settings.json`: the switch, the provider in use, the providers
  (kind, name, address, model), the agreements (provider and host), the prices the user set, anonymised names, working
  while the song plays, the chat history mode and the send log's retention. Loading is lenient and saving atomic, like the
  other preference files. The key is not in it, and a test scans every file the assistant writes for a fake key.
- The agreement is one entry per provider and host. Changing the address of a provider to another host makes the old
  entry stop applying, and the question is asked again. Yes is stored, No leaves the assistant off. The Settings
  dialog cannot add an agreement (only the question can), and an agreement can be taken back there.
- Every request goes through a `ConsentGate` over the HTTP client: a request to a host that is not in the agreements is
  refused before it is made, and the refusal is written to the send log like any other request.
- The send log is a file of JSON lines in the data folder (`assistant-send-log.jsonl`), trimmed to the days and the
  megabytes the user sets (30 and 50 by default), oldest first. The cost totals of the run and of the month
  (`assistant-cost.json`) are kept beside it. Nothing caps the cost.

**Project format.** No change.

**Status.** Chosen by the implementing agent for review. The owner chose (2026-12-04) to wait: Linux keeps keys for this
run only until `secret-service` moves to `zbus` 6; no advisory is ignored.

## CX. What the assistant's model reads and calls: one summary, a closed set of tools, and limits in the tool layer

**Question.** The assistant's model has to see the song and ask for things without ever being able to do more than draft
proposals, whatever the text it reads says. Where is that line drawn, and what does the model see?

**Decision.** *Song summary.* A compact line format built from the document and the conversation's aliases (`song_summary`,
`app/src/assist/summary.rs`): the song line (tempo, meter, key, end, revision), sections, markers, chords, one line per track
(its alias, name, instrument, effects, clips with their alias, start bar and length) and the mixer, then what is selected.
Notes are never in it. It is cached per `Document::revision` and kept under about 3000 tokens (bytes / 4): a song whose
full text is longer collapses each track to one line, and a still longer one lists the first tracks and counts the rest
(`song_summary` with `tracks` reads the others in full). Text the user typed (track, device, clip, lane, section, marker
and plugin names) appears only in quoted fields, with control and direction characters dropped, `\` and `"` escaped and a
cap of 40 characters (200 for a longer text); song info, file paths and plugin state never appear. An "anonymise names"
setting replaces names by `Track 3`, `Synth 2`, `Clip 5` and keeps the role of a section or marker that is a song part
(`verse`, `drop`).

*Tools.* The registry (`app/src/assist/tools/`) is the only way in. A tool is a name, a description, a JSON Schema with
`additionalProperties: false` (plain `serde_json::Value`, so the provider layer maps it without this crate depending on
it), a handler and a kind (cheap read, analysis, proposal). Every call is counted, parsed (truncated or invalid JSON is an
error result), refused if any string looks like a path or an address, validated against the schema, then run; the
handlers check aliases against the conversation's map. The AI-1 tools are `song_summary`, `get_notes`, `get_device`,
`find_params`, `device_types`, `selection`, `propose` and `revise_proposal`; generators, analyses, the library and the
manual come in later phases. No tool changes the song: `propose` and `revise_proposal` only write proposals, and the
user's accept is what applies one. `get_notes` gives song positions as `bar.beat.16th key len16 vel` (bars, beats and
sixteenths from 1, middle C is `C4`) and says that the ops' `start` and `len` are quarter-note beats from the start of the
clip; the conversion is one function with a round-trip test.

*Limits.* Per request, settable (`RequestLimits`): 30 tool calls (every call counts, a nonsense one too), 8 analyses, 5
proposals, 200 ops and 4000 notes in a proposal, 5 minutes, and per project one request at a time and 6 starts a minute.
The store keeps its hard caps, so a limit above them is brought down. A proposal counts when it is drafted; revising one
(`revise_proposal`, only an open proposal of the same request with nothing applied) is a tool call but not a new proposal.
There is no cost limit: money is shown to the user, never used to stop a request. The limits read no clock: the caller
passes the time in milliseconds.

**Rejected.** Putting the rules in the system prompt (a hijacked model ignores it; the tool layer cannot be talked out of
them); a path check only on fields named like paths (a path can hide in a name or a summary); giving the model the whole
document as JSON (tokens, and every typed name unquoted); tokenising with a real tokenizer (bytes / 4 is the estimate the
design uses and no provider is needed to measure it).

**Status.** Chosen by the implementing agent for review. Open: the summary lists a clip by bar, so a clip that starts off a
bar line is shown as `9.3+2`; the settings for the limits and for anonymising names have no pane yet (the app core holds
them); the focused pane in `selection` is told to the core by the shell, which does not do it yet.

## CY. The assistant's generators are the program's own engines run on a copy, and a part lands where it cannot cost the user anything

**Question.** The assistant should not invent long note lists: it should use the program's own drum generator, chord
generator and note tools. Which engines, how are they driven, and where does what they make go in the song?

**Decision.** *Engines.* `gen_drums` plays the drum generator's rules offline (`atomik_devices::drum_generator::render_hits`:
`generate_pattern` writes the rhythm from the style, density and seed, then the device's own `hit_velocity` rules play it
bar by bar with variation, ghost notes, fills, accent and swing), so a draft is what the device would play with those
settings and there is one drum algorithm. `gen_chords` is `progression::generate` voiced with `progression::voice` (the
chord wheel's code), and returns the chord symbols (written the way `write_chords` reads them back, a property test over
every mood and key) next to the voiced notes. `note_tool` compiles the same `note_tool` op a proposal would on a scratch
copy of the document and reads the clip back; transpose in scale, which the editors have no op for, moves notes by scale
degrees in the tool itself. `theory` answers from `atomik_core::theory`, `progression` and `key_detect`. None of them
changes the song: each returns a **draft** held by the proposal store (`draft:gN`), and only `propose` places it, so a
generator costs no proposal and is counted as a cheap read.

*Determinism.* Every generator is a pure function of its arguments and a seed (the default seed is 1): the same call gives
the same notes on every machine. Each call is a new draft id; the notes of a draft are quarter-note beats from the start of
its clip, as every op reads them.

*Landing* (the design's rule, with what the AI-1 compiler already does): a part for an existing track goes on a new note lane
named `AI: <part>` (`add_note_lane` then `add_clip` with the draft); a part about an existing clip goes in as a take
(`add_take`): the take plays over the clip and the original stays in the take group under it, one pick away; a part for a
track that does not exist yet starts with `create_instrument` (built-in instruments only) and uses a new lane of that
track. No compiler change was needed. The system prompt tells the model the order (intent, generator, optional note
edits, propose) and not to hand-write long note lists when a generator fits.

**Rejected.** A second drum algorithm inside the assistant (two rhythms that drift apart); running the generators through
the audio engine to read back notes (slow, and nothing needs a real render); letting a generator write straight into the
song (the model could change the song without a card).

**Status.** Chosen by the implementing agent for review. Open for the owner: "the original keeps playing" in the design can be
read two ways; this build plays the variation over the original, because the user asked to hear a variation, and the
original is one comp choice away in the take group. Drum drafts are written for 4/4 bars (the generator's templates are).

## CZ. Bassline and melody generators are pure seeded code in `atomik_core::linegen`, and the tools only draft

**Question.** The assistant should be able to write a bassline and a melody that are musical without trusting the model to
pick every note. Where does the music live, what makes it musical, and how is a result kept steady and reproducible?

**Decision.** *Where.* `atomik_core::linegen` (next to `theory` and `progression`): `bassline` and `melody` are pure
functions of a chord timeline, options and a seed; no clips, no UI, no clock. Positions are integer sixteenth notes, the
random numbers are splitmix64, and nothing uses a function of floating point that differs between platforms, so the same
inputs give the same notes everywhere. The tools `gen_bassline` and `gen_melody` (`app/src/assist/tools/lines.rs`, a
cheap-read kind) only turn the song into that input (the chord lane, a clip's chords read with the chord detection of the
MIDI import, chords given as symbols, the kick of a drum clip: key 35 or 36, else the clip's lowest key, the key of the
song, the bars) and keep the result as a draft (`draft:gN`, the same store `assist_add_draft` fills); only `propose`
places it, with an `add_clip` on a new `AI:` lane. A call writes at most 128 bars and the proposal cap of 4000 notes
applies. The bar length for the grid is the one of the first bar of the range.

*Seeds.* One seed (default 1) for the whole line. What exists at a given density is picked by a per-position hash that
does not depend on the density, so raising the density only adds notes (a test over random seeds checks the count never
goes down); the pitches use a stream seeded per chord (bass) or per repetition (melody).

*Bass, musical by construction.* The first note of every chord is its root (its slash bass for a slash chord), for every
pattern. A note ends at the next onset or at the end of its chord: nothing crosses a change, and a gap between chords is
a rest. Notes are inside the range (at least an octave wide, so every root exists in it); a chord with no tone in the
range is a rest. Walking plays chord tones by step on the beats, passing notes a semitone from the next beat at higher
densities, and its last note of a chord is a semitone from the next chord's root. Syncopated plays offbeats and an
anticipation just before a change that already plays the next root. Follow-kick plays on the kick and on chord changes.

*Melody, musical by construction.* Pitches are indices into the scale's keys in the range, so every note is in the scale and
in the range. A motif of one to four bars (rhythm and moves in scale degrees: mostly steps, some repeats, a few leaps)
repeats through each four-bar phrase and through the phrases, each repetition placed by the contour and varied (a note
dropped, the last move changed). Then: leaps are capped at a fifth and a leap of a third or more is followed by a step back
the other way; the last note of each phrase goes to the tonic, third or fifth of the scale (a chord tone of the chord
under it when it has one; only the tonic for the last phrase); a note on a strong beat goes to the nearest tone of the
chord under it with the probability `chord_tone_weight` (first beat of a bar) or 60% of it (other beats).

**Rejected.** Letting the model write the notes (unmusical, costly, not reproducible); a random walk with a post-filter to
the scale (leaps and ranges break); one density threshold shared by the pulse and a random thinning (the count would
not be monotone in the density); trigonometric contours (last-digit differences between platforms); a separate draft store
for the generators (the store the drafts already use does the job).

**Project format.** No change.

**Status.** Chosen by the implementing agent for review. Open for the owner: the default ranges (bass E1-E3, melody
C4-C6), the default density 0.5 and the phrase length of four bars; whether the generators should later get a player or
menu entry of their own; a variable meter inside the bars uses the first bar's length.

## DA. The assistant explains the program from its own text, cites the manual as links, and still answers from it without a provider

**Question.** The assistant is asked how the program works as often as it is asked to change a song. Where does it get its
answers, how does the user check them, and what happens when no model is available?

**Decision.** *Grounding.* Four read tools (`app/src/assist/tools/explain.rs`, logic in `app/src/assist/teach.rs`) answer from
the program's own text and nothing else: `manual_search` (a question in, ranked sections out, each with its heading, anchor,
document and a line of text), `manual_section` (one section by its anchor, capped at 6000 characters, with the headings
inside it when it is cut), `device_help` (the about line and that device's part of `docs/DEVICES.md`, which is cut into
sections once and never sent whole: without a query the opening text and the list of sections, with one the sections that
mention it, each capped) and `control_help` (the entry of `controls.json`, or a parameter's range and unit and its device's
about line). The search reduces a plain question to its keywords (filler words of both languages dropped, a plural mark
stripped) and ranks the sections that have all of them first, then the ones that have the most; the manual's own
search needs every word in one block, which a sentence never satisfies. The tools answer in the language of the request:
`lang`, else the interface language that every user turn carries (`INTERFACE LANGUAGE en|fr`, set into the app core for the
tools). Manual text and help text are data like every tool result.

*Citations.* An answer cites a section as `[Manual: <heading>]` (`[Manuel : <heading>]` is read too). The program splits the
marks out of the answer and checks each against the manual of the interface language, then the other one, by heading or by
anchor; the anchors of the French manual are the English ones, so either resolves. A section that exists becomes a link shown
under the answer that opens the built-in manual there, and stays in its sentence as the words `Manual: <title>` (a mark alone
on its line is dropped, the link carries it); a section that does not exist is plain text, never a link. The system prompt
asks for this, forbids answering such questions from memory, and says to report that no section was found rather than invent
one.

*Context.* "What does this do?" needs `selection`, which now also carries the pane the user came from (the pane that had the
keyboard before the assistant's) and, in Help Mode, the id of the control the pointer last explained (the assistant's own
controls are left out, since the pointer is on its way to them).

*No provider.* While the assistant is On but cannot send (a setup with no provider is Off, so this is a provider the user has not agreed to yet), the composer of the pane is a
manual search: what is typed is answered from the manual's search as the same cited links, written into the conversation by
the program, and nothing is sent. Off has no pane and so no search box.

**Rejected.** Sending the manual, or the device reference (550 KB), with the request (cost, and the model would summarise
instead of looking); a retrieval index or embeddings (a second system to ship and keep in step with a manual the program
already searches); letting the model write links (a link is made only by the program, from a section that exists); a
separate "Explain" entry on the Help Mode panel for the Off state (Off runs nothing by design, and the pane's not-set-up
state is the natural place).

**Status.** Chosen by the implementing agent for review. Open: the reference for devices is English only (the manual is
translated, `DEVICES.md` is not); the link is shown under the answer, not inside the sentence, because the pane draws wrapped
plain text.
## DB. `gen_arp` plays the app's Arpeggiator on a scratch copy of the song instead of re-implementing it

**Question.** The assistant should be able to draft an arpeggio. The arpeggiator is a device that runs on the audio thread
(held keys or the chord lane in, a tempo-synced figure out); there is no pure function of it as there was for the drum
generator's rules. How does a draft come from it without a second arpeggiator?

**Decision.** `gen_arp` builds a scratch document in the tool (one built-in instrument, an `atomik.arpeggiator` player above
it, the app's registry), sets the arpeggiator's own parameters from the arguments (`mode`, `rate`, `octaves`, `gate`,
`swing`, `random.seed`, the 16 `step.N` with `pattern.on`, `chord.octave`), and renders the notes the instrument receives
with `render_player_notes`, the Send Players to Track path. Chords (the song's chord lane over a bar range, or chord symbols)
go to the scratch chord lane and the arpeggiator reads them with its `song chord` source and `gate.keys` off; a clip's notes
become a clip on the scratch track and the arpeggiator arpeggiates the keys it holds. The tool's argument names are the
device's (`order` is Mode, `rate` Rate with the device's own `1/16T` spellings, `seed` Random seed 0 to 999), and the step
pattern is a string (`x` on, `.` rest, `-` tie, `A` accent) repeated to the device's 16 steps. The song is never touched; the
result is a draft the existing landing places. The scratch tempo is the fastest one, because the notes are in ticks and the
render only has to be short; the draft is cut at its last bar.

**Why.** One arpeggiator: what the assistant drafts is what the device plays, including its odd rules (ties, repeats,
the chord order), and a later change to the device moves the tool with it. The cost is an offline render of the scratch
song, so a draft is at most 16 bars and a call takes a moment in a debug build.

**Players.** The other note players that render this way are the drum generator (already `gen_drums`, through its pure
rules), the step sequencer, the chord wheel and Key & Chord; the sequencer and the chord wheel carry pattern data the model
has no way to name, so no `gen_player` tool was added.

**Status.** Chosen by the implementing agent for review. Open for the owner: whether a clip source should also offer the
chord lane's chord at each step (today it arpeggiates the keys the clip holds).

## DC. The assistant routes with six small ops over the app's own commands; a disconnect is destructive when the cable was the song's

**Question.** The `connect` and `disconnect` ops were reserved. What routing vocabulary does the assistant get, how does it
name sockets without device keys, and when is a cut destructive?

**Decision.** Six ops, each compiled to the commands a user's own patching and mixing run, so the validation is theirs:
`connect {from, to}` and `disconnect {to, from?}` (`Command::Connect` and `Disconnect`; a socket is `{device, port}`, the
device an alias, a `$ref` or `interface`, the port the key `get_device` lists, which now has a `ports:` block with the cable
on each); `create_bus {name, tracks?, ref?}` (`CreateBus` or `RouteToNewBus`); `route_to_bus {strip, bus}` (`SetOutput`, `bus`
an alias, a `$ref` or `master`); `add_return {type_id, name?, ref?}` (`CreateEffect` aimed at the master, which takes the first
free send return); and `sidechain {effect, source, pre_fader?}`. Sends stay in `set_mix`: the send names its return either by
`slot` (as before) or by `to`, the alias or `$ref` of the effect on it, so "a new reverb bus" is `add_return` then `set_mix`
with `to`. `sidechain` cables the source strip's `out_l/r` (or `parallel_out_l/r` before the fader) to the effect's
`sc_in_l/r` and turns its `sc_enable` on when it has one; it works on any effect with those sockets, so "the bass compressor"
is the user's own compressor, not a new "Duck from" device (the quick sidechain command still makes that one). A refusal is
rewritten so the device keys the model never sees do not leak: sockets read `d12.main_l`.

**Destructive.** `disconnect` cuts what the song had, so it is destructive, except that a cable an earlier `connect` or
`sidechain` of the same compile made is the proposal's own. The compiler tracks the cables it made; the card items use the
same rule over the ops of one item (`any_destructive`), which is the conservative choice across items (a cut in a later item
of a cable an earlier item made is marked). A summing input (a bus input) fed by several cables is refused rather than
emptied: `route_to_bus` is the way to move a strip. Nothing about a bus, a return or a send removes anything.

**Why.** Aliases only: the compiler is the one place that turns them into keys, and a sentence with a key in it teaches the
model a name it cannot use. The smallest vocabulary that covers the brief: buses, sends and sidechains are the three things a
producer asks for in words, and generic cables cover the rest. No new project format: everything is cables, params and the
console lists the song already stores.

**Status.** Chosen by the implementing agent for review. Open for the owner: whether `connect` may also touch the Audio I/O
pairs (it can now, through `interface`, as patching by hand can), and whether a cut in a later item should count as the
proposal's own.

## DD. The assistant reads the library by ids and places built-in one-device patches and note clips, nothing else yet

**Question.** The user's library (and the factory content) holds patches, containers, note clips and audio loops. What
may the assistant see of it, and what may a proposal place?

**Decision.** `library_items` lists the user's library folder and the factory folder by section (patches, containers,
clips), query, tag, favourite and category, with ids `lib1`, `lib2`, ... that stay the same for one path through the
conversation; no path is ever in a tool result and no tool takes one. `load_library_item` places only (1) a patch of
one built-in device, onto a device of the song (it replaces that device's sound) or as a new instrument or effect, and
(2) a note clip on a note lane at a bar, both compiled to the same commands as a drop from the browser. Containers,
patches of several devices, plug-in presets and audio loops are listed with the reason they cannot be placed, and
refused with a sentence. The item file is read again when the proposal compiles, so an item that moved or changed is a
sentence or a stale card, never a silent change. Loading a patch onto a device that was in the song before the proposal
is **destructive** (red on the card, listed first); onto a device the same proposal creates it is not.

**Why.** A patch or a clip compiles on a copy of the song like any edit, so it can be previewed and undone in one step.
Importing audio runs on a worker (bundle, engine load) and cannot be prepared on a copy, so placing an audio loop needs
its own pre-import step before the proposal is drafted; until then the assistant tells the user to drag it in.
Replacing a sound the user set up is the kind of change the card should make impossible to miss.

**Status.** The owner chose (2026-12-06): keep audio loops out for now and add them later as their own item; mark a
patch replacing a song device as destructive. Open: containers and patches of several devices.

## DE. `run_command` runs only a short, reviewed list of undoable edits, on things the op names

**Question.** A proposal could drive the program the way a person does: the command registry has hundreds of ids (the
palette and the keymap). Which of them may the assistant run, and on what?

**Decision.** The op is `{"op": "run_command", "id": <registry id>, "args": {...}}` and only the ids of one reviewed
constant, `atomik_model::assist_commands::ALLOWED`, compile; every other id, in the registry or not, is refused with a
sentence that lists the allowed ones. A command is on the list only if it (1) is an edit of the song that one undo step
takes back, (2) needs no file, no dialog, no network, no window, no audio analysis and no live state, and (3) acts on
what `args` names (clips, tracks or a lane by alias or `$ref`, a bar, a colour), never on the user's selection or the
playhead. Today that is `sequencer.join`, `reverse_clips`, `split_at_playhead`, `extend_to_next_clip`,
`extend_to_previous_clip`, `toggle_mute` (with an explicit `muted`), `toggle_lane_mute`, `clip_color`, `lane_color`,
`track_color` and `track_tool` (the menu's transpose, legato and velocity tools, and quantize with an explicit grid).
Each entry says which alias kind it takes and which arguments, a command refuses arguments it does not list, and each
compiles to the same commands the pane sends. The list sits in the model crate, next to the compiler that needs it; the
app's tests hold it to the registry (every id exists, its choices are the command's own, the colours are the menus'),
to undo (every entry is one undo step that restores the song) and to the rest (every other registry id is refused).
The `propose` description lists the ids with their arguments, written from the same constant.

**Left out, and why.** Files (open, save, export, import, collect), settings, windows and views, transport, recording
and the metronome, plug-in scanning and the plug-in manager, undo and redo, and anything that opens a dialog: they are
the user's, not edits of the song. Normalise, strip silence, warp and the audio-gain commands: they read audio, so
their result is not a pure function of the document. Consolidate, bounce and freeze: they render and write audio.
Chop and nudge: they use the live meter and snap, not named values. Delete outside events, insert and remove bars:
they take material away across the song; the destructive ops (`delete_clip`, `write_notes` replace) already say so on
the card. The piano roll's note commands (join notes, strum): they act on a note selection the op cannot name.

**Why.** The registry is the program's whole surface, and most of it is not an edit. A small list the owner can read in
one sitting is a boundary a hijacked model cannot talk its way past, and one place to extend when a command proves
itself. Naming the things in the op keeps a proposal checkable on a copy and valid later, when the selection has moved.

**Status.** Chosen by the implementing agent for review. Open for the owner: whether to add `sequencer.chop_clips`
(needs the bar length at each clip, which the compiler has), the audio-gain and fade commands (pure edits of a clip's
settings), and a `ref` for more commands that make clips.
## DF. The assistant edits bars with the app's own time edits and range copy; copies carry clips only

**Question.** What arrangement vocabulary does the assistant get, which of the app's edits does each op use, and what does a
copy of a range carry?

**Decision.** Five ops over bars (1-based, `to_bar` included): `insert_bars {at_bar, count}` and `delete_bars {from_bar,
to_bar}` are `InsertTime` and `RemoveTime`, the Insert Bars and Remove Bars at Locators of the Edit menu, so the whole
arrangement moves (clips, takes, markers, sections, tempo and meter changes, loop, song end), a clip that straddles the point
is split there, a frozen track refuses, and the "nothing after the point" refusal reaches the model as it is. `copy_range
{from_bar, to_bar, at_bar, tracks?}` is the app's copy of a time selection (`ClipSnapshot::capture_ranges` over every lane of
the chosen tracks, all tracks when none is named) and `PasteClips` at the bar: a clip that crosses an edge gives the part
inside, the originals stay, and a copy onto occupied bars stacks, as a paste does. `move_range` is the same capture, then
`CutOut` (the razor cut: a clip that crosses an edge is split and the outside parts stay), then the paste. `duplicate_section
{section, at_bar?, name?, tracks?}` is `copy_range` of the section's span (to its end when no bar is given) and a new section.

**What a copy carries.** The app's range copy carries clips, automation clips included; it does not carry the chord lane,
markers, sections or tempo and meter changes, so `copy_range`, `move_range` and `duplicate_section` do not either (the
assistant is told to write chords, markers, sections and tempo with the ops for them). Two things are added to `duplicate_section` alone (owner answer 1, below): the chords of the section's span, and the section
marker of the copy (named like the original followed by ` 2`, or by `name`), since a duplicated section that is
not a section would not be one. Insert and delete bars are always for the whole arrangement, as in the app; only the range
ops take `tracks`.

**Destructive.** `delete_bars` only: it removes what played in the bars. A move loses nothing, and a copy never removes what
is under it.

**Status.** Owner answers (2026-12-06): (1) `duplicate_section` also copies the chords of the section's span to the copy:
chords overlapping the span are cut to it, shifted to the new place and written into the gaps of the chord lane (the
`merge` rule of `write_chords`, so chords already there stay); markers are not copied and tempo and meter changes are not.
It stays on `duplicate_section` only: `copy_range` and `move_range` copy an arbitrary slice of selected tracks, and the
chord lane belongs to the song, not to a track, so they stay clips only. (2) A copy onto occupied bars keeps the app's
rule: it stacks, no change.
## DG. A beat from one sentence is one proposal the prompt asks for, made of items that each stand on their own

**Question.** How does the assistant build a whole beat or section from one sentence, without a new tool or op, and how
does a card of ten or more parts stay readable and safe to accept in part?

**Decision.** Nothing new is added to the tools or the ops: a fixed block of the system prompt (`BUILD_RULES`, next to
the rules for the library, routing and the arrangement) tells the model to read the song first, plan the parts (tempo and
key, tracks with a built-in instrument or a library patch, generated parts, a bus or a return with the sends, a
sidechain, sections and a basic arrangement), generate every part before it proposes, and make ONE proposal with one item
per part. The proposal check already compiles every item with only the items it names in `depends_on`, so the rule that
makes a card safe to take apart is the model's to keep: an item that uses a `$ref` another item makes, or that needs a
track to exist (a send return, a bus, `insert_bars`, `copy_range`), lists the items that provide it. A request keeps the
limits it had (5 proposals, 200 ops, 4000 notes); when a wish is bigger the model builds the core and says what it left
out. Two things changed because a beat made them visible. (1) The "What changes" lines now include the song key and the
chord lane (`~ Key: none -> A minor`, `~ Chords: 0 -> 4`): a beat sets both, and the card showed neither. (2) The chips
under a card (what it touches) are only for things already in the song: a proposal of new tracks, clips and channels
listed a dozen names such as `channel-2` and `#7` that selected nothing.

**Why.** The ordering and the dependencies are judgment, which is what the prompt is for, and the check on the proposal
(every item with its closure, then all together) turns a wrong plan into a sentence the model can fix. A generator reads
the song as it is, not as the proposal will make it, so the prompt tells the model to pass the chords it generated to the
bassline, melody and arpeggio generators instead of leaving them to follow a chord lane that is still empty.

**Status.** Owner answers (2026-12-06), all three accepted. (1) A `set_song_end {bar}` op: the song ends with bar `bar`
(`SetSongEnd` at the start of the next bar), one undo step with the rest of the proposal, shown as the `Length` line of
"What changes"; the prompt says a requested length ends with it. (2) `gen_bassline`, `gen_melody` and `gen_arp` follow the
chord lane the newest open proposal of the same request would leave (its `write_chords` items that are not accepted yet,
compiled on a copy of the song, and the key it sets for the melody's default scale) when that proposal changes the chords,
else the song's chord lane; `chords` given explicitly still win, and each result says which chords it used (`the chords
drafted in p1`, `the song's chord lane`, `the chords you wrote`). The model drafts the chords first and adds the parts
with `revise_proposal`, so the card stays one. The notes of a `gen_chords` draft are not read as chords: they have no bar
until a proposal places them. (3) The card's "What changes" leaves out the raw cable count
(`DocDiff::without_cable_counts`, used for the assistant's proposals only); comparing two versions of a song keeps it.

## DH. The assistant's analyses run the program's own analyses on a worker over a copy of the song

**Question.** How does the assistant measure a song (Check Mix, masking, meters, the kick and bass check, the energy map,
resonances, chords from audio, a bounce) without blocking the interface, without a second pipeline, and with numbers a
model can quote and a conversation can refer back to?

**Decision.** An analysis tool is two halves: a planner that checks its arguments against the song and turns them into a
spec (aliases resolved, the range in ticks and bars), and a reporter that turns the worker's answer into compact lines
(`KEY name=value`, aliases only). The app core starts the worker (`assist_analysis_worker.rs`) on a copy of the song as
the proposals see it, with the plugin machinery built as for a freeze, through `ToolRegistry::begin`; the agent loop polls
it once a frame (`ToolRegistry::poll`), so the interface thread never waits, and ending or stopping the request cancels
what is still running. The workers run the code the Check Mix, Masking Map, kick and bass check, energy map, resonance
finder and chord detection already run, and the offline renderer of a bounce for the meters; nothing is parallel to them.
Findings get ids (`f1`, `f2`, ...) that are stable for the conversation and carry the song revision they were found on.
Details that are decisions: a range is at most 64 bars and a longer one is cut with the cap named in the result's first
line; `meters at_bar N` reads the four bars that end with bar N; `meters device` reads the audio that feeds that device;
`resonances` takes a device or a track and listens to at most 30 s; the masking score is shown from 0 to 1; chords from
audio are one per bar; PLR is true peak minus integrated loudness, PSR is the true peak of the last 3 s minus the
short-term loudness, DR is sample peak minus RMS; the tonal balance is against the Balanced target; a song with
third-party plugins is analysed with their stand-ins and a NOTE line says so.

**Why.** One code path means the assistant and the buttons agree, and a measurement of a copy cannot disturb the song, the
undo history or the audio thread. Numbers instead of audio keep the request small and private, and the stable ids let the
model name a finding and a later proposal apply its fix.

**Status.** Chosen by the implementing agent, for the owner's review.

## DI. A fix is built before it is applied, and the assistant's `apply_fix` compiles the same commands the button applies

**Question.** How does the assistant apply the fix of an analysis finding without a second implementation that could drift
from the fix button, and what is the op's shape?

**Decision.** The one-click fixes of Check Mix (trim, low-mid cut, mono, the Clipper of the peaks finding), the Masking Map's
dynamic cut and the kick and bass check each have a pure builder (`fix_batch::mixcheck_fix_batch`, `clipper_fix_batch`,
`demask_fix_batch`, `kick_bass::fix_batch`) that reads a song and a finding and returns a `FixBatch`: the commands in order and
the status-line sentence. A builder works on a scratch copy of the song (`Recorder`), applying each command there as it
makes it, because a new device's key exists only after the model has added it. The buttons apply the commands as one undo
step (the first starts it, the others join it: what they always did), so their behaviour, labels and sentences are unchanged;
a fix refused half way now puts the song back as it was. The commands are not one `Command::Batch`, because a batch cannot
hold the insert commands the fixes need. `apply_fix {finding: "f3", options?: {band?}}` replaces the last reserved op: the
compiler asks a `FindingSource` for the fix of the id on the song as the earlier ops left it, applies the commands to the
proposal's copy like any others, and so a fix the song no longer takes (a device it names is gone, a chain is full) is a
sentence for the model, and a card that waited goes stale through the existing re-compile. `options.band` is for a masking
finding only (the pair's worst band when missing). No op is reserved any more: `is_reserved` and its "not available yet"
arm are gone, and a test uses one op of every name.

**Destructive.** None of the fixes: each adds a built-in device or sets parameters of one, or sets a channel's latency
adjust. `FixPlan::destructive` exists for a fix that ever removes something; no current fix sets it.

**Plumbing for the analysis tools.** One store, one id space: the findings store of DH (`assist::Findings`) keeps, next
to each finding, what its fix needs (`FindingFixes`); `FindingFix` is `MixCheck(Fix)`, `MasterClipper {peak_db}`, `Masking
{covered, covering, pair}` or `KickBass {setup, fix}`. `Findings::add` derives it from the finding (`FindingKind::fix`:
the mix check's own fix, the Clipper for its peaks finding, the de-masking cut of a pair, the kick and bass fix and the
peaks helper), so `check_mix`, `masking` and `kick_bass` register the finding and its fix in the same call under the id
they print, and `apply_fix` reads the same table. `AppCore::assist_set_finding_fix(id, FindingFix)` seeds a fix with no
analysis behind it (tests, QA), and keeps the next id past it.

**Status.** Chosen by the implementing agent. Owner answer (2026-12-07): the master Clipper fix is true-peak safe. The Clipper
limits sample peaks and the measured true peak of its output came out about 0.05 dB above the ceiling, so the ceiling is now
1.5 dB under the loudest peak found (it was 1 dB), in the one builder both the Check Mix button and `apply_fix` use.

## DJ. `measure_proposal` renders the song twice on a worker and the answer comes later; the card keeps the numbers

**Question.** How does the model back a claim about a proposal ("the bass is quieter, it masks the kick less") with
numbers, without the interface thread rendering, without changing the song, and without a second measuring pipeline?

**Decision.** `measure_proposal {id, range: {from_bar, to_bar}, items?}` is a `ToolKind::Analysis`. Its plan only
checks the proposal; the work starts on the app core: `AppCore::assist_start_measure` compiles the chosen items (every one not yet in the song when `items` is
missing, their dependencies with them) on a copy of the song as the proposals see it, picks the strips they touch (the
channel of a touched track, a touched strip, the strip a touched device sits on; at most 8) and hands the two copies to
`measure_worker` on a thread of its own. The render is `atomik_render::measure::measure_song`: the stem pass of the
exports, so a strip is read as it sounds in the mix, and a few numbers are kept per stem while the audio is dropped.
Whether the song, the proposal or the undo history changed is a test, not a hope: the worker owns copies and the
proposal is only read. The range is cut at 180 seconds of song (two renders).

**What is measured.** Master: integrated loudness, true peak and loudness range of an export (`loudness.rs`), the
correlation and the width of the whole range, the 31 third-octave bands (the power mean of half-overlapping 16384-point
windows, summed over left and right). Touched strips: level (gated RMS), peak and the 31 bands. Masking: the score of
`atomik_dsp::masking::rank_pairs` of the two band maps of a pair, for every pair that has a touched channel in it, as 0
to 1 (the existing percentage over 100). The pair is labelled `masked<-masker` (the card and the manual say so). Third-party
plugins are replaced by the stand-ins of the project's saved layouts in both renders, so the numbers do not depend on
what is installed or on the sandbox, and the answer says how many there were. The delta computation
(`assist::measure::deltas`) is a pure function of two `Measurement`s, so a per-strip analysis of the whole song (the
`strip_stats` of the analysis tools) can feed it later; until that lands the masking scores are the existing per-pair ones.

**The answer comes later.** `measure_proposal` is an analysis tool like those of DH (`Tool::analysis`, a plan and a
report): `ToolRegistry::begin` gives `Begun::Pending`, the agent polls it once a frame with `ToolRegistry::poll`, and
`ToolRegistry::call` still blocks for the tests and the QA tools. Its spec (`Spec::Measure`) makes the app core start
`measure_worker` instead of the analysis worker, and the run is kept with the others (`AnalysisRuns`), so it counts
against the 8 analyses of a request and ending the request or Stop stops it with them. (The first cut had a second
mechanism of its own, a pending ticket on `ToolResult` answered through the background poll; it was folded into this one
when the two lanes met, so there is one way for a slow tool to answer later.) At most two measurements run at
once. The numbers also go on the proposal (`ProposalEntry::measured`, app data): the card shows "bars 25-40", the
master's loudness, peak and width when they moved, the level of the touched strips and the masking pairs, as short lines in
the language of the interface. A revision of the proposal, or a rebase onto a song that changed, drops them: nothing is shown
on numbers that no longer hold.

**Not done: the A/B audition.** The audition player plays a span of an asset already in the engine's pool. Playing a
loudness-matched before and after through it would need the rendered audio kept, added to the pool, matched in loudness
and a card toggle with its own action, help and golden. That is more than a few lines, so the card shows the numbers and
the existing trial preview (Preview, End preview) is the A/B by ear.

## DK. Audio goes to the assistant only when the user switches it on for one request, and the user sees what goes first

**Question.** How does the assistant hear the song without audio ever leaving by default or by habit?

**Decision.** "Include audio" in the composer is off for every new message and goes back off after a send, a cancel, a
failure and a project change; there is no setting that keeps it on. With it on, Send renders the range on a worker and
shows what will go (`Audio: master, bars 25-40, 3.1 MB`); nothing is sent until the user presses Send again, and Cancel
puts the message back in the box. A provider with audio input gets a 16 kHz mono 16-bit WAV (audio is assumed only for
model ids containing "audio" or "omni", because the connection probe cannot detect it); a provider with picture input
only (Claude) gets a 512x256 log-frequency spectrogram PNG of the same render; a provider with both gets audio; one with
neither leaves the box disabled with the reason. The range is at most 30 s: the loop while the loop chip is on, else the
time selected on the arrangement, else the song from the playhead bar. It is the strips selected in the mixer, else the
master. Plug-ins that are not installed render as their stand-ins. The request cap is 20 MiB only for a request that
carries an attachment, 4 MiB otherwise. The attachment rides every model turn of that one request and is stripped from
the stored conversation afterwards, so the next request carries none. The send log records the kind, size and bars
(`audio 3.1 MB bars 25-40`) and its viewer never shows the bytes.

**Why.** Audio is the most sensitive thing the assistant can send, so the user decides per request and sees the range, the
strips and the size before it goes. Keeping it out of the stored conversation stops it riding along later.

**Status.** The owner chose "audio per request only, never sticky" (2026-12-03); the rest was chosen by the implementing
agent for review.

## DL. Per-strip stats and the masking matrix come out of the stem render Check Mix already does

**Question.** How does the assistant get each strip's spectrum, crest factor, stereo width and correlation and low end lost
in mono, and a summary of which tracks cover each other, without a new pipeline and within the size of a song summary?

**Decision.** `dsp::mixcheck::measure` reads two more things from the same pass (the mean squares and mean product of the
two channels, `Stereo`, from which the correlation and the width are the phase meter's definitions over the whole range,
and the crest factor, peak over the level of the blocks that are not silent). The render crate's mix check render is split
once (`render_check_with`) so the per-strip stats can ask for the master stem's loudness in the same pass; Check Mix itself
is unchanged and does not pay for it. `strip_stats` (`range`, `tracks`, `top`) is an analysis tool in its own file: a
`MIX` line for the master, one `STRIP` line per track and FX return, `MASK` lines from the worst pairs of
`rank_pairs` over the channels' band maps (the Masking Map's own ranking), in the numbers and format of the design.
Choices: (1) the bands are the 27 third-octave bands the Masking Map reads (40 Hz to 16 kHz), which the same pass already
has, not the 31 of the spectrum meter (which would need a second analysis of every stem); the `meters` tool keeps the 31
for the master; bands are dB against the master's mean in the same band, and a band the strip has no content in is left
out. (2) `lowmono` is signed like the design's example: the dB a mono playback does to the low end, negative when it
loses. (3) The result is capped at the summary's budget (3000 tokens, bytes / 4): with many strips the bands thin to
octaves, then the quietest strips are left out and a NOTE says how many; the cap is named in the tool's description. (4)
Names never appear, only aliases (a return carries the alias of its effect and the word `return`). (5) MASK lines carry no
finding id; the model calls `masking` for a pair it wants to fix. `tracks` limits the strips to those tracks and the pairs
to those that involve one of them.

**Why.** One render of the stems gives all of it and keeps Check Mix, the Masking Map and the assistant on the same
numbers; a model asked "why is my low end muddy?" needs who is heavy in which band and who sits on whom, in one result.

**Status.** Chosen by the implementing agent, for the owner's review; the 27 against the 31 bands is the owner's to change.

## DM. A mix question has one fixed order, and the reply may only quote what was measured

**Question.** How does the assistant answer "my mix is muddy" or "make the drop louder without clipping" end to end, without a
new tool, a second prompt or a claim the numbers do not back?

**Decision.** No new code path: the analysis, fix and measure rule blocks of the one fixed system prompt (DH, DI, DJ) gain
the order of a mix question. Analyse with the fewest tools that answer it (within the 8 a request), explain in plain words
with the numbers, propose moves on built-in devices only, one item for each (`apply_fix` for a finding that has a fix; else
`add_device` and `set_param` on `atomik.eq` bands, a compressor, the Stereo Tool, Saturation, the Gain Tool, the master's
Gain Tool and Clipper for loudness; `set_mix` for faders, pans and sends), then `measure_proposal` over the bars asked about,
and report the measured before and after. A reply never claims an improvement that was not measured; a measurement that
shows no change or something worse is said and the proposal revised. Three golden scripts (muddy, louder without
clipping, kick and bass) run the whole thing on the headless core. Each checks that the model was given the numbers the
card shows, that the reply quotes them, that nothing changes before Accept, that Accept is one undo step and undo restores
the document exactly. Choices: (1) the measured lines are compared with a tolerance (0.5 on levels, 0.05 on scores and
widths) like the render goldens, because renders move a little between platforms; (2) "the master chain's loudness target"
is met with a Gain Tool and the Clipper fix on the master: the Loudness Meter's target only reads, it does not change the
sound; (3) in the louder script the peaks finding with its Clipper fix is seeded (`assist_set_finding_fix`), because the
test song's peaks are low until the gain is added.

**Why.** One prompt text keeps the cache and the other lanes' merges plain; making the reply quote the measurement is
what lets the user trust a number on the card.

**Status.** Chosen by the implementing agent, for the owner's review.

## DN. An inline ask is a normal request with a resolved target, a fixed template and an anchor

**Question.** How does a click on the song ("make a variation of this clip", "darker", "fill this gap") reach the assistant
without a second request path, a raw key in the model's hands or a rule the code cannot keep?

**Decision.** The click is resolved at once to aliases and bars (`InlineTarget` to `ResolvedTarget`: a clip, clips, a track, a
device, notes between two beats, a range of bars on a track, the whole arrangement) and refused with a sentence when the thing
is gone. The ask is one of six presets or the user's own line; each preset is a short fixed template with the target in
the summary's alias form, plus context lines (`INLINE ASK`, `INLINE TARGET`) that ride in the same turn. The request starts in
the shell, in the agent loop, like a message of the pane: the same consent, provider, gate, limits and send log.
`AppCore::assist_inline` only builds the `InlineRequest` (nothing starts, the song does not change) and
`AssistAgent::start` returns the request id; the core then remembers the ask, target and anchor, and every proposal the
request drafts carries them (`ProposalEntry.inline`). Which presets are offered depends on the song (`which_presets`):
a note clip or several: variation, tighten, darker, brighter, explain; notes: variation, tighten, explain; an audio clip:
tighten, darker, brighter, explain; an automation clip or a range that holds clips: explain; a track, a device or the
arrangement: darker, brighter, explain; an empty range: fill gap, explain; a mixed selection offers what every member
takes. An inline request drops the pane's selection chip and time range, because the target says what is meant. "Fill
stays inside the range" and "tighten keeps the notes" are rules of the prompt, covered by scripted tests, not checked by
code. Explain is read-only: the registry offers only the read and explain tools to such a request.

**Why.** One path means one set of guarantees (consent, limits, nothing applied before Accept); aliases and bars keep raw
keys out of the model's hands; fixed templates are testable and translatable by the prompt, not by the user's mood.

**Status.** Chosen by the implementing agent, for the owner's review.

## DP. The compact card reads the conversation, its buttons are the pane's, and the menu entry is decided when the menu opens

**Question.** Where does the result of an inline ask appear, and how is it kept the same as the pane's card without two
copies of the state?

**Decision.** The compact card holds no copy of the answer or the proposal: each frame (only when the conversation, the cards
or the busy flag changed) it reads the part of the agent's conversation that belongs to its request, the streamed answer with
its manual links, the first proposal card and how the request ended, and shows a short form. Its Preview, Accept, Reject,
Reopen and Ask again are the pane's own `AssistantAction`s, handed to the same app core code (`assistant_card_action`), so
there is one implementation and one set of states; Stop and the manual links go through the same queue the pane's do. The
card works with the pane closed; the x only closes the card; **Open in pane** shows the pane at the end of the conversation
and lets the card go. The "Ask Assistant" rows are added when a menu opens: not at all while the assistant is off, a
submenu of `which_presets` plus Custom... when it is ready, one entry that opens Settings > Assistant (or the question before
sending) when it is on but cannot send yet. The target is resolved from the views' selection when the menu opens (a click
selects what it points at, as every menu of the song does) and kept with the click's point; the row that runs gets it back.
The click's point is the anchor, in points of its window (the rack's in rack points, as its menu gives them). An empty stretch
of a lane asks about the bars from the click to the next clip of the track, at most eight, four when nothing follows, or the
selected time range when the click is inside it. The command "Ask Assistant about the Selection" is `Cmd+Shift+L` (free on
every OS) and opens the prompt box for the notes of the piano roll, the device of the rack, or the clips, time range or
track of the arrangement. Not done: the launcher's clip menu (it has its own menu mechanism) and the mixer's strips have no
Ask Assistant row yet.

**Why.** One source for the state means the two cards cannot disagree and a test of either covers both; deciding the entry
when the menu opens keeps every menu golden unchanged while the assistant is off.

**Status.** Chosen by the implementing agent, for the owner's review; the key, and the eight-bar cap of a gap, are the owner's to change.

## DQ. DAWproject songs come through the Reason import's description of a song, flattened to plain clips

**Question.** How do Bitwig, Studio One and Cubase songs (DAWproject files) get into the song that is open, without a second
import path to keep in step with the first?

**Decision.** The DAWproject reader returns the same `reason::Song` the Reason reader does (the type kept its name: moving it
would touch every use for nothing), so the import dialog, the plugin matching, the model command and its one undo step are
the same; the app chooses the reader by the file's first bytes (a zip) or the `.dawproject` extension, and the menu item and
the file dialog just accept both. What does not fit that description is made to: a clip's nested timelines, `playStart`,
`playStop` and loop are flattened by the reader, so a looped note clip arrives with its notes repeated to fill the clip
(not as a loop, which the description has no field for) and a looped audio clip as one clip per pass; times in seconds are put
on the tick grid through the song's own tempo map, and the offset into an audio file stays in seconds (`offset_micros`), so no
tempo rounds it. Audio that is time-stretched (warped) plays at its original speed from the right place in the file, and the
report says how many clips were stretched, because Atomik's audio clips have no stretch. Mixer settings (volume, pan, mute,
solo, sends), track colours, effects, other automation, markers, clip launcher scenes and fades are listed in the report and
not imported: the import command has no field for them yet. A plugin that is not a VST3 is matched by its name, and only a
VST3's `.vstpreset` state comes along (CLAP and AU states belong to the plugin's own format). A track that holds both notes
and audio becomes two tracks. The reader uses no new crate (a small zip reader, `quick-xml`, `flate2`) and treats the file as
hostile: caps on files, sizes, elements, depth, notes, clips and loop passes, safe entry names, no file written, and a fuzz
target.

**Why.** One pipeline means a fix or a feature of the import (a new instrument choice, mixer settings one day) helps both
formats, and the DAWproject spec's flexible timelines are the reader's problem, not the model's.

**Status.** Chosen by the implementing agent, for the owner's review; importing the mixer (volume, pan, mute, solo) is the next
step the owner may want and needs a field on `ProjectTrack`.
## DR. The program collects nothing and reports nothing; feedback and problems are GitHub issues the person writes and sends

**Question.** How do users tell the project what is wrong or what they want, without the program collecting anything about them?

**Decision.** There is no telemetry, no usage statistics, no automatic crash upload and no prompt that asks how it is going. The program never sends feedback or a report by itself. The only ways are Help > Send Feedback… and Help > Report a Problem…, and after a crash the REPORT button of the banner that says Atomik ended unexpectedly. Each one only asks the system to open the browser on the project's own GitHub issue form (`feedback.yml` or `problem.yml`, under `.github/ISSUE_TEMPLATE`), with a few fields already filled. The person reads the form, edits or deletes anything, and submits it from the browser with their own GitHub account, or closes the tab. The program makes no network request for this and keeps no copy of what it filled in. The form is filled by field id (GitHub ignores `body=` for a form template), and the address is kept under 6,000 characters (`feedback::URL_CAP`); a long crash text is cut at the end with a mark.

What the filled form may hold: the version of the build, the name and version of the operating system, the CPU architecture, the kind of audio host (WASAPI, ASIO, CoreAudio, ALSA, JACK), and, after a crash only, the plugin names the banner already shows and the message of the newest crash report, with every absolute path cut down to its file name (the home folder is written `~`) and the user name written `<user>` (`feedback::scrub`). What it must never hold: a file path, a user name, a device name (audio or MIDI), a project, song or file name, a plugin list or plugin paths, a log, a setting, anything from the song, an IP address or any identifier of the person or the computer. A new field that is not on the first list needs a new entry here first.

**Why.** The project promises that nothing about the person or the computer leaves the program (README, Privacy). A public issue the person writes keeps that promise: they see every character before it goes anywhere, and the fixed facts are what a maintainer asks for first.

**Status.** Chosen by the owner on 2026-12-16 ("zero intrusion on privacy and no data collected from the users").

## DS. A skin is a per-device text in the song, looks only, with a setting for new devices

**Question.** Where is the choice of an instrument's skin kept, and what follows it?

**Decision.** Each device carries the id of its skin (`RackDevice::skin`, empty for the standard panel), set by the
undoable `SetSkin` and saved in the song; an id the version does not know is kept and draws as the standard panel. A
setting (Settings > Interface) picks the skin new devices get, and the standard panel stays the default. A skin is not
sound: duplicate, paste, containers and Combine keep it, patches and library items do not store it, applying or
resetting a patch leaves it, A/B compare ignores it, and it never reaches the engine. Loading, pasting and undoing
never apply the setting.

**Format.** Project format 53, the first change after 0.5.0 (entry L). A device may sit inside a container, so the
field cannot be listed as ignorable: a project with a skin says `"compat": 53`, any other differs from its version 52
file in the version line alone.

**Status.** Chosen by the owner on 2026-12-23.

