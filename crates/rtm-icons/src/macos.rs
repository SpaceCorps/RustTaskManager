use crate::{Icon, icns};
use std::{fs, path::Path};

#[derive(Default)]
pub struct Icons {}

impl Icons {
    /// The icon of the app that a program is a part of.
    pub fn find(&mut self, program: &str) -> Option<Icon> {
        let (app, _) = program.split_once(".app/")?;
        let contents = Path::new(app).with_added_extension("app").join("Contents");
        let resources = contents.join("Resources");
        let named = fs::read_to_string(contents.join("Info.plist"))
            .ok()
            .and_then(|plist| icon_name(&plist).map(|name| resources.join(name)))
            .map(|path| match path.extension() {
                Some(_) => path,
                None => path.with_extension("icns"),
            });
        let file = named
            .and_then(|path| fs::read(path).ok())
            // The list can be in a binary form, so take the usual names, too.
            .or_else(|| fs::read(resources.join("AppIcon.icns")).ok())
            .or_else(|| {
                let mut files = fs::read_dir(&resources).ok()?.flatten();
                let found = files.find(|file| {
                    file.path()
                        .extension()
                        .is_some_and(|extension| extension == "icns")
                })?;
                fs::read(found.path()).ok()
            })?;
        icns::png(&file).map(|png| Icon::Png(png.to_vec()))
    }
}

fn icon_name(plist: &str) -> Option<&str> {
    let (_, rest) = plist.split_once("<key>CFBundleIconFile</key>")?;
    let (_, rest) = rest.split_once("<string>")?;
    let (name, _) = rest.split_once("</string>")?;
    Some(name.trim())
}
