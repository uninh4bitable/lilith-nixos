//! Handles, boxes and cameras, as the compositor hands them over. `include/spatial.h` mirrors them.

/// A window for as long as it lives: slot in the low 16 bits, generation above. A slot is used
/// again, a handle never is. Fits the 53 bits that JSON readers keep. 0 is no window.
pub type Handle = u64;

const SLOT_BITS: u32 = 16;
const SLOTS: usize = 1 << SLOT_BITS;

#[derive(Default)]
pub struct Handles {
    /// Generation per slot; odd while the slot is in use.
    slots: Vec<u32>,
    free: Vec<u16>,
}

impl Handles {
    pub fn add(&mut self) -> Handle {
        let slot = match self.free.pop() {
            Some(slot) => usize::from(slot),
            None if self.slots.len() < SLOTS => {
                self.slots.push(0);
                self.slots.len() - 1
            }
            None => return 0,
        };
        self.slots[slot] += 1;
        (u64::from(self.slots[slot]) << SLOT_BITS) | slot as u64
    }

    pub fn alive(&self, handle: Handle) -> bool {
        let slot = (handle & (SLOTS as u64 - 1)) as usize;
        handle != 0
            && self
                .slots
                .get(slot)
                .is_some_and(|&g| g & 1 == 1 && u64::from(g) == handle >> SLOT_BITS)
    }

    pub fn remove(&mut self, handle: Handle) -> bool {
        if !self.alive(handle) {
            return false;
        }
        let slot = (handle & (SLOTS as u64 - 1)) as usize;
        self.slots[slot] += 1;
        // A slot whose generations ran out is retired rather than repeated.
        if self.slots[slot] < u32::MAX - 1 {
            self.free.push(slot as u16);
        }
        true
    }
}

/// Where a window is. The box is on the canvas of `output`, independent of the camera.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub window: Handle,
    pub output: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Where an output looks.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub output: u32,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

/// The windows and cameras at one instant.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub places: Vec<Place>,
    pub views: Vec<View>,
    pub focus: Handle,
}

impl Scene {
    pub fn place(&self, window: Handle) -> Option<&Place> {
        self.places.iter().find(|p| p.window == window)
    }
}
