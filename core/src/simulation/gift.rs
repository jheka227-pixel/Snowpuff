//! A magic gift for the snowball fight (fork addition): now and then a wrapped present floats down onto the drift along
//! the bottom of the screen, wobbling, and waits there a while. Opening it (a Ctrl-click) gives a buff. An avalanche
//! sent by a friend dumps a heap of snow from the top of the screen.

use super::{PictureSprite, ScatterPiece, SnowSimulation};
use crate::geometry::V2;

/// The gift's picture, in `PLOW_PICTURES`.
pub(super) const GIFT_PICTURE: usize = 18;
/// How big it is drawn, in points across and high.
const SIZE: f32 = 44.0;
/// Seconds it waits on the drift before it melts away.
const WAITS: f32 = 25.0;
/// How fast it floats down, in points a second.
const FALL: f32 = 150.0;

pub(super) struct Gift {
    position: V2,
    landed: bool,
    age: f32,
    since_landed: f32,
}

impl SnowSimulation {
    /// A gift floats down onto the drift at a random spot.
    pub fn drop_gift(&mut self) {
        let width = self.width();
        let x = self.air.random.range(width * 0.15, width * 0.85);
        self.gift = Some(Gift { position: V2::new(x, self.height() + SIZE), landed: false, age: 0.0, since_landed: 0.0 });
    }

    /// Takes the gift away, unopened: out of the fight.
    pub fn clear_gift(&mut self) {
        self.gift = None;
    }

    pub fn has_gift(&self) -> bool {
        self.gift.is_some()
    }

    /// Where the gift is, left, bottom, right, top, in points.
    pub fn gift_spot(&self) -> Option<[f32; 4]> {
        self.gift.as_ref().map(|gift| {
            let p = gift.position;
            [p.x - SIZE / 2.0, p.y, p.x + SIZE / 2.0, p.y + SIZE]
        })
    }

    /// Opens the gift if `at` is on it: it bursts in sparkles. Returns whether it was there.
    pub fn open_gift_at(&mut self, at: V2) -> bool {
        let Some(spot) = self.gift_spot() else { return false };
        if at.x < spot[0] - 8.0 || at.x > spot[2] + 8.0 || at.y < spot[1] - 8.0 || at.y > spot[3] + 8.0 {
            return false;
        }
        let middle = V2::new((spot[0] + spot[2]) / 2.0, (spot[1] + spot[3]) / 2.0);
        self.gift = None;
        let colors = [[1.0, 0.85, 0.3], [0.95, 0.35, 0.45], [0.55, 0.85, 1.0], [1.0, 1.0, 1.0]];
        let pieces: Vec<ScatterPiece> = (0..60)
            .map(|k| {
                let angle = k as f32 * 0.618 * std::f32::consts::TAU;
                let speed = 60.0 + (k % 7) as f32 * 25.0;
                ScatterPiece {
                    position: middle,
                    velocity: V2::new(angle.cos() * speed, angle.sin().abs() * speed + 40.0),
                    color: colors[k % colors.len()],
                }
            })
            .collect();
        self.scatter(&pieces);
        true
    }

    /// An avalanche: a heavy heap of snow tumbles down from the top of the screen and piles up on the drifts.
    pub fn avalanche(&mut self) {
        let (width, height) = (self.width(), self.height());
        let count = ((width / 2.0) as usize).clamp(400, 1600);
        let pieces: Vec<ScatterPiece> = (0..count)
            .map(|_| {
                let random = &mut self.air.random;
                let x = random.range(0.0, width);
                let y = height + random.range(0.0, height * 0.35);
                ScatterPiece {
                    position: V2::new(x, y),
                    velocity: V2::new(random.range(-30.0, 30.0), -random.range(80.0, 260.0)),
                    color: [1.0, 1.0, 1.0],
                }
            })
            .collect();
        self.scatter(&pieces);
    }

    pub(super) fn tend_gift(&mut self, dt: f32) {
        let Some(gift) = &mut self.gift else { return };
        gift.age += dt;
        if gift.landed {
            gift.since_landed += dt;
            if gift.since_landed > WAITS {
                self.gift = None;
            }
            return;
        }
        let x = gift.position.x;
        let floor = {
            let ground = &self.layers[0];
            if ground.count() == 0 { 0.0 } else { ground.surface(ground.clamped_index(x)) }
        };
        let gift = self.gift.as_mut().expect("there");
        gift.position.y -= FALL * dt;
        gift.position.x += (gift.age * 1.7).sin() * 18.0 * dt;
        if gift.position.y <= floor - 4.0 {
            gift.position.y = floor - 4.0;
            gift.landed = true;
        }
    }

    pub(super) fn gift_lively(&self) -> bool {
        self.gift.as_ref().is_some_and(|gift| !gift.landed || gift.since_landed < 1.0)
    }

    pub(super) fn gift_pictures(&self) -> impl Iterator<Item = PictureSprite> + '_ {
        self.gift.iter().map(|gift| {
            // Falling it sways; on the drift it bobs a little, as if breathing magic.
            let angle = if gift.landed { (gift.since_landed * 3.0).sin() * 0.04 } else { (gift.age * 1.7).cos() * 0.25 };
            let bob = if gift.landed { 1.0 + (gift.since_landed * 3.0).sin().abs() * 0.04 } else { 1.0 };
            PictureSprite { picture: GIFT_PICTURE, anchor: gift.position, angle, flipped: false, scale: bob }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gift_lands_and_opens() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        sim.drop_gift();
        for _ in 0..600 {
            sim.step(1.0 / 60.0, V2::new(-1e4, -1e4));
        }
        let spot = sim.gift_spot().expect("still there");
        assert!(spot[1] < 40.0, "it landed: {spot:?}");
        assert!(sim.plow_pictures().iter().any(|picture| picture.picture == GIFT_PICTURE));
        assert!(!sim.open_gift_at(V2::new(spot[0] - 100.0, spot[1])));
        assert!(sim.open_gift_at(V2::new((spot[0] + spot[2]) / 2.0, spot[1] + 10.0)));
        assert!(!sim.has_gift());
    }

    #[test]
    fn an_avalanche_buries_the_screen() {
        let mut sim = SnowSimulation::new(800.0, 600.0, 0.0);
        let before = sim.ground_level(400.0);
        sim.avalanche();
        for _ in 0..900 {
            sim.step(1.0 / 60.0, V2::new(-1e4, -1e4));
        }
        assert!(sim.ground_level(400.0) > before, "snow piled up");
    }
}
