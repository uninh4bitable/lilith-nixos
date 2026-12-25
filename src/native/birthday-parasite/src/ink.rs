use serde_json::Value;
use std::io::{Error, Result};

type Rgb = [u8; 3];
pub type Inks = [Rgb; 9];

fn mix(a: Rgb, b: Rgb, n: u16) -> Rgb {
    std::array::from_fn(|i| ((u16::from(a[i]) * (100 - n) + u16::from(b[i]) * n) / 100) as u8)
}
fn luma([r, g, b]: Rgb) -> u16 {
    (54 * u16::from(r) + 183 * u16::from(g) + 19 * u16::from(b)) / 256
}
pub fn palette(input: &str) -> Result<Inks> {
    let data: Value = serde_json::from_str(input)?;
    let roles = data.get("raster").unwrap_or(&data);
    let get = |name: &str| -> Result<Rgb> {
        let bad = || Error::other(format!("invalid raster role {name}"));
        let hex = roles[name]
            .as_str()
            .and_then(|s| s.strip_prefix('#'))
            .ok_or_else(bad)?;
        if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let n = u32::from_str_radix(&hex[..6], 16).map_err(|_| bad())?;
        Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
    };
    let bg = get("background")?;
    let fg = get("foreground")?;
    let accent = get("accent")?;
    let high = get("highlight")?;
    let light = luma(bg) > luma(fg);
    let paper = if light { bg } else { mix([255; 3], high, 9) };
    let base = if light { fg } else { bg };
    let edge = mix([0; 3], base, 13);
    let tar = mix(edge, base, 36);
    let root = mix(tar, get("deep")?, if light { 22 } else { 60 });
    let vein = if light {
        mix(accent, paper, 17)
    } else {
        mix(accent, fg, 12)
    };
    let bright = if light {
        mix(high, bg, 44)
    } else {
        mix(high, fg, 46)
    };
    let mut lit = if light {
        mix(high, bg, 60)
    } else {
        mix(fg, [255; 3], 6)
    };
    if luma(lit) < 76 {
        lit = mix(lit, paper, 6);
    }
    let mut inks = [
        [0; 3],
        edge,
        tar,
        root,
        vein,
        bright,
        lit,
        // Between vein and root: the shadow half of the wave along the skin.
        mix(vein, root, 72),
        // Characters: a light grey, to be read inside the black lumen.
        mix(paper, [0; 3], 24),
    ];
    // Lilith recognises its own drawings in client buffers by their pattern,
    // so two inks must never collapse into one colour.
    for i in 2..inks.len() {
        while inks[1..i].contains(&inks[i]) {
            inks[i][2] = inks[i][2].wrapping_add(1);
        }
    }
    Ok(inks)
}
