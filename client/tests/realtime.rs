//! 実際の通信処理に Bevy の入力を渡し、プレイヤーごとの画面遷移を検査する。
use bevy::{
    input::{
        ButtonState, InputPlugin,
        keyboard::{Key, KeyboardInput, NativeKey},
        mouse::MouseButtonInput,
    },
    prelude::*,
    time::TimeUpdateStrategy,
};
use clap::Parser;
use edge_client::{
    HeadlessClientPlugins,
    duel::{Room, Status},
    input::{CursorGrab, LookAngles},
    round::{Round, RoundPlugin, Screen},
    settings::Cli,
};
use edge_shared::duel::SCORE_LIMIT;
use std::time::{Duration, Instant};

fn app(name: &str) -> App {
    in_district(name, "basin")
}

fn in_district(name: &str, arena: &str) -> App {
    app_from_cli(
        Cli::try_parse_from(["edge-client", "--realtime-room", name, "--arena", arena]).unwrap(),
    )
}

fn app_from_cli(cli: Cli) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        HeadlessClientPlugins,
        RoundPlugin,
    ));
    app.insert_resource(cli.arena);
    app.insert_resource(edge_client::weapon::Loadout([cli.weapon, cli.weapon_p2]));
    app.insert_resource(cli.realtime_room().unwrap());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
    app.update();
    assert_eq!(round(&app).screen, Screen::Playing);
    app
}

fn round(app: &App) -> &Round {
    app.world().resource::<Round>()
}

fn status(app: &App) -> Status {
    round(app).duel().unwrap().network_status().unwrap()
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

fn press(app: &mut App, code: KeyCode, pressed: bool) {
    if app.world().resource::<ButtonInput<KeyCode>>().pressed(code) != pressed {
        key(
            app,
            code,
            if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        );
    }
}

// 遅延が大きいと移動停止を送った後で、先に送った入力がサーバーに反映される。
// 一度通路を通り過ぎても中央に戻し、どちらの席でも次の復活を試験できるようにする。
fn strafe(first: bool, x: f32) -> (bool, bool) {
    let (positive, negative) = (x < 2.5, x > 3.1);
    if first {
        (positive, negative)
    } else {
        (negative, positive)
    }
}

#[test]
fn test_controls_recover_when_either_player_overshoots_the_lane() {
    for (first, positive) in [(true, (true, false)), (false, (false, true))] {
        assert_eq!(strafe(first, 0.), positive);
        assert_eq!(strafe(first, 2.8), (false, false));
        assert_eq!(strafe(first, 4.0), (positive.1, positive.0));
    }
}

fn control(app: &mut App, first: bool) {
    let [me, other] = round(app).duel().unwrap().game.fighters();
    let x = me.body.position.x;
    let difference = other.body.position - me.body.position;
    let in_lane = (2.1..3.6).contains(&x) && (2.1..3.6).contains(&other.body.position.x);
    let ready = in_lane && me.alive() && other.alive() && other.shield_ticks == 0;
    let (right, left) = strafe(first, x);
    let yaw = if in_lane {
        (-difference.x).atan2(-difference.z)
    } else if first {
        0.
    } else {
        std::f32::consts::PI
    };
    app.world_mut().resource_mut::<LookAngles>().yaw = yaw;
    press(app, KeyCode::KeyD, right);
    press(app, KeyCode::KeyA, left);
    let trigger = first && ready;
    if app
        .world()
        .resource::<ButtonInput<MouseButton>>()
        .pressed(MouseButton::Left)
        != trigger
    {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state: if trigger {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            window: Entity::PLACEHOLDER,
        });
    }
}

fn wait_for_first_player(app: &mut App) {
    let start = Instant::now();
    while status(app) == Status::Connecting && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(16));
        app.update();
    }
    assert_eq!(status(app), Status::Waiting);
    assert_eq!(round(app).seconds(), 60);
}

#[test]
fn cli_only_joins_a_room_when_requested() {
    let normal = Cli::try_parse_from(["edge-client"]).unwrap();
    assert!(normal.realtime_room().is_none());
    assert_eq!(normal.arena.0, edge_shared::duel::Arena::Basin);
    assert!(Cli::try_parse_from(["edge-client", "--arena", "unknown"]).is_err());
    let prefilled =
        Cli::try_parse_from(["edge-client", "--relay-url", "ws://localhost:9100"]).unwrap();
    assert!(prefilled.realtime_room().is_none());
    assert_eq!(
        prefilled.preferred_relay().0.as_str(),
        "ws://localhost:9100"
    );
    let relay = ["edge-client", "--realtime-room", "b-1", "--relay-url"];
    for invalid in ["ws://example.com", "wss://x/room/foo", "wss://x?token=123"] {
        assert!(Cli::try_parse_from(relay.into_iter().chain([invalid])).is_err());
    }
    let cli = Cli::try_parse_from(relay.into_iter().chain(["ws://localhost:9100/"])).unwrap();
    let room = cli.realtime_room().unwrap();
    assert_eq!(room.name(), "b-1");
    assert_eq!(room.relay().as_str(), "ws://localhost:9100");
    let invalid = Cli::try_parse_from(["edge-client", "--realtime-room", "a/b"]);
    assert!(invalid.is_err());
    let valid = Cli::try_parse_from(["edge-client", "--realtime-room", "b-1"]).unwrap();
    assert_eq!(valid.realtime_room(), Some("b-1".parse::<Room>().unwrap()));
}

#[test]
fn custom_relay_receives_the_fixed_duel_route_and_failure_allows_retry() {
    use std::{
        io::{BufRead, BufReader, ErrorKind},
        net::TcpListener,
    };

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let endpoint = format!("ws://{}", server.local_addr().unwrap());
    let cli = Cli::try_parse_from([
        "edge-client",
        "--realtime-room",
        "north-01",
        "--relay-url",
        &endpoint,
    ])
    .unwrap();
    let mut game = app_from_cli(cli);
    let deadline = Instant::now() + Duration::from_secs(8);
    let stream = loop {
        match server.accept() {
            Ok((stream, _)) => break stream,
            Err(err) if err.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(err) => panic!("指定した中継に接続できませんでした ({err})"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut request = String::new();
    BufReader::new(stream).read_line(&mut request).unwrap();
    assert_eq!(
        request,
        "GET /room/north-01/ws?map=duel&tick_hz=60&timer=timeout HTTP/1.1\r\n"
    );
    // 応答しないで切断した後も、接続先と部屋は次の試合のために残す。
    while round(&game).screen == Screen::Playing && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        game.update();
    }
    assert_eq!(round(&game).screen, Screen::Results);
    assert_eq!(status(&game), Status::Unavailable);
    assert!(!game.world().resource::<CursorGrab>().0);
    let room = game.world().resource::<Room>();
    assert_eq!(room.name(), "north-01");
    assert_eq!(room.relay().as_str(), endpoint);
}

#[test]
#[ignore = "ローカルの Wrangler と edge-relay が必要"]
fn two_desktops_join_move_respawn_and_see_opposite_results() {
    let name = format!("bevy-duel-{}", std::process::id());
    let mut one = app(&name);
    wait_for_first_player(&mut one);
    let mut two = app(&name);
    let start = Instant::now();
    let mut saw_respawn = false;
    let mut measured = [false; 2];
    let mut saw_down = false;
    let mut home = Vec::new();
    let mut away = Vec::new();
    while start.elapsed() < Duration::from_secs(75) {
        for (client, first, changes) in [(&mut one, true, &mut home), (&mut two, false, &mut away)]
        {
            assert!(!status(client).failed(), "中断 {:?}", status(client));
            if status(client) == Status::Playing {
                control(client, first);
            }
            client.update();
            // 端末ごとに状態を受け取った時刻が異なる。表示とは別に、その端末が見た確定得点を控える。
            let game = &round(client).duel().unwrap().game;
            let scores = game.fighters().each_ref().map(|f| f.score);
            if scores != changes.last().map_or([0, 0], |(_, last)| *last) {
                changes.push((game.seconds(), scores));
            }
        }
        for (i, app) in [&one, &two].into_iter().enumerate() {
            measured[i] |= round(app)
                .duel()
                .unwrap()
                .link_stats()
                .is_some_and(|s| s.rtt_ms.is_some());
        }
        let me = &round(&two).duel().unwrap().game.fighters()[0];
        saw_down |= !me.alive();
        saw_respawn |= saw_down && me.alive() && me.shield_ticks > 0;
        if round(&one).screen == Screen::Results && round(&two).screen == Screen::Results {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(
        saw_down && saw_respawn,
        "復活を確認できませんでした。試合の最終状態 {:?}",
        round(&one).duel().unwrap().game.fighters()
    );
    assert_eq!(measured, [true, true]);
    // 実時間で進む対戦は、先取点に届く前に時間切れで決着することもある。
    let game = &round(&one).duel().unwrap().game;
    let points = game.fighters()[0].score;
    assert!((1..=SCORE_LIMIT).contains(&points));
    if game.seconds() > 0 {
        assert_eq!(points, SCORE_LIMIT);
    }
    for (app, outcome, scores, scorer, changes) in [
        (&one, "VICTORY", [points, 0], "YOU > RIVAL", home),
        (&two, "DEFEAT", [0, points], "RIVAL > YOU", away),
    ] {
        assert_eq!(status(app), Status::Finished);
        assert_eq!(round(app).screen, Screen::Results);
        assert_eq!(round(app).outcome(), outcome);
        let session = round(app).duel().unwrap();
        assert_eq!(session.game.seconds(), game.seconds());
        assert_eq!(session.game.fighters().each_ref().map(|f| f.score), scores);
        let expected = changes
            .iter()
            .rev()
            .take(3)
            .map(|(t, [a, b])| format!("{}:{:02}   {scorer}   [KITE]   {a}-{b}", t / 60, t % 60))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(session.recent_scores(), expected);
        assert!(!app.world().resource::<CursorGrab>().0);
    }
}

#[test]
#[ignore = "ローカルの Wrangler と edge-relay が必要"]
fn escape_leaves_immediately_and_ends_the_opponents_match() {
    let name = format!("bevy-quit-{}", std::process::id());
    let mut one = app(&name);
    wait_for_first_player(&mut one);
    let mut two = app(&name);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(12) && status(&one) != Status::Playing {
        one.update();
        two.update();
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(status(&one), Status::Playing);
    press(&mut one, KeyCode::Escape, true);
    one.update();
    assert_eq!(round(&one).screen, Screen::Home);
    assert!(round(&one).duel().is_none());
    assert!(!one.world().resource::<CursorGrab>().0);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) && round(&two).screen == Screen::Playing {
        std::thread::sleep(Duration::from_millis(16));
        two.update();
    }
    assert_eq!(status(&two), Status::Abandoned);
    assert_eq!(round(&two).screen, Screen::Results);
    assert_eq!(round(&two).outcome(), "MATCH ENDED");
}

#[test]
#[ignore = "ローカルの Wrangler と edge-relay が必要"]
fn stalled_rendering_does_not_expire_a_waiting_player() {
    let room = format!("bevy-wait-{}", std::process::id());
    let mut client = app(&room);
    wait_for_first_player(&mut client);
    // 通信スレッドだけで5秒の失効期限を越える。操作は再送しない。
    std::thread::sleep(Duration::from_secs(6));
    for _ in 0..5 {
        client.update();
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(status(&client), Status::Waiting);
    assert_eq!(round(&client).seconds(), 60);
    press(&mut client, KeyCode::Escape, true);
    client.update();
    assert!(round(&client).duel().is_none());
}

#[test]
#[ignore = "ローカルの Wrangler と edge-relay が必要"]
fn each_district_pairs_only_with_the_same_map_and_preserves_the_first_seat() {
    use edge_client::weapon::{Loadout, WeaponKind};
    use edge_shared::duel::Arena;
    for arena in [Arena::Market, Arena::Grove, Arena::Plant] {
        let name = format!("bevy-{}-{}", arena.room_key(), std::process::id());
        let mut first = in_district(&name, arena.room_key());
        first.world_mut().resource_mut::<Loadout>().0[0] = WeaponKind::Moth;
        wait_for_first_player(&mut first);
        let mut wrong = app(&name);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) && !status(&wrong).failed() {
            first.update();
            wrong.update();
            assert_eq!(status(&first), Status::Waiting);
            std::thread::sleep(Duration::from_millis(16));
        }
        assert_eq!(status(&wrong), Status::Unavailable);
        drop(wrong);
        let mut second = in_district(&name, arena.room_key());
        second.world_mut().resource_mut::<Loadout>().0[0] = WeaponKind::Wren;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10)
            && (status(&first) != Status::Playing || status(&second) != Status::Playing)
        {
            first.update();
            second.update();
            std::thread::sleep(Duration::from_millis(16));
        }
        for (app, spawn) in [&first, &second].into_iter().zip(arena.site().spawns) {
            assert_eq!(status(app), Status::Playing);
            let session = round(app).duel().unwrap();
            assert_eq!(session.arena, arena);
            assert_eq!(session.game.fighters()[0].body.position, spawn.position);
        }
        for (app, kinds) in [
            (&first, [WeaponKind::Moth, WeaponKind::Wren]),
            (&second, [WeaponKind::Wren, WeaponKind::Moth]),
        ] {
            for (f, kind) in round(app).duel().unwrap().game.fighters().iter().zip(kinds) {
                assert_eq!(f.loadout, kind);
                assert_eq!(f.weapon.magazine, kind.spec().magazine_size);
            }
        }
        // 予測側とサーバーから相手の姿勢を受け取る側で伏せ・解除の結果が一致する。
        for held in [true, false] {
            press(&mut first, KeyCode::KeyZ, held);
            let expected = if held {
                edge_shared::movement::PRONE_EYE
            } else {
                edge_shared::movement::MoveTuning::DEFAULT.standing_eye_height
            };
            let start = Instant::now();
            loop {
                first.update();
                second.update();
                let body = |app: &App, i: usize| round(app).duel().unwrap().game.fighters()[i].body;
                if [body(&first, 0), body(&second, 1)]
                    .iter()
                    .all(|b| b.prone == held && b.eye_height == expected)
                {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(4),
                    "{arena:?} prone={held}"
                );
                std::thread::sleep(Duration::from_millis(16));
            }
        }
    }
}
