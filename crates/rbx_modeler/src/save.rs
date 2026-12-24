//! From the finished corners to what a union keeps.

use rbx_csg::solidmesh::Triangles;

use crate::corners::Corners;

impl Corners {
    pub fn triangles(&self) -> Triangles {
        Triangles {
            positions: self.points.clone(),
            triangles: self.triangles.clone(),
            normals: self.normals.clone(),
            colors: self.colors.clone(),
            shades: self.shades.clone(),
        }
    }
}
