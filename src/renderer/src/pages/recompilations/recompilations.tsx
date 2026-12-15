import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  CheckCircleFillIcon,
  FileDirectoryIcon,
  SearchIcon,
  SyncIcon,
} from "@primer/octicons-react";
import { Gamepad2, Sparkles, Trophy, Users } from "lucide-react";

import type {
  ExtendedRecompCatalogItem,
  ExtendedRecompCatalogQuery,
  ExtendedRecompOrigin,
  RecompCatalogCount,
  RecompFeatureId,
  RecompilationOs,
  RecompilationUpdateInfo,
  RecompLauncherLibraryScanItem,
} from "@types";
import {
  Button,
  Modal,
  RecompCatalogCard,
  TextField,
} from "@renderer/components";
import { useFormat, useLibrary, useToast } from "@renderer/hooks";
import { buildRecompilationPath } from "../recompilation/recompilations-api";

import "./recompilations.scss";

const PAGE_SIZE = 60;

type RecompSort = NonNullable<ExtendedRecompCatalogQuery["sortBy"]>;
const INITIAL_ORIGINS_COUNT = 12;

const CONSOLE_COLORS: Record<string, string> = {
  n64: "#e2453c",
  x360: "#5dc21e",
  xbox: "#2fa84f",
  xseries: "#107c10",
  xone: "#0b8f52",
  vita: "#5c8de6",
  pce: "#c25bd6",
  mobile: "#7dd3a8",
  ps1: "#9aa4b2",
  ps2: "#3d7dd8",
  ps3: "#7b8794",
  ps4: "#2f6fe0",
  gc: "#8a6cf0",
  wii: "#4fc3f7",
  wiiu: "#00a2c7",
  snes: "#b38cf2",
  gba: "#6c63ff",
  gb: "#9bbc0f",
  ds: "#aab4c2",
  dc: "#ff8a3d",
  saturn: "#4f7cff",
  psp: "#5b6b8c",
  switch: "#e60012",
  switch2: "#ff3b47",
  nes: "#c8102e",
  gbc: "#f2c12e",
  "3ds": "#d6262d",
  vb: "#c4121b",
  atari2600: "#d36b2c",
  ps5: "#e8edf3",
  genesis: "#1f6fd1",
  s32x: "#d4a017",
  gg: "#3b82c4",
  arcade: "#ff5fa2",
  cdi: "#2bb3a3",
  amiga: "#e5762b",
  pc: "#34f2e8",
  other: "#a7b3c4",
};

export default function Recompilations() {
  const { t } = useTranslation("recompilation");
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const urlSearch = searchParams.get("search") ?? "";
  const { numberFormatter } = useFormat();
  const { updateLibrary } = useLibrary();
  const { showSuccessToast, showWarningToast, showErrorToast } = useToast();

  const [items, setItems] = useState<ExtendedRecompCatalogItem[]>([]);
  const [origins, setOrigins] = useState<ExtendedRecompOrigin[]>([]);
  const [allCount, setAllCount] = useState(0);
  const [showAllOrigins, setShowAllOrigins] = useState(false);
  const [total, setTotal] = useState(0);
  const [isLoading, setIsLoading] = useState(true);
  const [isOffline, setIsOffline] = useState(false);

  const [search, setSearch] = useState(urlSearch);
  const [debouncedSearch, setDebouncedSearch] = useState(urlSearch);

  useEffect(() => {
    setSearch(urlSearch);
    setDebouncedSearch(urlSearch);
    setOffset(0);
  }, [urlSearch]);
  const [selectedOrigin, setSelectedOrigin] = useState<string>("all");
  const [selectedOs, setSelectedOs] = useState<RecompilationOs | "all">("all");
  const [handheldOnly, setHandheldOnly] = useState(false);
  const [installedOnly, setInstalledOnly] = useState(false);
  const [sortBy, setSortBy] = useState<RecompSort>("popular");
  const [selectedGenre, setSelectedGenre] = useState("all");
  const [selectedFeature, setSelectedFeature] = useState<
    RecompFeatureId | "all"
  >("all");
  const [achievementsOnly, setAchievementsOnly] = useState(false);
  const [multiplayerOnly, setMultiplayerOnly] = useState(false);
  const [updatesOnly, setUpdatesOnly] = useState(false);
  const [hideUpcoming, setHideUpcoming] = useState(false);
  const [genres, setGenres] = useState<RecompCatalogCount[]>([]);
  const [features, setFeatures] = useState<RecompCatalogCount[]>([]);
  const [newCount, setNewCount] = useState(0);
  const [offset, setOffset] = useState(0);

  const [isScanModalOpen, setIsScanModalOpen] = useState(false);
  const [isScanning, setIsScanning] = useState(false);
  const [isImporting, setIsImporting] = useState(false);
  const [scanResults, setScanResults] = useState<
    RecompLauncherLibraryScanItem[]
  >([]);
  const [selectedSlugs, setSelectedSlugs] = useState<Set<string>>(new Set());
  const [availableUpdates, setAvailableUpdates] = useState<
    RecompilationUpdateInfo[]
  >([]);

  const refreshInstalledUpdates = useCallback(() => {
    void window.electron
      .checkRecompilationUpdates()
      .then((updates) => setAvailableUpdates(updates))
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshInstalledUpdates();
  }, [refreshInstalledUpdates]);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedSearch(search);
      setOffset(0);
    }, 220);
    return () => clearTimeout(timer);
  }, [search]);

  const loadCatalog = useCallback(
    async (forceRefresh = false) => {
      setIsLoading(true);
      try {
        const response = await window.electron.queryExtendedRecompCatalog(
          {
            search: debouncedSearch,
            origin: selectedOrigin,
            os: selectedOs,
            handheldOnly,
            installedOnly,
            genre: selectedGenre,
            feature: selectedFeature === "all" ? null : selectedFeature,
            achievementsOnly,
            multiplayerOnly,
            updatesOnly,
            hideUpcoming,
            sortBy,
            limit: PAGE_SIZE,
            offset,
          },
          forceRefresh
        );
        setItems(response.items);
        setOrigins(response.origins);
        setGenres(response.genres);
        setFeatures(response.features);
        setNewCount(response.newCount);
        setAllCount(response.allCount);
        setTotal(response.total);
        setIsOffline(response.offline);
      } catch {
        showErrorToast(t("catalog_load_failed"));
      } finally {
        setIsLoading(false);
      }
    },
    [
      debouncedSearch,
      selectedOrigin,
      selectedOs,
      handheldOnly,
      installedOnly,
      selectedGenre,
      selectedFeature,
      achievementsOnly,
      multiplayerOnly,
      updatesOnly,
      hideUpcoming,
      sortBy,
      offset,
      showErrorToast,
      t,
    ]
  );

  useEffect(() => {
    void loadCatalog(false);
  }, [loadCatalog]);

  const handleScanFolder = async (customFolder?: string | null) => {
    setIsScanning(true);
    setIsScanModalOpen(true);
    try {
      const detected =
        await window.electron.scanRecompLauncherInstalls(customFolder);
      setScanResults(detected);
      setSelectedSlugs(
        new Set(
          detected
            .filter((entry) => !entry.alreadyInstalled)
            .map((entry) => entry.slug)
        )
      );
    } catch {
      showErrorToast(t("scan_failed"));
    } finally {
      setIsScanning(false);
    }
  };

  const handlePickCustomScanFolder = async () => {
    const picked = await window.electron.showOpenDialog({
      properties: ["openDirectory"],
    });
    const folder = picked.filePaths?.[0];
    if (folder) {
      await handleScanFolder(folder);
    }
  };

  const handleImportSelected = async () => {
    const candidates = scanResults.filter((entry) =>
      selectedSlugs.has(entry.slug)
    );
    if (candidates.length === 0) return;

    setIsImporting(true);
    let importedCount = 0;

    for (const candidate of candidates) {
      const result = await window.electron
        .adoptRecompilation({
          objectId: candidate.objectId,
          slug: candidate.slug,
          installDirectory: candidate.folderPath,
          executablePath: candidate.executablePath,
          version: candidate.version,
          name: candidate.name,
          iconUrl: candidate.iconUrl,
        })
        .catch(() => ({ ok: false }));

      if (result.ok) importedCount += 1;
    }

    setIsImporting(false);
    setIsScanModalOpen(false);
    updateLibrary();
    void loadCatalog(false);

    if (importedCount > 0) {
      showSuccessToast(t("scan_imported_count", { count: importedCount }));
    } else {
      showWarningToast(t("scan_none_imported"));
    }
  };

  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));
  const currentPage = Math.floor(offset / PAGE_SIZE) + 1;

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

  return (
    <section className="recompilations-catalog">
      <header className="recompilations-catalog__header">
        <div>
          <h1>{t("catalog_title")}</h1>
          <p className="recompilations-catalog__subtitle">
            {t("catalog_subtitle", {
              count: total,
            })}
            {isOffline ? ` · ${t("catalog_offline")}` : ""}
          </p>
        </div>

        <div className="recompilations-catalog__actions">
          {availableUpdates.length > 0 && (
            <Button
              theme="primary"
              onClick={() => {
                const first = availableUpdates[0];
                navigate(
                  `/recompilation/${encodeURIComponent(first.objectId)}/${encodeURIComponent(first.slug)}`
                );
              }}
            >
              <SyncIcon size={16} />
              {t("updates_available_count", {
                count: availableUpdates.length,
              })}
            </Button>
          )}
          <Button theme="outline" onClick={() => void handleScanFolder(null)}>
            <FileDirectoryIcon size={16} />
            {t("scan_recomplauncher")}
          </Button>
          <Button
            theme="outline"
            onClick={() => void loadCatalog(true)}
            disabled={isLoading}
          >
            <SyncIcon size={16} />
            {t("catalog_refresh")}
          </Button>
        </div>
      </header>

      <div className="recompilations-catalog__controls">
        <div className="recompilations-catalog__search">
          <SearchIcon size={16} />
          <TextField
            value={search}
            onChange={(event) => {
              const next = event.target.value;
              setSearch(next);
              setSearchParams(
                (prev) => {
                  const params = new URLSearchParams(prev);
                  if (next.trim()) params.set("search", next);
                  else params.delete("search");
                  return params;
                },
                { replace: true }
              );
            }}
            placeholder={t("catalog_search_placeholder")}
          />
        </div>

        <select
          className="recompilations-catalog__select"
          value={selectedOs}
          onChange={(event) => {
            setSelectedOs(event.target.value as RecompilationOs | "all");
            setOffset(0);
          }}
        >
          <option value="all">{t("filter_os_all")}</option>
          <option value="windows">Windows</option>
          <option value="linux">Linux</option>
          <option value="macos">macOS</option>
        </select>

        <select
          className="recompilations-catalog__select"
          value={sortBy}
          onChange={(event) => {
            setSortBy(event.target.value as RecompSort);
            setOffset(0);
          }}
        >
          <option value="popular">{t("sort_popular")}</option>
          <option value="stars">{t("sort_stars")}</option>
          <option value="recent">{t("sort_recent")}</option>
          <option value="added">{t("sort_added")}</option>
          <option value="name">{t("sort_name")}</option>
        </select>

        <button
          type="button"
          className={cn("recompilations-catalog__chip", {
            "recompilations-catalog__chip--active": handheldOnly,
          })}
          onClick={() => {
            setHandheldOnly((prev) => !prev);
            setOffset(0);
          }}
        >
          <Gamepad2 size={14} />
          {t("filter_handheld")}
        </button>

        <button
          type="button"
          className={cn("recompilations-catalog__chip", {
            "recompilations-catalog__chip--active": installedOnly,
          })}
          onClick={() => {
            setInstalledOnly((prev) => !prev);
            setOffset(0);
          }}
        >
          <CheckCircleFillIcon size={14} />
          {t("filter_installed")}
        </button>
      </div>

      <div className="recompilations-catalog__controls">
        <select
          className="recompilations-catalog__select"
          value={selectedGenre}
          onChange={(event) => {
            setSelectedGenre(event.target.value);
            setOffset(0);
          }}
        >
          <option value="all">{t("filter_genre_all")}</option>
          {genres.map((genre) => (
            <option key={genre.id} value={genre.id}>
              {t(`genre_${genre.id}`, { defaultValue: genre.id })} (
              {numberFormatter.format(genre.count)})
            </option>
          ))}
        </select>

        <select
          className="recompilations-catalog__select"
          value={selectedFeature}
          onChange={(event) => {
            setSelectedFeature(event.target.value as RecompFeatureId | "all");
            setOffset(0);
          }}
        >
          <option value="all">{t("filter_feature_all")}</option>
          {features.map((feature) => (
            <option key={feature.id} value={feature.id}>
              {t(`feature_${feature.id}`)} (
              {numberFormatter.format(feature.count)})
            </option>
          ))}
        </select>

        {newCount > 0 && (
          <button
            type="button"
            className={cn("recompilations-catalog__chip", {
              "recompilations-catalog__chip--active": sortBy === "added",
            })}
            onClick={() => {
              setSortBy((prev) => (prev === "added" ? "popular" : "added"));
              setOffset(0);
            }}
          >
            <Sparkles size={14} />
            {t("filter_new")}
            <span className="recompilations-catalog__chip-count">
              {numberFormatter.format(newCount)}
            </span>
          </button>
        )}

        {(
          [
            [
              achievementsOnly,
              setAchievementsOnly,
              "filter_achievements",
              <Trophy key="i" size={14} />,
            ],
            [
              multiplayerOnly,
              setMultiplayerOnly,
              "filter_multiplayer",
              <Users key="i" size={14} />,
            ],
            [
              updatesOnly,
              setUpdatesOnly,
              "filter_updates",
              <SyncIcon key="i" size={14} />,
            ],
            [hideUpcoming, setHideUpcoming, "filter_hide_upcoming", null],
          ] as const
        ).map(([active, setActive, label, icon]) => (
          <button
            key={label}
            type="button"
            className={cn("recompilations-catalog__chip", {
              "recompilations-catalog__chip--active": active,
            })}
            onClick={() => {
              setActive((prev) => !prev);
              setOffset(0);
            }}
          >
            {icon}
            {t(label)}
          </button>
        ))}
      </div>

      {origins.length > 0 && (
        <div className="recompilations-catalog__origins">
          <button
            type="button"
            className={cn("recompilations-catalog__chip", {
              "recompilations-catalog__chip--active": selectedOrigin === "all",
            })}
            onClick={() => {
              setSelectedOrigin("all");
              setOffset(0);
            }}
          >
            <span>{t("filter_origin_all")}</span>
            <span className="recompilations-catalog__chip-count">
              {numberFormatter.format(allCount)}
            </span>
          </button>
          {visibleOrigins.map((origin) => (
            <button
              key={origin.id}
              type="button"
              className={cn("recompilations-catalog__chip", {
                "recompilations-catalog__chip--active":
                  selectedOrigin === origin.id,
              })}
              onClick={() => {
                setSelectedOrigin(origin.id);
                setOffset(0);
              }}
            >
              <span
                className="recompilations-catalog__chip-dot"
                style={{
                  backgroundColor: CONSOLE_COLORS[origin.id] ?? "#a7b3c4",
                }}
              />
              <span>{origin.name}</span>
              <span className="recompilations-catalog__chip-count">
                {numberFormatter.format(origin.count)}
              </span>
            </button>
          ))}
          {origins.length > INITIAL_ORIGINS_COUNT && (
            <button
              type="button"
              className="recompilations-catalog__chip recompilations-catalog__chip--toggle"
              onClick={() => setShowAllOrigins((prev) => !prev)}
            >
              {showAllOrigins
                ? t("fewer_consoles")
                : t("more_consoles", {
                    count: origins.length - INITIAL_ORIGINS_COUNT,
                  })}
            </button>
          )}
        </div>
      )}

      {isLoading ? (
        <div className="recompilations-catalog__empty">
          <SyncIcon size={20} />
          <span>{t("catalog_loading")}</span>
        </div>
      ) : items.length === 0 ? (
        <div className="recompilations-catalog__empty">
          <span>{t("catalog_empty")}</span>
        </div>
      ) : (
        <div className="recompilations-catalog__grid">
          {items.map((item) => (
            <RecompCatalogCard
              key={item.slug}
              item={item}
              onClick={() =>
                navigate(buildRecompilationPath(item.objectId, item.slug))
              }
            />
          ))}
        </div>
      )}

      {total > PAGE_SIZE && (
        <footer className="recompilations-catalog__pagination">
          <Button
            theme="outline"
            disabled={offset === 0 || isLoading}
            onClick={() => setOffset((prev) => Math.max(0, prev - PAGE_SIZE))}
          >
            {t("pagination_prev")}
          </Button>
          <span>
            {currentPage} / {totalPages}
          </span>
          <Button
            theme="outline"
            disabled={offset + PAGE_SIZE >= total || isLoading}
            onClick={() => setOffset((prev) => prev + PAGE_SIZE)}
          >
            {t("pagination_next")}
          </Button>
        </footer>
      )}

      <Modal
        visible={isScanModalOpen}
        title={t("scan_modal_title")}
        description={t("scan_modal_description")}
        onClose={() => setIsScanModalOpen(false)}
      >
        <div className="recompilations-catalog__scan-modal">
          <div className="recompilations-catalog__scan-actions">
            <Button
              theme="outline"
              onClick={() => void handlePickCustomScanFolder()}
              disabled={isScanning || isImporting}
            >
              <FileDirectoryIcon size={16} />
              {t("scan_pick_folder")}
            </Button>
          </div>

          {isScanning ? (
            <p className="recompilations-catalog__scan-empty">
              {t("scan_scanning")}
            </p>
          ) : scanResults.length === 0 ? (
            <p className="recompilations-catalog__scan-empty">
              {t("scan_none_found")}
            </p>
          ) : (
            <ul className="recompilations-catalog__scan-list">
              {scanResults.map((entry) => {
                const checked = selectedSlugs.has(entry.slug);
                return (
                  <li key={entry.folderPath}>
                    <label>
                      <input
                        type="checkbox"
                        checked={checked}
                        disabled={isImporting}
                        onChange={(event) => {
                          setSelectedSlugs((prev) => {
                            const next = new Set(prev);
                            if (event.target.checked) next.add(entry.slug);
                            else next.delete(entry.slug);
                            return next;
                          });
                        }}
                      />
                      <div>
                        <strong>{entry.name}</strong>
                        <small>{entry.folderPath}</small>
                      </div>
                      {entry.alreadyInstalled && (
                        <span className="recompilations-catalog__badge">
                          {t("badge_installed")}
                        </span>
                      )}
                    </label>
                  </li>
                );
              })}
            </ul>
          )}

          <div className="recompilations-catalog__scan-footer">
            <Button
              theme="outline"
              onClick={() => setIsScanModalOpen(false)}
              disabled={isImporting}
            >
              {t("cancel")}
            </Button>
            <Button
              onClick={() => void handleImportSelected()}
              disabled={isScanning || isImporting || selectedSlugs.size === 0}
            >
              {t("scan_import_selected", { count: selectedSlugs.size })}
            </Button>
          </div>
        </div>
      </Modal>
    </section>
  );
}
