//! What makes the snowball fight more fun (fork addition): super snowballs won by hitting in a row, streaks called out,
//! shields and healing earned by what one does in a round, and gifts that fall onto the desktop now and then.
//!
//! Everything a player does that others must know goes through the room as a throw "at" something that is not a
//! player: `✦hit:<damage>:<kind>:<target>`, `✦shield:<hits>`, `✦heal:<lives>`, `✦streak:<count>`. The room passes any
//! throw on, so nothing in the network changes, and the original app takes these for misses. Each player works out his
//! own hits' damage, his mittens included, and everyone applies it the same way, shields first.

use std::collections::HashMap;

/// What a throw was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Ball,
    /// Blue, glittering: two lives.
    Ice,
    /// Three balls at once, fanned out: a life each.
    Shot,
    /// A huge ball: four lives, and it buries the screen of whoever it hits.
    Avalanche,
}

impl Kind {
    pub fn damage(self) -> i32 {
        match self {
            Kind::Ball | Kind::Shot => 1,
            Kind::Ice => 2,
            Kind::Avalanche => 4,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Kind::Ball => "ball",
            Kind::Ice => "ice",
            Kind::Shot => "shot",
            Kind::Avalanche => "avalanche",
        }
    }

    fn from_code(code: &str) -> Option<Kind> {
        Some(match code {
            "ball" => Kind::Ball,
            "ice" => Kind::Ice,
            "shot" => Kind::Shot,
            "avalanche" => Kind::Avalanche,
            _ => return None,
        })
    }

    /// The colour its snowball is tinted, if any.
    pub fn tint(self) -> Option<[f32; 3]> {
        match self {
            Kind::Ice => Some([0.45, 0.78, 1.0]),
            Kind::Avalanche => Some([0.85, 0.92, 1.0]),
            _ => None,
        }
    }

    /// How much bigger its snowball is.
    pub fn size(self) -> f32 {
        match self {
            Kind::Avalanche => 2.4,
            Kind::Ice => 1.15,
            _ => 1.0,
        }
    }

    /// The text key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Ball => "battle.ball",
            Kind::Ice => "battle.ice",
            Kind::Shot => "battle.shot",
            Kind::Avalanche => "battle.avalanche",
        }
    }
}

/// The super snowballs, in the order they are fired: the strongest first.
const SUPERS: [Kind; 3] = [Kind::Avalanche, Kind::Shot, Kind::Ice];

/// What a friend's throw does to this player's screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Snow plastered all over the glass.
    BigHit,
    /// The screen frozen over, to be rubbed clear.
    Frost,
    /// The glass cracked in this many places.
    Cracks(usize),
    /// Buried under an avalanche, the screen shaken and every window's snow thrown off.
    Avalanche,
    /// The screen whited out by a blizzard, to be rubbed clear.
    Whiteout,
    /// Sausages raining down all over the screen.
    SausageRain,
}

/// What a throw "at" says, beyond a player hit by a plain snowball.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Hit {
        target: String,
        kind: Kind,
        damage: i32,
    },
    /// The thrower's snowman takes the next `hits` hits for nothing.
    Shield(u32),
    /// The thrower's snowman gets back `lives`.
    Heal(i32),
    /// The thrower has hit `count` in a row.
    Streak(u32),
}

const MARK: &str = "\u{2726}";

impl Message {
    pub fn encode(&self) -> String {
        match self {
            Message::Hit { target, kind, damage } => format!("{MARK}hit:{damage}:{}:{target}", kind.code()),
            Message::Shield(hits) => format!("{MARK}shield:{hits}"),
            Message::Heal(lives) => format!("{MARK}heal:{lives}"),
            Message::Streak(count) => format!("{MARK}streak:{count}"),
        }
    }

    /// What a throw "at" says: none for a plain hit on a player.
    pub fn decode(at: &str) -> Option<Message> {
        let rest = at.strip_prefix(MARK)?;
        let (what, rest) = rest.split_once(':')?;
        match what {
            "hit" => {
                let mut parts = rest.splitn(3, ':');
                let damage = parts.next()?.parse().ok()?;
                let kind = Kind::from_code(parts.next()?)?;
                let target = parts.next()?.to_string();
                Some(Message::Hit { target, kind, damage: i32::clamp(damage, 0, 8) })
            }
            "shield" => Some(Message::Shield(rest.parse::<u32>().ok()?.min(5))),
            "heal" => Some(Message::Heal(rest.parse::<i32>().ok()?.clamp(0, 5))),
            "streak" => Some(Message::Streak(rest.parse().ok()?)),
            _ => None,
        }
    }

    /// Whether a throw "at" is one of these, plain or not understood: never a player's id.
    pub fn is_marked(at: &str) -> bool {
        at.starts_with(MARK)
    }
}

/// What a gift gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift {
    Heal,
    Shield,
    Charge(Kind),
}

/// Something to call out on the board for a moment: its text key, with `%@` for a name, and whose name.
#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    pub key: &'static str,
    pub name: Option<String>,
    pub until: f64,
    /// Big and bright, or a smaller line.
    pub big: bool,
}

/// Seconds a banner shows.
const BANNER: f64 = 2.6;
/// Seconds between gifts, at the least and at the most.
const GIFTS: (f64, f64) = (45.0, 80.0);
/// Hits the mittens of fire double.
const MITTENS: u32 = 3;

/// This player's side of the fight, and the shields everyone has.
#[derive(Clone, Debug, Default)]
pub struct Battle {
    /// Hits in a row without being hit.
    pub streak: u32,
    /// Super snowballs to throw: ice, shot, avalanche.
    pub charges: HashMap<Kind, u32>,
    /// Hits left that the mittens of fire double.
    pub mittens: u32,
    /// Whether this player has hit anyone this round: the first hit earns a shield.
    hit_this_round: bool,
    /// Who hit this player last: hitting him back heals.
    last_hit_by: Option<String>,
    /// Hits each snowman can still take for nothing.
    shields: HashMap<String, u32>,
    pub banners: Vec<Banner>,
    /// When the next gift falls; none until a round is on.
    next_gift: Option<f64>,
    /// What friends' throws did to this player's screen, for the app to show.
    effects: Vec<Effect>,
    seed: u64,
}

impl Battle {
    pub fn charges_of(&self, kind: Kind) -> u32 {
        self.charges.get(&kind).copied().unwrap_or(0)
    }

    pub fn shield_of(&self, player: &str) -> u32 {
        self.shields.get(player).copied().unwrap_or(0)
    }

    /// The strongest super snowball left, taken to throw; none left, a plain one.
    pub fn take_super(&mut self) -> Kind {
        for kind in SUPERS {
            if let Some(count) = self.charges.get_mut(&kind)
                && *count > 0
            {
                *count -= 1;
                return kind;
            }
        }
        Kind::Ball
    }

    fn add_charge(&mut self, kind: Kind) {
        *self.charges.entry(kind).or_insert(0) += 1;
    }

    fn call(&mut self, key: &'static str, name: Option<String>, now: f64, big: bool) {
        self.banners.retain(|banner| banner.until > now);
        self.banners.push(Banner { key, name, until: now + BANNER, big });
        if self.banners.len() > 3 {
            self.banners.remove(0);
        }
    }

    /// Lets go of banners shown long enough. Returns whether any went.
    pub(super) fn tick(&mut self, now: f64) -> bool {
        let before = self.banners.len();
        self.banners.retain(|banner| banner.until > now);
        self.banners.len() != before
    }

    /// The banners still showing.
    pub fn showing(&self, now: f64) -> impl Iterator<Item = &Banner> {
        self.banners.iter().filter(move |banner| banner.until > now)
    }

    /// A new round: everyone whole, nobody shielded, streaks and super snowballs gone.
    pub(super) fn new_round(&mut self, now: f64) {
        let seed = self.seed;
        *self = Battle { seed, next_gift: Some(now + 20.0), ..Battle::default() };
    }

    /// Out of a room: nothing left.
    pub(super) fn reset(&mut self) {
        let seed = self.seed;
        *self = Battle { seed, ..Battle::default() };
    }

    /// Damage on `player`'s snowman, after his shield: each shield charge stops one hit whole.
    pub(super) fn after_shield(&mut self, player: &str, damage: i32) -> i32 {
        match self.shields.get_mut(player) {
            Some(shield) if *shield > 0 && damage > 0 => {
                *shield -= 1;
                0
            }
            _ => damage,
        }
    }

    pub(super) fn shield(&mut self, player: &str, hits: u32) {
        *self.shields.entry(player.to_string()).or_insert(0) += hits;
    }

    /// This player's snowball of `kind` hit `target`: how much it takes, and what to tell the room, the hit first.
    /// `heal` heals this player's snowman, as the room does with what it is told.
    pub(super) fn hit(&mut self, me: &str, target: &str, target_name: Option<String>, kind: Kind, now: f64) -> (i32, Vec<Message>) {
        let mut damage = kind.damage();
        if self.mittens > 0 {
            damage *= 2;
            self.mittens -= 1;
        }
        let mut told = vec![Message::Hit { target: target.to_string(), kind, damage }];
        if kind != Kind::Ball {
            self.call(kind.key(), target_name.clone(), now, true);
        }
        self.streak += 1;
        // The first hit of the round: a shield of two hits.
        if !self.hit_this_round {
            self.hit_this_round = true;
            self.shield(me, 2);
            told.push(Message::Shield(2));
            self.call("battle.firstblood", None, now, false);
        }
        // Hitting back the one who hit last: a life back.
        if self.last_hit_by.as_deref() == Some(target) {
            self.last_hit_by = None;
            told.push(Message::Heal(1));
            self.call("battle.revenge", None, now, false);
        }
        match self.streak {
            2 => self.call("battle.double", None, now, true),
            3 => {
                self.call("battle.triple", None, now, true);
                self.add_charge(Kind::Ice);
                self.mittens += MITTENS;
            }
            5 => {
                self.call("battle.blizzard", None, now, true);
                self.add_charge(Kind::Shot);
            }
            8 => {
                self.call("battle.unstoppable", None, now, true);
                self.add_charge(Kind::Avalanche);
            }
            _ => {}
        }
        if matches!(self.streak, 2 | 3 | 5 | 8) {
            told.push(Message::Streak(self.streak));
        }
        (damage, told)
    }

    /// `from` hit this player: the streak ends, and he is the one to pay back.
    pub(super) fn was_hit(&mut self, from: &str, from_name: Option<String>, kind: Kind, now: f64) {
        self.streak = 0;
        self.last_hit_by = Some(from.to_string());
        match kind {
            Kind::Ball => {}
            Kind::Ice => {
                self.effects.extend([Effect::BigHit, Effect::Frost]);
                self.call("battle.frozen", None, now, true);
            }
            Kind::Shot => self.effects.extend([Effect::BigHit, Effect::Cracks(3)]),
            Kind::Avalanche => self.effects.extend([Effect::BigHit, Effect::Avalanche]),
        }
        if kind != Kind::Ball {
            self.call("battle.struck", from_name, now, false);
        }
    }

    /// Someone else called a streak.
    pub(super) fn streak_of(&mut self, name: Option<String>, count: u32, now: f64) {
        let key = match count {
            2 => "battle.their.double",
            3 => "battle.their.triple",
            5 => "battle.their.blizzard",
            _ => "battle.their.unstoppable",
        };
        // Fork chaos: a blizzard of five whites out everyone else's screen, eight rains sausages on them.
        match count {
            5 => {
                self.effects.push(Effect::Whiteout);
                self.call("battle.whiteout", name.clone(), now, true);
            }
            8 => {
                self.effects.push(Effect::SausageRain);
                self.call("battle.sausagerain", name.clone(), now, true);
            }
            _ => {}
        }
        self.call(key, name, now, false);
    }

    /// What friends' throws did to this player's screen since this was last asked.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    fn next_random(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Whether a gift is due to fall now, in a round going on; when it is, the next is set.
    pub fn gift_due(&mut self, now: f64, playing: bool) -> bool {
        if !playing {
            return false;
        }
        match self.next_gift {
            None => {
                self.next_gift = Some(now + 20.0);
                false
            }
            Some(at) if now >= at => {
                let wait = GIFTS.0 + (GIFTS.1 - GIFTS.0) * self.next_random();
                self.next_gift = Some(now + wait);
                true
            }
            Some(_) => false,
        }
    }

    /// A gift fell for this player: the board says how to open it, `mac` for the Mac's keys.
    pub fn gift_fell(&mut self, now: f64, mac: bool) {
        self.call(if mac { "battle.gift.hint.mac" } else { "battle.gift.hint" }, None, now, false);
    }

    /// This player opened a gift: what was in it, and what to tell the room.
    pub(super) fn open_gift(&mut self, me: &str, now: f64) -> (Gift, Vec<Message>) {
        let roll = self.next_random();
        let gift = if roll < 0.25 {
            Gift::Heal
        } else if roll < 0.5 {
            Gift::Shield
        } else if roll < 0.75 {
            Gift::Charge(Kind::Ice)
        } else if roll < 0.93 {
            Gift::Charge(Kind::Shot)
        } else {
            Gift::Charge(Kind::Avalanche)
        };
        let told = match gift {
            Gift::Heal => {
                self.call("battle.gift.heal", None, now, true);
                vec![Message::Heal(3)]
            }
            Gift::Shield => {
                self.shield(me, 2);
                self.call("battle.gift.shield", None, now, true);
                vec![Message::Shield(2)]
            }
            Gift::Charge(kind) => {
                self.add_charge(kind);
                self.call("battle.gift.charge", None, now, true);
                vec![]
            }
        };
        (gift, told)
    }

    /// What this player has, for the board: the super snowballs, the shield, the mittens. Empty when nothing.
    pub fn status(&self, me: &str, tr: &dyn Fn(&str) -> String) -> String {
        let mut parts = Vec::new();
        for kind in [Kind::Ice, Kind::Shot, Kind::Avalanche] {
            let count = self.charges_of(kind);
            if count > 0 {
                parts.push(format!("{} \u{00D7}{count}", tr(kind.key())));
            }
        }
        let shield = self.shield_of(me);
        if shield > 0 {
            parts.push(format!("{} {shield}", tr("battle.shield")));
        }
        if self.mittens > 0 {
            parts.push(format!("{} {}", tr("battle.mittens"), self.mittens));
        }
        parts.join("  \u{00B7}  ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_go_there_and_back() {
        for message in
            [Message::Hit { target: "abc:def".into(), kind: Kind::Avalanche, damage: 4 }, Message::Shield(2), Message::Heal(1), Message::Streak(5)]
        {
            assert_eq!(Message::decode(&message.encode()), Some(message.clone()));
            assert!(Message::is_marked(&message.encode()));
        }
        assert_eq!(Message::decode("somebody"), None);
        assert!(!Message::is_marked("somebody"));
        assert_eq!(Message::decode("\u{2726}hit:99:ice:x"), Some(Message::Hit { target: "x".into(), kind: Kind::Ice, damage: 8 }));
    }

    #[test]
    fn streaks_earn_super_snowballs_and_mittens() {
        let mut battle = Battle::default();
        let mut damages = Vec::new();
        for k in 0..8 {
            let (damage, _) = battle.hit("me", "them", None, Kind::Ball, k as f64);
            damages.push(damage);
        }
        assert_eq!(damages, [1, 1, 1, 2, 2, 2, 1, 1], "the mittens double three hits after the third");
        assert_eq!(battle.charges_of(Kind::Ice), 1);
        assert_eq!(battle.charges_of(Kind::Shot), 1);
        assert_eq!(battle.charges_of(Kind::Avalanche), 1);
        assert_eq!(battle.take_super(), Kind::Avalanche);
        assert_eq!(battle.take_super(), Kind::Shot);
        assert_eq!(battle.take_super(), Kind::Ice);
        assert_eq!(battle.take_super(), Kind::Ball);
    }

    #[test]
    fn first_blood_shields_and_revenge_heals() {
        let mut battle = Battle::default();
        let (_, told) = battle.hit("me", "them", None, Kind::Ball, 0.0);
        assert!(told.contains(&Message::Shield(2)));
        assert_eq!(battle.shield_of("me"), 2);
        assert_eq!(battle.after_shield("me", 4), 0);
        assert_eq!(battle.after_shield("me", 1), 0);
        assert_eq!(battle.after_shield("me", 1), 1, "the shield is used up");
        battle.was_hit("them", None, Kind::Ball, 1.0);
        assert_eq!(battle.streak, 0);
        let (_, told) = battle.hit("me", "them", None, Kind::Ball, 2.0);
        assert!(told.contains(&Message::Heal(1)));
        assert!(!told.contains(&Message::Shield(2)), "only the first hit of the round shields");
    }

    #[test]
    fn gifts_fall_in_a_round_and_give_something() {
        let mut battle = Battle::default();
        assert!(!battle.gift_due(0.0, false));
        assert!(!battle.gift_due(0.0, true));
        assert!(battle.gift_due(21.0, true));
        assert!(!battle.gift_due(30.0, true));
        let mut seen = std::collections::HashSet::new();
        for k in 0..60 {
            let (gift, _) = battle.open_gift("me", k as f64);
            seen.insert(format!("{gift:?}"));
        }
        assert!(seen.len() >= 4, "{seen:?}");
    }

    #[test]
    fn an_avalanche_buries() {
        let mut battle = Battle::default();
        battle.was_hit("them", Some("Ana".into()), Kind::Avalanche, 0.0);
        assert!(battle.take_effects().contains(&Effect::Avalanche));
        assert!(battle.take_effects().is_empty());
        assert_eq!(battle.showing(1.0).count(), 1);
        assert_eq!(battle.showing(10.0).count(), 0);
    }
}
