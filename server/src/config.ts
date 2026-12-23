import { existsSync } from "node:fs";
import { setDefaultAutoSelectFamilyAttemptTimeout } from "node:net";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const envFile = join(root, ".env");
if (existsSync(envFile)) process.loadEnvFile(envFile);

const text = (name: string, fallback = "") => (process.env[name] ?? fallback).trim();
const flag = (name: string, fallback: boolean) => {
  const value = text(name);
  return value === "" ? fallback : value === "1" || value.toLowerCase() === "true";
};
const number = (name: string, fallback: number) => {
  const value = Number(text(name));
  return text(name) !== "" && Number.isFinite(value) ? value : fallback;
};

// Node gives each address of a site 250 ms to answer: too short for a slow
// link, or a PC that is still busy starting
setDefaultAutoSelectFamilyAttemptTimeout(3000);

export const config = {
  port: number("PORT", 3000),
  host: text("HOST", "0.0.0.0"),
  dataDir: resolve(root, text("DATA_DIR", "./data")),
  inviteCode: text("INVITE_CODE"),
  publicUrl: text("PUBLIC_URL").replace(/\/+$/, ""),
  trustProxy: flag("TRUST_PROXY", false),
  quotaBytes: number("QUOTA_MB", 10240) * 1024 * 1024,
  catalogueSync: flag("CATALOGUE_SYNC", true),
  /** The app runs it for this PC alone: no invitation, no other address. */
  local: flag("LOCAL", false),
  /** Marelle finds the server on the home network. */
  discovery: flag("DISCOVERY", true),
  /** The id of a new server; picked at random without it. */
  serverId: /^[a-z0-9]{1,32}$/i.exec(text("SERVER_ID"))?.[0] ?? "",
  includeAdult: flag("INCLUDE_ADULT", false),
};
