import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { app, shell } from "electron";
import type { DiagnosticsSummary, UserPreferences } from "@types";
import { logsPath } from "@main/constants";
import {
  db,
  gamesSublevel,
  levelKeys,
  recompilationInstallsSublevel,
} from "@main/level";
import { registerEvent } from "../register-event";

const readLogTail = async (fileName: string, lineLimit = 40) => {
  const filePath = path.join(logsPath, fileName);
  const raw = await fs.promises.readFile(filePath, "utf-8").catch(() => "");
  if (!raw.trim()) return "";
  return raw.trim().split(/\r?\n/).slice(-lineLimit).join("\n");
};

const openLogsFolder = async () => {
  await fs.promises.mkdir(logsPath, { recursive: true }).catch(() => {});
  const result = await shell.openPath(logsPath);
  return { ok: result === "", path: logsPath };
};

const getDiagnosticsSummary = async (): Promise<DiagnosticsSummary> => {
  const [games, recompEntries, prefs, errorTail, mainTail] = await Promise.all([
    gamesSublevel
      .iterator()
      .all()
      .then((rows) => rows.filter(([_k, g]) => !g.isDeleted))
      .catch(() => []),
    recompilationInstallsSublevel
      .iterator()
      .all()
      .catch(() => []),
    db
      .get<string, UserPreferences | null>(levelKeys.userPreferences, {
        valueEncoding: "json",
      })
      .catch(() => null),
    readLogTail("error.txt", 30),
    readLogTail("logs.txt", 30),
  ]);

  const lines = [
    `Hydra v${app.getVersion()} (${process.platform} / ${process.arch})`,
    `Electron: ${process.versions.electron} | Node: ${process.versions.node}`,
    `OS: ${os.type()} ${os.release()}`,
    `Updater Source: github:riwayattahtalard/hydra`,
    `Self-hosted Cloud configured: ${Boolean(prefs?.selfHostedCloudUrl)}`,
    `Library games: ${games.length} | Installed recomps: ${recompEntries.length}`,
    `Big Picture Display Mode: ${prefs?.bigPictureDisplayMode ?? "auto"} | Launch in BP: ${Boolean(prefs?.launchInBigPicture)}`,
    `Logs Path: ${logsPath}`,
    errorTail ? `\n--- Recent errors (error.txt) ---\n${errorTail}` : "",
    mainTail ? `\n--- Recent logs (logs.txt) ---\n${mainTail}` : "",
  ].filter(Boolean);

  return {
    summaryText: lines.join("\n"),
    logsPath,
  };
};

registerEvent("openLogsFolder", openLogsFolder);
registerEvent("getDiagnosticsSummary", getDiagnosticsSummary);
