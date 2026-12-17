//! ローカルと試合サーバーで共用する 1 対 1 と 2 対 2。入力だけを受け取り、全員を動かしてから同時に判定する。
pub mod basin;
#[cfg(test)]
mod squads;
pub use basin::Arena;

use crate::{
    hit::{self, Ray},
    movement::{self, CollisionWorld, MoveInput, MoveTuning, PlayerState},
    weapon::{Recoil, WeaponEvent, WeaponInput, WeaponKind, WeaponSpec, WeaponState},
};
use glam::Vec3;
use std::cmp::Ordering;

pub const TICKS_PER_SECOND: u32 = 60;
pub const TIME_LIMIT: u32 = 60;
pub const SCORE_LIMIT: u32 = 5;
pub const MAX_HEALTH: u32 = 100;
pub const RESPAWN_TICKS: u32 = 3 * TICKS_PER_SECOND;
const DT: f32 = 1.0 / TICKS_PER_SECOND as f32;
const SPEC: WeaponSpec = WeaponSpec::KESTREL;

#[derive(Debug, Clone, Copy)]
pub struct Spawn {
    pub position: Vec3,
    pub yaw: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    /// 転送の欠落に備えて毎回送るが、ラウンド開始時だけ採用する。
    pub loadout: WeaponKind,
    pub movement: MoveInput,
    pub weapon: WeaponInput,
}

#[derive(Debug, Clone)]
pub struct Fighter {
    pub loadout: WeaponKind,
    pub body: PlayerState,
    pub yaw: f32,
    pub pitch: f32,
    pub recoil: Recoil,
    pub weapon: WeaponState,
    pub health: u32,
    pub score: u32,
    pub respawn_ticks: u32,
    pub shield_ticks: u32,
}

impl Fighter {
    fn spawn(spawn: Spawn, floor_y: f32, tuning: &MoveTuning, loadout: WeaponKind) -> Self {
        Self {
            loadout,
            body: PlayerState {
                position: spawn.position,
                on_ground: spawn.position.y == floor_y,
                eye_height: movement::target_eye_height(false, tuning),
                ..PlayerState::default()
            },
            yaw: spawn.yaw,
            pitch: 0.0,
            recoil: Recoil::default(),
            weapon: WeaponState::new(&loadout.spec()),
            health: MAX_HEALTH,
            score: 0,
            respawn_ticks: 0,
            shield_ticks: 0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.body.position + Vec3::Y * self.body.eye_height
    }

    pub fn alive(&self) -> bool {
        self.health > 0
    }

    fn advance(
        &mut self,
        input: Input,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> (Option<Ray>, bool) {
        if !self.alive() {
            return (None, false);
        }
        self.shield_ticks = self.shield_ticks.saturating_sub(1);
        let mut motion = input.movement;
        if !motion.yaw.is_finite() || !motion.pitch.is_finite() {
            motion.yaw = self.yaw;
            motion.pitch = self.pitch;
        }
        self.yaw = motion.yaw;
        self.pitch = motion
            .pitch
            .clamp(-89_f32.to_radians(), 89_f32.to_radians());
        self.body = movement::step(&self.body, &motion, DT, world, tuning);
        let mut ray = None;
        let mut dry_fire = false;
        let spec = self.loadout.spec();
        for event in self.weapon.tick(&spec, input.weapon, DT) {
            if let WeaponEvent::Fired { shot_index } = event {
                self.shield_ticks = 0;
                ray = Some(Ray::from_yaw_pitch(
                    self.eye(),
                    self.yaw + self.recoil.yaw,
                    self.pitch + self.recoil.pitch,
                ));
                self.recoil.apply(&spec, shot_index);
            } else if event == WeaponEvent::DryFire {
                dry_fire = true;
            }
        }
        self.recoil.recover(&spec, DT);
        (ray, dry_fire)
    }
}

/// 対戦者の視界と射線を同じ遮蔽物で判定する。
pub fn clear_path(from: Vec3, to: Vec3, world: &CollisionWorld) -> bool {
    let Some(ray) = Ray::new(from, to - from) else {
        return false;
    };
    !blocked(&ray, from.distance(to), world)
}

fn blocked(ray: &Ray, distance: f32, world: &CollisionWorld) -> bool {
    world.boxes.iter().any(|b| {
        hit::ray_aabb(
            ray,
            &hit::Aabb {
                min: b.min,
                max: b.max,
            },
            distance,
        )
        .is_some()
    })
}

fn contact(ray: &Ray, other: &Fighter, world: &CollisionWorld, tuning: &MoveTuning) -> Option<f32> {
    if !other.alive() || other.shield_ticks != 0 {
        return None;
    }
    let torso = body_contact(ray, &other.body, world, tuning);
    if !other.body.prone || other.body.eye_height > 0.65 {
        return torso;
    }
    // 伏せた脚が立位の移動用の箱から後ろへ伸びる。壁の反対側に
    // 突き出した部分を狙えてしまわないよう、腰からの見通しも確かめる。
    let back = -Ray::from_yaw_pitch(Vec3::ZERO, other.yaw, 0.).dir;
    let right = Vec3::Y.cross(back);
    let hip = other.body.position + Vec3::Y * 0.17;
    let mut nearest = torso;
    for side in [-1., 1.] {
        let leg = hit::Capsule {
            a: hip + back * 0.25 + right * side * 0.10,
            b: hip + back * 1.10 + right * side * 0.23 - Vec3::Y * 0.05,
            radius: 0.116,
        };
        if let Some(d) = hit::ray_capsule(ray, &leg, nearest.unwrap_or(SPEC.max_range))
            && !blocked(ray, d, world)
            && clear_path(hip, ray.origin + ray.dir * d, world)
        {
            nearest = Some(d);
        }
    }
    nearest
}

/// サーバーの配置確認でも対戦画面と同じ遮蔽物、立位、しゃがみを使う。
pub fn body_contact(
    ray: &Ray,
    other: &PlayerState,
    world: &CollisionWorld,
    tuning: &MoveTuning,
) -> Option<f32> {
    let body = movement::player_aabb(other, tuning);
    let bounds = hit::Aabb {
        min: body.min,
        max: body.max,
    };
    let distance = hit::ray_aabb(ray, &bounds, SPEC.max_range)?;
    (!blocked(ray, distance, world)).then_some(distance)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    First,
    Second,
    Draw,
}

pub const MAX_FIGHTERS: usize = 4;

/// 偶数席と奇数席がそれぞれ同じチーム。
pub const fn team(seat: usize) -> usize {
    seat % 2
}

/// 自分、敵、味方、もう一方の敵の順。サーバー席と自分視点の席を同じ変換で往復する。
pub const fn relative_seat(viewer: usize, seat: usize) -> usize {
    viewer ^ seat
}

/// 各欄の添字はプレイヤー番号。命中は射手別、被弾は被害者別で持つ。
#[derive(Debug, Clone, Copy)]
pub struct Events<const N: usize = 2> {
    pub shots: [Option<Ray>; N],
    pub dry_fire: [bool; N],
    pub hits: [Option<f32>; N],
    pub attacker: [Option<usize>; N],
    pub defeated: [bool; N],
    pub respawned: [bool; N],
}

impl<const N: usize> Default for Events<N> {
    fn default() -> Self {
        Self {
            shots: [None; N],
            dry_fire: [false; N],
            hits: [None; N],
            attacker: [None; N],
            defeated: [false; N],
            respawned: [false; N],
        }
    }
}

#[derive(Debug, Clone)]
pub struct Duel {
    spawns: [Spawn; MAX_FIGHTERS],
    fighters: [Fighter; MAX_FIGHTERS],
    squad: bool,
    remaining: u32,
}

impl Duel {
    pub fn new(spawns: [Spawn; 2], world: &CollisionWorld, tuning: &MoveTuning) -> Self {
        let [a, b] = spawns;
        Self::start([a, b, a, b], false, world, tuning)
    }

    pub fn squad(arena: Arena, world: &CollisionWorld, tuning: &MoveTuning) -> Self {
        Self::start(arena.site().squad_spawns(), true, world, tuning)
    }

    fn start(
        spawns: [Spawn; MAX_FIGHTERS],
        squad: bool,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> Self {
        Self {
            spawns,
            squad,
            fighters: spawns
                .map(|spawn| Fighter::spawn(spawn, world.floor_y, tuning, WeaponKind::Kite)),
            remaining: TIME_LIMIT * TICKS_PER_SECOND,
        }
    }

    pub fn is_squad(&self) -> bool {
        self.squad
    }

    /// 2対2では偶数席と奇数席がそれぞれ同じチーム。得点はチームで共用。
    pub fn fighters(&self) -> &[Fighter] {
        &self.fighters[..if self.squad { MAX_FIGHTERS } else { 2 }]
    }

    /// 両陣営の先頭。1対1では全員、2対2では両チームを代表する2人。
    pub fn sides(&self) -> &[Fighter; 2] {
        self.fighters.first_chunk().unwrap()
    }

    pub(crate) fn remaining_ticks(&self) -> u32 {
        self.remaining
    }

    pub(crate) fn from_state(
        arena: Arena,
        fighters: [Fighter; MAX_FIGHTERS],
        remaining: u32,
        squad: bool,
    ) -> Self {
        Self {
            spawns: arena.site().squad_spawns(),
            fighters,
            remaining,
            squad,
        }
    }

    /// 自分、相手、味方、もう一方の相手の順にする。サーバー席は XOR で往復できる。
    pub(crate) fn local_view(&self, seat: usize, body: PlayerState) -> Self {
        let mut view = self.clone();
        for i in 0..self.fighters().len() {
            let source = relative_seat(seat, i);
            if i < source {
                view.fighters.swap(i, source);
                view.spawns.swap(i, source);
            }
        }
        view.fighters[0].body = body;
        view
    }

    pub fn seconds(&self) -> u32 {
        self.remaining.div_ceil(TICKS_PER_SECOND)
    }

    pub fn outcome(&self) -> Option<Outcome> {
        let [one, two] = self.sides();
        if self.remaining != 0 && one.score.max(two.score) < SCORE_LIMIT {
            return None;
        }
        Some(match one.score.cmp(&two.score) {
            Ordering::Greater => Outcome::First,
            Ordering::Less => Outcome::Second,
            Ordering::Equal => Outcome::Draw,
        })
    }

    pub fn tick<const N: usize>(
        &mut self,
        inputs: [Input; N],
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> Events<N> {
        assert_eq!(N, self.fighters().len(), "参加人数と入力数が異なります");
        let mut events = Events::default();
        if self.outcome().is_some() {
            return events;
        }
        if self.remaining == TIME_LIMIT * TICKS_PER_SECOND {
            for (fighter, input) in self.fighters.iter_mut().zip(inputs) {
                if fighter.loadout != input.loadout {
                    fighter.loadout = input.loadout;
                    fighter.weapon = WeaponState::new(&fighter.loadout.spec());
                }
            }
        }
        self.remaining -= 1;
        for (index, fighter) in self.fighters[..N].iter_mut().enumerate() {
            if fighter.respawn_ticks > 0 {
                fighter.respawn_ticks -= 1;
                if fighter.respawn_ticks == 0 {
                    let score = fighter.score;
                    *fighter =
                        Fighter::spawn(self.spawns[index], world.floor_y, tuning, fighter.loadout);
                    fighter.score = score;
                    fighter.shield_ticks = TICKS_PER_SECOND;
                    events.respawned[index] = true;
                }
            } else {
                (events.shots[index], events.dry_fire[index]) =
                    fighter.advance(inputs[index], world, tuning);
            }
        }
        // 全員分の命中を先に確定し、同じ刻みの相打ちを公平に扱う。
        // 味方には当てない。敵が重なっていれば手前の1人にだけ命中する。
        let mut victims = [None; N];
        for (i, shot) in events.shots.iter().enumerate() {
            let Some(ray) = shot else { continue };
            let best = self
                .fighters()
                .iter()
                .enumerate()
                .filter(|(j, _)| team(*j) != team(i))
                .filter_map(|(j, player)| contact(ray, player, world, tuning).map(|d| (j, d)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((victim, distance)) = best {
                events.hits[i] = Some(distance);
                victims[i] = Some(victim);
            }
        }
        for (i, victim) in victims.into_iter().enumerate() {
            let Some(j) = victim else { continue };
            let damage = self.fighters[i].loadout.spec().damage;
            let other = &mut self.fighters[j];
            if !other.alive() {
                continue;
            }
            events.attacker[j] = Some(i);
            other.health = other.health.saturating_sub(damage as u32);
            if !other.alive() {
                other.respawn_ticks = RESPAWN_TICKS;
                events.defeated[j] = true;
                // 同時に同じ敵を倒しても得点は1回。2人とも倒したときは2点。
                for (seat, ally) in self.fighters[..N].iter_mut().enumerate() {
                    if team(seat) == team(i) {
                        ally.score = (ally.score + 1).min(SCORE_LIMIT);
                    }
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::Aabb;
    use std::f32::consts::PI;

    const SPAWNS: [Spawn; 2] = [
        Spawn {
            position: Vec3::new(0., 0., 4.),
            yaw: 0.,
        },
        Spawn {
            position: Vec3::new(0., 0., -4.),
            yaw: PI,
        },
    ];

    fn inputs(shooting: [bool; 2]) -> [Input; 2] {
        std::array::from_fn(|i| Input {
            loadout: WeaponKind::Kite,
            movement: MoveInput {
                yaw: SPAWNS[i].yaw,
                ..MoveInput::default()
            },
            weapon: WeaponInput {
                trigger_held: shooting[i],
                ..WeaponInput::default()
            },
        })
    }

    fn duel() -> Duel {
        Duel::new(SPAWNS, &CollisionWorld::default(), &MoveTuning::DEFAULT)
    }

    fn advance(game: &mut Duel, shooting: [bool; 2]) -> Events {
        game.tick(
            inputs(shooting),
            &CollisionWorld::default(),
            &MoveTuning::DEFAULT,
        )
    }

    #[test]
    fn prone_legs_follow_yaw_and_a_wall_cannot_expose_them() {
        let tuning = MoveTuning::DEFAULT;
        let mut world = CollisionWorld::default();
        let mut target = duel().fighters()[0].clone();
        target.body.position = Vec3::ZERO;
        target.body.prone = true;
        target.body.eye_height = movement::PRONE_EYE;
        target.yaw = 0.;
        let ray = Ray::new(Vec3::new(2., 0.15, 0.88), Vec3::NEG_X).unwrap();
        assert!(contact(&ray, &target, &world, &tuning).is_some());
        let high = Ray {
            origin: ray.origin.with_y(1.4),
            ..ray
        };
        assert_eq!(contact(&high, &target, &world, &tuning), None);
        target.yaw = PI;
        assert_eq!(contact(&ray, &target, &world, &tuning), None);
        target.yaw = 0.;
        world.boxes.push(Aabb::from_min_max(
            Vec3::new(-2., 0., 0.42),
            Vec3::new(2., 1., 0.62),
        ));
        assert_eq!(contact(&ray, &target, &world, &tuning), None);
    }

    #[test]
    fn empty_trigger_emits_only_once_per_press_without_a_shot() {
        let mut game = duel();
        game.fighters[1].weapon.magazine = 0;
        game.fighters[1].weapon.reserve = 0;
        for expected in [true, false, false] {
            let event = advance(&mut game, [false, true]);
            assert_eq!(event.dry_fire, [false, expected]);
            assert!(event.shots[1].is_none());
        }
        advance(&mut game, [false, false]);
        assert!(advance(&mut game, [false, true]).dry_fire[1]);
    }

    #[test]
    fn round_locks_both_loadouts_and_respawn_refills_the_right_magazine() {
        let mut game = duel();
        let mut first = inputs([true, true]);
        first[0].loadout = WeaponKind::Wren;
        first[1].loadout = WeaponKind::Moth;
        let events = game.tick(first, &CollisionWorld::default(), &MoveTuning::DEFAULT);
        assert!(events.hits.iter().all(Option::is_some));
        let [one, two] = game.sides();
        assert_eq!((one.health, two.health), (74, 50));
        assert_eq!((one.weapon.magazine, two.weapon.magazine), (11, 35));
        for _ in 0..12 {
            advance(&mut game, [true, true]);
        }
        let [one, two] = game.sides();
        assert_eq!(one.weapon.shots_fired, 1);
        assert_eq!(two.weapon.shots_fired, 4);
        assert!(!one.alive());
        assert_eq!(two.score, 1);
        for _ in 0..RESPAWN_TICKS {
            advance(&mut game, [false, false]);
        }
        assert_eq!(game.fighters()[0].loadout, WeaponKind::Wren);
        assert_eq!(
            game.fighters()[0].weapon,
            WeaponState::new(&WeaponKind::Wren.spec())
        );
        assert_eq!(game.fighters()[1].loadout, WeaponKind::Moth);
    }

    #[test]
    fn down_players_cannot_act_and_return_with_a_full_loadout() {
        let mut game = duel();
        let shot = advance(&mut game, [true, false]);
        assert!(shot.hits[0].is_some());
        assert_eq!(game.fighters[1].health, 66);
        for _ in 0..10 {
            advance(&mut game, [true, false]);
        }
        assert_eq!(game.fighters[0].score, 1);
        assert_eq!(game.fighters[1].respawn_ticks, RESPAWN_TICKS);
        for _ in 1..RESPAWN_TICKS {
            let events = advance(&mut game, [true, true]);
            assert!(events.shots[1].is_none());
            assert!(!game.fighters[1].alive());
        }
        let events = advance(&mut game, [true, true]);
        assert!(events.respawned[1]);
        assert!(events.shots[1].is_none());
        assert_eq!(game.fighters[1].health, MAX_HEALTH);
        assert_eq!(game.fighters[1].weapon, WeaponState::new(&SPEC));
        assert_eq!(game.fighters[1].body.position, SPAWNS[1].position);
        assert_eq!(game.fighters[0].score, 1);
        assert_eq!(game.fighters[1].shield_ticks, TICKS_PER_SECOND);
        advance(&mut game, [false, true]);
        assert_eq!(game.fighters[1].shield_ticks, 0);
    }

    #[test]
    fn cover_and_post_respawn_protection_prevent_damage() {
        let mut game = duel();
        let mut world = CollisionWorld::default();
        world
            .boxes
            .push(Aabb::from_center_half_extents(Vec3::Y, Vec3::ONE));
        assert!(!clear_path(
            game.fighters[0].eye(),
            game.fighters[1].eye(),
            &world
        ));
        let events = game.tick(inputs([true, true]), &world, &MoveTuning::DEFAULT);
        assert_eq!(events.hits, [None; 2]);
        let mut game = duel();
        game.fighters[1].shield_ticks = TICKS_PER_SECOND;
        let events = advance(&mut game, [true, false]);
        assert!(events.shots[0].is_some());
        assert_eq!(events.hits, [None; 2]);
    }

    #[test]
    fn simultaneous_last_tick_can_draw_and_freezes_afterwards() {
        let mut game = duel();
        for fighter in &mut game.fighters[..2] {
            fighter.score = SCORE_LIMIT - 1;
            fighter.health = 1;
        }
        game.remaining = 1;
        let events = advance(&mut game, [true, true]);
        assert_eq!(events.defeated, [true, true]);
        assert_eq!(game.outcome(), Some(Outcome::Draw));
        assert_eq!(game.seconds(), 0);
        assert_eq!(advance(&mut game, [true; 2]).shots, [None; 2]);
        for fighter in game.fighters() {
            assert_eq!(fighter.score, SCORE_LIMIT);
            assert_eq!(fighter.respawn_ticks, RESPAWN_TICKS);
        }
    }

    #[test]
    fn either_side_can_win_early_and_timeouts_use_the_score() {
        for (index, outcome) in [Outcome::First, Outcome::Second].into_iter().enumerate() {
            let mut game = duel();
            game.fighters[index].score = SCORE_LIMIT - 1;
            game.fighters[1 - index].health = 1;
            advance(&mut game, [index == 0, index == 1]);
            assert_eq!(game.outcome(), Some(outcome));
            assert_eq!(game.seconds(), TIME_LIMIT);

            let mut game = duel();
            game.fighters[index].score = 1;
            for _ in 1..TIME_LIMIT * TICKS_PER_SECOND {
                advance(&mut game, [false; 2]);
            }
            assert_eq!(game.outcome(), None);
            assert_eq!(game.seconds(), 1);
            advance(&mut game, [false; 2]);
            assert_eq!(game.outcome(), Some(outcome));
        }
    }

    #[test]
    fn held_input_cannot_bypass_ammo_or_cooldown() {
        let mut game = duel();
        let mut input = inputs([true, false]);
        input[0].movement.yaw = PI;
        for _ in 0..TICKS_PER_SECOND {
            game.tick(input, &CollisionWorld::default(), &MoveTuning::DEFAULT);
        }
        assert_eq!(game.fighters[0].weapon.shots_fired, 12);
        game.fighters[0].weapon.magazine = 0;
        game.fighters[0].weapon.reserve = 0;
        assert!(advance(&mut game, [true, false]).shots[0].is_none());
    }
}
