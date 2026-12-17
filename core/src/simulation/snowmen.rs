//! Snowmen built by hand in the snow lying on windows and along the bottom of the screen (fork addition).
//!
//! A click in a drift rolls a ball out of the snow there, and the dent it leaves shows where the snow went. Clicking
//! the snowman again stacks the middle ball, then the head with its face, then dresses him in a hat, a scarf and twig
//! arms; clicks after that change his colours. He stands in the snow of his window and rides along with it, leans as it
//! moves, and breaks apart into snow when the window is yanked, closed or the snow is swept away.
//!
//! He is drawn only from the simulation's round sprites, tinted, so every platform that draws the snow draws him too.

use std::f32::consts::PI;

use super::{SnowSimulation, Sprite, WindowId};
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
/// At most this many sprites a snowman.
pub(super) const SPRITES_EACH: usize = 96;
/// A window moving faster than this, in points a second, throws him off.
const YANK: f32 = 2400.0;
/// Snow that must lie where the first ball is rolled, in points.
const ENOUGH: f32 = 1.2;

/// Hat and scarf: each snowman gets one pair, and a click on a dressed one moves him to the next.
const OUTFITS: [([f32; 3], [f32; 3]); 6] = [
    ([0.86, 0.18, 0.24], [0.96, 0.92, 0.88]),
    ([0.22, 0.42, 0.86], [0.98, 0.78, 0.26]),
    ([0.18, 0.58, 0.38], [0.88, 0.22, 0.26]),
    ([0.94, 0.48, 0.66], [0.62, 0.42, 0.88]),
    ([0.98, 0.76, 0.22], [0.22, 0.52, 0.88]),
    ([0.56, 0.36, 0.84], [0.96, 0.56, 0.72]),
];
const COAL: [f32; 3] = [0.07, 0.07, 0.09];
const CARROT: [f32; 3] = [1.0, 0.5, 0.1];
const TWIG: [f32; 3] = [0.4, 0.25, 0.13];
const BLUSH: [f32; 3] = [1.0, 0.55, 0.62];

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

#[derive(Debug)]
pub(super) struct Snowmen {
    pub list: Vec<Snowman>,
    /// Scales every snowman: the user's size setting.
    pub size: f32,
    /// Whether they are built at all; turned off, those standing crumble.
    pub on: bool,
    seed: u32,
}

impl Default for Snowmen {
    fn default() -> Snowmen {
        Snowmen { list: Vec::new(), size: 1.0, on: true, seed: 7 }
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
        self.list.iter().any(|man| man.age < POP * 1.4 || man.lean.abs() > 0.002 || man.lean_velocity.abs() > 0.01)
    }
}

/// Grows past full and settles back, as something soft popped into place does.
fn pop(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * t * t * t + 1.7 * t * t
}

/// The three balls' middles and radii, from his feet, for a bottom ball of radius `r`.
fn balls(r: f32) -> [(f32, f32); 3] {
    let (r1, r2, r3) = (r, 0.72 * r, 0.52 * r);
    let c1 = 0.86 * r1;
    let c2 = c1 + 0.8 * r1 + 0.62 * r2;
    let c3 = c2 + 0.78 * r2 + 0.6 * r3;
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
            outfit: seed as usize % OUTFITS.len(),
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
            man.outfit = (man.outfit + 1) % OUTFITS.len();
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
        if self.snowmen.list.is_empty() {
            return;
        }
        let r = self.snowmen.radius();
        let mut fallen = Vec::new();
        for (index, man) in self.snowmen.list.iter_mut().enumerate() {
            man.age += dt;
            let Some(li) = self.ids.iter().position(|&id| id == man.layer) else {
                // Off to another desktop, he waits with the window's snow; gone for good, he falls.
                let waiting = self.dormant.contains_key(&man.layer) || self.parking.iter().any(|(id, _, _)| *id == man.layer);
                man.shown = false;
                if !waiting {
                    fallen.push(index);
                }
                continue;
            };
            let layer = &self.layers[li];
            let velocity = layer.track_velocity + layer.offset_velocity;
            if velocity.x.abs() > YANK || velocity.y.abs() > YANK {
                fallen.push(index);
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
                    fallen.push(index);
                    continue;
                }
            }
            // A spring pulls him upright; the window's sideways motion pushes the other way, as on a train.
            let push = (-velocity.x * 0.00045).clamp(-0.5, 0.5);
            let accel = (push - man.lean) * 90.0 - man.lean_velocity * 9.0;
            man.lean_velocity += accel * dt;
            man.lean = (man.lean + man.lean_velocity * dt).clamp(-0.45, 0.45);
        }
        for index in fallen.into_iter().rev() {
            self.crumble_one(index, 0.0);
        }
        if self.snowmen.animating() {
            self.restyled = true;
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

    pub(super) fn snowman_sprite_count(&self) -> usize {
        self.snowmen.list.len() * SPRITES_EACH
    }

    pub(super) fn write_snowmen(&self, buffer: &mut [Sprite]) -> usize {
        let r = self.snowmen.radius();
        let mut out = Vec::with_capacity(SPRITES_EACH);
        let mut count = 0;
        for man in self.snowmen.list.iter().filter(|man| man.shown && man.parts > 0) {
            out.clear();
            draw_snowman(man, r, &mut out);
            for sprite in out.iter().take(SPRITES_EACH) {
                if count >= buffer.len() {
                    return count;
                }
                buffer[count] = *sprite;
                count += 1;
            }
        }
        count
    }
}

fn ball(position: V2, size: f32, shade: f32) -> Sprite {
    // A softness below zero sharpens the edge past what falling snow ever uses: crisp as packed snow.
    Sprite { position, size, alpha: 1.0, soft: -0.55, tint: [0.88, 0.92, 1.0], tint_amount: shade, ..Sprite::default() }
}

fn dot(position: V2, size: f32, color: [f32; 3], soft: f32, alpha: f32) -> Sprite {
    // Only the blush stays soft; everything else is sharpened like the balls.
    // Never below -0.6: past it the edge's smoothstep turns inside out and the dot fills its whole quad.
    let soft = if soft >= 1.0 { soft } else { (soft - 0.8).max(-0.55) };
    Sprite { position, size: size.max(0.9), alpha, soft, tint: color, tint_amount: 1.0, ..Sprite::default() }
}

/// His sprites, back to front, for a bottom ball of radius `r`.
fn draw_snowman(man: &Snowman, r: f32, out: &mut Vec<Sprite>) {
    let parts = man.parts as usize;
    let grown = |part: usize| -> f32 { if part + 1 < parts { 1.0 } else { pop(man.age / POP) } };
    let [(c1, r1), (c2, r2), (c3, r3)] = balls(r);
    // Leaning, what is higher is further over.
    let at = |height: f32, x: f32| -> V2 { man.feet + V2::new(x + man.lean * height, height) };
    let f = man.facing;
    let (hat, scarf) = OUTFITS[man.outfit];
    let dressed = parts > 3;
    let dress = if dressed { grown(3) } else { 0.0 };

    // Twig arms behind the middle ball, reaching up and out.
    if dressed {
        for side in [-1.0f32, 1.0] {
            let from = V2::new(side * 0.7 * r2, c2 + 0.05 * r2);
            let to = V2::new(side * (0.7 + 1.15 * dress) * r2, c2 + (0.05 + 0.75 * dress) * r2);
            for k in 0..14 {
                let t = k as f32 / 13.0;
                let p = from + (to - from) * t;
                out.push(dot(at(p.y, p.x), r * (0.075 - 0.02 * t), TWIG, 0.25, 1.0));
            }
            // Two fingers.
            let tip = to;
            for (dx, dy) in [(0.22, 0.26), (0.3, -0.02)] {
                for k in 1..=4 {
                    let t = k as f32 / 4.0;
                    let p = tip + V2::new(side * dx * r2 * t * dress, dy * r2 * t * dress);
                    out.push(dot(at(p.y, p.x), r * 0.05, TWIG, 0.25, 1.0));
                }
            }
        }
    }

    // A soft shadow where he stands.
    out.push(Sprite {
        position: man.feet + V2::new(0.0, 0.15 * r1),
        size: r1 * 1.05 * grown(0),
        alpha: 0.18,
        soft: 1.0,
        tint: [0.35, 0.45, 0.62],
        tint_amount: 1.0,
        ..Sprite::default()
    });
    // The bottom ball.
    let s = grown(0);
    out.push(ball(at(c1 * s, 0.0), r1 * s, 0.0));
    if parts >= 2 {
        let s = grown(1);
        let height = c1 + (c2 - c1) * s;
        out.push(ball(at(height, 0.0), r2 * s, 0.0));
        // Coal buttons.
        if s > 0.8 {
            for k in [0.25f32, -0.2] {
                out.push(dot(at(height + k * r2, f * 0.08 * r2), r2 * 0.1, COAL, 0.3, 1.0));
            }
        }
    }
    if parts >= 3 {
        let s = grown(2);
        let height = c2 + (c3 - c2) * s;
        // His hat sits half behind his head: drawn first, the head hides its lower half.
        if dressed {
            out.push(dot(at(height + 0.5 * r3, -f * 0.05 * r3), r3 * 0.82 * dress, hat, 0.12, 1.0));
        }
        out.push(ball(at(height, 0.0), r3 * s, 0.0));
        if s > 0.75 {
            let face = |x: f32, y: f32| at(height + y * r3, (x + f * 0.16) * r3);
            // Eyes, with a glint.
            for x in [-0.3f32, 0.3] {
                out.push(dot(face(x, 0.18), r3 * 0.11, COAL, 0.2, 1.0));
                out.push(dot(face(x + 0.04, 0.22), r3 * 0.035, [1.0; 3], 0.4, 0.9));
            }
            // Rosy cheeks.
            for x in [-0.48f32, 0.48] {
                out.push(dot(face(x, -0.08), r3 * 0.15, BLUSH, 1.0, 0.45));
            }
            // A smile of coal.
            for k in 0..5 {
                let t = (k as f32 / 4.0 - 0.5) * 1.1;
                out.push(dot(face(t * 0.42, -0.3 - 0.12 * (1.0 - t * t * 3.3).max(0.0) + 0.06), r3 * 0.055, COAL, 0.35, 1.0));
            }
            // The carrot, pointing the way he looks.
            for k in 0..4 {
                let t = k as f32 / 3.0;
                out.push(dot(face(f * (0.1 + 0.62 * t), 0.0), r3 * (0.14 - 0.08 * t), CARROT, 0.2, 1.0));
            }
        }
        if dressed {
            // The pompom, then the hat's brim over the forehead.
            out.push(dot(at(height + (0.5 + 0.86 * dress) * r3, -f * 0.1 * r3), r3 * 0.24 * dress, [0.98, 0.98, 1.0], 0.5, 1.0));
            for k in 0..9 {
                let t = k as f32 / 8.0 - 0.5;
                out.push(dot(at(height + 0.56 * r3, (t * 1.6 - f * 0.05) * r3), r3 * 0.2 * dress, hat, 0.25, 1.0));
            }
            // The scarf round his neck, its end hanging down.
            let neck = c2 + 0.82 * r2;
            for k in 0..11 {
                let t = k as f32 / 10.0 - 0.5;
                out.push(dot(at(neck - 0.1 * r2 * (1.0 - 4.0 * t * t), t * 1.3 * r2), r2 * 0.19 * dress, scarf, 0.3, 1.0));
            }
            for k in 0..6 {
                let t = k as f32 / 5.0;
                out.push(dot(at(neck - (0.15 + 0.55 * t) * r2 * dress, -f * (0.38 + 0.1 * t) * r2), r2 * 0.15 * dress, scarf, 0.3, 1.0));
            }
        }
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
        let mut buffer = vec![Sprite::default(); sim.snowman_sprite_count()];
        let drawn = sim.write_snowmen(&mut buffer);
        assert!(drawn > 30 && drawn <= SPRITES_EACH, "{drawn}");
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
    fn sprites_fit_their_count() {
        let mut sim = snowy();
        click(&mut sim, 400.0);
        assert!(sim.sprite_count() >= SPRITES_EACH);
        let mut buffer = vec![Sprite::default(); sim.sprite_count()];
        let written = sim.write_sprites(&mut buffer);
        assert!(written <= buffer.len());
    }
}

#[cfg(test)]
mod preview {
    use super::*;

    /// Writes the sprites of snowmen at each stage, for looking at: cargo test dump_snowmen -- --ignored
    #[test]
    #[ignore]
    fn dump_snowmen() {
        let mut lines = Vec::new();
        for (stage, lean, outfit, facing) in
            [(1u8, 0.0, 0, 1.0), (2, 0.0, 0, 1.0), (3, 0.0, 0, 1.0), (4, 0.0, 0, 1.0), (4, 0.0, 1, -1.0), (4, 0.25, 3, 1.0), (4, 0.0, 4, -1.0)]
        {
            let man =
                Snowman { layer: 0, x: 0.0, parts: stage, age: 5.0, outfit, facing, lean, lean_velocity: 0.0, feet: V2::new(0.0, 0.0), shown: true };
            let mut out = Vec::new();
            draw_snowman(&man, RADIUS, &mut out);
            let sprites: Vec<String> = out
                .iter()
                .map(|s| {
                    format!(
                        "[{},{},{},{},{},{},{},{},{}]",
                        s.position.x, s.position.y, s.size, s.alpha, s.soft, s.tint_amount, s.tint[0], s.tint[1], s.tint[2]
                    )
                })
                .collect();
            lines.push(format!("[{}]", sprites.join(",")));
        }
        std::fs::write("/tmp/snowmen.json", format!("[{}]", lines.join(","))).unwrap();
    }
}
