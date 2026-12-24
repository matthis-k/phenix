//! Portable paint descriptions in local path coordinates. Object plugins
//! are responsible for authoring transforms; renderers own native caches.
use crate::{PathCommand, Point};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintStop {
    pub at: f64,
    pub rgba: [u8; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorPin {
    pub point: Point,
    pub rgba: [u8; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PathPaint {
    Solid { rgba: [u8; 4] },
    Linear { a: Point, b: Point, stops: Vec<PaintStop> },
    Radial { a: Point, b: Point, stops: Vec<PaintStop> },
    /// A finite centerline with an independent, symmetric half-width.
    /// The ramp samples the unsigned distance to the segment.
    Band { a: Point, b: Point, width: f64, stops: Vec<PaintStop> },
    Pins { pins: Vec<ColorPin> },
}

impl PathPaint {
    pub const MAX_STOPS: usize = 32;
    pub const MAX_PINS: usize = 24;

    pub fn fallback(&self) -> [u8; 4] {
        match self {
            Self::Solid { rgba } => *rgba,
            Self::Linear { stops, .. } | Self::Radial { stops, .. } | Self::Band { stops, .. } => {
                stops.first().map_or([0; 4], |s| s.rgba)
            }
            Self::Pins { pins } => pins.first().map_or([0; 4], |pin| pin.rgba),
        }
    }

    pub fn valid(&self) -> bool {
        let finite = |p: &Point| p.x.is_finite() && p.y.is_finite();
        let ramp = |a: &Point, b: &Point, stops: &[PaintStop]| {
            finite(a) && finite(b) && a != b &&
                (2..=Self::MAX_STOPS).contains(&stops.len()) &&
                stops.first().is_some_and(|s| s.at == 0.) &&
                stops.last().is_some_and(|s| s.at == 1.) &&
                stops.windows(2).all(|s| s[0].at < s[1].at)
        };
        match self {
            Self::Solid { .. } => true,
            Self::Linear { a, b, stops } | Self::Radial { a, b, stops } => ramp(a, b, stops),
            Self::Band { a, b, width, stops } => ramp(a, b, stops) && width.is_finite() && *width > 0.,
            Self::Pins { pins } => (1..=Self::MAX_PINS).contains(&pins.len()) &&
                pins.iter().all(|p| finite(&p.point)),
        }
    }
}

pub(crate) fn path_data(commands: &[PathCommand]) -> String {
    let mut data = String::new();
    for command in commands {
        match *command {
            PathCommand::Move(p) => { let _ = write!(data, "M {} {} ",p.x,p.y); }
            PathCommand::Line(p) => { let _ = write!(data, "L {} {} ",p.x,p.y); }
            PathCommand::Cubic(p,q,r) => { let _ = write!(data, "C {} {} {} {} {} {} ",p.x,p.y,q.x,q.y,r.x,r.y); }
            PathCommand::Close => data.push_str("Z "),
        }
    }
    data
}

pub(crate) fn svg_painted_path(out: &mut String, serial: usize, commands: &[PathCommand], paint: &PathPaint) {
    let data = path_data(commands);
    let id = format!("paint-{serial}");
    let tag = match paint {
        PathPaint::Linear { a, b, .. } => {
            let _ = writeln!(out,"<defs><linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",a.x,a.y,b.x,b.y);
            Some("linearGradient")
        }
        PathPaint::Radial { a, b, .. } => {
            let r = (b.x-a.x).hypot(b.y-a.y);
            let _ = writeln!(out,"<defs><radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{r}\">",a.x,a.y);
            Some("radialGradient")
        }
        _ => None,
    };
    if let Some(tag) = tag {
        let stops = match paint {
            PathPaint::Linear { stops, .. } | PathPaint::Radial { stops, .. } => stops,
            _ => unreachable!(),
        };
        for s in stops {
            let [r,g,b,a] = s.rgba;
            let _ = writeln!(out,"<stop offset=\"{}\" stop-color=\"#{r:02x}{g:02x}{b:02x}\" stop-opacity=\"{}\"/>",s.at, f64::from(a)/255.);
        }
        let _ = writeln!(out,"</{tag}></defs><path d=\"{data}\" fill=\"url(#{id})\"/>");
    } else {
        let [r,g,b,a] = paint.fallback();
        let _ = writeln!(out,"<path d=\"{data}\" fill=\"#{r:02x}{g:02x}{b:02x}\" fill-opacity=\"{}\"/>",f64::from(a)/255.);
    }
}
