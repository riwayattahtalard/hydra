import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { orderBy } from "lodash-es";
import { useNavigate } from "react-router-dom";
import cn from "classnames";
import {
  ArrowRightIcon,
  CpuIcon,
  DeviceDesktopIcon,
} from "@primer/octicons-react";
import Skeleton, { SkeletonTheme } from "react-loading-skeleton";

import {
  Button,
  CatalogueShowcaseCard,
  Hero,
  RecompCatalogCard,
} from "@renderer/components";
import { useFeature } from "@renderer/hooks";
import { useLaunchboxFilters } from "@renderer/hooks/use-launchbox-filters";
import { ClassicsIcon } from "@renderer/pages/library/category-filter";
import { levelDBService } from "@renderer/services/leveldb.service";
import type {
  CatalogueSearchResult,
  DownloadSource,
  ExtendedRecompCatalogItem,
  ShopAssets,
  Steam250Game,
} from "@types";

import flameIconStatic from "@renderer/assets/icons/flame-static.png";
import flameIconAnimated from "@renderer/assets/icons/flame-animated.gif";
import starsIconAnimated from "@renderer/assets/icons/stars-animated.gif";

import { buildGameDetailsPath, ensureArray } from "@renderer/helpers";
import { buildRecompilationPath } from "../recompilation/recompilations-api";
import { CatalogueCategory } from "@shared";
import "./home.scss";

type RecompSortMode = "popular" | "stars" | "recent";
type EmulationBrandFilter = "all" | "sony" | "nintendo" | "xbox";

const SECTION_LIMIT = 8;

const matchBrandPlatform = (
  platformName: string,
  brand: Exclude<EmulationBrandFilter, "all">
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

export default function Home() {
  const { t } = useTranslation("home");
  const navigate = useNavigate();
  const { isFeatureEnabled, Feature } = useFeature();
  const isRecompilationsEnabled = isFeatureEnabled(Feature.Recompilations);
  const launchboxFilters = useLaunchboxFilters(true);

  const [animateFlame, setAnimateFlame] = useState(false);
  const [isLoadingPc, setIsLoadingPc] = useState(true);
  const [isLoadingRecomps, setIsLoadingRecomps] = useState(true);
  const [isLoadingEmulation, setIsLoadingEmulation] = useState(true);
  const [randomGame, setRandomGame] = useState<Steam250Game | null>(null);

  const [recompSort, setRecompSort] = useState<RecompSortMode>("popular");
  const [recompItems, setRecompItems] = useState<ExtendedRecompCatalogItem[]>(
    []
  );
  const [recompTotal, setRecompTotal] = useState(0);

  const [emulationBrand, setEmulationBrand] =
    useState<EmulationBrandFilter>("all");
  const [emulationItems, setEmulationItems] = useState<CatalogueSearchResult[]>(
    []
  );
  const [emulationTotal, setEmulationTotal] = useState(0);

  const [currentCatalogueCategory, setCurrentCatalogueCategory] = useState(
    CatalogueCategory.Hot
  );

  const [catalogue, setCatalogue] = useState<
    Record<CatalogueCategory, ShopAssets[]>
  >({
    [CatalogueCategory.Hot]: [],
    [CatalogueCategory.Weekly]: [],
    [CatalogueCategory.Achievements]: [],
  });

  const getCatalogue = useCallback(async (category: CatalogueCategory) => {
    try {
      setCurrentCatalogueCategory(category);
      setIsLoadingPc(true);

      const sources = (await levelDBService.values(
        "downloadSources"
      )) as DownloadSource[];
      const downloadSources = orderBy(sources, "createdAt", "desc");

      const params = {
        take: SECTION_LIMIT,
        skip: 0,
        downloadSourceIds: downloadSources.map((source) => source.id),
      };

      const response = await window.electron.hydraApi.get<ShopAssets[]>(
        `/catalogue/${category}`,
        {
          params,
          needsAuth: false,
        }
      );

      setCatalogue((prev) => ({
        ...prev,
        [category]: ensureArray<ShopAssets>(response, `/catalogue/${category}`),
      }));
    } catch {
      setCatalogue((prev) => ({ ...prev, [category]: prev[category] ?? [] }));
    } finally {
      setIsLoadingPc(false);
    }
  }, []);

  const loadRecompSection = useCallback(async (sortBy: RecompSortMode) => {
    setIsLoadingRecomps(true);
    try {
      const response = await window.electron.queryExtendedRecompCatalog(
        {
          sortBy,
          os: "all",
          limit: SECTION_LIMIT,
          offset: 0,
        },
        false
      );
      setRecompItems(response.items);
      setRecompTotal(response.total);
    } catch {
      setRecompItems([]);
    } finally {
      setIsLoadingRecomps(false);
    }
  }, []);

  const emulationPlatformKeys = useMemo(() => {
    if (emulationBrand === "all") return [];
    return launchboxFilters.platforms
      .filter((platform) => matchBrandPlatform(platform.name, emulationBrand))
      .map((platform) => platform.key);
  }, [emulationBrand, launchboxFilters.platforms]);

  const loadEmulationSection = useCallback(async (platforms: string[]) => {
    setIsLoadingEmulation(true);
    try {
      const sources = (await levelDBService.values(
        "downloadSources"
      )) as DownloadSource[];
      const response = await window.electron.hydraApi.post<{
        edges: CatalogueSearchResult[];
        count: number;
      }>("/catalogue/search", {
        data: {
          title: "",
          sortBy: "popularity",
          sortOrder: "desc",
          shops: ["launchbox"],
          platforms,
          genres: [],
          tags: [],
          developers: [],
          publishers: [],
          downloadSourceFingerprints: [],
          protondbSupportBadges: [],
          deckCompatibility: [],
          take: SECTION_LIMIT,
          skip: 0,
          downloadSourceIds: sources.map((source) => source.id),
        },
        needsAuth: false,
      });
      setEmulationItems(response.edges ?? []);
      setEmulationTotal(response.count ?? 0);
    } catch {
      setEmulationItems([]);
    } finally {
      setIsLoadingEmulation(false);
    }
  }, []);

  useEffect(() => {
    void getCatalogue(CatalogueCategory.Hot);
    window.electron.getRandomGame().then((game) => {
      if (game) setRandomGame(game);
    });
  }, [getCatalogue]);

  useEffect(() => {
    void loadRecompSection(recompSort);
  }, [loadRecompSection, recompSort]);

  useEffect(() => {
    void loadEmulationSection(emulationPlatformKeys);
  }, [loadEmulationSection, emulationPlatformKeys]);

  const handleRandomizerClick = () => {
    if (randomGame) {
      navigate(
        buildGameDetailsPath(
          { ...randomGame, shop: "steam" },
          {
            fromRandomizer: "1",
          }
        )
      );
    }
  };

  const categories = Object.values(CatalogueCategory);

  return (
    <SkeletonTheme baseColor="#0f1829" highlightColor="#1b2842">
      <section className="home__content">
        <header className="home__discover-bar">
          <div>
            <h1>{t("discover_title")}</h1>
            <p className="home__discover-subtitle">{t("discover_subtitle")}</p>
          </div>

          <div className="home__discover-actions">
            <Button theme="outline" onClick={() => navigate("/emulation")}>
              <ClassicsIcon size={15} />
              {t("sidebar:emulation")}
            </Button>
            <Button
              onClick={handleRandomizerClick}
              theme="outline"
              disabled={!randomGame}
            >
              <div className="home__icon-wrapper">
                <img
                  src={starsIconAnimated}
                  alt=""
                  className="home__stars-icon"
                />
              </div>
              {t("surprise_me")}
            </Button>
          </div>
        </header>

        <Hero />

        {/* Section 1: Native PC Recompilations */}
        <section className="home__section">
          <div className="home__section-header">
            <div className="home__section-heading">
              <div className="home__section-title">
                <CpuIcon size={20} className="home__section-icon" />
                <h2>{t("section_recomps_title")}</h2>
              </div>
              <p className="home__section-subtitle">
                {t("section_recomps_subtitle")}
              </p>
            </div>

            <div className="home__section-controls">
              <div className="home__pill-tabs">
                {(
                  [
                    ["popular", t("recomps_popular")],
                    ["stars", t("recomps_stars")],
                    ["recent", t("recomps_recent")],
                  ] as const
                ).map(([sortKey, label]) => (
                  <button
                    key={sortKey}
                    type="button"
                    className={cn("home__pill", {
                      "home__pill--active": recompSort === sortKey,
                    })}
                    onClick={() => setRecompSort(sortKey)}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <Button
                theme="outline"
                size="small"
                onClick={() => navigate("/recompilations")}
              >
                {t("see_all")}
                {recompTotal > 0 ? ` (${recompTotal})` : ""}
                <ArrowRightIcon size={14} />
              </Button>
            </div>
          </div>

          <div className="home__showcase-grid">
            {isLoadingRecomps
              ? Array.from({ length: SECTION_LIMIT }).map((_, index) => (
                  <Skeleton key={index} className="home__card-skeleton" />
                ))
              : recompItems.map((item) => (
                  <RecompCatalogCard
                    key={item.slug}
                    item={item}
                    onClick={() =>
                      navigate(buildRecompilationPath(item.objectId, item.slug))
                    }
                  />
                ))}
          </div>
        </section>

        {/* Section 2: PC Games */}
        <section className="home__section">
          <div className="home__section-header">
            <div className="home__section-heading">
              <div className="home__section-title">
                <DeviceDesktopIcon size={20} className="home__section-icon" />
                <h2>{t("section_pc_title")}</h2>
              </div>
              <p className="home__section-subtitle">
                {t("section_pc_subtitle")}
              </p>
            </div>

            <div className="home__section-controls">
              <div className="home__pill-tabs">
                {categories.map((category) => (
                  <button
                    key={category}
                    type="button"
                    className={cn("home__pill", {
                      "home__pill--active":
                        category === currentCatalogueCategory,
                    })}
                    onClick={() => {
                      if (category !== currentCatalogueCategory) {
                        void getCatalogue(category);
                      }
                    }}
                    onMouseEnter={() => {
                      if (category === CatalogueCategory.Hot) {
                        setAnimateFlame(true);
                      }
                    }}
                    onMouseLeave={() => {
                      if (category === CatalogueCategory.Hot) {
                        setAnimateFlame(false);
                      }
                    }}
                  >
                    {category === CatalogueCategory.Hot && (
                      <span className="home__icon-wrapper">
                        <img
                          src={flameIconStatic}
                          alt=""
                          className="home__flame-icon"
                          style={{ display: animateFlame ? "none" : "block" }}
                        />
                        <img
                          src={flameIconAnimated}
                          alt=""
                          className="home__flame-icon"
                          style={{ display: animateFlame ? "block" : "none" }}
                        />
                      </span>
                    )}
                    {t(category)}
                  </button>
                ))}
              </div>

              <Button
                theme="outline"
                size="small"
                onClick={() => navigate("/catalogue")}
              >
                {t("see_all")}
                <ArrowRightIcon size={14} />
              </Button>
            </div>
          </div>

          <div className="home__showcase-grid">
            {isLoadingPc
              ? Array.from({ length: SECTION_LIMIT }).map((_, index) => (
                  <Skeleton key={index} className="home__card-skeleton" />
                ))
              : catalogue[currentCatalogueCategory]
                  .slice(0, SECTION_LIMIT)
                  .map((result) => (
                    <CatalogueShowcaseCard
                      key={result.objectId}
                      game={result}
                      fallbackBadge={t("pc_catalog:pc_badge")}
                    />
                  ))}
          </div>
        </section>

        {/* Section 3: Console Emulation */}
        <section className="home__section">
          <div className="home__section-header">
            <div className="home__section-heading">
              <div className="home__section-title">
                <ClassicsIcon size={20} />
                <h2>{t("section_emulation_title")}</h2>
              </div>
              <p className="home__section-subtitle">
                {t("section_emulation_subtitle")}
              </p>
            </div>

            <div className="home__section-controls">
              <div className="home__pill-tabs">
                {(
                  [
                    ["all", t("emulation_all")],
                    ["sony", "PlayStation"],
                    ["nintendo", "Nintendo"],
                    ["xbox", "Xbox"],
                  ] as const
                ).map(([brandKey, label]) => (
                  <button
                    key={brandKey}
                    type="button"
                    className={cn("home__pill", {
                      "home__pill--active": emulationBrand === brandKey,
                    })}
                    onClick={() => setEmulationBrand(brandKey)}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <Button
                theme="outline"
                size="small"
                onClick={() => navigate("/emulation")}
              >
                {t("see_all")}
                {emulationTotal > 0 ? ` (${emulationTotal})` : ""}
                <ArrowRightIcon size={14} />
              </Button>
            </div>
          </div>

          <div className="home__showcase-grid">
            {isLoadingEmulation
              ? Array.from({ length: SECTION_LIMIT }).map((_, index) => (
                  <Skeleton key={index} className="home__card-skeleton" />
                ))
              : emulationItems.map((game) => (
                  <CatalogueShowcaseCard
                    key={game.id}
                    game={game}
                    containCover
                    showPlatformBadge
                    showRecompilationBadge={isRecompilationsEnabled}
                  />
                ))}
          </div>
        </section>
      </section>
    </SkeletonTheme>
  );
}
