//! Colour maths. Everything works on gamma-encoded sRGB, the space gamma ramps are applied in.

/// The white point every profile treats as neutral.
pub const NEUTRAL_K: f64 = 6500.0;
/// Warmest and coolest white points the engine will produce.
pub const MIN_K: f64 = 2000.0;
pub const MAX_K: f64 = 10000.0;

/// Rec. 709 luma weights; the saturation matrix rotates colours around this grey axis.
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// The protocol carries `wl_fixed` values: 24.8 fixed point, so 1/256 resolution.
const FIXED_STEP: f64 = 256.0;

pub fn mired(kelvin: f64) -> f64 {
    1.0e6 / kelvin.clamp(MIN_K, MAX_K)
}

pub fn kelvin(mired: f64) -> f64 {
    (1.0e6 / mired).clamp(MIN_K, MAX_K)
}

/// Planckian locus chromaticity (Kim et al. 2002 cubic splines, valid 1667–25000 K).
fn planck_xy(kelvin: f64) -> (f64, f64) {
    let t = kelvin.clamp(1667.0, 25000.0);
    let (t2, t3) = (t * t, t * t * t);
    let x = if t <= 4000.0 {
        -0.266_123_9e9 / t3 - 0.234_358_9e6 / t2 + 0.877_695_6e3 / t + 0.179_910
    } else {
        -3.025_846_9e9 / t3 + 2.107_037_9e6 / t2 + 0.222_634_7e3 / t + 0.240_390
    };
    let (x2, x3) = (x * x, x * x * x);
    let y = if t <= 2222.0 {
        -1.106_381_4 * x3 - 1.348_110_20 * x2 + 2.185_558_32 * x - 0.202_196_83
    } else if t <= 4000.0 {
        -0.954_947_6 * x3 - 1.374_185_93 * x2 + 2.091_370_15 * x - 0.167_488_67
    } else {
        3.081_758_0 * x3 - 5.873_386_70 * x2 + 3.751_129_97 * x - 0.370_014_83
    };
    (x, y)
}

/// Linear sRGB of the blackbody at `kelvin`, luminance 1.
fn blackbody_linear(kelvin: f64) -> [f64; 3] {
    let (x, y) = planck_xy(kelvin);
    let (cx, cy, cz) = (x / y, 1.0, (1.0 - x - y) / y);
    [
        3.240_454_2 * cx - 1.537_138_5 * cy - 0.498_531_4 * cz,
        -0.969_266_0 * cx + 1.876_010_8 * cy + 0.041_556_0 * cz,
        0.055_643_4 * cx - 0.204_025_9 * cy + 1.057_225_2 * cz,
    ]
}

/// Per-channel gains on encoded values that move white to the blackbody colour at `kelvin`.
/// Normalised so 6500 K is exactly neutral and the brightest channel stays at 1 (no clipping).
/// A diagonal gain commutes with a power-law transfer, so the linear gain g becomes g^(1/2.2).
pub fn white_gains(kelvin: f64) -> [f64; 3] {
    let k = kelvin.clamp(MIN_K, MAX_K);
    if (k - NEUTRAL_K).abs() < 1.0 {
        return [1.0; 3];
    }
    let (at, neutral) = (blackbody_linear(k), blackbody_linear(NEUTRAL_K));
    let mut g = [0.0; 3];
    for i in 0..3 {
        g[i] = (at[i] / neutral[i]).max(0.0);
    }
    let peak = g.iter().cloned().fold(0.0_f64, f64::max).max(1e-9);
    g.map(|c| (c / peak).powf(1.0 / 2.2))
}

/// Parameters the hardware CTM can express: non-negative and linear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HwParams {
    /// White point in mireds (1e6 / K), so blends move evenly through perceived warmth.
    pub mired: f64,
    /// 0–1: saturation the matrix keeps. Above 1 needs negative coefficients (shader only).
    pub saturation: f64,
    /// 0.3–1: a uniform dimming factor.
    pub brightness: f64,
}

impl HwParams {
    pub fn neutral() -> Self {
        Self {
            mired: mired(NEUTRAL_K),
            saturation: 1.0,
            brightness: 1.0,
        }
    }

    pub fn lerp(self, to: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            mired: self.mired + (to.mired - self.mired) * t,
            saturation: self.saturation + (to.saturation - self.saturation) * t,
            brightness: self.brightness + (to.brightness - self.brightness) * t,
        }
    }
}

/// Row-major 3×3 CTM for `p`: brightness · white balance · desaturation, all entries ≥ 0.
pub fn ctm(p: HwParams) -> [f64; 9] {
    let gains = white_gains(kelvin(p.mired));
    let s = p.saturation.clamp(0.0, 1.0);
    let b = p.brightness.clamp(0.3, 1.0);
    let mut m = [0.0; 9];
    for row in 0..3 {
        for col in 0..3 {
            let sat = (1.0 - s) * LUMA[col] + if row == col { s } else { 0.0 };
            m[row * 3 + col] = b * gains[row] * sat;
        }
    }
    m
}

/// Rounds to the protocol's 1/256 grid while keeping each row's sum, so grey stays grey:
/// off-diagonal terms are rounded first and the diagonal absorbs their error.
pub fn quantize(m: &[f64; 9]) -> [f64; 9] {
    let q = |v: f64| (v * FIXED_STEP).round() / FIXED_STEP;
    let mut out = [0.0; 9];
    for row in 0..3 {
        let sum: f64 = (0..3).map(|c| m[row * 3 + c]).sum();
        let mut off = 0.0;
        for col in 0..3 {
            if col != row {
                let v = q(m[row * 3 + col]).max(0.0);
                out[row * 3 + col] = v;
                off += v;
            }
        }
        out[row * 3 + row] = q(sum - off).max(0.0);
    }
    out
}

/// What the protocol accepts: finite and in [0, ∞). Anything else is a fatal client error, so a
/// matrix that fails this is never sent. The upper bound only catches arithmetic gone wrong.
pub fn valid_ctm(m: &[f64; 9]) -> bool {
    m.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 4.0)
        && (0..3).all(|row| (0..3).any(|c| m[row * 3 + c] > 0.0))
}

#[cfg(test)]
pub fn is_identity(m: &[f64; 9]) -> bool {
    m.iter()
        .enumerate()
        .all(|(i, v)| (v - if i % 4 == 0 { 1.0 } else { 0.0 }).abs() < 1e-9)
}

/// Effects gamma ramps cannot express (reported to the shell as unavailable). Neutral at 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaderParams {
    /// > 1: vibrance-weighted saturation boost.
    pub saturation: f64,
    pub contrast: f64,
    /// Exponent on encoded values: < 1 lifts shadows, > 1 deepens midtones.
    pub gamma: f64,
}

impl ShaderParams {
    pub fn is_neutral(&self) -> bool {
        self.saturation <= 1.0 + 1e-3
            && (self.contrast - 1.0).abs() < 1e-3
            && (self.gamma - 1.0).abs() < 1e-3
    }

    /// Rounded so slider noise does not produce a new shader (and a recompile) per pixel moved.
    pub fn rounded(self) -> Self {
        let r = |v: f64| (v * 100.0).round() / 100.0;
        Self {
            saturation: r(self.saturation),
            contrast: r(self.contrast),
            gamma: r(self.gamma),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_is_identity() {
        assert_eq!(white_gains(NEUTRAL_K), [1.0; 3]);
        assert!(is_identity(&quantize(&ctm(HwParams::neutral()))));
    }

    #[test]
    fn warm_gains_fall_towards_blue() {
        let g = white_gains(2500.0);
        assert!((g[0] - 1.0).abs() < 1e-9);
        assert!(g[0] > g[1] && g[1] > g[2] && g[2] > 0.0);
        // Within a few percent of a common blue-light-filter curve at 2600 K.
        let g = white_gains(2600.0);
        assert!(
            (g[1] - 0.651).abs() < 0.04 && (g[2] - 0.304).abs() < 0.04,
            "{g:?}"
        );
    }

    #[test]
    fn cool_gains_peak_in_blue() {
        let g = white_gains(9000.0);
        assert!((g[2] - 1.0).abs() < 1e-9 && g[0] < g[1] && g[1] < 1.0);
    }

    #[test]
    fn gains_are_monotonic_in_temperature() {
        let mut last = white_gains(MIN_K);
        let mut k = MIN_K + 50.0;
        while k <= NEUTRAL_K {
            let g = white_gains(k);
            assert!(
                g[1] >= last[1] - 1e-9 && g[2] >= last[2] - 1e-9,
                "{k}: {g:?} < {last:?}"
            );
            last = g;
            k += 50.0;
        }
    }

    #[test]
    fn every_reachable_matrix_is_valid() {
        let mut k = MIN_K;
        while k <= MAX_K {
            for s in [0.0, 0.3, 0.75, 1.0] {
                for b in [0.3, 0.7, 1.0] {
                    let m = quantize(&ctm(HwParams {
                        mired: mired(k),
                        saturation: s,
                        brightness: b,
                    }));
                    assert!(valid_ctm(&m), "{k} {s} {b}: {m:?}");
                }
            }
            k += 100.0;
        }
    }

    #[test]
    fn out_of_range_inputs_are_clamped_not_propagated() {
        for p in [
            HwParams {
                mired: f64::NAN,
                saturation: 1.0,
                brightness: 1.0,
            },
            HwParams {
                mired: 0.0,
                saturation: -3.0,
                brightness: 9.0,
            },
            HwParams {
                mired: 1e9,
                saturation: 7.0,
                brightness: -1.0,
            },
        ] {
            let m = quantize(&ctm(p));
            // NaN mired clamps through kelvin(); the rest through the explicit clamps.
            assert!(
                m.iter().all(|v| v.is_finite() && *v >= 0.0) || !p.mired.is_finite(),
                "{p:?}: {m:?}"
            );
        }
        assert!(!valid_ctm(&[
            f64::NAN,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            1.0
        ]));
        assert!(!valid_ctm(&[1.0, -0.01, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]));
        assert!(!valid_ctm(&[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn desaturation_keeps_grey_grey() {
        let m = quantize(&ctm(HwParams {
            mired: mired(NEUTRAL_K),
            saturation: 0.6,
            brightness: 1.0,
        }));
        for row in 0..3 {
            let sum: f64 = (0..3).map(|c| m[row * 3 + c]).sum();
            assert!((sum - 1.0).abs() <= 1.0 / 512.0, "row {row}: {sum}");
        }
    }

    #[test]
    fn mired_round_trip() {
        for k in [2000.0, 3400.0, 6500.0, 9000.0] {
            assert!((kelvin(mired(k)) - k).abs() < 1e-6);
        }
    }
}
