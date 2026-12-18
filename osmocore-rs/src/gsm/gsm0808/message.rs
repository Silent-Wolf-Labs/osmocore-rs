// SPDX-License-Identifier: GPL-3.0-or-later

//! BSSAP and BSSMAP message types.

codes! {
    /// The BSSAP message discriminator, the first octet of a BSSAP message (GSM 08.06 6.3).
    pub enum BssapType {
        0x00 Management = "MANAGEMENT",
        0x01 Dtap = "DTAP",
    }
}

codes! {
    /// The service access point in a DTAP message's data link connection identifier (DLCI,
    /// GSM 08.06 6.3.2).
    pub enum DlciSapi {
        0x00 RrMmCc = "RR/MM/CC",
        0x03 Sms = "SMS",
    }
}

codes! {
    /// A BSSMAP message type (3GPP TS 48.008 3.2.2.1).
    ///
    /// `ConnectionOrientedInformation` is from an earlier phase of the protocol, and the
    /// specification now reserves its value. libosmocore doesn't know the two MS
    /// registration enquiry messages.
    pub enum MessageType {
        0x01 AssignmentRequest = "ASSIGNMENT REQ",
        0x02 AssignmentComplete = "ASSIGNMENT COMPL",
        0x03 AssignmentFailure = "ASSIGNMENT FAIL",
        0x04 VgcsVbsSetup = "VGCS/VBS SETUP",
        0x05 VgcsVbsSetupAck = "VGCS/VBS SETUP ACK",
        0x06 VgcsVbsSetupRefuse = "VGCS/VBS SETUP REFUSE",
        0x07 VgcsVbsAssignmentRequest = "VGCS/VBS ASSIGN REQ",
        0x08 ChannelModifyRequest = "CHANNEL MODIFY REQUEST",
        0x10 HandoverRequest = "HANDOVER REQ",
        0x11 HandoverRequired = "HANDOVER REQUIRED",
        0x12 HandoverRequestAcknowledge = "HANDOVER REQ ACK",
        0x13 HandoverCommand = "HANDOVER CMD",
        0x14 HandoverComplete = "HANDOVER COMPLETE",
        0x15 HandoverSucceeded = "HANDOVER SUCCESS",
        0x16 HandoverFailure = "HANDOVER FAILURE",
        0x17 HandoverPerformed = "HANDOVER PERFORMED",
        0x18 HandoverCandidateEnquire = "HANDOVER CAND ENQ",
        0x19 HandoverCandidateResponse = "HANDOVER CAND RESP",
        0x1a HandoverRequiredReject = "HANDOVER REQ REJ",
        0x1b HandoverDetect = "HANDOVER DETECT",
        0x1c VgcsVbsAssignmentResult = "VGCS/VBS ASSIGN RES",
        0x1d VgcsVbsAssignmentFailure = "VGCS/VBS ASSIGN FAIL",
        0x1e VgcsVbsQueuingIndication = "VGCS/VBS QUEUING IND",
        0x1f UplinkRequest = "UPLINK REQ",
        0x20 ClearCommand = "CLEAR COMMAND",
        0x21 ClearComplete = "CLEAR COMPLETE",
        0x22 ClearRequest = "CLEAR REQUEST",
        0x25 SapiNReject = "SAPI N REJECT",
        0x26 Confusion = "CONFUSION",
        0x27 UplinkRequestAcknowledge = "UPLINK REQ ACK",
        0x28 Suspend = "SUSPEND",
        0x29 Resume = "RESUME",
        0x2a ConnectionOrientedInformation = "CONN ORIENT INFO",
        0x2b PerformLocationRequest = "PERFORM LOC REQ",
        0x2c LsaInformation = "LSA INFORMATION",
        0x2d PerformLocationResponse = "PERFORM LOC RESP",
        0x2e PerformLocationAbort = "PERFORM LOC ABORT",
        0x2f CommonId = "COMMON ID",
        0x30 Reset = "RESET",
        0x31 ResetAcknowledge = "RESET ACK",
        0x32 Overload = "OVERLOAD",
        0x34 ResetCircuit = "RESET CIRCUIT",
        0x35 ResetCircuitAcknowledge = "RESET CIRCUIT ACK",
        0x36 MscInvokeTrace = "MSC INVOKE TRACE",
        0x37 BssInvokeTrace = "BSS INVOKE TRACE",
        0x38 MsRegistrationEnquiryResponse = "MS REGISTRATION ENQUIRY RESPONSE",
        0x3a ConnectionlessInformation = "CONNLESS INFO",
        0x3b VgcsVbsAssignmentStatus = "VGCS/VBS ASSIGN STATUS",
        0x3c VgcsVbsAreaCellInfo = "VGCS/VBS AREA CELL INFO",
        0x3d ResetIpResource = "RESET IP RESOURCE",
        0x3e ResetIpResourceAcknowledge = "RESET IP RESOURCE ACK",
        0x3f MsRegistrationEnquiry = "MS REGISTRATION ENQUIRY",
        0x40 Block = "BLOCK",
        0x41 BlockingAcknowledge = "BLOCK ACK",
        0x42 Unblock = "UNBLOCK",
        0x43 UnblockingAcknowledge = "UNBLOCK ACK",
        0x44 CircuitGroupBlock = "CIRC GROUP BLOCK",
        0x45 CircuitGroupBlockingAcknowledge = "CIRC GROUP BLOCK ACK",
        0x46 CircuitGroupUnblock = "CIRC GROUP UNBLOCK",
        0x47 CircuitGroupUnblockingAcknowledge = "CIRC GROUP UNBLOCK ACK",
        0x48 UnequippedCircuit = "UNEQUIPPED CIRCUIT",
        0x49 UplinkRequestConfirmation = "UPLINK REQ CONF",
        0x4a UplinkReleaseIndication = "UPLINK REL IND",
        0x4b UplinkRejectCommand = "UPLINK REJ CMD",
        0x4c UplinkReleaseCommand = "UPLINK REL CMD",
        0x4d UplinkSeizedCommand = "UPLINK SEIZED CMD",
        0x4e ChangeCircuit = "CHANGE CIRCUIT",
        0x4f ChangeCircuitAcknowledge = "CHANGE CIRCUIT ACK",
        0x50 ResourceRequest = "RESOURCE REQ",
        0x51 ResourceIndication = "RESOURCE IND",
        0x52 Paging = "PAGING",
        0x53 CipherModeCommand = "CIPHER MODE CMD",
        0x54 ClassmarkUpdate = "CLASSMARK UPDATE",
        0x55 CipherModeComplete = "CIPHER MODE COMPLETE",
        0x56 QueuingIndication = "QUEUING INDICATION",
        0x57 CompleteLayer3Information = "COMPLETE LAYER 3",
        0x58 ClassmarkRequest = "CLASSMARK REQ",
        0x59 CipherModeReject = "CIPHER MODE REJECT",
        0x5a LoadIndication = "LOAD IND",
        0x60 VgcsAdditionalInformation = "VGCS ADDL INFO",
        0x61 VgcsSms = "VGCS SMS",
        0x62 NotificationData = "NOTIF DATA",
        0x63 UplinkApplicationData = "UPLINK APP DATA",
        0x70 InternalHandoverRequired = "INT HANDOVER REQ",
        0x71 InternalHandoverRequiredReject = "INT HANDOVER REQ REJ",
        0x72 InternalHandoverCommand = "INT HANDOVER CMD",
        0x73 InternalHandoverEnquiry = "INT HANDOVER ENQ",
        0x74 LclsConnectControl = "LCLS-CONNECT-CONTROL",
        0x75 LclsConnectControlAck = "LCLS-CONNECT-CONTROL-ACK",
        0x76 LclsNotification = "LCLS-NOTIFICATION",
        0x78 RerouteCommand = "REROUTE COMMAND",
        0x79 RerouteComplete = "REROUTE COMPLETE",
    }
}
