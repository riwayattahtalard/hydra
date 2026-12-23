import { startJobs, stopJobs } from "./catalogue/jobs.ts";
import { cleanUp } from "./cleanup.ts";
import { config } from "./config.ts";
import { catalogue, db } from "./db.ts";
import { createServer } from "./server.ts";
import { log, logError } from "./util.ts";

const server = createServer();
server.listen(config.port, config.host, () => {
  log(`Marelle server on http://${config.host}:${config.port}, data in ${config.dataDir}`);
  if (!config.inviteCode && !config.local) log("INVITE_CODE is empty: nobody can create an account from the app");
});
startJobs();
const clean = () => cleanUp().catch((error) => logError("Cleanup", error));
setTimeout(clean, 60_000).unref();
setInterval(clean, 24 * 60 * 60 * 1000).unref();

let stopping = false;
async function stop() {
  if (stopping) return;
  stopping = true;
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
