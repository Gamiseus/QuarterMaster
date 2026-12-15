//! The apply's `LineMap` on the fixture cases: each record's regions are exactly the lines
//! it wrote that are still in the text, as the map and the journal replay both show them.

use crate::common;
#[allow(unused_imports)]
use crate::common::{case_names, fixtures, launch_configs, read_tree, vanilla_files};

use qm_core::handshake::{LaunchConfig, PatchOutcomeStatus};
use qm_core::patch::table::PatchTable;
use qm_core::prepare::simulate_buffer;

fn load_case(case: &str) -> PatchTable {
    common::load_case(case)
}

#[test]
fn records_get_exact_regions() {
    // halt_follow: GCore's `at` re-emits a line TO anchors on; every applied pattern record's
    // regions are exactly the lines its record wrote that are still in the text.
    for case in case_names() {
        let table = load_case(&case);
        for (file, text) in vanilla_files(&case) {
            if !table.needs_patching(&file) {
                continue;
            }
            let prep = table.prepare();
            let (_, t) =
                simulate_buffer(&table, &prep, &LaunchConfig::default(), &file, &text).unwrap();
            for (idx, rec) in t.records.iter().enumerate() {
                let want: Vec<(usize, usize)> = t
                    .lines
                    .record_runs()
                    .get(&(idx as u32))
                    .cloned()
                    .unwrap_or_default();
                let got: Vec<(usize, usize)> = rec
                    .regions
                    .iter()
                    .map(|r| (r.start_line, r.end_line))
                    .collect();
                assert_eq!(got, want, "case {case}, {file}, {}", rec.patch_id);
                // The replay agrees on which lines the record wrote.
                let runs = t.trace.runs_of_record(idx);
                assert_eq!(runs, want, "case {case}, {file}, {}", rec.patch_id);
                if rec.status != PatchOutcomeStatus::Applied
                    && rec.status != PatchOutcomeStatus::CountMismatch
                {
                    assert!(
                        rec.regions.is_empty(),
                        "case {case}: {} has regions",
                        rec.patch_id
                    );
                }
            }
        }
    }
}
