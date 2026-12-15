//! A panicking service start still produces a finished startup report.
use qm_launcher_lib::commands::{run_startup, STARTUP_FAILED};

#[test]
fn panicking_start_reports_failure() {
    let report = run_startup(|| panic!("boom"));
    assert_eq!(report.recovered.as_deref(), Some(STARTUP_FAILED));
    assert!(report.attached_pid.is_none());
    assert!(report.watch.is_none());
}
