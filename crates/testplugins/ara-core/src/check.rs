//! The strict checks: every misuse of the interface by the host is recorded, counted and reported
//! through the assert function the host registered, so a test can fail on it.
//!
//! The record is process-wide (a plug-in library is one process's worth of plug-in), and a test
//! takes it with [`take_violations`] after the scenario it drives.

use atomik_ara_api::{
    ARAAssertCategory, ARAAssertFunction, kARAAssertInvalidArgument, kARAAssertInvalidState,
    kARAAssertInvalidThread, kARAAssertUnspecified,
};
use std::ffi::CString;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One misuse of the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The assert category of the interface (`kARAAssert...`).
    pub category: ARAAssertCategory,
    /// What was wrong, naming the call.
    pub text: String,
}

impl Violation {
    /// The category as a word.
    pub fn category_name(&self) -> &'static str {
        match self.category {
            c if c == kARAAssertInvalidArgument => "invalid argument",
            c if c == kARAAssertInvalidState => "invalid state",
            c if c == kARAAssertInvalidThread => "invalid thread",
            c if c == kARAAssertUnspecified => "unspecified",
            _ => "unknown",
        }
    }
}

static LOG: Mutex<Vec<Violation>> = Mutex::new(Vec::new());

/// The address of the assert function pointer the host gave `initializeARAWithConfiguration`
/// (zero when none is registered).
static ASSERT_ADDRESS: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_assert_address(address: usize) {
    ASSERT_ADDRESS.store(address, Ordering::SeqCst);
}

pub(crate) fn assert_address() -> usize {
    ASSERT_ADDRESS.load(Ordering::SeqCst)
}

/// Calls the host's assert function, when it gave one.
fn call_host(category: ARAAssertCategory, text: &str) {
    let address = ASSERT_ADDRESS.load(Ordering::SeqCst);
    if address == 0 {
        return;
    }
    // SAFETY: the host promised that the address names a function pointer (that may be null)
    // and keeps it valid until `uninitializeARA`; the address is cleared by the last of those.
    let function: Option<ARAAssertFunction> =
        unsafe { std::ptr::read_volatile(address as *const Option<ARAAssertFunction>) };
    let Some(function) = function else {
        return;
    };
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    // SAFETY: the host's function, called with a null argument and a null-terminated diagnosis
    // that lives for the call.
    unsafe { function(category, std::ptr::null(), text.as_ptr()) };
}

/// Records a misuse and reports it to the host's assert function.
pub(crate) fn report(category: ARAAssertCategory, text: impl Into<String>) {
    let text = text.into();
    let violation = Violation { category, text };
    call_host(category, &violation.text);
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(violation);
}

/// Every misuse recorded since the last [`take_violations`].
pub fn violations() -> Vec<Violation> {
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Takes the recorded misuses (the record is empty afterwards).
pub fn take_violations() -> Vec<Violation> {
    std::mem::take(
        &mut *LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}
