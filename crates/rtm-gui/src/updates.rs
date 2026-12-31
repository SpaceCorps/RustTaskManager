//! Only the unpackaged Windows app may contact GitHub. Store builds omit this module.
use eframe::egui::{self, Ui};
use ring::{digest, signature};
use semver::Version;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    process::Command,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, SystemTime},
};

const REPO: &str = "https://github.com/SpaceCorps/rust-task-manager/releases";
const LATEST: &str = "https://api.github.com/repos/SpaceCorps/rust-task-manager/releases/latest";
const DAY: u64 = 86400;
const KEY: Option<&str> = option_env!("RTM_UPDATE_PUBLIC_KEY");
const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

fn unpackaged() -> bool {
    use windows_sys::Win32::{
        Foundation::APPMODEL_ERROR_NO_PACKAGE, Storage::Packaging::Appx::GetCurrentPackageFullName,
    };
    let mut length = 0;
    // SAFETY: a null buffer with capacity zero asks for the required size.
    let result = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
    // A package, or an unexpected error, must never enable the website updater.
    result == APPMODEL_ERROR_NO_PACKAGE
}

fn now() -> u64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
}

fn due(last: u64, now: u64) -> bool {
    last == 0 || last > now || now - last >= DAY
}

fn latest(data: &[u8], current: &Version) -> Result<Option<Version>, &'static str> {
    let bad = "Unexpected response from GitHub.";
    let json: serde_json::Value = serde_json::from_slice(data).map_err(|_| bad)?;
    if json["draft"] != false || json["prerelease"] != false {
        return Err(bad);
    }
    let tag = json["tag_name"]
        .as_str()
        .and_then(|t| t.strip_prefix('v'))
        .ok_or(bad)?;
    let version = Version::parse(tag).map_err(|_| bad)?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(bad);
    }
    Ok((version > *current).then_some(version))
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, &'static str> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent("RustTaskManager")
        .timeout_global(Some(Duration::from_secs(60)))
        .build();
    let mut response = config
        .new_agent()
        .get(url)
        .call()
        .map_err(|_| "Could not reach the release on GitHub.")?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| "Incomplete or oversized download.")
}

fn public_key(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}

// Sign the version and architecture as well as the bytes. A signature from a
// different release must not authorize a downgrade or the wrong installer.
fn message(version: &Version, name: &str, data: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = format!("v{version}/{name}\n");
    for byte in digest::digest(&digest::SHA256, data).as_ref() {
        write!(text, "{byte:02x}").unwrap();
    }
    text.push('\n');
    text
}

fn verify(key: &[u8], version: &Version, name: &str, data: &[u8], sig: &[u8]) -> bool {
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(message(version, name, data).as_bytes(), sig)
        .is_ok()
}

fn install(version: &Version) -> Result<(), &'static str> {
    if !unpackaged() || *version <= Version::parse(env!("CARGO_PKG_VERSION")).unwrap() {
        return Err("Use the Microsoft Store to update this copy.");
    }
    let key = KEY
        .and_then(public_key)
        .ok_or("Missing update verification key.")?;
    let name = format!("RustTaskManager-windows-{ARCH}-setup.exe");
    let url = format!("{REPO}/download/v{version}/{name}");
    let sig = get(&format!("{url}.sig"), 64)?;
    let data = get(&url, 64 * 1024 * 1024)?;
    if !verify(&key, version, &name, &data, &sig) {
        return Err("Update signature rejected. Nothing was installed.");
    }
    launch(&name, &data)
}

fn launch(name: &str, data: &[u8]) -> Result<(), &'static str> {
    let error = "Could not start setup. Close other copies and try again.";
    let dir = std::env::temp_dir().join(format!("rtm-update-{}-{}", std::process::id(), now()));
    fs::create_dir(&dir).map_err(|_| error)?;
    let path = dir.join(name);
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .share_mode(0)
            .open(&path)?;
        file.write_all(data)?;
        drop(file);
        // Keep the verified file locked against writes/deletion through launch.
        let mut locked = OpenOptions::new().read(true).share_mode(1).open(&path)?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut locked, &mut bytes)?;
        if bytes != data {
            return Err(std::io::Error::other("File changed"));
        }
        Command::new(&path).arg("/UPDATE").spawn()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(dir);
    }
    result.map_err(|_| error)
}

enum Outcome {
    Checked(Option<Version>),
    Started,
}
type ResultMessage = Result<Outcome, &'static str>;

#[derive(Default)]
pub struct Updates {
    automatic: bool,
    last: u64,
    skipped: String,
    available: Option<Version>,
    worker: Option<Receiver<ResultMessage>>,
    status: &'static str,
    notify: bool,
}

impl Updates {
    pub fn new(saved: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        unpackaged().then(|| Self {
            automatic: saved("updates.auto").as_deref() != Some("false"),
            last: saved("updates.last")
                .and_then(|v| v.parse().ok())
                .unwrap_or_default(),
            skipped: saved("updates.skip").unwrap_or_default(),
            ..Self::default()
        })
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string("updates.auto", self.automatic.to_string());
        storage.set_string("updates.last", self.last.to_string());
        storage.set_string("updates.skip", self.skipped.clone());
    }

    fn start(&mut self, ui: &Ui, install_version: Option<Version>) {
        if self.worker.is_some() {
            return;
        }
        self.status = if install_version.is_some() {
            "Downloading and checking the signature…"
        } else {
            self.last = now();
            "Checking for updates…"
        };
        let (tx, rx) = mpsc::channel();
        let ctx = ui.ctx().clone();
        self.worker = Some(rx);
        let _ = thread::Builder::new()
            .name("updates".into())
            .spawn(move || {
                let result = if let Some(version) = install_version {
                    install(&version).map(|_| Outcome::Started)
                } else {
                    get(LATEST, 1024 * 1024)
                        .and_then(|body| {
                            latest(&body, &Version::parse(env!("CARGO_PKG_VERSION")).unwrap())
                        })
                        .map(Outcome::Checked)
                };
                let _ = tx.send(result);
                ctx.request_repaint();
            });
    }

    pub fn tick(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.worker {
            let result = match rx.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Disconnected) => Err("Update check interrupted."),
                Err(mpsc::TryRecvError::Empty) => {
                    if self.notify {
                        egui::Panel::top("new release").show(ui, |ui| {
                            ui.label(self.status);
                        });
                    }
                    return;
                }
            };
            self.worker = None;

            match result {
                Ok(Outcome::Started) => {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                Ok(Outcome::Checked(version)) => {
                    self.status = if version.is_some() {
                        ""
                    } else {
                        "You’re up to date."
                    };
                    self.available = version.filter(|v| v.to_string() != self.skipped);
                    self.notify = self.available.is_some();
                    if !self.notify && self.status.is_empty() {
                        self.status = "Version skipped. Check manually to see it again.";
                    }
                }
                Err(error) => self.status = error,
            }
        }
        let time = now();
        if self.automatic && due(self.last, time) && !self.notify {
            self.start(ui, None);
        }
        if self.automatic && !self.notify {
            ui.ctx().request_repaint_after(Duration::from_secs(
                self.last.saturating_add(DAY).saturating_sub(time).max(1),
            ));
        }
        if self.notify {
            egui::Panel::top("new release").show(ui, |ui| {
                self.offer(ui);
            });
        }
    }

    fn offer(&mut self, ui: &mut Ui) {
        let Some(version) = self.available.clone() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Rust Task Manager {version} is available"));
            if KEY.and_then(public_key).is_some() {
                if ui.button("Update now").clicked() {
                    self.start(ui, Some(version.clone()));
                }
            } else {
                ui.hyperlink_to("Download update", format!("{REPO}/tag/v{version}"));
            }
            if self.notify && ui.button("Remind me later").clicked() {
                self.notify = false;
            }
            if ui.button("Skip this version").clicked() {
                self.skipped = version.to_string();
                self.notify = false;
                self.available = None;
                self.status = "Version skipped. Check manually to see it again.";
            }
        });
        if !self.status.is_empty() {
            ui.label(self.status);
        }
    }

    pub fn settings(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.automatic, "Check GitHub daily for updates");
        if ui
            .add_enabled(
                self.worker.is_none(),
                egui::Button::new("Check for updates"),
            )
            .clicked()
        {
            self.available = None;
            self.skipped.clear();
            self.notify = false;
            self.start(ui, None);
        }
        if self.worker.is_some() || self.available.is_none() {
            ui.label(self.status);
        } else if !self.notify {
            self.offer(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn only_new_stable_versions() {
        let current = Version::new(0, 1, 9);
        let release = |tag: &str| {
            latest(
                format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":false}}"#).as_bytes(),
                &current,
            )
        };
        assert_eq!(release("v0.1.10"), Ok(Some(Version::new(0, 1, 10))));
        for tag in ["v0.1.9", "v0.1.8"] {
            assert_eq!(release(tag), Ok(None));
        }
        for tag in ["v1.0.0-beta.1", "v1.0.0+build", "1.1", "v1.0.0/evil"] {
            assert!(release(tag).is_err());
        }
        for flags in ["true,false", "false,true"] {
            let (draft, pre) = flags.split_once(',').unwrap();
            let json = format!(r#"{{"tag_name":"v1.0.0","draft":{draft},"prerelease":{pre}}}"#);
            assert!(latest(json.as_bytes(), &current).is_err());
        }
    }

    #[test]
    fn daily_even_after_clock_changes() {
        assert!(due(0, 10));
        assert!(due(42, 41));
        assert!(!due(42, 42 + DAY - 1));
        assert!(due(42, 42 + DAY));
    }

    #[test]
    fn signature_binds_file_version_and_content() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = pair.public_key().as_ref();
        let v = Version::new(1, 2, 3);
        let sig = pair.sign(message(&v, "x64.exe", b"setup").as_bytes());
        let sig = sig.as_ref();
        assert!(verify(key, &v, "x64.exe", b"setup", sig));
        assert!(!verify(key, &v, "x64.exe", b"changed", sig));
        assert!(!verify(key, &v, "arm64.exe", b"setup", sig));
        assert!(!verify(
            key,
            &Version::new(1, 2, 4),
            "x64.exe",
            b"setup",
            sig
        ));
        assert!(!verify(&[0; 32], &v, "x64.exe", b"setup", sig));
        assert!(!verify(key, &v, "x64.exe", b"setup", &[]));
        assert_eq!(public_key(&"ab".repeat(32)), Some([0xab; 32]));
        assert!(public_key("broken").is_none());
    }

    #[test]
    #[ignore = "contacts the public release endpoint"]
    fn check_live_release() {
        assert!(unpackaged());
        let bytes = get(LATEST, 1024 * 1024).unwrap();
        assert!(latest(&bytes, &Version::new(0, 0, 0)).unwrap().is_some());
    }
}
