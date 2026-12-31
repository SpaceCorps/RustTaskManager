use rtm_model::Gpu;
use rtm_sysfs_gpu::Gpus;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A made up root folder, removed when the test ends.
struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rtm-gpu-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("{text}\n")).unwrap();
    }

    fn card(&self, card: &str, file: &str, text: &str) {
        self.file(&format!("sys/class/drm/{card}/device/{file}"), text);
    }

    fn read(&self) -> Vec<Gpu> {
        let mut gpus = Vec::new();
        Gpus::new(&self.0).sample(&mut gpus);
        gpus
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn amd(root: &Root) {
    for (file, text) in [
        ("vendor", "0x1002"),
        ("device", "0x13c0"),
        ("revision", "0xd8"),
        (
            "uevent",
            "DRIVER=amdgpu\nPCI_ID=1002:13C0\nPCI_SLOT_NAME=0000:01:00.0",
        ),
        ("gpu_busy_percent", "37"),
        ("mem_info_vram_used", "49815552"),
        ("mem_info_vram_total", "1073741824"),
        ("mem_info_gtt_used", "14143488"),
        ("mem_info_gtt_total", "15848296448"),
        ("current_link_speed", "16.0 GT/s PCIe"),
        ("current_link_width", "16"),
        ("vbios_version", "102-RAPHAEL-008"),
        ("hwmon/hwmon5/temp1_input", "75000"),
        ("hwmon/hwmon5/power1_input", "56000000"),
        ("hwmon/hwmon5/freq1_input", "600000000"),
    ] {
        root.card("card1", file, text);
    }
}

#[test]
fn an_amd_card_with_all_its_files() {
    let root = Root::new("amd");
    amd(&root);
    root.file(
        "usr/share/libdrm/amdgpu.ids",
        "# a comment\n13C0,\tC1,\tOther\n13C0,\tD8,\tAMD Radeon Graphics",
    );
    root.file("sys/module/amdgpu/taint", "");
    root.file("proc/sys/kernel/osrelease", "9.9.0");
    // Sockets for screens are not cards.
    root.file("sys/class/drm/card1-DP-1/status", "connected");
    let expected = Gpu {
        id: "0000:01:00.0".into(),
        name: "AMD Radeon Graphics".into(),
        driver: Some("amdgpu".into()),
        driver_version: Some("Linux 9.9.0".into()),
        busy: Some(37.0),
        vram_used: Some(49_815_552),
        vram_total: Some(1_073_741_824),
        shared_used: Some(14_143_488),
        shared_total: Some(15_848_296_448),
        temperature: Some(75.0),
        power: Some(56.0),
        clock_mhz: Some(600),
        link_speed: Some("16.0 GT/s PCIe".into()),
        link_width: Some(16),
        vbios: Some("102-RAPHAEL-008".into()),
        bus: Some("0000:01:00.0".into()),
    };
    assert_eq!(root.read(), [expected]);
}

#[test]
fn what_a_card_does_not_tell_stays_unknown() {
    let root = Root::new("bare");
    amd(&root);
    for (file, text) in [
        ("vendor", "0x8086"),
        ("device", "0x1234"),
        ("uevent", "DRIVER=i915\nPCI_SLOT_NAME=0000:00:02.0"),
        ("current_link_speed", "Unknown"),
        ("current_link_width", "0"),
    ] {
        root.card("card0", file, text);
    }
    root.file(
        "usr/share/misc/pci.ids",
        "1002  Advanced\n\t1234  Wrong\n8086  Intel Corporation\n\t1234  A Graphics\n\t\t1234 0001  Board",
    );
    // A frame buffer without a PCI vendor is not listed.
    root.card("card2", "uevent", "DRIVER=simple-framebuffer");
    let gpus = root.read();
    assert_eq!(gpus.len(), 2);
    assert_eq!(
        gpus[0],
        Gpu {
            id: "0000:00:02.0".into(),
            name: "Intel A Graphics".into(),
            driver: Some("i915".into()),
            bus: Some("0000:00:02.0".into()),
            ..Gpu::default()
        }
    );
    // The card after it keeps its own values.
    assert_eq!(gpus[1].busy, Some(37.0));
}

#[test]
fn values_are_read_again_and_a_removed_card_goes() {
    let root = Root::new("again");
    amd(&root);
    let mut reader = Gpus::new(&root.0);
    let mut gpus = Vec::new();
    reader.sample(&mut gpus);
    // Without the lists of names, the numbers have to do.
    assert_eq!(&*gpus[0].name, "AMD GPU 1002:13c0");
    root.card("card1", "gpu_busy_percent", "90");
    root.card("card1", "hwmon/hwmon5/power1_average", "7500000");
    reader.sample(&mut gpus);
    assert_eq!(gpus[0].busy, Some(90.0));
    assert_eq!(gpus[0].power, Some(7.5));
    fs::remove_dir_all(Path::new(&root.0).join("sys/class/drm/card1")).unwrap();
    reader.sample(&mut gpus);
    assert!(gpus.is_empty());
}
