import type { GameStatus, LaunchRequest, PickRequest, StartupStatus } from "../../bindings";
import { appInfo } from "../fixtures";
import { fail, isGameBusy, jobs, log, openRequests, setGame, state, type Handlers } from "../state";

const startup: StartupStatus = { done: true, recovered: null, attached_pid: null };

/** Simulated launch: deploy, wait for Steam, run. */
function launch(req: LaunchRequest): GameStatus {
  if (isGameBusy()) fail("game_running", "The game is already running.");
  log.launches.push({ ...req });
  const modded = req.profile_id !== "vanilla" && !req.without_mods;
  const status: GameStatus = { stage: { stage: "deploying" }, profile_id: req.profile_id, is_modded: modded };
  state.game = status;
  setTimeout(() => setGame({ ...status, stage: { stage: "waiting_for_steam" } }), 600);
  setTimeout(() => setGame({ ...status, stage: { stage: "running", pid: 4242 } }), 1400);
  return status;
}

/** Next queued answer from `__qmMockInit.dialog`, else a fixed path for the picker kind. */
function pathsPick(req: PickRequest | undefined): string[] {
  const queue = state.init.dialog;
  if (queue && queue.length > 0) {
    const answer = queue.shift();
    return answer ? [answer] : [];
  }
  return [req?.folders ? "C:\\Mods\\NewMod" : "C:\\Games\\Mud and Blood\\mnb.exe"];
}

/** Opens only https links with a host, as the launcher does. */
function urlOpen(url: string): null {
  let parsed: URL | null = null;
  try {
    parsed = new URL(url);
  } catch {
    parsed = null;
  }
  if (parsed?.protocol !== "https:" || !parsed.hostname) fail("invalid_input", "Could not open the link.");
  log.openedUrls.push(url);
  return null;
}

export const handlers: Handlers = {
  app_info: () => appInfo,
  startup_status: () => startup,
  open_requests_take: () => openRequests.splice(0),
  game_status: () => state.game,
  game_launch: (args) => launch(args.req as LaunchRequest),
  jobs_list: () => jobs,
  url_open: (args) => urlOpen(String(args.url)),
  paths_pick: (args) => pathsPick(args.req as PickRequest | undefined),
};
