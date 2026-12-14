import { registerEvent } from "../register-event";
import {
  emulators,
  getGamesRunning,
  launchedGamePids,
  logger,
  WindowManager,
  Wine,
} from "@main/services";
import sudo from "sudo-prompt";
import { app } from "electron";
import { gamesSublevel, levelKeys } from "@main/level";
import { GameShop } from "@types";
import path from "node:path";
import { NativeAddon } from "@main/services/native-addon";
import { processReferencesExecutable } from "@main/services/linux-process-match";
import { isWindowsBatchFile } from "@main/helpers/windows-batch-command";
import { parseRunningGameKey } from "@main/services/game-quit-hotkey-helper";

const getKillCommand = (pid: number) => {
  if (process.platform == "win32") {
    return `taskkill /PID ${pid}`;
  }

  return `kill -9 ${pid}`;
};

export const closeGameSession = async (
  shop: GameShop,
  objectId: string
): Promise<boolean> => {
  if (emulators.closeEmulatorSession(levelKeys.game(shop, objectId))) {
    return true;
  }

  if (shop === "launchbox") {
    const { closeRecompilation, findRunningRecompilation } = await import(
      "@main/events/recompilation/recompilation-session"
    );
    const runningPort = findRunningRecompilation(objectId);
    if (runningPort) {
      closeRecompilation(runningPort);
      return true;
    }
  }

  const processes = await NativeAddon.listProcesses();

  const game = await gamesSublevel.get(levelKeys.game(shop, objectId));

  if (!game) return false;

  const launchedPid = launchedGamePids.get(levelKeys.game(shop, objectId));
  const trackingPaths = game.trackingExecutablePaths?.filter(Boolean) ?? [];
  const targetPaths =
    game.executablePath && !isWindowsBatchFile(game.executablePath)
      ? [game.executablePath, ...trackingPaths]
      : trackingPaths;

  const gameProcesses = processes.filter((runningProcess) => {
    const matchesTargetPath = targetPaths.some((targetPath) => {
      if (process.platform === "linux") {
        return processReferencesExecutable(
          {
            cwd: runningProcess.cwd,
            exe: runningProcess.exe,
            appImagePath: runningProcess.environ?.APPIMAGE,
          },
          targetPath
        );
      }

      return runningProcess.exe === targetPath;
    });

    if (matchesTargetPath) return true;

    return (
      process.platform === "linux" &&
      runningProcess.pid === launchedPid &&
      processReferencesExecutable(
        {
          cwd: runningProcess.cwd,
          exe: runningProcess.exe,
          appImagePath: runningProcess.environ?.APPIMAGE,
        },
        game.executablePath ?? ""
      )
    );
  });

  const linuxFallbackProcess =
    process.platform === "linux" &&
    !gameProcesses.length &&
    game.executablePath?.toLowerCase().endsWith(".exe")
      ? processes.find((runningProcess) => {
          const processCwd = runningProcess.cwd?.toLowerCase();
          const gameDirectory = path
            .dirname(game.executablePath!)
            .toLowerCase();

          if (!processCwd || processCwd !== gameDirectory) {
            return false;
          }

          const expectedPrefix = Wine.getEffectivePrefixPath(
            game.winePrefixPath,
            game.objectId
          )?.toLowerCase();
          const processPrefix =
            runningProcess.environ?.STEAM_COMPAT_DATA_PATH?.toLowerCase();

          if (
            expectedPrefix &&
            processPrefix &&
            processPrefix !== expectedPrefix
          ) {
            return false;
          }

          return runningProcess.exe?.toLowerCase().includes("wine") ?? false;
        })
      : null;

  const fallbackProcesses = linuxFallbackProcess ? [linuxFallbackProcess] : [];
  const processesToClose = gameProcesses.length
    ? gameProcesses
    : fallbackProcesses;

  let closedAnyProcess = false;

  for (const processToClose of processesToClose) {
    closedAnyProcess = true;
    try {
      process.kill(processToClose.pid);
    } catch {
      sudo.exec(
        getKillCommand(processToClose.pid),
        { name: app.getName() },
        (error, _stdout, _stderr) => {
          logger.error(error);
        }
      );
    }
  }

  return closedAnyProcess;
};

export const closeAllRunningGameSessions = async (): Promise<number> => {
  const running = getGamesRunning();
  let closedCount = 0;

  for (const entry of running) {
    const parsed = parseRunningGameKey(entry.id);
    if (!parsed) continue;
    const { shop, objectId } = parsed;

    try {
      const closed = await closeGameSession(shop, objectId);
      if (closed) closedCount += 1;
    } catch (error) {
      logger.error("Failed to close running game session", {
        id: entry.id,
        error,
      });
    }
  }

  if (closedCount > 0) {
    WindowManager.openMainWindow();
  }

  return closedCount;
};

const closeGame = async (
  _event: Electron.IpcMainInvokeEvent,
  shop: GameShop,
  objectId: string
) => closeGameSession(shop, objectId);

registerEvent("closeGame", closeGame);
registerEvent("closeAllRunningGames", () => closeAllRunningGameSessions());
