import Foundation

/// What makes the snowball fight more fun (fork addition), as core/src/snowman/battle.rs has it for Windows: super
/// snowballs won by hitting in a row, streaks called out, shields and healing earned in a round, and gifts that fall
/// onto the desktop now and then. What others must know goes through the room as throws "at" `✦hit:<damage>:<kind>:
/// <target>`, `✦shield:<hits>`, `✦heal:<lives>` and `✦streak:<count>`, the same on both, so a Mac and a PC can fight.
enum BattleKind: String, CaseIterable {
    case ball, ice, shot, avalanche

    var damage: Int {
        switch self {
        case .ball, .shot: 1
        case .ice: 2
        case .avalanche: 4
        }
    }

    var tint: SIMD3<Float>? {
        switch self {
        case .ice: SIMD3(0.45, 0.78, 1.0)
        case .avalanche: SIMD3(0.85, 0.92, 1.0)
        default: nil
        }
    }

    var size: Float {
        switch self {
        case .avalanche: 2.4
        case .ice: 1.15
        default: 1
        }
    }

    var key: String { "battle." + rawValue }

    /// The super snowballs, the strongest first.
    static let supers: [BattleKind] = [.avalanche, .shot, .ice]
}

enum BattleMessage: Equatable {
    case hit(target: String, kind: BattleKind, damage: Int)
    case shield(Int)
    case heal(Int)
    case streak(Int)

    static let mark = "\u{2726}"

    var encoded: String {
        switch self {
        case let .hit(target, kind, damage): "\(Self.mark)hit:\(damage):\(kind.rawValue):\(target)"
        case let .shield(hits): "\(Self.mark)shield:\(hits)"
        case let .heal(lives): "\(Self.mark)heal:\(lives)"
        case let .streak(count): "\(Self.mark)streak:\(count)"
        }
    }

    static func isMarked(_ at: String) -> Bool { at.hasPrefix(mark) }

    static func decode(_ at: String) -> BattleMessage? {
        guard at.hasPrefix(mark) else { return nil }
        let rest = String(at.dropFirst(mark.count))
        guard let colon = rest.firstIndex(of: ":") else { return nil }
        let what = String(rest[..<colon]), value = String(rest[rest.index(after: colon)...])
        switch what {
        case "hit":
            let parts = value.split(separator: ":", maxSplits: 2, omittingEmptySubsequences: false).map(String.init)
            guard parts.count == 3, let damage = Int(parts[0]), let kind = BattleKind(rawValue: parts[1]) else { return nil }
            return .hit(target: parts[2], kind: kind, damage: min(max(damage, 0), 8))
        case "shield": return Int(value).map { BattleMessage.shield(min(max($0, 0), 5)) }
        case "heal": return Int(value).map { BattleMessage.heal(min(max($0, 0), 5)) }
        case "streak": return Int(value).map { BattleMessage.streak($0) }
        default: return nil
        }
    }
}

/// What a friend's throw does to this player's screen.
enum BattleEffect: Equatable {
    case bigHit, frost, cracks(Int), avalanche, whiteout, sausageRain
}

struct BattleBanner {
    let key: String
    let name: String?
    let until: Double
    let big: Bool

    var text: String {
        let text = tr(key)
        return name.map { text.replacingOccurrences(of: "%@", with: $0) } ?? text
    }
}

final class Battle {
    private(set) var streak = 0
    private(set) var charges: [BattleKind: Int] = [:]
    private(set) var mittens = 0
    private var hitThisRound = false
    private var lastHitBy: String?
    private var shields: [String: Int] = [:]
    private(set) var banners: [BattleBanner] = []
    private var nextGift: Double?
    private var effects: [BattleEffect] = []

    private static let bannerSeconds = 2.6
    private static let gifts = (45.0, 80.0)
    private static let mittenHits = 3

    func charges(of kind: BattleKind) -> Int { charges[kind] ?? 0 }
    func shield(of player: String) -> Int { shields[player] ?? 0 }
    var hasSupers: Bool { BattleKind.supers.contains { charges(of: $0) > 0 } }

    /// The strongest super snowball left, taken to throw; none left, a plain one.
    func takeSuper() -> BattleKind {
        for kind in BattleKind.supers where charges(of: kind) > 0 {
            charges[kind, default: 0] -= 1
            return kind
        }
        return .ball
    }

    private func call(_ key: String, _ name: String? = nil, now: Double, big: Bool) {
        banners.removeAll { $0.until <= now }
        banners.append(BattleBanner(key: key, name: name, until: now + Self.bannerSeconds, big: big))
        if banners.count > 3 { banners.removeFirst() }
    }

    /// Lets go of banners shown long enough. Returns whether any went.
    func tick(now: Double) -> Bool {
        let before = banners.count
        banners.removeAll { $0.until <= now }
        return banners.count != before
    }

    func newRound(now: Double) {
        reset()
        nextGift = now + 20
    }

    func reset() {
        streak = 0
        charges = [:]
        mittens = 0
        hitThisRound = false
        lastHitBy = nil
        shields = [:]
        banners = []
        nextGift = nil
        effects = []
    }

    func afterShield(_ player: String, damage: Int) -> Int {
        if let shield = shields[player], shield > 0, damage > 0 {
            shields[player] = shield - 1
            return 0
        }
        return damage
    }

    func addShield(_ player: String, hits: Int) {
        shields[player, default: 0] += hits
    }

    /// This player's snowball of `kind` hit `target`: how much it takes, and what to tell the room, the hit first.
    func hit(me: String, target: String, kind: BattleKind, now: Double) -> (Int, [BattleMessage]) {
        var damage = kind.damage
        if mittens > 0 {
            damage *= 2
            mittens -= 1
        }
        var told: [BattleMessage] = [.hit(target: target, kind: kind, damage: damage)]
        if kind != .ball { call(kind.key, now: now, big: true) }
        streak += 1
        if !hitThisRound {
            hitThisRound = true
            addShield(me, hits: 2)
            told.append(.shield(2))
            call("battle.firstblood", now: now, big: false)
        }
        if lastHitBy == target {
            lastHitBy = nil
            told.append(.heal(1))
            call("battle.revenge", now: now, big: false)
        }
        switch streak {
        case 2: call("battle.double", now: now, big: true)
        case 3:
            call("battle.triple", now: now, big: true)
            charges[.ice, default: 0] += 1
            mittens += Self.mittenHits
        case 5:
            call("battle.blizzard", now: now, big: true)
            charges[.shot, default: 0] += 1
        case 8:
            call("battle.unstoppable", now: now, big: true)
            charges[.avalanche, default: 0] += 1
        default: break
        }
        if [2, 3, 5, 8].contains(streak) { told.append(.streak(streak)) }
        return (damage, told)
    }

    func wasHit(from: String, name: String?, kind: BattleKind, now: Double) {
        streak = 0
        lastHitBy = from
        switch kind {
        case .ball: break
        case .ice:
            effects += [.bigHit, .frost]
            call("battle.frozen", now: now, big: true)
        case .shot: effects += [.bigHit, .cracks(3)]
        case .avalanche: effects += [.bigHit, .avalanche]
        }
        if kind != .ball { call("battle.struck", name, now: now, big: false) }
    }

    func streakOf(name: String?, count: Int, now: Double) {
        let key = switch count {
        case 2: "battle.their.double"
        case 3: "battle.their.triple"
        case 5: "battle.their.blizzard"
        default: "battle.their.unstoppable"
        }
        // Fork chaos: a blizzard of five whites out everyone else's screen, eight rains sausages on them.
        if count == 5 {
            effects.append(.whiteout)
            call("battle.whiteout", name, now: now, big: true)
        } else if count == 8 {
            effects.append(.sausageRain)
            call("battle.sausagerain", name, now: now, big: true)
        }
        call(key, name, now: now, big: false)
    }

    /// What friends' throws did to this player's screen since this was last asked.
    func takeEffects() -> [BattleEffect] {
        defer { effects = [] }
        return effects
    }

    func giftDue(now: Double, playing: Bool) -> Bool {
        guard playing else { return false }
        guard let at = nextGift else {
            nextGift = now + 20
            return false
        }
        guard now >= at else { return false }
        nextGift = now + Double.random(in: Self.gifts.0...Self.gifts.1)
        return true
    }

    func giftFell(now: Double) {
        call("battle.gift.hint.mac", now: now, big: false)
    }

    /// This player opened a gift: what to tell the room.
    func openGift(me: String, now: Double) -> [BattleMessage] {
        let roll = Double.random(in: 0..<1)
        if roll < 0.25 {
            call("battle.gift.heal", now: now, big: true)
            return [.heal(3)]
        }
        if roll < 0.5 {
            addShield(me, hits: 2)
            call("battle.gift.shield", now: now, big: true)
            return [.shield(2)]
        }
        charges[roll < 0.75 ? .ice : roll < 0.93 ? .shot : .avalanche, default: 0] += 1
        call("battle.gift.charge", now: now, big: true)
        return []
    }

    /// What this player has, for the board. Empty when nothing.
    func status(me: String) -> String {
        var parts: [String] = []
        for kind in [BattleKind.ice, .shot, .avalanche] where charges(of: kind) > 0 {
            parts.append("\(tr(kind.key)) \u{00D7}\(charges(of: kind))")
        }
        if shield(of: me) > 0 { parts.append("\(tr("battle.shield")) \(shield(of: me))") }
        if mittens > 0 { parts.append("\(tr("battle.mittens")) \(mittens)") }
        if hasSupers { parts.append(tr("battle.hint.mac")) }
        return parts.joined(separator: "  \u{00B7}  ")
    }
}
