import { app } from "electron";

import { registerEvent } from "../register-event";

/** Quits Hydra entirely, like the tray's Quit entry (Big Picture power menu). */
const quitHydra = async () => {
  setImmediate(() => app.quit());
};

registerEvent("quitHydra", quitHydra);
