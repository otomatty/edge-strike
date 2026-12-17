use super::*;
use edge_shared::{duel::Outcome, movement::MoveInput, weapon::WeaponInput};

fn joined() -> Match {
    let mut game = Match::new(0, Arena::Basin, false);
    for id in [PlayerId(0), PlayerId(1)] {
        game.join(id, 0);
    }
    game
}

#[test]
fn every_room_uses_the_same_site_for_play_and_replication() {
    for arena in Arena::ALL {
        let game = Match::new(0, arena, false);
        let site = arena.site();
        assert_eq!(game.world, site.collision());
        let mut packet = Vec::new();
        game.state.encode(&mut packet);
        let restored = State::decode(&packet).unwrap();
        assert_eq!(arena, restored.arena);
        for (fighter, start) in restored.game.fighters().iter().zip(site.spawns) {
            assert_eq!(fighter.body.position, start.position);
        }
    }
}

fn frame(input: Input) -> Command {
    let mut cmd = Command::default();
    cmd.sample(input);
    cmd
}

#[test]
fn waits_for_both_and_leavers_cannot_be_replaced_in_play() {
    let mut game = joined();
    assert!(game.receive(PlayerId(0), frame(Input::default()), 100));
    let state = game.advance(2, 2000).unwrap();
    assert_eq!(state.phase, Phase::Waiting);
    assert_eq!(state.game.seconds(), TIME_LIMIT);
    game.leave(PlayerId(0), 2001);
    assert_eq!(game.state.ack[0], 0);
    game.join(PlayerId(0), 2002);
    game.receive(PlayerId(1), frame(Input::default()), 2002);
    assert_eq!(game.advance(4, 2003).unwrap().phase, Phase::Waiting);
    game.receive(PlayerId(0), frame(Input::default()), 2004);
    assert_eq!(game.advance(5, 2004).unwrap().phase, Phase::Playing);
    game.leave(PlayerId(1), 2010);
    assert_eq!(game.advance(6, 2011).unwrap().phase, Phase::Abandoned);
    assert!(!game.waiting());
    assert!(game.advance(7, 2010 + FINAL_MS).is_none());
}

#[test]
fn extra_inputs_cannot_advance_the_clock_or_replace_a_newer_command() {
    let mut game = joined();
    game.receive(PlayerId(1), frame(Input::default()), 0);
    let first = frame(Input {
        movement: MoveInput {
            forward: 1.,
            ..Default::default()
        },
        ..Default::default()
    });
    for seq in 1..=500 {
        let mut latest = first;
        latest.seq = seq;
        assert!(game.receive(PlayerId(0), latest, 0));
    }
    assert!(!game.receive(PlayerId(0), first, 0));
    assert_eq!(game.advance(1, 0).unwrap().ack[0], 500);
    let position = game.state.game.fighters()[0].body.position;
    let start = Arena::Basin.site().spawns[0].position.z;
    assert!(position.z < start && position.z > start - 0.1);
    for tick in 2..=50 {
        game.advance(tick, 1);
    }
    assert_eq!(game.state.game.fighters()[0].body.position, position);
    assert_eq!(game.steps, 1);
    assert_eq!(game.controls[0].take(STOP_INPUT_MS).movement.forward, 0.);
    assert_eq!(
        game.advance(51, DISCONNECT_MS).unwrap().phase,
        Phase::Abandoned
    );
}

#[test]
fn movement_score_respawn_and_final_result_are_authoritative() {
    let mut game = joined();
    let mut commands = [Command::default(); 2];
    for step in 0..TIME_LIMIT * TICKS_PER_SECOND {
        let now = (u64::from(step) * 1000).div_ceil(60);
        for (slot, command) in commands.iter_mut().enumerate() {
            let input = Input {
                loadout: Default::default(),
                movement: MoveInput {
                    yaw: if slot == 0 { 0.0 } else { std::f32::consts::PI },
                    right: if step < 35 {
                        if slot == 0 { 1.0 } else { -1.0 }
                    } else {
                        0.0
                    },
                    ..Default::default()
                },
                weapon: WeaponInput {
                    trigger_held: slot == 0 && (60..73).contains(&step),
                    ..Default::default()
                },
            };
            command.sample(input);
            assert!(game.receive(PlayerId(slot as u16), *command, now));
        }
        let state = game.advance(step + 1, now).unwrap();
        if step == 80 {
            assert_eq!(state.cues[0].fired, 3);
            assert_eq!(state.cues[0].hit, 3);
            assert_eq!(state.cues[1].defeated, 1);
            assert!(!state.game.fighters()[1].alive());
        }
        if step == 260 {
            assert!(state.game.fighters()[1].alive());
            assert_eq!(state.cues[1].respawned, 1);
            assert!(state.game.fighters()[1].shield_ticks > 0);
        }
    }
    assert_eq!(game.state.game.outcome(), Some(Outcome::First));
    game.leave(PlayerId(0), 60_000);
    let repeated = game.advance(3601, 60_020).unwrap();
    assert_eq!(repeated.phase, Phase::Playing);
    assert_eq!(repeated.game.outcome(), Some(Outcome::First));
    assert!(game.advance(3900, 63_100).is_none());
}

#[test]
fn ping_does_not_start_the_match_or_extend_movement() {
    let mut game = joined();
    for id in [PlayerId(0), PlayerId(1)] {
        game.ping(id, 4000);
    }
    assert_eq!(game.advance(1, 5500).unwrap().phase, Phase::Waiting);
    let pressed = frame(Input {
        loadout: Default::default(),
        movement: MoveInput {
            forward: 1.0,
            ..Default::default()
        },
        weapon: WeaponInput {
            trigger_held: true,
            ..Default::default()
        },
    });
    for id in [PlayerId(0), PlayerId(1)] {
        game.receive(id, pressed, 5501);
    }
    assert_eq!(game.advance(2, 5501).unwrap().phase, Phase::Playing);
    for id in [PlayerId(0), PlayerId(1)] {
        game.ping(id, 8000);
    }
    let input = game.controls[0].take(8001);
    assert_eq!(input.movement.forward, 0.);
    assert!(!input.weapon.trigger_held);
    assert_eq!(game.advance(3, 10_600).unwrap().phase, Phase::Playing);
    assert_eq!(game.advance(4, 13_000).unwrap().phase, Phase::Abandoned);
}

#[test]
fn first_press_is_applied_once_for_both_seats_regardless_of_arrival_order() {
    for first in [0, 1] {
        let mut game = joined();
        let command = frame(Input {
            weapon: WeaponInput {
                trigger_pressed: true,
                ..Default::default()
            },
            ..Default::default()
        });
        game.receive(PlayerId(first), command, 10);
        let waiting = game.advance(1, 20).unwrap();
        assert_eq!(waiting.phase, Phase::Waiting);
        assert_eq!(waiting.ack, [0; 4]);
        game.receive(PlayerId(1 - first), command, 30);
        for (tick, now) in [(2, 30), (3, 50)] {
            let state = game.advance(tick, now).unwrap();
            assert_eq!(state.ack, [1, 1, 0, 0]);
            assert_eq!(state.cues.map(|cue| cue.fired), [1, 1, 0, 0]);
        }
    }
}

#[test]
fn squad_needs_four_fresh_seats_and_abandons_on_disconnect_in_play() {
    let mut game = Match::new(0, Arena::Plant, true);
    for id in 0..3 {
        game.join(PlayerId(id), 0);
        assert!(game.receive(PlayerId(id), frame(Input::default()), 0));
    }
    let state = game.advance(1, 3200).unwrap();
    assert_eq!(state.phase, Phase::Waiting);
    assert_eq!(state.game.seconds(), TIME_LIMIT);
    assert_eq!(state.joined, 7);
    game.leave(PlayerId(2), 3300);
    game.join(PlayerId(3), 3300);
    game.receive(PlayerId(3), frame(Input::default()), 3300);
    assert_eq!(game.advance(2, 3310).unwrap().joined, 0b1011);
    game.join(PlayerId(2), 3320);
    assert_eq!(game.advance(3, 3330).unwrap().phase, Phase::Waiting);
    assert!(game.receive(PlayerId(2), frame(Input::default()), 3331));
    let state = game.advance(4, 3335).unwrap();
    assert_eq!(state.phase, Phase::Playing);
    assert_eq!(state.ack, [1; 4]);
    assert_eq!(state.joined, 15);
    game.leave(PlayerId(3), 3380);
    assert_eq!(game.advance(5, 3400).unwrap().phase, Phase::Abandoned);
    assert!(!game.waiting());
    assert!(game.advance(6, 3380 + FINAL_MS).is_none());
}
