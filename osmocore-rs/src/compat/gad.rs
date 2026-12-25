// SPDX-License-Identifier: GPL-3.0-or-later

//! C's functions for geographical areas from `gad.h` (3GPP TS 23.032), with C's status codes
//! and log messages. Out-of-range coordinates get the code of the nearest one in range.
//!
//! These C bugs are corrected (`docs/libosmocore-bugs.md`): the poles aren't at the equator
//! (LB-092), longitudes west of Greenwich get the right code (LB-093), a high accuracy point
//! with uncertainty ellipse has 13 octets (LB-094), and a spare bit that's set isn't an error
//! (LB-095).
//!
//! `osmo_gad_raw_to_str_buf` and `osmo_gad_raw_to_str_c` aren't here: libosmogsm neither
//! declares nor exports them.
//!
//! `msgb_put` aborts in C when a message has no room. `osmo_gad_raw_write` returns an error
//! instead, having written nothing.

use std::borrow::Cow;

use crate::base::msgb::{Msgb, MsgbError};
use crate::gsm::gad::{self, Shape, UNCERTAINTIES};

const EINVAL: i32 = -22;
const ENOTSUP: i32 = -95;

/// `GAD_TYPE_ELL_POINT`.
pub const GAD_TYPE_ELL_POINT: u8 = 0;
/// `GAD_TYPE_ELL_POINT_UNC_CIRCLE`.
pub const GAD_TYPE_ELL_POINT_UNC_CIRCLE: u8 = 1;
/// `GAD_TYPE_POLYGON`.
pub const GAD_TYPE_POLYGON: u8 = 5;

const MAX_LATITUDE: i32 = 90_000_000;
const MAX_LONGITUDE: i32 = 180_000_000;

/// The octets of `union gad_raw`: those of a polygon of 15 points.
pub const GAD_RAW_SIZE: usize = 91;

/// `union gad_raw`: an area's octets, with those of its shape in use.
pub type GadRaw = [u8; GAD_RAW_SIZE];

/// `struct osmo_gad`, with the members of the two shapes that C's functions support.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OsmoGad {
    /// `enum gad_type`.
    pub gad_type: u8,
    /// Latitude in micro-degrees north.
    pub lat: i32,
    /// Longitude in micro-degrees east.
    pub lon: i32,
    /// The radius of the uncertainty circle in millimeters. A point doesn't have it.
    pub unc: u32,
}

/// `struct osmo_gad_err`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsmoGadErr {
    /// What C's function returns.
    pub rc: i32,
    /// `enum gad_type`, or -1 without any octets.
    pub gad_type: i32,
    /// The text for a log.
    pub logmsg: String,
}

impl OsmoGadErr {
    fn new(rc: i32, gad_type: u8, message: &str) -> Self {
        let name = osmo_gad_type_name(gad_type);
        Self {
            rc,
            gad_type: gad_type.into(),
            logmsg: format!("Error decoding GAD {name}: {message}"),
        }
    }
}

/// `osmo_gad_type_name`.
pub fn osmo_gad_type_name(gad_type: u8) -> Cow<'static, str> {
    Cow::Borrowed(match gad_type {
        0 => "Ellipsoid-point",
        1 => "Ellipsoid-point-with-uncertainty-circle",
        3 => "Ellipsoid-point-with-uncertainty-ellipse",
        5 => "Polygon",
        8 => "Ellipsoid-point-with-altitude",
        9 => "Ellipsoid-point-with-altitude-and-uncertainty-ellipsoid",
        10 => "Ellipsoid-arc",
        11 => "High-accuracy-ellipsoid-point-with-uncertainty-ellipse",
        12 => "High-accuracy-ellipsoid-point-with-altitude-and-uncertainty-ellipsoid",
        _ => return Cow::Owned(format!("unknown 0x{gad_type:x}")),
    })
}

/// `osmo_gad_enc_lat`. C gives 90 degrees the code of the equator (LB-092). The code can be one
/// above that of the exact micro-degrees (TD-021).
pub fn osmo_gad_enc_lat(deg_1e6: i32) -> u32 {
    gad::encode_latitude(deg_1e6.clamp(-MAX_LATITUDE, MAX_LATITUDE))
}

/// `osmo_gad_dec_lat`. Only the low 24 bits count.
pub fn osmo_gad_dec_lat(lat: u32) -> i32 {
    gad::decode_latitude(lat)
}

/// `osmo_gad_enc_lon`. C gives most negative longitudes the code east of theirs (LB-093). The
/// code of a positive one can be one above that of the exact micro-degrees (TD-021).
pub fn osmo_gad_enc_lon(deg_1e6: i32) -> u32 {
    gad::encode_longitude(deg_1e6.clamp(-MAX_LONGITUDE, MAX_LONGITUDE))
}

/// `osmo_gad_dec_lon`. Only the low 24 bits count.
pub fn osmo_gad_dec_lon(lon: u32) -> i32 {
    gad::decode_longitude(lon)
}

/// `osmo_gad_enc_unc`: the code of the largest step up to `mm`, so a smaller circle (TD-022).
pub fn osmo_gad_enc_unc(mm: u32) -> u8 {
    UNCERTAINTIES.partition_point(|step| *step <= mm) as u8 - 1
}

/// `osmo_gad_dec_unc`. The top bit doesn't count.
pub fn osmo_gad_dec_unc(unc: u8) -> u32 {
    UNCERTAINTIES[usize::from(unc & 0x7f)]
}

/// The octets of the area that starts with `first`, or C's status code.
pub(super) fn raw_len(first: u8) -> Result<usize, i32> {
    let points = first & 15;
    match Shape::from_code(first >> 4) {
        Some(Shape::Polygon) if points < 3 => Err(EINVAL),
        // C doesn't know the scalable shapes.
        Some(shape) if shape.code() <= 12 => Ok(shape.octets(points.into())),
        _ => Err(ENOTSUP),
    }
}

/// `osmo_gad_raw_write`: the octets appended, -22 for a polygon of under 3 points, or -95 for a
/// shape C doesn't know. C appends 3 more for a high accuracy point with uncertainty ellipse
/// (LB-094).
pub fn osmo_gad_raw_write(msg: &mut Msgb, gad_raw: &GadRaw) -> Result<i32, MsgbError> {
    match raw_len(gad_raw[0]) {
        Ok(len) => {
            msg.put_slice(&gad_raw[..len])?;
            Ok(len as i32)
        }
        Err(rc) => Ok(rc),
    }
}

/// `osmo_gad_raw_read`. As in C, additional octets are an error (TD-023). C wants 3 of them in
/// a high accuracy point with uncertainty ellipse (LB-094). An error leaves `gad_raw` alone.
pub fn osmo_gad_raw_read(gad_raw: &mut GadRaw, data: &[u8]) -> Result<(), OsmoGadErr> {
    let Some(first) = data.first() else {
        return Err(OsmoGadErr {
            rc: EINVAL,
            gad_type: -1,
            logmsg: "Error decoding GAD: GAD data too short for header (0 bytes)".to_owned(),
        });
    };
    let error = |message: String| OsmoGadErr::new(EINVAL, first >> 4, &message);
    let len = raw_len(*first).map_err(|rc| error(format!("GAD data invalid (rc={rc})")))?;
    if len != data.len() {
        return Err(error(format!(
            "GAD data with unexpected length: expected {len} bytes, got {}",
            data.len()
        )));
    }
    gad_raw[..len].copy_from_slice(data);
    Ok(())
}

/// `osmo_gad_enc`: the octets written, -22 for a coordinate out of range, or -95 for anything
/// but a point with an uncertainty circle. C returns the size of a pointer, which is right only
/// where that's 8 (LB-099). An error leaves `gad_raw` alone.
pub fn osmo_gad_enc(gad_raw: &mut GadRaw, gad: &OsmoGad) -> i32 {
    if gad.gad_type != GAD_TYPE_ELL_POINT_UNC_CIRCLE {
        return ENOTSUP;
    }
    if gad.lat.unsigned_abs() > MAX_LATITUDE as u32 || gad.lon.unsigned_abs() > MAX_LONGITUDE as u32
    {
        return EINVAL;
    }
    gad_raw[0] = gad.gad_type << 4;
    gad_raw[1..4].copy_from_slice(&osmo_gad_enc_lat(gad.lat).to_be_bytes()[1..]);
    gad_raw[4..7].copy_from_slice(&osmo_gad_enc_lon(gad.lon).to_be_bytes()[1..]);
    gad_raw[7] = osmo_gad_enc_unc(gad.unc);
    8
}

/// `osmo_gad_dec`, which knows only a point with an uncertainty circle. `gad` always gets the
/// type. C refuses an uncertainty code whose spare bit is set (LB-095).
pub fn osmo_gad_dec(gad: &mut OsmoGad, gad_raw: &GadRaw) -> Result<(), OsmoGadErr> {
    let gad_type = gad_raw[0] >> 4;
    *gad = OsmoGad {
        gad_type,
        ..OsmoGad::default()
    };
    if gad_type != GAD_TYPE_ELL_POINT_UNC_CIRCLE {
        return Err(OsmoGadErr::new(ENOTSUP, gad_type, "unsupported GAD type"));
    }
    let [_, a, b, c, d, e, f, unc] = *gad_raw.first_chunk().expect("the union has 91 octets");
    gad.lat = osmo_gad_dec_lat(u32::from_be_bytes([0, a, b, c]));
    gad.lon = osmo_gad_dec_lon(u32::from_be_bytes([0, d, e, f]));
    gad.unc = osmo_gad_dec_unc(unc);
    Ok(())
}

/// `osmo_int_to_float_str_buf`: `value / 10^decimals` without trailing zeros.
fn put_decimal(text: &mut String, value: i64, decimals: usize) {
    let sign = if value < 0 { "-" } else { "" };
    let scale = 10u64.pow(decimals as u32);
    let value = value.unsigned_abs();
    let (whole, fraction) = (value / scale, value % scale);
    let number = format!("{sign}{whole}.{fraction:0decimals$}");
    text.push_str(number.trim_end_matches('0').trim_end_matches('.'));
}

/// `osmo_gad_to_str_buf` and `osmo_gad_to_str_c`.
pub fn osmo_gad_to_str(gad: &OsmoGad) -> String {
    let mut text = osmo_gad_type_name(gad.gad_type).into_owned();
    if gad.gad_type > GAD_TYPE_ELL_POINT_UNC_CIRCLE {
        text.push_str("{to-str-not-implemented}");
        return text;
    }
    text.push_str("{lat=");
    put_decimal(&mut text, gad.lat.into(), 6);
    text.push_str(",lon=");
    put_decimal(&mut text, gad.lon.into(), 6);
    if gad.gad_type == GAD_TYPE_ELL_POINT_UNC_CIRCLE {
        text.push_str(",unc=");
        put_decimal(&mut text, gad.unc.into(), 3);
        text.push('m');
    }
    text.push('}');
    text
}
