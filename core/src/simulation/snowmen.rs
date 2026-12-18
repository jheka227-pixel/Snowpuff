//! Snowmen built by hand in the snow lying on windows and along the bottom of the screen (fork addition).
//!
//! A click in a drift rolls a ball out of the snow there, and the dent it leaves shows where the snow went. Clicking
//! the snowman again stacks the middle ball, then the head with its face, then dresses him in a hat, a scarf and twig
//! arms; clicks after that change his colours. He stands in the snow of his window and rides along with it, leans as it
//! moves, and breaks apart into snow when the window is yanked, closed or the snow is swept away.
//!
//! He is drawn only from the simulation's round sprites, tinted, so every platform that draws the snow draws him too.

use std::f32::consts::PI;

use super::plow::SNOWMAN_FIRST;
use super::{PictureSprite, SnowSimulation, WindowId};
use crate::geometry::V2;
use crate::layer::Blend;

/// The bottom ball's radius at size one, in points.
const RADIUS: f32 = 12.0;
/// Three balls, then his clothes.
const DRESSED: u8 = 4;
/// Seconds a part takes to pop into place.
const POP: f32 = 0.42;
/// How many may stand at once: the oldest crumbles to make room.
const MOST: usize = 24;
/// His pictures in `PLOW_PICTURES`: one, two and three balls, then dressed in each outfit.
#[cfg(test)]
const SNOWMAN_PICTURES: usize = 9;
/// Each picture reaches this far below his feet, into the snow he stands in, in points at size one.
const BELOW: f32 = 3.0;
/// A window moving faster than this, in points a second, throws him off.
const YANK: f32 = 2400.0;
/// Snow that must lie where the first ball is rolled, in points.
const ENOUGH: f32 = 1.2;

/// The outfits his pictures come in: hat and scarf in six colours.
const OUTFITS: usize = 6;

#[derive(Clone, Debug)]
pub(super) struct Snowman {
    layer: WindowId,
    /// From his layer's `heap_x`, so he keeps his place in the snow as it slides along the window.
    x: f32,
    /// Parts in place: one to three balls, four once dressed.
    parts: u8,
    /// Seconds since the last part came.
    age: f32,
    outfit: usize,
    /// Which way he looks: one right, minus one left.
    facing: f32,
    /// How far he leans, following the window's motion, and how fast that changes.
    lean: f32,
    lean_velocity: f32,
    /// Where his feet were last drawn, to crumble there should his window go.
    feet: V2,
    shown: bool,
}

/// A snowman falling (fork addition): off a window that closed, shrank or was yanked away, or knocked over by hand.
/// He tumbles down onto the drift along the bottom of the screen, the taskbar's, and smashes into snow there.
#[derive(Clone, Debug)]
pub(super) struct Falling {
    picture: usize,
    parts: u8,
    /// The middle of his picture's bottom, how fast it goes, how far and how fast he turns.
    feet: V2,
    velocity: V2,
    angle: f32,
    spin: f32,
    flipped: bool,
}

/// How fast a falling snowman picks up speed, in points a second a second.
const FALL_GRAVITY: f32 = 1500.0;

#[derive(Debug)]
pub(super) struct Snowmen {
    pub list: Vec<Snowman>,
    pub falling: Vec<Falling>,
    /// Scales every snowman: the user's size setting.
    pub size: f32,
    /// Whether they are built at all; turned off, those standing crumble.
    pub on: bool,
    seed: u32,
}

impl Default for Snowmen {
    fn default() -> Snowmen {
        Snowmen { list: Vec::new(), falling: Vec::new(), size: 1.0, on: true, seed: 7 }
    }
}

impl Snowmen {
    fn next_seed(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.seed >> 8
    }

    fn radius(&self) -> f32 {
        RADIUS * self.size.clamp(0.5, 2.0)
    }

    pub fn animating(&self) -> bool {
        !self.falling.is_empty() || self.list.iter().any(|man| man.age < POP * 1.4 || man.lean.abs() > 0.002 || man.lean_velocity.abs() > 0.01)
    }
}

/// Grows past full and settles back, as something soft popped into place does.
fn pop(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * t * t * t + 1.7 * t * t
}

/// The three balls' middles and radii, from his feet, for a bottom ball of radius `r`: each sits sunk into the one
/// below, as his pictures draw them.
fn balls(r: f32) -> [(f32, f32); 3] {
    let (r1, r2, r3) = (r, 0.74 * r, 0.6 * r);
    let c1 = 0.9 * r1;
    let c2 = c1 + 0.72 * r1 + 0.62 * r2;
    let c3 = c2 + 0.68 * r2 + 0.7 * r3;
    [(c1, r1), (c2, r2), (c3, r3)]
}

impl SnowSimulation {
    /// Builds snowmen when on: turned off, those standing crumble away.
    pub fn set_snowmen(&mut self, on: bool) {
        if self.snowmen.on && !on {
            self.crumble_snowmen(0.0);
        }
        self.snowmen.on = on;
    }

    /// How big snowmen are, one the usual size.
    pub fn set_snowman_size(&mut self, size: f32) {
        let size = size.clamp(0.5, 2.0);
        if (self.snowmen.size - size).abs() > 1e-3 {
            self.snowmen.size = size;
            self.restyled = true;
        }
    }

    pub fn snowman_count(&self) -> usize {
        self.snowmen.list.len()
    }

    /// Where a click would build or grow a snowman: every drift with snow enough on it and every snowman standing,
    /// left, bottom, right and top in points from the bottom left of the screen.
    pub fn snowman_spots(&self) -> Vec<[f32; 4]> {
        if !self.snowmen.on {
            return Vec::new();
        }
        let r = self.snowmen.radius();
        let mut spots: Vec<[f32; 4]> = self
            .layers
            .iter()
            .filter(|layer| layer.top >= ENOUGH && layer.count() > 0)
            .map(|layer| {
                let base = layer.base();
                [base.x, base.y - 3.0, base.x + layer.width(), base.y + layer.bed_depth.max(0.0) + layer.top + 10.0]
            })
            .collect();
        for man in self.snowmen.list.iter().filter(|man| man.shown) {
            let top = balls(r)[(man.parts.min(3) as usize).max(1) - 1];
            spots.push([man.feet.x - r * 1.4, man.feet.y - 3.0, man.feet.x + r * 1.4, man.feet.y + top.0 + top.1 * 1.7]);
        }
        spots
    }

    /// A click at `at`, in points from the bottom left of the screen: grows the snowman there, or rolls a new one out
    /// of the drift there. Returns whether anything happened.
    pub fn build_snowman(&mut self, at: V2) -> bool {
        if !self.snowmen.on {
            return false;
        }
        let r = self.snowmen.radius();
        // A snowman under the click, or close beside it in the same drift, grows.
        let hit = self.snowmen.list.iter().position(|man| {
            if !man.shown {
                return false;
            }
            let (c, rr) = balls(r)[(man.parts.min(3) as usize).max(1) - 1];
            (at.x - man.feet.x).abs() < r * 1.6 && at.y > man.feet.y - 6.0 && at.y < man.feet.y + c + rr * 1.8
        });
        if let Some(index) = hit {
            return self.grow_snowman(index);
        }
        // Otherwise the drift under the click: the nearest one whose snow reaches near it, on a part that shows.
        let mut best: Option<(usize, usize, f32)> = None;
        for (li, layer) in self.layers.iter().enumerate() {
            let Some(i) = layer.index(at.x) else { continue };
            if !layer.visible.get(i).copied().unwrap_or(false) || layer.heights[i] < ENOUGH {
                continue;
            }
            if layer.occluders.iter().any(|o| at.x >= o[0] && at.x <= o[2] && at.y >= o[1] && at.y <= o[3]) {
                continue;
            }
            let (floor, surface) = (layer.floor(i), layer.surface(i));
            if at.y < floor - 8.0 || at.y > surface + 18.0 {
                continue;
            }
            let distance = if at.y > surface { at.y - surface } else { 0.0 };
            if best.is_none_or(|(_, _, d)| distance < d) {
                best = Some((li, i, distance));
            }
        }
        let Some((li, _, _)) = best else { return false };
        let layer_id = self.ids[li];
        let heap = self.layers[li].heap_x();
        // Too close to another in the same drift, that one grows instead.
        if let Some(index) = self.snowmen.list.iter().position(|man| man.layer == layer_id && (heap + man.x - at.x).abs() < r * 2.2) {
            return self.grow_snowman(index);
        }
        if self.snowmen.list.len() >= MOST {
            self.crumble_one(0, 0.0);
        }
        let seed = self.snowmen.next_seed();
        self.snowmen.list.push(Snowman {
            layer: layer_id,
            x: at.x - heap,
            parts: 0,
            age: 0.0,
            outfit: seed as usize % OUTFITS,
            facing: if seed & 1 == 0 { 1.0 } else { -1.0 },
            lean: 0.0,
            lean_velocity: 0.0,
            feet: at,
            shown: true,
        });
        let index = self.snowmen.list.len() - 1;
        self.grow_snowman(index)
    }

    /// The next part on snowman `index`, rolled out of the snow around him; once dressed, his next outfit.
    fn grow_snowman(&mut self, index: usize) -> bool {
        let r = self.snowmen.radius();
        let man = &self.snowmen.list[index];
        if man.parts >= DRESSED {
            let man = &mut self.snowmen.list[index];
            man.outfit = (man.outfit + 1) % OUTFITS;
            man.age = POP * 0.4;
            self.restyled = true;
            return true;
        }
        let part = man.parts as usize;
        let (layer_id, x) = (man.layer, man.x);
        // The balls take their snow from the drift around him, the deeper columns giving more: the dent shows.
        if part < 3
            && let Some(li) = self.ids.iter().position(|&id| id == layer_id)
        {
            let radius = balls(r)[part].1;
            let mut wanted = PI * radius * radius * 0.35;
            let layer = &mut self.layers[li];
            let middle = layer.heap_x() + x;
            let reach = (radius * 2.6 / layer.column_width).ceil() as i64;
            if let Some(centre) = layer.index(middle) {
                for step in 0..=reach {
                    for side in [-1i64, 1] {
                        if step == 0 && side == 1 {
                            continue;
                        }
                        let i = centre as i64 + side * step;
                        if i < 0 || i as usize >= layer.count() || wanted <= 0.0 {
                            continue;
                        }
                        let i = i as usize;
                        let falloff = 1.0 - step as f32 / (reach as f32 + 1.0);
                        let take = (layer.heights[i] * 0.6 * falloff).min(wanted / layer.column_width);
                        layer.set(i, layer.heights[i] - take);
                        wanted -= take * layer.column_width;
                    }
                }
                layer.refresh_top();
                self.air.heights_changed = true;
            }
        }
        let man = &mut self.snowmen.list[index];
        man.parts += 1;
        man.age = 0.0;
        man.lean_velocity += 0.6 * man.facing;
        self.restyled = true;
        true
    }

    /// Each step: snowmen lean with their windows, crumble when one is yanked, closed or swept, and keep their place.
    pub(super) fn tend_snowmen(&mut self, dt: f32) {
        self.tend_falling(dt);
        if self.snowmen.list.is_empty() {
            return;
        }
        let r = self.snowmen.radius();
        let mut thrown: Vec<(usize, V2)> = Vec::new();
        for (index, man) in self.snowmen.list.iter_mut().enumerate() {
            man.age += dt;
            let Some(li) = self.ids.iter().position(|&id| id == man.layer) else {
                // Off to another desktop, he waits with the window's snow; gone for good, he falls.
                let waiting = self.dormant.contains_key(&man.layer) || self.parking.iter().any(|(id, _, _)| *id == man.layer);
                man.shown = false;
                if !waiting {
                    // Fork: the window closed under him: he falls.
                    thrown.push((index, V2::ZERO));
                }
                continue;
            };
            let layer = &self.layers[li];
            let velocity = layer.track_velocity + layer.offset_velocity;
            if velocity.x.abs() > YANK || velocity.y.abs() > YANK {
                thrown.push((index, velocity * 0.25));
                continue;
            }
            let x = layer.heap_x() + man.x;
            match layer.index(x) {
                Some(i) => {
                    let sunk = layer.heights[i].min(r * 0.5) * 0.6;
                    man.feet = V2::new(x, layer.floor(i) + sunk);
                    let hidden = layer.occluders.iter().any(|o| x >= o[0] && x <= o[2] && man.feet.y + r >= o[1] && man.feet.y <= o[3]);
                    man.shown = layer.visible[i] && !hidden;
                }
                None => {
                    // The window shrank out from under him.
                    thrown.push((index, V2::ZERO));
                    continue;
                }
            }
            // A spring pulls him upright; the window's sideways motion pushes the other way, as on a train.
            let push = (-velocity.x * 0.00045).clamp(-0.5, 0.5);
            let accel = (push - man.lean) * 90.0 - man.lean_velocity * 9.0;
            man.lean_velocity += accel * dt;
            man.lean = (man.lean + man.lean_velocity * dt).clamp(-0.45, 0.45);
        }
        for (index, velocity) in thrown.into_iter().rev() {
            self.topple(index, velocity);
        }
        if self.snowmen.animating() {
            self.restyled = true;
        }
    }

    /// Snowman `index` comes off his drift and falls, `velocity` to start with, tumbling (fork addition).
    fn topple(&mut self, index: usize, velocity: V2) {
        let man = self.snowmen.list.remove(index);
        if !man.shown || man.parts == 0 {
            return;
        }
        let picture = SNOWMAN_FIRST + if man.parts > 3 { 3 + man.outfit } else { man.parts as usize - 1 };
        let random = &mut self.air.random;
        let side = if random.next() < 0.5 { -1.0 } else { 1.0 };
        let velocity = velocity + V2::new(side * random.range(30.0, 120.0), random.range(60.0, 180.0));
        let spin = -velocity.x.signum() * random.range(2.0, 5.0);
        self.snowmen.falling.push(Falling {
            picture,
            parts: man.parts,
            feet: man.feet,
            velocity,
            angle: -man.lean.atan(),
            spin,
            flipped: man.facing < 0.0,
        });
        self.restyled = true;
    }

    /// A Ctrl+Shift-click at `at`: the snowman there is knocked over, tumbles down and smashes (fork addition).
    /// Returns whether there was one.
    pub fn knock_snowman_at(&mut self, at: V2) -> bool {
        let r = self.snowmen.radius();
        let Some(index) = self.snowmen.list.iter().position(|man| {
            let top = balls(r)[(man.parts.min(3) as usize).max(1) - 1];
            man.shown && (at.x - man.feet.x).abs() <= r * 1.4 && at.y >= man.feet.y - 3.0 && at.y <= man.feet.y + top.0 + top.1 * 1.7
        }) else {
            return false;
        };
        let man = &self.snowmen.list[index];
        let away = if at.x < man.feet.x { 1.0 } else { -1.0 };
        self.topple(index, V2::new(away * 260.0, 220.0));
        true
    }

    /// Where standing snowmen are, left, bottom, right and top (fork addition): Ctrl+Shift-clicks there knock them over.
    pub fn standing_snowmen(&self) -> Vec<[f32; 4]> {
        let r = self.snowmen.radius();
        self.snowmen
            .list
            .iter()
            .filter(|man| man.shown)
            .map(|man| {
                let top = balls(r)[(man.parts.min(3) as usize).max(1) - 1];
                [man.feet.x - r * 1.4, man.feet.y - 3.0, man.feet.x + r * 1.4, man.feet.y + top.0 + top.1 * 1.7]
            })
            .collect()
    }

    /// The falling snowmen tumble down; one that reaches the drift along the bottom smashes into snow there.
    fn tend_falling(&mut self, dt: f32) {
        if self.snowmen.falling.is_empty() {
            return;
        }
        let r = self.snowmen.radius();
        let width = self.width;
        let mut smashed = Vec::new();
        let mut falling = std::mem::take(&mut self.snowmen.falling);
        falling.retain_mut(|man| {
            man.velocity.y -= FALL_GRAVITY * dt;
            man.feet += man.velocity * dt;
            man.angle += man.spin * dt;
            if man.feet.x < -200.0 || man.feet.x > width + 200.0 {
                return false;
            }
            let floor = {
                let ground = &self.layers[0];
                if ground.count() == 0 { 0.0 } else { ground.surface(ground.clamped_index(man.feet.x)) }
            };
            // Whichever side of him strikes first: about his middle, turned as he is.
            if man.feet.y + (r * 0.9) * (1.0 - man.angle.cos().abs()) <= floor {
                smashed.push((V2::new(man.feet.x, floor), man.parts, man.velocity));
                return false;
            }
            true
        });
        self.snowmen.falling = falling;
        for (at, parts, velocity) in smashed {
            self.smash_snowman(at, parts, velocity);
        }
        self.restyled = true;
    }

    /// A falling snowman hits the bottom: his balls burst into snow that sprays out along the drift.
    fn smash_snowman(&mut self, at: V2, parts: u8, velocity: V2) {
        let r = self.snowmen.radius();
        for (part, (_, rr)) in balls(r).into_iter().enumerate().take(parts.min(3) as usize) {
            let side = if part % 2 == 0 { 1.0 } else { -1.0 };
            let fling = V2::new(velocity.x * 0.4 + side * (120.0 + part as f32 * 60.0), 160.0 + part as f32 * 50.0);
            self.air.release(PI * rr * rr * 0.45, Blend::SNOW, 1.0, at + V2::new(0.0, rr), fling, V2::new(rr * 1.4, rr), 0.6);
        }
        // A puff of powder.
        for _ in 0..30 {
            if self.air.motes.len() >= super::MAX_MOTES {
                break;
            }
            let random = &mut self.air.random;
            let angle = random.range(0.1, PI - 0.1);
            let speed = random.range(60.0, 260.0);
            self.air.motes.push(super::Mote {
                position: at + V2::new(random.range(-r, r), random.range(0.0, r)),
                velocity: V2::new(angle.cos() * speed, angle.sin() * speed),
                size: random.range(1.5, 4.0),
                alpha: 0.8,
                life: random.range(0.5, 1.1),
                ..Default::default()
            });
        }
    }

    /// Every snowman breaks apart into snow, flung `direction`ward (zero to just fall).
    pub(super) fn crumble_snowmen(&mut self, direction: f32) {
        for index in (0..self.snowmen.list.len()).rev() {
            self.crumble_one(index, direction);
        }
    }

    fn crumble_one(&mut self, index: usize, direction: f32) {
        let man = self.snowmen.list.remove(index);
        if !man.shown {
            return;
        }
        let r = self.snowmen.radius();
        for (part, (c, rr)) in balls(r).into_iter().enumerate().take(man.parts.min(3) as usize) {
            let at = man.feet + V2::new(man.lean * c, c);
            let velocity = V2::new(direction * 420.0 + (part as f32 - 1.0) * 30.0, 40.0 + part as f32 * 25.0);
            self.air.release(PI * rr * rr * 0.3, Blend::SNOW, 1.0, at, velocity, V2::new(rr, rr), 0.6);
        }
        self.restyled = true;
    }

    /// The height of a snowman on drift `layer` standing within `reach` ahead of `front`, going `direction`.
    pub(super) fn snowman_ahead(&self, layer: WindowId, front: f32, direction: f32, reach: f32) -> Option<f32> {
        let r = self.snowmen.radius();
        self.snowmen
            .list
            .iter()
            .filter(|man| man.layer == layer && man.shown)
            .filter(|man| {
                let ahead = (man.feet.x - front) * direction;
                ahead > -r && ahead < reach + r
            })
            .map(|man| {
                let (c, rr) = balls(r)[(man.parts.min(3) as usize).max(1) - 1];
                c + rr * if man.parts > 3 { 1.9 } else { 1.0 }
            })
            .reduce(f32::max)
    }

    /// His picture: how far built and dressed, where the middle of its bottom is, leaning with his window and facing
    /// the way he looks, and a touch bigger as a part pops on.
    pub(super) fn snowman_pictures(&self) -> impl Iterator<Item = PictureSprite> + '_ {
        let size = self.snowmen.size.clamp(0.5, 2.0);
        self.snowmen
            .list
            .iter()
            .filter(|man| man.shown && man.parts > 0)
            .map(move |man| {
                let picture = SNOWMAN_FIRST + if man.parts > 3 { 3 + man.outfit } else { man.parts as usize - 1 };
                let angle = -man.lean.atan();
                let swell = if man.age < POP * 1.4 { 0.9 + 0.1 * pop(man.age / POP) } else { 1.0 };
                let (sin, cos) = angle.sin_cos();
                let down = -BELOW * size;
                let anchor = man.feet + V2::new(-down * sin, down * cos);
                PictureSprite { picture, anchor, angle, flipped: man.facing < 0.0, scale: size * swell }
            })
            .chain(self.snowmen.falling.iter().map(move |man| {
                let (sin, cos) = man.angle.sin_cos();
                let down = -BELOW * size;
                let anchor = man.feet + V2::new(-down * sin, down * cos);
                PictureSprite { picture: man.picture, anchor, angle: man.angle, flipped: man.flipped, scale: size }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snowy() -> SnowSimulation {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        let ground = &mut sim.layers[0];
        for i in 0..ground.count() {
            ground.set(i, 14.0);
        }
        ground.refresh_top();
        sim
    }

    fn click(sim: &mut SnowSimulation, x: f32) -> bool {
        let i = sim.layers[0].index(x).unwrap();
        let y = sim.layers[0].surface(i) - 2.0;
        sim.build_snowman(V2::new(x, y))
    }

    #[test]
    fn clicks_build_a_snowman_part_by_part() {
        let mut sim = snowy();
        assert!(click(&mut sim, 400.0));
        assert_eq!(sim.snowmen.list.len(), 1);
        assert_eq!(sim.snowmen.list[0].parts, 1);
        sim.tend_snowmen(0.5);
        let feet = sim.snowmen.list[0].feet;
        for parts in 2..=4u8 {
            assert!(sim.build_snowman(feet + V2::new(0.0, 10.0)));
            assert_eq!(sim.snowmen.list[0].parts, parts);
            sim.tend_snowmen(0.5);
        }
        assert_eq!(sim.snowmen.list.len(), 1, "growing, not a second one");
        let outfit = sim.snowmen.list[0].outfit;
        assert!(sim.build_snowman(feet + V2::new(0.0, 10.0)));
        assert_ne!(sim.snowmen.list[0].outfit, outfit);
        let pictures: Vec<PictureSprite> = sim.snowman_pictures().collect();
        assert_eq!(pictures.len(), 1);
        assert!(pictures[0].picture >= SNOWMAN_FIRST + 3, "dressed");
    }

    #[test]
    fn rolling_takes_snow_from_the_drift() {
        let mut sim = snowy();
        let before: f32 = sim.layers[0].heights.iter().sum();
        click(&mut sim, 300.0);
        let after: f32 = sim.layers[0].heights.iter().sum();
        assert!(after < before);
    }

    #[test]
    fn no_snow_no_snowman() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        assert!(!sim.build_snowman(V2::new(400.0, 2.0)));
        assert!(sim.snowman_spots().is_empty());
    }

    #[test]
    fn far_clicks_build_more_and_off_crumbles_them() {
        let mut sim = snowy();
        click(&mut sim, 100.0);
        click(&mut sim, 400.0);
        click(&mut sim, 700.0);
        assert_eq!(sim.snowman_count(), 3);
        assert!(sim.snowman_spots().len() >= 4);
        sim.set_snowmen(false);
        assert_eq!(sim.snowman_count(), 0);
        assert!(!click(&mut sim, 400.0));
    }

    #[test]
    fn a_knocked_snowman_tumbles_and_smashes() {
        let mut sim = snowy();
        assert!(click(&mut sim, 400.0));
        sim.tend_snowmen(0.5);
        let feet = sim.snowmen.list[0].feet;
        for _ in 2..=4 {
            assert!(sim.build_snowman(feet + V2::new(0.0, 10.0)));
            sim.tend_snowmen(0.5);
        }
        let spot = sim.standing_snowmen()[0];
        assert!(sim.knock_snowman_at(V2::new((spot[0] + spot[2]) / 2.0, (spot[1] + spot[3]) / 2.0)));
        assert_eq!(sim.snowman_count(), 0);
        assert_eq!(sim.snowmen.falling.len(), 1);
        for _ in 0..120 {
            sim.step(1.0 / 60.0, V2::new(-1e4, -1e4));
        }
        assert!(sim.snowmen.falling.is_empty(), "he smashed");
    }

    #[test]
    fn each_stage_has_its_picture() {
        let mut sim = snowy();
        click(&mut sim, 400.0);
        let feet = sim.snowmen.list[0].feet;
        let mut seen = Vec::new();
        for _ in 0..4 {
            sim.tend_snowmen(1.0);
            seen.push(sim.snowman_pictures().next().unwrap().picture);
            sim.build_snowman(feet + V2::new(0.0, 10.0));
        }
        assert_eq!(seen[..3], [SNOWMAN_FIRST, SNOWMAN_FIRST + 1, SNOWMAN_FIRST + 2]);
        assert!(seen[3] >= SNOWMAN_FIRST + 3 && seen[3] < SNOWMAN_FIRST + SNOWMAN_PICTURES);
        assert!(super::super::PLOW_PICTURES[seen[3]].starts_with("snowman-4-"));
    }
}
