import type {
  AllyBackButtonAction,
  AllyBackButtonId,
  AllyBackButtonsConfig,
  AllyBackButtonPress,
  AllyBackButtonsInfo,
} from "@types";

import { GameQuitHotkeyService } from "./game-quit-hotkey";
import { logger } from "./logger";
import { NativeAddon } from "./native-addon";
import { WindowManager } from "./window-manager";

let detected = false;
let lastPress: AllyBackButtonsInfo["lastPress"] = null;

/** True when the ROG Ally M1/M2 collection is present. A miss is re-checked. */
export const hasAllyBackButtons = () => {
  if (!detected) detected = NativeAddon.hasAllyBackButtons();
  return detected;
};

export const recordAllyBackButtonPress = (
  button: AllyBackButtonId,
  press: AllyBackButtonPress,
  action: AllyBackButtonAction
) => {
  lastPress = { button, press, action, at: Date.now() };
  logger.info("ROG Ally back button pressed", { button, press, action });
};

/** Runs every action but the screenshot, which the screenshot service owns. */
export const runAllyBackButtonAction = (action: AllyBackButtonAction) => {
  switch (action) {
    case "quitGame":
      void GameQuitHotkeyService.triggerQuit();
      return;
    case "openHydra":
      WindowManager.openMainWindow();
      return;
    case "openBigPicture":
      void WindowManager.openBigPictureWindow();
      return;
    case "screenshot":
    case "none":
      return;
  }
};

export const getAllyBackButtonsInfo = (state: {
  enabled: boolean;
  buttons: AllyBackButtonsConfig;
  listening: boolean;
}): AllyBackButtonsInfo => ({
  detected: hasAllyBackButtons(),
  ...state,
  lastPress,
});
