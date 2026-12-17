mod duel;
mod handshake;
mod room;
#[cfg(any(test, feature = "usage-log"))]
mod usage;

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use edge_shared::{
    constants::MAX_PLAYERS,
    duel::Arena,
    protocol::duel::{SQUAD_STATE_LEN, STATE_LEN},
    protocol::{PlayerId, ServerMessage, patch_snapshot_ack},
};
use worker::wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use worker::*;

use room::{Layout, Room, Settings, TimerMode};

#[wasm_bindgen(wasm_bindgen = worker::wasm_bindgen)]
extern "C" {
    // Node.js 互換のタイマーは数値ではなくオブジェクトを返すことがある。
    #[wasm_bindgen(js_name = setInterval)]
    fn set_interval(callback: &js_sys::Function, delay_ms: i32) -> JsValue;
    #[wasm_bindgen(js_name = clearInterval)]
    fn clear_interval(handle: &JsValue);
    #[wasm_bindgen(js_name = setTimeout)]
    fn set_timeout(callback: &js_sys::Function, delay_ms: i32) -> JsValue;
    #[wasm_bindgen(js_name = clearTimeout)]
    fn clear_timeout(handle: &JsValue);
}

fn room_route(path: &str) -> Option<(&str, &str)> {
    let (name, endpoint) = path.strip_prefix("/room/")?.split_once('/')?;
    matches!(endpoint, "ws" | "info").then_some((name, endpoint))
}

fn valid_colo(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_uppercase())
}

// 単体の workerd では cf が存在しても colo がないことがある。
// worker 0.9 の Cf::colo はこの場合にパニックするため、任意の値として読む。
fn entry_colo(req: &Request) -> Option<String> {
    let cf = js_sys::Reflect::get(req.inner().as_ref(), &"cf".into()).ok()?;
    js_sys::Reflect::get(&cf, &"colo".into())
        .ok()?
        .as_string()
        .filter(|code| valid_colo(code))
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    if req.method() != Method::Get {
        return Response::error("Not Found", 404);
    }
    let path = req.path();
    if path == "/health" {
        return Response::ok("ok");
    }
    let Some((name, endpoint)) = room_route(&path) else {
        return Response::error("Not Found", 404);
    };
    if !(1..=64).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Response::error("Invalid room name", 400);
    }

    let url = req.url()?;
    let mut hints = url
        .query_pairs()
        .filter_map(|(key, value)| (key == "hint").then_some(value));
    let hint = hints.next();
    let invalid_hint = |value: &str| {
        !(1..=16).contains(&value.len())
            || !value.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    };
    if hint.as_deref().is_some_and(invalid_hint) || hints.any(|value| invalid_hint(&value)) {
        return Response::error("Invalid location hint", 400);
    }
    let namespace = env.durable_object("MATCH_ROOM")?;
    let stub = match hint {
        Some(hint) => namespace.get_by_name_with_location_hint(name, &hint)?,
        None => namespace.get_by_name(name)?,
    };
    let colo = if endpoint == "info" {
        entry_colo(&req)
    } else {
        None
    };
    let mut response = stub.fetch_with_request(req).await?;
    if let Some(colo) = colo {
        let headers = response.headers().clone();
        headers.set("x-entry-colo", &colo)?;
        response = response.with_headers(headers);
    }
    Ok(response)
}

fn parse_timer(value: &str) -> Option<TimerMode> {
    match value {
        "interval" => Some(TimerMode::Interval),
        "timeout" => Some(TimerMode::Timeout),
        _ => None,
    }
}

fn parse_layout(value: &str) -> Option<Layout> {
    match value {
        "benchmark" => Some(Layout::Benchmark),
        "basin" => Some(Layout::Basin),
        _ => Arena::ALL
            .into_iter()
            .find(|arena| arena.room_key() == value)
            .map(Layout::Duel)
            .or_else(|| {
                Arena::ALL
                    .into_iter()
                    .find(|a| a.squad_key() == value)
                    .map(Layout::Squad)
            }),
    }
}

fn parse_query(query: &str) -> Option<Settings> {
    let mut settings = Settings::default();
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "map" => settings.layout = parse_layout(&value)?,
            "tick_hz" => settings.tick_hz = value.parse().ok()?,
            "timer" => settings.timer = parse_timer(&value)?,
            "rays" => settings.rays = value.parse().ok()?,
            "rewind" => settings.rewind = value.parse().ok()?,
            _ => continue,
        }
        if !settings.valid() {
            return None;
        }
    }
    (settings.layout.arena().is_none() || settings.tick_hz == edge_shared::duel::TICKS_PER_SECOND)
        .then_some(settings)
}

fn write_attachment(ws: &WebSocket, id: PlayerId, settings: Settings) -> Result<()> {
    ws.serialize_attachment(BTreeMap::from([
        ("player_id", id.0.to_string()),
        ("map", settings.layout.as_str().to_owned()),
        ("tick_hz", settings.tick_hz.to_string()),
        ("timer", settings.timer.as_str().to_owned()),
        ("protocol_version", settings.layout.version().to_string()),
        ("rays", settings.rays.to_string()),
        ("rewind", settings.rewind.to_string()),
    ]))
}

fn read_attachment(ws: &WebSocket) -> Option<(PlayerId, Settings)> {
    let data = ws
        .deserialize_attachment::<BTreeMap<String, String>>()
        .ok()??;
    let version = data.get("protocol_version")?.parse::<u16>().ok()?;
    let id = PlayerId(data.get("player_id")?.parse().ok()?);
    let settings = Settings {
        // map のない従来の接続は計測用の部屋として復元する。
        layout: parse_layout(data.get("map").map_or("benchmark", String::as_str))?,
        tick_hz: data.get("tick_hz")?.parse().ok()?,
        timer: parse_timer(data.get("timer")?)?,
        rays: data.get("rays")?.parse().ok()?,
        rewind: data.get("rewind")?.parse().ok()?,
    };
    (settings.valid() && version == settings.layout.version()).then_some((id, settings))
}

fn send_message(ws: &WebSocket, message: ServerMessage) -> Result<()> {
    let mut bytes = Vec::new();
    message.encode(&mut bytes);
    ws.send_with_bytes(&bytes)
}

struct TimeoutSchedule {
    start_ms: f64,
    period_ms: f64,
    next: f64,
}

impl TimeoutSchedule {
    fn advance(&mut self, now_ms: f64) -> u64 {
        let previous = self.next;
        let elapsed_ms = now_ms - self.start_ms;
        if elapsed_ms > (self.next + 1.0) * self.period_ms {
            // 一周期を超えた遅れは、過ぎた目標時刻を飛ばす。
            self.next = (elapsed_ms / self.period_ms).floor();
        }
        self.next += 1.0;
        (self.next - previous - 1.0) as u64
    }

    fn delay_ms(&self, now_ms: f64) -> i32 {
        (self.start_ms + self.next * self.period_ms - now_ms)
            .max(0.0)
            .ceil() as i32
    }
}

struct TickTimer {
    handle: JsValue,
    callback: Closure<dyn FnMut()>,
    timeout: Option<TimeoutSchedule>,
}

impl Drop for TickTimer {
    fn drop(&mut self) {
        if self.timeout.is_some() {
            clear_timeout(&self.handle);
        } else {
            clear_interval(&self.handle);
        }
    }
}

// 未確認の接続にはプレイヤー ID を割り当てず、試合のタイマーも動かさない。
struct PendingHello {
    socket: WebSocket,
    state: handshake::State,
    timeout: JsValue,
    _callback: Closure<dyn FnMut()>,
}

impl PendingHello {
    fn new(owner: &Rc<RefCell<ActiveRoom>>, socket: WebSocket, settings: Settings) -> Self {
        let weak = Rc::downgrade(owner);
        let waiting = socket.clone();
        let callback = Closure::own_assert_unwind_safe(move || {
            if let Some(owner) = weak.upgrade()
                && owner.borrow_mut().take_pending(&waiting).is_some()
            {
                let (code, reason) = handshake::TIMEOUT;
                let _ = waiting.close(Some(code), Some(reason));
            }
        });
        let deadline_ms = Date::now().as_millis() + u64::from(handshake::TIMEOUT_MS);
        let timeout = set_timeout(
            callback.as_ref().unchecked_ref(),
            handshake::TIMEOUT_MS as i32,
        );
        Self {
            socket,
            state: handshake::State::Waiting {
                settings,
                deadline_ms,
            },
            timeout,
            _callback: callback,
        }
    }
}

impl Drop for PendingHello {
    fn drop(&mut self) {
        clear_timeout(&self.timeout);
    }
}

#[derive(Default)]
struct ActiveRoom {
    room: Room,
    duel: Option<duel::Match>,
    pending: Vec<PendingHello>,
    sockets: [Option<WebSocket>; MAX_PLAYERS],
    timer: Option<TickTimer>,
    #[cfg(feature = "usage-log")]
    usage: usage::Usage,
}

impl ActiveRoom {
    fn start(shared: &Rc<RefCell<Self>>) {
        let mut active = shared.borrow_mut();
        if active.timer.is_some() || active.room.player_count() == 0 {
            return;
        }
        let weak = Rc::downgrade(shared);
        let callback = Closure::own_assert_unwind_safe(move || {
            let Some(shared) = weak.upgrade() else {
                return;
            };
            let now_ms = js_sys::Date::now();
            let mut active = shared.borrow_mut();
            active.broadcast(now_ms as u64);
            if let Some(timer) = &mut active.timer
                && let Some(schedule) = &mut timer.timeout
            {
                let now_ms = js_sys::Date::now();
                let skipped = schedule.advance(now_ms);
                timer.handle = set_timeout(
                    timer.callback.as_ref().unchecked_ref(),
                    schedule.delay_ms(now_ms),
                );
                if skipped > 0 {
                    active.room.skip_ticks(skipped);
                }
            }
        });
        let period_ms = 1000.0 / f64::from(active.room.settings.tick_hz);
        let function = callback.as_ref().unchecked_ref();
        let (handle, timeout) = match active.room.settings.timer {
            TimerMode::Interval => (set_interval(function, period_ms.round() as i32), None),
            TimerMode::Timeout => {
                let start_ms = js_sys::Date::now();
                let schedule = TimeoutSchedule {
                    start_ms,
                    period_ms,
                    next: 1.0,
                };
                (
                    set_timeout(function, schedule.delay_ms(start_ms)),
                    Some(schedule),
                )
            }
        };
        active.timer = Some(TickTimer {
            handle,
            callback,
            timeout,
        });
    }

    fn broadcast(&mut self, now_ms: u64) {
        if let Some(game) = &mut self.duel {
            self.room.tick = self.room.tick.wrapping_add(1);
            let Some(frame) = game.advance(self.room.tick, now_ms) else {
                for ws in self.sockets.iter().flatten() {
                    if ws.as_ref().ready_state() == web_sys::WebSocket::OPEN {
                        let _ = ws.close(Some(1000), Some("Match finished"));
                    }
                }
                return;
            };
            let mut bytes = Vec::with_capacity(if frame.game.is_squad() {
                SQUAD_STATE_LEN
            } else {
                STATE_LEN
            });
            frame.encode(&mut bytes);
            for ws in self.sockets.iter().flatten() {
                if ws.send_with_bytes(&bytes).is_ok() {
                    self.room.snapshots_sent += 1;
                }
            }
            return;
        }
        let frame = self.room.step(now_ms);
        let mut sent = 0;
        for (socket, ack) in self.sockets.iter().zip(frame.acks) {
            if let (Some(socket), Some((seq, client_time_us))) = (socket, ack)
                && patch_snapshot_ack(frame.bytes, seq, client_time_us).is_ok()
                && socket.send_with_bytes(&*frame.bytes).is_ok()
            {
                sent += 1;
            }
        }
        self.room.snapshots_sent += sent;
    }

    fn player_id(&self, ws: &WebSocket) -> Option<PlayerId> {
        self.sockets
            .iter()
            .position(|socket| socket.as_ref() == Some(ws))
            .map(|index| PlayerId(index as u16))
    }

    fn take_pending(&mut self, ws: &WebSocket) -> Option<handshake::State> {
        let index = self.pending.iter().position(|item| &item.socket == ws)?;
        Some(self.pending.swap_remove(index).state)
    }

    fn remove_socket(&mut self, ws: &WebSocket) {
        self.take_pending(ws);
        if let Some(id) = self.player_id(ws) {
            self.sockets[usize::from(id.0)] = None;
            #[cfg(feature = "usage-log")]
            if self.room.player_count() == 1 {
                let summary = self
                    .usage
                    .finish(Date::now().as_millis(), self.room.inputs_received);
                console_log!("{}", summary);
            }
            if let Some(duel) = &mut self.duel {
                duel.leave(id, Date::now().as_millis());
            }
            self.room.leave(id);
            if self.room.player_count() == 0 {
                self.timer = None;
                self.duel = None;
            }
        }
    }
}

#[durable_object(websocket)]
pub struct MatchRoom {
    state: State,
    active: Rc<RefCell<ActiveRoom>>,
}

impl MatchRoom {
    fn restore(&self) {
        let mut active = self.active.borrow_mut();
        if active.room.player_count() != 0 || !active.pending.is_empty() {
            return;
        }
        for ws in self.state.get_websockets() {
            if ws.as_ref().ready_state() != web_sys::WebSocket::OPEN {
                continue;
            }
            if let Some((id, settings)) = read_attachment(&ws)
                // 対戦の途中状態は永続化しない。再起動後に同じ接続で試合を初期化しない。
                && settings.layout.arena().is_none()
                && active.room.restore_player(id, settings)
            {
                active.sockets[usize::from(id.0)] = Some(ws);
                #[cfg(feature = "usage-log")]
                active.usage.join(Date::now().as_millis(), true);
            } else {
                // 再起動時に確認済みのバージョンを復元できない接続は参加させない。
                let (code, reason) = handshake::RECONNECT;
                let _ = ws.close(Some(code), Some(reason));
            }
        }
        drop(active);
        ActiveRoom::start(&self.active);
    }

    fn upgrade(&self, req: &Request) -> Result<Response> {
        if !req
            .headers()
            .get("upgrade")?
            .is_some_and(|value| value.eq_ignore_ascii_case("websocket"))
        {
            let mut response = Response::error("Upgrade Required", 426)?;
            response.headers_mut().set("upgrade", "websocket")?;
            return Ok(response);
        }
        let mut active = self.active.borrow_mut();
        let count = active.room.player_count();
        if count >= active.room.settings.layout.capacity() {
            return Response::error("Room is full", 503);
        }
        let settings = if count == 0 || active.room.settings.layout.arena().is_some() {
            let url = req.url()?;
            let Some(settings) = parse_query(url.query().unwrap_or_default()) else {
                return Response::error("Invalid room settings", 400);
            };
            settings
        } else {
            active.room.settings
        };
        if active.pending.len() >= MAX_PLAYERS {
            return Response::error("Too many pending connections", 503);
        }
        let WebSocketPair { client, server } = WebSocketPair::new()?;
        let response = Response::from_websocket(client)?;
        self.state.accept_web_socket(&server);
        active
            .pending
            .push(PendingHello::new(&self.active, server, settings));
        Ok(response)
    }

    fn admit(&self, server: WebSocket, requested: Settings) -> Result<()> {
        let mut active = self.active.borrow_mut();
        // Hello を待っている間に別の接続が試合を開始した場合は、その部屋の設定にそろえる。
        let settings = if active.room.player_count() == 0 {
            requested
        } else {
            active.room.settings
        };
        // 入室要求と Hello の間に他の端末が部屋を確定する場合も、異なる地形を混ぜない。
        if settings.layout.arena() != requested.layout.arena()
            || settings.layout.version() != requested.layout.version()
            || active.duel.as_ref().is_some_and(|duel| !duel.waiting())
        {
            return server.close(Some(4003), Some("Room unavailable"));
        }
        let Some(id) = active.room.join(settings) else {
            return server.close(Some(4003), Some("Room is full"));
        };
        let handshake = write_attachment(&server, id, settings).and_then(|()| {
            send_message(
                &server,
                ServerMessage::Welcome {
                    protocol_version: settings.layout.version(),
                    player_id: id,
                    tick_hz: settings.tick_hz as u8,
                    max_players: settings.layout.capacity() as u8,
                },
            )
        });
        if let Err(error) = handshake {
            active.room.leave(id);
            let _ = server.close(Some(1011), Some("Connection setup failed"));
            return Err(error);
        }
        if let Some(arena) = settings.layout.arena() {
            let now = Date::now().as_millis();
            active
                .duel
                .get_or_insert_with(|| {
                    duel::Match::new(now, arena, matches!(settings.layout, Layout::Squad(_)))
                })
                .join(id, now);
        }
        active.sockets[usize::from(id.0)] = Some(server);
        #[cfg(feature = "usage-log")]
        {
            active.usage.join(Date::now().as_millis(), false);
            active.usage.receive();
        }
        drop(active);
        ActiveRoom::start(&self.active);
        Ok(())
    }

    fn info(&self) -> Result<Response> {
        let active = self.active.borrow();
        let room = &active.room;
        let settings = room.settings;
        let mut response = Response::ok(format!(
            "{{\"map\":\"{}\",\"tick_hz\":{},\"timer\":\"{}\",\"rays\":{},\"rewind\":{},\"players\":{},\"tick\":{},\"server_time_ms\":{},\"inputs_received\":{},\"snapshots_sent\":{},\"ticks_skipped\":{}}}",
            settings.layout.as_str(),
            settings.tick_hz,
            settings.timer.as_str(),
            settings.rays,
            settings.rewind,
            room.player_count(),
            room.tick,
            Date::now().as_millis(),
            room.inputs_received,
            room.snapshots_sent,
            room.ticks_skipped,
        ))?;
        response
            .headers_mut()
            .set("content-type", "application/json")?;
        Ok(response)
    }

    fn disconnect(&self, ws: &WebSocket, code: Option<u16>, reason: Option<&str>) {
        let _ = ws.close(code, reason);
        self.active.borrow_mut().remove_socket(ws);
    }
}

impl DurableObject for MatchRoom {
    fn new(state: State, _env: Env) -> Self {
        Self {
            state,
            active: Rc::default(),
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        if req.method() != Method::Get {
            return Response::error("Not Found", 404);
        }
        match room_route(&req.path()).map(|(_, endpoint)| endpoint) {
            Some("ws") => {
                self.restore();
                self.upgrade(&req)
            }
            Some("info") => {
                self.restore();
                self.info()
            }
            _ => Response::error("Not Found", 404),
        }
    }

    async fn websocket_message(
        &self,
        ws: WebSocket,
        message: WebSocketIncomingMessage,
    ) -> Result<()> {
        use handshake::{Action, State as Phase};

        self.restore();
        let phase = {
            let mut active = self.active.borrow_mut();
            if let Some(id) = active.player_id(&ws) {
                #[cfg(feature = "usage-log")]
                active.usage.receive();
                Phase::Joined(id, active.room.settings.layout)
            } else {
                active.take_pending(&ws).unwrap_or(Phase::Unknown)
            }
        };
        let now = Date::now().as_millis();
        let action = match message {
            WebSocketIncomingMessage::Binary(bytes) => phase.binary(&bytes, now),
            WebSocketIncomingMessage::String(_) => phase.receive(None, now),
        };
        match action {
            Action::Duel(id, command) => {
                let mut active = self.active.borrow_mut();
                if let Some(game) = &mut active.duel
                    && game.receive(id, command, now)
                {
                    active.room.inputs_received += 1;
                }
            }
            Action::Join(settings) => self.admit(ws, settings)?,
            Action::Input(id, frame) => self.active.borrow_mut().room.receive_input(id, frame),
            Action::Ping {
                id,
                seq,
                client_time_us,
            } => {
                if let Some(game) = &mut self.active.borrow_mut().duel {
                    game.ping(id, now);
                }
                send_message(
                    &ws,
                    ServerMessage::Pong {
                        seq,
                        client_time_us,
                        server_time_ms: now,
                    },
                )?;
            }
            Action::Close(code, reason) => self.disconnect(&ws, Some(code), Some(reason)),
        }
        Ok(())
    }

    async fn websocket_close(
        &self,
        ws: WebSocket,
        code: usize,
        reason: String,
        _was_clean: bool,
    ) -> Result<()> {
        // 予約済みのコードには引数なしの close で応答する。
        let code = u16::try_from(code)
            .ok()
            .filter(|code| !matches!(code, 1004..=1006 | 1015));
        self.disconnect(&ws, code, Some(&reason));
        Ok(())
    }

    async fn websocket_error(&self, ws: WebSocket, _error: Error) -> Result<()> {
        self.disconnect(&ws, Some(1011), Some("WebSocket error"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_colo_accepts_only_airport_codes() {
        for code in ["NRT", "KIX", "SFO"] {
            assert!(valid_colo(code));
        }
        for code in ["", "JP", "nrt", "123", "NRT0", "NRT\n", "   ", "港"] {
            assert!(!valid_colo(code));
        }
    }

    #[test]
    fn parses_default_and_custom_settings() {
        assert_eq!(parse_query("hint=apac"), Some(Settings::default()));
        for arena in Arena::ALL {
            let key = arena.room_key();
            let layout = parse_query(&format!("map={key}&tick_hz=60"))
                .unwrap()
                .layout;
            assert_eq!(layout, Layout::Duel(arena));
            let teams = parse_query(&format!("map={}&tick_hz=60", arena.squad_key())).unwrap();
            assert_eq!(teams.layout, Layout::Squad(arena));
            assert_eq!(teams.layout.as_str(), arena.squad_key());
            assert_eq!(teams.layout.capacity(), 4);
            assert_eq!(layout.as_str(), key);
            assert!(parse_query(&format!("map={key}&tick_hz=30")).is_none());
        }
        assert_eq!(parse_query("map=basin").unwrap().layout, Layout::Basin);
        assert_eq!(
            parse_query("map=duel&tick_hz=60").unwrap().layout,
            Layout::Duel(Arena::Basin)
        );
        assert_eq!(parse_query("map=benchmark"), Some(Settings::default()));
        assert_eq!(
            parse_query("tick_hz=60&timer=time%6Fut&rays=4096&rewind=64"),
            Some(Settings {
                layout: Layout::Benchmark,
                tick_hz: 60,
                timer: TimerMode::Timeout,
                rays: 4096,
                rewind: 64
            })
        );
    }

    #[test]
    fn rejects_invalid_settings() {
        for query in [
            "tick_hz=120",
            "tick_hz",
            "tick_hz=30.0",
            "timer=Interval",
            "map=unknown",
            "map=duel",
            "tick_hz=30&map=duel",
            "tick_hz=60&map=duel&rewind=1",
            "map=basin&rays=1",
            "rewind=1&map=basin",
            "rays=4097",
            "rays=-1",
            "rewind=65",
            "rewind=%ff",
            "rays=invalid&rays=0",
        ] {
            assert_eq!(parse_query(query), None, "{query}");
        }
    }

    #[test]
    fn timeout_uses_absolute_targets_and_skips_missed_periods() {
        let mut schedule = TimeoutSchedule {
            start_ms: 1000.0,
            period_ms: 1000.0 / 60.0,
            next: 1.0,
        };
        assert_eq!(schedule.delay_ms(1000.0), 17);
        assert_eq!(schedule.advance(1017.0), 0, "予定を飛ばさない");
        assert_eq!(schedule.delay_ms(1017.0), 17);
        assert_eq!(schedule.advance(1034.0), 0, "予定を飛ばさない");
        assert_eq!(schedule.delay_ms(1034.0), 16);
        assert_eq!(schedule.advance(1110.0), 3, "過ぎた予定を3回分飛ばす");
        assert_eq!(schedule.delay_ms(1110.0), 7);
        assert_eq!(schedule.next, 7.0);
    }
}
