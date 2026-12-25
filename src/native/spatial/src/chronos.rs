//! Chronos: propose, confirm and undo.
//!
//! One gesture is one operation, from the press to the last window it pushed coming to rest. An
//! operation keeps only what changed. Looking around the canvas changes no layout and is not an
//! operation, like moving the cursor in an editor.

use std::mem::size_of;

use crate::nexus::valid_name;
use crate::scene::{Handle, Handles, Place, Scene, View};

pub const MAX_OPS: usize = 64;
pub const MAX_BYTES: usize = 2 << 20;
pub const MAX_POINTS: usize = 32;

/// What the compositor is to do. Windows that are gone never appear in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub places: Vec<Place>,
    /// Cameras the gesture itself had moved, or where it was made when `views_moved` is false.
    pub views: Vec<View>,
    pub views_moved: bool,
    /// 0 when the focus is to stay.
    pub focus: Handle,
}

#[derive(Clone, Debug)]
struct Change {
    from: Place,
    to: Place,
}

#[derive(Clone, Debug)]
struct Op {
    changes: Vec<Change>,
    views_from: Vec<View>,
    views_to: Vec<View>,
    views_moved: bool,
    focus_from: Handle,
    focus_to: Handle,
}

impl Op {
    fn between(from: &Scene, to: &Scene) -> Option<Self> {
        let mut changes: Vec<Change> = from
            .places
            .iter()
            .filter_map(|&from| {
                let to = *to.place(from.window)?;
                (from != to).then_some(Change { from, to })
            })
            .collect();
        if changes.is_empty() {
            return None;
        }
        changes.shrink_to_fit();
        let views_moved = from.views != to.views;
        // An output whose camera the gesture left alone may be looking elsewhere by now.
        let kept = |views: &[View], other: &[View]| {
            let changed = |v: &&View| !views_moved || !other.contains(v);
            views.iter().filter(changed).copied().collect()
        };
        Some(Self {
            changes,
            views_from: kept(&from.views, &to.views),
            views_to: kept(&to.views, &from.views),
            views_moved,
            focus_from: from.focus,
            focus_to: to.focus,
        })
    }

    fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.changes.capacity() * size_of::<Change>()
            + (self.views_from.capacity() + self.views_to.capacity()) * size_of::<View>()
    }

    fn plan(&self, back: bool) -> Plan {
        let pick = |c: &Change| if back { c.from } else { c.to };
        Plan {
            places: self.changes.iter().map(pick).collect(),
            views: if back {
                &self.views_from
            } else {
                &self.views_to
            }
            .clone(),
            views_moved: self.views_moved,
            focus: match (self.focus_from == self.focus_to, back) {
                (true, _) => 0,
                (false, true) => self.focus_from,
                (false, false) => self.focus_to,
            },
        }
    }

    /// Forget a closed window. False when nothing is left to undo.
    fn forget(&mut self, window: Handle) -> bool {
        self.changes.retain(|c| c.from.window != window);
        for focus in [&mut self.focus_from, &mut self.focus_to] {
            if *focus == window {
                *focus = 0;
            }
        }
        !self.changes.is_empty()
    }
}

struct Point {
    name: String,
    scene: Scene,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A gesture is under way.
    Busy,
    /// Nothing to undo, redo, confirm or no such point.
    Nothing,
    /// A window of the request is not alive, twice in it, or has no area.
    BadWindow,
    BadName,
    /// `MAX_POINTS` reached.
    Full,
    /// Windows of different outputs cannot be a group.
    Apart,
}

#[derive(Default)]
pub struct Chronos {
    pub handles: Handles,
    /// Oldest first; `ops[done..]` can be redone.
    ops: Vec<Op>,
    done: usize,
    start: Option<Scene>,
    proposal: Option<Plan>,
    points: Vec<Point>,
}

impl Chronos {
    pub fn window_gone(&mut self, window: Handle) {
        if !self.handles.remove(window) {
            return;
        }
        let done = self.done;
        let mut index = 0;
        self.ops.retain_mut(|op| {
            let keep = op.forget(window);
            if !keep && index < done {
                self.done -= 1;
            }
            index += 1;
            keep
        });
        self.points.retain_mut(|p| {
            p.scene.places.retain(|p| p.window != window);
            !p.scene.places.is_empty()
        });
        if let Some(plan) = &mut self.proposal {
            plan.places.retain(|p| p.window != window);
            if plan.focus == window {
                plan.focus = 0;
            }
            if plan.places.is_empty() {
                self.proposal = None;
            }
        }
    }

    /// A gesture starts. During another one it is part of that one.
    pub fn begin(&mut self, scene: Scene) {
        if self.start.is_none() {
            self.start = Some(scene);
        }
    }

    pub fn active(&self) -> bool {
        self.start.is_some()
    }

    /// The gesture is over and everything it moved is at rest. Whether it changed the layout.
    pub fn end(&mut self, scene: &Scene) -> bool {
        self.start
            .take()
            .and_then(|start| Op::between(&start, scene))
            .map(|op| self.push(op))
            .is_some()
    }

    fn push(&mut self, op: Op) {
        self.ops.truncate(self.done);
        self.ops.push(op);
        let mut bytes = self.bytes();
        let mut drop = self.ops.len().saturating_sub(MAX_OPS);
        bytes -= self.ops[..drop].iter().map(Op::bytes).sum::<usize>();
        while bytes > MAX_BYTES && drop < self.ops.len() {
            bytes -= self.ops[drop].bytes();
            drop += 1;
        }
        self.ops.drain(..drop);
        self.done = self.ops.len();
    }

    pub fn undo(&mut self) -> Result<Plan, Refusal> {
        self.travel(true)
    }

    pub fn redo(&mut self) -> Result<Plan, Refusal> {
        self.travel(false)
    }

    fn travel(&mut self, back: bool) -> Result<Plan, Refusal> {
        if self.active() {
            return Err(Refusal::Busy);
        }
        let index = if back {
            self.done.checked_sub(1).ok_or(Refusal::Nothing)?
        } else {
            self.done
        };
        let plan = self.ops.get(index).ok_or(Refusal::Nothing)?.plan(back);
        self.done = if back { index } else { index + 1 };
        // It was computed for the layout that just went away.
        self.proposal = None;
        Ok(plan)
    }

    /// Hold a layout without touching any window. Boxes replace those of `scene`; the output of a
    /// window is not part of a proposal.
    pub fn propose(&mut self, scene: &Scene, boxes: &[(Handle, [i32; 4])]) -> Result<(), Refusal> {
        let mut places = Vec::with_capacity(boxes.len());
        for (i, &(window, [x, y, width, height])) in boxes.iter().enumerate() {
            let now = scene.place(window).ok_or(Refusal::BadWindow)?;
            if !self.handles.alive(window)
                || width < 1
                || height < 1
                || boxes[..i].iter().any(|b| b.0 == window)
            {
                return Err(Refusal::BadWindow);
            }
            places.push(Place {
                x,
                y,
                width,
                height,
                ..*now
            });
        }
        if places.is_empty() {
            return Err(Refusal::Nothing);
        }
        self.proposal = Some(Plan {
            places,
            ..Plan::default()
        });
        Ok(())
    }

    pub fn proposal(&self) -> Option<&Plan> {
        self.proposal.as_ref()
    }

    pub fn cancel(&mut self) -> bool {
        self.proposal.take().is_some()
    }

    /// The proposal, to be applied between `begin` and `end` like any gesture.
    pub fn confirm(&mut self) -> Result<Plan, Refusal> {
        if self.active() {
            return Err(Refusal::Busy);
        }
        self.proposal.take().ok_or(Refusal::Nothing)
    }

    pub fn point_save(&mut self, name: &str, scene: Scene) -> Result<(), Refusal> {
        if !valid_name(name) {
            return Err(Refusal::BadName);
        }
        if scene.places.is_empty() {
            return Err(Refusal::Nothing);
        }
        if let Some(point) = self.points.iter_mut().find(|p| p.name == name) {
            point.scene = scene;
        } else if self.points.len() == MAX_POINTS {
            return Err(Refusal::Full);
        } else {
            self.points.push(Point {
                name: name.to_owned(),
                scene,
            });
        }
        Ok(())
    }

    pub fn point_delete(&mut self, name: &str) -> Result<(), Refusal> {
        let index = self.points.iter().position(|p| p.name == name);
        self.points.remove(index.ok_or(Refusal::Nothing)?);
        Ok(())
    }

    /// Propose the layout of a point for the windows of it that still live.
    pub fn point_propose(&mut self, name: &str) -> Result<(), Refusal> {
        let point = self.points.iter().find(|p| p.name == name);
        let scene = &point.ok_or(Refusal::Nothing)?.scene;
        self.proposal = Some(Plan {
            places: scene.places.clone(),
            views: scene.views.clone(),
            views_moved: true,
            focus: if self.handles.alive(scene.focus) {
                scene.focus
            } else {
                0
            },
        });
        Ok(())
    }

    pub fn points(&self) -> impl Iterator<Item = (&str, usize)> {
        self.points
            .iter()
            .map(|p| (p.name.as_str(), p.scene.places.len()))
    }

    /// Operations that can be undone and redone.
    pub fn depth(&self) -> (usize, usize) {
        (self.done, self.ops.len() - self.done)
    }

    pub fn bytes(&self) -> usize {
        self.ops.iter().map(Op::bytes).sum()
    }
}
