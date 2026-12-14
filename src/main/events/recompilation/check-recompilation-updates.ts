import type { RecompilationUpdateInfo } from "@types";
import { recompilationInstallsSublevel } from "@main/level";
import { recompCatalogService } from "@main/services";
import { registerEvent } from "../register-event";
import { readInstallMarker } from "./recompilation-paths";

const normalizeVersionToken = (version: string | null | undefined) =>
  (version ?? "").trim().replace(/^v/i, "").toLowerCase();

const isNewerOrDifferentVersion = (
  installed: string | null | undefined,
  latest: string | null | undefined
) => {
  const cleanInstalled = normalizeVersionToken(installed);
  const cleanLatest = normalizeVersionToken(latest);
  if (!cleanInstalled || !cleanLatest || cleanLatest === "latest") return false;
  if (cleanInstalled === "adopted") return false;
  return cleanInstalled !== cleanLatest;
};

export const checkRecompilationUpdates = async (): Promise<
  RecompilationUpdateInfo[]
> => {
  const [installEntries, catalog] = await Promise.all([
    recompilationInstallsSublevel
      .iterator()
      .all()
      .catch(() => [] as Array<[string, string]>),
    recompCatalogService.getCatalog().catch(() => null),
  ]);

  if (!catalog) return [];

  const updates: RecompilationUpdateInfo[] = [];

  for (const [slug, folderPath] of installEntries) {
    const marker = await readInstallMarker(folderPath).catch(() => null);
    if (!marker) continue;

    const item = catalog.bySlug.get(slug.toLowerCase());
    if (!item) continue;

    if (isNewerOrDifferentVersion(marker.version, item.version)) {
      updates.push({
        slug: item.slug,
        objectId: item.objectId,
        name: item.name,
        installedVersion: marker.version,
        latestVersion: item.version,
        folderPath,
      });
    }
  }

  return updates;
};

registerEvent("checkRecompilationUpdates", () => checkRecompilationUpdates());
