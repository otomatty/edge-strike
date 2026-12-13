//! キー割り当ての選択、入力待ち、キーボードでのメニュー移動。
use super::{Action, MINT, ROW};
use crate::{
    round::Screen,
    settings::{Bindings, Control},
};
use bevy::{ecs::system::SystemParam, input::keyboard::Key, picking::hover::Hovered, prelude::*};

#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Editor {
    #[default]
    Closed,
    List,
    Waiting(Control),
    Rejected(Control),
}

impl Editor {
    pub fn pending(self) -> Option<Control> {
        match self {
            Self::Waiting(c) | Self::Rejected(c) => Some(c),
            _ => None,
        }
    }

    pub fn menu(
        self,
        rows: &mut Vec<(Action, String)>,
        keys: &Bindings,
        failed: bool,
    ) -> (&'static str, String) {
        for c in Control::ALL {
            let text = if self.pending() == Some(c) {
                "[ PRESS KEY ]"
            } else {
                keys.label(c)
            };
            rows.push((Action::Assign(c), format!("{:<17}{text}", c.title())));
        }
        rows.push((Action::ResetKeys, "RESTORE DEFAULT KEYS".into()));
        rows.push((Action::Back, "BACK".into()));
        let note = match self {
            Self::Waiting(_) => "PRESS A KEY    /    ESC TO CANCEL",
            Self::Rejected(_) => "UNAVAILABLE   /   TRY ANOTHER KEY",
            _ if failed => "SAVE FAILED   /   SESSION ONLY",
            _ => "SELECT A ROW   /   USED KEYS SWAP",
        };
        ("KEY BINDINGS", note.to_owned())
    }
}

pub(super) fn hint(keys: &Bindings, editor: Editor) -> String {
    use Control::*;
    if editor != Editor::Closed {
        return "LETTERS  /  0-9  /  SPACE  /  LEFT CTRL OR SHIFT\nP2 KEYS RESERVED      ESC  BACK"
            .to_owned();
    }
    let movement = [Forward, Left, Back, Right].map(|c| keys.label(c));
    let movement = if movement.iter().all(|k| k.len() == 1) {
        movement.concat()
    } else {
        movement.join("/")
    };
    format!(
        "{movement}  MOVE    LMB  FIRE    {}  RELOAD\n{}  JUMP     {}  RUN     ESC  PAUSE",
        keys.label(Reload),
        keys.label(Jump),
        keys.label(Sprint)
    )
}

// UI を再構築しても同じ行を選択したままにする。ECS のクエリ順には依存しない。
#[derive(Component)]
pub(super) struct Row(pub usize);

#[derive(Default)]
struct Focus {
    page: Option<(Screen, bool)>,
    row: Option<usize>,
}

#[derive(SystemParam)]
pub(super) struct Navigation<'w, 's> {
    pub keys: Res<'w, ButtonInput<KeyCode>>,
    logical: Res<'w, ButtonInput<Key>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    focus: Local<'s, Focus>,
    buttons: Query<
        'w,
        's,
        (
            &'static Action,
            &'static Row,
            &'static Hovered,
            &'static mut BackgroundColor,
        ),
    >,
}

impl Navigation<'_, '_> {
    pub fn enter(&self) -> bool {
        self.keys.just_pressed(KeyCode::Enter) || self.logical.just_pressed(Key::Enter)
    }

    pub fn cancel(&self) -> bool {
        self.keys.just_pressed(KeyCode::Escape) || self.logical.just_pressed(Key::Escape)
    }

    pub fn choose(&mut self, screen: Screen, editor: Editor) -> Option<Action> {
        let page = Some((screen, editor != Editor::Closed));
        if self.focus.page != page {
            self.focus.page = page;
            self.focus.row = None;
        }
        let n = self.buttons.iter().len();
        if n == 0 {
            return None;
        }
        let click = self.mouse.just_pressed(MouseButton::Left);
        let enter = self.enter();
        let selection = self.focus.row;
        if click {
            self.focus.row = None;
        } else if self
            .keys
            .any_just_pressed([KeyCode::ArrowDown, KeyCode::Tab])
            || self.logical.just_pressed(Key::ArrowDown)
        {
            self.focus.row = Some(selection.map_or(0, |i| (i + 1) % n));
        } else if self.keys.just_pressed(KeyCode::ArrowUp)
            || self.logical.just_pressed(Key::ArrowUp)
        {
            self.focus.row = Some((selection.unwrap_or(0) + n - 1) % n);
        }
        let mut action = None;
        for (&a, &Row(index), hovered, mut color) in &mut self.buttons {
            let selected = self.focus.row == Some(index);
            if (click && hovered.0) || (enter && selected) {
                action = Some(a);
            }
            let highlight = selected || (self.focus.row.is_none() && hovered.0);
            let primary = matches!(a, Action::Solo | Action::Resume | Action::Next);
            color.set_if_neq(BackgroundColor(match (primary, highlight) {
                (true, true) => Color::WHITE,
                (true, false) => MINT,
                (false, true) => Color::srgb(0.15, 0.38, 0.42),
                _ => ROW,
            }));
        }
        action
    }
}
