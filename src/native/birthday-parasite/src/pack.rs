//! The two files Lilith maps: palette-free sprites, and nine inks. A palette
//! change rewrites 44 bytes; sprites are generated once per version.
use crate::{
    creature::{NAMES, grow, hot},
    flesh::{Grid, N},
    ink::Inks,
};
use std::collections::HashMap;

/// Bump with any change to the drawings or to either layout.
pub const VERSION: &str = "v9";
const SPRITE: usize = N * N / 2;

pub fn canon() -> impl Iterator<Item = &'static str> {
    NAMES
        .lines()
        .map(|l| l.split_ascii_whitespace().next().unwrap())
}

fn squeeze(g: &Grid) -> [u8; SPRITE] {
    std::array::from_fn(|i| g[i * 2] | g[i * 2 + 1] << 4)
}

/// `MPK5`, shape count, order length, sprite count; 40 byte shape records
/// (name, hotspot, frames, first order entry); u16 order; 4 bit sprites.
/// Equal frames share a sprite, so the clock can see that nothing changed.
pub fn sprites() -> Vec<u8> {
    let (mut shapes, mut order, mut cells) = (Vec::new(), Vec::<u16>::new(), Vec::<u8>::new());
    let mut known = HashMap::new();
    let mut count = 0u32;
    for name in canon() {
        let film = grow(name);
        let (x, y) = hot(name);
        let mut record = [0u8; 40];
        assert!(name.len() < 28 && x < N && y < N);
        record[..name.len()].copy_from_slice(name.as_bytes());
        record[28] = x as u8;
        record[29] = y as u8;
        record[30..32].copy_from_slice(&(film.len() as u16).to_le_bytes());
        record[32..36].copy_from_slice(&(order.len() as u32).to_le_bytes());
        shapes.push(record);
        for g in &film {
            let sprite = squeeze(g);
            let id = *known.entry(sprite).or_insert_with(|| {
                cells.extend(sprite);
                count += 1;
                u16::try_from(count - 1).unwrap()
            });
            order.push(id);
        }
    }
    if order.len() % 2 == 1 {
        order.push(0);
    }
    let mut out = b"MPK5".to_vec();
    for v in [shapes.len() as u32, order.len() as u32, count] {
        out.extend(v.to_le_bytes());
    }
    out.extend(shapes.concat());
    order.iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(cells);
    out
}

/// The first sprite of every shape, read back from `sprites()`.
pub fn stills(pack: &[u8]) -> Option<Vec<Grid>> {
    let word = |p: usize| Some(u32::from_le_bytes(pack.get(p..p + 4)?.try_into().ok()?) as usize);
    let (shapes, order, count) = (word(4)?, word(8)?, word(12)?);
    let table = 16 + 40 * shapes;
    let cells = table + 2 * order;
    if pack.get(..4)? != b"MPK5"
        || shapes != canon().count()
        || pack.len() != cells + count * SPRITE
    {
        return None;
    }
    (0..shapes)
        .map(|s| {
            let first = table + 2 * word(16 + 40 * s + 32)?;
            let id = u16::from_le_bytes(pack.get(first..first + 2)?.try_into().ok()?) as usize;
            let cell = pack.get(cells + id * SPRITE..cells + (id + 1) * SPRITE)?;
            Some(std::array::from_fn(|i| cell[i / 2] >> (i % 2 * 4) & 15))
        })
        .collect()
}

/// `MPI5`, flags (1 = may move), nine ARGB words. Ink 0 is transparent.
pub fn inks(ink: &Inks, moves: bool) -> Vec<u8> {
    let mut out = b"MPI5".to_vec();
    out.extend(u32::from(moves).to_le_bytes());
    for (i, [r, g, b]) in ink.iter().enumerate() {
        out.extend([*b, *g, *r, if i == 0 { 0 } else { 255 }]);
    }
    out
}

fn words<const K: usize>(out: &mut Vec<u8>, values: [u32; K]) {
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

/// Whole multiples of the native grid, never a resampled size.
pub const SCALES: [usize; 4] = [1, 2, 3, 4];

/// A still Xcursor for clients which draw their own pointer.
pub fn xcursor(g: &Grid, (hx, hy): (usize, usize), ink: &Inks) -> Vec<u8> {
    const IMAGE: u32 = 0xfffd_0002;
    let mut out = Vec::new();
    words(&mut out, [0x7275_6358, 16, 0x1_0000, SCALES.len() as u32]);
    let mut offset = 16 + 12 * SCALES.len();
    for k in SCALES {
        words(&mut out, [IMAGE, (N * k) as u32, offset as u32]);
        offset += 36 + (N * k).pow(2) * 4;
    }
    for k in SCALES {
        let s = (N * k) as u32;
        // The middle of the magnified hotspot pixel.
        let spot = |v: usize| (v * k + k / 2) as u32;
        words(&mut out, [36, IMAGE, s, 1, s, s, spot(hx), spot(hy), 0]);
        for i in 0..(N * k).pow(2) {
            let index = g[i / (N * k) / k * N + i % (N * k) / k] as usize;
            let [r, g, b] = ink[index];
            out.extend([b, g, r, if index == 0 { 0 } else { 255 }]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{creature::frames, flesh::EDGE};

    #[test]
    fn whole_body_moves_and_the_point_does_not() {
        for name in canon() {
            let film = grow(name);
            assert_eq!(film.len(), frames(name));
            let (x, y) = hot(name);
            let n = film.len();
            // Share of each third's tissue that changes, per frame.
            let mut moved = [0f32; 3];
            let mut mass = [0f32; 3];
            for i in 0..n {
                let (a, b) = (&film[i], &film[(i + 1) % n]);
                let spot = a[y * N + x];
                if !matches!(
                    name,
                    "not-allowed" | "cell" | "grab" | "grabbing" | "col-resize" | "row-resize"
                ) {
                    assert!(spot > EDGE, "{name}: empty hotspot in frame {i}");
                }
                for k in 0..N * N {
                    let third = k / N / 8;
                    mass[third] += f32::from(a[k] > 0);
                    moved[third] += f32::from(a[k] != b[k]);
                }
                let step = (0..N * N).filter(|&k| a[k] != b[k]).count();
                assert!(step < 150, "{name}: jump of {step} pixels after frame {i}");
            }
            if matches!(
                name,
                "default" | "pointer" | "grab" | "grabbing" | "wait" | "move" | "text"
            ) {
                for third in 0..3 {
                    let rate = moved[third] / mass[third];
                    println!("{name} region {third}: {:.1}% per frame", rate * 100.);
                    assert!(rate > 0.02, "{name}: region {third} is dead ({rate})");
                }
            }
        }
    }

    #[test]
    fn precise_shapes_keep_their_point() {
        for name in [
            "default",
            "pointer",
            "text",
            "crosshair",
            "right_ptr",
            "pencil",
            "progress",
            "help",
            "copy",
        ] {
            let (x, y) = hot(name);
            for g in grow(name) {
                assert_eq!(g[y * N + x], crate::flesh::BONE, "{name}");
            }
        }
    }

    #[test]
    fn nothing_flickers() {
        for name in canon() {
            let film = grow(name);
            let n = film.len();
            let mut blinks = 0;
            for k in 0..N * N {
                for i in 0..n {
                    let (a, b, c) = (film[i][k], film[(i + 1) % n][k], film[(i + 2) % n][k]);
                    blinks += usize::from(a == c && a != b);
                }
            }
            let rate = blinks as f32 / n as f32;
            assert!(rate < 0.8, "{name}: {rate} single frame blinks per frame");
        }
    }

    #[test]
    fn pack_reads_back() {
        let pack = sprites();
        assert!(pack.len() < 900_000, "{}", pack.len());
        for (name, still) in canon().zip(stills(&pack).unwrap()) {
            assert_eq!(still, grow(name)[0], "{name}");
        }
        assert!(stills(&pack[..pack.len() - 1]).is_none());
        let image = xcursor(&stills(&pack).unwrap()[0], hot("default"), &[[7; 3]; 9]);
        assert_eq!(&image[..4], b"Xcur");
        assert_eq!(
            image.len(),
            16 + 48
                + SCALES
                    .iter()
                    .map(|k| 36 + (N * k).pow(2) * 4)
                    .sum::<usize>()
        );
    }
}
