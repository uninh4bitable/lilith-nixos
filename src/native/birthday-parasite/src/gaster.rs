//! Wingdings on a 5x5 grid: every letter is the symbol which that font shows
//! for it, so the words inside the creature can be read back.
use crate::flesh::Glyph;

/// G, F, H and E: a finger pointing up, right, down and left.
pub const HANDS: [Glyph; 4] = [
    [4, 4, 15, 15, 14],
    [0, 28, 31, 28, 12],
    [14, 30, 30, 4, 4],
    [6, 7, 31, 7, 0],
];

pub fn letter(c: u8) -> Glyph {
    match c {
        b'A' => [17, 10, 14, 15, 14], // victory hand
        b'B' => [3, 6, 27, 23, 28],   // ok hand
        b'C' => [4, 12, 31, 15, 15],  // thumb up
        b'D' => [15, 15, 31, 12, 4],  // thumb down
        b'E' => HANDS[3],             // pointing left
        b'G' => HANDS[0],             // pointing up
        b'H' => HANDS[2],             // pointing down
        b'I' => [21, 21, 31, 27, 14], // open hand, with the hole in its palm
        b'K' => [27, 27, 0, 31, 0],   // neutral face
        b'L' => [27, 27, 0, 14, 17],  // frown
        b'M' => [3, 4, 14, 31, 14],   // bomb
        b'N' => [14, 21, 31, 14, 10], // skull and bones
        b'O' => [31, 17, 31, 16, 16], // white flag
        b'P' => [24, 30, 31, 30, 16], // pennant
        b'R' => [21, 14, 27, 14, 21], // sun
        b'T' => [21, 4, 27, 4, 21],   // snowflake
        b'U' => [4, 31, 4, 4, 4],     // latin cross
        b'V' => [14, 4, 31, 4, 14],   // celtic cross
        b'W' => [27, 21, 14, 21, 27], // cross pattee
        b'Y' => [4, 31, 10, 31, 4],   // star of David
        _ => unreachable!("{}", c as char),
    }
}
