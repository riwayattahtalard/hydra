import type { GameShop } from "@types";

export const DEFAULT_GAME_QUIT_SHORTCUT = "CommandOrControl+Shift+Q";

export const normalizeGameQuitShortcut = (shortcut?: string | null): string => {
  const trimmed = shortcut?.trim();
  return trimmed && trimmed.length > 0 ? trimmed : DEFAULT_GAME_QUIT_SHORTCUT;
};

export const parseRunningGameKey = (
  key: string
): { shop: GameShop; objectId: string } | null => {
  const separatorIndex = key.indexOf(":");
  if (separatorIndex <= 0) return null;

  const shop = key.slice(0, separatorIndex) as GameShop;
  const objectId = key.slice(separatorIndex + 1);
  if (!objectId) return null;

  return { shop, objectId };
};
