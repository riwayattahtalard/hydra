import { startJobs, stopJobs } from "./catalogue/jobs.ts";
import { backupDaily } from "./backup.ts";
import { cleanUp } from "./cleanup.ts";
import { config } from "./config.ts";
import { catalogue, db } from "./db.ts";
import { answerDiscovery, canBeFound } from "./discovery.ts";
import { createServer } from "./server.ts";
import { log, logError } from "./util.ts";

const server = createServer();
let finder: ReturnType<typeof answerDiscovery> | undefined;
server.listen(config.port, config.host, () => {
  log(`Marelle server on http://${config.host}:${config.port}, data in ${config.dataDir}`);
  if (!config.inviteCode && !config.local) log("INVITE_CODE is empty: nobody can create an account from the app");
  if (config.discovery && !config.local && canBeFound(config.host)) {
    finder = answerDiscovery({ port: config.port, id: String(db.get("SELECT value FROM meta WHERE key = 'server-id'")!.value) });
  }
});
startJobs();
// The Pi has a timer for it; a PC is off at night, so each start looks too
const backup = () => {
  try {
    backupDaily();
  } catch (error) {
    logError("Backup", error);
  }
};
if (config.local) {
  setTimeout(backup, 30_000).unref();
  setInterval(backup, 60 * 60 * 1000).unref();
}
const clean = () => cleanUp().catch((error) => logError("Cleanup", error));
setTimeout(clean, 60_000).unref();
setInterval(clean, 24 * 60 * 60 * 1000).unref();

let stopping = false;
async function stop() {
  if (stopping) return;
  stopping = true;
  try {
    finder?.close();
  } catch {
    // it closed itself after an error
  }
  server.close();
  server.closeAllConnections();
  await stopJobs();
  db.raw.close();
  catalogue.raw.close();
  process.exit(0);
}
for (const signal of ["SIGINT", "SIGTERM"] as const) process.on(signal, stop);
// The app that runs it is gone, crashed or not: its end of the pipe closes
if (config.local) process.stdin.on("end", stop).on("error", stop).resume();
