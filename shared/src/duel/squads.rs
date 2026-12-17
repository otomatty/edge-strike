//! 同じ場所で同時に発砲する場合も、席順で勝敗が変わらないことを確認する。
use super::*;
use std::f32::consts::PI;

fn practice(positions: [(f32, f32); 4]) -> Duel {
    let spawns = positions.map(|(x, z)| Spawn {
        position: Vec3::new(x, 0., z),
        yaw: if z >= 0. { 0. } else { PI },
    });
    Duel::start(
        spawns,
        true,
        &CollisionWorld::default(),
        &MoveTuning::DEFAULT,
    )
}

fn fire(game: &mut Duel, held: [bool; 4]) -> Events<4> {
    let inputs = std::array::from_fn(|i| Input {
        movement: MoveInput {
            yaw: game.spawns[i].yaw,
            ..Default::default()
        },
        weapon: WeaponInput {
            trigger_held: held[i],
            ..Default::default()
        },
        ..Default::default()
    });
    game.tick(inputs, &CollisionWorld::default(), &MoveTuning::DEFAULT)
}

#[test]
fn every_viewer_sees_its_own_team_in_the_even_slots() {
    let game = practice([(0., 5.), (1., -5.), (2., 5.), (3., -5.)]);
    assert_eq!([0, 1, 2, 3].map(team), [0, 1, 0, 1]);
    for (seat, viewer) in game.fighters().iter().enumerate() {
        let view = game.local_view(seat, viewer.body);
        for (local, fighter) in view.fighters().iter().enumerate() {
            let source = relative_seat(seat, local);
            assert_eq!(relative_seat(seat, source), local);
            assert_eq!(fighter.body.position, game.fighters()[source].body.position);
            assert_eq!(team(local) == 0, team(source) == team(seat));
        }
    }
}

#[test]
fn nearest_enemy_takes_damage_even_with_an_ally_in_front() {
    let mut game = practice([(0., 5.), (0., -6.), (0., 3.), (0., -3.)]);
    let event = fire(&mut game, [true, false, false, false]);
    assert_eq!(event.attacker, [None, None, None, Some(0)]);
    for player in &game.fighters[..3] {
        assert_eq!(player.health, MAX_HEALTH);
    }
    assert!(game.fighters[3].health < MAX_HEALTH);
}

#[test]
fn shared_kill_counts_once_and_respawn_keeps_the_score() {
    let mut game = practice([(0., 5.), (0., -5.), (0., 3.), (4., -5.)]);
    game.fighters[1].health = 1;
    let event = fire(&mut game, [true, false, true, false]);
    assert_eq!(event.defeated, [false, true, false, false]);
    assert_eq!(game.fighters.each_ref().map(|f| f.score), [1, 0, 1, 0]);
    assert!(!game.fighters[1].alive());
    game.fighters[0].health = 1;
    game.fighters[3].body.position.x = 0.;
    fire(&mut game, [false, false, false, true]);
    // 手前の味方だけが被弾する。
    assert!(game.fighters[0].alive());
    assert!(game.fighters[2].health < MAX_HEALTH);
    for _ in 0..RESPAWN_TICKS {
        fire(&mut game, [false; 4]);
    }
    assert!(game.fighters[1].alive());
    assert!(game.fighters[1].shield_ticks > 0);
    let event = fire(&mut game, [true, false, false, false]);
    assert_ne!(event.attacker[1], Some(0));
    assert_eq!(game.fighters[1].health, MAX_HEALTH);
}

#[test]
fn two_simultaneous_trades_award_both_teams_and_cap_the_final_score() {
    for (before, expected) in [(0, 2), (SCORE_LIMIT - 1, SCORE_LIMIT)] {
        let mut game = practice([(0., 5.), (0., -5.), (2., 3.), (2., -3.)]);
        for fighter in &mut game.fighters {
            fighter.health = 1;
            fighter.score = before;
        }
        let event = fire(&mut game, [true; 4]);
        assert_eq!(event.attacker, [Some(1), Some(0), Some(3), Some(2)]);
        assert_eq!(event.defeated, [true; 4]);
        assert_eq!(game.fighters.each_ref().map(|f| f.score), [expected; 4]);
        if expected == SCORE_LIMIT {
            assert_eq!(game.outcome(), Some(Outcome::Draw));
        } else {
            for _ in 0..RESPAWN_TICKS {
                fire(&mut game, [false; 4]);
            }
            assert!(
                game.fighters
                    .iter()
                    .all(|f| f.alive() && f.score == expected && f.shield_ticks > 0)
            );
        }
    }
}
