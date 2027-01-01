use std::sync::Arc;

/// One GPU at one moment. It has no counters to compare, so the same value goes
/// from the backend to the user interfaces. What is unknown is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gpu {
    /// Stays the same while the computer runs: the bus address, if it has one.
    pub id: Arc<str>,
    /// The model.
    pub name: Arc<str>,
    pub driver: Option<String>,
    pub driver_version: Option<String>,
    /// Percent of the time that the GPU was busy.
    pub busy: Option<f32>,
    /// Bytes of the memory of the card.
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    /// Bytes of the memory of the computer that the GPU can use.
    pub shared_used: Option<u64>,
    pub shared_total: Option<u64>,
    /// Degrees Celsius.
    pub temperature: Option<f32>,
    /// Watts.
    pub power: Option<f32>,
    pub clock_mhz: Option<u32>,
    /// Such as "16.0 GT/s PCIe".
    pub link_speed: Option<String>,
    /// PCIe lanes.
    pub link_width: Option<u32>,
    /// The version of the firmware of the card.
    pub vbios: Option<String>,
    /// The PCI address.
    pub bus: Option<String>,
}
