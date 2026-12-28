//! Disk counters. They are only in the I/O Registry, as the "Statistics"
//! property of every block storage driver.

use rtm_model::RawDevice;
use std::ffi::{CStr, c_char, c_void};

type CFTypeRef = *const c_void;

const UTF8: u32 = 0x0800_0100;
const SINT64: isize = 4;
const SEARCH_CHILDREN: u32 = 1;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: CFTypeRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFTypeRef;
    fn CFStringGetCString(string: CFTypeRef, buffer: *mut c_char, size: isize, encoding: u32)
    -> u8;
    fn CFDictionaryGetValue(dictionary: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFNumberGetValue(number: CFTypeRef, kind: isize, value: *mut c_void) -> u8;
    fn CFGetTypeID(value: CFTypeRef) -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFRelease(value: CFTypeRef);
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CFTypeRef;
    fn IOServiceGetMatchingServices(port: u32, matching: CFTypeRef, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: CFTypeRef,
        allocator: CFTypeRef,
        options: u32,
    ) -> CFTypeRef;
    fn IORegistryEntrySearchCFProperty(
        entry: u32,
        plane: *const c_char,
        key: CFTypeRef,
        allocator: CFTypeRef,
        options: u32,
    ) -> CFTypeRef;
}

/// A Core Foundation value that this program must release.
struct Owned(CFTypeRef);

impl Owned {
    fn new(value: CFTypeRef) -> Option<Self> {
        // Not `then_some`: it would make, and so release, an `Owned` of null.
        (!value.is_null()).then(|| Self(value))
    }

    fn text(text: &CStr) -> Option<Self> {
        // SAFETY: the text is a C string, and a null allocator is the default.
        Self::new(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) })
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the value is not null, and this is its only release.
        unsafe { CFRelease(self.0) };
    }
}

struct Object(u32);

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: the object came from IOKit, and this is its only release.
        unsafe { IOObjectRelease(self.0) };
    }
}

pub fn sample(out: &mut Vec<RawDevice>) {
    out.clear();
    let mut iterator = 0;
    // SAFETY: the name is a C string. The second call takes over the dictionary,
    // and port 0 is the default.
    let code = unsafe {
        let matching = IOServiceMatching(c"IOBlockStorageDriver".as_ptr());
        if matching.is_null() {
            return;
        }
        IOServiceGetMatchingServices(0, matching, &mut iterator)
    };
    if code != 0 {
        return;
    }
    let iterator = Object(iterator);
    loop {
        // SAFETY: the iterator is alive.
        let driver = Object(unsafe { IOIteratorNext(iterator.0) });
        if driver.0 == 0 {
            // Releasing "no object" would be an error.
            std::mem::forget(driver);
            break;
        }
        out.extend(read(&driver, out.len()));
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
}

fn read(driver: &Object, index: usize) -> Option<RawDevice> {
    let key = Owned::text(c"Statistics")?;
    // SAFETY: the driver and the key are alive, and a null allocator is the
    // default.
    let statistics = Owned::new(unsafe {
        IORegistryEntryCreateCFProperty(driver.0, key.0, std::ptr::null(), 0)
    })?;
    // SAFETY: the value is alive.
    if unsafe { CFGetTypeID(statistics.0) != CFDictionaryGetTypeID() } {
        return None;
    }
    Some(RawDevice {
        name: disk_name(driver)
            .unwrap_or_else(|| format!("disk {index}"))
            .into(),
        input: number(&statistics, c"Bytes (Read)")?,
        output: number(&statistics, c"Bytes (Write)")?,
        // Requests that run side by side count twice, so this can be too high.
        busy_ns: number(&statistics, c"Total Time (Read)")
            .zip(number(&statistics, c"Total Time (Write)"))
            .map(|(read, write)| read + write),
    })
}

fn number(dictionary: &Owned, key: &CStr) -> Option<u64> {
    let key = Owned::text(key)?;
    let mut value = 0i64;
    // SAFETY: the dictionary and the key are alive. The value belongs to the
    // dictionary, its type is checked, and the output is a 64-bit number.
    let ok = unsafe {
        let number = CFDictionaryGetValue(dictionary.0, key.0);
        !number.is_null()
            && CFGetTypeID(number) == CFNumberGetTypeID()
            && CFNumberGetValue(number, SINT64, (&raw mut value).cast()) != 0
    };
    ok.then_some(value as u64)
}

/// The name in `/dev`, such as `disk0`. It belongs to the media below the driver.
fn disk_name(driver: &Object) -> Option<String> {
    let key = Owned::text(c"BSD Name")?;
    // SAFETY: the driver and the key are alive, and the plane is a C string.
    let value = Owned::new(unsafe {
        IORegistryEntrySearchCFProperty(
            driver.0,
            c"IOService".as_ptr(),
            key.0,
            std::ptr::null(),
            SEARCH_CHILDREN,
        )
    })?;
    let mut buffer = [0 as c_char; 64];
    // SAFETY: the value is alive and its type is checked. On success the buffer
    // holds a C string.
    unsafe {
        let ok = CFGetTypeID(value.0) == CFStringGetTypeID()
            && CFStringGetCString(value.0, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0;
        ok.then(|| {
            CStr::from_ptr(buffer.as_ptr())
                .to_string_lossy()
                .into_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_is_not_released() {
        // An empty card reader has a driver, but no media and so no name.
        assert!(Owned::new(std::ptr::null()).is_none());
    }
}
