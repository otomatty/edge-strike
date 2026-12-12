//! オフラインのタイムアタック。交代戦では同じ条件でもう一度開始する。
use crate::{
    ClientSet, SimSet,
    input::{CursorGrab, LookAngles, PlayerIntent},
    map::{MapDef, SpawnPoint},
    player::{MoveTuningRes, SIM_HZ, SimState, SimTick, ViewKick},
    target::{Target, TargetHit},
    weapon::Weapon,
};
use bevy::prelude::*;
use edge_shared::movement::{PlayerState, target_eye_height};

pub const GOAL: u32 = 12;
const LIMIT: u32 = 60 * SIM_HZ as u32;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Home,
    Options,
    Playing,
    Pause,
    Handoff,
    Results,
}

#[derive(Default, Resource)]
pub struct Round {
    pub screen: Screen,
    pub versus: bool,
    pub first: Option<u32>,
    pub score: u32,
    pub hits: u32,
    ticks: u32,
    pub best: u32,
    pub feedback: String,
    feedback_ticks: u32,
    exhausted: bool,
}

impl Round {
    pub fn seconds(&self) -> u32 {
        (LIMIT - self.ticks).div_ceil(SIM_HZ as u32)
    }

    pub fn outcome(&self) -> &'static str {
        match self.first {
            Some(first) if first == self.score => "DRAW",
            Some(first) if first > self.score => "P1 WINS",
            Some(_) => "P2 WINS",
            None if self.score >= GOAL => "CLEARED",
            None if self.exhausted => "EMPTY",
            None => "TIME UP",
        }
    }

    fn finish(&mut self) {
        self.best = self.best.max(self.score);
        self.screen = if self.versus && self.first.is_none() {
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
}

pub struct RoundPlugin;
impl Plugin for RoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Round>()
            .add_message::<Start>()
            .configure_sets(PreUpdate, ClientSet::CollectInput.run_if(playing))
            .configure_sets(FixedUpdate, SimSet::Advance.run_if(playing))
            .add_systems(
                PreUpdate,
                pause
                    .after(ClientSet::CollectInput)
                    .before(crate::input::sync_cursor_window),
            )
            .add_systems(Update, begin)
            .add_systems(
                FixedUpdate,
                move_targets.before(SimSet::Advance).run_if(playing),
            )
            .add_systems(FixedUpdate, score.after(SimSet::Advance).run_if(playing));
    }
}

fn playing(round: Res<Round>) -> bool {
    round.screen == Screen::Playing
}

fn pause(
    mut round: ResMut<Round>,
    mut grab: ResMut<CursorGrab>,
    mut intent: ResMut<PlayerIntent>,
    window: Option<Single<&Window>>,
) {
    if round.screen == Screen::Playing && (!grab.0 || window.is_some_and(|w| !w.focused)) {
        round.screen = Screen::Pause;
        grab.0 = false;
        *intent = default();
    }
}

pub fn begin(
    mut starts: MessageReader<Start>,
    mut round: ResMut<Round>,
    (spawn, tuning): (Res<SpawnPoint>, Res<MoveTuningRes>),
    (mut player, mut targets): (Single<&mut SimState>, Query<&mut Target>),
    (mut look, mut kick, mut tick): (ResMut<LookAngles>, ResMut<ViewKick>, ResMut<SimTick>),
    (mut grab, mut intent, mut weapon): (ResMut<CursorGrab>, ResMut<PlayerIntent>, ResMut<Weapon>),
) {
    let Some(start) = starts.read().last() else {
        return;
    };
    *round = Round {
        screen: Screen::Playing,
        versus: !matches!(start, Start::Solo),
        first: matches!(start, Start::Next).then_some(round.score),
        best: round.best,
        ..default()
    };
    *weapon = default();
    *intent = default();
    *kick = default();
    tick.0 = 0;
    grab.0 = true;
    *look = LookAngles {
        yaw: spawn.yaw,
        pitch: 0.0,
    };
    let state = PlayerState {
        position: spawn.position,
        on_ground: true,
        eye_height: target_eye_height(false, &tuning.0),
        ..default()
    };
    **player = SimState {
        previous: state,
        current: state,
    };
    for mut target in &mut targets {
        target.health = target.max_health;
        target.down_remaining = None;
    }
}

fn move_targets(round: Res<Round>, map: Res<MapDef>, mut targets: Query<&mut Target>) {
    let t = round.ticks as f32 / SIM_HZ as f32;
    for mut target in &mut targets {
        let def = &map.targets[target.id as usize];
        let speed = 0.65 + target.id as f32 * 0.17;
        let offset = (speed * t).sin() * (0.65 + t / 70.);
        let center = def.position + Vec3::X * offset;
        target.aabb.min = center - def.size * 0.5;
        target.aabb.max = center + def.size * 0.5;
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
            versus: true,
            score: 3,
            ..default()
        };
        game.finish();
        assert_eq!(game.screen, Screen::Handoff);
        game.first = Some(3);
        game.finish();
        assert_eq!(game.screen, Screen::Results);
        assert_eq!(game.outcome(), "DRAW");
        game.score = 4;
        assert_eq!(game.outcome(), "P2 WINS");
        game.score = 2;
        assert_eq!(game.outcome(), "P1 WINS");
    }
}
