//! The C side of the crate: `compositor/lilith` includes `include/real_wall.h`, which mirrors this.
//!
//! Every pointer comes from Lilith's single thread. Functions accept a null wall and do nothing.

use std::ffi::c_void;
use std::slice;

use crate::gl::{self, View};
use crate::ink::Ink;
use crate::life::Feel;
use crate::plan::Rect;
use crate::scene::Object;
use crate::wall::Wall;

/// `rw_step` results.
const MOVING: u32 = 1;
const OBJECT: u32 = 2;
const SKY: u32 = 4;

/// In the order of the header.
fn object(object: u32) -> Object {
    match object {
        1 => Object::Planet,
        2 => Object::Eye,
        _ => Object::Ring,
    }
}

/// The colours of the wall under a palette; its roles are 0xRRGGBBAA, as Lilith keeps them. A clear
/// `wall` is none.
#[unsafe(no_mangle)]
pub extern "C" fn rw_ink(
    text: u32,
    accent: u32,
    muted: u32,
    ground: u32,
    wall: u32,
    inverted: bool,
) -> Ink {
    let wall = (wall & 0xff != 0).then_some(wall >> 8);
    Ink::of(
        text >> 8,
        accent >> 8,
        muted >> 8,
        ground >> 8,
        wall,
        inverted,
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn rw_new(kind: u32, width: u32, height: u32) -> *mut Wall {
    Box::into_raw(Box::new(Wall::new(
        object(kind),
        width as usize,
        height as usize,
    )))
}

/// # Safety
/// `wall` is null or came from `rw_new` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_free(wall: *mut Wall) {
    if !wall.is_null() {
        // SAFETY: made by Box::into_raw in rw_new, and the caller gives it up here.
        drop(unsafe { Box::from_raw(wall) });
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_configure(wall: *mut Wall, kind: u32, free: bool, ink: Ink) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.motion.free = free;
        wall.set_ink(ink);
        if !free && !wall.motion.moving() {
            wall.motion.halt();
        }
        if wall.object() != object(kind) {
            wall.set_object(object(kind));
        }
    }
}

/// Where the object moves on the output.
///
/// # Safety
/// `wall` came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_area(wall: *const Wall) -> Rect {
    // SAFETY: the caller's promise above.
    unsafe { wall.as_ref() }.map_or(Rect::default(), Wall::area)
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_push(wall: *mut Wall, dx: f64, dy: f64) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.push(dx, dy);
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_look(wall: *mut Wall, x: f64, y: f64) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.look(x, y);
    }
}

/// Where the iris is and its radius; false for an object without one.
///
/// # Safety
/// `wall` is null or came from `rw_new`; `iris` can be written.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_iris(wall: *const Wall, iris: *mut [f64; 3]) -> bool {
    // SAFETY: the caller's promise above.
    match unsafe { wall.as_ref() }.and_then(Wall::iris) {
        Some(at) => {
            // SAFETY: the caller's promise above.
            unsafe { iris.write(at) };
            true
        }
        None => false,
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_feel(
    wall: *mut Wall,
    x: f64,
    y: f64,
    away: f64,
    pull: f64,
    back: f64,
    own: f64,
) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.feel(Feel {
            out: [x, y],
            toward: 0.0,
            away,
            pull,
            back,
            own,
        });
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_wink(wall: *mut Wall, deep: f64) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.wink(deep);
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_zoom(wall: *mut Wall, zoom: f64, at_once: bool) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.motion.aim_zoom(zoom, at_once);
        if at_once {
            wall.shade();
        }
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_halt(wall: *mut Wall) {
    // SAFETY: the caller's promise above.
    if let Some(wall) = unsafe { wall.as_mut() } {
        wall.motion.halt();
    }
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_moving(wall: *const Wall) -> bool {
    // SAFETY: the caller's promise above.
    unsafe { wall.as_ref() }.is_some_and(Wall::moving)
}

/// Milliseconds until the next step that nothing but the wall itself asks for, 0 for never.
///
/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_pace(wall: *const Wall) -> u32 {
    // SAFETY: the caller's promise above.
    unsafe { wall.as_ref() }.map_or(0, |wall| wall.motion.pace())
}

/// # Safety
/// `wall` is null or came from `rw_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_step(wall: *mut Wall, now_ns: u64, period_ns: u64) -> u32 {
    // SAFETY: the caller's promise above.
    let Some(wall) = (unsafe { wall.as_mut() }) else {
        return 0;
    };
    let did = wall.step(now_ns, period_ns);
    [(did.moving, MOVING), (did.object, OBJECT), (did.sky, SKY)]
        .into_iter()
        .fold(0, |all, (is, flag)| if is { all | flag } else { all })
}

/// What a buffer lacks, as in `Lack`.
///
/// # Safety
/// `wall` came from `rw_new`. `buffer` is only a name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_behind(wall: *const Wall, buffer: *const c_void) -> u32 {
    // SAFETY: the caller's promise above.
    unsafe { wall.as_ref() }.map_or(0, |wall| wall.behind(buffer as usize) as u32)
}

/// Brings a buffer up to date.
///
/// # Safety
/// `wall` came from `rw_new`, both regions hold as many rectangles as they say, `view` is
/// readable, and wlroots' GL context is current with `buffer` bound to draw into.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rw_paint(
    wall: *mut Wall,
    buffer: *const c_void,
    visible: *const Rect,
    visible_len: usize,
    fresh: *const Rect,
    fresh_len: usize,
    view: *const View,
) {
    // SAFETY: the caller's promise above.
    let (Some(wall), Some(view), visible, fresh) = (unsafe {
        (
            wall.as_mut(),
            view.as_ref(),
            rects(visible, visible_len),
            rects(fresh, fresh_len),
        )
    }) else {
        return;
    };
    let plan = wall.plan(buffer as usize, visible, fresh);
    // SAFETY: the caller's promise above.
    unsafe { gl::paint(wall.ink(), wall.dot(), &plan, view) };
    wall.reuse(plan);
}

/// # Safety
/// `at` is null or holds `len` rectangles for as long as the result is used.
unsafe fn rects<'a>(at: *const Rect, len: usize) -> &'a [Rect] {
    if at.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: the caller's promise above.
    unsafe { slice::from_raw_parts(at, len) }
}

/// The renderer was replaced, and its context is gone with everything in it.
#[unsafe(no_mangle)]
pub extern "C" fn rw_lost() {
    gl::lost();
}
