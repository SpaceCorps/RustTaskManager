use crate::{Icon, SIZE};
use rustc_hash::FxHashMap;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Maps programs to icons, as the menus of the desktop do.
pub struct Icons {
    folders: Vec<PathBuf>,
    /// From the file name of a program to the name of its icon.
    names: FxHashMap<String, String>,
}

impl Default for Icons {
    fn default() -> Self {
        let mut folders: Vec<PathBuf> = env::var_os("XDG_DATA_DIRS")
            .map(|all| env::split_paths(&all).collect())
            .unwrap_or_default();
        folders.extend(["/usr/local/share", "/usr/share"].map(PathBuf::from));
        folders.push("/var/lib/flatpak/exports/share".into());
        folders.push("/var/lib/snapd/desktop".into());
        if let Some(home) = env::var_os("HOME") {
            folders.push(Path::new(&home).join(".local/share"));
        }
        folders.sort();
        folders.dedup();
        Self::new(folders)
    }
}

impl Icons {
    fn new(folders: Vec<PathBuf>) -> Self {
        let mut names = FxHashMap::default();
        for folder in &folders {
            let entries = fs::read_dir(folder.join("applications"));
            for entry in entries.into_iter().flatten().flatten() {
                let Ok(text) = fs::read_to_string(entry.path()) else {
                    continue;
                };
                if let Some((program, icon)) = desktop_entry(&text) {
                    names.entry(program.to_owned()).or_insert(icon.to_owned());
                }
            }
        }
        Self { folders, names }
    }

    pub fn find(&mut self, program: &str) -> Option<Icon> {
        let file = program.rsplit('/').next()?;
        // Without an entry, the icon often has the name of the program.
        let name = self.names.get(file).map_or(file, String::as_str);
        if name.is_empty() {
            return None;
        }
        if name.starts_with('/') {
            return png(Path::new(name));
        }
        let sizes = [SIZE, 64, 128, 256, 32];
        self.folders.iter().find_map(|folder| {
            sizes
                .iter()
                .find_map(|size| {
                    let place = format!("icons/hicolor/{size}x{size}/apps/{name}.png");
                    png(&folder.join(place))
                })
                .or_else(|| png(&folder.join(format!("pixmaps/{name}.png"))))
        })
    }
}

fn png(path: &Path) -> Option<Icon> {
    path.extension().filter(|extension| *extension == "png")?;
    fs::read(path).ok().map(Icon::Png)
}

/// The program that an entry of the desktop menu starts, and its icon.
fn desktop_entry(text: &str) -> Option<(&str, &str)> {
    // Later sections are extra actions with a program and an icon of their own.
    let main = text.split("\n[").next()?;
    let value = |key: &str| {
        main.lines()
            .find_map(|line| line.strip_prefix(key)?.trim_start().strip_prefix('='))
            .map(str::trim)
    };
    let program = value("Exec")?
        .split_ascii_whitespace()
        .map(|word| word.trim_matches('"'))
        .find(|word| *word != "env" && !word.contains('='))?;
    Some((program.rsplit('/').next()?, value("Icon")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_main_section() {
        let text = "[Desktop Entry]\nName=Files\nIcon = org.files\n\
                    Exec=env LANG=C \"/usr/bin/files\" %U\n\
                    [Desktop Action New]\nExec=other\nIcon=other\n";
        assert_eq!(desktop_entry(text), Some(("files", "org.files")));
        assert_eq!(desktop_entry("[Desktop Entry]\nExec=a\n"), None);
    }

    #[test]
    fn finds_an_icon_through_the_menu() {
        let folder = env::temp_dir().join(format!("rtm-icons-{}", std::process::id()));
        let icons = folder.join("icons/hicolor/48x48/apps");
        fs::create_dir_all(folder.join("applications")).unwrap();
        fs::create_dir_all(&icons).unwrap();
        let entry = "[Desktop Entry]\nExec=files\nIcon=org.files\n";
        fs::write(folder.join("applications/files.desktop"), entry).unwrap();
        fs::write(icons.join("org.files.png"), b"png").unwrap();
        let mut found = Icons::new(vec![folder.clone()]);
        let icon = found.find("/usr/bin/files");
        let other = found.find("/usr/bin/other");
        fs::remove_dir_all(folder).unwrap();
        assert_eq!(icon, Some(Icon::Png(b"png".to_vec())));
        assert_eq!(other, None);
    }
}
