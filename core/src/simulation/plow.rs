//! A little snowplow that clears the drifts (fork addition).
//!
//! Sent now and then, or by hand, it drives along the drift at the bottom of the screen from one side to the other, then
//! drops onto each window with snow on it and drives across that too, its blade scraping the snow off and throwing it
//! up in clumps and powder. Its beacon blinks, its wheels turn, and it hops over any snowman in its way. It is drawn
//! from the simulation's round sprites, as the snowmen are.

use std::f32::consts::PI;

use super::{MAX_MOTES, Mote, SnowSimulation, Sprite, WindowId};
use crate::geometry::V2;

/// Points a second along a drift.
const SPEED: f32 = 120.0;
/// Half the length of the plow, blade to bumper, in points.
const HALF: f32 = 24.0;
/// Snow it leaves behind on the ground, in points.
const KEEP: f32 = 0.4;
/// Windows it visits on one trip.
const MOST_WINDOWS: usize = 6;
/// Sprites one plow takes, at most.
pub(super) const PLOW_SPRITES: usize = 96;
/// Seconds a hop over a snowman takes.
const HOP: f32 = 0.55;

const BODY: [f32; 3] = [1.0, 0.74, 0.16];
const BODY_DARK: [f32; 3] = [0.9, 0.55, 0.1];
const CAB: [f32; 3] = [0.98, 0.45, 0.32];
const GLASS: [f32; 3] = [0.62, 0.84, 0.98];
const TYRE: [f32; 3] = [0.16, 0.16, 0.2];
const HUB: [f32; 3] = [0.78, 0.8, 0.86];
const BLADE: [f32; 3] = [0.72, 0.76, 0.84];
const BEACON: [f32; 3] = [1.0, 0.5, 0.05];
const INK: [f32; 3] = [0.08, 0.08, 0.1];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Dropping onto a window's top edge from above, `height` points over it.
    Dropping {
        height: f32,
        speed: f32,
    },
    Driving,
    /// Gone over the end of a window: falling and tumbling, from where it left.
    Falling {
        position: V2,
        velocity: V2,
        turn: f32,
        age: f32,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Plow {
    /// The drifts still to clear, the one it is on first.
    route: Vec<WindowId>,
    /// From the left of its drift's layer.
    x: f32,
    direction: f32,
    stage: Stage,
    /// Seconds since it set out: blinks the beacon and turns the wheels.
    clock: f32,
    /// How far along a hop it is, zero when on the snow.
    hop: f32,
    hop_height: f32,
    /// Snow pushed up in front of the blade, in square points; it spills over as it grows.
    berm: f32,
    /// Where it was last drawn, and how tilted.
    position: V2,
    tilt: f32,
    shown: bool,
    scale: f32,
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
        let direction = if self.air.random.next() < 0.5 { 1.0 } else { -1.0 };
        let mut plow = Plow {
            route,
            x: 0.0,
            direction,
            stage: Stage::Driving,
            clock: 0.0,
            hop: 0.0,
            hop_height: 0.0,
            berm: 0.0,
            position: V2::ZERO,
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

    /// Puts the plow at the start of the drift first on its route: off the screen's edge for the ground, dropping
    /// from above for a window.
    fn start_leg(&self, plow: &mut Plow) {
        let Some(&id) = plow.route.first() else { return };
        let Some(li) = self.ids.iter().position(|&known| known == id) else { return };
        let layer = &self.layers[li];
        let half = HALF * plow.scale;
        if li == 0 {
            plow.x = if plow.direction > 0.0 { -half * 2.5 } else { layer.width() + half * 2.5 };
            plow.stage = Stage::Driving;
        } else {
            // Windows are crossed the other way from the last, so it zigzags down the screen.
            plow.direction = -plow.direction;
            plow.x = if plow.direction > 0.0 { half * 1.1 } else { layer.width() - half * 1.1 };
            plow.stage = Stage::Dropping { height: 160.0, speed: 0.0 };
        }
        plow.berm = 0.0;
        plow.hop = 0.0;
    }

    pub(super) fn tend_plow(&mut self, dt: f32) {
        let Some(mut plow) = self.plow.take() else { return };
        plow.clock += dt;
        let half = HALF * plow.scale;
        let keep_going = loop {
            let Some(&id) = plow.route.first() else { break false };
            let Some(li) = self.ids.iter().position(|&known| known == id) else {
                // Its window went: on to the next.
                plow.route.remove(0);
                self.start_leg(&mut plow);
                continue;
            };
            match plow.stage {
                Stage::Falling { mut position, mut velocity, mut turn, mut age } => {
                    age += dt;
                    velocity.y -= 900.0 * dt;
                    position += velocity * dt;
                    turn += plow.direction * -3.2 * dt;
                    plow.position = position;
                    plow.tilt = turn;
                    plow.shown = true;
                    if age > 0.7 || position.y < -60.0 {
                        self.puff_plow(position, plow.scale);
                        plow.route.remove(0);
                        self.start_leg(&mut plow);
                        if plow.route.is_empty() {
                            break false;
                        }
                    } else {
                        plow.stage = Stage::Falling { position, velocity, turn, age };
                    }
                    break true;
                }
                Stage::Dropping { mut height, mut speed } => {
                    speed += 1100.0 * dt;
                    height -= speed * dt;
                    if height <= 0.0 {
                        // A little bounce as it lands.
                        if speed > 160.0 {
                            speed = -speed * 0.3;
                            height = 0.0;
                            self.puff_plow(self.plow_ground(li, plow.x), plow.scale * 0.6);
                        } else {
                            plow.stage = Stage::Driving;
                            plow.position = self.plow_ground(li, plow.x);
                            break true;
                        }
                    }
                    plow.stage = Stage::Dropping { height, speed };
                    plow.position = self.plow_ground(li, plow.x) + V2::new(0.0, height.max(0.0));
                    plow.tilt = 0.0;
                    plow.shown = self.layers[li].index(self.layers[li].base().x + plow.x).is_some_and(|i| self.layers[li].visible[i]);
                    break true;
                }
                Stage::Driving => {
                    let width = self.layers[li].width();
                    let before = plow.x;
                    plow.x += plow.direction * SPEED * plow.scale.sqrt() * dt;
                    // The blade scrapes what lies between where it was and where it is.
                    let blade_from = before + plow.direction * half;
                    let blade_to = plow.x + plow.direction * half;
                    let scraped = self.scrape(li, blade_from, blade_to);
                    plow.berm = plow.berm * (-1.5 * dt).exp() + scraped;
                    let blade = self.plow_ground(li, blade_to.clamp(0.0, width));
                    self.spray_plow(blade, plow.direction, scraped, plow.berm, plow.scale);
                    self.hop_snowmen(&mut plow, id, li, dt);
                    let ground = self.plow_ground(li, plow.x.clamp(0.0, width));
                    let hop = if plow.hop > 0.0 { 4.0 * plow.hop_height * plow.hop * (1.0 - plow.hop) } else { 0.0 };
                    plow.position = ground + V2::new(0.0, hop);
                    plow.position.x = self.layers[li].base().x + plow.x;
                    // It rocks a little over the uneven snow.
                    plow.tilt = (plow.clock * 9.0).sin() * 0.025 + if plow.hop > 0.0 { plow.direction * (0.5 - plow.hop) * 0.5 } else { 0.0 };
                    let layer = &self.layers[li];
                    plow.shown = layer.index(plow.position.x).is_none_or(|i| layer.visible[i]);
                    let past = if plow.direction > 0.0 {
                        plow.x > width + if li == 0 { half * 2.5 } else { half * 0.2 }
                    } else {
                        plow.x < if li == 0 { -half * 2.5 } else { -half * 0.2 }
                    };
                    if past {
                        if li == 0 {
                            plow.route.remove(0);
                            self.start_leg(&mut plow);
                            if plow.route.is_empty() {
                                break false;
                            }
                        } else {
                            let velocity = V2::new(plow.direction * SPEED * 0.8, 120.0);
                            plow.stage = Stage::Falling { position: plow.position, velocity, turn: 0.0, age: 0.0 };
                        }
                    }
                    break true;
                }
            }
        };
        if keep_going && !plow.route.is_empty() {
            self.plow = Some(plow);
        }
        self.restyled = true;
        self.air.heights_changed = true;
    }

    /// Where the plow's wheels touch at `x` from the left of layer `li`: on the bed under the snow.
    fn plow_ground(&self, li: usize, x: f32) -> V2 {
        let layer = &self.layers[li];
        let at = layer.base().x + x;
        match layer.index(at) {
            Some(i) => V2::new(at, layer.floor(i) + layer.heights[i].min(KEEP)),
            None => V2::new(at, layer.base().y),
        }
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
    fn spray_plow(&mut self, blade: V2, direction: f32, scraped: f32, berm: f32, scale: f32) {
        let random = &mut self.air.random;
        let clumps = (scraped / 14.0).min(6.0) as usize + usize::from(random.next() < scraped / 14.0 % 1.0);
        let powder = (scraped / 6.0).min(8.0) as usize;
        for k in 0..clumps + powder {
            if self.air.motes.len() >= MAX_MOTES {
                break;
            }
            let random = &mut self.air.random;
            let clump = k < clumps;
            let up = random.range(140.0, 300.0) * if clump { 1.0 } else { 0.6 };
            let out = direction * random.range(40.0, 170.0) + random.range(-30.0, 30.0);
            let size = if clump { random.range(1.6, 3.2) * (0.8 + (berm / 600.0).min(0.6)) * scale } else { random.range(0.8, 1.6) * scale };
            let at = blade + V2::new(direction * 3.0, random.range(2.0, 10.0) * scale);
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

    /// A puff of powder where it lands or goes.
    fn puff_plow(&mut self, at: V2, scale: f32) {
        for _ in 0..16 {
            if self.air.motes.len() >= MAX_MOTES {
                break;
            }
            let random = &mut self.air.random;
            let angle = random.range(0.1, PI - 0.1);
            let speed = random.range(40.0, 140.0) * scale;
            self.air.motes.push(Mote {
                position: at + V2::new(random.range(-14.0, 14.0) * scale, random.range(0.0, 8.0) * scale),
                velocity: V2::new(angle.cos() * speed, angle.sin() * speed),
                size: random.range(1.0, 2.2) * scale,
                alpha: 0.8,
                age: 0.0,
                life: random.range(0.5, 1.0),
                ..Default::default()
            });
        }
    }

    /// Hops over a snowman standing just ahead on the same drift, or carries on with a hop begun.
    fn hop_snowmen(&mut self, plow: &mut Plow, id: WindowId, li: usize, dt: f32) {
        if plow.hop > 0.0 {
            plow.hop += dt / HOP;
            if plow.hop >= 1.0 {
                plow.hop = 0.0;
                self.puff_plow(self.plow_ground(li, plow.x), plow.scale * 0.5);
            }
            return;
        }
        let half = HALF * plow.scale;
        let base = self.layers[li].base().x;
        let front = base + plow.x + plow.direction * half;
        if let Some(height) = self.snowman_ahead(id, front, plow.direction, half * 1.2) {
            plow.hop = 1e-3;
            plow.hop_height = height + 10.0;
        }
    }

    pub(super) fn plow_sprite_count(&self) -> usize {
        if self.plow.is_some() { PLOW_SPRITES } else { 0 }
    }

    pub(super) fn write_plow(&self, buffer: &mut [Sprite]) -> usize {
        let Some(plow) = &self.plow else { return 0 };
        if !plow.shown {
            return 0;
        }
        let mut out = Vec::with_capacity(PLOW_SPRITES);
        draw_plow(plow.position, plow.direction, plow.tilt, plow.clock, plow.scale, plow.berm, &mut out);
        let occluders: &[[f32; 4]] = plow
            .route
            .first()
            .and_then(|&id| self.ids.iter().position(|&known| known == id))
            .filter(|_| !matches!(plow.stage, Stage::Falling { .. }))
            .map_or(&[], |li| self.layers[li].occluders.as_slice());
        let mut count = 0;
        for sprite in out.into_iter().take(PLOW_SPRITES) {
            let p = sprite.position;
            if occluders.iter().any(|o| p.x >= o[0] && p.x <= o[2] && p.y >= o[1] && p.y <= o[3]) {
                continue;
            }
            if count >= buffer.len() {
                break;
            }
            buffer[count] = sprite;
            count += 1;
        }
        count
    }
}

fn dot(position: V2, size: f32, color: [f32; 3]) -> Sprite {
    Sprite { position, size: size.max(0.9), alpha: 1.0, soft: -0.55, tint: color, tint_amount: 1.0, ..Sprite::default() }
}

fn glow(position: V2, size: f32, color: [f32; 3], alpha: f32) -> Sprite {
    Sprite { position, size, alpha, soft: 1.0, tint: color, tint_amount: 1.0, ..Sprite::default() }
}

/// The plow's sprites, back to front: `at` is between its wheels on the snow, `direction` the way it faces.
fn draw_plow(at: V2, direction: f32, tilt: f32, clock: f32, scale: f32, berm: f32, out: &mut Vec<Sprite>) {
    let (sin, cos) = tilt.sin_cos();
    // Its own points: x forward, y up, in points at scale one.
    let place = |x: f32, y: f32| -> V2 {
        let (x, y) = (x * direction * scale, y * scale);
        at + V2::new(x * cos - y * sin, x * sin + y * cos)
    };
    let s = scale;

    // The beacon's glow behind everything, blinking.
    let blink = ((clock * 5.0).sin() * 0.5 + 0.5).powf(2.0);
    out.push(glow(place(-8.0, 33.0), 16.0 * s, BEACON, 0.35 * blink));

    // The cab, behind the body: a rounded block with a window.
    for row in 0..3 {
        for col in 0..5 {
            out.push(dot(place(-15.0 + col as f32 * 3.2, 18.0 + row as f32 * 3.6), 4.4 * s, CAB));
        }
    }
    for col in 0..5 {
        out.push(dot(place(-14.0 + col as f32 * 2.6, 24.0), 2.6 * s, GLASS));
    }
    out.push(dot(place(-5.5, 25.4), 0.9 * s, [1.0; 3]));
    out.push(dot(place(-7.5, 25.6), 0.6 * s, [1.0; 3]));
    // The roof and the beacon on it.
    for col in 0..5 {
        out.push(dot(place(-15.0 + col as f32 * 3.2, 28.6), 3.0 * s, CAB));
    }
    out.push(dot(place(-8.0, 33.0), 2.6 * s, BEACON));
    out.push(dot(place(-8.6, 33.8), 0.9 * s, [1.0, 0.92, 0.7]));

    // The body: two rows of round lumps, darker below.
    for k in 0..8 {
        let x = -19.0 + k as f32 * 5.2;
        out.push(dot(place(x, 8.5), 5.0 * s, BODY_DARK));
    }
    for k in 0..8 {
        let x = -19.0 + k as f32 * 5.2;
        out.push(dot(place(x, 12.5), 5.0 * s, BODY));
    }
    // A stripe and a headlight.
    for k in 0..6 {
        out.push(dot(place(-15.0 + k as f32 * 5.0, 10.6), 1.2 * s, [1.0, 0.95, 0.8]));
    }
    out.push(glow(place(19.0, 11.0), 7.0 * s, [1.0, 0.96, 0.7], 0.45));
    out.push(dot(place(18.5, 11.0), 2.0 * s, [1.0, 0.97, 0.78]));

    // Eyes on the bonnet, looking ahead.
    for x in [6.0, 12.0] {
        out.push(dot(place(x, 15.5), 2.5 * s, [1.0; 3]));
        out.push(dot(place(x + 0.8, 15.3), 1.3 * s, INK));
        out.push(dot(place(x + 1.2, 16.0), 0.45 * s, [1.0; 3]));
    }
    // Rosy cheek.
    out.push(glow(place(15.5, 12.5), 2.4 * s, [1.0, 0.45, 0.5], 0.55));

    // Wheels, their spokes turning with the distance gone.
    let turn = -clock * 9.0;
    for x in [-12.0, 9.0] {
        out.push(dot(place(x, 4.6), 5.0 * s, TYRE));
        out.push(dot(place(x, 4.6), 2.2 * s, HUB));
        for k in 0..2 {
            let angle = turn + k as f32 * PI;
            out.push(dot(place(x + angle.cos() * 3.4, 4.6 + angle.sin() * 3.4), 0.9 * s, HUB));
        }
    }

    // The blade out front, on its arm, and the snow heaped against it.
    for k in 0..3 {
        out.push(dot(place(19.0 + k as f32 * 2.0, 6.0), 1.4 * s, BLADE));
    }
    for k in 0..6 {
        let y = 1.5 + k as f32 * 2.6;
        out.push(dot(place(25.0 - (k as f32 - 2.5).abs() * 0.5, y), 2.1 * s, BLADE));
    }
    let heap = (berm / 180.0).clamp(0.0, 1.0);
    if heap > 0.05 {
        for k in 0..5 {
            let t = k as f32 / 4.0;
            let size = (2.0 + 3.6 * heap) * (1.0 - 0.35 * t) * s;
            out.push(Sprite {
                position: place(28.5 + t * 6.0 * heap, 2.0 + (1.0 - t) * 6.0 * heap),
                size,
                alpha: 1.0,
                soft: -0.2,
                tint: [0.9, 0.94, 1.0],
                tint_amount: 0.0,
                lump: 0.3 + t * 0.5,
                ..Sprite::default()
            });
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
            ground.set(i, 12.0);
        }
        ground.refresh_top();
        sim
    }

    #[test]
    fn the_plow_clears_the_ground_and_leaves() {
        let mut sim = snowy();
        assert!(sim.send_plow(true, 1.0));
        assert!(!sim.send_plow(true, 1.0), "one at a time");
        let mut seconds = 0.0;
        while sim.plowing() && seconds < 20.0 {
            sim.tend_plow(1.0 / 60.0);
            sim.air.advance_motes(1.0 / 60.0);
            seconds += 1.0 / 60.0;
        }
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
        for _ in 0..1200 {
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
    fn its_sprites_fit() {
        let mut sim = snowy();
        sim.send_plow(false, 1.0);
        for _ in 0..90 {
            sim.tend_plow(1.0 / 60.0);
        }
        let mut buffer = vec![Sprite::default(); sim.sprite_count()];
        assert!(sim.write_sprites(&mut buffer) <= buffer.len());
        let mut own = vec![Sprite::default(); PLOW_SPRITES];
        let drawn = sim.write_plow(&mut own);
        assert!(drawn > 40, "{drawn}");
    }

    /// Writes the plow's sprites facing each way, with a heap on its blade: cargo test dump_plow -- --ignored
    #[test]
    #[ignore]
    fn dump_plow() {
        let mut lines = Vec::new();
        for (direction, tilt, berm) in [(1.0, 0.0, 0.0), (1.0, 0.0, 200.0), (-1.0, 0.0, 120.0), (1.0, -0.4, 0.0)] {
            let mut out = Vec::new();
            draw_plow(V2::ZERO, direction, tilt, 0.3, 1.0, berm, &mut out);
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
        std::fs::write("/tmp/plow.json", format!("[{}]", lines.join(","))).unwrap();
    }
}
