import fs from "node:fs";
import path from "node:path";

import { registerEvent } from "../register-event";
import { downloadsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { getDownloadFolderPath } from "@main/helpers/find-game-installer";
import { GameShop } from "@types";

const getExecutablePickerPath = async (
  _event: Electron.IpcMainInvokeEvent,
  shop: GameShop,
  objectId: string
): Promise<string | null> => {
  const gameKey = levelKeys.game(shop, objectId);
  const download = await downloadsSublevel.get(gameKey).catch(() => undefined);

  if (download && !download.installerLaunched) {
    const folderPath = await getDownloadFolderPath(download);
    if (folderPath) {
      const stats = await fs.promises.stat(folderPath).catch(() => null);
      if (stats?.isDirectory()) return folderPath;
    }
  }

  const game = await gamesSublevel.get(gameKey).catch(() => undefined);
  if (game?.executablePath) {
    const parentDir = path.dirname(game.executablePath);
    const stats = await fs.promises.stat(parentDir).catch(() => null);
    if (stats?.isDirectory()) return parentDir;
  }

  return null;
};

registerEvent("getExecutablePickerPath", getExecutablePickerPath);
