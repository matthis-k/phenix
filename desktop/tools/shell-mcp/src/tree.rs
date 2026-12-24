//! What is on the screen, as the programs describe it to screen readers.
//!
//! Nothing here knows the shell's parts: a new plugin shows up by itself.

use futures_util::future::{join_all, BoxFuture};
use serde::Deserialize;
use std::fmt::Write;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue};
use zbus::{Connection, Message};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
/// The object path that stands for no element.
const NOTHING: &str = "/org/a11y/atspi/null";
/// Deeper than any real interface; ends a tree that contains itself.
const DEEPEST: usize = 64;

/// Bits from AT-SPI's state enumeration.
mod state {
    pub const CHECKED: u32 = 4;
    pub const ENABLED: u32 = 8;
    pub const EXPANDED: u32 = 10;
    pub const FOCUSED: u32 = 12;
    pub const SELECTED: u32 = 23;
    pub const SHOWING: u32 = 25;
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }

    fn moved(self, (x, y): (i32, i32)) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub role: String,
    pub name: String,
    pub description: String,
    /// The text in a field, or the position of a slider.
    pub value: Option<String>,
    pub states: Vec<&'static str>,
    /// On the screen. None if the compositor does not tell where the window is.
    pub area: Option<Area>,
    pub children: Vec<Element>,
}

impl Element {
    /// Containers without a name only group others.
    fn says_something(&self) -> bool {
        !self.name.is_empty() || self.value.is_some() || self.is_control()
    }

    fn is_control(&self) -> bool {
        matches!(
            self.role.as_str(),
            "button"
                | "push button"
                | "toggle button"
                | "check box"
                | "radio button"
                | "slider"
                | "text"
                | "entry"
                | "combo box"
                | "menu item"
                | "link"
                | "spin button"
                | "switch"
                | "page tab"
        )
    }

    /// Role, name, value, states, place and description.
    pub fn line(&self) -> String {
        let mut line = self.role.clone();
        if !self.name.is_empty() {
            let _ = write!(line, " {:?}", self.name);
        }
        if let Some(value) = &self.value {
            let _ = write!(line, " = {value:?}");
        }
        for state in &self.states {
            let _ = write!(line, " {state}");
        }
        if let Some(area) = self.area {
            let _ = write!(line, " [{},{} {}x{}]", area.x, area.y, area.width, area.height);
        }
        if !self.description.is_empty() {
            let _ = write!(line, " — {}", self.description.replace('\n', " / "));
        }
        line
    }

    fn write(&self, depth: usize, out: &mut String) {
        let mut inside = depth;
        if self.says_something() {
            let _ = writeln!(out, "{}{}", "  ".repeat(depth), self.line());
            inside += 1;
        }
        for child in &self.children {
            child.write(inside, out);
        }
    }

    fn walk<'a>(&'a self, visit: &mut dyn FnMut(&'a Element)) {
        visit(self);
        for child in &self.children {
            child.walk(visit);
        }
    }
}

/// One line for each element that says something, indented by nesting.
pub fn outline(windows: &[Element]) -> String {
    let mut out = String::new();
    for window in windows {
        window.write(0, &mut out);
    }
    out
}

/// Elements called `name`, or else those that contain it. An element inside
/// another match of the same name is its label, not a second match.
pub fn find<'a>(windows: &'a [Element], name: &str, role: Option<&str>) -> Vec<&'a Element> {
    fn collect<'a>(element: &'a Element, fits: &dyn Fn(&Element) -> bool, found: &mut Vec<&'a Element>) {
        if fits(element) {
            found.push(element);
            return;
        }
        for child in &element.children {
            collect(child, fits, found);
        }
    }
    let role_fits = |element: &Element| role.is_none_or(|role| element.role == role);
    let exact = |element: &Element| role_fits(element) && element.name == name;
    let lower = name.to_lowercase();
    let partial = |element: &Element| role_fits(element) && element.name.to_lowercase().contains(&lower);
    for fits in [&exact as &dyn Fn(&Element) -> bool, &partial] {
        let mut found = vec![];
        for window in windows {
            collect(window, fits, &mut found);
        }
        if !found.is_empty() {
            return found;
        }
    }
    vec![]
}

/// Whether text is in a name, a description or a value.
pub fn shows(windows: &[Element], text: &str) -> bool {
    let mut shown = false;
    for window in windows {
        window.walk(&mut |element| {
            shown |= element.name.contains(text)
                || element.description.contains(text)
                || element.value.as_ref().is_some_and(|value| value.contains(text));
        });
    }
    shown
}

type Reference = (String, OwnedObjectPath);

pub struct Reader {
    bus: Connection,
}

impl Reader {
    /// Join the accessibility bus that belongs to a session bus.
    pub async fn connect(session_bus: &str) -> zbus::Result<Self> {
        let session = zbus::connection::Builder::address(session_bus)?.build().await?;
        let address: String = session
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )
            .await?
            .body()
            .deserialize()?;
        let bus = zbus::connection::Builder::address(address.as_str())?.build().await?;
        Ok(Self { bus })
    }

    async fn call(
        &self,
        (owner, path): &Reference,
        interface: &str,
        method: &str,
        body: &(impl serde::Serialize + DynamicType),
    ) -> zbus::Result<Message> {
        self.bus
            .call_method(Some(owner.as_str()), path, Some(interface), method, body)
            .await
    }

    async fn property(&self, of: &Reference, interface: &str, name: &str) -> Option<OwnedValue> {
        let answer = self
            .call(of, "org.freedesktop.DBus.Properties", "Get", &(interface, name))
            .await
            .ok()?;
        answer.body().deserialize().ok()
    }

    async fn string(&self, of: &Reference, name: &str) -> String {
        let value = self.property(of, ACCESSIBLE, name).await;
        value.and_then(|value| value.try_into().ok()).unwrap_or_default()
    }

    async fn children(&self, of: &Reference) -> Vec<Reference> {
        match self.call(of, ACCESSIBLE, "GetChildren", &()).await {
            Ok(answer) => answer.body().deserialize().unwrap_or_default(),
            Err(_) => vec![],
        }
    }

    async fn area(&self, of: &Reference) -> Option<Area> {
        const WINDOW: u32 = 1;
        let answer = self
            .call(of, "org.a11y.atspi.Component", "GetExtents", &(WINDOW,))
            .await
            .ok()?;
        let ((x, y, width, height),): ((i32, i32, i32, i32),) = answer.body().deserialize().ok()?;
        Some(Area { x, y, width, height })
    }

    async fn value(&self, of: &Reference, role: &str) -> Option<String> {
        match role {
            "slider" | "spin button" | "progress bar" | "dial" => {
                let number = |name| async move {
                    let value = self.property(of, "org.a11y.atspi.Value", name).await?;
                    f64::try_from(value).ok()
                };
                let (now, most) = (number("CurrentValue").await?, number("MaximumValue").await?);
                Some(format!("{now:.2} of {most:.2}"))
            }
            "text" | "entry" => {
                let answer = self
                    .call(of, "org.a11y.atspi.Text", "GetText", &(0i32, -1i32))
                    .await
                    .ok()?;
                answer.body().deserialize().ok()
            }
            _ => None,
        }
    }

    /// Whether the window has anything at the middle of this element. Pages that
    /// are loaded but clipped away claim to be showing, and have nothing there.
    /// Another element there proves nothing: rows scrolled out of a list hide
    /// what is above the list from this question, but not from people.
    async fn is_reachable(&self, element: &Element, window: &Reference) -> bool {
        const WINDOW: u32 = 1;
        let Some((x, y)) = element.area.map(|area| area.center()) else {
            return false;
        };
        let point = (x, y, WINDOW);
        let hit = self
            .call(window, "org.a11y.atspi.Component", "GetAccessibleAtPoint", &point)
            .await;
        // A program that cannot tell gets the benefit of the doubt.
        let hit = hit.ok().and_then(|hit| hit.body().deserialize::<Reference>().ok());
        hit.is_none_or(|(_, path)| path.as_str() != NOTHING)
    }

    /// An element and what is in it, or None if it is not showing.
    fn element<'a>(&'a self, of: Reference, window: &'a Reference, depth: usize) -> BoxFuture<'a, Option<Element>> {
        Box::pin(async move {
            let states: Vec<u32> = self
                .call(&of, ACCESSIBLE, "GetState", &())
                .await
                .ok()?
                .body()
                .deserialize()
                .ok()?;
            let has = |bit: u32| {
                states
                    .get(bit as usize / 32)
                    .is_some_and(|word| word >> (bit % 32) & 1 == 1)
            };
            if !has(state::SHOWING) || depth > DEEPEST {
                return None;
            }
            let role: String = self
                .call(&of, ACCESSIBLE, "GetRoleName", &())
                .await
                .ok()?
                .body()
                .deserialize()
                .ok()?;
            let (name, description) = (self.string(&of, "Name").await, self.string(&of, "Description").await);
            let children = self.children(&of).await;
            let children = join_all(children.into_iter().map(|child| self.element(child, window, depth + 1))).await;
            let mut words: Vec<&'static str> = [
                (state::CHECKED, "checked"),
                (state::SELECTED, "selected"),
                (state::EXPANDED, "expanded"),
                (state::FOCUSED, "focused"),
            ]
            .into_iter()
            .filter_map(|(bit, word)| has(bit).then_some(word))
            .collect();
            let mut element = Element {
                value: self.value(&of, &role).await,
                area: self.area(&of).await,
                role,
                name,
                description,
                states: vec![],
                children: children.into_iter().flatten().collect(),
            };
            if element.is_control() && !has(state::ENABLED) {
                words.push("disabled");
            }
            element.states = words;
            if depth > 0 && element.children.is_empty() && !self.is_reachable(&element, window).await {
                return None;
            }
            Some(element)
        })
    }

    /// Every window that shows, with positions on the screen.
    pub async fn windows(&self, surfaces: &[Area]) -> Result<Vec<Element>, String> {
        let root = OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").map_err(|e| e.to_string())?;
        let desktop = ("org.a11y.atspi.Registry".to_owned(), root);
        let programs = self.children(&desktop).await;
        let windows = join_all(programs.iter().map(|program| self.children(program))).await;
        let windows: Vec<Reference> = windows.into_iter().flatten().collect();
        let windows = join_all(windows.iter().map(|window| self.element(window.clone(), window, 0))).await;
        Ok(place(windows.into_iter().flatten().collect(), surfaces))
    }
}

/// Programs only know positions within their windows. The compositor knows the
/// windows, so match them by size. Two of one size that are at different
/// places cannot be told apart, and get no position rather than a wrong one.
fn place(mut windows: Vec<Element>, surfaces: &[Area]) -> Vec<Element> {
    fn shift(element: &mut Element, origin: Option<(i32, i32)>) {
        element.area = element.area.zip(origin).map(|(area, origin)| area.moved(origin));
        for child in &mut element.children {
            shift(child, origin);
        }
    }
    for window in &mut windows {
        let size = window.area.map(|area| (area.width, area.height));
        let mut origins: Vec<_> = surfaces
            .iter()
            .filter(|surface| Some((surface.width, surface.height)) == size)
            .map(|surface| (surface.x, surface.y))
            .collect();
        origins.sort_unstable();
        origins.dedup();
        shift(window, (origins.len() == 1).then(|| origins[0]));
    }
    windows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(role: &str, name: &str, children: Vec<Element>) -> Element {
        Element {
            role: role.into(),
            name: name.into(),
            area: Some(Area {
                x: 1,
                y: 2,
                width: 30,
                height: 40,
            }),
            children,
            ..Element::default()
        }
    }

    #[test]
    fn a_label_inside_its_button_is_not_a_second_match() {
        let button = element("button", "Wi-Fi", vec![element("label", "Wi-Fi", vec![])]);
        let windows = [element(
            "window",
            "",
            vec![button, element("label", "Wi-Fi networks", vec![])],
        )];
        assert_eq!(find(&windows, "Wi-Fi", None).len(), 1, "the whole name wins");
        assert_eq!(find(&windows, "networks", None).len(), 1, "a part is enough");
        assert_eq!(find(&windows, "wi-fi", None).len(), 2);
        assert_eq!(find(&windows, "Wi-Fi", Some("label")).len(), 1);
        assert!(find(&windows, "Audio", None).is_empty());
    }

    #[test]
    fn unnamed_containers_leave_no_line() {
        let windows = [element(
            "window",
            "",
            vec![element("panel", "", vec![element("button", "Audio", vec![])])],
        )];
        assert_eq!(outline(&windows), "button \"Audio\" [1,2 30x40]\n");
    }

    #[test]
    fn windows_are_where_the_surface_of_their_size_is() {
        let surface = |x, y| Area {
            x,
            y,
            width: 30,
            height: 40,
        };
        let placed = |surfaces: &[Area]| {
            let windows = vec![element("window", "", vec![element("button", "Audio", vec![])])];
            place(windows, surfaces)[0].children[0]
                .area
                .map(|area| (area.x, area.y))
        };
        assert_eq!(placed(&[surface(0, 47)]), Some((1, 49)));
        assert_eq!(placed(&[surface(0, 47), surface(0, 0), surface(0, 47)]), None);
        assert_eq!(placed(&[]), None);
    }
}
