import {
  ArrowsClockwiseIcon,
  CheckCircleIcon,
  CpuIcon,
  DownloadSimpleIcon,
  GameControllerIcon,
  SparkleIcon,
  StarIcon,
  TrophyIcon,
  UsersThreeIcon,
} from "@phosphor-icons/react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import type {
  ExtendedRecompCatalogItem,
  ExtendedRecompOrigin,
  RecompCatalogCount,
  RecompFeatureId,
  RecompilationOs,
  RecompilationUpdateInfo,
} from "@types";
import { isRecentlyAddedRecomp } from "@shared";
import { IS_DESKTOP } from "../../constants";
import { useHeaderTitle } from "../../hooks";
import { BIG_PICTURE_SIDEBAR_ITEM_IDS } from "../../layout";
import { getItemFocusTarget, useGridNavigationOverrides } from "../../helpers";
import {
  Button,
  FocusItem,
  GridFocusGroup,
  HorizontalFocusGroup,
  VerticalFocusGroup,
} from "../../components";
import { ScanGamesModal } from "../../components/modals";
import "./recomp-card.scss";
import "./page.scss";

const PAGE_SIZE = 60;
const INITIAL_ORIGINS_COUNT = 12;

const OS_CYCLE: Array<{ id: RecompilationOs | "all"; label: string | null }> = [
  { id: "all", label: null },
  { id: "windows", label: "Windows" },
  { id: "linux", label: "Linux" },
  { id: "macos", label: "macOS" },
];

const SORT_CYCLE = [
  { id: "popular", labelKey: "sort_popular" },
  { id: "stars", labelKey: "sort_stars" },
  { id: "recent", labelKey: "sort_recent" },
  { id: "added", labelKey: "sort_added" },
  { id: "name", labelKey: "sort_name" },
] as const;

export default function BigPictureRecompilations() {
  useHeaderTitle("Recompilations");
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const searchQuery = searchParams.get("title") ?? "";
  const { t } = useTranslation(["recompilation", "header"]);

  const [items, setItems] = useState<ExtendedRecompCatalogItem[]>([]);
  const [origins, setOrigins] = useState<ExtendedRecompOrigin[]>([]);
  const [total, setTotal] = useState(0);
  const [isLoading, setIsLoading] = useState(true);
  const [isScanModalOpen, setIsScanModalOpen] = useState(false);
  const [availableUpdates, setAvailableUpdates] = useState<
    RecompilationUpdateInfo[]
  >([]);

  useEffect(() => {
    void globalThis.window.electron
      .checkRecompilationUpdates()
      .then((updates) => setAvailableUpdates(updates))
      .catch(() => {});
  }, []);

  const [selectedOrigin, setSelectedOrigin] = useState("all");
  const [showAllOrigins, setShowAllOrigins] = useState(false);
  const [installedOnly, setInstalledOnly] = useState(false);
  const [handheldOnly, setHandheldOnly] = useState(false);
  const [osIndex, setOsIndex] = useState(0);
  const [sortIndex, setSortIndex] = useState(0);
  const [offset, setOffset] = useState(0);
  const [genres, setGenres] = useState<RecompCatalogCount[]>([]);
  const [features, setFeatures] = useState<RecompCatalogCount[]>([]);
  const [genreIndex, setGenreIndex] = useState(-1);
  const [featureIndex, setFeatureIndex] = useState(-1);
  const [achievementsOnly, setAchievementsOnly] = useState(false);
  const [multiplayerOnly, setMultiplayerOnly] = useState(false);
  const [updatesOnly, setUpdatesOnly] = useState(false);
  const [hideUpcoming, setHideUpcoming] = useState(false);
  const selectedGenre = genres[genreIndex]?.id ?? null;
  const selectedFeature = features[featureIndex]?.id ?? null;

  const currentOs = OS_CYCLE[osIndex];
  const currentSort = SORT_CYCLE[sortIndex];
  const basePath = IS_DESKTOP ? "/big-picture" : "";

  useEffect(() => {
    setOffset(0);
  }, [searchQuery]);

  const loadRecomps = useCallback(
    async (forceRefresh = false) => {
      setIsLoading(true);
      try {
        const response =
          await globalThis.window.electron.queryExtendedRecompCatalog(
            {
              search: searchQuery.trim() || undefined,
              origin: selectedOrigin,
              os: currentOs.id,
              installedOnly,
              handheldOnly,
              genre: selectedGenre,
              feature: selectedFeature as RecompFeatureId | null,
              achievementsOnly,
              multiplayerOnly,
              updatesOnly,
              hideUpcoming,
              sortBy: currentSort.id,
              limit: PAGE_SIZE,
              offset,
            },
            forceRefresh
          );
        setItems(response.items);
        setOrigins(response.origins);
        setTotal(response.total);
        if (!selectedGenre) setGenres(response.genres);
        if (!selectedFeature) setFeatures(response.features);
      } catch {
        setItems([]);
        setTotal(0);
      } finally {
        setIsLoading(false);
      }
    },
    [
      searchQuery,
      selectedOrigin,
      currentOs.id,
      installedOnly,
      handheldOnly,
      selectedGenre,
      selectedFeature,
      achievementsOnly,
      multiplayerOnly,
      updatesOnly,
      hideUpcoming,
      currentSort.id,
      offset,
    ]
  );

  useEffect(() => {
    void loadRecomps(false);
  }, [loadRecomps]);

  const visibleOrigins = useMemo(() => {
    if (showAllOrigins || origins.length <= INITIAL_ORIGINS_COUNT) {
      return origins;
    }
    const top = origins.slice(0, INITIAL_ORIGINS_COUNT);
    if (
      selectedOrigin !== "all" &&
      !top.some((origin) => origin.id === selectedOrigin)
    ) {
      const active = origins.find((origin) => origin.id === selectedOrigin);
      if (active) return [...top, active];
    }
    return top;
  }, [origins, showAllOrigins, selectedOrigin]);

  const cardItemIds = useMemo(
    () => items.map((item) => `bp-recomp-card-${item.slug}`),
    [items]
  );

  const originItemIds = useMemo(
    () =>
      origins.length === 0
        ? []
        : [
            "bp-recomp-origin-all",
            ...visibleOrigins.map((origin) => `bp-recomp-origin-${origin.id}`),
            ...(origins.length > INITIAL_ORIGINS_COUNT
              ? ["bp-recomp-origin-toggle"]
              : []),
          ],
    [origins.length, visibleOrigins]
  );

  const originsGridOverrides = useGridNavigationOverrides({
    itemIds: originItemIds,
    sidebarItemId: BIG_PICTURE_SIDEBAR_ITEM_IDS.recompilations,
    aboveRegionIds: ["bp-recompilations-controls"],
    belowItemIds: cardItemIds.length > 0 ? [cardItemIds[0]] : [],
  });

  const gridOverrides = useGridNavigationOverrides({
    itemIds: cardItemIds,
    sidebarItemId: BIG_PICTURE_SIDEBAR_ITEM_IDS.recompilations,
    aboveRegionIds: ["bp-recompilations-origins", "bp-recompilations-controls"],
    belowItemIds: total > PAGE_SIZE ? ["bp-recomp-page-prev"] : [],
  });

  const openRecompDetail = (item: ExtendedRecompCatalogItem) => {
    navigate(
      `${basePath}/recompilation/${encodeURIComponent(item.objectId)}/${encodeURIComponent(item.slug)}`
    );
  };

  const sidebarLeftOverride = {
    left: getItemFocusTarget(BIG_PICTURE_SIDEBAR_ITEM_IDS.recompilations),
  };

  return (
    <>
      <VerticalFocusGroup regionId="bp-recompilations-page" asChild>
        <section className="bp-recompilations-page">
          <div className="bp-recompilations-page__inner">
            <header className="bp-recompilations-page__header">
              <div className="bp-recompilations-page__heading">
                <div className="bp-recompilations-page__title-row">
                  <CpuIcon size={26} className="bp-recompilations-page__icon" />
                  <h1>{t("catalog_title")}</h1>
                </div>
                <p>{t("catalog_subtitle", { count: total })}</p>
              </div>

              <HorizontalFocusGroup
                regionId="bp-recompilations-controls"
                className="bp-recompilations-page__controls"
              >
                <Button
                  variant={installedOnly ? "primary" : "rounded"}
                  focusId="bp-recomp-filter-installed"
                  focusNavigationOverrides={sidebarLeftOverride}
                  onClick={() => {
                    setInstalledOnly((prev) => !prev);
                    setOffset(0);
                  }}
                >
                  <CheckCircleIcon size={16} />
                  {t("filter_installed")}
                </Button>

                <Button
                  variant={handheldOnly ? "primary" : "rounded"}
                  focusId="bp-recomp-filter-handheld"
                  onClick={() => {
                    setHandheldOnly((prev) => !prev);
                    setOffset(0);
                  }}
                >
                  <GameControllerIcon size={16} />
                  {t("filter_handheld")}
                </Button>

                <Button
                  variant="rounded"
                  focusId="bp-recomp-os-cycle"
                  onClick={() => {
                    setOsIndex((prev) => (prev + 1) % OS_CYCLE.length);
                    setOffset(0);
                  }}
                >
                  {t("os_label", {
                    value: currentOs.label ?? t("filter_os_all"),
                  })}
                </Button>

                <Button
                  variant="rounded"
                  focusId="bp-recomp-sort-cycle"
                  onClick={() => {
                    setSortIndex((prev) => (prev + 1) % SORT_CYCLE.length);
                    setOffset(0);
                  }}
                >
                  {t("sort_label", { value: t(currentSort.labelKey) })}
                </Button>

                <Button
                  variant={selectedGenre ? "primary" : "rounded"}
                  focusId="bp-recomp-genre-cycle"
                  onClick={() => {
                    setGenreIndex((prev) =>
                      prev + 1 >= genres.length ? -1 : prev + 1
                    );
                    setOffset(0);
                  }}
                >
                  {t("filter_genre")}:{" "}
                  {selectedGenre
                    ? t(`genre_${selectedGenre}`, {
                        defaultValue: selectedGenre,
                      })
                    : t("filter_all")}
                </Button>

                <Button
                  variant={selectedFeature ? "primary" : "rounded"}
                  focusId="bp-recomp-feature-cycle"
                  onClick={() => {
                    setFeatureIndex((prev) =>
                      prev + 1 >= features.length ? -1 : prev + 1
                    );
                    setOffset(0);
                  }}
                >
                  {t("filter_feature")}:{" "}
                  {selectedFeature
                    ? t(`feature_${selectedFeature}`)
                    : t("filter_all")}
                </Button>

                {(
                  [
                    [
                      "bp-recomp-filter-achievements",
                      achievementsOnly,
                      setAchievementsOnly,
                      "filter_achievements",
                      <TrophyIcon key="i" size={16} />,
                    ],
                    [
                      "bp-recomp-filter-multiplayer",
                      multiplayerOnly,
                      setMultiplayerOnly,
                      "filter_multiplayer",
                      <UsersThreeIcon key="i" size={16} />,
                    ],
                    [
                      "bp-recomp-filter-updates",
                      updatesOnly,
                      setUpdatesOnly,
                      "filter_updates",
                      <ArrowsClockwiseIcon key="i" size={16} />,
                    ],
                    [
                      "bp-recomp-filter-upcoming",
                      hideUpcoming,
                      setHideUpcoming,
                      "filter_hide_upcoming",
                      null,
                    ],
                  ] as const
                ).map(([focusId, active, setActive, label, icon]) => (
                  <Button
                    key={focusId}
                    variant={active ? "primary" : "rounded"}
                    focusId={focusId}
                    onClick={() => {
                      setActive((prev) => !prev);
                      setOffset(0);
                    }}
                  >
                    {icon}
                    {t(label)}
                  </Button>
                ))}

                <Button
                  variant={currentSort.id === "added" ? "primary" : "rounded"}
                  focusId="bp-recomp-new"
                  onClick={() => {
                    const addedIndex = SORT_CYCLE.findIndex(
                      (sort) => sort.id === "added"
                    );
                    setSortIndex((prev) =>
                      prev === addedIndex ? 0 : addedIndex
                    );
                    setOffset(0);
                  }}
                >
                  <SparkleIcon size={16} />
                  {t("filter_new")}
                </Button>

                <Button
                  variant="rounded"
                  focusId="bp-recomp-refresh"
                  icon={<ArrowsClockwiseIcon size={16} />}
                  disabled={isLoading}
                  onClick={() => void loadRecomps(true)}
                >
                  {t("catalog_refresh")}
                </Button>

                <Button
                  variant="primary"
                  focusId="bp-recomp-scan-games"
                  onClick={() => setIsScanModalOpen(true)}
                >
                  {t("header:scan_games")}
                </Button>

                {searchQuery.trim() && (
                  <Button
                    variant="secondary"
                    focusId="bp-recomp-clear-search"
                    onClick={() => {
                      const next = new URLSearchParams(searchParams);
                      next.delete("title");
                      setSearchParams(next, { replace: true });
                    }}
                  >
                    « {searchQuery.trim()} » ×
                  </Button>
                )}

                {availableUpdates.length > 0 && (
                  <Button
                    variant="rounded"
                    focusId="bp-recomp-updates-available"
                    onClick={() => {
                      const first = availableUpdates[0];
                      navigate(
                        `${basePath}/recompilation/${encodeURIComponent(first.objectId)}/${encodeURIComponent(first.slug)}`
                      );
                    }}
                  >
                    {t("updates_available_count", {
                      count: availableUpdates.length,
                    })}
                  </Button>
                )}
              </HorizontalFocusGroup>
            </header>

            {origins.length > 0 && (
              <GridFocusGroup
                regionId="bp-recompilations-origins"
                className="bp-recompilations-page__origins"
              >
                <FocusItem
                  id="bp-recomp-origin-all"
                  actions={{
                    primary: () => {
                      setSelectedOrigin("all");
                      setOffset(0);
                    },
                  }}
                  navigationOverrides={
                    originsGridOverrides["bp-recomp-origin-all"] ??
                    sidebarLeftOverride
                  }
                  asChild
                >
                  <button
                    type="button"
                    className={cn("bp-recompilations-page__chip", {
                      "bp-recompilations-page__chip--active":
                        selectedOrigin === "all",
                    })}
                    onClick={() => {
                      setSelectedOrigin("all");
                      setOffset(0);
                    }}
                  >
                    {t("filter_origin_all")}
                  </button>
                </FocusItem>

                {visibleOrigins.map((origin) => {
                  const chipId = `bp-recomp-origin-${origin.id}`;
                  return (
                    <FocusItem
                      key={origin.id}
                      id={chipId}
                      actions={{
                        primary: () => {
                          setSelectedOrigin(origin.id);
                          setOffset(0);
                        },
                      }}
                      navigationOverrides={originsGridOverrides[chipId]}
                      asChild
                    >
                      <button
                        type="button"
                        className={cn("bp-recompilations-page__chip", {
                          "bp-recompilations-page__chip--active":
                            selectedOrigin === origin.id,
                        })}
                        onClick={() => {
                          setSelectedOrigin(origin.id);
                          setOffset(0);
                        }}
                      >
                        {origin.name} ({origin.count})
                      </button>
                    </FocusItem>
                  );
                })}

                {origins.length > INITIAL_ORIGINS_COUNT && (
                  <FocusItem
                    id="bp-recomp-origin-toggle"
                    actions={{
                      primary: () => setShowAllOrigins((prev) => !prev),
                    }}
                    navigationOverrides={
                      originsGridOverrides["bp-recomp-origin-toggle"]
                    }
                    asChild
                  >
                    <button
                      type="button"
                      className="bp-recompilations-page__chip"
                      onClick={() => setShowAllOrigins((prev) => !prev)}
                    >
                      {showAllOrigins
                        ? t("filter_origins_less")
                        : t("more_consoles_short", {
                            count: origins.length - INITIAL_ORIGINS_COUNT,
                          })}
                    </button>
                  </FocusItem>
                )}
              </GridFocusGroup>
            )}

            {isLoading ? (
              <div className="bp-recompilations-page__status">
                {t("catalog_loading")}
              </div>
            ) : items.length === 0 ? (
              <div className="bp-recompilations-page__status">
                {t("catalog_empty")}
              </div>
            ) : (
              <GridFocusGroup
                regionId="bp-recompilations-grid"
                className="bp-recompilations-page__grid"
              >
                {items.map((item) => {
                  const art = item.coverUrl || item.heroUrl || item.iconUrl;
                  const focusId = `bp-recomp-card-${item.slug}`;
                  return (
                    <FocusItem
                      key={item.slug}
                      id={focusId}
                      actions={{ primary: () => openRecompDetail(item) }}
                      navigationOverrides={gridOverrides[focusId]}
                      asChild
                    >
                      <button
                        type="button"
                        className="bp-recomp-card"
                        onClick={() => openRecompDetail(item)}
                      >
                        <div className="bp-recomp-card__media">
                          {art ? (
                            <img src={art} alt={item.name} loading="lazy" />
                          ) : (
                            <div className="bp-recomp-card__placeholder">
                              <CpuIcon size={32} />
                            </div>
                          )}
                          <div className="bp-recomp-card__badges">
                            {item.originName && (
                              <span className="bp-recomp-card__badge">
                                {item.originName}
                              </span>
                            )}
                            {item.status && (
                              <span
                                className={`bp-recomp-card__badge bp-recomp-card__badge--status-${item.status}`}
                              >
                                {t(`status_${item.status}`)}
                              </span>
                            )}
                            {!item.status &&
                              isRecentlyAddedRecomp(item.addedAt) && (
                                <span className="bp-recomp-card__badge bp-recomp-card__badge--new">
                                  {t("badge_new")}
                                </span>
                              )}
                            {item.updateAvailable && (
                              <span className="bp-recomp-card__badge bp-recomp-card__badge--update">
                                {t("badge_update")}
                              </span>
                            )}
                            {item.installed && (
                              <span className="bp-recomp-card__badge bp-recomp-card__badge--installed">
                                {t("badge_installed")}
                              </span>
                            )}
                          </div>
                        </div>

                        <div className="bp-recomp-card__body">
                          <h3>{item.name}</h3>
                          <p>
                            {item.games.length > 1
                              ? t("pack_games_count", {
                                  count: item.games.length,
                                })
                              : item.gameTitle}
                          </p>
                          <div className="bp-recomp-card__meta">
                            <span>v{item.version}</span>
                            <span>
                              <DownloadSimpleIcon size={13} />{" "}
                              {item.downloads.toLocaleString()}
                            </span>
                            <span>
                              <StarIcon size={13} />{" "}
                              {item.stars.toLocaleString()}
                            </span>
                          </div>
                        </div>
                      </button>
                    </FocusItem>
                  );
                })}
              </GridFocusGroup>
            )}

            {total > PAGE_SIZE && (
              <HorizontalFocusGroup
                regionId="bp-recompilations-pagination"
                className="bp-recompilations-page__pagination"
              >
                <Button
                  variant="rounded"
                  focusId="bp-recomp-page-prev"
                  focusNavigationOverrides={sidebarLeftOverride}
                  disabled={offset === 0}
                  onClick={() =>
                    setOffset((prev) => Math.max(0, prev - PAGE_SIZE))
                  }
                >
                  {t("pagination_prev")}
                </Button>
                <span>
                  {Math.floor(offset / PAGE_SIZE) + 1} /{" "}
                  {Math.max(1, Math.ceil(total / PAGE_SIZE))}
                </span>
                <Button
                  variant="rounded"
                  focusId="bp-recomp-page-next"
                  disabled={offset + PAGE_SIZE >= total}
                  onClick={() => setOffset((prev) => prev + PAGE_SIZE)}
                >
                  {t("pagination_next")}
                </Button>
              </HorizontalFocusGroup>
            )}
          </div>
        </section>
      </VerticalFocusGroup>

      <ScanGamesModal
        visible={isScanModalOpen}
        onClose={() => setIsScanModalOpen(false)}
        onScanComplete={() => {
          void loadRecomps();
        }}
      />
    </>
  );
}
