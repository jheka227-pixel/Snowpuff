//! A prank for the snowball fight (fork addition): a friend sends a sausage on a round statuette base, and it flies
//! onto this screen, lands on the drifts or on a window's top edge, bounces and wobbles there, standing itself back up
//! like a roly-poly toy. A secret click makes it vanish in a puff.
//!
//! The base is a rigid body drawn as a picture (`PictureSprite`); the sausage is a soft chain of points pulled
//! straight by a spring, drawn with round sprites.

use std::f32::consts::PI;

use super::{MAX_MOTES, Mote, PictureSprite, SnowSimulation, Sprite, WindowId};
use crate::geometry::V2;

/// The base's picture, in `PLOW_PICTURES`.
pub(super) const BASE_PICTURE: usize = 8;
/// The base's picture reaches this far below where it stands, in points.
const BASE_BELOW: f32 = 1.2;
/// How tall and wide the base is, in points: the sausage stands on its top.
const BASE_HEIGHT: f32 = 12.0;
const BASE_WIDTH: f32 = 30.0;
/// The sausage: its points, its length and how thick it is.
const POINTS: usize = 12;
const LENGTH: f32 = 50.0;
const RADIUS: f32 = 6.4;
/// How many may be about at once.
const MOST: usize = 6;
/// Sprites one takes, at most.
pub(super) const SAUSAGE_SPRITES: usize = 64;
const GRAVITY: f32 = 1500.0;

const SKIN: [f32; 3] = [0.95, 0.72, 0.6];
const SKIN_LIGHT: [f32; 3] = [1.0, 0.86, 0.78];
const SKIN_DARK: [f32; 3] = [0.84, 0.55, 0.45];

#[derive(Clone, Debug)]
pub(super) struct Sausage {
    /// The middle of the base's bottom, its motion, how far it is turned (radians, counterclockwise) and how fast.
    position: V2,
    velocity: V2,
    angle: f32,
    spin: f32,
    /// The drift it stands on, and where along it, so it rides along with a window that moves.
    resting: Option<(WindowId, f32)>,
    /// The sausage's points from the base up, and where they were a step ago.
    points: [V2; POINTS],
    previous: [V2; POINTS],
    age: f32,
}

impl Sausage {
    fn up(&self) -> V2 {
        V2::new(-self.angle.sin(), self.angle.cos())
    }

    /// Where the sausage meets the base's top.
    fn root(&self) -> V2 {
        self.position + self.up() * BASE_HEIGHT
    }

    fn bounds(&self) -> [f32; 4] {
        let mut b = [self.position.x - BASE_WIDTH / 2.0, self.position.y - 2.0, self.position.x + BASE_WIDTH / 2.0, self.position.y + BASE_HEIGHT];
        for p in &self.points {
            b[0] = b[0].min(p.x - RADIUS);
            b[1] = b[1].min(p.y - RADIUS);
            b[2] = b[2].max(p.x + RADIUS);
            b[3] = b[3].max(p.y + RADIUS);
        }
        b
    }
}

impl SnowSimulation {
    /// A sausage flies in from one side of the screen, sent by a friend.
    pub fn send_sausage(&mut self) {
        if self.sausages.len() >= MOST {
            self.sausages.remove(0);
        }
        let random = &mut self.air.random;
        let from_left = random.next() < 0.5;
        let side = if from_left { 1.0 } else { -1.0 };
        let position = V2::new(if from_left { -30.0 } else { self.width + 30.0 }, self.height * random.range(0.45, 0.75));
        let velocity = V2::new(side * random.range(380.0, 620.0), random.range(250.0, 520.0));
        let angle = -side * random.range(0.6, 1.4);
        let spin = -side * random.range(4.0, 9.0);
        let mut sausage =
            Sausage { position, velocity, angle, spin, resting: None, points: [V2::ZERO; POINTS], previous: [V2::ZERO; POINTS], age: 0.0 };
        let (root, up) = (sausage.root(), sausage.up());
        for i in 0..POINTS {
            sausage.points[i] = root + up * (LENGTH * i as f32 / (POINTS - 1) as f32);
        }
        sausage.previous = sausage.points;
        self.sausages.push(sausage);
        self.restyled = true;
    }

    pub fn sausage_count(&self) -> usize {
        self.sausages.len()
    }

    /// Where the sausages are, to be clicked away: left, bottom, right, top in points from the bottom left.
    pub fn sausage_spots(&self) -> Vec<[f32; 4]> {
        self.sausages
            .iter()
            .map(|sausage| {
                let b = sausage.bounds();
                [b[0] - 4.0, b[1] - 4.0, b[2] + 4.0, b[3] + 4.0]
            })
            .collect()
    }

    /// A secret click at `at`: the sausage there vanishes in a puff. Returns whether there was one.
    pub fn remove_sausage_at(&mut self, at: V2) -> bool {
        let Some(index) = self.sausages.iter().position(|sausage| {
            let b = sausage.bounds();
            at.x >= b[0] - 6.0 && at.x <= b[2] + 6.0 && at.y >= b[1] - 6.0 && at.y <= b[3] + 6.0
        }) else {
            return false;
        };
        let sausage = self.sausages.remove(index);
        for k in 0..POINTS + 3 {
            let at = if k < POINTS { sausage.points[k] } else { sausage.position + V2::new((k - POINTS) as f32 * 8.0 - 8.0, 4.0) };
            for _ in 0..4 {
                if self.air.motes.len() >= MAX_MOTES {
                    break;
                }
                let random = &mut self.air.random;
                let angle = random.range(0.0, 2.0 * PI);
                let speed = random.range(40.0, 200.0);
                self.air.motes.push(Mote {
                    position: at,
                    velocity: V2::new(angle.cos() * speed, angle.sin() * speed + 60.0),
                    size: random.range(1.2, 3.0),
                    alpha: 0.9,
                    age: 0.0,
                    life: random.range(0.4, 0.9),
                    ..Default::default()
                });
            }
        }
        self.restyled = true;
        true
    }

    /// What it can stand on under `x`, no higher than `below`: the drift along the bottom and the windows' top edges,
    /// on the snow lying there. Returns the surface's height and its drift.
    fn sausage_support(&self, x: f32, below: f32) -> Option<(f32, WindowId, f32)> {
        let mut best: Option<(f32, WindowId, f32)> = None;
        for (li, layer) in self.layers.iter().enumerate() {
            let Some(i) = layer.index(x) else { continue };
            if li > 0 && !layer.visible[i] {
                continue;
            }
            let surface = layer.surface(i);
            if surface > below + 0.5 {
                continue;
            }
            if best.is_none_or(|(y, _, _)| surface > y) {
                best = Some((surface, self.ids[li], x - layer.base().x));
            }
        }
        best
    }

    pub(super) fn tend_sausages(&mut self, dt: f32) {
        if self.sausages.is_empty() {
            return;
        }
        let mut sausages = std::mem::take(&mut self.sausages);
        // Small steps keep the springs steady whatever the frame rate.
        let steps = ((dt / (1.0 / 120.0)).ceil() as usize).clamp(1, 8);
        let h = dt / steps as f32;
        for _ in 0..steps {
            for sausage in &mut sausages {
                self.step_sausage(sausage, h);
            }
        }
        // One flown far off the screen is gone.
        sausages.retain(|s| s.position.y > -200.0 && s.position.x > -400.0 && s.position.x < self.width + 400.0);
        self.sausages = sausages;
        if self.sausages_lively() {
            self.restyled = true;
        }
    }

    /// Whether any sausage still flies or wobbles: drawn at the full rate until they all stand still.
    pub(super) fn sausages_lively(&self) -> bool {
        self.sausages.iter().any(|s| {
            let wobble = s.points.iter().zip(&s.previous).map(|(p, q)| (*p - *q).length()).fold(0.0, f32::max);
            s.resting.is_none() || s.velocity.length() > 1.0 || s.spin.abs() > 0.02 || wobble > 0.02
        })
    }

    fn step_sausage(&self, sausage: &mut Sausage, dt: f32) {
        sausage.age += dt;
        // The base: riding its drift, or flying.
        if let Some((id, along)) = sausage.resting {
            match self.ids.iter().position(|&known| known == id) {
                Some(li) => {
                    let layer = &self.layers[li];
                    let x = layer.base().x + along;
                    match layer.index(x) {
                        Some(i) if li == 0 || layer.visible[i] => {
                            let moved = V2::new(x, layer.surface(i)) - sausage.position;
                            // A window yanked hard throws it off.
                            if moved.length() / dt.max(1e-4) > 1500.0 {
                                sausage.resting = None;
                                sausage.velocity = moved / dt.max(1e-4) * 0.5 + V2::new(0.0, 200.0);
                                sausage.spin += (moved.x * 0.05).clamp(-12.0, 12.0);
                            } else {
                                sausage.position = V2::new(x, layer.surface(i));
                                sausage.velocity = moved / dt.max(1e-4);
                            }
                        }
                        _ => sausage.resting = None,
                    }
                }
                None => sausage.resting = None,
            }
        }
        if sausage.resting.is_none() {
            let before = sausage.position;
            sausage.velocity.y -= GRAVITY * dt;
            sausage.position += sausage.velocity * dt;
            // Off the sides it bounces back, once it is on the screen.
            if sausage.age > 0.6 {
                let half = BASE_WIDTH / 2.0;
                if sausage.position.x < half && sausage.velocity.x < 0.0 {
                    sausage.position.x = half;
                    sausage.velocity.x *= -0.5;
                    sausage.spin += 3.0;
                } else if sausage.position.x > self.width - half && sausage.velocity.x > 0.0 {
                    sausage.position.x = self.width - half;
                    sausage.velocity.x *= -0.5;
                    sausage.spin -= 3.0;
                }
            }
            if sausage.velocity.y < 0.0
                && let Some((surface, id, along)) = self.sausage_support(sausage.position.x, before.y)
                && sausage.position.y <= surface
            {
                sausage.position.y = surface;
                let impact = -sausage.velocity.y;
                // Landing tips it over by how crooked it came down; it rights itself from there.
                sausage.spin += -sausage.angle.sin() * impact * 0.02 + sausage.velocity.x * 0.004;
                if impact > 260.0 {
                    sausage.velocity = V2::new(sausage.velocity.x * 0.55, impact * 0.32);
                } else {
                    sausage.velocity = V2::ZERO;
                    sausage.resting = Some((id, along));
                }
            }
        }
        // It turns, and once standing on something a spring rights it, as a roly-poly toy's weighted bottom does.
        let standing = sausage.resting.is_some();
        let righting = if standing { -sausage.angle * 70.0 - sausage.spin * 5.0 } else { -sausage.spin * 0.3 };
        sausage.spin += righting * dt;
        sausage.angle += sausage.spin * dt;
        if sausage.angle > PI {
            sausage.angle -= 2.0 * PI;
        } else if sausage.angle < -PI {
            sausage.angle += 2.0 * PI;
        }

        // The sausage: a chain of points, each pulled toward where it would be standing straight up off the base, so
        // it lags and swings when the base moves and jiggles back.
        let (root, up) = (sausage.root(), sausage.up());
        let segment = LENGTH / (POINTS - 1) as f32;
        let gravity = V2::new(0.0, -GRAVITY * 0.35 * dt * dt);
        for i in 1..POINTS {
            let p = sausage.points[i];
            let moved = (p - sausage.previous[i]) * 0.992;
            sausage.previous[i] = p;
            sausage.points[i] = p + moved + gravity;
        }
        sausage.points[0] = root;
        for _ in 0..6 {
            for i in 1..POINTS {
                let target = root + up * (segment * i as f32);
                // Stiffer near the base, looser toward the tip, for a floppier end.
                let stiffness = 0.16 * (1.0 - 0.55 * i as f32 / POINTS as f32);
                sausage.points[i] += (target - sausage.points[i]) * stiffness;
                let (a, b) = (sausage.points[i - 1], sausage.points[i]);
                let delta = b - a;
                let distance = delta.length().max(1e-4);
                let fix = delta * ((distance - segment) / distance);
                if i == 1 {
                    sausage.points[i] -= fix;
                } else {
                    sausage.points[i - 1] += fix * 0.5;
                    sausage.points[i] -= fix * 0.5;
                }
            }
            sausage.points[0] = root;
        }
    }

    pub(super) fn sausage_sprite_count(&self) -> usize {
        self.sausages.len() * SAUSAGE_SPRITES
    }

    pub(super) fn write_sausages(&self, buffer: &mut [Sprite]) -> usize {
        let mut count = 0;
        for sausage in &self.sausages {
            let mut out = Vec::with_capacity(SAUSAGE_SPRITES);
            draw_sausage(sausage, &mut out);
            for sprite in out.into_iter().take(SAUSAGE_SPRITES) {
                if count >= buffer.len() {
                    return count;
                }
                buffer[count] = sprite;
                count += 1;
            }
        }
        count
    }

    /// The bases, as pictures.
    pub(super) fn sausage_pictures(&self) -> impl Iterator<Item = PictureSprite> + '_ {
        self.sausages.iter().map(|sausage| {
            let down = sausage.up() * -BASE_BELOW;
            PictureSprite { picture: BASE_PICTURE, anchor: sausage.position + down, angle: sausage.angle, flipped: false, scale: 1.0 }
        })
    }
}

fn blob(position: V2, size: f32, color: [f32; 3], amount: f32) -> Sprite {
    Sprite { position, size, alpha: 1.0, soft: -0.5, tint: color, tint_amount: amount, ..Sprite::default() }
}

/// Its sprites, back to front: a dark outline, the body, then a highlight along its lit side.
fn draw_sausage(sausage: &Sausage, out: &mut Vec<Sprite>) {
    let points = &sausage.points;
    // Points along the chain, about a third of its thickness apart.
    let mut along = Vec::with_capacity(48);
    for i in 1..POINTS {
        let (a, b) = (points[i - 1], points[i]);
        let pieces = ((b - a).length() / (RADIUS * 0.45)).ceil().max(1.0) as usize;
        for k in 0..pieces {
            along.push(a + (b - a) * (k as f32 / pieces as f32));
        }
    }
    along.push(points[POINTS - 1]);
    let n = along.len();
    // Thickest in the middle, a little narrower at the base and rounded off at the tip.
    let thickness = |k: usize| -> f32 {
        let t = k as f32 / (n - 1).max(1) as f32;
        RADIUS * (0.92 + 0.12 * (t * PI).sin() - 0.06 * t)
    };
    let step = (n / 18).max(1);
    for k in (0..n).step_by(step) {
        out.push(blob(along[k], thickness(k) + 0.8, SKIN_DARK, 1.0));
    }
    for k in (0..n).step_by(step) {
        out.push(blob(along[k], thickness(k), SKIN, 0.92));
    }
    // The highlight sits on the side facing up and to the left, where the light comes from.
    for k in (step..n.saturating_sub(step)).step_by(step) {
        let next = along[(k + 1).min(n - 1)];
        let previous = along[k.saturating_sub(1)];
        let direction = next - previous;
        let normal = V2::new(-direction.y, direction.x) / direction.length().max(1e-4);
        let lit = if normal.x * -0.6 + normal.y * 0.8 > 0.0 { normal } else { -normal };
        out.push(blob(along[k] + lit * thickness(k) * 0.42, thickness(k) * 0.32, SKIN_LIGHT, 0.95));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snowy() -> SnowSimulation {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        let ground = &mut sim.layers[0];
        for i in 0..ground.count() {
            ground.set(i, 6.0);
        }
        ground.refresh_top();
        sim
    }

    #[test]
    fn it_flies_in_lands_and_stands_up() {
        let mut sim = snowy();
        sim.send_sausage();
        for _ in 0..60 * 8 {
            sim.tend_sausages(1.0 / 60.0);
        }
        assert_eq!(sim.sausage_count(), 1);
        let sausage = &sim.sausages[0];
        assert!(sausage.resting.is_some(), "it came to rest");
        assert!(sausage.angle.abs() < 0.1, "it stands upright: {}", sausage.angle);
        assert!((0.0..800.0).contains(&sausage.position.x));
        // The tip stands well above the base.
        assert!(sausage.points[POINTS - 1].y > sausage.position.y + BASE_HEIGHT + LENGTH * 0.7);
    }

    #[test]
    fn a_secret_click_removes_it() {
        let mut sim = snowy();
        sim.send_sausage();
        for _ in 0..60 * 6 {
            sim.tend_sausages(1.0 / 60.0);
        }
        let spots = sim.sausage_spots();
        assert_eq!(spots.len(), 1);
        assert!(!sim.remove_sausage_at(V2::new(-500.0, -500.0)));
        let middle = V2::new((spots[0][0] + spots[0][2]) / 2.0, (spots[0][1] + spots[0][3]) / 2.0);
        assert!(sim.remove_sausage_at(middle));
        assert_eq!(sim.sausage_count(), 0);
    }

    #[test]
    fn it_lands_on_a_window_and_rides_along() {
        use crate::geometry::Rect;
        use std::collections::HashSet;
        let mut sim = snowy();
        let window = |x: f32| super::super::WindowSurface {
            id: 7,
            frame: Rect { x, y: 0.0, width: 800.0, height: 300.0 },
            blockers: Vec::new(),
            cover: Vec::new(),
            corner_radius: 0.0,
            corner_exponent: 2.0,
        };
        sim.update_windows(&[window(0.0)], 0.1, &HashSet::new(), &HashSet::new(), false);
        sim.send_sausage();
        for _ in 0..60 * 8 {
            sim.tend_sausages(1.0 / 60.0);
        }
        let sausage = &sim.sausages[0];
        assert_eq!(sausage.resting.map(|(id, _)| id), Some(7), "on the window");
        assert!(sausage.position.y >= 299.0);
        let x = sausage.position.x;
        for k in 1..=30 {
            sim.update_windows(&[window(k as f32)], 1.0 / 60.0, &HashSet::new(), &HashSet::new(), true);
            sim.tend_sausages(1.0 / 60.0);
        }
        assert!((sim.sausages[0].position.x - (x + 30.0)).abs() < 3.0, "it rode along");
    }

    #[test]
    fn its_sprites_fit() {
        let mut sim = snowy();
        sim.send_sausage();
        for _ in 0..30 {
            sim.tend_sausages(1.0 / 60.0);
        }
        let mut buffer = vec![Sprite::default(); sim.sprite_count()];
        assert!(sim.write_sprites(&mut buffer) <= buffer.len());
        let mut own = vec![Sprite::default(); SAUSAGE_SPRITES * 2];
        let drawn = sim.write_sausages(&mut own);
        assert!(drawn > 20 && drawn <= SAUSAGE_SPRITES, "{drawn}");
        assert_eq!(sim.sausage_pictures().count(), 1);
    }

    /// Frames of a sausage flying in and settling, for looking at: cargo test dump_sausage -- --ignored
    #[test]
    #[ignore]
    fn dump_sausage() {
        let mut sim = snowy();
        sim.send_sausage();
        let mut frames = Vec::new();
        for frame in 0..60 * 4 {
            sim.tend_sausages(1.0 / 60.0);
            if frame % 6 == 0 {
                let s = &sim.sausages[0];
                let mut out = Vec::new();
                draw_sausage(s, &mut out);
                let sprites: Vec<String> = out
                    .iter()
                    .map(|p| {
                        format!(
                            "[{},{},{},{},{},{},{},{},{}]",
                            p.position.x, p.position.y, p.size, p.alpha, p.soft, p.tint_amount, p.tint[0], p.tint[1], p.tint[2]
                        )
                    })
                    .collect();
                frames.push(format!("{{\"base\":[{},{},{}],\"sprites\":[{}]}}", s.position.x, s.position.y - BASE_BELOW, s.angle, sprites.join(",")));
            }
        }
        std::fs::write("/tmp/sausage.json", format!("[{}]", frames.join(","))).unwrap();
    }
}

#[cfg(test)]
mod together {
    use super::*;

    #[test]
    fn the_plow_and_a_sausage_both_show() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        for i in 0..sim.layers[0].count() {
            sim.layers[0].set(i, 6.0);
        }
        sim.layers[0].refresh_top();
        sim.send_sausage();
        assert!(sim.send_plow(false, 1.0));
        for _ in 0..90 {
            sim.tend_plow(1.0 / 60.0);
            sim.tend_sausages(1.0 / 60.0);
        }
        let pictures = sim.plow_pictures();
        assert!(pictures.iter().any(|p| p.picture == BASE_PICTURE));
        assert!(pictures.iter().any(|p| p.picture < BASE_PICTURE));
    }
}
