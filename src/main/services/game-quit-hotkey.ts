import { app, globalShortcut } from "electron";
import type { UserPreferences } from "@types";

import { closeAllRunningGameSessions } from "@main/events/library/close-game";
import {
  hasTrackedGamesRunning,
  onTrackedGamesRunningChange,
} from "./game-running-state";
import { normalizeGameQuitShortcut } from "./game-quit-hotkey-helper";
import { logger } from "./logger";
import { WindowManager } from "./window-manager";

export class GameQuitHotkeyService {
  private static initialized = false;
  private static enabled = true;
  private static accelerator = normalizeGameQuitShortcut();
  private static registeredAccelerator: string | null = null;
  private static isTriggering = false;
  private static unsubscribeRunningState: (() => void) | null = null;

  public static syncUserPreferences(preferences: UserPreferences | null) {
    this.ensureInitialized();
    const nextEnabled = preferences?.bigPictureQuitComboEnabled ?? true;
    const nextAccelerator = normalizeGameQuitShortcut(
      preferences?.bigPictureQuitShortcut
    );

    const changed =
      this.enabled !== nextEnabled || this.accelerator !== nextAccelerator;
    this.enabled = nextEnabled;
    this.accelerator = nextAccelerator;

    if (changed) {
      this.reconcile();
    }
  }

  private static ensureInitialized() {
    if (this.initialized) return;
    this.initialized = true;
    this.unsubscribeRunningState = onTrackedGamesRunningChange(() => {
      this.reconcile();
    });
  }

  private static reconcile() {
    if (!app.isReady()) return;

    const shouldRegister = this.enabled && hasTrackedGamesRunning();
    if (!shouldRegister) {
      this.unregister();
      return;
    }

    if (this.registeredAccelerator === this.accelerator) return;
    this.unregister();

    try {
      const ok = globalShortcut.register(this.accelerator, () => {
        void this.triggerQuit();
      });
      if (ok) {
        this.registeredAccelerator = this.accelerator;
        logger.info("Registered global game quit shortcut", {
          accelerator: this.accelerator,
        });
      } else {
        logger.warn("Could not register global game quit shortcut", {
          accelerator: this.accelerator,
        });
      }
    } catch (error) {
      logger.error("Failed to register global game quit shortcut", error);
    }
  }

  private static unregister() {
    if (!this.registeredAccelerator) return;
    const previous = this.registeredAccelerator;
    this.registeredAccelerator = null;

    if (!app.isReady()) return;
    try {
      globalShortcut.unregister(previous);
    } catch (error) {
      logger.error("Failed to unregister global game quit shortcut", error);
    }
  }

  public static async triggerQuit() {
    if (this.isTriggering) return;
    this.isTriggering = true;

    try {
      const closedCount = await closeAllRunningGameSessions();
      WindowManager.openMainWindow();
      if (closedCount > 0) {
        WindowManager.sendToAppWindows("on-game-quit-triggered", closedCount);
      }
    } catch (error) {
      logger.error("Global game quit trigger failed", error);
    } finally {
      this.isTriggering = false;
      this.reconcile();
    }
  }

  public static shutdown() {
    this.unregister();
    this.unsubscribeRunningState?.();
    this.unsubscribeRunningState = null;
    this.initialized = false;
  }
}
