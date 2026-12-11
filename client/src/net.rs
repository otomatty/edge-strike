//! 試合サーバーとの WebSocket 通信。ブラウザ版だけが接続する。
//!
//! 検証用の最小構成で、サーバーの位置をそのまま自分と他のプレイヤーに使う（クライアント予測なし）。
//! 命中はサーバーの判定結果（ティックごとの命中数）を数えるだけで、体力や得点はまだない。

use bevy::prelude::*;
use edge_shared::{
    constants::PROTOCOL_VERSION,
    movement::MoveInput,
    protocol::{ClientMessage, InputFrame, PlayerId, PlayerState as NetPlayerState, ServerMessage},
};

use crate::{
    SimSet,
    input::{CursorGrab, LookAngles, PlayerIntent},
    player::{Player, SimState},
    weapon::ShotFired,
};

/// 接続先。これがある App だけが接続する。
#[derive(Resource, Debug, Clone)]
pub struct NetConfig {
    /// `wss://…/room/<部屋名>/ws` の形の URL。
    pub url: String,
    pub room: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkState {
    #[default]
    Connecting,
    Open,
    Closed,
}

#[derive(Resource, Debug, Default)]
pub struct NetStatus {
    pub state: LinkState,
    pub my_id: Option<PlayerId>,
    pub tick_hz: u8,
    pub last_tick: u32,
    pub snapshots: u64,
    /// サーバーが命中と判定した数の累計（部屋全体）。
    pub server_hits: u64,
    /// 自分が撃った弾の数。
    pub shots_sent: u64,
    pub rtt_ms: Option<f64>,
    pub close_reason: Option<String>,
}

/// 最新のスナップショットに載っていたプレイヤー。
#[derive(Resource, Debug, Default)]
pub struct ServerView {
    pub players: Vec<NetPlayerState>,
}

#[derive(Resource, Debug, Default)]
struct InputSeq(u32);

#[derive(Component)]
pub struct RemotePlayer {
    pub id: PlayerId,
    target: Vec3,
    yaw: f32,
    flash: f32,
}

#[derive(Resource)]
struct RemoteLook {
    mesh: Handle<Mesh>,
    nose: Handle<Mesh>,
    body: Handle<StandardMaterial>,
    firing: Handle<StandardMaterial>,
}

#[derive(Component)]
struct NetHudText;

/// 送受信で起きたこと。
#[derive(Debug)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) enum LinkEvent {
    Open,
    Message(Vec<u8>),
    Closed { code: u16, reason: String },
    Error,
}

const PING_SECONDS: f32 = 1.0;
const FLASH_SECONDS: f32 = 0.08;
/// 体の中心を足元からこの高さに置く（hit.rs の当たり箱とおおむね合わせる）。
const BODY_CENTER: f32 = 0.9;

pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetStatus>()
            .init_resource::<ServerView>()
            .init_resource::<InputSeq>()
            .add_systems(Startup, (connect, spawn_remote_look, spawn_net_hud))
            .add_systems(PreUpdate, receive)
            .add_systems(
                FixedUpdate,
                (send_input, follow_server_position)
                    .chain()
                    .after(SimSet::Advance),
            )
            .add_systems(Update, (send_ping, sync_remote_players, present_net_hud));
    }
}

fn connect(config: Option<Res<NetConfig>>, mut status: ResMut<NetStatus>) {
    match config {
        Some(config) => {
            info!("試合サーバーに接続します: {}", config.url);
            if let Err(reason) = transport::connect(&config.url) {
                status.state = LinkState::Closed;
                status.close_reason = Some(reason);
            }
        }
        None => {
            status.state = LinkState::Closed;
            status.close_reason = Some("offline".into());
        }
    }
}

fn send(message: ClientMessage) {
    let mut bytes = Vec::new();
    message.encode(&mut bytes);
    transport::send(&bytes);
}

fn receive(mut status: ResMut<NetStatus>, mut view: ResMut<ServerView>) {
    for event in transport::drain() {
        match event {
            LinkEvent::Open => {
                status.state = LinkState::Open;
                send(ClientMessage::Hello {
                    protocol_version: PROTOCOL_VERSION,
                });
            }
            LinkEvent::Message(bytes) => match ServerMessage::decode(&bytes) {
                Ok(ServerMessage::Welcome {
                    protocol_version,
                    player_id,
                    tick_hz,
                    ..
                }) => {
                    info!(
                        "Welcome: プレイヤー {} / {tick_hz} Hz / プロトコル {protocol_version}",
                        player_id.0
                    );
                    status.my_id = Some(player_id);
                    status.tick_hz = tick_hz;
                }
                Ok(ServerMessage::Snapshot(snapshot)) => {
                    status.snapshots += 1;
                    status.last_tick = snapshot.tick;
                    status.server_hits += u64::from(snapshot.hits);
                    view.players = snapshot.players;
                }
                Ok(ServerMessage::Pong { client_time_us, .. }) => {
                    let now = transport::now_us();
                    status.rtt_ms = Some(now.saturating_sub(client_time_us) as f64 / 1000.0);
                }
                Err(error) => warn!("受信したメッセージを読めません: {error}"),
            },
            LinkEvent::Closed { code, reason } => {
                warn!("接続が閉じました: {code} {reason}");
                status.state = LinkState::Closed;
                status.close_reason = Some(if reason.is_empty() {
                    format!("code {code}")
                } else {
                    format!("code {code}: {reason}")
                });
            }
            LinkEvent::Error => warn!("WebSocket でエラーが起きました"),
        }
    }
}

fn send_input(
    mut status: ResMut<NetStatus>,
    mut seq: ResMut<InputSeq>,
    intent: Res<PlayerIntent>,
    look: Res<LookAngles>,
    grab: Res<CursorGrab>,
    mut shots: MessageReader<ShotFired>,
) {
    let fired = shots.read().count() > 0;
    if status.state != LinkState::Open || status.my_id.is_none() {
        return;
    }
    seq.0 = seq.0.wrapping_add(1);
    if fired {
        status.shots_sent += 1;
    }
    let active = grab.0;
    send(ClientMessage::Input(InputFrame {
        seq: seq.0,
        client_time_us: transport::now_us(),
        input: MoveInput {
            forward: if active { intent.forward } else { 0.0 },
            right: if active { intent.right } else { 0.0 },
            yaw: look.yaw,
            pitch: look.pitch,
            jump: false,
            sprint: active && intent.sprint,
            crouch: active && intent.crouch,
        },
        fire: fired,
    }));
}

/// サーバーが決めた自分の位置を、その刻みの結果として使う。
fn follow_server_position(
    status: Res<NetStatus>,
    view: Res<ServerView>,
    mut state: Single<&mut SimState, With<Player>>,
) {
    let Some(me) = status.my_id else {
        return;
    };
    if let Some(server) = view.players.iter().find(|player| player.id == me) {
        state.current.position = server.position;
        state.current.velocity = Vec3::ZERO;
        state.current.on_ground = true;
    }
}

fn send_ping(
    time: Res<Time>,
    status: Res<NetStatus>,
    mut elapsed: Local<f32>,
    mut seq: Local<u32>,
) {
    if status.state != LinkState::Open {
        return;
    }
    *elapsed += time.delta_secs();
    if *elapsed < PING_SECONDS {
        return;
    }
    *elapsed = 0.0;
    *seq = seq.wrapping_add(1);
    send(ClientMessage::Ping {
        seq: *seq,
        client_time_us: transport::now_us(),
    });
}

fn spawn_remote_look(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(RemoteLook {
        mesh: meshes.add(Capsule3d::new(0.35, 1.1)),
        nose: meshes.add(Cuboid::new(0.15, 0.15, 0.5)),
        body: materials.add(StandardMaterial {
            base_color: Color::srgb(0.85, 0.22, 0.18),
            ..default()
        }),
        firing: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.85, 0.3),
            emissive: LinearRgba::rgb(4.0, 3.0, 0.6),
            ..default()
        }),
    });
}

fn sync_remote_players(
    mut commands: Commands,
    time: Res<Time>,
    status: Res<NetStatus>,
    view: Res<ServerView>,
    look: Res<RemoteLook>,
    mut remotes: Query<(
        Entity,
        &mut RemotePlayer,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let me = status.my_id;
    let others = || view.players.iter().filter(|player| Some(player.id) != me);
    for (entity, mut remote, mut transform, mut material) in &mut remotes {
        match others().find(|player| player.id == remote.id) {
            Some(state) => {
                remote.target = state.position;
                remote.yaw = state.yaw;
                if state.flags & 1 != 0 {
                    remote.flash = FLASH_SECONDS;
                }
            }
            None => {
                commands.entity(entity).despawn();
                continue;
            }
        }
        // スナップショットの間を指数的に追いかけてなめらかに見せる。
        let blend = 1.0 - (-20.0 * time.delta_secs()).exp();
        let target = remote.target + Vec3::Y * BODY_CENTER;
        transform.translation = transform.translation.lerp(target, blend);
        transform.rotation = Quat::from_rotation_y(remote.yaw);
        remote.flash = (remote.flash - time.delta_secs()).max(0.0);
        let wanted = if remote.flash > 0.0 {
            &look.firing
        } else {
            &look.body
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
    for state in others() {
        if remotes.iter().any(|(_, remote, ..)| remote.id == state.id) {
            continue;
        }
        commands
            .spawn((
                RemotePlayer {
                    id: state.id,
                    target: state.position,
                    yaw: state.yaw,
                    flash: 0.0,
                },
                Mesh3d(look.mesh.clone()),
                MeshMaterial3d(look.body.clone()),
                Transform::from_translation(state.position + Vec3::Y * BODY_CENTER)
                    .with_rotation(Quat::from_rotation_y(state.yaw)),
            ))
            .with_children(|body| {
                // 向きが分かるよう、目の高さで前 (-Z) に突き出す。
                body.spawn((
                    Mesh3d(look.nose.clone()),
                    MeshMaterial3d(look.body.clone()),
                    Transform::from_xyz(0.0, 0.55, -0.35),
                ));
            });
    }
}

fn spawn_net_hud(mut commands: Commands) {
    commands.spawn((
        Text::new("CONNECTING..."),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.75, 0.95, 0.8)),
        Node {
            position_type: PositionType::Absolute,
            left: px(20),
            top: px(64),
            padding: UiRect::axes(px(10), px(6)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.76)),
        NetHudText,
    ));
}

fn present_net_hud(
    config: Option<Res<NetConfig>>,
    status: Res<NetStatus>,
    view: Res<ServerView>,
    mut text: Single<&mut Text, With<NetHudText>>,
) {
    if !status.is_changed() && !view.is_changed() {
        return;
    }
    let room = config.map_or_else(|| "-".to_owned(), |config| config.room.clone());
    let line = match (status.state, status.my_id) {
        (LinkState::Connecting, _) => format!("ROOM {room}\nCONNECTING..."),
        (LinkState::Open, None) => format!("ROOM {room}\nWAITING FOR WELCOME..."),
        (LinkState::Open, Some(id)) => {
            let rtt = status
                .rtt_ms
                .map_or_else(|| "-".to_owned(), |ms| format!("{ms:.0} ms"));
            format!(
                "ROOM {room}  ONLINE  YOU = P{}\nPLAYERS {}  TICK {} ({} Hz)  RTT {rtt}\nSHOTS {}  SERVER HITS {}",
                id.0,
                view.players.len(),
                status.last_tick,
                status.tick_hz,
                status.shots_sent,
                status.server_hits,
            )
        }
        (LinkState::Closed, _) => format!(
            "ROOM {room}\nDISCONNECTED ({})",
            status.close_reason.as_deref().unwrap_or("unknown")
        ),
    };
    text.0 = line;
}

#[cfg(target_arch = "wasm32")]
mod transport {
    use std::{cell::RefCell, collections::VecDeque};

    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{BinaryType, CloseEvent, Event, MessageEvent, WebSocket};

    use super::LinkEvent;

    struct Link {
        socket: WebSocket,
        // コールバックを接続と同じ期間だけ生かしておく。
        _callbacks: Vec<Closure<dyn FnMut(Event)>>,
    }

    thread_local! {
        static LINK: RefCell<Option<Link>> = const { RefCell::new(None) };
        static EVENTS: RefCell<VecDeque<LinkEvent>> = const { RefCell::new(VecDeque::new()) };
    }

    fn push(event: LinkEvent) {
        EVENTS.with_borrow_mut(|events| events.push_back(event));
    }

    pub(super) fn connect(url: &str) -> Result<(), String> {
        let socket = WebSocket::new(url).map_err(|error| format!("{error:?}"))?;
        socket.set_binary_type(BinaryType::Arraybuffer);
        let on_open = Closure::<dyn FnMut(Event)>::new(|_: Event| push(LinkEvent::Open));
        let on_message = Closure::<dyn FnMut(Event)>::new(|event: Event| {
            let Ok(event) = event.dyn_into::<MessageEvent>() else {
                return;
            };
            if let Ok(buffer) = event.data().dyn_into::<js_sys::ArrayBuffer>() {
                push(LinkEvent::Message(
                    js_sys::Uint8Array::new(&buffer).to_vec(),
                ));
            }
        });
        let on_close = Closure::<dyn FnMut(Event)>::new(|event: Event| {
            let (code, reason) = event
                .dyn_into::<CloseEvent>()
                .map(|event| (event.code(), event.reason()))
                .unwrap_or((0, String::new()));
            push(LinkEvent::Closed { code, reason });
        });
        let on_error = Closure::<dyn FnMut(Event)>::new(|_: Event| push(LinkEvent::Error));
        socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        socket.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        LINK.with_borrow_mut(|link| {
            *link = Some(Link {
                socket,
                _callbacks: vec![on_open, on_message, on_close, on_error],
            });
        });
        Ok(())
    }

    pub(super) fn send(bytes: &[u8]) {
        LINK.with_borrow(|link| {
            if let Some(link) = link
                && link.socket.ready_state() == WebSocket::OPEN
            {
                let _ = link.socket.send_with_u8_array(bytes);
            }
        });
    }

    pub(super) fn drain() -> Vec<LinkEvent> {
        EVENTS.with_borrow_mut(|events| events.drain(..).collect())
    }

    pub(super) fn now_us() -> u64 {
        web_sys::window()
            .and_then(|window| window.performance())
            .map_or(0, |performance| (performance.now() * 1000.0) as u64)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod transport {
    use super::LinkEvent;

    pub(super) fn connect(_url: &str) -> Result<(), String> {
        Err("network is browser-only for now".into())
    }

    pub(super) fn send(_bytes: &[u8]) {}

    pub(super) fn drain() -> Vec<LinkEvent> {
        Vec::new()
    }

    pub(super) fn now_us() -> u64 {
        0
    }
}
