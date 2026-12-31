//! How the Asset Manager was left: its folder tree's width and how big its
//! tiles are.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AssetBrowser {
    side: f32,
    tile: f32,
}

impl Default for AssetBrowser {
    fn default() -> Self {
        AssetBrowser {
            side: 176.,
            tile: 96.,
        }
    }
}

impl AssetBrowser {
    const SIDE: (f32, f32) = (132., 320.);
    /// The smallest tile, which is where the list starts below.
    const TILE: f32 = 64.;
    /// The size slider's two ends.
    pub(crate) const SIZES: (f32, f32) = (48., 176.);

    pub(crate) fn side(self) -> f32 {
        self.side
    }

    pub(crate) fn set_side(&mut self, width: f32) {
        self.side = width.clamp(Self::SIDE.0, Self::SIDE.1);
    }

    /// Where the size slider stands.
    pub(crate) fn size(self) -> f32 {
        self.tile
    }

    pub(crate) fn set_size(&mut self, size: f32) {
        self.tile = size.clamp(Self::SIZES.0, Self::SIZES.1);
    }

    /// How wide a tile is, `None` for the list.
    pub(crate) fn tile(self) -> Option<f32> {
        (self.tile >= Self::TILE).then_some(self.tile)
    }

    pub(super) fn read(value: &serde_json::Value) -> Self {
        let number = |key: &str| {
            let number = value.get(key).and_then(|v| v.as_f64())?;
            number.is_finite().then_some(number as f32)
        };
        let mut read = AssetBrowser::default();
        if let Some(side) = number("asset_manager_side") {
            read.set_side(side);
        }
        if let Some(tile) = number("asset_manager_tile") {
            read.set_size(tile);
        }
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_values_are_brought_in_range() {
        let read = |json| AssetBrowser::read(&json);
        assert_eq!(read(serde_json::json!({})), AssetBrowser::default());
        let odd = read(serde_json::json!({
            "asset_manager_side": 9000,
            "asset_manager_tile": -3,
        }));
        assert_eq!((odd.side(), odd.size()), (320., 48.));
        assert_eq!(odd.tile(), None);
        assert_eq!(AssetBrowser::default().tile(), Some(96.));
    }
}
