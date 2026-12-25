//! Behavior of areas and location messages that the C records don't show.

use osmocore_rs::base::msgb::{Msgb, MsgbError};
use osmocore_rs::compat::gad::*;
use osmocore_rs::gsm::gad::*;
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::tlv::parse;

/// The codes of a point, as 3GPP TS 23.032 7.3.1 has them.
fn codes(latitude: i32, longitude: i32) -> (u32, u32) {
    let area = Area::from(Point::new(latitude, longitude).unwrap());
    let [0, a, b, c, d, e, f] = *area.as_bytes() else {
        panic!("{area:?} isn't a point");
    };
    let code = |a, b, c| u32::from_be_bytes([0, a, b, c]);
    (code(a, b, c), code(d, e, f))
}

#[test]
fn coordinates_have_the_codes_of_their_ranges() {
    assert_eq!(codes(0, 0), (0, 0));
    assert_eq!(codes(45_000_000, 90_000_000), (0x40_0000, 0x40_0000));
    assert_eq!(codes(-45_000_000, -90_000_000), (0xc0_0000, 0xc0_0000));
    assert_eq!(codes(90_000_000, -180_000_000), (0x7f_ffff, 0x80_0000));
    assert_eq!(codes(-90_000_000, 180_000_000), (0xff_ffff, 0x80_0000));
    // A code of longitude has 21.46 micro-degrees, and its range starts in the west.
    assert_eq!(codes(0, -1).1, 0xff_ffff);
    assert_eq!(codes(0, -21).1, 0xff_ffff);
    assert_eq!(codes(0, -22).1, 0xff_fffe);
    assert_eq!(codes(0, -42).1, 0xff_fffe);
    assert_eq!(codes(0, -43).1, 0xff_fffd);
}

#[test]
fn every_code_reads_as_a_coordinate_with_that_code() {
    for code in 0..1 << 24 {
        assert_eq!(osmo_gad_enc_lon(osmo_gad_dec_lon(code)), code);
        if code != 1 << 23 {
            assert_eq!(osmo_gad_enc_lat(osmo_gad_dec_lat(code)), code);
        }
    }
}

#[test]
fn points_are_on_earth() {
    assert_eq!(Point::new(90_000_001, 0), None);
    assert_eq!(Point::new(i32::MIN, 0), None);
    assert_eq!(Point::new(0, -180_000_001), None);
    let point = Point::new(-90_000_000, 180_000_000).unwrap();
    assert_eq!(
        (point.latitude(), point.longitude()),
        (-90_000_000, 180_000_000)
    );
}

#[test]
fn an_uncertainty_is_never_too_small() {
    for (millimeters, code) in [(0, 0), (1, 1), (1000, 1), (1001, 2), (1_806_627_477, 127)] {
        let uncertainty = Uncertainty::from_millimeters(millimeters).unwrap();
        assert_eq!(uncertainty.code(), code);
        assert!(uncertainty.millimeters() >= millimeters);
    }
    assert_eq!(Uncertainty::from_millimeters(1_806_627_478), None);
    assert_eq!(Uncertainty::from_code(128), None);
}

#[test]
fn a_polygon_has_its_points() {
    let mut octets = vec![0x53];
    let points = [(1_000_000, -2_000_000), (-3, 4), (0, 0)];
    for (latitude, longitude) in points {
        let (latitude, longitude) = codes(latitude, longitude);
        octets.extend(&latitude.to_be_bytes()[1..]);
        octets.extend(&longitude.to_be_bytes()[1..]);
    }
    let len = octets.len();
    octets.push(0xff);
    let area = Area::decode(&octets).unwrap();
    assert_eq!(area.shape(), Shape::Polygon);
    assert_eq!(area.as_bytes(), &octets[..len]);
    assert_eq!(area.uncertainty(), None);
    let read: Vec<_> = area.points();
    assert_eq!(read.len(), 3);
    for (read, (latitude, longitude)) in read.iter().zip(points) {
        assert!(read.latitude().abs_diff(latitude) <= 11);
        assert!(read.longitude().abs_diff(longitude) <= 22);
    }
    assert_eq!(Area::decode(&[0x52; 13]), Err(AreaError::PolygonPoints(2)));
}

#[test]
fn only_shapes_with_a_common_point_have_one() {
    for shape in Shape::ALL {
        assert_eq!(Shape::from_code(shape.code()), Some(*shape));
        let octets = [&[shape.code() << 4 | 3][..], &[0; 20]].concat();
        let area = Area::decode(&octets).unwrap();
        let expected = match shape.code() {
            5 => 3,
            11.. => 0,
            _ => 1,
        };
        assert_eq!(area.points().len(), expected, "{shape:?}");
    }
    assert_eq!(Shape::from_code(2), None);
    assert_eq!(Area::decode(&[]), Err(AreaError::Truncated));
    assert_eq!(Area::decode(&[0xf0; 20]), Err(AreaError::Shape(15)));
}

#[test]
fn a_full_message_is_an_error_for_an_area() {
    let mut msg = Msgb::new(6).unwrap();
    let raw = [0; GAD_RAW_SIZE];
    let error = Err(MsgbError::NotEnoughTailroom);
    assert_eq!(osmo_gad_raw_write(&mut msg, &raw), error);
    assert!(msg.data().is_empty());
}

#[test]
fn a_location_request_parses_into_its_elements() {
    let quality = QualityOfService::decode(&[0x01, 0x92, 0x85, 0x40]).unwrap();
    let request = PerformLocationRequest {
        location_type: LocationType::CurrentLocation,
        client_type: Some(LcsClientCode::EmergencyServices.into()),
        quality_of_service: Some(quality),
        imsi: Some("001010123456789".parse().unwrap()),
    };
    let message = request.encode().unwrap();
    assert_eq!(message[2], MessageType::PerformLocationRequest.code());
    let (elements, _) = parse(&BSSMAP_ELEMENTS, &message[3..], [None, None]).unwrap();
    let get = |id: ElementId| elements.get(id.code()).unwrap();
    assert_eq!(
        LocationType::decode(get(ElementId::LocationType)),
        Ok(LocationType::CurrentLocation)
    );
    assert_eq!(get(ElementId::LcsClientType), [0x30]);
    assert_eq!(get(ElementId::LcsQos), [0x01, 0x92, 0x85, 0x40]);
    assert_eq!(get(ElementId::Imsi).len(), 8);

    for (client_type, quality_of_service) in [
        (None, Some(quality)),
        (Some(LcsClientCode::ValueAdded.into()), None),
    ] {
        let request = PerformLocationRequest {
            client_type,
            quality_of_service,
            ..request
        };
        let error = MessageError::Location(LocationError::MissingClient);
        assert_eq!(request.encode(), Err(error));
    }
}

#[test]
fn reserved_values_of_elements_are_errors() {
    let location = LocationType::decode;
    assert_eq!(location(&[]), Err(LocationError::Truncated));
    assert_eq!(location(&[1]), Err(LocationError::Truncated));
    assert_eq!(location(&[3, 1]), Err(LocationError::Information(3)));
    assert_eq!(location(&[2, 0]), Err(LocationError::Method(0)));
    assert_eq!(LcsCause::decode(&[]), Err(LocationError::Truncated));
}
