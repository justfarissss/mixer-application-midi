//! Programmatically generated application / tray icon (a small mixer with
//! three faders) so no binary image assets are required.

pub const ICON_SIZE: u32 = 32;

pub fn icon_rgba() -> Vec<u8> {
    let size = ICON_SIZE as i32;
    let mut px = vec![0u8; (size * size * 4) as usize];

    let mut set = |x: i32, y: i32, c: [f32; 4]| {
        if x < 0 || y < 0 || x >= size || y >= size {
            return;
        }
        let i = ((y * size + x) * 4) as usize;
        let a = c[3];
        let dst = [
            px[i] as f32,
            px[i + 1] as f32,
            px[i + 2] as f32,
            px[i + 3] as f32,
        ];
        let out_a = a + dst[3] / 255.0 * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        let blend = |s: f32, d: f32| (s * a + d * (1.0 - a)) / 1.0;
        px[i] = blend(c[0], dst[0]).clamp(0.0, 255.0) as u8;
        px[i + 1] = blend(c[1], dst[1]).clamp(0.0, 255.0) as u8;
        px[i + 2] = blend(c[2], dst[2]).clamp(0.0, 255.0) as u8;
        px[i + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
    };

    // Rounded-square background with vertical gradient.
    let radius = 7.0f32;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (fx - radius).min(fx - (size as f32 - radius)).max(0.0);
            let dy = (fy - radius).min(fy - (size as f32 - radius)).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= radius {
                let edge = (radius - dist).clamp(0.0, 1.0);
                let t = fy / size as f32;
                let r = 59.0 * (1.0 - t) + 29.0 * t;
                let g = 42.0 * (1.0 - t) + 21.0 * t;
                let b = 80.0 * (1.0 - t) + 41.0 * t;
                set(x, y, [r, g, b, edge]);
            }
        }
    }

    // Three fader tracks and knobs.
    let tracks = [
        (8.0f32, 10.0f32, [251.0f32, 191.0, 36.0]),
        (16.0f32, 18.0f32, [167.0, 139.0, 250.0]),
        (24.0f32, 12.0f32, [52.0, 211.0, 153.0]),
    ];
    for (tx, knob_y, color) in tracks {
        // track
        for y in 5..27 {
            for x in 0..2 {
                let xx = tx as i32 - 1 + x;
                let fade = 1.0 - ((y as f32 - 16.0).abs() / 12.0) * 0.35;
                set(xx, y, [109.0 * fade, 90.0 * fade, 138.0 * fade, 0.95]);
            }
        }
        // knob (rounded rect 6x5)
        for y in (knob_y as i32 - 2)..(knob_y as i32 + 3) {
            for x in (tx as i32 - 3)..(tx as i32 + 3) {
                let corner = (x == tx as i32 - 3 || x == tx as i32 + 2)
                    && (y == knob_y as i32 - 2 || y == knob_y as i32 + 2);
                if corner {
                    continue;
                }
                set(x, y, [color[0], color[1], color[2], 1.0]);
            }
        }
        // tiny highlight on knob
        set(tx as i32 - 1, knob_y as i32, [255.0, 255.0, 255.0, 0.85]);
    }

    px
}
