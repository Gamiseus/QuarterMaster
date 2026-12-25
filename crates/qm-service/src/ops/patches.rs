//! Per-mod patch status from the cached simulation.
use crate::cache::Loadable;
use crate::dto::{ModPatchStatus, PatchState};
use crate::error::QmResult;
use crate::service::Service;
use qm_core::handshake::{PatchExecutionRecord, PatchOutcomeStatus};
use qm_core::patch::table::{skipped_for_requirement, SKIPPED_WITH_MOD_WARNING};
use qm_manager::diagnostics_extra::is_shadowed;
use qm_manager::SimulationReport;
use std::collections::{HashMap, HashSet};

impl Service {
    /// Patches of `mod_id` with their simulated outcome. `Loading` until the simulation is cached.
    pub fn mod_patches_get(&self, mod_id: &str) -> QmResult<Loadable<Vec<ModPatchStatus>>> {
        self.installed_mod(mod_id)?;
        Ok(match self.mods_patches_get(&[mod_id.to_string()]) {
            Loadable::Loading => Loadable::Loading,
            Loadable::Ready(mut m) => Loadable::Ready(m.remove(mod_id).unwrap_or_default()),
        })
    }

    /// The same for several mods in one answer; a mod that is not installed is left out.
    pub fn mods_patches_get(
        &self,
        ids: &[String],
    ) -> Loadable<HashMap<String, Vec<ModPatchStatus>>> {
        let Some(report) = self.inner.caches.simulation.get() else {
            return Loadable::Loading;
        };
        let disabled: HashSet<String> = self
            .active_profile()
            .map(|p| p.disabled_patches.into_iter().collect())
            .unwrap_or_default();
        Loadable::Ready(
            ids.iter()
                .filter(|id| self.installed_mod(id).is_ok())
                .map(|id| (id.clone(), Self::patches_of(&report, &disabled, id)))
                .collect(),
        )
    }

    fn patches_of(
        report: &SimulationReport,
        disabled: &HashSet<String>,
        mod_id: &str,
    ) -> Vec<ModPatchStatus> {
        let mut out: Vec<ModPatchStatus> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for file in &report.files_touched {
            for r in file.records.iter().filter(|r| r.mod_id == mod_id) {
                let named = named_id(mod_id, &r.patch_name);
                seen.insert(r.patch_id.clone());
                seen.insert(named.clone());
                let state = if disabled.contains(&r.patch_id) || disabled.contains(&named) {
                    PatchState::Disabled
                } else {
                    state_of(r)
                };
                out.push(ModPatchStatus {
                    patch_id: r.patch_id.clone(),
                    name: Some(r.patch_name.clone()).filter(|n| !n.is_empty()),
                    group: r.group.clone().filter(|g| !g.trim().is_empty()),
                    target_file: r.target_file.clone(),
                    state,
                    conflicts: report
                        .conflicts
                        .iter()
                        .filter(|c| {
                            c.patch_a_id == r.patch_id
                                || c.patch_b_id.as_deref() == Some(r.patch_id.as_str())
                        })
                        .cloned()
                        .collect(),
                    changed_by: r.changed_by.clone(),
                });
            }
        }
        // Disabled by `mod:name` id but absent from the (possibly stale) simulation.
        let prefix = format!("{mod_id}:");
        for id in disabled {
            if let Some(name) = id.strip_prefix(&prefix) {
                if !seen.contains(id) {
                    out.push(ModPatchStatus {
                        patch_id: id.clone(),
                        name: Some(name.to_string()).filter(|n| !n.is_empty()),
                        group: None,
                        target_file: String::new(),
                        state: PatchState::Disabled,
                        conflicts: Vec::new(),
                        changed_by: Vec::new(),
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            a.target_file
                .cmp(&b.target_file)
                .then_with(|| a.patch_id.cmp(&b.patch_id))
        });
        out
    }
}

fn named_id(mod_id: &str, name: &str) -> String {
    format!("{mod_id}:{name}")
}

pub(crate) fn state_of(r: &PatchExecutionRecord) -> PatchState {
    if r.status != PatchOutcomeStatus::SkippedDisabled && is_shadowed(r) {
        return PatchState::NotRun;
    }
    match r.status {
        PatchOutcomeStatus::Applied => PatchState::Applied,
        PatchOutcomeStatus::ZeroMatches
        | PatchOutcomeStatus::CountMismatch
        | PatchOutcomeStatus::Aborted => PatchState::Broken,
        PatchOutcomeStatus::SkippedDisabled => PatchState::Disabled,
        // A failed match under a skip policy is broken; a patch skipped only because its mod
        // was skipped (the simulator's exact marker warning), or because a patch it requires
        // did not apply (D64), stays skipped.
        PatchOutcomeStatus::SkippedByPolicy
            if skipped_with_mod(r) || skipped_for_requirement(r) =>
        {
            PatchState::Skipped
        }
        PatchOutcomeStatus::SkippedByPolicy => PatchState::Broken,
    }
}

fn skipped_with_mod(r: &PatchExecutionRecord) -> bool {
    r.warnings.iter().any(|w| w == SKIPPED_WITH_MOD_WARNING)
}
