//! C-ABI exports for the WebAssembly module, loaded by `web/cfhighlight.mjs`
//! in browsers and Node.
//!
//! Callers pass UTF-8 strings through linear memory: allocate input buffers
//! with [`cfh_alloc`], call [`cfh_highlight`], read [`cfh_result_len`] bytes
//! from the returned pointer, and release input buffers with [`cfh_free`].
//!
//! Compiled as a `cdylib` targeting `wasm32-wasip1` so Oniguruma can be built
//! against wasi-sdk's C library; `web/cfhighlight.mjs` stubs the few WASI
//! imports directly so no external WASI runtime is needed.

use std::cell::RefCell;
use std::sync::OnceLock;

use crate::{Highlighter, Lang, Style};

/// Initialized lazily on first call so decoding the syntax pack happens once.
static HIGHLIGHTER: OnceLock<Highlighter> = OnceLock::new();

thread_local! {
    /// Holds the most recent result buffer until the next `cfh_highlight` call.
    static RESULT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Allocates a `len`-byte buffer in linear memory for the host to write into.
#[no_mangle]
pub extern "C" fn cfh_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Frees a buffer previously returned by [`cfh_alloc`].
///
/// # Safety
///
/// `ptr` and `len` must match an active allocation from [`cfh_alloc`] and be
/// freed at most once.
#[no_mangle]
pub unsafe extern "C" fn cfh_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len));
}

/// Reads a UTF-8 string written by the host (via `TextEncoder`).
unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or_default()
}

/// Highlights `code` via [`Highlighter::highlight`].
///
/// `lang` accepts the same names as `--lang`; `style` is `0` for `flat` or
/// `1` for `scopes`. Returns a pointer to the UTF-8 HTML result (with byte
/// length [`cfh_result_len`], valid until the next call), or null if `lang`
/// is unrecognized.
///
/// # Safety
///
/// Every `(ptr, len)` pair must refer to valid UTF-8 bytes allocated with
/// [`cfh_alloc`].
#[no_mangle]
pub unsafe extern "C" fn cfh_highlight(
    code: *const u8,
    code_len: usize,
    lang: *const u8,
    lang_len: usize,
    style: u32,
    prefix: *const u8,
    prefix_len: usize,
) -> *const u8 {
    let Ok(lang) = text(lang, lang_len).parse::<Lang>() else {
        return std::ptr::null();
    };
    let prefix = text(prefix, prefix_len).to_string();
    let style = match style {
        1 => Style::Scopes { prefix },
        _ => Style::Flat { prefix },
    };
    let html =
        HIGHLIGHTER
            .get_or_init(Highlighter::new)
            .highlight(text(code, code_len), lang, &style);
    RESULT.with(|result| {
        *result.borrow_mut() = html;
        result.borrow().as_ptr()
    })
}

/// Returns the byte length of the last [`cfh_highlight`] result.
#[no_mangle]
pub extern "C" fn cfh_result_len() -> usize {
    RESULT.with(|result| result.borrow().len())
}
