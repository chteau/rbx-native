//! What a `Terrain` method asks of the voxels, and the answer.

use rbx_dom::CFrameData;
use rbx_terrain::{Cell, Look, Material};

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
    /// `GetMaterialSlot`.
    GetSlot(Material),
    SetSlot(Material, Look),
    ResetSlot(Material),
    /// `CountCells`: the cells holding anything.
    Count,
    /// `ReadVoxelChannels`: each cell's solid material and fill and its
    /// water, from `min` (inclusive) to `max` (exclusive).
    ReadChannels {
        min: [i32; 3],
        max: [i32; 3],
    },
    /// `WriteVoxelChannels`: cells X fastest, `size` of them from `min`;
    /// a channel left out keeps each cell's own.
    WriteChannels {
        min: [i32; 3],
        size: [usize; 3],
        materials: Option<ChannelMaterials>,
        solid: Option<Vec<f64>>,
        liquid: Option<Vec<f64>>,
    },
    /// `CopyRegion`: the cells themselves, from `min` (inclusive) to `max`
    /// (exclusive).
    Copy {
        min: [i32; 3],
        max: [i32; 3],
    },
    /// `PasteRegion`: cells X fastest, `size` of them from `min`; an empty
    /// one only overwrites when `empty`.
    Paste {
        min: [i32; 3],
        size: [usize; 3],
        cells: Vec<Cell>,
        empty: bool,
    },
}

impl TerrainOp {
    /// Whether it is about colours and slots, and no voxel.
    pub fn is_palette(&self) -> bool {
        matches!(
            self,
            TerrainOp::GetColor(_)
                | TerrainOp::SetColor(..)
                | TerrainOp::GetSlot(_)
                | TerrainOp::SetSlot(..)
                | TerrainOp::ResetSlot(_)
        )
    }
}

/// What `WriteVoxelChannels` makes cells of.
#[derive(Debug, Clone, PartialEq)]
pub enum ChannelMaterials {
    /// `SolidMaterial`, by `Enum.Material` name.
    Named(Vec<String>),
    /// `SolidMaterialIndex`.
    Slots(Vec<Material>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TerrainReply {
    Done,
    /// Cells X fastest, then Y, then Z.
    Voxels {
        size: [usize; 3],
        materials: Vec<&'static str>,
        occupancies: Vec<f64>,
    },
    Color([f32; 3]),
    /// `None` for a slot with nothing in it.
    Slot(Option<Look>),
    Count(usize),
    /// Cells X fastest, then Y, then Z.
    Channels {
        size: [usize; 3],
        materials: Vec<Material>,
        solid: Vec<f64>,
        liquid: Vec<f64>,
    },
    /// Cells X fastest, then Y, then Z.
    Cells {
        size: [usize; 3],
        cells: Vec<Cell>,
    },
}
