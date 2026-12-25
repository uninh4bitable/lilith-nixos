//! Nexus and Synapse: windows that belong together.
//!
//! A window is in one group at most and a group holds windows only, so there are no cycles to
//! guard against. The offsets between members are simply where they are: the compositor moves a
//! group as one body and nothing is stored twice. A group of one is none.

use std::fmt::Write;

use crate::chronos::Refusal;
use crate::scene::{Handle, Handles, Place, Scene};

pub const VERSION: u32 = 1;
pub const MAX_NAME: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// Never used again while the compositor runs.
    pub id: u32,
    pub name: String,
    /// The first leads: the symbol of a folded group stands where it is.
    pub members: Vec<Handle>,
    pub folded: bool,
}

#[derive(Default)]
pub struct Nexus {
    groups: Vec<Group>,
    last_id: u32,
    /// Counts the changes, so that a reader knows whether it missed one.
    revision: u64,
    /// Changes nobody has read yet: one line of JSON each.
    events: String,
}

/// Letters, digits and a few signs: nothing that JSON or a request line would have to escape.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl Nexus {
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn of(&self, window: Handle) -> Option<&Group> {
        self.groups.iter().find(|g| g.members.contains(&window))
    }

    fn index(&self, id: u32) -> Result<usize, Refusal> {
        self.groups
            .iter()
            .position(|g| g.id == id)
            .ok_or(Refusal::Nothing)
    }

    pub fn take_events(&mut self) -> String {
        std::mem::take(&mut self.events)
    }

    fn changed(&mut self, index: usize) {
        self.revision += 1;
        let _ = write!(
            self.events,
            "{{\"event\":\"nexus\",\"version\":{VERSION},\"revision\":{},\"group\":",
            self.revision
        );
        write_group(&mut self.events, &self.groups[index]);
        self.events.push_str("}\n");
    }

    fn drop_group(&mut self, index: usize) {
        let id = self.groups.remove(index).id;
        self.revision += 1;
        let _ = writeln!(
            self.events,
            "{{\"event\":\"nexus\",\"version\":{VERSION},\"revision\":{},\"removed\":{id}}}",
            self.revision
        );
    }

    /// Bring windows together. Those already in groups bring their groups along; the group of the
    /// first keeps its ID, its name and its leader.
    pub fn link(
        &mut self,
        handles: &Handles,
        scene: &Scene,
        windows: &[Handle],
    ) -> Result<u32, Refusal> {
        let mut members: Vec<Handle> = Vec::new();
        for &window in windows {
            if !handles.alive(window) {
                return Err(Refusal::BadWindow);
            }
            let kin = self.of(window).map_or(vec![window], |g| g.members.clone());
            for w in kin {
                if !members.contains(&w) {
                    members.push(w);
                }
            }
        }
        // One canvas: a group that spans two could be neither moved nor folded as one.
        let places: Option<Vec<&Place>> = members.iter().map(|&w| scene.place(w)).collect();
        let places = places.ok_or(Refusal::BadWindow)?;
        if members.len() < 2 {
            return Err(Refusal::Nothing);
        }
        if places.iter().any(|p| p.output != places[0].output) {
            return Err(Refusal::Apart);
        }
        let first = self.of(windows[0]).map(|g| g.id);
        let kept = first.or_else(|| windows.iter().find_map(|&w| self.of(w)).map(|g| g.id));
        for i in (0..self.groups.len()).rev() {
            let g = &self.groups[i];
            if Some(g.id) != kept && g.members.iter().any(|w| members.contains(w)) {
                self.drop_group(i);
            }
        }
        let index = if let Some(id) = kept {
            let index = self.index(id)?;
            let g = &mut self.groups[index];
            let lead = g.members[0];
            if g.members.len() == members.len() {
                return Ok(id);
            }
            members.sort_by_key(|&w| w != lead);
            g.members = members;
            // The windows just named are in view; hiding them would look like losing them.
            g.folded = false;
            index
        } else {
            self.last_id += 1;
            self.groups.push(Group {
                id: self.last_id,
                name: String::new(),
                members,
                folded: false,
            });
            self.groups.len() - 1
        };
        self.changed(index);
        Ok(self.groups[index].id)
    }

    /// Take a window out. What is left of a pair is no group.
    pub fn unlink(&mut self, window: Handle) -> Result<(), Refusal> {
        let index = self
            .groups
            .iter()
            .position(|g| g.members.contains(&window))
            .ok_or(Refusal::Nothing)?;
        let g = &mut self.groups[index];
        g.members.retain(|&w| w != window);
        if g.members.len() < 2 {
            self.drop_group(index);
        } else {
            self.changed(index);
        }
        Ok(())
    }

    pub fn dissolve(&mut self, id: u32) -> Result<(), Refusal> {
        let index = self.index(id)?;
        self.drop_group(index);
        Ok(())
    }

    /// Hide the group behind its symbol, or show it. Every member has to be on the canvas to be
    /// hidden: one in fullscreen is not in `scene`.
    pub fn fold(&mut self, scene: &Scene, id: u32, folded: bool) -> Result<(), Refusal> {
        let index = self.index(id)?;
        let members = &self.groups[index].members;
        if folded && members.iter().any(|&w| scene.place(w).is_none()) {
            return Err(Refusal::BadWindow);
        }
        if self.groups[index].folded != folded {
            self.groups[index].folded = folded;
            self.changed(index);
        }
        Ok(())
    }

    pub fn rename(&mut self, id: u32, name: &str) -> Result<(), Refusal> {
        if !valid_name(name) {
            return Err(Refusal::BadName);
        }
        let index = self.index(id)?;
        if self.groups[index].name != name {
            name.clone_into(&mut self.groups[index].name);
            self.changed(index);
        }
        Ok(())
    }

    pub fn json(&self) -> String {
        let mut s = format!(
            "{{\"version\":{VERSION},\"revision\":{},\"groups\":[",
            self.revision
        );
        for (i, g) in self.groups.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            write_group(&mut s, g);
        }
        s.push_str("]}\n");
        s
    }
}

fn write_group(s: &mut String, g: &Group) {
    let _ = write!(
        s,
        "{{\"id\":{},\"name\":\"{}\",\"folded\":{},\"windows\":{:?}}}",
        g.id, g.name, g.folded, g.members
    );
}

/// The box around all of `windows`, or nothing if none is on the canvas.
pub fn bounds(scene: &Scene, windows: &[Handle]) -> Option<Place> {
    let mut places = windows.iter().filter_map(|&w| scene.place(w));
    let first = *places.next()?;
    Some(places.fold(first, |b, p| {
        let (x, y) = (b.x.min(p.x), b.y.min(p.y));
        Place {
            x,
            y,
            width: (b.x + b.width).max(p.x + p.width) - x,
            height: (b.y + b.height).max(p.y + p.height) - y,
            ..b
        }
    }))
}
