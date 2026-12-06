//! GSM 05.03 API comparisons against committed C observations.

#[path = "../support/gsm0503_codes_fixture.rs"]
mod gsm0503_codes_fixture;
#[path = "../support/gsm0503_csd_fixture.rs"]
mod gsm0503_csd_fixture;
#[path = "../support/gsm0503_egprs_fixture.rs"]
mod gsm0503_egprs_fixture;
#[path = "../support/gsm0503_fixture.rs"]
mod gsm0503_fixture;
#[path = "../support/gsm0503_pdtch_fixture.rs"]
mod gsm0503_pdtch_fixture;
#[path = "../support/gsm0503_rach_sch_fixture.rs"]
mod gsm0503_rach_sch_fixture;
#[path = "../support/gsm0503_tch_afs_fixture.rs"]
mod gsm0503_tch_afs_fixture;
#[path = "../support/gsm0503_tch_ahs_fixture.rs"]
mod gsm0503_tch_ahs_fixture;
#[path = "../support/gsm0503_tch_fr_fixture.rs"]
mod gsm0503_tch_fr_fixture;
#[path = "../support/gsm0503_tch_hr_fixture.rs"]
mod gsm0503_tch_hr_fixture;

mod codes;
mod csd;
mod egprs;
mod pdtch;
mod rach_sch;
mod tch_afs;
mod tch_ahs;
mod tch_fr;
mod tch_hr;

mod reference_vectors;
mod stealing_flags;
