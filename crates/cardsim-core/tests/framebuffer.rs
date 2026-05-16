//! Framebuffer color conversions and rect clipping.
//!
//! Pixels are stored in 16-bit RGB565 internally. The `copy_to_*` methods
//! expand to 24-bit RGB (PNG), 32-bit RGBA (canvas), and 32-bit 0RGB
//! (minifb) respectively, all using the same channel-replication math:
//! `r8 = (r5 << 3) | (r5 >> 2)`. These tests pin that math down so future
//! refactors of one converter don't drift from the others.

use cardputer_hal::{Color, DISPLAY_HEIGHT, DISPLAY_WIDTH};
use cardsim_core::{Framebuffer, FB_PIXELS};

#[test]
fn fill_black_zeros_every_byte() {
    let mut fb = Framebuffer::new();
    fb.fill(Color::BLACK);

    let mut rgb8 = vec![0xAAu8; FB_PIXELS * 3];
    fb.copy_to_rgb8(&mut rgb8);
    assert!(rgb8.iter().all(|&b| b == 0));
}

#[test]
fn fill_white_saturates_every_channel() {
    let mut fb = Framebuffer::new();
    fb.fill(Color::WHITE);

    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    fb.copy_to_rgb8(&mut rgb8);
    assert!(rgb8.iter().all(|&b| b == 0xFF));

    let mut rgba8 = vec![0u8; FB_PIXELS * 4];
    fb.copy_to_rgba8(&mut rgba8);
    // Every quad should be 0xFFFFFFFF.
    for chunk in rgba8.chunks_exact(4) {
        assert_eq!(chunk, &[0xFF, 0xFF, 0xFF, 0xFF]);
    }
}

#[test]
fn rgba8_alpha_is_always_opaque() {
    let mut fb = Framebuffer::new();
    fb.fill(Color::rgb(33, 66, 99));

    let mut rgba8 = vec![0u8; FB_PIXELS * 4];
    fb.copy_to_rgba8(&mut rgba8);
    for chunk in rgba8.chunks_exact(4) {
        assert_eq!(chunk[3], 0xFF, "alpha must be opaque");
    }
}

#[test]
fn argb_format_packs_rgb_into_lower_24_bits() {
    let mut fb = Framebuffer::new();
    fb.fill(Color::RED);

    let mut argb = vec![0u32; FB_PIXELS];
    fb.copy_to_argb(&mut argb);
    // Pure red after 565 round-trip is 0xFF0000.
    assert!(argb.iter().all(|&p| p == 0x00FF_0000));
}

#[test]
fn all_three_converters_agree_on_the_expansion_math() {
    // Pick a color whose channels each survive 565 round-trip identically,
    // then verify rgb8 / rgba8 / argb expand it the same way.
    let mut fb = Framebuffer::new();
    let color = Color::rgb(248, 252, 248); // 5/6/5 boundary values
    fb.fill(color);

    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    fb.copy_to_rgb8(&mut rgb8);
    let (r, g, b) = (rgb8[0], rgb8[1], rgb8[2]);

    let mut rgba8 = vec![0u8; FB_PIXELS * 4];
    fb.copy_to_rgba8(&mut rgba8);
    assert_eq!(&rgba8[..3], &[r, g, b]);
    assert_eq!(rgba8[3], 0xFF);

    let mut argb = vec![0u32; FB_PIXELS];
    fb.copy_to_argb(&mut argb);
    assert_eq!(argb[0], ((r as u32) << 16) | ((g as u32) << 8) | (b as u32));
}

#[test]
fn set_pixel_is_bounds_checked_silently() {
    let mut fb = Framebuffer::new();
    // Out-of-range coordinates should not panic.
    fb.set_pixel(-1, 0, 0xFFFF);
    fb.set_pixel(0, -1, 0xFFFF);
    fb.set_pixel(DISPLAY_WIDTH as i32, 0, 0xFFFF);
    fb.set_pixel(0, DISPLAY_HEIGHT as i32, 0xFFFF);

    // None of those writes should have landed in pixel 0.
    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    fb.copy_to_rgb8(&mut rgb8);
    assert_eq!(&rgb8[..3], &[0, 0, 0]);

    // An in-range write does land.
    fb.set_pixel(0, 0, 0xFFFF);
    fb.copy_to_rgb8(&mut rgb8);
    assert_eq!(&rgb8[..3], &[0xFF, 0xFF, 0xFF]);
}

#[test]
fn fill_rect_clips_to_display_bounds() {
    let mut fb = Framebuffer::new();
    // Start inside, extend past the right edge.
    fb.fill_rect((DISPLAY_WIDTH - 5) as i32, 0, 50, 1, Color::WHITE);

    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    fb.copy_to_rgb8(&mut rgb8);
    // Pixel at (W-5, 0) should be white; pixel just past the right edge
    // wraps to (0, 1) in linear storage and must remain black.
    let row0_end = (DISPLAY_WIDTH as usize) * 3;
    // First 5 pixels of row 0 still black.
    assert_eq!(&rgb8[..15], &[0u8; 15]);
    // Last 5 pixels of row 0 white (240×135, last 5*3=15 bytes).
    assert_eq!(&rgb8[row0_end - 15..row0_end], &[0xFFu8; 15]);
    // Row 1 first 3 bytes still black — clip worked, no wrap-around.
    assert_eq!(&rgb8[row0_end..row0_end + 3], &[0, 0, 0]);
}

#[test]
fn fill_rect_with_negative_origin_clips_to_top_left() {
    let mut fb = Framebuffer::new();
    fb.fill_rect(-10, -10, 20, 20, Color::WHITE);

    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    fb.copy_to_rgb8(&mut rgb8);
    // The 10x10 region of clipped-in coverage starts at (0, 0).
    for y in 0..10 {
        for x in 0..10 {
            let i = (y * DISPLAY_WIDTH as usize + x) * 3;
            assert_eq!(&rgb8[i..i + 3], &[0xFF, 0xFF, 0xFF], "({x},{y}) not white");
        }
    }
}
