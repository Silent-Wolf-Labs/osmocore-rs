//! Geographical areas, and the elements and messages of location services, against C. Where C
//! is wrong, the expected values follow 3GPP TS 23.032, TS 48.008, TS 49.031 or C's
//! documentation, and each test counts the records that differ.

use crate::handover_vectors::{elements, octet, with_elements};
use crate::message_fixture::{LOCATION, Record};
use crate::message_vectors::{built, octets, replay_from};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::bssmap_le::*;
use osmocore_rs::compat::gad::*;
use osmocore_rs::compat::gsm48::OsmoMobileIdentity;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::gad::*;
use osmocore_rs::gsm::gsm0808::*;
use std::collections::HashMap;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/location_vectors.ndjson");

fn replay(kind: &str, check: impl FnMut(&Record)) {
    replay_from(&LOCATION, FIXTURE, &[kind], check);
}

fn number(record: &Record, key: &str) -> u32 {
    record.number(key).unwrap()
}

fn signed(record: &Record, key: &str) -> i32 {
    record.number(key).unwrap()
}

#[test]
fn fixture_is_well_formed() {
    LOCATION.check_corruptions(FIXTURE);
}

// ---- Coordinates and uncertainties ----

/// LB-092: the last code's range includes the pole, whose code C wraps to 0.
fn latitude_code(deg: i32, c: u32) -> u32 {
    match deg {
        90_000_000.. => 0x7f_ffff,
        ..=-90_000_000 => 0xff_ffff,
        _ => c,
    }
}

/// LB-093: the code N of X degrees has N <= 2^24 / 360 X < N + 1, also west of Greenwich.
fn longitude_code(deg: i32, c: u32) -> u32 {
    if deg >= 0 {
        return c;
    }
    let deg = i64::from(deg.max(-180_000_000));
    ((deg << 24).div_euclid(360_000_000) & 0xff_ffff) as u32
}

/// Replays an encoder of coordinates and returns how many of C's codes are wrong.
fn replay_coordinates(
    kind: &str,
    max: i32,
    encode: fn(i32) -> u32,
    expected: fn(i32, u32) -> u32,
    point: fn(i32) -> Option<Point>,
) -> usize {
    let mut corrected = 0;
    replay(kind, |record| {
        let deg = signed(record, "deg");
        let c = number(record, "code");
        let expected = expected(deg, c);
        corrected += usize::from(expected != c);
        assert_eq!(encode(deg), expected, "{deg}");

        let point = point(deg);
        assert_eq!(point.is_some(), deg.unsigned_abs() <= max as u32);
        if let Some(point) = point {
            let area = Area::from(point);
            let start = if kind == "lat_enc" { 0 } else { 3 };
            let octets = &area.as_bytes()[1 + start..][..3];
            assert_eq!(octets, &expected.to_be_bytes()[1..]);
            // The range of the code has the coordinate, but for what C adds (TD-021): nearly a
            // micro-degree, away from 0.
            let steps = i64::from(deg) << 23;
            let code = match (kind, expected & 0x80_0000 != 0) {
                ("lat_enc", true) => -i64::from(expected & 0x7f_ffff),
                ("lon_enc", true) => i64::from(expected) - (1 << 24),
                _ => i64::from(expected),
            } * i64::from(max);
            let width = i64::from(max);
            if kind == "lat_enc" && deg < 0 {
                assert!(code - width <= steps && steps < code + (1 << 23));
            } else if deg < max {
                assert!(code < steps + (1 << 23) && steps < code + width);
            }
        }
    });
    corrected
}

#[test]
fn coordinates_encode_as_in_c_except_at_the_poles_and_in_the_west() {
    let corrected = replay_coordinates(
        "lat_enc",
        90_000_000,
        osmo_gad_enc_lat,
        latitude_code,
        |deg| Point::new(deg, 0),
    );
    // Three in range, and the four beyond the poles.
    assert_eq!(corrected, 7);
    let corrected = replay_coordinates(
        "lon_enc",
        180_000_000,
        osmo_gad_enc_lon,
        longitude_code,
        |deg| Point::new(0, deg),
    );
    assert_eq!(corrected, 118);
}

#[test]
fn coordinates_decode_as_in_c_and_encode_again() {
    replay("lat_dec", |record| {
        let code = number(record, "code");
        let deg = osmo_gad_dec_lat(code);
        assert_eq!(deg, signed(record, "deg"));
        // 0 south is 0 north.
        let again = if code == 0x80_0000 { 0 } else { code };
        assert_eq!(osmo_gad_enc_lat(deg), again);
    });
    replay("lon_dec", |record| {
        let code = number(record, "code");
        let deg = osmo_gad_dec_lon(code);
        assert_eq!(deg, signed(record, "deg"));
        assert_eq!(osmo_gad_enc_lon(deg), code);
    });
}

#[test]
fn uncertainties_match_c() {
    replay("unc_enc", |record| {
        let mm = number(record, "mm");
        let code = osmo_gad_enc_unc(mm);
        assert_eq!(u32::from(code), number(record, "code"));
        // TD-022: C's circle can be smaller than asked for, and the preferred one can't.
        let ours = Uncertainty::from_millimeters(mm);
        let smaller = osmo_gad_dec_unc(code) < mm;
        assert_eq!(
            ours.map(Uncertainty::code),
            (!smaller || code < 127).then_some(code + u8::from(smaller))
        );
    });
    replay("unc_dec", |record| {
        let code = number(record, "code") as u8;
        let mm = number(record, "mm");
        assert_eq!(osmo_gad_dec_unc(code), mm);
        let ours = Uncertainty::from_code(code);
        assert_eq!(ours.is_some(), code < 128);
        assert!(ours.is_none_or(|ours| ours.millimeters() == mm));
    });
}

// ---- Areas ----

/// The octets of each shape, from the figures of 3GPP TS 23.032 7.3.
fn shape_len(first: u8) -> Option<usize> {
    Some(match first >> 4 {
        0 => 7,
        1 => 8,
        3 => 11,
        5 if first & 15 >= 3 => 1 + 6 * usize::from(first & 15),
        8 => 9,
        9 => 14,
        10 | 11 | 13 => 13,
        12 | 14 => 18,
        _ => return None,
    })
}

const HIGH_ACCURACY_ELLIPSE: u8 = 11;

fn raw_area(octets: &[u8]) -> GadRaw {
    let mut raw = [0; GAD_RAW_SIZE];
    raw[..octets.len()].copy_from_slice(octets);
    raw
}

#[test]
fn areas_are_read_as_in_c_except_high_accuracy_ellipses() {
    let mut corrected = 0;
    replay("gad_read", |record| {
        let value = record.hex("in").unwrap();
        let mut expected = match signed(record, "rc") {
            0 => Ok(()),
            rc => Err(OsmoGadErr {
                rc,
                gad_type: signed(record, "error_type"),
                logmsg: record.get("log").unwrap().to_owned(),
            }),
        };
        if value
            .first()
            .is_some_and(|first| first >> 4 == HIGH_ACCURACY_ELLIPSE)
        {
            // LB-094: C expects three more octets than TS 23.032 7.3.3a has.
            corrected += 1;
            expected = (value.len() == 13).then_some(()).ok_or_else(|| OsmoGadErr {
                rc: -22,
                gad_type: 11,
                logmsg: format!(
                    "Error decoding GAD High-accuracy-ellipsoid-point-with-uncertainty-ellipse: \
                     GAD data with unexpected length: expected 13 bytes, got {}",
                    value.len()
                ),
            });
        }
        let mut raw = [0xa5; GAD_RAW_SIZE];
        assert_eq!(osmo_gad_raw_read(&mut raw, &value), expected);
        let read = if expected.is_ok() { value.len() } else { 0 };
        assert_eq!(raw[..read], value[..read]);
        assert!(raw[read..].iter().all(|octet| *octet == 0xa5));

        let ours = Area::decode(&value);
        let len = value.first().and_then(|first| shape_len(*first));
        match ours {
            Ok(area) => {
                let len = len.unwrap();
                assert_eq!(area.as_bytes(), &value[..len]);
                assert_eq!(area.shape().code(), value[0] >> 4);
            }
            Err(AreaError::Truncated) => assert!(value.len() < len.unwrap_or(1)),
            Err(AreaError::Shape(code)) => {
                assert_eq!((len, code), (None, value[0] >> 4));
            }
            Err(AreaError::PolygonPoints(points)) => {
                assert_eq!((len, 0x50 | points), (None, value[0]));
            }
        }
    });
    // Every length from 1 to 20, and 13 octets with spare bits.
    assert_eq!(corrected, 21);
}

#[test]
fn areas_are_written_as_in_c_except_high_accuracy_ellipses() {
    let mut corrected = 0;
    replay("gad_write", |record| {
        let raw = record.hex("raw").unwrap();
        let mut rc = signed(record, "rc");
        let mut expected = record.message.clone().unwrap().octets;
        if raw[0] >> 4 == HIGH_ACCURACY_ELLIPSE {
            assert_eq!(rc, 16);
            corrected += 1;
            rc = 13;
            expected.truncate(13);
        }
        let mut msg = Msgb::new(128).unwrap();
        assert_eq!(osmo_gad_raw_write(&mut msg, &raw_area(&raw)), Ok(rc));
        assert_eq!(msg.data(), expected);
        if rc >= 0 {
            assert_eq!(Area::decode(&raw).unwrap().as_bytes(), expected);
        }
    });
    assert_eq!(corrected, 16);
}

fn area(record: &Record) -> OsmoGad {
    OsmoGad {
        gad_type: record.number("type").unwrap(),
        lat: signed(record, "lat"),
        lon: signed(record, "lon"),
        unc: number(record, "unc"),
    }
}

#[test]
fn circles_encode_as_in_c_but_for_their_coordinates() {
    let mut corrected = 0;
    replay("gad_enc", |record| {
        let gad = area(record);
        let expected = record.hex("raw").map(|c| {
            let lat = u32::from_be_bytes([0, c[1], c[2], c[3]]);
            let lon = u32::from_be_bytes([0, c[4], c[5], c[6]]);
            let lat = latitude_code(gad.lat, lat).to_be_bytes();
            let lon = longitude_code(gad.lon, lon).to_be_bytes();
            let expected = [&c[..1], &lat[1..], &lon[1..], &c[7..]].concat();
            corrected += usize::from(expected != c);
            expected
        });
        let mut raw = [0xa5; GAD_RAW_SIZE];
        assert_eq!(osmo_gad_enc(&mut raw, &gad), signed(record, "rc"));
        let written = expected.as_deref().unwrap_or_default();
        assert_eq!(&raw[..written.len()], written);
        assert!(raw[written.len()..].iter().all(|octet| *octet == 0xa5));

        if gad.gad_type != GAD_TYPE_ELL_POINT_UNC_CIRCLE {
            return;
        }
        let point = Point::new(gad.lat, gad.lon);
        assert_eq!(point.is_some(), expected.is_some());
        if let (Some(point), Some(expected)) = (point, expected) {
            let uncertainty = Uncertainty::from_code(expected[7]).unwrap();
            assert_eq!(Area::circle(point, uncertainty).as_bytes(), expected);
        }
    });
    // Both poles, and the longitudes of -1 micro-degree and -0.5 degrees.
    assert_eq!(corrected, 4);
}

#[test]
fn circles_decode_as_in_c_also_with_the_spare_bit() {
    let mut corrected = 0;
    let mut known = HashMap::new();
    replay("gad_dec", |record| {
        let value = record.hex("raw").unwrap();
        let mut expected = area(record);
        let mut error = record.get("error_type").map(|_| OsmoGadErr {
            rc: signed(record, "rc"),
            gad_type: signed(record, "error_type"),
            logmsg: record.get("log").unwrap().to_owned(),
        });
        if value[0] >> 4 == 1 && value[7] >= 0x80 {
            // LB-095: the same circle as without the spare bit.
            corrected += 1;
            assert_eq!(error.take().unwrap().rc, -22);
            expected.unc = known[&(value[7] & 0x7f)];
        } else if error.is_none() {
            known.insert(value[7], expected.unc);
        }
        let mut gad = OsmoGad::default();
        let result = osmo_gad_dec(&mut gad, &raw_area(&value));
        assert_eq!(result.err(), error);
        assert_eq!(gad, expected);
        if error.is_none() {
            let ours = Area::decode(&value).unwrap();
            assert_eq!(ours.points(), [Point::new(gad.lat, gad.lon).unwrap()]);
            assert_eq!(ours.uncertainty().unwrap().millimeters(), gad.unc);
        }
    });
    assert_eq!(corrected, 128);
}

#[test]
fn names_and_texts_of_areas_match_c() {
    replay("gad_name", |record| {
        let name = osmo_gad_type_name(record.number("type").unwrap());
        assert_eq!(name, record.get("text").unwrap());
    });
    replay("gad_text", |record| {
        assert_eq!(osmo_gad_to_str(&area(record)), record.get("text").unwrap());
    });
}

// ---- Elements ----

fn location_type(record: &Record) -> (BssmapLeLocationType, Option<LocationType>) {
    let c = BssmapLeLocationType {
        location_information: record.number("info").unwrap(),
        positioning_method: record.number("method").unwrap(),
    };
    let method = PositioningMethod::from_code(c.positioning_method);
    let ours = match c.location_information {
        0 => Some(LocationType::CurrentLocation),
        1 => method.map(LocationType::AssistanceData),
        2 => method.map(LocationType::DecipheringKeys),
        _ => None,
    };
    (c, ours)
}

#[test]
fn location_types_encode_as_in_c() {
    replay("location_type_encode", |record| {
        let expected = &record.message.as_ref().unwrap().octets;
        let (c, ours) = location_type(record);
        let mut msg = Msgb::new(64).unwrap();
        let rc = osmo_bssmap_le_ie_enc_location_type(&mut msg, &c).unwrap();
        assert_eq!(i32::from(rc), signed(record, "rc"));
        assert_eq!(msg.data(), expected);
        assert!(ours.is_none_or(|ours| ours.encode() == expected[2..]));
    });
}

#[test]
fn location_types_decode_by_the_specification() {
    // What C reads without additional octets.
    let mut known = HashMap::new();
    replay("location_type_dec", |record| {
        if signed(record, "rc") == 0 {
            known.insert(record.hex("in").unwrap(), location_type(record).0);
        }
    });
    let (mut not_cleared, mut additional, mut ganss) = (0, 0, 0);
    replay("location_type_dec", |record| {
        let value = record.hex("in").unwrap();
        let (c, _) = location_type(record);
        let needed = value
            .len()
            .min(if value.first() == Some(&0) { 1 } else { 2 });
        let mut expected = known.get(&value[..needed]).copied();
        if expected.is_some() && signed(record, "rc") < 0 {
            additional += 1; // LB-097
        }
        if let ([information @ (1 | 2), method @ (4 | 5)], None) = (&value[..needed], expected) {
            ganss += 1; // LB-098
            expected = Some(BssmapLeLocationType {
                location_information: *information,
                positioning_method: *method,
            });
        }
        if expected.is_none() && c != BssmapLeLocationType::default() {
            not_cleared += 1; // LB-096
        }
        let mut lt = BssmapLeLocationType {
            location_information: 0xa5,
            positioning_method: 0xa5,
        };
        let rc = osmo_bssmap_le_ie_dec_location_type(&mut lt, &value);
        assert_eq!(rc, if expected.is_some() { 0 } else { -22 });
        assert_eq!(lt, expected.unwrap_or_default());
        let ours = LocationType::decode(&value);
        assert_eq!(ours.is_ok(), expected.is_some());
        if let Ok(ours) = ours {
            assert_eq!(ours.encode(), value[..needed]);
        }
    });
    // 0 with 2 and 3 octets, 1 and 2 with 3, and 0 with every second octet.
    assert_eq!(additional, 2 + 2 + 256);
    assert_eq!(ganss, 4);
    // 253 unknown kinds at 3 lengths, 1 and 2 without a method, and with 251 unknown ones.
    assert_eq!(not_cleared, 253 * 3 + 2 + 2 * 251);
}

fn lcs_cause(record: &Record, present: bool) -> (LcsCauseIe, Option<LcsCause>) {
    let c = LcsCauseIe {
        present,
        cause_val: record.number("cause").unwrap(),
        diag_val: octet(record, "diagnostic"),
    };
    let ours = LcsCauseCode::from_code(c.cause_val).map(|code| LcsCause {
        code,
        diagnostic: c.diag_val,
    });
    (c, ours)
}

/// The preferred API's result for a cause: C's, unless that leaves out a diagnostic (TD-024).
fn check_cause(cause: LcsCause, ours: Result<Vec<u8>, LocationError>, c: &[u8]) {
    if cause.diagnostic.is_some() && cause.code != LcsCauseCode::PositionMethodFailure {
        assert_eq!(ours, Err(LocationError::Diagnostic(cause.code)));
    } else {
        assert_eq!(ours.as_deref(), Ok(c));
    }
}

#[test]
fn lcs_causes_match_c_also_with_additional_octets() {
    replay("lcs_cause_encode", |record| {
        let expected = &record.message.as_ref().unwrap().octets;
        let (c, ours) = lcs_cause(record, true);
        let mut msg = Msgb::new(64).unwrap();
        let rc = osmo_lcs_cause_enc(&mut msg, &c).unwrap();
        assert_eq!(rc, signed(record, "rc"));
        assert_eq!(msg.data(), expected);
        if let Some(ours) = ours {
            check_cause(ours, ours.encode(), expected);
        }
    });
    let mut additional = 0;
    replay("lcs_cause_dec", |record| {
        let value = record.hex("in").unwrap();
        let mut rc = signed(record, "rc");
        if value.len() > 2 {
            // LB-097. C has read the first two by then.
            assert_eq!(rc, -22);
            additional += 1;
            rc = 0;
        }
        let (expected, ours) = lcs_cause(record, number(record, "present") == 1);
        let mut cause = LcsCauseIe {
            diag_val: Some(0xa5),
            ..LcsCauseIe::default()
        };
        assert_eq!(osmo_lcs_cause_dec(&mut cause, &value), rc);
        assert_eq!(cause, expected);
        let ours = ours.filter(|_| expected.present).map(|mut ours| {
            if ours.code != LcsCauseCode::PositionMethodFailure {
                ours.diagnostic = None;
            }
            ours
        });
        assert_eq!(LcsCause::decode(&value).ok(), ours);
    });
    assert_eq!(additional, 512);
}

// ---- Messages ----

#[test]
fn location_requests_match_c() {
    // An LCS Client Type and an LCS QoS, which go before the IMSI.
    const CLIENT: [u8; 9] = [0x48, 1, 0x20, 0x3e, 4, 0, 0x92, 0, 0];
    replay("location_request", |record| {
        let (c, ours) = location_type(record);
        let (mi_type, digits) = record.get("mi").unwrap().split_once('.').unwrap();
        let imsi = OsmoMobileIdentity::with_digits(mi_type.parse().unwrap(), digits.as_bytes());
        let params = Gsm0808PerformLocationRequest {
            location_type: c,
            imsi,
        };
        let msg = gsm0808_create_perform_location_request(&params);
        assert_eq!(built(msg), record.message);

        let is_imsi = mi_type == "1";
        let imsi = digits.parse().ok().filter(|_| is_imsi);
        let (Some(location_type), Some(message)) = (ours, elements(record)) else {
            return;
        };
        assert_eq!(imsi.is_some(), is_imsi);
        let current = location_type == LocationType::CurrentLocation;
        let mut request = PerformLocationRequest {
            location_type,
            client_type: None,
            quality_of_service: None,
            imsi,
        };
        if !current {
            assert_eq!(request.encode().ok().as_deref(), octets(&record.message));
        } else {
            let error = MessageError::Location(LocationError::MissingClient);
            assert_eq!(request.encode(), Err(error));
        }
        request.client_type = Some(0x20);
        request.quality_of_service = Some([0, 0x92, 0, 0]);
        let after_type = 1 + 2 + usize::from(message[2]);
        let (before, after) = message.split_at(after_type);
        let expected = with_elements([before, &CLIENT, after].concat(), &mut 0);
        assert_eq!(request.encode().ok().as_deref(), octets(&expected));
    });
}

#[test]
fn location_responses_match_c_except_high_accuracy_ellipses() {
    let mut corrected = 0;
    replay("location_response", |record| {
        let estimate = record.hex("estimate");
        let present = number(record, "present") == 1;
        let (cause, our_cause) = lcs_cause(record, present);
        let mut expected = record.message.clone();
        if let Some(HIGH_ACCURACY_ELLIPSE) = estimate.as_ref().map(|area| area[0] >> 4) {
            // LB-094, without a cause in the records.
            assert!(!present);
            corrected += 1;
            let mut message = elements(record).unwrap();
            message.truncate(3 + 13);
            message[2] = 13;
            expected = with_elements(message, &mut 0);
        }
        let params = Gsm0808PerformLocationResponse {
            location_estimate: estimate.as_deref().map(raw_area),
            lcs_cause: cause,
        };
        let msg = gsm0808_create_perform_location_response(&params);
        assert_eq!(built(msg), expected);

        let area = estimate.map(|octets| Area::decode(&octets));
        let result = match (area, present) {
            (Some(Ok(area)), false) if area.shape().code() <= 12 => Ok(Some(area)),
            (None, false) => Ok(None),
            (None, true) => match our_cause {
                Some(cause) => Err(cause),
                None => return,
            },
            // C doesn't know the shape, or sends an estimate and a cause (TD-024).
            _ => return,
        };
        let ours = PerformLocationResponse { result };
        match ours.encode() {
            Ok(ours) => assert_eq!(Some(ours.as_slice()), octets(&expected)),
            Err(error) => {
                let cause = ours.result.unwrap_err();
                assert!(cause.diagnostic.is_some());
                let error_code = LocationError::Diagnostic(cause.code);
                assert_eq!(error, MessageError::Location(error_code));
            }
        }
    });
    assert_eq!(corrected, 16);
}

#[test]
fn location_aborts_match_c() {
    replay("location_abort", |record| {
        for present in [true, false] {
            let (cause, ours) = lcs_cause(record, present);
            let msg = gsm0808_create_perform_location_abort(&cause);
            assert_eq!(built(msg), record.message);
            let Some(cause) = ours else { continue };
            match (PerformLocationAbort { cause }).encode() {
                Ok(ours) => assert_eq!(Some(ours.as_slice()), octets(&record.message)),
                Err(error) => {
                    assert!(cause.diagnostic.is_some());
                    let error_code = LocationError::Diagnostic(cause.code);
                    assert_eq!(error, MessageError::Location(error_code));
                }
            }
        }
    });
}
