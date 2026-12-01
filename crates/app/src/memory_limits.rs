//! The limits that follow the machine's memory: the undo history's budget, and how large an
//! import may be. Pure functions of the physical memory the platform layer reports
//! ([`crate::platform::memory`]); a machine with 16 GiB or more, or one that does not tell,
//! gets the limits that were always there.

use atomik_audio_file::{DEFAULT_MAX_SAMPLES, ImportLimits};
use atomik_model::{MAX_PLUGIN_STATE_BYTES, MAX_PROJECT_PLUGIN_STATE_BYTES, MAX_UNDO_BYTES};

const GIB: u64 = 1 << 30;

/// Below this much physical memory the undo history keeps a smaller budget.
const SMALL_MACHINE: u64 = 8 * GIB;

/// The undo budget, in bytes, on a machine with less than [`SMALL_MACHINE`].
const SMALL_UNDO_BYTES: usize = 128 << 20;

/// Memory from which an import has the whole of its default cap (4 GiB is a quarter of it).
const FULL_CAP_MACHINE: u64 = 16 * GIB;

/// The size a machine is sold as: the memory the system reports, rounded up to a whole GiB. A
/// machine reports a little less than it has (firmware and built-in graphics keep some), so a
/// "16 GB" machine tells 15.9 GiB or so and must still count as one.
fn nominal(total: u64) -> u64 {
    total.div_ceil(GIB).saturating_mul(GIB)
}

/// The undo history's memory limit for a machine with `total` bytes of physical memory: 128 MiB
/// under 8 GiB ([`nominal`] size), [`MAX_UNDO_BYTES`] from there on and when the memory is not
/// known.
pub fn undo_bytes_for(total: Option<u64>) -> usize {
    match total {
        Some(t) if nominal(t) < SMALL_MACHINE => SMALL_UNDO_BYTES,
        _ => MAX_UNDO_BYTES,
    }
}

/// What an import may decode on a machine with `total` bytes of physical memory. The decoded
/// size (frames x channels x 4 bytes) may not exceed a quarter of the memory, and never the
/// default cap of 4 GiB, so a machine with 16 GiB or more has exactly the default. Below 16 GiB a
/// file that has to be converted to the session's rate counts twice (the conversion holds a
/// second copy). An unknown size leaves the default. The size is the [`nominal`] one.
pub fn import_limits_for(total: Option<u64>) -> ImportLimits {
    let Some(total) = total.map(nominal).filter(|t| *t < FULL_CAP_MACHINE) else {
        return ImportLimits::default();
    };
    let quarter_samples = (total / 4 / 4).min(DEFAULT_MAX_SAMPLES);
    ImportLimits {
        max_samples: quarter_samples,
        max_samples_resampled: quarter_samples / 2,
    }
}

/// The least the audio budget is, however small the machine.
const MIN_AUDIO_BUDGET: u64 = 256 << 20;

/// The decoded audio a session may keep in RAM on a machine with `total` bytes of physical
/// memory: a quarter of the [`nominal`] size, at least 256 MiB; `None` (no budget, only the
/// per-asset threshold) when the memory is not known. A machine with 16 GiB or more gets 4 GiB
/// and up, so a project of ordinary size is never touched there.
pub fn audio_budget_for(total: Option<u64>) -> Option<u64> {
    total.map(|t| (nominal(t) / 4).max(MIN_AUDIO_BUDGET))
}

/// The least the plugin states of a project may take, however small the machine: what the
/// project total was before states became files.
const MIN_STATE_BUDGET: u64 = 128 << 20;

/// What the plugin states of a project may hold in memory together on a machine with `total`
/// bytes of physical memory: an eighth of the [`nominal`] size, between 128 MiB and the model's
/// ceiling ([`MAX_PROJECT_PLUGIN_STATE_BYTES`]). An unknown size gives the most one plugin may
/// keep, so a project of one large sampler still opens.
pub fn plugin_state_budget_for(total: Option<u64>) -> u64 {
    match total {
        Some(t) => (nominal(t) / 8).clamp(MIN_STATE_BUDGET, MAX_PROJECT_PLUGIN_STATE_BYTES),
        None => MAX_PLUGIN_STATE_BYTES,
    }
}

/// A size for a message: binary units, one decimal ("3.2 GB", "640 MB").
pub fn size_text(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    } else {
        format!("{} MB", bytes.div_ceil(1 << 20))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_in_gigabytes_or_megabytes() {
        assert_eq!(size_text(3 * GIB + GIB / 5), "3.2 GB");
        assert_eq!(size_text(GIB), "1.0 GB");
        assert_eq!(size_text(640 << 20), "640 MB");
        assert_eq!(size_text(1), "1 MB");
    }

    #[test]
    fn the_audio_budget_is_a_quarter_of_the_memory_with_a_floor() {
        assert_eq!(audio_budget_for(None), None);
        assert_eq!(audio_budget_for(Some(GIB)), Some(256 << 20));
        assert_eq!(audio_budget_for(Some(4 * GIB)), Some(GIB));
        assert_eq!(audio_budget_for(Some(8 * GIB)), Some(2 * GIB));
        assert_eq!(audio_budget_for(Some(16 * GIB)), Some(4 * GIB));
        assert_eq!(audio_budget_for(Some(32 * GIB)), Some(8 * GIB));
        assert_eq!(audio_budget_for(Some(64 * GIB)), Some(16 * GIB));
        // A machine sold with 16 GB reports a little less and still counts as one.
        assert_eq!(audio_budget_for(Some(16 * GIB - 1)), Some(4 * GIB));
    }

    #[test]
    fn the_plugin_state_budget_is_an_eighth_of_the_memory_between_the_old_total_and_the_cap() {
        assert_eq!(plugin_state_budget_for(None), MAX_PLUGIN_STATE_BYTES);
        assert_eq!(plugin_state_budget_for(Some(GIB)), 128 << 20);
        assert_eq!(
            plugin_state_budget_for(Some(512 << 20)),
            128 << 20,
            "a small machine counts as a GiB"
        );
        assert_eq!(plugin_state_budget_for(Some(8 * GIB)), GIB);
        assert_eq!(plugin_state_budget_for(Some(16 * GIB)), 2 * GIB);
        assert_eq!(plugin_state_budget_for(Some(16 * GIB - 1)), 2 * GIB);
        assert_eq!(
            plugin_state_budget_for(Some(256 * GIB)),
            MAX_PROJECT_PLUGIN_STATE_BYTES
        );
    }

    #[test]
    fn undo_budget_follows_the_memory() {
        assert_eq!(undo_bytes_for(None), MAX_UNDO_BYTES);
        assert_eq!(undo_bytes_for(Some(4 * GIB)), 128 << 20);
        assert_eq!(undo_bytes_for(Some(7 * GIB)), 128 << 20);
        // A machine sold with 8 GB reports a little less and still counts as one.
        assert_eq!(undo_bytes_for(Some(8 * GIB - 1)), MAX_UNDO_BYTES);
        assert_eq!(undo_bytes_for(Some(7 * GIB + GIB / 2)), MAX_UNDO_BYTES);
        assert_eq!(undo_bytes_for(Some(8 * GIB)), MAX_UNDO_BYTES);
        assert_eq!(undo_bytes_for(Some(64 * GIB)), MAX_UNDO_BYTES);
    }

    #[test]
    fn import_limit_is_a_quarter_of_the_memory_and_never_above_the_default() {
        let default = ImportLimits::default();
        assert_eq!(import_limits_for(None), default);
        assert_eq!(import_limits_for(Some(16 * GIB)), default);
        assert_eq!(import_limits_for(Some(256 * GIB)), default);
        // 8 GiB: a quarter is 2 GiB of f32, 512 Mi samples; converting counts twice.
        let eight = import_limits_for(Some(8 * GIB));
        assert_eq!(eight.max_samples, (2 * GIB / 4));
        assert_eq!(eight.max_samples_resampled, GIB / 4);
        // 4 GiB: 1 GiB of f32.
        let four = import_limits_for(Some(4 * GIB));
        assert_eq!(four.max_samples, GIB / 4);
        assert_eq!(four.max_samples_resampled, GIB / 8);
        // A machine sold with 16 GB reports a little less and still has the default.
        assert_eq!(import_limits_for(Some(16 * GIB - 1)), default);
        assert_eq!(import_limits_for(Some(15 * GIB + GIB / 2)), default);
        // 15 GiB or less reported is a smaller machine.
        let fifteen = import_limits_for(Some(15 * GIB));
        assert_eq!(fifteen.max_samples, 15 * GIB / 16);
        assert_eq!(fifteen.max_samples_resampled, 15 * GIB / 32);
        // A reported 7.5 GiB counts as 8.
        assert_eq!(import_limits_for(Some(7 * GIB + GIB / 2)), eight);
    }
}

#[cfg(test)]
mod core_tests {
    use crate::AppCore;
    use crate::platform::memory::MemoryInfo;
    use crate::sink::RecordingSink;
    use atomik_model::{MAX_UNDO_BYTES, MAX_UNDO_STEPS, new_project_doc, save_project};

    const GIB: u64 = 1 << 30;

    fn machine(total: u64) -> MemoryInfo {
        MemoryInfo {
            total: Some(total),
            available: Some(total / 2),
        }
    }

    fn limits(c: &AppCore<RecordingSink>) -> (usize, usize) {
        c.document().undo_limits()
    }

    #[test]
    fn a_document_made_by_each_path_gets_the_budget_of_the_machine() {
        let json = save_project(&new_project_doc());
        for (total, bytes) in [(4 * GIB, 128 << 20), (16 * GIB, MAX_UNDO_BYTES)] {
            let mut c = AppCore::new(RecordingSink::new());
            // Made by the constructor: a unit test does not read the machine.
            assert_eq!(limits(&c), (MAX_UNDO_STEPS, MAX_UNDO_BYTES));
            c.set_memory_info(machine(total));
            assert_eq!(limits(&c), (MAX_UNDO_STEPS, bytes), "the open document");
            // New song, open and close each make a document through `replace`.
            c.new_document();
            assert_eq!(limits(&c), (MAX_UNDO_STEPS, bytes), "new song");
            c.open_str(&json, None).unwrap();
            assert_eq!(limits(&c), (MAX_UNDO_STEPS, bytes), "open");
        }
    }

    #[test]
    fn a_machine_that_tells_nothing_keeps_the_default() {
        let mut c = AppCore::new(RecordingSink::new());
        c.set_memory_info(MemoryInfo::UNKNOWN);
        c.new_document();
        assert_eq!(limits(&c), (MAX_UNDO_STEPS, MAX_UNDO_BYTES));
    }
}
