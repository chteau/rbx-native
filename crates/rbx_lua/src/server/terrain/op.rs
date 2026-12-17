//! What a `Terrain` method asks of the voxels, and the answer.

use rbx_dom::CFrameData;

/// A voxel edit or read, in studs; materials by `Enum.Material` name.
#[derive(Debug, Clone, PartialEq)]
pub enum TerrainOp {
    FillBlock {
        cframe: CFrameData,
        size: [f64; 3],
        material: String,
    },
    FillBall {
        center: [f64; 3],
        radius: f64,
        material: String,
    },
    FillCylinder {
        cframe: CFrameData,
        height: f64,
        radius: f64,
        material: String,
    },
    FillWedge {
        cframe: CFrameData,
        size: [f64; 3],
        material: String,
    },
    /// The cells from `min` (inclusive) to `max` (exclusive).
    FillRegion {
        min: [i32; 3],
        max: [i32; 3],
        material: String,
    },
    ReplaceMaterial {
        min: [i32; 3],
        max: [i32; 3],
        from: String,
        to: String,
    },
    Read {
        min: [i32; 3],
        max: [i32; 3],
    },
    /// Cells X fastest, then Y, then Z, `size` of them from `min`.
    Write {
        min: [i32; 3],
        size: [usize; 3],
        materials: Vec<String>,
        occupancies: Vec<f64>,
    },
    Clear,
    GetColor(String),
    SetColor(String, [f32; 3]),
    /// `CountCells`: the cells holding anything.
    Count,
    /// `ReadVoxelChannels`: each cell's solid material and fill and its
    /// water, from `min` (inclusive) to `max` (exclusive).
    ReadChannels {
        min: [i32; 3],
        max: [i32; 3],
    },
    /// `WriteVoxelChannels` and `PasteRegion`: cells X fastest, `size` of
    /// them from `min`; a channel left out keeps each cell's own, and a
    /// cell whose `keep` is set is left alone.
    WriteChannels {
        min: [i32; 3],
        size: [usize; 3],
        materials: Option<Vec<String>>,
        solid: Option<Vec<f64>>,
        liquid: Option<Vec<f64>>,
        keep: Option<Vec<bool>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TerrainReply {
    Done,
    /// Cells X fastest, then Y, then Z.
    Voxels {
        size: [usize; 3],
        materials: Vec<String>,
        occupancies: Vec<f64>,
    },
    Color([f32; 3]),
    Count(usize),
    /// Cells X fastest, then Y, then Z.
    Channels {
        size: [usize; 3],
        materials: Vec<String>,
        solid: Vec<f64>,
        liquid: Vec<f64>,
    },
}
