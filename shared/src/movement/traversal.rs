//! 姿勢と乗り越えの可否。可視メッシュに頼らず衝突用の箱だけで決める。
use super::{
    Aabb, CollisionWorld, MoveInput, MoveTuning, PlayerState, finite_or, sin_cos, sweep_axis,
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

/// 正面で最初に当たる低い縁を探し、上とその先に立てるときだけ跳躍を補う。
/// 実際の位置は通常の重力と各軸の衝突判定で進める。
pub(super) fn ledge(at: Vec3, yaw: f32, body: Aabb, world: &CollisionWorld) -> Option<f32> {
    let (sin, cos) = sin_cos(finite_or(yaw, 0.));
    let (axis, sign) = if sin.abs() > cos.abs() {
        (0, -sin)
    } else {
        (2, -cos)
    };
    let forward = sign.signum();
    let (face, hit) = sweep_axis(at, at[axis] + forward * 0.48, axis, sign > 0., body, world);
    if !hit {
        return None;
    }
    let mut beyond = at;
    beyond[axis] = face + forward * 0.36;
    let mut top = at.y;
    for b in &world.boxes {
        if b.is_valid()
            && b.min.y < at.y + body.max.y
            && b.max.y > top
            && b.overlaps_axis(beyond, axis)
            && b.overlaps_axis(beyond, 2 - axis)
        {
            top = b.max.y;
        }
    }
    let height = top - at.y;
    if !(0.48..=1.32).contains(&height) {
        return None;
    }
    let high = top + 0.18;
    if sweep_axis(at, high, 1, true, body, world).1
        || sweep_axis(at.with_y(high), beyond[axis], axis, sign > 0., body, world).1
        || blocked(beyond.with_y(top), body, world)
    {
        return None;
    }
    Some(height)
}

#[cfg(test)]
mod tests;
