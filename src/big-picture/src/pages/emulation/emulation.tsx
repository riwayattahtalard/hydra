import { CpuIcon, GameControllerIcon, GearIcon } from "@phosphor-icons/react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import { useLaunchboxFilters } from "@renderer/hooks/use-launchbox-filters";
import type { CatalogueSearchResult, DownloadSource } from "@types";
import { IS_DESKTOP } from "../../constants";
import { useHeaderTitle } from "../../hooks";
import { BIG_PICTURE_SIDEBAR_ITEM_IDS } from "../../layout";
import {
  getBigPictureGameDetailsPath,
  getGameLandscapeImageSource,
  getItemFocusTarget,
  useGridNavigationOverrides,
} from "../../helpers";
import {
  Button,
  ChallengeGameCard,
  FocusItem,
  GridFocusGroup,
  HorizontalFocusGroup,
  VerticalFocusGroup,
} from "../../components";
import "./page.scss";

const PAGE_SIZE = 30;

type ConsoleBrand = "all" | "sony" | "nintendo" | "xbox" | "recomp";

const matchBrandPlatform = (
  platformName: string,
  brand: "sony" | "nintendo" | "xbox"
): boolean => {
  const lower = platformName.toLowerCase();
  if (brand === "sony") {
    return (
      lower.includes("playstation") ||
      lower.includes("psp") ||
      lower.includes("ps ")
    );
  }
  if (brand === "nintendo") {
    return (
      lower.includes("nintendo") ||
      lower.includes("gamecube") ||
      lower.includes("wii") ||
      lower.includes("game boy") ||
      lower.includes("nes") ||
      lower.includes("famicom")
    );
  }
  return lower.includes("xbox");
};

export default function BigPictureEmulation() {
  useHeaderTitle("Emulation");
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const searchQuery = searchParams.get("title") ?? "";
  const { t } = useTranslation("emulation_page");
  const launchboxFilters = useLaunchboxFilters(true);

  const [brand, setBrand] = useState<ConsoleBrand>("all");
  const [page, setPage] = useState(1);
  const [results, setResults] = useState<CatalogueSearchResult[]>([]);
  const [total, setTotal] = useState(0);
  const [isLoading, setIsLoading] = useState(true);

  const basePath = IS_DESKTOP ? "/big-picture" : "";

  const platformsForBrand = useMemo(() => {
    if (brand === "all" || brand === "recomp") return [];
    return launchboxFilters.platforms
      .filter((p) => matchBrandPlatform(p.name, brand))
      .map((p) => p.key);
  }, [brand, launchboxFilters.platforms]);

  useEffect(() => {
    setPage(1);
  }, [searchQuery]);

  const loadEmulation = useCallback(async () => {
    setIsLoading(true);
    try {
      const sources = (await globalThis.window.electron.leveldb.values(
        "downloadSources"
      )) as DownloadSource[];

      const response = await globalThis.window.electron.hydraApi.post<{
        edges: CatalogueSearchResult[];
        count: number;
      }>("/catalogue/search", {
        data: {
          title: searchQuery.trim(),
          sortBy: "popularity",
          sortOrder: "desc",
          shops: ["launchbox"],
          platforms: platformsForBrand,
          recompilation: brand === "recomp" ? "has" : undefined,
          genres: [],
          tags: [],
          developers: [],
          publishers: [],
          downloadSourceFingerprints: [],
          protondbSupportBadges: [],
          deckCompatibility: [],
          take: PAGE_SIZE,
          skip: (page - 1) * PAGE_SIZE,
          downloadSourceIds: sources.map((source) => source.id),
        },
        needsAuth: false,
      });
      setResults(response.edges ?? []);
      setTotal(response.count ?? 0);
    } catch {
      setResults([]);
      setTotal(0);
    } finally {
      setIsLoading(false);
    }
  }, [platformsForBrand, brand, page, searchQuery]);

  useEffect(() => {
    void loadEmulation();
  }, [loadEmulation]);

  const sidebarLeftOverride = {
    left: getItemFocusTarget(BIG_PICTURE_SIDEBAR_ITEM_IDS.emulation),
  };

  const cardItemIds = useMemo(
    () => results.map((game) => `bp-emulation-card-${game.id}`),
    [results]
  );

  const gridOverrides = useGridNavigationOverrides({
    itemIds: cardItemIds,
    sidebarItemId: BIG_PICTURE_SIDEBAR_ITEM_IDS.emulation,
    aboveRegionIds: ["bp-emulation-brands", "bp-emulation-actions"],
    belowItemIds: total > PAGE_SIZE ? ["bp-emulation-page-prev"] : [],
  });

  return (
    <VerticalFocusGroup regionId="bp-emulation-page" asChild>
      <section className="bp-emulation-page">
        <div className="bp-emulation-page__inner">
          <header className="bp-emulation-page__header">
            <div className="bp-emulation-page__heading">
              <div className="bp-emulation-page__title-row">
                <GameControllerIcon
                  size={26}
                  className="bp-emulation-page__icon"
                />
                <h1>{t("title")}</h1>
              </div>
              <p>{t("subtitle", { count: total })}</p>
            </div>

            <HorizontalFocusGroup
              regionId="bp-emulation-actions"
              className="bp-emulation-page__controls"
            >
              <Button
                variant="rounded"
                focusId="bp-emulation-open-settings"
                focusNavigationOverrides={sidebarLeftOverride}
                onClick={() => navigate(`${basePath}/settings?tab=emulation`)}
              >
                <GearIcon size={16} />
                {t("tab_emulators")}
              </Button>
            </HorizontalFocusGroup>
          </header>

          <HorizontalFocusGroup
            regionId="bp-emulation-brands"
            className="bp-emulation-page__brands"
          >
            {(
              [
                ["all", t("all_consoles")],
                ["sony", "PlayStation"],
                ["nintendo", "Nintendo"],
                ["xbox", "Xbox"],
                ["recomp", "Recomp Ready"],
              ] as const
            ).map(([brandKey, label], idx) => (
              <FocusItem
                key={brandKey}
                id={`bp-emulation-brand-${brandKey}`}
                actions={{
                  primary: () => {
                    setBrand(brandKey);
                    setPage(1);
                  },
                }}
                navigationOverrides={
                  idx === 0 ? sidebarLeftOverride : undefined
                }
                asChild
              >
                <button
                  type="button"
                  className={cn("bp-emulation-page__chip", {
                    "bp-emulation-page__chip--active": brand === brandKey,
                  })}
                  onClick={() => {
                    setBrand(brandKey);
                    setPage(1);
                  }}
                >
                  {brandKey === "recomp" && <CpuIcon size={14} />}
                  {label}
                </button>
              </FocusItem>
            ))}
          </HorizontalFocusGroup>

          {isLoading ? (
            <div className="bp-emulation-page__status">{t("loading")}</div>
          ) : results.length === 0 ? (
            <div className="bp-emulation-page__status">{t("empty")}</div>
          ) : (
            <GridFocusGroup
              regionId="bp-emulation-grid"
              className="bp-emulation-page__grid"
            >
              {results.map((game) => {
                const focusId = `bp-emulation-card-${game.id}`;
                return (
                  <FocusItem
                    key={game.id}
                    id={focusId}
                    actions={{
                      primary: () =>
                        navigate(getBigPictureGameDetailsPath(game)),
                    }}
                    navigationOverrides={gridOverrides[focusId]}
                    asChild
                  >
                    <ChallengeGameCard
                      coverImageUrl={getGameLandscapeImageSource(game)}
                      downloadSources={game.downloadSources}
                      gameTitle={game.title}
                      genres={
                        game.platform
                          ? [game.platform, ...(game.genres ?? []).slice(0, 2)]
                          : game.genres
                      }
                      onClick={() =>
                        navigate(getBigPictureGameDetailsPath(game))
                      }
                    />
                  </FocusItem>
                );
              })}
            </GridFocusGroup>
          )}

          {total > PAGE_SIZE && (
            <HorizontalFocusGroup
              regionId="bp-emulation-pagination"
              className="bp-emulation-page__pagination"
            >
              <Button
                variant="rounded"
                focusId="bp-emulation-page-prev"
                focusNavigationOverrides={sidebarLeftOverride}
                disabled={page <= 1}
                onClick={() => setPage((prev) => Math.max(1, prev - 1))}
              >
                {t("recompilation:pagination_prev")}
              </Button>
              <span>
                {page} / {Math.max(1, Math.ceil(total / PAGE_SIZE))}
              </span>
              <Button
                variant="rounded"
                focusId="bp-emulation-page-next"
                disabled={page * PAGE_SIZE >= total}
                onClick={() => setPage((prev) => prev + 1)}
              >
                {t("recompilation:pagination_next")}
              </Button>
            </HorizontalFocusGroup>
          )}
        </div>
      </section>
    </VerticalFocusGroup>
  );
}
