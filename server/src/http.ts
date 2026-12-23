// The HTTP server: routes, JSON bodies (gzip too), errors as { code, message }.

import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import { promisify } from "node:util";
import { gunzip, gzip } from "node:zlib";
import { config } from "./config.ts";
import { logError, sha256 } from "./util.ts";

const unzip = promisify(gunzip);
const zip = promisify(gzip);
const MAX_BODY = 8 * 1024 * 1024;

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  constructor(status: number, code: string) {
    super(code);
    this.status = status;
    this.code = code;
  }
}

export interface Ctx {
  req: IncomingMessage;
  res: ServerResponse;
  url: URL;
  query: URLSearchParams;
  params: Record<string, string>;
  /** This server's address as the client reached it, without a last slash. */
  base: string;
  ip: string;
  /** The signed-in user's id; routes that need one use `requireUser`. */
  userId: string | null;
  json(): Promise<any>;
}

/** What a handler returns to send the response itself. */
export const HANDLED = Symbol("handled");
type Handler = (ctx: Ctx) => unknown;
interface Route {
  method: string;
  parts: string[];
  handler: Handler;
}
const routes: Route[] = [];

/** Registers a route. `:name` matches one part of the path. The first match wins. */
export function route(method: string, path: string, handler: Handler) {
  routes.push({ method, parts: path.split("/").slice(1), handler });
}

function match(method: string, path: string) {
  const parts = path.split("/").slice(1);
  let known = false;
  next: for (const candidate of routes) {
    if (candidate.parts.length !== parts.length) continue;
    const params: Record<string, string> = {};
    for (let i = 0; i < parts.length; i++) {
      const wanted = candidate.parts[i]!;
      if (wanted.startsWith(":")) {
        try {
          params[wanted.slice(1)] = decodeURIComponent(parts[i]!);
        } catch {
          continue next;
        }
      } else if (wanted !== parts[i]) continue next;
    }
    known = true;
    if (candidate.method === method) return { handler: candidate.handler, params };
  }
  return known ? "method" : null;
}

export async function readBody(req: IncomingMessage, limit = MAX_BODY): Promise<Buffer> {
  const chunks: Buffer[] = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    if (size > limit) throw new ApiError(413, "request/too-large");
    chunks.push(chunk);
  }
  const body = Buffer.concat(chunks);
  if (req.headers["content-encoding"] !== "gzip") return body;
  try {
    return await unzip(body, { maxOutputLength: limit * 4 });
  } catch {
    throw new ApiError(400, "request/bad-gzip");
  }
}

function baseUrl(req: IncomingMessage): string {
  if (config.publicUrl) return config.publicUrl;
  const forwarded = config.trustProxy ? String(req.headers["x-forwarded-proto"] ?? "") : "";
  const host = String(req.headers.host ?? `localhost:${config.port}`);
  const safe = /^[a-z0-9.\-_[\]:]+$/i.test(host) ? host : `localhost:${config.port}`;
  return `${forwarded === "https" ? "https" : "http"}://${safe}`;
}

function clientIp(req: IncomingMessage): string {
  if (config.trustProxy) {
    // The proxy adds the address it saw at the end; what comes before can be forged.
    const forwarded = String(req.headers["x-forwarded-for"] ?? "").split(",").at(-1)?.trim();
    if (forwarded) return forwarded;
  }
  return req.socket.remoteAddress ?? "";
}

// ---- rate limits: a bucket per key that refills over `windowMs`

const buckets = new Map<string, { left: number; at: number; full: number }>();
setInterval(() => {
  for (const [key, bucket] of buckets) if (Date.now() - bucket.at > bucket.full) buckets.delete(key);
}, 60_000).unref();

export function rateLimit(key: string, max: number, windowMs: number) {
  const now = Date.now();
  const bucket = buckets.get(key) ?? { left: max, at: now, full: windowMs };
  bucket.left = Math.min(max, bucket.left + ((now - bucket.at) / windowMs) * max);
  bucket.at = now;
  buckets.set(key, bucket);
  if (bucket.left < 1) throw new ApiError(429, "request/rate-limited");
  bucket.left -= 1;
}

async function sendJson(req: IncomingMessage, res: ServerResponse, status: number, value: unknown) {
  if (value === undefined || value === null) {
    res.writeHead(status === 200 ? 204 : status).end();
    return;
  }
  let body: Buffer = Buffer.from(JSON.stringify(value));
  const headers: Record<string, string | number> = { "Content-Type": "application/json; charset=utf-8" };
  if (req.method === "GET" && status === 200) {
    const etag = `"${sha256(body).slice(0, 27)}"`;
    headers.ETag = etag;
    headers["Cache-Control"] = "private, no-cache";
    if (req.headers["if-none-match"] === etag) {
      res.writeHead(304, headers).end();
      return;
    }
  }
  if (body.length > 1024 && /\bgzip\b/.test(String(req.headers["accept-encoding"] ?? ""))) {
    body = await zip(body);
    headers["Content-Encoding"] = "gzip";
  }
  headers["Content-Length"] = body.length;
  res.writeHead(status, headers).end(body);
}

/** A server for this PC alone answers the app, not the web pages open in a browser. */
function checkLocal(req: IncomingMessage) {
  const host = String(req.headers.host ?? "");
  const origin = req.headers.origin;
  if (!/^(127\.0\.0\.1|localhost)(:\d+)?$/.test(host) || (origin && origin !== `http://${host}`)) throw new ApiError(403, "request/not-local");
}

export function createHttpServer(identify: (req: IncomingMessage) => string | null) {
  return createServer(async (req, res) => {
    try {
      if (config.local) checkLocal(req);
      const base = baseUrl(req);
      const url = new URL(req.url ?? "/", "http://server");
      const path = url.pathname.length > 1 ? url.pathname.replace(/\/+$/, "") : url.pathname;
      const found = match(req.method ?? "GET", path);
      if (found === null) throw new ApiError(404, "route/not-found");
      if (found === "method") throw new ApiError(405, "route/method-not-allowed");
      const ip = clientIp(req);
      rateLimit(`ip:${ip}`, 1200, 60_000);
      let body: Promise<any> | undefined;
      const ctx: Ctx = {
        req,
        res,
        url,
        query: url.searchParams,
        params: found.params,
        base,
        ip,
        userId: identify(req),
        json: () =>
          (body ??= readBody(req).then((bytes) => {
            if (bytes.length === 0) return {};
            try {
              return JSON.parse(bytes.toString("utf8")) ?? {};
            } catch {
              throw new ApiError(400, "request/bad-json");
            }
          })),
      };
      const result = await found.handler(ctx);
      if (result !== HANDLED) await sendJson(req, res, 200, result);
    } catch (error) {
      const known = error instanceof ApiError ? error : new ApiError(500, "server/error");
      if (known.status === 500) logError(`${req.method} ${req.url?.split("?")[0]}`, error);
      if (res.headersSent) {
        res.destroy();
        return;
      }
      if (!req.complete) res.setHeader("Connection", "close");
      await sendJson(req, res, known.status, { code: known.code, message: known.code });
    }
  });
}

export const take = (ctx: Ctx, fallback = 20, max = 1000) => {
  const value = Number(ctx.query.get("take") ?? ctx.query.get("limit") ?? fallback);
  return Number.isInteger(value) && value > 0 ? Math.min(value, max) : fallback;
};
export const skip = (ctx: Ctx) => {
  const value = Number(ctx.query.get("skip") ?? 0);
  return Number.isInteger(value) && value > 0 ? value : 0;
};
export const list = (ctx: Ctx, name: string) => [...ctx.query.getAll(name), ...ctx.query.getAll(`${name}[]`)];

/** A string field of a body, trimmed and bounded, or an error. */
export function str(value: unknown, code: string, max = 500, min = 1): string {
  const text = typeof value === "string" ? value.trim() : "";
  if (text.length < min || text.length > max) throw new ApiError(400, code);
  return text;
}
