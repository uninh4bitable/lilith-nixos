//! One output's Real Wall: the motion, the character grid, the sky, and what each buffer of the
//! output still lacks.

use crate::eye::{self, Eye, Page};
use crate::glyphs::{HEIGHT, WIDTH};
use crate::ink::{Ink, WHITE};
use crate::life::{Feel, Life};
use crate::motion::Motion;
use crate::plan::{Cells, Clip, Plan, Rect};
use crate::scene::{Grid, Level, Object, STEPS, Tone, draw, settle};
use crate::stars::{Place, Sky};

/// Object units to pixels on a 1080-pixel output at zoom 1.
const RADIUS: [f64; 3] = [248.7, 220.1, 0.0];
/// How strongly the canvas zoom changes the object, as an exponent.
const ZOOM: f64 = 0.35;
/// Steps of tone a character of a moving object may be off.
const SLACK: Tone = STEPS / 2;
/// Buffers remembered; an output cycles through two to four.
const TARGETS: usize = 8;

/// What a buffer showed when it was last painted.
struct Target {
    key: usize,
    place: Place,
    levels: Vec<Level>,
    version: u64,
}

/// What a buffer lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    Nothing = 0,
    /// Characters or stars that changed: `plan` replaces them one by one.
    Changes = 1,
    Everything = 2,
}

pub struct Wall {
    pub motion: Motion,
    object: Object,
    /// While the object is the eye. It fills the output, and there is no sky.
    eye: Option<Box<Eye>>,
    width: usize,
    height: usize,
    /// Short side of the output over 1080, and the whole-number size of a character pixel.
    unit: f64,
    dot: usize,
    cols: usize,
    rows: usize,
    ink: Ink,
    sky: Sky,
    /// Where the sky was at the last step.
    placed: Place,
    levels: Vec<Level>,
    tones: Vec<Tone>,
    next: Vec<Level>,
    /// Changes with `levels`.
    version: u64,
    targets: Vec<Target>,
    plan: Plan,
    lookup: Vec<u16>,
}

/// What a step did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// It goes on moving by itself.
    pub moving: bool,
    /// Characters of the object changed.
    pub object: bool,
    /// The stars moved.
    pub sky: bool,
}

impl Wall {
    pub fn new(object: Object, width: usize, height: usize) -> Wall {
        let unit = width.min(height).clamp(200, 8640) as f64 / 1080.0;
        let dot = (unit as usize).max(1);
        let sky = Sky::new(width, height, dot, WHITE);
        let mut wall = Wall {
            motion: Motion::default(),
            object,
            eye: None,
            width,
            height,
            unit,
            dot,
            cols: 0,
            rows: 0,
            ink: WHITE,
            placed: sky.place(),
            sky,
            levels: Vec::new(),
            tones: Vec::new(),
            next: Vec::new(),
            version: 0,
            targets: Vec::new(),
            plan: Plan::default(),
            lookup: Vec::new(),
        };
        wall.set_object(object);
        wall
    }

    /// Pixels per object unit at a zoom.
    fn radius(&self, zoom: f64) -> f64 {
        RADIUS[self.object as usize] * self.unit * zoom.clamp(0.01, 1.0).powf(ZOOM)
    }

    pub fn object(&self) -> Object {
        self.object
    }

    /// Changes the geometry; the orientation carries over.
    pub fn set_object(&mut self, object: Object) {
        self.object = object;
        let seeing = object == Object::Eye;
        self.eye = seeing.then(|| Box::new(Eye::new()));
        self.motion.life = seeing.then(Life::default);
        let half = match object {
            Object::Eye => [self.width, self.height].map(|side| side as f64 / 2.0),
            _ => [self.radius(1.0) * f64::from(object.reach()); 2],
        };
        // An even count on both sides keeps the centre on the corner of a character.
        self.cols = 2 * (half[0] / (WIDTH * self.dot) as f64).ceil() as usize;
        self.rows = 2 * (half[1] / (HEIGHT * self.dot) as f64).ceil() as usize;
        self.levels = vec![0; self.cols * self.rows];
        self.next = self.levels.clone();
        self.tones = vec![0; self.levels.len()];
        self.shade();
        self.targets.clear();
    }

    pub fn ink(&self) -> Ink {
        self.ink
    }

    /// Colours everything from the next frame on.
    pub fn set_ink(&mut self, ink: Ink) {
        if ink != self.ink {
            let turned = ink.negative() != self.ink.negative();
            self.ink = ink;
            self.sky.set_ink(ink);
            self.targets.clear();
            if turned && self.eye.is_some() {
                self.shade();
            }
        }
    }

    /// The part of the output, around its centre, where the object moves.
    pub fn area(&self) -> Rect {
        if self.eye.is_none() {
            return self.page();
        }
        let (x, y) = (self.width as i32 / 2, self.height as i32 / 2);
        let lids = eye::opening(eye::scale(self.width as f64, self.height as f64));
        // A character on the edge sticks out.
        let (w, h) = ((WIDTH * self.dot) as i32, (HEIGHT * self.dot) as i32);
        Rect {
            x1: (x + lids.x1 - w).max(0),
            y1: (y + lids.y1 - h).max(0),
            x2: (x + lids.x2 + w).min(self.width as i32),
            y2: (y + lids.y2 + h).min(self.height as i32),
        }
    }

    /// All the characters, centred on the output.
    fn page(&self) -> Rect {
        let (w, h) = (
            (self.cols * WIDTH * self.dot) as i32,
            (self.rows * HEIGHT * self.dot) as i32,
        );
        let (x1, y1) = (
            self.width as i32 / 2 - w / 2,
            self.height as i32 / 2 - h / 2,
        );
        Rect {
            x1,
            y1,
            x2: x1 + w,
            y2: y1 + h,
        }
    }

    /// Pixels to a side of a character pixel.
    pub fn dot(&self) -> usize {
        self.dot
    }

    pub fn push(&mut self, dx: f64, dy: f64) {
        self.motion.push(dx / self.unit, dy / self.unit);
        if self.eye.is_none() {
            self.sky.push([dx, dy]);
        }
    }

    /// Pixels per unit of the eye's picture.
    fn scale(&self) -> f64 {
        eye::scale(self.width as f64, self.height as f64)
            * self.motion.zoom.clamp(0.01, 1.0).powf(ZOOM)
    }

    /// The pointer is at this pixel of the output, or beyond it. Only the eye minds.
    pub fn look(&mut self, x: f64, y: f64) {
        let (w, h) = (self.width as f64 / 2.0, self.height as f64 / 2.0);
        let scale = self.scale();
        if let Some(life) = &mut self.motion.life {
            let here = eye::place([(x - w) / scale, (y - h) / scale]);
            if life.look([x / w - 1.0, y / h - 1.0], here) {
                life.arrive();
                self.shade();
            }
        }
    }

    /// Where the iris is on the output and its radius, in pixels.
    pub fn iris(&self) -> Option<[f64; 3]> {
        let life = self.motion.life.as_ref()?;
        let scale = self.scale();
        let [x, y, r] = eye::iris(life.at).map(|v| v * scale);
        Some([x + self.width as f64 / 2.0, y + self.height as f64 / 2.0, r])
    }

    /// It has a black hole: `felt` is as `Life::feel` has it, but `out` a pixel of the output.
    pub fn feel(&mut self, felt: Feel) {
        let [x, y] = felt.out;
        let out = [
            2.0 * x / self.width as f64 - 1.0,
            2.0 * y / self.height as f64 - 1.0,
        ];
        let toward = self.iris().map_or(0.0, |[a, b, _]| (y - b).atan2(x - a));
        if let Some(life) = &mut self.motion.life {
            life.feel(Feel {
                out,
                toward,
                ..felt
            });
        }
    }

    pub fn wink(&mut self, deep: f64) {
        if let Some(life) = &mut self.motion.life {
            life.wink(deep);
        }
    }

    pub fn moving(&self) -> bool {
        self.motion.moving() || self.sky.place() != self.placed
    }

    /// Advances to `now`.
    pub fn step(&mut self, now: u64, period: u64) -> Step {
        let zoom = self.motion.zoom;
        let moving = self.motion.step(now, period);
        let place = self.sky.place();
        // The skin around the eye only changes with its scale.
        let zoomed = self.eye.is_some() && self.motion.zoom != zoom;
        let sky = place != self.placed || zoomed;
        self.placed = place;
        Step {
            moving,
            object: self.motion.worth_drawing() && self.shade(),
            sky,
        }
    }

    /// Shades the object as it is now; true if any character changed.
    pub fn shade(&mut self) -> bool {
        let still = !self.motion.moving() && self.motion.pace() == 0;
        let slack = if still { 0 } else { SLACK };
        self.next.copy_from_slice(&self.levels);
        let scale = self.scale();
        if let (Some(eye), Some(life)) = (&mut self.eye, &mut self.motion.life) {
            let cell = [WIDTH, HEIGHT].map(|side| (side * self.dot) as f64 / scale);
            let page = Page::new(self.cols, self.rows, cell, self.ink.negative());
            eye.feel(life);
            eye.draw(&page, life, slack, &mut self.next);
            return self.turn();
        }
        let radius = self.radius(self.motion.zoom);
        let (dx, dy) = (
            (WIDTH * self.dot) as f64 / radius,
            (HEIGHT * self.dot) as f64 / radius,
        );
        let grid = Grid {
            cols: self.cols,
            rows: self.rows,
            x0: (dx * (0.5 - self.cols as f64 / 2.0)) as f32,
            y0: (dy * (0.5 - self.rows as f64 / 2.0)) as f32,
            dx: dx as f32,
            dy: dy as f32,
        };
        draw(self.object, self.motion.pose, &grid, &mut self.tones);
        settle(&self.tones, &mut self.next, slack);
        self.turn()
    }

    /// Shows the characters in `next`; true if any changed.
    fn turn(&mut self) -> bool {
        let changed = self.levels != self.next;
        if changed {
            std::mem::swap(&mut self.levels, &mut self.next);
            self.version += 1;
        }
        changed
    }

    pub fn behind(&self, key: usize) -> Lack {
        match self.targets.iter().find(|t| t.key == key) {
            None => Lack::Everything,
            Some(t) if t.version != self.version || t.place != self.sky.place() => Lack::Changes,
            Some(_) => Lack::Nothing,
        }
    }

    /// Works out how to bring a buffer up to date. `visible` is the part of the output that shows
    /// the wall, and `fresh` the part of that to repaint in any case. If the buffer lacks changes
    /// they are made anywhere in `visible`, else only `fresh` is touched. Both are regions as
    /// pixman keeps them.
    pub fn plan(&mut self, key: usize, visible: &[Rect], fresh: &[Rect]) -> Plan {
        let lack = self.behind(key);
        let mut target = match self.targets.iter().position(|t| t.key == key) {
            Some(i) => self.targets.remove(i),
            None => Target {
                key,
                place: self.sky.place(),
                levels: Vec::new(),
                version: 0,
            },
        };
        let ground = self.ink.over([0; 3], 0);
        let cells = Cells {
            levels: &self.levels,
            cols: self.cols,
            area: self.page(),
            dot: self.dot as i32,
        };
        let clip = match lack {
            Lack::Changes => visible,
            _ => fresh,
        };
        let clip = Clip::new(clip, self.height, &mut self.lookup);

        let mut plan = std::mem::take(&mut self.plan);
        plan.clear();
        plan.lay(fresh, ground);
        let had = (lack == Lack::Changes).then_some(target.levels.as_slice());
        plan.print(&cells, had, fresh, &clip);
        // Erasing a star or a character may cut or uncover any other star, so all are drawn.
        let (old, new) = (target.place, self.sky.place());
        let layers = if self.eye.is_some() { 0..0 } else { 0..2 };
        for layer in layers.clone().filter(|&i| old[i] != new[i]) {
            self.sky
                .scatter(layer, &old, Some(ground), &clip, &cells, &mut plan.stars);
        }
        for layer in layers {
            self.sky
                .scatter(layer, &new, None, &clip, &cells, &mut plan.stars);
        }

        target.place = new;
        target.version = self.version;
        target.levels.clone_from(&self.levels);
        self.targets.truncate(TARGETS - 1);
        self.targets.insert(0, target);
        plan
    }

    /// Takes a plan back for its memory.
    pub fn reuse(&mut self, plan: Plan) {
        self.plan = plan;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::RAMP;
    use crate::plan::Vertex;

    const OUTPUTS: [(usize, usize); 5] = [
        (1920, 1080),
        (2560, 1440),
        (3840, 2160),
        (1080, 1920),
        (1280, 720),
    ];

    /// A buffer painted without a GPU, one number per pixel: 0 ground, else what is on it.
    struct Paper {
        width: usize,
        px: Vec<u32>,
    }

    impl Paper {
        fn new(wall: &Wall) -> Paper {
            Paper {
                width: wall.width,
                px: vec![u32::MAX; wall.width * wall.height],
            }
        }

        fn fill(&mut self, r: &Rect, value: u32) {
            for y in r.y1..r.y2 {
                let row = y as usize * self.width;
                self.px[row + r.x1 as usize..row + r.x2 as usize].fill(value);
            }
        }

        fn follow(&mut self, wall: &Wall, plan: &Plan) {
            let ground = wall.ink.over([0; 3], 0);
            let boxed = |v: &[Vertex]| Rect {
                x1: v[0].x.into(),
                y1: v[0].y.into(),
                x2: v[4].x.into(),
                y2: v[4].y.into(),
            };
            let square = |v: &Vertex, w: usize, h: usize| Rect {
                x1: v.x.into(),
                y1: v.y.into(),
                x2: i32::from(v.x) + w as i32,
                y2: i32::from(v.y) + h as i32,
            };
            for v in plan.ground.chunks_exact(6) {
                assert_eq!(v[0].look[..3], ground);
                self.fill(&boxed(v), 0);
            }
            for v in &plan.cells {
                let whole = square(v, WIDTH * wall.dot, HEIGHT * wall.dot);
                self.fill(&whole, v.look[0].into());
            }
            for v in plan.cuts.chunks_exact(6) {
                self.fill(&boxed(v), v[0].look[0].into());
            }
            for v in &plan.stars {
                let [r, g, b, size] = v.look;
                let value = match [r, g, b] {
                    colour if colour == ground => 0,
                    _ => 1000 + u32::from_be_bytes([0, r, g, b]),
                };
                self.fill(&square(v, size.into(), size.into()), value);
            }
        }
    }

    /// The region left by a window, as pixman would cut it.
    fn around(wall: &Wall, w: Rect) -> Vec<Rect> {
        let (width, height) = (wall.width as i32, wall.height as i32);
        [
            (0, 0, width, w.y1),
            (0, w.y1, w.x1, w.y2),
            (w.x2, w.y1, width, w.y2),
            (0, w.y2, width, height),
        ]
        .map(|(x1, y1, x2, y2)| Rect { x1, y1, x2, y2 })
        .into_iter()
        .filter(|r| !r.is_empty())
        .collect()
    }

    fn whole(wall: &Wall) -> Rect {
        Rect {
            x1: 0,
            y1: 0,
            x2: wall.width as i32,
            y2: wall.height as i32,
        }
    }

    /// The wall as a buffer never seen before would get it.
    fn complete(wall: &mut Wall, visible: &[Rect]) -> Vec<u32> {
        let mut paper = Paper::new(wall);
        let plan = wall.plan(0, visible, visible);
        paper.follow(wall, &plan);
        wall.targets.retain(|t| t.key != 0);
        paper.px
    }

    #[test]
    fn the_solid_objects_fit_and_are_centred() {
        for object in [Object::Ring, Object::Planet] {
            for (w, h) in OUTPUTS {
                let wall = Wall::new(object, w, h);
                let area = wall.area();
                assert_eq!(area.meet(&whole(&wall)), area, "{object:?} {w}x{h}");
                assert_eq!((area.x1 + area.x2, area.y1 + area.y2), (w as i32, h as i32));
                let lit = wall.levels.iter().filter(|l| **l > 0).count();
                assert!(lit * 4 > wall.levels.len(), "{object:?} {w}x{h}: {lit}");
                assert!(wall.levels.iter().all(|&l| usize::from(l) <= RAMP.len()));
                // Nothing is cut off at the edges of the area.
                let edge = |c: usize, r: usize| wall.levels[r * wall.cols + c];
                assert!((0..wall.cols).filter(|&c| edge(c, 0) > 0).count() < wall.cols / 2);
                assert!((0..wall.rows).filter(|&r| edge(0, r) > 0).count() < wall.rows / 2);
            }
        }
    }

    #[test]
    fn partial_painting_equals_painting_everything() {
        for (object, (w, h)) in [
            (Object::Ring, (1280, 720)),
            (Object::Planet, (1080, 1920)),
            (Object::Eye, (1366, 768)),
        ] {
            let mut wall = Wall::new(object, w, h);
            let window = Rect {
                x1: 301,
                y1: 203,
                x2: 777,
                y2: 511,
            };
            let visible = around(&wall, window);
            // Three buffers in turn, as a swapchain hands them out, one of them now and then.
            let mut buffers: Vec<Paper> = (0..3).map(|_| Paper::new(&wall)).collect();
            for frame in 0..60usize {
                wall.push(7.3, if frame % 20 < 10 { -4.1 } else { 9.7 });
                wall.look(frame as f64 * 20.0, 300.0);
                if frame == 40 {
                    wall.motion.aim_zoom(0.6, false);
                }
                wall.step(frame as u64 * 6_944_444, 6_944_444);
                let key = if frame % 7 < 4 { frame % 2 } else { frame % 3 } + 1;
                // Now and then something else is damaged as well.
                let damage = Rect {
                    x1: 250 + frame as i32,
                    y1: 190,
                    x2: 460,
                    y2: 420,
                };
                let fresh: Vec<Rect> = match wall.behind(key) {
                    Lack::Everything => visible.clone(),
                    _ if frame % 3 == 0 => {
                        let cut = visible.iter().map(|r| r.meet(&damage));
                        cut.filter(|r| !r.is_empty()).collect()
                    }
                    _ => Vec::new(),
                };
                let mut paper = std::mem::replace(&mut buffers[key - 1], Paper::new(&wall));
                let plan = wall.plan(key, &visible, &fresh);
                paper.follow(&wall, &plan);
                assert!(
                    paper.px == complete(&mut wall, &visible),
                    "{object:?} {frame}"
                );
                buffers[key - 1] = paper;
            }
        }
    }

    #[test]
    fn a_buffer_up_to_date_only_gets_what_was_damaged() {
        let mut wall = Wall::new(Object::Planet, 1920, 1080);
        let visible = [whole(&wall)];
        assert_eq!(wall.behind(1), Lack::Everything);
        wall.plan(1, &visible, &visible);
        assert_eq!(wall.behind(1), Lack::Nothing);
        for (x1, y1) in [(100, 50), (903, 507)] {
            let damage = Rect {
                x1,
                y1,
                x2: x1 + 200,
                y2: y1 + 40,
            };
            let plan = wall.plan(1, &visible, &[damage]);
            let inside = |v: &Vertex| {
                (x1..=x1 + 200).contains(&v.x.into()) && (y1..=y1 + 40).contains(&v.y.into())
            };
            assert_eq!(plan.ground.len(), 6);
            let all = [&plan.ground, &plan.cells, &plan.cuts, &plan.stars];
            assert!(all.into_iter().flatten().all(inside));
        }
        // A new colour concerns every buffer.
        wall.set_ink(Ink {
            ground: 0xff_0000,
            shade: 0,
            light: 0,
            ..WHITE
        });
        assert_eq!(wall.behind(1), Lack::Everything);
    }

    #[test]
    fn a_change_is_a_list_of_points() {
        let mut wall = Wall::new(Object::Ring, 1920, 1080);
        let visible = [whole(&wall)];
        wall.plan(1, &visible, &visible);
        wall.sky.push([50.0, 0.0]);
        assert_eq!(wall.behind(1), Lack::Changes);
        let plan = wall.plan(1, &visible, &[]);
        assert!(plan.ground.is_empty() && plan.cells.is_empty() && plan.cuts.is_empty());
        let stars = plan.stars.len();
        assert!((1300..2400).contains(&stars), "{stars}");
        // A small turn changes a part of the characters.
        wall.push(2.0, 1.0);
        let mut now = 0;
        while wall.step(now, 6_944_444).moving {
            now += 6_944_444;
        }
        let plan = wall.plan(1, &visible, &[]);
        assert!(plan.ground.is_empty() && plan.cuts.is_empty());
        let lit = wall.levels.iter().filter(|l| **l > 0).count();
        assert!((1..lit).contains(&plan.cells.len()), "{}", plan.cells.len());
    }

    /// Steps until nothing moves; the number of steps.
    fn settle_down(wall: &mut Wall) -> usize {
        let steps = (1..2000).find(|&i| !wall.step(i * 6_944_444, 6_944_444).moving);
        steps.expect("never comes to rest") as usize
    }

    #[test]
    fn the_eye_follows_the_pointer_and_only_turns_between_its_lids() {
        for (w, h) in OUTPUTS {
            let mut wall = Wall::new(Object::Eye, w, h);
            let area = wall.area();
            assert!(area.x1 >= 0 && area.x2 <= w as i32, "{area:?}");
            assert!(area.y1 >= 0 && area.y2 <= h as i32, "{area:?}");
            wall.look(w as f64 / 2.0, h as f64 / 2.0);
            let before = wall.levels.clone();
            assert!(!wall.moving());
            wall.look(0.0, h as f64);
            assert!(wall.moving());
            // About half a second at 144 Hz.
            let steps = settle_down(&mut wall);
            assert!((40..160).contains(&steps), "{steps}");
            let page = wall.page();
            let (mut inside, mut outside) = (0, 0);
            for (i, _) in before
                .iter()
                .zip(&wall.levels)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
            {
                let x = page.x1 + (i % wall.cols * WIDTH * wall.dot) as i32;
                let y = page.y1 + (i / wall.cols * HEIGHT * wall.dot) as i32;
                let seen = area.x1 <= x && x < area.x2 && area.y1 <= y && y < area.y2;
                *if seen { &mut inside } else { &mut outside } += 1;
            }
            assert!(inside > 1000 && outside == 0, "{inside} {outside}");
        }
    }

    #[test]
    fn the_eye_rests_exactly_where_it_would_have_opened() {
        let mut wall = Wall::new(Object::Eye, 1920, 1080);
        // Past the ball: what touches it leaves the whirl elsewhere.
        wall.look(300.0, 40.0);
        wall.look(1500.0, 60.0);
        wall.motion.aim_zoom(0.5, false);
        settle_down(&mut wall);
        let mut new = Wall::new(Object::Eye, 1920, 1080);
        new.motion.aim_zoom(0.5, true);
        new.look(1500.0, 60.0);
        assert!(wall.levels == new.levels);
        assert!(!wall.moving() && !wall.shade());
        // The pointer standing still, or shaking by a pixel, asks for nothing.
        wall.look(1501.0, 60.0);
        assert!(!wall.moving());
    }

    #[test]
    fn the_eye_prints_its_dark_side_in_a_dark_ink() {
        let mut wall = Wall::new(Object::Eye, 1920, 1080);
        wall.look(960.0, 540.0);
        let pupil = (wall.rows / 2 + 10) * wall.cols + wall.cols / 2 - 4;
        assert_eq!(wall.levels[pupil], 0);
        wall.set_ink(Ink {
            ground: 0x52_0000,
            shade: 0,
            light: 0,
            pale: 0,
            blood: 0xe8_0c2c,
        });
        assert_eq!(usize::from(wall.levels[pupil]), 2 * RAMP.len());
    }

    #[test]
    fn the_iris_is_where_it_is_drawn() {
        let mut wall = Wall::new(Object::Eye, 1920, 1080);
        assert!(Wall::new(Object::Ring, 1920, 1080).iris().is_none());
        for look in [[300.0, 500.0], [1700.0, 900.0]] {
            wall.look(look[0], look[1]);
            settle_down(&mut wall);
            let [x, y, r] = wall.iris().unwrap();
            // Its pupil is a bit more than a third of it.
            let r = r * 42.0 / 118.0;
            // The middle of it is dark, and beside it is not.
            let page = wall.page();
            let at = |x: f64, y: f64| {
                let col = (x as i32 - page.x1) as usize / (WIDTH * wall.dot);
                let row = (y as i32 - page.y1) as usize / (HEIGHT * wall.dot);
                wall.levels[row * wall.cols + col]
            };
            assert!((60.0..140.0).contains(&r));
            let middle = at(x, y);
            assert!((0..8).all(|i| {
                let turn = f64::from(i) * 0.785;
                at(x + 0.7 * r * turn.cos(), y + 0.7 * r * turn.sin()) == middle
            }));
            assert_ne!(at(x + 1.35 * r, y), middle);
        }
    }

    #[test]
    fn at_rest_nothing_changes() {
        let mut wall = Wall::new(Object::Ring, 1920, 1080);
        assert!(!wall.moving());
        assert_eq!(wall.step(0, 6_944_444), Step::default());
        assert!(!wall.shade());
    }
}
