//! キーボード操作。保存形式には Bevy の内部名や列挙順を含めない。
use bevy::prelude::KeyCode::{self, *};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub enum Control {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sprint,
    Crouch,
    Reload,
    Prone,
}

impl Control {
    pub const ALL: [Self; 9] = [
        Self::Forward,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Jump,
        Self::Sprint,
        Self::Crouch,
        Self::Reload,
        Self::Prone,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Forward => "FORWARD",
            Self::Back => "BACKWARD",
            Self::Left => "MOVE LEFT",
            Self::Right => "MOVE RIGHT",
            Self::Jump => "JUMP",
            Self::Sprint => "SPRINT",
            Self::Crouch => "CROUCH",
            Self::Reload => "RELOAD",
            Self::Prone => "PRONE",
        }
    }
}

type Names = BTreeMap<Control, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Names", into = "Names")]
pub struct Bindings([KeyCode; Control::ALL.len()]);

impl Default for Bindings {
    fn default() -> Self {
        Self([
            KeyW,
            KeyS,
            KeyA,
            KeyD,
            Space,
            ShiftLeft,
            ControlLeft,
            KeyR,
            KeyZ,
        ])
    }
}

// 2人目の操作、メニューの決定・取消、OS のショートカットは割り当てから外す。
const KEYS: &[(KeyCode, &str)] = &[
    (KeyA, "A"),
    (KeyB, "B"),
    (KeyC, "C"),
    (KeyD, "D"),
    (KeyE, "E"),
    (KeyF, "F"),
    (KeyG, "G"),
    (KeyH, "H"),
    (KeyP, "P"),
    (KeyQ, "Q"),
    (KeyR, "R"),
    (KeyS, "S"),
    (KeyT, "T"),
    (KeyV, "V"),
    (KeyW, "W"),
    (KeyX, "X"),
    (KeyY, "Y"),
    (KeyZ, "Z"),
    (Digit0, "0"),
    (Digit1, "1"),
    (Digit2, "2"),
    (Digit3, "3"),
    (Digit4, "4"),
    (Digit5, "5"),
    (Digit6, "6"),
    (Digit7, "7"),
    (Digit8, "8"),
    (Digit9, "9"),
    (Space, "SPACE"),
    (ControlLeft, "CTRL"),
    (ShiftLeft, "SHIFT"),
];

impl Bindings {
    pub fn key(&self, control: Control) -> KeyCode {
        self.0[control as usize]
    }

    pub(crate) fn label(&self, control: Control) -> &'static str {
        KEYS.iter()
            .find(|(code, _)| *code == self.key(control))
            .expect("割り当て可能なキーだけを保存する")
            .1
    }

    pub(crate) fn use_crouch_alias(&self) -> bool {
        self.key(Control::Crouch) == ControlLeft && !self.0.contains(&KeyC)
    }

    /// 既に使っているキーを指定したら2つの操作を交換する。
    pub fn assign(&mut self, control: Control, code: KeyCode) -> bool {
        if !KEYS.iter().any(|&(key, _)| code == key) {
            return false;
        }
        let index = control as usize;
        if let Some(other) = self.0.iter().position(|&key| code == key) {
            self.0.swap(index, other);
        } else {
            self.0[index] = code;
        }
        true
    }
}

impl TryFrom<Names> for Bindings {
    type Error = &'static str;

    fn try_from(names: Names) -> Result<Self, Self::Error> {
        let mut bindings = Self::default();
        let legacy = !names.contains_key(&Control::Prone);
        for (control, name) in names {
            let &(key, _) = KEYS
                .iter()
                .find(|(_, label)| name == *label)
                .ok_or("割り当てに使えないキーです")?;
            bindings.0[control as usize] = key;
        }
        // 旧版で Z を使っていた場合、既存の割り当てを保って空きキーを選ぶ。
        if legacy && bindings.0[..Control::Prone as usize].contains(&KeyZ) {
            bindings.0[Control::Prone as usize] =
                [KeyX, KeyV, KeyB, KeyG, KeyH, KeyQ, KeyE, KeyF, KeyT]
                    .into_iter()
                    .find(|k| !bindings.0.contains(k))
                    .ok_or("伏せに使えるキーがありません")?;
        }
        for (i, code) in bindings.0.iter().enumerate() {
            if bindings.0[..i].contains(code) {
                return Err("同じキーに複数の操作が割り当てられています");
            }
        }
        Ok(bindings)
    }
}

impl From<Bindings> for Names {
    fn from(bindings: Bindings) -> Self {
        Control::ALL
            .into_iter()
            .map(|c| (c, bindings.label(c).into()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_prone_preserves_existing_z_bindings() {
        let keys: Bindings = ron::from_str(r#"{Forward:"Z", Reload:"X"}"#).unwrap();
        assert_eq!(keys.key(Control::Forward), KeyZ);
        assert_eq!(keys.key(Control::Reload), KeyX);
        assert_eq!(keys.key(Control::Prone), KeyV);
        assert_eq!(
            ron::from_str::<Bindings>(&ron::to_string(&keys).unwrap()).unwrap(),
            keys
        );
    }

    #[test]
    fn conflicting_keys_swap_and_reserved_keys_do_not_change_anything() {
        let mut keys = Bindings::default();
        assert!(keys.assign(Control::Forward, KeyR));
        assert_eq!(keys.key(Control::Reload), KeyW);
        let swapped = keys;
        for key in [
            Escape, Enter, ArrowUp, ShiftRight, KeyI, KeyJ, KeyK, KeyL, KeyU, KeyO, KeyN, KeyM,
        ] {
            assert!(!keys.assign(Control::Jump, key));
            assert_eq!(keys, swapped);
        }
        assert_eq!(
            ron::from_str::<Bindings>(&ron::to_string(&keys).unwrap()).unwrap(),
            keys
        );
    }

    #[test]
    fn saved_mapping_rejects_unsupported_keys_and_duplicates() {
        for invalid in [
            r#"{Forward: "U"}"#,
            r#"{Forward: "SPACE"}"#,
            r#"{Jump: "1", Sprint: "1"}"#,
        ] {
            assert!(ron::from_str::<Bindings>(invalid).is_err());
        }
        let mapping = ron::from_str::<Bindings>(r#"{Jump: "F"}"#).unwrap();
        assert_eq!(mapping.key(Control::Jump), KeyF);
        assert_eq!(mapping.key(Control::Reload), KeyR);
    }
}
