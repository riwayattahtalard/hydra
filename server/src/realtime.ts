// The live connection: who is online, what they play, chats and notifications
// as they happen.

import type { IncomingMessage, Server } from "node:http";
import { WebSocketServer, type WebSocket } from "ws";
import { readToken } from "./auth.ts";
import { friendIds } from "./people.ts";
import { cable } from "./support.ts";
import { longId, nowIso } from "./util.ts";

const sockets = new Map<string, Set<WebSocket>>();
const alive = new WeakSet<WebSocket>();
/** The app reports a running game every 3 minutes. */
const SESSION_MS = 3.5 * 60 * 1000;
const sessions = new Map<string, { shop: string; objectId: string; startedAt: number; seenAt: number }>();

export const isOnline = (userId: string) => sockets.has(userId);

export function publish(userId: string, event: string, payload: object) {
  const open = sockets.get(userId);
  if (!open) return;
  const text = JSON.stringify({ v: 1, eventId: longId(), publishedAt: nowIso(), event, payload });
  for (const socket of open) if (socket.readyState === socket.OPEN) socket.send(text);
}

/** Marks a game as being played. True when that starts a session. */
export function playing(userId: string, shop: string, objectId: string): boolean {
  const now = Date.now();
  const session = sessions.get(userId);
  if (session && session.shop === shop && session.objectId === objectId && now - session.seenAt < SESSION_MS) {
    session.seenAt = now;
    return false;
  }
  sessions.set(userId, { shop, objectId, startedAt: now, seenAt: now });
  return true;
}

export function currentSession(userId: string) {
  const session = sessions.get(userId);
  if (!session) return null;
  if (Date.now() - session.seenAt > SESSION_MS || !isOnline(userId)) {
    sessions.delete(userId);
    return null;
  }
  return { shop: session.shop, objectId: session.objectId, seconds: Math.round((Date.now() - session.startedAt) / 1000) };
}

function presence(userId: string, online: boolean) {
  for (const friend of friendIds(userId)) publish(friend, "friendPresence", { friendId: userId, isOnline: online });
}

function connected(socket: WebSocket, userId: string) {
  const open = sockets.get(userId) ?? new Set();
  open.add(socket);
  sockets.set(userId, open);
  if (open.size === 1) presence(userId, true);
  alive.add(socket);
  socket.on("pong", () => alive.add(socket));
  socket.on("message", () => alive.add(socket));
  socket.on("error", () => socket.terminate());
  socket.on("close", () => {
    open.delete(socket);
    if (open.size > 0 || sockets.get(userId) !== open) return;
    sockets.delete(userId);
    // A connection that comes right back is not an absence
    setTimeout(() => {
      if (!isOnline(userId)) presence(userId, false);
    }, 5000).unref();
  });
}

export function startRealtime(server: Server) {
  const wss = new WebSocketServer({ noServer: true, maxPayload: 16 * 1024 });
  server.on("upgrade", (req: IncomingMessage, socket, head) => {
    socket.on("error", () => socket.destroy());
    const url = new URL(req.url ?? "/", "http://server");
    if (url.pathname === "/support/cable") {
      wss.handleUpgrade(req, socket, head, cable);
      return;
    }
    const token = /^Bearer (.+)$/.exec(String(req.headers.authorization ?? ""))?.[1] ?? "";
    const userId = url.pathname === "/realtime" ? readToken(token, "realtime") : null;
    if (!userId) {
      socket.end("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
      return;
    }
    wss.handleUpgrade(req, socket, head, (ws) => connected(ws, userId));
  });
  setInterval(() => {
    for (const open of sockets.values()) {
      for (const socket of open) {
        if (!alive.has(socket)) socket.terminate();
        else {
          alive.delete(socket);
          socket.ping();
        }
      }
    }
  }, 45_000).unref();
}
