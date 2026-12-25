// SPDX-License-Identifier: GPL-3.0-or-later

//! Universal Geographical Area Description (GAD, 3GPP TS 23.032): where a mobile station is.
//!
//! An [`Area`] has the octets that a BSSMAP Location Estimate and other protocols' elements
//! carry. It can have any shape the specification gives, and its points are available unless
//! they have high accuracy. Only points with or without an uncertainty circle can be made from
//! coordinates, as in libosmocore.
//!
//! Coordinates are in micro-degrees. A code stands for a range of 10.7 (latitude) or 21.5
//! (longitude) of them, and reads as the end of the range that's nearest to 0, without a
//! fraction. Such a coordinate has the same code again.
//!
//! ```
//! use osmocore_rs::gsm::gad::{Area, Point, Shape, Uncertainty};
//!
//! let point = Point::new(23_000_006, 42_000_002).unwrap();
//! let uncertainty = Uncertainty::from_millimeters(442_592).unwrap();
//! let area = Area::circle(point, uncertainty);
//! assert_eq!(area.as_bytes(), [0x10, 0x20, 0xb6, 0x0c, 0x1d, 0xdd, 0xde, 0x28]);
//!
//! let area = Area::decode(area.as_bytes())?;
//! assert_eq!(area.shape(), Shape::PointWithUncertaintyCircle);
//! assert_eq!(area.points(), [point]);
//! assert_eq!(area.uncertainty(), Some(uncertainty));
//! # Ok::<(), osmocore_rs::gsm::gad::AreaError>(())
//! ```

use std::fmt;

/// 90 degrees, the largest latitude, in micro-degrees.
const MAX_LATITUDE: u32 = 90_000_000;
/// 180 degrees, the largest longitude, in micro-degrees.
const MAX_LONGITUDE: u32 = 180_000_000;

/// The sign bit of a latitude, or that of a longitude in two's complement.
const SIGN: u32 = 1 << 23;

/// How many codes of `max / 2^23` micro-degrees come before this many micro-degrees.
///
/// Decoding drops fractions of a micro-degree, so this takes the coordinate as if it had
/// nearly another one. Then what a code reads as has that code again.
fn code(micro_degrees: u32, max: u32) -> u32 {
    let scaled = (u64::from(micro_degrees) << 23) + u64::from(SIGN - 1);
    (scaled / u64::from(max)) as u32
}

/// The micro-degrees at the start of a code's range, without their fraction.
fn micro_degrees(code: u32, max: u32) -> i32 {
    ((u64::from(code) * u64::from(max)) >> 23) as i32
}

/// The 24 bits of a latitude of up to 90 degrees: a sign and 23 bits. The last code's range
/// includes the pole.
pub(crate) fn encode_latitude(latitude: i32) -> u32 {
    let sign = if latitude < 0 { SIGN } else { 0 };
    sign | code(latitude.unsigned_abs(), MAX_LATITUDE).min(SIGN - 1)
}

pub(crate) fn decode_latitude(code: u32) -> i32 {
    let latitude = micro_degrees(code & (SIGN - 1), MAX_LATITUDE);
    if code & SIGN != 0 {
        -latitude
    } else {
        latitude
    }
}

/// The 24 bits of a longitude of up to 180 degrees, in two's complement. 180 degrees east has
/// no code, and gets that of 180 degrees west, which is the same meridian.
pub(crate) fn encode_longitude(longitude: i32) -> u32 {
    let code = if longitude < 0 {
        // A range starts in the west, so a fraction belongs to the next code further west.
        // Decoding rounds to the east, which stays within the range, so nothing is added.
        let scaled = u64::from(longitude.unsigned_abs()) << 23;
        (scaled.div_ceil(u64::from(MAX_LONGITUDE)) as u32).wrapping_neg()
    } else {
        code(longitude as u32, MAX_LONGITUDE)
    };
    code & 0xff_ffff
}

pub(crate) fn decode_longitude(code: u32) -> i32 {
    if code & SIGN != 0 {
        -micro_degrees((1 << 24) - (code & 0xff_ffff), MAX_LONGITUDE)
    } else {
        micro_degrees(code & 0xff_ffff, MAX_LONGITUDE)
    }
}

/// The uncertainty of each code in millimeters: `10 * (1.1^code - 1)` meters, rounded down.
pub(crate) const UNCERTAINTIES: [u32; 128] = {
    // 1.1^code with 32 decimal places. It's exact up to 28, and then close enough.
    let one = 10u128.pow(32);
    let mut power = one;
    let mut table = [0; 128];
    let mut code = 0;
    while code < table.len() {
        table[code] = ((power - one) / 10u128.pow(28)) as u32;
        power = power / 10 * 11;
        code += 1;
    }
    table
};

/// A point on the ellipsoid of WGS 84.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    latitude: i32,
    longitude: i32,
}

impl Point {
    /// A point at these micro-degrees north and east, or `None` unless they are up to 90 and
    /// 180 degrees. South and west are negative.
    pub const fn new(latitude: i32, longitude: i32) -> Option<Self> {
        if latitude.unsigned_abs() > MAX_LATITUDE || longitude.unsigned_abs() > MAX_LONGITUDE {
            return None;
        }
        Some(Self {
            latitude,
            longitude,
        })
    }

    /// The latitude in micro-degrees north.
    pub const fn latitude(self) -> i32 {
        self.latitude
    }

    /// The longitude in micro-degrees east.
    pub const fn longitude(self) -> i32 {
        self.longitude
    }

    fn encode(self) -> [u8; 6] {
        let [_, a, b, c] = encode_latitude(self.latitude).to_be_bytes();
        let [_, d, e, f] = encode_longitude(self.longitude).to_be_bytes();
        [a, b, c, d, e, f]
    }

    fn decode([a, b, c, d, e, f]: [u8; 6]) -> Self {
        Self {
            latitude: decode_latitude(u32::from_be_bytes([0, a, b, c])),
            longitude: decode_longitude(u32::from_be_bytes([0, d, e, f])),
        }
    }
}

/// The radius of an uncertainty circle, as one of 128 steps from 0 to 1800 km (3GPP TS 23.032
/// 6.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uncertainty(u8);

impl Uncertainty {
    /// The smallest step that's at least this radius, so the circle never gets smaller. `None`
    /// if the radius is over 1,806,627,477 mm.
    pub fn from_millimeters(radius: u32) -> Option<Self> {
        let code = UNCERTAINTIES.partition_point(|step| *step < radius);
        (code < UNCERTAINTIES.len()).then_some(Self(code as u8))
    }

    /// The step with this code, or `None` if it's over 127.
    pub const fn from_code(code: u8) -> Option<Self> {
        if code < 128 { Some(Self(code)) } else { None }
    }

    /// The code on the wire.
    pub const fn code(self) -> u8 {
        self.0
    }

    /// The radius, without its fraction of a millimeter.
    pub const fn millimeters(self) -> u32 {
        UNCERTAINTIES[self.0 as usize]
    }
}

/// The uncertainty of each code of an altitude in millimeters: `45 * (1.025^code - 1)` meters,
/// rounded down.
const ALTITUDE_UNCERTAINTIES: [u32; 128] = {
    // 1.025^code with 32 decimal places.
    let one = 10u128.pow(32);
    let mut power = one;
    let mut table = [0; 128];
    let mut code = 0;
    while code < table.len() {
        table[code] = ((power - one) * 45_000 / one) as u32;
        power = power / 40 * 41;
        code += 1;
    }
    table
};

/// The uncertainty of an altitude, as one of 128 steps from 0 to 990 m (3GPP TS 23.032 6.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AltitudeUncertainty(u8);

impl AltitudeUncertainty {
    /// The smallest step that's at least this many millimeters. `None` if that's over 990,484.
    pub fn from_millimeters(uncertainty: u32) -> Option<Self> {
        let code = ALTITUDE_UNCERTAINTIES.partition_point(|step| *step < uncertainty);
        (code < ALTITUDE_UNCERTAINTIES.len()).then_some(Self(code as u8))
    }

    /// The step with this code, or `None` if it's over 127.
    pub const fn from_code(code: u8) -> Option<Self> {
        if code < 128 { Some(Self(code)) } else { None }
    }

    /// The code on the wire.
    pub const fn code(self) -> u8 {
        self.0
    }

    /// The uncertainty, without its fraction of a millimeter.
    pub const fn millimeters(self) -> u32 {
        ALTITUDE_UNCERTAINTIES[self.0 as usize]
    }
}

/// The kinds of areas (3GPP TS 23.032 table 2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Shape {
    /// An ellipsoid point.
    Point = 0,
    /// An ellipsoid point with an uncertainty circle.
    PointWithUncertaintyCircle = 1,
    /// An ellipsoid point with an uncertainty ellipse.
    PointWithUncertaintyEllipse = 3,
    /// A polygon of 3 to 15 points.
    Polygon = 5,
    /// An ellipsoid point with altitude.
    PointWithAltitude = 8,
    /// An ellipsoid point with altitude and an uncertainty ellipsoid.
    PointWithAltitudeAndUncertaintyEllipsoid = 9,
    /// An ellipsoid arc.
    Arc = 10,
    /// A high accuracy point with an uncertainty ellipse.
    HighAccuracyPointWithUncertaintyEllipse = 11,
    /// A high accuracy point with altitude and an uncertainty ellipsoid.
    HighAccuracyPointWithAltitudeAndUncertaintyEllipsoid = 12,
    /// A high accuracy point with a scalable uncertainty ellipse. libosmocore doesn't know it.
    HighAccuracyPointWithScalableUncertaintyEllipse = 13,
    /// A high accuracy point with altitude and a scalable uncertainty ellipsoid. libosmocore
    /// doesn't know it.
    HighAccuracyPointWithAltitudeAndScalableUncertaintyEllipsoid = 14,
}

impl Shape {
    /// Every shape, in the order of their codes.
    pub const ALL: &'static [Self] = &[
        Self::Point,
        Self::PointWithUncertaintyCircle,
        Self::PointWithUncertaintyEllipse,
        Self::Polygon,
        Self::PointWithAltitude,
        Self::PointWithAltitudeAndUncertaintyEllipsoid,
        Self::Arc,
        Self::HighAccuracyPointWithUncertaintyEllipse,
        Self::HighAccuracyPointWithAltitudeAndUncertaintyEllipsoid,
        Self::HighAccuracyPointWithScalableUncertaintyEllipse,
        Self::HighAccuracyPointWithAltitudeAndScalableUncertaintyEllipsoid,
    ];

    /// The shape with this code, or `None` if the code is reserved.
    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.iter().copied().find(|shape| shape.code() == code)
    }

    /// The code on the wire, of 4 bits.
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The octets of an area with this shape and, for a polygon, this many points.
    pub(crate) const fn octets(self, points: usize) -> usize {
        match self {
            Self::Point => 7,
            Self::PointWithUncertaintyCircle => 8,
            Self::PointWithUncertaintyEllipse => 11,
            Self::Polygon => 1 + 6 * points,
            Self::PointWithAltitude => 9,
            Self::PointWithAltitudeAndUncertaintyEllipsoid => 14,
            Self::Arc
            | Self::HighAccuracyPointWithUncertaintyEllipse
            | Self::HighAccuracyPointWithScalableUncertaintyEllipse => 13,
            Self::HighAccuracyPointWithAltitudeAndUncertaintyEllipsoid
            | Self::HighAccuracyPointWithAltitudeAndScalableUncertaintyEllipsoid => 18,
        }
    }
}

/// Why octets aren't an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AreaError {
    /// The area ends too early.
    Truncated,
    /// The code of the shape is reserved.
    Shape(u8),
    /// A polygon of this many points, under 3.
    PolygonPoints(u8),
}

impl fmt::Display for AreaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("geographical area is too short"),
            Self::Shape(code) => write!(f, "geographical area of unknown shape {code}"),
            Self::PolygonPoints(points) => write!(f, "polygon of {points} points, under 3"),
        }
    }
}

impl std::error::Error for AreaError {}

/// A geographical area with its octets.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Area {
    shape: Shape,
    octets: Vec<u8>,
}

impl Area {
    /// A point with an uncertainty circle.
    pub fn circle(center: Point, uncertainty: Uncertainty) -> Self {
        let shape = Shape::PointWithUncertaintyCircle;
        let [a, b, c, d, e, f] = center.encode();
        Self {
            shape,
            octets: vec![shape.code() << 4, a, b, c, d, e, f, uncertainty.code()],
        }
    }

    /// Reads an area. It ignores octets after its end, and keeps the spare bits as they are.
    pub fn decode(octets: &[u8]) -> Result<Self, AreaError> {
        let first = *octets.first().ok_or(AreaError::Truncated)?;
        let shape = Shape::from_code(first >> 4).ok_or(AreaError::Shape(first >> 4))?;
        let points = first & 15;
        if shape == Shape::Polygon && points < 3 {
            return Err(AreaError::PolygonPoints(points));
        }
        let octets = octets
            .get(..shape.octets(points.into()))
            .ok_or(AreaError::Truncated)?;
        Ok(Self {
            shape,
            octets: octets.to_vec(),
        })
    }

    /// The kind of area.
    pub const fn shape(&self) -> Shape {
        self.shape
    }

    /// The octets.
    pub fn as_bytes(&self) -> &[u8] {
        &self.octets
    }

    /// The points of a polygon, or the one that another shape has. Empty for the high accuracy
    /// shapes, whose points have another format.
    pub fn points(&self) -> Vec<Point> {
        let end = match self.shape {
            Shape::Polygon => self.octets.len(),
            shape if shape < Shape::HighAccuracyPointWithUncertaintyEllipse => 7,
            _ => 1,
        };
        let (points, _) = self.octets[1..end].as_chunks();
        points.iter().copied().map(Point::decode).collect()
    }

    /// The radius of the uncertainty circle, or `None` for other shapes.
    pub fn uncertainty(&self) -> Option<Uncertainty> {
        (self.shape == Shape::PointWithUncertaintyCircle).then(|| Uncertainty(self.octets[7] & 127))
    }
}

/// A point without an uncertainty.
impl From<Point> for Area {
    fn from(point: Point) -> Self {
        let shape = Shape::Point;
        Self {
            shape,
            octets: [&[shape.code() << 4], point.encode().as_slice()].concat(),
        }
    }
}
