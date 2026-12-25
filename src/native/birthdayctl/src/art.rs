//! Covers that come from a video carry black bars, sometimes two sets of them. Take off flat bars
//! that leave a 16:9 or a square picture, and never the art's own flat margin.
use crate::Result;
use image::{
    DynamicImage, GenericImageView, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder,
};
use std::{fs, io::BufWriter, path::Path};

const FRAMES: [f64; 2] = [16.0 / 9.0, 1.0];
const FLAT: u8 = 16;
const THINNEST_BAR: u32 = 4;
// Any player can name any file: a few kilobytes of PNG can declare gigabytes of canvas.
const MOST_PIXELS: u64 = 40_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

fn over_white(picture: &DynamicImage, x: u32, y: u32) -> Rgb<u8> {
    let [r, g, b, a] = picture.get_pixel(x, y).0;
    let mix = |v: u8| {
        let (v, a) = (u32::from(v), u32::from(a));
        ((v * a + 255 * (255 - a) + 127) / 255) as u8
    };
    Rgb([mix(r), mix(g), mix(b)])
}

fn is_flat(picture: &DynamicImage, area: Area) -> bool {
    if area.w == 0 || area.h == 0 {
        return false;
    }
    let (mut low, mut high) = ([255u8; 3], [0u8; 3]);
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            for (i, v) in over_white(picture, x, y).0.into_iter().enumerate() {
                low[i] = low[i].min(v);
                high[i] = high[i].max(v);
            }
        }
        if (0..3).any(|i| high[i] - low[i] > FLAT) {
            return false;
        }
    }
    true
}

/// `area` without its two bars, when it has them. The strips that are looked at keep away from the
/// art, whose edge rings into the bars, and from the corners.
fn without_bars(picture: &DynamicImage, area: Area, frame: f64) -> Option<Area> {
    let Area { x, y, w, h } = area;
    let sides = f64::from(w) / f64::from(h) > frame;
    let (long, across, art) = if sides {
        (w, h, f64::from(h) * frame)
    } else {
        (h, w, f64::from(w) / frame)
    };
    let bar = long.saturating_sub(art.round() as u32) / 2;
    if bar < THINNEST_BAR {
        return None;
    }
    let deep = ((f64::from(bar) * 0.2).round() as u32).max(1);
    let end = ((f64::from(across) * 0.05).round() as u32).max(1);
    let (thick, length) = (bar - deep, across.saturating_sub(2 * end));
    let strips = [0, long - thick].map(|at| {
        if sides {
            Area {
                x: x + at,
                y: y + end,
                w: thick,
                h: length,
            }
        } else {
            Area {
                x: x + end,
                y: y + at,
                w: length,
                h: thick,
            }
        }
    });
    if !strips.into_iter().all(|strip| is_flat(picture, strip)) {
        return None;
    }
    Some(if sides {
        Area {
            x: x + bar,
            w: w - 2 * bar,
            ..area
        }
    } else {
        Area {
            y: y + bar,
            h: h - 2 * bar,
            ..area
        }
    })
}

fn picture_area(picture: &DynamicImage) -> Area {
    let (w, h) = picture.dimensions();
    let whole = Area { x: 0, y: 0, w, h };
    FRAMES.into_iter().fold(whole, |area, frame| {
        without_bars(picture, area, frame).unwrap_or(area)
    })
}

/// Rewrite `path` without its bars; a picture without bars is not touched.
pub fn trim(path: &Path) -> Result<()> {
    let (w, h) = ImageReader::open(path)?
        .with_guessed_format()?
        .into_dimensions()?;
    if u64::from(w) * u64::from(h) > MOST_PIXELS {
        return Err(format!("{w}x{h} is too large").into());
    }
    if w < 8 || h < 8 {
        return Ok(());
    }
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_PIXELS * 8);
    reader.limits(limits);
    let format = reader.format();
    let picture = reader.decode()?;
    let area = picture_area(&picture);
    if (area.w, area.h) == (w, h) {
        return Ok(());
    }
    let cut = RgbImage::from_fn(area.w, area.h, |x, y| {
        over_white(&picture, area.x + x, area.y + y)
    });
    // Beside the original, so a failed write never leaves half a cover.
    let mut staged = path.as_os_str().to_owned();
    staged.push(".trim");
    let saved = (|| -> Result<()> {
        let mut out = BufWriter::new(fs::File::create(&staged)?);
        if format == Some(ImageFormat::Jpeg) {
            cut.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 90))?;
        } else {
            cut.write_to(&mut out, ImageFormat::Png)?;
        }
        out.into_inner()?.sync_all()?;
        Ok(fs::rename(&staged, path)?)
    })();
    if saved.is_err() {
        let _ = fs::remove_file(&staged);
    }
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise in the middle of black: art with bars around it.
    fn cover(w: u32, h: u32, art: Area) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            let inside = (art.x..art.x + art.w).contains(&x) && (art.y..art.y + art.h).contains(&y);
            if inside {
                Rgb([
                    (x * 37 % 256) as u8,
                    (y * 91 % 256) as u8,
                    ((x + y) * 53 % 256) as u8,
                ])
            } else {
                Rgb([0, 0, 0])
            }
        })
    }

    fn trimmed(picture: &RgbImage, name: &str) -> (u32, u32) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        picture.save(&path).unwrap();
        trim(&path).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let reader = ImageReader::open(&path)
            .unwrap()
            .with_guessed_format()
            .unwrap();
        reader.into_dimensions().unwrap()
    }

    #[test]
    fn both_frames_come_off_at_once() {
        // A square cover in a 16:9 video in a 4:3 thumbnail.
        let art = Area {
            x: 140,
            y: 60,
            w: 360,
            h: 360,
        };
        let picture = cover(640, 480, art);
        assert_eq!(trimmed(&picture, "a.png"), (360, 360));
        assert_eq!(trimmed(&picture, "a.jpg"), (360, 360));
    }

    #[test]
    fn art_without_bars_is_left_alone() {
        let whole = Area {
            x: 0,
            y: 0,
            w: 300,
            h: 300,
        };
        assert_eq!(trimmed(&cover(300, 300, whole), "a.png"), (300, 300));
        // One dark side is composition, not a bar.
        let left = Area {
            x: 0,
            y: 0,
            w: 400,
            h: 300,
        };
        assert_eq!(trimmed(&cover(533, 300, left), "a.png"), (533, 300));
    }

    #[test]
    fn what_is_no_picture_is_an_error_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        fs::write(&path, "<html>").unwrap();
        assert!(trim(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"<html>");
    }
}
