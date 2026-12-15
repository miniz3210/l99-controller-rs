//! Test only: the record of a good flash made by the flash engine (`l99_fw::flash`) is the record the Designer reads, and it gives the estimate for the next flash.

use crate::flash_ui::estimate_json;
use l99_fw::flash::{run, FlashPlan, Identity, IdentityVerdict, Progress};
use l99_fw::flash_sim::{SimClock, SimLink};
use std::sync::atomic::AtomicBool;

fn accept(_: &Identity) -> IdentityVerdict {
    IdentityVerdict::Accept
}

fn good_flash(bytes: usize, block: usize, speed_bps: u64) -> l99_fw::flash::FlashReport {
    let img: Vec<u8> = (0..bytes).map(|i| (i % 251) as u8).collect();
    let clock = SimClock::new();
    let mut link = SimLink::new(clock.clone());
    link.speed_bps = speed_bps;
    link.verify_ms = 2_000;
    let plan = FlashPlan::new(&img, "OFFLINE_ONLY_x_NOT_FOR_FLASH.bin", block);
    let cancel = AtomicBool::new(false);
    run(&mut link, &plan, &clock, &accept, &cancel, &mut |_p: &Progress| {})
}

#[test]
fn the_record_of_a_good_flash_gives_the_estimate_for_the_next_one() {
    let rep = good_flash(2_000_000, 100_000, 5_000);
    assert!(rep.succeeded(), "{:?}", rep.error);
    let text = rep.record_text("2026-12-15 12:00:00", Some("ab12")).expect("a record for a good flash");
    let v: serde_json::Value = serde_json::from_str(&text).expect("the record is valid JSON");
    assert_eq!(v["result"], "OK");
    assert_eq!(v["time"], "2026-12-15 12:00:00");
    assert_eq!(v["bytes"], 2_000_000);
    assert_eq!(v["duration_s"], 402.0);
    assert_eq!(v["layout_sha256"], "ab12");
    assert_eq!(v["image"], "OFFLINE_ONLY_x_NOT_FOR_FLASH.bin");
    // 400 s of transfer and 2 s of verify: 402 s for 2 MB, so 201 s for 1 MB
    let e = estimate_json(Some(&v), 2_000_000);
    assert_eq!((e["basis"].clone(), e["seconds"].clone()), (serde_json::json!("measured"), serde_json::json!(402)));
    assert_eq!(e["measured"]["time"], "2026-12-15 12:00:00");
    assert_eq!(estimate_json(Some(&v), 1_000_000)["seconds"], 201);
}

#[test]
fn a_flash_that_did_not_succeed_gives_no_record_so_the_estimate_stays_ten_minutes() {
    let img: Vec<u8> = vec![1u8; 2_000_000];
    let clock = SimClock::new();
    let mut link = SimLink::new(clock.clone());
    link.verify_result = Ok(l99_fw::flash::VerifyOutcome::Mismatch);
    let plan = FlashPlan::new(&img, "OFFLINE_ONLY_x_NOT_FOR_FLASH.bin", 100_000);
    let cancel = AtomicBool::new(false);
    let rep = run(&mut link, &plan, &clock, &accept, &cancel, &mut |_p: &Progress| {});
    assert!(!rep.succeeded());
    assert!(rep.record_text("t", None).is_none());
    assert_eq!(estimate_json(None, 2_000_000)["seconds"], 600);
    assert!(rep.log_line("2026-12-15 12:00:00").contains("FAILED"));
}
