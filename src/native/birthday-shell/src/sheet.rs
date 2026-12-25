//! A surface of the compositor with characters on it. Two buffers of shared memory; a frame paints
//! the cells that differ from what its buffer holds, and reports those that differ on the screen.
use crate::grid::*;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};
use std::os::fd::AsFd;
use std::rc::Rc;
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_callback::WlCallback,
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::ExtSessionLockSurfaceV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1;

struct Buffer {
    wl: WlBuffer,
    pixels: *mut u32,
    holds: Vec<Cell>,
    busy: bool,
}

/// What the compositor takes the surface for.
pub trait Role {
    fn end(&self);
}
impl Role for ZwlrLayerSurfaceV1 {
    fn end(&self) {
        self.destroy();
    }
}
impl Role for ExtSessionLockSurfaceV1 {
    fn end(&self) {
        self.destroy();
    }
}

/// Who hears of the buffers and the frames: the shell, or the lock screen.
pub trait Hears:
    Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, ()> + Dispatch<WlCallback, WlSurface> + 'static
{
}
impl<
    T: Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, ()> + Dispatch<WlCallback, WlSurface> + 'static,
> Hears for T
{
}

pub struct Sheet<R: Role = ZwlrLayerSurfaceV1> {
    pub surface: WlSurface,
    pub layer: R,
    pub grid: Grid,
    /// In pixels. The last characters of a row may be cut.
    size: (usize, usize),
    /// What the cells that are `PICTURE` show.
    pub picture: Rc<Picture>,
    pub configured: bool,
    /// Nothing shows through it, whatever the cells say.
    pub solid: bool,
    /// The compositor has shown the last frame and wants another.
    pub ready: bool,
    pub dirty: bool,
    /// It has time until its next frame. Then it asks only now and then whether the last one was shown,
    /// which is how it learns that nobody sees it: every answer would wake it up.
    pub calm: bool,
    asked: u8,
    shown: Vec<Cell>,
    buffers: Vec<Buffer>,
}

/// What is new on the sheet, in characters: left, top, right, foot. The compositor uploads every piece
/// of it on its own, so rows that lie together go together, unless that is much more than they are.
#[derive(Default)]
struct News {
    rect: [usize; 4],
    sum: usize,
}

impl News {
    /// Takes another one in. What it was until then, if they do not go together.
    fn add(&mut self, new: [usize; 4]) -> Option<[usize; 4]> {
        let size = |r: [usize; 4]| (r[2] - r[0]) * (r[3] - r[1]);
        let old = self.rect;
        let both = [
            old[0].min(new[0]),
            old[1].min(new[1]),
            old[2].max(new[2]),
            old[3].max(new[3]),
        ];
        let sum = self.sum + size(new);
        if self.sum > 0 && 2 * size(both) <= 3 * sum {
            (self.rect, self.sum) = (both, sum);
            return None;
        }
        (self.rect, self.sum) = (new, size(new));
        (size(old) > 0).then_some(old)
    }
}

fn damage(surface: &WlSurface, [left, top, right, foot]: [usize; 4]) {
    surface.damage_buffer(
        (left * CW) as i32,
        (top * CH) as i32,
        ((right - left) * CW) as i32,
        ((foot - top) * CH) as i32,
    );
}

impl<R: Role> Sheet<R> {
    pub fn new(surface: WlSurface, layer: R, w: usize, h: usize) -> Self {
        Self {
            surface,
            layer,
            grid: Grid::new(w, h),
            size: (w * CW, h * CH),
            picture: Rc::default(),
            configured: false,
            solid: false,
            ready: true,
            dirty: true,
            calm: false,
            asked: 0,
            shown: vec![],
            buffers: vec![],
        }
    }

    fn drop_buffers(&mut self) {
        let size = self.size.0 * self.size.1 * 4;
        for b in self.buffers.drain(..) {
            b.wl.destroy();
            // SAFETY: mapped in `add` with this size, and nothing keeps the pointer.
            let _ = unsafe { munmap(b.pixels.cast(), size) };
        }
    }

    fn add<D: Hears>(&mut self, shm: &WlShm, qh: &QueueHandle<D>) -> rustix::io::Result<()> {
        let (w, h) = self.size;
        let size = w * h * 4;
        let fd = memfd_create("birthday", MemfdFlags::CLOEXEC)?;
        ftruncate(&fd, size as u64)?;
        // SAFETY: a new shared mapping of a file of this size.
        let pixels = unsafe {
            mmap(
                std::ptr::null_mut(),
                size,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &fd,
                0,
            )?
        };
        let pool = shm.create_pool(fd.as_fd(), size as i32, qh, ());
        let wl = pool.create_buffer(
            0,
            w as i32,
            h as i32,
            (w * 4) as i32,
            if self.solid {
                Format::Xrgb8888
            } else {
                Format::Argb8888
            },
            qh,
            (),
        );
        pool.destroy();
        // A new file is all zeros, which is what the empty cell paints.
        self.buffers.push(Buffer {
            wl,
            pixels: pixels.cast(),
            holds: vec![Cell::default(); self.grid.cells.len()],
            busy: false,
        });
        Ok(())
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if (w, h) != (self.grid.w, self.grid.h) {
            self.drop_buffers();
            self.shown.clear();
            self.grid = Grid::new(w, h);
            self.size = (w * CW, h * CH);
        }
        self.dirty = true;
    }

    /// To so many pixels, for a surface that is not asked how large it wants to be.
    pub fn fit(&mut self, w: usize, h: usize) {
        if (w, h) != self.size {
            self.resize(0, 0);
            self.grid = Grid::new(w.div_ceil(CW), h.div_ceil(CH));
            self.size = (w, h);
        }
        self.dirty = true;
    }

    pub fn released(&mut self, wl: &WlBuffer) {
        if let Some(b) = self.buffers.iter_mut().find(|b| b.wl.id() == wl.id()) {
            b.busy = false;
        }
    }

    /// Shows the grid. Nothing is sent when no cell of it changed. False if there was no buffer to
    /// draw it in: then it is still to be done.
    pub fn show<D: Hears>(
        &mut self,
        shm: &WlShm,
        qh: &QueueHandle<D>,
        inks: &Palette,
        all: bool,
    ) -> bool {
        self.dirty = false;
        let (w, h, (wide, high)) = (self.grid.w, self.grid.h, self.size);
        let first = self.shown.len() != w * h;
        if first {
            self.shown = vec![Cell::default(); w * h];
        }
        if !first && !all && self.grid.cells == self.shown {
            return true;
        }
        let slot = match self.buffers.iter().position(|b| !b.busy) {
            Some(i) => i,
            None if self.buffers.len() < 3 && self.add(shm, qh).is_ok() => self.buffers.len() - 1,
            None => {
                self.dirty = true;
                return false;
            }
        };
        let buffer = &mut self.buffers[slot];
        // SAFETY: the mapping is this long, and the compositor has released it.
        let pixels = unsafe { std::slice::from_raw_parts_mut(buffer.pixels, wide * high) };
        let mut news = News::default();
        for row in 0..h {
            let mut span: Option<(usize, usize)> = None;
            for col in 0..w {
                let i = row * w + col;
                let cell = self.grid.cells[i];
                if all || buffer.holds[i] != cell {
                    paint(pixels, wide, (col, row), cell, inks, &self.picture);
                    buffer.holds[i] = cell;
                }
                if all || first || self.shown[i] != cell {
                    span = Some((span.map_or(col, |s| s.0), col));
                }
            }
            if let Some((a, b)) = span
                && let Some(done) = news.add([a, row, b + 1, row + 1])
            {
                damage(&self.surface, done);
            }
        }
        damage(&self.surface, news.rect);
        if all {
            for (i, b) in self.buffers.iter_mut().enumerate() {
                if i != slot {
                    // Other inks: nothing it holds is right any more.
                    b.holds.fill(Cell {
                        part: 9,
                        ..Cell::default()
                    });
                }
            }
        }
        self.shown.copy_from_slice(&self.grid.cells);
        self.buffers[slot].busy = true;
        self.surface.attach(Some(&self.buffers[slot].wl), 0, 0);
        self.asked = if self.calm { (self.asked + 1) % 8 } else { 0 };
        if self.asked == 0 {
            self.surface.frame(qh, self.surface.clone());
            self.ready = false;
        }
        self.surface.commit();
        true
    }
}

impl<R: Role> Drop for Sheet<R> {
    fn drop(&mut self) {
        self.drop_buffers();
        self.layer.end();
        self.surface.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever is new is told, and full rows of a bar in one piece.
    #[test]
    fn news() {
        let told = |rows: &[[usize; 4]]| {
            let mut news = News::default();
            let mut all: Vec<_> = rows.iter().filter_map(|r| news.add(*r)).collect();
            all.push(news.rect);
            all
        };
        let bar: Vec<_> = (0..11).map(|y| [y % 3, y, 100 - y % 4, y + 1]).collect();
        assert_eq!(told(&bar), [[0, 0, 100, 11]]);
        let apart = [
            [0, 0, 4, 1],
            [90, 1, 99, 2],
            [90, 2, 99, 3],
            [0, 30, 100, 31],
        ];
        assert_eq!(
            told(&apart),
            [[0, 0, 4, 1], [90, 1, 99, 3], [0, 30, 100, 31]]
        );
    }
}
