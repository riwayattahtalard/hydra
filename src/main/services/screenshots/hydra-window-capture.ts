import fs from "node:fs";
import path from "node:path";
import { shell } from "electron";

import { logger } from "../logger";
import { getFocusedHydraWindow } from "./hydra-window-focus";
import { resolveManualScreenshotPath } from "./screenshot-file-path";
import { getScreenshotFolderCandidates } from "./screenshots-folder";
import { ScreenshotFeedback } from "./screenshot-feedback";

export const HYDRA_SCREENSHOT_FOLDER_TITLE = "Hydra";
const HYDRA_SCREENSHOT_JPEG_QUALITY = 92;

const writeHydraScreenshot = async (data: Buffer, capturedAt: Date) => {
  let lastError: unknown = null;
  for (const root of await getScreenshotFolderCandidates()) {
    for (let suffix = 0; suffix < 20; suffix++) {
      const filePath = resolveManualScreenshotPath(
        root,
        HYDRA_SCREENSHOT_FOLDER_TITLE,
        capturedAt,
        suffix
      );
      try {
        await fs.promises.mkdir(path.dirname(filePath), { recursive: true });
        await fs.promises.writeFile(filePath, data, { flag: "wx" });
        return filePath;
      } catch (error) {
        lastError = error;
        if ((error as NodeJS.ErrnoException).code !== "EEXIST") break;
      }
    }
  }
  throw lastError;
};

/**
 * Captures the focused Hydra window (desktop UI or Big Picture). The file is
 * only saved locally, in a "Hydra" folder: it belongs to no game, so it is
 * neither listed in the game gallery nor uploaded.
 */
export const captureHydraWindow = async (): Promise<string | null> => {
  const window = getFocusedHydraWindow();
  if (!window) return null;

  try {
    const image = await window.webContents.capturePage();
    if (image.isEmpty()) throw new Error("Empty Hydra window capture");
    void ScreenshotFeedback.playCaptureSound().catch(() => undefined);
    const filePath = await writeHydraScreenshot(
      image.toJPEG(HYDRA_SCREENSHOT_JPEG_QUALITY),
      new Date()
    );
    logger.info("Hydra window screenshot saved", { filePath });
    void ScreenshotFeedback.showToast({
      kind: "saved_locally",
      gameTitle: HYDRA_SCREENSHOT_FOLDER_TITLE,
    });
    return filePath;
  } catch (error) {
    logger.error("Failed to capture the Hydra window", error);
    void ScreenshotFeedback.showFailureToast({
      kind: "save_failed",
      gameTitle: HYDRA_SCREENSHOT_FOLDER_TITLE,
    });
    return null;
  }
};

/** Opens the folder holding the Hydra window captures, creating it if needed. */
export const openHydraScreenshotsFolder = async () => {
  for (const root of await getScreenshotFolderCandidates()) {
    const folder = path.dirname(
      resolveManualScreenshotPath(
        root,
        HYDRA_SCREENSHOT_FOLDER_TITLE,
        new Date()
      )
    );
    try {
      await fs.promises.mkdir(folder, { recursive: true });
    } catch {
      continue;
    }
    const error = await shell.openPath(folder);
    if (error)
      logger.error("Failed to open the Hydra screenshots folder", error);
    return;
  }
};
