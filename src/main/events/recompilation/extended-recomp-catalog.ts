import { recompCatalogService } from "@main/services";
import type { ExtendedRecompCatalogQuery } from "@types";

import { registerEvent } from "../register-event";

registerEvent(
  "queryExtendedRecompCatalog",
  (_event, query: ExtendedRecompCatalogQuery = {}, forceRefresh = false) =>
    recompCatalogService.queryCatalog(query, forceRefresh)
);

registerEvent("getExtendedRecompilationDetails", (_event, slug: string) =>
  recompCatalogService.getDetails(slug)
);

registerEvent("getExtendedRecompilationReleases", (_event, slug: string) =>
  recompCatalogService.getReleases(slug)
);

registerEvent("getExtendedRecompilationReadme", (_event, slug: string) =>
  recompCatalogService.getReadme(slug)
);
