import { BrowserWindow, screen } from "electron";
import { registerEvent } from "../register-event";

/** The screen the calling window is on, so Big Picture can tell a handheld's own panel from a TV. */
const getWindowDisplayInfo = async (event: Electron.IpcMainInvokeEvent) => {
  const window = BrowserWindow.fromWebContents(event.sender);
  const display = window
    ? screen.getDisplayMatching(window.getBounds())
    : screen.getPrimaryDisplay();

  return {
    internal: display.internal,
    widthPx: Math.round(display.size.width * display.scaleFactor),
    heightPx: Math.round(display.size.height * display.scaleFactor),
  };
};

registerEvent("getWindowDisplayInfo", getWindowDisplayInfo);
