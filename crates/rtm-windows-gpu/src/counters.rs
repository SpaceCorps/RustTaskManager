//! The performance counters of the GPUs.

use std::ptr;
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};

pub struct Counters {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    dedicated: PDH_HCOUNTER,
    shared: PDH_HCOUNTER,
    /// Reused for every answer. `u64` keeps the records aligned.
    buffer: Vec<u64>,
}

// SAFETY: the handles are not tied to the thread that opened them, and every use
// takes `&mut self`.
unsafe impl Send for Counters {}

impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: the query is open and not used again.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// The values of one counter, one for each instance.
#[derive(Default)]
pub struct Values(Vec<(String, f64)>);

impl Values {
    pub fn iter(&self) -> impl Iterator<Item = (&str, f64)> {
        self.0.iter().map(|(name, value)| (name.as_str(), *value))
    }
}

impl Counters {
    /// `None` where Windows has no such counters, as before Windows 10 1709.
    pub fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: the handle is valid for the write.
        if unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) } != 0 {
            return None;
        }
        let mut counters = Self {
            query,
            engines: PDH_HCOUNTER::default(),
            dedicated: PDH_HCOUNTER::default(),
            shared: PDH_HCOUNTER::default(),
            buffer: Vec::new(),
        };
        // The English names work on a Windows of every language.
        let add = |path: &str, counter: &mut PDH_HCOUNTER| {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            // SAFETY: the path ends with a zero.
            unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, counter) == 0 }
        };
        let ok = add(
            r"\GPU Engine(*)\Utilization Percentage",
            &mut counters.engines,
        ) && add(
            r"\GPU Adapter Memory(*)\Dedicated Usage",
            &mut counters.dedicated,
        ) && add(r"\GPU Adapter Memory(*)\Shared Usage", &mut counters.shared);
        ok.then_some(counters)
    }

    /// The engines, dedicated memory and shared memory. A percentage needs two
    /// rounds, so the first answer has no engines.
    pub fn collect(&mut self) -> [Values; 3] {
        // SAFETY: the query is open.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return Default::default();
        }
        [self.engines, self.dedicated, self.shared].map(|counter| self.read(counter))
    }

    fn read(&mut self, counter: PDH_HCOUNTER) -> Values {
        let format = PDH_FMT_DOUBLE;
        let (mut size, mut count) = (0, 0);
        // SAFETY: no buffer asks for its size.
        let code = unsafe {
            PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, ptr::null_mut())
        };
        if code != PDH_MORE_DATA {
            return Values::default();
        }
        self.buffer.resize((size as usize).div_ceil(8), 0);
        let items = self
            .buffer
            .as_mut_ptr()
            .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY: the buffer has the size asked for and is aligned.
        let code =
            unsafe { PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, items) };
        if code != 0 {
            return Values::default();
        }
        // SAFETY: on success the buffer starts with `count` records.
        let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
        Values(
            items
                .iter()
                // 0 and 1 are "valid" and "new"; the rest have no value.
                .filter(|item| item.FmtValue.CStatus <= 1)
                .map(|item| {
                    // SAFETY: the name ends with a zero and lies in the buffer,
                    // and the value is the double that was asked for.
                    unsafe {
                        let mut length = 0;
                        while *item.szName.add(length) != 0 {
                            length += 1;
                        }
                        let name = std::slice::from_raw_parts(item.szName, length);
                        (
                            String::from_utf16_lossy(name),
                            item.FmtValue.Anonymous.doubleValue,
                        )
                    }
                })
                .collect(),
        )
    }
}
