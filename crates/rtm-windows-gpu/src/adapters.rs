//! The adapters of the graphics kernel (`D3DKMT`).

use std::ptr;
use windows_sys::Wdk::Graphics::Direct3D::*;

/// Bits of `D3DKMT_ADAPTERTYPE`.
const RENDER: u32 = 1 << 0;
const SOFTWARE: u32 = 1 << 2;
const INDIRECT_DISPLAY: u32 = 1 << 6;

/// An open adapter, closed again on drop.
pub struct Adapter {
    handle: u32,
    pub luid: u64,
}

impl Drop for Adapter {
    fn drop(&mut self) {
        let close = D3DKMT_CLOSEADAPTER {
            hAdapter: self.handle,
        };
        // SAFETY: the handle is open and not used again.
        unsafe { D3DKMTCloseAdapter(&close) };
    }
}

/// What does not change while an adapter is there.
pub struct Facts {
    pub name: String,
    pub driver_version: Option<String>,
    /// Bus, device and function, if it sits on a bus.
    pub address: Option<(u32, u32, u32)>,
    pub dedicated: u64,
    pub shared: u64,
}

/// Every adapter, software ones and screens of remote desktops included.
pub fn all() -> Vec<Adapter> {
    let mut list = D3DKMT_ENUMADAPTERS2::default();
    // SAFETY: a null array asks for the number only.
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 {
        return Vec::new();
    }
    let mut found = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize];
    list.pAdapters = found.as_mut_ptr();
    // SAFETY: the array holds `NumAdapters` records.
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 {
        return Vec::new();
    }
    found.truncate(list.NumAdapters as usize);
    found
        .iter()
        .map(|info| Adapter {
            handle: info.hAdapter,
            luid: u64::from(info.AdapterLuid.HighPart as u32) << 32
                | u64::from(info.AdapterLuid.LowPart),
        })
        .collect()
}

impl Adapter {
    fn query<T: Default>(&self, kind: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
        let mut data = T::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.handle,
            Type: kind,
            pPrivateDriverData: ptr::from_mut(&mut data).cast(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        // SAFETY: the buffer has the size given, and each caller asks for the
        // plain structure that belongs to `kind`.
        (unsafe { D3DKMTQueryAdapterInfo(&mut query) } >= 0).then_some(data)
    }

    /// `None` for what is not a GPU.
    pub fn facts(&self) -> Option<Facts> {
        let flags: u32 = self.query(KMTQAITYPE_ADAPTERTYPE)?;
        if flags & RENDER == 0 || flags & (SOFTWARE | INDIRECT_DISPLAY) != 0 {
            return None;
        }
        // Too large for `Default`, so it starts as zeros on the heap.
        // SAFETY: the structure is only arrays of numbers.
        let mut names: Box<D3DKMT_ADAPTERREGISTRYINFO> = Box::new(unsafe { std::mem::zeroed() });
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.handle,
            Type: KMTQAITYPE_ADAPTERREGISTRYINFO,
            pPrivateDriverData: ptr::from_mut(&mut *names).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTERREGISTRYINFO>() as u32,
        };
        // SAFETY: the buffer has the size given.
        if unsafe { D3DKMTQueryAdapterInfo(&mut query) } < 0 {
            return None;
        }
        let length = names.AdapterString.iter().position(|&unit| unit == 0);
        let name = String::from_utf16_lossy(&names.AdapterString[..length.unwrap_or(0)]);
        // Four numbers of 16 bits each.
        let version = self.query::<i64>(KMTQAITYPE_UMD_DRIVER_VERSION);
        let driver_version = version.map(|version| {
            let part = |shift: u32| (version >> shift) & 0xffff;
            format!("{}.{}.{}.{}", part(48), part(32), part(16), part(0))
        });
        let address = self
            .query::<[u32; 3]>(KMTQAITYPE_ADAPTERADDRESS)
            .filter(|[bus, ..]| *bus != u32::MAX)
            .map(|[bus, device, function]| (bus, device, function));
        // Dedicated video memory, dedicated system memory, shared memory.
        let [video, system, shared] = self
            .query::<[u64; 3]>(KMTQAITYPE_GETSEGMENTSIZE)
            .unwrap_or_default();
        Some(Facts {
            name,
            driver_version,
            address,
            dedicated: video + system,
            shared,
        })
    }

    /// Degrees Celsius, where the driver tells it.
    pub fn temperature(&self) -> Option<f32> {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.handle,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: ptr::from_mut(&mut data).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        // SAFETY: the buffer has the size given.
        let ok = unsafe { D3DKMTQueryAdapterInfo(&mut query) } >= 0;
        // In tenths of a degree, and zero where there is no sensor.
        (ok && data.Temperature > 0).then_some(data.Temperature as f32 / 10.0)
    }
}
