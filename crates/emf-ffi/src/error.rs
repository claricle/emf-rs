use std::cell::RefCell;
use std::ffi::CString;

thread_local! {
    /// The most recent error message on this thread.
    ///
    /// It is stored as a `CString` so the pointer handed to C stays valid and
    /// NUL-terminated until the next call on the same thread.
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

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
pub(crate) fn set_parse_error(error: &emf::ParseError) {
    set(error.to_string());
}

/// Borrows the stored message, or an empty one when this thread has no error.
pub(crate) fn with_message<R>(f: impl FnOnce(&CString) -> R) -> R {
    LAST_ERROR.with(|slot| {
        let empty = CString::default();
        let stored = slot.borrow();
        let message = stored.as_ref().unwrap_or(&empty);
        f(message)
    })
}
