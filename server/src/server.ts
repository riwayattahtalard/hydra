// The whole server, routes included. `main.ts` runs it; the tests start it on a free port.

import { identify } from "./auth.ts";
import { createHttpServer } from "./http.ts";
import { startRealtime } from "./realtime.ts";
import "./files.ts";
import "./badges.ts";
import "./routes/account.ts";
import "./routes/leaderboards.ts";
import "./routes/bilan.ts";
import "./routes/profile.ts";
import "./routes/retro-link.ts";
import "./routes/library.ts";
import "./routes/souvenirs.ts";
import "./routes/screenshots.ts";
import "./routes/saves.ts";
import "./routes/friends.ts";
import "./routes/notifications.ts";
import "./routes/reviews.ts";
import "./routes/catalogue.ts";
import "./routes/misc.ts";
import "./routes/move.ts";
import "./routes/steam-link.ts";
import "./routes/epic-link.ts";
import "./routes/support.ts";
import "./routes/inbox.ts";

export function createServer() {
  const server = createHttpServer(identify);
  // A big save over a slow link takes longer than Node's 5 minutes
  server.requestTimeout = 60 * 60 * 1000;
  server.headersTimeout = 30_000;
  startRealtime(server);
  return server;
}
