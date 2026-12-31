use super::*;
use rbx_assets::{AssetCache, MemoryFetcher, NativeContent};
use rbx_dom::{CFrameData, Content, UDim, UDim2, Variant, Vector2Data, Vector3Data};

fn udim2(xs: f32, xo: i32, ys: f32, yo: i32) -> Variant {
    Variant::UDim2(UDim2 {
        x: UDim {
            scale: xs,
            offset: xo,
        },
        y: UDim {
            scale: ys,
            offset: yo,
        },
    })
}

/// One button too small to tap and hanging off the right edge, one
/// fine button, and nothing else: the check names the first only.
#[test]
fn a_small_button_off_the_edge_is_reported() {
    let mut dom = WeakDom::new();
    let gui = dom.new_instance("StarterGui", "StarterGui", None);
    let screen = dom.new_instance("ScreenGui", "Hud", Some(gui));
    let bad = dom.new_instance("TextButton", "Tiny", Some(screen));
    let _ = dom.set_property(bad, "Position", udim2(1.0, -10, 0.5, 0));
    let _ = dom.set_property(bad, "Size", udim2(0.0, 30, 0.0, 30));
    let good = dom.new_instance("TextButton", "Play", Some(screen));
    let _ = dom.set_property(good, "Position", udim2(0.5, -100, 0.5, -30));
    let _ = dom.set_property(good, "Size", udim2(0.0, 200, 0.0, 60));
    let _ = dom.set_property(good, "TextSize", Variant::Float32(28.0));
    let step = begin(&dom, None, false).expect("a screen to check");
    let outcome = step
        .recv_timeout(std::time::Duration::from_secs(120))
        .expect("ui_check to finish")
        .expect("ui_check to succeed");
    let text = format!("{:?}", outcome[0]);
    assert!(text.contains("Hud.Tiny: off_screen"), "{text}");
    assert!(text.contains("Hud.Tiny: small_tap_target"), "{text}");
    assert!(!text.contains("Hud.Play: off_screen"), "{text}");
    assert!(!text.contains("Hud.Play: small_tap_target"), "{text}");
    assert_eq!(outcome.len(), 2, "text and the contact sheet");
}

/// Enough sign-sized `SurfaceGui`s in the world to outgrow a 12 GB GPU
/// had the viewer baked them, and `screen=Hud` checked twice in a row
/// on the one shared device: both answer with the contact sheet.
#[test]
fn a_world_full_of_surface_guis_does_not_starve_the_canvas() {
    let mut dom = WeakDom::new();
    let gui = dom.new_instance("StarterGui", "StarterGui", None);
    let screen = dom.new_instance("ScreenGui", "Hud", Some(gui));
    let button = dom.new_instance("TextButton", "Play", Some(screen));
    let _ = dom.set_property(button, "Size", udim2(0.0, 200, 0.0, 60));
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    for _ in 0..800 {
        let part = dom.new_instance("Part", "Sign", Some(workspace));
        let at = CFrameData {
            position: Vector3Data {
                x: 4.0,
                y: 4.0,
                z: 4.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        let _ = dom.set_property(part, "CFrame", Variant::CFrame(at));
        let _ = dom.set_property(part, "size", Variant::Vector3(at.position));
        let sign = dom.new_instance("SurfaceGui", "Sign", Some(part));
        let _ = dom.set_property(sign, "SizingMode", Variant::Enum(0));
        let _ = dom.set_property(
            sign,
            "CanvasSize",
            Variant::Vector2(Vector2Data {
                x: 2048.0,
                y: 2048.0,
            }),
        );
        let label = dom.new_instance("TextLabel", "Text", Some(sign));
        let _ = dom.set_property(label, "Size", udim2(1.0, 0, 1.0, 0));
    }
    for _ in 0..2 {
        let outcome = begin(&dom, Some("Hud".into()), false)
            .expect("a screen to check")
            .recv_timeout(std::time::Duration::from_secs(300))
            .expect("ui_check to finish")
            .expect("ui_check to succeed");
        assert_eq!(outcome.len(), 2, "text and the contact sheet");
    }
}

#[test]
fn no_screen_is_an_error() {
    let mut dom = WeakDom::new();
    dom.new_instance("StarterGui", "StarterGui", None);
    assert!(begin(&dom, None, false).is_err());
    assert!(begin(&dom, Some("Missing".into()), false).is_err());
}

fn content(uri: &str) -> Variant {
    Variant::Content(Content::Uri(uri.into()))
}

/// The default sky and the picture of an `ImageLabel` that has none yet.
const SHIPPED: [&str; 9] = [
    "sky/moon.jpg",
    "sky/sun.jpg",
    "sky/sky512_bk.tex",
    "sky/sky512_dn.tex",
    "sky/sky512_ft.tex",
    "sky/sky512_lf.tex",
    "sky/sky512_rt.tex",
    "sky/sky512_up.tex",
    "textures/ui/GuiImagePlaceholder.png",
];

/// A resolver over `fetcher` and a cache of the test's own, so nothing
/// reaches the real asset cache or the network.
fn resolver(fetcher: MemoryFetcher) -> (AssetResolver, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "rbx-ui-check-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let cache = AssetCache::new(Some(dir.clone())).expect("a cache");
    // What every place asks Roblox's content packages for by itself: with the
    // cache empty they are tens of MiB, minutes away on a slow connection.
    for path in SHIPPED {
        cache.put_native(path, &png([128, 128, 128])).expect("kept");
    }
    let native = NativeContent::new(dir.join("packages"));
    (AssetResolver::new(cache, Box::new(fetcher), native), dir)
}

fn png(rgb: [u8; 3]) -> Vec<u8> {
    let image = RgbaImage::from_pixel(8, 8, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encodes");
    bytes.into_inner()
}

/// A 4x4 stud square facing +Z, both windings, in the ASCII mesh format.
fn square() -> Vec<u8> {
    let corners = [[-2, -2], [2, -2], [2, 2], [-2, 2]];
    let vertex =
        |[x, y]: [i32; 2]| format!("[{x},{y},0][0,0,1][{},{},0]", (x + 2) / 4, (y + 2) / 4);
    let mut faces = String::new();
    for [a, b, c] in [[0, 1, 2], [0, 2, 3], [2, 1, 0], [3, 2, 0]] {
        for i in [a, b, c] {
            faces.push_str(&vertex(corners[i]));
        }
    }
    format!("version 1.01\n4\n{faces}").into_bytes()
}

/// A screen with a `ViewportFrame` looking at a blue-textured file mesh
/// and an `ImageLabel` showing a green `rbxassetid` image, both served by
/// a `MemoryFetcher`: drawn, each shows its asset rather than a blank box.
#[test]
fn viewport_frames_and_uploaded_images_draw_their_assets() {
    let fetcher = MemoryFetcher::new();
    fetcher.insert(11, square());
    fetcher.insert(12, png([0, 0, 255]));
    fetcher.insert(13, png([0, 255, 0]));
    let (assets, dir) = resolver(fetcher);

    let mut dom = WeakDom::new();
    let gui = dom.new_instance("StarterGui", "StarterGui", None);
    let screen = dom.new_instance("ScreenGui", "Hud", Some(gui));
    let frame = dom.new_instance("ViewportFrame", "Preview", Some(screen));
    let _ = dom.set_property(frame, "Position", udim2(0.0, 20, 0.0, 20));
    let _ = dom.set_property(frame, "Size", udim2(0.0, 200, 0.0, 200));
    let camera = dom.new_instance("Camera", "Camera", Some(frame));
    let eye = CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 8.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    let _ = dom.set_property(camera, "CFrame", Variant::CFrame(eye));
    let _ = dom.set_property(frame, "CurrentCamera", Variant::Ref(camera));
    let part = dom.new_instance("Part", "Crate", Some(frame));
    let _ = dom.set_property(part, "Material", Variant::Enum(272));
    let at = CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        ..eye
    };
    let _ = dom.set_property(part, "CFrame", Variant::CFrame(at));
    let size = Vector3Data {
        x: 4.0,
        y: 4.0,
        z: 1.0,
    };
    let _ = dom.set_property(part, "size", Variant::Vector3(size));
    let mesh = dom.new_instance("SpecialMesh", "Mesh", Some(part));
    let _ = dom.set_property(mesh, "MeshType", Variant::Enum(5));
    let _ = dom.set_property(mesh, "MeshId", content("rbxassetid://11"));
    let _ = dom.set_property(mesh, "TextureId", content("rbxassetid://12"));
    let icon = dom.new_instance("ImageLabel", "Icon", Some(screen));
    let _ = dom.set_property(icon, "Position", udim2(0.0, 260, 0.0, 20));
    let _ = dom.set_property(icon, "Size", udim2(0.0, 100, 0.0, 100));
    let _ = dom.set_property(icon, "Image", content("rbxassetid://13"));

    let mut viewer = viewer(&dom, Some(assets)).expect("a viewer");
    if let Some(why) = viewer.unavailable() {
        println!("skipped: no GPU to render with ({})", why.reason);
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let landed = (0..6).any(|_| settle(&mut viewer, &[screen]) == Ok(0));
    assert!(
        landed,
        "every asset lands: {:?} didn't",
        viewer.assets_awaited()
    );
    let (cells, _) = draw(&mut viewer, &dom, &[screen]).expect("draws");
    let _ = std::fs::remove_dir_all(&dir);
    // The tablet: the phone lays the screen out clear of its notch.
    let tablet = &cells[1];
    let count = |x0: u32, y0: u32, size: u32, is: &dyn Fn(&image::Rgba<u8>) -> bool| {
        (y0..y0 + size)
            .flat_map(|y| (x0..x0 + size).map(move |x| (x, y)))
            .filter(|&(x, y)| is(tablet.get_pixel(x, y)))
            .count()
    };
    let blue = count(20, 20, 200, &|p| p[2] > 120 && p[0] < 60 && p[1] < 60);
    assert!(
        blue > 1000,
        "the mesh draws with its texture: {blue} blue pixels"
    );
    let green = count(260, 20, 100, &|p| p[1] > 200 && p[0] < 60 && p[2] < 60);
    assert!(green > 9000, "the image draws: {green} green pixels");
}

/// Two devices a row, each at its own size up to 1568 px: a phone and a
/// tablet over two 1920x1080 screens scaled to 1568x882.
#[test]
fn the_sheet_puts_two_devices_a_row_at_their_own_size() {
    let cells: Vec<RgbaImage> = [(844, 390), (1024, 768), (1568, 882), (1568, 882)]
        .into_iter()
        .map(|(w, h)| RgbaImage::new(w, h))
        .collect();
    assert_eq!(
        sheet(&cells).dimensions(),
        (GAP + 1568 + GAP + 1568 + GAP, GAP + 768 + GAP + 882 + GAP)
    );
    assert!(fits(3160, 1674, 1_000_000));
    assert!(!fits(3160, 8001, 1_000_000), "too tall");
    assert!(!fits(3160, 1674, 4_000_000), "over 5 MB once in base64");
}

/// One screen answers one sheet by default, four device images with
/// `per_device`, the desktop one at 1568x882.
#[test]
fn per_device_answers_an_image_per_device() {
    let mut dom = WeakDom::new();
    let gui = dom.new_instance("StarterGui", "StarterGui", None);
    let screen = dom.new_instance("ScreenGui", "Hud", Some(gui));
    let button = dom.new_instance("TextButton", "Play", Some(screen));
    let _ = dom.set_property(button, "Size", udim2(0.0, 200, 0.0, 60));
    let answer = |per_device| {
        let (assets, dir) = resolver(MemoryFetcher::new());
        let outcome = run(&dom, &[screen], per_device, Some(assets)).expect("ui_check to succeed");
        let _ = std::fs::remove_dir_all(dir);
        outcome
    };
    let size = |content: &serde_json::Value| {
        use base64::Engine;
        let data = content["data"].as_str().expect("an image");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .expect("base64");
        image::load_from_memory(&bytes)
            .expect("a JPEG")
            .to_rgb8()
            .dimensions()
    };
    let sheet = answer(false);
    assert_eq!(sheet.len(), 2, "text and the contact sheet");
    assert_eq!(size(&sheet[1]), (3160, 1674));
    let devices = answer(true);
    assert_eq!(devices.len(), 5, "text and four devices");
    assert_eq!(size(&devices[1]), (844, 390));
    assert_eq!(size(&devices[3]), (1568, 882));
}
