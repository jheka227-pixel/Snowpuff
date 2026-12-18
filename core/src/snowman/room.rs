//! The room of a snowball fight between friends, as the Mac's SnowballRoom keeps it: who else is there, what is left of
//! each snowman this round, the rounds each has won. The network itself is the net crate; the app hands what it hears
//! from there to `take`, and passes this player's hits on to it.

use std::collections::HashMap;

use super::battle::{Battle, Kind, Message};

/// A snowman's hearts, and the hits each of them takes: fifteen hits before he falls apart.
pub const HEARTS: u32 = 5;
pub const HITS_PER_HEART: u32 = 3;
pub const STARTING_LIVES: i32 = (HEARTS * HITS_PER_HEART) as i32;
/// Seconds a won round shows before the next starts.
const BETWEEN_ROUNDS: f64 = 8.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub id: String,
    pub name: String,
}

/// Why there is no room after one was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Playing online is off, for everyone, as snowpuff.ehroz.pro/relay.json says.
    Unavailable,
    Full,
    Closed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    None,
    Opening,
    Joining,
    /// In a room, as `me`.
    Open {
        me: String,
    },
    Failed(Failure),
}

/// What the network says happened, as the net crate's events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Hosting: the room is open, and this is its invite.
    Room {
        ticket: String,
        me: String,
    },
    Joined {
        me: String,
    },
    Player {
        id: String,
        name: String,
    },
    Left {
        id: String,
    },
    /// `from` threw a snowball at `at` and hit.
    Throw {
        from: String,
        at: String,
    },
    /// The room is gone; `full` when it had no room for this player.
    Closed {
        full: bool,
    },
    Error,
}

#[derive(Clone, Debug)]
pub struct Room {
    pub state: State,
    /// Everyone else in the room.
    pub players: Vec<Player>,
    /// The invite to the room, when hosting it.
    pub invite: Option<String>,
    lives: HashMap<String, i32>,
    wins: HashMap<String, u32>,
    /// The one left standing, until the next round starts, and when that is.
    pub winner: Option<String>,
    next_round: Option<f64>,
    /// Counts up whenever anything about the room changes, for the menu and the board.
    pub version: u64,
    /// Super snowballs, streaks, shields and gifts (fork addition).
    pub battle: Battle,
    /// Fork: what is waiting to go to the room, and when the last went: the room takes only so many throws a second
    /// from anyone, so what this player says goes together, a few times a second.
    outbox: Vec<String>,
    sent_at: f64,
}

/// Between the things one throw "at" carries (fork addition): never in a player's id.
pub const SEPARATOR: char = '|';
/// Seconds at least between throws sent.
const SEND_EVERY: f64 = 0.25;

impl Default for Room {
    fn default() -> Room {
        Room {
            state: State::None,
            players: Vec::new(),
            invite: None,
            lives: HashMap::new(),
            wins: HashMap::new(),
            winner: None,
            next_round: None,
            version: 0,
            battle: Battle::default(),
            outbox: Vec::new(),
            sent_at: -1.0,
        }
    }
}

impl Room {
    pub fn me(&self) -> Option<&str> {
        match &self.state {
            State::Open { me } => Some(me),
            _ => None,
        }
    }

    pub fn lives(&self, player: &str) -> i32 {
        self.lives.get(player).copied().unwrap_or(STARTING_LIVES)
    }

    /// The hearts a player has left, a heart that has taken a hit or two still counting.
    pub fn hearts(&self, player: &str) -> u32 {
        (self.lives(player).max(0) as u32).div_ceil(HITS_PER_HEART)
    }

    pub fn wins(&self, player: &str) -> u32 {
        self.wins.get(player).copied().unwrap_or(0)
    }

    pub fn is_out(&self, player: &str) -> bool {
        self.lives(player) <= 0
    }

    /// A player's name; this player's is none, for the app to call "You".
    pub fn name(&self, player: &str) -> Option<&str> {
        self.players.iter().find(|p| p.id == player).map(|p| p.name.as_str())
    }

    /// Asked to open a room, or to join one: waiting for the network.
    pub fn opening(&mut self, joining: bool) {
        self.reset();
        self.state = if joining { State::Joining } else { State::Opening };
        self.version += 1;
    }

    /// Couldn't open or join one.
    pub fn fail(&mut self, failure: Failure) {
        self.reset();
        self.state = State::Failed(failure);
        self.version += 1;
    }

    pub fn leave(&mut self) {
        self.reset();
        self.version += 1;
    }

    /// Whether a hit from one player at another counts: in a round still going, both still standing.
    pub fn counts(&self, from: &str, at: &str) -> bool {
        self.winner.is_none() && !self.is_out(from) && !self.is_out(at)
    }

    /// This player hit `player`: it counts only while both are in the round. Returns whether it did, for the app to
    /// tell the room, which doesn't tell a player of its own throws.
    pub fn hit(&mut self, player: &str, now: f64) -> bool {
        !self.strike(player, Kind::Ball, now).is_empty()
    }

    fn land(&mut self, player: &str, damage: i32, now: f64) {
        let damage = self.battle.after_shield(player, damage);
        *self.lives.entry(player.to_string()).or_insert(STARTING_LIVES) -= damage;
        self.settle(now);
        self.version += 1;
    }

    /// Gives `player` back `lives`, never past whole.
    fn heal(&mut self, player: &str, lives: i32) {
        if self.is_out(player) || self.winner.is_some() {
            return;
        }
        let now = self.lives(player);
        self.lives.insert(player.to_string(), (now + lives).min(STARTING_LIVES));
        self.version += 1;
    }

    /// This player's snowball of `kind` hit `player`: it counts only while both are in the round. Returns what to tell
    /// the room, none when it didn't count (fork addition: damage, streaks, shields and healing).
    pub fn strike(&mut self, player: &str, kind: Kind, now: f64) -> Vec<String> {
        let Some(me) = self.me().map(str::to_string) else { return Vec::new() };
        if !self.counts(&me, player) {
            return Vec::new();
        }
        let name = self.name(player).map(str::to_string);
        let (damage, told) = self.battle.hit(&me, player, name, kind, now);
        for message in &told {
            match message {
                Message::Heal(lives) => self.heal(&me, *lives),
                // The shield is already on this player's snowman.
                _ => {}
            }
        }
        self.land(player, damage, now);
        told.iter().map(Message::encode).collect()
    }

    /// Keeps something to tell the room until it is time to send (fork addition).
    pub fn send(&mut self, text: impl Into<String>) {
        self.outbox.push(text.into());
    }

    /// What to send the room now, all that waits together; none if nothing waits or one went too lately.
    pub fn flush(&mut self, now: f64) -> Option<String> {
        if self.outbox.is_empty() || now - self.sent_at < SEND_EVERY {
            return None;
        }
        self.sent_at = now;
        let text = self.outbox.join(&SEPARATOR.to_string());
        self.outbox.clear();
        Some(text)
    }

    /// This player opened a gift: what to tell the room (fork addition).
    pub fn open_gift(&mut self, now: f64) -> Vec<String> {
        let Some(me) = self.me().map(str::to_string) else { return Vec::new() };
        let (_, told) = self.battle.open_gift(&me, now);
        for message in &told {
            if let Message::Heal(lives) = message {
                self.heal(&me, *lives);
            }
        }
        self.version += 1;
        told.iter().map(Message::encode).collect()
    }

    /// Whether a round is going on with someone to fight.
    pub fn playing(&self) -> bool {
        self.me().is_some() && !self.players.is_empty() && self.winner.is_none() && self.me().is_some_and(|me| !self.is_out(me))
    }

    /// Everyone's snowman whole again.
    fn start_round(&mut self, now: f64) {
        self.next_round = None;
        self.lives.clear();
        self.winner = None;
        self.battle.new_round(now);
    }

    /// With one left standing of two or more, he wins the round, and another starts a few seconds later.
    fn settle(&mut self, now: f64) {
        let Some(me) = self.me().map(str::to_string) else { return };
        if self.winner.is_some() {
            return;
        }
        let everyone: Vec<String> = std::iter::once(me).chain(self.players.iter().map(|p| p.id.clone())).collect();
        if everyone.len() < 2 {
            return;
        }
        let standing: Vec<&String> = everyone.iter().filter(|id| !self.is_out(id)).collect();
        if standing.is_empty() {
            self.start_round(now);
            return;
        }
        if standing.len() == 1 {
            let winner = standing[0].clone();
            *self.wins.entry(winner.clone()).or_insert(0) += 1;
            self.winner = Some(winner);
            self.next_round = Some(now + BETWEEN_ROUNDS);
        }
    }

    /// Starts the next round when its time comes.
    pub fn tick(&mut self, now: f64) {
        if self.battle.tick(now) {
            self.version += 1;
        }
        if self.next_round.is_some_and(|at| now >= at) {
            self.start_round(now);
            self.version += 1;
        }
    }

    fn reset(&mut self) {
        self.state = State::None;
        self.players.clear();
        self.invite = None;
        self.next_round = None;
        self.lives.clear();
        self.winner = None;
        self.battle.reset();
        self.outbox.clear();
        self.wins.clear();
    }

    /// Takes in what the network said happened. Returns a throw someone else made that counted, `from` and `at`, for the
    /// snowmen to show.
    pub fn take(&mut self, heard: Heard, now: f64) -> Option<(String, String, Kind)> {
        self.version += 1;
        match heard {
            Heard::Room { ticket, me } => {
                self.state = State::Open { me };
                self.invite = Some(ticket);
            }
            Heard::Joined { me } => self.state = State::Open { me },
            Heard::Player { id, name } => {
                if !self.players.iter().any(|player| player.id == id) {
                    self.players.push(Player { id, name });
                }
                // Someone new, or back after a sleep, comes into a fresh round, everyone whole.
                self.start_round(now);
            }
            Heard::Left { id } => {
                self.players.retain(|player| player.id != id);
                self.lives.remove(&id);
                self.wins.remove(&id);
                self.settle(now);
            }
            Heard::Throw { from, at } => {
                if Some(from.as_str()) == self.me() {
                    return None;
                }
                let from_name = self.name(&from).map(str::to_string);
                // Fork: what the throw says beyond a plain hit.
                let (target, kind, damage) = match Message::decode(&at) {
                    None if Message::is_marked(&at) => return None,
                    None => (at, Kind::Ball, 1),
                    Some(Message::Hit { target, kind, damage }) => (target, kind, damage),
                    Some(Message::Shield(hits)) => {
                        self.battle.shield(&from, hits);
                        return None;
                    }
                    Some(Message::Heal(lives)) => {
                        self.heal(&from, lives);
                        return None;
                    }
                    Some(Message::Streak(count)) => {
                        self.battle.streak_of(from_name, count, now);
                        self.version += 1;
                        return None;
                    }
                };
                if !self.counts(&from, &target) {
                    return None;
                }
                if Some(target.as_str()) == self.me() {
                    self.battle.was_hit(&from, from_name, kind, now);
                }
                self.land(&target, damage, now);
                return Some((from, target, kind));
            }
            Heard::Closed { full } => self.fail(if full { Failure::Full } else { Failure::Closed }),
            Heard::Error => self.fail(Failure::Failed),
        }
        None
    }
}

/// The link that brings a friend into the room.
pub fn link(invite: &str) -> String {
    format!("snowpuff://join/{invite}")
}

/// Whether some text holds an invite.
pub fn holds_invite(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("snowpuff://join/") && text.len() > 60
}
