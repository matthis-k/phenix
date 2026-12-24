//! Portable color schemes for authored screens; not tied to local UI appearance.
use canvas_core::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Scheme {
    #[default]
    Neutral,
    Latte,
    Frappe,
    Macchiato,
    Mocha,
}

pub(crate) struct Roles {
    pub(crate) surface: Color,
    pub(crate) panel: Color,
    pub(crate) text: Color,
    pub(crate) outline: Color,
    pub(crate) accent: Color,
}

impl Scheme {
    pub(crate) const ALL: [Self; 5] = [
        Self::Latte, Self::Frappe, Self::Macchiato, Self::Mocha, Self::Neutral,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::Latte => "Catppuccin Latte",
            Self::Frappe => "Catppuccin Frappé",
            Self::Macchiato => "Catppuccin Macchiato",
            Self::Mocha => "Catppuccin Mocha",
        }
    }

    pub(crate) fn roles(self) -> Roles {
        // Catppuccin Palette v1.8.0. Use the same readable blue as the Qt Latte theme.
        let [surface, panel, text, outline, accent]: [u32; 5] = match self {
            Self::Neutral => [0xfafafb, 0xedeff1, 0x393d41, 0x858a8f, 0x858a8f],
            Self::Latte => [0xeff1f5, 0xe6e9ef, 0x4c4f69, 0x7c7f93, 0x1750c5],
            Self::Frappe => [0x303446, 0x292c3c, 0xc6d0f5, 0x626880, 0x8caaee],
            Self::Macchiato => [0x24273a, 0x1e2030, 0xcad3f5, 0x5b6078, 0x8aadf4],
            Self::Mocha => [0x1e1e2e, 0x181825, 0xcdd6f4, 0x585b70, 0x89b4fa],
        };
        let c = |hex: u32| Color((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
        Roles { surface: c(surface), panel: c(panel), text: c(text), outline: c(outline), accent: c(accent) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{handoff, model::Screen, paint};

    #[test]
    fn scheme_switch_updates_defaults_but_preserves_overrides_and_legacy_screens() {
        let mut f=Screen::settings_preset();
        f.root.children[0].style.text=Some([41,122,169]);
        let before=serde_json::from_str::<serde_json::Value>(&handoff(&f).unwrap()).unwrap();
        assert_eq!(before["screen"]["scheme"],"latte");
        assert_eq!(before["resolved_layout"]["elements"][0]["resolved_style"]["fill"],"#EFF1F5");
        f.scheme=Scheme::Mocha;
        let after=serde_json::from_str::<serde_json::Value>(&handoff(&f).unwrap()).unwrap();
        assert_eq!(after["resolved_layout"]["elements"][0]["resolved_style"]["fill"],"#1E1E2E");
        assert_eq!(after["resolved_layout"]["elements"][1]["resolved_style"]["text"],"#297AA9");
        assert_ne!(paint::draw(&f).unwrap().len(),0);
        let mut legacy=serde_json::to_value(&f).unwrap();
        legacy.as_object_mut().unwrap().remove("scheme");
        assert!(serde_json::from_value::<Screen>(legacy).unwrap().scheme==Scheme::Neutral);
    }
}
