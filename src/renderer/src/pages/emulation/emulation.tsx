import {
  DeviceDesktopIcon,
  FilterIcon,
  GearIcon,
  SearchIcon,
  SyncIcon,
  XIcon,
} from "@primer/octicons-react";
import { debounce } from "lodash-es";
import {
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import Skeleton, { SkeletonTheme } from "react-loading-skeleton";
import cn from "classnames";

import { Button, CatalogueShowcaseCard, TextField } from "@renderer/components";
import { useAppSelector, useFeature, useFormat } from "@renderer/hooks";
import { useCatalogue } from "@renderer/hooks/use-catalogue";
import { useLaunchboxFilters } from "@renderer/hooks/use-launchbox-filters";
import { logger } from "@renderer/logger";
import { ClassicsIcon } from "@renderer/pages/library/category-filter";
import { SettingsContextEmulation } from "@renderer/pages/settings/emulation/settings-context-emulation";
import type {
  CatalogueSearchPayload,
  CatalogueSearchResult,
  DownloadSource,
} from "@types";

import { FilterItem } from "../catalogue/filter-item";
import { FilterSection } from "../catalogue/filter-section";
import { RECOMPILATION_FILTER_COLOR } from "../catalogue/recompilation-filter-toggle";
import "./emulation.scss";

const PAGE_SIZE = 36;
const INITIAL_PLATFORMS_COUNT = 12;

const filterCategoryColors = {
  genres: "hsl(262deg 50% 47%)",
  downloadSourceFingerprints: "hsl(27deg 50% 40%)",
  developers: "hsl(340deg 50% 46%)",
  publishers: "hsl(200deg 50% 30%)",
  platforms: "hsl(170deg 50% 36%)",
};

const sortValues = [
  "popularity:desc",
  "releaseDate:desc",
  "releaseDate:asc",
  "alphabetical:asc",
  "alphabetical:desc",
  "hydraScore:desc",
  "hydraScore:asc",
] as const;

type EmulationSortValue = (typeof sortValues)[number];

/** Dedicated Emulation menu page combining the LaunchBox console catalogue and emulator setup. */
export default function Emulation() {
  const requestSequenceRef = useRef(0);
  const pageRef = useRef<HTMLElement>(null);

  const { t } = useTranslation("catalogue");
  const { formatNumber } = useFormat();
  const { isFeatureEnabled, Feature } = useFeature();
  const isRecompilationsEnabled = isFeatureEnabled(Feature.Recompilations);

  const { downloadSources } = useCatalogue();
  const launchboxFilters = useLaunchboxFilters(true);
  // Ensure genre lists stay hydrated for card display.
  useAppSelector((state) => state.catalogueSearch.steamGenres);

  const [activeTab, setActiveTab] = useState<"catalog" | "emulators">(
    "catalog"
  );
  const [search, setSearch] = useState("");
  const deferredSearch = useDeferredValue(search);

  const [selectedPlatforms, setSelectedPlatforms] = useState<string[]>([]);
  const [selectedGenres, setSelectedGenres] = useState<string[]>([]);
  const [selectedDevelopers, setSelectedDevelopers] = useState<string[]>([]);
  const [selectedPublishers, setSelectedPublishers] = useState<string[]>([]);
  const [selectedSourceFingerprints, setSelectedSourceFingerprints] = useState<
    string[]
  >([]);
  const [recompOnly, setRecompOnly] = useState(false);
  const [sortValue, setSortValue] =
    useState<EmulationSortValue>("popularity:desc");
  const [page, setPage] = useState(1);

  const [showAllPlatforms, setShowAllPlatforms] = useState(false);
  const [showAdvancedFilters, setShowAdvancedFilters] = useState(false);
  const [isLoading, setIsLoading] = useState(true);
  const [results, setResults] = useState<CatalogueSearchResult[]>([]);
  const [itemsCount, setItemsCount] = useState(0);

  const executeSearch = useCallback(
    async (
      params: {
        title: string;
        platforms: string[];
        genres: string[];
        developers: string[];
        publishers: string[];
        downloadSourceFingerprints: string[];
        recompilation?: "has";
        sortBy: CatalogueSearchPayload["sortBy"];
        sortOrder: CatalogueSearchPayload["sortOrder"];
        page: number;
      },
      sources: DownloadSource[],
      requestId: number
    ) => {
      try {
        const response = await window.electron.hydraApi.post<{
          edges: CatalogueSearchResult[];
          count: number;
        }>("/catalogue/search", {
          data: {
            title: params.title,
            platforms: params.platforms,
            genres: params.genres,
            developers: params.developers,
            publishers: params.publishers,
            downloadSourceFingerprints: params.downloadSourceFingerprints,
            recompilation: params.recompilation,
            sortBy: params.sortBy,
            sortOrder: params.sortOrder,
            tags: [],
            protondbSupportBadges: [],
            deckCompatibility: [],
            shops: ["launchbox"],
            take: PAGE_SIZE,
            skip: (params.page - 1) * PAGE_SIZE,
            downloadSourceIds: sources.map((source) => source.id),
          },
          needsAuth: false,
        });

        if (requestId !== requestSequenceRef.current) return;
        setResults(response.edges);
        setItemsCount(response.count);
      } catch (error) {
        logger.error("Emulation catalogue search failed:", error);
        if (requestId !== requestSequenceRef.current) return;
        setResults([]);
        setItemsCount(0);
      } finally {
        if (requestId === requestSequenceRef.current) {
          setIsLoading(false);
        }
      }
    },
    []
  );

  const debouncedSearch = useMemo(
    () => debounce(executeSearch, 300),
    [executeSearch]
  );

  const searchPayload = useMemo(() => {
    const [sortBy, sortOrder] = sortValue.split(":") as [
      CatalogueSearchPayload["sortBy"],
      CatalogueSearchPayload["sortOrder"],
    ];
    return {
      title: deferredSearch,
      platforms: selectedPlatforms,
      genres: selectedGenres,
      developers: selectedDevelopers,
      publishers: selectedPublishers,
      downloadSourceFingerprints: selectedSourceFingerprints,
      recompilation: recompOnly ? ("has" as const) : undefined,
      sortBy,
      sortOrder,
      page,
    };
  }, [
    deferredSearch,
    selectedPlatforms,
    selectedGenres,
    selectedDevelopers,
    selectedPublishers,
    selectedSourceFingerprints,
    recompOnly,
    sortValue,
    page,
  ]);

  useEffect(() => {
    if (activeTab !== "catalog") return;
    const requestId = ++requestSequenceRef.current;
    setIsLoading(true);
    debouncedSearch(searchPayload, downloadSources, requestId);

    return () => {
      debouncedSearch.cancel();
    };
  }, [activeTab, searchPayload, downloadSources, debouncedSearch]);

  const handleRefresh = () => {
    const requestId = ++requestSequenceRef.current;
    setIsLoading(true);
    void executeSearch(searchPayload, downloadSources, requestId);
  };

  const decodeHTML = (s: string) =>
    s.replaceAll("&amp;", "&").replaceAll("&lt;", "<").replaceAll("&gt;", ">");

  const visiblePlatforms = useMemo(() => {
    if (
      showAllPlatforms ||
      launchboxFilters.platforms.length <= INITIAL_PLATFORMS_COUNT
    ) {
      return launchboxFilters.platforms;
    }
    const base = launchboxFilters.platforms.slice(0, INITIAL_PLATFORMS_COUNT);
    const activeExtras = launchboxFilters.platforms.filter(
      (p) =>
        selectedPlatforms.includes(p.key) && !base.some((b) => b.key === p.key)
    );
    return [...base, ...activeExtras];
  }, [launchboxFilters.platforms, showAllPlatforms, selectedPlatforms]);

  const activeFilters = useMemo(
    () => [
      ...(recompOnly
        ? [
            {
              key: "recompilation",
              value: "has",
              label: t("recompilations_filter"),
              filterType: t("recompilations_filter"),
              orbColor: RECOMPILATION_FILTER_COLOR,
            },
          ]
        : []),
      ...selectedPlatforms.map((platform) => ({
        key: "platforms",
        value: platform,
        label:
          launchboxFilters.platforms.find((p) => p.key === platform)?.name ??
          platform,
        filterType: t("platforms"),
        orbColor: filterCategoryColors.platforms,
      })),
      ...selectedGenres.map((genre) => ({
        key: "genres",
        value: genre,
        label: genre,
        filterType: t("genres"),
        orbColor: filterCategoryColors.genres,
      })),
      ...selectedDevelopers.map((dev) => ({
        key: "developers",
        value: dev,
        label: dev,
        filterType: t("developers"),
        orbColor: filterCategoryColors.developers,
      })),
      ...selectedPublishers.map((pub) => ({
        key: "publishers",
        value: pub,
        label: decodeHTML(pub),
        filterType: t("publishers"),
        orbColor: filterCategoryColors.publishers,
      })),
      ...selectedSourceFingerprints.map((fp) => ({
        key: "sources",
        value: fp,
        label: downloadSources.find((s) => s.fingerprint === fp)?.name ?? fp,
        filterType: t("download_sources"),
        orbColor: filterCategoryColors.downloadSourceFingerprints,
      })),
    ],
    [
      recompOnly,
      selectedPlatforms,
      selectedGenres,
      selectedDevelopers,
      selectedPublishers,
      selectedSourceFingerprints,
      launchboxFilters.platforms,
      downloadSources,
      t,
    ]
  );

  const toggleStringValue = (
    setter: React.Dispatch<React.SetStateAction<string[]>>,
    value: string
  ) => {
    setter((prev) =>
      prev.includes(value)
        ? prev.filter((item) => item !== value)
        : [...prev, value]
    );
    setPage(1);
  };

  const clearAllFilters = () => {
    setSearch("");
    setSelectedPlatforms([]);
    setSelectedGenres([]);
    setSelectedDevelopers([]);
    setSelectedPublishers([]);
    setSelectedSourceFingerprints([]);
    setRecompOnly(false);
    setPage(1);
  };

  const sortOptions = useMemo(
    () => [
      { value: "popularity:desc", label: t("sort_popularity") },
      { value: "releaseDate:desc", label: t("sort_newest") },
      { value: "releaseDate:asc", label: t("sort_oldest") },
      { value: "alphabetical:asc", label: t("sort_title_asc") },
      { value: "alphabetical:desc", label: t("sort_title_desc") },
      { value: "hydraScore:desc", label: t("sort_highest_rating") },
      { value: "hydraScore:asc", label: t("sort_lowest_rating") },
    ],
    [t]
  );

  const totalPages = Math.max(1, Math.ceil(itemsCount / PAGE_SIZE));

  return (
    <SkeletonTheme baseColor="#0f1829" highlightColor="#1b2842">
      <section className="emulation-page" ref={pageRef}>
        <header className="emulation-page__header">
          <div>
            <h1>{t("emulation_page:title")}</h1>
            <p className="emulation-page__subtitle">
              {t("emulation_page:subtitle", {
                count: itemsCount,
              })}
            </p>
          </div>

          <div className="emulation-page__actions">
            <div className="emulation-page__tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "catalog"}
                className={cn("emulation-page__chip", {
                  "emulation-page__chip--active": activeTab === "catalog",
                })}
                onClick={() => setActiveTab("catalog")}
              >
                <ClassicsIcon size={14} />
                {t("emulation_page:tab_catalog")}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "emulators"}
                className={cn("emulation-page__chip", {
                  "emulation-page__chip--active": activeTab === "emulators",
                })}
                onClick={() => setActiveTab("emulators")}
              >
                <GearIcon size={14} />
                {t("emulation_page:tab_emulators")}
              </button>
            </div>

            {activeTab === "catalog" && (
              <>
                <Button
                  theme={showAdvancedFilters ? "primary" : "outline"}
                  onClick={() => setShowAdvancedFilters((prev) => !prev)}
                >
                  <FilterIcon size={16} />
                  {t("emulation_page:more_filters")}
                  {activeFilters.length > 0 ? ` (${activeFilters.length})` : ""}
                </Button>
                <Button
                  theme="outline"
                  onClick={handleRefresh}
                  disabled={isLoading}
                >
                  <SyncIcon size={16} />
                  {t("recompilation:catalog_refresh")}
                </Button>
              </>
            )}
          </div>
        </header>

        {activeTab === "emulators" ? (
          <div className="emulation-page__emulators">
            <SettingsContextEmulation />
          </div>
        ) : (
          <>
            <div className="emulation-page__controls">
              <div className="emulation-page__search">
                <SearchIcon size={16} />
                <TextField
                  value={search}
                  onChange={(event) => {
                    setSearch(event.target.value);
                    setPage(1);
                  }}
                  placeholder={t("emulation_page:search_placeholder")}
                />
              </div>

              <select
                className="emulation-page__select"
                value={sortValue}
                onChange={(event) => {
                  setSortValue(event.target.value as EmulationSortValue);
                  setPage(1);
                }}
              >
                {sortOptions.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>

              {isRecompilationsEnabled && (
                <button
                  type="button"
                  className={cn("emulation-page__chip", {
                    "emulation-page__chip--active": recompOnly,
                  })}
                  onClick={() => {
                    setRecompOnly((prev) => !prev);
                    setPage(1);
                  }}
                >
                  <DeviceDesktopIcon size={14} />
                  {t("recompilations_filter")}
                </button>
              )}
            </div>

            {launchboxFilters.platforms.length > 0 && (
              <div className="emulation-page__chips">
                <button
                  type="button"
                  className={cn("emulation-page__chip", {
                    "emulation-page__chip--active":
                      selectedPlatforms.length === 0,
                  })}
                  onClick={() => {
                    setSelectedPlatforms([]);
                    setPage(1);
                  }}
                >
                  {t("emulation_page:all_consoles")}
                </button>

                {visiblePlatforms.map((platform) => (
                  <button
                    key={platform.key}
                    type="button"
                    className={cn("emulation-page__chip", {
                      "emulation-page__chip--active":
                        selectedPlatforms.includes(platform.key),
                    })}
                    onClick={() =>
                      toggleStringValue(setSelectedPlatforms, platform.key)
                    }
                  >
                    {platform.name}
                  </button>
                ))}

                {launchboxFilters.platforms.length >
                  INITIAL_PLATFORMS_COUNT && (
                  <button
                    type="button"
                    className="emulation-page__chip emulation-page__chip--toggle"
                    onClick={() => setShowAllPlatforms((prev) => !prev)}
                  >
                    {showAllPlatforms
                      ? t("recompilation:fewer_consoles")
                      : t("recompilation:more_consoles", {
                          count:
                            launchboxFilters.platforms.length -
                            INITIAL_PLATFORMS_COUNT,
                        })}
                  </button>
                )}
              </div>
            )}

            {activeFilters.length > 0 && (
              <div className="emulation-page__active-bar">
                <ul className="emulation-page__active-list">
                  {activeFilters.map((filter) => (
                    <li key={`${filter.key}-${filter.value}`}>
                      <FilterItem
                        filter={filter.label}
                        filterType={filter.filterType}
                        orbColor={filter.orbColor}
                        onRemove={() => {
                          if (filter.key === "recompilation") {
                            setRecompOnly(false);
                          } else if (filter.key === "platforms") {
                            toggleStringValue(
                              setSelectedPlatforms,
                              filter.value
                            );
                          } else if (filter.key === "genres") {
                            toggleStringValue(setSelectedGenres, filter.value);
                          } else if (filter.key === "developers") {
                            toggleStringValue(
                              setSelectedDevelopers,
                              filter.value
                            );
                          } else if (filter.key === "publishers") {
                            toggleStringValue(
                              setSelectedPublishers,
                              filter.value
                            );
                          } else if (filter.key === "sources") {
                            toggleStringValue(
                              setSelectedSourceFingerprints,
                              filter.value
                            );
                          }
                        }}
                      />
                    </li>
                  ))}
                </ul>

                <Button
                  type="button"
                  theme="outline"
                  size="small"
                  onClick={clearAllFilters}
                >
                  <XIcon size={14} />
                  {t("clear_filters", {
                    filterCount: formatNumber(activeFilters.length),
                  })}
                </Button>
              </div>
            )}

            {showAdvancedFilters && (
              <div className="emulation-page__advanced">
                <div className="emulation-page__advanced-grid">
                  <FilterSection
                    title={t("genres")}
                    color={filterCategoryColors.genres}
                    items={launchboxFilters.genres.map((genre) => ({
                      label: genre,
                      value: genre,
                      checked: selectedGenres.includes(genre),
                    }))}
                    onSelect={(val) =>
                      toggleStringValue(setSelectedGenres, String(val))
                    }
                    onClear={() => {
                      setSelectedGenres([]);
                      setPage(1);
                    }}
                  />
                  <FilterSection
                    title={t("download_sources")}
                    color={filterCategoryColors.downloadSourceFingerprints}
                    items={downloadSources
                      .filter((source) => source.fingerprint)
                      .map((source) => ({
                        label: source.name,
                        value: source.fingerprint!,
                        checked: selectedSourceFingerprints.includes(
                          source.fingerprint!
                        ),
                      }))}
                    onSelect={(val) =>
                      toggleStringValue(
                        setSelectedSourceFingerprints,
                        String(val)
                      )
                    }
                    onClear={() => {
                      setSelectedSourceFingerprints([]);
                      setPage(1);
                    }}
                  />
                  <FilterSection
                    title={t("developers")}
                    color={filterCategoryColors.developers}
                    items={launchboxFilters.developers.map((dev) => ({
                      label: dev,
                      value: dev,
                      checked: selectedDevelopers.includes(dev),
                    }))}
                    onSelect={(val) =>
                      toggleStringValue(setSelectedDevelopers, String(val))
                    }
                    onClear={() => {
                      setSelectedDevelopers([]);
                      setPage(1);
                    }}
                  />
                  <FilterSection
                    title={t("publishers")}
                    color={filterCategoryColors.publishers}
                    items={launchboxFilters.publishers.map((pub) => ({
                      label: decodeHTML(pub),
                      value: pub,
                      checked: selectedPublishers.includes(pub),
                    }))}
                    onSelect={(val) =>
                      toggleStringValue(setSelectedPublishers, String(val))
                    }
                    onClear={() => {
                      setSelectedPublishers([]);
                      setPage(1);
                    }}
                  />
                </div>
              </div>
            )}

            {isLoading ? (
              <div className="emulation-page__grid">
                {Array.from({ length: 12 }).map((_, index) => (
                  <Skeleton key={index} className="emulation-page__skeleton" />
                ))}
              </div>
            ) : results.length === 0 ? (
              <div className="emulation-page__empty">
                <span>{t("emulation_page:empty")}</span>
              </div>
            ) : (
              <div className="emulation-page__grid">
                {results.map((game) => (
                  <CatalogueShowcaseCard
                    key={game.id}
                    game={game}
                    containCover
                    showPlatformBadge
                    showRecompilationBadge={isRecompilationsEnabled}
                  />
                ))}
              </div>
            )}

            {itemsCount > PAGE_SIZE && (
              <footer className="emulation-page__pagination">
                <Button
                  theme="outline"
                  disabled={page <= 1 || isLoading}
                  onClick={() => {
                    setPage((prev) => Math.max(1, prev - 1));
                    if (pageRef.current) pageRef.current.scrollTop = 0;
                  }}
                >
                  {t("recompilation:pagination_prev")}
                </Button>
                <span>
                  {page} / {totalPages}
                </span>
                <Button
                  theme="outline"
                  disabled={page >= totalPages || isLoading}
                  onClick={() => {
                    setPage((prev) => prev + 1);
                    if (pageRef.current) pageRef.current.scrollTop = 0;
                  }}
                >
                  {t("recompilation:pagination_next")}
                </Button>
              </footer>
            )}
          </>
        )}
      </section>
    </SkeletonTheme>
  );
}
