//! Unicode composition of entry names, because some file systems return them decomposed.
use std::borrow::Cow;

unsafe extern "C" {
    fn takeout_compose(
        text: *const u8,
        length: usize,
        output: *mut u8,
        capacity: usize,
        output_length: *mut usize,
    ) -> bool;
}

pub fn composed(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        return name.into();
    }
    // Composing can make UTF-8 text at most three times as long.
    let mut output = vec![0; name.len() * 3];
    let mut length = 0;
    // The adapter reads `name` and writes at most the buffer's capacity.
    let done = unsafe {
        takeout_compose(
            name.as_ptr(),
            name.len(),
            output.as_mut_ptr(),
            output.len(),
            &mut length,
        )
    };
    if !done || length > output.len() || output[..length] == *name.as_bytes() {
        return name.into();
    }
    output.truncate(length);
    String::from_utf8(output).map_or(Cow::Borrowed(name), Cow::Owned)
}
