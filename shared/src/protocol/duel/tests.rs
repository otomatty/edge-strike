use super::*;
use crate::{
    duel::basin,
    movement::MoveTuning,
    protocol::{ClientMessage, ServerMessage},
};

fn encoded(state: &State) -> Vec<u8> {
    let mut out = Vec::new();
    state.encode(&mut out);
    out
}

fn command() -> Command {
    let mut cmd = Command::default();
    cmd.sample(Input {
        loadout: WeaponKind::Moth,
        movement: MoveInput {
            jump: true,
            right: -1.0,
            forward: 1.0,
            sprint: true,
            crouch: true,
            prone: true,
            yaw: 1.2,
            pitch: -0.2,
        },
        weapon: WeaponInput {
            trigger_pressed: true,
            trigger_held: true,
            reload_pressed: true,
        },
    });
    cmd
}

#[test]
fn missing_packet_keeps_taps_once_and_replaces_held_motion() {
    let mut cmd = command();
    let data = cmd.encode();
    assert_eq!(data.len(), COMMAND_LEN);
    assert!(ClientMessage::decode(&data).is_err());
    assert_eq!(cmd, Command::decode(&data).unwrap());
    cmd.sample(Input::default());
    let next = Command::decode(&cmd.encode()).unwrap();
    let tap = next.after(&Command::default());
    assert!(tap.movement.jump && tap.weapon.trigger_pressed && tap.weapon.reload_pressed);
    assert!(!tap.weapon.trigger_held && tap.movement.forward == 0.);
    let released = next.after(&command());
    assert!(
        !released.movement.jump
            && !released.weapon.trigger_pressed
            && !released.weapon.reload_pressed
    );
}

#[test]
fn rejects_bad_controls_and_unexpected_lengths() {
    let mut data = command().encode();
    for end in 0..data.len() {
        assert!(Command::decode(&data[..end]).is_err());
    }
    data.push(0);
    assert!(Command::decode(&data).is_err());
    data.pop();
    data[21] |= 48;
    assert!(Command::decode(&data).is_err());
    data[21] = 0;
    for bad in [f32::NAN, f32::INFINITY, 1.01, -1.01] {
        data[5..9].copy_from_slice(&bad.to_le_bytes());
        assert!(Command::decode(&data).is_err());
    }
    assert!(Command::decode(&Command::default().encode()).is_err());
}

#[test]
fn roundtrip_keeps_both_fighters_and_reverses_only_the_local_view() {
    let world = basin::collision();
    let tuning = MoveTuning::DEFAULT;
    let mut game = Duel::new(basin::SPAWNS, &world, &tuning);
    let events = game.tick(
        [command().after(&Command::default()), Input::default()],
        &world,
        &tuning,
    );
    let mut cues = [Cues::default(); 2];
    cues[0].record(&events, 0);
    let state = State {
        arena: Arena::Basin,
        tick: 82,
        phase: Phase::Playing,
        ack: [51, 72],
        cues,
        game,
    };
    let bytes = encoded(&state);
    assert_eq!(bytes.len(), STATE_LEN);
    assert!(ServerMessage::decode(&bytes).is_err());
    let restored = State::decode(&bytes).unwrap();
    assert_eq!(bytes, encoded(&restored));
    let mut predicted = state.game.fighters()[1].body;
    predicted.position.x += 1.0;
    let view = restored.view(true, predicted);
    assert_eq!(view.fighters()[0].body, predicted);
    assert_eq!(view.fighters()[1].weapon, state.game.fighters()[0].weapon);
    assert_eq!(view.fighters()[1].body, state.game.fighters()[0].body);
    assert_eq!(view.seconds(), state.game.seconds());
    assert_ne!(restored.game.fighters()[1].body, predicted);

    for len in 0..STATE_LEN {
        assert!(State::decode(&bytes[..len]).is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(State::decode(&trailing).is_err());
    for at in [0, 5, 9, 19, STATE_LEN - 2, STATE_LEN - 1] {
        let mut invalid = bytes.clone();
        invalid[at] = 255;
        assert!(State::decode(&invalid).is_err(), "{at}");
    }
    // 同じフレームの武器番号だけを Wren に変えると弾数が上限を超える。
    assert_eq!(view.fighters()[1].loadout, WeaponKind::Moth);
    for id in [WeaponKind::Wren as u8, 3] {
        let mut invalid = bytes.clone();
        invalid[19] = (invalid[19] & 63) | id << 6;
        assert!(State::decode(&invalid).is_err());
    }
    let mut invalid = bytes;
    invalid[20..24].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(State::decode(&invalid).is_err());
}
