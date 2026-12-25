//! The C interface: include/limb.h is the other half.

use std::slice;

use crate::limb::{Around, Hand, Life, Limb, Point, Window, between};
use crate::mesh::{BOXES, Reach, VERTICES, Vertex, View, mesh};

#[repr(C)]
pub struct RawAround {
    windows: [Window; 2],
    inset: [f64; 2],
    goal: Point,
    limit: f64,
    hand: Point,
    speed: Point,
    drift: Point,
    here: bool,
    calm: bool,
    sink: bool,
}

impl RawAround {
    fn read(&self) -> Around {
        Around {
            windows: self.windows,
            inset: self.inset,
            goal: self.goal,
            limit: self.limit,
            hand: self.here.then_some(Hand {
                at: self.hand,
                speed: self.speed,
            }),
            drift: self.drift,
            calm: self.calm,
            sink: self.sink,
        }
    }
}

macro_rules! with {
    ($it:ident, $or:expr, $do:expr) => {
        // SAFETY: null or from lb_new, as every function here asks of its caller.
        match unsafe { $it.as_mut() } {
            Some($it) => $do,
            None => $or,
        }
    };
}

/// # Safety
/// `window` holds four numbers and `toward` two.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_new(
    seed: u32,
    window: *const Window,
    inset: f64,
    toward: *const Point,
) -> *mut Limb {
    // SAFETY: the caller's promise above.
    let (window, toward) = unsafe { (&*window, *toward) };
    Box::into_raw(Box::new(Limb::new(seed, window, inset, toward)))
}

/// # Safety
/// `it` came from `lb_new` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_free(it: *mut Limb) {
    if !it.is_null() {
        // SAFETY: made by Box::into_raw in lb_new, and the caller gives it up here.
        drop(unsafe { Box::from_raw(it) });
    }
}

/// # Safety
/// `it` is null or from `lb_new`, here and below; `window` holds four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_bind(it: *mut Limb, window: *const Window) {
    // SAFETY: the caller's promise above.
    with!(it, (), it.bind(unsafe { &*window }));
}

/// # Safety
/// See `lb_bind`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_release(it: *mut Limb, end: u32) {
    with!(it, (), it.release((end & 1) as usize));
}

/// # Safety
/// See `lb_bind`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_lump(it: *mut Limb, from: u32, size: f64) {
    with!(it, (), it.lump((from & 1) as usize, size));
}

/// # Safety
/// See `lb_bind`; `around` may be read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_step(it: *mut Limb, seconds: f64, around: *const RawAround) -> bool {
    // SAFETY: the caller's promise above.
    with!(it, false, it.step(seconds, &unsafe { &*around }.read()))
}

/// # Safety
/// See `lb_step`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_settle(it: *mut Limb, around: *const RawAround) {
    // SAFETY: the caller's promise above.
    with!(it, (), it.settle(&unsafe { &*around }.read()));
}

/// # Safety
/// See `lb_bind`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_creep(it: *mut Limb, seconds: f64) {
    with!(it, (), it.creep += seconds.clamp(0.0, 0.1));
}

/// # Safety
/// See `lb_bind`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_over(it: *mut Limb) -> bool {
    with!(it, true, it.life == Life::Over)
}

/// # Safety
/// See `lb_bind`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_distance(it: *mut Limb, x: f64, y: f64) -> f64 {
    with!(it, f64::INFINITY, it.distance([x, y]))
}

/// # Safety
/// `windows` holds two boxes, `inset` two numbers; `ends` takes two points.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_between(
    windows: *const [Window; 2],
    inset: *const [f64; 2],
    ends: *mut [Point; 2],
) -> f64 {
    // SAFETY: the caller's promise above.
    unsafe {
        let (at, far) = between(&*windows, *inset);
        ends.write(at);
        far
    }
}

/// # Safety
/// See `lb_bind`; `out` takes `LB_VERTICES`, `boxes` takes `LB_BOXES`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lb_mesh(
    it: *mut Limb,
    view: *const View,
    own: u32,
    out: *mut Vertex,
    boxes: *mut [Reach; BOXES],
) -> usize {
    with!(it, 0, {
        let mut strip = Vec::with_capacity(VERTICES);
        // SAFETY: the caller's promise above.
        unsafe {
            boxes.write(mesh(it, *view, own as u8, &mut strip));
            let n = strip.len().min(VERTICES);
            slice::from_raw_parts_mut(out, n).copy_from_slice(&strip[..n]);
            n
        }
    })
}
