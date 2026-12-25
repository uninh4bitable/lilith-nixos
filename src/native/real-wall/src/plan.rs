//! What a buffer needs to be up to date, worked out without a GPU: the ground to lay again, the
//! characters that changed and the stars that moved.

use crate::glyphs::{HEIGHT, WIDTH};
use crate::scene::Level;

/// Same layout as `pixman_box32_t`: the right and bottom edges are outside.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

impl Rect {
    pub fn is_empty(&self) -> bool {
        self.x1 >= self.x2 || self.y1 >= self.y2
    }

    pub fn meet(&self, other: &Rect) -> Rect {
        Rect {
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
            x2: self.x2.min(other.x2),
            y2: self.y2.min(other.y2),
        }
    }
}

/// A vertex as the GPU takes it; what `look` says depends on the list it is in.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vertex {
    pub x: i16,
    pub y: i16,
    pub look: [u8; 4],
}

impl Vertex {
    pub fn new(x: i32, y: i32, look: [u8; 4]) -> Vertex {
        Vertex {
            x: x as i16,
            y: y as i16,
            look,
        }
    }
}

/// The two triangles of a rectangle.
fn corners(r: &Rect) -> [(i32, i32); 6] {
    let (a, b, c, d) = ((r.x1, r.y1), (r.x2, r.y1), (r.x1, r.y2), (r.x2, r.y2));
    [a, b, c, b, d, c]
}

/// A region as pixman keeps it, bands of rectangles from the top, with an index by row: a star is
/// looked up in the band it is in and not in every window around.
pub struct Clip<'a> {
    rects: &'a [Rect],
    rows: &'a [u16],
}

impl<'a> Clip<'a> {
    /// `rows` is only memory to reuse.
    pub fn new(rects: &'a [Rect], height: usize, rows: &'a mut Vec<u16>) -> Clip<'a> {
        rows.clear();
        rows.resize(height, u16::MAX);
        for (i, r) in rects.iter().enumerate().rev() {
            let (from, to) = (r.y1.max(0) as usize, (r.y2.max(0) as usize).min(height));
            if from < to {
                rows[from..to].fill(i as u16);
            }
        }
        Clip { rects, rows }
    }

    /// Whether one rectangle of the region holds this one.
    #[inline]
    pub fn holds(&self, x: i32, y: i32, width: i32, height: i32) -> bool {
        let first = match usize::try_from(y).ok().and_then(|y| self.rows.get(y)) {
            Some(&first) if first != u16::MAX => usize::from(first),
            _ => return false,
        };
        let top = self.rects[first].y1;
        self.rects[first..]
            .iter()
            .take_while(|r| r.y1 == top)
            .any(|r| r.x1 <= x && x + width <= r.x2 && y + height <= r.y2)
    }

    /// The parts of a rectangle inside the region.
    fn cut(&self, rect: &Rect, mut each: impl FnMut(Rect)) {
        let band = |y: i32| self.rows.get(y.max(0) as usize).copied();
        let Some(first) = (rect.y1..rect.y2).filter_map(band).min() else {
            return;
        };
        for r in self.rects.iter().skip(first.into()) {
            if r.y1 >= rect.y2 {
                break;
            }
            let part = rect.meet(r);
            if !part.is_empty() {
                each(part);
            }
        }
    }
}

/// The object's characters and where they are on the output.
pub struct Cells<'a> {
    pub levels: &'a [Level],
    pub cols: usize,
    pub area: Rect,
    pub dot: i32,
}

impl Cells<'_> {
    /// Column and row of a pixel inside the area.
    #[inline]
    fn cell(&self, x: i32, y: i32) -> (usize, usize) {
        let (x, y) = (x - self.area.x1, y - self.area.y1);
        // Nearly every output takes the first way, without a division.
        let (x, y) = match self.dot {
            1 => (x, y),
            dot => (x / dot, y / dot),
        };
        (x as usize / WIDTH, y as usize / HEIGHT)
    }

    fn rect(&self, col: usize, row: usize) -> Rect {
        let (w, h) = (WIDTH as i32 * self.dot, HEIGHT as i32 * self.dot);
        let (x1, y1) = (self.area.x1 + col as i32 * w, self.area.y1 + row as i32 * h);
        Rect {
            x1,
            y1,
            x2: x1 + w,
            y2: y1 + h,
        }
    }

    /// Whether no character covers this square, which is smaller than a character.
    #[inline]
    pub fn free(&self, x: i32, y: i32, size: i32) -> bool {
        let last = size - 1;
        let a = &self.area;
        if x + last < a.x1 || x >= a.x2 || y + last < a.y1 || y >= a.y2 {
            return true;
        }
        let (left, top) = self.cell(x.max(a.x1), y.max(a.y1));
        let (right, bottom) = self.cell((x + last).min(a.x2 - 1), (y + last).min(a.y2 - 1));
        let empty = |col: usize, row: usize| self.levels[row * self.cols + col] == 0;
        empty(left, top)
            && ((left, top) == (right, bottom)
                || (empty(right, top) && empty(left, bottom) && empty(right, bottom)))
    }
}

/// One frame, painted in this order.
#[derive(Default)]
pub struct Plan {
    /// Triangles of plain ground: colour, and 0.
    pub ground: Vec<Vertex>,
    /// Whole characters by their corner: level, and zeros.
    pub cells: Vec<Vertex>,
    /// Triangles of characters cut by something: level, place inside the character, and 1.
    pub cuts: Vec<Vertex>,
    /// Erased stars, then stars, as squares: colour, and size.
    pub stars: Vec<Vertex>,
    /// Memory to reuse: the changed columns of a row.
    changed: Vec<u16>,
}

impl Plan {
    pub fn clear(&mut self) {
        self.ground.clear();
        self.cells.clear();
        self.cuts.clear();
        self.stars.clear();
    }

    /// Everything in `fresh` starts from plain ground.
    pub fn lay(&mut self, fresh: &[Rect], [r, g, b]: [u8; 3]) {
        for rect in fresh {
            let corners = corners(rect).map(|(x, y)| Vertex::new(x, y, [r, g, b, 0]));
            self.ground.extend(corners);
        }
    }

    /// The characters a buffer lacks: those that differ from what it `had`, and those in `fresh`.
    pub fn print(&mut self, cells: &Cells, had: Option<&[Level]>, fresh: &[Rect], clip: &Clip) {
        if let Some(had) = had {
            let rows = cells.levels.chunks_exact(cells.cols);
            self.changed.resize(cells.cols + 1, 0);
            for (row, (now, had)) in rows.zip(had.chunks_exact(cells.cols)).enumerate() {
                if now == had {
                    continue;
                }
                // Which of them differ is a coin toss, so no branch depends on it.
                let mut count = 0;
                for (col, (level, had)) in now.iter().zip(had).enumerate() {
                    self.changed[count] = col as u16;
                    count += usize::from(level != had);
                }
                for i in 0..count {
                    let col = usize::from(self.changed[i]);
                    self.character(cells.rect(col, row), now[col], clip);
                }
            }
        }
        for rect in fresh {
            let rect = rect.meet(&cells.area);
            if rect.is_empty() {
                continue;
            }
            let (left, top) = cells.cell(rect.x1, rect.y1);
            let (right, bottom) = cells.cell(rect.x2 - 1, rect.y2 - 1);
            for row in top..=bottom {
                for col in left..=right {
                    let at = row * cells.cols + col;
                    let level = cells.levels[at];
                    // Those that changed are there already.
                    if level != 0 && had.is_none_or(|had| had[at] == level) {
                        self.character(cells.rect(col, row), level, clip);
                    }
                }
            }
        }
    }

    #[inline]
    fn character(&mut self, rect: Rect, level: Level, clip: &Clip) {
        if clip.holds(rect.x1, rect.y1, rect.x2 - rect.x1, rect.y2 - rect.y1) {
            self.cells
                .push(Vertex::new(rect.x1, rect.y1, [level, 0, 0, 0]));
            return;
        }
        clip.cut(&rect, |part| {
            self.cuts.extend(corners(&part).map(|(x, y)| {
                let inside = [(x - rect.x1) as u8, (y - rect.y1) as u8];
                Vertex::new(x, y, [level, inside[0], inside[1], 1])
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x1: i32, y1: i32, x2: i32, y2: i32) -> Rect {
        Rect { x1, y1, x2, y2 }
    }

    #[test]
    fn a_cut_is_exactly_the_part_inside() {
        let rects = [
            rect(0, 0, 30, 4),
            rect(0, 4, 10, 9),
            rect(20, 4, 30, 9),
            rect(0, 12, 30, 15),
        ];
        let mut rows = Vec::new();
        let clip = Clip::new(&rects, 20, &mut rows);
        for whole in [
            rect(7, 2, 23, 8),
            rect(-3, -3, 5, 20),
            rect(11, 5, 19, 9),
            rect(12, 9, 16, 13),
            rect(0, 16, 30, 40),
        ] {
            let mut parts = Vec::new();
            clip.cut(&whole, |part| parts.push(part));
            for y in -3..20 {
                for x in -3..32 {
                    let dot = rect(x, y, x + 1, y + 1);
                    let times = parts.iter().filter(|p| !p.meet(&dot).is_empty()).count();
                    let inside = !whole.meet(&dot).is_empty() && clip.holds(x, y, 1, 1);
                    assert_eq!(times, usize::from(inside), "{whole:?} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn a_clip_answers_by_band() {
        // Two bands, the second with a gap.
        let rects = [rect(0, 0, 30, 4), rect(0, 4, 10, 9), rect(20, 4, 30, 9)];
        let mut rows = Vec::new();
        let clip = Clip::new(&rects, 12, &mut rows);
        assert!(clip.holds(12, 0, 2, 2) && clip.holds(8, 4, 2, 2) && clip.holds(20, 7, 2, 2));
        assert!(!clip.holds(9, 4, 2, 2), "into the gap");
        assert!(
            !clip.holds(0, 3, 2, 2),
            "across bands: taken pixel by pixel"
        );
        assert!(!clip.holds(0, 9, 1, 1) && !clip.holds(-1, 0, 1, 1) && !clip.holds(0, -1, 1, 1));
        assert!(!clip.holds(0, 40, 1, 1));
    }
}
