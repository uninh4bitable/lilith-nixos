//! Paints a `Plan` with OpenGL ES 2, inside the render pass wlroots has open.
//!
//! Everything is a list of eight-byte vertices: a character or a star is one point, and the GPU
//! touches no other pixel. wlroots sets all the state it needs before each of its own draws, so
//! only what it takes for granted is put back.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_float, c_int, c_uint, c_void};
use std::mem::{offset_of, size_of};
use std::ptr;

use crate::eye::{CHARACTERS, TINTS};
use crate::glyphs::{HEIGHT, RAMP, WIDTH, symbol};
use crate::ink::Ink;
use crate::plan::{Plan, Vertex};

#[link(name = "GLESv2")]
unsafe extern "C" {
    fn glAttachShader(program: c_uint, shader: c_uint);
    fn glBindAttribLocation(program: c_uint, index: c_uint, name: *const c_char);
    fn glBindTexture(target: c_uint, texture: c_uint);
    fn glCompileShader(shader: c_uint);
    fn glCreateProgram() -> c_uint;
    fn glCreateShader(kind: c_uint) -> c_uint;
    fn glDeleteProgram(program: c_uint);
    fn glDeleteShader(shader: c_uint);
    fn glDisable(what: c_uint);
    fn glDisableVertexAttribArray(index: c_uint);
    fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);
    fn glEnableVertexAttribArray(index: c_uint);
    fn glGenTextures(n: c_int, textures: *mut c_uint);
    fn glGetProgramiv(program: c_uint, what: c_uint, value: *mut c_int);
    fn glGetUniformLocation(program: c_uint, name: *const c_char) -> c_int;
    fn glLinkProgram(program: c_uint);
    fn glShaderSource(
        shader: c_uint,
        count: c_int,
        text: *const *const c_char,
        length: *const c_int,
    );
    fn glTexImage2D(
        target: c_uint,
        level: c_int,
        internal: c_int,
        width: c_int,
        height: c_int,
        border: c_int,
        format: c_uint,
        kind: c_uint,
        px: *const c_void,
    );
    fn glTexParameteri(target: c_uint, what: c_uint, value: c_int);
    fn glUniform1f(at: c_int, x: c_float);
    fn glUniform2f(at: c_int, x: c_float, y: c_float);
    fn glUniform4f(at: c_int, x: c_float, y: c_float, z: c_float, w: c_float);
    fn glUseProgram(program: c_uint);
    fn glVertexAttribPointer(
        index: c_uint,
        size: c_int,
        kind: c_uint,
        normalized: u8,
        stride: c_int,
        data: *const c_void,
    );
}

const POINTS: c_uint = 0x0000;
const TRIANGLES: c_uint = 0x0004;
const BLEND: c_uint = 0x0BE2;
const TEXTURE_2D: c_uint = 0x0DE1;
const BYTE: c_uint = 0x1401;
const SHORT: c_uint = 0x1402;
const RGBA: c_uint = 0x1908;
const NEAREST: c_int = 0x2600;
const MAG_FILTER: c_uint = 0x2800;
const MIN_FILTER: c_uint = 0x2801;
const WRAP_S: c_uint = 0x2802;
const WRAP_T: c_uint = 0x2803;
const CLAMP_TO_EDGE: c_int = 0x812F;
const FRAGMENT_SHADER: c_uint = 0x8B30;
const VERTEX_SHADER: c_uint = 0x8B31;
const LINK_STATUS: c_uint = 0x8B82;

/// Plain colour: the triangles of the ground (size 0) and the stars. `axes` holds the images in
/// clip space of a step to the right and down.
const FLAT_VERTEX: &CStr = c"
uniform vec4 axes; uniform vec2 origin;
attribute vec2 pos; attribute vec4 look; varying vec3 colour;
void main() {
	float size = floor(look.a * 255.0 + 0.5);
	vec2 at = pos + 0.5 * size;
	colour = look.rgb;
	gl_PointSize = size;
	gl_Position = vec4(origin + axes.xy * at.x + axes.zw * at.y, 0.0, 1.0);
}";
const FLAT_FRAGMENT: &CStr = c"
precision mediump float;
varying vec3 colour;
void main() { gl_FragColor = vec4(colour, 1.0); }";
/// Characters. A whole one is a point as wide as it is high, less what sticks out; a cut one is
/// triangles that carry their place inside it.
const GLYPH_VERTEX: &CStr = c"
uniform vec4 axes; uniform vec2 origin; uniform vec2 cell; uniform float whole;
attribute vec2 pos; attribute vec4 look; varying vec3 what;
void main() {
	vec2 at = pos + 0.5 * cell * whole;
	what = look.xyz;
	gl_PointSize = max(cell.x, cell.y);
	gl_Position = vec4(origin + axes.xy * at.x + axes.zw * at.y, 0.0, 1.0);
}";
/// `corner` is the place in the character of the point's top left, `across` and `along` its steps.
/// The sampler takes the nearest texel, so nothing is rounded here.
const GLYPH_FRAGMENT: &CStr = c"
precision highp float;
uniform sampler2D glyphs; uniform vec2 cell; uniform vec2 scale; uniform float whole;
uniform vec2 corner; uniform vec2 across; uniform vec2 along;
varying vec3 what;
void main() {
	vec2 at = what.yz;
	if (whole > 0.5) {
		at = corner + across * gl_PointCoord.x + along * gl_PointCoord.y;
		if (at.x < 0.0 || at.x >= cell.x) discard;
	}
	gl_FragColor = texture2D(glyphs, vec2(what.x * cell.x + at.x, at.y) * scale);
}";

/// Where the wall is in the buffer, in whole pixels: the image of its corner and of a step to the
/// right and down. Anything but the identity is a turned or mirrored output.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub width: i32,
    pub height: i32,
    pub origin: [i32; 2],
    pub right: [i32; 2],
    pub down: [i32; 2],
}

struct Program {
    id: c_uint,
    axes: c_int,
    origin: c_int,
}

impl Program {
    /// SAFETY: a context is current.
    unsafe fn new(vertex: &CStr, fragment: &CStr) -> Option<Program> {
        // SAFETY: plain GL calls; the strings live through them.
        unsafe {
            let id = glCreateProgram();
            for (kind, text) in [(VERTEX_SHADER, vertex), (FRAGMENT_SHADER, fragment)] {
                let shader = glCreateShader(kind);
                glShaderSource(shader, 1, &text.as_ptr(), ptr::null());
                glCompileShader(shader);
                glAttachShader(id, shader);
                glDeleteShader(shader);
            }
            glBindAttribLocation(id, 0, c"pos".as_ptr());
            glBindAttribLocation(id, 1, c"look".as_ptr());
            glLinkProgram(id);
            let mut linked = 0;
            glGetProgramiv(id, LINK_STATUS, &mut linked);
            if linked == 0 {
                glDeleteProgram(id);
                return None;
            }
            Some(Program {
                id,
                axes: glGetUniformLocation(id, c"axes".as_ptr()),
                origin: glGetUniformLocation(id, c"origin".as_ptr()),
            })
        }
    }

    /// SAFETY: a context is current.
    unsafe fn start(&self, view: &View) {
        let (w, h) = (2.0 / view.width as f32, 2.0 / view.height as f32);
        let [x, y] = view.origin.map(|v| v as f32);
        let ([a, b], [c, d]) = (view.right.map(|v| v as f32), view.down.map(|v| v as f32));
        // SAFETY: plain GL calls.
        unsafe {
            glUseProgram(self.id);
            glUniform4f(self.axes, a * w, b * h, c * w, d * h);
            glUniform2f(self.origin, x * w - 1.0, y * h - 1.0);
        }
    }
}

struct Painter {
    flat: Program,
    glyph: Program,
    cell: c_int,
    scale: c_int,
    whole: c_int,
    corner: c_int,
    across: c_int,
    along: c_int,
    sheet: c_uint,
    /// What the sheet is printed in.
    ink: Option<Ink>,
}

/// Draws a list of vertices with the program in use.
///
/// SAFETY: a context is current, with a program of ours in use.
unsafe fn draw(normalized: bool, mode: c_uint, list: &[Vertex]) {
    if list.is_empty() {
        return;
    }
    let stride = size_of::<Vertex>() as c_int;
    let first = list.as_ptr().cast::<u8>();
    let look = first.wrapping_add(offset_of!(Vertex, look));
    // SAFETY: plain GL calls; GL reads the vertices before the draw returns.
    unsafe {
        glEnableVertexAttribArray(0);
        glEnableVertexAttribArray(1);
        glVertexAttribPointer(0, 2, SHORT, 0, stride, first.cast());
        glVertexAttribPointer(1, 4, BYTE, normalized.into(), stride, look.cast());
        glDrawArrays(mode, 0, list.len() as c_int);
        glDisableVertexAttribArray(1);
        glDisableVertexAttribArray(0);
    }
}

impl Painter {
    /// SAFETY: a context is current.
    unsafe fn new() -> Option<Painter> {
        // SAFETY: plain GL calls.
        unsafe {
            let flat = Program::new(FLAT_VERTEX, FLAT_FRAGMENT)?;
            let glyph = Program::new(GLYPH_VERTEX, GLYPH_FRAGMENT)?;
            let at = |name: &CStr| glGetUniformLocation(glyph.id, name.as_ptr());
            // The sampler stays at unit 0, where wlroots leaves the active one.
            let mut sheet = 0;
            glGenTextures(1, &mut sheet);
            glBindTexture(TEXTURE_2D, sheet);
            for (what, value) in [
                (MIN_FILTER, NEAREST),
                (MAG_FILTER, NEAREST),
                (WRAP_S, CLAMP_TO_EDGE),
                (WRAP_T, CLAMP_TO_EDGE),
            ] {
                glTexParameteri(TEXTURE_2D, what, value);
            }
            Some(Painter {
                cell: at(c"cell"),
                scale: at(c"scale"),
                whole: at(c"whole"),
                corner: at(c"corner"),
                across: at(c"across"),
                along: at(c"along"),
                flat,
                glyph,
                sheet,
                ink: None,
            })
        }
    }

    /// SAFETY: a context is current, with the buffer `view` describes bound to draw into.
    unsafe fn paint(&mut self, ink: Ink, dot: usize, plan: &Plan, view: &View) {
        // SAFETY: plain GL calls; the sheet's pixels outlive the upload.
        unsafe {
            glDisable(BLEND);
            if !plan.ground.is_empty() {
                self.flat.start(view);
                draw(true, TRIANGLES, &plan.ground);
            }
            if !(plan.cells.is_empty() && plan.cuts.is_empty()) {
                self.glyph.start(view);
                let (w, h) = ((WIDTH * dot) as f32, (HEIGHT * dot) as f32);
                glUniform2f(self.cell, w, h);
                glUniform2f(self.scale, 1.0 / (w * SHEET as f32), 1.0 / h);
                // The point goes right and down in the window; back to the character's own axes.
                let side = w.max(h);
                let ([a, b], [c, d]) = (view.right.map(|v| v as f32), view.down.map(|v| v as f32));
                glUniform2f(self.across, a * side, c * side);
                glUniform2f(self.along, -b * side, -d * side);
                let half = side / 2.0;
                glUniform2f(
                    self.corner,
                    w / 2.0 - (a - b) * half,
                    h / 2.0 - (c - d) * half,
                );
                glBindTexture(TEXTURE_2D, self.sheet);
                if self.ink != Some(ink) {
                    self.ink = Some(ink);
                    let (px, width) = sheet(ink);
                    glTexImage2D(
                        TEXTURE_2D,
                        0,
                        RGBA as c_int,
                        width as c_int,
                        HEIGHT as c_int,
                        0,
                        RGBA,
                        BYTE,
                        px.as_ptr().cast(),
                    );
                }
                glUniform1f(self.whole, 1.0);
                draw(false, POINTS, &plan.cells);
                glUniform1f(self.whole, 0.0);
                draw(false, TRIANGLES, &plan.cuts);
                glBindTexture(TEXTURE_2D, 0);
            }
            if !plan.stars.is_empty() {
                self.flat.start(view);
                draw(true, POINTS, &plan.stars);
            }
        }
    }
}

/// Characters side by side in the sheet: the empty one, every level, the same in each tint of the
/// eye, and the symbols in each of those.
const SHEET: usize = CHARACTERS;

/// Every character side by side over the ground, as RGBA; and its width.
pub fn sheet(ink: Ink) -> (Vec<u8>, usize) {
    let width = WIDTH * SHEET;
    // Every level of every ink, by the character it is.
    let inks: Vec<Ink> = std::iter::once(ink)
        .chain((0..TINTS).map(|tint| ink.tint(tint)))
        .collect();
    let presses: Vec<_> = inks.iter().map(|ink| ink.press()).collect();
    let mut px = Vec::with_capacity(width * HEIGHT * 4);
    for at in 0..width * HEIGHT {
        let (x, y) = (at % width, at / width);
        let (set, level) = match (x / WIDTH).checked_sub(1) {
            Some(i) => (i / RAMP.len(), i % RAMP.len()),
            None => {
                let [r, g, b] = ink.over([0; 3], 0);
                px.extend([r, g, b, 255]);
                continue;
            }
        };
        let [r, g, b] = if set < inks.len() {
            let coverage = RAMP[level][y][x % WIDTH].into();
            inks[set].over(inks[set].at(level, RAMP.len() - 1), presses[set](coverage))
        } else {
            let at = x / WIDTH - 1 - inks.len() * RAMP.len();
            let set = 1 + at % TINTS;
            let light = inks[set].at(1, 1);
            inks[set].over(light, presses[set](symbol(at / TINTS, x % WIDTH, y)))
        };
        px.extend([r, g, b, 255]);
    }
    (px, width)
}

thread_local! {
    /// The only one, made at the first frame. It is a few kilobytes, so it stays.
    static PAINTER: RefCell<Option<Painter>> = const { RefCell::new(None) };
}

/// `dot` is the size in pixels of a character's pixel.
///
/// # Safety
/// wlroots' context is current, with the buffer `view` describes bound to draw into.
pub unsafe fn paint(ink: Ink, dot: usize, plan: &Plan, view: &View) {
    PAINTER.with_borrow_mut(|painter| {
        if painter.is_none() {
            // SAFETY: the caller's promise.
            *painter = unsafe { Painter::new() };
        }
        if let Some(painter) = painter {
            // SAFETY: the caller's promise.
            unsafe { painter.paint(ink, dot, plan, view) };
        }
    });
}

/// The context is gone, and everything made in it.
pub fn lost() {
    PAINTER.set(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::WHITE;

    #[test]
    fn the_sheet_holds_every_character_over_the_ground() {
        let (px, width) = sheet(WHITE);
        assert_eq!(px.len(), width * HEIGHT * 4);
        let ink = |level: usize| -> u32 {
            (0..HEIGHT * WIDTH)
                .map(|i| u32::from(px[(i / WIDTH * width + level * WIDTH + i % WIDTH) * 4]))
                .sum()
        };
        assert_eq!(ink(0), 0);
        assert!((1..=RAMP.len()).all(|level| ink(level) > 0));
        assert!(ink(RAMP.len()) > 10 * ink(1));
        // The tints and the symbols.
        assert!((1..SHEET).all(|level| ink(level) > 0));
    }
}
