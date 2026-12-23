import { Worker } from "node:worker_threads";
import { config } from "../config.ts";
import { catalogue } from "../db.ts";
import { ApiError } from "../http.ts";
import { log, logError, sleep } from "../util.ts";
import { checkLaunchbox } from "./covers.ts";
import { cached, keep } from "./games.ts";
import { refreshSources } from "./sources.ts";

const HOUR = 60 * 60 * 1000;
/** Each job's age before it runs again. The quick ones come first. */
const JOBS: [name: string, maxAge: number][] = [
  ["charts", 12 * HOUR],
  ["popular", 24 * HOUR],
  ["saverules", 24 * HOUR],
  ["executables", 7 * 24 * HOUR],
  ["launchbox", 14 * 24 * HOUR],
  ["covers", 14 * 24 * HOUR],
  ["steam", 7 * 24 * HOUR],
];
/** After a failure (no internet yet, a site that is down), and after a crash. */
const RETRY = HOUR / 12;
const RETRY_CRASH = 2 * HOUR;

let worker: Worker | null = null;

function runDue() {
  if (worker || !config.catalogueSync) return;
  const due = JOBS.filter(([name, age]) => !cached(`job:${name}`, age) && !cached(`job-failed:${name}`, RETRY) && !cached(`job-crashed:${name}`, RETRY_CRASH)).map(([name]) => name);
  if (due.length === 0) return;
  log(`Catalogue: starting ${due.join(", ")}`);
  worker = new Worker(new URL("./worker.ts", import.meta.url), { workerData: due });
  let running = "";
  worker.on("message", (name: string) => (running = name));
  worker.on("error", (error) => {
    logError(`Catalogue: ${running} stopped`, error);
    // Out of memory, say: not again right away
    if (running) keep(`job-crashed:${running}`, true);
  });
  worker.on("exit", () => (worker = null));
}

export function startJobs() {
  runDue();
  setInterval(runDue, 60_000).unref();
  const often = () => {
    if (config.catalogueSync) checkLaunchbox().catch((error) => logError("LaunchBox images", error));
  };
  often();
  setInterval(often, 10 * 60 * 1000).unref();
  const sources = () => refreshSources().catch((error) => logError("Sources", error));
  sources();
  setInterval(sources, 15 * 60 * 1000).unref();
}
/** Waits for a new server's first games, a few seconds away: an empty page
 * would stay on the app's screen. The app gives a call 20 seconds. */
export async function firstGames(shop: "steam" | "launchbox", patience = 15_000) {
  const job = shop === "steam" ? "popular" : "launchbox";
  for (const end = Date.now() + patience; config.catalogueSync && !cached(`job:${job}`); await sleep(200)) {
    if (Date.now() < end && !cached(`job-failed:${job}`)) continue;
    // Slow to come: what is there already, or "try again" rather than nothing
    if (catalogue.get("SELECT 1 FROM games WHERE shop = ? LIMIT 1", shop)) return;
    throw new ApiError(503, "catalogue/not-ready");
  }
}
export const stopJobs = () => worker?.terminate();
