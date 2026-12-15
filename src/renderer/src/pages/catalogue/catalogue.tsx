import {
  CpuIcon,
  FilterIcon,
  SearchIcon,
  SyncIcon,
  XIcon,
} from "@primer/octicons-react";
import { debounce } from "lodash-es";
import {
  lazy,
  Suspense,
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import Skeleton, { SkeletonTheme } from "react-loading-skeleton";
import cn from "classnames";

import { Button, CatalogueShowcaseCard, TextField } from "@renderer/components";
import { clearFilters, setFilters, setMode, setPage } from "@renderer/features";
import { useAppDispatch, useAppSelector, useFormat } from "@renderer/hooks";
import { useCatalogue } from "@renderer/hooks/use-catalogue";
import { logger } from "@renderer/logger";
import type {
  CatalogueSearchPayload,
  CatalogueSearchResult,
  DownloadSource,
  ExtendedRecompCatalogItem,
} from "@types";

import { FilterItem } from "./filter-item";
import { FilterSection } from "./filter-section";
import { ReleaseYearSection } from "./release-year-section";
import "./catalogue.scss";

const ProtonCompatibilitySection = lazy(async () => {
  const mod = await import("./proton-compatibility-section");
  return { default: mod.ProtonCompatibilitySection };
});

const MIN_RELEASE_YEAR = 1970;
const PAGE_SIZE = 36;
const INITIAL_GENRES_COUNT = 12;

type CompatibilityThreshold<Value extends string> = {
  value: string;
  labelKey: string;
  values: Value[];
  color?: string;
};

const filterCategoryColors = {
  genres: "hsl(262deg 50% 47%)",
  tags: "hsl(95deg 50% 20%)",
  downloadSourceFingerprints: "hsl(27deg 50% 40%)",
  developers: "hsl(340deg 50% 46%)",
  publishers: "hsl(200deg 50% 30%)",
  protondbSupportBadges: "#F50057",
  deckCompatibility: "#F50057",
  releaseYear: "hsl(38deg 50% 40%)",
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

type CatalogueSortValue = (typeof sortValues)[number];

const protonCompatibilityThresholds: CompatibilityThreshold<
  CatalogueSearchPayload["protondbSupportBadges"][number]
>[] = [
  {
    value: "silver_plus",
    labelKey: "protondb_silver_plus",
    values: ["silver", "gold", "platinum"],
    color: "rgb(166, 166, 166)",
  },
  {
    value: "gold_plus",
    labelKey: "protondb_gold_plus",
    values: ["gold", "platinum"],
    color: "rgb(207, 181, 59)",
  },
  {
    value: "platinum_only",
    labelKey: "protondb_platinum_only",
    values: ["platinum"],
    color: "rgb(180, 199, 220)",
  },
];

const areSameValues = (first: string[], second: string[]) =>
  first.length === second.length &&
  first.every((item) => second.includes(item));

/** PC Games catalogue rendered with the Recompilations showcase grid layout. */
export default function Catalogue() {
  const requestSequenceRef = useRef(0);
  const cataloguePageRef = useRef<HTMLElement>(null);

  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const { formatNumber } = useFormat();
  const { t, i18n } = useTranslation("catalogue");
  const shouldShowProtonFeatures = window.electron.platform === "linux";

  const { steamDevelopers, steamPublishers, downloadSources, loadingLists } =
    useCatalogue();
  const { steamGenres, steamUserTags, filters, page, mode } = useAppSelector(
    (state) => state.catalogueSearch
  );

  // PC Games route shows modern PC games strictly.
  useEffect(() => {
    if (mode !== "modern") {
      dispatch(setMode("modern"));
    }
  }, [mode, dispatch]);

  const [searchInput, setSearchInput] = useState(filters.title);
  useEffect(() => {
    setSearchInput(filters.title);
  }, [filters.title]);

  const deferredTitleFilter = useDeferredValue(searchInput);

  const [showAdvancedFilters, setShowAdvancedFilters] = useState(false);
  const [showAllGenres, setShowAllGenres] = useState(false);
  const [isLoading, setIsLoading] = useState(true);
  const [results, setResults] = useState<CatalogueSearchResult[]>([]);
  const [itemsCount, setItemsCount] = useState(0);
  const [recompMatches, setRecompMatches] = useState<
    ExtendedRecompCatalogItem[]
  >([]);

  useEffect(() => {
    const query = deferredTitleFilter.trim();
    if (query.length < 2) {
      setRecompMatches([]);
      return;
    }

    let cancelled = false;
    void window.electron
      .queryExtendedRecompCatalog({ search: query, limit: 6 }, false)
      .then((res) => {
        if (!cancelled) setRecompMatches(res?.items ?? []);
      })
      .catch(() => {
        if (!cancelled) setRecompMatches([]);
      });

    return () => {
      cancelled = true;
    };
  }, [deferredTitleFilter]);

  const effectiveFilters = useMemo<CatalogueSearchPayload>(
    () => ({
      ...filters,
      title: deferredTitleFilter,
      platforms: [],
      recompilation: undefined,
    }),
    [filters, deferredTitleFilter]
  );

  const executeSearch = useCallback(
    async (
      payload: CatalogueSearchPayload,
      sources: DownloadSource[],
      currentPage: number,
      requestId: number
    ) => {
      const {
        platforms: _platforms,
        recompilation: _recomp,
        ...rest
      } = payload;
      try {
        const response = await window.electron.hydraApi.post<{
          edges: CatalogueSearchResult[];
          count: number;
        }>("/catalogue/search", {
          data: {
            ...rest,
            take: PAGE_SIZE,
            skip: (currentPage - 1) * PAGE_SIZE,
            downloadSourceIds: sources.map((source) => source.id),
          },
          needsAuth: false,
        });

        if (requestId !== requestSequenceRef.current) return;
        setResults(response.edges);
        setItemsCount(response.count);
      } catch (error) {
        logger.error("PC catalogue search failed:", error);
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

  useEffect(() => {
    const requestId = ++requestSequenceRef.current;
    setIsLoading(true);
    debouncedSearch(effectiveFilters, downloadSources, page, requestId);

    return () => {
      debouncedSearch.cancel();
    };
  }, [effectiveFilters, downloadSources, page, debouncedSearch]);

  const handleRefresh = () => {
    const requestId = ++requestSequenceRef.current;
    setIsLoading(true);
    void executeSearch(effectiveFilters, downloadSources, page, requestId);
  };

  const decodeHTML = (s: string) =>
    s.replaceAll("&amp;", "&").replaceAll("&lt;", "<").replaceAll("&gt;", ">");

  const language = i18n.language.split("-")[0];

  const steamGenresMapping = useMemo<Record<string, string>>(() => {
    if (!steamGenres[language]) return {};
    return steamGenres[language].reduce<Record<string, string>>(
      (prev, genre, index) => {
        prev[genre] = steamGenres["en"]?.[index] ?? genre;
        return prev;
      },
      {}
    );
  }, [steamGenres, language]);

  const steamGenresFilterItems = useMemo(() => {
    return Object.entries(steamGenresMapping)
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB))
      .map(([label, value]) => ({
        label,
        value,
        checked: filters.genres.includes(value),
      }));
  }, [steamGenresMapping, filters.genres]);

  const visibleGenreChips = useMemo(() => {
    if (
      showAllGenres ||
      steamGenresFilterItems.length <= INITIAL_GENRES_COUNT
    ) {
      return steamGenresFilterItems;
    }
    const base = steamGenresFilterItems.slice(0, INITIAL_GENRES_COUNT);
    const activeExtras = steamGenresFilterItems.filter(
      (item) => item.checked && !base.some((b) => b.value === item.value)
    );
    return [...base, ...activeExtras];
  }, [steamGenresFilterItems, showAllGenres]);

  const steamUserTagsFilterItems = useMemo(() => {
    if (!steamUserTags[language]) return [];
    return Object.entries(steamUserTags[language])
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB))
      .map(([label, value]) => ({
        label,
        value,
        checked: filters.tags.includes(value),
      }));
  }, [steamUserTags, filters.tags, language]);

  const groupedFilters = useMemo(() => {
    const protonThreshold = protonCompatibilityThresholds.find((threshold) =>
      areSameValues(threshold.values, filters.protondbSupportBadges)
    );
    const deckCompatible = areSameValues(filters.deckCompatibility, [
      "playable",
      "verified",
    ]);

    return [
      ...filters.genres.map((genre) => ({
        label:
          Object.keys(steamGenresMapping).find(
            (key) => steamGenresMapping[key] === genre
          ) ?? genre,
        filterType: t("genres"),
        orbColor: filterCategoryColors.genres,
        key: "genres",
        value: genre as string | number,
      })),
      ...filters.tags.map((tag) => {
        const tagsForLanguage = steamUserTags[language] ?? {};
        return {
          label:
            Object.keys(tagsForLanguage).find(
              (key) => tagsForLanguage[key] === tag
            ) ?? String(tag),
          filterType: t("tags"),
          orbColor: filterCategoryColors.tags,
          key: "tags",
          value: tag as string | number,
        };
      }),
      ...filters.downloadSourceFingerprints.map((fingerprint) => ({
        label:
          downloadSources.find((source) => source.fingerprint === fingerprint)
            ?.name ?? fingerprint,
        filterType: t("download_sources"),
        orbColor: filterCategoryColors.downloadSourceFingerprints,
        key: "downloadSourceFingerprints",
        value: fingerprint as string | number,
      })),
      ...filters.developers.map((developer) => ({
        label: developer,
        filterType: t("developers"),
        orbColor: filterCategoryColors.developers,
        key: "developers",
        value: developer as string | number,
      })),
      ...filters.publishers.map((publisher) => ({
        label: decodeHTML(publisher),
        filterType: t("publishers"),
        orbColor: filterCategoryColors.publishers,
        key: "publishers",
        value: publisher as string | number,
      })),
      ...(filters.releaseYear?.gte !== undefined ||
      filters.releaseYear?.lte !== undefined
        ? [
            {
              label: `${filters.releaseYear?.gte ?? MIN_RELEASE_YEAR} - ${filters.releaseYear?.lte ?? new Date().getFullYear()}`,
              filterType: t("release_year"),
              orbColor: filterCategoryColors.releaseYear,
              key: "releaseYear",
              value: "range" as string | number,
            },
          ]
        : []),
      ...(protonThreshold
        ? [
            {
              label: t(protonThreshold.labelKey),
              filterType: t("protondb"),
              orbColor: filterCategoryColors.protondbSupportBadges,
              key: "protondbSupportBadges",
              value: "threshold" as string | number,
            },
          ]
        : []),
      ...(deckCompatible
        ? [
            {
              label: t("steam_deck_compatible"),
              filterType: t("steam_deck_compatible"),
              orbColor: filterCategoryColors.deckCompatibility,
              key: "deckCompatibility",
              value: "threshold" as string | number,
            },
          ]
        : []),
    ];
  }, [
    filters,
    steamGenresMapping,
    steamUserTags,
    language,
    downloadSources,
    t,
  ]);

  const filterSections = useMemo(
    () => [
      {
        title: t("genres"),
        items: steamGenresFilterItems,
        key: "genres" as const,
        isLoading: !steamGenres[language],
      },
      {
        title: t("tags"),
        items: steamUserTagsFilterItems,
        key: "tags" as const,
        isLoading: !steamUserTags[language],
      },
      {
        title: t("download_sources"),
        items: downloadSources
          .filter((source) => source.fingerprint)
          .map((source) => ({
            label: source.name,
            value: source.fingerprint!,
            checked: filters.downloadSourceFingerprints.includes(
              source.fingerprint!
            ),
          })),
        key: "downloadSourceFingerprints" as const,
        isLoading: loadingLists.downloadSources,
      },
      {
        title: t("developers"),
        items: steamDevelopers.map((developer) => ({
          label: developer,
          value: developer,
          checked: filters.developers.includes(developer),
        })),
        key: "developers" as const,
        isLoading: loadingLists.developers,
      },
      {
        title: t("publishers"),
        items: steamPublishers.map((publisher) => ({
          label: decodeHTML(publisher),
          value: publisher,
          checked: filters.publishers.includes(publisher),
        })),
        key: "publishers" as const,
        isLoading: loadingLists.publishers,
      },
    ],
    [
      t,
      steamGenresFilterItems,
      steamGenres,
      language,
      steamUserTagsFilterItems,
      steamUserTags,
      downloadSources,
      filters.downloadSourceFingerprints,
      filters.developers,
      filters.publishers,
      loadingLists,
      steamDevelopers,
      steamPublishers,
    ]
  );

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

  const selectedSortValue = `${filters.sortBy}:${filters.sortOrder}`;
  const totalPages = Math.max(1, Math.ceil(itemsCount / PAGE_SIZE));

  const protonThresholdValue =
    protonCompatibilityThresholds.find((threshold) =>
      areSameValues(threshold.values, filters.protondbSupportBadges)
    )?.value ?? "";
  const isDeckCompatible = areSameValues(filters.deckCompatibility, [
    "playable",
    "verified",
  ]);

  const toggleGenreChip = (genreValue: string) => {
    const exists = filters.genres.includes(genreValue);
    dispatch(
      setFilters({
        genres: exists
          ? filters.genres.filter((item) => item !== genreValue)
          : [...filters.genres, genreValue],
      })
    );
  };

  return (
    <SkeletonTheme baseColor="#0f1829" highlightColor="#1b2842">
      <section className="pc-catalog" ref={cataloguePageRef}>
        <header className="pc-catalog__header">
          <div>
            <h1>{t("pc_catalog:title")}</h1>
            <p className="pc-catalog__subtitle">
              {t("pc_catalog:subtitle", { count: itemsCount })}
            </p>
          </div>

          <div className="pc-catalog__actions">
            <Button
              theme={showAdvancedFilters ? "primary" : "outline"}
              onClick={() => setShowAdvancedFilters((prev) => !prev)}
            >
              <FilterIcon size={16} />
              {t("pc_catalog:more_filters")}
              {groupedFilters.length > 0 ? ` (${groupedFilters.length})` : ""}
            </Button>
            <Button
              theme="outline"
              onClick={handleRefresh}
              disabled={isLoading}
            >
              <SyncIcon size={16} />
              {t("pc_catalog:refresh")}
            </Button>
          </div>
        </header>

        <div className="pc-catalog__controls">
          <div className="pc-catalog__search">
            <SearchIcon size={16} />
            <TextField
              value={searchInput}
              onChange={(event) => {
                const value = event.target.value;
                setSearchInput(value);
                dispatch(setFilters({ title: value }));
              }}
              placeholder={t("pc_catalog:search_placeholder")}
            />
          </div>

          <select
            className="pc-catalog__select"
            value={
              sortValues.includes(selectedSortValue as CatalogueSortValue)
                ? selectedSortValue
                : "popularity:desc"
            }
            onChange={(event) => {
              const [sortBy, sortOrder] = event.target.value.split(":") as [
                CatalogueSearchPayload["sortBy"],
                CatalogueSearchPayload["sortOrder"],
              ];
              dispatch(setFilters({ sortBy, sortOrder }));
            }}
          >
            {sortOptions.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>

          {shouldShowProtonFeatures && (
            <button
              type="button"
              className={cn("pc-catalog__chip", {
                "pc-catalog__chip--active": isDeckCompatible,
              })}
              onClick={() =>
                dispatch(
                  setFilters({
                    deckCompatibility: isDeckCompatible
                      ? []
                      : ["playable", "verified"],
                  })
                )
              }
            >
              {t("steam_deck_compatible")}
            </button>
          )}
        </div>

        {steamGenresFilterItems.length > 0 && (
          <div className="pc-catalog__chips">
            <button
              type="button"
              className={cn("pc-catalog__chip", {
                "pc-catalog__chip--active": filters.genres.length === 0,
              })}
              onClick={() => dispatch(setFilters({ genres: [] }))}
            >
              {t("pc_catalog:all_genres")}
            </button>

            {visibleGenreChips.map((genre) => (
              <button
                key={genre.value}
                type="button"
                className={cn("pc-catalog__chip", {
                  "pc-catalog__chip--active": genre.checked,
                })}
                onClick={() => toggleGenreChip(String(genre.value))}
              >
                {genre.label}
              </button>
            ))}

            {steamGenresFilterItems.length > INITIAL_GENRES_COUNT && (
              <button
                type="button"
                className="pc-catalog__chip pc-catalog__chip--toggle"
                onClick={() => setShowAllGenres((prev) => !prev)}
              >
                {showAllGenres
                  ? t("recompilation:fewer_consoles")
                  : `+${steamGenresFilterItems.length - INITIAL_GENRES_COUNT}`}
              </button>
            )}
          </div>
        )}

        {groupedFilters.length > 0 && (
          <div className="pc-catalog__active-bar">
            <ul className="pc-catalog__active-list">
              {groupedFilters.map((filter) => (
                <li key={`${filter.key}-${filter.value}`}>
                  <FilterItem
                    filter={filter.label ?? ""}
                    filterType={filter.filterType}
                    orbColor={filter.orbColor}
                    onRemove={() => {
                      if (filter.value === "range") {
                        dispatch(setFilters({ releaseYear: undefined }));
                        return;
                      }
                      if (filter.value === "threshold") {
                        dispatch(setFilters({ [filter.key]: [] }));
                        return;
                      }
                      const currentValues =
                        (filters[filter.key as keyof CatalogueSearchPayload] as
                          | (string | number)[]
                          | undefined) ?? [];
                      dispatch(
                        setFilters({
                          [filter.key]: currentValues.filter(
                            (item) => item !== filter.value
                          ),
                        })
                      );
                    }}
                  />
                </li>
              ))}
            </ul>

            <Button
              type="button"
              theme="outline"
              size="small"
              onClick={() => {
                setSearchInput("");
                dispatch(clearFilters());
              }}
            >
              <XIcon size={14} />
              {t("clear_filters", {
                filterCount: formatNumber(groupedFilters.length),
              })}
            </Button>
          </div>
        )}

        {showAdvancedFilters && (
          <div className="pc-catalog__advanced">
            {shouldShowProtonFeatures && (
              <Suspense fallback={null}>
                <ProtonCompatibilitySection
                  title={t("protondb")}
                  protonSliderLabel={t("protondb_minimum")}
                  deckSliderLabel={t("steam_deck_minimum")}
                  protonOptions={protonCompatibilityThresholds.map(
                    (threshold) => ({
                      value: threshold.value,
                      label: t(threshold.labelKey),
                      color: threshold.color,
                    })
                  )}
                  protonValue={protonThresholdValue}
                  deckChecked={isDeckCompatible}
                  deckLabel={t("steam_deck_compatible")}
                  color={filterCategoryColors.protondbSupportBadges}
                  onProtonChange={(value) => {
                    const nextThreshold = protonCompatibilityThresholds.find(
                      (threshold) => threshold.value === value
                    );
                    dispatch(
                      setFilters({
                        protondbSupportBadges: nextThreshold
                          ? [...nextThreshold.values]
                          : [],
                      })
                    );
                  }}
                  onDeckChange={(checked) => {
                    dispatch(
                      setFilters({
                        deckCompatibility: checked
                          ? ["playable", "verified"]
                          : [],
                      })
                    );
                  }}
                />
              </Suspense>
            )}

            <ReleaseYearSection
              title={t("release_year")}
              color={filterCategoryColors.releaseYear}
              value={filters.releaseYear}
              onChange={(value) => dispatch(setFilters({ releaseYear: value }))}
            />

            <div className="pc-catalog__advanced-grid">
              {filterSections.map((section) => (
                <FilterSection
                  key={section.key}
                  title={section.title}
                  onClear={() => dispatch(setFilters({ [section.key]: [] }))}
                  color={filterCategoryColors[section.key]}
                  onSelect={(value) => {
                    const list = filters[section.key];
                    dispatch(
                      setFilters({
                        [section.key]: list.includes(value as never)
                          ? list.filter((item) => item !== value)
                          : [...list, value],
                      })
                    );
                  }}
                  items={section.items}
                  isLoading={section.isLoading}
                />
              ))}
            </div>
          </div>
        )}

        {recompMatches.length > 0 && (
          <div
            style={{
              display: "flex",
              flexWrap: "wrap",
              alignItems: "center",
              gap: "8px",
              padding: "10px 14px",
              borderRadius: "10px",
              background: "rgba(52, 242, 232, 0.08)",
              border: "1px solid rgba(52, 242, 232, 0.28)",
            }}
          >
            <span
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: "6px",
                fontSize: "13px",
                fontWeight: 600,
                color: "#34f2e8",
                marginRight: "4px",
              }}
            >
              <CpuIcon size={14} />
              {t("recompilation:recompilations_matches")}
            </span>
            {recompMatches.map((item) => (
              <Button
                key={item.slug}
                type="button"
                theme="outline"
                onClick={() =>
                  navigate(
                    `/recompilation/${encodeURIComponent(item.objectId)}/${encodeURIComponent(item.slug)}`
                  )
                }
              >
                {item.name}
                {item.originName ? ` (${item.originName})` : ""}
              </Button>
            ))}
            <Button
              type="button"
              theme="primary"
              onClick={() =>
                navigate(
                  `/recompilations?search=${encodeURIComponent(deferredTitleFilter.trim())}`
                )
              }
            >
              {t("recompilation:see_all_recompilations")}
            </Button>
          </div>
        )}

        {isLoading ? (
          <div className="pc-catalog__grid">
            {Array.from({ length: 12 }).map((_, index) => (
              <Skeleton key={index} className="pc-catalog__skeleton" />
            ))}
          </div>
        ) : results.length === 0 ? (
          <div className="pc-catalog__empty">
            <span>{t("pc_catalog:empty")}</span>
          </div>
        ) : (
          <div className="pc-catalog__grid">
            {results.map((game) => (
              <CatalogueShowcaseCard
                key={game.id}
                game={game}
                fallbackBadge={t("pc_catalog:pc_badge")}
              />
            ))}
          </div>
        )}

        {itemsCount > PAGE_SIZE && (
          <footer className="pc-catalog__pagination">
            <Button
              theme="outline"
              disabled={page <= 1 || isLoading}
              onClick={() => {
                dispatch(setPage(Math.max(1, page - 1)));
                if (cataloguePageRef.current) {
                  cataloguePageRef.current.scrollTop = 0;
                }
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
                dispatch(setPage(page + 1));
                if (cataloguePageRef.current) {
                  cataloguePageRef.current.scrollTop = 0;
                }
              }}
            >
              {t("recompilation:pagination_next")}
            </Button>
          </footer>
        )}
      </section>
    </SkeletonTheme>
  );
}
