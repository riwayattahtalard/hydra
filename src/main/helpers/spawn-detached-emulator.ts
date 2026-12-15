import { spawn, type ChildProcess } from "node:child_process";

import { logger } from "@main/services/logger";
import type { ResolvedLaunchCommand } from "./resolve-launch-command";

export class EmulatorRequiresElevationError extends Error {
  code = "EMULATOR_REQUIRES_ELEVATION" as const;
  constructor(readonly executablePath: string) {
    super(`Emulator requires administrator rights: ${executablePath}`);
  }
}

export const spawnDetachedEmulator = async (
  resolvedLaunchCommand: ResolvedLaunchCommand,
  workingDirectory: string,
  makeSpawnError: () => Error
): Promise<ChildProcess> => {
  const processRef = spawn(
    resolvedLaunchCommand.command,
    resolvedLaunchCommand.args,
    {
      shell: false,
      detached: true,
      stdio: "ignore",
      cwd: workingDirectory,
      env: {
        ...process.env,
        ...resolvedLaunchCommand.env,
      },
    }
  );

  await new Promise<void>((resolve, reject) => {
    const onSpawn = () => {
      processRef.off("error", onError);
      resolve();
    };
    const onError = (error: NodeJS.ErrnoException) => {
      processRef.off("spawn", onSpawn);
      logger.error("Failed to start the emulator process", {
        command: resolvedLaunchCommand.command,
        code: error.code,
        message: error.message,
      });
      // Windows refuses to start an executable marked "Run as administrator"
      // (ERROR_ELEVATION_REQUIRED, surfaced by libuv as EACCES).
      reject(
        process.platform === "win32" && error.code === "EACCES"
          ? new EmulatorRequiresElevationError(resolvedLaunchCommand.command)
          : makeSpawnError()
      );
    };
    processRef.once("spawn", onSpawn);
    processRef.once("error", onError);
  });

  return processRef;
};
