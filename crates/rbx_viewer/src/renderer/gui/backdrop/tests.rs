//! The blur against Studio's own pixels, and the texel arithmetic behind it.

use std::collections::HashMap;

use super::*;
use crate::renderer::gui::paint::tests::read_back;
use crate::renderer::gui::paint::Painter;
use crate::renderer::gui::pipeline;
use crate::renderer::gui::text::Typesetter;
use crate::renderer::texture;
use crate::scene::{GuiBlur, GuiElement, GuiRect};

/// Studio 0.750's green channel across the edge of a white block on black
/// under a frame with a `UIBlur` of each strength, as (pixels from the edge,
/// value); the edge sits on a multiple of 4 from the screen's left.
const STUDIO: [&[(i32, u8)]; 3] = [
    &[
        (-12, 252),
        (-10, 248),
        (-8, 238),
        (-6, 221),
        (-4, 193),
        (-2, 158),
        (-1, 138),
        (0, 117),
        (1, 97),
        (2, 79),
        (4, 47),
        (6, 24),
        (8, 11),
        (10, 4),
        (12, 1),
    ],
    &[
        (-26, 254),
        (-20, 249),
        (-14, 233),
        (-8, 197),
        (-5, 172),
        (-2, 143),
        (1, 112),
        (4, 83),
        (7, 58),
        (10, 37),
        (16, 13),
        (22, 3),
        (28, 0),
    ],
    &[
        (-56, 254),
        (-44, 251),
        (-32, 240),
        (-20, 213),
        (-8, 165),
        (-2, 136),
        (4, 106),
        (10, 78),
        (22, 34),
        (34, 12),
        (46, 4),
        (58, 1),
    ],
];

fn frame(x: f32, width: f32, height: f32) -> GuiElement {
    GuiElement {
        referent: rbx_dom::Ref::new(0),
        editable: Default::default(),
        rect: GuiRect {
            x,
            y: 0.0,
            width,
            height,
        },
        clip: None,
        rotation: 0.0,
        background: [1.0; 3],
        background_alpha: 1.0,
        border: None,
        image: None,
        border_inset: 0.0,
        z_index: 1,
        corner_radii: [0.0; 4],
        strokes: Vec::new(),
        shadows: Vec::new(),
        blur: None,
        gradient: None,
        text: None,
        viewport: None,
        group: None,
        scroll: None,
        particles: Vec::new(),
    }
}

/// The middle row of a white block left of `edge` on black, under a
/// see-through frame blurring all of it at `strength`.
fn blurred_row(strength: usize, edge: u32, size: (u32, u32)) -> Option<Vec<u8>> {
    let (device, queue) = crate::gpu::for_tests()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let viewport_layout = pipeline::viewport_layout(&device);
    let image_layout = texture::layout(&device);
    let mut painter = Painter::new(&device, &queue, format, &viewport_layout, &image_layout)
        .with_backdrops(Blurs::new(&device, format, &image_layout));
    let (width, height) = (size.0 as f32, size.1 as f32);
    let block = frame(0.0, edge as f32, height);
    let blur = GuiElement {
        background_alpha: 0.0,
        blur: Some(GuiBlur {
            strength,
            color: [1.0; 3],
            alpha: 1.0,
            gradient: None,
        }),
        ..frame(0.0, width, height)
    };
    painter.prepare(
        &device,
        &queue,
        &[block, blur],
        &HashMap::new(),
        size,
        &mut Typesetter::new(),
    );
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[pipeline::encoded(format)],
    });
    let white = texture::Uploaded::color(
        &device,
        &queue,
        &crate::assets::Image {
            width: 1,
            height: 1,
            pixels: vec![255; 4],
        },
    );
    let sampler = texture::sampler(&device, wgpu::AddressMode::Repeat, 1);
    let groups = [white.bind(&device, &image_layout, &sampler, 1)];
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    painter.draw_over(
        &device,
        &mut encoder,
        &target,
        wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        &groups,
        crate::renderer::gui::paint::Mapping::stretch(size, size),
    );
    let pixels = read_back(&device, &queue, encoder, &target, size);
    let row = (size.1 / 2 * size.0) as usize * 4;
    Some(
        (0..size.0 as usize)
            .map(|x| pixels[row + x * 4 + 1])
            .collect(),
    )
}

#[test]
fn each_strength_blurs_an_edge_the_way_studio_does() {
    const EDGE: u32 = 128;
    for (strength, studio) in STUDIO.iter().enumerate() {
        let Some(row) = blurred_row(strength, EDGE, (256, 16)) else {
            return;
        };
        for &(offset, expected) in *studio {
            let ours = row[(EDGE as i32 + offset) as usize];
            assert!(
                ours.abs_diff(expected) <= 3,
                "strength {strength}, {offset} px from the edge: {ours}, Studio {expected}; row {:?}",
                row.iter().step_by(8).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn reduced_areas_cover_every_pixel_they_stand_for() {
    let region = Scissor {
        x: 5,
        y: 6,
        width: 10,
        height: 3,
    };
    let area = Area::reduced(region, 4);
    assert_eq!((area.x0, area.y0, area.x1, area.y1), (1, 1, 4, 3));
    let back = area.scaled(4);
    assert!(back.x0 <= 5 && back.x1 >= 15 && back.y0 <= 6 && back.y1 >= 9);
}

#[test]
fn grown_areas_stop_at_the_texture() {
    let area = Area {
        x0: 2,
        y0: 0,
        x1: 10,
        y1: 4,
    }
    .grown(RADIUS)
    .within((20, 8));
    assert_eq!((area.x0, area.y0, area.x1, area.y1), (0, 0, 20, 8));
    assert!(Area {
        x0: 30,
        y0: 0,
        x1: 40,
        y1: 4
    }
    .within((20, 8))
    .is_empty());
}
