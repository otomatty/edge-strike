//! 姿勢と乗り越えの可否。可視メッシュに頼らず衝突用の箱だけで決める。
use super::{
    Aabb, CollisionWorld, MoveInput, MoveTuning, PlayerState, direction, finite_or, sweep_axis,
};
use glam::Vec3;

pub const PRONE_EYE: f32 = 0.43;
pub const PRONE_HEIGHT: f32 = 0.61;

pub(super) fn bounds(crouching: bool, prone: bool, eye: f32, tuning: &MoveTuning) -> Aabb {
    let mut body = tuning.bounds(crouching || prone);
    if prone {
        // 下げている途中で目だけが低い天井に入らないようにする。
        body.max.y = PRONE_HEIGHT.max(eye + 0.14);
    }
    body
}

fn blocked(at: Vec3, body: Aabb, world: &CollisionWorld) -> bool {
    world.boxes.iter().filter(|b| b.is_valid()).any(|b| {
        let obstacle = b.expanded_by(body);
        (0..3).all(|axis| obstacle.overlaps_axis(at, axis))
    })
}

pub(super) fn posture(
    state: &PlayerState,
    input: &MoveInput,
    at: Vec3,
    world: &CollisionWorld,
    tuning: &MoveTuning,
) -> (bool, bool) {
    if input.prone && (state.on_ground || state.prone) {
        return (false, true);
    }
    let crouch = input.crouch
        || ((state.crouching || state.prone) && blocked(at, tuning.bounds(false), world));
    if crouch && state.prone && blocked(at, tuning.bounds(true), world) {
        return (false, true);
    }
    (crouch, false)
}

/// 水平な半直線が箱の内側を通る区間の始点。面から離れる場合と辺をかすめる場合を除く。
fn entry(at: Vec3, dir: Vec3, b: Aabb) -> Option<f32> {
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for axis in [0, 2] {
        if dir[axis] == 0. {
            if !b.overlaps_axis(at, axis) {
                return None;
            }
            continue;
        }
        let a = (b.min[axis] - at[axis]) / dir[axis];
        let z = (b.max[axis] - at[axis]) / dir[axis];
        near = near.max(a.min(z));
        far = far.min(a.max(z));
    }
    (near < far).then_some(near)
}

/// 進行方向で最初に当たる低い縁を探し、上とその先に立てるときだけ跳躍を補う。
/// 実際の位置は通常の重力と各軸の衝突判定で進める。
pub(super) fn ledge(
    at: Vec3,
    input: &MoveInput,
    body: Aabb,
    world: &CollisionWorld,
) -> Option<f32> {
    let forward = finite_or(input.forward, 0.).clamp(0., 1.);
    let right = finite_or(input.right, 0.).clamp(-1., 1.);
    let dir = direction(input, forward, right);
    let length = (dir.x * dir.x + dir.z * dir.z).sqrt();
    if length == 0. {
        return None;
    }
    let dir = dir / length;
    let first = |start: Vec3, distance: f32| {
        world
            .boxes
            .iter()
            .filter(|b| b.is_valid())
            .filter_map(|&b| {
                let hull = b.expanded_by(body);
                if !hull.overlaps_axis(start, 1) {
                    return None;
                }
                let d = entry(start, dir, hull)?;
                (d <= distance).then_some((d, b))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (_, ledge) = first(at, 0.48)?;
    // 身体の端が触れる位置と、足の中心を置ける位置は斜めからだと離れる。
    let distance = entry(at, dir, ledge)? + 0.01;
    let beyond = at + dir * distance;
    if distance > 1.5 || !ledge.overlaps_axis(beyond, 0) || !ledge.overlaps_axis(beyond, 2) {
        return None;
    }
    let top = ledge.max.y;
    let height = top - at.y;
    if !(0.48..=1.32).contains(&height) {
        return None;
    }
    let high = top + 0.18;
    if sweep_axis(at, high, 1, true, body, world).1
        || first(at.with_y(high), distance).is_some()
        || blocked(beyond.with_y(top), body, world)
    {
        return None;
    }
    Some(height)
}

#[cfg(test)]
mod tests;
