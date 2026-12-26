//! The version details inside a program file.

use crate::{narrow, wide};
use std::ffi::c_void;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};

/// What a program calls itself, such as "Windows Explorer".
pub fn description(path: &str) -> Option<String> {
    let path = wide(path);
    let mut unused = 0;
    // SAFETY: the path ends with a zero.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), &mut unused) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u32; (size as usize).div_ceil(4)];
    // SAFETY: the path ends with a zero, and the buffer has the size given.
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    // The texts are stored by language and code page. The first pair is the main
    // one, and American English is the most common when the list is missing.
    let mut language = [0x0409, 0x04b0];
    if let Some((pointer, length)) = query(&data, r"\VarFileInfo\Translation")
        && length >= 4
    {
        // SAFETY: the answer holds at least two 16-bit numbers inside `data`.
        language = unsafe { pointer.cast::<[u16; 2]>().read_unaligned() };
    }
    let name = format!(
        r"\StringFileInfo\{:04x}{:04x}\FileDescription",
        language[0], language[1]
    );
    let (pointer, length) = query(&data, &name)?;
    // SAFETY: for a text the length counts 16-bit units, and they are inside
    // `data`, which is still alive.
    let text = unsafe { std::slice::from_raw_parts(pointer.cast::<u16>(), length as usize) };
    let text = narrow(text).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn query(data: &[u32], name: &str) -> Option<(*const c_void, u32)> {
    let name = wide(name);
    let mut pointer = std::ptr::null_mut();
    let mut length = 0;
    // SAFETY: `data` is a version block, and the name ends with a zero.
    let ok = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            name.as_ptr(),
            &mut pointer,
            &mut length,
        )
    };
    (ok != 0 && !pointer.is_null() && length > 0).then_some((pointer.cast_const(), length))
}
