//! Tethers: two windows on one canvas that hang on each other by a limb. Unlike a group (Nexus) they
//! keep moving freely, and only what is drawn tight pulls. The limb itself is native/limb.

use std::fmt::Write;

use crate::chronos::Refusal;
use crate::scene::{Handle, Handles, Scene};

pub const MOST: usize = 8;
/// Between a window that was hauled in and the one that did it, in canvas units: room for the limb.
pub const BESIDE: f64 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tether {
    /// Never used again while the compositor runs.
    pub id: u32,
    /// The first is the one the limb grew out of.
    pub ends: [Handle; 2],
}

#[derive(Default)]
pub struct Tethers {
    list: Vec<Tether>,
    last_id: u32,
}

impl Tethers {
    pub fn list(&self) -> &[Tether] {
        &self.list
    }

    pub fn between(&self, a: Handle, b: Handle) -> Option<&Tether> {
        self.list
            .iter()
            .find(|t| t.ends == [a, b] || t.ends == [b, a])
    }

    pub fn bind(
        &mut self,
        handles: &Handles,
        scene: &Scene,
        a: Handle,
        b: Handle,
    ) -> Result<u32, Refusal> {
        if a == b || !handles.alive(a) || !handles.alive(b) {
            return Err(Refusal::BadWindow);
        }
        if let Some(t) = self.between(a, b) {
            return Ok(t.id);
        }
        let (Some(p), Some(q)) = (scene.place(a), scene.place(b)) else {
            return Err(Refusal::BadWindow);
        };
        if p.output != q.output {
            return Err(Refusal::Apart);
        }
        if self.list.len() == MOST {
            return Err(Refusal::Full);
        }
        self.last_id += 1;
        self.list.push(Tether {
            id: self.last_id,
            ends: [a, b],
        });
        Ok(self.last_id)
    }

    pub fn cut(&mut self, id: u32) -> Result<(), Refusal> {
        let i = self.list.iter().position(|t| t.id == id);
        self.list.remove(i.ok_or(Refusal::Nothing)?);
        Ok(())
    }

    pub fn window_gone(&mut self, window: Handle) {
        self.list.retain(|t| !t.ends.contains(&window));
    }

    /// Whether a chain of tethers leads from one to the other.
    pub fn tied(&self, a: Handle, b: Handle) -> bool {
        let mut seen = vec![a];
        let mut next = 0;
        while let Some(&at) = seen.get(next) {
            if at == b {
                return true;
            }
            next += 1;
            for t in &self.list {
                let [p, q] = t.ends;
                for (from, to) in [(p, q), (q, p)] {
                    if from == at && !seen.contains(&to) {
                        seen.push(to);
                    }
                }
            }
        }
        false
    }

    pub fn json(&self) -> String {
        let mut s = String::from("{\"version\":1,\"tethers\":[");
        for (i, t) in self.list.iter().enumerate() {
            let comma = if i == 0 { "" } else { "," };
            let _ = write!(s, "{comma}{{\"id\":{},\"windows\":{:?}}}", t.id, t.ends);
        }
        s.push_str("]}\n");
        s
    }
}

/// x, y, width, height.
pub type Box4 = [f64; 4];

fn shared(a: &Box4, b: &Box4) -> f64 {
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    w.max(0.0) * h.max(0.0)
}

/// Where `guest` lands when `host` hauls it in: beside it, in the view, clear of `taken`, on the side
/// it comes from if that is as good as another. Level with it as far as the view allows.
pub fn land(host: &Box4, guest: &Box4, view: &Box4, taken: &[Box4]) -> [f64; 2] {
    let [w, h] = [guest[2], guest[3]];
    let middle = |b: &Box4| [b[0] + b[2] / 2.0, b[1] + b[3] / 2.0];
    let (at, from) = (middle(host), middle(guest));
    // A window larger than the view keeps its corner in it.
    let within = |v: f64, lo: f64, size: f64, most: f64| v.min(lo + most - size).max(lo);
    let level_x = within(from[0] - w / 2.0, host[0] - w * 0.5, w, host[2] + w);
    let level_y = within(from[1] - h / 2.0, host[1] - h * 0.5, h, host[3] + h);
    let level = [
        within(level_x, view[0], w, view[2]),
        within(level_y, view[1], h, view[3]),
    ];
    let sides = [
        ([host[0] - BESIDE - w, level[1]], [-1.0, 0.0]),
        ([host[0] + host[2] + BESIDE, level[1]], [1.0, 0.0]),
        ([level[0], host[1] - BESIDE - h], [0.0, -1.0]),
        ([level[0], host[1] + host[3] + BESIDE], [0.0, 1.0]),
    ];
    let far = (from[0] - at[0]).hypot(from[1] - at[1]).max(1.0);
    let mut best = (f64::INFINITY, [guest[0], guest[1]]);
    for (place, side) in sides {
        // Better a little over the host than out of sight.
        let place = [
            within(place[0], view[0], w, view[2]),
            within(place[1], view[1], h, view[3]),
        ];
        let b = [place[0], place[1], w, h];
        let area = (w * h).max(1.0);
        let hidden = 1.0 - shared(&b, view) / area;
        let covers = shared(&b, host) / area.min(host[2] * host[3]).max(1.0);
        let crowds: f64 = taken.iter().map(|t| shared(&b, t)).sum::<f64>() / area;
        let turns = 1.0 - (side[0] * (from[0] - at[0]) + side[1] * (from[1] - at[1])) / far;
        let cost = 6.0 * hidden + 8.0 * covers + 1.2 * crowds + 0.15 * turns;
        if cost < best.0 - 1e-9 {
            best = (cost, place);
        }
    }
    best.1.map(f64::round)
}
