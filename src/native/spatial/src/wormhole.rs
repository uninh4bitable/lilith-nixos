//! Wormholes: two places on one canvas joined by a marker each. A window sent through one lands
//! at the free place nearest to the other end.

use std::fmt::Write;

use crate::chronos::{Plan, Refusal};
use crate::nexus::{Nexus, bounds};
use crate::room::escape;
use crate::scene::{Handle, Place, Scene};

pub const MOST: usize = 8;
/// How far below the marker a window lands, in canvas units.
const BELOW: i32 = 48;

/// A marker: the middle of its symbol.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct End {
    pub output: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wormhole {
    /// Never used again while the compositor runs.
    pub id: u32,
    pub ends: [End; 2],
}

#[derive(Default)]
pub struct Wormholes {
    list: Vec<Wormhole>,
    last_id: u32,
    /// The first end, waiting for the second.
    first: Option<End>,
}

impl Wormholes {
    pub fn list(&self) -> &[Wormhole] {
        &self.list
    }

    /// The first call sets one end, the second the other.
    pub fn mark(&mut self, end: End) -> Result<(), Refusal> {
        if self.list.len() == MOST {
            return Err(Refusal::Full);
        }
        let Some(first) = self.first else {
            self.first = Some(end);
            return Ok(());
        };
        if first.output != end.output {
            return Err(Refusal::Apart);
        }
        self.first = None;
        self.last_id += 1;
        self.list.push(Wormhole {
            id: self.last_id,
            ends: [first, end],
        });
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.first = None;
    }

    pub fn close(&mut self, id: u32) -> Result<(), Refusal> {
        let i = self.list.iter().position(|w| w.id == id);
        self.list.remove(i.ok_or(Refusal::Nothing)?);
        Ok(())
    }

    /// Where `window`, and its group with it, lands at an end. No other window moves.
    pub fn send(
        &self,
        scene: &Scene,
        nexus: &Nexus,
        id: u32,
        end: usize,
        window: Handle,
    ) -> Result<Plan, Refusal> {
        let hole = self.list.iter().find(|w| w.id == id);
        let to = hole.and_then(|w| w.ends.get(end)).ok_or(Refusal::Nothing)?;
        let members = nexus.of(window).map_or(vec![window], |g| g.members.clone());
        let around = bounds(scene, &members).ok_or(Refusal::BadWindow)?;
        // One in fullscreen is not in the scene, and a group goes whole or not at all.
        if members.iter().any(|&w| scene.place(w).is_none()) {
            return Err(Refusal::BadWindow);
        }
        if around.output != to.output {
            return Err(Refusal::Apart);
        }
        let dx = to.x - (around.x + around.width / 2);
        let dy = to.y + BELOW - around.y;
        let (inside, others): (Vec<Place>, Vec<Place>) = scene
            .places
            .iter()
            .partition(|p| members.contains(&p.window));
        let places: Vec<Place> = inside
            .iter()
            .map(|p| Place {
                x: p.x + dx,
                y: p.y + dy,
                ..*p
            })
            .collect();
        let (x, y) = escape(&places, &others).ok_or(Refusal::Nothing)?;
        Ok(Plan {
            places: places
                .iter()
                .map(|p| Place {
                    x: p.x + x as i32,
                    y: p.y + y as i32,
                    ..*p
                })
                .collect(),
            ..Plan::default()
        })
    }

    pub fn json(&self) -> String {
        let mut s = format!(
            "{{\"version\":1,\"half\":{},\"wormholes\":[",
            self.first.is_some()
        );
        for (i, w) in self.list.iter().enumerate() {
            let comma = if i == 0 { "" } else { "," };
            let [a, b] = w.ends;
            let _ = write!(
                s,
                "{comma}{{\"id\":{},\"ends\":[[{},{}],[{},{}]]}}",
                w.id, a.x, a.y, b.x, b.y
            );
        }
        s.push_str("]}\n");
        s
    }
}
