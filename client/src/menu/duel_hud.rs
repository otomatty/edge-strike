//! 対戦中の得点、残り時間、体力、復活待ちの表示。
pub(super) mod meters;
use super::{DIM, INK, MINT, Overlay, label};
use crate::{
    duel::{DuelSession, Opponent, Status},
    input::CursorGrab,
    round::Round,
};
use bevy::{prelude::*, ui::GlobalZIndex};
use edge_shared::duel::{SCORE_LIMIT, TICKS_PER_SECOND};

pub(super) fn control_hint<'a>(round: &Round, standard: &'a str) -> &'a str {
    if round.duel().is_some_and(|s| s.opponent == Opponent::Online) {
        if round.screen == crate::round::Screen::Playing {
            "ESC   LEAVE ROOM"
        } else {
            "ENTER   REJOIN ROOM       ESC   MAIN MENU"
        }
    } else if round.duel().is_some_and(|s| s.opponent == Opponent::Local) {
        "P2  ARROWS MOVE   IJKL LOOK   U FIRE\nR-CTRL AIM    O RELOAD    N JUMP"
    } else {
        standard
    }
}

#[derive(Component)]
pub(super) struct Ally;

/// 解像度倍率に依存しないように、画面内の割合を使う。壁越しや復活待ちの味方は表示しない。
pub(super) fn ally(
    round: Res<Round>,
    world: Res<crate::map::DuelCollision>,
    camera: Single<(&Camera, &Transform), With<crate::player::PlayerCamera>>,
    mut marker: Single<(&mut Node, &mut Visibility), With<Ally>>,
) {
    let (node, shown) = &mut *marker;
    let (view, pose) = *camera;
    if let Some(duel) = round.duel()
        && (duel.opponent == Opponent::CpuTeam || duel.network_status() == Some(Status::Playing))
        && let Some(friend) = duel.game.fighters().get(2)
        && friend.alive()
        && let Some(p) =
            view.world_to_ndc(&GlobalTransform::from(*pose), friend.eye() + Vec3::Y * 0.44)
        && (0.0..=1.).contains(&p.z)
        && p.x.abs() < 0.96
        && p.y.abs() < 0.94
        && edge_shared::duel::clear_path(pose.translation, friend.eye(), &world.0)
    {
        node.left = percent(50. + 50. * p.x);
        node.top = percent(50. - 50. * p.y);
        shown.set_if_neq(Visibility::Inherited);
    } else {
        shown.set_if_neq(Visibility::Hidden);
    }
}

#[derive(Component)]
pub(super) struct SightDot(usize);

#[derive(Component)]
pub(super) enum Display {
    Score,
    History,
    Link,
    Feedback,
    Vitals(usize),
    Aim(usize),
}

pub(super) fn scores(duel: &DuelSession) -> String {
    let [one, two] = duel.game.sides();
    let [left, right] = if duel.game.is_squad() {
        ["BLUE", "ORANGE"]
    } else {
        duel.opponent.labels()
    };
    format!("{left}   {}    -    {}   {right}", one.score, two.score)
}

/// 2対2の長いチーム名でも一時停止画面の1行に収める。
pub(super) fn score_with_clock(duel: &DuelSession) -> String {
    let seconds = duel.game.seconds();
    format!(
        "{}   /   {}:{:02}",
        scores(duel),
        seconds / 60,
        seconds % 60
    )
}

pub(super) fn spawn(commands: &mut Commands, duel: &DuelSession) {
    let local = duel.opponent == Opponent::Local;
    let panel = BackgroundColor(Color::srgba(0.01, 0.05, 0.09, 0.90));
    let fill = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    commands
        .spawn((Overlay, GlobalZIndex(5), fill.clone(), Pickable::IGNORE))
        .with_children(|root| {
            if duel.game.is_squad() {
                root.spawn((
                    Ally,
                    Visibility::Hidden,
                    Node {
                        position_type: PositionType::Absolute,
                        padding: UiRect::axes(vmin(0.85), vmin(0.32)),
                        ..default()
                    },
                    UiTransform::from_translation(bevy::ui::Val2::percent(-50., -100.)),
                    BackgroundColor(Color::srgba(0.01, 0.13, 0.24, 0.86)),
                    label("ALLY", 1.82, Color::srgb(0.45, 0.86, 1.)),
                ));
            }
            if local {
                root.spawn((
                    Node {
                        width: px(3),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(INK),
                ));
            }
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: vh(3),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(vmin(2.5), vmin(1.0)),
                    row_gap: vmin(0.5),
                    ..default()
                },
                BackgroundColor(INK),
            ))
            .with_children(|score| {
                score.spawn((Display::Score, label("", 2.8, Color::WHITE)));
                score.spawn((Display::Feedback, label("", 1.95, MINT)));
            });
            if duel.opponent == Opponent::Online {
                root.spawn((
                    Display::Link,
                    Node {
                        position_type: PositionType::Absolute,
                        left: vw(2),
                        top: vh(16),
                        padding: UiRect::axes(vmin(1.4), vmin(0.85)),
                        ..default()
                    },
                    BackgroundColor(INK),
                    label("", 2.0, DIM),
                ));
            }
            root.spawn((
                Display::History,
                Node {
                    position_type: PositionType::Absolute,
                    right: vw(2),
                    top: vh(16),
                    padding: UiRect::axes(vmin(1.5), vmin(0.9)),
                    ..default()
                },
                BackgroundColor::default(),
                label("", 2.05, DIM),
            ));
            for i in 0..if local { 2 } else { 1 } {
                let w = if local { 50. } else { 100. };
                root.spawn(Node {
                    left: percent(w * i as f32),
                    width: percent(w),
                    ..fill.clone()
                })
                .with_children(|screen| {
                    meters::danger(screen, i);
                    screen.spawn((
                        SightDot(i),
                        Node {
                            position_type: PositionType::Absolute,
                            width: px(4),
                            height: px(4),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        Visibility::Hidden,
                        BackgroundColor(Color::WHITE),
                    ));
                    screen.spawn((
                        Display::Aim(i),
                        BackgroundColor::default(),
                        label("+", 3.8, Color::WHITE),
                    ));
                    screen
                        .spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                bottom: vh(4),
                                width: percent(if local { 88. } else { 84. }),
                                max_width: vmin(62),
                                padding: UiRect::axes(vmin(2), vmin(1.3)),
                                flex_direction: FlexDirection::Column,
                                row_gap: vmin(0.7),
                                ..default()
                            },
                            panel,
                            Pickable::IGNORE,
                        ))
                        .with_children(|stats| {
                            stats.spawn((
                                Display::Vitals(i),
                                label("", if local { 2.28 } else { 2.55 }, DIM),
                            ));
                            meters::gauges(stats, i);
                        });
                });
            }
        });
}

pub(super) fn update(
    round: Res<Round>,
    grab: Res<CursorGrab>,
    sights: Res<crate::weapon::Sights>,
    mut dots: Query<(&SightDot, &mut Visibility)>,
    mut labels: Query<(
        &Display,
        &mut Text,
        &mut TextColor,
        Option<&mut BackgroundColor>,
    )>,
) {
    let Some(duel) = round.duel() else { return };
    let players = duel.game.fighters();
    for (dot, mut visible) in &mut dots {
        let i = dot.0;
        visible.set_if_neq(
            if players[i].alive() && duel.marker_ticks[i] == 0 && sights.raised(i) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
    }
    let waiting = match duel.network_status() {
        Some(Status::Connecting) => Some("CONNECTING"),
        Some(Status::Preparing) => Some("PREPARING MAP"),
        Some(Status::Waiting) => Some("WAITING FOR PLAYER"),
        _ => None,
    };
    let local = duel.opponent == Opponent::Local;
    for (kind, mut text, mut color, background) in &mut labels {
        let mut ink = Color::WHITE;
        let next = match *kind {
            Display::Score
                if duel.game.is_squad() && duel.network_status() == Some(Status::Waiting) =>
            {
                format!("WAITING   {} / 4", duel.joined())
            }
            Display::Score if waiting.is_some() => waiting.unwrap_or_default().to_string(),
            Display::Score => score_with_clock(duel),
            Display::Link => match duel.link_stats() {
                Some(link) if link.stalled() => {
                    ink = Color::srgb(1., 0.51, 0.21);
                    "UPDATE DELAY".into()
                }
                Some(link) if link.rtt_ms.is_some() => {
                    let ms = link.rtt_ms.unwrap_or_default();
                    ink = if ms >= 150 {
                        Color::srgb(1., 0.74, 0.27)
                    } else {
                        MINT
                    };
                    format!("RTT  {ms} ms")
                }
                _ => {
                    ink = DIM;
                    "RTT  --".into()
                }
            },
            Display::History => {
                let lines = duel.recent_scores();
                if text.0 != lines {
                    lines.clone_into(&mut text.0);
                    if let Some(mut fill) = background {
                        fill.0 = if lines.is_empty() { Color::NONE } else { INK };
                    }
                }
                continue;
            }
            Display::Feedback => {
                ink = MINT;
                if duel.opponent == Opponent::Online && !grab.0 && waiting.is_none() {
                    "CLICK TO RETURN    /    ESC TO LEAVE".into()
                } else if !duel.feedback.is_empty() {
                    duel.feedback.to_string()
                } else if duel.game.is_squad() && waiting.is_none() {
                    format!("YOU ARE BLUE    /    FIRST TO {SCORE_LIMIT}")
                } else if let Some((room, _)) = duel.network() {
                    let name = room.name();
                    let (short, suffix) = if name.len() > 24 {
                        (&name[..21], "...")
                    } else {
                        (name, "")
                    };
                    format!("ROOM   {short}{suffix}     /     ESC   LEAVE")
                } else if local && round.seconds() > 54 {
                    "P2    ARROWS   /   IJKL   /   U   FIRE".into()
                } else {
                    format!(
                        "FIRST TO {SCORE_LIMIT}     /     {}",
                        crate::map::SelectedArena(duel.arena).title()
                    )
                }
            }
            Display::Vitals(_) if waiting.is_some() => {
                let region = if grab.0 {
                    crate::map::SelectedArena(duel.arena).title()
                } else {
                    "CLICK TO PLAY"
                };
                let mode = if duel.game.is_squad() {
                    "2 v 2"
                } else {
                    "1 v 1"
                };
                format!("{region}  /  {mode}  /  60 SEC")
            }
            Display::Vitals(i) => {
                let pilot = &players[i];
                let status = if pilot.shield_ticks > 0 {
                    "SHIELD"
                } else if pilot.weapon.reload_remaining.is_some() {
                    "RELOADING"
                } else if pilot.weapon.magazine == 0 && pilot.weapon.reserve == 0 {
                    "EMPTY"
                } else if pilot.weapon.magazine == 0 {
                    "RELOAD"
                } else if pilot.body.prone {
                    "PRONE"
                } else if pilot.body.vaulting {
                    "VAULT"
                } else if pilot.weapon.magazine <= pilot.loadout.spec().magazine_size / 5 {
                    "LOW AMMO"
                } else {
                    ""
                };
                ink = if duel.hit_ticks[i] > 0 || pilot.health <= 32 {
                    Color::srgb(1., 0.38, 0.22)
                } else if matches!(status, "EMPTY" | "LOW AMMO" | "RELOAD") {
                    Color::srgb(1., 0.74, 0.27)
                } else {
                    DIM
                };
                format!(
                    "HP {:03}    {}   {:02} / {:03}   {status}",
                    pilot.health,
                    crate::weapon::armory::name(pilot.loadout),
                    pilot.weapon.magazine,
                    pilot.weapon.reserve
                )
            }
            Display::Aim(i) => {
                if let Some(mut fill) = background {
                    fill.set_if_neq(if players[i].alive() {
                        BackgroundColor::default()
                    } else {
                        BackgroundColor(INK)
                    });
                }
                if !players[i].alive() {
                    ink = MINT;
                    format!(
                        "  RETURN IN {}  ",
                        players[i].respawn_ticks.div_ceil(TICKS_PER_SECOND)
                    )
                } else if duel.marker_ticks[i] > 0 {
                    ink = Color::srgb(1., 0.45, 0.1);
                    "x".into()
                } else {
                    if sights.raised(i) { "" } else { "+" }.into()
                }
            }
        };
        if text.0 != next {
            text.0 = next;
        }
        color.set_if_neq(TextColor(ink));
    }
}
