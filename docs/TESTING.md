# Testing

Atomik Rack is built test-first (see [CONTRIBUTING.md](../CONTRIBUTING.md)). This page explains how
to run the checks and what the special tests prove.

## Quality gates

Run these from the repository root. CI runs the same commands; the workflow is in
[.github/workflows/ci.yml](../.github/workflows/ci.yml).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check                     # needs: cargo install cargo-deny
sh scripts/check-public.sh                 # repository hygiene (no local paths, secrets or tool files)
```

- `rust-toolchain.toml` pins Rust 1.99, and `rustup` installs it on first use.
- Lints are set in the root `Cargo.toml` (`unsafe_code = "deny"`, clippy `all = deny`,
  `float_cmp = deny`) and in [clippy.toml](../clippy.toml) (bans `HashMap`, `HashSet`,
  `Instant::now` and `SystemTime::now`).
- CI also runs the tests in release (`sh scripts/ci-test.sh release --workspace`) on Linux and on Windows (the Windows
  leg includes the exact-hash goldens), because optimisation can change floating-point behaviour.
- CI runs the tests with [scripts/ci-test.sh](../scripts/ci-test.sh) (Python 3, no other tool), not one `cargo test`.
  `cargo test` runs the test programs one after the other, and most of this workspace's 19 000 tests are small, so one
  program seldom keeps every core busy. (cargo-nextest, which starts a process per test, was tried and was slower:
  the process starts cost what the overlap gained.) The script builds everything once (`cargo test --no-run`), then
  runs the programs three at a time at most (the CPU count when lower), each with libtest's own threads in one process
  (`RUST_TEST_THREADS` is the CPU count divided by the programs at once, at least 2), the working directory and the
  environment `cargo test` gives it (the package root, `CARGO_MANIFEST_DIR`, the `CARGO_PKG_*` variables,
  `CARGO_TARGET_TMPDIR`, `CARGO_BIN_EXE_*`, and the library search path), and its own log file. The tests that start
  and kill real plugin child processes or read the process table run last, one program at a time: `e2e_chain` (it holds the live
  deadline test), `e2e_kill`,
  `e2e_watch`, `orphan`, `sweep` and the leak loop `leak_loops` of `atomik-plugin-hostd`, `kill_recovery` of
  `atomik-app`, `leak` of `atomik-plugin-clap` and `leak_loop` of `atomik-mcp` (the leak loops compare the thread
  and handle counts of their own process, which another busy program can disturb). No test is retried,
  every program runs even if another fails, and the end shows a table (program, seconds, result) and the full output
  of each failed program. The doc tests follow with `cargo test --doc` on the same packages. To run what CI runs:

  ```sh
  sh scripts/ci-test.sh debug --workspace              # or: release --workspace; or: debug atomik-engine atomik-app
  cargo test --doc --workspace
  ```

  `SKIP_RENDERS=true` leaves out the eight example-song programs (below); `CI_TEST_JOBS=n` sets the programs at once.
  Plain `cargo test` works as ever.
- A pull request without the `full-ci` label leaves the example-song renders out of its debug legs: eight test
  programs of `atomik-render`, `fx_demo`, `plugin_demo`, `plugin_demo_vst3`, `character_demo`,
  `container_demo`, `determinism_examples`, `player_demo` and `drum_demo`, each rendering whole example projects
  (together over half of the macOS debug leg's test time). They run everywhere else: in the release legs (Linux and
  Windows), which every push to `main`, every manual run and every pull request with the `full-ci` label start
  (adding the label starts them, later pushes rerun them), and in the debug legs of those same runs, so macOS, which
  has no release leg, renders every example song on each push to `main`. Run them by hand with
  `cargo test -p atomik-render --test fx_demo` (and the others). The list is `RENDER_PROGRAMS` in
  [ci-test.py](../scripts/ci-test.py): change it there when a test program is added or moved.
- Coverage is the slowest job, so a pull request does not run it unless it carries the `coverage` label. It runs on
  every push to `main`, nightly and by hand ([coverage.yml](../.github/workflows/coverage.yml)): `cargo llvm-cov`
  fails below 90 % of lines for the workspace (binary entry points and GPU or audio-device glue are excluded; the
  anchored filter is in the workflow) and below the floor of any crate. The floors are in
  [coverage-floors.txt](../scripts/coverage-floors.txt), the check is
  [coverage-floors.sh](../scripts/coverage-floors.sh) (`sh scripts/coverage-floors.sh --self-test` proves that it
  fails a crate under its floor), and the table of every crate is in the job summary. Raise a floor when a crate
  has risen and stays there. One job over the whole workspace no longer fits in its time limit, so the tests run in
  parallel shards listed in [coverage-shards.txt](../scripts/coverage-shards.txt). A shard takes whole packages, or a
  part of a long one: some of its test programs (`atomik-render#fx_demo`) or the tests whose name contains a text
  (`atomik-app/app_core::`). The shard that lists the package runs what the parts do not take, and the shard `rest`
  takes every package no other lists, so a new test or crate needs no edit.
  `python3 scripts/coverage-shards.py check` fails when a test is in no shard or in two, and prints the cargo
  arguments of each. The runners differ a lot (the same commit took one shard 22 minutes and later over an hour), so
  keep a shard well under the one-hour limit, and give a wait in a test a bound of minutes. Each shard writes the lcov
  report of its own run and the final job merges them with [merge-lcov.py](../scripts/merge-lcov.py) (a line is
  covered when any shard ran it), then applies the 90 % gate and the floors.
- On a pull request, clippy and the tests run only for the affected packages
  ([affected.py](../scripts/ci/affected.py)): the packages that own a changed file, every package that depends on
  them, and the packages whose code reads a changed document or a changed file of `factory/` or `examples/` by
  path. A change outside the crates (the manifests, the lock file, CI, scripts) runs the whole workspace, and so
  does every push to `main`. A change to documents that no test reads skips the build, clippy and test jobs; the
  documentation checks always run. To see what a branch would run:
  `git diff --name-only origin/main... | python3 scripts/ci/affected.py`.
- The pull request caches are saved by `main` only; a pull request restores them.
- **Compiled crates are cached with sccache.** The clippy job, the test legs (debug and release), the plugin
  sandbox job and the coverage shards turn it on through the `sccache: "true"` input of
  `.github/actions/setup-rust`. The action installs sccache (`mozilla-actions/sccache-action`, pinned by commit),
  sets `RUSTC_WRAPPER=sccache` and `SCCACHE_GHA_ENABLED=true` for the rest of the job, and refuses to run when
  `CARGO_INCREMENTAL` is not `0` (sccache cannot cache incremental builds). The store is the GitHub Actions cache
  of the job: no secret, and a pull request reads what `main` and its own earlier runs stored. A crate is
  recompiled only when its source, its flags or one of its dependencies changed, so the workspace's own crates
  are cached too, not only the dependencies. With sccache on, the cache step keeps the registry, the git
  checkouts and the installed binaries but no longer stores the `target` folder (`cache-targets: false`), so
  nothing is stored twice. Linking, build scripts and the test programs' runs are not cached, only the compiles.
- **Reading the numbers.** Every such job ends with a step `sccache statistics` (it runs even when the job
  fails). `Cache hits` against `Cache misses` is the hit rate; a first run of a key, or a change to a widely
  used crate, shows mostly misses and fills the store, the next run should show most compiles as hits.
  `Non-cacheable calls` (linking, build scripts and the like) and `Cache write errors` are expected to be
  small; zero requests means the wrapper was not picked up.
- **Turning it off for a job.** Remove `sccache: "true"` from that job's `setup-rust` step (the cache step then
  stores `target` again) and drop its statistics step. The default is off.
- **Release builds stay without it.** `build.yml`, `release.yml` and `nightly.yml` (and the hygiene, deps, fuzz and
  performance jobs) never turn it on: the binaries that are published are compiled without a cache shared with
  other runs, so no stored object can reach a release.

Optional coverage report (needs `cargo install cargo-llvm-cov`):

```sh
cargo llvm-cov --workspace --html
```

Useful subsets:

```sh
cargo test -p atomik-engine                 # graph, compile, engine, offline
cargo test -p atomik-mcp                    # the QA server: protocol, tools, headless sessions
cargo test -p atomik-devices                # the built-in devices
cargo test -p atomik-render --test e2e      # end-to-end CLI tests and goldens
```

Tests are named for what they check, in snake case (`a_panicking_device_is_contained`). Unit tests live in a
`#[cfg(test)] mod tests` in the same file. Cross-crate tests live in `crates/<crate>/tests/*.rs`.
Fakes (`ConstantSource`, `ImpulseOnNote`, `Passthrough`, `NoteThru`, `CallLog`, `DropProbe`,
`Allocator`, `RecordingSink`) are in [crates/testkit/src/fakes.rs](../crates/testkit/src/fakes.rs).

## The start of the real program

Two tests keep the start of `atomik` (the settings, the app core and the shell that `platform::run` builds before its
window opens) from growing past the stack it has. `crates/app/tests/startup_stack.rs` builds the core and the shell on a
thread with 1 MiB, the stack the Windows main thread had before the build gave it 8 MiB (see `build.rs`). That is the
budget, not the stack of the program: the start must work inside the old limit, so a new field or a big array built by
value on the start path shows up in this test and not as a crash at launch. Build big values on the heap (a `Box`, a
`Vec` collected into a boxed array) and keep the large constructors out of one frame.

`crates/app/tests/self_test_start.rs` runs the built program itself: `atomik --self-test-start` (an undocumented flag,
handled in `main.rs` before anything else, and left out of `--help`) builds the same state with every file in a
temporary folder, on the real main thread and again on a thread with 1 MiB (the optimised program, not a test build),
with no window, no event loop and no audio, prints `start ok` and exits 0.
A start that overflows the real main thread, which test threads (bigger stacks) never do, or that panics, fails
there. The test also checks the flag is not in the help text. To measure the frames of a release build, run
`dumpbin /disasm` on `atomik.exe` and list the functions whose first lines call `__chkstk` after `mov eax,<size>`;
`editbin /STACK:<bytes>` on a copy of the program then shows how much stack the start really needs (run the copy with
`--self-test-start`).

## The fake audio backend

[crates/testkit/src/backend.rs](../crates/testkit/src/backend.rs) (`atomik_testkit::backend`, behind the testkit's
`backend` feature, which only the dev-dependencies of `atomik-app` and `atomik-play` switch on, so no shipped program
and no other crate's test build pays for it) is the one fake audio host. `FakeAudio` clones share one state: hand a
clone to the code under test and keep one to script it and to read the counts. Both programs have a trait for the
outside world (`AudioBackend` in `session.rs`, `Backend` in `atomik-play`) and implement it in their tests as a thin
adapter that answers `list_audio` and `list_midi` with the calls of the same names and `starter` (the call the audio
worker runs) with a closure over a clone of `FakeAudio`; the app does it once for
all its test modules in `crates/app/src/test_backend.rs`, and a test that also needs MIDI ports to play notes into
wraps `FakeAudio` and opens its own ports (`session_tests.rs`, `shell_audio_setup_tests.rs`).

Time is simulated: nothing in it sleeps or reads a clock. A stream's callbacks happen when the test runs them, and the
code under test that reads wall time (the liveness check) takes it as an argument (`LiveSession::poll_at`), so a test
passes instants.

| Call | What the code under test sees |
|---|---|
| `run_callbacks(n)`, `advance(duration)` | `n` callbacks, or the whole periods of `duration`; `callbacks_per_read(n)` runs `n` on every telemetry read |
| `set_rate(hz)` | the device's native rate changes: a running stream is lost (a stream error, `device_lost`), the listing offers only `hz`, a start at another rate is `UnsupportedConfig` |
| `set_buffer(frames)` | the callbacks arrive in blocks of `frames` from the next one on, in `Telemetry::buffer_frames`; nothing restarts |
| `unplug()`, `replug()` | the stream's device is lost and leaves the listing, a start naming it is `DeviceNotFound`; replugging lists and opens it again, an old stream stays lost |
| `stall()`, `resume()`, `stall_for(duration)`, `stall_callbacks(n)` | the callbacks stop coming without a loss |
| `callback_cost_ns(ns)` | each callback takes `ns` of simulated render time against its period; above the period it is a render overrun and an xrun; the load figures cover the callbacks since the previous read |
| `set_telemetry(t)` | pins the figures: every read returns exactly `t` |
| `fail_next_start`, `fail_starts`, `break_device`, `fail_input`, `limit_host_inputs`, `fail_list`, `accept_buffer` | the failures and refusals a host can answer |
| `hold_starts()`, `hold_stops()`, `fail_stops(error)`, `stop_works()` | a start or a stop that blocks, as a slow driver does, until the returned `Hold` is released (`Hold::waiting()` says a call is blocked; no clock is involved), and a stop that never hands the engine back; the audio worker's tests (`session_start_tests.rs`) use them |
| `start_calls()`, `starts()`, `stops()`, `lists()`, `midi_lists()`, `open_streams()`, `with_engine(f)` | what the code under test did; `with_engine` runs `f` on the open stream's engine as the callback would |

`crates/testkit/tests/fake_backend.rs` tests the knobs themselves (run it with `--features backend`). The scenarios are
at the end of `session_tests.rs`: a rate change under a running stream, a buffer change, an unplug and replug during
playback, a stall longer than the threshold (and a shorter one that is not reported), and callbacks that overrun
their period.

## Allocation guard (HI-1)

[crates/testkit/src/no_alloc.rs](../crates/testkit/src/no_alloc.rs) provides a counting global
allocator. It forwards to the system allocator and counts heap operations per thread while a guarded
section is active.

- **Install it once per test binary** with `atomik_testkit::install_alloc_guard!();`, after any
  `//!` docs. The unit-test binaries of `atomik-engine`, `atomik-devices`, `atomik-audio-io`,
  `atomik-midi-io`, `atomik-plugin-sandbox` and `atomik-testkit` install it in their `lib.rs`, and
  almost every integration-test file of the engine does. In `atomik-render`, the tests that bounce a project
  through `render_doc` or `render_doc_in` take the helpers of
  [crates/render/tests/common/mod.rs](../crates/render/tests/common/mod.rs) (`render_guarded`,
  `render_guarded_in`): the bounce loop runs every `Engine::render` call through the guard that
  `atomik_render::plugin_pass::with_render_guard` sets, so the whole project render path of the test is under
  `assert_no_alloc`. The guard sees only the test's own thread, not the engine's workers. Some of the
  in-process render tests still render without it (QA-server tests, plugin tests, and bounces through the project
  file, the CLI, freeze, stems and export, which the seam does not wrap yet). Every one of them is listed with its
  reason in `crates/testkit/tests/guard_inventory.rs`, which scans `crates/*/tests/*.rs` for render calls and fails
  when a file renders without the guard and has no entry, when an entry no longer applies (the file gained the
  guard, stopped rendering or went away), and when a render test installs the guard but never opens a section.
- **Guard a section** with `atomik_testkit::no_alloc::assert_no_alloc(|| ...)`. The call panics with
  `HI-1 violated: N heap operation(s) inside a no-alloc section` if the closure allocated,
  reallocated or freed memory on this thread. It panics with a different message if the guard was
  not installed, so a missing guard cannot pass silently.
- The guard panics in test code rather than aborting, so a `#[should_panic]` test can prove that it
  bites. See `allocating_device_is_caught_by_guard` in
  [crates/engine/tests/alloc.rs](../crates/engine/tests/alloc.rs) and
  `assert_no_alloc_catches_allocation` in [crates/testkit/src/lib.rs](../crates/testkit/src/lib.rs).

Where the guard is used:

- **Engine tests.** These render through `render_block` in
  [crates/engine/tests/common/mod.rs](../crates/engine/tests/common/mod.rs), which wraps every
  `Engine::render` call.
- **Offline renders.** Use `render_offline_with(.., |f| assert_no_alloc(f))` to guard every inner
  `render` of a whole offline run. Examples are in
  [crates/engine/tests/determinism.rs](../crates/engine/tests/determinism.rs) and
  [crates/render/tests/alloc.rs](../crates/render/tests/alloc.rs).
- **Device tests.** These use `DeviceHarness`
  ([crates/testkit/src/harness.rs](../crates/testkit/src/harness.rs)), which guards every `process`
  call. Wrap `set_param` and `reset` yourself (see
  [EXTENDING.md](EXTENDING.md#5-testing-the-device)).

The guard only sees the current thread, and only code that runs inside the closure. The end-to-end
tests in `crates/render/tests/e2e.rs` run the CLI binary as a child process, which has no guard
installed. The real demo patch is guarded separately by `render_slice_demo_is_allocation_free`.

Allocation counts of a whole project:

- **The stress projects with workers.**
  [crates/render/tests/stress_alloc.rs](../crates/render/tests/stress_alloc.rs) builds the stress song
  and the stress rack, starts an engine with zero and with two workers (each marked with
  `forbid_on_this_thread`), renders 64 blocks of 256 frames as a warm-up and then ten seconds at 48 kHz
  under `assert_no_alloc`, and asserts that the workers made no heap operation after the warm-up
  (`worker_violations`). One test function runs all four renders: the worker counter is process-wide.
- **The shell's frames.** [crates/app/tests/idle_frame_alloc.rs](../crates/app/tests/idle_frame_alloc.rs)
  counts the heap operations of `Shell::frame_at` with `allocations_of`: an idle frame allocates nothing
  (empty shell, a patch, MIDI mappings, analysers on screen or hidden). With the fx-demo project open the
  console's meter feed still copies device keys, so that count (idle, and while the playhead moves, driven
  through a fake backend whose engine the test renders) is bounded by the measured figure instead of
  zero; the figures are in [perf/BASELINE.md](../perf/BASELINE.md).

## Fuzzing

The readers of files and messages that come from outside have two kinds of test. The ordinary one
runs in `cargo test` on stable: truncated, corrupted and oversized inputs must give a value or an
error and must not panic or allocate beyond what the input can account for
(`crates/audio-file/tests/bounded.rs` runs a WAV header that claims two billion samples under a
counting allocator; the `robustness.rs` files of `audio-file`, `midi-io` and `model` run 400 to
1 000 cases each on committed fixtures; `crates/model/src/read_limit.rs` tests the size cap of
project files; `crates/render/tests/audio_nan.rs` bounces a bundle whose asset holds NaN).

The other is coverage-guided fuzzing with `cargo-fuzz`, in [fuzz/](../fuzz). It needs a nightly
toolchain, so the crate is its own workspace and no normal build or test touches it. Targets, in
[fuzz/fuzz_targets](../fuzz/fuzz_targets): [load_project](../fuzz/fuzz_targets/load_project.rs),
[load_patch](../fuzz/fuzz_targets/load_patch.rs) (also clip files, library items, MIDI mapping
presets and the library database), [smf_read](../fuzz/fuzz_targets/smf_read.rs),
[audio_decode](../fuzz/fuzz_targets/audio_decode.rs) (the symphonia decoder, the WAV readers and the
preview decoder), [instrument_read](../fuzz/fuzz_targets/instrument_read.rs) (the SFZ and SoundFont
readers), [ipc_frame](../fuzz/fuzz_targets/ipc_frame.rs) (the sandbox control channel),
[tab_gp](../fuzz/fuzz_targets/tab_gp.rs) (Guitar Pro files of every format),
[tab_musicxml](../fuzz/fuzz_targets/tab_musicxml.rs) (MusicXML and compressed MusicXML),
[tab_ascii](../fuzz/fuzz_targets/tab_ascii.rs) (plain-text tab) and
[chord_sheet](../fuzz/fuzz_targets/chord_sheet.rs) (chords over lyrics and the bracket form).
To run one:

```sh
cargo install cargo-fuzz
sh scripts/fuzz-seed.sh                     # fills fuzz/corpus from the committed fixtures
cargo +nightly fuzz run smf_read -- -max_total_time=300
```

[fuzz.yml](../.github/workflows/fuzz.yml) runs each target for five minutes every week (and on
demand) and uploads the failing input. Commit such an input to `fuzz/regressions/<target>/` with
the fix, so that `scripts/fuzz-seed.sh` replays it. The same workflow runs the tests too large for
every push, which are `#[ignore]`d: a 3-hour 96 kHz stereo WAV of 8 GB made sparse that streams
past 4 GiB (`crates/audio-file/tests/stream_large.rs`) and a MIDI file at the event caps.

## Documentation checks

A few tests keep the documents honest; each one names what to update when it fails.

- [docs_match_code.rs](../crates/testkit/tests/docs_match_code.rs):
  `architecture_crate_table_matches_cargo_toml` compares the crate table of
  [ARCHITECTURE.md](ARCHITECTURE.md) section 1 (the crates, their workspace dependencies and the
  `unsafe` column) with the `Cargo.toml` files and the files that allow `unsafe`;
  `cited_functions_exist` requires every snake_case name the architecture, testing and devices
  guides put in a code span to appear in the sources under `crates/` (or the name of a file
  there); a table row also quotes the project format version, which a test compares with
  `PROJECT_VERSION`.
- [docs_command_count.rs](../crates/ui/tests/docs_command_count.rs) compares the number of commands
  the architecture guide quotes with the registry's.
- [docs_hygiene.rs](../crates/testkit/tests/docs_hygiene.rs) fails on a line of the changelog or
  the architecture, devices or testing guide past 120 columns (a table row or one long code span
  excepted) and on a relative link or `#anchor` of any tracked Markdown file that does not
  resolve. The `hygiene` job of the continuous integration runs these three files too.
- [guard_inventory.rs](../crates/testkit/tests/guard_inventory.rs) lists the in-process render test
  files without the allocation guard, each with its reason (see above).

## Determinism tests (HI-2)

| Test | File | What it proves |
|---|---|---|
| `render_any_host_block_is_bit_identical` (proptest, 16 cases) | [crates/engine/tests/determinism.rs](../crates/engine/tests/determinism.rs) | A patch with a passthrough chain, fan-out, interface in→out, notes through a note-thru device, params and seeded noise input renders to the same **bit patterns** with host blocks 1, 7, 63, 64, 65, 100, 512 and 4096 |
| `render_note_at_frame_lands_at_frame` (proptest) | [crates/engine/tests/notes.rs](../crates/engine/tests/notes.rs) | A note at frame f produces an impulse at exactly frame f, for any host block |
| `render_offline_note_at_frame_lands_at_frame` (proptest) | [crates/engine/tests/offline.rs](../crates/engine/tests/offline.rs) | The same through `render_offline` |
| `notes_across_ramps_land_on_the_closed_form_frames`, `ramped_notes_do_not_depend_on_the_host_block` | [crates/engine/tests/tempo_ramp.rs](../crates/engine/tests/tempo_ramp.rs) | Notes across tempo ramps land at the frames of the log formula `60 / PPQ * L / (b1 - b0) * ln(b(x) / b0)`, which the test writes out itself (it does not call `atomik_core`), and the same events come out at host blocks 1, 63, 64, 333 and 4096 |
| `clips_start_and_end_at_the_closed_form_frames_across_ramps`, `a_ramped_bounce_is_the_same_at_any_host_block` | [crates/render/tests/tempo_ramp.rs](../crates/render/tests/tempo_ramp.rs) | The same oracle for the audio clips of a bounce, and byte-identical bounces at several host blocks |
| `the_live_path_plays_a_ramped_project_exactly_like_the_bounce` | [crates/app/src/app_core_tempo_tests.rs](../crates/app/src/app_core_tempo_tests.rs) | The drum demo under a ramping tempo map and a changing meter, played live through the app, is the bounce bit for bit at host blocks 64, 480 and 512 |
| `cli_block_size_does_not_change_output` | [crates/render/tests/e2e.rs](../crates/render/tests/e2e.rs) | `--block 1` and `--block 4096` produce byte-identical WAV files (f32), and `--block 100` and `--block 63` do too (24-bit) |
| `every_example_project_is_bit_identical_across_blocks_and_workers` | [crates/render/tests/determinism_examples.rs](../crates/render/tests/determinism_examples.rs) | Every example project (plugin demos excluded) bounces to the same bits at host blocks 64, 333 and 512 with 0 and 2 workers |
| `process_is_deterministic_for_a_seed` | [crates/devices/src/poly_synth.rs](../crates/devices/src/poly_synth.rs) | The synth's noise and sample & hold are reproducible for a seed |

`crates/model/tests/doc_sequences.rs` is the whole-document property test: random runs of the song,
console, audio and workflow commands (copy, paste, duplicate, join, quantize) over a document with a
rack, a console, a container, a plugin, tracks and audio. After every step the document passes
`RackDoc::validate`; an accepted command is one undo step whose undo and redo give back the document
before and after (track heights left out); a rejected one changes neither the document nor the
history and is never an `Invariant` error. It runs 256 sequences by default;
`PROPTEST_CASES=10000 cargo test --release -p atomik-model --test doc_sequences` is the long run.
`crates/model/tests/validate.rs` covers `validate` and `save_project_checked`, and the unit tests in
`crates/model/src/history.rs` cover an edit that does not fit (an error, the document and history
unchanged, a compound rolled back).

Property-test regressions are saved in `proptest-regressions/` folders and `*.proptest-regressions`
files next to the tests. Commit them.

## Golden files

[crates/render/tests/golden/](../crates/render/tests/golden) holds seven golden files and the
[claims list](../crates/render/tests/golden/claims.toml): two of
[examples/patches/slice-demo.json](../examples/patches/slice-demo.json) (rendered as 32-bit float
with the default block size, 512), two of the demo project
([examples/projects/demo.atomik](../examples/projects/demo.atomik)), one of the guitar amp demo and
two of the saved-file corpus (below):

| File | Checked by | Platforms | Tolerance |
|---|---|---|---|
| `slice-demo.f32.sha256` | `golden_hash_matches` ([e2e.rs](../crates/render/tests/e2e.rs)) | **Windows x86-64 only** (the test is `#[cfg]`-gated) | exact bytes |
| `slice-demo.fingerprint.json` | `golden_fingerprint_matches` ([e2e.rs](../crates/render/tests/e2e.rs)) | all | ±0.5 dB per window |
| `demo-project.f32.sha256` | `golden_hash_matches` ([project.rs](../crates/render/tests/project.rs)) | **Windows x86-64 only** | exact bytes |
| `demo-project.fingerprint.json` | `golden_fingerprint_matches` ([project.rs](../crates/render/tests/project.rs)) | all | ±0.5 dB per window |
| `guitar-amp.fingerprint.json` | `fingerprint_matches_the_golden_within_half_a_decibel` ([guitar_amp_demo.rs](../crates/render/tests/guitar_amp_demo.rs)) | all | ±0.5 dB per window |
| `corpus.fingerprint.json` | `every_corpus_file_sounds_as_pinned` ([format_corpus_bounce.rs](../crates/render/tests/format_corpus_bounce.rs)) | all | ±0.5 dB per second |
| `corpus.f32.sha256.json` | `every_corpus_file_hashes_as_pinned_on_windows` (same file) | **Windows x86-64 only** | exact bytes |

**Why there is a fingerprint.** The devices use transcendental functions (`sin`, `tan`, `tanh`,
`powf`, …) from the platform's math library. Those can differ in the last bit between operating
systems, so an exact hash is only meaningful on the platform that produced it. The fingerprint is a
coarse check that every platform still produces the same music. It stores the RMS level in dB
(floored at −120 dB) of every half-beat window (12 000 frames) of each channel. It catches real
regressions, such as a silent device, a wrong note or a broken cable, without depending on last-bit
equality.

**Regenerating the goldens.** Do this only after an intentional change to the sound, and listen to
the new render first. Then run, on Windows x86-64:

```sh
ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test e2e golden
```

This rewrites both files. Use Windows x86-64 because that is the only platform that checks the hash.
Review the diff of the fingerprint: large changes in level should be explainable by your change.
The corpus goldens regenerate the same way with
`ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test format_corpus_bounce` (run the test file
alone, then run it again without the variable). A corpus file whose fingerprint moves although no
sound was meant to change points at a reader bug, not at a golden to regenerate.

### Bit-identity claims

[claims.toml](../crates/render/tests/golden/claims.toml) says what is claimed to be bit-identical on
Windows x86-64, Linux x86-64 and macOS arm64, and what enforces the claim. The rest of the sound
uses the platform's math library and is covered by the Windows hash and the fingerprints.

| Family | Claim | Enforced by |
|---|---|---|
| The 25 pinned stage blocks of `atomik-dsp` (shapers, leveller, phaser, chorus, echo, comb, rooms, ring modulator, bit crusher, noise, spectral blocks, modal, wobble, smoother) | bit-identical on all three | FNV pins in [stage_blocks.rs](../crates/dsp/tests/stage_blocks.rs), run on every platform in CI |
| The scalar helpers `exp2_det`, `log2_det`, `sin_cycles`, `hadamard8`, `flush_denormal` | bit-identical on all three (IEEE `+ - *` only) | the pins above, which use them |
| Crossover and every filter built from the biquad, state-variable or ladder design code | not claimed (coefficients call `tan`, `cos`, `sin`) | Windows hash and fingerprints |
| Oscillators, envelopes, resampling, convolver, plugin devices | not claimed | Windows hash and fingerprints |
| Whole example projects | not claimed yet: every example reaches a device that calls the math library | Windows hash (`demo-project`, `slice-demo`, the corpus) and fingerprints (all) |

A project joins `[projects] bit_identical` in the claims file, with a hash golden per platform, when
its bounce is the same on all three. Block-size and worker independence does not depend on any of
this: it holds for every device on every platform ([Determinism tests](#determinism-tests-hi-2)).

### The saved-file corpus

`crates/model/tests/fixtures/corpus/atomik-vN.atomik` holds one real saved file for each released
project-format version: the files kept when the version was current, and for the others the demo
project as the writer of the commit that introduced the version saved it. Versions 2 to 5 have no
file (their writers predate the public history; the reader is covered by synthetic edits in the
format tests). `scripts/format-corpus.sh` fills a missing file and never
rewrites one.

- `corpus_loads_and_resaves_canonically` ([format_corpus.rs](../crates/model/tests/format_corpus.rs))
  loads every file, accepts no load warning that is not on its allow-list, requires the resave to
  be canonical, and compares what the file holds (tracks, lanes, clips, notes, note values, rate,
  tempo; `corpus/summary.json`) with the pin. `a_broken_reader_path_fails_the_corpus_check` shows
  that a reader that drops notes, a file that does not load and an unexpected warning all fail it.
- `every_corpus_file_sounds_as_pinned` bounces every file that has no audio bundle and compares its
  fingerprint (all platforms) and its hash (Windows x86-64). The demo files of versions 6 and 9 to 41
  bounce to the same bytes, which is the proof that old files sound as they did.
- A format bump adds the file for its version: `scripts/release/check-corpus.sh` (run by the
  `release.yml` version job, tested by `the_release_check_needs_a_corpus_file_for_the_format_version`)
  fails when `atomik-v<PROJECT_VERSION>.atomik` is missing. Run
  `sh scripts/format-corpus.sh 42 42` after the example project is saved at the new version, then
  regenerate the two summary goldens above.

Format 53 (a device's skin) is covered by [the model test](../crates/model/tests/skin.rs) (the command and its undo,
what keeps the skin and what leaves it alone, the field, `"compat": 53` only when one is used, the refusals); the
corpus file `atomik-v53.atomik` and its goldens follow the rules above.

Format 52 (a mixer group inside a group, more than 64 mixer snapshots) is covered by
[the model test](../crates/model/tests/groups_format52.rs) (the command and its undo, the refusals, the levels,
mutes and solos through the levels, the bus of a nested group playing into the bus above, the fields,
`"compat": 52` only when one is used, the snapshot cap and recall by an id past 64), the render test
[`groups_nested.rs`](../crates/render/tests/groups_nested.rs) (nested levels, mutes and solos bounce as the members'
own, a nested group's bus bounces like the same cables made by hand, with a latent insert compensated) and the console
tests in `crates/ui/tests/console_vca.rs`; the corpus file `atomik-v52.atomik` and its goldens follow the rules above.

Format 51 (the saved lane split, the lane groove, stacked audio lanes) is covered by
[the model test](../crates/model/tests/lanes_format51.rs) (the commands and their undo, the flattening of a lane groove
and of the lanes of an audio track, the fields, `"compat": 51` only when one is used, the refusals), the engine test
`the_lanes_of_one_audio_track_are_added_and_overlap_freely` in `crates/engine/tests/audio_clips.rs`, the render test
[`audio_lanes.rs`](../crates/render/tests/audio_lanes.rs) (a one-lane track renders the bits it always did, two lanes
render as the sum of the two lanes alone), the arrangement test
[`audio_lanes.rs`](../crates/ui/tests/audio_lanes.rs) and the app tests of Dub and Alt on audio tracks
(`app_core_rec_audio_tests.rs`) and of the saved split and lane groove (`app_core_song_tests.rs`); the corpus file
`atomik-v51.atomik` and its two goldens follow the rules above.

Format 50 (the rates 88.2 and 192 kHz, the switched-off interface channels) is covered by
[the model test](../crates/model/tests/high_rates.rs) (the five rates, `"compat": 50` only when one of the new things
is used, the lists, their refusals, undo, a reader that needs a later version); the corpus file `atomik-v50.atomik`
and its two goldens follow the rules above. The devices' rate tests (`qa_devices.rs`, `bounded_tests.rs`, and the
per-device tests that loop over rates) run at 44.1, 48, 88.2, 96 and 192 kHz; the engine and app tests of the
channel switch are `crates/engine/tests/channels_off.rs` and `app_core_rate_tests.rs`.

The pattern offset (format 49) is covered by
[the model test](../crates/model/tests/pattern_offset.rs) (the command, undo, the field, `"compat"`, the lane its
clips flatten to) and [the render test](../crates/render/tests/pattern_offset.rs) (a clip with offset *n* renders as
the pattern rotated by hand, at block sizes 64, 333 and 1024; an offset of 0 renders byte for byte as no clip); the
three devices test the rotation in their own test modules. The other reason a project says `"compat": 49`, more than
32 audio interface channels, has [its own model test](../crates/model/tests/wide_interface.rs) (33 or more says 49, 32
or fewer keeps today's compat).

Plugin states kept as files of the bundle (format 48) have their own tests. The model's
[plugin_state_files.rs](../crates/model/tests/plugin_state_files.rs) covers the text, the loader's source and the
refusals; [state_files.rs](../crates/audio-file/tests/state_files.rs) and the archive tests cover the folder, the hash
names and the hostile entry names; `state_stream` (plugin-ipc) covers a state of one frame, one byte over and empty;
the child tests of [protocol.rs](../crates/plugin-hostd/tests/protocol.rs) refuse a malformed stream without ending
the child, and [e2e_lifecycle.rs](../crates/plugin-hostd/tests/e2e_lifecycle.rs) sends a state of 112 MiB both ways
through a real child (the null plugin makes a state of `ATOMIK_NULL_STATE_BYTES` bytes). The app test
`a_state_of_over_a_hundred_megabytes_round_trips_through_save_reopen_and_restore` runs capture, save, reopen and
restore in process. The limit tests use a machine of 512 MiB (a project's states may take 128 MiB there) because the
cap of the model, 2 GiB, is too large to build in a test.

## Pixel goldens and view properties

The display-list goldens fix what a view draws; the pixel goldens fix what the CPU rasteriser makes of it.
[crates/ui/tests/pixel_goldens.rs](../crates/ui/tests/pixel_goldens.rs) renders the transport bar, the
arrangement (clips and automation), the piano roll, the console, the rack, a context menu, labels cut by width and
a CJK string at 1x and 2x (the transport bar and the piano roll also at 1.25x, where one pixel lines fall between
pixels). The PNGs are crops of 20 to 75 KB in `crates/ui/tests/pixel/`, named `<pane>_<scale>.png`. The comparison
(`crates/ui/tests/support/pixel.rs`) is perceptual: a pixel differs when a channel moves by more than a threshold,
and the image fails when too many pixels differ or when the luminance SSIM (8 by 8 blocks) is under a floor.

- **Tolerance.** The reference PNGs were made on Windows. There they are compared with `Tolerance::SAME_OS` (a
  threshold of 12, at most 0.2 percent of the pixels, SSIM 0.995). On another OS the shapes are the same but the
  text comes from other fonts, so `Tolerance::OTHER_OS` applies (40, 4 percent, 0.90): it still refuses a pane
  shifted by one pixel and a clipped label, which the negative tests of the file prove. A PNG named
  `<pane>_<scale>.<os>.png` (`linux`, `macos`, `windows`) pins that OS exactly. The CJK goldens are compared only
  where the reference was made or an OS-pinned PNG exists, because the fallback font is the machine's own; other
  machines only check that the render draws something.
- **Regenerate** after an intentional visual change, and look at the images before committing:
  `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test pixel_goldens`. The display-list goldens and the
  keymap goldens regenerate the same way with `--test` and the file that owns them (`keymap_goldens`,
  `workflow_snapshot`, `console_snapshot`, ...); a change to a view usually needs both kinds.
- **A failure** writes `<name>.actual.png`, `<name>.golden.png` and `<name>.diff.png` (differing pixels in red) to
  `target/pixel-diff/`. The `test` job of the continuous integration uploads that folder as an artefact
  (`pixel-diff-<os>-<profile>`) when it fails.
- **Size.** No golden may pass 300 KB (`the_goldens_are_small`); the repository limit is 5 MB a file.

[crates/ui/tests/view_properties.rs](../crates/ui/tests/view_properties.rs) runs 256 random gesture scripts per
property on the arrangement (with and without audio clips) and the piano roll: pointer down, move and up with
modifiers, double and right clicks, keys, wheel scroll and zoom, and undo and redo of the document. After every
step the view answers like a view that syncs on every call (the gated sync of `set_doc_revision` against the
always-sync reference, actions and display list), every command it emitted was accepted by the model, the
selection names clips or notes that exist, and a pointer move that changes nothing asks for no repaint once the
hover has settled; at the end undoing every step restores the first document. `PROPTEST_CASES=2000` is the long
run. The properties found three bugs that are fixed and have a named test in the file (a double click on an audio
lane, an envelope drag past the clip end, a note dropped on another note; `normalize_notes` now lets the moved
note replace the one it lands on). The regressions file next to the test is committed.

## Real-time factor test (ignored by default)

`realtime_factor_release` in [crates/render/tests/e2e.rs](../crates/render/tests/e2e.rs) checks the
render speed. It renders `slice-demo.json` with `--stats` and asserts a real-time factor of at least
50×. Wall-clock timing depends on the machine and the build profile, so the test is `#[ignore]` and
must run in release:

```sh
cargo test --release -p atomik-render -- --ignored
```

You can also measure by hand:

```sh
cargo run --release -p atomik-render -- examples/patches/slice-demo.json -o demo.wav --stats
```

## Callback timing over a project (ignored by default)

[crates/render/tests/callback_timing.rs](../crates/render/tests/callback_timing.rs) answers a question the
real-time factor cannot: how long does one audio callback take, and how often does it take longer than its
period. It builds the engine of a project the way a bounce does (`fx-demo`, the factory demo with the most work
per second of audio, and the generated `stress_song_doc` the benches use), as a live engine
(`EngineOptions::realtime`), and plays the song in a loop from a thread that follows an absolute-deadline schedule:
callback `k` starts at the start plus `k` periods, the period being the buffer over 48 kHz, so a callback that runs
over does not push the next one back. The time of every `Engine::render` call goes into the histogram of
`atomik_audio_io` that `atomik-play --stats` reads. Rows cover buffers of 64, 128, 256 and 512 frames and 0 and 2
workers. No audio device is opened and the thread is not promoted; between callbacks it spins, so its caches and
clock are warmer than a driver's thread, and a number is for comparing builds on one machine.

```sh
cargo test --release -p atomik-render --test callback_timing -- --ignored --nocapture
```

`ATOMIK_TIMING_SECONDS` sets the audio of each row (30 by default, after three seconds of warm-up, set by
`ATOMIK_TIMING_WARMUP`: the load rule holds the workers for one second after the start and needs another second
to calm down, so a shorter warm-up times that start-up) and `ATOMIK_TIMING_OUT` names a file the table is also
written to. `ATOMIK_TIMING_BUFFERS` and `ATOMIK_TIMING_WORKERS` take comma lists, and `ATOMIK_TIMING_PROJECTS` a
list of project names (`fx-demo`, `stress-song`, `stress-rack`, `console-64`, `console-128`, `console-256`) or
`all`, which adds the stress rack and the consoles of busy strips that the default two projects leave out. A row
of the table:

| Column | Meaning |
|---|---|
| callbacks | Timed callbacks (the warm-up is not counted) |
| p50, p99 | Median and 99th percentile of the render time in microseconds: the top of the histogram bucket, exact to 25 % |
| max | The slowest callback, exact |
| misses | Callbacks whose render took longer than the period (an audible dropout when it is a real device) |
| p99 / period | The share of the callback budget the p99 uses |
| engaged | The share of the timed callbacks in which the render workers were woken (their parks per callback and worker, a proxy; 0 without workers) |

An ordinary test of the same file runs a fraction of a second of one row to check that every callback is recorded.
The scheduled performance workflow runs the table with 10 s a row after `realtime_factor_release`, uploads it as the
`callback-timing` artifact and never fails on a timing. The numbers of the reference machine, also with the process
pinned to two cores and four threads, are in
[perf/BASELINE.md](../perf/BASELINE.md#callback-timing-over-a-project-2026-11-24).

The file browser has three more timing tests with the same rule (`#[ignore]`, release only):

```sh
cargo test -p atomik-library --release -- --ignored
cargo test -p atomik-ui --release --test file_browser -- --ignored
cargo test -p atomik-audio-file --release -- --ignored stream
```

They check a two-word query over 50 000 rows, filtering and sorting 100 000 rows in the panel, and
the latency of the first decoded chunk of a file. The preview voice's allocation test is not
ignored: [crates/engine/tests/preview_alloc.rs](../crates/engine/tests/preview_alloc.rs) runs with
the normal suite. A normal `cargo test --workspace` reports these ignored tests besides the
real-time factor test and the `ignore` code example in the `no_alloc` module docs.

## The headless soak (ignored by default)

`the_headless_session_does_not_leak_under_a_long_edit_loop` in [crates/mcp/tests/soak.rs](../crates/mcp/tests/soak.rs)
opens the factory `fx-demo` project in the headless session of the QA server (no window, no audio device) and runs a
scripted loop of user-like actions for a set time while it samples the memory of the process. It is `#[ignore]`
because it takes minutes:

```sh
ATOMIK_SOAK_SECONDS=120 cargo test -p atomik-mcp --test soak -- --ignored --nocapture
```

`ATOMIK_SOAK_SECONDS` is the length (default 120, at least 10; the nightly job uses 900). `ATOMIK_SOAK_TABLE` is a file
the table is also written to (default `soak-table.txt` in the build's test folder). `ATOMIK_SOAK_ACTIONS` narrows the
loop to some groups of actions (`devices`, `params`, `zoom`, `panels`, `select`, `undo`, `save`, comma separated) to
find which kind of action a growth comes from; a frame is painted either way.

Before the loop the undo history is filled to its limit, so the slope below does not measure a history that is still
growing. Each iteration then does one random action out of twelve, from a fixed seed (the script is the same on every
run), and paints the main window on the CPU canvas:

- add a device at the end of the rack (a compressor, an equaliser, a reverb, a distortion or a modulation effect, in
  turn), or remove the oldest of the six it keeps;
- turn the input gain of a channel strip (`session_set_param`, one undo step each);
- scroll the arrangement with the wheel (horizontal, and with Ctrl for zoom) and run View > Zoom In or Zoom Out;
- open a panel (Rack, Mixer, Piano Roll, Browser, Song, Inspector), paint, and close it again;
- select a track of the song;
- undo one to three steps, redo up to two;
- save (the first time a Save As, which makes the project folder; after that File > Save).

The table has one row every `ATOMIK_SOAK_SECONDS / 80` seconds (between 1 and 10): the resident memory (the working
set on Windows), the private memory (anonymous resident memory on Linux, private bytes on Windows; this is the number
that is judged), the thread count, the undo depth and the number of devices in the rack. Linux reads
`/proc/self/status`; Windows asks `Get-Process` through PowerShell (no `unsafe`); on macOS there is no reader and the
test runs the loop and measures nothing. After a warm-up of the first 20 % of the run the test fits a least squares
line through the private memory and prints the slope in MiB a minute.

The test fails on a clear leak only: a slope above 2 MiB a minute after the warm-up, or private memory at the finish
(the mean of the last three samples) more than 2 times the memory at the end of the warm-up (the mean of the first
three samples after it). It also fails when the undo history is ever deeper than the document's own step limit, or when
the rack ever holds more than six of the devices the loop adds (the loop reads them from the document each time: undo
and redo bring back and take away devices, and a list the loop kept itself drifted, so the rack grew to over a hundred
devices and the memory with it). The thread count is reported, not judged. On this loop the private memory is flat:
the numbers and the runs are in [perf/BASELINE.md](../perf/BASELINE.md), and the bounds sit about twice above the
worst short run. A longer run measures the slope better: a 120 second run has a few samples and its slope varies by
half a MiB between runs.

The nightly workflow (`.github/workflows/nightly.yml`, job `soak`) runs it on Linux with `ATOMIK_SOAK_SECONDS=900`
every night, independent of the build, and keeps the table as the artifact `soak-table` for 30 days. A red soak does
not hold the nightly publish back.

### Windowed playback soak (hand check)

The 2 to 8 hour soak with the real window and the audio stream is a check for the owner, not for CI: a machine that is
used for something else cannot run it, and it makes sound. `scripts/perf/sample-app.ps1` measures the running app but
never plays, so for a long run use its long sampling window and read the growth in its output:

1. Build the release app (`cargo build --release -p atomik-app`) and close other heavy programs.
2. Run `powershell -ExecutionPolicy Bypass -File scripts\perf\sample-app.ps1 -Scenario stress-audio-fx -Settle 60
   -Window 7200` (two hours; `-Window 28800` for eight). It starts the app with a fresh settings folder and no audio
   playback, and reports the working set and private bytes at the end of the window, the thread and handle counts and
   the UI answer times. Run it once with `-Window 600` first: a long run is judged by the difference between the two.
3. For the played variant start the app by hand with the same project, press play with the loop on, and note the
   Private bytes and handle count of `atomik.exe` (Task Manager, Details) at the start, after ten minutes and every
   hour, plus the CPU of the first and the last ten minutes.
4. Pass when private bytes and handles are flat after the first ten minutes (a rise of a few MiB over hours is the
   allocator; a steady climb is not), the CPU of the last ten minutes is within 5 % of the first ten, and no
   `NOT RESPONDING` or stall line is in the log.

## The leak loops

Creating and destroying the same thing 200 times must leave the process where it started. Two files do it, each with an
ordinary test of 20 cycles that runs in CI and an `#[ignore]`d test of 200 cycles that the nightly workflow runs:

- [crates/plugin-hostd/tests/leak_loops.rs](../crates/plugin-hostd/tests/leak_loops.rs): for each of three shells (the
  built-in `null` plugin in a child process of its own, the test CLAP plugin in a child process, the test CLAP plugin
  in this process; the sandbox in its default one-child-per-instance mode) a cycle creates an instance, runs eight
  batches through it, drops it and polls the manager until it reports the instance destroyed. After every cycle the
  manager holds no instance and the sandbox counts no live child.
- [crates/mcp/tests/leak_loop.rs](../crates/mcp/tests/leak_loop.rs): a cycle opens the factory `fx-demo` project in the
  headless session, paints a frame of the main window and closes the session.

```sh
cargo test -p atomik-plugin-hostd --test leak_loops -- --ignored --nocapture
cargo test -p atomik-mcp --test leak_loop -- --ignored --nocapture
```

A first cycle runs before the count, so that what lives as long as the process does (a loaded library, the fonts of the
text engine, the first child) is not counted. The table is read at an early cycle (5 of 20, 10 of 200), in the middle
and at the last cycle; each read waits until two reads in a row agree. The test asserts that the child processes, the
threads at the last cycle are EQUAL to those at the early one, exactly, and that the handles (file descriptors on
Linux) grew by no more than 10 (what the system opens on its own, such as the thread pool, moves a few; a leak is at
least one for each instance), where the sandbox loop counts this process and everything below it; the private bytes
are only reported. The numbers
come from the process table through `powershell` (Windows), `/proc` (Linux) or `ps` (macOS: resident bytes and no
thread or handle counts, so only the children are compared there); no `unsafe`. The loops of one file are one test,
because the test harness gives every test a thread and the thread count would follow the order tests finish in.
`ATOMIK_LEAK_TABLE` names a file the table of the 200 cycle runs is appended to (default `leak-table.txt` in the
build's test folder). The nightly workflow's job `leaks` runs both on Linux and keeps the file as the artifact
`leak-table` for 30 days. The private bytes of the session loop rise in the first 100 cycles (the allocator and the
caches fill) and are flat after them; see [perf/BASELINE.md](../perf/BASELINE.md).

## Benchmarks and the performance job

A performance claim is checked with one command per crate. The benches use `criterion` (a
dev-dependency, built without its plotting features) as the loop and print their own line per case
after criterion's report: `median 1.234 ms  p99 1.500 ms  min .. max ..  (n=21)`, the median and
the 99th percentile of 21 samples (the loop is `atomik_testkit::bench`, see
[crates/testkit/src/bench.rs](../crates/testkit/src/bench.rs)). A name filter after `--` selects
cases.

| Command | What it measures |
|---|---|
| `cargo bench -p atomik-render --bench render_batch` | Bounce time (build and render) of a generated rack, song, console, automation-heavy and large song, at workers 0 and 2 and block 256 |
| `ATOMIK_BENCH_FULL=1 cargo bench -p atomik-render --bench render_batch` | The same at workers 0, 1, 2 and 4 and blocks 64, 256 and 1024 |
| `cargo bench -p atomik-devices --bench process` | The cost of 256 batches of every built-in device |
| `cargo bench -p atomik-dsp --bench blocks` | A 4096-sample block through a biquad, a state-variable filter, a chorus and a compressor |
| `cargo bench -p atomik-model --bench document` | Save, load, validate, clone, expand, and an edit with its undo on a rack, a song and a large song |
| `cargo bench -p atomik-model --bench commands` | Add a device, an audio track, a channel, a cable and a paste, each with its undo, on songs of 10^3, 10^5 and 10^6 notes (the curves must stay flat), and an add in a rack with a full container |
| `cargo bench -p atomik-model --bench producer` | Save and load of `producer_song_doc`, a big producer project (64 tracks in 4 folders, about 1,500 clips, 40,000 notes, two inserts per channel, 8 FX returns) |
| `cargo bench -p atomik-app --bench large` | The interactive side of that project, headless at 1920 x 1080: `edit/large/move-clip+sync` (one clip move and the view sync after it) and a frame of the arrangement, the console and the rack painted into a recording canvas (`ui/large/arrangement-paint`, `ui/large/console-paint`, `ui/large/rack-paint`; scrolling frames). The first build of this bench compiles the whole app in the bench profile and takes several minutes |

The documents come from `atomik_model::stress` (`stress_doc`, `stress_song_doc`, `large_song_doc`,
`lanes_song_doc`, `console_doc`), which the `--stress` options of the app use too, so a bench and a
stress project are the same document (`producer_song_doc`, the big producer project, is for the two benches above
and tests). Benches never change what is rendered: the hash and golden
tests stay the correctness gate. To compare a change, run the bench before and after on the same
machine, twice each; the variance between two runs of one case should stay under 5 %, and a
difference below that is noise. The reference machine and the wall-clock numbers it gave are in
[perf/BASELINE.md](../perf/BASELINE.md); numbers from another machine are only comparable with
themselves.

With `ATOMIK_BENCH_ONCE` set a bench runs each scenario once and skips criterion, which is the
pass an instruction counter wants. The scheduled workflow
[.github/workflows/perf.yml](../.github/workflows/perf.yml) (weekly and by hand, never on a pull
request) runs the benches and keeps their output, counts the instructions of each bench binary
under valgrind with [scripts/perf-gate.sh](../scripts/perf-gate.sh), fails when a count is more
than 10 % above `perf/baseline-instructions.txt`, and runs `realtime_factor_release` in release.
The manual run option "inject regression" inflates the counts by 20 % to show that the gate
fails. valgrind is Linux only: the instruction gate cannot run on Windows or macOS, and until the
baseline file is committed from a first run it measures and passes. `scripts/perf-gate.sh compare`
and `inflate` need no valgrind and can be tried anywhere.

### Gates on counts and sizes

A count that does not move with the load of the machine is gated; a time, a CPU share or a resident size
is only recorded. Where each one lives:

| What | Where it is checked | Tolerance |
|------|---------------------|-----------|
| Heap operations on the audio path (a render block, a device `process`, a bounce loop) | Normal CI: every test run under `atomik_testkit::no_alloc` | None: any allocation fails |
| Heap operations of an idle UI frame | Normal CI: [idle_frame_alloc.rs](../crates/app/tests/idle_frame_alloc.rs) | None: zero |
| Child processes of each sandbox mode, threads of each child, a shared child gaining one thread per instance, nothing left behind | Normal CI: `three_instances_have_the_expected_child_processes_and_threads` in [sweep.rs](../crates/plugin-hostd/tests/sweep.rs) | Exact; the process table is read until it settles, within a bounded wait |
| Instructions of each bench binary (`render_batch`, `process`, `blocks`, `document`) | Performance workflow, job `instruction counts` (weekly and by hand, never on a pull request) | 10 % above `perf/baseline-instructions.txt` |
| Size of `atomik`, `atomik-render` and `atomik-plugin-host` (release, Linux) | Performance workflow, job `binary sizes` | 5 % above `perf/baseline-sizes.txt` |

Nothing is gated nightly: the nightly workflow builds the release artifacts only. Threads and handles of a
whole process (as opposed to the sandbox children above) depend on the system's loader and drivers, so they are
printed by the ignored `sweep` benchmark and not asserted.

Recorded, never gating: the wall-clock output of the criterion benches (artifact `bench-output` of the
performance workflow, with `runner.txt`), the compile-time report (`build-timings`), the load time, private bytes,
threads, handles and idle CPU per plugin instance (`cargo test -p atomik-plugin-hostd --test sweep -- --ignored
--nocapture`, to the terminal), and the CPU and resident size of the windowed app (`scripts/perf/sample-app.ps1`,
numbers in [perf/BASELINE.md](../perf/BASELINE.md)). The real-time factor of a demo render is the one time that
fails a job: `realtime_factor_release` must stay at least 50 times real time.

#### Baselines of the count gates

Both gates need numbers from the CI runner (valgrind and the Linux release build), not from a developer machine,
so the baseline files are made from an artifact:

1. Run the workflow on the branch with only the two baseline jobs:
   `gh workflow run perf.yml --ref <branch> -f baseline_only=true`.
2. When it ends, download the artifacts: `gh run download <run-id> -n instruction-counts -n binary-sizes`
   (each goes into a folder of its own name).
3. Copy `instruction-counts/instructions.txt` to `perf/baseline-instructions.txt` and `binary-sizes/sizes.txt`
   to `perf/baseline-sizes.txt`, and commit both.

Until a file exists its job measures, uploads and passes with a notice. After a change that grows a program or a
bench on purpose, repeat the three steps and commit the new files with the change. `scripts/perf-gate.sh sizes
compare` and `compare` need no valgrind and no build: they can be tried on two hand-made files anywhere.

The live callback keeps a histogram of its own time and of the level-barrier wait (totals since the
stream started; recording is two relaxed atomic adds and a maximum, covered by the allocation
tests). `atomik-play --stats` ends its summary with `cb_p50_us`, `cb_p99_us`, `cb_p999_us`,
`cb_max_us` and `spins_p99`, each exact to 25 %. Opening a project logs where the time went
(`opened the project in 123.4 ms (parse .., build .., devices .., compile .., submit .., sync ..)`;
`AppCore::open_stages` holds the same numbers).

## Listening check

This is a manual check. A person listens to the slice-demo render and confirms there are no
objectionable clicks, zipper noise or aliasing. No automated test replaces it. The same goes for the
guitar amp: the five setups of `atomik.guitar-amp` (a plucked or recorded guitar through each,
played live with the cabinet and the effects) are only measured by the tests, not judged.

## Plugin tests (CLAP and VST3)

Third-party plugin hosting is tested against plugins built in this repository, never against plugins
installed on the machine. `crates/testplugins/core` holds the DSP of the test plugins (a gain effect
with latency, sidechain and tail, a deterministic synth, a note effect, a 2 000-param bank that
grows a param at run time), `clap-shell` is a minimal raw `clap-sys` CLAP plugin (so the host is
tested against a plugin not written with its own CLAP library), and `clap`, `clap-bad` (init fails),
`clap-hang` (init never returns), `clap-crash` (segfaults in `create` or `process` when an
environment variable asks for it), `clap-mix` (four classes; environment variables make one hang or
abort the process (no `unsafe`), make every class slow, or make one start a helper process whose id it
writes to a file: the scanner robustness tests use it), `clap-leak` (instance counters) and
`clap-variants` (a MIDI-only
synth, a mono effect, plugins that fail at activation or return errors or NaN, plugins that ask
for restarts from inside activation or after every block, one that retitles a param) are the
libraries.

- **Building.** The tests build the libraries themselves:
  `atomik_plugin_host::testing::clap_test_plugin("atomik-test-clap")` runs `cargo build -p ...` (the
  `CARGO` environment variable, the current `CARGO_TARGET_DIR`) under a lock file in the target
  directory, so several test binaries running at once do not race, and copies the library to
  `<target>/<profile>/clap-plugins/*.clap`. A missing or unbuildable plugin fails the test loudly
  with the package named. CI builds the plugin libraries once with the workspace and sets
  `ATOMIK_TEST_PLUGINS_PREBUILT=1`: the tests then only locate the libraries and start no nested `cargo build`
  (a library that is missing is still a loud failure). The scanner tests also need `atomik-plugin-scan` built
  (`cargo test -p atomik-plugin-scan` does it).
- **Reference oracle.** The effect and synth tests compare the output of the plugin through the real
  CLAP backend and the `PluginDevice` with the DSP core run directly, bit for bit, at host blocks 1,
  64, 333, 480 and 512 and workers 0, 1, 2, 4, under the allocation guard.
- **Processes.** `plugin-scan/tests/scanner.rs`, `scanner_robust.rs` and `plugin-clap/tests/crash.rs` start
  real child processes (a scanner that is killed at a timeout, a plugin that segfaults, a plugin whose helper
  process must not outlive the scan, found by process id); `hang.rs` proves the in-process loader would block,
  which is why scanning is out of process.
- **Unsafe policy.** `plugin-host/tests/unsafe_policy.rs` fails if `unsafe` appears outside
  `plugin-clap`, `plugin-vst3`, the test plugins and the audited `fpenv.rs`, `ole.rs` and `procgroup.rs`, or
  if a block lacks a `SAFETY:` comment. The app, render and UI tests therefore cannot probe plugin libraries; they go
  through the manager and the slot's message ring.
- **VST3.** The same DSP core sits behind `vst3-shell` (a plugin shell over the `vst3` crate's
  plugin-side helpers: factory, `IComponent`, `IAudioProcessor`, `IEditController`, `IMidiMapping`,
  `IUnitInfo`, note expressions, a headless `IPlugView`, a split component/controller variant) and
  the libraries `vst3` (the four test plugins, same names as the CLAP ones), `vst3-variants` (a
  split gain, a mono effect, a 5.1-only effect the host refuses, plugins that stand a parameter for
  every controller and channel (one answers `IMidiMapping` slowly), plugins that fail to initialise,
  set up, start or process, one that returns NaN, plugins that ask for restarts from inside setup or
  after every block, one that retitles a param, and five strict ones: a split plugin that lets go of its peer
  only for the object it was connected with and never in `terminate` (alone and talking to its peer from inside
  `disconnect` and `terminate`), a component that is not an audio processor, a controller that refuses to
  initialise and a plugin whose factory answers the controller class with the component's own object; the factory
  of this library refuses the host context), `vst3-bad`, `vst3-hang`, `vst3-crash`, `vst3-leak`. The shell's
  process-wide counters (`atomik_test_counter`) also count `initialize` and `terminate` per half, controller
  objects created and destroyed, what `disconnect` received against the peer it stored, the order of the teardown
  calls, `setHostContext` calls and `createInstance` calls that came before one; `plugin-vst3/tests/teardown.rs`
  reads them. `atomik_plugin_host::testing::vst3_test_plugin("atomik-test-vst3")` builds a library
  and installs it as a `.vst3` **bundle** with the layout of the running OS. The shell announces a
  latency change itself (`restartComponent(kLatencyChanged)`), like the CLAP effect asks for a
  restart, so a test must not announce it by hand.
- **The ARA test plugin.** `crates/testplugins/ara-core` is the plug-in side of ARA, written over
  `atomik-ara-api` as a real ARA plug-in (the factory, the whole document controller table, readers, the
  three instance interfaces, an analysis thread, an archive) and strict about the host: it records every misuse
  of the interface (the thread of a call, graph changes outside an edit cycle, storing inside one, binding
  twice or after activation, regions of a playback renderer while it is active, an editor renderer given regions
  and sequences, a struct shorter than its first version, children destroyed after their parents) as a violation
  with its assert category and reports it through the host's assert function. `ara_core::reference` is the pure twin
  of its edits that renders are compared with, bit for bit. Its own tests (`ara-core/tests/lifecycle.rs`, `strict.rs`)
  drive it through its C tables with a fake host. `vst3-ara` wraps it over `vst3-shell` as two VST3 effects with an
  ARA class beside each audio class (the second writes the older archive format) and `vst3-ara-bad` as five that
  misbehave (aborts in restore or on a reader thread, never leaves `endEditing`, reports API generation 1.0 only,
  returns a short table); `clap-ara` and `clap-ara-bad` are the same plug-in and the same five over `clap-shell` as CLAP
  libraries (the library's ARA factory lists the plugins in the opposite order from its plugin factory, so a host
  has to pair them by id); the libraries export test hooks (`atomik_ara_violation_count`, `atomik_ara_set_analysis_delay_ms`).
  `plugin-vst3/tests/ara_plain.rs` loads them as plain effects in the existing host and `ara_entry.rs` walks the COM
  wiring (the class listing, `IMainFactory`, both entry points, a binding); the bare host they share (the library
  loaded as a host loads it, a document controller made through the ARA factory) is `tests/support/ara_host.rs`.
  `ara_scan.rs` pins what a scan reads of the ARA side (the static description, a class that misbehaves listed as a
  plain plugin with its reason, no ARA started or document made by the scan, plugins without an ARA class) and
  `ara_bind.rs` the binding of an instance (bound before activation with the roles it was given, a plugin without
  ARA refused and torn down by the book, a binding that cannot be made leaving nothing behind, the strict plug-in
  recording no misuse through a whole life); `plugin-scan/tests/scanner_vst3.rs` carries the same across the
  scanner process. The CLAP backend has the same three suites in `plugin-clap/tests`: `ara_scan.rs`, `ara_bind.rs`
  and `ara_factory.rs` (the factory handle of each plugin, the library kept loaded), over the bare host of
  `tests/support/ara_host.rs`; `ara-api/tests/clap.rs` pins the two CLAP tables. The host
  core's whole-life case (`plugin-ara/tests/lifecycle.rs`) and its identity and edited renders (`render.rs`) also run over
  the CLAP library (`Rig::open_clap`), `plugin-hostd/tests/e2e_ara.rs` renders in process and in the sandbox for both
  formats, and the app's graph, live-edit and plugin-list tests run over both. `ara-api/tests/layout.rs` pins
  the size and offset of every struct of the interface per architecture family. The exact frame position has
  its own cases: the engine's `time_info.rs` (the song frame
  through tempo steps and a ramp), `plugin-host/tests/device_io.rs` (the transport the plugin is given), the VST3
  transport case of `plugin-vst3/tests/process.rs` and the codec and layout tests of `plugin-ipc` (protocol 4).
  The host core has its own suites in `crates/plugin-ara`: `tests/planner.rs` (a property test: for arbitrary
  pairs of graphs, applying `plan(a, b)` to `a` through the pure twin of the plug-in gives `b`, every edit is one the
  interface accepts, the edits follow the creation and destruction order, and chains of changes hold, as the undo
  history makes them), `tests/lifecycle.rs` (the strict plug-in loaded as a VST3 library and bound through the
  VST3 backend, a whole life of a document with edit cycles of every kind of edit, sample access on and off, an
  analysis that reads every sample through the host's tables, store and destroy, with the plug-in's violation count
  at zero and the host's assert function never called; a document refused to end under a bound instance; a table
  that ends early and an old generation refused), `tests/leak.rs` (a document dropped under a bound instance is kept
  alive on purpose, in a binary of its own), `tests/access.rs` (reads exact inside, across and outside the file
  as 32-bit and 64-bit samples from two threads at once, while the plug-in's own analysis reads the same source) and
  the unit tests of the interface tables (a model update from the wrong thread, a panic in a read, bad requests, the
  archive being restored, the musical context's content), `tests/archive.rs` (store, destroy, create, restore renders
  the same bits; an older archive kind the plug-in lists restores and an unlisted one is refused before anything is
  sent; a damaged archive fails the restore inside the edit cycle, which still ends, and leaves the document failed),
  `tests/context.rs` (every bar line the plug-in derives from the tempo entries and bar signatures it read lands within
  one frame of the song's own frame, through tempo steps and a steep ramp, and again after the map changes) and
  `tests/render.rs` (a bound playback renderer driven by `render_patch`: with no edit a forced render is the asset bit
  for bit for a clip at frame 0, at an odd frame, after a tempo step, inside a ramp and for a mono source; with edits
  made in the plug-in's editor it is the plug-in model's reference bit for bit, and a patch of a sub-range leaves
  every sample outside it as it was).
- **ARA sessions in the app.** `app/src/app_core_ara_tests.rs` drives the app core's sessions (`app_core_ara.rs`)
  with the real ARA test plugin in this process, and with a scripted stand-in document where the test must decide
  when an answer arrives or when the process ends. It pins the graph that follows the song (a track, a file and an
  edit become a sequence, a source, a modification and a region; a move is one edit cycle and an undo takes it
  back; a session that is not ready sends nothing and RELOAD sends everything), the archive (one request out at
  most, the change that comes meanwhile asks again, an archive in the bundle named by its content and a second save
  that writes no file, the project's bounce equal bit for bit with the plugin missing and running), a plugin that is
  missing (plugins off, disabled, quarantined: the archive kept byte for byte through a save and the session back
  after a rescan with no restart; a compatible plugin found by archive id), a crashed process (CRASHED within one
  poll, the clips' bits unchanged, RELOAD restores the last captured archive), a crash or a refusal inside the
  restore (FAILED with the plugin's words, the archive kept), a plugin that does not answer (NOT RESPONDING, the
  frames keep running, a save asks nothing and says it kept the last archive), the undo history's hold on a detached
  edit (deactivated, brought back by an undo with what the plugin held, destroyed once the history lets go), a
  relinked source and a changed project rate, a recovery snapshot taken after an edit in the plugin (opens with the
  render out of date) and a slow analysis (frames stay under the UI's stall bound and a save does not wait for it;
  `plugin-vst3`'s `call_test_hook` sets the knob inside the library).
- **The ARA editor.** `app/src/app_core_ara_editor_tests.rs` opens the plugin's editor through the app core against
  the ARA test plugin in this process (the instance bound with the editor roles, the thread that runs it, one thread
  per open editor and none in a bounce), against a scripted document where the plugin's requests are the test's,
  and against the null backend with an editor window of its own (the plugin's own window owned by the app window,
  a slow plugin, the frame inside the app window). It pins the scope (every track of the graph, and a track
  leaving it before it leaves the plugin), the selection (clips as regions, tracks and the tracks of a lane range as
  sequences, the lane range as seconds; sent when it changes, at most once a frame, only while the editor is open,
  an empty one included; an edit made for the selection goes to the selected clip's edit only), the transport
  requests of the plugin (start, stop, locate, cycle; none of them with the setting off) and the audition (the
  plugin's tick reaches the preview voice while the song is stopped, not while it plays, not while another preview
  owns the voice; a bounce made at that moment has none of it). `plugin-ara/tests/editor.rs` and
  `plugin-hostd/tests/e2e_ara.rs` pin the scope and the selection against the plugin itself, in process and through
  the wire.
- **ARA, the rest of the deferrals.** The Edit with ARA Plugin row built from an older list is refused, never run with
  another plugin (`app_core_ara_commands_tests.rs`); the waveform peaks of a long buffer are built on a worker and a
  frame only hands them over (`app_core_ara_render_tests.rs`); an export, a share and a template carry the plugin's
  archive and the render, and the combined save notice is translated whole (`app_core_ara_tests.rs`); a crashed session
  reloads once by itself and a second crash waits for RELOAD (`app_core_ara_tests.rs`); the editor's view survives a
  close, a save and a reopen (`app_core_ara_editor_tests.rs`); `render/tests/ara_live_renders.rs` bounces a freeze, the
  stems, an export and a launcher slot of an ARA clip from the live buffers and requires the bits of a plain clip on
  the same audio. `app_core_ara_jobs_tests.rs` has one `#[ignore]` test: with `ATOMIK_ARA_PLUGIN` set to a VST3 or CLAP file it scans,
  attaches, edits, renders, saves and reopens without the plugin (the hand-check kit of the owner uses it).
- **ARA renders live.** `render/tests/ara_live.rs` bounces a song of every clip feature (gain, fades, an
  envelope, a crossfade into the next clip, reverse, a loop, a warp) on an ARA edit twice, once from the live
  buffers the app holds and once from the saved render, and requires both to equal, bit for bit and at several
  block sizes and worker counts, the same song as plain clips on a file that holds the test plug-in's reference
  audio; a buffer that starts late is read at its own offset, a buffer that does not reach a clip's span is not
  used, and a warp job of an ARA clip reads the live buffer and changes with it. `app/src/app_core_ara_render.rs`
  holds the render store (coverage and patches, the generation rule, a buffer the song holds is never written
  in place, the memory budget and the order buffers go in) and its tests in `app_core_ara_render_tests.rs` (the
  next song plays a patch, an edit's buffer follows it through undo, the warp job of an ARA clip follows the
  buffer, the readers of a clip's sound hear the render in the frames of the clip's own file).
- **ARA render jobs.** `app/src/ara_sched.rs` is the render scheduler, a pure function of the edits, what their clips
  read, what is valid, the plug-in's reports and a time the test passes in (`ara_sched_tests.rs`: twenty reports
  within a hundred milliseconds give one job after the quiet wait, a report over a running job cancels it, only what
  is read and not valid renders, a move, a loop or a warp renders nothing, the clip under the playhead goes first,
  a failed job is not retried until the edit changes). `app/src/app_core_ara_jobs_tests.rs` runs the whole pipeline
  against the ARA test plugin in this process: an edit made in the editor instance while the song plays shows CALC
  and then plays the new buffer with the transport never stopped, the buffer and the session bounce equal the
  plug-in model's reference bit for bit, twenty reports start one job, a report during a long job ends in the
  reference of every edit, trimming outward renders the missing blocks only, a save waits for the render and writes
  it once (a second save writes no file), a render that cannot be made is saved as out of date and listed once, a
  buffer the store cannot keep is written at the next frame, a recovery snapshot renders again by itself, and a
  relinked source renders again from the new audio. Tests that wait for a worker thread do so on conditions with a
  generous bound and move the frame clock by hand.
- **One suite, two formats.** `plugin-vst3/tests/{process,lifecycle,state,engine,leak}.rs` loop over
  `[Clap, Vst3]` with one `Kit` that maps the CLAP plain values the tests think in to each format's
  host values, so the host contract is checked against both backends through the same traits;
  `cross_format.rs` requires the CLAP and the VST3 effect to give the same bits (and a rack mixing
  both to bounce identically across blocks and workers), `vst3_host.rs` holds the VST3 specifics
  (proxies, buses, parameter queues, `IMidiMapping`, the state sections, restarts, the editor, edits
  made in it), `midi_proxies.rs` the controller stand-ins left out of the table and the slow plugin that keeps
  its full one. `render/tests/plugin_demo_vst3.rs` does the same for a whole project
  (`examples/projects/plugin-demo-vst3` against its all-CLAP twin). `model/tests/plugin_pinned.rs` counts every way a
  document can name a plugin param, and `app_core_plugins_proxies_tests.rs` follows a used stand-in through the
  plugin going live, a save, a load and a rescan.
- **Live equals bounce.** A bounce with plugins runs the plugin loop of `render/src/plugin_pass.rs`
  (a pre-roll, then a manager poll and a PDC recompile after every 64-frame batch); the twin tests
  in `app/src/app_core_plugins*_tests.rs` therefore settle the live side first
  (`plugin_test_support::settle_steps`) and, where a restart is part of the test, step the live
  engine one batch per frame (`stepped`), the cadence of the bounce.
  `app_core_plugins_latency_tests.rs` has the twins of a saved latency and of a latency a container
  macro moves mid-song, in both formats.
- **The ARA child.** `plugin-hostd/tests/e2e_ara.rs` runs the real child with the strict ARA test plugin and its
  variants through `SandboxBackend` and `RemoteAraDocument`: one child per song and plugin holds the document and
  every instance and the app process never loads the plugin's library (a process listing on Windows and Linux),
  two documents are two children, the same render job gives the same bits in process and in the child (and the bits
  of `ara_core::reference`), an edit's report comes before the answer that follows it, an archive stored in one
  child restores in another, a document whose child is ended is lost with a reason and a new child restores the kept
  archive, a crash inside the restore and a crash on a reader thread are the child's end, and an `endEditing` that
  never returns leaves the document NOT RESPONDING while the test goes on. Every wait is on a condition with a bound
  of a minute. `plugin-sandbox/src/tests/remote_ara.rs` runs `RemoteAraDocument` against a fake child (answers by
  id, the order of notes and answers, late answers, the end of the process, archives in parts, every bound), and
  `plugin-host/tests/manager_detached.rs` the detached instances of the manager over the null backend.
- **The live deadline test.** `plugin-hostd/tests/e2e_chain.rs` renders sandboxed plugins against a real-time
  deadline. Off CI the first render must be on time; with `CI=true` a shared runner may miss a deadline and the
  render is repeated up to five times, so a sandbox that cannot keep up still fails. The program runs with nothing
  else (see the serial programs above), and inside it the offline test and the live test never overlap. Every
  run prints which attempt was on time, and a retry is also written to the job summary of a GitHub Actions run.
- **The sandbox on every platform.** The CI job `sandbox` runs the tests of `atomik-plugin-ipc`,
  `atomik-plugin-sandbox`, `atomik-plugin-hostd` and `atomik-plugin-host` on Linux and macOS with a real
  `atomik-plugin-host` child, after building every test plugin library: on each pull request that touches
  a plugin crate or a test plugin, and on every manual run (`gh workflow run ci.yml --ref <branch> -f
  sandbox_only=true` runs it alone). `plugin-hostd/tests/e2e_variants.rs` loads every test library through
  the sandbox in both formats (a failing entry, an entry that never returns, many instances in a row, and
  each edge-case plugin, which must end up as it does in process); `e2e_gesture.rs` checks that an edit made
  in a sandboxed plugin's editor reaches the app as a whole gesture (begin, change, end).
  `e2e_restarts.rs` drives the plugins that ask for restarts through the sandbox (none from inside
  activation, a cut-off after a burst with one warning, renamed params with no restart); its in-process
  twin is the end of `plugin-vst3/tests/lifecycle.rs`, which covers both formats. A test plugin
  reports such an edit when its state is loaded and `ATOMIK_TEST_GUI_EDIT_ON_RESTORE` is `<param>:<value>`.
  A live child that misses a batch's deadline passes the dry input, so the tests that compare a live output
  process until the child keeps up (`process_settled`). Editors need a desktop and stay hand checks.
- **A slow, refused or never-ending start in the sandbox.** The built-in `null` plugins wait
  `ATOMIK_NULL_START_MS` milliseconds in `start_processing`, and `null.refuse-start` and `null.hang-start`
  refuse or never return; the test plugin libraries wait `ATOMIK_TEST_START_MS`.
  `plugin-sandbox/src/tests/start.rs` drives the processor over the fake child with a start the test holds
  and releases (late, not failed; events kept; refusal read once; stop and start in consecutive batches; reset
  before the notes; hung when it never answers), `plugin-hostd/tests/e2e_start.rs` does the same through a real
  child and device, `null_plugins.rs` and `real_plugins.rs` check the child side bit for bit, and
  `plugin_sandbox_bounce.rs` checks that a slow start leaves a bounce unchanged.
- **What a plugin tells the app.** `plugin-host/tests/message_channel.rs` stalls the consumer and checks that every
  message other than a parameter change or a log line arrives, in the order posted: flags, the queue of two threads
  posting at once, a flood of changes inside `process` next to gestures and failures, tail replacement (never across
  a begin, an end, another parameter or a message of the other road), the soft and hard caps, the reserve and the
  one order; `device_sandbox.rs` checks that a failure a full ring refused is said again; `plugin-vst3/src/out_params.rs`
  and `vst3_host.rs` (`a_metering_plugin_cannot_take_the_room_of_what_the_app_must_hear`, with the test plugin's
  `OUT_PARAMS` command) check the output-parameter rule, and `plugin-hostd/tests/e2e_out_params.rs` does the same
  through a real child (`ATOMIK_TEST_OUT_PARAMS`).
- **Real plugins** are only for manual checks (the ignored tests in `app_core_plugins_real_tests.rs`
  and `plugin-vst3/tests/real_plugin.rs`, driven by the `ATOMIK_REAL_*` environment variables, and
  `plugin_scan_fallback.rs`, which scans the folders named by `ATOMIK_SCAN_SMOKE`, run against
  plugins installed on your machine); no golden hash is ever taken over a real plugin.
- **Quick runs.** `cargo test -p atomik-plugin-host`, `-p atomik-plugin-clap`,
  `-p atomik-plugin-scan`, `-p atomik-plugin-vst3`,
  `cargo test -p atomik-render --test plugin_demo --test plugin_demo_vst3`,
  `cargo test -p atomik-app --lib -- plugin stress`.

## Key scripts and the workflow tests

Keys are tested through the registry, never through a window. The OS is a parameter (`Os::Windows`,
`Os::Mac`, `Os::Linux`), not `cfg`, so the macOS and Linux key paths run on any host.

- **Router level.** `atomik_ui::keymap::script::KeyScript` (behind the `testkit` feature) drives
  `Keymap::resolve` with chord text (`down Cmd+D`, `ctx rack`, `expect command edit.duplicate`); the
  golden listings `crates/ui/tests/keymaps/{win,mac,linux}-{standard,legacy}.txt` pin every bundled
  binding.
- **View level.** The views take a registry command (`ArrangementView::command`,
  `PianoRollView::command`, `RackView::command`) and answer
  `CommandOutcome::{Handled, Declined, NotApplicable}`;
  `crates/ui/tests/workflow_{arrangement,piano_roll,rack}.rs` assert the actions, the tool state,
  snap, zoom and follow of each command, and the gestures of every tool with the modifier roles
  held. `workflow_snapshot.rs` holds the display-list goldens of the toolbars and the create-mode
  browser (`ATOMIK_UPDATE_GOLDEN=1` regenerates them).
- **Shell level.** `crates/app/src/shell_workflow_tests.rs` builds a headless `Shell` (a
  `NullBackend` session), presses chords with `event_for(os, "Ctrl+Return")` and asserts documents,
  transport position, layout, focus and the status line: the transport and numpad keys, the tools,
  zoom and follow, the pane keys and the Mac secondaries, the create keys, remaps that shadow or
  unbind a chord, the legacy profile, the one-time notice. Tests that touch `workflow.json` use
  their own temporary settings folder, never the real configuration directory.

The keymap table test `every_legacy_key_is_unchanged_in_standard_or_a_listed_move` checks every
legacy binding against the standard profile (a reviewed constant lists the moved keys), and a shell
test binds the commands that are not handled and asserts they change nothing
(`auto_route_does_nothing_without_a_selected_device_or_in_a_time_view`).

The clipboard, rack selection and context menus add three layers on the same pattern.
`crates/ui/tests/clip_multiselect.rs` (Shift and Ctrl clicks across tracks, the rubber band, a lane
drag, a Ctrl copy drag and a group drag applied to a real `Document` so the undo steps are counted),
`crates/model/tests/move_clips.rs` (`MoveClips`: lane rule, copy ids, rejections, one merged step
for a group drag), `crates/ui/tests/workflow_selection.rs`, `workflow_arrangement_selection.rs` and
the selection tests in `workflow_piano_roll.rs` drive the views with pointer events and commands
(toggle and range roles per OS, select all, the neighbour keys, delete, duplicate, join, the group
drag, the context-menu requests). `crates/app/src/app_core_clipboard_tests.rs` runs the clipboard in
the app core with the recording sink (every paste is one undo step and compared as saved text; the
clipboard survives New and Open; a cross-song paste registers its assets). `crates/app/src/workspace_tests.rs`
pastes audio clips into another open song (the file is copied into its bundle and loads, or is listed missing,
or, from a song at another sample rate, is converted on a worker into the bundle of the receiving song while the
original file stays byte for byte as it was), drags clips and devices from one song's window onto another's
(the first song keeps everything, the second gets one undo step, neither clipboard is touched), keeps the recent
list and the library the same in every song, and recovers a crashed song's snapshot.
`crates/model/tests/snapshot_rate.rs` rewrites clip, take and device snapshots for another rate (copies,
scaled frames, refusals) and `crates/ui/tests/song_drag.rs` covers what the views say about a drag they carry.
`crates/app/src/shell_clipboard_tests.rs` presses the clipboard chords and right-clicks in a
headless `Shell` on Windows and macOS, checks the menu items, their enabling and the derived
shortcut text, runs a seeded random gesture script (no refused command, undo returns the empty rack)
and holds the display-list goldens of the menus (`rack_context_menu_*`, `arrangement_context_menu_*`
in `crates/app/tests/golden`, `rack_selection_*` and `rack_group_drag_1x.json` in `crates/ui/tests/golden`).

The creation chain has `crates/model/tests/workflow_create.rs` (the rules table: instrument with
channel, track and arming, no track for an audio-only device, no channel for a silent one, the
options, effects onto a channel, a return, a device or nothing, the master seam, auto-route,
disconnect, delete bridging; one undo step and byte-identical redo each), `workflow_create_props.rs`
(random create, auto-route, disconnect, delete, undo and redo sequences compared as saved text),
`crates/ui/tests/workflow_create.rs` (the commands the browser and the rack emit, Shift and Alt),
`crates/app/src/app_core_create_tests.rs` (arming and selection in the core, the auto-armed list,
live equals bounce for a created project) and `shell_create_tests.rs` (key scripts on three
operating systems, the Workflow setting, the menu item).

The master section and Audio I/O are covered in the app by
`crates/app/src/app_core_starter_tests.rs` (File, New is the starter and Open never creates a
master; the status text after a create with the master selected; the host channel counts reaching
the lamps; the Audio I/O meter feed on a recording sink and on a real offline engine, including the
clip latch and the console not losing the peaks the feed read; the track input cables; live equals
bounce for the starter with an instrument and a send effect, and with the meter feed running every
block; the example project opens as it is), `shell_console_tests.rs` (the one-time notice, File, New
through the shell), `shell_create_tests.rs` (a new project as key scripts on three operating
systems, the ninth effect), `cli.rs` (the start document) and `crates/app/tests/smoke.rs` (the app
starts with the starter project and paints it); in `atomik-render`,
`crates/render/tests/master_demo.rs` generates and checks `examples/projects/master-demo`
(regenerate with
`ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test master_demo regenerate`).

## Markers and ranges

`crates/model/tests/markers.rs` covers the commands (sorting, validation, undo, drag merging),
project format 14 (canonical save, version 13 files, JSON-path errors) and the previous and next
marker helpers. `crates/ui/tests/markers.rs` drives the arrangement with pointer events and commands
(adding, dragging, renaming in place, ranges, the loop from a range, the context-menu commands, the
list) and holds the pure edits; `cargo test -p atomik-ui --test markers -- --ignored` writes a
preview PNG to `target/preview`. `crates/app/src/shell_marker_tests.rs` presses the keys in a
headless `Shell` (the `Text` context while a name is typed, the View toggles and the saved view
state, the menus), and `app_core_marker_tests.rs` checks that a marker edit is one undo step and
that the recording sink hears nothing of it.

## Deep zoom and vertical zoom

`crates/audio-file` tests `raw_min_max` against the peak buckets over the same frames (and the
edges: before 0, past the end, NaN). In `atomik-ui`, `timeline.rs` holds the grid tests at extreme
zooms (a readable step at every zoom from the deepest to far out, no zero step or runaway line count
for zero, negative, NaN and infinite zooms, thinned lines for a range far too long, the divisor
chain of the steps) and the snap tests (the exact tick steps of the triplets, triplet rounding that
restarts at bar lines and follows a meter change, Grid following the visible grid); `wave_paint.rs`
tests which source a zoom picks, that sample columns equal pyramid buckets where both are exact, the
line mode threshold and `line_frames`; `crates/ui/tests/deep_zoom.rs` paints the arrangement, the
sample editor and the slice editor at deep zoom (the line and the dots, no line without samples, the
paint cost bounded across zooms, samples placed at their real time);
`crates/ui/tests/vertical_zoom.rs` covers row heights and the zoom limits, the header edge drag (one
merged undo step, the zoom, the limits, Escape, double-click), Alt+wheel anchoring, the commands,
clips and buttons hit at heights from 24 to 400 px, painting at both extremes and the piano roll's
key zoom (anchoring, notes, keys and the pencil at every key height).
`crates/model/tests/track_heights.rs` covers the commands, undo, drag merging, validation and
project format 15; the app tests (`shell_workflow_tests.rs`, `ui_state.rs`,
`app_core_audio_tests.rs`) check the keys, the saved zooms and that RAM assets, and only those, hand
their samples to the views.

## Scales, chords and fold

`crates/core/src/theory.rs` tests every scale's intervals, the modes as rotations of Major,
nearest-key rounding with its ties at both ends of the keyboard, degree stepping across octaves and
at keys 0 and 127, `degrees_between` as the inverse of `step`, every chord and inversion, the
diatonic chords of C major and A minor, and detection, and `crates/model/src/theory.rs` pins the
moved implementation against a plain reference for every scale, root and key
(`theory_core_matches_model_for_every_scale_and_key`) and the allocation-free chord helpers against
the `Vec` ones for every kind and inversion. `crates/devices/src/note_fx/tests.rs` covers the note
router (an Off releases what its On emitted after a param change, reference counts, ascending
`close_all`, stop, locate and loop-wrap sequences, a random-script property test that nothing hangs
or doubles), the player bypass and the capacity-safe emitter. `crates/model/tests/clip_scale.rs`
covers `SetClipScale` (undo, chromatic as none, note clips only, split, duplicate, join) and project
format 16 (canonical round trip, every kind, version 15 files, JSON-path errors). In `atomik-ui`,
`key_rows.rs` and `chord_edit.rs` hold the row mapping and the pure edits with exact ticks
(chordify, every arpeggio pattern with octaves, gates and triplet steps, the pinned random sequence,
strum up and down), `context_menu.rs` tests submenus (hover, click, nesting, the side they open on,
the release of the opening press), and `crates/ui/tests/piano_roll_scales.rs` drives the roll
through a real `Document`: the scale commands, the scale bar, hit testing, drawing, dragging, band
select, audition and the key zoom in both folds, snap to scale for the pencil, drags and transposes,
conform, the chord stamp (audition, drag to length, Escape, merging with existing notes), and
chordify, arpeggiate and strum with undo as one step; `seq_snapshot.rs` holds the display-list
goldens of a scale and the two folds (`cargo test -p atomik-ui --test seq_preview -- --ignored`
writes PNGs). In `atomik-app`, `context_menus.rs` checks that every item of the scale and chord
menus is a registry command with an argument it takes, and `shell_scale_tests.rs` clicks through the
menus and the scale bar in a headless `Shell`, presses `Shift+S`, `Shift+F` and `Shift+C`, checks
the saved window state and holds the golden of the notes menu with its submenus open.

## The Character effect in the app and the bounce

`crates/app/src/app_core_character_tests.rs` holds the app half of the Character tests: the four
meter values reaching the view (recording sink and a real offline engine, the inner Character of a
container by path key), the tiered latency published by the real engine (no epoch bump inside a
class, one at the end of a fade across the classes), the routing recompile on a class change, and
the live twins of the `character-demo` bounce (host blocks 64, 480 and 512; a preset change across
the classes made through the app; undo, redo and an engine restart; a class change driven by a song
lane, stepped one batch per frame like the bounce loop). A live twin must start from a cold engine:
devices keep free-running state, so an engine that rendered idle frames before Play no longer equals
a bounce bit for bit. In `atomik-render`, `tests/character_demo.rs` generates and checks the example
project (`ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test character_demo regenerate`;
determinism across host blocks 64, 333, 480, 512 and workers 0, 2, 3) and `tests/character_pdc.rs`
aligns identical clicks through a Character in both latency classes and across a class change in the
middle of the song (the regression test of the bounce that did not follow the engine's latency
epoch). `--stress-character` is tested in `stress.rs` (structure, preset cycle, class changes under
load, determinism, combination with the other loads) and `cli.rs`.

## The guitar amp

`crates/dsp/src/amp/tests.rs` tests the blocks one by one (the preamp is linear at gain 0 and
saturates at gain 10, the clips make even and odd harmonics as designed, the tone knobs move their
bands and load each other, sag squashes a loud burst and recovers, presence and depth shape the
ends, the three cabinets roll off the top and are about equally loud, `Off` is a wire, a switch of
cabinet glides without a click) and measures aliasing: a 5859.375 Hz sine (bin 1000 of 8192 at 48
kHz, so its harmonics fall on bins and whatever sits between them folded back) through the preamp
and power amp is at least 10 dB cleaner at 4x than at 1x and below −45 dB.
`crates/devices/src/guitar_amp/tests.rs` repeats the measurement through the whole device (below −40
dB with the cabinet off) and tests the descriptor, the setup table against the descriptor (every
param once, in range, the first setup equal to the defaults), the gate, the cabinets and mic, the
effects and the tempo sync, the exact dry signal of a zero mix, the mono input rule, determinism at
44.1, 48 and 96 kHz and extreme and non-finite params; the generic tests of `lib.rs` run the device
under the allocation guard, and `qa_devices.rs` runs random params. The app half is
`crates/app/src/app_core_setups_tests.rs` (choosing a setup is one batch and one undo step, from the
UI path too) and the UI half `crates/ui/tests/guitar_amp_panel.rs` plus the panel goldens in
`fx_panels.rs`.

`crates/render/tests/guitar_amp_demo.rs` bounces a synthesised guitar (Karplus-Strong plucks and a
faint hum, generated by the test with IEEE arithmetic only, so no audio file is committed) through
each setup with the engine's host input: it checks the level match, bit-identical output at every
host block size under the allocation guard, that the setups differ, the gate, the delay and reverb
tail and the stereo width, and a fingerprint (`golden/guitar-amp.fingerprint.json`, the RMS per half
second, ±0.5 dB on every platform). After an intentional change to the sound, listen to the five
renders and regenerate with
`ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test guitar_amp_demo fingerprint`. `fx_pdc.rs`
checks that the amp's 35 frames of latency are compensated.

## QA with the MCP server

[MCP.md](MCP.md) describes `atomik-mcp`, a development server that gives an MCP client the checks a
person does by hand: bounce a project or patch and compare it with an earlier render, measure a WAV
(levels, silence, loudness windows, spectrum), and drive a headless `Shell` (menu commands, pointer,
keys, the texts the UI draws, PNG screenshots, undo, save, a bounce of the open document, and
`session_meters`, which reads the spectrum and phase meter devices at a position of the song). Use
it for the QA of a change before review, and to keep the evidence; it does not replace the tests of
this page, and a behaviour it shows is worth a headless test.

`crates/mcp/tests` tests the server itself: `protocol.rs` (the handshake, the tool list, the
JSON-RPC errors, the real binary over stdio), `stateless.rs` (every stateless tool against the
example projects: bounces bit-identical across host blocks 64, 333 and 512 and worker counts 0 and
2, a changed patch caught against its reference, the plugin refusal, the path policy for reads,
writes and `..` through a folder that does not exist yet) and `session.rs` (every session tool
against a real headless shell: commands and their toggles, undo by command and by chord, the discard
confirmation, the dialog requests, pointer and key input, texts at two scales, screenshots, save and
read back, and a session bounce that equals the bounce of the same file and hears an edit). The
analysis maths (levels, silence, windows, spectrum, comparison) has unit tests in
`crates/mcp/src/analysis.rs`.

## Project rate and channel counts

`crates/model/tests/rate_convert.rs` covers `Command::ConvertSampleRate` (ticks kept, frame positions
scaled, one undo step with undo and redo, a saved and reloaded project, every refusal) and
`SetOutputChannels`. `crates/audio-file/tests/bundle.rs` checks the resampled copy against an ideal
tone at 44.1 and 96 kHz. The app side is `crates/app/src/app_core_rate_tests.rs` (a new project at
each rate, a conversion of a project with audio, the transport tick kept across the engine restart
of a rate change, the channel counts). Hand check: a device that lacks 48 kHz runs a 44.1 kHz
project, and File > Convert Sample Rate during playback keeps the playhead.

## Relinking missing audio

`crates/model/tests/relink.rs` covers `Command::RelinkAsset` (every reference kind swapped, a
container's inner sampler included, one undo step with undo and redo restoring the document byte for
byte, the sync ops, every refusal, a replacement too short for zones or a clip offset, a saved and
reloaded project) with a property test over random relink, undo and redo runs. The app side is
`crates/app/src/app_core_relink_tests.rs` (a different file replaces the asset with the clips
loading, a non-silent bounce that is the same on every run, save and reopen without missing files,
undo bringing the missing list back and redo clearing it, the same audio restoring the file with no
document change and no undo step, a folder search matching by name in any case through nested
folders and leaving the rest, a file that does not decode reported by name, the sampler editor's
missing flag following relink, undo and redo), `audio_relink.rs` (the bounded, deterministic scan)
and `shell_relink_tests.rs` (the menu item enabled only while audio is missing, the panel, LOCATE...
and SEARCH FOLDER... as platform requests, Esc). `crates/ui/tests/relink_panel.rs` covers the
panel's paint, its buttons, scrolling and a small window, and `crates/mcp/tests/session.rs` drives
`session_relink` (argument validation, path policy, the end-to-end flow with a bounce, asset choice
by name, a folder search).

## MIDI files

Each layer has its tests. `crates/midi-io/src/smf_tests.rs` reads hand-made files (running status,
velocity 0, every channel message, meta events, whole SysEx messages read and packets or escapes
skipped, unknown meta skipped, RIFF-wrapped files,
truncated chunks), refuses the malformed ones with the right error (type 2, SMPTE, no header, no
track, a data byte with no status, a five-byte delta) and runs property tests that feed random
bytes, random track bodies and mutated or truncated valid files to the reader (it must never panic)
and write-then-read random files. `crates/app/src/midi_file_tests.rs` holds the conversion: a clip
and a whole song (tempo steps, meter, markers, controllers of every kind, off-grid ticks, a clip
length that is not a bar) exported and imported back equal, loops and muted notes in the export,
overlapping notes of one key, a ramp as a staircase, a linear controller sampled, the type 0 split
by channel with a different division, the note repairs (retrigger, zero length, hanging note, stray
note-off), controller clean-up, tempo, meter and marker mapping, files with no notes, SMPTE and
clamped huge ticks, and since the follow-ups the export resolution (the division written, ticks
rounded, a note shorter than a file tick kept or a crowded one dropped, the conductor track scaled, a
round trip of grid-aligned music at 960 and 480), range markers written as a start and an end marker,
and program changes, bank selects (CC 0 and CC 32 lanes) and SysEx surviving a clip and a song round
trip, with the last program of a tick winning and the limits of a clip. `crates/model/tests/midi_data.rs`
covers the clip data (sorted on add, refusals, the optional project fields, flattening through offset,
loop and hiding, join and loop conversion). `crates/model/tests/midi_import.rs` covers `ImportMidi` (one undo step, unarmed
tracks and names, tempo, meter and markers, the song end, every rejection leaving the document
alone). `crates/app/src/app_core_midi_tests.rs` and `shell_midi_tests.rs` run the commands on a
headless core and `Shell`: what an export picks, a song written to a file and imported into a new
project, one clip on a selected track, new tracks at the playhead, bad, truncated and corrupted
files (the document stays valid), the menu entries and their enabled flags, the dialog requests and
a file dropped on the window, on a note lane and below the tracks, and a MIDI file loaded from the
browser. The QA server's `session_midi` has a test in
`crates/mcp/tests/session.rs`.

Hand checks, not automated (they need another program or a real window):

- Export a song from the app, open the `.mid` in another DAW or a notation program and check the
  tempo changes, time signatures, markers, track names and the notes; then import a file made there
  (and a type 0 file with drums on channel 10) and listen to it.
- Drag a `.mid` from the operating system's file manager onto the arrangement and onto the rack, and
  check the hover and the new tracks.
- Import a long, dense file (a few hundred thousand events) and check that the window stays
  responsive and that undo removes it in one step.
- Try File > Import > Import MIDI with a note track selected and with nothing selected, and the three Export
  MIDI entries with and without a selection, in the in-window menu and, on macOS, the native one.
- Export a song at 960 and at 480 (File > Export > MIDI Export Resolution) and open the files in a hardware
  sequencer or a notation program that dislikes 15 360: the division, tempo and note positions must
  match. Import a file with program changes and SysEx from another program and export it again: both
  must be in the new file.

## Player stacks

`crates/model/tests/player_stack.rs` covers `CreatePlayer` (cables, the entry, the rack column, one
undo step, the plain add), the second player, deleting players with and without bridging, pasting a
track, the stale entry and format 31 (round trip, version 30 files, refusals).
`crates/render/tests/player_stack.rs` checks the engine input (notes to the entry, automation with
the instrument, two tracks at one player), that a bounce and a freeze through a stack equal the
edited clip bit for bit at blocks 64, 333, 512 and 1000 and workers 0 to 3, and that a stale entry
plays the track's own device. The app tests cover the live keyboard, the audition, the song the
engine receives and recording; the UI tests the browser (Shift, the setting, rack drops).

Hand checks, not automated:

- Select a synth, add an arpeggiator and a note filter from the browser, hold a chord on a MIDI
  keyboard with the track armed and listen to the stack; delete the middle player and hear the rest
  keep playing; undo the creation and check that the rack, the cables and the entry are back.
- Record a few bars through an arpeggiator on an armed track: the clip holds the notes you played,
  not the arpeggio. Freeze the track and compare with the live sound.

## Note lanes

Each layer has its tests. `crates/model/tests/note_lanes.rs` covers the four commands (one undo step
each, every refusal changing nothing, a proptest that random adds, removes and moves keep the lanes
contiguous and undo restores them), `ClipMove.lane` and `PasteClips.lane`, and the flattening (a
proptest that splitting a lane's clips across lanes flattens identically, mute, the tie rule). The
project tests round-trip format 30 byte for byte and refuse each bad shape. `crates/render` bounces
two lanes bit for bit like one lane, silences a muted lane, renders a muted lane's clips in Bounce
in Place and leaves it out of a freeze, and `crates/engine` checks chase from a second lane.
`crates/ui/tests/note_lanes.rs` drives the rows, headers, mute button, chip, selected lane, clip
creation on a lane, drags between lanes, rename and the lane commands; the app tests record to the
selected lane (and fall back when it is deleted), import and paste on it, open a third-lane clip in
the piano roll and export MIDI with lanes merged; the MCP tests read the lane fields and add, rename
and mute a lane in a session.

Hand checks, not automated:

- Add three lanes to a track, record a different part on each (pick the lane by clicking its
  header), mute and unmute lanes during playback and listen to the merge.
- Drag clips between lanes and tracks with different lane counts and check the drop highlight, in
  the dark and light themes and at the smallest and largest track heights (the chip on lane 0 must
  hide when the row is short).

## Track organisation

Each layer has its tests. `crates/model/tests/organise.rs` runs the eleven commands through a
`Document`: grouping gathers the tracks at the first one and is one undo step, nesting and its depth
limit, ungrouping into the parent, every refusal changing nothing, `MoveTrack` and `MoveGroup` (a
track passing its neighbour, leaving a folder at its edge and entering one, a folder jumping a track
or a whole folder, a single track leaving its folder taking the folder with it, the quiet ends of
the list, `can_move_track` and `can_move_group` agreeing with the commands), colours and comments
(limits, clearing, undo), folded lanes and open take rows, a removed track keeping its entries for
undo but not in the file, a document that breaks the one-block invariant read defensively, batching
colours and folds into one step, and project format 22 (canonical round trip, a committed golden
`tests/golden/organised_project.json`, a version 21 file loading unchanged, every new field unknown
before 22, bad folders, parents, loops, empty folders, split blocks and comments refused with their
JSON path, and save and load after each step of a command sequence).
`crates/render/tests/organise.rs` bounces a song before and after folders, colours, comments, folds
and moves, at any block size and worker count and through a saved project, and checks that muting a
folder's tracks in one batch is muting each track. `crates/ui/tests/organise.rs` drives the
arrangement (shift-click selection and Group Tracks from headers or clips, the folder row's place,
collapsing and the rows that leave the layout, double-clicks, the buttons as one batch, typing a
name and a comment in place, the tooltip, colours, the lane chevron and the strip, fold lanes, take
rows kept in the song and following undo, the move keys, Ungroup and Delete on a folder, the context
menu request, the menu state, every height preset including Fit at three zooms) with a display-list
golden (`arrangement_folders_1x.json`) and an ignored PNG preview
(`cargo test -p atomik-ui --test organise preview_png -- --ignored`, written to `target/preview/`).
`crates/app/src/shell_organise_tests.rs` covers the Track menu and its state, the keys, the typed
edits through the `Text` context, the header and folder row context menus (choosing a colour and a
height), the presets and a saved and reopened project; `context_menus.rs` and `commands.rs` check
the menu specs. The MCP tests cover the inspection and a folder driven by the pointer, commands and
keys.

Hand checks, not automated (they need a real window):

- Group a few tracks, collapse and expand the folder, rename it (and a track, by double-clicking its
  name in the header), nest a folder in another and check that the headers of the tracks inside are
  indented one step per level while the clips stay put, drag the window narrower and check the
  folder row and the headers at the default, the smallest and the largest track heights, in the dark
  and light themes.
- Shift-click and ctrl-click headers, then try Group Tracks, the move keys (Ctrl+Shift+Alt+Up and
  Ctrl+Shift+Alt+Down are free on your OS and keyboard layout) and the Track menu, in the in-window menu
  and, on macOS, the native one.
- Type a long folder name and a long comment, press Escape and Enter, click away while typing, and
  hover the note mark of a comment near the right edge of the window.
- Fold and unfold automation lanes, record automation into a folded lane, and open and close take
  rows, saving and reopening the project in between.
- Open a large project with many tracks and a few folders and check that scrolling and the Fit preset stay responsive.

## Audio editing

Each layer has its tests. `crates/model/tests/audio_editing.rs` covers the crossfade rule (the tail
region and the two gains, constant power for equal power and flat sums for linear, a clip inside
another or with the crossfade off staying a hard cut, a zone ending where a later clip covers the
later clip, `crossfades()` agreeing with the regions, the fades and gains on top), reversed regions
(the start of the span, a cut head and tail), the envelope (amplitude ramps, held outside,
validation by the commands, the two halves of a split sounding as the whole, a reversed split),
`StripSilence` (pieces, ids, source offsets, fades, one undo step with redo, a reversed clip, every
bad piece list refused), the detector and normalise maths, batching audio edits as one undo step,
and project format 23 (round trip, defaults omitted, version 22 files hard-cut and refusing the new
fields, bad fields with their JSON path). `crates/engine/src/audio.rs` and
`crates/engine/tests/audio_editing.rs` (under the counting allocator) check the polynomial fade
shapes, the gain block against the model's reference, reverse (including a region that starts past
the asset end), envelopes, equal-power and linear crossfades by closed form, and that a streamed
asset plays reverse, envelope and crossfade bit for bit like the memory asset at two block sizes
with the asset streamed, in memory, and mixed. `crates/render/tests/audio_editing.rs` bounces every
fade shape against the model's regions, an equal-power crossfade (and that it is click-free where a
hard cut jumps), reverse through the console, clip gain with an envelope (no steps), strip silence
keeping the sound in place, and one song with every edit at any host block and worker count and
after a save and load. **Old projects are bit-identical:**
`crates/render/tests/fixtures/audio_v22.atomik` is a version 22 project (gain, fades and overlapping
clips) written before audio editing; it loads as hard cuts and its bounce has the same bytes as the
code before this change (a SHA-256 checked on Windows x86-64, like the demo golden; everywhere, the
same file with only the version bumped changes the overlap alone).
`crates/ui/tests/audio_editing.rs` drives the arrangement (the pencil, dragging, removing and
cancelling envelope points, reversed trims, the left trim shifting the envelope, the crossfade zone,
every command and its menu state, the registry entries) and the strip silence panel;
`crates/app/src/app_core_audio_edit_tests.rs` runs normalise and strip silence through the core with
real files (the span a clip plays, one undo step for several clips, the pads and fades in
milliseconds, a reversed clip, every refusal saying why), and `shell_audio_edit_tests.rs` the menu
items, the panel and its settings. The keyboard cheat sheet, the keyboard settings goldens and the
clip context menu golden are regenerated (`ATOMIK_UPDATE_GOLDEN=1`).

Hand checks, not automated (they need a real window and your ears):

- Drag the fade handles of a clip, change the shape from the Audio menu and listen for clicks at
  each end; overlap two clips of different material and listen to the crossfade with equal power,
  linear and off, then move and trim the overlap.
- Draw a gain envelope with the pencil on a clip, play it, zoom deep into a point, trim the left
  edge and move the clip, and check that the envelope stays on the sound.
- Reverse a clip with fades and an envelope, trim both edges, split it and play it; reverse a
  streamed (large) file and a short one.
- Normalise a quiet clip and a clip that already peaks at 0 dBFS; strip silence from a spoken
  recording at a few thresholds and listen for chopped word starts and clicks at the cuts, with the
  pads and the fade at several values, and undo it in one step.
- Open an old project with overlapping clips and check that it still plays the same hard cuts.

## Time-stretch and warp

Each layer has its tests. `crates/dsp/src/stretch/tests.rs` covers the engines on signals with a
known answer: a 440 Hz sine stretched to 0.5x and 2x keeps its pitch and level in Beats and Tonal
(the dominant bin of an FFT, within 1%), Repitch moves it with the speed, a pitch shift of +12, -12
and +7 semitones moves the dominant frequency and keeps the length, ratio 1 is the identity (exact
for Repitch, 1e-3 for Beats, 0.02 for Tonal on a chord with noise), an impulse train of noise bursts
in Beats mode keeps every hit within 3 ms of where the map puts it with no pre-echo at 0.5x, 2x and
0.8x, stereo channels of different pitches stay apart, a tempo-ramp map keeps the pitch, noise
through odd maps (starting before the source, standing still, running past the end) stays finite and
bounded in every mode, silence and empty input give silence, and the result is repeatable and a
cancel returns `None`. `crates/model/tests/warp.rs` covers the settings and their checks, undo of
`SetAudioClip` with warp, reverse and warp combining (the reversed job, the format round trip), the format (round trip, canonical,
default omitted, bad fields with their JSON path, version 23 refusing the field and loading without
it), the time map through a constant tempo, a tempo step and a ramp (every knot on the beat map,
monotone), markers (straight between, source tempo outside, the inverse), a split keeping the sound
where it was (right half and markers), the render jobs on regions (the real-time fallback fields, a
cut region's `clip_pos`), audible jobs only, transposition without warp, `bpm_for_beats`,
`estimate_bpm`, and `quantize_audio` (hits land on the grid at strength 1, half way at 0.5, unmoved
at 0, the ends pinned, tempo-map aware, every refusal). `crates/render/tests/warp.rs` bounces: a
loop squeezed to the song tempo keeping its pitch (Beats and Tonal) with silence after the clip,
Repitch changing pitch by the tempo ratio, a +12 transposition keeping the length, clicks staying on
the beats across a tempo change, a bounce bit-identical across runs, host blocks and workers, warp
settings that are present but off changing no bit, the dry fallback and the buffer in the song
input, and a saved project. **Projects without warp are bit-identical:** the version 22 fixture of
audio editing (`crates/render/tests/fixtures/audio_v22.atomik`) keeps its SHA-256, and every example
project and golden moves only by the version line. `crates/ui/tests/warp.rs` drives the commands
(toggle, mode, transpose clamps, reversed clips left alone, registry and menu items), the left trim
of a warped clip through the map, the `W` mark and marker lines in the display list, and the warp
panel (stepping and clamping, /2 and x2, the two-octave limit, APPLY, DETECT and CLOSE, the
picture). `crates/app/src/app_core_warp_tests.rs` runs the cache and the commands with real files:
APPLY as one undo step, a reversed clip warped and transposed, Warp Loop as N Bars (tempo, clip length, the 999
BPM limit), the tempo estimate on click tracks at eight tempos, a reversed clip warped from its audio and as bars,
Quantize Audio on a reversed clip, Warp to Song Tempo and DETECT finding 100 BPM in a click track (and the
song tempo, with a message, in a flat file), Quantize Audio putting late hits on the grid, the song going out dry at
once and again with the buffer when the worker is done, a tempo edit replacing the buffer, warp off
emptying the cache, and an undo cancelling the render; `shell_warp_tests.rs` the menu items and ids,
the commands from the menu with undo, and the panel through the shell. The keyboard cheat sheet and
the goldens are regenerated (`ATOMIK_UPDATE_GOLDEN=1`). `crates/mcp/tests` check the warp field of
the inspection and the menu commands.

Hand checks, not automated (they need your ears):

- Import a drum loop recorded at another tempo, Warp Loop as 2 Bars, and play it against a click at
  several song tempos, up and down by 30%: the hits stay on the click and keep their snap in Beats
  mode; compare Tonal and Repitch. Draw a tempo ramp under it and listen for flams, smeared hits and
  clicks at the seams between hits.
- Warp a sustained pad, a chord progression and a vocal in Tonal mode at 0.5x, 0.75x and 1.5x and
  listen for phasiness, warble and the loss of the low end; transpose them by a semitone, a fifth
  and an octave and listen for the missing formants (a vocal does sound like a chipmunk or a giant:
  the formants move). Then press KEEP FORMANTS in the audio clip editor's Overview mode: the pitch stays,
  the character comes back (the preview of a clip still rendering plays it without); try SHIFT of plus and
  minus 4 semitones, and STEREO LINK on a wide stereo pad (the image should not drift or collapse).
- Record two or three takes over a part (loop recording), press COMP in the audio clip editor, press on each take to
  hear it, drag ranges from different takes into the comp, listen to the crossfade at the cuts (XFADE - and +), move a
  range with Up and Down, then FLATTEN COMP: the new clip must sound the same as the comp did, and one undo must give
  the takes back.
- Transpose a bass line down an octave in Beats and Tonal and listen to its attacks. Transpose a drum loop up and down.
- Quantize Audio on a loosely played drum recording at 1/8 and 1/16 at 100% and 50%, listen for
  flams and double hits, and undo it in one step; trim and split a quantized clip and check that the
  hits stay where they were.
- Change the tempo while playing with a warped clip: the clip keeps time at once (it never plays
  unwarped, and a Beats, Tonal or transposed clip keeps its pitch while it waits), a CALC chip shows
  on its header until the warped buffer takes over (listen for a click or a jump in pitch at the
  switch, there should be none; the preview is a little rougher than the buffer); drag a warp
  marker and a tempo ramp point while playing and listen for gaps; open a big project with many
  warped clips and watch the memory the cache uses.
- Open an old project and check that it sounds the same.

## Exporting audio files

`crates/dsp/src/dither.rs` has the maths of the requantiser (plain rounding is exact on every code,
half to even and clipping; TPDF noise has a triangular distribution with zero mean, one LSB at most
and a power of one quarter LSB squared; a constant below one LSB comes out unbiased where rounding
loses it; the same seed gives the same bits and each channel has its own stream; shaped dither has a
negative lag-1 correlation of its error where plain TPDF has none; a clipped sample does not run
away). `crates/render/src/wav.rs` covers the 16-bit writer (header, round trip within the dither, no
dither when asked, seeded bytes, 24-bit not dithered and equal to `pcm24_from_f32`, float untouched,
and the files read back by `atomik-audio-file`). `crates/render/tests/export.rs` is the proof of the
range and the format on the demo project: the song export without a tail is the first End frames of
the bounce **bit for bit**, with a tail it never ends before the End and ends where the output falls
under the floor or at the cap, a muted song gets no tail, a loop is exactly the frames between the
locators (and equals that slice of the bounce) with no tail, an empty loop or a tail out of range is
refused, 16, 24 and 32-bit files have the right header and match the bounce within 1.5 LSB, 0.5 LSB
and exactly, the same project exports the same bytes, other sample rates give
`round(frames * rate / project rate)` frames, a stopped export leaves no file and keeps the one that
was there, and progress is reported. `crates/app/src/app_core_export_tests.rs` runs the worker (a
song and a loop export at another rate, the engine and the document untouched, one export at a time,
a cancel that leaves no file, the mapping of the panel values to the render) and
`crates/app/src/shell_export_tests.rs` the flow (the menu items and commands, the file request and
the proposed name, the options and progress panels, the choices saved in `export.json` and restored,
CANCEL and Esc, the items disabled while an export runs); `crates/ui/tests/export_panel.rs` the
panel itself. The compressed formats run through the fake tool, so no test needs FFmpeg: the argument list of each
format and quality, the tags (quotes, line breaks, a leading dash) and the rate the format holds are tests of
`crates/video/src/encode.rs`, with the cancel and the failure leaving no partial file; the app core tests export a
song, a loop and a selection as MP3, AAC and Opus (the file, the arguments, the tags from the song information, the
temporary WAV removed), cancel before and during the encoder, a failing encoder and a missing FFmpeg; the panel tests
grey the three buttons with the setup line and the shell test remembers the format and quality in `export.json`.
`cargo test -p atomik-video --test real_ffmpeg -- --ignored` also encodes a generated WAV file to each format and reads
the tags back with ffprobe, and makes films from a generated film and mix in every mode (copy, re-encode of a trim,
black before and after, PCM in MOV, the film's own sound as track two) and checks the streams, the frame counts and that
the mix starts after its silence. The film export is tested at three layers: the cut arithmetic, the picture decision
and the argument lists with the cancel and failure cleanup (`crates/video/src/film/tests.rs`), the plan and the export of
the app core with the fake tool (`app_core_film_tests.rs`: the range under a trimmed film, a film before the song, the
whole song with black, copy and re-encode, PCM in MOV, the second track, cancel, failure, and the states that refuse the
export), and the shell (`shell_film_tests.rs`: the menu item, the panel flow, the remembered choices and the guard
against replacing a file at the extension the format gives), and `cargo test -p atomik-app --lib real_ffmpeg -- --ignored` exports an MP3 of the starter
project. `crates/mcp/tests/session.rs` has `session_export` (the file against the bounce, the
loop, argument validation and the path policy). A time selection is tested at the three layers: the
render exports exactly the frames of `ExportSpan::Range` (the bounce slice, no tail, locators ignored,
an empty range refused) and stems cut the same frames, the app takes the range selected on a lane
(and refuses with a message when there is none, for the file and for stems) and the panel offers
SELECTION beside the other two ranges without overlap.

Hand checks, not automated: the native save dialog (WAV filter, proposed name and folder), the look
of the options and progress panels in a real window, the cancel of a long export, and an export of a
project with plugins (sandbox on).

## Freeze and bounce in place

Each layer has its tests. `crates/model/tests/freeze.rs` covers the chain of a track (its channel's
insert effects), the span of its clips, freeze and unfreeze as one undo step each with the document
restored exactly, every refusal changing nothing (not the first effects of the chain, a missing
asset, a bad range, reverse or warp, no channel, already frozen), the guard (clip, parameter, cable,
effect and tempo edits refused with a message that says to unfreeze, while mute, rename and the
effects after the freeze point still work), removing the frozen instrument and undoing it, the
channel and the frozen effects that cannot be taken away (a file that could not reload is never
reachable), the expansion (devices flagged and unplugged, the player last, the channel or the next
effect fed by it, every other device in its place), the referenced asset while frozen and in the
history, Unfreeze and Keep Audio and the rendered track as one step, a relink of the render, and
project format 25 (a byte-exact round trip, a version 24 file loading and saving with only the
version line changed and refusing `frozen`, bad objects with their JSON path).
`crates/render/tests/freeze.rs` renders real devices: the project bounced with a track frozen equals
the unfrozen bounce bit for bit (instrument alone), the freeze render is the same for any block size
and worker count, a tail is kept while it is audible and a dry track has none, a freeze through one
and two effects bounces within 2e-4 of the unfrozen project, the frozen devices are not in the
engine graph and every other device keeps its id, bounced clips render alone through the chain, a
muted track renders as if it played, a render can be stopped and reports increasing progress, every
way a freeze can fail says why, an audio track freezes through its inserts, and the plugin demo (the
CLAP test plugins, one with 128 frames of latency and a sidechain) renders in a freeze, bounces with
two plugins fewer built and lines up with the unfrozen mix 128 frames earlier.
Container instruments and effects are frozen in the same files: the expansion flags every device
inside the container and taps the inner output that feeds its output, a frozen container instrument
bounces bit for bit like the unfrozen project (and renders the same audio as the project without the
container), a frozen container effect bounces within 2e-4, a latent effect inside a container is cut
by the same delay as outside it, a device inside a frozen container refuses edits, and a baked strip
(`Frozen::strip`) unplugs the channel and feeds what it fed from the player, bounces within 2e-4 with
a fader and pan that are not the defaults, refuses a partial chain, a send that is on and a parallel
channel, saves and loads the ignorable `strip` field, and survives Re-render Frozen Track.
`crates/ui/tests/freeze.rs` covers the header mark and the labelled render, nothing to grab where a
frozen track's clips are, the tracks a command works on and the registry.
`crates/app/src/app_core_freeze_tests.rs` runs the worker end to end on a recording sink (the
progress and the queue, the live swap (no engine reset, also while playing: the player inserted, the
routing, then the removal of the frozen devices), the song the engine plays, bit-identical bounce
of the frozen document, unfreeze, undo and redo, keep audio, a real offline engine whose output
after a freeze while playing equals the track frozen beforehand from the swap block on,
freezing up to the selected device, a render of a track that changed meanwhile thrown away, cancel,
what cannot be frozen, edits refused with the message, the tail option, bounce in place with and
without muting, several tracks, the menu state, a new project dropping the render) and
`shell_freeze_tests.rs` the Track menu, the ids, the context menus, the status line and a frozen
track in the window. `crates/mcp/tests/session.rs` freezes a track of the master demo by menu
command (waiting for the render), checks that the session bounce stays bit-identical, that a saved
frozen project reads back and that a freeze that is not waited for can be cancelled.

Hand checks, not automated (they need a real window and your ears):

- Freeze a synth with a reverb and a delay on its channel: Freeze Track, then play the song against
  the unfrozen version (Unfreeze, or undo twice) and listen for any difference, in particular the
  tail of the reverb at the end of the clips; watch the CPU meter drop while it is frozen.
- Freeze Track up to Selected Device with the first effect selected in the rack, then change the
  second effect's parameters while playing: they still work, the first ones refuse with the status
  text.
- Start a freeze of a long song and keep editing another track; cancel one, and check the progress
  text and that the window stays responsive. Edit the track being frozen before it finishes and read
  the message.
- Freeze a track with a sandboxed plugin instrument and plugin effects, with the sandbox on and off
  (off: the message), and check that unfreezing brings the plugins back with their state.
- Bounce in Place a few note clips and an audio clip, with and without Mute Originals, and listen to
  the new track against the originals; undo it in one step. With Mute Originals on, play the song:
  the new track must be heard on its own, with a signal on its channel meter and the master meter,
  sit right after the source track (in its folder, in its colour) and have a channel strip like any
  audio track. Do the same with Unfreeze and Keep Audio.
- Freeze a track, save, close and reopen the project, and check that the render is still there and
  that undo after opening does not break; move the project folder and relink.
- Look at the snowflake and the ice-blue clip at the smallest and largest track heights, in the dark
  and light themes, and try to drag, split and draw on a frozen track.

## Audio to notes

Each layer has its tests. `crates/dsp/src/notes/tests.rs` runs the analysis on synthetic signals
with known notes and hits: a sine melody comes back with its keys exactly and its starts within 30
ms and ends within 40 ms (also at 44.1 kHz and as a stereo file, identical), a vibrato of 40 cents
and a glide of 0.6 semitone stay one note, notes with a 20 ms gap or a re-attack are two, a harmonic
tone gets its fundamental (no octave error), a plucked note ends where its level has fallen, the
velocity follows the level in dB, the range and minimum length drop notes, silence, a very quiet
file, `NaN` and infinite samples, an empty input and odd parameters give no notes and never `NaN`,
white noise gives no pitched notes at three sensitivities, the same input gives the same notes; a
glide of 0.6 semitone is kept as a thinned contour that ends where the voice did, a steady note has
none and a vibrato keeps its swings; and a drum pattern of kicks, snares, closed and open hats and a
kick with a hat is classified key by key with positions within 6 ms, with open hats off every hat is
closed, and a steady tone is not a pattern; the pads map writes the classes in a row from key 36;
the full kit tells three toms (115, 160 and 230 Hz) and a crash from a swept kick, a snare and a
short hat, and leaves a plain loop as it was; and `extract_in_segments` is the detector alone for a
short take, finds every note of a 150 s take once (one across the edge of a minute included), gives
the velocities of the whole take one reference, stops when asked and reads no further, and
analyses drums in minutes too. `crates/model/tests/audio_notes.rs` checks the frames to ticks mapping
(constant tempo, an offset into the asset, a tempo change under the clip, a warped clip with and without a marker),
Beats timing and its overlap rule, transposition and clamps, the clip bounds, nothing found, and the
clip going in as one undo step through `ImportMidi` and `AddClip` with a save and load round trip
(no format change); a contour becomes a pitch-bend lane scaled to the bend range whose last point
per note holds, starts with its note, is recentred by a note without one and after the last note,
moves with a snapped note, drops points outside the clip and non-finite ones, and saves and
loads. `app_core_notes_tests.rs` (procedural WAV files through the real import and the
worker) covers a melody on a new track (aligned with the clip, one undo step, redo, the clip
selected, the message), the selected note track, a drum loop, Beats timing, a clip that was trimmed
and moved, a reversed clip, a transposed clip, a Repitch clip (refused), a beats-warped clip,
silence and the refusals, a clip that changed meanwhile, a clip of 11 minutes read to its end
(with progress reaching the end), a reversed long clip in play order, a stopped analysis, several
selected clips (a track and an undo step each, the progress text, a clip that cannot be read not
stopping the others), a stop that adds nothing and drops the queue, the pitch bend kept as a lane
or not, and the drum key map. `shell_notes_tests.rs` drives the panel (menu item and id, settings
kept between openings, Esc, CLOSE, EXTRACT closing the panel, a refusal keeping it open, the
progress in the status line and the reopened panel cancelling). `crates/ui/tests/notes_panel.rs`
covers the rows and their clamps. `crates/mcp/tests/session.rs` runs `session_audio_notes` on a
project built from a generated melody and undoes it.

Hand checks, not automated (they need your ears and real recordings):

- A real vocal line (dry, close-miked), a bass guitar line and a flute or a whistled tune: extract
  with the defaults, play the new track with a synth next to the audio and compare the notes and
  their timing; then try a lower sensitivity (fewer ghost notes) and a higher one, and a narrower
  range (the octave errors that go away). Check a sung vowel with strong vibrato (one note) and a
  fast run (every note found).
- A breathy or noisy take, a take with background noise and a take with reverb: see how many wrong
  notes appear and whether the sensitivity and the minimum length take them out.
- A real drum loop (an acoustic break, a drum machine pattern with open hats, a 4-on-the-floor loop
  with hats on every beat): extract in Drums mode, point the new track at a drum machine with a
  kick, a snare and a closed and an open hat on the pads 36, 38, 42 and 46 and compare with the
  loop; look at snares with a hat on top, ghost notes and rim shots.
- A clip warped to the song tempo, one that follows a tempo ramp, a trimmed clip and a reversed one:
  the notes line up with the waveform and with what you hear. A multi-minute clip, and one longer
  than ten minutes: the window stays responsive while the status line counts the percent, the notes
  reach the end of the clip, Cancel (the Audio to Notes panel reopened) stops it within a minute
  of audio and adds nothing. A streamed (big) file. Several clips selected at once, each on its own
  track.
- A sung line with portamento and vibrato, with Keep pitch bend on and off: with it on, the new
  track follows the voice between the semitones and the lane in the piano roll shows the curve.
- A drum loop with toms and cymbals with the full kit and each of the two key maps; point a drum
  machine track at the pads and compare.
- Beats timing at 1/8 and 1/16 on a loosely played line, then undo: one step, the track and the clip gone.

## Spectrum and metering

Each layer has its tests. `crates/device-sdk/src/scope.rs` tests the tap ring (order, wrap over
several laps, the half-ring read limit, a reader on another thread never seeing a torn frame) and
`crates/engine/tests/scope_tap.rs` that insert, plan submit and removal register and forget it,
under the allocation guard. Memory a device asks for later is checked in `crates/engine/tests/strip_reserve.rs`
and `convolver_reserve.rs` (every path that sets a long latency adjust or loads an impulse gives the same
bits and no allocation on the render thread) and measured in `crates/devices/tests/reserve_memory.rs`. `crates/dsp/src/spectrum/tests.rs` checks the analyser against a library
FFT (a sine on a bin reads its own power for both windows, noise bands add up to the noise power,
the window bandwidths), that the peak bin of a sine lands within a bin (and within half a bin by the
interpolation) at 44.1, 48 and 96 kHz, sizes 1024 to 8192 and both windows, the channel modes (mid,
side, sum), averaging independent of the update rate, the peak hold and its decay rate, the tilt and
the bands; `crates/dsp/src/stereo_meter.rs` that identical channels give +1, inverted -1, unrelated
noise about 0 and a quarter-cycle shift 0, the mid/side matrix, balance and width. The devices
(`crates/devices/src/spectrum/tests.rs`, `phase_meter/tests.rs`) are checked to pass every sample
through bit for bit (noise, every param at its extremes, non-finite input), with no latency and no
allocation, to push the input into the tap, and the phase meter for the reference tone (a stereo 1
kHz sine at -23 dBFS reads -23 LUFS within 0.15 dB, momentary, short-term and integrated), the true
peak of a quarter-rate sine, the holds, the reset edge and loudness off.
`crates/render/tests/meter_probe.rs` probes a rendered project (values, scope frames, block and
worker independence) and checks that a project with the meters bounces bit for bit like the project
without them. `crates/ui/tests/analyser_maths.rs` and `analyser_panels.rs` cover the axes, the
goniometer mapping, the texts, the feed and its repaint rule, bypass and the goldens of both panels;
`crates/app/src/app_core_analyser_tests.rs` the feed from a fake tap (settings, skip rules) and from
a real offline engine (a 440 Hz synth reads 440 Hz), and the probe; `crates/mcp/tests/session.rs`
runs `session_meters` on a generated -23 dBFS 1 kHz stereo tone (LUFS, correlation, the 1 kHz band,
the texts on screen).

Hand checks, not automated (they need your ears and real music):

- Put the spectrum on a mastered track and on the master output while a full song plays: the
  1/3-octave and the fine views should agree with what you hear (bass, the hat region, a high-pass
  at 30 Hz), the peaks should hold and fall smoothly, and nothing should flicker when the transport
  stops (the display should settle, not freeze mid-fall). Try every size and both windows on a
  sustained note and on drums.
- Pink noise through the spectrum with the tilt at 4.5 dB per octave: the trace should be flat
  within a few dB. A sine sweep from 20 Hz to 20 kHz should draw a single moving line without jumps.
- Put the phase meter on a wide stereo pad, a mono vocal, a mono-summed mix and a track with one
  channel inverted: the goniometer should go from a wide cloud to a vertical line to a horizontal
  line, and the correlation from near 0 to +1 to -1. Check the balance with a pan, the width bar
  with a stereo widener, and the M/S and L/R scope modes.
- Play a song the first time through with loudness on and compare the momentary, short-term and
  integrated readings with a trusted meter on the same bounce (they should agree within a few tenths
  of a LU); check that the integrated value stops moving while playback is stopped and returns to
  nothing on Reset.
- Bypass both while playing: the audio does not change, the panels freeze with BYPASSED and wake up
  again; fold and unfold the panels, resize the window, switch between the dark and light themes and
  read the plots and the numbers.
- Open a project saved before the devices existed and bounce it: the bytes of the bounce are the same as before.

## A new track from a render

`crates/model/tests/freeze.rs` holds the model half: a rendered track (Bounce in Place, Unfreeze and
Keep Audio) is wired exactly like an added audio track, its `SyncOp`s put every `DeviceAdded` before
the one `RoutingChanged` (a compound inside a compound used to put the routing first), and it sits
right after its source with the folder and colour of the source and one undo step takes everything
away. `crates/app/src/app_core_freeze_tests.rs` checks what the engine receives (the devices, then a
routing that names them, as for a normally added track) and that the project bounce contains the new
track alone with the original muted.

## Piano roll tools and cursor

`crates/ui/tests/piano_roll_tools.rs` checks the tool gating (a click and a drag on the empty grid
draw nothing with Select and clear the selection, the pencil still draws; a double click with Select
draws a note, a drag after it ends the note at the pointer, one undo step, and a double click on a
note draws nothing), the rubber band (a plain band replaces the selection, Shift and Ctrl add), a
selected group moving together in one merge group, an unselected note being selected alone by a
drag, both edges resizing every selected note by the same delta, and the cursor hint over an edge, a
body and the grid with each tool and during a drag; `seq_edit.rs` tests `hit_span_edges` and
`resize_notes_start`. In `atomik-app`, `shell_scale_tests.rs` checks that `Shell::cursor` follows
the roll and falls back to the arrow over another pane, and `translate.rs` the hint-to-icon mapping.
The window cursor itself is a hand check: in the piano roll with Select, hover the left and right
end of a note (a horizontal resize cursor), its middle (a move cursor) and the empty grid (the
arrow); with the pencil the grid shows a crosshair; drag an edge of one of several selected notes
and all of them change length; drag the selection by one note and all move in time and pitch, then
undo once.

## Mixer groups

Each layer has its tests. `crates/dsp/src/fader.rs` covers the offset math (0 dB is bit for bit the
plain fader, offsets add in dB, the bottom is off, the top clamps, NaN reads as 0 dB) and
`crates/devices/src/channel/tests.rs` the strip: the offset scales the fader and the fader CV rides
on top of it, a ramp has no step, a group mute is a mute, a group solo beats the mute of the group
and of the strip. `crates/model/tests/vca.rs` covers the commands (one undo step each, a drag with
one merge id is one step, every refusal changes nothing and records no step), one group per strip
with moves on assign, names (trimmed, unique, bounded), the limit, a removed channel or bus leaving
its group and coming back by undo, Clear Solos and Clear Mutes, the solo and mute matrix (all
sixteen combinations of own and group flags, for a member and a bystander, against the strip's
rule), the effective level, and format 26 (round trip in a stable text, every refusal with its JSON
path, members in any order, and the version 25 file that loads and saves unchanged).
`crates/render/tests/vca.rs` bounces: a group at -6 dB equals its members' faders at -6 dB, a group
at 0 dB, no group, and a version 25 file are bit for bit the plain project, a group's mute and solo
equal the members' own bit for bit, solo beats the mutes, and the result is the same at every block
size and worker count. `crates/app/src/app_core_console_tests.rs` checks what reaches the engine
(members only, one param per drag move, undo, a restored strip, the rebuild) and the commands;
`crates/ui/tests/console_vca.rs` the strips, their hits and drags, the menus, assigning by menu and
by dragging a plate, the member chips and readouts, and the arrangement bar;
`crates/mcp/tests/session.rs` the commands and the inspection.

Hand checks, not automated (they need a real window and your ears):

- Make a group of a few channels (select them, Mixer > Groups and VCAs > Create VCA from Selection), pull its fader
  down while playing and listen for zipper noise or clicks; compare with moving the members' faders
  by the same amount. Push it up past 0 dB and back to the bottom (off) and up again.
- Mute and solo the group, then a member inside and outside it, and check the buttons, the dimmed
  strips and what you hear against the rule in the architecture notes (solo beats mute; a bystander
  is silenced by a group solo).
- Drag a name plate onto a VCA strip, use the right-click menus on channels and buses, rename and
  recolour a group, delete it, and undo each step; check the chip colours on the plates and the bar
  on the arrangement headers at every track height, in the dark and light themes.
- Delete a channel that is in a group and undo it; save, close and reopen the project and check the
  groups, their colours and levels; open an older project and check that it sounds the same and
  shows no groups.
- Select a track folder in the arrangement and choose Mixer > Groups and VCAs > Create VCA from Folder (or the folder
  row's context menu): the group takes the folder's name. Drag a track into the folder and out of it,
  add and delete tracks in it, dissolve the folder and undo each step: the group's bars on the
  headers, its member count and what you hear follow, and one undo takes the move and the membership
  back together. Switch Mixer > Groups and VCAs > Link Faders on, pull one member's fader and watch the others move by
  the same dB; drag a track header onto the colour bar at the right edge of a grouped track's header
  and check it joins the group; save and reopen the project and check the group still follows.

## Channel strip upgrades

Each layer has its tests. `crates/plugin-host/tests/device_state.rs` proves that a bypassed latent
effect plays its input delayed by exactly its reported latency on both channels (0, 1, 63, 64, 300
and 1000 frames) and that the wet and the delayed dry signal cross fade without a step.
`crates/app/src/app_core_plugins_latency_tests.rs` is the alignment proof with the latent test
plugin, in CLAP and VST3: a bounce with the effect bypassed is sample for sample the bounce with it
active (the test effect is an exact delay at unity gain, so after the 5 ms fade the two are bit
identical), it is the zero-latency mix shifted by exactly the latency and by no other shift, and the
live path equals the bounce bit for bit. Without the delayed dry signal the first two fail (checked
by hand once). `crates/devices/src/channel/tests.rs` covers the strip: polarity inverted is an exact
sign flip that nulls against the normal strip and flips through a ramp, the input trim is the dB
gain over the whole range, the parallel compressor is bit identical off, at mix 0 and with its
params set while off, mix 1 equals a standalone `atomik_dsp::Compressor` render with the makeup, the
blend is linear in the mix, it adds no latency and keeps an impulse at its frame, it ramps on and
off without a click and is a no-op again when settled off, and it taps the signal after the insert
return. `crates/model/tests/console_insert.rs` covers the chain helpers (state, only what changes,
one undo step, undo and redo, the legacy strip bypass). `crates/ui/tests/console_strip_upgrades.rs`
and `console_inserts.rs` cover the PARALLEL section against the real descriptor (its place, its four
controls, the detail params left to the rack), the B of a slot, the BYP ALL button and its fallback;
the display-list goldens were regenerated. `crates/app/src/app_core_console_tests.rs` and
`shell_console_tests.rs` cover the commands and menu items, and `crates/mcp/tests/session.rs` the
inspection and `session_set_param`.

Hand checks, not automated (they need your ears and a real plugin):

- Put a latent plugin (a linear-phase EQ or a look-ahead limiter) on a channel next to a dry channel
  playing the same material. Toggle its B and BYP ALL while playing: the two channels must stay in
  phase (a comb filter or a flam when the sum is monitored in mono means the compensation is wrong),
  with no click.
- Switch the parallel compressor on and off and move its mix and threshold while playing a drum
  loop; listen for clicks, check the blend at mix 0 against the compressor off, and compare mix 1
  with a compressor device on the insert.
- Flip the polarity and sweep the trim during playback; check the INPUT section shows the value in
  dB while dragging and the rack panel shows the same.
- Save and reopen a project with the controls set, and open an older project: it must sound and look
  as before, with the parallel compressor off.

## Mixer snapshots

Each layer has its tests. `crates/model/tests/snapshots.rs` covers capture and recall (a stored mix
comes back exactly, every strip param but the internal ones is held and the effect devices' params
are not, recall sends only ordinary param changes, the song and the rack are untouched), one undo
step for each of store, update, recall, rename, move, compare begin, flip and end and delete, the
rules (names trimmed, unique and bounded, at most 16, ids not reused, commands that change nothing
refused), every scope, structural drift (a deleted channel, effect and group skipped with notes, a
new channel left alone, membership recalled for the strips the snapshot knew), compare (flipping is
lossless, an edit stays with the side it was made on, END and recall keep the live side, another
snapshot taking the place of the compared one, undo restoring the slot) and project format 27 (round
trip, stable text, the compare slot not saved, a version 26 file loading unchanged, a snapshot
naming what does not exist, bad snapshots refused with their JSON path).
`crates/render/tests/snapshots.rs` bounces: a recalled snapshot is bit for bit the bounce of the mix
set by hand (also after undo and after a save and load), a compare flip bounces as either side, a
scoped recall as those controls by hand, and a project without snapshots, with snapshots it does not
recall or saved as version 26 is bit for bit the plain project.
`crates/ui/tests/console_mixer_snapshots.rs` drives the bar (its place under the toolbar, + and the
default names, chips, a click recalling and a click on the matching chip doing nothing, the A/B
button choosing its target, END, the chip menu with every item and the disabled ones, renaming in
place through the text owner, the status text, the dot, a narrow console dropping chips) with three
display-list goldens and an ignored PNG preview
(`cargo test -p atomik-ui --test console_mixer_snapshots -- --ignored`); the other console goldens
moved by the height of the bar and were regenerated. `crates/app/src/app_core_snapshots_tests.rs`
covers the core (default names, the engine seeing a recall as param changes with no routing, one
undo step each, the current snapshot and the hint, next and previous wrapping, compare and the menu
state, the messages, the limit of 16) and `shell_console_tests.rs` the menu items and the bar
through the shell. `crates/mcp/tests/session.rs` stores, recalls by name and id with a scope,
compares and deletes through `session_command` and checks every step with a bounce. The keyboard
cheat sheet and goldens are regenerated.

Hand checks, not automated (they need your ears and a real window):

- Store a snapshot, move several faders, a send and a mute while playing, and click the chip: the
  strips glide to the stored values with no zipper noise or click; do the same with a scoped recall
  from the right-click menu.
- Use A/B while playing: flip, edit on each side, flip again, END, and undo each step; check the
  status text and the lit button on both sides.
- Rename a chip by double-click, type with the keyboard shortcuts active (they must not fire), and
  check Escape and clicking elsewhere.
- Delete a channel, an effect and a group after storing, recall, and read the note in the bar; save,
  reopen and recall; open an older project and check it sounds the same and shows no chips.
- Check the bar at narrow widths and with sixteen chips, in the dark and light themes.

## Macro banks, the parameter search and automation that follows the selection

`crates/model/tests/macro_follow.rs` covers the follow-ups: the curves keep both ends and the
inverse holds, `SetShape` is one undo step and the expansion and the lanes follow the curve, the two
new file fields are written only when set and refused with their path when bad, and `MoveRange`
shifts the range through the curve, the direction and a discrete param, stops at the param's range,
and merges a drag into one step. `app_core_macros_tests.rs` checks the glide (nothing jumps, the end
is exact, a move turns round from where it is, a removal ends it), the redirect of a turned knob and
the drop of a knob on a macro; `crates/ui/tests/macros_ui.rs` the rack gestures and the panel's drag,
curve and smoothing buttons.

Each layer has its tests, none of which needs hardware. `crates/model/tests/macros.rs` has the maths
(the value is linear between `min` and `max`, inverts, reverses and clamps; a discrete param rounds
half up; `assign_position` is the inverse), the commands and their undo (a new bank is one step; the
first assignment keeps the target's value; several targets for one macro and one macro for a param,
a second assignment moving the first; a direct `SetParam` refused naming the macro; a range edit and what
it refuses; a removal leaving the param at the value the macro gave it; clearing a macro; names;
every refusal: a bank that is not one, a macro 9, a container or a bank as a target, a param with
automation of its own, a lane or clip for a driven param, `solo`), assignments that outlive their
devices and come back with the undo, the expansion (the driven params and the targets listed,
nothing changed without assignments), the lane expansion with every point mapped, a bank as an
automatable track (and an effect that has none), and project format 29 (a stable text, version 28
files loading unchanged, every refusal with its JSON path). `crates/model/tests/param_search.rs`
covers the index (every param, the track of an instrument, its strip, a container's inside, a loose
device, the VCA), the queries by device, track, param, key and unit, the path form with `>`, the
rule that every word must match, the fuzzy match, a prefix beating a substring, stable ordering, the
bounded results and a signature that follows renames and structure and not values.
`crates/render/tests/macros.rs` is the audio proof: a lane on a macro renders **bit for bit** like
the hand-made lane on the target (plain, narrowed, inverted and reversed ranges), a static macro
value like the param set to the mapped value, a bank without assignments, an assignment that is
removed or undone and a version 28 file like the project without them, and the render is the same
for host blocks 64, 128, 333 and 1024 and 0 to 3 workers and after a save and a load.
`crates/app/src/app_core_macros_tests.rs` checks the engine side with a recording sink (one
`set_param` per target, undo, redo, a range edit and a removal; a driven param refusing an edit; the
current bank), plays a project with a macro lane and with a static macro **live at three block sizes
and compares it with the bounce bit for bit**, and covers following (a touched control adds an empty
lane and writes no data, nothing happens with the switch off, a driven param shows the macro's lane,
an effect shows none and says why, a selection shows the last touched lane and never adds one, a
collapsed folder is opened, a folded lane is shown open and stays folded in the project) and the
search (rows with value and marks, renames, reveal, adjust, assign, learn, a VCA row, a project of
30 synths). `crates/ui/tests/macros_ui.rs` covers the locked controls in the rack, console and
parameter pane (value, tag, tooltip, refused press, drag and double click, the right-click menu
kept, `ParamTouched`), the Macros panel (its layout, every hit, renaming, scrolling) and the search
panel (typing, keys, chords, the mouse, the footer buttons, a small window); `follow_lane.rs` covers
the followed lane (open though folded, outlined, scrolled into view, a collapsed track shown).
`crates/app/src/shell_macros_tests.rs` drives the menus, the keys (`Ctrl+Shift+P`), the control menu
(Assign to Macro and Remove from Macro), both panels (keys inside a name and the search do not run
commands) and the follow switch; `crates/mcp/tests/macros.rs` the tools. The keyboard goldens and
`docs/KEYBOARD.md` are regenerated with `ATOMIK_UPDATE_GOLDEN=1`. `docs/fr/KEYBOARD.md` is checked the same way
(`atomik --print-keymap --lang fr`) by the same test in `crates/app/src/cli.rs`; the French manual keeps every anchor
of the English one (`docs_hygiene`, `crates/app/src/manual.rs`).

Hand checks, not automated (they need a real window and your ears):

- **Locks and tags.** In a project with a synth, right-click its cutoff knob and choose Assign to
  Macro > Macro 1: a macro bank appears at the end of the rack, the knob takes an M1 tag and a dim
  veil, a drag and a double click only show a message, and hovering it says it is driven by macro 1.
  Turn the bank's Macro 1 knob: the cutoff knob follows on screen and the sound follows without
  zipper noise, also while a note is held. Open Mixer > Control and Macros > Macros..., narrow MIN and MAX, press INV,
  name the macro, click on the bar, and watch the knob follow. Right-click the locked knob and
  choose Remove from Macro: it keeps its value and a drag works again. Undo each step.
- **Automate an effect through a macro.** Assign a delay's mix and a channel fader to macros, draw a
  lane on each macro in the arrangement (the bank has its own track), play, and listen to both move;
  bounce and compare with the live sound.
- **Automate a fader and an effect directly.** Right-click a channel fader in the mixer (and a knob
  of an effect in the rack) and choose Edit Automation: an automation track appears in the
  arrangement with the device's name, its first lane in the header row with its OVR/TCH/LTC and W
  buttons, and the lane is outlined. Draw a few points, play: the fader and the knob follow on
  screen and the sound follows; mute the automation track (its M) and the fader stops moving and
  keeps its own value; solo a synth track and the fader still moves. Arm the lane (W), record a take
  while moving the fader, stop, and check the clip is on the lane in one undo step. Bounce and
  compare with the live sound.
- **Plugin params.** Assign a parameter of a plugin from its parameter pane (right-click a row) and
  move the macro; check the pane's row shows the value and refuses a drag.
- **Follow the selection.** Turn on View > Automation Follows Selection, press a knob in the rack, a
  console fader and a row of the parameter pane: the arrangement shows the lane (a lane is added for
  a track that has none, fold it first to see it stay open and fold back, collapse its folder to see
  the folder open), it scrolls into view and is outlined. Touch the cutoff of an instrument, then
  select the instrument's track: the same lane shows again. Start an automation take, touch a new
  control: no lane is added during the take. Turn the switch off and check nothing moves.
- **Find Parameter.** Press `Ctrl/Cmd+Shift+P` in a large project (a few thousand plugin params),
  type `lead > cut`, check the list answers as you type, move with the arrows, press Enter and see
  the device selected in the rack, Ctrl/Cmd+Right to adjust it in place, Ctrl/Cmd+M to put it on a
  macro, Ctrl/Cmd+L to see its lane and Ctrl/Cmd+E to learn it with a controller.

## MIDI mappings and control surfaces

Each layer has its tests, none of which needs hardware. `crates/model/src/midi_map.rs` has the pure
maths: ranges, inversion, a reversed range, 14 bit pairs (MSB then LSB, an MSB-only controller),
pitch bend, the three relative encodings (every value of each) and their clamping, **soft takeover**
(waiting for the target, catching a control that jumped over it, dropping out again when the target
is moved elsewhere), toggle (a press flips against what the target really is, releases and repeats
are not presses), momentary, a transport trigger, and the **learner** (notes, bends, controllers
above 63 at once, a lone low controller decided after the pair window, a pair in either order,
another channel or a note ending the wait). `crates/model/tests/midi_maps.rs` covers the commands
and their undo (one step each, ids, the Learn rules, Forget, AddMany, Clear, every refusal with its
reason, a mapping outliving its device), the **preset by role** (device type and position, the port
dropped, applied to a second project through its own devices, missing instances named, a container
device left out, the file text stable and bad files refused with their JSON path) and project format
28 (round trip, the text, defaults omitted, a version 27 file loading and saving back unchanged, a
mapping naming a deleted device, bad mappings refused with their JSON path).
`crates/midi-io/src/tests.rs` covers `parse_message` (channel, raw values, running status, the
channel-mode controllers) and `crates/midi-io/src/surface/mcu_tests.rs` the eight-fader driver with
exact bytes: the fader pitch bend round trip in both directions (every wire value), no echo of the
surface's own move, a touched fader left alone, V-pot decoding, the LED ring values, the buttons and
their LEDs, bank and channel moves and their limits, the transport keys, the jog wheel, the scribble
strip SysEx byte for byte (cut names, non-ASCII), the time display digit by digit in beats and
timecode, the handshake response of a worked example, and that a second feedback pass with the same
state sends nothing. The same file scripts the rest of the eight-fader driver: the level meters
(channel pressure, the clip step, only changes sent), Flip, the Send and Plug-in keys with their
pages, the function keys and the extender (its strips, its own SysEx id, following the main unit's
bank, flip and mode). `crates/midi-io/src/surface/hui_tests.rs` plays scripted byte streams into the
HUI driver (the ping, zone and port pairs, the two-controller faders, V-pots, jog, transport and
bank zones) and checks its feedback byte for byte. `crates/midi-io/src/surface/osc_wire.rs` has the
OSC encoder and decoder with the exact bytes of the specification's example, every argument type,
bundles, packing under a size limit and damaged packets (every prefix and every changed byte), and
`osc_tests.rs` the address map in both directions. `crates/app/src/app_core_osc_tests.rs` runs the
OSC surface through a real UDP socket on the loopback address (a client socket in the test plays the
tablet; every wait is on a condition with a bound of seconds). `crates/app/src/midi_control.rs` and `crates/app/src/midi.rs` test the hub and
that a consumed message plays no note (running status intact, everything consumed while learning).
`crates/app/src/app_core_midimap_tests.rs` is the learn flow in the core (an armed target, learn
mode swallowing the first change, a 14 bit pair, a note as a toggle, learning a target again), the
maths through real params, soft takeover against the mouse, buttons, a VCA level, the tempo,
transport and the selected-strip target, a vanished target, **one undo step per gesture** and a
pause starting the next, **automation recording from a controller** (a Touch lane writes from the
first move until the control has been still, one undo step for the take), the consume list following
the mappings and ports, persistence through save and load, and presets between two cores.
`crates/app/src/app_core_surface_tests.rs` runs the driver through a loopback surface: the strips in
console order (channels, buses, VCA groups), a fader move and the motor following the project, a
touched fader as one undo step, V-pots and rings, the keys and LEDs, banking, the transport lamps,
rewind and the jog wheel, the time display, the master, the throttle (30 passes a second) and the
handshake. `app_core_surface_modes_tests.rs` runs meters, Flip, the send and plug-in modes, the
function keys and an extender through the core. `crates/app/src/shell_midimap_tests.rs` clicks through the Mixer menu, the right-click
menu of a control, the MIDI Mappings panel, the preset requests and the surface settings.
`crates/ui/tests/midi_marks.rs` and the unit tests of `midi_maps_panel.rs` cover the marks (a dot
per mapped control, outlines while learning, nothing extra without marks), the right click and the
panel's edits, and `crates/app/src/settings_tabs_tests.rs` the Surfaces tab.
`crates/mcp/tests/midi.rs` drives learn, mappings, presets and the surface through the server and
checks with bounces that a mapping never changes a render. **Determinism:**
`crates/render/tests/midi_maps.rs` bounces a project with mappings of every kind bit for bit like
the same project without them (any block size and worker count, after save and load, after clear and
undo), and a version 27 file as before.

Hand checks, not automated (they need hardware):

- **A real controller.** Open a project, turn on Mixer > Control and Macros > MIDI Learn, change a knob on a rack panel
  (it must not move), then move a knob on the controller: the mapping appears in the MIDI Mappings
  panel and the control carries a dot. Do it for a console fader, a pan, a mute button (with a pad:
  it should toggle), a VCA fader and the tempo. Check the soft takeover (start with the controller
  far from the value: nothing jumps, and it takes over as it passes), an endless encoder in each of
  the three encodings, a controller that sends a 14 bit pair, and that a mapped keyboard key plays
  no note while an unmapped one does. Move a mapped control during playback with a lane armed in
  Touch and Latch: the lane must write while you move and let go half a second after you stop. Check
  that a sweep is one Undo step, save and reopen the project, and export a preset, import it into
  another project.
- **A surface that speaks the eight-fader protocol (MCU-compatible).** Choose it in Settings >
  Surfaces with the surface's own ports. Check on connect (the device query, then the faders jump to
  the console, the scribble strips show the names, the display shows the position), the faders both
  ways (move one: the console follows; move a fader in the console or play automation: the motor
  follows without fighting the finger), the touch sensors with a Touch lane, the V-pots and their
  rings, mute, solo, record-ready and select and their LEDs, bank and channel keys (the last page,
  the strip numbers in the assignment display), the transport keys and lamps, the jog wheel, the
  timecode and beats display with its key, and the master fader. Unplug and replug the surface and
  reopen Settings: the surface is shown again. Surfaces differ in how strictly they follow the
  protocol (the handshake, the display layout): note which one you used and what it did. Also check
  the level meters (they move with the audio, and the clip step lights on a peak at full scale),
  Flip (the faders show the pans and the V-pots the levels, and turning each changes the right
  one), the Send key (the V-pots turn the first send; a second press takes the second), the
  Plug-in key (the V-pots turn the parameters of the selected device, the bank keys turn the
  pages), F1 to F8 with `function_keys` set in the settings file, and, with a second unit set up as
  an extender, that its strips follow the main unit's bank.
- **A surface that speaks the older protocol (HUI-compatible).** Choose it in Settings > Surfaces.
  The unit pings the host: it must stay online. Check the faders both ways, touch, select, mute,
  solo and record-ready with their lamps, the V-pots as pans, the jog wheel, the transport keys and
  lamps, the bank keys, the four-character names and the meters. The zone and port numbers the
  driver reads are the ones its module docs list: note any key that does nothing and which
  surface it was.
- **OSC from a tablet.** Add a surface with the OSC driver, leave the network choice on "This
  computer only" and check from the same computer first (any OSC test tool sending to port 9000),
  then choose "The local network" and use a tablet app on the same network sending to this
  computer's address and listening on the answer port. Faders, mutes, solos, the transport and the
  selected device's parameters must move the project, and the project's changes (play, a fader moved
  with the mouse, a new selected device) must come back. A port that is in use must be reported.
## Detached windows

The window code in `platform/` is not unit-tested (it needs a window and a GPU); what it decides is
in `platform/window_logic.rs` and `windows.rs`, and the shell side is in `shell_windows_tests.rs`. The frame cap
(`paint_gate`, `loop_deadline`) has its own tests there, including a pointer sweep played on the pure functions; its
hand check follows the list below.
These are the hand checks, on every OS (`atomik --detach rack,console` opens both panes at start):

- Detach and attach both panes from the View menu, with their shortcuts, and by closing the window.
  The pane returns to the main window; the main window never ends up empty.
- Quit with a pane detached and start again: the windows reopen where they were, with their sizes
  and maximised state, and so does the main window. Maximise a window, quit, start: still maximised,
  and restoring it gives the size from before.
- First detach with no saved geometry (delete the `windows` key of `ui-state.json`): with three
  monitors the rack opens maximised on the next monitor to the right of the main window (wrapping to
  the left), and the mixer on the one after; with two, the mixer opens cascaded 32 units down and
  right from the main window, not maximised; with one monitor, both cascade. Closing the window and
  detaching again brings it back where it was.
- Unplug (or switch off) the monitor a window was on and start: the window comes back on a visible monitor.
- Transport, undo and save keys work from the main, the rack and the mixer windows. F5, F6 and F7
  raise the windows while the panes are detached; Shift+F5 and the mixer's MAX maximise the mixer
  window.
- Drag a file from the file browser into the detached rack, and onto a sampler panel in it; drag a
  library item into the detached rack; drag out of the main window and back (the hover cancels where
  it leaves). Drop an OS file onto each window.
- In the detached rack: cables, moving devices, the device browser. In the mixer window: rename a
  channel, drag a fader, the right-click menu.
- Open Settings from a detached window: the dialog shows in the main window, which comes forward.
  File dialogs open over the window you used last.
- Open a plugin editor (in process and sandboxed) from the detached rack and check it stays usable
  and in front of the right window.
- With all three windows open and audio running: the meters move smoothly (60 Hz) in the mixer
  window, and the CPU does not rise by much while the rack and the main window are idle.
- Two monitors with different scales (100 % and 150 %): text is sharp in each window, a window
  dragged from one to the other rescales, and a file drag crossing from one monitor's window to the
  other lands on the right pane.
- Windows: the menu bar is in the main window only. macOS: the global menu works with each window
  focused,
  Cmd+` cycles the windows, and the frame time with three windows stays near 16 ms (if a frame takes more than 20 ms, try a present mode without vsync for the detached windows). Linux X11: positions are restored. Wayland: detaching works, positions are not restored, and a drag leaving its window cancels with the status note.
- Frame cap: detach the rack (View menu) so two windows are open, start the app with `ATOMIK_LOG=debug`, and sweep
  the pointer over the rack window for ten seconds (drag a knob or scroll the rack). The `ui activity` line, every
  five seconds, shows the rack at about 60 paints/s or fewer with a `rack N deferred/s` part (before the cap it
  showed several hundred paints/s on a fast mouse); the sweep still looks smooth, the last position is drawn when you
  stop, and resizing the window shows no stretched content. Attach the rack again: with one window the paints
  follow the monitor and no `deferred` part appears.
- Frame cap while playing: open a project with an audio track, detach the mixer so two windows are open, press
  play, move the pointer over one window for a few seconds, then stop moving and read the next `ui activity`
  lines: wake-ups should be about 60 a second (not about 120) and both windows about 60 paints/s. Do the same
  after resizing one of the windows by dragging its edge, and after clicking the other window to focus it.
- Performance (Interface tab): set it to Low power with the rack playing a pattern. The meters and the playhead
  keep moving at about 30 frames a second (the `ui activity` line shows about 30 wake-ups and paints a second, with
  one window as with two), the picture is a little softer, the sound does not change, and switching back to Full
  restores 60 and the sharp picture without a restart. On a 4K display or at 150 % scaling check that the text at
  Low power is still easy to read. Detach the rack and the mixer at Low power: each is drawn at 30 frames a second
  and nothing stretches wrongly when a window is resized. On a machine with 4 or fewer logical CPUs a fresh
  settings folder shows "Auto (Low power)" on the button; the log line `render workers` says "low power" after the
  next engine start.

Run on Windows only so far (three windows open, draw, close, quit and restore); macOS, Linux (X11
and Wayland) and monitors of mixed scale have not been tried.

## Theme, zoom and the Help menu

- `crates/ui/src/theme.rs` holds the contrast tests of both themes (the type, the muted type, the
  focus ring and the lamps against every surface they sit on) and fails when a token pair of either
  theme slips under its WCAG ratio.
- `crates/ui/tests/theme_light.rs` has the display-list goldens of the light rack (front and back),
  arrangement, piano roll and console (`light_*_1x.json`; regenerate with `ATOMIK_UPDATE_GOLDEN=1`),
  a test that a view switched live paints exactly what a view built with the other theme paints (so
  no cached list or derived colour of the old theme survives), a pixel check on the CPU canvas
  that each theme is light or dark, and an ignored `preview_light_png` that writes three PNGs to
  `target/preview/` to look at. The dark goldens of every other test are the check that the default
  look did not move.
- `crates/ui/tests/interface_prefs.rs` covers the knob range (rack and mixer drags travel two and
  four times as far) and the value tooltips.
- `crates/app/src/shell_interface_tests.rs` runs a headless `Shell` through the theme and the System
  choice, the saved and restored zoom, a window at 150 % laid out as a smaller window at 100 % with
  pointers landing on the same things, the Help and Window menus, F1 and the About box.
  `shell_windows_tests.rs` has the divider double-click. `settings_tabs_tests.rs` has the Interface
  tab and its goldens, `keymap_store.rs` the round trip of the new fields, an old file and a
  hand-edited one, and `about_box.rs` the text (version and licence, no name, one address) and the
  golden of the box in both themes (`about_box_*_1x.json`, written with a fixed version).

Hand checks, on every OS:

- Switch the theme in View > Theme and in Settings > Interface with every pane open (rack front and
  back, arrangement, piano roll, the editors, the mixer, a plugin panel, a detached rack and mixer):
  nothing keeps dark colours, and text reads everywhere. Choose Same as System, then change the
  operating system's setting: the app follows without a restart.
- Zoom to 75, 150 and 200 percent from View > Application Zoom: every window rescales, the pointer
  lands on what it is over (drag a knob, a clip, a cable, drop a file), text is sharp, and the zoom
  is the same after a restart. On a HiDPI display and with two monitors of different scales the
  zoom multiplies each monitor's own scale.
- Help > Keyboard Shortcuts and F1 open the shortcut list on its Keyboard tab. Documentation
  opens the project's page in the browser. Send Feedback… and Report a Problem…
  open the issue form with the version, the system and the audio host kind filled in, and
  nothing else (hand check: no folder, user or device name in the address bar). About shows the version of the build and
  the GPL notice, its link opens the repository, and Esc closes it.
- Window lists the main window, and the Rack and Mixer windows while they are detached; each brings
  its window forward. Double-click the divider between the rack and the song: the rack collapses;
  again: the split is back.

## Plugins that sleep and bypassed plugins

`crates/plugin-host/tests/device_sleep.rs` runs the sleep rule against a ringing effect and against the same
processor called in every block, and the outputs are equal bit for bit: what a resting plugin would have made is
what it makes. It covers a tail of two seconds, one that reports none but rings for a second (not cut), a VST3
plugin with a tail without end that is silent for two seconds and then sounds on its own (never skipped, nothing
lost), a CLAP plugin that rests on "continue if not quiet" whatever its tail says, a plugin whose output never
goes quiet (never rests), the other CLAP statuses and the wakes (input, param, request of the plugin, play state).
`device_bypass.rs` covers the bypass: toggling inside the park time is bit for bit what always calling gives and
never clears the plugin, a bypass of ten seconds parks it (call count, dry signal and latency unchanged), the
return is cleared, pre-rolled and faded without a step, a value set while parked reaches the plugin in one silent
call (and automation costs one call in 38 blocks), and an effect bypassed from the first block to the last renders
its dry signal. `crates/plugin-vst3/tests/effect_sleep.rs` does the sleep part with the real test plugins of both
formats and `parked_params.rs` proves that a value set while parked or powered off is in the saved state.
`crates/plugin-hostd/tests/e2e_sleep.rs` renders one script (sleep, wake, a short and a long bypass) in the
plugin's own process and in this one and compares every output block and state meter, and checks the saved state
of a parked effect in both.

Hand checks, not automated (they need real plugins and your ears): put a reverb and a delay on a track, play a
note or a hit and stop; the tail is never cut, and the CPU readout of the device falls to zero once it has died
away. Bypass a heavy plugin and compare on and off a few seconds apart: no click, the sound comes back as it was.
Leave it bypassed for ten seconds: its CPU readout falls to zero; switch it off, with no click. Turn a knob while
it is bypassed, save, reopen: the value is there. A delay with a long delay time stays alive between hits.

## Hardware and manual tests

Tests that need real hardware or a plugin installed on your machine are `#[ignore]`d and never run
in CI. Run them by hand, one binary at a time, on a machine where playing sound is acceptable:

- `crates/audio-io/tests/hw_loopback.rs`, `crates/play/tests/hw_cable.rs` and
  `crates/app/tests/hw_e5.rs` play and record through a virtual audio cable (a loopback device whose
  endpoints are named `CABLE Input` and `CABLE Output`); they refuse to open any other device. Run
  them with `cargo test -p <crate> --test <name> -- --ignored --nocapture`.
- `crates/app/src/app_core_plugins_real_tests.rs` and `crates/plugin-vst3/tests/real_plugin.rs` load
  a real third-party plugin named by `ATOMIK_REAL_VST3` (and the other `ATOMIK_REAL_*` variables
  documented at the top of each file).
- Listening to a render for clicks, zipper noise and aliasing is a manual check; no automated test replaces it.

The checks to run by hand before a release, with stable ids and a report, are in
[RELEASE-TESTING.md](RELEASE-TESTING.md); the hardware tests above are part of it.

A normal `cargo test --workspace` reports these as ignored.

### A scheduled hardware run (recipe)

Nothing in CI runs the hardware tests; a machine that has a virtual audio cable and a virtual MIDI
loopback port can run them on a schedule of its own. Register the machine as a runner (never a shared
one) and give it a nightly job that runs, in this order:

1. `cargo test -p atomik-audio-io --test hw_loopback -- --ignored --nocapture`
2. `cargo test -p atomik-play --test hw_cable -- --ignored --nocapture`
3. `cargo test -p atomik-midi-io --test hw_midi -- --ignored --nocapture`

The tests refuse any device that is not the cable, so a machine with real speakers is safe. Keep the
job out of the pull-request workflows. Until a machine is set up, run the same three commands by hand
before a release and record the result with the release checks.

The audio tests use the same guard as the engine tests: every engine render in `audio_stream.rs`,
`record_tap.rs` and `audio_bounce_alloc.rs` runs under `assert_no_alloc`, and the tests with workers
also install `forbid_on_this_thread` so that an allocation on a worker thread is counted. The worker
counter is process-global, so tests that use it live in their own test binary
(`audio_bounce_alloc.rs`, `audio_stream_workers.rs`).

The recording input (gain, clip-safe, meter) has a test at each layer.
`crates/devices/src/audio_track.rs` covers the two params (range, defaults, the gain on the monitor
to the bit, the bottom as off, the 5 ms ramp, a 0 dB track bit-exact, clip-safe leaving the monitor
alone). `crates/engine/tests/record_tap.rs` (under the counting allocator) records through
`record_tap_gained` at several block sizes: the gain on every sample to the bit, two strips on one
host channel, a gain change gliding with no step and starting at the next batch, clip-safe never
writing a sample above full scale for a hot stereo input (the pair limited together) while the plain
take keeps its overs, a take below full scale untouched to the bit, the release back to the original
level, not-a-number samples written as silence, and the controls' clamping.
`crates/app/src/audio_record_tests.rs` has the settings and the post-gain peak (the params save,
load and undo as one step for a drag; a project without them loads at unity) and
`app_core_rec_audio_tests.rs` records real takes on an offline engine (the exact gain in the file, a
gain turned during the take, clip-safe against a plain take of the same input, two tracks on one
input with their own gains) and checks which track the bar shows and the level and latch it is fed.
`crates/ui/tests/rec_input.rs` drives the section (drag, Shift, wheel, double-click, SAFE, the
meter's hold and latch per track, the room it takes from the clip inspector, the tooltips) and
`seq_snapshot.rs` holds its display-list golden (`transport_rec_input_1x.json`).

MIDI controller data has a test at each layer. `crates/model/tests/controllers.rs` covers
`SetClipControllers` (sorting, empty lanes, validation, undo, a drag as one merge group, note clips
only), split, duplicate and join, `flatten_controllers` (offsets, loops, hiding, a cut ramp) and
project format 19 (byte-exact round trip, version 18 files without lanes, `controllers` before 19,
bad lanes with their JSON path). `crates/engine/tests/song_controllers.rs` (under the counting
allocator) plays lanes against a note log: frames, ramps, the order against notes at one tick, the
chase on a seek and a loop wrap, the reset on stop, compile-time refusals and independence of the
host block size. `crates/devices/src/poly_synth.rs` checks the bend range and the mod wheel by
frequency. `crates/app/src/record_tests.rs` and `app_core_song_tests.rs` record bends and CCs
through a scripted transport (laps, bursts, only-controller takes, the engine's song input).
`crates/ui/tests/piano_roll_controllers.rs` drives the area with the pointer through a real
`Document` (chips, draw, drag, delete, curve, cancel, snap, painted text, Shift-click and rubber-band
selection, a group drag as one undo step, Select All, Delete and Escape on the points, the THIN chip and
the thin and toggle commands) and `seq_snapshot.rs` keeps a golden of it. The message lane (program
changes and SysEx) is driven the same way by `crates/ui/tests/piano_roll_messages.rs` (the MSG chip, add,
drag, steppers, delete, clear) with its own golden, and its pure edits are tested in
`crates/ui/src/midi_lane.rs` and `crates/model/src/midi_data.rs`. The pure edits are in
`crates/model/src/controller_edit.rs` (capture, paste with range mapping and clipping, group move,
thinning of ramps and held values), the clipboard in `crates/app/src/app_core_clipboard_tests.rs`
(copy, cut and paste of points, the playhead advance, the paste into another lane kind, points
past the clip) and the sampler's wheel in `crates/devices/src/sampler/tests.rs` (bit-identical at rest,
vibrato depth, cutoff) and the MIDI chart. `crates/mcp/tests/stateless.rs` checks the inspection.

Automation recording has a test at each layer. `crates/model/tests/automation_rec.rs` covers the
write modes, the pure `PassRecorder` and `thin_points` (a ramp, a trapezoid, a sine within the
tolerance, step points), the `SetLaneWriteMode` command (undo, rejections), a take as one batch
step, and project format 18 (byte-exact round trip, version 17 files on Touch, `write` before 18,
bad names, a note lane). `crates/engine/tests/song_automation_hold.rs` (under the counting
allocator) holds and releases lanes while playing, and `song_automation_skip.rs` checks that a
lane is sent only when its value changed, and again after an outside edit, a locate or a release.
`crates/app/src/app_core_autorec_tests.rs` runs
takes through the core with the recording sink and a scripted transport (the three modes, the hold
calls, loop passes, thinning, one undo step for several lanes, cancel on an engine restart) and once
on a real offline engine. `crates/ui/tests/automation_write.rs` drives the lane header buttons, and
`crates/mcp/tests/session.rs` clicks them through the MCP session.

Automation tracks (a channel, the master or an effect automated on a track of its own) have a test
at each layer. `crates/model/tests/automation_only.rs` covers `AddAutomationLane` on a channel and
an effect (the track, a second lane, undo, redo), the refusals (internal and unknown params, note
lanes, solo, arm, `AddTrack`), automation clips and flattening, removal of the track and of the
device, moving and colouring, mute and solo through `effective_tracks`, `DuplicateTrack`, and
project format 34 (the round trip byte for byte, a version 33 file, a track on a device without
notes before 34, and the malformed shapes). `crates/render/tests/automation_only.rs` bounces a fader
lane and an effect lane (the sound changes, bit-identical across block sizes and workers), a flat
lane against the param set to its value, a mute and a solo elsewhere.
`crates/ui/tests/automation_track.rs` covers the header row (mute only, the first lane's mode and
arm buttons, the clip and the points in it, collapsing, a folded first lane, folder buttons,
drawing) with the golden `arrangement_automation_track_1x.json` and an ignored preview PNG;
`crates/ui/tests/automation_shown.rs` covers the strips and the master following a lane and showing
the mark. The app tests are in `shell_macros_tests.rs` (Edit Automation from a mixer strip knob and
from an effect, selecting an automation track), `app_core_autoview_tests.rs` (strips and master
following the song) and `app_core_autorec_tests.rs` (a take on a fader lane);
`crates/mcp/tests/stateless.rs` checks `automation_only` in `project_inspect`.

Takes and comping have a test at each layer. `crates/model/src/takes_tests.rs` holds the pure comp
rules (cutting a range out of a comp, joining touching segments, the layered comp of a fresh group,
what deleting a take hands on, the comp check, the compiled note and audio clips with their source
offsets and fades). `crates/model/tests/takes.rs` runs the five commands through a `Document` (each
one undo step with byte-exact redo, every refusal changing nothing, what the engine's flatten sees,
the audio regions of a comp, referenced assets and relink, project format 20 with a loader test for
a version 19 file and every bad group named by its JSON path) with a property test over random take
edits (undo, redo and a save round trip of every state). `crates/app/src/app_core_song_tests.rs` and
`app_core_rec_audio_tests.rs` record loop passes through the core (MIDI and audio) into one group
and one undo step. `crates/ui/tests/takes.rs` drives the strip and the take rows with the pointer
through a real document (open and close, pick, comp drag, Escape, delete, flatten, painted names)
and keeps a display-list golden (`arrangement_takes_1x.json`;
`cargo test -p atomik-ui --test takes -- --ignored` writes a preview PNG).
`crates/model/tests/takes_follow.rs` covers the takes clipboard (capture, paste into a group and onto a lane,
a refusal for the wrong kind, a missing group or a missing asset, a paste into another song) and the clip
commands on a take (one undo step, the compiled lane clip follows, a refusal changes nothing), and
`doc_sequences.rs` runs an edit of a take among the random take commands. `crates/app/src/app_core_takes_tests.rs`
runs the menu actions, Edit > Copy, Cut and Paste on a focused row, a paste across New, a file (audio and MIDI)
imported as a take and a take opened in the piano roll; `workspace_tests.rs` checks the clipboard follows the
routed song and `shell_midi_tests.rs` the dialog request. The take keys and the new menu rows are in
`crates/ui/tests/takes.rs`.
`crates/render/tests/takes.rs` bounces an audio comp (the tone of each segment, sample-exact inside
a segment, no click at the splices where the comp fades while the same cuts as plain clips jump) and
a note comp (the pitch of each bar), and checks that a comp bounces like its flattened group, after
undo, after a save and load, and at any host block and worker count. `crates/mcp/tests/stateless.rs`
checks the inspection.

Quantize and grooves have a test at each layer. The unit tests in `crates/model/src/groove.rs` pin
the arithmetic: snapping to the nearest target, strength 0 and 0.5, idempotence, the 50 to 75 %
swing scale, a note captured by the nearest *swung* position, the song's grid under a clip that
starts off the grid, groove offsets and velocity, a groove setting the grid, selected notes only,
snapped ends, `(tick, key)` collisions that keep both notes, humanize that is bounded,
deterministic, independent of the other notes and inside the tick range, extracting a groove, the
built-in grooves, validation messages, and the splitmix hash against the DSP crate's pinned value.
`crates/model/tests/groove.rs` runs the commands through a `Document` (one undo step over several
clips with byte-exact redo, what the engine's flatten plays, `QuantizeNotes`, every refusal changing
nothing, humanize across a save and load, the library undo and re-apply by name, the 64-groove
limit, `ExtractGroove` and applying the extracted groove to another track, the clips a take group
compiled left alone) and project format 21 (round trip, canonical text, a version 20 file loads
without grooves and refuses the field, bad grooves refused with their JSON path).
`crates/ui/tests/quantize_panel.rs` drives the panel (steps and ranges, the wheel, the groove
picker, the dimmed grid, APPLY and EXTRACT needing a target, the library list scrolling and
deleting, the settings becoming valid parameters) with a display-list golden
(`quantize_panel_1x.json`) and an ignored PNG preview
(`cargo test -p atomik-ui --test quantize_panel preview_png -- --ignored`, written to
`target/preview/`). `crates/app/src/shell_quantize_tests.rs` covers the menu item, `Ctrl+K` in the
arrangement and in the roll and the roll's QUANT and `...` buttons (the panel's last settings
applied without opening it, one undo step, a collision keeping both notes), the panel opening and
closing, settings kept between openings, APPLY on selected clips and on selected notes of the roll
as one undo step, EXTRACT choosing the new groove and DELETE; the MCP tests cover the inspection and
the panel through `session_command`; `crates/render/tests/groove.rs` bounces swung, grooved and
humanized songs (closed-form onset frames, the same bytes as hand-placed notes, any block and any
worker count) and, for the live groove, a groove on a track that changes the bounce and gives the
original bytes back when removed, the same bytes as notes written at the moved ticks, any block
and worker count and a save and load. The live groove has its own model tests in
`crates/model/tests/live_groove.rs` (the flattened notes, the strength, a template edit reaching
every track, rename and delete following in one undo step, refusals, format 43 round trip and
refusals), an op family in `doc_sequences.rs`, two app tests (the engine hears the groove and the
stored notes stay; the MIDI file has it) and the Track Panel rows in
`crates/ui/tests/track_panel.rs`.

Checks of the plugin sandbox that need a real plugin and a real kill, by hand:

- Open the PARAMS pane of a plugin while it loads a large sample or rebuilds its editor: the plugin
  stays alive, the pane keeps its last texts, and a warning in the plugin log says it is slow.
- Kill the app from the task manager (or `kill -9`) with several plugins loaded: no
  `atomik-plugin-host` process remains within five seconds, on Windows, Linux and macOS.
- Close a project that holds forty plugins, a few of them slow to quit: the window comes back in
  seconds, not a minute.
- Play a project whose plugin you then freeze in a debugger for several seconds: the plugin turns
  CRASHED with a reason that says it stopped answering, then comes back by itself with its last
  state; a bounce of the same project is not affected.

## Autosave and crash recovery

`crates/app/src/recovery_tests.rs` covers the plumbing: a torn write leaves the original file (and
the next write replaces the leftover), a corrupt `settings.json` or `ui-state.json` is renamed
`.bad` with a message, 20 back-to-back snapshots keep the newest three, the session marker
lifecycle, the orphan scan (dead and live pids, young files) and a truncated-header sweep of the
recording reader. `crates/app/src/app_core_autosave_tests.rs` covers the app core: a dirty project
with no plugin gets a snapshot after the period and a clean one none, autosave off, the unclean-exit
banner after a run that did not quit cleanly, and a recovered recording (a track, undo, redo, the
file deleted on save). Hand checks: kill the app (Task Manager, End task) during a recording and
again after an edit, start it, and use OPEN RECOVERY and the `Recovered take` track; the MCP recipe
is `session_open`, edit, kill the server process, `session_open` again.

### Kill tests (headless)

Two tests end a process from outside, the way Task Manager does, and check what the next start or
the rest of the app sees:

- `crates/app/tests/kill_recovery.rs`: the test executable starts itself again as a child (an
  environment variable selects the `child_session` test) that edits a document on the null
  backend, lets the autosave write its snapshot (the test advances the clock past the period by
  hand, so nothing waits) and then idles. The test checks the child holds its session marker,
  kills it (`Child::kill`), waits until the marker's lock is free (`session_alive` is false), and
  opens a new core on the same recovery folder: the unclean-exit banner offers the recovery, OPEN
  RECOVERY gives the edited document (a device, two parameters, the tempo, equal to the same edits
  made in this process), and a later clean start is quiet.
- `crates/plugin-hostd/tests/e2e_kill_one.rs`: two sandboxed plugins play through the real
  `PluginManager`; the test finds the process of one (`PluginManager::native_handle`) and kills
  it with `taskkill` or `kill -9`. It checks one `Crashed` event for that instance only, the
  CRASHED device state, the other plugin still processing, the state captured before the kill
  restoring into a new instance, and no child left (`Sandbox::finish`).

Both take well under a second and wait on conditions with a generous bound. Run them with
`cargo test -p atomik-app --test kill_recovery` and
`cargo test -p atomik-plugin-hostd --test e2e_kill_one`. The CRASHED text and the reload of the
app core stay with the null-backend tests of the app (`app_core_plugins_sandbox_tests.rs`); the
real window is a hand check: start the app with a plugin loaded and an edit made, kill `atomik`
from Task Manager, start it again and use OPEN RECOVERY; then kill one `atomik-plugin-host`
while the song plays: the app stays up, that device shows CRASHED, the others keep sounding, and
a save keeps the plugin's last state.

## Logs, crash reports and diagnostics

`crates/app/src/logging.rs` has the rotation tests (writing past the limit keeps three files, a
reopened log appends, a folder that cannot be made is an error and the logger still works),
`crash.rs` the hook tests (a panic on a thread writes a report with the message, the thread, a
backtrace, the version and the devices, the guard puts the previous hook back, a panic on a render
thread writes nothing and the UI thread's flush does, an unnamed thread that ran a stream callback counts as an
audio thread), `diagnostics.rs` the report tests (home
folders hidden in every spelling, the log, the crash report and the counters present, a report with
no files) and `status.rs` the status-bar string with every counter.
`crates/app/tests/no_eprintln.rs` fails when production code of any crate but the command-line
programs calls `eprintln!`. `crates/app/src/shell_diagnostics_tests.rs` drives Help > Export
Diagnostics and the logging of growing counters; `crates/mcp/tests/session.rs` checks `overload` in
`session_status`.

Hand checks (a person at the machine):

- Start the app and look in `<config folder>/logs`: `atomik.log` has the version line and the
  startup status. Run the stress song (File > Stress Test > Stress Song) for ten minutes: the log stays small
  unless a counter grew, and the audio path writes nothing into it.
- Make a crash: a debug build with a `panic!` in a command, or kill a worker thread by hand.
  `crash-<timestamp>.txt` appears next to the log with the message and backtrace; Help > Export
  Diagnostics then includes it and the log, and the file names no home folder.
- Unset `APPDATA` (Windows) or `HOME` and `XDG_CONFIG_HOME` (Linux, macOS) and start: a toast says
  there is no config folder, and plugin scanning, the journal and recovery still work for the run,
  in the temp folder.

### Finding what blocks the UI

When the app freezes or lags with a plugin loaded, read `atomik.log` in `<config folder>/logs` (Help > Export
Diagnostics carries its tail). Three kinds of line say where the UI thread waited:

- `ui stall 10012 ms: CaptureState [m1] (timed out)` is a call the UI thread made on a plugin's process that took
  at least 50 ms (`STALL_THRESHOLD`): the call, the device, the milliseconds and how it ended (`answered`,
  `timed out`, `child gone`). The same line is in the plugin log of the app. It comes from the control link in
  `crates/plugin-sandbox/src/link.rs`, so a fast call writes nothing; the tests in
  `crates/plugin-sandbox/src/tests/rpc.rs` pin that one late answer leaves exactly one record. The state of a
  plugin is asked for in the background in the live app, so a `CaptureState` line now means a save, an archive, a
  share, an audio restart, an undo or a command that could remove a device waited for the plugin; the tests in
  `crates/plugin-sandbox/src/tests/background.rs` pin that a background request leaves no record, and
  `app_core_plugins_capture_tests.rs` counts the synchronous captures of the paths that must not wait.
- `ui stall 180 ms: frame` is a whole UI tick or window redraw that took at least 100 ms. At most one such line is
  written per second, and the next says how many it hid. Only the windowed app writes it (a bounce, the QA server
  and the tests do not).
- `plugin [m1] created in 2.31 s (spawn 0.04, instantiate 1.90, restore 0.00, activate 0.31, attach 0.06)` is the
  load of a plugin by stage: starting its process, the process loading the plugin (this includes the time the app
  takes to get to it, since the creations are taken one per frame in order), restoring its state, activating it and
  attaching it to the rack.

Help > Export Diagnostics also counts the plugin-call stalls and the slow frames since the app started, each with
its longest. `crates/app/src/ui_stall.rs` has the tests of the line shapes and the rate limit.

The parameter pane, the patch browser and preset loads do not wait for a plugin either.
`app_core_plugins_presets_tests.rs` uses the null backend's busy mode and its poll-counted delays
(`NullStats::set_soft_busy`, `set_preset_delay`, `fail_next_preset_list`) to pin that the pane opens at once,
that the list is asked for once, that a failed list is asked for again at the next opening and not sooner than a
pause later, and that a load's undo step goes back to the settings from before it. The `soft.rs` tests of
`crates/plugin-sandbox/src/tests` hold the same requests in the fake child until the test releases them, and
`crates/plugin-hostd/src/control/tests.rs` pins that the preset walk answers from a thread of its own while the
main thread goes on. `app_core_plugins_layout_tests.rs` counts the engine starts (`OfflineSink::resets`) to pin
that a changed layout replaces one device and not the engine, and `crates/app/src/plugin_cache_writer.rs` has the
tests of the thread that writes `plugins.json`.

Two more groups are in the report. For lost input (the `input overruns` of the status line) it gives how many times
the render callback trimmed the captured input, the most frames the ring held just before such a trim, the smallest
and the largest callback seen and the buffer size the stream was opened with, so a trim count that grows with a
backlog far above the callback size (capture running ahead) can be told from one that grows with a backlog just over
it (a threshold that follows the current callback too closely). The allowed backlog (what the ring may hold beyond one
callback, in frames and milliseconds) is in the same line, and in the status line while extra room is in use. A DEBUG
line `input trimmed: 3 trims, backlog max 1440 frames, allowed 1536 frames, callback 96..480 frames, buffer 480` is written when the count rose (run with `ATOMIK_LOG=debug`). And
it gives the render workers: their count, the linger, and the idle spins and parks so far, next to the late sandbox
batches of the overload counters. `crates/audio-io/src/telemetry.rs` and `stream.rs` test the counters, `slack.rs` the trim rule (bursts against
callbacks of uneven size lose nothing, drift is counted and never moves the allowance, packets grow it until nothing
is lost and it then stays, it comes down window by window when the bursts stop, a freak callback is forgotten, a take
lands on the same frame at either end of it),
`crates/engine/tests/worker_linger.rs` the worker read-out (and, ignored, a paced benchmark of the callback
duration, the idle spins and the process CPU per worker count and linger: `cargo test -p atomik-engine --release
--test worker_linger -- --ignored --nocapture`), `crates/engine/src/load_gate.rs` the pure load rule (the shares, the fast enter, the slow leave, no
flapping, the holds after a transport start and while a cost is unknown, the smoothing) and
`crates/engine/tests/load_gate.rs` the same with a real pool and a fake clock the devices advance
(many cheap nodes park every worker although a level of them would save time spread; a plan that
turns heavy is busy within three batches and one that turns light stays busy for most of a second;
no batch of a plan that needs help runs on the audio thread alone, neither at the end of the hold
after Play nor after a rise while busy; a plan that needed help while playing stays busy through a
quiet section and a plan that never did plays inline; pinned devices wake no worker; an offline
engine hands every level over; the output is identical for the live rule, the offline rule, forced
inline and forced dispatch, also while the busy state flips; `load_gate_alloc.rs` runs the flips
under the allocation guards; the tests that exercise the hand-over itself build their engine with
the rule forced to dispatch), and
`diagnostics.rs` and `session_tests.rs` the report and the status.

Three more groups say how the app starts and how busy the UI is, with no behaviour change (the log is at INFO, the
last at DEBUG). `startup 412 ms: first frame presented` is one line per stage with the milliseconds since the process
began: `first window created`, `graphics adapter chosen`, `device and renderer ready`, `first frame presented` and
`audio stream running`, each written once. `graphics adapter: <name> · <backend> · <type> · <driver>` names the
adapter the renderer uses (backend DX12, Vulkan or Metal; type discrete, integrated, virtual, CPU or other); it is
also in Help > Export Diagnostics, which says "not chosen yet" before the first window. With `ATOMIK_LOG=debug` a line
`ui activity: 60 wakes/s, main 60 paints/s (live 58, input 2)` is written every 5 s for the last full second: the
event-loop wake-ups and, per window, the paints, split by what asked for them. `input` is the person (pointer,
wheel, keys), `live` a view that keeps itself painting (the playhead, the meters, a scroll), `update` a change
something marked on a tick (an engine or plugin poll, a finished load, a live value; the first paints too),
`resize` a size or scale change, `focus` a window gained focus or was uncovered, and `surface` a frame that was not
shown and is painted again. The report has the last second and the totals since the start. The wake-up and paint
counts are plain integers on the UI thread (`crates/app/src/ui_activity.rs`, tested with explicit durations);
`startup.rs` has the tests of the line shapes and `platform/gpu.rs` those of the adapter words. When a window is
held back by the frame cap the line adds `rack 940 deferred/s` beside its paints (a paint wanted too early, counted
each time it is asked for; the paint itself is counted when it happens).

### Measuring the running app

`scripts/perf/sample-app.ps1` (Windows PowerShell 5.1, Windows only) measures the real app, so a change that is meant
to make it lighter can show a before and an after from the same tool. Build the release app first (`cargo build
--release -p atomik-app`), then run it from the repository:

```text
powershell -ExecutionPolicy Bypass -File scripts\perf\sample-app.ps1 -Scenario all
```

The parameters are `-Exe` (default `target\release\atomik.exe`), `-Scenario` (a name, a comma separated list, or
`all`), `-Settle` (seconds after the first window, default 15), `-Window` (seconds sampled, default 20), `-Affinity`
(a processor mask, default none), `-OutDir` (default `atomik-perf` in the temp folder) and `-ExtraArgs` (more app
arguments for every scenario). For each scenario it makes a fresh temporary settings folder and library folder (a
reused settings folder keeps the saved window layout and skews the numbers; a settings file is written so that the
first-run audio setup panel, which repaints all the time, does not open), starts the app with `--settings`,
`--library`, `--no-midi` and `--quit-after`, waits for the first window, settles, samples, and deletes the
folders. It writes one CSV (`perf-<date>.csv`, a row per scenario) and prints the same as a table. The exit code is 0
unless the app crashed in a scenario. **It never passes `--play`**: the transport stays stopped, nothing sounds, and
the script refuses `--play` in `-ExtraArgs`. The measuring needs no sound, and a test machine may be in a room.

The scenarios are `empty-noaudio` (`--no-audio`), `empty` (the audio stream runs, the project is empty),
`empty-workers0` (`--workers 0`), `stress` (the 100-device rack, `--stress`), `stress-workers0`, `stress-workers2`,
`stress-audio-fx` (`--stress-audio --stress-fx`), `stress-detached` (`--stress --no-audio --detach rack,console`) and
`stress-plugins` (`--stress-plugins`). The last needs the test plugins (`cargo build -p atomik-test-clap`) and the
plugin scanner next to the app; when they are missing the script says so and writes a skipped row.

`-Minimized` minimizes the window after the settle time and samples the minimized app (the row's scenario gets the
suffix `+min`); with the transport stopped it should cost less than the same scenario with the window open.

The columns:

- `CpuPctOneCore`: the process CPU time over the window as a percentage of one core, so 100 is one core fully busy and
  800 is eight. This is the number to watch on a machine with few cores.
- `WS_MB`, `Private_MB`: working set and private bytes at the end of the window. Private bytes are what the app
  holds; the working set is what is resident now.
- `Threads`, `Handles`: of the app process. `Children`: its child processes with their private megabytes (plugin
  host processes, once plugins are loaded).
- `GpuUtilPct`, `GpuDedicMB`: GPU engine use and dedicated GPU memory of the app, from the Windows performance
  counters; empty where the counters are missing. `Adapter` and `FirstFrameMs` are read from the run's own log (the
  lines of the previous section), so a row says which adapter it ran on.
- `UiP50ms`, `UiP95ms`, `UiMaxms`, `UiTimeouts`, `Probes`: how quickly the window answers. Every 100 ms the script
  sends the main window a `WM_NULL` message and times the round trip through the app's window procedure; a probe not
  answered in 2 s counts as a timeout. A busy or blocked UI thread shows here first. Reading them next to the
  `ui stall` lines of the log says what blocked.
- `WakesPerSec`, `PaintsPerSec`: the average of the app's own `ui activity` lines after the settle time: the event
  loop's wake-ups and the main window's paints per second. The script runs the app with `ATOMIK_LOG=debug` unless the
  variable is set, because those lines are debug lines. An idle app with the stream open reads about 10 wakes, a
  minimized one about 4, a playing one about 60.
- `FirstWindowMs`: from the start of the process to a window handle.

Two ways to look at a small machine on a development machine:

- Two cores and four threads: pin the app with `-Affinity 0xF` (the first four logical processors, which are two
  cores with hyper-threading). The app picks its number of render workers when it starts, before the mask applies, so
  give it explicitly with `-ExtraArgs '--workers','3'` (or `1`, `0`) and a scenario that does not set one, for
  example `-Scenario stress -Affinity 0xF -ExtraArgs '--workers','3'`. A mask of other width gives other core counts.
- Software rendering is not a recipe: the Windows software adapter is not usable for this renderer (the app does not
  run on it), so there is no way to try software rendering here. To see which adapter a run used, read the
  `graphics adapter:` line of the log or of Help > Export Diagnostics.

For a tester with an integrated-graphics laptop: build the release app (or install a release and pass `-Exe` its
path), run `-Scenario all` once with the laptop on mains power and idle, and send back the CSV and the file Help >
Export Diagnostics writes (home folders are already hidden in it). The CSV rows and the adapter line are enough to
compare that machine with the reference rows of `perf/BASELINE.md`.

### Plugin load and overhead sweep

`crates/plugin-hostd/tests/sweep.rs` loads N instances of a gain plugin through the real host path (a plugin manager
over the sandbox backend, or over the plugin formats in the test process) and prints one row per shell, sandbox mode
and N. It is a manual benchmark, ignored by default; release gives honest times:

```text
cargo test --release -p atomik-plugin-hostd --test sweep -- --ignored --nocapture
ATOMIK_SWEEP_COUNTS=1,3 cargo test -p atomik-plugin-hostd --test sweep -- --ignored --nocapture
```

The shells are the built-in `null` plugins (sandbox only, they live in the child) and the test CLAP and VST3
libraries. "in process" is the sandbox off; "child each", "child per file" and "one shared child" are the three process
modes of the sandbox (a shared child holds 16 instances, then another starts). `ATOMIK_SWEEP_COUNTS` changes the counts
(default `1,10,30`) and `ATOMIK_SWEEP_ONLY` keeps the rows whose "shell where" label contains its text (for example
`vst3 child each`). A full run takes about four minutes, and the machine should be otherwise idle. The columns:

- `load ms`, `per ms`: the whole run of N blocking `instantiate` calls, and the median of one call. The library of a
  format is loaded by its first instance, so the row of N = 1 carries that cost alone.
- `children`, `consoles`: the processes below the test process, and the console hosts below it (Windows starts one
  for a child that has a console; the sandbox's children are detached and have none, so the column is 0; a console
  host is not a plugin process and is counted in the other columns).
- `MB`, `thr`, `hdl`: what N instances added to the test process and everything below it, per instance: private bytes
  (resident bytes on macOS), threads (not on macOS) and open handles (Windows) or file descriptors (Linux, not macOS).
- `cpu parent`, `cpu child`: the share of one core the test process and the children used while the N instances
  processed silence for four seconds at 48 kHz, in 256-frame callbacks (four 64-frame batches of every instance), the
  normal block path of the manager. The test process paces and runs the batches itself, so its figure includes the
  host side of the round trips.

The numbers come from the process table (`powershell` on Windows, `/proc` on Linux, `ps` on macOS), which keeps the
file free of `unsafe`. The rows of the reference machine are in [perf/BASELINE.md](../perf/BASELINE.md).

The ordinary test of the file, `three_instances_have_the_expected_child_processes_and_threads`, asserts what does not
depend on the machine, with three instances of the `null` gain: three children in the default mode and one in the
per-file and shared modes (counted by the backend and by the process table), no console host for a child, the
same thread count in each of three children, one more thread in a shared child for each instance, and no process or
thread of the test process left after the instances are gone. Absolute thread counts are not asserted: the system's
loader starts helper threads by the number of cores. Times and bytes stay in the sweep. What the sweep leaves to a
person: running the windowed app with `--stress-plugins` and the sandbox on and off (`scripts/perf/sample-app.ps1`
scenario `stress-plugins`) adds the part of the cost that lives in the app: the editor windows, the interface's own
memory and the GPU, which the host path here does not exercise.

## Graphics device loss

The decisions are unit-tested without a GPU: the back-off schedule, the surface size clamp, the forced-loss period,
the state machine from "lost" to "tear down" to "rebuild" (`platform/gpu_recovery.rs`) and the flag the driver
callbacks set (`platform/gpu.rs`). Creating and rebuilding real surfaces needs a window and a GPU, so there is no
automated test of the rebuild itself; this is the hand check.

`ATOMIK_GPU_LOSS_EVERY=<seconds>` (at least 1) makes the app destroy its graphics device that often, which takes the
real device-lost path: the callback fires, the surfaces are dropped and everything is built again. Run the release
app with a throw-away settings folder and no sound (never `--play`), for example:

```text
set ATOMIK_GPU_LOSS_EVERY=6
target\release\atomik.exe --settings %TEMP%\loss\settings.json --library %TEMP%\loss\lib --no-midi --stress --quit-after 40
```

Expect each window (also the detached rack and mixer, with `--detach rack,console`) to flash black for a moment and
repaint, and `atomik.log` to hold a pair of lines for every loss: `graphics device loss forced by ...` and `graphics
device lost: ...` (WARN), then `graphics restored (attempt 1); graphics adapter: ...` (INFO). A failed attempt would
log `graphics rebuild attempt N failed: ...; next attempt in X s` instead, and the app keeps running.

## Graphics adapter selection

The rule is unit-tested without a GPU (`platform/gpu_select.rs`): a table of machines (integrated and discrete,
discrete only, software only, an adapter that cannot present, a name, the power preference), the message texts in
English and French, and the report that shows a box only to an attended run. The adapter is never a software one
unless `WGPU_ADAPTER_NAME` names it, and the same rule serves the first start and every rebuild after a lost device;
a rebuild that finds no adapter logs and tries again on the back-off, it never shows the box.

By hand, with the release app, a throw-away settings folder and no sound (never `--play`); each run needs a machine
with a hardware adapter and, for the first check, the Windows software adapter (`Microsoft Basic Render Driver`):

```text
set WGPU_ADAPTER_NAME=Microsoft Basic Render Driver
target\release\atomik.exe --settings %TEMP%\gpu\settings.json --library %TEMP%\gpu\lib --no-midi --quit-after 20
```

- The software adapter named by hand still starts, with a `WARN` line in `atomik.log` that it is not supported and may
  crash (it usually does, a few seconds after start: that is the reason for the warning).
- `set WGPU_ADAPTER_NAME=no such adapter` (or `set WGPU_BACKEND=gl` on a machine without an OpenGL driver) must end
  with a non-zero exit code and an `ERROR` line that says a graphics driver is needed and lists what was found. This
  run is scripted (`--quit-after`), so there is no box; without `--quit-after` the same start shows the box and
  waits for a click.
- With no variable set the app starts as before and logs the same `graphics adapter:` line.

## Device loss and stalled streams

`crates/audio-io/src/liveness.rs` has the pure liveness tests (the `max(4 periods, 250 ms)`
threshold, `stalled_stream_is_reported` with a simulated timeline, a stream that never starts, a
lost device) and `stream.rs` the error-callback test (only a gone or invalid device is a loss, and
the loss is sticky) and the input-overrun counting on a starved ring. `crates/app/src/session_tests.rs`
drives `LiveSession` through a fake stream whose callbacks stop (`stalled_stream_is_reported`,
`a_reset_restores_the_callbacks_of_a_stalled_stream`), the counters in the overload block and the
fall back to the last working configuration. `crates/app/src/shell_device_loss_tests.rs` covers the
shell: `failed_apply_keeps_last_good_settings` (the settings file is byte for byte unchanged), the
toast once per stall, the reset to the default devices only when the setting is on, and
`status.rs` the status-bar strings and the dialog's drift warning (different devices warn, one
device does not). The return of a chosen device is covered with the session fake
(`the_chosen_device_is_taken_back_once_it_is_listed_again`, one try, never while it is only listed) and in
the shell (`the_chosen_device_comes_back_by_itself_when_it_returns_after_a_loss`, held while the song plays).
No test unplugs a device; the callbacks stay allocation-free under the existing `audio-io` allocation tests.
`crates/engine/tests/control_faults.rs` panics a device in `set_param` and in its meter read: only that
device is silenced and named, and the healthy path allocates nothing.

Hand checks, not automated (they need an audio interface and your hands):

- Play the stress song through a USB interface, unplug it, and look at the status bar and the
  toast: `AUDIO DEVICE LOST` (or `AUDIO STOPPED` on a driver that just goes quiet) within about half
  a second. Audio > Restart Audio with the interface still out reports why audio is off; plug it
  back in and Restart Audio plays again.
- A contained engine fault restarts the audio by itself (`crates/app/src/fault_restart.rs` has the rule with simulated
  time; `shell_device_loss_tests.rs` has the shell cases: a fault while stopped bypasses the named device and restarts
  once, a fault during playback waits for the stop, two faults inside a minute restart once, the fourth is left to the
  user, an undone bypass that faults again obeys the minute; `app_core_plugins_sandbox_tests.rs` has the crashed
  plugin that is left to its own path). No real device panics in these tests: they feed the shell the status the
  engine reports. Hand check: there is no menu command that makes a device panic, so only a build with a deliberately
  broken device can show it end to end; the visible result is the message "Audio restarted after a fault in <device>;
  the device is bypassed", the device bypassed (Edit > Undo brings it back) and sound again with the transport stopped.
- Turn on Audio Settings > If the audio device is lost > Switch to the default devices, repeat: the
  app moves to the default output by itself with a toast, and `settings.json` still names the
  interface. Do it once for each host (WASAPI, ASIO where built, CoreAudio, ALSA).
- With that setting on (or after applying a device that could not open), plug the interface back in:
  within a few seconds the app switches to it by itself with a toast, and does not while the song plays.
- Apply a device that cannot open (an exclusive-mode device held by another program): a toast says
  so, the previous device keeps playing and `settings.json` is unchanged.
- Choose an input and an output on two different interfaces and record for a minute: the dialog
  warns about drift, and `input overruns` appears in the status bar when the clocks slip.

## Several MIDI inputs

`crates/app/src/midi.rs` tests the shared live feed: two ports into one target, a note-off that
follows its note-on across ports and a moved target, a mapping-only port, the order of the queue
(`LiveFeed::admit`) and the cap of two buffers past the host frame, so a note stamped far ahead
cannot block the head note. `session_tests.rs` drives `LiveSession` through a fake backend whose
ports can be sent bytes and unplugged: every enabled port open at once, switching one off closes
only that port, a port plugged in later opens on a rescan, a role change reopens one port, and two
settings that name one port open it once. `settings.rs` tests the old `midi_input` file (it loads
as one enabled input and is saved in the new form). The dialog tests cover the switches and the
re-listing, `shell_device_loss_tests.rs` the one second re-listing and the rescan command,
`app_core_master_keyboard_tests.rs` the Standard and Separated modes, Manual Rec and the clear
buttons (one undo step each), and `crates/ui/tests/arrangement_master_keys.rs` the corner buttons
and the header arrow. `session_midi_input` with a `port` argument is in `crates/mcp/tests/midi.rs`.

Hand checks, not automated (they need two MIDI controllers):

- Plug in a keyboard and a pad controller, switch both on in Audio Settings > MIDI inputs: both
  play the selected instrument at once, with no stuck notes when you release keys on both together.
- Switch one off: it stops playing at once and the other keeps going. Switch it on again.
- Unplug a controller while Audio Settings is open: the list drops it within a second; plug it in
  again: it reappears and, if switched on, opens (the status bar lists the open ports).
- Plug in a USB audio interface while Audio Settings is open: it is not listed until you press Rescan
  (next to the audio hosts); leave the dialog open for a minute: the window never stutters.
- Unplug it with the dialog closed, plug it in again and use Audio > Rescan MIDI Ports.
- Set a pad controller to mapping only, map a pad to Play: the pad runs the transport and plays no
  note; the keyboard still plays.
- Workflow > Master keyboard > Separated: click the arrow on one track header, then select other
  tracks: the keyboard keeps playing the first. Click the arrow again to hand it back.
- Click MAN REC in the arrangement corner: selecting tracks no longer arms them. M and S clear all
  mutes and solos; Edit > Undo takes each back in one step.

## Per-note expression (MPE)

`crates/core/src/mpe.rs` and `crates/midi-io/src/mpe.rs` test the zones (lower and upper, 15 members, two zones
sharing 14, the newer winning) and the input: a member channel's bend, pressure and CC 74 as the expression of its
note, two notes on two channels, what a channel holds starting the next note, the master channel and channels
outside the zones read as before, the configuration message (and not on a member channel), RPN 0 per channel,
running status. `crates/app/src/midi.rs` routes the events to the device that holds the key, `settings.rs` and the
dialog tests cover the per-input switch, `record_tests.rs` the capture (held notes only, input quantize, loop
wraps), `crates/model/tests/note_expression.rs` the data (file round trip, an older project unchanged, flattening
with offset, loop, mutes and hiding, joins, layering, one undo step to clear), `crates/engine/tests/song_expression.rs`
the player (frames, the note's end, seeks, block sizes, no allocation), the three instruments their own tests, and
`crates/render/tests/note_expression.rs` a bounce whose pitch follows a curve at every block size.
`crates/app/src/midi_file_tests.rs` writes and reads an MPE track.

Editing and sending: `crates/model/src/expression_edit.rs` tests the pure steps (add,
move as a group, delete, freehand thinning, scaling, apply to several notes) and `crates/ui/tests/piano_roll_expression.rs`
the gestures through a real document (add, move, Shift, Ctrl, the four ways to delete, the rubber band, the Pencil
stroke, Escape, the 1024 cap, apply; each one undo step), with two display-list goldens in `seq_snapshot.rs`.
`crates/core/src/mpe_out.rs` tests the allocation of channels, the configuration message bytes and the bends,
`crates/midi-io/tests/mpe_roundtrip.rs` reads what it sends back with the MPE input, `crates/devices/src/midi_out/tests.rs`
the device (zones, rotation, bends, offs, the first values before the note on, global messages on the master
channel, switching off; every test runs under the allocation guard), `crates/engine/tests/midi_tap.rs` a note with a
pitch curve through the engine, and `crates/plugin-host/tests/device_mpe.rs` the plugin device (raw messages, zone
announcements, switching the option).

Hand checks, not automated (they need an MPE controller):

- Switch the controller's port to MPE in Audio Settings > MIDI inputs with MPE (a click steps through the zones)
  and play a chord on the poly synth, bending and pressing each finger: only that finger's note bends and
  brightens. With MPE off the same controller bends every note together.
- A controller that sends the MPE Configuration Message needs no setting of the zone: play, and the zone it
  announced is the one in use (a lower zone of 7 members on channels 2 to 8, say).
- Arm the track and record a chord with moving fingers: the clip's notes show a strip under the selected note with
  three curves; undo and redo the clear button; play it back and compare with the live sound.
- Export the clip as a MIDI file and import it again: the notes come back with their curves; open the file in
  another MPE aware program and check that the notes bend one by one.
- Select a note, press the strip's tabs, click to add points, drag them, Alt-click one, drag a rubber band round
  several and move them, draw with the Pencil, undo each step; select three notes, open the strip (Edit Note
  Expression) and press APPLY.
- Set a MIDI Out device to a lower zone with a hardware MPE synth or an MPE aware program on a virtual port: the
  zone is announced when you press play, each note of a chord bends on its own and a note off ends the right
  note. Switch the zone off while notes sound: nothing hangs.
- Switch MPE on in the panel of a CLAP plugin that takes MIDI and play a bent note: the plugin sees one note per
  channel from channel 2.

## MIDI Out

`crates/device-sdk/src/midi_tap.rs` tests the queue (order, wrap-around, the slots kept for note
offs, a reader on another thread). `crates/devices/src/midi_out/tests.rs` drives the device through
the harness: channel, transpose, retriggers, the release on `AllOff` and on `reset`, controllers
from CV with number, scale, offset and the 100-per-second limit, program and bank, the latency
offset, silence in an offline run, and a full queue; the allocation guard runs over every message
(`process_is_allocation_free_for_every_registered_device` includes the device). `crates/engine/tests/midi_tap.rs`
registers and forgets the taps with an inserted device, a plan and a removal, and checks the
messages carry the engine host frame of their notes. `crates/midi-io/src/out/tests.rs` tests the
scheduler with synthetic instants and a fake port (time order, lateness, releasing a source, a port
that will not open, a refused send, tap and port changes, shutdown) and one real thread.
`crates/midi-io/tests/midi_out_loopback.rs` is the loopback: a song track plays into the real
device inside a real engine, the output logic sends to a fake cable, and the cable carries exactly
the notes of the track on the channel, in order and at the time of their frames, shifted by the
latency offset; seeded runs of stops, locates, loop wraps and a dense passage never leave a note
sounding, and neither does deleting the device or flooding the queue. `session_tests.rs` checks the
output thread through `LiveSession` (the device's port, the settings' fallback, a removed device,
the end of the session), `app_core_midi_out_tests.rs` the ports the core hands the sink, and
`crates/model/tests/midi_out.rs` the command, the saved field and format 37 (with the fixtures
`demo-v37.atomik` and `midi-out-v37.atomik`).

Hand checks, not automated (they need a MIDI device and your ears):

- With a hardware synth on a MIDI interface, add a MIDI Out device, right-click it, Choose MIDI
  Out Port, pick the interface; create a track on it and play a pattern: the synth plays the notes
  on the channel set on the device. Change the channel and transpose while a note is held: the
  held note still stops.
- Loop a dense passage and press Stop and Locate at random: no note hangs. Delete the device while
  a long note sounds: the note stops. Change the port in the pop-up while it sounds: it stops on
  the old port.
- Record the synth's audio on an audio track along with the click and check the offset to the song
  at several buffer sizes; move `latency_ms` until they line up and note the value. Jitter to
  expect is under 2 ms on a USB interface; with a 5-pin interface notes of a chord are spread by
  the wire (about 1 ms per message).
- Unplug the interface while playing: the song keeps playing and nothing hangs or crashes; plug it
  back in and the notes resume within a second.
- Wire CV 1 from a Mod Source LFO: the synth's mod wheel (CC 1) follows it without flooding the
  port at a fast rate.
- Bounce the project: it contains no MIDI and renders as without the device
  (`crates/render/tests/midi_out_bounce.rs` checks the bits for several block sizes and workers).

## MIDI clock

`crates/engine/src/sync.rs` tests the generator (a clock every 1 000 frames at 120 BPM, ranges that
tile the timeline give every clock once, the position message) and the cell.
`crates/engine/tests/song_sync.rs` drives the player under the allocation guard: Start then a clock
every twenty-fourth of a beat at exact frames, Stop, a locate stopped and playing (Stop, position,
Continue; Stop and Start at the beginning; the position alone by setting), a loop wrap, the clock
across a 100 to 140 BPM ramp (every clock on its tick), nothing sent while off, the clock while
stopped, switching on and off while playing, and the follower side: a started clock plays at its
tempo, a tempo change keeps the musical position, Stop releases every note, a position and
Continue, a lost clock stops and returns, the transport commands are ignored, leaving follow, and
the followed clock forwarded as clock out. `crates/midi-io/src/clock/tests.rs` tests the follower
(100 BPM within 0.2 BPM after two seconds, jitter, a ramp, Start, Continue, Stop, the position, a
lost clock, garbage bytes), `crates/midi-io/src/out/tests.rs` the clock route (ports and offsets,
late messages, removal), and `crates/midi-io/tests/clock_loopback.rs` the loopback: the engine's
clock through the scheduler and a fake cable into the follower, which reads 100 BPM within 0.5 BPM
after one beat and within 0.2 after two seconds, and follows a 100 to 140 ramp. `session_tests.rs`
checks the session (the thread runs for the clock alone, the options reach the engine, the route
leaves after the Stop, the clock port opens once and closes, a port that will not open is retried
by a rescan), `app_core_sync_tests.rs` the transport buttons while following, and
`settings_tabs_tests.rs` the Sync tab.

Hand checks, not automated (they need MIDI hardware):

- Clock out to a hardware drum machine (or a second program on a loopback port): set its clock to
  external, add its port in Settings > Sync, switch on Options > Sync > MIDI Clock Out and press
  Play: it starts with the song, its tempo reads the song's, and after ten minutes it has not
  drifted from the click. Stop: it stops. Locate to bar 5 while stopped and press Play: it starts
  from bar 5. Locate while playing: it jumps and stays in time (try Position only if it does not).
- Add a tempo ramp to the song: the machine follows it. Set an offset of a few milliseconds on the
  port and check, recording both on audio tracks, that the beats move by that amount.
- Send clock while stopped: the machine shows the tempo before Play, and Start still begins on the
  beat.
- Clock in from a hardware sequencer: choose its port in Settings > Sync, switch on Follow MIDI
  Clock, press Start on it: the song starts with it and runs at its tempo; change its tempo while
  it runs and the song follows within a beat. Stop it: the notes stop. Start it from another bar
  (Song Position Pointer then Continue): the song plays from there. Unplug its cable while it
  runs: the song stops within half a second and no note hangs; plug it back in and it continues.
- The transport buttons and Space do nothing while following and say why; switch following off
  and they work again. A bounce while following is unchanged.
- Follow Tempo Only: with a sender that streams clocks and no Start (a small hardware box, or a
  clock-only mode), switch on Options > Sync > Follow Tempo Only, press Play on the computer: the song
  plays from its own position and its tempo follows the box; turn the tempo knob and the song follows
  within a beat; Stop on the computer stops it; the box's own Start and Stop do nothing to the song.
  The transport buttons work and the status line reads "following clock tempo".
- Clock Lock: with a sender whose tempo wanders, follow the whole clock (Start, then let the tempo swing
  for a minute). Tight keeps the song on the beat of the box most closely; Normal is as before; Loose lets
  the song stray by about a clock before it pulls back and never lurches. Choose each from Options > Sync >
  Clock Lock and from Settings > Sync.
- Check the DSP load meter with clock out on and with following on, at a small buffer: it should
  not move.

## Combine, Uncombine and the container bypass

`crates/model/tests/combine.rs` covers the commands on the document: combine then uncombine gives
back the original (compared as saved text) for random selections of up to eight devices, every
refusal names its cause and leaves the document unchanged, and a track, a console channel and an FX
return follow the container. `crates/render/tests/combine.rs` bounces a project before and after a
combine bit for bit, on instrument and effect selections and across host blocks, and bounces a
bypassed container without its inside. `crates/app/src/app_core_combine_tests.rs` proves the live
render equals the bounce through combine, undo, redo, uncombine and the bypass switch.

`crates/model/tests/combine_multi.rs` covers selections of several devices: two instruments that each
have a track and a channel are refused naming both, each instrument combines with its own effects,
a selection with mixer strips or an audio track leaves them in the rack, and a drum machine with its
generator combines and uncombines to the exact document.

The unfolded container is `crates/ui/tests/container_inline.rs` (the flat view, its layout and frames,
the fold gestures, selection, delete, reorder and the moves in and out of a frame, browser and
library drops in a frame, the macro menu, the back panel and its cables, goldens
`container_inline_*`); the model side of the flag is `crates/model/tests/container_open.rs`.

The rack's side is `crates/ui/tests/rack_combine.rs` (the reasons the menus show, a drop on a
container's panel and on the breadcrumb, the BYPASS switch of the panel, goldens
`container_bypassed_front_1x.json` and `container_drop_target_1x.json`), the menu tests in
`crates/app/src/shell_clipboard_tests.rs` (device menu, Edit menu, the two default keys, Move Out
of Container in an open container) and `crates/mcp/tests/session_combine.rs` (the Edit menu
commands through `session_command`, the inside and the bypass in `session_status`, the bypass
surviving a save).

Hand checks, not automated (they need a real window, your mouse and your ears):

- Select two or three devices (click, then Shift-click) and press `Ctrl+Shift+G` (`Cmd` on macOS):
  one container takes their place, selected, and the rack sounds as it did. `Ctrl+Z` brings the
  devices back as they were, cables included. Do the same from the device context menu and from
  Edit > Combine.
- Select a container and use Uncombine from the context menu, the Edit menu and `Ctrl+Shift+U`;
  then undo and redo.
- Select a device whose output goes both to a mixer channel and to a CV input and choose Combine
  in the context menu: the item is dimmed. Press `Ctrl+Shift+G` anyway: the status line names the
  cable that has no socket on the container and nothing changes.
- Drag an effect over the middle of a container's panel: the panel is outlined with "Move into
  container" and the effect goes inside on release (the container's summary counts it). Drag it
  to the top edge of the panel instead: it is placed above the container. Drag a group of devices
  over a container: they are placed, not moved inside.
- Click the arrow on a container's panel (or double-click the panel): its devices are drawn under
  it in a frame, between a thin INPUT strip and a thin OUTPUT strip. Turn a knob of an inner
  device, drag it up and down inside the frame, drag one out of the frame to the rack and back
  in, and press Tab: the strips show the container's jacks and a cable from the INPUT strip to an
  inner device holds. Combine two devices: the new container is unfolded. Undo folds and
  unfolds as one step each; save, reopen and the container is as you left it.
- Open a container (the OPEN button) and drag one inner device onto **Project** in the breadcrumb (the
  segment lights up): it lands in the rack right after the container. Select one inner device and
  choose Move Out of Container from its context menu: the same. Both are one undo step.
- Click BYPASS in a container's name strip while a note plays through it: the inside drops out at
  over 5 ms (no click) and the input passes straight to the
  output; the body of the panel is veiled. Click again: the inside fades back in. Put a macro on the
  container's `bypass` through a macro bank and check the button is locked while it drives it.

## Plugin presets, patch steps and window parity

What is automated: `crates/model/tests/plugin.rs` (`SetState`: one undo step, merge ids, size caps),
`crates/plugin-vst3/tests/presets.rs` and the unit tests in `plugin-vst3/src/presets.rs` (a
`.vstpreset` written from a saved state, listed from a folder, loaded into the test plugin, which then
saves the same component state; wrong class, damaged files and paths outside the folder are refused),
`crates/plugin-sandbox/src/tests/rpc.rs` (the `ListPresets`, `LoadPreset` and `ReadParams` messages through the
fake child), `crates/plugin-clap/tests/presets.rs` (the CLAP test plugin's presets: listed for their
plugin only, loaded through preset-load, param values read back, unknown ids refused) and
`crates/plugin-hostd/tests/real_plugins.rs` (the same through a real child process), `crates/plugin-host/tests/manager.rs` (the null backend's presets), and in
`crates/app/src/app_core_plugins_sandbox_tests.rs` the load, step, undo and redo of a preset, a patch
changed in the plugin window becoming an undo step, a param gesture staying one step, the CRASHED
mark and RETRY. The window geometry is in `app_core_plugins_gui_tests.rs` and `ui_state.rs`; the
preset bar in `crates/ui/tests/plugin_params.rs` (golden `plugin_params_presets_1x.json`).

Hand checks, on macOS and on Linux (X11) as well as Windows, with a VST3 plugin that has preset files
and with a sandboxed and an in-process plugin:

- Put a `.vstpreset` of the plugin in the folder named in DEVICES.md. Open PARAMS: the bar shows the
  file; the arrows and the list load it; the sound changes; `Ctrl+Z` (`Cmd+Z`) puts the old sound back
  in the plugin, and so does redo the new one.
- Open the plugin's own window, pick another patch inside it, wait a second, press undo: the old patch
  returns in the window's plugin. Turn a knob in the window: one undo step for the whole turn.
- Move and resize a plugin window, close it, open another device of the same plugin: it opens at the
  same place and size. Quit and start: still there. Unplug the monitor it was on: the window opens on
  a visible screen.
- A sandboxed editor stays in front of the app window on Windows; on macOS and X11 it may sit behind
  (known): note what you see for each OS.
- With a CLAP plugin that ships presets (and one that keeps its presets in files): PARAMS lists them
  and loads them, the rack knobs move to the preset's values, one undo puts the sound and the knobs
  back. Choose Browse on the plugin device: the file browser lists the presets as rows; Enter or a
  double-click loads one and the list stays. Do it with the plugin sandboxed and in process: the same
  presets, the same sound. The CLAP test plugin's file location is read from the
  `ATOMIK_TEST_CLAP_PRESET_DIR` folder of `.tpreset` files (see the shell's `presets.rs`).
- Select an audio file in the browser: the pane under the list shows its format, length, rate and
  tempo (a loop with a tempo in its file) and the loudness picture; select another: the picture
  follows within a moment; select a folder or several files: no pane. A very long file shows the
  picture of its first ten minutes.
- Kill the plugin's process from the task manager while it plays: Settings > Plugins shows CRASHED
  with the reason, the device shows CRASHED, RELOAD brings it back, and RETRY in the list clears the
  CRASHED word (it survives a restart of the app until then).

## Video and the fake FFmpeg

Video needs an FFmpeg the user installs, and CI and most machines have none, so no test needs one. Every
`ffmpeg` and `ffprobe` call goes through the `VideoTool` trait of `atomik-video`; tests use `FakeTool`
(`crates/video/src/fake.rs`), which answers `-version`, the probe and the frame stream with canned text and
frames (`tiny_jpeg` makes a JPEG-shaped frame; `samples.rs` holds realistic `ffprobe` output for an MP4 with
H.264, a ProRes MOV with a timecode, an MKV with two audio tracks, a silent film, a rotated variable-rate phone
film and cover art) and records every call, so a test can check the argument lists. A test stops a build by
setting the cancel flag from the fake's `on_frame` hook. A core starts with `NoVideoTools`, so the app tests never
start a program either; they pass a `FakeTool` and a folder of stand-in files named `ffmpeg` and `ffprobe`.

- `cargo test -p atomik-video` runs the unit tests (version, discovery order, probe samples, arguments, frame
  splitter, proxy index and random access, cache key and pruning, build, cancel and failures).
- `cargo test -p atomik-app --lib -- video` runs the core, shell and Settings tab tests, among them Import Video,
  Relink Video (and its warning), a missing file, Remove, Move and Trim with the fake.
- `cargo test -p atomik-ui --test video_view` paints the window with the CPU canvas (the frame's pixels, black,
  message, progress, overlay texts, the bar buttons and the sizes). `cargo test -p atomik-app --lib -- video_view`
  runs the viewer in the core with the fake piping real tiny JPEGs (frame `n` is red, green, blue or white): the
  frame at a position, the frame edges, a start offset, a trim, a tempo change, decode-ahead while playing, the
  loop, the messages, the progress and the proxy started when a project opens.
- `cargo test -p atomik-app --lib -- video_audio` runs Import Video Audio with the fake (`FakeTool::audio` writes
  a WAV made by `wav_pcm16` to the output path of the call and prints progress, the `on_frame` hook sees each step,
  so a test holds the extraction at its first step to press Cancel): the track chosen, the rate converted, the file's
  start offsets, no audio, no FFmpeg, a failure, a stopped job leaving no asset and no track, keep with video.
  `cargo test -p atomik-model --test video_audio` runs the film and its sound moving together in one undo step.
- `cargo test -p atomik-model --test video` runs the model tests of the film in the song (undo of each command, a
  drag merging, the limits, relink, a tempo change keeping the film locked to time, the saved text, an old file).
- The one test that needs the real programs is ignored by default:
  `cargo test -p atomik-video --test real_ffmpeg -- --ignored --nocapture`. It finds FFmpeg like the app does (the
  folder in `ATOMIK_FFMPEG_DIR` when set, else `PATH`), makes a two-second film with FFmpeg's own generators in a
  temporary folder, probes it, builds and reads its proxy, checks the cache hit and a cancelled build, and decodes
  real proxy frames with the viewer's decoder and worker. Without FFmpeg it says so and passes. A second one
  runs Import Video of a generated film through the app core and checks the film in the song: `cargo test -p atomik-app --lib real_ffmpeg -- --ignored --nocapture`
  (the same filter also runs Import Video Audio of a generated film whose 44.1 kHz sound starts half a second after
  its picture: the lead the probe finds, the converted asset, the first sample on its frame to the sample, and a trim
  of the film trimming the sound). `cargo test -p atomik-video --test real_ffmpeg -- --ignored` also extracts that
  sound to WAV and checks that a stopped extraction leaves no file.

Hand checks for the film's sound (a machine with FFmpeg): import a film with sound, File > Video > Import Video Audio:
the status line shows the extraction and a new track named after the film appears, its waveform starting under the
film's first frame (zoom in; play and listen against the Video window); Cancel Video Job during a long film's
extraction leaves no track and no new file in the project's `Audio` folder; a film with two sound tracks opens the
pop-up; move the film by dragging its bar and the clip follows in one undo step; Keep Audio with Video off, drag, on:
the clip jumps back under the picture.

Hand checks (a machine with FFmpeg): File > Video > Check FFmpeg says `FFmpeg 7.1 found at ...`; Settings > Video
shows the same line and the folder; set the folder to an empty one and Apply: the line says it was not found there;
File > Video > Prepare Video on a long film shows the progress in the status line, Cancel Video Job stops it and the
cache folder holds no `.part` file; preparing the same film again says it came from the cache; with FFmpeg not on
the `PATH` (rename it) nothing crashes and every message says to install it and set its folder.

Hand checks of the film in the song (a machine with FFmpeg): File > Video > Import Video on a short film puts it at
the start of the song and the status line shows the proxy being built; Edit > Undo takes it out again. Save, close
and open the project: nothing about the film needs FFmpeg. Rename the film's file and open the project: a toast says
the video is missing and Relink Video is available; relink to the file and nothing warns; relink to another film of
a different length or frame rate and the toast says so. Put the playhead inside the film and use Move Video to
Playhead and Trim Video Start / End to Playhead; each is one undo step. Change the tempo: File > Video > Move Video to
Playhead at the same playhead afterwards reports the same time in seconds (the film did not move). MCP:
`project_inspect` of the saved project lists `song.video`.

## The update check and the fake client

The program's only network request goes through the `HttpGet` trait of `atomik-update`. A `Shell` starts with the
`Offline` client, which fails every request, and only the application window installs the real one (`UreqGet`), so no
test, headless session or MCP session can reach the network. Tests use `FakeHttp` (`crates/update/src/fake.rs`): it
answers with a canned status and body, or fails, and records every request, so a test can assert that nothing was
sent, or that what was sent is exactly the fixed address and the generic User-Agent.

- `cargo test -p atomik-update` runs the version order (release candidates included), the list parser (drafts,
  pre-releases, odd entries, tags that cannot go in an address), the fake answers (newer, same, older, malformed,
  error status, no network, an answer over the limit), the daily throttle, the skipped version and the saved file.
- The app tests `update_check_tests.rs` (the rules and the worker) and `shell_update_tests.rs` (the question, the
  buttons, Help > Check for Updates, the notice on the start screen, no request before a Yes or after a No) use the
  fake only. The one test that builds the real client only asks it for a plain `http` address, which it refuses
  before opening a socket.

Hand checks (they need the network): delete the `update_check` line of `workflow.json` and start the program: the
question shows in the lower left corner and nothing is sent (watch the connections). Answer Yes: one request goes
to `api.github.com` and, when a newer release exists, the notice offers What's new (the release page opens in the
browser), Skip this version and Later; start again within a day and no request is made. Help > Check for Updates
asks at once and says "is the newest version" when there is nothing newer. With the network off, the same command
says it could not check and the daily check says nothing.

## The assistant's settings, consent and send log

The conversation is described in the next section; this one is what must be right before one exists: the key, the
agreement, the record of every request and the Settings page. No test reaches the network: the application
window installs the real client (`UreqPost`) and the system's key store, and a `Shell` starts with a client
that fails every request and keys in memory, so the tests use `FakeHttp` (`atomik_ai::testing`) and never touch
the system's key store.

- `cargo test -p atomik-ai --lib` covers the key store adapter (over `keyring-core`'s mock store, and that an
  error never carries a key), the send log file (append, read back, the days and the size limits with the
  oldest dropped first, Clear, Export, a damaged line) and the cost totals (the month rolls over, an unpriced
  request counts tokens only). `cargo test -p atomik-ai --lib -- --ignored` also runs the test that writes,
  reads and deletes a key in the real Credential Manager or Keychain (it skips itself where there is no store).
- `assistant_prefs.rs` tests the file (round trip with no key in it, lenient loading, one agreement per
  provider and host, a change of host asks again, plain `http` only for this computer).
  `assistant_hub_tests.rs` tests the gate (a request to a host that was not agreed to is refused before it is
  made and is in the log), "Test connection" on its own thread, that a fake key written through every road of
  the hub is found in no file under the data folder, and what Apply keeps. `assistant_tab_tests.rs`,
  `consent_dialog.rs` and `sendlog_view.rs` test the page, the question and the view, in English and in French.
  `shell_assistant_tests.rs` tests them in the shell: the question over the Settings dialog, Yes and No, the
  request path's `assistant_may_send`, the send log and its export.

Hand checks (they need the network and a key; never put a real key in a test, a fixture or a log):

1. Settings > Assistant: add Claude, paste a key and press Enter: the field shows dots, and **Replace** and
   **Remove** are all that is left. Press **Test connection**: the question appears first; answer Yes; the
   models fill the list; Help > Assistant Send Log shows the request with `x-api-key` as dots. Search the
   settings folder for the key: it is in no file. On Windows the key is in Credential Manager under
   `atomik-rack`.
2. Add a server on this computer (Ollama or LM Studio, with any model that supports tool calling): no key is
   needed, the page says "this computer", and a test needs the question once too.
3. Change the address of a provider to another host and press Apply: the question comes back. Turn the
   assistant off: nothing is asked and nothing is sent.
4. Repeat in French (Settings > Video & updates > Language): every text of the page, the question and the log is
   French.

## The assistant's conversation, pane and proposal cards

The agent loop (`crates/app/src/assist/agent/`) runs against a scripted model, never a network: `atomik_ai::testing`
has the `FakeProvider` (a script of replies: text, tool calls with split arguments, tokens, errors) and the `FakeHttp`
that stands in for the real client under the real provider adapters. The worker thread is the real one.

- `cargo test -p atomik-app --lib assist::agent` covers the loop on a headless app core: a plain answer, reading then
  drafting (the song does not change until an accept), a tool error that goes back to the model, one tool call a frame
  when the budget is spent, a runaway model ended at its limit with no tool call left without its result, Stop (at
  once, the gate open again, what the stopped request still says ignored), each way of failing (key refused, rate
  limit with its retry-after, offline, declined, cut short), six requests a minute and one at a time, the history kept
  per project and cleared, and keeping none writing nothing. The history trimming (old summaries stubbed, old tool
  results cleared past 60 000 tokens, the oldest turns dropped past 150 000) and the chat store have their own tests.
- `crates/app/src/shell_assistant_e2e_tests.rs` drives the whole path through the shell on a small song: a golden
  proposal (the proposal JSON and its diff lines in `crates/app/tests/golden/assistant_proposal.json`; accept makes a
  render within 0.5 dB of the level in `assistant_accept_render.txt`; undo gives back a document equal to the
  original), the injection tests with an "obedient" scripted model (names and song
  info that carry instructions: nothing applies without an accept, a destructive part is flagged, limits stop a
  runaway loop), and the privacy tests (every byte through the HTTP client has a record in the send log, the fake key
  is in no file the assistant writes, no agreement means no request, Off means no worker thread).
- `cargo test -p atomik-ui --test assistant_panel` tests the pane and a card (typing, Send, Stop and Esc, the buttons
  off while recording, the stale and rejected cards, the not-set-up line, the hover help) and holds the goldens of its
  display list in English and in French (`tests/golden/assistant_panel_1x.json`, `tests/golden/fr/`).
- The QA server's `session_assist` runs the same loop on the headless session (docs/MCP.md has the recipe), so the pane
  and its cards can be read with `session_texts` and `session_screenshot`.
- A live smoke test against a real provider exists only behind an environment variable and never runs in CI:
  `ATOMIK_ASSIST_LIVE_KEY` (the key) with `ATOMIK_ASSIST_LIVE_PROVIDER` (`anthropic`, the default, or `openai`) and
  `cargo test -p atomik-app --test assistant_live -- --ignored` sends one small request and checks that a reply came
  back and is in the send log. Without the variable the test skips itself.

Hand checks (they need a provider; never put a real key in a test, a fixture or a log):

1. With a real Claude key set up in Settings > Assistant and the question answered, open View > Panels > Assistant and
   ask "what is in my song?": the answer streams in, the line under it lists **Read the song**, the cost of the request
   shows under the answer and the totals under the box, and the request is in Help > Assistant Send Log with the key
   hidden. Ask for "a simple bass line for the drop": a card appears.
2. With a local server (Ollama or LM Studio and a model that calls tools): the same, with **this computer** where the
   cost would be.
3. **Preview while playing.** Press play, press **Preview** on a card: the new notes are heard on the next pass and the
   arrangement shows them; **End preview** takes them out; the undo history has no step. Then **Preview**, edit
   something by hand (move a clip): the preview ends by itself and the card stays.
4. **Preview, a hand edit, then Accept.** Preview a card, edit another clip, press **Accept**: the card says the song
   changed and still applies (or says why it no longer does and offers **Ask again**), and Edit > Undo reads
   **Undo Assistant: the title** and takes the whole proposal out in one step.
5. **Recording gate.** Arm a track and record: **Preview** and **Accept** are off and the card says why; **Reject**
   still works. Stop the recording: they come back.
6. **Stop mid-stream.** Ask for something long and press **Stop** while the answer streams (try Esc in the box too): the
   text stops at once, the line says it was stopped, and the next message works.
7. **Failures read plainly.** Paste a wrong key: "check the key" with **Open Settings**. Unplug the network: "no
   connection". Ask many short messages in a minute: "too many requests" with a time. Ask for a very long answer with a
   low token limit: **Continue**.
8. **Detach the pane.** View > Panels > Detach Assistant: the pane opens in a window of its own, with its conversation;
   close the window and it docks again. Turn the assistant off in Settings: the pane disappears and no worker runs.
9. Quit with a conversation, open the project again: the conversation is there; with **Keep none** it is not; **Clear**
   in the pane header empties it. Repeat the whole check in French.

## Hand tracking (webcam)

The tests of `crates/vision` need no camera, no model files and no network:

```sh
cargo test -p atomik-vision
```

- `tests/gesture.rs` runs the recogniser on synthetic hands (a parametric hand that is turned, pinched, moved, given
  noise and a dropped frame, in `tests/support/mod.rs`). The frames of the main sequences are checked in as
  `tests/fixtures/*.json`; `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-vision --test gesture -- --test-threads=1`
  rewrites them when the generator changes.
- `tests/download.rs` runs the model download through a fake fetcher (a good download, a wrong checksum or size, a
  failed request, a cancel, a damaged file, nothing requested when the files are ready).
- `tests/tracker.rs` drives the tracker end to end with a fake camera and a scripted hand finder: events, a clean
  stop, the camera released, switching cameras, the newest-frame handoff, the preview.

The real models are not in the repository. To run the tests that need them, download the two files once (the
`vision-demo models --download` tool below puts them in the settings folder; the addresses are in
[DEPENDENCIES.md](DEPENDENCIES.md#model-files)) and point `ATOMIK_VISION_MODELS` at the folder that holds them:

```sh
ATOMIK_VISION_MODELS=/path/to/models/hands cargo test --release -p atomik-vision --test models -- --nocapture
```

Without the variable every test in `tests/models.rs` prints that it was skipped and passes. With it they check the
output shapes, that a synthetic input gives finite numbers, that two runs are bit-identical, that the pinned
checksums match the files, and print the time of the detector and the landmark model (a release build only means
something: about 35 ms and 19 ms on a desktop CPU, so a followed hand costs about 20 ms a frame).

The Spleeter stem model (`atomik-stems-ml`) is tested the same way: everything that runs in CI uses a tiny checkpoint
made by the tests (`atomik_stems_ml::testing`) and never the real weights. To check the real file, download Deezer's
`4stems.tar.gz` by hand once (the address, size and checksum are in [DEPENDENCIES.md](DEPENDENCIES.md#stem-separation))
and point `ATOMIK_SPLEETER_ARCHIVE` at it:

```sh
ATOMIK_SPLEETER_ARCHIVE=/path/to/4stems.tar.gz cargo test --release -p atomik-stems-ml --test real_model -- --ignored --nocapture
```

The tests are `#[ignore]` without it (and skip when the variable is not a file). They check the pinned size and
checksum, the layout of the checkpoint, and that each stem of a synthetic mix (drum hits, a bass line, a voiced tone)
correlates best with its own source, and they print the time to load and to separate (`ATOMIK_SPLEETER_SECONDS` sets
the length of the generated song, 24 s by default; `ATOMIK_SPLEETER_SERIAL=1` runs the four networks one after the
other). The output is not bit-identical across computers: the checks have margins.

The stem separation tests need no model and no network (`crates/stems/tests/separation.rs`): synthetic mixtures (a sine
bass below the crossover, noise-burst drums, a centred formant tone and a hard-panned pad) must give each stem a
correlation above 0.8 with its source (it measures 0.96 and up) and clearly more than with any other source, the four
stems must add up to the mix, and silence, mono, non-finite input, cancel and determinism are checked. The speed test is
ignored by default; it separates three minutes of stereo and prints the time:

```
cargo test --release -p atomik-stems --test separation -- --ignored --nocapture
```

Hand checks with a real camera, by `vision-demo` (`cargo run --release -p atomik-vision --bin vision-demo -- ...`):

- `cameras` lists the cameras; `models` shows the state of the model files and `models --download` asks y/N and
  fetches them (the only network use).
- `track [--camera N] [--hands 2]` prints `hand=R pinch=on twist=+23.4° size=0.31 fps=30 infer=12ms` ten times a
  second: pinch the thumb and index finger and turn the wrist, then open the fingers. The twist counts from the
  moment of the pinch; a clockwise turn as you see yourself in a mirror is positive.
- `record out.json --seconds 10` saves the landmark stream (numbers only, no pictures) for new fixtures.
- The camera light is on only while `track` or `record` runs.

## Tablature (`atomik-tab`)

The tab crate is pure, so every test is a plain `cargo test -p atomik-tab` (about 3 seconds): unit tests beside
each module and one integration file per module in `crates/tab/tests`. The open-position shapes of guitar, ukulele,
banjo, mandolin and bass are asserted by name (C, G, D, A, E, Am, Em, Dm, Fmaj7 on a guitar; C, G, Am, F on a
re-entrant ukulele; the all-open G on a five-string banjo whose drone string never sounds below its fifth fret).
Property tests (proptest) cover: every catalogue fret finds its pitch again; fretting places each note on a string
that sounds it, one note per string, fixed placements never move and unplayable notes are reported; a formatted
chord name reads back as the same chord; transposing keeps the quality and never writes `E#`, `B#`, `Cb` or `Fb`
without a key; any text is read as a sheet or as ASCII tab without a panic and within the caps; sheets and
ASCII tab written by the crate read back to the same chords, notes and techniques. Lyrics and tab in the tests are
made up.

### Guitar Pro readers

No real Guitar Pro song is in the repository (none may be: they are other people's music). The readers are tested
with files that the tests make themselves, in `crates/tab/tests/gp_fixtures`:

- `binary.rs` is a small encoder for the binary layout (versions 3.00, 4.00, 5.00 and 5.10) with bars, tracks, beats,
  chord diagrams, every note and beat effect, repeats and alternative endings, a mix table with a tempo, lyrics
  and a second voice (5.x). `gpif.rs` builds the XML score with ids handed out as parts are added. `containers.rs`
  writes a zip (stored or deflated, with a real CRC) and a `.gpx` file system, plain or bit-compressed with a small
  compressor that finds repeats, so the `BCFZ` decoder runs on literals and on copies.
- `gp_binary.rs`, `gp_gpif.rs` and the unit tests beside the modules round-trip each technique (hammer-on and
  pull-off moved to the destination note, the six slide kinds, bends with points in cents, harmonics, ghost, dead,
  accent, palm mute, let ring, tremolo picking, grace notes, ties, strokes, slap and pop, the tremolo bar), the
  tunings of a guitar, a four-string bass, a five-string banjo (drone start fret kept) and a seven-string guitar, dotted
  and tuplet values (a bar of septuplets adds up exactly), meter, key and marker maps, tempo changes (also restated
  after a repeat jump) and repeat expansion, including alternative endings and a cap on endless repeats.
- Because the encoder and the reader were written from the same understanding of the format, these tests check
  the reader's logic and its self-consistency, not agreement with files of the original program. Which layouts
  and units are assumptions is listed in the Guitar Pro section of ARCHITECTURE.md; a hand check with a file
  from the real program is the open item.
- `gp_robust.rs`: every strict prefix of a binary file is an error; every prefix of the XML, zip and `.gpx` forms is
  read without a panic; thousands of seeded byte flips, random garbage, random bytes behind a valid header (proptest),
  a `BCFZ` that claims 4 GiB, one whose copies blow up past the cap, a zip bomb (130 MiB of zeros in a deflate stream
  that says it is 10 bytes), a zip directory that lies, XML nested 20 000 deep or with more than 3 million elements,
  a bar naming one beat thousands of times, a bar count that lies, and a file over the size cap.
- `musicxml.rs`: write then read gives back the same score for one fixture that has every technique (palm mute, let
  ring, bend, pre-bend, bend and release, whammy, vibrato both widths, hammer-on, pull-off, the six slide kinds, the
  five harmonic kinds, tap, thumb, slap, pop, fade-in, dead, ghost, accent, marcato, staccato, tremolo picking, grace
  note, strum direction), ties, a triplet, a chord, lyrics with hyphens, chord symbols and diagrams (with fingers and
  a barre), tempo, meter and key changes and markers, for a guitar (also with a capo and in drop D), a bass, a banjo
  with its drone, a re-entrant ukulele, a seven-string guitar, a custom tuning with labels, percussion and two parts;
  without the private field the catalogue tuning is found by its notes; `.mxl` reads like plain XML. Hand-written
  documents show the reading rules: string 1 is the highest string, `staff-tuning` and `capo` (a fret relative to the
  capo or counted from the nut), pitch-only parts are fretted (guitar, bass), repeats and endings are expanded, tempo
  from `sound` and from the metronome, a notation staff beside a tab staff, harmony and lyrics, a hammer-on marked only
  on its origin. The writer's choices are checked too: a note across a bar line becomes two tied notes, quintuplets
  and triplets keep their ticks, overlapping notes use a second voice, `divisions` is the smallest exact grid and a
  rounded one comes with a warning.
- `musicxml_robust.rs`: every prefix of a written file, thousands of seeded byte flips, deletions and digit insertions,
  random garbage (with and without a valid start), absurd numbers (divisions 0 and 10^6, huge durations, backups and
  forwards, string and fret beyond anything, NaN and infinite bends and tempi, time signatures of 0 and 999), more
  parts and bars than the caps, XML nested 20 000 deep, more than 3 million elements, an entity document, a file over
  the size cap, a compressed score that inflates past the cap, damaged `.mxl` archives and an archive without a
  rootfile. After every successful read the invariants of the app hold (`problems()` is empty, `sanitize` is a no-op)
  and what read is written and read again. The run was repeated with overflow checks on.
- The fuzz targets tab_gp, tab_musicxml, tab_ascii and chord_sheet are seeded by `scripts/fuzz-seed.sh`; the file
  seeds are written by the ignored tests `write_fuzz_seeds` (nothing is downloaded).

## Safe mode

`atomik --safe` starts with temporary default settings in `%TEMP%tomik-rack-safe-<pid>` (removed at exit), no audio
device, no plugins and no reopened project; the title bar ends in `[Safe mode]`. The decision is a pure function
(`Cli::start_plan`, tested in `cli.rs`: the settings path is temporary, audio and plugins are off, the saved file is not
read). Hand check: with a settings file in place, run `atomik --safe`, change a setting, quit, and confirm the real
`settings.json`, `recent.json` and `recovery` folder are untouched and the temporary folder is gone. Never combine it
with `--play`.

## Track, recording and panel refinements

- `cargo test -p atomik-ui --test recording_meter` paints the Recording Meter window with the display list: the rows of
  the armed tracks, the console's ballistics and hold, the clip latch and its click, the repaint rule, the tooltips
  (also in French) and a golden. `cargo test -p atomik-app --lib -- recording_meter` opens and closes the window from
  the View menu and keeps it in `ui-state.json`, and checks that the window and the track headers show the same input
  and clear the same latch.
- `cargo test -p atomik-ui --test audio_arrangement -- tuner` clicks the TUNE button of a track header; the app core
  test `the_header_lamp_follows_the_tuner_whoever_switched_it` checks the lamp against the rack panel's switch.
- `cargo test -p atomik-model --test rec_stretch` and `cargo test -p atomik-app --lib -- stretch` cover the record
  stretch: the values, and that a take on a track with a stretch type is placed with warp on at the tempo it was
  recorded at, while a track without one records clips as before. `cargo test -p atomik-ui --test organise --
  record_stretch` runs `sequencer.record_stretch` on the selected tracks.
- `cargo test -p atomik-ui --test transport -- jobs` and `cargo test -p atomik-app --lib -- jobs_tests` cover the jobs
  lamp and the list of background jobs.
- `cargo test -p atomik-ui --test interface_panel` and `cargo test -p atomik-ui --lib io_panel` cover the Audio I/O panel
  with 64 channels each way; `cargo test -p atomik-ui --test cv_seq` covers the CV sequencer's banks of patterns.
- `cargo test -p atomik-app --lib -- meter_switches` checks that View > Show Device CPU, View > Big Meter and the Big
  Meter's choices are kept across a restart.
