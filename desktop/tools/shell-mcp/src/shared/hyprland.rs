//! Questions to Hyprland. Nothing here changes anything.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

/// In the units of the compositor, which are larger than pixels on a scaled screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    pub fn encloses(&self, other: &Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Workspace {
    pub address: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub name: String,
    pub x: i32,
    pub y: i32,
    width: f64,
    height: f64,
    scale: f64,
    transform: u32,
    pub active_workspace: Workspace,
    pub special_workspace: Workspace,
}

impl Monitor {
    /// Hyprland gives positions after scaling and rotating, but sizes before.
    pub fn area(&self) -> Area {
        let turned = self.transform % 2 == 1;
        let (width, height) = if turned {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        Area {
            x: self.x,
            y: self.y,
            width: (width / self.scale).round() as i32,
            height: (height / self.scale).round() as i32,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Window {
    pub address: String,
    pub title: String,
    pub visible: bool,
    pub at: (i32, i32),
    pub size: (i32, i32),
    pub workspace: Workspace,
    pub floating: bool,
    pub pinned: bool,
    pub fullscreen: u8,
}

impl Window {
    pub fn area(&self) -> Area {
        Area {
            x: self.at.0,
            y: self.at.1,
            width: self.size.0,
            height: self.size.1,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layer {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Layer {
    pub fn area(&self) -> Area {
        Area {
            x: self.x,
            y: self.y,
            width: self.w,
            height: self.h,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Bind {
    pub modmask: u32,
    pub key: String,
    pub keycode: u32,
    pub catch_all: bool,
}

/// Everything that decides where input goes, at one moment.
#[derive(Clone, Debug)]
pub struct Scene {
    pub locked: bool,
    pub monitors: Vec<Monitor>,
    pub windows: Vec<Window>,
    /// Bars, launchers and notifications, which are in front of windows.
    pub front: Vec<Area>,
    /// The address of the window that gets the keys.
    pub active: Option<String>,
}

pub struct Hyprland {
    socket: PathBuf,
}

fn unreadable(e: serde_json::Error) -> String {
    format!("Hyprland's answer is unreadable: {e}")
}

impl Hyprland {
    /// The one this process runs under.
    pub fn current() -> Result<Self, String> {
        let variable = |name| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} is not set; start the agent from a terminal in your Hyprland session"))
        };
        let (run, instance) = (variable("XDG_RUNTIME_DIR")?, variable("HYPRLAND_INSTANCE_SIGNATURE")?);
        Ok(Self {
            socket: run.join("hypr").join(instance).join(".socket.sock"),
        })
    }

    fn ask<T: DeserializeOwned>(&self, question: &str) -> Result<T, String> {
        let answer = self.exchange(&format!("j/{question}"))?;
        serde_json::from_str(&answer).map_err(unreadable)
    }

    fn exchange(&self, request: &str) -> Result<String, String> {
        let exchange = || {
            let mut stream = UnixStream::connect(&self.socket)?;
            stream.set_read_timeout(Some(ANSWER))?;
            stream.set_write_timeout(Some(ANSWER))?;
            stream.write_all(request.as_bytes())?;
            let mut answer = String::new();
            stream.read_to_string(&mut answer)?;
            std::io::Result::Ok(answer)
        };
        exchange().map_err(|e| format!("Hyprland did not answer: {e}"))
    }

    pub fn scene(&self) -> Result<Scene, String> {
        #[derive(Deserialize)]
        struct Lock {
            locked: bool,
        }
        #[derive(Deserialize)]
        struct Active {
            address: Option<String>,
        }
        #[derive(Deserialize)]
        struct Levels {
            levels: BTreeMap<String, Vec<Layer>>,
        }
        // In one request, so that everything is from the same moment.
        let answers = self.exchange("[[BATCH]]j/locked;j/monitors;j/clients;j/layers;j/activewindow")?;
        let mut answers = serde_json::Deserializer::from_str(&answers);
        let lock = Lock::deserialize(&mut answers).map_err(unreadable)?;
        let monitors = Vec::deserialize(&mut answers).map_err(unreadable)?;
        let windows = Vec::deserialize(&mut answers).map_err(unreadable)?;
        let layers = BTreeMap::<String, Levels>::deserialize(&mut answers).map_err(unreadable)?;
        let active = Active::deserialize(&mut answers).map_err(unreadable)?;
        let levels = layers.into_values().flat_map(|monitor| monitor.levels);
        // Background, bottom, top and overlay, from zero.
        let front = levels.filter(|(level, _)| matches!(level.as_str(), "2" | "3"));
        Ok(Scene {
            locked: lock.locked,
            monitors,
            windows,
            front: front.flat_map(|(_, layers)| layers).map(|layer| layer.area()).collect(),
            active: active.address,
        })
    }

    pub fn binds(&self) -> Result<Vec<Bind>, String> {
        self.ask("binds")
    }

    pub fn mouse(&self) -> Result<(i32, i32), String> {
        #[derive(Deserialize)]
        struct Position {
            x: i32,
            y: i32,
        }
        self.ask::<Position>("cursorpos").map(|at| (at.x, at.y))
    }
}
