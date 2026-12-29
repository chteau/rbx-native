//! An Android App Bundle, the only thing Google Play takes: not an app but
//! what Google makes the apps for each phone from. It is always made from a
//! [`Template`], where the parts only Google's tools write are already right.
//!
//! <https://developer.android.com/guide/app-bundle/app-bundle-format>.

use super::apk::{self, App, LIBRARY};
use super::jar::{self, UploadKey};
use super::proto;
use super::template::Template;
use super::zip::Zip;

pub fn write(
    mut template: Template,
    app: &App,
    admob: &str,
    key: &UploadKey,
) -> Result<Vec<u8>, String> {
    let names = app.names(admob);
    let abis = apk::abis(app.players)?;
    if !app.players.iter().all(|player| apk::fits_pages(player)) {
        return Err(
            "the player isn't made for phones with 16 KB pages, which Google Play asks for. \
             Released ones are; docs/standalone-player.md says how to build one that is"
                .to_owned(),
        );
    }
    template.change("base/manifest/AndroidManifest.xml", |file| {
        proto::manifest(file, &names)
    })?;
    template.change("base/resources.pb", |file| proto::resources(file, &names))?;
    template.icon(app.icon)?;

    let mut files = template.into_files();
    files.insert("base/native.pb".to_owned(), proto::native(&abis));
    for (abi, player) in abis.iter().zip(app.players) {
        files.insert(format!("base/lib/{abi}/lib{LIBRARY}.so"), player.clone());
    }
    files.insert(format!("base/assets/{}", super::SIDECAR), app.game.to_vec());
    for (name, text) in app.licences {
        let text = text.as_bytes().to_vec();
        files.insert(format!("base/assets/licenses/{name}"), text);
    }

    let mut zip = Zip::default();
    let all = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()));
    for (name, bytes) in jar::sign(all, key)? {
        zip.add(name, &bytes, 4)?;
    }
    for (name, bytes) in &files {
        zip.add(name, bytes, 4)?;
    }
    let parts = zip.finish()?;
    Ok([parts.files, parts.directory, parts.end].concat())
}

#[cfg(test)]
mod tests;
