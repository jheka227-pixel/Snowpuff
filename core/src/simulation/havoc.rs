//! What a friend's super snowballs and streaks do to this player's screen (fork addition): a big hit that plasters
//! snow all over the glass; frost that freezes the screen over, and a blizzard that whites it out, both rubbed off with
//! the cursor; cracks across the glass where a shot struck; and a snowquake that shakes the screen and throws the snow
//! off every window.

use super::{MAX_MOTES, Mote, PictureSprite, SnowSimulation, Sprite};
use std::f32::consts::PI;

use crate::geometry::V2;

/// The cracks' pictures, in `PLOW_PICTURES`.
pub(super) const CRACK_PICTURE: usize = 19;
/// Frost ferns growing from the screen's corners, in `PLOW_PICTURES`: drawn 256 points across at their own size.
pub(super) const FROST_PICTURE: usize = 22;
const FERN_SIZE: f32 = 256.0;
const CRACKS: usize = 3;
/// A crack's picture is this many points across at its own size; it is drawn this much bigger.
const CRACK_SIZE: f32 = 160.0;
const CRACK_SCALE: f32 = 2.2;
/// Seconds a crack stays before the glass falls out of it.
const CRACK_LIFE: f32 = 6.0;
/// The frost and the blizzard: a grid of patches this far apart, each rubbed away on its own.
const CELL: f32 = 40.0;
/// Seconds they take to cover the screen, and how far around the cursor rubbing takes them off.
const COVERING: f32 = 0.8;
const RUB: f32 = 75.0;
/// Seconds a quake shakes.
const QUAKE: f32 = 2.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VeilKind {
    Frost,
    Whiteout,
}

pub(super) struct Veil {
    kind: VeilKind,
    columns: usize,
    rows: usize,
    /// How much of each patch is left, and when it starts to cover.
    cover: Vec<f32>,
    delay: Vec<f32>,
    age: f32,
    life: f32,
    cursor: Option<V2>,
}

struct Crack {
    at: V2,
    picture: usize,
    angle: f32,
    age: f32,
}

#[derive(Default)]
pub(super) struct Havoc {
    veil: Option<Veil>,
    cracks: Vec<Crack>,
    quake: f32,
}

impl Havoc {
    pub(super) fn busy(&self) -> bool {
        self.veil.is_some() || !self.cracks.is_empty() || self.quake > 0.0
    }

    pub(super) fn sprite_count(&self) -> usize {
        self.veil.as_ref().map_or(0, |veil| veil.cover.len())
    }
}

impl SnowSimulation {
    /// A super snowball smacked into the screen: snow plastered all over the glass, the scene jolted hard.
    pub fn big_hit(&mut self) {
        let (width, height) = (self.width, self.height);
        self.shatter(V2::new(width * 0.5, height * 0.55), 2.6, true);
        for _ in 0..4 {
            let random = &mut self.air.random;
            let at = V2::new(random.range(0.12, 0.88) * width, random.range(0.2, 0.85) * height);
            self.shatter(at, 1.4, false);
        }
    }

    /// The screen freezes over, or whites out in a blizzard, for `seconds`: rubbing with the cursor clears it.
    pub fn veil(&mut self, kind: VeilKind, seconds: f32) {
        let columns = (self.width / CELL).ceil() as usize + 1;
        let rows = (self.height / CELL).ceil() as usize + 1;
        let middle = V2::new(self.width / 2.0, self.height / 2.0);
        let mut delay = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            for column in 0..columns {
                let at = V2::new(column as f32 * CELL, row as f32 * CELL);
                let random = &mut self.air.random;
                // Frost creeps in from the edges; a blizzard sweeps across.
                let t = match kind {
                    VeilKind::Frost => 1.0 - ((at - middle).length() / middle.length().max(1.0)).min(1.0),
                    VeilKind::Whiteout => at.x / self.width.max(1.0),
                };
                delay.push(t * COVERING + random.range(0.0, 0.15));
            }
        }
        self.havoc.veil = Some(Veil { kind, columns, rows, cover: vec![1.0; columns * rows], delay, age: 0.0, life: seconds, cursor: None });
    }

    /// Whether the screen is frozen or whited out, and how much of it still is.
    pub fn veiled(&self) -> Option<(VeilKind, f32)> {
        let veil = self.havoc.veil.as_ref()?;
        Some((veil.kind, veil.cover.iter().sum::<f32>() / veil.cover.len().max(1) as f32))
    }

    /// The glass cracks where `count` shots struck it, at random spots.
    pub fn crack_glass(&mut self, count: usize) {
        for _ in 0..count {
            let random = &mut self.air.random;
            let at = V2::new(random.range(0.15, 0.85) * self.width, random.range(0.2, 0.8) * self.height);
            let picture = CRACK_PICTURE + (random.next() * CRACKS as f32) as usize % CRACKS;
            let angle = random.range(-0.6, 0.6);
            self.havoc.cracks.push(Crack { at, picture, angle, age: 0.0 });
            self.shatter(at, 0.8, true);
        }
        while self.havoc.cracks.len() > 6 {
            self.havoc.cracks.remove(0);
        }
    }

    /// A snowquake: the screen shakes, and the snow on every window is thrown off.
    pub fn quake(&mut self) {
        self.havoc.quake = QUAKE;
        let air = &mut self.air;
        for ledge in self.layers.iter_mut().skip(1) {
            air.shed(ledge, 1.0, V2::new(0.0, 60.0), true);
        }
        self.crumble_snowmen(0.0);
    }

    /// How far the quake shakes the scene now, in points.
    pub(super) fn quake_shake(&self) -> V2 {
        let q = self.havoc.quake;
        if q <= 0.0 {
            return V2::ZERO;
        }
        let amount = 16.0 * (q / QUAKE).min(1.0);
        let t = self.air.clock as f32;
        V2::new((t * 61.0).sin() * amount, (t * 47.0).cos() * amount * 0.7)
    }

    pub(super) fn tend_havoc(&mut self, dt: f32, cursor: V2) {
        if self.havoc.quake > 0.0 {
            self.havoc.quake = (self.havoc.quake - dt).max(0.0);
        }
        // The glass falls out of an old crack in shards.
        let mut fallen = Vec::new();
        self.havoc.cracks.retain_mut(|crack| {
            crack.age += dt;
            if crack.age > CRACK_LIFE {
                fallen.push(crack.at);
                false
            } else {
                true
            }
        });
        for at in fallen {
            for _ in 0..40 {
                if self.air.motes.len() >= MAX_MOTES {
                    break;
                }
                let random = &mut self.air.random;
                let offset = V2::new(random.range(-1.0, 1.0), random.range(-1.0, 1.0)) * (CRACK_SIZE * CRACK_SCALE * 0.35);
                self.air.motes.push(Mote {
                    position: at + offset,
                    velocity: V2::new(random.range(-60.0, 60.0), random.range(-40.0, 80.0)),
                    size: random.range(2.0, 5.0),
                    alpha: 0.85,
                    life: random.range(0.8, 1.6),
                    ..Default::default()
                });
            }
        }
        let Some(veil) = &mut self.havoc.veil else { return };
        veil.age += dt;
        // Rubbing: the cursor moving over the veil wipes off the patches it passes.
        let last = veil.cursor.filter(|&last| (cursor - last).length() < 400.0).unwrap_or(cursor);
        let moved = (cursor - last).length();
        veil.cursor = Some(cursor);
        if moved > 0.5 {
            let rub = (moved / 30.0).min(1.0) * if veil.kind == VeilKind::Frost { 0.9 } else { 1.2 };
            let steps = (moved / (RUB * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let at = last + (cursor - last) * (k as f32 / steps as f32);
                let (c0, c1) = (((at.x - RUB) / CELL).floor().max(0.0) as usize, ((at.x + RUB) / CELL).ceil() as usize);
                let (r0, r1) = (((at.y - RUB) / CELL).floor().max(0.0) as usize, ((at.y + RUB) / CELL).ceil() as usize);
                for row in r0..=r1.min(veil.rows - 1) {
                    for column in c0..=c1.min(veil.columns - 1) {
                        let d = (V2::new(column as f32 * CELL, row as f32 * CELL) - at).length();
                        if d < RUB {
                            let i = row * veil.columns + column;
                            veil.cover[i] = (veil.cover[i] - rub * (1.0 - d / RUB) / steps as f32 * 2.0).max(0.0);
                        }
                    }
                }
            }
        }
        // It melts away at the end on its own.
        let left = veil.life - veil.age;
        if left < 2.0 {
            for cover in &mut veil.cover {
                *cover = cover.min((left / 2.0).max(0.0));
            }
        }
        if veil.age >= veil.life || (veil.age > COVERING + 0.3 && veil.cover.iter().all(|&c| c < 0.02)) {
            self.havoc.veil = None;
        }
        self.restyled = true;
    }

    pub(super) fn write_havoc(&self, buffer: &mut [Sprite]) -> usize {
        let Some(veil) = &self.havoc.veil else { return 0 };
        let mut count = 0;
        // Many wide, faint patches overlapping, so together they make an even haze with no spots, rubbed off softly.
        let (tint, alpha) = match veil.kind {
            VeilKind::Frost => ([0.78, 0.9, 1.0], 0.1),
            VeilKind::Whiteout => ([0.97, 0.98, 1.0], 0.45),
        };
        for row in 0..veil.rows {
            for column in 0..veil.columns {
                let i = row * veil.columns + column;
                let cover = veil.cover[i] * ((veil.age - veil.delay[i]) / 0.35).clamp(0.0, 1.0);
                if cover <= 0.01 || count >= buffer.len() {
                    continue;
                }
                let at = V2::new(column as f32 * CELL, row as f32 * CELL);
                buffer[count] =
                    Sprite { position: at, size: CELL * 2.4, alpha: alpha * cover, soft: 1.0, tint, tint_amount: 1.0, ..Sprite::default() };
                count += 1;
            }
        }
        count
    }

    /// How much of the veil is left around `at`, within `reach`, 0 to 1.
    fn veil_left(&self, at: V2, reach: f32) -> f32 {
        let Some(veil) = &self.havoc.veil else { return 0.0 };
        let (mut sum, mut n) = (0.0, 0.0);
        for row in 0..veil.rows {
            for column in 0..veil.columns {
                let p = V2::new(column as f32 * CELL, row as f32 * CELL);
                if (p - at).length() < reach {
                    let i = row * veil.columns + column;
                    sum += veil.cover[i] * ((veil.age - veil.delay[i]) / 0.35).clamp(0.0, 1.0);
                    n += 1.0;
                }
            }
        }
        if n > 0.0 { sum / n } else { 0.0 }
    }

    pub(super) fn havoc_pictures(&self) -> impl Iterator<Item = PictureSprite> + '_ {
        // Frost ferns grow from the corners while the frost there is not rubbed off.
        let mut ferns = Vec::new();
        if self.havoc.veil.as_ref().is_some_and(|veil| veil.kind == VeilKind::Frost) {
            let (w, h) = (self.width, self.height);
            let scale = w.min(h) * 0.55 / FERN_SIZE;
            let half = FERN_SIZE * scale / 2.0;
            let corners = [
                (V2::new(half, 0.0), 0.0, false, V2::new(0.0, 0.0)),
                (V2::new(w - half, 0.0), 0.0, true, V2::new(w, 0.0)),
                (V2::new(w - half, h), PI, false, V2::new(w, h)),
                (V2::new(half, h), PI, true, V2::new(0.0, h)),
            ];
            for (k, (anchor, angle, flipped, corner)) in corners.into_iter().enumerate() {
                let toward = (V2::new(w / 2.0, h / 2.0) - corner) * 0.18;
                if self.veil_left(corner + toward, half * 0.9) > 0.45 {
                    ferns.push(PictureSprite { picture: FROST_PICTURE + k % 2, anchor, angle, flipped, scale });
                }
            }
        }
        ferns.into_iter().chain(self.havoc.cracks.iter().map(|crack| {
            // The picture's bottom middle is under the crack's middle.
            let down = CRACK_SIZE * CRACK_SCALE / 2.0;
            let anchor = crack.at + V2::new(down * crack.angle.sin(), -down * crack.angle.cos());
            PictureSprite { picture: crack.picture, anchor, angle: crack.angle, flipped: false, scale: CRACK_SCALE }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rubbing_clears_the_frost() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.veil(VeilKind::Frost, 30.0);
        let away = V2::new(-1e4, -1e4);
        for _ in 0..90 {
            sim.step(1.0 / 60.0, away);
        }
        let before = sim.veiled().expect("frozen").1;
        let mut buffer = vec![Sprite::default(); sim.sprite_count()];
        assert!(sim.write_sprites(&mut buffer) > 0);
        for k in 0..600 {
            let x = (k % 60) as f32 / 60.0 * 800.0;
            let y = (k / 60) as f32 / 10.0 * 600.0;
            sim.step(1.0 / 60.0, V2::new(x, y));
        }
        let after = sim.veiled().map_or(0.0, |veil| veil.1);
        assert!(after < before * 0.5, "rubbed: {before} → {after}");
    }

    #[test]
    fn cracks_show_and_fall_out() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.crack_glass(2);
        assert_eq!(sim.plow_pictures().iter().filter(|p| p.picture >= CRACK_PICTURE).count(), 2);
        for _ in 0..60 * 7 {
            sim.step(1.0 / 60.0, V2::new(-1e4, -1e4));
        }
        assert_eq!(sim.plow_pictures().iter().filter(|p| p.picture >= CRACK_PICTURE).count(), 0);
    }

    #[test]
    fn a_quake_shakes_and_settles() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.quake();
        sim.step(1.0 / 60.0, V2::new(-1e4, -1e4));
        assert!(sim.shake().length() > 0.0);
        for _ in 0..60 * 3 {
            sim.step(1.0 / 60.0, V2::new(-1e4, -1e4));
        }
        assert_eq!(sim.quake_shake(), V2::ZERO);
    }
}
