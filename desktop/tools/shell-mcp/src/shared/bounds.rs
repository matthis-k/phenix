//! Where input may go: only into what the person picked.

use super::hyprland::{Area, Bind, Monitor, Scene, Window};
use crate::input::Chord;

/// What the person picked in the share dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Screen(String),
    /// Part of a screen, relative to its corner.
    Region(String, Area),
    /// A window's address.
    Window(String),
    /// Something that takes no input, and why.
    Other(&'static str),
}

const CLOSED: &str = "the shared window is closed";
const LOCKED: &str = "the desktop is locked";

impl Pick {
    /// From the note of `phenix-share-picker`: what the picker printed, and for
    /// a window its address.
    pub fn read(note: &str) -> Option<Self> {
        let mut lines = note.lines();
        // Before the slash are flags.
        let (_, picked) = lines.next()?.split_once("[SELECTION]")?.1.split_once('/')?;
        if let Some(screen) = picked.strip_prefix("screen:") {
            return Some(Self::Screen(screen.into()));
        }
        if picked.starts_with("window:") {
            let address: u64 = lines.next()?.parse().ok().filter(|address| *address != 0)?;
            return Some(Self::Window(format!("0x{address:x}")));
        }
        if let Some(region) = picked.strip_prefix("region:") {
            let (screen, numbers) = region.split_once('@')?;
            let numbers: Vec<i32> = numbers.split(',').map(str::parse).collect::<Result<_, _>>().ok()?;
            let [x, y, width, height] = numbers[..] else {
                return None;
            };
            return Some(Self::Region(screen.into(), Area { x, y, width, height }));
        }
        Some(Self::Other("a shared workspace can only be seen"))
    }

    /// Where it is now.
    pub fn area(&self, scene: &Scene) -> Result<Area, String> {
        match self {
            Self::Screen(name) => Ok(monitor(scene, name)?.area()),
            Self::Region(name, area) => {
                let monitor = monitor(scene, name)?;
                Ok(Area {
                    x: monitor.x + area.x,
                    y: monitor.y + area.y,
                    ..*area
                })
            }
            Self::Window(address) => Ok(window(scene, address)?.area()),
            Self::Other(reason) => Err((*reason).into()),
        }
    }

    /// Whether the mouse reaches the pick at this point of the desktop.
    pub fn allows_mouse(&self, scene: &Scene, at: (i32, i32)) -> Result<(), String> {
        if scene.locked {
            return Err(LOCKED.into());
        }
        if !self.area(scene)?.contains(at) {
            return Err("that is outside what the person shares".into());
        }
        let Self::Window(address) = self else {
            return Ok(());
        };
        let shared = window(scene, address)?;
        if !is_shown(scene, shared) {
            return Err(
                "the shared window is not on a visible workspace; ask the person to bring it to the front".into(),
            );
        }
        let covering = scene.windows.iter().find(|other| {
            other.address != shared.address
                && other.visible
                && is_shown(scene, other)
                && other.area().contains(at)
                && may_be_above(other, shared)
        });
        if let Some(other) = covering {
            return Err(format!("the window {:?} may cover that place", other.title));
        }
        if scene.front.iter().any(|area| area.contains(at)) {
            return Err("a bar, menu or notification covers that place".into());
        }
        Ok(())
    }

    /// Whether the keyboard is with the pick.
    pub fn allows_keys(&self, scene: &Scene) -> Result<(), String> {
        if scene.locked {
            return Err(LOCKED.into());
        }
        let shared = self.area(scene)?;
        let active = scene.active.as_ref();
        let active = active.and_then(|address| scene.windows.iter().find(|window| window.address == *address));
        match (self, active) {
            (Self::Window(address), Some(active)) if active.address == *address => {
                // A launcher takes the keys without being the active window.
                if scene.front.iter().any(|area| area.overlaps(&shared)) {
                    return Err(
                        "a bar, menu or notification is in front of the shared window and may get the keys".into(),
                    );
                }
                Ok(())
            }
            (Self::Window(_), _) => Err("the shared window does not have the keyboard; click it first".into()),
            (_, Some(active)) if !shared.encloses(&active.area()) => {
                Err("the window with the keyboard is not entirely in what the person shares".into())
            }
            _ => Ok(()),
        }
    }
}

fn monitor<'a>(scene: &'a Scene, name: &str) -> Result<&'a Monitor, String> {
    let found = scene.monitors.iter().find(|monitor| monitor.name == name);
    found.ok_or_else(|| "the shared screen is gone".into())
}

fn window<'a>(scene: &'a Scene, address: &str) -> Result<&'a Window, String> {
    let found = scene.windows.iter().find(|window| window.address == address);
    found.ok_or_else(|| CLOSED.into())
}

fn is_shown(scene: &Scene, window: &Window) -> bool {
    let mut open = scene
        .monitors
        .iter()
        .flat_map(|monitor| [&monitor.active_workspace, &monitor.special_workspace]);
    window.pinned
        || open.any(|workspace| !workspace.address.is_empty() && workspace.address == window.workspace.address)
}

/// Hyprland does not tell the order of windows, so this errs on the safe side.
fn may_be_above(other: &Window, shared: &Window) -> bool {
    other.floating || other.fullscreen != 0 || other.workspace.address != shared.workspace.address || !shared.floating
}

/// Whether Hyprland itself, and so the whole desktop, may react to a key.
pub fn triggers(chord: &Chord, binds: &[Bind]) -> bool {
    const SUPER: u32 = 1 << 6;
    let mask = chord.mask();
    let key = chord.key();
    mask & SUPER != 0
        || key.starts_with("XF86")
        || binds.iter().any(|bind| {
            // A key code depends on the keyboard, so it may be any key. The names
            // of punctuation keys are spelled out, such as `comma`.
            let spelled = key.chars().count() == 1
                && !key.chars().all(char::is_alphanumeric)
                && bind.key.len() > 1
                && !bind.key.starts_with("XF86")
                && !bind.key.contains(':');
            bind.modmask == mask
                && (bind.catch_all || bind.keycode != 0 || spelled || bind.key.eq_ignore_ascii_case(&key))
        })
}

#[cfg(test)]
mod tests {
    use super::super::hyprland::Workspace;
    use super::*;
    use crate::input::{chords, text};

    fn window(address: &str, at: (i32, i32), size: (i32, i32), workspace: &str, floating: bool) -> Window {
        Window {
            address: address.into(),
            title: address.into(),
            visible: true,
            at,
            size,
            workspace: Workspace {
                address: workspace.into(),
            },
            floating,
            pinned: false,
            fullscreen: 0,
        }
    }

    /// A bar over two tiled windows and a floating one, and one on another workspace.
    fn scene() -> Scene {
        let monitor = r#"{"name": "eDP-1", "x": 100, "y": 0, "width": 2880, "height": 1800, "scale": 1.5,
            "transform": 0, "activeWorkspace": {"address": "1"}, "specialWorkspace": {"address": ""}}"#;
        Scene {
            locked: false,
            monitors: vec![serde_json::from_str(monitor).unwrap()],
            windows: vec![
                window("0xa", (100, 40), (900, 1160), "1", false),
                window("0xb", (1000, 40), (900, 1160), "1", false),
                window("0xc", (500, 500), (200, 200), "1", true),
                window("0xd", (100, 40), (900, 1160), "2", false),
            ],
            front: vec![Area {
                x: 100,
                y: 0,
                width: 1920,
                height: 40,
            }],
            active: Some("0xa".into()),
        }
    }

    #[test]
    fn reads_the_picker() {
        let region = Area {
            x: 1,
            y: 2,
            width: 30,
            height: 40,
        };
        assert_eq!(
            Pick::read("[SELECTION]/screen:DP-1\n\n"),
            Some(Pick::Screen("DP-1".into()))
        );
        assert_eq!(
            Pick::read("[SELECTION]r/window:7\n4096\n"),
            Some(Pick::Window("0x1000".into()))
        );
        assert_eq!(Pick::read("[SELECTION]/window:7\n0\n"), None);
        assert_eq!(Pick::read("[SELECTION]/window:7\n\n"), None);
        assert_eq!(
            Pick::read("[SELECTION]/region:DP-1@1,2,30,40\n\n"),
            Some(Pick::Region("DP-1".into(), region))
        );
        assert_eq!(Pick::read("[SELECTION]/region:DP-1@1,2,30\n\n"), None);
        assert!(matches!(
            Pick::read("[SELECTION]/workspace-id:3\n\n"),
            Some(Pick::Other(_))
        ));
        assert_eq!(Pick::read(""), None);
    }

    #[test]
    fn the_mouse_stays_in_the_window() {
        let scene = scene();
        let pick = Pick::Window("0xa".into());
        assert_eq!(pick.allows_mouse(&scene, (200, 200)), Ok(()));
        for (at, reason) in [((1100, 200), "outside"), ((600, 600), "0xc"), ((200, 20), "outside")] {
            assert!(pick.allows_mouse(&scene, at).unwrap_err().contains(reason), "{at:?}");
        }
        // The floating window is in front of the tiled ones.
        assert_eq!(Pick::Window("0xc".into()).allows_mouse(&scene, (600, 600)), Ok(()));
        let hidden = Pick::Window("0xd".into()).allows_mouse(&scene, (200, 200));
        assert!(hidden.unwrap_err().contains("workspace"));
        assert!(Pick::Window("0xe".into()).allows_mouse(&scene, (200, 200)).is_err());

        let mut covered = scene.clone();
        covered.front.push(Area {
            x: 150,
            y: 150,
            width: 100,
            height: 100,
        });
        assert!(pick.allows_mouse(&covered, (200, 200)).is_err());
        let locked = Scene { locked: true, ..scene };
        assert!(pick.allows_mouse(&locked, (200, 200)).is_err());
    }

    #[test]
    fn the_mouse_stays_in_the_region() {
        let region = Area {
            x: 10,
            y: 0,
            width: 50,
            height: 50,
        };
        let pick = Pick::Region("eDP-1".into(), region);
        assert_eq!(pick.allows_mouse(&scene(), (110, 0)), Ok(()));
        assert!(pick.allows_mouse(&scene(), (109, 0)).is_err());
        assert!(pick.allows_mouse(&scene(), (160, 0)).is_err());
        let screen = Pick::Screen("eDP-1".into());
        assert_eq!(screen.allows_mouse(&scene(), (2019, 1199)), Ok(()));
        assert!(screen.allows_mouse(&scene(), (2020, 1199)).is_err());
        assert!(Pick::Screen("DP-1".into()).allows_mouse(&scene(), (110, 0)).is_err());
        assert!(Pick::Other("no").allows_mouse(&scene(), (110, 0)).is_err());
    }

    #[test]
    fn keys_stay_in_the_pick() {
        let mut scene = scene();
        assert_eq!(Pick::Window("0xa".into()).allows_keys(&scene), Ok(()));
        assert!(Pick::Window("0xb".into()).allows_keys(&scene).is_err());
        assert_eq!(Pick::Screen("eDP-1".into()).allows_keys(&scene), Ok(()));
        let half = Area {
            x: 0,
            y: 0,
            width: 500,
            height: 1200,
        };
        assert!(Pick::Region("eDP-1".into(), half).allows_keys(&scene).is_err());
        scene.front.push(Area {
            x: 600,
            y: 300,
            width: 800,
            height: 500,
        });
        assert!(Pick::Window("0xa".into()).allows_keys(&scene).is_err());
        scene.locked = true;
        assert!(Pick::Screen("eDP-1".into()).allows_keys(&scene).is_err());
    }

    #[test]
    fn shortcuts_of_the_desktop_are_not_keys_for_a_window() {
        let bind = |modmask, key: &str, keycode| Bind {
            modmask,
            key: key.into(),
            keycode,
            catch_all: false,
        };
        let binds = [
            bind(12, "T", 0),
            bind(8, "comma", 0),
            bind(5, "", 10),
            bind(0, "Print", 0),
        ];
        let refused = |keys: &str| triggers(&chords(keys).unwrap()[0], &binds);
        for keys in ["super+q", "ctrl+alt+t", "alt+,", "ctrl+shift+x", "Print", "VolumeUp"] {
            assert!(refused(keys), "{keys}");
        }
        for keys in ["ctrl+t", "alt+a", "Enter", "ctrl+,", "t"] {
            assert!(!refused(keys), "{keys}");
        }
        assert!(!text("Hello, T!\n")
            .unwrap()
            .iter()
            .any(|chord| triggers(chord, &binds[..3])));
    }
}
