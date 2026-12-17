//! デスクトップ版の画面遷移とランタイム設定。
mod districts;
mod duel_hud;
mod loadout;
mod rooms;

use crate::{
    duel::{Opponent, Room, Status},
    input::CursorGrab,
    map::SelectedArena,
    round::{GOAL, Round, Screen, Start, begin},
    settings::{Control, Preferences, PreferredRelay, Settings, ShadowQuality},
    weapon::Weapon,
};
use bevy::{picking::hover::Hovered, prelude::*, text::FontSize, ui::GlobalZIndex};

mod controls;
use controls::{Editor, Navigation, Row};

pub struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveFailed>()
            .init_resource::<Editor>()
            .init_resource::<PreferredRelay>()
            .add_message::<rooms::Submit>()
            .add_systems(
                PostUpdate,
                rooms::update.after(bevy::text::EditableTextSystems),
            )
            .add_systems(
                Update,
                (districts::pick, loadout::pick, actions, configure)
                    .chain()
                    .before(begin),
            )
            .add_systems(
                PostUpdate,
                duel_hud::ally
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Prepare),
            )
            .add_systems(
                PostUpdate,
                (draw, scoreboard, duel_hud::update, duel_hud::meters::update)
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
    Rooms,
    Join,
    Next,
    Options,
    Back,
    Resume,
    Quit,
    Fov,
    Sensitivity,
    Volume,
    CpuLevel,
    Fps,
    Invert,
    Vsync,
    Fullscreen,
    Shadows,
    Keys,
    Assign(Control),
    ResetKeys,
}
impl Action {
    fn primary(self) -> bool {
        matches!(self, Self::Solo | Self::Resume | Self::Next | Self::Join)
    }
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
    mut nav: Navigation,
    mut editor: ResMut<Editor>,
    mut round: ResMut<Round>,
    mut grab: ResMut<CursorGrab>,
    (mut starts, mut submit): (MessageWriter<Start>, MessageWriter<rooms::Submit>),
    mut exit: MessageWriter<AppExit>,
    mut settings: ResMut<Settings>,
) {
    use Action::*;
    if let Some(control) = editor.pending() {
        if nav.cancel() {
            *editor = Editor::List;
            return;
        }
        let mut pressed = nav.keys.get_just_pressed();
        if let Some(&key) = pressed.next() {
            let mut keys = settings.controls.bindings;
            *editor = if pressed.next().is_none() && keys.assign(control, key) {
                if keys != settings.controls.bindings {
                    settings.controls.bindings = keys;
                }
                Editor::List
            } else {
                Editor::Rejected(control)
            };
            return;
        }
    }
    let mut action = nav.choose(round.screen, *editor);
    if nav.enter() && action.is_none() {
        action = Some(match round.screen {
            Screen::Home => Solo,
            Screen::Network => Join,
            Screen::Pause => Resume,
            Screen::Handoff => Next,
            Screen::Options => Back,
            Screen::Results => replay(&round),
            Screen::Playing => return,
        });
    } else if nav.cancel()
        && matches!(
            round.screen,
            Screen::Network | Screen::Options | Screen::Results
        )
    {
        action = Some(Back);
    }
    let Some(a) = action else { return };
    if a == Back && *editor != Editor::Closed {
        *editor = Editor::Closed;
        return;
    }
    match a {
        Solo => {
            starts.write(Start::Solo);
        }
        Rooms => {
            round.return_home();
            round.screen = Screen::Network;
        }
        Join => {
            submit.write(rooms::Submit);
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
        CpuLevel => settings.cpu_level = settings.cpu_level.next(),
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
        Keys => *editor = Editor::List,
        Assign(control) => *editor = Editor::Waiting(control),
        ResetKeys => {
            settings.controls.bindings = default();
            *editor = Editor::List;
        }
        Vsync => settings.graphics.vsync = !settings.graphics.vsync,
        Fullscreen => settings.graphics.fullscreen = !settings.graphics.fullscreen,
        Shadows => {
            settings.graphics.shadow_quality = match settings.graphics.shadow_quality {
                ShadowQuality::Off => ShadowQuality::Low,
                ShadowQuality::Low => ShadowQuality::High,
                ShadowQuality::High => ShadowQuality::Off,
            };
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
    path: Option<Res<Preferences>>,
    mut failed: ResMut<SaveFailed>,
    mut previous: Local<Option<Settings>>,
) {
    if !settings.is_changed() {
        return;
    }
    let Some(before) = previous.as_ref() else {
        *previous = Some(settings.clone());
        return;
    };
    let Some(path) = path else { return };
    failed.0 = match path.save_changes(before, &settings) {
        Ok(()) => {
            *previous = Some(settings.clone());
            false
        }
        Err(error) => {
            warn!("設定を保存できませんでした ({}): {error}", path.0.display());
            true
        }
    };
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

type OverlayState<'w, 's> = (
    Local<'s, Option<(Screen, bool)>>,
    Res<'w, SaveFailed>,
    Res<'w, SelectedArena>,
    Res<'w, crate::weapon::Loadout>,
    Option<Res<'w, crate::duel::ReadyFrames>>,
);

fn draw(
    mut commands: Commands,
    assets: Res<AssetServer>,
    (round, weapon): (Res<Round>, Res<Weapon>),
    (settings, editor): (Res<Settings>, Res<Editor>),
    (room, relay): (Option<Res<Room>>, Res<PreferredRelay>),
    old: Query<Entity, With<Overlay>>,
    (mut previous, failed, area, loadout, frames): OverlayState,
) {
    use Action::*;
    let loading = round.loading(frames.as_deref());
    let state = (round.screen, loading);
    if *previous == Some(state)
        && !settings.is_changed()
        && !editor.is_changed()
        && !area.is_changed()
        && !loadout.is_changed()
    {
        return;
    }
    *previous = Some(state);
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if round.screen == Screen::Playing && !loading {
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
                (Solo, "PLAY SOLO   /   PRACTICE RANGE".into()),
                (
                    Duel(Opponent::Cpu),
                    format!("DUEL   /   VS CPU    {}", settings.cpu_level.label()),
                ),
                (Duel(Opponent::Local), "DUEL   /   SPLIT SCREEN".into()),
                (Rooms, "NETWORK   /   1v1 OR 2v2".into()),
                (Versus, "TWO PLAYERS   /   TAKE TURNS".into()),
                (Options, "SETTINGS".into()),
                (Quit, "QUIT".into()),
            ]);
            (
                "EDGE STRIKE",
                format!("60 SEC   /   {GOAL} TARGETS   /   BEST {:02}", round.best),
            )
        }
        Screen::Network => {
            rows.extend([(Join, "JOIN ROOM".into()), (Back, "MAIN MENU".into())]);
            (
                "NETWORK",
                format!("{}  /  60 SEC  /  FIRST TO 5", area.title()),
            )
        }
        Screen::Options if *editor != Editor::Closed => {
            editor.menu(&mut rows, &settings.controls.bindings, failed.0)
        }
        Screen::Options => {
            let on_off = |value: bool| if value { "ON" } else { "OFF" };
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
                    format!("INVERT Y         {}", on_off(settings.controls.invert_y)),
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
                    Vsync,
                    format!("VSYNC            {}", on_off(settings.graphics.vsync)),
                ),
                (
                    Fullscreen,
                    format!("FULLSCREEN       {}", on_off(settings.graphics.fullscreen)),
                ),
                (
                    Shadows,
                    format!("SHADOWS          {:?}", settings.graphics.shadow_quality)
                        .to_uppercase(),
                ),
                (
                    Volume,
                    format!("VOLUME           {}%", settings.audio.volume),
                ),
                (
                    CpuLevel,
                    format!("CPU LEVEL        {}", settings.cpu_level.label()),
                ),
                (Keys, "KEY BINDINGS    >".into()),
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
            if round
                .duel()
                .is_some_and(|duel| duel.opponent == Opponent::Online)
            {
                rows[0].1 = "REJOIN ROOM".into();
                rows.insert(1, (Rooms, "EDIT ROOM".into()));
            }
            let detail = match (round.duel(), round.first()) {
                (Some(duel), _) => match duel.network_status() {
                    Some(Status::Unavailable) => {
                        "CHECK RELAY, MAP AND MODE   /   ROOM MAY BE FULL".into()
                    }
                    Some(Status::Interrupted) => "NO MATCH DATA   /   REJOIN TO RETRY".into(),
                    Some(Status::Abandoned) => "PLAYER LEFT OR TIMED OUT".into(),
                    _ if !duel.recent_scores().is_empty() => format!(
                        "{}\n\nRECENT POINTS    /    TIME LEFT\n{}",
                        duel_hud::scores(duel),
                        duel.recent_scores(),
                    ),
                    _ => duel_hud::scores(duel),
                },
                (_, Some(first)) => format!("P1   {first:02}      /      P2   {:02}", round.score),
                _ => format!(
                    "{} TARGETS   /   {}% ACCURACY",
                    round.score,
                    u64::from(round.hits) * 100 / weapon.state.shots_fired.max(1)
                ),
            };
            (round.outcome(), detail)
        }
        Screen::Playing => (
            "LOADING",
            round.duel().map_or_else(
                || "PREPARING THE HARBOR".into(),
                |game| format!("PREPARING  /  {}", SelectedArena(game.arena).title()),
            ),
        ),
    };
    let preview = if matches!(round.screen, Screen::Home | Screen::Network) {
        *area
    } else {
        round
            .duel()
            .map_or_else(SelectedArena::default, |game| SelectedArena(game.arena))
    };
    let background = ImageNode {
        image_mode: bevy::ui::widget::NodeImageMode::Stretch,
        ..ImageNode::new(assets.load(preview.artwork()))
    };
    let root = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        ..default()
    };
    let compact = rows.len() > 7;
    let panel = Node {
        width: vmin(68),
        flex_shrink: 0.,
        height: percent(100),
        padding: UiRect::horizontal(vmin(6)),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        row_gap: vmin(if compact { 1.0 } else { 1.4 }),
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
                panel.spawn(label("///   TIDAL CITY     /     COASTLINE", 2.2, MINT));
                panel.spawn(label(heading, 7.6, Color::WHITE));
                panel.spawn((
                    label(note, 2.15, DIM),
                    Node {
                        margin: UiRect::bottom(vmin(2.4)),
                        ..default()
                    },
                ));
                if round.screen == Screen::Network {
                    rooms::fields(panel, room.as_deref(), &relay.0);
                }
                for (index, (action, title)) in rows.into_iter().enumerate() {
                    let primary = action.primary();
                    let button = Node {
                        width: percent(100),
                        height: vmin(if compact { 5.4 } else { 6.8 }),
                        align_items: AlignItems::Center,
                        padding: UiRect::left(vmin(2.3)),
                        ..default()
                    };
                    let fill = BackgroundColor(if primary { MINT } else { ROW });
                    let ink = if primary { INK } else { Color::WHITE };
                    panel
                        .spawn((action, Row(index), Hovered::default(), fill, button))
                        .with_child(label(title, 2.45, ink));
                }
                let help = &controls::hint(&settings.controls.bindings, *editor);
                let hint = if round.screen == Screen::Network {
                    "TAB  SWITCH FIELD    ENTER  JOIN    ESC  BACK"
                } else {
                    duel_hud::control_hint(&round, help)
                };
                panel.spawn((
                    label(hint, 1.9, DIM),
                    Node {
                        margin: UiRect::top(vmin(2.5)),
                        ..default()
                    },
                ));
            });
            if round.screen == Screen::Home {
                districts::picker(root, *area, *loadout);
            }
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
