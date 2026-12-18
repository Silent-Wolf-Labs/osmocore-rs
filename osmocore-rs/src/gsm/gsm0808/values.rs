// SPDX-License-Identifier: GPL-3.0-or-later

//! The values of elements that hold a single code.

codes! {
    /// A permitted speech version of the Channel Type element (3GPP TS 48.008 3.2.2.11),
    /// without its extension bit.
    ///
    /// HR2 isn't defined in this version of the protocol.
    pub enum PermittedSpeech {
        0x01 Fr1 = "FR1",
        0x05 Hr1 = "HR1",
        0x11 Fr2 = "FR2",
        0x15 Hr2 = "HR2",
        0x21 Fr3 = "FR3",
        0x25 Hr3 = "HR3",
        0x41 Fr4 = "FR4",
        0x42 Fr5 = "FR5",
        0x45 Hr6 = "HR6",
        0x46 Hr4 = "HR4",
    }
}

codes! {
    /// A codec type of the Speech Codec elements (3GPP TS 48.008 3.2.2.103).
    ///
    /// Types from 0x10 have an octet of their own, after one whose codec type is the
    /// extension code 0xf.
    pub enum SpeechCodecType {
        0x00 Fr1 = "FR1",
        0x01 Hr1 = "HR1",
        0x02 Fr2 = "FR2",
        0x03 Fr3 = "FR3",
        0x04 Hr3 = "HR3",
        0x09 Fr5 = "FR5",
        0x0b Hr6 = "HR6",
        0x0c Fr4 = "FR4",
        0x0d Hr4 = "HR4",
        0xfd CsData = "CSD",
    }
}

codes! {
    /// The value of a Chosen Encryption Algorithm element (3GPP TS 48.008 3.2.2.44): one
    /// more than the number of the A5 algorithm, where A5/0 is no encryption.
    pub enum ChosenEncryptionAlgorithm {
        0x01 A5_0 = "A5/0",
        0x02 A5_1 = "A5/1",
        0x03 A5_2 = "A5/2",
        0x04 A5_3 = "A5/3",
        0x05 A5_4 = "A5/4",
        0x06 A5_5 = "A5/5",
        0x07 A5_6 = "A5/6",
        0x08 A5_7 = "A5/7",
    }
}

codes! {
    /// How to connect a locally switched call (3GPP TS 48.008 3.2.2.116).
    pub enum LclsConfiguration {
        0x00 BothWay = "Connect both-way",
        0x01 BothWayBicastUl = "Connect both-way, bi-cast UL to CN",
        0x02 BothWaySendDl = "Connect both-way, send access DL from CN",
        0x03 BothWaySendDlBlockLocal = "Connect both-way, send access DL from CN, block local DL",
        0x04 BothWayBicastUlSendDl = "Connect both-way, bi-cast UL to CN, send access DL from CN",
        0x05 BothWayBicastUlSendDlBlockLocal = "Connect both-way, bi-cast UL to CN, send access DL from CN, block local DL",
    }
}

codes! {
    /// Whether to connect a call locally (3GPP TS 48.008 3.2.2.117).
    pub enum LclsConnectionStatusControl {
        0x00 Connect = "Connect",
        0x01 DoNotConnect = "Do not connect",
        0x02 Release = "Release LCLS",
        0x03 BicastUlAtHandover = "Bi-cast UL at Handover",
        0x04 BicastUlAndReceiveDlAtHandover = "Bi-cast UL and receive DL at Handover",
    }
}

codes! {
    /// Whether a call is locally switched (3GPP TS 48.008 3.2.2.119).
    pub enum LclsBssStatus {
        0x00 NotYetSwitched = "Call not yet locally switched",
        0x01 NotPossible = "Call not possible to be locally switched",
        0x02 NoLongerSwitched = "Call is no longer locally switched",
        0x03 ConfigurationNotSupported = "Requested LCLS configuration is not supported",
        0x04 Switched = "Call is locally switched with requested LCLS config",
    }
}
