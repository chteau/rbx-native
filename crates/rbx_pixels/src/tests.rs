use super::*;

#[test]
fn swapping_twice_is_the_identity() {
    let mut pixels = vec![1, 2, 3, 255, 4, 5, 6, 128];
    swap_red_blue(&mut pixels);
    assert_eq!(pixels, [3, 2, 1, 255, 6, 5, 4, 128]);
    swap_red_blue(&mut pixels);
    assert_eq!(pixels, [1, 2, 3, 255, 4, 5, 6, 128]);
}

#[test]
fn a_flat_frame_stays_flat_and_shrinks_by_the_step() {
    let bytes = [10u8, 20, 30, 255].repeat(64 * 32);
    let out = blur_pixels(&bytes, 64, 32).unwrap();
    assert_eq!(shrunk(64, 32), (8, 4));
    assert_eq!(out.len(), 8 * 4 * 4);
    assert!(out.chunks(4).all(|p| p == [10, 20, 30, 255]));
}

#[test]
fn a_short_buffer_is_refused() {
    assert!(blur_pixels(&[0; 8], 4, 4).is_none());
}

#[test]
fn unblending_recovers_coverage_and_straight_colour() {
    // Clear, opaque red, and red at half coverage.
    let mut black = vec![0, 0, 0, 255, 200, 0, 0, 255, 100, 0, 0, 255];
    let white = [255, 255, 255, 255, 200, 0, 0, 255, 228, 128, 128, 255];
    unblend(&mut black, &white);
    assert_eq!(black, [0, 0, 0, 0, 200, 0, 0, 255, 200, 0, 0, 127]);
}

#[test]
fn the_matte_recovers_coverage_and_straight_colour() {
    // Clear, opaque red, and red at half coverage.
    let black = [0, 0, 0, 255, 200, 0, 0, 255, 100, 0, 0, 255];
    let white = [255, 255, 255, 255, 200, 0, 0, 255, 228, 128, 128, 255];
    assert_eq!(
        matte(&black, &white),
        [0, 0, 0, 0, 200, 0, 0, 255, 201, 0, 0, 127]
    );
}

#[test]
fn premultiplied_pixels_go_over_the_ground() {
    let mut under = [100, 100, 100, 255, 100, 100, 100, 255, 100, 100, 100, 255];
    // Opaque, fully transparent, and half-covered premultiplied white.
    let top = [10, 20, 30, 255, 0, 0, 0, 0, 128, 128, 128, 128];
    over(&mut under, &top);
    assert_eq!(&under[..4], &[10, 20, 30, 255]);
    assert_eq!(&under[4..8], &[100, 100, 100, 255]);
    assert_eq!(&under[8..], &[178, 178, 178, 255]);
}

#[test]
fn blurring_a_flat_image_keeps_it_flat() {
    let image = RgbaImage::from_pixel(16, 16, image::Rgba([40, 80, 120, 255]));
    let blurred = blur(&image, 3.0);
    assert_eq!(blurred.dimensions(), (16, 16));
    assert!(blurred.pixels().all(|p| p.0 == [40, 80, 120, 255]));
}
