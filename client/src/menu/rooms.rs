//! 通信対戦の部屋に参加する。入力中には通信せず、確定した部屋だけを再参加に使う。
use super::{DIM, INK, MINT, ROW, label};
use crate::{
    duel::{Opponent, Room},
    round::Start,
};
use bevy::{
    input_focus::{AutoFocus, FocusCause, InputFocus},
    prelude::*,
    text::{EditableText, FontSize, TextCursorStyle},
    ui_widgets::{SelectAllOnFocus, TextInput},
};
use edge_realtime::Endpoint;

#[derive(Message)]
pub(super) struct Submit;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Code,
    Relay,
}

#[derive(Component)]
pub(super) struct Hint;

const TIP: &str = "USE THE SAME ROOM CODE AS YOUR RIVAL";

pub(super) fn fields(panel: &mut ChildSpawnerCommands, room: Option<&Room>, relay: &Endpoint) {
    let address = room.map(Room::relay).unwrap_or(relay);
    for (field, title, content) in [
        (
            Field::Code,
            "ROOM CODE   /   1-64 CHARACTERS",
            room.map_or("", Room::name),
        ),
        (
            Field::Relay,
            "RELAY   /   USE A TRUSTED ADDRESS",
            address.as_str(),
        ),
    ] {
        panel.spawn(label(title, 2.0, DIM));
        let mut input = panel.spawn((
            field,
            TextInput,
            EditableText {
                max_characters: Some(if field == Field::Code { 128 } else { 320 }),
                ..EditableText::new(content)
            },
            TextLayout::no_wrap(),
            TextFont {
                font_size: FontSize::VMin(2.6),
                ..default()
            },
            TextColor(Color::WHITE),
            TextCursorStyle {
                color: MINT,
                selection_color: MINT,
                selected_text_color: Some(INK),
                unfocused_selection_color: Color::NONE,
                ..default()
            },
            Node {
                width: percent(100),
                padding: UiRect::axes(vmin(1.8), vmin(1.5)),
                border: UiRect::all(vmin(0.2)),
                overflow: Overflow::clip(),
                ..default()
            },
            BorderColor::all(ROW),
            BackgroundColor(INK),
        ));
        if field == Field::Code {
            input.insert(AutoFocus);
        } else {
            input.insert(SelectAllOnFocus);
        }
    }
    panel.spawn((
        Hint,
        label(TIP, 2.0, DIM),
        Node {
            margin: UiRect::bottom(vmin(1.5)),
            ..default()
        },
    ));
}

fn destination(name: &str, url: &str) -> Result<Room, (Field, &'static str)> {
    let room: Room = name
        .parse()
        .map_err(|_| (Field::Code, "ROOM CODE   /   1-64 LETTERS, DIGITS, - OR _"))?;
    let relay = url
        .parse()
        .map_err(|_| (Field::Relay, "USE WSS OR LOCAL WS   /   NO PATH OR QUERY"))?;
    Ok(room.with_relay(relay))
}

// 編集内容が反映されてから読む。同じフレームで最後の文字と Enter が届く場合もある。
pub(super) fn update(
    mut commands: Commands,
    mut submit: MessageReader<Submit>,
    mut starts: MessageWriter<Start>,
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    mut inputs: Query<(Entity, &Field, Ref<EditableText>, &mut BorderColor)>,
    mut hint: Single<(&mut Text, &mut TextColor), With<Hint>>,
) {
    let Some((code, value)) = inputs
        .iter()
        .find(|e| *e.1 == Field::Code)
        .map(|e| (e.0, e.2))
    else {
        return;
    };
    let Some((relay, address)) = inputs
        .iter()
        .find(|e| *e.1 == Field::Relay)
        .map(|e| (e.0, e.2))
    else {
        return;
    };
    if keys.just_pressed(KeyCode::Tab) {
        let next = if focus.get() == Some(code) {
            relay
        } else {
            code
        };
        focus.set(next, FocusCause::Navigated);
    }
    let (text, ink) = &mut *hint;
    let join = submit.read().count() != 0;
    if join || (ink.0 != DIM && (value.is_changed() || address.is_changed())) {
        match destination(&value.value().to_string(), &address.value().to_string()) {
            Ok(room) if join => {
                commands.insert_resource(room);
                starts.write(Start::Duel(Opponent::Online));
                focus.clear();
            }
            Ok(_) => {
                text.0 = TIP.into();
                ink.0 = DIM;
            }
            Err((field, message)) => {
                text.0 = message.into();
                ink.0 = Color::srgb(1., 0.69, 0.47);
                if join {
                    focus.set(
                        if field == Field::Code { code } else { relay },
                        FocusCause::Navigated,
                    );
                }
            }
        }
    }
    for (id, _, _, mut border) in &mut inputs {
        border.set_if_neq(BorderColor::all(if focus.get() == Some(id) {
            MINT
        } else {
            ROW
        }));
    }
}
