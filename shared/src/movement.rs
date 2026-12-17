//! クライアント予測と試合サーバーが共用する移動計算。
//!
//! 右手系で Y が上、-Z が前。単位は m、s、rad。yaw の正方向は左。
//! ネイティブと WASM で演算結果をそろえるため、浮動小数点の計算は四則演算、
//! 比較、絶対値、範囲制限、平方根に限る。三角関数は角度を折り畳んで多項式で求める。
//! 積和を融合せず、演算順と衝突軸の順を固定し、箱はスライスの順に調べる。
//! 非有限の移動入力はゼロに置き換え、非有限または正でない刻み幅では元の状態を返す。

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::Vec3;

mod traversal;

pub use traversal::{PRONE_EYE, PRONE_HEIGHT};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveInput {
    pub forward: f32,
    pub right: f32,
    pub jump: bool,
    pub sprint: bool,
    pub crouch: bool,
    pub prone: bool,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveTuning {
    /// 歩きの最高速度（m/s）。
    pub walk_speed: f32,
    /// ダッシュの最高速度（m/s）。
    pub sprint_speed: f32,
    /// しゃがみ歩きの最高速度（m/s）。
    pub crouch_speed: f32,
    /// 地上で入力方向へ速度を変える加速度（m/s²）。
    pub ground_accel: f32,
    /// 地上で入力を離したときの減速度（m/s²）。
    pub ground_friction: f32,
    /// 空中で入力方向へ速度を変える加速度（m/s²）。
    pub air_accel: f32,
    /// 下向きの重力加速度（m/s²）。
    pub gravity: f32,
    /// ジャンプ開始時の上向き速度（m/s）。
    pub jump_speed: f32,
    /// 落下速度の上限（m/s）。
    pub max_fall_speed: f32,
    /// 当たり判定の X、Z 方向の半幅（m）。
    pub radius: f32,
    /// 立っているときの当たり判定の高さ（m）。
    pub standing_height: f32,
    /// しゃがんでいるときの当たり判定の高さ（m）。
    pub crouching_height: f32,
    /// 立っているときの足元から目までの高さ（m）。
    pub standing_eye_height: f32,
    /// しゃがんでいるときの足元から目までの高さ（m）。
    pub crouching_eye_height: f32,
    /// 姿勢を切り替えたときの目の高さの変化速度（m/s）。
    pub eye_height_speed: f32,
}

impl MoveTuning {
    pub const DEFAULT: Self = Self {
        walk_speed: 4.8,
        sprint_speed: 7.0,
        crouch_speed: 2.4,
        ground_accel: 60.0,
        ground_friction: 50.0,
        air_accel: 12.0,
        gravity: 18.0,
        jump_speed: 5.6,
        max_fall_speed: 40.0,
        radius: 0.35,
        standing_height: 1.8,
        crouching_height: 1.2,
        standing_eye_height: 1.62,
        crouching_eye_height: 1.05,
        eye_height_speed: 6.0,
    };

    fn bounds(&self, crouching: bool) -> Aabb {
        let radius = nonnegative_or(self.radius, Self::DEFAULT.radius);
        let height = if crouching {
            nonnegative_or(self.crouching_height, Self::DEFAULT.crouching_height)
        } else {
            nonnegative_or(self.standing_height, Self::DEFAULT.standing_height)
        };
        Aabb::from_min_max(
            Vec3::new(-radius, 0.0, -radius),
            Vec3::new(radius, height, radius),
        )
    }
}

impl Default for MoveTuning {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const fn from_min_max(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn from_center_half_extents(center: Vec3, half_extents: Vec3) -> Self {
        Self::from_min_max(center - half_extents, center + half_extents)
    }

    fn is_valid(&self) -> bool {
        self.min.is_finite()
            && self.max.is_finite()
            && self.min.x <= self.max.x
            && self.min.y <= self.max.y
            && self.min.z <= self.max.z
    }

    fn overlaps_axis(&self, position: Vec3, axis: usize) -> bool {
        self.min[axis] < position[axis] && position[axis] < self.max[axis]
    }

    /// ワールドの箱を、プレイヤーの足元が進入できない範囲に広げる。
    fn expanded_by(&self, body: Aabb) -> Self {
        Self::from_min_max(self.min - body.max, self.max - body.min)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CollisionWorld {
    pub floor_y: f32,
    pub boxes: Vec<Aabb>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    /// 足元の中心（m）。
    pub position: Vec3,
    /// ワールド座標での速度（m/s）。
    pub velocity: Vec3,
    pub on_ground: bool,
    pub crouching: bool,
    pub prone: bool,
    pub vaulting: bool,
    /// 現在の足元から目までの高さ（m）。
    pub eye_height: f32,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            on_ground: false,
            crouching: false,
            prone: false,
            vaulting: false,
            eye_height: MoveTuning::DEFAULT.standing_eye_height,
        }
    }
}

/// 現在の姿勢での当たり判定をワールド座標で返す。
pub fn player_aabb(state: &PlayerState, tuning: &MoveTuning) -> Aabb {
    let body = traversal::bounds(state.crouching, state.prone, state.eye_height, tuning);
    Aabb::from_min_max(state.position + body.min, state.position + body.max)
}

/// 固定刻みで更新した現在の目の高さ（m）を返す。
pub fn eye_height(state: &PlayerState, _tuning: &MoveTuning) -> f32 {
    state.eye_height
}

/// 姿勢に応じた目の高さの目標値（m）を返す。
pub fn target_eye_height(crouching: bool, tuning: &MoveTuning) -> f32 {
    if crouching {
        nonnegative_or(
            tuning.crouching_eye_height,
            MoveTuning::DEFAULT.crouching_eye_height,
        )
    } else {
        nonnegative_or(
            tuning.standing_eye_height,
            MoveTuning::DEFAULT.standing_eye_height,
        )
    }
}

/// 固定の刻み幅で移動と衝突を更新する。足元は箱の内部を避けて初期化する。
pub fn step(
    state: &PlayerState,
    input: &MoveInput,
    dt: f32,
    world: &CollisionWorld,
    tuning: &MoveTuning,
) -> PlayerState {
    if !dt.is_finite() || dt <= 0.0 {
        return *state;
    }

    let mut position = finite_vec(state.position);
    let mut velocity = finite_vec(state.velocity);
    position.y = position.y.max(finite_or(world.floor_y, 0.0));
    let (crouching, prone) = traversal::posture(state, input, position, world, tuning);
    let eye_height = advance_eye_height(state.eye_height, crouching, prone, dt, tuning);
    let body = traversal::bounds(crouching, prone, eye_height, tuning);

    let grounded = velocity.y <= 0.0 && sweep_axis(position, position.y, 1, false, body, world).1;
    update_horizontal(&mut velocity, input, dt, tuning, grounded, crouching, prone);

    let defaults = MoveTuning::DEFAULT;
    let gravity = nonnegative_or(tuning.gravity, defaults.gravity);
    let mut vaulting = state.vaulting && !grounded && !prone && !crouching;
    if grounded {
        // 押しっぱなしでの再ジャンプを防ぐ場合は、呼び出し側で押下した刻みだけ true にする。
        velocity.y = if input.jump && !prone {
            let jump = nonnegative_or(tuning.jump_speed, defaults.jump_speed);
            if !crouching
                && input.sprint
                && input.forward > 0.5
                && let Some(height) = traversal::ledge(position, input, body, world)
            {
                vaulting = true;
                jump.max((2. * gravity * (height + 0.16)).sqrt())
            } else {
                jump
            }
        } else {
            0.0
        };
    }
    let max_fall_speed = nonnegative_or(tuning.max_fall_speed, defaults.max_fall_speed);
    let start_y_speed = velocity.y.max(-max_fall_speed);
    velocity.y = (start_y_speed - gravity * dt).max(-max_fall_speed);
    let vertical_delta = (start_y_speed * 0.5 + velocity.y * 0.5) * dt;

    let mut can_step = grounded && !input.jump && !prone;
    for axis in [0, 2] {
        let target = finite_or(position[axis] + velocity[axis] * dt, position[axis]);
        if target != position[axis] {
            let (end, blocked) =
                sweep_axis(position, target, axis, velocity[axis] > 0.0, body, world);
            position[axis] = end;
            if blocked {
                if can_step && let Some(landing) = step_up(position, target, axis, body, world) {
                    position = landing;
                    can_step = false;
                    continue;
                }
                velocity[axis] = 0.0;
            }
        }
    }

    let target_y = finite_or(position.y + vertical_delta, position.y);
    let upwards = vertical_delta > 0.0;
    // 歩いて段を下りる間も接地を保つ。一段以内に床がないときは通常の落下量に戻す。
    let probe_y = if can_step && !upwards {
        target_y.min(position.y - STEP_HEIGHT)
    } else {
        target_y
    };
    let (end_y, blocked) = sweep_axis(position, probe_y, 1, upwards, body, world);
    position.y = if blocked { end_y } else { target_y };
    if blocked {
        velocity.y = 0.0;
    }

    PlayerState {
        position: finite_vec(position),
        velocity: finite_vec(velocity),
        on_ground: blocked && !upwards,
        crouching,
        prone,
        vaulting: vaulting && !blocked,
        eye_height,
    }
}

/// 歩行と CPU 経路探索で許容する一段の高さ（m）。
pub const STEP_HEIGHT: f32 = 0.20;

/// 接触面から上・横・下の順に空間を確認し、実際に一段高い床があるときだけ上る。
/// 空中やジャンプ中は呼ばず、斜め移動でも一刻みに二段は越えない。
fn step_up(
    contact: Vec3,
    target: f32,
    axis: usize,
    body: Aabb,
    world: &CollisionWorld,
) -> Option<Vec3> {
    let distance = target - contact[axis];
    if distance == 0. || distance.abs() > body.max[axis] {
        return None;
    }
    let (y, _) = sweep_axis(contact, contact.y + STEP_HEIGHT, 1, true, body, world);
    let mut raised = contact.with_y(y);
    let (end, _) = sweep_axis(raised, target, axis, distance > 0., body, world);
    if end == contact[axis] {
        return None;
    }
    raised[axis] = end;
    let (floor, landed) = sweep_axis(raised, contact.y, 1, false, body, world);
    (landed && floor > contact.y).then(|| raised.with_y(floor))
}

fn advance_eye_height(
    current: f32,
    crouching: bool,
    prone: bool,
    dt: f32,
    tuning: &MoveTuning,
) -> f32 {
    let standing = target_eye_height(false, tuning);
    let crouched = target_eye_height(true, tuning);
    let target = if prone {
        PRONE_EYE
    } else if crouching {
        crouched
    } else {
        standing
    };
    if !(standing.min(crouched).min(PRONE_EYE)..=standing.max(crouched).max(PRONE_EYE))
        .contains(&current)
    {
        return target;
    }

    let speed = nonnegative_or(
        tuning.eye_height_speed,
        MoveTuning::DEFAULT.eye_height_speed,
    );
    let change = speed * dt;
    if current < target {
        (current + change).min(target)
    } else {
        (current - change).max(target)
    }
}

fn direction(input: &MoveInput, forward: f32, right: f32) -> Vec3 {
    let (sin, cos) = sin_cos(finite_or(input.yaw, 0.0));
    Vec3::new(
        right * cos - forward * sin,
        0.,
        -forward * cos - right * sin,
    )
}

fn update_horizontal(
    velocity: &mut Vec3,
    input: &MoveInput,
    dt: f32,
    tuning: &MoveTuning,
    grounded: bool,
    crouching: bool,
    prone: bool,
) {
    let forward = finite_or(input.forward, 0.0).clamp(-1.0, 1.0);
    let right = finite_or(input.right, 0.0).clamp(-1.0, 1.0);
    let has_input = forward != 0.0 || right != 0.0;
    if !grounded && !has_input {
        return;
    }

    let defaults = MoveTuning::DEFAULT;
    let speed = if prone {
        1.15
    } else if crouching {
        nonnegative_or(tuning.crouch_speed, defaults.crouch_speed)
    } else if input.sprint && forward > 0.0 {
        nonnegative_or(tuning.sprint_speed, defaults.sprint_speed)
    } else {
        nonnegative_or(tuning.walk_speed, defaults.walk_speed)
    };
    let direction = direction(input, forward, right);
    let (direction_x, direction_z) = (direction.x, direction.z);
    let direction_length = (direction_x * direction_x + direction_z * direction_z).sqrt();
    let speed_scale = speed / direction_length.max(1.0);
    let target_x = direction_x * speed_scale;
    let target_z = direction_z * speed_scale;

    let accel = if !grounded {
        nonnegative_or(tuning.air_accel, defaults.air_accel)
    } else if has_input {
        nonnegative_or(tuning.ground_accel, defaults.ground_accel)
    } else {
        nonnegative_or(tuning.ground_friction, defaults.ground_friction)
    };
    // 差分が大きい場合も二乗があふれないよう、長さの計算を f64 で行う。
    let dx = f64::from(target_x) - f64::from(velocity.x);
    let dz = f64::from(target_z) - f64::from(velocity.z);
    let distance = (dx * dx + dz * dz).sqrt();
    let max_change = f64::from(accel) * f64::from(dt);
    if distance <= max_change {
        velocity.x = target_x;
        velocity.z = target_z;
    } else {
        let fraction = max_change / distance;
        velocity.x = (f64::from(velocity.x) + dx * fraction) as f32;
        velocity.z = (f64::from(velocity.z) + dz * fraction) as f32;
    }
}

/// 軸に沿う区間から最も近い面を選び、その面で止める。進行方向の端点に触れた場合も衝突とする。
fn sweep_axis(
    position: Vec3,
    mut target: f32,
    axis: usize,
    positive: bool,
    body: Aabb,
    world: &CollisionWorld,
) -> (f32, bool) {
    let mut blocked = false;
    if axis == 1 && !positive {
        let floor_y = finite_or(world.floor_y, 0.0);
        if target <= floor_y {
            target = floor_y;
            blocked = true;
        }
    }

    let start = position[axis];
    let other_a = (axis + 1) % 3;
    let other_b = (axis + 2) % 3;
    for bounds in &world.boxes {
        if !bounds.is_valid() {
            continue;
        }
        let expanded = bounds.expanded_by(body);
        if !expanded.overlaps_axis(position, other_a) || !expanded.overlaps_axis(position, other_b)
        {
            continue;
        }
        let face = if positive {
            expanded.min[axis]
        } else {
            expanded.max[axis]
        };
        if (positive && start <= face && face <= target)
            || (!positive && target <= face && face <= start)
        {
            target = face;
            blocked = true;
        }
    }
    (target, blocked)
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    // 符号付きゼロは正のゼロにそろえ、境界上の結果のビット表現を統一する。
    if value == 0.0 {
        0.0
    } else if value.is_finite() {
        value
    } else {
        fallback
    }
}

fn finite_vec(value: Vec3) -> Vec3 {
    Vec3::new(
        finite_or(value.x, 0.0),
        finite_or(value.y, 0.0),
        finite_or(value.z, 0.0),
    )
}

fn nonnegative_or(value: f32, fallback: f32) -> f32 {
    finite_or(value, fallback).max(0.0)
}

fn sin_cos(yaw: f32) -> (f32, f32) {
    // 256 の整数乗を 2π で割った余り。大きな角度も 2π の丸め誤差を増幅させずに畳む。
    const POWER_REMAINDERS: [f64; 14] = [
        1.0,
        4.672587712816541,
        2.377246116913046,
        5.389216440499389,
        3.621826495514285,
        3.5593426962577985,
        0.12986070095632937,
        1.8284129089223877,
        3.1179919528418854,
        0.24140591571517903,
        5.251246658469554,
        6.000674138953824,
        3.0753646203597835,
        1.895179414656241,
    ];
    let angle = f64::from(yaw);
    let mut x = angle.abs();
    // 256 による除算で指数だけを下げ、余りとの積が大きくなりすぎないようにする。
    let mut power = 0;
    while x >= 1_073_741_824.0 {
        x /= 256.0;
        power += 1;
    }
    x *= POWER_REMAINDERS[power];
    // 2π の倍数を大きい方から引き、繰り返し回数を角度の指数に比例させる。
    let mut period = TAU;
    while period * 2.0 <= x {
        period *= 2.0;
    }
    while period >= TAU {
        if x >= period {
            x -= period;
        }
        period *= 0.5;
    }

    if x > PI {
        x -= TAU;
    }
    let mut cos_sign = 1.0;
    if x > FRAC_PI_2 {
        x = PI - x;
        cos_sign = -1.0;
    } else if x < -FRAC_PI_2 {
        x = -PI - x;
        cos_sign = -1.0;
    }
    // [-π/2, π/2] で sin は 9 次、cos は 10 次のテイラー多項式を使う。
    let x2 = x * x;
    let sin =
        x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 / 362880.0))));
    let cos = 1.0
        + x2 * (-1.0 / 2.0
            + x2 * (1.0 / 24.0 + x2 * (-1.0 / 720.0 + x2 * (1.0 / 40320.0 - x2 / 3628800.0))));
    let sin_sign = if angle < 0.0 { -1.0 } else { 1.0 };
    ((sin * sin_sign) as f32, (cos * cos_sign) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const TUNING: MoveTuning = MoveTuning::DEFAULT;

    fn tick(state: PlayerState, input: MoveInput, world: &CollisionWorld) -> PlayerState {
        step(&state, &input, DT, world, &TUNING)
    }

    fn run(
        mut state: PlayerState,
        input: MoveInput,
        world: &CollisionWorld,
        ticks: usize,
    ) -> PlayerState {
        for _ in 0..ticks {
            state = tick(state, input, world);
        }
        state
    }

    fn grounded() -> PlayerState {
        PlayerState {
            on_ground: true,
            ..PlayerState::default()
        }
    }

    fn forward() -> MoveInput {
        MoveInput {
            forward: 1.0,
            ..MoveInput::default()
        }
    }

    fn assert_near(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn idle_and_braking() {
        let world = CollisionWorld::default();
        let input = MoveInput::default();
        assert_eq!(run(grounded(), input, &world, 60), grounded());
        let sprint = MoveInput {
            sprint: true,
            ..forward()
        };
        let moving = run(grounded(), sprint, &world, 60);
        let stopped = run(moving, input, &world, 18);
        assert_eq!(stopped.velocity, Vec3::ZERO);
        assert_eq!(tick(stopped, input, &world), stopped);
    }

    #[test]
    fn ground_speeds_and_acceleration() {
        let world = CollisionWorld::default();
        for (input, expected) in [
            (forward(), TUNING.walk_speed),
            (
                MoveInput {
                    sprint: true,
                    ..forward()
                },
                TUNING.sprint_speed,
            ),
            (
                MoveInput {
                    crouch: true,
                    sprint: true,
                    ..forward()
                },
                TUNING.crouch_speed,
            ),
            (
                MoveInput {
                    right: 1.0,
                    ..forward()
                },
                TUNING.walk_speed,
            ),
            (
                MoveInput {
                    right: 1.0,
                    sprint: true,
                    ..MoveInput::default()
                },
                TUNING.walk_speed,
            ),
            (
                MoveInput {
                    forward: -1.0,
                    sprint: true,
                    ..MoveInput::default()
                },
                TUNING.walk_speed,
            ),
        ] {
            let mut state = grounded();
            for frame in 0..60 {
                state = tick(state, input, &world);
                let speed = state.velocity.length();
                assert!(speed <= expected + 1e-6);
                if frame == 0 {
                    assert_near(speed, TUNING.ground_accel * DT, 1e-6);
                }
            }
            assert_near(state.velocity.length(), expected, 1e-6);
        }
    }

    #[test]
    fn yaw_and_input_directions() {
        let world = CollisionWorld::default();
        for (input, direction) in [
            (forward(), Vec3::NEG_Z),
            (
                MoveInput {
                    yaw: std::f32::consts::FRAC_PI_2,
                    ..forward()
                },
                Vec3::NEG_X,
            ),
            (
                MoveInput {
                    right: 1.0,
                    ..MoveInput::default()
                },
                Vec3::X,
            ),
        ] {
            let state = tick(grounded(), input, &world);
            let expected = direction * (TUNING.ground_accel * DT);
            assert!((state.velocity - expected).length() <= 1e-5);
        }
    }

    #[test]
    fn jump_apex_and_landing() {
        let world = CollisionWorld {
            floor_y: 2.0,
            ..CollisionWorld::default()
        };
        let mut state = tick(
            PlayerState {
                position: Vec3::Y * world.floor_y,
                ..grounded()
            },
            MoveInput {
                jump: true,
                ..MoveInput::default()
            },
            &world,
        );
        assert!(!state.on_ground);
        assert!(state.position.y > world.floor_y);
        let mut apex = state.position.y;
        for _ in 0..60 {
            state = tick(state, MoveInput::default(), &world);
            apex = apex.max(state.position.y);
        }
        assert!(state.on_ground);
        assert_eq!(state.position.y, world.floor_y);
        assert_eq!(state.velocity.y, 0.0);
        let expected = TUNING.jump_speed * TUNING.jump_speed / (2.0 * TUNING.gravity);
        assert_near(apex - world.floor_y, expected, 0.01);
    }

    #[test]
    fn wall_stops_normal_motion_and_allows_sliding() {
        let wall = Aabb::from_min_max(Vec3::new(-30.0, 0.0, -1.1), Vec3::new(30.0, 3.0, -1.0));
        let world = CollisionWorld {
            boxes: vec![wall],
            ..CollisionWorld::default()
        };
        let limit = wall.max.z + TUNING.radius;
        let mut state = grounded();
        for _ in 0..120 {
            state = tick(
                state,
                MoveInput {
                    sprint: true,
                    ..forward()
                },
                &world,
            );
            assert!(state.position.z >= limit);
        }
        assert_eq!(state.position.z, limit);
        assert_eq!(state.velocity, Vec3::ZERO);

        let sliding = run(
            grounded(),
            MoveInput {
                right: 1.0,
                ..forward()
            },
            &world,
            120,
        );
        assert_eq!(sliding.position.z, limit);
        assert_eq!(sliding.velocity.z, 0.0);
        assert!(sliding.position.x > 3.0);
        assert!(sliding.velocity.x > 0.0);
    }

    #[test]
    fn fast_movement_stops_at_nearest_thin_wall() {
        let near = Aabb::from_min_max(Vec3::new(1.0, 0.0, -5.0), Vec3::new(1.1, 5.0, 5.0));
        let far = Aabb::from_min_max(Vec3::new(2.0, 0.0, -5.0), Vec3::new(2.1, 5.0, 5.0));
        let world = CollisionWorld {
            boxes: vec![far, near],
            ..CollisionWorld::default()
        };
        let state = tick(
            PlayerState {
                position: Vec3::Y,
                velocity: Vec3::X * 200.0,
                ..PlayerState::default()
            },
            MoveInput::default(),
            &world,
        );
        assert_eq!(state.position.x, near.min.x - TUNING.radius);
        assert_eq!(state.velocity.x, 0.0);
    }

    #[test]
    fn descent_follows_one_riser_without_snapping_jumps_or_drops() {
        // あと 1 cm で足場を離れる。低い段は接地したまま、高い縁なら重力で落下する。
        let leave = |height: f32, jump: bool| {
            let ledge = Aabb::from_min_max(Vec3::new(-1., 0., 0.), Vec3::new(1., height, 2.));
            let world = CollisionWorld {
                boxes: vec![ledge],
                ..Default::default()
            };
            let state = PlayerState {
                position: Vec3::new(0., height, 0.01 - TUNING.radius),
                ..grounded()
            };
            tick(state, MoveInput { jump, ..forward() }, &world)
        };
        let down = leave(STEP_HEIGHT, false);
        assert!(down.position.z < -TUNING.radius && down.on_ground);
        assert_eq!(down.position.y, 0.);
        assert_eq!(down.velocity.y, 0.);
        let fall = leave(0.21, false);
        assert!(!fall.on_ground && fall.position.y > 0.20 && fall.velocity.y < 0.);
        let leap = leave(0.15, true);
        assert!(!leap.on_ground && leap.position.y > 0.15 && leap.velocity.y > 0.);
    }

    #[test]
    fn stairs_check_overhead_space_and_do_not_lift_airborne_players() {
        let obstacle =
            |height| Aabb::from_min_max(Vec3::new(-1., 0., -3.), Vec3::new(1., height, -1.));
        let mut world = CollisionWorld {
            boxes: vec![obstacle(0.1875)],
            ..Default::default()
        };
        let climb = run(grounded(), forward(), &world, 24);
        assert!(climb.on_ground && climb.position.z < -1.);
        assert_eq!(climb.position.y, 0.1875);
        let falling = PlayerState {
            position: Vec3::new(0., 0.06, -0.649),
            ..Default::default()
        };
        let next = tick(falling, forward(), &world);
        assert!(next.position.y < falling.position.y);
        world.boxes.push(Aabb::from_min_max(
            Vec3::new(-1., 1.9, -2.),
            Vec3::new(1., 2., 0.),
        ));
        let blocked = run(grounded(), forward(), &world, 24);
        assert_near(blocked.position.z, -0.65, 0.001);
        assert_eq!(blocked.position.y, 0.);
        world.boxes = vec![obstacle(0.21)];
        assert_eq!(
            run(grounded(), forward(), &world, 24).position,
            blocked.position
        );
    }

    #[test]
    fn land_on_box_and_walk_off() {
        let platform =
            Aabb::from_center_half_extents(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.5, 1.0));
        let world = CollisionWorld {
            boxes: vec![platform],
            ..CollisionWorld::default()
        };
        let start = PlayerState {
            position: Vec3::Y * 3.0,
            ..PlayerState::default()
        };
        let on_box = run(start, MoveInput::default(), &world, 60);
        assert!(on_box.on_ground);
        assert_eq!(on_box.position.y, platform.max.y);

        let mut state = on_box;
        for _ in 0..60 {
            state = tick(state, forward(), &world);
            if !state.on_ground {
                break;
            }
        }
        assert!(!state.on_ground);
        assert!(state.position.y < on_box.position.y);
        assert!(state.position.z <= platform.min.z - TUNING.radius);
        state = run(state, forward(), &world, 60);
        assert!(state.on_ground);
        assert_eq!(state.position.y, world.floor_y);
    }

    #[test]
    fn crouch_clearance_eye_height_and_airborne_posture() {
        let ceiling = Aabb::from_min_max(Vec3::new(-2.0, 1.4, -2.0), Vec3::new(2.0, 1.5, 2.0));
        let world = CollisionWorld {
            boxes: vec![ceiling],
            ..CollisionWorld::default()
        };
        let crouch = MoveInput {
            crouch: true,
            ..MoveInput::default()
        };
        // 目の高さが下がりきってから梁の下に入り、立てない状態を調べる。
        let settled = run(grounded(), crouch, &CollisionWorld::default(), 6);
        let low = tick(settled, crouch, &world);
        let blocked = tick(low, MoveInput::default(), &world);
        assert!(blocked.crouching);
        assert_eq!(blocked.position, low.position);
        assert_eq!(
            player_aabb(&blocked, &TUNING).max.y,
            TUNING.crouching_height
        );
        assert_eq!(eye_height(&blocked, &TUNING), TUNING.crouching_eye_height);
        let clear = run(blocked, forward(), &world, 120);
        assert!(!clear.crouching);
        assert_eq!(eye_height(&clear, &TUNING), TUNING.standing_eye_height);

        let airborne = PlayerState {
            position: Vec3::Y * 4.0,
            ..PlayerState::default()
        };
        let low = tick(airborne, crouch, &world);
        let tall = tick(airborne, MoveInput::default(), &world);
        assert!(low.crouching && !low.on_ground);
        assert_eq!(low.position, tall.position);
        assert_eq!(
            player_aabb(&low, &TUNING).min,
            player_aabb(&tall, &TUNING).min
        );
    }

    #[test]
    fn eye_height_moves_at_a_fixed_speed_and_stops_at_each_target() {
        let world = CollisionWorld::default();
        let mut state = grounded();
        assert_eq!(state.eye_height, TUNING.standing_eye_height);
        for (crouch, direction) in [(true, -1.0), (false, 1.0)] {
            let input = MoveInput {
                crouch,
                ..MoveInput::default()
            };
            for _ in 0..5 {
                let previous = state.eye_height;
                state = tick(state, input, &world);
                assert!(state.eye_height > TUNING.crouching_eye_height);
                assert!(state.eye_height < TUNING.standing_eye_height);
                assert_near(
                    state.eye_height - previous,
                    direction * TUNING.eye_height_speed * DT,
                    1e-6,
                );
            }
            let target = target_eye_height(crouch, &TUNING);
            state = tick(state, input, &world);
            assert_eq!(state.eye_height, target);
            assert_eq!(tick(state, input, &world).eye_height, target);
        }
    }

    #[test]
    fn invalid_eye_height_is_replaced_with_the_posture_target() {
        let world = CollisionWorld::default();
        for crouch in [false, true] {
            let input = MoveInput {
                crouch,
                ..MoveInput::default()
            };
            for eye_height in [f32::NAN, f32::INFINITY, 0.0, 2.0] {
                let state = PlayerState {
                    eye_height,
                    ..grounded()
                };
                assert_eq!(
                    tick(state, input, &world).eye_height,
                    target_eye_height(crouch, &TUNING)
                );
            }
        }
    }

    #[test]
    fn ceiling_stops_jump() {
        let ceiling = Aabb::from_min_max(Vec3::new(-2.0, 2.0, -2.0), Vec3::new(2.0, 2.1, 2.0));
        let world = CollisionWorld {
            boxes: vec![ceiling],
            ..CollisionWorld::default()
        };
        let mut state = tick(
            grounded(),
            MoveInput {
                jump: true,
                ..MoveInput::default()
            },
            &world,
        );
        for _ in 0..10 {
            if state.velocity.y == 0.0 {
                break;
            }
            state = tick(state, MoveInput::default(), &world);
        }
        assert!(!state.on_ground);
        assert_eq!(state.velocity.y, 0.0);
        assert_eq!(state.position.y, ceiling.min.y - TUNING.standing_height);
    }

    #[test]
    fn replay_matches_bit_for_bit() {
        let world = CollisionWorld {
            boxes: vec![Aabb::from_center_half_extents(
                Vec3::new(-4.0, 1.0, -4.0),
                Vec3::ONE,
            )],
            ..CollisionWorld::default()
        };
        let mut first = grounded();
        let mut second = grounded();
        for frame in 0..300 {
            let input = MoveInput {
                forward: 1.0,
                right: if frame % 25 < 12 { -0.5 } else { 1.0 },
                jump: frame % 43 == 0,
                sprint: frame % 30 < 20,
                crouch: frame % 40 < 20,
                prone: frame % 170 > 138,
                yaw: frame as f32 * 0.09,
                pitch: 0.2,
            };
            first = tick(first, input, &world);
            second = tick(second, input, &world);
            assert_eq!(
                first.position.to_array().map(f32::to_bits),
                second.position.to_array().map(f32::to_bits)
            );
            assert_eq!(
                first.velocity.to_array().map(f32::to_bits),
                second.velocity.to_array().map(f32::to_bits)
            );
            assert_eq!(first.on_ground, second.on_ground);
            assert_eq!(first.crouching, second.crouching);
            assert_eq!(first.eye_height.to_bits(), second.eye_height.to_bits());
        }
    }

    #[test]
    fn invalid_input_and_time_step() {
        let world = CollisionWorld::default();
        let start = grounded();
        let invalid = MoveInput {
            forward: f32::NAN,
            right: f32::INFINITY,
            yaw: f32::NEG_INFINITY,
            pitch: f32::NAN,
            ..MoveInput::default()
        };
        assert_eq!(tick(start, invalid, &world), start);
        let sanitized = MoveInput {
            forward: 8.0,
            yaw: f32::NAN,
            ..invalid
        };
        assert_eq!(
            tick(start, sanitized, &world),
            tick(start, forward(), &world)
        );

        let moving = tick(start, forward(), &world);
        for dt in [0.0, -DT, f32::NAN, f32::INFINITY] {
            assert_eq!(step(&moving, &invalid, dt, &world, &TUNING), moving);
        }
        let corrupt = PlayerState {
            position: Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
            velocity: Vec3::new(f32::INFINITY, f32::NAN, f32::NEG_INFINITY),
            ..start
        };
        assert_eq!(tick(corrupt, invalid, &world), start);
    }

    #[test]
    fn trigonometry_matches_std() {
        let check = |yaw: f32| {
            let (sin, cos) = sin_cos(yaw);
            assert_near(sin, yaw.sin(), 1e-4);
            assert_near(cos, yaw.cos(), 1e-4);
        };
        for index in -20_000..=20_000 {
            check(index as f32 * (10.0 * std::f32::consts::PI / 20_000.0));
        }
        for yaw in [1e10, -1e20, 1e30, f32::MAX, f32::MIN] {
            check(yaw);
        }
    }
}
