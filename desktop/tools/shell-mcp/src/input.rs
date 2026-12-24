//! A keyboard and a mouse that exist only for one compositor.
//!
//! They stay connected for the whole session: a mouse that is unplugged takes
//! its hover with it.

use std::io::{Seek, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_registry, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

/// The mouse rests about as long as with a quick person.
const PRESS: Duration = Duration::from_millis(12);
/// One notch of a mouse wheel, in the unit of the protocol.
const NOTCH: f64 = 15.0;
/// XKB key codes are eight above the ones on the wire.
const XKB_OFFSET: usize = 8;
/// XKB key codes end at 255.
const MOST_KEYS: usize = 240;

#[derive(Clone, Copy)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    /// From linux/input-event-codes.h.
    fn code(self) -> u32 {
        match self {
            Self::Left => 0x110,
            Self::Right => 0x111,
            Self::Middle => 0x112,
        }
    }
}

struct Modifier {
    names: &'static [&'static str],
    symbol: &'static str,
    /// The bit of the real modifier in XKB's fixed order.
    mask: u32,
}

const MODIFIERS: [Modifier; 4] = [
    Modifier {
        names: &["shift"],
        symbol: "Shift_L",
        mask: 1,
    },
    Modifier {
        names: &["ctrl", "control"],
        symbol: "Control_L",
        mask: 1 << 2,
    },
    Modifier {
        names: &["alt"],
        symbol: "Alt_L",
        mask: 1 << 3,
    },
    Modifier {
        names: &["super", "meta"],
        symbol: "Super_L",
        mask: 1 << 6,
    },
];

/// Names people use for keys, and what XKB calls them.
const KEYS: [(&str, &str); 24] = [
    ("enter", "Return"),
    ("return", "Return"),
    ("escape", "Escape"),
    ("esc", "Escape"),
    ("tab", "Tab"),
    ("backspace", "BackSpace"),
    ("delete", "Delete"),
    ("insert", "Insert"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "Prior"),
    ("pagedown", "Next"),
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
    ("right", "Right"),
    ("space", "space"),
    ("print", "Print"),
    ("menu", "Menu"),
    ("volumeup", "XF86AudioRaiseVolume"),
    ("volumedown", "XF86AudioLowerVolume"),
    ("mute", "XF86AudioMute"),
    ("play", "XF86AudioPlay"),
    ("plus", "plus"),
];

/// One key press with the modifiers held during it.
#[derive(Debug, PartialEq, Eq)]
pub struct Chord {
    modifiers: Vec<usize>,
    symbol: String,
}

impl Chord {
    /// The modifiers, in the bits of XKB's fixed order.
    pub fn mask(&self) -> u32 {
        self.modifiers
            .iter()
            .fold(0, |mask, &modifier| mask | MODIFIERS[modifier].mask)
    }

    /// The character, or XKB's name of the key.
    pub fn key(&self) -> String {
        let code = self
            .symbol
            .strip_prefix('U')
            .and_then(|code| u32::from_str_radix(code, 16).ok());
        match code.and_then(char::from_u32) {
            Some(c) => c.into(),
            None => self.symbol.clone(),
        }
    }
}

fn character(c: char) -> Result<String, String> {
    match c {
        '\n' => Ok("Return".into()),
        '\t' => Ok("Tab".into()),
        ' ' => Ok("space".into()),
        c if c.is_control() => Err(format!("{c:?} is not a key")),
        c => Ok(format!("U{:04X}", c as u32)),
    }
}

/// `ctrl+shift+Tab`, `Escape`, `a`. Several are separated by spaces.
pub fn chords(text: &str) -> Result<Vec<Chord>, String> {
    let chords: Vec<Chord> = text.split_whitespace().map(chord).collect::<Result<_, _>>()?;
    if chords.is_empty() {
        return Err("name at least one key".into());
    }
    Ok(chords)
}

fn chord(text: &str) -> Result<Chord, String> {
    let mut parts: Vec<&str> = text.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let modifiers = parts
        .iter()
        .map(|part| {
            let part = part.to_lowercase();
            MODIFIERS
                .iter()
                .position(|modifier| modifier.names.contains(&part.as_str()))
                .ok_or_else(|| format!("`{part}` in `{text}` is not a modifier; use shift, ctrl, alt or super"))
        })
        .collect::<Result<_, _>>()?;
    let lower = key.to_lowercase();
    let mut characters = key.chars();
    let symbol = match (characters.next(), characters.next()) {
        (Some(c), None) => character(c)?,
        _ => match KEYS.iter().find(|(name, _)| *name == lower) {
            Some((_, symbol)) => (*symbol).to_owned(),
            None => match lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                Some(n @ 1..=24) => format!("F{n}"),
                _ => {
                    let names = KEYS.map(|(name, _)| name).join(", ");
                    return Err(format!(
                        "`{key}` is not a key; use a character, f1 to f24, or one of {names}"
                    ));
                }
            },
        },
    };
    Ok(Chord { modifiers, symbol })
}

/// Text as key presses. The keyboard has a key for every character in it.
pub fn text(text: &str) -> Result<Vec<Chord>, String> {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| {
            character(c).map(|symbol| Chord {
                modifiers: vec![],
                symbol,
            })
        })
        .collect()
}

/// A keyboard with exactly these keys, the modifiers first.
fn keymap(symbols: &[&str]) -> String {
    let (mut codes, mut keys) = (String::new(), String::new());
    for (index, symbol) in symbols.iter().enumerate() {
        let name = index + 1;
        codes += &format!("<K{name}> = {};\n", name + XKB_OFFSET);
        keys += &format!("key <K{name}> {{[{symbol}]}};\n");
    }
    format!(
        "xkb_keymap {{\n\
         xkb_keycodes \"shell-mcp\" {{ minimum = 8; maximum = 255;\n{codes}}};\n\
         xkb_types \"shell-mcp\" {{ include \"complete\" }};\n\
         xkb_compatibility \"shell-mcp\" {{ include \"complete\" }};\n\
         xkb_symbols \"shell-mcp\" {{\n{keys}}};\n\
         }};\n"
    )
}

struct Events;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Events {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Events: ignore wl_seat::WlSeat);
delegate_noop!(Events: ZwpVirtualKeyboardManagerV1);
delegate_noop!(Events: ZwpVirtualKeyboardV1);
delegate_noop!(Events: ZwlrVirtualPointerManagerV1);
delegate_noop!(Events: ZwlrVirtualPointerV1);

pub struct Input {
    queue: EventQueue<Events>,
    keyboard: ZwpVirtualKeyboardV1,
    pointer: ZwlrVirtualPointerV1,
    size: (u32, u32),
    start: Instant,
}

impl Input {
    /// `size` is that of all screens together.
    pub fn connect(socket: &Path, size: (u32, u32)) -> Result<Self, String> {
        let failed = |e: String| format!("the compositor refused a keyboard and mouse: {e}");
        let stream = UnixStream::connect(socket).map_err(|e| failed(e.to_string()))?;
        let connection = Connection::from_socket(stream).map_err(|e| failed(e.to_string()))?;
        let (globals, queue) = registry_queue_init::<Events>(&connection).map_err(|e| failed(e.to_string()))?;
        let handle = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=5, ()).map_err(|e| failed(e.to_string()))?;
        let keyboards: ZwpVirtualKeyboardManagerV1 =
            globals.bind(&handle, 1..=1, ()).map_err(|e| failed(e.to_string()))?;
        let pointers: ZwlrVirtualPointerManagerV1 =
            globals.bind(&handle, 1..=1, ()).map_err(|e| failed(e.to_string()))?;
        let mut input = Self {
            keyboard: keyboards.create_virtual_keyboard(&seat, &handle, ()),
            pointer: pointers.create_virtual_pointer(Some(&seat), &handle, ()),
            queue,
            size,
            start: Instant::now(),
        };
        // Without a keymap the seat has no keyboard, and nothing can take the focus.
        input.use_keys(&[])?;
        Ok(input)
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    fn time(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }

    fn sync(&mut self) -> Result<(), String> {
        self.queue
            .roundtrip(&mut Events)
            .map(|_| ())
            .map_err(|e| format!("the compositor is gone: {e}"))
    }

    fn use_keys(&mut self, symbols: &[&str]) -> Result<(), String> {
        let modifiers = MODIFIERS.iter().map(|modifier| modifier.symbol);
        let text = keymap(&modifiers.chain(symbols.iter().copied()).collect::<Vec<_>>());
        let write = || -> std::io::Result<std::fs::File> {
            let mut file = tempfile::tempfile()?;
            file.write_all(text.as_bytes())?;
            file.write_all(&[0])?;
            file.rewind()?;
            Ok(file)
        };
        let file = write().map_err(|e| format!("keymap: {e}"))?;
        let format = wl_keyboard::KeymapFormat::XkbV1.into();
        self.keyboard.keymap(format, file.as_fd(), text.len() as u32 + 1);
        self.sync()
    }

    /// Press keys one after the other.
    pub fn press(&mut self, chords: &[Chord]) -> Result<(), String> {
        self.press_while(chords, &mut || Ok(()))
    }

    /// The same, but ask before each key whether to go on.
    pub fn press_while(
        &mut self,
        chords: &[Chord],
        allowed: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut rest = chords;
        while !rest.is_empty() {
            // As many presses as one keymap has keys for.
            let mut symbols: Vec<&str> = vec![];
            let mut taken = 0;
            for chord in rest {
                if !symbols.contains(&chord.symbol.as_str()) {
                    if symbols.len() == MOST_KEYS - MODIFIERS.len() {
                        break;
                    }
                    symbols.push(&chord.symbol);
                }
                taken += 1;
            }
            self.use_keys(&symbols)?;
            for chord in &rest[..taken] {
                allowed()?;
                let key = symbols.iter().position(|symbol| *symbol == chord.symbol);
                self.strike(&chord.modifiers, key.unwrap_or_default() + MODIFIERS.len())?;
            }
            rest = &rest[taken..];
        }
        Ok(())
    }

    fn strike(&mut self, modifiers: &[usize], key: usize) -> Result<(), String> {
        let mut mask = 0;
        for &modifier in modifiers {
            self.key(modifier, true);
            mask |= MODIFIERS[modifier].mask;
            self.keyboard.modifiers(mask, 0, 0, 0);
        }
        // Both at once: a busy compositor would otherwise let the key repeat.
        self.key(key, true);
        self.key(key, false);
        for &modifier in modifiers.iter().rev() {
            self.key(modifier, false);
            mask &= !MODIFIERS[modifier].mask;
            self.keyboard.modifiers(mask, 0, 0, 0);
        }
        self.sync()
    }

    fn key(&self, index: usize, down: bool) {
        let state = if down {
            wl_keyboard::KeyState::Pressed
        } else {
            wl_keyboard::KeyState::Released
        };
        self.keyboard.key(self.time(), index as u32 + 1, state.into());
    }

    pub fn move_to(&mut self, (x, y): (u32, u32)) -> Result<(), String> {
        self.pointer
            .motion_absolute(self.time(), x, y, self.size.0, self.size.1);
        self.pointer.frame();
        self.sync()?;
        sleep(PRESS);
        Ok(())
    }

    fn button(&mut self, button: Button, down: bool) -> Result<(), String> {
        let state = if down {
            wl_pointer::ButtonState::Pressed
        } else {
            wl_pointer::ButtonState::Released
        };
        self.pointer.button(self.time(), button.code(), state);
        self.pointer.frame();
        self.sync()?;
        sleep(PRESS);
        Ok(())
    }

    pub fn click(&mut self, at: (u32, u32), button: Button) -> Result<(), String> {
        self.move_to(at)?;
        self.press_button(button)
    }

    /// Click where the mouse is.
    pub fn press_button(&mut self, button: Button) -> Result<(), String> {
        self.button(button, true)?;
        self.button(button, false)
    }

    /// Hold the left button from one place to another.
    pub fn drag(&mut self, from: (u32, u32), to: (u32, u32)) -> Result<(), String> {
        const PARTS: u32 = 12;
        self.move_to(from)?;
        self.button(Button::Left, true)?;
        for part in 1..=PARTS {
            let between = |a: u32, b: u32| (a * (PARTS - part) + b * part) / PARTS;
            self.move_to((between(from.0, to.0), between(from.1, to.1)))?;
        }
        self.button(Button::Left, false)
    }

    /// Turn the wheel: positive notches go down, or right.
    pub fn scroll(&mut self, at: (u32, u32), axis: wl_pointer::Axis, notches: i32) -> Result<(), String> {
        self.move_to(at)?;
        for _ in 0..notches.abs() {
            let step = notches.signum();
            self.pointer.axis_source(wl_pointer::AxisSource::Wheel);
            self.pointer
                .axis_discrete(self.time(), axis, NOTCH * f64::from(step), step);
            self.pointer.frame();
            self.sync()?;
            sleep(PRESS);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_keys_as_people_write_them() {
        let ctrl_shift_tab = Chord {
            modifiers: vec![1, 0],
            symbol: "Tab".into(),
        };
        let a = Chord {
            modifiers: vec![],
            symbol: "U0061".into(),
        };
        assert_eq!(chords("Ctrl+Shift+Tab a"), Ok(vec![ctrl_shift_tab, a]));
        assert_eq!(chords("F5").unwrap()[0].symbol, "F5");
        assert!(chords("hyper+a").is_err());
        assert!(chords("ctrl+").is_err());
        assert!(chords("Escpe").is_err());
        assert!(chords(" ").is_err());
    }

    #[test]
    fn typed_text_is_never_a_chord() {
        let typed = text("a+\n").unwrap();
        let symbols: Vec<_> = typed.iter().map(|chord| chord.symbol.as_str()).collect();
        assert_eq!(symbols, ["U0061", "U002B", "Return"]);
    }
}
