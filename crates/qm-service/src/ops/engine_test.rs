//! Test in game (QM Engine, Stage C): a trial run of the active profile with only the mod
//! being made and the mods it requires. A trial changes the profile in memory only, backs the
//! save slot up first and stages the profile's own plan again afterwards (D68), so a test
//! leaves nothing behind.
use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::game::{GameStage, GameStatus};
use crate::ops::launch::{LaunchRequest, TrialRequest};
use crate::service::Service;
use qm_core::handshake::LaunchConfig;
use qm_core::live;
use qm_manager::runs::{LiveTest, TrialChanges, TrialInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long the game may take to answer: it only listens between two frames.
const ANSWER: Duration = Duration::from_secs(10);
const MSG_NOT_LISTENING: &str = "No test is running that listens. Start one with Test in game.";
const MSG_NO_ANSWER: &str =
    "The game did not answer within 10 seconds. It may still be loading, or stand still.";

/// The number of the last thing asked of a running test.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// The mod folder the running test was last given, with the Lua that hands over its tables.
static SENT: Mutex<Option<(String, String)>> = Mutex::new(None);

/// One sending at a time: each starts from what the one before it left in the game.
static SENDING: Mutex<()> = Mutex::new(());

/// What came of handing the running test a mod's tables as they are now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct LiveSent {
    /// The tables that had changed and are in the game now.
    pub done: Vec<String>,
    /// What was taken out of the files and still holds until the next test.
    pub stays: Vec<String>,
    /// What the loader said about the files.
    pub warnings: Vec<String>,
}

/// What the game made of a piece of Lua.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct LiveAnswer {
    /// False when it failed: `text` says why.
    pub ok: bool,
    /// What it printed and gave back, a line each.
    pub text: String,
}

/// A mod a test needs, with whether it can run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineTestMod {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub enabled: bool,
}

/// Why a test cannot run yet, and what fixes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EngineTestBlock {
    /// The mod folder has no id (no `mod.json` and no `[manifest] id`).
    NoId,
    /// The launcher's mod set has no mod with this id (the Library side without a copy).
    NotInSet,
    /// The active profile has the mod, or one it requires, turned off.
    Off,
    /// A mod it requires is not installed.
    RequiredMissing,
    /// The Vanilla profile runs no mods.
    Vanilla,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineTestPlan {
    pub mod_id: String,
    pub mod_name: String,
    pub in_set: bool,
    pub enabled: bool,
    /// The mods it requires, followed through their own requirements.
    pub requires: Vec<EngineTestMod>,
    /// Mods on in the active profile that the test turns off.
    pub turned_off: Vec<EngineTestMod>,
    pub blocked: Option<EngineTestBlock>,
    /// The reason in plain words, when blocked.
    pub message: Option<String>,
    /// The launcher is on the Workspace side.
    pub workspace_mode: bool,
}

impl Service {
    /// What a test of the workspace mod in `folder` would run, or why it cannot.
    pub fn engine_test_plan(&self, folder: &str) -> QmResult<EngineTestPlan> {
        let dir = self.engine_project_dir(folder)?;
        let workspace_mode = self.paths().workspace_mode;
        let own = qm_manager::library::inspect_mod_directory(&dir, false).ok();
        let (mod_id, mod_name) = match &own {
            Some(m) if !m.manifest.id.trim().is_empty() => {
                (m.manifest.id.clone(), m.manifest.name.clone())
            }
            _ => {
                return Ok(blocked_plan(
                    String::new(),
                    folder.to_string(),
                    workspace_mode,
                    EngineTestBlock::NoId,
                    "This mod has no id yet: give it a mod.json with an id first.".to_string(),
                ))
            }
        };
        let profile = self.active_profile()?;
        if profile.id == qm_manager::profiles::VANILLA_ID {
            return Ok(blocked_plan(
                mod_id,
                mod_name,
                workspace_mode,
                EngineTestBlock::Vanilla,
                "The Vanilla profile runs no mods. Pick another profile to test in.".to_string(),
            ));
        }
        let installed = self.installed_mods();
        let find = |id: &str| {
            installed
                .iter()
                .find(|m| m.manifest.id.eq_ignore_ascii_case(id))
        };
        let is_on = |id: &str| {
            profile
                .enabled_mods
                .iter()
                .any(|e| e.eq_ignore_ascii_case(id))
        };
        // The mods it requires, through their own requirements; the workspace copy's list
        // first (it may be newer than an installed copy).
        let mut seen: BTreeSet<String> = BTreeSet::new();
        seen.insert(mod_id.to_ascii_lowercase());
        let mut queue: Vec<String> = own
            .as_ref()
            .map(|m| m.manifest.relationships.requires.keys().cloned().collect())
            .unwrap_or_default();
        queue.sort();
        let mut requires = Vec::new();
        while let Some(id) = queue.pop() {
            if !seen.insert(id.to_ascii_lowercase()) {
                continue;
            }
            let m = find(&id);
            if let Some(m) = m {
                let mut next: Vec<String> =
                    m.manifest.relationships.requires.keys().cloned().collect();
                next.sort();
                queue.extend(next);
            }
            requires.push(EngineTestMod {
                name: m.map_or_else(|| id.clone(), |m| m.manifest.name.clone()),
                installed: m.is_some(),
                enabled: is_on(&id),
                id,
            });
        }
        requires.sort_by_key(|a| a.name.to_lowercase());
        let turned_off: Vec<EngineTestMod> = profile
            .enabled_mods
            .iter()
            .filter(|e| !seen.contains(&e.to_ascii_lowercase()))
            .map(|e| EngineTestMod {
                id: e.clone(),
                name: find(e).map_or_else(|| e.clone(), |m| m.manifest.name.clone()),
                installed: find(e).is_some(),
                enabled: true,
            })
            .collect();
        let in_set = find(&mod_id).is_some();
        let enabled = is_on(&mod_id);
        let (blocked, message) = if !in_set {
            (
                Some(EngineTestBlock::NotInSet),
                Some(if workspace_mode {
                    format!("The launcher has not read {mod_name} yet. \"Make it ready\" reads the workspace folder again and turns on what the test needs.")
                } else {
                    format!("The library has no copy of {mod_name}. \"Make it ready\" copies your workspace mods into it and turns on what the test needs.")
                }),
            )
        } else if let Some(m) = requires.iter().find(|r| !r.installed) {
            (
                Some(EngineTestBlock::RequiredMissing),
                Some(format!(
                    "{mod_name} requires {}, which is not installed.",
                    m.name
                )),
            )
        } else if !enabled || requires.iter().any(|r| !r.enabled) {
            let mut off: Vec<&str> = Vec::new();
            if !enabled {
                off.push(&mod_name);
            }
            off.extend(
                requires
                    .iter()
                    .filter(|r| !r.enabled)
                    .map(|r| r.name.as_str()),
            );
            (
                Some(EngineTestBlock::Off),
                Some(format!("Off in the active profile: {}.", off.join(", "))),
            )
        } else {
            (None, None)
        };
        Ok(EngineTestPlan {
            mod_id,
            mod_name,
            in_set,
            enabled,
            requires,
            turned_off,
            blocked,
            message,
            workspace_mode,
        })
    }

    /// Runs the test: a trial of the active profile with every other mod turned off.
    pub fn engine_test_launch(&self, folder: &str, how: LiveTest) -> QmResult<GameStatus> {
        let plan = self.engine_test_plan(folder)?;
        if let Some(message) = plan.message.filter(|_| plan.blocked.is_some()) {
            return Err(QmError::new(ErrorKind::InvalidInput, message));
        }
        let label = format!("Test of {}", plan.mod_name);
        let dir = self.engine_project_dir(folder)?;
        let begins = data_of(&dir).map(|(lua, _)| (folder.to_string(), lua));
        *SENT.lock().unwrap_or_else(|e| e.into_inner()) = begins.ok();
        if plan.turned_off.is_empty() {
            // Nothing else is on: a trial that leaves nothing out, for its save backup.
            let launch = LaunchRequest {
                profile_id: self.paths().load_settings().active_profile_id,
                method: None,
                without_mods: false,
                without_backup: false,
            };
            let trial = TrialInfo {
                step: 1,
                label,
                live: Some(how),
                ..TrialInfo::default()
            };
            return self.launch(launch, Some(trial));
        }
        self.launch_trial(
            TrialRequest {
                changes: TrialChanges {
                    disable_mods: plan.turned_off.iter().map(|m| m.id.clone()).collect(),
                    ..TrialChanges::default()
                },
                label,
                method: None,
                bisect_id: None,
                step: None,
            },
            Some(how),
        )
    }

    /// The Mods folder of the running test, when it is one that listens.
    fn live_mods(&self) -> Option<PathBuf> {
        let status = self.game_status();
        if !matches!(status.stage, GameStage::Running { .. }) {
            return None;
        }
        let mods = self
            .paths()
            .profiles_dir
            .join(status.profile_id?)
            .join("Mods");
        let cfg = LaunchConfig::load_from_mod_dir(&mods).ok().flatten()?;
        cfg.live.then_some(mods)
    }

    /// Whether a test runs that has loaded and listens.
    pub fn engine_live_ready(&self) -> bool {
        self.live_mods().is_some_and(|m| live::is_ready(&m))
    }

    /// Runs Lua in the test that runs, and waits for what it gives.
    pub fn engine_live_run(&self, code: &str) -> QmResult<LiveAnswer> {
        let mods = self
            .live_mods()
            .ok_or_else(|| QmError::new(ErrorKind::InvalidInput, MSG_NOT_LISTENING))?;
        let id = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
        live::ask(&mods, id, code).or_kind(ErrorKind::Io)?;
        let until = Instant::now() + ANSWER;
        while Instant::now() < until {
            if let Some(said) = live::heard(&mods, &id.to_string()) {
                let (how, text) = said.split_once('\n').unwrap_or((said.as_str(), ""));
                return Ok(LiveAnswer {
                    ok: how == "ok",
                    text: text.to_string(),
                });
            }
            if self.live_mods().is_none() {
                return Err(QmError::new(ErrorKind::InvalidInput, MSG_NOT_LISTENING));
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        // Not to be run later, when somebody has asked again.
        live::forget(&mods, id);
        Err(QmError::new(ErrorKind::Internal, MSG_NO_ANSWER))
    }

    /// Hands the running test what changed in the mod's data tables since it began, or since the
    /// last time.
    pub fn engine_live_send(&self, folder: &str) -> QmResult<LiveSent> {
        let _one = SENDING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.engine_project_dir(folder)?;
        let (now, warnings) = data_of(&dir)?;
        let before = SENT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .filter(|(f, _)| f == folder)
            .map(|(_, lua)| lua)
            .ok_or_else(|| {
                QmError::new(
                    ErrorKind::InvalidInput,
                    "The test that runs is not one of this mod. Start one with Test in game.",
                )
            })?;
        let mut sent = LiveSent {
            warnings,
            ..LiveSent::default()
        };
        if now == before {
            return Ok(sent);
        }
        let got = self.engine_live_run(&format!(
            "return sent(function(QM)\n{before}\nend, function(QM)\n{now}\nend)"
        ))?;
        if !got.ok {
            return Err(QmError::new(ErrorKind::Internal, got.text));
        }
        *SENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((folder.to_string(), now));
        for line in got.text.lines() {
            if let Some(name) = line.strip_prefix("done ") {
                sent.done.push(name.to_string());
            } else if let Some(what) = line.strip_prefix("stays ") {
                sent.stays.push(what.to_string());
            }
        }
        Ok(sent)
    }

    /// Ends the running test as its player would: the game saves and closes by itself.
    pub fn engine_test_stop(&self) -> QmResult<()> {
        let mods = self
            .live_mods()
            .ok_or_else(|| QmError::new(ErrorKind::InvalidInput, MSG_NOT_LISTENING))?;
        let id = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
        live::ask(&mods, id, "love.event.quit()").or_kind(ErrorKind::Io)
    }
}

/// The Lua that hands the game a mod's data tables, as its files stand, and what the loader said.
fn data_of(dir: &std::path::Path) -> QmResult<(String, Vec<String>)> {
    let (lua, warnings) = qm_core::patch::loader::mod_data_lua(dir, true)
        .map_err(|e| QmError::new(ErrorKind::InvalidInput, format!("{e:#}")))?;
    Ok((lua.unwrap_or_default(), warnings))
}

fn blocked_plan(
    mod_id: String,
    mod_name: String,
    workspace_mode: bool,
    why: EngineTestBlock,
    message: String,
) -> EngineTestPlan {
    EngineTestPlan {
        mod_id,
        mod_name,
        in_set: false,
        enabled: false,
        requires: Vec::new(),
        turned_off: Vec::new(),
        blocked: Some(why),
        message: Some(message),
        workspace_mode,
    }
}
