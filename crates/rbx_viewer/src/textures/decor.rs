//! Joins a [`super::Plan`] to the images that actually downloaded.

use crate::hash::FastMap;
use std::collections::HashMap;
use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::sky::stars;
use super::{Body, FaceInstance, MeshFace, Plan, Quad, Star};
use crate::assets::Image;
use crate::scene::Placement;

/// All the face instances sharing one image, split by whether they can go in the
/// opaque pass or have to be blended after it.
///
/// The image is behind an `Arc` here and in [`Panel`]/[`Celestial`]: it is
/// the decoded asset the loader keeps across reloads (see `load::Resident`),
/// shared rather than copied into every scene built from it.
pub(crate) struct Group {
    /// The asset `image` was decoded from. Not drawn from, the renderer keeps
    /// its uploads keyed by this, so a scene rebuild (see
    /// `renderer::textured::Textured::rebuild`) can tell an image it already
    /// holds on the GPU from one it has to upload.
    pub(crate) reference: AssetRef,
    pub(crate) image: Arc<Image>,
    /// Every face here is `ResampleMode.Pixelated`, or none is: one image
    /// read both ways is two groups, each bound with its own sampler.
    pub(crate) pixelated: bool,
    pub(crate) opaque: Vec<FaceInstance>,
    pub(crate) blended: Vec<FaceInstance>,
}

/// One skybox panel and the image pasted on it.
pub(crate) struct Panel {
    /// The asset `image` came from, the same role as [`Group::reference`]:
    /// six unchanged references mean an unchanged environment probe and
    /// skybox, which a rebuild then keeps rather than prefilters again.
    pub(crate) reference: AssetRef,
    pub(crate) image: Arc<Image>,
    pub(crate) quad: Quad,
}

/// The sun or the moon, with its disc image.
pub(crate) struct Celestial {
    /// The asset `image` came from, see [`Group::reference`].
    pub(crate) reference: AssetRef,
    pub(crate) image: Arc<Image>,
    pub(crate) body: Body,
}

/// The painted half of a scene: textured part faces, plus a skybox if the DOM
/// has one and every one of its six panels resolved.
#[derive(Default)]
pub(crate) struct Decor {
    pub(crate) groups: Vec<Group>,
    pub(crate) sky: Option<Vec<Panel>>,
    pub(crate) bodies: Vec<Celestial>,
    pub(crate) stars: Vec<Star>,
}

impl Decor {
    /// Joins a plan to the images that actually came back.
    ///
    /// A face whose image is missing is simply left unpainted; a skybox is all
    /// or nothing, since five panels and a hole reads as a bug rather than as a
    /// sky.
    ///
    /// `drawn` is the scene's placements as they stand, a face whose part is
    /// not among them is dropped. A plan is made while every part still draws
    /// its box (there is no other moment a streaming load could make one), and
    /// this is where a part whose real mesh has since arrived stops carrying
    /// the decals that were projected onto that box: a decal floating in the
    /// air where the box used to be is worse than none, and dropping it here
    /// leaves exactly the faces a build with every asset already resident
    /// would have planned. A part in `meshes` draws a real mesh its decals
    /// can land on instead, so its faces are kept, projected onto that.
    pub(crate) fn assemble(
        plan: &Plan,
        images: &HashMap<AssetRef, Arc<Image>>,
        drawn: &FastMap<Ref, Placement>,
        meshes: &FastMap<Ref, MeshFace>,
    ) -> Self {
        let mut groups: Vec<Group> = Vec::new();
        let mut index: HashMap<(AssetRef, bool), usize> = HashMap::new();

        for planned in plan.faces.iter() {
            let mesh = match (drawn.contains_key(&planned.part), meshes.get(&planned.part)) {
                (true, _) => None,
                (false, Some(mesh)) => Some(*mesh),
                (false, None) => continue,
            };
            let Some(image) = images.get(&planned.reference) else {
                continue;
            };
            let pixelated = planned.face.pixelated;
            let key = (planned.reference.clone(), pixelated);
            let slot = *index.entry(key).or_insert_with(|| {
                groups.push(Group {
                    reference: planned.reference.clone(),
                    image: image.clone(),
                    pixelated,
                    opaque: Vec::new(),
                    blended: Vec::new(),
                });
                groups.len() - 1
            });
            let group = &mut groups[slot];
            let face = FaceInstance {
                mesh,
                ..planned.face
            };
            if face.alpha >= 1.0 && !group.image.has_alpha() {
                group.opaque.push(face);
            } else {
                group.blended.push(face);
            }
        }

        let sky = plan.sky.as_ref().and_then(|panels| {
            panels
                .iter()
                .map(|(reference, quad)| {
                    images.get(reference).map(|image| Panel {
                        image: image.clone(),
                        reference: reference.clone(),
                        quad: quad.clone(),
                    })
                })
                .collect::<Option<Vec<_>>>()
        });

        // Unlike the skybox, the sun and the moon are independent: one of them
        // failing to download is no reason to drop the other.
        let bodies = plan
            .bodies
            .iter()
            .filter_map(|(reference, body)| {
                images.get(reference).map(|image| Celestial {
                    image: image.clone(),
                    reference: reference.clone(),
                    body: *body,
                })
            })
            .collect();

        Decor {
            groups,
            sky,
            bodies,
            // Generated rather than downloaded: a star is a direction and a
            // brightness, and Roblox ships no image for them.
            stars: stars::field(plan.stars),
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat4, Vec3};

    use super::*;
    use crate::scene::ShapeKind;
    use crate::textures::face;

    fn image(alpha: u8) -> Arc<Image> {
        Arc::new(Image {
            width: 1,
            height: 1,
            pixels: vec![255, 255, 255, alpha],
        })
    }

    /// Every planned face on the one part [`drawn`] places, so the tests
    /// below exercise grouping rather than the drawn-part filter.
    fn part() -> Ref {
        Ref::new(1)
    }

    fn plan_of(faces: Vec<(AssetRef, FaceInstance)>) -> Plan {
        let mut plan = Plan::default();
        plan.replace_faces(part(), faces);
        plan
    }

    fn drawn() -> FastMap<Ref, Placement> {
        FastMap::from_iter([(
            part(),
            Placement {
                kind: ShapeKind::CylinderY,
                model: Mat4::IDENTITY,
                size: Vec3::splat(2.0),
            },
        )])
    }

    fn instance(alpha: f32) -> FaceInstance {
        FaceInstance {
            mesh: None,
            referent: rbx_dom::Ref::new(1),
            cut: 0,
            kind: ShapeKind::CylinderY,
            model: Mat4::IDENTITY,
            projection: face::projection(
                face::NormalId::Top,
                ShapeKind::CylinderY,
                Vec3::splat(2.0),
                face::Mapping::Stretched,
            ),
            tint: [1.0; 3],
            alpha,
            base: [255; 3],
            pixelated: false,
        }
    }

    #[test]
    fn instances_sharing_an_image_end_up_in_one_group() {
        let plan = plan_of(vec![
            (AssetRef::Id(1), instance(1.0)),
            (AssetRef::Id(2), instance(1.0)),
            (AssetRef::Id(1), instance(1.0)),
        ]);
        let images = HashMap::from([(AssetRef::Id(1), image(255)), (AssetRef::Id(2), image(255))]);

        let decor = Decor::assemble(&plan, &images, &drawn(), &FastMap::default());

        assert_eq!(decor.groups.len(), 2);
        assert_eq!(decor.groups[0].opaque.len(), 2);
        assert_eq!(decor.groups[1].opaque.len(), 1);
    }

    // One image on a `Pixelated` decal and a filtered one is two groups:
    // the sampler is bound per group.
    #[test]
    fn a_pixelated_face_gets_a_group_of_its_own() {
        let pixelated = FaceInstance {
            pixelated: true,
            ..instance(1.0)
        };
        let plan = plan_of(vec![
            (AssetRef::Id(1), instance(1.0)),
            (AssetRef::Id(1), pixelated),
            (AssetRef::Id(1), pixelated),
        ]);
        let images = HashMap::from([(AssetRef::Id(1), image(255))]);

        let decor = Decor::assemble(&plan, &images, &drawn(), &FastMap::default());

        let flags: Vec<(bool, usize)> = decor
            .groups
            .iter()
            .map(|group| (group.pixelated, group.opaque.len()))
            .collect();
        assert_eq!(flags, vec![(false, 1), (true, 2)]);
    }

    // A part whose real mesh has landed since the plan was made no longer
    // draws the box these faces were projected onto, so they are dropped
    // rather than left hanging in the air where it was.
    // A part's faces are swapped where its old ones stood, however many
    // there were and are, which is what the plan did when it read the whole
    // list for every part that moved: the same list, for any run of edits.
    #[test]
    fn a_parts_faces_are_replaced_where_they_stood() {
        fn naive(list: &mut Vec<(Ref, u64)>, part: Ref, faces: &[u64]) {
            let at = (list.iter().position(|(p, _)| *p == part)).unwrap_or(list.len());
            list.retain(|(p, _)| *p != part);
            list.splice(at..at, faces.iter().map(|&id| (part, id)));
        }
        let mut plan = Plan::default();
        let mut expected: Vec<(Ref, u64)> = Vec::new();
        let mut seed = 7u64;
        let mut next = |below: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % below
        };
        for step in 0..600u64 {
            let part = Ref::new(1 + next(12) as u32);
            let ids: Vec<u64> = (0..next(4)).map(|i| step * 10 + i).collect();
            naive(&mut expected, part, &ids);
            let faces = (ids.iter())
                .map(|&id| (AssetRef::Id(id), instance(1.0)))
                .collect();
            plan.replace_faces(part, faces);
            let listed: Vec<(Ref, u64)> = (plan.faces.iter())
                .map(|planned| match planned.reference {
                    AssetRef::Id(id) => (planned.part, id),
                    _ => unreachable!(),
                })
                .collect();
            assert_eq!(listed, expected);
            for part in (1..=12).map(Ref::new) {
                let own: Vec<_> = (plan.faces.iter())
                    .filter(|planned| planned.part == part)
                    .collect();
                assert_eq!(plan.faces.of(part).iter().collect::<Vec<_>>(), own);
            }
        }
    }

    #[test]
    fn a_face_on_a_part_that_stopped_drawing_is_dropped() {
        let plan = plan_of(vec![(AssetRef::Id(1), instance(1.0))]);
        let images = HashMap::from([(AssetRef::Id(1), image(255))]);

        let decor = Decor::assemble(&plan, &images, &FastMap::default(), &FastMap::default());

        assert!(decor.groups.is_empty());
    }

    // A part drawing a real mesh keeps its faces, projected onto the mesh.
    #[test]
    fn a_face_on_a_part_drawing_a_mesh_lands_on_the_mesh() {
        let plan = plan_of(vec![(AssetRef::Id(1), instance(1.0))]);
        let images = HashMap::from([(AssetRef::Id(1), image(255))]);
        let mesh = MeshFace {
            key: 7,
            to_unit: Mat4::from_scale(Vec3::splat(0.5)),
        };

        let decor = Decor::assemble(
            &plan,
            &images,
            &FastMap::default(),
            &FastMap::from_iter([(part(), mesh)]),
        );

        assert_eq!(decor.groups[0].opaque[0].mesh, Some(mesh));
    }

    #[test]
    fn a_translucent_instance_or_image_moves_the_whole_draw_to_the_blended_pass() {
        let plan = plan_of(vec![
            (AssetRef::Id(1), instance(0.5)),
            (AssetRef::Id(1), instance(1.0)),
            (AssetRef::Id(2), instance(1.0)),
        ]);
        let images = HashMap::from([(AssetRef::Id(1), image(255)), (AssetRef::Id(2), image(128))]);

        let decor = Decor::assemble(&plan, &images, &drawn(), &FastMap::default());

        assert_eq!(decor.groups[0].blended.len(), 1);
        assert_eq!(decor.groups[0].opaque.len(), 1);
        // The image itself has transparent pixels, so even a fully opaque
        // instance of it has to be blended.
        assert_eq!(decor.groups[1].blended.len(), 1);
        assert!(decor.groups[1].opaque.is_empty());
    }

    #[test]
    fn an_instance_whose_image_never_downloaded_is_left_unpainted() {
        let plan = plan_of(vec![(AssetRef::Id(1), instance(1.0))]);

        let decor = Decor::assemble(&plan, &HashMap::new(), &drawn(), &FastMap::default());

        assert!(decor.groups.is_empty());
    }

    /// Moving a part's planned faces lands them where reading them again
    /// for the part's new place would: a projection is measured in the
    /// part's own box, so only where it stands changes.
    #[test]
    fn faces_moved_with_their_part_match_faces_read_again() {
        let mut dom = rbx_dom::WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let wall = dom.new_instance("Part", "Wall", Some(workspace));
        let other = dom.new_instance("Part", "Other", Some(workspace));
        for (class, parent) in [("Decal", wall), ("Texture", wall), ("Decal", other)] {
            let made = dom.new_instance(class, class, Some(parent));
            let image = rbx_dom::Variant::String("rbxassetid://9".into());
            dom.set_property(made, "Texture", image).unwrap();
        }
        let database = rbx_reflection::ReflectionDatabase::embedded();
        let size = Vec3::new(8.0, 4.0, 1.0);
        let placed = |model: Mat4| Placement {
            kind: ShapeKind::Box,
            model: model * Mat4::from_scale(size),
            size,
        };
        let from = placed(Mat4::IDENTITY);
        let to = placed(Mat4::from_rotation_y(0.7) * Mat4::from_translation(Vec3::X * 5.0));
        let mut plan = Plan::default();
        for part in [wall, other] {
            plan.replace_faces(part, crate::textures::faces(&dom, &database, part, &from));
        }

        let moved = plan.move_faces(wall, to.model);

        assert_eq!(moved, crate::textures::faces(&dom, &database, wall, &to));
        let listed: Vec<_> = (plan.faces.iter())
            .map(|planned| (planned.reference.clone(), planned.face))
            .collect();
        let expected = [
            crate::textures::faces(&dom, &database, wall, &to),
            crate::textures::faces(&dom, &database, other, &from),
        ]
        .concat();
        assert_eq!(listed, expected);
        assert!(plan.move_faces(Ref::new(99), to.model).is_empty());
    }
}
