//! Contact sheet. SHAPES is a comma list; one shape gives a film strip.
//! cargo run --example sheet -- OUT.ppm SHAPES SHOWN COLUMNS ZOOM FIRST STEP PALETTE.json
#[path = "../src/creature.rs"]
#[allow(dead_code)]
mod creature;
#[path = "../src/flesh.rs"]
#[allow(dead_code)]
mod flesh;
#[path = "../src/gaster.rs"]
mod gaster;
#[path = "../src/ink.rs"]
mod ink;
use std::io::Write;

fn main() {
    let a: Vec<_> = std::env::args().collect();
    let num = |i: usize| a[i].parse::<usize>().unwrap();
    let (shown, cols, zoom) = (num(3), num(4), num(5));
    let inks = ink::palette(&std::fs::read_to_string(&a[8]).unwrap()).unwrap();
    let names: Vec<String> = if a[2] == "all" {
        creature::NAMES
            .lines()
            .map(|l| l.split_whitespace().next().unwrap().into())
            .collect()
    } else {
        a[2].split(',').map(String::from).collect()
    };
    let mut cells = Vec::new();
    for name in &names {
        let f = creature::grow(name);
        let (first, step) = match num(7) {
            0 => (num(6), (f.len() / shown).max(1)),
            step => (num(6), step),
        };
        for k in 0..shown {
            cells.push(f[(first + k * step) % f.len()]);
        }
    }
    let cell = 26 * zoom;
    let rows = cells.len().div_ceil(cols);
    let (w, h) = (cols * cell, rows * cell);
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let k = y / cell * cols + x / cell;
            let (px, py) = (
                (x % cell / zoom).wrapping_sub(1),
                (y % cell / zoom).wrapping_sub(1),
            );
            let bg = if y / cell % 3 == 1 {
                [0xa8, 0x0a, 0x22]
            } else if y / cell % 3 == 0 {
                [0x0a, 0x02, 0x04]
            } else {
                [0xe4, 0xde, 0xdc]
            };
            let ink = if k < cells.len() && px < 24 && py < 24 {
                cells[k][py * 24 + px]
            } else {
                0
            };
            let c = if ink == 0 { bg } else { inks[ink as usize] };
            out[(y * w + x) * 3..][..3].copy_from_slice(&c);
        }
    }
    let mut f = std::fs::File::create(&a[1]).unwrap();
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    f.write_all(&out).unwrap();
}
