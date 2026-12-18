// SPDX-License-Identifier: GPL-3.0-or-later

//! C's Global Call Reference functions from `gsm29205.h`, with C's struct, whose network ID
//! length can be anything, and C's status codes and partly written outputs.
//!
//! One C bug is corrected (LB-060 in `docs/libosmocore-bugs.md`): `osmo_dec_gcr` checks
//! the node ID's length.
//!
//! `msgb_put` aborts in C when a message has no room. `osmo_enc_gcr` returns an error
//! instead, having written nothing.

use crate::base::msgb::{Msgb, MsgbError};
use crate::gsm::gsm29205::{GcrError, GlobalCallReference};

const ENOENT: i32 = -2;
const EINVAL: i32 = -22;
const EBADMSG: i32 = -74;

/// `struct osmo_gcr_parsed`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OsmoGcrParsed {
    /// Octets of `net` in use.
    pub net_len: u8,
    /// Network ID.
    pub net: [u8; 5],
    /// Node ID.
    pub node: u16,
    /// Call reference ID.
    pub cr: [u8; 5],
}

/// The encoding, or `None` for a network ID that isn't 3 to 5 octets long.
pub(super) fn gcr_octets(gcr: &OsmoGcrParsed) -> Option<Vec<u8>> {
    let net = gcr.net.get(..usize::from(gcr.net_len))?;
    let reference = GlobalCallReference::new(net, gcr.node, gcr.cr).ok()?;
    Some(reference.encode())
}

/// `osmo_enc_gcr`: appends the Global Call Reference and returns the bytes added, 0 for no
/// reference or a network ID that isn't 3 to 5 octets long.
pub fn osmo_enc_gcr(msg: &mut Msgb, gcr: Option<&OsmoGcrParsed>) -> Result<u8, MsgbError> {
    let Some(bytes) = gcr.and_then(gcr_octets) else {
        return Ok(0);
    };
    msg.put_slice(&bytes)?;
    Ok(bytes.len() as u8)
}

/// `osmo_dec_gcr`: reads a Global Call Reference and returns the bytes read. An input that
/// is too short gives -74, a network ID that isn't 3 to 5 octets long -22, and another wrong
/// length -2. A failure leaves in `gcr` the fields before the one it's at, and the length
/// of the network ID.
pub fn osmo_dec_gcr(gcr: &mut OsmoGcrParsed, elem: &[u8]) -> i32 {
    // C checks the shortest length before it reads anything.
    if elem.len() < 13 {
        return EBADMSG;
    }
    gcr.net_len = elem[0];
    let decoded = GlobalCallReference::decode(elem);
    let code = match decoded {
        Ok(decoded) => {
            gcr.cr = decoded.call_reference_id();
            decoded.encoded_len() as i32
        }
        Err(GcrError::Truncated) => return EBADMSG,
        Err(GcrError::NetworkIdLength(_)) => return EINVAL,
        Err(GcrError::NodeIdLength(_) | GcrError::CallReferenceIdLength(_)) => ENOENT,
    };
    let end = 1 + usize::from(gcr.net_len);
    gcr.net[..end - 1].copy_from_slice(&elem[1..end]);
    if !matches!(decoded, Err(GcrError::NodeIdLength(_))) {
        gcr.node = u16::from_be_bytes([elem[end + 1], elem[end + 2]]);
    }
    code
}

/// `osmo_gcr_eq`: whether two references are equal, comparing only the octets of the network
/// ID in use. C reads past `net` for a length over 5; this compares all 5 octets then.
pub fn osmo_gcr_eq(a: &OsmoGcrParsed, b: &OsmoGcrParsed) -> bool {
    let len = usize::from(a.net_len).min(a.net.len());
    a.net_len == b.net_len && a.node == b.node && a.cr == b.cr && a.net[..len] == b.net[..len]
}
