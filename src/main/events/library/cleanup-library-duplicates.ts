import type { LibraryDuplicateCandidate } from "@types";
import { gamesSublevel } from "@main/level";
import { WindowManager } from "@main/services";
import { removeLibraryGame } from "@main/helpers/remove-library-game";
import { isRecompilationGame } from "@shared";
import { registerEvent } from "../register-event";

const normalizeExec = (value: string | null | undefined) =>
  (value ?? "").trim().replaceAll("\\", "/").toLowerCase();

const normalizeTitle = (value: string | null | undefined) =>
  (value ?? "").toLowerCase().replace(/[^a-z0-9]/g, "");

export const findLibraryDuplicates = async (): Promise<
  LibraryDuplicateCandidate[]
> => {
  const entries = await gamesSublevel
    .iterator()
    .all()
    .then((rows) => rows.filter(([_key, game]) => !game.isDeleted));

  const installedRecomps = entries.filter(([_key, game]) =>
    isRecompilationGame(game)
  );
  if (installedRecomps.length === 0) return [];

  const recompByExec = new Map<string, string>();
  const recompByTitle = new Map<string, string>();

  for (const [_key, game] of installedRecomps) {
    const exec = normalizeExec(game.executablePath);
    if (exec) recompByExec.set(exec, game.title);

    const hasDiscOrExec = Boolean(exec || (game.discs?.length ?? 0) > 0);
    if (hasDiscOrExec) {
      const titleKey = normalizeTitle(game.title);
      if (titleKey) recompByTitle.set(titleKey, game.title);
    }
  }

  const duplicates: LibraryDuplicateCandidate[] = [];

  for (const [key, game] of entries) {
    if (isRecompilationGame(game)) continue;

    const exec = normalizeExec(game.executablePath);
    if (exec && recompByExec.has(exec)) {
      duplicates.push({
        key,
        shop: game.shop,
        objectId: game.objectId,
        title: game.title,
        reason: "same_executable",
        conflictingTitle: recompByExec.get(exec)!,
      });
      continue;
    }

    const isUninstalledClassic =
      game.shop === "launchbox" && !exec && (game.discs?.length ?? 0) === 0;
    const titleKey = normalizeTitle(game.title);
    if (isUninstalledClassic && titleKey && recompByTitle.has(titleKey)) {
      duplicates.push({
        key,
        shop: game.shop,
        objectId: game.objectId,
        title: game.title,
        reason: "duplicate_classic_title",
        conflictingTitle: recompByTitle.get(titleKey)!,
      });
    }
  }

  return duplicates;
};

export const removeLibraryDuplicates = async (
  keys: string[]
): Promise<number> => {
  if (!Array.isArray(keys) || keys.length === 0) return 0;

  let removed = 0;
  for (const key of keys) {
    const game = await gamesSublevel.get(key).catch(() => null);
    if (!game || game.isDeleted) continue;
    await removeLibraryGame(game.shop, game.objectId).catch(() => {});
    removed += 1;
  }

  if (removed > 0) {
    WindowManager.sendToAppWindows("on-library-batch-complete");
  }

  return removed;
};

registerEvent("findLibraryDuplicates", () => findLibraryDuplicates());
registerEvent(
  "removeLibraryDuplicates",
  (_event: Electron.IpcMainInvokeEvent, keys: string[]) =>
    removeLibraryDuplicates(keys)
);
