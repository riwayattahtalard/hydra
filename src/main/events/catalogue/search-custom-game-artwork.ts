import type { CatalogueSearchResult, CustomGameArtworkCandidate } from "@types";
import { registerEvent } from "../register-event";
import { HydraApi, logger, recompCatalogService } from "@main/services";
import { getGameAssets } from "./get-game-assets";
import {
  mergeCustomGameArtworkCandidates,
  normalizeArtworkSearchQuery,
} from "./custom-game-artwork-search";

const searchCustomGameArtwork = async (
  _event: Electron.IpcMainInvokeEvent,
  rawQuery: string
): Promise<CustomGameArtworkCandidate[]> => {
  const query = normalizeArtworkSearchQuery(rawQuery);
  if (query.length < 2) return [];

  const [catalogueResult, recompResult] = await Promise.allSettled([
    HydraApi.post<{ edges: CatalogueSearchResult[]; count: number }>(
      "/catalogue/search",
      {
        data: {
          title: query,
          take: 6,
          skip: 0,
          downloadSourceIds: [],
        },
        needsAuth: false,
      }
    ),
    recompCatalogService.queryCatalog({ search: query, limit: 4 }),
  ]);

  const edges =
    catalogueResult.status === "fulfilled"
      ? (catalogueResult.value?.edges ?? [])
      : [];
  const recompItems =
    recompResult.status === "fulfilled"
      ? (recompResult.value?.items ?? [])
      : [];

  const assetResults = await Promise.allSettled(
    edges.slice(0, 6).map(async (edge) => ({
      edge,
      assets: await getGameAssets(edge.objectId, edge.shop).catch(() => null),
    }))
  );

  const hydratedCatalogueMatches = assetResults
    .filter(
      (
        result
      ): result is PromiseFulfilledResult<{
        edge: CatalogueSearchResult;
        assets: Awaited<ReturnType<typeof getGameAssets>>;
      }> => result.status === "fulfilled"
    )
    .map((result) => result.value);

  if (catalogueResult.status === "rejected") {
    logger.warn("Catalogue artwork search failed", catalogueResult.reason);
  }

  return mergeCustomGameArtworkCandidates(
    hydratedCatalogueMatches,
    recompItems
  );
};

registerEvent("searchCustomGameArtwork", searchCustomGameArtwork);
