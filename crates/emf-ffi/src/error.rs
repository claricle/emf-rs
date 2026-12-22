use std::cell::RefCell;
use std::ffi::{c_char, CString};

thread_local! {
    /// The most recent error message on this thread.
    ///
    /// It is stored as a `CString` so the pointer handed to C stays valid and
    /// NUL-terminated until the next call on the same thread.
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

/// The terminated empty string handed to C while this thread has no error.
///
/// It is static: the ABI lets a caller read the message after a call that
/// succeeded, so the pointer has to outlive the call that returned it.
static EMPTY_MESSAGE: &[u8] = b"\0";

/// The message every entry point clears before it does any work.
pub(crate) fn clear() {
    LAST_ERROR.with(|slot| slot.replace(None));
}

/// Records `message` as the error the next `emf_last_error_message` returns.
pub(crate) fn set(message: impl Into<String>) {
    let message = message.into();
    let stored = CString::new(message.replace('\0', " "))
        .unwrap_or_else(|_| CString::new("invalid error message").unwrap_or_default());
    LAST_ERROR.with(|slot| slot.replace(Some(stored)));
}

/// Records a parse error.
pub(crate) fn set_parse_error(error: &eikogram_emf_core::ParseError) {
    set(error.to_string());
}

/// The stored message for C, or the static empty one when this thread has no
/// error.
pub(crate) fn message_ptr() -> *const c_char {
    LAST_ERROR.with(|slot| {
        let stored = slot.borrow();
        stored
            .as_ref()
            .map_or(EMPTY_MESSAGE.as_ptr() as *const c_char, |message| {
                message.as_ptr()
            })
    })
}
