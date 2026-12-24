// The long downloads, on their own thread: `node catalogue/worker.ts` jobs in
// order, so the API keeps answering meanwhile.

import { parentPort, workerData } from "node:worker_threads";
import { catalogue as db } from "../db.ts";
import { log, logError } from "../util.ts";
import { forget, gatherFilters, keep } from "./games.ts";
import { syncCovers } from "./covers.ts";
import { syncExecutables } from "./executables.ts";
import { syncLaunchbox } from "./launchbox.ts";
import { syncSaveRules } from "./saverules.ts";
import { rematch } from "./sources.ts";
import { syncCharts, syncSteam } from "./steam.ts";
import { writeTitles } from "./titles.ts";

const jobs: Record<string, () => Promise<unknown>> = {
  charts: syncCharts,
  popular: () => syncSteam(3),
  saverules: syncSaveRules,
  executables: syncExecutables,
  launchbox: syncLaunchbox,
  covers: syncCovers,
  steam: () => syncSteam(),
};
const queue = [...(workerData as string[])];
const again = new Set<string>();
for (let name = queue.shift(); name; name = queue.shift()) {
  const started = Date.now();
  parentPort?.postMessage(name);
  try {
    const count = await jobs[name]!();
    forget(`job-failed:${name}`);
    // The filters of what just came, before anyone sees it
    if (name === "popular" || name === "launchbox") gatherFilters();
    if (["popular", "launchbox", "steam"].includes(name)) await writeTitles();
    keep(`job:${name}`, true);
    log(`Catalogue: ${name} done in ${Math.round((Date.now() - started) / 1000)} s${typeof count === "number" ? ` (${count})` : ""}`);
  } catch (error) {
    keep(`job-failed:${name}`, true);
    // A passing failure: once more after the next job, not after the long ones
    if (!again.has(name)) queue.splice(1, 0, name);
    again.add(name);
    logError(`Catalogue: ${name}`, error);
  }
}
rematch();
gatherFilters();
db.run("DELETE FROM cache WHERE (key LIKE 'similar:%' OR key LIKE 'featured:%') AND at < ?", Date.now() - 14 * 24 * 60 * 60 * 1000);
db.raw.exec("PRAGMA optimize; PRAGMA wal_checkpoint(TRUNCATE);");
