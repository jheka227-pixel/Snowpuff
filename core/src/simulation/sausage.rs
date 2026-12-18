//! A prank for the snowball fight (fork addition): a friend sends a sausage on a round statuette base. It flies in from
//! where the friend's snowman stands, tumbling, and sticks by its base to a random spot on the screen, as if to the glass,
//! with a boing. There it stays: the cursor knocks it and it swings and jiggles back, but it can't be shaken off. Only a
//! secret click makes it vanish in a puff.
//!
//! The base is drawn as a picture (`PictureSprite`); the sausage is a soft chain of points pulled straight by a spring,
//! drawn with round sprites.

use std::f32::consts::PI;

use super::{MAX_MOTES, Mote, PictureSprite, SnowSimulation, Sprite};
use crate::geometry::V2;

/// The base's picture, in `PLOW_PICTURES`.
pub(super) const BASE_PICTURE: usize = 8;
/// The base is a round disc stuck flat to the screen, seen face on, this many points across: the sausage sticks out of
/// its middle.
const DISC: f32 = 84.0;
/// The disc's picture is drawn this many points across at its own size.
const DISC_PICTURE: f32 = 46.0;
/// How far from the disc's middle the sausage starts, in points.
const BASE_HEIGHT: f32 = 2.0;
const BASE_WIDTH: f32 = DISC;
/// The sausage: its points, its length and how thick it is.
const POINTS: usize = 14;
const LENGTH: f32 = 150.0;
const RADIUS: f32 = 20.0;
/// Only one at a time: a new one takes the old one's place.
const MOST: usize = 1;
/// A rain of them leaves this many at the most.
const RAIN_MOST: usize = 8;
/// Sprites one takes, at most.
pub(super) const SAUSAGE_SPRITES: usize = 96;
/// Seconds the flight takes.
const FLIGHT: f32 = 1.1;
const GRAVITY: f32 = 900.0;
/// How hard the sausage springs back straight.
const SPRING: f32 = 2500.0;

const SKIN: [f32; 3] = [0.95, 0.72, 0.6];
const SKIN_LIGHT: [f32; 3] = [1.0, 0.86, 0.78];
const SKIN_DARK: [f32; 3] = [0.84, 0.55, 0.45];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Flight {
    /// On its way from `from` to `to`, `elapsed` seconds in.
    Flying { from: V2, to: V2, elapsed: f32 },
    /// Stuck at its spot, its base turned to `rest`.
    Stuck { rest: f32 },
}

#[derive(Clone, Debug)]
pub(super) struct Sausage {
    flight: Flight,
    /// The middle of the base's bottom, how far the base is turned (radians, counterclockwise) and how fast.
    position: V2,
    angle: f32,
    spin: f32,
    /// The sausage's points from the base up, and where they were a step ago.
    points: [V2; POINTS],
    previous: [V2; POINTS],
    /// Where the cursor was a step ago, to push with its speed.
    cursor: Option<V2>,
    /// How far its points moved over the last frame, at most, in points.
    motion: f32,
}

impl Sausage {
    fn up(&self) -> V2 {
        V2::new(-self.angle.sin(), self.angle.cos())
    }

    /// The way the sausage hangs from the base: down, as the base is turned.
    fn down(&self) -> V2 {
        -self.up()
    }

    /// Where the sausage meets the base's top.
    fn root(&self) -> V2 {
        self.position + self.up() * BASE_HEIGHT
    }

    fn bounds(&self) -> [f32; 4] {
        let half = BASE_WIDTH / 2.0;
        let mut b = [self.position.x - half, self.position.y - half, self.position.x + half, self.position.y + half];
        for p in &self.points {
            b[0] = b[0].min(p.x - RADIUS);
            b[1] = b[1].min(p.y - RADIUS);
            b[2] = b[2].max(p.x + RADIUS);
            b[3] = b[3].max(p.y + RADIUS);
        }
        b
    }

    fn stuck(&self) -> bool {
        matches!(self.flight, Flight::Stuck { .. })
    }
}

impl SnowSimulation {
    /// A sausage sent by a friend flies in from `from`, where the friend's snowman stands, or from a side of the screen
    /// when that is not known, and sticks to a random spot.
    pub fn send_sausage(&mut self, from: Option<V2>) {
        if self.sausages.len() >= MOST {
            self.sausages.remove(0);
        }
        let (width, height) = (self.width, self.height);
        let random = &mut self.air.random;
        let from = from.unwrap_or_else(|| {
            let left = random.next() < 0.5;
            V2::new(if left { -40.0 } else { width + 40.0 }, height * random.range(0.2, 0.5))
        });
        // Somewhere it can be seen whole, away from the edges.
        let to = V2::new(random.range(0.12, 0.88) * width, random.range(0.25, 0.8) * height);
        let angle = random.range(-1.0, 1.0);
        let spin = if to.x > from.x { -1.0 } else { 1.0 } * random.range(7.0, 12.0);
        let mut sausage = Sausage {
            flight: Flight::Flying { from, to, elapsed: 0.0 },
            position: from,
            angle,
            spin,
            points: [V2::ZERO; POINTS],
            previous: [V2::ZERO; POINTS],
            cursor: None,
            motion: f32::MAX,
        };
        let (root, down) = (sausage.root(), sausage.down());
        for i in 0..POINTS {
            sausage.points[i] = root + down * (LENGTH * i as f32 / (POINTS - 1) as f32);
        }
        sausage.previous = sausage.points;
        self.sausages.push(sausage);
        self.restyled = true;
    }

    /// Sausages rain down all over the screen (fork chaos): `count` of them, from above, eight at the most.
    pub fn rain_sausages(&mut self, count: usize) {
        for k in 0..count {
            let (width, height) = (self.width, self.height);
            let x = width * (k as f32 + 0.5) / count as f32;
            let from = V2::new(x + self.air.random.range(-80.0, 80.0), height + 120.0 + self.air.random.range(0.0, 200.0));
            let kept: Vec<Sausage> = std::mem::take(&mut self.sausages);
            self.send_sausage(Some(from));
            let new = self.sausages.pop().expect("sent");
            self.sausages = kept;
            self.sausages.push(new);
            while self.sausages.len() > RAIN_MOST {
                self.sausages.remove(0);
            }
        }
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

    pub(super) fn tend_sausages(&mut self, dt: f32, cursor: V2) {
        if self.sausages.is_empty() {
            return;
        }
        let mut sausages = std::mem::take(&mut self.sausages);
        // Small steps keep the springs steady whatever the frame rate.
        let steps = ((dt / (1.0 / 120.0)).ceil() as usize).clamp(1, 8);
        let h = dt / steps as f32;
        let mut boings = Vec::new();
        for sausage in &mut sausages {
            // A cursor that jumped, or came from off the screen, pushes from where it is, not along the way.
            let last = sausage.cursor.filter(|&last| (cursor - last).length() < 300.0).unwrap_or(cursor);
            let speed = (cursor - last) / dt.max(1e-4);
            let before = sausage.points;
            for step in 0..steps {
                // The cursor moves on a little each small step, from where it was to where it is.
                let t = (step + 1) as f32 / steps as f32;
                let at = last + (cursor - last) * t;
                if step_sausage(sausage, h, at, speed) {
                    boings.push(sausage.position);
                }
            }
            sausage.cursor = Some(cursor);
            sausage.motion = sausage.points.iter().zip(&before).map(|(p, q)| (*p - *q).length()).fold(0.0, f32::max);
        }
        self.sausages = sausages;
        for at in boings {
            self.boing(at);
        }
        if self.sausages_lively() {
            self.restyled = true;
        }
    }

    /// A little puff where one sticks.
    fn boing(&mut self, at: V2) {
        for _ in 0..12 {
            if self.air.motes.len() >= MAX_MOTES {
                break;
            }
            let random = &mut self.air.random;
            let angle = random.range(0.0, 2.0 * PI);
            let speed = random.range(30.0, 110.0);
            self.air.motes.push(Mote {
                position: at,
                velocity: V2::new(angle.cos() * speed, angle.sin() * speed),
                size: random.range(0.9, 1.8),
                alpha: 0.7,
                age: 0.0,
                life: random.range(0.3, 0.6),
                ..Default::default()
            });
        }
    }

    /// Whether any sausage still flies or wobbles: drawn at the full rate until they all hang still.
    pub(super) fn sausages_lively(&self) -> bool {
        self.sausages.iter().any(|s| !s.stuck() || s.spin.abs() > 0.02 || s.motion > 0.03)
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
            // The disc lies flat on the glass, whichever way the sausage leans: its picture's bottom is under its middle.
            PictureSprite {
                picture: BASE_PICTURE,
                anchor: sausage.position - V2::new(0.0, DISC / 2.0),
                angle: 0.0,
                flipped: false,
                scale: DISC / DISC_PICTURE,
            }
        })
    }
}

/// Moves a sausage on by `dt`, the cursor at `cursor` moving at `speed`; returns whether it stuck just now.
fn step_sausage(sausage: &mut Sausage, dt: f32, cursor: V2, speed: V2) -> bool {
    let mut stuck_now = false;
    match sausage.flight {
        Flight::Flying { from, to, elapsed } => {
            let elapsed = elapsed + dt;
            let t = (elapsed / FLIGHT).min(1.0);
            // An arc that rises and comes down onto the spot.
            let lift = 0.5 * GRAVITY * FLIGHT * FLIGHT * t * (1.0 - t);
            sausage.position = from + (to - from) * t + V2::new(0.0, lift);
            sausage.angle += sausage.spin * dt;
            if t >= 1.0 {
                // It slaps on at a slant and boings toward upright.
                let rest = (sausage.angle.sin().atan2(sausage.angle.cos()) * 0.35).clamp(-0.45, 0.45);
                let turn = sausage.spin.signum();
                sausage.flight = Flight::Stuck { rest };
                sausage.angle = rest + turn * 0.5;
                sausage.spin = -turn * 6.0;
                // The sausage whips on with the slap.
                for i in 1..POINTS {
                    let kick = V2::new(turn * 2.2 * i as f32 / POINTS as f32, 0.0);
                    sausage.previous[i] = sausage.points[i] - kick;
                }
                stuck_now = true;
            } else {
                sausage.flight = Flight::Flying { from, to, elapsed };
            }
        }
        Flight::Stuck { rest } => {
            // The base wobbles a little on its sucker and settles.
            sausage.spin += (-(sausage.angle - rest) * 160.0 - sausage.spin * 7.0) * dt;
            sausage.angle += sausage.spin * dt;
        }
    }

    // The sausage: a chain of points, each pulled toward where it would stand straight off the base, so it lags and
    // swings as the base moves or the cursor knocks it, and springs back.
    let (root, up) = (sausage.root(), sausage.down());
    let segment = LENGTH / (POINTS - 1) as f32;
    // Flying, it keeps straight; it goes soft once it sticks.
    if !sausage.stuck() {
        for i in 0..POINTS {
            sausage.points[i] = root + up * (segment * i as f32);
        }
        sausage.previous = sausage.points;
        return stuck_now;
    }
    for i in 1..POINTS {
        let p = sausage.points[i];
        let moved = (p - sausage.previous[i]) * 0.985;
        // A spring toward standing straight, stiffer near the base and looser toward the tip: it swings a few
        // times, about five a second, and settles.
        let target = root + up * (segment * i as f32);
        let spring = (target - p) * (SPRING * (1.0 - 0.55 * i as f32 / POINTS as f32) * dt * dt);
        sausage.previous[i] = p;
        sausage.points[i] = p + moved + spring;
    }
    sausage.previous[0] = sausage.points[0];
    // The cursor pushes the points it runs into, and drags them along with its speed.
    if sausage.stuck() {
        for i in 1..POINTS {
            let away = sausage.points[i] - cursor;
            let distance = away.length();
            let reach = RADIUS + 3.0;
            if distance < reach && distance > 1e-3 {
                let push = away / distance * (reach - distance);
                sausage.points[i] += push * 0.8 + speed * dt * 0.5;
            }
        }
    }
    sausage.points[0] = root;
    for _ in 0..3 {
        for i in 1..POINTS {
            let (a, b) = (sausage.points[i - 1], sausage.points[i]);
            let delta = b - a;
            let distance = delta.length().max(1e-4);
            // Soft, so it only keeps the sausage from stretching when knocked, and never fights the spring.
            let fix = delta * ((distance - segment) / distance * 0.6);
            if i == 1 {
                sausage.points[i] -= fix;
            } else {
                sausage.points[i - 1] += fix * 0.5;
                sausage.points[i] -= fix * 0.5;
            }
        }
        sausage.points[0] = root;
    }
    // However hard it is knocked, it stretches a little at most.
    for i in 1..POINTS {
        let delta = sausage.points[i] - sausage.points[i - 1];
        let distance = delta.length();
        if distance > segment * 1.12 {
            sausage.points[i] = sausage.points[i - 1] + delta * (segment * 1.12 / distance);
        }
    }
    stuck_now
}

fn blob(position: V2, size: f32, color: [f32; 3], amount: f32) -> Sprite {
    Sprite { position, size, alpha: 1.0, soft: -0.5, tint: color, tint_amount: amount, ..Sprite::default() }
}

/// Its sprites, back to front: a dark outline, the body, then a highlight along its lit side.
fn draw_sausage(sausage: &Sausage, out: &mut Vec<Sprite>) {
    let points = &sausage.points;
    // Points along the chain, about half its thickness apart.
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

    const AWAY: V2 = V2::new(-10_000.0, -10_000.0);

    fn settled() -> SnowSimulation {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.send_sausage(Some(V2::new(100.0, 80.0)));
        for _ in 0..60 * 9 {
            sim.tend_sausages(1.0 / 60.0, AWAY);
        }
        sim
    }

    #[test]
    fn it_flies_in_and_sticks_to_the_screen() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.send_sausage(Some(V2::new(100.0, 80.0)));
        let Flight::Flying { to, .. } = sim.sausages[0].flight else { panic!("flying") };
        for _ in 0..60 * 9 {
            sim.tend_sausages(1.0 / 60.0, AWAY);
        }
        let sausage = &sim.sausages[0];
        assert!(sausage.stuck());
        assert!((sausage.position - to).length() < 0.01, "it stays where it stuck");
        assert!(!sim.sausages_lively(), "and comes to hang still");
        // The tip stands off the base, not flopped down.
        let tip = sausage.points[POINTS - 1] - sausage.root();
        assert!(tip.length() > LENGTH * 0.8);
    }

    #[test]
    fn the_cursor_makes_it_swing_but_not_fall() {
        let mut sim = settled();
        let (position, root) = (sim.sausages[0].position, sim.sausages[0].root());
        let still = sim.sausages[0].points[POINTS - 1];
        let middle = sim.sausages[0].points[POINTS / 2];
        // Swipe across its middle.
        for k in 0..12 {
            let at = middle + V2::new(-40.0 + k as f32 * 7.0, 0.0);
            sim.tend_sausages(1.0 / 60.0, at);
        }
        assert!(sim.sausages_lively(), "it swings");
        let swung = (sim.sausages[0].points[POINTS - 1] - still).length();
        assert!(swung > 3.0, "{swung}");
        let _ = root;
        for _ in 0..60 * 9 {
            sim.tend_sausages(1.0 / 60.0, AWAY);
        }
        assert_eq!(sim.sausages[0].position, position, "still stuck");
        assert!(!sim.sausages_lively());
    }

    #[test]
    fn a_secret_click_removes_it() {
        let mut sim = settled();
        let spots = sim.sausage_spots();
        assert_eq!(spots.len(), 1);
        assert!(!sim.remove_sausage_at(V2::new(-500.0, -500.0)));
        let middle = V2::new((spots[0][0] + spots[0][2]) / 2.0, (spots[0][1] + spots[0][3]) / 2.0);
        assert!(sim.remove_sausage_at(middle));
        assert_eq!(sim.sausage_count(), 0);
    }

    #[test]
    fn its_base_is_among_the_pictures() {
        assert_eq!(super::super::PLOW_PICTURES[BASE_PICTURE], "sausage-base");
    }

    #[test]
    fn from_nowhere_it_comes_from_a_side() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.send_sausage(None);
        let x = sim.sausages[0].position.x;
        assert!(!(0.0..=800.0).contains(&x));
    }

    #[test]
    fn its_sprites_fit() {
        let mut sim = settled();
        sim.send_sausage(None);
        for _ in 0..30 {
            sim.tend_sausages(1.0 / 60.0, AWAY);
        }
        let mut buffer = vec![Sprite::default(); sim.sprite_count()];
        assert!(sim.write_sprites(&mut buffer) <= buffer.len());
        let mut own = vec![Sprite::default(); SAUSAGE_SPRITES * 2];
        let drawn = sim.write_sausages(&mut own);
        assert!(drawn > 40 && drawn <= SAUSAGE_SPRITES, "{drawn}");
        assert_eq!(sim.sausage_pictures().count(), 1, "a new one takes the old one's place");
    }

    #[test]
    fn the_plow_and_a_sausage_both_show() {
        let mut sim = settled();
        for i in 0..sim.layers[0].count() {
            sim.layers[0].set(i, 6.0);
        }
        sim.layers[0].refresh_top();
        assert!(sim.send_plow(false, 1.0));
        for _ in 0..90 {
            sim.tend_plow(1.0 / 60.0);
        }
        let pictures = sim.plow_pictures();
        assert!(pictures.iter().any(|p| p.picture == BASE_PICTURE));
        assert!(pictures.iter().any(|p| p.picture < BASE_PICTURE));
    }

    /// Frames of a sausage flying in, sticking, and swiped by the cursor: cargo test dump_sausage -- --ignored
    #[test]
    #[ignore]
    fn dump_sausage() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.send_sausage(Some(V2::new(80.0, 60.0)));
        let mut frames = Vec::new();
        for frame in 0..60 * 6 {
            // At three seconds the cursor sweeps across it.
            let cursor = if (180..202).contains(&frame) {
                let s = &sim.sausages[0];
                let middle = s.points[POINTS * 2 / 3];
                middle + V2::new(-60.0 + (frame - 180) as f32 * 6.0, 0.0)
            } else {
                AWAY
            };
            sim.tend_sausages(1.0 / 60.0, cursor);
            if frame % 4 == 0 {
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
                frames.push(format!(
                    "{{\"base\":[{},{},{}],\"cursor\":[{},{}],\"sprites\":[{}]}}",
                    s.position.x,
                    s.position.y - DISC / 2.0,
                    0.0,
                    cursor.x,
                    cursor.y,
                    sprites.join(",")
                ));
            }
        }
        std::fs::write("/tmp/sausage.json", format!("[{}]", frames.join(","))).unwrap();
    }
}
