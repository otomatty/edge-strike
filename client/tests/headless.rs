use std::time::Duration;

use bevy::{
    input::{
        ButtonState, InputPlugin,
        keyboard::{Key, KeyboardInput, NativeKey},
        mouse::{MouseButtonInput, MouseMotion},
    },
    prelude::*,
    time::TimeUpdateStrategy,
};
use edge_client::{
    HeadlessClientPlugins,
    hit::HitKind,
    input::{CursorGrab, LookAngles, PlayerIntent},
    map::{MapCollision, SpawnPoint},
    player::{
        MoveTuningRes, Player, PlayerCamera, PlayerCameraPlugin, SimState, SimTick, ViewKick,
    },
    settings::Settings,
    target::{Target, TargetHit},
    weapon::{ShotFired, Weapon},
};
use edge_shared::movement::{Aabb, PlayerState, eye_height};

fn headless(captured: bool) -> App {
    headless_with_spawn(captured, None)
}

fn headless_with_spawn(captured: bool, position: Option<Vec3>) -> App {
    let mut app = configured_headless(captured, position);
    // Bevy の時計を初期化し、プレイヤーを生成する。
    app.update();
    app
}

fn configured_headless(captured: bool, position: Option<Vec3>) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, HeadlessClientPlugins));
    if let Some(position) = position {
        app.world_mut().resource_mut::<SpawnPoint>().position = position;
    }
    app.world_mut().resource_mut::<CursorGrab>().0 = captured;
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app
}

fn frames(app: &mut App, duration: Duration, count: usize) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(duration));
    for _ in 0..count {
        app.update();
    }
}

fn timestep(app: &App) -> Duration {
    app.world().resource::<Time<Fixed>>().timestep()
}

fn key(app: &mut App, key_code: KeyCode, state: ButtonState) {
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        window: Entity::PLACEHOLDER,
        text: None,
        repeat: false,
    });
}

fn click(app: &mut App, state: ButtonState) {
    app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Left,
        state,
        window: Entity::PLACEHOLDER,
    });
}

fn mouse_motion(app: &mut App, delta: Vec2) {
    app.world_mut().write_message(MouseMotion { delta });
}

fn player(app: &mut App) -> (PlayerState, PlayerState, Vec3) {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(&SimState, &Transform), With<Player>>();
    let (state, transform) = query.single(world).unwrap();
    (state.previous, state.current, transform.translation)
}

#[test]
fn changed_movement_keys_take_effect_and_do_not_double_as_crouch() {
    use edge_client::settings::Control;
    let mut app = headless(true);
    let dt = timestep(&app);
    let mut settings = app.world_mut().resource_mut::<Settings>();
    assert!(
        settings
            .controls
            .bindings
            .assign(Control::Forward, KeyCode::KeyC)
    );
    assert!(
        settings
            .controls
            .bindings
            .assign(Control::Sprint, KeyCode::KeyQ)
    );
    key(&mut app, KeyCode::KeyW, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(app.world().resource::<PlayerIntent>().forward, 0.);
    key(&mut app, KeyCode::KeyC, ButtonState::Pressed);
    key(&mut app, KeyCode::KeyQ, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    let intent = app.world().resource::<PlayerIntent>();
    assert_eq!(intent.forward, 1.);
    assert!(intent.sprint);
    assert!(!intent.crouch);
    key(&mut app, KeyCode::ControlLeft, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert!(app.world().resource::<PlayerIntent>().crouch);
}

#[test]
fn walking_and_sprinting() {
    fn travel(sprint: bool) -> (PlayerState, f32, f32) {
        let mut app = headless(true);
        let start = player(&mut app).1.position;
        key(&mut app, KeyCode::KeyW, ButtonState::Pressed);
        if sprint {
            key(&mut app, KeyCode::ShiftLeft, ButtonState::Pressed);
        }
        let dt = timestep(&app);
        frames(&mut app, dt, 60);
        let state = player(&mut app).1;
        let tuning = &app.world().resource::<MoveTuningRes>().0;
        let speed = if sprint {
            tuning.sprint_speed
        } else {
            tuning.walk_speed
        };
        (state, start.z - state.position.z, speed)
    }

    let (walking, walk_distance, walk_speed) = travel(false);
    assert!(walk_distance > 0.0);
    assert!((walking.velocity - Vec3::NEG_Z * walk_speed).length() < 0.001);
    let (sprinting, sprint_distance, sprint_speed) = travel(true);
    assert!(sprint_distance > walk_distance);
    assert!((sprinting.velocity - Vec3::NEG_Z * sprint_speed).length() < 0.001);
}

#[test]
fn jump_and_reload_survive_a_frame_without_a_tick() {
    let mut app = headless(true);
    let dt = timestep(&app);
    key(&mut app, KeyCode::Space, ButtonState::Pressed);
    key(&mut app, KeyCode::KeyR, ButtonState::Pressed);
    frames(&mut app, dt / 4, 1);
    let intent = app.world().resource::<PlayerIntent>();
    assert_eq!(app.world().resource::<SimTick>().0, 0);
    assert!(intent.jump_pressed && intent.reload_pressed);
    assert!(player(&mut app).1.on_ground);

    key(&mut app, KeyCode::Space, ButtonState::Released);
    key(&mut app, KeyCode::KeyR, ButtonState::Released);
    frames(&mut app, dt / 4, 1);
    let intent = app.world().resource::<PlayerIntent>();
    assert!(intent.jump_pressed && intent.reload_pressed);
    frames(&mut app, dt / 4, 3);
    assert_eq!(app.world().resource::<SimTick>().0, 1);
    let intent = app.world().resource::<PlayerIntent>();
    assert!(!intent.jump_pressed && !intent.reload_pressed);
    assert!(!player(&mut app).1.on_ground);
    frames(&mut app, dt, 60);
    assert!(player(&mut app).1.on_ground);
}

#[test]
fn mouse_sensitivity_and_angle_limits_apply_without_a_tick() {
    let mut app = headless(true);
    let delta = Vec2::new(100.0, -200.0);
    mouse_motion(&mut app, delta);
    app.update();
    let first = *app.world().resource::<LookAngles>();
    assert!(first.yaw < 0.0 && first.pitch > 0.0);
    assert_eq!(app.world().resource::<SimTick>().0, 0);

    let world = app.world_mut();
    *world.resource_mut::<LookAngles>() = LookAngles::default();
    world.resource_mut::<Settings>().controls.mouse_sensitivity *= 2.0;
    mouse_motion(&mut app, delta);
    app.update();
    let second = *app.world().resource::<LookAngles>();
    assert!((second.yaw - 2.0 * first.yaw).abs() < 1e-6);
    assert!((second.pitch - 2.0 * first.pitch).abs() < 1e-6);

    let limit = app.world().resource::<Settings>().controls.pitch_limit;
    mouse_motion(&mut app, Vec2::new(80_000.0, -80_000.0));
    app.update();
    let look = *app.world().resource::<LookAngles>();
    assert_eq!(look.pitch, limit);
    assert!((-std::f32::consts::PI..std::f32::consts::PI).contains(&look.yaw));

    app.world_mut().resource_mut::<Settings>().controls.invert_y = true;
    mouse_motion(&mut app, Vec2::new(0.0, -80_000.0));
    app.update();
    assert_eq!(app.world().resource::<LookAngles>().pitch, -limit);
}

#[test]
fn uncaptured_input_is_ignored() {
    let mut app = headless(false);
    let start = player(&mut app).1;
    key(&mut app, KeyCode::KeyW, ButtonState::Pressed);
    key(&mut app, KeyCode::Space, ButtonState::Pressed);
    mouse_motion(&mut app, Vec2::new(10.0, 10.0));
    let dt = timestep(&app);
    frames(&mut app, dt, 60);
    assert_eq!(player(&mut app).1, start);
    assert_eq!(*app.world().resource::<LookAngles>(), LookAngles::default());
    assert_eq!(
        *app.world().resource::<PlayerIntent>(),
        PlayerIntent::default()
    );
}

#[test]
fn capture_click_only_grabs_and_escape_releases() {
    let mut app = headless(false);
    mouse_motion(&mut app, Vec2::new(75.0, 15.0));
    click(&mut app, ButtonState::Pressed);
    app.update();
    assert!(app.world().resource::<CursorGrab>().0);
    assert!(!app.world().resource::<PlayerIntent>().fire_held);
    assert_eq!(*app.world().resource::<LookAngles>(), LookAngles::default());
    app.update();
    assert!(!app.world().resource::<PlayerIntent>().fire_held);

    click(&mut app, ButtonState::Released);
    app.update();
    click(&mut app, ButtonState::Pressed);
    app.update();
    assert!(app.world().resource::<PlayerIntent>().fire_held);
    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    app.update();
    assert!(!app.world().resource::<CursorGrab>().0);
    assert_eq!(
        *app.world().resource::<PlayerIntent>(),
        PlayerIntent::default()
    );
}

#[test]
fn equal_elapsed_time_gives_equal_tick_counts() {
    let mut fast = headless(true);
    let mut slow = headless(true);
    // ナノ秒に丸めた後も両者の合計が同じになるようにする。
    let fast_frame = Duration::from_nanos(4_166_667);
    frames(&mut fast, fast_frame, 240);
    frames(&mut slow, fast_frame * 8, 30);
    assert_eq!(fast.world().resource::<SimTick>().0, 60);
    assert_eq!(slow.world().resource::<SimTick>().0, 60);
}

#[test]
fn presentation_interpolates_between_ticks() {
    let mut app = headless(true);
    key(&mut app, KeyCode::KeyW, ButtonState::Pressed);
    let dt = timestep(&app);
    frames(&mut app, dt + dt / 2, 1);
    let (previous, current, display) = player(&mut app);
    assert!(current.position.z < display.z && display.z < previous.position.z);
    assert!(display.distance(previous.position.lerp(current.position, 0.5)) < 1e-6);
}

#[test]
fn block_is_reachable_by_jumping_and_beam_requires_crouching() {
    let mut block = headless_with_spawn(true, Some(Vec3::new(-3.5, 0.0, -1.25)));
    let dt = timestep(&block);
    key(&mut block, KeyCode::KeyW, ButtonState::Pressed);
    key(&mut block, KeyCode::Space, ButtonState::Pressed);
    frames(&mut block, dt, 27);
    let landed = player(&mut block).1;
    assert!(landed.on_ground);
    assert!((landed.position.y - 0.8).abs() < 1e-6);

    let mut beam = headless_with_spawn(true, Some(Vec3::new(4.0, 0.0, -2.5)));
    key(&mut beam, KeyCode::KeyW, ButtonState::Pressed);
    frames(&mut beam, dt, 60);
    let blocked = player(&mut beam).1;
    assert!((blocked.position.z - (-4.0 + MoveTuningRes::default().0.radius)).abs() < 1e-6);
    key(&mut beam, KeyCode::ControlLeft, ButtonState::Pressed);
    frames(&mut beam, dt, 90);
    let through = player(&mut beam).1;
    assert!(through.crouching && through.position.z < -6.0);
}

#[test]
fn container_roof_is_reachable_from_spawn() {
    let mut app = headless(true);
    let dt = timestep(&app);
    let walk = |app: &mut App, keys: &[KeyCode], ticks: usize| {
        for &code in keys {
            key(app, code, ButtonState::Pressed);
        }
        frames(app, dt, ticks);
        for &code in keys {
            key(app, code, ButtonState::Released);
        }
    };
    let assert_landed = |app: &mut App, height: f32| {
        let state = player(app).1;
        assert!(state.on_ground, "{state:?}");
        assert!((state.position.y - height).abs() < 1e-5, "{state:?}");
    };

    // 初期位置からブロックの手前に回り、奥側の木箱へ進む。
    walk(&mut app, &[KeyCode::KeyA], 43);
    frames(&mut app, dt, 12);
    walk(&mut app, &[KeyCode::KeyW], 65);
    frames(&mut app, dt, 12);
    walk(&mut app, &[KeyCode::KeyW, KeyCode::Space], 50);
    frames(&mut app, dt, 12);
    assert_landed(&mut app, 0.8);

    // 足場が狭いのでしゃがみ歩きで距離を調整する。
    key(&mut app, KeyCode::ControlLeft, ButtonState::Pressed);
    walk(&mut app, &[KeyCode::KeyW, KeyCode::Space], 37);
    frames(&mut app, dt, 8);
    assert_landed(&mut app, 1.0);
    walk(
        &mut app,
        &[KeyCode::KeyA, KeyCode::KeyS, KeyCode::Space],
        30,
    );
    frames(&mut app, dt, 8);
    assert_landed(&mut app, 1.8);
    walk(&mut app, &[KeyCode::KeyA, KeyCode::Space], 31);
    frames(&mut app, dt, 8);
    assert_landed(&mut app, 2.59);
}

fn target(app: &mut App, id: u32) -> (f32, f32, Option<f32>) {
    let world = app.world_mut();
    let mut query = world.query::<&Target>();
    let target = query.iter(world).find(|target| target.id == id).unwrap();
    (target.health, target.max_health, target.down_remaining)
}

#[test]
fn held_trigger_fires_at_the_weapon_rate() {
    let mut app = headless(true);
    let dt = timestep(&app);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 60);
    let weapon = app.world().resource::<Weapon>();
    assert!(weapon.state.shots_fired.abs_diff(12) <= 1);
    assert_eq!(
        weapon.state.magazine,
        weapon.spec.magazine_size - weapon.state.shots_fired as u32
    );
}

#[test]
fn holding_capture_click_never_fires_until_repressed() {
    let mut app = headless(false);
    let dt = timestep(&app);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 60);
    assert!(app.world().resource::<CursorGrab>().0);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 0);
    click(&mut app, ButtonState::Released);
    frames(&mut app, dt, 1);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 1);
}

#[test]
fn short_click_between_ticks_fires_once() {
    let mut app = headless(true);
    let frame = Duration::from_nanos(4_166_667);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, frame, 1);
    click(&mut app, ButtonState::Released);
    frames(&mut app, frame, 1);

    assert_eq!(app.world().resource::<SimTick>().0, 0);
    let intent = app.world().resource::<PlayerIntent>();
    assert!(intent.fire_pressed && !intent.fire_held);
    frames(&mut app, frame, 2);
    assert_eq!(app.world().resource::<SimTick>().0, 1);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 1);
    assert!(!app.world().resource::<PlayerIntent>().fire_pressed);

    frames(&mut app, frame, 60);
    let weapon = app.world().resource::<Weapon>();
    assert_eq!(weapon.state.shots_fired, 1);
    assert_eq!(weapon.state.magazine, weapon.spec.magazine_size - 1);
}

#[test]
fn short_capture_click_between_ticks_does_not_fire() {
    let mut app = headless(false);
    let frame = Duration::from_nanos(4_166_667);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, frame, 1);
    assert!(app.world().resource::<CursorGrab>().0);
    assert!(!app.world().resource::<PlayerIntent>().fire_pressed);
    click(&mut app, ButtonState::Released);
    frames(&mut app, frame, 1);
    assert_eq!(app.world().resource::<SimTick>().0, 0);

    frames(&mut app, frame, 8);
    let weapon = app.world().resource::<Weapon>();
    assert_eq!(weapon.state.shots_fired, 0);
    assert_eq!(weapon.state.magazine, weapon.spec.magazine_size);
}

#[test]
fn escape_discards_fire_press_before_the_next_tick() {
    let mut app = headless(true);
    let frame = Duration::from_nanos(4_166_667);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, frame, 1);
    assert!(app.world().resource::<PlayerIntent>().fire_pressed);
    click(&mut app, ButtonState::Released);
    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    frames(&mut app, frame, 1);
    assert_eq!(app.world().resource::<SimTick>().0, 0);
    assert_eq!(
        *app.world().resource::<PlayerIntent>(),
        PlayerIntent::default()
    );

    frames(&mut app, frame, 8);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 0);
}

#[test]
fn target_takes_damage_and_returns_after_three_seconds() {
    let mut app = headless(true);
    let dt = timestep(&app);
    let (_, full, _) = target(&mut app, 0);
    let damage = app.world().resource::<Weapon>().spec.damage;
    let mut hits = app.world().resource::<Messages<TargetHit>>().get_cursor();
    let mut shots = app.world().resource::<Messages<ShotFired>>().get_cursor();

    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(target(&mut app, 0), (full - damage, full, None));
    assert_eq!(
        hits.read(app.world().resource::<Messages<TargetHit>>())
            .next(),
        Some(&TargetHit {
            id: 0,
            damage,
            destroyed: false
        }),
    );
    frames(&mut app, dt, 5);
    assert_eq!(target(&mut app, 0), (full - 2.0 * damage, full, None));
    frames(&mut app, dt, 5);
    assert_eq!(target(&mut app, 0), (0.0, full, Some(3.0)));
    assert_eq!(
        hits.read(app.world().resource::<Messages<TargetHit>>())
            .last(),
        Some(&TargetHit {
            id: 0,
            damage,
            destroyed: true
        }),
    );
    frames(&mut app, dt, 5);
    let shot = shots
        .read(app.world().resource::<Messages<ShotFired>>())
        .last()
        .unwrap();
    assert_eq!(shot.hit.unwrap().kind, HitKind::World);
    assert!(
        hits.read(app.world().resource::<Messages<TargetHit>>())
            .next()
            .is_none()
    );

    click(&mut app, ButtonState::Released);
    frames(&mut app, dt, 174);
    assert!(target(&mut app, 0).2.is_some());
    frames(&mut app, dt, 1);
    assert_eq!(target(&mut app, 0), (full, full, None));
}

#[test]
fn collision_box_shields_the_target() {
    let mut app = headless(true);
    let dt = timestep(&app);
    let before = target(&mut app, 0);
    app.world_mut()
        .resource_mut::<MapCollision>()
        .0
        .boxes
        .push(Aabb::from_min_max(
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 2.5, 0.0),
        ));

    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    let mut shots = app.world().resource::<Messages<ShotFired>>().get_cursor();
    let shot = shots
        .read(app.world().resource::<Messages<ShotFired>>())
        .next()
        .unwrap();
    assert_eq!(shot.hit.unwrap().kind, HitKind::World);
    assert_eq!(shot.hit.unwrap().point.z, 0.0);
    assert_eq!(target(&mut app, 0), before);
}

#[test]
fn reload_key_refills_the_magazine() {
    let mut app = headless(true);
    let dt = timestep(&app);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 11);
    click(&mut app, ButtonState::Released);
    key(&mut app, KeyCode::KeyR, ButtonState::Pressed);
    frames(&mut app, dt / 2, 1);
    assert!(
        app.world()
            .resource::<Weapon>()
            .state
            .reload_remaining
            .is_none()
    );
    frames(&mut app, dt, 1);
    let weapon = app.world().resource::<Weapon>();
    assert!(weapon.state.reload_remaining.is_some());
    assert_eq!(weapon.state.magazine, weapon.spec.magazine_size - 3);
    assert!(!app.world().resource::<PlayerIntent>().reload_pressed);

    frames(&mut app, dt, 114);
    let weapon = app.world().resource::<Weapon>();
    assert_eq!(weapon.state.reload_remaining, None);
    assert_eq!(weapon.state.magazine, weapon.spec.magazine_size);
    assert_eq!(weapon.state.reserve, weapon.spec.reserve_ammo - 3);
}

#[test]
fn shot_uses_current_eye_and_view_kick_recovers() {
    let mut app = configured_headless(true, None);
    app.add_plugins(PlayerCameraPlugin);
    app.update();
    let dt = timestep(&app);
    key(&mut app, KeyCode::KeyW, ButtonState::Pressed);
    key(&mut app, KeyCode::ControlLeft, ButtonState::Pressed);
    click(&mut app, ButtonState::Pressed);
    // 一刻みを進め、次の刻みまでの中間でカメラの補間も調べる。
    frames(&mut app, dt + dt / 2, 1);

    let (previous, current, _) = player(&mut app);
    assert_ne!(previous.position, current.position);
    assert!(current.crouching);
    let world = app.world_mut();
    let mut cameras = world.query_filtered::<&Transform, With<PlayerCamera>>();
    let camera_position = cameras.single(world).unwrap().translation;
    let previous_eye = previous.position + Vec3::Y * previous.eye_height;
    let current_eye = current.position + Vec3::Y * current.eye_height;
    assert!(current_eye.y < camera_position.y && camera_position.y < previous_eye.y);
    assert!(camera_position.distance(previous_eye.lerp(current_eye, 0.5)) < 1e-6);

    let world = app.world();
    let messages = world.resource::<Messages<ShotFired>>();
    let shot = *messages.get_cursor().read(messages).next().unwrap();
    let eye = eye_height(&current, &world.resource::<MoveTuningRes>().0);
    assert_eq!(shot.origin, current.position + Vec3::Y * eye);
    assert_eq!(shot.origin, current_eye);
    let tuning = &world.resource::<MoveTuningRes>().0;
    assert!(shot.origin.y > current.position.y + tuning.crouching_eye_height);
    assert!(shot.origin.y < current.position.y + tuning.standing_eye_height);
    assert_eq!(shot.direction, Vec3::NEG_Z);
    let pitch = world.resource::<ViewKick>().pitch;
    assert!(pitch > 0.0);

    click(&mut app, ButtonState::Released);
    frames(&mut app, dt, 60);
    let kick = app.world().resource::<ViewKick>();
    assert!(kick.pitch < pitch * 0.001);
    assert!(kick.yaw.abs() < 0.000_01);
    assert_eq!(*app.world().resource::<LookAngles>(), LookAngles::default());
}

#[test]
fn view_kick_tracks_ticks_even_when_several_run_per_frame() {
    fn simulate(ticks_per_frame: u32) -> (Vec<Vec3>, f32, f32) {
        let mut app = headless(true);
        let mut cursor = app.world().resource::<Messages<ShotFired>>().get_cursor();
        let mut directions = Vec::new();
        let dt = timestep(&app);
        click(&mut app, ButtonState::Pressed);
        for _ in 0..60 / ticks_per_frame {
            frames(&mut app, dt * ticks_per_frame, 1);
            let shots = app.world().resource::<Messages<ShotFired>>();
            directions.extend(cursor.read(shots).map(|shot| shot.direction));
        }
        assert_eq!(app.world().resource::<SimTick>().0, 60);
        assert!(directions.len() > 1);
        let kick = app.world().resource::<ViewKick>();
        (directions, kick.pitch, kick.yaw)
    }
    assert_eq!(simulate(1), simulate(4));
}

#[test]
fn restart_resets_targets_and_player_before_the_first_tick() {
    use edge_client::round::{RoundPlugin, Start};
    let mut app = configured_headless(false, Some(Vec3::Y * 4.0));
    app.add_plugins(RoundPlugin);
    app.update();
    let bounds = |app: &mut App| {
        let world = app.world_mut();
        let mut targets = world.query::<&Target>();
        targets
            .iter(world)
            .find(|target| target.id == 0)
            .unwrap()
            .aabb
    };
    let initial = bounds(&mut app);
    app.world_mut().write_message(Start::Solo);
    let dt = timestep(&app);
    frames(&mut app, dt, 20);
    assert_ne!(bounds(&mut app), initial);
    app.world_mut().write_message(Start::Solo);
    frames(&mut app, Duration::ZERO, 1);
    assert_eq!(bounds(&mut app), initial);
    assert!(!player(&mut app).1.on_ground);
}

#[test]
fn desktop_match_pauses_counts_hits_and_resets_for_next_player() {
    use edge_client::round::{Round, RoundPlugin, Screen, Start};
    let mut app = configured_headless(false, None);
    app.add_plugins(RoundPlugin);
    app.update();
    let dt = timestep(&app);
    frames(&mut app, dt, 3);
    assert_eq!(app.world().resource::<SimTick>().0, 0);
    app.world_mut().write_message(Start::Versus);
    frames(&mut app, dt, 2);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 12);
    click(&mut app, ButtonState::Released);
    assert_eq!(app.world().resource::<Round>().score, 1);
    let pitch = app.world().resource::<ViewKick>().pitch;
    assert!(pitch > 0.0);
    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    let tick = app.world().resource::<SimTick>().0;
    assert_eq!(app.world().resource::<Round>().screen, Screen::Pause);
    frames(&mut app, dt, 10);
    assert_eq!(app.world().resource::<SimTick>().0, tick);
    assert_eq!(app.world().resource::<ViewKick>().pitch, pitch);
    app.world_mut().resource_mut::<Round>().screen = Screen::Playing;
    app.world_mut().resource_mut::<CursorGrab>().0 = true;
    frames(&mut app, Duration::from_millis(250), 241);
    assert_eq!(app.world().resource::<Round>().screen, Screen::Handoff);
    app.world_mut().write_message(Start::Next);
    frames(&mut app, dt, 1);
    let game = app.world().resource::<Round>();
    assert_eq!(game.first(), Some(1));
    assert_eq!(game.score, 0);
    assert_eq!(game.seconds(), 60);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 0);
    frames(&mut app, Duration::from_millis(250), 241);
    let game = app.world().resource::<Round>();
    assert_eq!(game.screen, Screen::Results);
    assert_eq!(game.outcome(), "P1 WINS");
    assert!(!app.world().resource::<CursorGrab>().0);
}

#[test]
fn first_click_after_start_or_resume_is_accepted() {
    use edge_client::round::{Round, RoundPlugin, Screen, Start};
    let mut app = configured_headless(false, None);
    app.add_plugins(RoundPlugin);
    app.update();
    let dt = timestep(&app);
    app.world_mut().write_message(Start::Solo);
    frames(&mut app, dt, 1);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 1);
    click(&mut app, ButtonState::Released);
    frames(&mut app, dt, 8);

    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(app.world().resource::<Round>().screen, Screen::Pause);
    app.world_mut().resource_mut::<Round>().screen = Screen::Playing;
    app.world_mut().resource_mut::<CursorGrab>().0 = true;
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 2);
}

#[test]
fn holding_menu_click_until_release_does_not_fire() {
    use edge_client::round::{RoundPlugin, Start};
    let mut app = configured_headless(false, None);
    app.add_plugins(RoundPlugin);
    app.update();
    let dt = timestep(&app);
    click(&mut app, ButtonState::Pressed);
    app.world_mut().write_message(Start::Solo);
    frames(&mut app, dt, 10);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 0);
    click(&mut app, ButtonState::Released);
    frames(&mut app, dt, 1);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 1);
}

fn start_duel(opponent: edge_client::duel::Opponent) -> App {
    use edge_client::round::{RoundPlugin, Start};
    let mut app = configured_headless(false, None);
    app.add_plugins(RoundPlugin);
    app.update();
    app.world_mut().write_message(Start::Duel(opponent));
    app.update();
    app
}

fn move_both_into_the_east_lane(app: &mut App) {
    let dt = timestep(app);
    for code in [KeyCode::KeyD, KeyCode::ArrowLeft] {
        key(app, code, ButtonState::Pressed);
    }
    frames(app, dt * 5, 8);
    for code in [KeyCode::KeyD, KeyCode::ArrowLeft] {
        key(app, code, ButtonState::Released);
    }
    frames(app, dt * 5, 2);
    for fighter in fighters(app) {
        assert!(fighter.body.position.x > 2.8 && fighter.body.position.x < 3.5);
    }
}

fn fighters(app: &App) -> &[edge_shared::duel::Fighter; 2] {
    app.world()
        .resource::<edge_client::round::Round>()
        .duel()
        .unwrap()
        .game
        .sides()
}

#[test]
fn holding_sights_scales_look_per_player_and_yields_to_reload_and_pause() {
    use edge_client::duel::Opponent;
    let mut app = start_duel(Opponent::Local);
    let dt = timestep(&app);
    app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Right,
        state: ButtonState::Pressed,
        window: Entity::PLACEHOLDER,
    });
    key(&mut app, KeyCode::ShiftLeft, ButtonState::Pressed);
    frames(&mut app, dt, 13);
    let yaw = |app: &App| app.world().resource::<LookAngles>().yaw;
    let sensitivity = app
        .world()
        .resource::<Settings>()
        .controls
        .mouse_sensitivity;
    let first = yaw(&app);
    mouse_motion(&mut app, Vec2::new(50., 0.));
    key(&mut app, KeyCode::KeyL, ButtonState::Pressed);
    click(&mut app, ButtonState::Pressed);
    let p2 = fighters(&app)[1].yaw;
    frames(&mut app, dt, 1);
    assert!(!app.world().resource::<PlayerIntent>().sprint);
    assert!((first - yaw(&app) - 50. * sensitivity / 1.45).abs() < 0.0001);
    let change = (p2 - fighters(&app)[1].yaw).sin();
    assert!((change - (2.4f32 / 60.).sin()).abs() < 0.0001);
    key(&mut app, KeyCode::ControlRight, ButtonState::Pressed);
    click(&mut app, ButtonState::Released);
    key(&mut app, KeyCode::KeyR, ButtonState::Pressed);
    frames(&mut app, dt, 13);
    assert!(fighters(&app)[0].weapon.reload_remaining.is_some());
    let first = yaw(&app);
    let p2 = fighters(&app)[1].yaw;
    mouse_motion(&mut app, Vec2::new(50., 0.));
    frames(&mut app, dt, 1);
    assert!((first - yaw(&app) - 50. * sensitivity).abs() < 0.0001);
    let change = (p2 - fighters(&app)[1].yaw).sin();
    assert!((change - (2.4f32 / 60. / 1.45).sin()).abs() < 0.0001);
    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    assert_eq!(
        *app.world().resource::<PlayerIntent>(),
        PlayerIntent::default()
    );
}

#[test]
fn second_player_can_move_with_logical_arrows_without_physical_codes() {
    use bevy::input::keyboard::NativeKeyCode;
    use edge_client::duel::Opponent;
    let mut app = start_duel(Opponent::Local);
    let dt = timestep(&app);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
            logical_key: Key::ArrowRight,
            state,
            window: Entity::PLACEHOLDER,
            text: None,
            repeat: false,
        });
        frames(&mut app, dt * 6, 3);
    }
    let [one, two] = fighters(&app);
    assert_eq!(one.body.position.x, 0.);
    assert!(two.body.position.x < -0.5);
    assert!(two.body.velocity.x.abs() < 0.01);
}

#[test]
fn split_screen_separates_automatic_fire_and_semi_automatic_fire() {
    use edge_client::{
        duel::Opponent,
        round::{RoundPlugin, Start},
        weapon::{Loadout, WeaponKind},
    };
    let mut app = configured_headless(false, None);
    app.add_plugins(RoundPlugin)
        .insert_resource(Loadout([WeaponKind::Moth, WeaponKind::Wren]));
    app.update();
    app.world_mut().write_message(Start::Duel(Opponent::Local));
    app.update();
    let dt = timestep(&app);
    frames(&mut app, dt, 2);
    click(&mut app, ButtonState::Pressed);
    key(&mut app, KeyCode::KeyU, ButtonState::Pressed);
    frames(&mut app, dt, 13);
    let [one, two] = fighters(&app);
    assert_eq!(one.loadout, WeaponKind::Moth);
    assert_eq!(two.loadout, WeaponKind::Wren);
    assert_eq!(one.weapon.magazine, 32);
    assert_eq!(two.weapon.magazine, 11);
    assert_eq!(app.world().resource::<Weapon>().spec.kind, WeaponKind::Moth);
}

#[test]
fn local_duel_accepts_both_inputs_pauses_respawns_and_returns_to_practice() {
    use edge_client::{
        duel::Opponent,
        round::{Round, Screen, Start},
    };
    use edge_shared::duel::{MAX_HEALTH, RESPAWN_TICKS};
    let mut app = start_duel(Opponent::Local);
    let dt = timestep(&app);
    let before = target(&mut app, 0);
    move_both_into_the_east_lane(&mut app);
    key(&mut app, KeyCode::KeyU, ButtonState::Pressed);
    frames(&mut app, dt, 11);
    key(&mut app, KeyCode::KeyU, ButtonState::Released);
    assert_eq!(fighters(&app)[1].score, 1);
    assert_eq!(fighters(&app)[0].respawn_ticks, RESPAWN_TICKS);
    assert!(
        app.world()
            .resource::<Round>()
            .duel()
            .unwrap()
            .recent_scores()
            .contains("P2 > P1   [KITE]")
    );
    assert_eq!(target(&mut app, 0), before);
    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    frames(&mut app, dt, 6);
    assert_eq!(app.world().resource::<Round>().screen, Screen::Pause);
    assert_eq!(fighters(&app)[0].respawn_ticks, RESPAWN_TICKS);
    key(&mut app, KeyCode::Escape, ButtonState::Released);
    app.world_mut().resource_mut::<Round>().screen = Screen::Playing;
    app.world_mut().resource_mut::<CursorGrab>().0 = true;
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt * 10, (RESPAWN_TICKS / 10) as usize);
    assert_eq!(fighters(&app)[0].health, MAX_HEALTH);
    assert_eq!(fighters(&app)[0].weapon.shots_fired, 0);
    click(&mut app, ButtonState::Released);
    key(&mut app, KeyCode::KeyD, ButtonState::Pressed);
    frames(&mut app, dt * 5, 8);
    key(&mut app, KeyCode::KeyD, ButtonState::Released);
    frames(&mut app, dt * 5, 2);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 11);
    assert_eq!(fighters(&app)[0].score, 1);
    assert_eq!(fighters(&app)[1].health, 0);
    click(&mut app, ButtonState::Released);
    app.world_mut().write_message(Start::Solo);
    frames(&mut app, dt, 1);
    assert!(app.world().resource::<Round>().duel().is_none());
    assert_eq!(app.world().resource::<SimTick>().0, 0);
    assert_eq!(app.world().resource::<Weapon>().state.shots_fired, 0);
    click(&mut app, ButtonState::Pressed);
    frames(&mut app, dt, 11);
    assert_eq!(app.world().resource::<Round>().score, 1);
}

#[test]
fn cpu_level_changes_the_response_time_in_the_same_arena() {
    use edge_client::{duel::Opponent, settings::CpuLevel};
    let times = [CpuLevel::Hard, CpuLevel::Normal, CpuLevel::Easy].map(|level| {
        let mut app = start_duel(Opponent::Cpu);
        app.world_mut().resource_mut::<Settings>().cpu_level = level;
        let dt = timestep(&app);
        for block in 1..=120 {
            frames(&mut app, dt * 5, 1);
            if fighters(&app)[1].weapon.shots_fired != 0 {
                return block * 5;
            }
        }
        panic!("CPU が反応しませんでした {level:?}");
    });
    assert!(times[0] < times[1] && times[1] < times[2], "{times:?}");
}

#[test]
fn cpu_plays_to_a_result_and_retry_resets_both_sides() {
    use edge_client::{
        duel::Opponent,
        round::{Round, Screen, Start},
    };
    let mut app = start_duel(Opponent::Cpu);
    let dt = timestep(&app);
    frames(&mut app, dt * 10, 7);
    assert_eq!(fighters(&app)[1].weapon.shots_fired, 0);
    frames(&mut app, dt * 10, 93);
    assert!(fighters(&app)[1].score >= 1);
    frames(&mut app, dt * 10, 330);
    let game = app.world().resource::<Round>();
    assert_eq!(game.screen, Screen::Results);
    assert_eq!(game.outcome(), "DEFEAT");
    let history = game.duel().unwrap().recent_scores();
    assert!(history.contains("CPU > YOU"));
    assert!((1..=3).contains(&history.lines().count()));
    assert!(!app.world().resource::<CursorGrab>().0);
    app.world_mut().write_message(Start::Duel(Opponent::Cpu));
    frames(&mut app, Duration::ZERO, 1);
    assert_eq!(app.world().resource::<Round>().seconds(), 60);
    assert!(
        app.world()
            .resource::<Round>()
            .duel()
            .unwrap()
            .recent_scores()
            .is_empty()
    );
    for fighter in fighters(&app) {
        assert_eq!(fighter.score, 0);
        assert_eq!(fighter.health, 100);
        assert_eq!(fighter.weapon.shots_fired, 0);
    }
}

#[test]
fn second_player_short_press_survives_without_a_fixed_tick() {
    use edge_client::duel::Opponent;
    let mut app = start_duel(Opponent::Local);
    let dt = timestep(&app);
    key(&mut app, KeyCode::KeyU, ButtonState::Pressed);
    frames(&mut app, Duration::ZERO, 1);
    key(&mut app, KeyCode::KeyU, ButtonState::Released);
    key(&mut app, KeyCode::ArrowRight, ButtonState::Pressed);
    frames(&mut app, dt * 10, 1);
    assert_eq!(fighters(&app)[1].weapon.shots_fired, 1);
    assert!(fighters(&app)[1].body.position.x < 0.);
    // 開始時は中央の制御棟が射線を遮る。
    assert_eq!(fighters(&app)[0].health, 100);
}

#[test]
fn changing_districts_replaces_the_world_in_local_and_cpu_matches() {
    use edge_client::{
        duel::Opponent,
        map::{DuelCollision, SelectedArena},
        round::{Round, Start},
    };
    use edge_shared::duel::Arena;
    let mut app = start_duel(Opponent::Local);
    let dt = timestep(&app);
    for arena in [Arena::Plant, Arena::Grove, Arena::Market, Arena::Basin] {
        let site = arena.site();
        app.insert_resource(SelectedArena(arena));
        for opponent in [Opponent::Local, Opponent::Cpu] {
            app.world_mut().write_message(Start::Duel(opponent));
            frames(&mut app, Duration::ZERO, 1);
            let session = app.world().resource::<Round>().duel().unwrap();
            assert_eq!(session.arena, arena);
            assert_eq!(session.opponent, opponent);
            let world = &app.world().resource::<DuelCollision>().0;
            assert_eq!(world.boxes, site.collision().boxes);
            for (fighter, spawn) in fighters(&app).iter().zip(site.spawns) {
                assert_eq!(fighter.body.position, spawn.position);
            }
            if opponent == Opponent::Cpu && arena != Arena::Basin {
                frames(&mut app, dt * 10, 180);
                // 待機したプレイヤーの近くまで制限時間の半分で到達する。
                let cpu = &fighters(&app)[1];
                assert!(
                    cpu.body.position.distance(site.spawns[0].position) < 16. || cpu.score > 0,
                    "{arena:?} {:?}",
                    cpu.body.position
                );
            }
        }
        app.world_mut().write_message(Start::Solo);
        frames(&mut app, Duration::ZERO, 1);
        assert!(app.world().resource::<Round>().duel().is_none());
        assert_eq!(app.world().resource::<SelectedArena>().0, arena);
    }
}

#[test]
fn cpu_team_matches_play_offline_in_every_district_and_restart_cleanly() {
    use edge_client::{
        duel::Opponent,
        map::SelectedArena,
        round::{Round, Screen, Start},
        weapon::{Loadout, WeaponKind},
    };
    use edge_shared::duel::Arena;

    let mut app = start_duel(Opponent::CpuTeam);
    let dt = timestep(&app);
    for (arena, gun) in Arena::ALL
        .into_iter()
        .zip(WeaponKind::ALL.into_iter().cycle())
    {
        app.insert_resource(SelectedArena(arena));
        app.insert_resource(Loadout([WeaponKind::Wren, gun]));
        app.world_mut()
            .write_message(Start::Duel(Opponent::CpuTeam));
        frames(&mut app, Duration::ZERO, 1);
        let session = app.world().resource::<Round>().duel().unwrap();
        assert!(session.network().is_none() && session.game.is_squad());
        assert_eq!(session.game.fighters().len(), 4);
        assert!(session.recent_scores().is_empty());
        for (fighter, spawn) in session
            .game
            .fighters()
            .iter()
            .zip(arena.site().squad_spawns())
        {
            assert_eq!(fighter.body.position, spawn.position);
            assert_eq!(fighter.score, 0);
        }
        let mut fired = [false; 3];
        let mut moved = [false; 3];
        for _ in 0..375 {
            frames(&mut app, dt * 10, 1);
            let round = app.world().resource::<Round>();
            let session = round.duel().unwrap();
            let team = session.game.fighters();
            assert_eq!(team[0].loadout, WeaponKind::Wren);
            for i in 1..4 {
                assert_eq!(team[i].loadout, gun);
                assert_eq!(team[i].score, team[i % 2].score);
                fired[i - 1] |= team[i].weapon.shots_fired > 0;
                moved[i - 1] |= team[i]
                    .body
                    .position
                    .distance(arena.site().squad_spawns()[i].position)
                    > 2.;
            }
            if round.screen == Screen::Results {
                break;
            }
        }
        let round = app.world().resource::<Round>();
        let session = round.duel().unwrap();
        let scores = session.game.sides().each_ref().map(|p| p.score);
        assert_eq!(round.screen, Screen::Results);
        assert!(session.game.outcome().is_some());
        assert_eq!(moved, [true; 3], "{arena:?}");
        assert_eq!(fired, [true; 3], "{arena:?}");
        assert!(scores[0] + scores[1] > 0, "{arena:?}");
        assert!(!session.recent_scores().is_empty());
    }
}

#[test]
fn cpu_team_pause_stops_all_four_players_and_the_clock() {
    use edge_client::{
        duel::Opponent,
        round::{Round, Screen},
    };
    let mut app = start_duel(Opponent::CpuTeam);
    let dt = timestep(&app);
    frames(&mut app, dt * 5, 10);
    key(&mut app, KeyCode::Escape, ButtonState::Pressed);
    frames(&mut app, dt, 1);
    let snapshot = |app: &App| {
        let round = app.world().resource::<Round>();
        let team = round.duel().unwrap().game.fighters();
        assert_eq!(round.screen, Screen::Pause);
        (
            round.seconds(),
            team.iter()
                .map(|f| (f.body, f.health, f.score, f.weapon.shots_fired))
                .collect::<Vec<_>>(),
        )
    };
    let before = snapshot(&app);
    frames(&mut app, dt * 10, 15);
    assert_eq!(before, snapshot(&app));
}
