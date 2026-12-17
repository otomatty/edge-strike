use super::*;
use crate::movement::{player_aabb, step};

const T: MoveTuning = MoveTuning::DEFAULT;
fn advance(s: PlayerState, m: MoveInput, w: &CollisionWorld) -> PlayerState {
    step(&s, &m, 1. / 60., w, &T)
}

fn ground() -> PlayerState {
    PlayerState {
        on_ground: true,
        ..Default::default()
    }
}
fn wall(height: f32) -> Aabb {
    Aabb::from_min_max(Vec3::new(-1., 0., -1.65), Vec3::new(1., height, -0.48))
}

#[test]
fn crawl_cannot_jump_or_stand_up_inside_a_low_opening() {
    let mut s = ground();
    let low = MoveInput {
        prone: true,
        jump: true,
        sprint: true,
        crouch: true,
        forward: 1.,
        ..Default::default()
    };
    let mut world = CollisionWorld::default();
    for _ in 0..30 {
        s = advance(s, low, &world);
        assert!(s.on_ground && s.prone && !s.vaulting && !s.crouching);
        assert!(player_aabb(&s, &T).max.y > s.eye_height);
    }
    assert_eq!(s.eye_height, PRONE_EYE);
    assert_eq!(player_aabb(&s, &T).max.y, PRONE_HEIGHT);
    assert!((s.velocity.z + 1.15).abs() < 0.001);
    world.boxes.push(Aabb::from_min_max(
        Vec3::splat(-2.).with_y(0.72),
        Vec3::splat(2.),
    ));
    s = advance(s, MoveInput::default(), &world);
    assert!(s.prone);
    world.boxes[0].min.y = 1.35;
    s = advance(s, MoveInput::default(), &world);
    assert!(!s.prone && s.crouching);
    world.boxes.clear();
    for _ in 0..20 {
        s = advance(s, MoveInput::default(), &world);
    }
    assert!(!s.crouching && !s.prone);
    assert_eq!(s.eye_height, T.standing_eye_height);
}

#[test]
fn a_sprint_jump_clears_the_ledge_without_skipping_a_collision() {
    let world = CollisionWorld {
        boxes: vec![wall(1.26)],
        ..Default::default()
    };
    let mut s = ground();
    for tick in 0..70 {
        s = advance(
            s,
            MoveInput {
                jump: tick == 0,
                sprint: true,
                forward: 1.,
                ..Default::default()
            },
            &world,
        );
        if tick == 0 {
            assert!(s.vaulting && !s.on_ground);
        }
        if s.position.z > -2. && s.position.z < -0.13 {
            assert!(s.position.y >= 1.26 || s.position.z >= -0.13001);
        }
        if s.on_ground && s.position.y == 1.26 {
            assert!(!s.vaulting);
            return;
        }
    }
    panic!("障害物の上に着地しなかった");
}

#[test]
fn vault_needs_standing_space_a_reachable_surface_and_a_fresh_grounded_press() {
    let jump = MoveInput {
        jump: true,
        sprint: true,
        forward: 1.,
        ..Default::default()
    };
    let ceiling = Aabb::from_min_max(Vec3::new(-2., 2.6, -2.), Vec3::new(2., 3.4, 0.25));
    for boxes in [
        vec![wall(1.42)],
        vec![wall(1.24), ceiling],
        vec![],
        vec![wall(0.14)],
    ] {
        let world = CollisionWorld {
            boxes,
            ..Default::default()
        };
        assert!(!advance(ground(), jump, &world).vaulting);
    }
    let world = CollisionWorld {
        boxes: vec![wall(1.28)],
        ..Default::default()
    };
    for m in [
        MoveInput {
            jump: false,
            ..jump
        },
        MoveInput {
            sprint: false,
            ..jump
        },
        MoveInput {
            forward: -1.,
            ..jump
        },
        MoveInput {
            crouch: true,
            ..jump
        },
    ] {
        assert!(!advance(ground(), m, &world).vaulting);
    }
    let mid = PlayerState {
        position: Vec3::Y * 0.3,
        on_ground: false,
        ..ground()
    };
    assert!(advance(mid, jump, &world).velocity.y < 0.);
}

#[test]
fn every_district_has_a_vaultable_object_outside_the_stairs() {
    for arena in crate::duel::Arena::ALL {
        let w = arena.site().collision();
        let mut passes = 0;
        for b in &w.boxes {
            if !(0.50..=1.32).contains(&b.max.y)
                || b.min.y > 0.02
                || b.max.x - b.min.x < 0.55
                || b.max.z - b.min.z < 0.55
            {
                continue;
            }
            let center = (b.min + b.max) * 0.5;
            let at = Vec3::new(center.x, 0., b.max.z + 0.46);
            if blocked(at, T.bounds(false), &w) {
                continue;
            }
            let mut s = PlayerState {
                position: at,
                ..ground()
            };
            let mut m = MoveInput {
                jump: true,
                sprint: true,
                forward: 1.,
                ..Default::default()
            };
            s = advance(s, m, &w);
            if !s.vaulting {
                continue;
            }
            m.jump = false;
            for _ in 0..62 {
                s = advance(s, m, &w);
                if s.on_ground {
                    if s.position.y >= b.max.y && s.position.z <= b.max.z + T.radius {
                        passes += 1;
                    }
                    break;
                }
            }
        }
        assert!(passes > 0, "{arena:?}で乗り越えられる箱がない");
    }
}

#[test]
fn diagonal_approach_lands_on_either_face_but_cannot_cut_a_corner() {
    let mut ledge = wall(1.26);
    ledge.min.x = -12.;
    ledge.max.x = 12.;
    let world = CollisionWorld {
        boxes: vec![ledge],
        ..Default::default()
    };
    for (yaw, right) in [
        (std::f32::consts::FRAC_PI_3, 0.),
        (-std::f32::consts::FRAC_PI_3, 0.),
        (0., 1.),
    ] {
        let mut s = ground();
        let mut jump = MoveInput {
            jump: true,
            sprint: true,
            forward: 1.,
            yaw,
            right,
            ..Default::default()
        };
        s = advance(s, jump, &world);
        assert!(s.vaulting);
        jump.jump = false;
        for _ in 0..65 {
            s = advance(s, jump, &world);
            if s.on_ground {
                break;
            }
        }
        assert!(s.on_ground && s.position.y == 1.26, "{s:?}");
    }
    let jump = MoveInput {
        jump: true,
        sprint: true,
        forward: 1.,
        yaw: std::f32::consts::FRAC_PI_3,
        ..Default::default()
    };
    let mut corner = ledge;
    corner.min.x = -0.35;
    // 左肩だけが引っ掛かり、足元は壁の上に乗らない。
    for boxes in [
        vec![corner],
        vec![
            ledge,
            Aabb::from_min_max(Vec3::new(-1.5, 2.36, -1.), Vec3::new(-0.53, 3.6, -0.19)),
        ],
    ] {
        let w = CollisionWorld {
            boxes,
            ..Default::default()
        };
        assert!(!advance(ground(), jump, &w).vaulting);
    }
}
