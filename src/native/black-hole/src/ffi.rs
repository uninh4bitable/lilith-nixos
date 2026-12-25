//! The C interface: include/black_hole.h is the other half.

use std::slice;
use std::sync::Mutex;

use crate::geodesic::CAUGHT;
use crate::gl::{Painter, Place};
use crate::hole::{Felt, Hole};
use crate::room;
use real_wall::ink::Ink;

macro_rules! with {
    ($it:ident, $or:expr, $do:expr) => {
        // SAFETY: null or from bh_new, as every function here asks of its caller.
        match unsafe { $it.as_mut() } {
            Some($it) => $do,
            None => $or,
        }
    };
}

/// What the last hole drew with, for the next one.
static REST: Mutex<Option<Painter>> = Mutex::new(None);

pub struct BlackHole {
    hole: Hole,
    painter: Painter,
}

fn rest() -> std::sync::MutexGuard<'static, Option<Painter>> {
    REST.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Null if the GPU cannot draw it. `windows` is null for the cards, `pointer` when it is elsewhere, `iris` for a hole
/// out of nothing.
///
/// # Safety
/// wlroots' context is current, as in every function here that says so in the header. The pointers
/// hold as many numbers as the header says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_new(
    width: f64,
    height: f64,
    windows: *const [f64; 4],
    pointer: *const [f64; 2],
    iris: *const [f64; 3],
) -> *mut BlackHole {
    // SAFETY: the caller's promise above.
    let (windows, pointer, iris) =
        unsafe { (windows.as_ref(), pointer.as_ref(), iris.as_ref().copied()) };
    let size = [width.max(200.0), height.max(200.0)];
    let place = Hole::choose(size, windows.copied(), pointer.copied(), iris);
    let ready = rest().take();
    // SAFETY: the caller's promise above.
    match ready.or_else(|| unsafe { Painter::new() }) {
        Some(painter) => Box::into_raw(Box::new(BlackHole {
            hole: Hole::new(size, place, iris, windows.is_none()),
            painter,
        })),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// The context is current; `it` came from `bh_new` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_free(it: *mut BlackHole) {
    if it.is_null() {
        return;
    }
    // SAFETY: made by Box::into_raw in bh_new, and the caller gives it up here, with the context.
    unsafe {
        let mut painter = Box::from_raw(it).painter;
        painter.clear();
        if let Some(other) = rest().replace(painter) {
            other.free();
        }
    }
}

/// The renderer goes, and what GL had with it.
///
/// # Safety
/// The context is current, or `lost`: then there is nothing left to give back.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_forget(lost: bool) {
    if let Some(painter) = rest().take()
        && !lost
    {
        // SAFETY: the caller's promise above.
        unsafe { painter.free() };
    }
}

/// # Safety
/// `it` is null or came from `bh_new`; `windows` holds `many` times four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_standing(it: *mut BlackHole, windows: *const [f64; 4], many: usize) {
    with!(it, (), {
        it.hole.standing.clear();
        if !windows.is_null() {
            // SAFETY: the caller's promise above.
            let all = unsafe { slice::from_raw_parts(windows, many) };
            it.hole.standing.extend_from_slice(all);
        }
    })
}

/// # Safety
/// `it` is null or came from `bh_new`; `iris` is null or holds three numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_home(it: *mut BlackHole, iris: *const [f64; 3]) {
    // SAFETY: the caller's promise above.
    let iris = unsafe { iris.as_ref() };
    with!(
        it,
        (),
        if it.hole.home.is_some() && iris.is_some() {
            it.hole.home = iris.copied()
        }
    )
}

/// # Safety
/// `it` is null or came from `bh_new`; `window` holds four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_add(
    it: *mut BlackHole,
    key: u64,
    window: *const [f64; 4],
    out: bool,
    wait: f64,
) {
    // SAFETY: the caller's promise above.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    with!(it, (), it.hole.add(key, *window, out, wait))
}

/// # Safety
/// The context is current; `it` is null or came from `bh_new`; `from` is a framebuffer of that size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_picture(
    it: *mut BlackHole,
    key: u64,
    from: u32,
    width: i32,
    height: i32,
) {
    with!(
        it,
        (),
        if let Some(sheet) = it.hole.sheet(key) {
            // SAFETY: the caller's promise above.
            unsafe { it.painter.sheet_picture(sheet, from, [width, height]) }
        }
    )
}

/// # Safety
/// `it` is null or came from `bh_new`; `window` holds four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_follow(it: *mut BlackHole, key: u64, window: *const [f64; 4]) {
    // SAFETY: the caller's promise above.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    with!(it, (), it.hole.follow(key, *window))
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_turn(it: *mut BlackHole, key: u64, out: bool) -> bool {
    with!(it, false, it.hole.turn(key, out))
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_state(it: *mut BlackHole, key: u64) -> u32 {
    with!(it, 0, it.hole.state(key) as u32)
}

/// # Safety
/// The context is current; `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_drop(it: *mut BlackHole, key: u64) {
    with!(it, (), {
        it.hole.remove(key);
        // SAFETY: the caller's promise above.
        unsafe { it.painter.sheet_drop(key) }
    })
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_step(it: *mut BlackHole, seconds: f64) -> bool {
    with!(it, false, it.hole.step(seconds.clamp(0.0, 0.1)))
}

/// # Safety
/// `it` is null or came from `bh_new`; `felt` can be written.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_felt(it: *mut BlackHole, felt: *mut Felt) {
    // SAFETY: the caller's promise above.
    with!(it, (), unsafe { felt.write(it.hole.felt()) })
}

/// # Safety
/// `it` is null or came from `bh_new`; `place` holds three numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_where(it: *mut BlackHole, place: *mut [f64; 3]) {
    with!(it, (), {
        let look = it.hole.look();
        // SAFETY: the caller's promise above.
        unsafe { place.write([look.at[0], look.at[1], look.size * CAUGHT]) }
    })
}

/// # Safety
/// `it` is null or came from `bh_new`; `reach` holds four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_reach(it: *mut BlackHole, reach: *mut [i32; 4]) {
    // SAFETY: the caller's promise above.
    with!(it, (), unsafe {
        reach.write(it.hole.reach().map(|v| v.clamp(-1e6, 1e6) as i32))
    })
}

/// # Safety
/// The context is current with the buffer of `place` bound to draw into; `it` is null or came from
/// `bh_new`; `ink` is one and `clip` holds four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_paint(
    it: *mut BlackHole,
    place: *const Place,
    ink: *const Ink,
    clip: *const [i32; 4],
) {
    // SAFETY: the caller's promise above.
    let (Some(place), Some(ink), Some(clip)) =
        (unsafe { (place.as_ref(), ink.as_ref(), clip.as_ref()) })
    else {
        return;
    };
    // SAFETY: the caller's promise above.
    with!(it, (), unsafe {
        it.painter.paint(&it.hole, *ink, place, *clip)
    })
}

/// # Safety
/// The context is current; `it` is null or came from `bh_new`; `from` is a framebuffer of that size,
/// and `text` holds `text_width` x `text_height` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_card(
    it: *mut BlackHole,
    key: u64,
    from: u32,
    width: i32,
    height: i32,
    text: *const u8,
    text_width: i32,
    text_height: i32,
) {
    if text.is_null() || width < 1 || height < 1 || text_width < 1 || text_height < 1 {
        return;
    }
    with!(it, (), {
        // As large as fits beside its neighbours, whatever its shape.
        let most = [0.155 * it.hole.size[0], 0.175 * it.hole.size[1]];
        let part = (most[0] / f64::from(width))
            .min(most[1] / f64::from(height))
            .min(1.0);
        let shown = [width, height].map(|v| (f64::from(v) * part).max(24.0));
        // SAFETY: the caller's promise above.
        unsafe {
            let text = slice::from_raw_parts(text, (text_width * text_height) as usize);
            it.painter.card_picture(
                key,
                from,
                [width, height],
                shown[0] * 1.5,
                text,
                [text_width, text_height],
            );
        }
        it.hole
            .cards
            .add(key, shown, [text_width, text_height].map(f64::from));
    })
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_cards_close(it: *mut BlackHole) {
    with!(it, (), it.hole.cards.open = false)
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_card_at(it: *mut BlackHole, x: f64, y: f64) -> u64 {
    with!(
        it,
        0,
        it.hole
            .cards
            .hit([x, y], it.hole.size, it.hole.heart(), it.hole.look())
            .unwrap_or(0)
    )
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_card_choose(it: *mut BlackHole, key: u64) {
    with!(
        it,
        (),
        it.hole.cards.choose((key != 0).then_some(key), true)
    )
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_card_next(it: *mut BlackHole, step: i32) -> u64 {
    with!(it, 0, {
        let next = it.hole.cards.next(step);
        it.hole.cards.choose(next, true);
        next.unwrap_or(0)
    })
}

/// # Safety
/// `it` is null or came from `bh_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_card_chosen(it: *mut BlackHole) -> u64 {
    with!(it, 0, it.hole.cards.pick.unwrap_or(0))
}

/// # Safety
/// `view` holds four numbers, `block` and `taken` as many times four as they say (null for none), and
/// `shift` can be written.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bh_settle(
    view: *const [f64; 4],
    block: *const [f64; 4],
    blocks: usize,
    taken: *const [f64; 4],
    takens: usize,
    shift: *mut [f64; 2],
) {
    let list = |from: *const [f64; 4], n: usize| match n {
        0 => &[][..],
        // SAFETY: the caller's promise above.
        _ => unsafe { slice::from_raw_parts(from, n) },
    };
    // SAFETY: the caller's promise above.
    unsafe {
        shift.write(room::settle(
            *view,
            list(block, blocks),
            list(taken, takens),
        ))
    }
}
