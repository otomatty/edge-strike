//! 練習、交代戦、ローカルと通信の1対1の開始と画面遷移。
use crate::{
    ClientSet, SimSet,
    duel::{
        DuelCue, DuelSession, Opponent, ReadyFrames, Room, SecondInput, advance_duel,
        collect_second,
    },
    input::{CursorGrab, LookAngles, PlayerIntent},
    map::{DuelCollision, MapCollision, SelectedArena, SpawnPoint},
    player::{MoveTuningRes, Player, SIM_HZ, SimState, SimTick, ViewKick},
    target::{Target, TargetHit, TargetHome},
    weapon::Weapon,
};
use bevy::prelude::*;

pub const GOAL: u32 = 12;
const LIMIT: u32 = 60 * SIM_HZ as u32;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Home,
    Network,
    Options,
    Playing,
    Pause,
    Handoff,
    Results,
}

#[derive(Default)]
enum Game {
    #[default]
    Solo,
    Turns(Option<u32>),
    Duel(Box<DuelSession>),
}

#[derive(Default, Resource)]
pub struct Round {
    pub screen: Screen,
    game: Game,
    pub score: u32,
    pub hits: u32,
    ticks: u32,
    pub best: u32,
    pub feedback: String,
    feedback_ticks: u32,
    exhausted: bool,
}

impl Round {
    pub(crate) fn loading(&self, frames: Option<&ReadyFrames>) -> bool {
        // 通信対戦は準備中も接続処理を進め、従来どおりサーバーに開始を委ねる。
        self.screen == Screen::Playing
            && !self.duel().is_some_and(|s| s.opponent == Opponent::Online)
            && frames.is_some_and(|f| !f.ready())
    }

    pub fn duel(&self) -> Option<&DuelSession> {
        match &self.game {
            Game::Duel(duel) => Some(duel),
            _ => None,
        }
    }

    pub(crate) fn duel_mut(&mut self) -> Option<&mut DuelSession> {
        match &mut self.game {
            Game::Duel(duel) => Some(duel),
            _ => None,
        }
    }

    pub fn turns(&self) -> bool {
        matches!(self.game, Game::Turns(_))
    }

    pub fn first(&self) -> Option<u32> {
        match self.game {
            Game::Turns(first) => first,
            _ => None,
        }
    }

    pub fn seconds(&self) -> u32 {
        if let Some(duel) = self.duel() {
            return duel.game.seconds();
        }
        (LIMIT - self.ticks).div_ceil(SIM_HZ as u32)
    }

    pub fn outcome(&self) -> &'static str {
        if let Some(duel) = self.duel() {
            return duel.outcome();
        }
        match self.first() {
            Some(first) if first == self.score => "DRAW",
            Some(first) if first > self.score => "P1 WINS",
            Some(_) => "P2 WINS",
            None if self.score >= GOAL => "CLEARED",
            None if self.exhausted => "EMPTY",
            None => "TIME UP",
        }
    }

    pub(crate) fn return_home(&mut self) {
        *self = Self {
            best: self.best,
            ..default()
        };
    }

    fn finish(&mut self) {
        self.best = self.best.max(self.score);
        self.screen = if matches!(self.game, Game::Turns(None)) {
            Screen::Handoff
        } else {
            Screen::Results
        };
    }
}

#[derive(Message)]
pub enum Start {
    Solo,
    Versus,
    Next,
    Duel(Opponent),
}

pub struct RoundPlugin;
impl Plugin for RoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Round>()
            .add_message::<Start>()
            .add_message::<DuelCue>()
            .init_resource::<SecondInput>()
            .add_systems(Startup, join_from_cli.run_if(resource_exists::<Room>))
            .add_systems(PreUpdate, collect_second.after(pause))
            .configure_sets(PreUpdate, ClientSet::CollectInput.run_if(playing))
            .configure_sets(FixedUpdate, SimSet::Advance.run_if(practice))
            .add_systems(
                PreUpdate,
                pause
                    .after(ClientSet::CollectInput)
                    .before(crate::input::sync_cursor_window),
            )
            .add_systems(Update, (begin, crate::weapon::aim).chain())
            .add_systems(
                FixedUpdate,
                move_targets.before(SimSet::Advance).run_if(practice),
            )
            .add_systems(FixedUpdate, score.after(SimSet::Advance).run_if(practice))
            .add_systems(FixedUpdate, advance_duel.run_if(playing));
    }
}

fn join_from_cli(mut starts: MessageWriter<Start>) {
    starts.write(Start::Duel(Opponent::Online));
}

fn practice(round: Res<Round>, frames: Option<Res<ReadyFrames>>) -> bool {
    round.duel().is_none() && playing(round, frames)
}

fn playing(round: Res<Round>, frames: Option<Res<ReadyFrames>>) -> bool {
    round.screen == Screen::Playing && !round.loading(frames.as_deref())
}

fn pause(
    mut round: ResMut<Round>,
    mut grab: ResMut<CursorGrab>,
    mut intent: ResMut<PlayerIntent>,
    window: Option<Single<&Window>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if round.screen == Screen::Playing && (!grab.0 || window.is_some_and(|w| !w.focused)) {
        if round.duel().is_some_and(|s| s.opponent == Opponent::Online) {
            // 通信対戦の時計は停止できない。非アクティブ時は入力だけを止め、Esc で退出する。
            if keys.just_pressed(KeyCode::Escape) {
                round.return_home();
            }
        } else {
            round.screen = Screen::Pause;
        }
        grab.0 = false;
        *intent = default();
    }
}

type StartWorld<'w> = (
    Res<'w, SpawnPoint>,
    Res<'w, MapCollision>,
    ResMut<'w, DuelCollision>,
    Res<'w, MoveTuningRes>,
    Res<'w, SelectedArena>,
    Res<'w, crate::weapon::Loadout>,
);

pub(crate) fn begin(
    (mut starts, room): (MessageReader<Start>, Option<Res<Room>>),
    mut round: ResMut<Round>,
    (spawn, collision, mut duel_world, tuning, arena, loadout): StartWorld,
    mut player: Single<&mut SimState, With<Player>>,
    mut targets: Query<(&mut Target, &TargetHome)>,
    (mut look, mut kick, mut tick): (ResMut<LookAngles>, ResMut<ViewKick>, ResMut<SimTick>),
    (mut grab, mut intent, mut weapon): (ResMut<CursorGrab>, ResMut<PlayerIntent>, ResMut<Weapon>),
) {
    let Some(start) = starts.read().last() else {
        return;
    };
    let room = if matches!(start, Start::Duel(Opponent::Online)) {
        let Some(room) = room.as_deref() else { return };
        Some(room)
    } else {
        None
    };
    *round = Round {
        screen: Screen::Playing,
        game: match start {
            Start::Solo => Game::Solo,
            Start::Versus => Game::Turns(None),
            Start::Next => Game::Turns(Some(round.score)),
            Start::Duel(opponent) => {
                duel_world.0 = arena.0.site().collision();
                Game::Duel(Box::new(DuelSession::new(
                    *opponent,
                    arena.0,
                    room,
                    &duel_world,
                    &tuning,
                )))
            }
        },
        best: round.best,
        ..default()
    };
    *weapon = Weapon::new(loadout.0[usize::from(matches!(start, Start::Next))]);
    *intent = default();
    *kick = default();
    tick.0 = 0;
    grab.0 = true;
    if let Some(duel) = round.duel() {
        let one = &duel.game.fighters()[0];
        *look = LookAngles {
            yaw: one.yaw,
            pitch: one.pitch,
        };
        **player = SimState {
            previous: one.body,
            current: one.body,
        };
    } else {
        *look = LookAngles {
            yaw: spawn.yaw,
            pitch: 0.0,
        };
        **player = SimState::at_spawn(&spawn, &collision, &tuning);
    }
    for (mut target, home) in &mut targets {
        target.aabb = home.0;
        target.health = target.max_health;
        target.down_remaining = None;
    }
}

fn move_targets(round: Res<Round>, mut targets: Query<(&mut Target, &TargetHome)>) {
    let t = round.ticks as f32 / SIM_HZ as f32;
    for (mut target, home) in &mut targets {
        let speed = 0.65 + target.id as f32 * 0.17;
        let offset = (speed * t).sin() * (0.65 + t / 70.);
        target.aabb.min = home.0.min + Vec3::X * offset;
        target.aabb.max = home.0.max + Vec3::X * offset;
    }
}

fn score(
    mut round: ResMut<Round>,
    mut hits: MessageReader<TargetHit>,
    weapon: Res<Weapon>,
    mut grab: ResMut<CursorGrab>,
) {
    if round.feedback_ticks > 0 {
        round.feedback_ticks -= 1;
        if round.feedback_ticks == 0 {
            round.feedback.clear();
        }
    }
    for hit in hits.read() {
        round.hits += 1;
        if hit.destroyed {
            round.score += 1;
            round.feedback_ticks = SIM_HZ as u32;
            round.feedback = format!("TARGET {:02}   +1", hit.id + 1);
        }
    }
    round.ticks += 1;
    round.exhausted = weapon.state.magazine == 0 && weapon.state.reserve == 0;
    if round.ticks == LIMIT || round.exhausted {
        round.finish();
        grab.0 = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handoff_then_win_or_draw() {
        let mut game = Round {
            game: Game::Turns(None),
            score: 3,
            ..default()
        };
        game.finish();
        assert_eq!(game.screen, Screen::Handoff);
        game.game = Game::Turns(Some(3));
        game.finish();
        assert_eq!(game.screen, Screen::Results);
        assert_eq!(game.outcome(), "DRAW");
        game.score = 4;
        assert_eq!(game.outcome(), "P2 WINS");
        game.score = 2;
        assert_eq!(game.outcome(), "P1 WINS");
    }
}
