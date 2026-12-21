//! svgmark-core for the browser, behind a plain C ABI.
//!
//! No wasm-bindgen glue: one string in and one string out does not justify pinning a CLI
//! that has to match the crate version in Cargo.lock. `site/static/editor/worker.js` is
//! the only caller.
//!
//! A request is `style \n animate \n diagram`, where an empty style or animate leaves the
//! choice to the diagram's legend. A response is `ok \0 warnings \0 svg`, one warning per
//! line, or `error \0 message`.

use svgmark_core::{color_warnings, to_svg_with_settings, Settings};

/// Reserves `len` bytes for a request.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// Frees a buffer from `alloc` or `render`.
///
/// # Safety
/// `ptr` and `len` must be exactly what `alloc` or `render` handed out, and not freed yet.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// Renders the request at `ptr` and returns the response's address in the high and its
/// length in the low 32 bits.
///
/// # Safety
/// `ptr` must point to `len` initialised bytes.
#[no_mangle]
pub unsafe extern "C" fn render(ptr: *const u8, len: usize) -> u64 {
    let request = String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len));
    let response = respond(&request).into_bytes().into_boxed_slice();
    let len = response.len() as u64;
    let ptr = Box::into_raw(response).cast::<u8>() as usize as u64;
    ptr << 32 | len
}

pub fn respond(request: &str) -> String {
    match try_render(request) {
        Ok((warnings, svg)) => format!("ok\0{}\0{svg}", warnings.replace('\0', "")),
        Err(message) => format!("error\0{message}"),
    }
}

fn try_render(request: &str) -> Result<(String, String), String> {
    let mut parts = request.splitn(3, '\n');
    let (Some(style), Some(animate), Some(diagram)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err("malformed request".to_string());
    };
    let mut settings = Settings::default();
    if !style.is_empty() {
        settings.style = Some(style.parse()?);
    }
    if !animate.is_empty() {
        settings.animation = Some(animate.parse()?);
    }
    Ok((
        color_warnings(diagram).join("\n"),
        to_svg_with_settings(diagram, &settings),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_options_leave_the_choice_to_the_legend() {
        let diagram = "--->\n\n# Legend:\nstyle: comic\n";
        let comic = respond(&format!("\n\n{diagram}"));
        assert_eq!(comic, respond(&format!("comic\n\n{diagram}")));
        assert_ne!(comic, respond(&format!("precise\n\n{diagram}")));
    }

    #[test]
    fn reports_warnings_and_bad_options() {
        let response = respond("\n\n{nowhere}");
        let parts: Vec<&str> = response.splitn(3, '\0').collect();
        assert_eq!(parts[0], "ok");
        assert!(!parts[1].is_empty());
        assert!(parts[2].starts_with("<svg"));
        assert!(respond("crayon\n\n-->").starts_with("error\0"));
        assert!(respond("-->").starts_with("error\0"));
    }
}
