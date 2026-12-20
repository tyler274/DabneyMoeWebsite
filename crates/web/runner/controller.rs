//! One request per worker. Never interpolate arbitrary text into CLI options or paths.
mod generation;
use std::cell::UnsafeCell;

thread_local! {
    static INPUT: UnsafeCell<[u8; 120]> = const { UnsafeCell::new([0; 120]) };
    static REQUEST: UnsafeCell<String> = const { UnsafeCell::new(String::new()) };
}

fn request(text: &[u8]) -> Option<String> {
    if text.len() > 120
        || !text.iter().any(u8::is_ascii_alphabetic)
        || !text
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b" .,!?'\"-:;".contains(c))
    {
        return None;
    }
    let text = std::str::from_utf8(text).ok()?.replace('"', "\\\"");
    Some(format!(
        r#"[{{"id":"speech","language":"en","text":"{text}","seed":500,"voice_ref":"/ref.wav","reference_text":"The stars are already singing for us. Ready to embark on a grand carnival of revelry together?"}}]"#
    ))
}

#[no_mangle]
pub extern "C" fn input() -> *mut u8 {
    INPUT.with(|s| s.get().cast())
}

#[no_mangle]
pub extern "C" fn prepare(len: usize) -> usize {
    // Single-threaded WASM instance. JS writes input before calling and copies output immediately.
    let Some(json) = INPUT.with(|s| unsafe { (&*s.get()).get(..len).and_then(request) }) else {
        return 0;
    };
    let size = json.len();
    REQUEST.with(|s| unsafe { *s.get() = json });
    size
}

#[no_mangle]
pub extern "C" fn output() -> *const u8 {
    REQUEST.with(|s| unsafe { (*s.get()).as_ptr() })
}

#[test]
fn single_bounded_request() {
    assert!(request(b"Say \"hi\".").unwrap().contains(r#"Say \"hi\"."#));
    for invalid in [&b"   "[..], b"a\n", b"a\\", b"a\"}]", &[b'x'; 121]] {
        assert!(request(invalid).is_none());
    }
}
