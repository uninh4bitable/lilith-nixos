//! Everything on the screen is a grid of characters. A cell is a few bytes, so what changed between
//! two frames is one comparison per cell, and only that is painted.
use crate::letters::{DOTS, EXTRA};

/// A character in dots. Text is drawn at twice that, so a letter of it covers two cells by two.
pub const CW: usize = 6;
pub const CH: usize = 9;

/// Places in the palette. The flesh has the ones from `FLESH` on, `SHADES` to a kind.
pub const CLEAR: u8 = 0;
pub const GROUND: u8 = 1;
pub const PALE: u8 = 2;
pub const ROSE: u8 = 3;
pub const PINK: u8 = 4;
pub const BLOOD: u8 = 5;
pub const DUSK: u8 = 6;
pub const URGENT: u8 = 7;
pub const FAINT: u8 = 8;
pub const FLESH: u8 = 16;
pub const SHADES: u8 = 12;
pub const KINDS: u8 = 4;
/// And the ones that lie under its letters, in the same order.
pub const UNDER: u8 = FLESH + KINDS * SHADES;
pub const INKS: usize = (UNDER + KINDS * SHADES) as usize;
/// Premultiplied, as the compositor wants it.
pub type Palette = [u32; INKS];

/// A piece of the one real picture that a sheet can have: `glyph` across and `ink` down.
pub const PICTURE: u8 = 5;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Cell {
    pub glyph: u8,
    /// 0: a whole character. 1 to 4: a quarter of one drawn twice as large.
    pub part: u8,
    pub ink: u8,
    pub ground: u8,
    /// What a quarter is cut into: one more than the small character that is there, and its ink.
    pub skin: u8,
    pub tint: u8,
}

pub fn glyph(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8 - b' ',
        '\u{a0}' | '\t' | '\n' => 0,
        _ => EXTRA
            .iter()
            .position(|e| *e == c)
            .map_or(b'?' - b' ', |i| 95 + i as u8),
    }
}

pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Cell>,
}

impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![Cell::default(); w * h],
        }
    }

    pub fn wipe(&mut self, cell: Cell) {
        self.cells.fill(cell);
    }

    pub fn put(&mut self, x: i32, y: i32, cell: Cell) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.cells[y as usize * self.w + x as usize] = cell;
        }
    }

    pub fn small(&mut self, x: i32, y: i32, text: &str, ink: u8) {
        for (i, c) in text.chars().enumerate() {
            self.put(
                x + i as i32,
                y,
                Cell {
                    glyph: glyph(c),
                    part: 0,
                    ink,
                    ground: GROUND,
                    ..Cell::default()
                },
            );
        }
    }

    /// Text to read: every letter takes two cells by two.
    pub fn text(&mut self, x: i32, y: i32, text: &str, ink: u8, ground: u8) {
        for (i, c) in text.chars().enumerate() {
            let glyph = glyph(c);
            for part in 0..4u8 {
                let at = (
                    x + 2 * i as i32 + i32::from(part & 1),
                    y + i32::from(part >> 1),
                );
                self.put(
                    at.0,
                    at.1,
                    Cell {
                        glyph,
                        part: part + 1,
                        ink,
                        ground,
                        ..Cell::default()
                    },
                );
            }
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, cell: Cell) {
        for row in y..y + h {
            for col in x..x + w {
                self.put(col, row, cell);
            }
        }
    }
}

/// The picture of a sheet, as wide as so many cells.
#[derive(Default)]
pub struct Picture {
    pub wide: usize,
    pub pixels: Vec<u32>,
}

/// Six dots as a mask for six pixels. The rest is there so that it fits a register.
const MASKS: [[u32; 8]; 64] = {
    let mut all = [[0; 8]; 64];
    let mut i = 0;
    while i < 64 * CW {
        if (i / CW) >> (CW - 1 - i % CW) & 1 == 1 {
            all[i / CW][i % CW] = u32::MAX;
        }
        i += 1;
    }
    all
};
/// And every one of them twice, for what is drawn at that size.
const TWICE: [u16; 64] = {
    let mut all = [0; 64];
    let mut i = 0;
    while i < 64 * CW {
        all[i / CW] |= (((i / CW) >> (i % CW) & 1) as u16 * 3) << (2 * (i % CW));
        i += 1;
    }
    all
};

type Line = [u32; 8];

/// Puts `ink` where the dots are.
fn lay(line: Line, dots: usize, ink: u32) -> Line {
    let mask = &MASKS[dots & 63];
    std::array::from_fn(|i| line[i] & !mask[i] | ink & mask[i])
}

/// A character in pixels.
fn drawn(cell: Cell, inks: &Palette) -> [Line; CH] {
    let (ink, ground) = (inks[cell.ink as usize], [inks[cell.ground as usize]; 8]);
    let dots = &DOTS[cell.glyph as usize];
    if cell.part == 0 {
        return std::array::from_fn(|y| lay(ground, dots[y] as usize, ink));
    }
    // A quarter: every dot is two by two. A row of the whole letter has a free dot on either side.
    let (right, top) = (
        (cell.part - 1) & 1 == 1,
        CH * usize::from((cell.part - 1) >> 1),
    );
    let whole = |y: usize| dots.get(y / 2).map_or(0, |d| TWICE[*d as usize & 63] << 1);
    let mine = |row: u16| usize::from(if right { row >> 1 } else { row >> 7 });
    let Some(skin) = cell.skin.checked_sub(1).map(|g| &DOTS[g as usize]) else {
        return std::array::from_fn(|y| lay(ground, mine(whole(top + y)), ink));
    };
    let (tint, dark) = (inks[cell.tint as usize], inks[GROUND as usize]);
    let wet = match cell.ink {
        ROSE | PINK => inks[PALE as usize],
        _ => ink,
    };
    std::array::from_fn(|y| {
        let on = whole(top + y);
        let above = (top + y).checked_sub(1).map_or(0, whole);
        // Its shadow, no wider than it needs to be read.
        let shadow = on >> 1 | on << 1 | above | above >> 1 | whole(top + y + 1);
        // It stands out of the flesh, and is wet on top.
        let line = lay(ground, skin[y] as usize, tint);
        let line = lay(line, mine(shadow), dark);
        let line = lay(line, mine(on), ink);
        lay(line, mine(on & !above), wet)
    })
}

/// Paints one cell. `stride` is in pixels, and so are the edges that may cut it.
pub fn paint(
    pixels: &mut [u32],
    stride: usize,
    (col, row): (usize, usize),
    cell: Cell,
    inks: &Palette,
    picture: &Picture,
) {
    let (wide, high) = (
        CW.min(stride - col * CW),
        CH.min(pixels.len() / stride - row * CH),
    );
    let lines = pixels[row * CH * stride..].chunks_mut(stride).take(high);
    if cell.part == PICTURE {
        let line = picture.wide * CW;
        for (y, to) in lines.enumerate() {
            let from = (cell.ink as usize * CH + y) * line + cell.glyph as usize * CW;
            if let Some(part) = picture.pixels.get(from..from + wide) {
                to[col * CW..col * CW + wide].copy_from_slice(part);
            }
        }
        return;
    }
    for (to, line) in lines.zip(drawn(cell, inks)) {
        // A whole one is a few moves, a cut one a call.
        match to[col * CW..].first_chunk_mut::<CW>() {
            Some(six) => *six = [line[0], line[1], line[2], line[3], line[4], line[5]],
            None => to[col * CW..].copy_from_slice(&line[..wide]),
        }
    }
}
