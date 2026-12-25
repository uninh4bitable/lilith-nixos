//! What the theme's palette gives the wall: a ground, and a colour for its light and its shade.

/// Colours as 0xRRGGBB. Characters go from `shade` to `light` as they get brighter, printed on
/// `ground`; the stars are in `light`. The eye has two inks of its own: `pale` for the iris and
/// the white, and `blood`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub ground: u32,
    pub shade: u32,
    pub light: u32,
    pub pale: u32,
    pub blood: u32,
}

/// White on black, the reference.
pub const WHITE: Ink = Ink {
    ground: 0,
    shade: 0xff_ffff,
    light: 0xff_ffff,
    pale: 0xd9_d9d9,
    blood: 0xe0_1020,
};

/// Dark sets sit on a black barely tinted; from this luminance on, a ground is a colour of its
/// own, as in the Paper sets.
const TINTED: f64 = 0.03;

fn channels(rgb: u32) -> [u32; 3] {
    [rgb >> 16 & 0xff, rgb >> 8 & 0xff, rgb & 0xff]
}

/// How much a colour shines, 0 to 1 (WCAG relative luminance).
fn luminance(rgb: u32) -> f64 {
    let linear = |c: u32| (f64::from(c) / 255.0).powf(2.2);
    let [r, g, b] = channels(rgb).map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Each channel `part` of the way (out of `whole`) between two colours.
fn mix(from: u32, to: u32, part: u32, whole: u32) -> [u32; 3] {
    let (from, to) = (channels(from), channels(to));
    [0, 1, 2].map(|i| (from[i] * (whole - part) + to[i] * part + whole / 2) / whole)
}

/// The strongest hue of a palette's roles, bright enough to be seen on black; a grey for a palette
/// without any.
fn hue(roles: [u32; 4]) -> u32 {
    let spread = |c: u32| {
        let c = channels(c);
        c.iter().max().unwrap() - c.iter().min().unwrap()
    };
    let strongest = roles.into_iter().rev().max_by_key(|&c| spread(c)).unwrap();
    if spread(strongest) < 24 {
        return 0x80_8080;
    }
    let top = *channels(strongest).iter().max().unwrap();
    pack(channels(strongest).map(|c| c * top.max(0xd0) / top))
}

fn pack(rgb: [u32; 3]) -> u32 {
    rgb.into_iter().fold(0, |all, c| all << 8 | c)
}

impl Ink {
    /// The wall is black under every theme, so its light is the role that shines most on black:
    /// the text or the accent of a dark set, the paper of a light one.
    ///
    /// Inverted, that light is the ground and the wall prints in black. A theme whose light glares
    /// over a whole screen names its own ground, `wall`. The Paper sets print in their own ink on
    /// white instead: the text, or the ground of the set that is all ink.
    pub fn of(
        text: u32,
        accent: u32,
        muted: u32,
        ground: u32,
        wall: Option<u32>,
        inverted: bool,
    ) -> Ink {
        let brighter = |a, b| if luminance(b) > luminance(a) { b } else { a };
        // Halfway to the muted role: faint characters are already faint by their shape.
        let halfway = |light| pack(mix(muted, light, 1, 2));
        if inverted && wall.is_none() && luminance(ground) > TINTED {
            let light = if luminance(ground) > luminance(text) {
                text
            } else {
                ground
            };
            return Ink {
                ground: 0xff_ffff,
                shade: halfway(light),
                light,
                pale: light,
                blood: hue([accent, text, muted, ground]),
            };
        }
        let light = brighter(brighter(text, accent), ground);
        if inverted {
            let ground = wall.unwrap_or(light);
            let blood = hue([accent, text, muted, ground]);
            return Ink {
                ground,
                shade: 0,
                light: 0,
                pale: 0,
                // On a ground of its own hue it shines instead.
                blood: if luminance(ground) < luminance(blood) / 2.0 {
                    blood
                } else {
                    pack(mix(ground, 0xff_ffff, 3, 5))
                },
            };
        }
        let shade = if luminance(muted) < luminance(light) {
            halfway(light)
        } else {
            light
        };
        Ink {
            ground: 0,
            shade,
            light,
            // Nearly grey, with a trace of the light.
            pale: pack(mix(0, pack(mix(light, 0xff_ffff, 7, 8)), 19, 20)),
            blood: hue([accent, text, muted, ground]),
        }
    }

    /// Whether it prints dark on a brighter ground.
    pub fn negative(self) -> bool {
        luminance(self.pale) < luminance(self.ground)
    }

    /// The ink of one of the eye's tints, in the order of `eye::TINTS`; it fades into the ground.
    pub fn tint(self, tint: usize) -> Ink {
        let light = match tint {
            0 => self.pale,
            1 | 2 => pack(mix(self.pale, self.blood, tint as u32, 3)),
            3 => self.blood,
            _ => pack(mix(self.ground, self.blood, 3, 5)),
        };
        Ink {
            shade: pack(mix(self.ground, light, 3, 5)),
            light,
            ..self
        }
    }

    /// Coverage as this ink prints it. Thin strokes fade into a ground close to their colour, and
    /// into any bright one, so there they print heavier, and most of all in black on a dark ground;
    /// white on black keeps the reference's.
    pub fn press(self) -> impl Fn(u32) -> u32 {
        let (light, ground) = (luminance(self.light), luminance(self.ground));
        let gamma = if light > ground {
            0.55 + 0.45 * (light - ground)
        } else {
            (0.35 + 1.2 * ground).min(0.55)
        };
        move |coverage| ((f64::from(coverage) / 255.0).powf(gamma) * 255.0).round() as u32
    }

    /// The colour `part` of the way (out of `whole`) from shade to light.
    pub fn at(self, part: usize, whole: usize) -> [u32; 3] {
        mix(self.shade, self.light, part as u32, whole as u32)
    }

    /// A colour over the ground, at a coverage.
    pub fn over(self, colour: [u32; 3], coverage: u32) -> [u8; 3] {
        let ground = channels(self.ground);
        [0, 1, 2].map(|i| ((ground[i] * (255 - coverage) + colour[i] * coverage + 127) / 255) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text, accent, muted, ground.
    const RED: [u32; 4] = [0xe80c2c, 0x8c001a, 0xb00a25, 0x060001];
    const BLUE: [u32; 4] = [0x4d80cc, 0x3585fb, 0x27549b, 0x030508];
    const PAPER: [u32; 4] = [0x5b4b3c, 0x5b4b3c, 0x8a7967, 0xf6efe6];
    const MAROON: [u32; 4] = [0xead4d2, 0x000000, 0xbb8985, 0x772a29];

    fn ink([text, accent, muted, ground]: [u32; 4], inverted: bool) -> Ink {
        Ink::of(text, accent, muted, ground, None, inverted)
    }

    #[test]
    fn the_light_shines_on_black_in_dark_and_light_sets() {
        let red = ink(RED, false);
        assert_eq!((red.ground, red.shade, red.light), (0, 0xcc0b29, 0xe80c2c));
        assert_eq!(ink(BLUE, false).light, 0x3585fb);
        let paper = ink(PAPER, false);
        assert_eq!((paper.shade, paper.light), (0xc0b4a7, 0xf6efe6));
    }

    #[test]
    fn inverted_prints_black_on_the_light_and_paper_in_its_ink_on_white() {
        for set in [RED, BLUE] {
            let (plain, negative) = (ink(set, false), ink(set, true));
            assert_eq!((negative.shade, negative.light), (0, 0));
            assert_eq!(negative.ground, plain.light);
        }
        assert_eq!(
            (ink(PAPER, true).ground, ink(PAPER, true).light),
            (0xffffff, 0x5b4b3c)
        );
        assert_eq!(
            (ink(MAROON, true).ground, ink(MAROON, true).light),
            (0xffffff, 0x772a29)
        );
    }

    #[test]
    fn a_theme_can_name_its_inverted_ground() {
        let [text, accent, muted, ground] = RED;
        let of = |inverted| Ink::of(text, accent, muted, ground, Some(0x610000), inverted);
        assert_eq!((of(true).ground, of(true).light), (0x610000, 0));
        assert_eq!(of(false), ink(RED, false));
        assert!(of(true).press()(60) > ink(RED, true).press()(60) + 20);
    }

    #[test]
    fn the_eye_is_nearly_grey_with_blood_in_the_hue_of_the_theme() {
        let red = ink(RED, false);
        assert_eq!(red.blood, 0xe80c2c);
        let [r, g, b] = channels(red.pale);
        assert!(r > g && r - g < 40 && b >= g, "{r} {g} {b}");
        assert_eq!(ink(BLUE, false).blood, 0x3585fb);
        let [r, g, b] = channels(ink(MAROON, false).blood);
        assert!(r == 0xd0 && g < 0x60 && b < 0x60);
        // Every tint can be told from the ground, whatever the theme and the option.
        for set in [RED, BLUE, PAPER, MAROON] {
            for inverted in [false, true] {
                let ink = ink(set, inverted);
                assert_eq!(ink.negative(), inverted);
                for tint in 0..crate::eye::TINTS - 1 {
                    let apart = channels(ink.tint(tint).light)
                        .iter()
                        .zip(channels(ink.ground))
                        .map(|(a, b)| a.abs_diff(b))
                        .max();
                    assert!(apart > Some(40), "{set:x?} {inverted} {tint} {apart:?}");
                }
            }
        }
    }

    #[test]
    fn colours_keep_their_ends() {
        let red = ink(RED, false);
        assert_eq!(red.at(0, 14), [0xcc, 0x0b, 0x29]);
        assert_eq!(red.at(14, 14), [0xe8, 0x0c, 0x2c]);
        assert!(red.press()(115) > 150 && red.press()(255) == 255);
        assert!((0..256).all(|c| WHITE.press()(c) == c));
        assert!(ink(PAPER, true).press()(115) > 150);
        assert_eq!(WHITE.over([255; 3], 255), [255; 3]);
        assert_eq!(WHITE.over([9; 3], 0), [0; 3]);
        assert_eq!(ink(PAPER, true).over([0; 3], 0), [255; 3]);
        assert_eq!(ink(RED, true).over([0; 3], 0), [0xe8, 0x0c, 0x2c]);
    }
}
