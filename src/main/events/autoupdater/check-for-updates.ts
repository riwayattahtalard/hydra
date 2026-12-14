import { registerEvent } from "../register-event";
import { UpdateManager } from "@main/services/update-manager";

const checkForUpdates = async (_event: Electron.IpcMainInvokeEvent) => {
  return UpdateManager.checkForUpdates();
};

const checkForUpdatesWithStatus = async (
  _event: Electron.IpcMainInvokeEvent
) => {
  return UpdateManager.checkForUpdatesWithStatus();
};

registerEvent("checkForUpdates", checkForUpdates);
registerEvent("checkForUpdatesWithStatus", checkForUpdatesWithStatus);
