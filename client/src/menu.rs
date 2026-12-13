//! デスクトップ版の画面遷移とランタイム設定。
mod duel_hud;

use crate::{
    duel::Opponent,
    input::CursorGrab,
    player::PlayerCamera,
    round::{GOAL, Round, Screen, Start, begin},
    settings::{Choices, Preferences, Settings},
    weapon::Weapon,
};
use bevy::{picking::hover::Hovered, prelude::*, text::FontSize, ui::GlobalZIndex};

pub struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveFailed>()
            .add_systems(Update, (actions, configure).chain().before(begin))
            .add_systems(
                PostUpdate,
                (draw, scoreboard, duel_hud::update)
                    .chain()
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

#[derive(Resource, Default)]
struct SaveFailed(bool);
#[derive(Component)]
struct Overlay;
#[derive(Component)]
struct Scoreboard;
#[derive(Component, Clone, Copy, PartialEq)]
enum Action {
    Solo,
    Versus,
    Duel(Opponent),
    Next,
    Options,
    Back,
    Resume,
    Quit,
    Fov,
    Sensitivity,
    Volume,
    Fps,
    Invert,
}
const INK: Color = Color::srgb(0.02, 0.075, 0.12);
const MINT: Color = Color::srgb(0.24, 0.96, 0.83);
const DIM: Color = Color::srgb(0.73, 0.81, 0.86);
const ROW: Color = Color::srgb(0.10, 0.18, 0.23);

fn replay(round: &Round) -> Action {
    if let Some(duel) = round.duel() {
        Action::Duel(duel.opponent)
    } else if round.turns() {
        Action::Versus
    } else {
        Action::Solo
    }
}

fn actions(
    mut buttons: Query<(&Action, &Hovered, &mut BackgroundColor)>,
    (mouse, keys): (Res<ButtonInput<MouseButton>>, Res<ButtonInput<KeyCode>>),
    mut round: ResMut<Round>,
    mut grab: ResMut<CursorGrab>,
    mut starts: MessageWriter<Start>,
    mut exit: MessageWriter<AppExit>,
    mut settings: ResMut<Settings>,
) {
    use Action::*;
    let mut action = None;
    for (&a, hovered, mut color) in &mut buttons {
        if hovered.0 && mouse.just_pressed(MouseButton::Left) {
            action = Some(a);
        }
        let primary = matches!(a, Solo | Resume | Next);
        color.set_if_neq(BackgroundColor(match (primary, hovered.0) {
            (true, true) => Color::WHITE,
            (true, false) => MINT,
            (false, true) => Color::srgb(0.15, 0.38, 0.42),
            _ => ROW,
        }));
    }
    if keys.just_pressed(KeyCode::Enter) {
        action = Some(match round.screen {
            Screen::Home => Solo,
            Screen::Pause => Resume,
            Screen::Handoff => Next,
            Screen::Options => Back,
            Screen::Results => replay(&round),
            Screen::Playing => return,
        });
    } else if keys.just_pressed(KeyCode::Escape)
        && matches!(round.screen, Screen::Options | Screen::Results)
    {
        action = Some(Back);
    }
    let Some(a) = action else { return };
    match a {
        Solo => {
            starts.write(Start::Solo);
        }
        Duel(opponent) => {
            starts.write(Start::Duel(opponent));
        }
        Versus => {
            starts.write(Start::Versus);
        }
        Next => {
            starts.write(Start::Next);
        }
        Quit => {
            exit.write(AppExit::Success);
        }
        Resume => {
            round.screen = Screen::Playing;
            grab.0 = true;
        }
        Options => round.screen = Screen::Options,
        Back => round.return_home(),
        Volume => settings.audio.volume = (settings.audio.volume + 10) % 110,
        Invert => settings.controls.invert_y = !settings.controls.invert_y,
        Fov => {
            let f = settings.graphics.fov_degrees;
            settings.graphics.fov_degrees = if f >= 110. { 60. } else { f + 5. };
        }
        Sensitivity => {
            let s = settings.controls.mouse_sensitivity;
            settings.controls.mouse_sensitivity = if s >= 0.0059 { 0.001 } else { s + 0.0005 };
        }
        Fps => {
            settings.graphics.fps_limit = match settings.graphics.fps_limit {
                30 => 60,
                60 => 120,
                120 => 0,
                _ => 30,
            }
        }
    }
}

fn configure(
    settings: Res<Settings>,
    mut camera: Single<&mut Projection, With<PlayerCamera>>,
    path: Option<Res<Preferences>>,
    mut failed: ResMut<SaveFailed>,
) {
    if !settings.is_changed() || settings.is_added() {
        return;
    }
    if let Projection::Perspective(p) = &mut **camera {
        p.fov = settings.graphics.fov_degrees.to_radians();
    }
    let Some(path) = path else { return };
    let choices = Choices {
        fov: Some(settings.graphics.fov_degrees),
        fps: Some(settings.graphics.fps_limit),
        sensitivity: Some(settings.controls.mouse_sensitivity),
        invert: Some(settings.controls.invert_y),
        volume: Some(settings.audio.volume),
    };
    failed.0 = path.save(&choices).is_err();
}

fn label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::VMin(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

fn draw(
    mut commands: Commands,
    assets: Res<AssetServer>,
    round: Res<Round>,
    settings: Res<Settings>,
    weapon: Res<Weapon>,
    old: Query<Entity, With<Overlay>>,
    (mut previous, failed): (Local<Option<Screen>>, Res<SaveFailed>),
) {
    use Action::*;
    if *previous == Some(round.screen) && !settings.is_changed() {
        return;
    }
    *previous = Some(round.screen);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if round.screen == Screen::Playing {
        if let Some(duel) = round.duel() {
            duel_hud::spawn(&mut commands, duel);
            return;
        }
        commands.spawn((
            Overlay,
            Scoreboard,
            GlobalZIndex(5),
            label("", 2.8, Color::WHITE),
            BackgroundColor(Color::srgba(0.01, 0.05, 0.09, 0.86)),
            Node {
                position_type: PositionType::Absolute,
                left: vw(2),
                top: vh(3),
                padding: UiRect::axes(vmin(2), vmin(1)),
                ..default()
            },
        ));
        return;
    }
    let mut rows = Vec::new();
    let (heading, note) = match round.screen {
        Screen::Home => {
            rows.extend([
                (Solo, "PLAY SOLO".into()),
                (Duel(Opponent::Cpu), "DUEL   /   VS CPU".into()),
                (Duel(Opponent::Local), "DUEL   /   SPLIT SCREEN".into()),
                (Versus, "TWO PLAYERS   /   TAKE TURNS".into()),
                (Options, "SETTINGS".into()),
                (Quit, "QUIT".into()),
            ]);
            (
                "EDGE STRIKE",
                format!("60 SEC   /   {GOAL} TARGETS   /   BEST {:02}", round.best),
            )
        }
        Screen::Options => {
            let fps = settings.graphics.fps_limit;
            rows.extend([
                (
                    Sensitivity,
                    format!(
                        "SENSITIVITY      {:.4}",
                        settings.controls.mouse_sensitivity
                    ),
                ),
                (
                    Invert,
                    format!(
                        "INVERT Y         {}",
                        if settings.controls.invert_y {
                            "ON"
                        } else {
                            "OFF"
                        }
                    ),
                ),
                (
                    Fov,
                    format!("FIELD OF VIEW    {:.0}", settings.graphics.fov_degrees),
                ),
                (
                    Fps,
                    format!(
                        "FPS LIMIT        {}",
                        if fps == 0 {
                            "OFF".into()
                        } else {
                            fps.to_string()
                        }
                    ),
                ),
                (
                    Volume,
                    format!("VOLUME           {}%", settings.audio.volume),
                ),
                (Back, "BACK".into()),
            ]);
            (
                "SETTINGS",
                if failed.0 {
                    "SAVE FAILED   /   SESSION ONLY"
                } else {
                    "CLICK TO CYCLE   /   AUTO SAVE"
                }
                .into(),
            )
        }
        Screen::Pause => {
            rows.extend([(Resume, "RESUME".into()), (Back, "END MATCH".into())]);
            (
                "PAUSED",
                round.duel().map_or_else(
                    || {
                        format!(
                            "{} TARGETS    /    {} SECONDS LEFT",
                            round.score,
                            round.seconds()
                        )
                    },
                    |duel| {
                        format!(
                            "{}   /   {} SEC LEFT",
                            duel_hud::scores(duel),
                            round.seconds()
                        )
                    },
                ),
            )
        }
        Screen::Handoff => {
            rows.extend([(Next, "START PLAYER 2".into()), (Back, "MAIN MENU".into())]);
            (
                "SWITCH",
                format!("P1   {:02} TARGETS     /     PASS THE MOUSE", round.score),
            )
        }
        Screen::Results => {
            rows.extend([
                (replay(&round), "PLAY AGAIN".into()),
                (Back, "MAIN MENU".into()),
            ]);
            let detail = match (round.duel(), round.first()) {
                (Some(duel), _) => duel_hud::scores(duel),
                (_, Some(first)) => format!("P1   {first:02}      /      P2   {:02}", round.score),
                _ => format!(
                    "{} TARGETS   /   {}% ACCURACY",
                    round.score,
                    u64::from(round.hits) * 100 / weapon.state.shots_fired.max(1)
                ),
            };
            (round.outcome(), detail)
        }
        Screen::Playing => unreachable!(),
    };
    let background = ImageNode {
        image_mode: bevy::ui::widget::NodeImageMode::Stretch,
        ..ImageNode::new(assets.load("desktop/port.png"))
    };
    let root = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        ..default()
    };
    let panel = Node {
        width: vmin(68),
        height: percent(100),
        padding: UiRect::horizontal(vmin(6)),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        row_gap: vmin(1.4),
        ..default()
    };
    let backdrop = BackgroundColor(Color::srgba(0.013, 0.053, 0.09, 0.94));
    commands
        .spawn((
            Overlay,
            GlobalZIndex(10),
            background,
            BackgroundColor(INK),
            root,
        ))
        .with_children(|root| {
            root.spawn((backdrop, panel)).with_children(|panel| {
                panel.spawn(label("///   TIDAL PORT     +     RANGE 01", 2.2, MINT));
                panel.spawn(label(heading, 7.6, Color::WHITE));
                panel.spawn((
                    label(note, 2.15, DIM),
                    Node {
                        margin: UiRect::bottom(vmin(2.4)),
                        ..default()
                    },
                ));
                for (action, title) in rows {
                    let primary = matches!(action, Solo | Resume | Next);
                    let button = Node {
                        width: percent(100),
                        height: vmin(6.8),
                        align_items: AlignItems::Center,
                        padding: UiRect::left(vmin(2.3)),
                        ..default()
                    };
                    let fill = BackgroundColor(if primary { MINT } else { ROW });
                    let ink = if primary { INK } else { Color::WHITE };
                    panel
                        .spawn((action, Hovered::default(), fill, button))
                        .with_child(label(title, 2.45, ink));
                }
                let help = if round.duel().is_some_and(|s| s.opponent == Opponent::Local)
                    && round.screen != Screen::Home
                {
                    "P2   ARROWS  MOVE    IJKL  LOOK    U  FIRE\nO  RELOAD    N  JUMP    OR USE A GAMEPAD"
                } else { concat!(
                    "WASD  MOVE     LMB  FIRE     R  RELOAD\n",
                    "SPACE  JUMP     SHIFT  RUN     ESC  PAUSE"
                ) };
                panel.spawn((
                    label(help, 1.9, DIM),
                    Node {
                        margin: UiRect::top(vmin(2.5)),
                        ..default()
                    },
                ));
            });
        });
}

fn scoreboard(round: Res<Round>, mut text: Single<&mut Text, With<Scoreboard>>) {
    let player = if round.first().is_some() {
        "P2"
    } else if round.turns() {
        "P1"
    } else {
        "SOLO"
    };
    let goal = round.first().map_or(GOAL, |first| first + 1);
    let score = if round.turns() && round.first().is_none() {
        format!("{:02}", round.score)
    } else {
        format!("{:02} / {goal:02}", round.score)
    };
    let seconds = round.seconds();
    let next = format!(
        "{player}    {}:{:02}    {score}    {}",
        seconds / 60,
        seconds % 60,
        round.feedback
    );
    if text.0 != next {
        text.0 = next;
    }
}
