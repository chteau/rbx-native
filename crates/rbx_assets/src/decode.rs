//! Image decoding for resolved assets.

use image::RgbaImage;

use rbx_dom::{Content, Variant};

use crate::error::AssetError;
use crate::resolver::Asset;
use crate::sniff::AssetKind;
use crate::AssetRef;

/// Decodes an [`Asset`] to RGBA8, using its sniffed [`AssetKind`] to pick the
/// decoder rather than trusting a (nonexistent) file extension.
pub fn decode_image(asset: &Asset) -> Result<RgbaImage, AssetError> {
    if asset.kind == AssetKind::Dds {
        return crate::dds::decode(&asset.bytes);
    }
    let format = image_format_for(&asset.kind).ok_or_else(|| {
        AssetError::ImageDecode(format!("{:?} is not a decodable image format", asset.kind))
    })?;
    image::load_from_memory_with_format(&asset.bytes, format)
        .map(|img| img.to_rgba8())
        .map_err(|e| AssetError::ImageDecode(e.to_string()))
}

/// The width and height `bytes` decode to, read off the image's header
/// without decoding it, what the viewer's decoded copy of it will measure,
/// for a caller that only needs the size. `None` for anything
/// [`decode_image`] would refuse.
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let kind = crate::sniff::sniff(bytes);
    if kind == AssetKind::Dds {
        return crate::dds::dimensions(bytes);
    }
    image::ImageReader::with_format(std::io::Cursor::new(bytes), image_format_for(&kind)?)
        .into_dimensions()
        .ok()
}

/// The image a decal id's asset names, if `asset` is one: the catalogue
/// hands a decal id back as a model of one `Decal` (or `Texture`) whose
/// `Texture` is the uploaded image. Any other model is not a decal.
pub fn wrapped_image(asset: &Asset) -> Option<AssetRef> {
    let dom = match asset.kind {
        AssetKind::RobloxXmlModel => {
            rbx_xml::deserialize(std::str::from_utf8(&asset.bytes).ok()?).ok()?
        }
        AssetKind::RobloxBinaryModel => rbx_binary::deserialize(&asset.bytes).ok()?,
        _ => return None,
    };
    let [root] = dom.root_refs() else {
        return None;
    };
    let properties = dom.get(*root)?.properties();
    let uri = match properties
        .get("Texture")
        .or_else(|| properties.get("Image"))?
    {
        Variant::String(uri) | Variant::Content(Content::Uri(uri)) => uri,
        _ => return None,
    };
    AssetRef::parse(uri)
        .ok()
        .filter(|inner| *inner != AssetRef::Empty)
}

fn image_format_for(kind: &AssetKind) -> Option<image::ImageFormat> {
    match kind {
        AssetKind::Png => Some(image::ImageFormat::Png),
        AssetKind::Jpeg => Some(image::ImageFormat::Jpeg),
        AssetKind::Webp => Some(image::ImageFormat::WebP),
        AssetKind::Bmp => Some(image::ImageFormat::Bmp),
        AssetKind::Tga => Some(image::ImageFormat::Tga),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sniff::sniff;

    /// A hand-built 2x2 PNG, since we can't reach into the network or the
    /// filesystem for test fixtures here.
    fn tiny_png_bytes() -> Vec<u8> {
        let mut img = RgbaImage::new(2, 2);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([0, 255, 0, 255]));
        img.put_pixel(0, 1, image::Rgba([0, 0, 255, 255]));
        img.put_pixel(1, 1, image::Rgba([255, 255, 255, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn reads_dimensions_without_decoding() {
        assert_eq!(image_dimensions(&tiny_png_bytes()), Some((2, 2)));
        assert_eq!(image_dimensions(b"not an image"), None);
    }

    #[test]
    fn decodes_a_png_asset() {
        let bytes = tiny_png_bytes();
        let kind = sniff(&bytes);
        assert_eq!(kind, AssetKind::Png);
        let asset = Asset { bytes, kind };
        let decoded = decode_image(&asset).unwrap();
        assert_eq!(decoded.dimensions(), (2, 2));
        assert_eq!(*decoded.get_pixel(0, 0), image::Rgba([255, 0, 0, 255]));
    }

    // The catalogue's image for a `SpawnLocation` decal, and Studio's own
    // `ImageLabel` placeholder, are both published as a `Decal` model that
    // names the real image, the shape the store gives every "decal id".
    #[test]
    fn a_decal_model_asset_names_the_image_it_wraps() {
        let xml = r#"<roblox version="4"><Item class="Decal" referent="RBX0"><Properties><string name="Name">Decal</string><Content name="Texture"><url>http://www.roblox.com/asset/?id=6891610105</url></Content></Properties></Item></roblox>"#;
        let asset = Asset {
            bytes: xml.as_bytes().to_vec(),
            kind: AssetKind::RobloxXmlModel,
        };
        assert_eq!(wrapped_image(&asset), Some(AssetRef::Id(6891610105)));

        let png = Asset {
            bytes: tiny_png_bytes(),
            kind: AssetKind::Png,
        };
        assert_eq!(wrapped_image(&png), None);
    }

    #[test]
    fn refuses_non_image_kind() {
        let asset = Asset {
            bytes: b"not an image".to_vec(),
            kind: AssetKind::Unknown,
        };
        assert!(decode_image(&asset).is_err());
    }
}
