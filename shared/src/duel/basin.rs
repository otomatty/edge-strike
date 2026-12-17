//! 船溜まりを含む対戦地区。描画側とサーバーから同じ配置を参照する。
use super::Spawn;
use crate::movement::{Aabb, CollisionWorld};
use glam::Vec3;

mod districts;
mod layout;
#[cfg(test)]
mod traversal;
pub use layout::{PARTS, PROPS, SPAWNS};

/// 数値は通信上の地図 ID。メニューの表示順と独立させる。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
#[repr(u8)]
pub enum Arena {
    #[default]
    Basin = 0,
    Market = 1,
    Grove = 2,
    Plant = 3,
}

#[derive(Clone, Copy)]
pub struct Site {
    pub spawns: [Spawn; 2],
    pub parts: &'static [Part],
    pub props: &'static [PropDef],
}

const fn starts(z: f32) -> [Spawn; 2] {
    [
        Spawn {
            position: Vec3::new(0., 0., z),
            yaw: 0.,
        },
        Spawn {
            position: Vec3::new(0., 0., -z),
            yaw: std::f32::consts::PI,
        },
    ]
}

impl Arena {
    pub const ALL: [Self; 4] = [Self::Basin, Self::Market, Self::Grove, Self::Plant];

    pub const fn site(self) -> Site {
        match self {
            Self::Basin => Site {
                spawns: SPAWNS,
                parts: PARTS,
                props: PROPS,
            },
            Self::Market => districts::MARKET,
            Self::Grove => districts::GROVE,
            Self::Plant => districts::PLANT,
        }
    }

    /// 同じ地形でも1対1と2対2の部屋を区別する。
    pub const fn squad_key(self) -> &'static str {
        match self {
            Self::Basin => "pairs-duel",
            Self::Market => "pairs-market",
            Self::Grove => "pairs-grove",
            Self::Plant => "pairs-plant",
        }
    }

    /// 「basin」は従来の計測室専用。対戦の船溜まりは「duel」のままにする。
    pub const fn room_key(self) -> &'static str {
        match self {
            Self::Basin => "duel",
            Self::Market => "market",
            Self::Grove => "grove",
            Self::Plant => "plant",
        }
    }
}

impl Site {
    /// 先着の2人がそれぞれの側、次の2人がその味方。視線が重ならないよう横にずらす。
    pub fn squad_spawns(self) -> [Spawn; 4] {
        let [a, b] = self.spawns;
        [
            a,
            b,
            Spawn {
                position: a.position + Vec3::X * 1.8,
                ..a
            },
            Spawn {
                position: b.position - Vec3::X * 1.8,
                ..b
            },
        ]
    }

    pub fn floor(self) -> Aabb {
        debug_assert_eq!(self.parts[0].surface, Surface::Floor);
        self.parts[0].bounds
    }

    pub fn collision(self) -> CollisionWorld {
        let boxes = self
            .parts
            .iter()
            .filter(|p| p.solid())
            .map(|p| p.bounds)
            .chain(self.props.iter().map(PropDef::aabb))
            .collect();
        CollisionWorld {
            floor_y: self.floor().max.y,
            boxes,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    Floor,
    Seawall,
    Deck,
    Crane,
    Frame,
    Blue,
    Orange,
    Stripe,
    Light,
    Terminal,
    Pillar,
    Awning,
    Skid,
    Shop,
    Kiosk,
    Bed,
    Heart,
    Trunk,
    Turbine,
    Bridge,
    Step,
    Partition,
}

#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub bounds: Aabb,
    pub surface: Surface,
}

impl Part {
    const fn new(surface: Surface, min: [f32; 3], max: [f32; 3]) -> Self {
        Self {
            surface,
            bounds: Aabb::from_min_max(Vec3::from_array(min), Vec3::from_array(max)),
        }
    }

    // 白線と灯りは装飾だけ。床の高さは CollisionWorld 側で一度だけ処理する。
    pub fn solid(&self) -> bool {
        !matches!(
            self.surface,
            Surface::Floor | Surface::Stripe | Surface::Light
        )
    }
}

pub fn collision() -> CollisionWorld {
    Arena::Basin.site().collision()
}

#[derive(Debug, Clone, Copy)]
pub struct PropDef {
    pub kind: PropKind,
    /// 底面の中心（m）。
    pub position: Vec3,
    /// 当たり判定を軸平行に保つため、Y 軸の回転は 90 度単位に限る。
    pub quarter_turns: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    CrateWood,
    BarrierConcrete,
    DrumMetal,
    SandbagWall,
    WallConcrete,
    ContainerSteel,
}

impl PropKind {
    pub fn local_bounds(self) -> Aabb {
        // 素材の底面中心から、保守的に軸平行な箱で近似する。
        let size = Vec3::from_array(match self {
            Self::CrateWood => [0.5, 1.0, 0.5],
            Self::BarrierConcrete => [1.0, 0.8, 0.3],
            Self::DrumMetal => [0.3, 0.9, 0.3],
            Self::SandbagWall => [1.25, 0.78, 0.18],
            Self::WallConcrete => [1.68, 2.5, 0.18],
            Self::ContainerSteel => [3.05, 2.59, 1.23],
        });
        Aabb::from_min_max(Vec3::new(-size.x, 0.0, -size.z), size)
    }
}

impl PropDef {
    pub fn aabb(&self) -> Aabb {
        let Aabb { min, max } = self.kind.local_bounds();
        let (min, max) = match self.quarter_turns % 4 {
            0 => (min, max),
            1 => (
                Vec3::new(min.z, min.y, -max.x),
                Vec3::new(max.z, max.y, -min.x),
            ),
            2 => (
                Vec3::new(-max.x, min.y, -max.z),
                Vec3::new(-min.x, max.y, -min.z),
            ),
            _ => (
                Vec3::new(-max.z, min.y, min.x),
                Vec3::new(-min.z, max.y, max.x),
            ),
        };
        Aabb::from_min_max(self.position + min, self.position + max)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        duel::{Duel, clear_path},
        movement::{MoveInput, MoveTuning, PlayerState, player_aabb, step},
    };

    const TUNING: MoveTuning = MoveTuning::DEFAULT;

    fn overlaps(a: &Aabb, b: &Aabb) -> bool {
        a.min.cmplt(b.max).all() && a.max.cmpgt(b.min).all()
    }

    #[test]
    fn districts_have_clear_starts_and_consistent_rotated_geometry() {
        for (arena, x, z) in [
            (Arena::Basin, 48., 56.),
            (Arena::Market, 64., 92.),
            (Arena::Grove, 92., 104.),
            (Arena::Plant, 88., 144.),
        ] {
            let site = arena.site();
            let floor = site.floor();
            let size = floor.max - floor.min;
            assert_eq!((size.x, size.z), (x, z));
            let world = site.collision();
            let game = Duel::new(site.spawns, &world, &TUNING);
            let [a, b] = game.sides();
            assert!(!clear_path(a.eye(), b.eye(), &world));
            assert_eq!(a.body.position, -b.body.position);
            for start in [a, b] {
                let body = player_aabb(&start.body, &TUNING);
                assert!(!world.boxes.iter().any(|other| overlaps(&body, other)));
            }
            for (i, b) in world.boxes.iter().enumerate() {
                assert!((b.max - b.min).min_element() > 0.);
                assert!(b.min.cmpge(floor.min).all());
                assert!(b.max.x <= floor.max.x && b.max.z <= floor.max.z);
                for other in &world.boxes[..i] {
                    let depth = b.max.min(other.max) - b.min.max(other.min);
                    assert!(depth.min_element() < 0.001, "{arena:?} {b:?} / {other:?}");
                }
                let low = Vec3::new(-b.max.x, b.min.y, -b.max.z);
                let high = Vec3::new(-b.min.x, b.max.y, -b.min.z);
                assert!(
                    world
                        .boxes
                        .iter()
                        .any(|other| low.abs_diff_eq(other.min, 0.001)
                            && high.abs_diff_eq(other.max, 0.001)),
                    "{arena:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn plant_bridge_supports_walkers_above_and_below_in_both_directions() {
        let world = Arena::Plant.site().collision();
        for side in [-1., 1.] {
            let mut state = PlayerState {
                position: Vec3::X * (24.2 * side),
                ..Default::default()
            };
            let mut crossed = false;
            for _ in 0..624 {
                state = step(
                    &state,
                    &MoveInput {
                        right: -side,
                        ..Default::default()
                    },
                    1. / 60.,
                    &world,
                    &TUNING,
                );
                if state.position.x.abs() < 10. {
                    assert_eq!(state.position.y, 3.375);
                    crossed = true;
                }
            }
            assert!(crossed && state.on_ground && state.position.x * side < -24.);
            let mut state = PlayerState {
                position: Vec3::Z * (7. * side),
                ..Default::default()
            };
            for _ in 0..176 {
                state = step(
                    &state,
                    &MoveInput {
                        forward: side,
                        ..Default::default()
                    },
                    1. / 60.,
                    &world,
                    &TUNING,
                );
                assert!(state.on_ground && state.position.y == 0.);
            }
            assert!(state.position.z * side < -6.);
        }
    }

    #[test]
    fn squad_starts_are_separate_and_screened_from_every_enemy() {
        for arena in Arena::ALL {
            let world = arena.site().collision();
            let game = Duel::squad(arena, &world, &TUNING);
            for (i, f) in game.fighters().iter().enumerate() {
                let body = player_aabb(&f.body, &TUNING);
                assert!(
                    !world.boxes.iter().any(|b| overlaps(&body, b)),
                    "{arena:?} {i}"
                );
                for (j, other) in game.fighters()[..i].iter().enumerate() {
                    assert!(!overlaps(&body, &player_aabb(&other.body, &TUNING)));
                    if crate::duel::team(j) != crate::duel::team(i) {
                        assert!(
                            !clear_path(f.eye(), other.eye(), &world),
                            "{arena:?} {i} {j}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn spawns_have_space_and_cannot_see_each_other() {
        let world = collision();
        let game = Duel::new(SPAWNS, &world, &TUNING);
        let [first, second] = game.sides();
        for player in [first, second] {
            let body = player_aabb(&player.body, &TUNING);
            assert!(!world.boxes.iter().any(|b| overlaps(&body, b)));
        }
        assert!(!clear_path(first.eye(), second.eye(), &world));
        let east = Vec3::X * 3.;
        assert!(clear_path(first.eye() + east, second.eye() + east, &world));
        assert!(clear_path(first.eye() - east, second.eye() - east, &world));
    }

    #[test]
    fn all_collision_boxes_have_a_rotated_counterpart() {
        let world = collision();
        for b in &world.boxes {
            let low = Vec3::new(-b.max.x, b.min.y, -b.max.z);
            let high = Vec3::new(-b.min.x, b.max.y, -b.min.z);
            assert!(
                world.boxes.iter().any(|other| {
                    low.abs_diff_eq(other.min, 0.001) && high.abs_diff_eq(other.max, 0.001)
                }),
                "{b:?}"
            );
        }
    }

    #[test]
    fn every_load_has_a_support_and_solids_do_not_overlap() {
        let world = collision();
        let floor = PARTS
            .iter()
            .find(|p| p.surface == Surface::Floor)
            .unwrap()
            .bounds;
        let size = floor.max - floor.min;
        assert_eq!((size.x, size.z), (48., 56.));
        for (i, block) in world.boxes.iter().enumerate() {
            assert!(block.min.x >= floor.min.x && block.min.z >= floor.min.z);
            assert!(block.max.x <= floor.max.x && block.max.z <= floor.max.z);
            for other in &world.boxes[..i] {
                let depth = block.max.min(other.max) - block.min.max(other.min);
                assert!(depth.min_element() < 0.001, "{block:?} / {other:?}");
            }
        }
        for prop in PROPS.iter().filter(|p| p.position.y > floor.max.y) {
            let point = prop.position;
            assert!(
                world.boxes.iter().any(|b| {
                    (b.max.y - point.y).abs() < 0.001
                        && point.x >= b.min.x
                        && point.x <= b.max.x
                        && point.z >= b.min.z
                        && point.z <= b.max.z
                }),
                "{prop:?}"
            );
        }
    }

    #[test]
    fn both_outer_walkways_and_the_rear_plazas_are_connected() {
        use std::collections::{HashSet, VecDeque};
        let world = collision();
        // 立ったまま移動できる床を半メートル刻みで調べる。
        let mut queue = VecDeque::from([(0, 32)]);
        let mut visited = HashSet::new();
        while let Some((x, z)) = queue.pop_front() {
            if visited.contains(&(x, z)) || !(-47..=47).contains(&x) || !(-55..=55).contains(&z) {
                continue;
            }
            let body = player_aabb(
                &PlayerState {
                    position: Vec3::new(x as f32 * 0.5, 0., z as f32 * 0.5),
                    ..Default::default()
                },
                &TUNING,
            );
            if world.boxes.iter().any(|b| overlaps(&body, b)) {
                continue;
            }
            visited.insert((x, z));
            queue.extend([(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]);
        }
        for side in [-1, 1] {
            assert!(visited.contains(&(0, side * 50)));
            for z in -40..=40 {
                assert!(visited.contains(&(side * 40, z)), "外周 {side} / {z}");
            }
        }
    }

    #[test]
    fn both_teams_reach_the_center_lane_in_the_same_time() {
        let world = collision();
        let ticks = SPAWNS.map(|spawn| {
            let mut state = PlayerState {
                position: spawn.position,
                on_ground: true,
                ..PlayerState::default()
            };
            let mut input = MoveInput {
                right: 1.0,
                yaw: spawn.yaw,
                ..MoveInput::default()
            };
            for tick in 1..=300 {
                if state.position.x.abs() >= 2.8 {
                    input.right = 0.0;
                    input.forward = 1.0;
                }
                state = step(&state, &input, 1.0 / 60.0, &world, &TUNING);
                if state.position.z.abs() < 0.1 {
                    return tick;
                }
            }
            panic!("通路が塞がっています: {state:?}");
        });
        assert_eq!(ticks[0], ticks[1]);
        assert!((225..=260).contains(&ticks[0]), "{ticks:?}");
    }

    #[test]
    fn the_loading_deck_is_reachable_with_three_jumps() {
        let world = collision();
        let mut state = PlayerState {
            position: Vec3::new(12.5, 0., 14.),
            on_ground: true,
            ..PlayerState::default()
        };
        for level in 1..=3 {
            for tick in 0..40 {
                let input = MoveInput {
                    forward: 1.,
                    jump: tick == 0,
                    ..MoveInput::default()
                };
                state = step(&state, &input, 1.0 / 60.0, &world, &TUNING);
            }
            assert!(
                state.on_ground && (state.position.y - level as f32 * 0.6).abs() < 0.01,
                "{level}: {state:?}"
            );
        }
    }
}
