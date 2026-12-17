//! 対戦地区の移動と見通しを、ゲームと同じ体格・歩行速度で検査する。
use super::*;
use crate::{
    duel::{TICKS_PER_SECOND, clear_path},
    movement::{MoveInput, MoveTuning, PlayerState, player_aabb, step},
};

const TUNING: MoveTuning = MoveTuning::DEFAULT;

fn stand(world: &CollisionWorld, point: Vec3) -> PlayerState {
    let state = PlayerState {
        position: point,
        on_ground: true,
        ..Default::default()
    };
    let body = player_aabb(&state, &TUNING);
    for b in &world.boxes {
        assert!(
            !body.min.cmplt(b.max).all() || !body.max.cmpgt(b.min).all(),
            "{point} / {b:?}"
        );
    }
    let still = step(
        &state,
        &MoveInput::default(),
        1. / TICKS_PER_SECOND as f32,
        world,
        &TUNING,
    );
    assert!(
        still.on_ground && still.position == point,
        "足場のない地点 {point}"
    );
    state
}

fn visible(world: &CollisionWorld, from: Vec3, to: Vec3) -> bool {
    let eye = Vec3::Y * TUNING.standing_eye_height;
    clear_path(from + eye, to + eye, world) && clear_path(from + eye, to + eye * 0.72, world)
}

/// ジャンプや途中の座標変更をせずに歩き、最も高かった足場と終点を確かめる。
fn walk(world: &CollisionWorld, from: Vec3, to: Vec3, height: f32) {
    let mut state = stand(world, from);
    stand(world, to);
    let dir = (to - from).with_y(0.).normalize();
    let input = MoveInput {
        right: dir.x,
        forward: -dir.z,
        ..Default::default()
    };
    let mut peak = from.y;
    for _ in 0..30 * TICKS_PER_SECOND {
        state = step(&state, &input, 1. / TICKS_PER_SECOND as f32, world, &TUNING);
        assert!(
            state.on_ground,
            "段を外れた {from} → {to} @ {}",
            state.position
        );
        peak = peak.max(state.position.y);
        if state.position.distance(to) < 0.09 {
            assert_eq!(peak, height, "{from} → {to}");
            return;
        }
    }
    panic!("{from} → {to} の途中で停止 {:?}", state.position);
}

#[test]
fn long_aisles_have_walkable_width_and_uninterrupted_views() {
    for (arena, x, half) in [
        (Arena::Basin, 20., 25.),
        (Arena::Market, 20., 40.),
        (Arena::Grove, 30.4, 42.),
        (Arena::Plant, 25., 52.),
    ] {
        let world = arena.site().collision();
        for side in [-1., 1.] {
            for offset in [-0.5, 0., 0.5] {
                let a = Vec3::new(side * x + offset, 0., half);
                let b = a.with_z(-half);
                assert!(
                    visible(&world, a, b) && visible(&world, b, a),
                    "{arena:?} {a}"
                );
                walk(&world, a, b, 0.);
                walk(&world, b, a, 0.);
            }
        }
    }
}

#[test]
fn close_corners_break_sight_until_a_player_walks_out() {
    // 同じ区画の二人。衝立の裏から数歩横に動くと、相手が見える。
    for (arena, a, b, c) in [
        (Arena::Basin, [4.7, 0.1], [4.7, 2.95], [2.2, 2.95]),
        (Arena::Market, [-5.9, 5.3], [-5.9, 9.3], [-2., 9.3]),
        (Arena::Grove, [6.65, 13.45], [6.65, 17.], [3., 17.]),
        (Arena::Plant, [1.2, 3.35], [3.45, 3.35], [3.45, 0.]),
    ] {
        let world = arena.site().collision();
        for side in [-1., 1.] {
            let [a, b, c] = [a, b, c].map(|[x, z]| Vec3::new(x * side, 0., z * side));
            stand(&world, a);
            let eye = Vec3::Y * TUNING.standing_eye_height;
            assert!(!clear_path(a + eye, b + eye, &world), "{arena:?}");
            walk(&world, b, c, 0.);
            assert!(
                a.distance(c) <= 8. && visible(&world, a, c) && visible(&world, c, a),
                "{arena:?}"
            );
        }
    }
}

#[test]
fn stairs_connect_both_ends_and_offer_views_across_levels() {
    for (arena, start, end, high, low) in [
        (
            Arena::Basin,
            [14.7, 14.],
            [14.7, -14.],
            [13.5, 1.8, 2.2],
            [3.2, 4.5],
        ),
        (
            Arena::Market,
            [-18.5, 28.],
            [18.5, 28.],
            [0., 3., 28.],
            [0., 8.],
        ),
        (
            Arena::Grove,
            [15.75, 23.5],
            [15.75, -23.5],
            [15.75, 3.75, 0.],
            [6., 1.],
        ),
        (
            Arena::Plant,
            [-25., 0.],
            [25., 0.],
            [0., 3.375, 1.6],
            [1., 8.],
        ),
    ] {
        let world = arena.site().collision();
        for side in [-1., 1.] {
            let [a, b, ground] = [start, end, low].map(|[x, z]| Vec3::new(x * side, 0., z * side));
            let top = Vec3::new(high[0] * side, high[1], high[2] * side);
            walk(&world, a, b, top.y);
            walk(&world, b, a, top.y);
            stand(&world, top);
            stand(&world, ground);
            assert!(
                visible(&world, top, ground) && visible(&world, ground, top),
                "{arena:?}"
            );
        }
    }
}

#[test]
fn footbridges_have_clear_passages_underneath_and_connected_landings() {
    for side in [-1., 1.] {
        let plant = Arena::Plant.site().collision();
        let bottom = Vec3::new(6. * side, 0., 16.2 * side);
        let top = Vec3::new(6. * side, 3.375, 1.4 * side);
        walk(&plant, bottom, top, top.y);
        walk(&plant, top, bottom, top.y);
        for (arena, a, b) in [
            (Arena::Market, [0., 24.], [0., 31.]),
            (Arena::Grove, [10., 6.5], [22.5, 6.5]),
            (Arena::Plant, [0., 7.], [0., -7.]),
        ] {
            let world = arena.site().collision();
            let [a, b] = [a, b].map(|[x, z]| Vec3::new(x * side, 0., z * side));
            walk(&world, a, b, 0.);
            walk(&world, b, a, 0.);
        }
    }
}
