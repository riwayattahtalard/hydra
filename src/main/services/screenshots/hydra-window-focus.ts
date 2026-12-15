import { app, BrowserWindow } from "electron";

export const getFocusedHydraWindow = () => {
  const focused = BrowserWindow.getFocusedWindow();
  if (!focused || focused.isDestroyed() || !focused.isVisible()) return null;
  return focused;
};

export const isHydraWindowFocused = () => getFocusedHydraWindow() !== null;

/** Calls the listener when Hydra windows gain or lose focus. */
export const onHydraWindowFocusChange = (listener: () => void) => {
  let pending: NodeJS.Immediate | null = null;
  const schedule = () => {
    if (pending) return;
    pending = setImmediate(() => {
      pending = null;
      listener();
    });
  };
  app.on("browser-window-focus", schedule);
  app.on("browser-window-blur", schedule);
  return () => {
    app.off("browser-window-focus", schedule);
    app.off("browser-window-blur", schedule);
    if (pending) clearImmediate(pending);
  };
};
