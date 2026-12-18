//! A snowplow that clears the drifts (fork addition).
//!
//! Sent now and then, or by hand, it first drives along the drift at the bottom of the screen from one side to the
//! other. Then it drops onto each window with snow on it, top one first, and drives across that too; off the far end it
//! falls, lands on the drift below with a bounce and drives off the screen, clearing as it goes. Its blade scrapes the
//! snow off and throws it up in clumps and powder, and it hops over any snowman in its way.
//!
//! Each trip it is a plow truck or a tracked snowcat, at random. Its body is a picture (`PictureSprite`, drawn by the
//! platform from `PLOW_PICTURES`); the beacon's glow and the snow it throws are sprites.

use std::f32::consts::PI;

use super::{MAX_MOTES, Mote, PictureSprite, SnowSimulation, Sprite, WindowId};
use crate::geometry::V2;

/// The pictures, in order: each vehicle's frames as its wheels or tracks turn, facing right.
/// Then the base a prank sausage sticks by, and the snowmen built by hand: one, two and three balls, then dressed in each
/// of six outfits.
pub const PLOW_PICTURES: [&str; 24] = [
    "truck-0",
    "truck-1",
    "truck-2",
    "truck-3",
    "snowcat-0",
    "snowcat-1",
    "snowcat-2",
    "snowcat-3",
    "sausage-base",
    "snowman-1",
    "snowman-2",
    "snowman-3",
    "snowman-4-0",
    "snowman-4-1",
    "snowman-4-2",
    "snowman-4-3",
    "snowman-4-4",
    "snowman-4-5",
    "gift",
    "crack-0",
    "crack-1",
    "crack-2",
    "frost-0",
    "frost-1",
];
/// Where the snowmen's pictures start.
pub(super) const SNOWMAN_FIRST: usize = 9;
/// Frames each vehicle has.
const FRAMES: usize = 4;
/// Points in a picture's own units: they are drawn at 0.6 points to a unit.
const UNIT: f32 = 0.6;
/// The pictures reach this far below the ground, for the shadow, in units.
const BELOW: f32 = 6.0;

/// Points a second along a drift.
const SPEED: f32 = 110.0;
/// Snow it leaves behind, in points.
const KEEP: f32 = 0.4;
/// Windows it visits on one trip.
const MOST_WINDOWS: usize = 6;
/// Sprites one plow takes, at most: its glows.
pub(super) const PLOW_SPRITES: usize = 4;
/// Seconds a hop over a snowman takes.
const HOP: f32 = 0.6;
const BEACON: [f32; 3] = [1.0, 0.5, 0.05];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Truck,
    Snowcat,
}

impl Kind {
    /// From its middle to the blade's tip and to its back, in units.
    fn front(self) -> f32 {
        match self {
            Kind::Truck => 71.0,
            Kind::Snowcat => 63.0,
        }
    }

    fn back(self) -> f32 {
        match self {
            Kind::Truck => 64.0,
            Kind::Snowcat => 50.0,
        }
    }

    /// Its beacons, in units from the middle of where it stands.
    fn beacons(self) -> &'static [(f32, f32)] {
        match self {
            Kind::Truck => &[(10.0, 70.0)],
            Kind::Snowcat => &[(-11.0, 73.0), (-22.0, 73.0)],
        }
    }

    fn first_picture(self) -> usize {
        match self {
            Kind::Truck => 0,
            Kind::Snowcat => FRAMES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Driving along a drift: the ground when it is the ground's, a window's top edge otherwise. `x` is from the
    /// layer's left.
    Driving { x: f32 },
    /// Dropping onto a window's top edge from above, `height` points over it.
    Dropping { x: f32, height: f32, speed: f32 },
    /// Gone over the end of a window: falling, tumbling a little, to the drift at the bottom.
    Falling { position: V2, velocity: V2, spin: f32 },
    /// Back on the ground after a window, driving off the screen.
    Leaving { x: f32 },
}

#[derive(Clone, Debug)]
pub(super) struct Plow {
    kind: Kind,
    /// The drifts still to clear, the one it is on first.
    route: Vec<WindowId>,
    direction: f32,
    stage: Stage,
    /// Seconds since it set out: blinks the beacon.
    clock: f32,
    /// How far its wheels have rolled, in points: picks the frame.
    rolled: f32,
    /// How far along a hop it is, zero when on the snow.
    hop: f32,
    hop_height: f32,
    /// A small bounce after landing, as height and speed.
    bounce: (f32, f32),
    /// Where its middle stands, and how tilted it is, as last worked out.
    position: V2,
    tilt: f32,
    shown: bool,
    scale: f32,
}

impl Plow {
    fn units(&self) -> f32 {
        UNIT * self.scale
    }
}

impl SnowSimulation {
    /// Sends the snowplow out along the drift at the bottom of the screen, then over windows with snow on them when
    /// `windows`. Returns false when one is already out or there is no snow for it.
    pub fn send_plow(&mut self, windows: bool, scale: f32) -> bool {
        if self.plow.is_some() || self.layers.is_empty() {
            return false;
        }
        let mut route = Vec::new();
        if self.layers[0].top > 0.8 {
            route.push(self.ids[0]);
        }
        if windows {
            let mut ledges: Vec<(WindowId, f32)> = self
                .layers
                .iter()
                .zip(&self.ids)
                .skip(1)
                .filter(|(layer, _)| layer.top > 1.5 && layer.visible.iter().filter(|&&v| v).count() * 3 > layer.count())
                .map(|(layer, &id)| (id, layer.base().y))
                .collect();
            // Highest first, as a plow coming down from the sky would meet them.
            ledges.sort_by(|a, b| b.1.total_cmp(&a.1));
            route.extend(ledges.into_iter().take(MOST_WINDOWS).map(|(id, _)| id));
        }
        if route.is_empty() {
            return false;
        }
        let kind = if self.air.random.next() < 0.5 { Kind::Truck } else { Kind::Snowcat };
        let direction = if self.air.random.next() < 0.5 { 1.0 } else { -1.0 };
        let mut plow = Plow {
            kind,
            route,
            direction,
            stage: Stage::Driving { x: 0.0 },
            clock: 0.0,
            rolled: 0.0,
            hop: 0.0,
            hop_height: 0.0,
            bounce: (0.0, 0.0),
            position: V2::new(-1000.0, -1000.0),
            tilt: 0.0,
            shown: false,
            scale: scale.clamp(0.6, 1.8),
        };
        self.start_leg(&mut plow);
        self.plow = Some(plow);
        self.restyled = true;
        true
    }

    pub fn plowing(&self) -> bool {
        self.plow.is_some()
    }

    fn plow_layer(&self, id: WindowId) -> Option<usize> {
        self.ids.iter().position(|&known| known == id)
    }

    /// Puts the plow at the start of the drift first on its route: off the screen's edge for the ground, dropping
    /// from above onto a window's near end.
    fn start_leg(&self, plow: &mut Plow) {
        let Some(&id) = plow.route.first() else { return };
        let Some(li) = self.plow_layer(id) else { return };
        let layer = &self.layers[li];
        let u = plow.units();
        if li == 0 {
            let off = plow.kind.front().max(plow.kind.back()) * u + 10.0;
            plow.stage = Stage::Driving { x: if plow.direction > 0.0 { -off } else { layer.width() + off } };
        } else {
            // It drives toward the nearer side of the screen, so it lands with room left to drive off.
            let middle = layer.base().x + layer.width() / 2.0;
            plow.direction = if middle < self.width / 2.0 { -1.0 } else { 1.0 };
            let x = if plow.direction > 0.0 { plow.kind.back() * u * 0.6 } else { layer.width() - plow.kind.back() * u * 0.6 };
            plow.stage = Stage::Dropping { x, height: 220.0, speed: 0.0 };
        }
        plow.hop = 0.0;
    }

    /// The leg is done: on to the next drift, or home.
    fn next_leg(&self, plow: &mut Plow) -> bool {
        if !plow.route.is_empty() {
            plow.route.remove(0);
        }
        if plow.route.is_empty() {
            return false;
        }
        self.start_leg(plow);
        true
    }

    pub(super) fn tend_plow(&mut self, dt: f32) {
        let Some(mut plow) = self.plow.take() else { return };
        plow.clock += dt;
        let going = self.move_plow(&mut plow, dt);
        if going {
            self.plow = Some(plow);
        }
        self.restyled = true;
        self.air.heights_changed = true;
    }

    fn move_plow(&mut self, plow: &mut Plow, dt: f32) -> bool {
        let u = plow.units();
        let speed = SPEED * plow.scale.sqrt();
        // The small bounce after landing.
        if plow.bounce.0 > 0.0 || plow.bounce.1 > 0.0 {
            plow.bounce.1 -= 900.0 * dt;
            plow.bounce.0 += plow.bounce.1 * dt;
            if plow.bounce.0 <= 0.0 {
                plow.bounce = (0.0, 0.0);
            }
        }
        match plow.stage {
            Stage::Falling { mut position, mut velocity, mut spin } => {
                velocity.y -= 1000.0 * dt;
                position += velocity * dt;
                spin += plow.direction * -2.4 * dt;
                plow.tilt = spin.clamp(-0.6, 0.6);
                plow.position = position;
                plow.shown = true;
                let ground = self.layers[0].index(position.x).map(|i| self.plow_ground(0, i));
                match ground {
                    Some(floor) if position.y <= floor && velocity.y < 0.0 => {
                        // Lands on its wheels with a bump and a puff, and drives off along the ground.
                        plow.tilt = 0.0;
                        plow.position.y = floor;
                        plow.bounce = (0.1, (-velocity.y * 0.22).min(220.0));
                        self.puff_plow(V2::new(position.x, floor), plow.scale);
                        let x = position.x - self.layers[0].base().x;
                        plow.stage = Stage::Leaving { x };
                    }
                    _ if position.y < -120.0 => return self.next_leg(plow),
                    _ => plow.stage = Stage::Falling { position, velocity, spin },
                }
                true
            }
            Stage::Dropping { x, mut height, speed: mut falling } => {
                let Some(li) = plow.route.first().and_then(|&id| self.plow_layer(id)) else { return self.next_leg(plow) };
                falling += 1100.0 * dt;
                height -= falling * dt;
                let at = self.layers[li].base().x + x;
                let floor = self.layers[li].index(at).map_or(self.layers[li].base().y, |i| self.plow_ground(li, i));
                if height <= 0.0 {
                    plow.bounce = (0.1, (falling * 0.25).min(200.0));
                    // Landing, it knocks the snow off where it comes down, back to blade.
                    let (back, front) = (plow.kind.back() * u, plow.kind.front() * u);
                    let (from, to) = if plow.direction > 0.0 { (x - back - 4.0, x + front) } else { (x - front, x + back + 4.0) };
                    self.scrape(li, from, to);
                    self.puff_plow(V2::new(at, floor), plow.scale * 0.7);
                    plow.stage = Stage::Driving { x };
                    height = 0.0;
                } else {
                    plow.stage = Stage::Dropping { x, height, speed: falling };
                }
                plow.position = V2::new(at, floor + height);
                plow.tilt = 0.0;
                plow.shown = self.layers[li].index(at).is_none_or(|i| self.layers[li].visible[i]);
                true
            }
            Stage::Driving { x } | Stage::Leaving { x } => {
                let leaving = matches!(plow.stage, Stage::Leaving { .. });
                let li = if leaving {
                    0
                } else {
                    match plow.route.first().and_then(|&id| self.plow_layer(id)) {
                        Some(li) => li,
                        None => {
                            // Its window went from under it: it falls.
                            let velocity = V2::new(plow.direction * speed * 0.6, 0.0);
                            plow.stage = Stage::Falling { position: plow.position, velocity, spin: 0.0 };
                            return true;
                        }
                    }
                };
                let width = self.layers[li].width();
                let moved = plow.direction * speed * dt;
                let x2 = x + moved;
                plow.rolled += moved.abs();
                // The blade scrapes what lies between where it was and where it is.
                let front = plow.kind.front() * u;
                let scraped = self.scrape(li, x + plow.direction * front, x2 + plow.direction * front);
                let base = self.layers[li].base().x;
                let blade_x = base + x2 + plow.direction * front;
                let blade_floor = self.layers[li].index(blade_x).map_or(self.layers[li].base().y, |i| self.plow_ground(li, i));
                self.spray_plow(V2::new(blade_x, blade_floor), plow.direction, scraped, plow.scale);
                self.hop_snowmen(plow, self.ids[li], li, blade_x, dt);
                let middle = base + x2;
                let floor = self.layers[li].index(middle).map_or(self.layers[li].base().y, |i| self.plow_ground(li, i));
                let hop = if plow.hop > 0.0 { 4.0 * plow.hop_height * plow.hop * (1.0 - plow.hop) } else { 0.0 };
                plow.position = V2::new(middle, floor + hop + plow.bounce.0);
                plow.tilt = (plow.clock * 8.0).sin() * 0.012 + if plow.hop > 0.0 { plow.direction * (0.5 - plow.hop) * 0.35 } else { 0.0 };
                let layer = &self.layers[li];
                plow.shown = layer.index(middle).is_none_or(|i| layer.visible[i]);
                let off = plow.kind.front().max(plow.kind.back()) * u + 10.0;
                if li == 0 {
                    // Along the ground it goes on until it is off the screen.
                    let past = if plow.direction > 0.0 { x2 > width + off } else { x2 < -off };
                    if past {
                        return self.next_leg(plow);
                    }
                } else {
                    // Its middle past the end of the window, it goes over.
                    let past = if plow.direction > 0.0 { x2 > width } else { x2 < 0.0 };
                    if past {
                        let velocity = V2::new(plow.direction * speed, 60.0);
                        plow.stage = Stage::Falling { position: plow.position, velocity, spin: 0.0 };
                        return true;
                    }
                }
                plow.stage = if leaving { Stage::Leaving { x: x2 } } else { Stage::Driving { x: x2 } };
                true
            }
        }
    }

    /// Where the plow's wheels touch at column `i` of layer `li`: on the bed under the snow.
    fn plow_ground(&self, li: usize, i: usize) -> f32 {
        let layer = &self.layers[li];
        layer.floor(i) + layer.heights[i].min(KEEP)
    }

    /// Clears the columns of layer `li` between `from` and `to`, from its left; returns the snow taken, in square points.
    fn scrape(&mut self, li: usize, from: f32, to: f32) -> f32 {
        let layer = &mut self.layers[li];
        let (left, right) = if from < to { (from, to) } else { (to, from) };
        let mut taken = 0.0;
        let first = ((left / layer.column_width).floor().max(0.0)) as usize;
        let last = ((right / layer.column_width).ceil().max(0.0)) as usize;
        for i in first..last.min(layer.count()) {
            let height = layer.heights[i];
            if height > KEEP {
                taken += (height - KEEP) * layer.column_width;
                layer.set(i, KEEP);
            }
        }
        if taken > 0.0 {
            layer.refresh_top();
        }
        taken
    }

    /// Throws up the snow the blade took: clumps that fly ahead and land, and powder.
    fn spray_plow(&mut self, blade: V2, direction: f32, scraped: f32, scale: f32) {
        let random = &mut self.air.random;
        let clumps = (scraped / 14.0).min(6.0) as usize + usize::from(random.next() < scraped / 14.0 % 1.0);
        let powder = (scraped / 6.0).min(8.0) as usize;
        for k in 0..clumps + powder {
            if self.air.motes.len() >= MAX_MOTES {
                break;
            }
            let random = &mut self.air.random;
            let clump = k < clumps;
            let up = random.range(150.0, 320.0) * if clump { 1.0 } else { 0.6 };
            let out = direction * random.range(40.0, 180.0) + random.range(-30.0, 30.0);
            let size = if clump { random.range(1.6, 3.2) * scale } else { random.range(0.8, 1.6) * scale };
            let at = blade + V2::new(direction * 2.0, random.range(2.0, 14.0) * scale);
            self.air.motes.push(Mote {
                position: at,
                velocity: V2::new(out, up),
                size,
                alpha: if clump { 1.0 } else { 0.75 },
                age: 0.0,
                life: if clump { random.range(1.0, 1.8) } else { random.range(0.5, 0.9) },
                chunk: clump.then_some(blade.y - 2.0),
                ..Default::default()
            });
        }
    }

    /// A puff of powder where it lands.
    fn puff_plow(&mut self, at: V2, scale: f32) {
        for _ in 0..18 {
            if self.air.motes.len() >= MAX_MOTES {
                break;
            }
            let random = &mut self.air.random;
            let angle = random.range(0.1, PI - 0.1);
            let speed = random.range(40.0, 150.0) * scale;
            self.air.motes.push(Mote {
                position: at + V2::new(random.range(-30.0, 30.0) * scale, random.range(0.0, 8.0) * scale),
                velocity: V2::new(angle.cos() * speed, angle.sin() * speed),
                size: random.range(1.0, 2.4) * scale,
                alpha: 0.8,
                age: 0.0,
                life: random.range(0.5, 1.0),
                ..Default::default()
            });
        }
    }

    /// Hops over a snowman standing just ahead of the blade on the same drift, or carries on with a hop begun.
    fn hop_snowmen(&mut self, plow: &mut Plow, id: WindowId, li: usize, blade: f32, dt: f32) {
        if plow.hop > 0.0 {
            // Slow enough a hop that the whole length of it passes over him.
            let length = (plow.kind.front() + plow.kind.back()) * plow.units();
            let duration = HOP.max((length + 30.0) / (SPEED * plow.scale.sqrt()));
            plow.hop += dt / duration;
            if plow.hop >= 1.0 {
                plow.hop = 0.0;
                let at = self.layers[li].index(plow.position.x).map_or(plow.position.y, |i| self.plow_ground(li, i));
                self.puff_plow(V2::new(plow.position.x, at), plow.scale * 0.6);
            }
            return;
        }
        if let Some(height) = self.snowman_ahead(id, blade, plow.direction, 30.0) {
            plow.hop = 1e-3;
            plow.hop_height = height + 16.0;
        }
    }

    pub(super) fn plow_sprite_count(&self) -> usize {
        if self.plow.is_some() { PLOW_SPRITES } else { 0 }
    }

    /// The beacon's glow, blinking, over the plow's picture.
    pub(super) fn write_plow(&self, buffer: &mut [Sprite]) -> usize {
        let Some(plow) = &self.plow else { return 0 };
        if !plow.shown {
            return 0;
        }
        let u = plow.units();
        let (sin, cos) = plow.tilt.sin_cos();
        let mut count = 0;
        for (k, &(bx, by)) in plow.kind.beacons().iter().enumerate() {
            if count >= buffer.len() {
                break;
            }
            // Two beacons blink in turn.
            let blink = ((plow.clock * 5.0 + k as f32 * PI).sin() * 0.5 + 0.5).powf(2.0);
            let (x, y) = (bx * plow.direction * u, by * u);
            let at = plow.position + V2::new(x * cos - y * sin, x * sin + y * cos);
            buffer[count] =
                Sprite { position: at, size: 15.0 * plow.scale, alpha: 0.5 * blink, soft: 1.0, tint: BEACON, tint_amount: 1.0, ..Sprite::default() };
            count += 1;
        }
        count
    }

    /// What is drawn as whole pictures: the plow's body (which frame, where its bottom middle is, and how it is
    /// turned) and the bases of any sausages.
    pub fn plow_pictures(&self) -> Vec<PictureSprite> {
        let mut pictures: Vec<PictureSprite> =
            self.snowman_pictures().chain(self.sausage_pictures()).chain(self.gift_pictures()).chain(self.havoc_pictures()).collect();
        let Some(plow) = &self.plow else { return pictures };
        if !plow.shown {
            return pictures;
        }
        let u = plow.units();
        // The frames step the wheels on about every four points rolled.
        let frame = (plow.rolled / (4.0 * plow.scale)) as usize % FRAMES;
        let (sin, cos) = plow.tilt.sin_cos();
        // The picture reaches below the ground for its shadow: its bottom middle is that far under where it stands.
        let down = -BELOW * u;
        let anchor = plow.position + V2::new(-down * sin, down * cos);
        pictures.push(PictureSprite {
            picture: plow.kind.first_picture() + frame,
            anchor,
            angle: plow.tilt,
            flipped: plow.direction < 0.0,
            scale: plow.scale,
        });
        pictures
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snowy() -> SnowSimulation {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        let ground = &mut sim.layers[0];
        for i in 0..ground.count() {
            ground.set(i, 12.0);
        }
        ground.refresh_top();
        sim
    }

    fn run(sim: &mut SnowSimulation, seconds: f32) -> Vec<(V2, bool)> {
        let mut seen = Vec::new();
        let mut t = 0.0;
        while sim.plowing() && t < seconds {
            sim.tend_plow(1.0 / 60.0);
            sim.tend_snowmen(1.0 / 60.0);
            sim.air.advance_motes(1.0 / 60.0);
            if let Some(plow) = &sim.plow {
                seen.push((plow.position, matches!(plow.stage, Stage::Falling { .. })));
            }
            t += 1.0 / 60.0;
        }
        seen
    }

    #[test]
    fn the_plow_clears_the_ground_and_leaves() {
        let mut sim = snowy();
        assert!(sim.send_plow(true, 1.0));
        assert!(!sim.send_plow(true, 1.0), "one at a time");
        run(&mut sim, 30.0);
        assert!(!sim.plowing(), "it drove off");
        let left: f32 = sim.layers[0].heights.iter().sum::<f32>() / sim.layers[0].count() as f32;
        assert!(left <= KEEP + 0.01, "{left}");
    }

    #[test]
    fn no_snow_no_plow() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        assert!(!sim.send_plow(true, 1.0));
    }

    #[test]
    fn it_hops_over_snowmen() {
        let mut sim = snowy();
        let i = sim.layers[0].index(400.0).unwrap();
        let y = sim.layers[0].surface(i) - 2.0;
        assert!(sim.build_snowman(V2::new(400.0, y)));
        sim.send_plow(false, 1.0);
        let mut hopped = false;
        for _ in 0..1800 {
            sim.tend_plow(1.0 / 60.0);
            sim.tend_snowmen(1.0 / 60.0);
            hopped |= sim.plow.as_ref().is_some_and(|plow| plow.hop > 0.0);
            if !sim.plowing() {
                break;
            }
        }
        assert!(hopped);
        assert_eq!(sim.snowman_count(), 1, "the snowman still stands");
    }

    #[test]
    fn off_a_window_it_lands_on_the_ground_and_drives_away() {
        use crate::geometry::Rect;
        use std::collections::HashSet;
        let mut sim = snowy();
        let surface = super::super::WindowSurface {
            id: 42,
            frame: Rect { x: 300.0, y: 200.0, width: 300.0, height: 200.0 },
            blockers: Vec::new(),
            cover: Vec::new(),
            corner_radius: 0.0,
            corner_exponent: 2.0,
        };
        sim.update_windows(&[surface], 0.1, &HashSet::new(), &HashSet::new(), false);
        let li = sim.plow_layer(42).unwrap();
        for i in 0..sim.layers[li].count() {
            sim.layers[li].set(i, 8.0);
        }
        sim.layers[li].refresh_top();
        // Only the window: the ground is bare.
        for i in 0..sim.layers[0].count() {
            sim.layers[0].set(i, 0.0);
        }
        sim.layers[0].refresh_top();
        assert!(sim.send_plow(true, 1.0));
        let seen = run(&mut sim, 30.0);
        assert!(!sim.plowing(), "it left");
        assert!(seen.iter().any(|(_, falling)| *falling), "it fell off the window");
        // After the fall it was on the ground, not gone from the middle of the air.
        let after: Vec<&(V2, bool)> = seen.iter().skip_while(|(_, falling)| !falling).skip_while(|(_, falling)| *falling).collect();
        assert!(!after.is_empty(), "it carried on after landing");
        assert!(after.iter().all(|(p, _)| p.y < 40.0), "on the ground");
        let last = after.last().unwrap().0;
        assert!(last.x < 0.0 || last.x > 800.0, "it drove off the screen: {last:?}");
        let left: f32 = sim.layers[li].heights.iter().sum::<f32>() / sim.layers[li].count() as f32;
        assert!(left < 2.0, "{left}");
    }

    #[test]
    fn it_shows_as_a_picture_and_a_glow() {
        let mut sim = snowy();
        sim.send_plow(false, 1.0);
        for _ in 0..120 {
            sim.tend_plow(1.0 / 60.0);
        }
        let pictures = sim.plow_pictures();
        assert_eq!(pictures.len(), 1);
        assert!(pictures[0].picture < PLOW_PICTURES.len());
        let mut buffer = vec![Sprite::default(); sim.sprite_count()];
        assert!(sim.write_sprites(&mut buffer) <= buffer.len());
    }
}
