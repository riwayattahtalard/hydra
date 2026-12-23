// Marelle finds this server on the home network: it asks everybody on one
// UDP port, and a server says where it listens. It tells nothing more than
// GET / does, and only to addresses of a private network.

import { createSocket, type Socket } from "node:dgram";
import { BlockList, isIPv4 } from "node:net";
import { hostname } from "node:os";
import { log, logError } from "./util.ts";

export const DISCOVERY_PORT = 47631;
export const QUESTION = "marelle-server?";
/** More questions than this in a second is no app looking for its server. */
const MOST_A_SECOND = 20;

const home = new BlockList();
for (const [network, prefix] of [["10.0.0.0", 8], ["172.16.0.0", 12], ["192.168.0.0", 16], ["169.254.0.0", 16], ["127.0.0.0", 8], ["100.64.0.0", 10]] as const) home.addSubnet(network, prefix);

export const isHome = (address: string) => isIPv4(address) && home.check(address);

/** Only a server that others can reach has something to answer. */
export const canBeFound = (host: string) => !["127.0.0.1", "localhost", "::1"].includes(host);

export function answerDiscovery({ port, id, listenOn = DISCOVERY_PORT, address }: { port: number; id: string; listenOn?: number; address?: string }): Socket {
  const answer = JSON.stringify({ name: "marelle-server", id, port, host: hostname().slice(0, 64) });
  const socket = createSocket({ type: "udp4", reuseAddr: true });
  let second = 0;
  let count = 0;
  socket.on("message", (message, from) => {
    if (message.length !== QUESTION.length || message.toString("latin1") !== QUESTION || !isHome(from.address)) return;
    const now = Math.trunc(Date.now() / 1000);
    if (now !== second) [second, count] = [now, 0];
    if (++count <= MOST_A_SECOND) socket.send(answer, from.port, from.address, () => {});
  });
  // The server works without it: its address can still be typed
  socket.on("error", (error) => {
    logError("Discovery", error);
    socket.close();
  });
  socket.bind(listenOn, address, () => log(`Marelle finds this server on its network (UDP ${socket.address().port})`));
  return socket;
}
