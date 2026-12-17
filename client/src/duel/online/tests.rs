use super::*;
use edge_shared::duel::basin;
use edge_shared::movement::MoveInput;

fn state(world: &CollisionWorld) -> State {
    State {
        arena: edge_shared::duel::Arena::Basin,
        tick: 1,
        phase: Phase::Playing,
        ack: [0; 4],
        joined: 3,
        cues: Default::default(),
        game: Duel::new(basin::SPAWNS, world, &MoveTuning::DEFAULT),
    }
}

#[test]
fn room_cannot_change_the_endpoint_or_query() {
    for name in [
        "",
        "a/b",
        "room?map=basin",
        "port.name",
        " ",
        &"a".repeat(65),
    ] {
        assert!(name.parse::<Room>().is_err());
    }
    let room: Room = "dock_12-A".parse().unwrap();
    assert_eq!(room.name(), "dock_12-A");
    assert_eq!(
        room.url(Arena::Basin),
        "ws://127.0.0.1:8790/room/dock_12-A/ws?map=duel&tick_hz=60&timer=timeout"
    );
    let remote = room.with_relay("wss://relay.example.com:8443/".parse().unwrap());
    assert_eq!(
        remote.url(Arena::Plant),
        "wss://relay.example.com:8443/room/dock_12-A/ws?map=plant&tick_hz=60&timer=timeout"
    );
}

#[test]
fn only_pending_inputs_are_replayed_on_top_of_authoritative_position() {
    let world = basin::collision();
    let tuning = MoveTuning::DEFAULT;
    let mut prediction = Prediction::default();
    let motion = MoveInput {
        right: 1.0,
        ..Default::default()
    };
    for seq in 1..=3 {
        prediction.push(seq, motion);
    }
    let mut corrected = state(&world).game.fighters()[0].body;
    corrected.position.x = -0.25;
    let result = prediction.reconcile(2, corrected, &world, &tuning);
    let expected = movement::step(&corrected, &motion, 1. / 60., &world, &tuning);
    assert_eq!(result, expected);
    assert!(result.position.x > corrected.position.x && result.position.x < 0.0);
    assert_eq!(
        prediction.reconcile(3, corrected, &world, &tuning),
        corrected
    );
    assert!(prediction.pending.is_empty());
    for seq in 4..=400 {
        prediction.push(seq, motion);
    }
    assert_eq!(prediction.pending.len(), TICKS_PER_SECOND as usize);
}

#[test]
fn stale_frames_stop_prediction_then_resume_on_the_authoritative_position() {
    let world = CollisionWorld::default();
    let tuning = MoveTuning::DEFAULT;
    let mut p = Prediction::default();
    let start = PlayerState {
        on_ground: true,
        ..Default::default()
    };
    let motion = MoveInput {
        right: 1.,
        ..Default::default()
    };
    let mut expected = start;
    for seq in 1..=82 {
        p.push(seq, motion);
        let seen = p.predict(3, 0, start, &world, &tuning);
        if seq <= AHEAD as u32 {
            expected = movement::step(
                &expected,
                &motion,
                1. / TICKS_PER_SECOND as f32,
                &world,
                &tuning,
            );
        }
        assert_eq!(seen, expected);
    }
    let corrected = PlayerState {
        position: bevy::math::Vec3::new(0.25, 0., 0.),
        ..start
    };
    p.push(83, motion);
    let actual = p.predict(9, 82, corrected, &world, &tuning);
    assert_eq!(
        actual,
        movement::step(
            &corrected,
            &motion,
            1. / TICKS_PER_SECOND as f32,
            &world,
            &tuning
        )
    );
    p.reset();
    assert!(p.pending.is_empty() && p.cached.is_none());
}

#[test]
fn second_player_sees_own_view_and_receives_each_cue_once() {
    let world = basin::collision();
    let tuning = MoveTuning::DEFAULT;
    let mut state = state(&world);
    let mut replica = Replica::default();
    let right = Input {
        movement: MoveInput {
            right: 1.0,
            yaw: std::f32::consts::PI,
            ..Default::default()
        },
        ..Default::default()
    };
    state.phase = Phase::Waiting;
    let initial = replica.apply(&state, 1, right, &world, &tuning);
    assert_eq!(initial.reset, [true; 4]);
    assert_eq!(
        initial.game.fighters()[0].body,
        state.game.fighters()[1].body
    );
    assert_eq!(
        replica.command.after(&Command::default()).movement.yaw,
        basin::SPAWNS[1].yaw
    );
    assert!(replica.prediction.pending.is_empty());

    state.phase = Phase::Playing;
    state.cues[1].fired = 2;
    state.cues[1].hit = 2;
    let moved = replica.apply(&state, 1, right, &world, &tuning);
    assert!(moved.game.fighters()[0].body.position.x < 0.);
    assert_eq!(moved.game.fighters()[1].body, state.game.fighters()[0].body);
    assert_eq!(moved.cue.fired, [true, false, false, false]);
    assert_eq!(moved.cue.hit, [true, false, false, false]);
    let duplicate = replica.apply(&state, 1, right, &world, &tuning);
    assert_eq!(duplicate.cue.fired, [false; 4]);
    assert_eq!(duplicate.cue.hit, [false; 4]);

    state.cues[1].respawned = 1;
    let restored = replica.apply(&state, 1, right, &world, &tuning);
    assert!(restored.reset[0]);
    assert!(replica.prediction.pending.is_empty());
    assert_eq!(
        restored.game.fighters()[0].body,
        state.game.fighters()[1].body
    );
}

#[test]
fn squad_translates_damage_and_defeat_sources_for_each_seat_once() {
    let world = basin::collision();
    let tuning = MoveTuning::DEFAULT;
    let mut frame = state(&world);
    frame.game = Duel::squad(frame.arena, &world, &tuning);
    frame.joined = 15;
    frame.cues[2] = Cues {
        fired: 1,
        hit: 1,
        ..Default::default()
    };
    frame.cues[1] = Cues {
        wounded: 2,
        attacker: Some(0),
        defeated: 1,
        killer: Some(2),
        ..Default::default()
    };
    for seat in 0..4 {
        let mut replica = Replica::default();
        let view = replica.apply(&frame, seat, Input::default(), &world, &tuning);
        assert_eq!(
            view.game.fighters()[0].body,
            frame.game.fighters()[seat].body
        );
        assert_eq!(view.cue.attacker[1 ^ seat], Some(seat));
        assert_eq!(view.cue.killer[1 ^ seat], Some(2 ^ seat));
        assert!(view.cue.hit[2 ^ seat]);
        let duplicate = replica.apply(&frame, seat, Input::default(), &world, &tuning);
        assert_eq!(duplicate.cue.attacker, [None; 4]);
        assert_eq!(duplicate.cue.killer, [None; 4]);
        assert_eq!(duplicate.cue.hit, [false; 4]);
    }
}
