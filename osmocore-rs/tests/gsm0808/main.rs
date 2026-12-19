//! BSSMAP (3GPP TS 48.008) and Global Call Reference (3GPP TS 29.205) comparisons against
//! committed C observations.

#[path = "../support/gsm0808_cell_id_fixture.rs"]
mod cell_id_fixture;
#[path = "../support/gsm0808_channel_fixture.rs"]
mod channel_fixture;
#[path = "../support/gsm0808_message_fixture.rs"]
mod message_fixture;
#[path = "../support/gsm0808_protocol_fixture.rs"]
mod protocol_fixture;

mod behavior;
mod cell_id_behavior;
mod cell_id_vectors;
mod channel_behavior;
mod channel_vectors;
mod group_call_behavior;
mod group_call_vectors;
mod handover_vectors;
mod location_behavior;
mod location_vectors;
mod message_behavior;
mod message_vectors;
mod protocol_vectors;
