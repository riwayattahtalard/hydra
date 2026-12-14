import updater, { UpdateInfo } from "electron-updater";
import { logger, WindowManager } from "@main/services";
import { AppUpdateCheckResult, AppUpdaterEvent, UserPreferences } from "@types";
import { app } from "electron";
import { publishNotificationUpdateReadyToInstall } from "@main/services/notifications";
import { db, levelKeys } from "@main/level";

const { autoUpdater } = updater;
const sendEventsForDebug = false;

export class UpdateManager {
  private static hasNotified = false;
  private static newVersion = "";

  private static mockValuesForDebug() {
    this.sendEvent({ type: "update-available", info: { version: "3.3.1" } });
    this.sendEvent({ type: "update-downloaded" });
  }

  private static sendEvent(event: AppUpdaterEvent) {
    WindowManager.mainWindow?.webContents.send("autoUpdaterEvent", event);
  }

  private static async isAutoInstallEnabled() {
    if (process.platform === "darwin") return false;
    if (process.platform === "win32") {
      return process.env.PORTABLE_EXECUTABLE_FILE == null;
    }

    if (process.platform === "linux") {
      const userPreferences = await db.get<string, UserPreferences | null>(
        levelKeys.userPreferences,
        {
          valueEncoding: "json",
        }
      );

      return userPreferences?.enableAutoInstall === true;
    }

    return false;
  }

  public static async checkForUpdates() {
    // Windows arm64 builds are published to a dedicated channel
    // (latest-arm64.yml) so arm64 clients don't get x64 installers
    if (process.platform === "win32" && process.arch === "arm64") {
      autoUpdater.channel = "latest-arm64";
    }

    autoUpdater
      .removeAllListeners()
      .on("update-available", (info: UpdateInfo) => {
        this.sendEvent({ type: "update-available", info });
        this.newVersion = info.version;
      })
      .on("update-downloaded", () => {
        this.sendEvent({ type: "update-downloaded" });

        if (!this.hasNotified) {
          this.hasNotified = true;
          publishNotificationUpdateReadyToInstall(this.newVersion);
        }
      });

    const isAutoInstallAvailable = await this.isAutoInstallEnabled();

    if (app.isPackaged) {
      autoUpdater.autoDownload = isAutoInstallAvailable;
      autoUpdater.checkForUpdates().then((result) => {
        logger.log(`Check for updates result: ${result}`);
      });
    } else if (sendEventsForDebug) {
      this.mockValuesForDebug();
    }

    return isAutoInstallAvailable;
  }

  public static async checkForUpdatesWithStatus(): Promise<AppUpdateCheckResult> {
    const autoInstallAvailable = await this.isAutoInstallEnabled();
    const currentVersion = app.getVersion();

    if (!app.isPackaged) {
      return {
        status: "dev",
        currentVersion,
        autoInstallAvailable,
      };
    }

    if (process.platform === "win32" && process.arch === "arm64") {
      autoUpdater.channel = "latest-arm64";
    }

    autoUpdater.autoDownload = autoInstallAvailable;

    try {
      const result = await autoUpdater.checkForUpdates();
      const latestVersion = result?.updateInfo?.version;
      const hasUpdate =
        Boolean(latestVersion) && latestVersion !== currentVersion;

      if (hasUpdate && latestVersion) {
        this.sendEvent({
          type: "update-available",
          info: result!.updateInfo,
        });
        this.newVersion = latestVersion;
        return {
          status: "available",
          currentVersion,
          latestVersion,
          autoInstallAvailable,
        };
      }

      return {
        status: "up-to-date",
        currentVersion,
        latestVersion,
        autoInstallAvailable,
      };
    } catch (error) {
      logger.error("Manual check for updates failed", error);
      return {
        status: "error",
        currentVersion,
        autoInstallAvailable,
        message: error instanceof Error ? error.message : String(error),
      };
    }
  }
}
