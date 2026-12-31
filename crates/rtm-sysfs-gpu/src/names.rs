//! What a card is called. The files of the card only have numbers, so the names
//! come from the lists that most distributions install.

use std::{fs, path::Path};

pub fn of(root: &Path, vendor: u16, device: Option<u16>, revision: Option<u16>) -> String {
    let maker = match vendor {
        0x1002 => "AMD",
        0x10de => "NVIDIA",
        0x8086 => "Intel",
        _ => "",
    };
    let Some(device) = device else {
        return format!("{maker} GPU").trim_start().to_owned();
    };
    let read = |path: &str| fs::read_to_string(root.join(path)).ok();
    if vendor == 0x1002
        && let Some(revision) = revision
        && let Some(list) = read("usr/share/libdrm/amdgpu.ids")
        && let Some(name) = marketing(&list, device, revision)
    {
        return name;
    }
    let listed = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"]
        .into_iter()
        .filter_map(read)
        .find_map(|list| pci(&list, vendor, device));
    match listed {
        Some(name) => format!("{maker} {name}").trim_start().to_owned(),
        None => format!("{maker} GPU {vendor:04x}:{device:04x}")
            .trim_start()
            .to_owned(),
    }
}

/// Lines of `amdgpu.ids`: device, revision and name, between commas.
fn marketing(list: &str, device: u16, revision: u16) -> Option<String> {
    let is = |text: &str, value: u16| u16::from_str_radix(text.trim(), 16) == Ok(value);
    list.lines().find_map(|line| {
        let mut parts = line.splitn(3, ',');
        let (of_device, of_revision) = (parts.next()?, parts.next()?);
        let name = parts.next()?.trim();
        (is(of_device, device) && is(of_revision, revision)).then(|| name.to_owned())
    })
}

/// In `pci.ids` a vendor starts a line, and its devices follow after one tab.
fn pci(list: &str, vendor: u16, device: u16) -> Option<String> {
    let (vendor, device) = (format!("{vendor:04x}  "), format!("\t{device:04x}  "));
    let mut lines = list.lines();
    lines.find(|line| line.starts_with(&vendor))?;
    lines
        .take_while(|line| line.starts_with('\t') || line.starts_with('#') || line.is_empty())
        .find_map(|line| line.strip_prefix(&device))
        .map(str::to_owned)
}
