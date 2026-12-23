// The long downloads, on their own thread: `node catalogue/worker.ts` jobs in
// order, so the API keeps answering meanwhile.

import { parentPort, workerData } from "node:worker_threads";
import { catalogue as db } from "../db.ts";
import { log, logError } from "../util.ts";
import { gatherFilters, keep } from "./games.ts";
import { syncCovers } from "./covers.ts";
import { syncExecutables } from "./executables.ts";
import { syncLaunchbox } from "./launchbox.ts";
import { syncSaveRules } from "./saverules.ts";
import { rematch } from "./sources.ts";
import { syncCharts, syncSteam } from "./steam.ts";

const jobs: Record<string, () => Promise<unknown>> = {
  charts: syncCharts,
  popular: () => syncSteam(3),
  saverules: syncSaveRules,
  executables: syncExecutables,
  launchbox: syncLaunchbox,
  covers: syncCovers,
  steam: () => syncSteam(),
};
for (const name of workerData as string[]) {
  const started = Date.now();
  parentPort?.postMessage(name);
  try {
    const count = await jobs[name]!();
    // The filters of what just came, before anyone sees it
    if (name === "popular" || name === "launchbox") gatherFilters();
    keep(`job:${name}`, true);
    log(`Catalogue: ${name} done in ${Math.round((Date.now() - started) / 1000)} s${typeof count === "number" ? ` (${count})` : ""}`);
  } catch (error) {
    keep(`job-failed:${name}`, true);
    logError(`Catalogue: ${name}`, error);
  }
}
rematch();
gatherFilters();
db.run("DELETE FROM cache WHERE (key LIKE 'similar:%' OR key LIKE 'featured:%') AND at < ?", Date.now() - 14 * 24 * 60 * 60 * 1000);
db.raw.exec("PRAGMA optimize; PRAGMA wal_checkpoint(TRUNCATE);");
