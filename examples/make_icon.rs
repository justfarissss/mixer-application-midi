//! Generates the Mixer Application MIDI (MAM) icon:
//!   assets/icon.png  (256×256, used at runtime for the window and tray icon)
//!   assets/icon.ico  (16/24/32/48/64/128/256, embedded as the Windows exe icon)
//!
//! Run with:  cargo run --release --example make_icon
//!
//! The icon is drawn analytically (signed distance fields with 1 px antialiasing)
//! at 512×512 and downsampled, so the small tray sizes stay crisp.

use image::{ImageEncoder, Rgba, RgbaImage};
use std::fs::File;
use std::io::Write;
use std::path::Path;

const RENDER: u32 = 512;

fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

fn sd_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let dx = (px - cx).abs() - (hx - r);
    let dy = (py - cy).abs() - (hy - r);
    let ax = dx.max(0.0);
    let ay = dy.max(0.0);
    let outside = (ax * ax + ay * ay).sqrt();
    let inside = dx.max(dy).min(0.0);
    outside + inside - r
}

fn blend(dst: &mut Rgba<u8>, color: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    if out_a <= 0.0 {
        dst[0] = 0;
        dst[1] = 0;
        dst[2] = 0;
        dst[3] = 0;
        return;
    }
    for i in 0..3 {
        let d = dst[i] as f32;
        let v = (color[i] * a + d * da * (1.0 - a)) / out_a;
        dst[i] = v.round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn render() -> RgbaImage {
    let n = RENDER as usize;
    let mut img = RgbaImage::from_pixel(RENDER, RENDER, Rgba([0, 0, 0, 0]));
    let s = RENDER as f32 / 512.0; // scale factor for coordinates below (512-space)

    // Tile
    let tile_cx = 256.0 * s;
    let tile_cy = 256.0 * s;
    let tile_h = 232.0 * s;
    let tile_r = 104.0 * s;

    let top: [f32; 3] = [48.0, 36.0, 76.0]; // #30244C
    let bottom: [f32; 3] = [20.0, 16.0, 30.0]; // #14101E

    // Tracks (behind knobs)
    let track_xs = [152.0f32, 256.0, 360.0];
    let track_top = 120.0 * s;
    let track_bottom = 392.0 * s;
    let track_cy = (track_top + track_bottom) / 2.0;
    let track_hy = (track_bottom - track_top) / 2.0;
    let track_hw = 10.0 * s;
    let track_color = [96.0, 80.0, 140.0]; // muted purple

    // Knobs: (x, y, color)
    let knobs: [(f32, f32, [f32; 3]); 3] = [
        (152.0, 192.0, [251.0, 191.0, 36.0]),  // yellow  #FBBF24
        (256.0, 344.0, [244.0, 241.0, 252.0]), // white   #F4F1FC
        (360.0, 248.0, [52.0, 211.0, 153.0]),  // green   #34D399
    ];
    let knob_hw = 54.0 * s;
    let knob_hh = 34.0 * s;
    let knob_r = 26.0 * s;

    for y in 0..n {
        for x in 0..n {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let mut dst = Rgba([0, 0, 0, 0]);

            // Tile background with vertical gradient
            let d_tile = sd_rounded_rect(px, py, tile_cx, tile_cy, tile_h, tile_h, tile_r);
            let cov_tile = coverage(d_tile);
            if cov_tile > 0.0 {
                let t = ((py - (tile_cy - tile_h)) / (2.0 * tile_h)).clamp(0.0, 1.0);
                let col = [
                    top[0] + (bottom[0] - top[0]) * t,
                    top[1] + (bottom[1] - top[1]) * t,
                    top[2] + (bottom[2] - top[2]) * t,
                ];
                blend(&mut dst, col, cov_tile);
            }
            if cov_tile <= 0.0 {
                img.put_pixel(x as u32, y as u32, dst);
                continue;
            }

            // Subtle inner border (1.5 px)
            let d_border = (d_tile + 3.0 * s).abs() - 1.6 * s;
            let cov_border = coverage(d_border) * cov_tile;
            if cov_border > 0.0 {
                blend(&mut dst, [255.0, 255.0, 255.0], cov_border * 0.10);
            }

            // Tracks
            for tx in track_xs {
                let d = sd_rounded_rect(px, py, tx * s, track_cy, track_hw, track_hy, track_hw);
                let cov = coverage(d);
                if cov > 0.0 {
                    blend(&mut dst, track_color, cov * 0.95);
                }
            }

            // Knob shadows
            for (kx, ky, _) in knobs {
                let d = sd_rounded_rect(px, py, kx * s, ky * s + 6.0 * s, knob_hw + 2.0 * s, knob_hh + 2.0 * s, knob_r);
                let cov = coverage(d);
                if cov > 0.0 {
                    blend(&mut dst, [0.0, 0.0, 0.0], cov * 0.22);
                }
            }

            // Knobs
            for (kx, ky, color) in knobs {
                let d = sd_rounded_rect(px, py, kx * s, ky * s, knob_hw, knob_hh, knob_r);
                let cov = coverage(d);
                if cov > 0.0 {
                    blend(&mut dst, color, cov);
                }
                // Cap highlight line
                let d_hl = sd_rounded_rect(px, py, kx * s, ky * s, 22.0 * s, 3.0 * s, 3.0 * s);
                let cov_hl = coverage(d_hl) * cov;
                if cov_hl > 0.0 {
                    let is_white = color[0] > 230.0 && color[1] > 230.0 && color[2] > 230.0;
                    if is_white {
                        blend(&mut dst, [0.0, 0.0, 0.0], cov_hl * 0.10);
                    } else {
                        blend(&mut dst, [255.0, 255.0, 255.0], cov_hl * 0.45);
                    }
                }
            }

            img.put_pixel(x as u32, y as u32, dst);
        }
    }
    img
}

fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    encoder.write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8).unwrap();
    out
}

fn encode_bmp(img: &RgbaImage) -> Vec<u8> {
    let w = img.width();
    let h = img.height();
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(w as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((h as i32) * 2).to_le_bytes()); // biHeight (xor + and mask)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&0u32.to_le_bytes()); // biSizeImage
    out.extend_from_slice(&[0u8; 16]); // rest of BITMAPINFOHEADER
    for y in (0..h).rev() {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            out.push(p[2]);
            out.push(p[1]);
            out.push(p[0]);
            out.push(p[3]);
        }
    }
    // AND mask: 1 bit per pixel, rows padded to 32 bits (all zero – alpha is used).
    let row_bytes = (((w as usize) + 31) / 32) * 4;
    out.extend(std::iter::repeat(0u8).take(row_bytes * h as usize));
    out
}

fn write_ico(path: &Path, frames: &[(u32, RgbaImage)]) {
    let mut blobs: Vec<(u32, Vec<u8>)> = Vec::new();
    for (size, img) in frames {
        let blob = if *size >= 128 { encode_png(img) } else { encode_bmp(img) };
        blobs.push((*size, blob));
    }
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(blobs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * blobs.len() as u32;
    for (size, blob) in &blobs {
        let dim: u8 = if *size >= 256 { 0 } else { *size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += blob.len() as u32;
    }
    for (_, blob) in &blobs {
        out.extend_from_slice(blob);
    }
    File::create(path).unwrap().write_all(&out).unwrap();
}

fn main() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = base.join("assets");
    std::fs::create_dir_all(&assets).unwrap();

    let big = render();
    let png_256 = image::imageops::resize(&big, 256, 256, image::imageops::FilterType::Lanczos3);
    let png = encode_png(&png_256);
    std::fs::write(assets.join("icon.png"), &png).unwrap();
    println!("wrote assets/icon.png ({} bytes, 256x256)", png.len());

    let sizes: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let frames: Vec<(u32, RgbaImage)> = sizes
        .iter()
        .map(|s| {
            let img = image::imageops::resize(&big, *s, *s, image::imageops::FilterType::Lanczos3);
            (*s, img)
        })
        .collect();
    write_ico(&assets.join("icon.ico"), &frames);
    let ico_len = std::fs::metadata(assets.join("icon.ico")).unwrap().len();
    println!("wrote assets/icon.ico ({} bytes, sizes {:?})", ico_len, sizes);
}
