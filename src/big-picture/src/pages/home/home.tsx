import {
  CpuIcon,
  GameControllerIcon,
  SquaresFourIcon,
} from "@phosphor-icons/react";
import type {
  ExtendedRecompCatalogItem,
  LibraryGame,
  ShopAssets,
} from "@types";
import { findLibraryGamePresentation } from "@shared";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { MouseEventHandler } from "react";
import { useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { logger } from "@renderer/logger";

import { HomePageHero } from "./hero";
import { useFeaturedGame } from "./hero/use-featured-game";
import { type HomeChallengeGame } from "./home-data";
import { useHotGames } from "./use-hot-games";
import { useHomeChallengeGridNavigation } from "./use-home-challenge-grid-navigation";
import { useHardPlatinums } from "./use-hard-platinums";
import { useWeeklyGames } from "./use-weekly-games";
import {
  getHomeChallengeGameItemId,
  getHomeTrendingGameItemId,
  getHomeWeeklyGameItemId,
  HOME_HARD_PLATINUMS_GRID_REGION_ID,
  HOME_HERO_ACTIONS_REGION_ID,
  HOME_PAGE_REGION_ID,
  HOME_QUICK_HUBS_REGION_ID,
  HOME_RECOMPS_ROW_REGION_ID,
  HOME_TRENDING_GAMES_CAROUSEL_REGION_ID,
  HOME_WEEKLY_GAMES_CAROUSEL_REGION_ID,
} from "./navigation";
import { HorizontalFocusGroup } from "../../components";
import {
  buildLibraryToastOptions,
  getBigPictureGameAchievementsPath,
  getBigPictureGameDetailsPath,
  getGameLandscapeImageSource,
  getItemFocusTarget,
} from "../../helpers";
import {
  BIG_PICTURE_HEADER_REGION_ID,
  BIG_PICTURE_SIDEBAR_ITEM_IDS,
} from "../../layout";
import {
  ChallengeGameCard,
  ContextMenu,
  FocusCarousel,
  FocusItem,
  GridFocusGroup,
  VerticalFocusGroup,
} from "../../components";
import { ConfirmationModal, DownloadGameModal } from "../../components/modals";
import {
  buildCatalogGameContextMenuItems,
  buildLibraryGameContextMenuItems,
  LibraryGameSettingsModal,
  useLibraryFavorite,
  useLibraryLaunchGame,
  useLibraryPendingAction,
} from "../../components/pages/library";
import { IS_DESKTOP } from "../../constants";
import {
  useBigPictureToast,
  useGameCollections,
  useLibrary,
  useNavigation,
} from "../../hooks";
import type { FocusOverrideTarget, FocusOverrides } from "../../services";

import "../recompilations/recomp-card.scss";
import "./page.scss";

const HOME_SECTION_ORDER = [
  "hero",
  "hubs",
  "recomps",
  "weekly",
  "trending",
  "challenge",
] as const;

type HomeSectionId = (typeof HOME_SECTION_ORDER)[number];
type DownloadModalGame = Pick<
  ShopAssets,
  "objectId" | "shop" | "title" | "libraryHeroImageUrl"
> & {
  downloadSources?: string[];
};

const DEFAULT_MENU_POSITION = { x: 0, y: 0 };

interface HomeCatalogMenuState {
  catalogGame: ShopAssets | null;
  visible: boolean;
  position: { x: number; y: number };
  restoreFocusId: string | null;
}

export default function Home() {
  const navigate = useNavigate();
  const { setFocus } = useNavigation();
  const { showSuccessToast } = useBigPictureToast();
  const { t } = useTranslation("big_picture");
  const { library, updateLibrary } = useLibrary();
  const { loadCollections } = useGameCollections();
  const [recompItems, setRecompItems] = useState<ExtendedRecompCatalogItem[]>(
    []
  );

  useEffect(() => {
    if (!IS_DESKTOP) return;
    globalThis.window.electron
      .queryExtendedRecompCatalog(
        { sortBy: "popular", os: "all", limit: 8, offset: 0 },
        false
      )
      .then((res) => setRecompItems(res.items))
      .catch(() => {});
  }, []);

  const refreshLibraryData = useCallback(async () => {
    await Promise.all([updateLibrary(), loadCollections()]);
    globalThis.window.dispatchEvent(new Event("library-update"));
  }, [loadCollections, updateLibrary]);

  const { favoriteLoadingGameId, toggleFavorite } =
    useLibraryFavorite(updateLibrary);

  const [downloadModalGame, setDownloadModalGame] =
    useState<DownloadModalGame | null>(null);
  const [settingsModalGame, setSettingsModalGame] =
    useState<LibraryGame | null>(null);
  const [menuState, setMenuState] = useState<HomeCatalogMenuState>({
    catalogGame: null,
    visible: false,
    position: DEFAULT_MENU_POSITION,
    restoreFocusId: null,
  });
  const downloadModalRestoreFocusIdRef = useRef<string | null>(null);
  const settingsModalRestoreFocusIdRef = useRef<string | null>(null);

  const handleCloseDownloadModal = useCallback(() => {
    const restoreFocusId = downloadModalRestoreFocusIdRef.current;

    downloadModalRestoreFocusIdRef.current = null;
    setDownloadModalGame(null);

    if (!restoreFocusId) return;

    globalThis.window.requestAnimationFrame(() => {
      setFocus(restoreFocusId);
    });
  }, [setFocus]);

  const handleOpenGameSettingsFromMenu = useCallback(
    (game: LibraryGame) => {
      settingsModalRestoreFocusIdRef.current = menuState.restoreFocusId;
      setSettingsModalGame(game);
    },
    [menuState.restoreFocusId]
  );

  const handleCloseGameSettingsModal = useCallback(() => {
    const restoreFocusId = settingsModalRestoreFocusIdRef.current;

    settingsModalRestoreFocusIdRef.current = null;
    setSettingsModalGame(null);

    if (!restoreFocusId) return;

    globalThis.window.requestAnimationFrame(() => {
      setFocus(restoreFocusId);
    });
  }, [setFocus]);

  const {
    pendingAction,
    isSubmittingAction,
    requestRemoveFiles: handleRequestRemoveFilesFromMenu,
    requestRemoveFromLibrary: handleRequestRemoveFromLibraryFromMenu,
    closePendingAction,
    confirmPendingAction,
    sourceArchiveOption,
  } = useLibraryPendingAction({
    getRestoreFocusId: useCallback(
      () => menuState.restoreFocusId,
      [menuState.restoreFocusId]
    ),
    onDataRefresh: refreshLibraryData,
    setFocus,
    showSuccessToast,
    buildToastOptions: buildLibraryToastOptions,
  });

  const [addingCatalogKey, setAddingCatalogKey] = useState<string | null>(null);

  const openDownloadModalFromContextMenu = useCallback(
    (game: DownloadModalGame) => {
      const restoreFocusId = menuState.restoreFocusId;
      downloadModalRestoreFocusIdRef.current = restoreFocusId;

      globalThis.window.requestAnimationFrame(() => {
        setDownloadModalGame(game);
      });
    },
    [menuState.restoreFocusId]
  );

  const handleLaunchFromMenu = useLibraryLaunchGame(
    useCallback(
      (game: LibraryGame) => {
        openDownloadModalFromContextMenu(game);
      },
      [openDownloadModalFromContextMenu]
    )
  );

  const closeCatalogMenu = useCallback(() => {
    setMenuState((current) => ({
      ...current,
      visible: false,
    }));
  }, []);

  const openCatalogMenu = useCallback(
    (
      catalogGame: ShopAssets,
      position: { x: number; y: number },
      restoreFocusId: string
    ) => {
      setMenuState({
        catalogGame,
        visible: true,
        position,
        restoreFocusId,
      });
    },
    []
  );

  const handleAddCatalogGameToLibrary = useCallback(async () => {
    const target = menuState.catalogGame;

    if (!target || !IS_DESKTOP || target.shop === "custom") return;

    const key = `${target.shop}:${target.objectId}`;
    setAddingCatalogKey(key);

    try {
      await globalThis.window.electron.addGameToLibrary(
        target.shop,
        target.objectId,
        target.title
      );
      await refreshLibraryData();

      const { title, ...toastOptions } = await buildLibraryToastOptions(
        target,
        "added"
      );
      showSuccessToast(title, toastOptions);
    } finally {
      setAddingCatalogKey(null);
    }
  }, [menuState.catalogGame, refreshLibraryData, showSuccessToast]);

  const handleOpenCatalogDownloadOptions = useCallback(() => {
    const target = menuState.catalogGame;

    if (!target) return;

    openDownloadModalFromContextMenu(target);
  }, [menuState.catalogGame, openDownloadModalFromContextMenu]);

  const handleCatalogViewAchievementsFromMenu = useCallback(() => {
    const target = menuState.catalogGame;

    if (!target) return;

    navigate(getBigPictureGameAchievementsPath(target));
  }, [menuState.catalogGame, navigate]);

  const handleCatalogShareFromMenu = useCallback(async () => {
    const target = menuState.catalogGame;

    if (!target) return;

    const electron = globalThis.window.electron as {
      openExternal?: (src: string) => Promise<void>;
    };

    if (
      target.shop === "steam" &&
      typeof electron.openExternal === "function"
    ) {
      await electron.openExternal(
        `https://store.steampowered.com/app/${target.objectId}/`
      );

      return;
    }

    logger.log("Big Picture catalog context menu share", {
      objectId: target.objectId,
      shop: target.shop,
    });
  }, [menuState.catalogGame]);

  const libraryGameForOpenMenu = useMemo(() => {
    const target = menuState.catalogGame;

    if (!target) return undefined;

    return findLibraryGamePresentation(library, target);
  }, [library, menuState.catalogGame]);

  const menuItems = useMemo(() => {
    if (!menuState.visible || !menuState.catalogGame) return [];

    const target = menuState.catalogGame;

    if (libraryGameForOpenMenu) {
      const game = libraryGameForOpenMenu;

      return buildLibraryGameContextMenuItems(
        game,
        {
          onLaunchOrDownload: handleLaunchFromMenu,
          onToggleFavorite: toggleFavorite,
          onViewAchievements: handleCatalogViewAchievementsFromMenu,
          onOptions: handleOpenGameSettingsFromMenu,
          onUninstall: handleRequestRemoveFilesFromMenu,
          onRemoveFromLibrary: handleRequestRemoveFromLibraryFromMenu,
        },
        favoriteLoadingGameId === game.id,
        t
      );
    }

    const catalogKey = `${target.shop}:${target.objectId}`;
    const canAddToLibrary = IS_DESKTOP && target.shop !== "custom";

    return buildCatalogGameContextMenuItems(target, {
      canAddToLibrary,
      isAddingToLibrary: addingCatalogKey === catalogKey,
      onOpenDownloadOptions: handleOpenCatalogDownloadOptions,
      onAddToLibrary: handleAddCatalogGameToLibrary,
      onShare: handleCatalogShareFromMenu,
      onViewAchievements: handleCatalogViewAchievementsFromMenu,
    });
  }, [
    addingCatalogKey,
    favoriteLoadingGameId,
    t,
    handleAddCatalogGameToLibrary,
    handleOpenCatalogDownloadOptions,
    handleCatalogShareFromMenu,
    handleCatalogViewAchievementsFromMenu,
    handleLaunchFromMenu,
    handleOpenGameSettingsFromMenu,
    handleRequestRemoveFilesFromMenu,
    handleRequestRemoveFromLibraryFromMenu,
    libraryGameForOpenMenu,
    menuState.catalogGame,
    menuState.visible,
    toggleFavorite,
  ]);

  const { featuredGame } = useFeaturedGame();
  const hardPlatinums = useHardPlatinums();
  const hotGames = useHotGames();
  const weeklyGames = useWeeklyGames();

  useEffect(() => {
    void updateLibrary();
  }, [updateLibrary]);

  const hasHero = featuredGame != null;
  const hasHubs = true;
  const hasRecomps = recompItems.length > 0;
  const hasWeekly = weeklyGames.length > 0;
  const hasTrending = hotGames.length > 0;
  const hasChallenge = hardPlatinums.length > 0;

  const homeSectionRegionIdById: Record<
    Exclude<HomeSectionId, "hero">,
    string
  > = {
    hubs: HOME_QUICK_HUBS_REGION_ID,
    recomps: HOME_RECOMPS_ROW_REGION_ID,
    weekly: HOME_WEEKLY_GAMES_CAROUSEL_REGION_ID,
    trending: HOME_TRENDING_GAMES_CAROUSEL_REGION_ID,
    challenge: HOME_HARD_PLATINUMS_GRID_REGION_ID,
  };

  const availableSections = HOME_SECTION_ORDER.filter((sectionId) => {
    switch (sectionId) {
      case "hero":
        return hasHero;
      case "hubs":
        return hasHubs;
      case "recomps":
        return hasRecomps;
      case "weekly":
        return hasWeekly;
      case "trending":
        return hasTrending;
      case "challenge":
        return hasChallenge;
    }
  });

  const getRegionTarget = (
    sectionId: Exclude<HomeSectionId, "hero"> | undefined,
    entryDirection: "right" | "down" = "right"
  ): FocusOverrideTarget | undefined => {
    if (!sectionId) return undefined;

    return {
      type: "region",
      regionId: homeSectionRegionIdById[sectionId],
      entryDirection,
    };
  };

  const getFirstContentRegionBelowHero = () => {
    const nextSectionId = availableSections.find((sectionId) => {
      return sectionId !== "hero";
    });

    return getRegionTarget(nextSectionId);
  };

  const getNextRegionBelow = (sectionId: Exclude<HomeSectionId, "hero">) => {
    const currentIndex = availableSections.indexOf(sectionId);

    if (currentIndex === -1) return undefined;

    const nextSectionId = availableSections[currentIndex + 1];

    if (!nextSectionId || nextSectionId === "hero") return undefined;

    return getRegionTarget(nextSectionId);
  };

  const getPreviousRegionAbove = (
    sectionId: Exclude<HomeSectionId, "hero">
  ): { type: "region"; regionId: string; entryDirection: "right" } => {
    const currentIndex = availableSections.indexOf(sectionId);
    const previousSectionId =
      currentIndex > 0 ? availableSections[currentIndex - 1] : "hero";

    if (previousSectionId === "hero") {
      return {
        type: "region",
        regionId: HOME_HERO_ACTIONS_REGION_ID,
        entryDirection: "right",
      };
    }

    return getRegionTarget(previousSectionId) as {
      type: "region";
      regionId: string;
      entryDirection: "right";
    };
  };

  const heroDownNavigationTarget = getFirstContentRegionBelowHero();
  const heroUpNavigationTarget: FocusOverrideTarget = {
    type: "region",
    regionId: BIG_PICTURE_HEADER_REGION_ID,
    entryDirection: "down",
  };

  const getWeeklyGameNavigationOverrides = (
    _game: (typeof weeklyGames)[number],
    index: number,
    games: typeof weeklyGames
  ): FocusOverrides => ({
    ...(index === 0
      ? {
          left: getItemFocusTarget(BIG_PICTURE_SIDEBAR_ITEM_IDS.home),
        }
      : {}),
    ...(index === games.length - 1
      ? {
          right: {
            type: "block",
          },
        }
      : {}),
    up: getPreviousRegionAbove("weekly"),
    ...(getNextRegionBelow("weekly")
      ? {
          down: getNextRegionBelow("weekly"),
        }
      : {}),
  });

  const getHotGameNavigationOverrides = (
    _game: (typeof hotGames)[number],
    index: number,
    games: typeof hotGames
  ): FocusOverrides => ({
    ...(index === 0
      ? {
          left: getItemFocusTarget(BIG_PICTURE_SIDEBAR_ITEM_IDS.home),
        }
      : {}),
    ...(index === games.length - 1
      ? {
          right: {
            type: "block",
          },
        }
      : {}),
    up: {
      ...getPreviousRegionAbove("trending"),
    },
    ...(getNextRegionBelow("trending")
      ? {
          down: getNextRegionBelow("trending"),
        }
      : {}),
  });

  const challengeGridUpRegionId = getPreviousRegionAbove("challenge").regionId;
  const challengeNavigationOverridesByItemId = useHomeChallengeGridNavigation(
    hardPlatinums,
    challengeGridUpRegionId
  );

  return (
    <VerticalFocusGroup regionId={HOME_PAGE_REGION_ID} asChild>
      <section className="home-page">
        <HomePageHero
          featuredGame={featuredGame}
          downNavigationTarget={heroDownNavigationTarget}
          upNavigationTarget={heroUpNavigationTarget}
        />

        <HorizontalFocusGroup
          regionId={HOME_QUICK_HUBS_REGION_ID}
          className="home-page__hubs"
          navigationOverrides={{
            up: {
              type: "region",
              regionId: HOME_HERO_ACTIONS_REGION_ID,
              entryDirection: "right",
            },
            ...(getNextRegionBelow("hubs")
              ? { down: getNextRegionBelow("hubs") }
              : {}),
          }}
        >
          {(
            [
              {
                id: "home-hub-recompilations",
                path: `${IS_DESKTOP ? "/big-picture" : ""}/recompilations`,
                title: "Recompilations",
                subtitle: "Ports natifs PC & consoles",
                icon: <CpuIcon size={24} />,
              },
              {
                id: "home-hub-pc-games",
                path: `${IS_DESKTOP ? "/big-picture" : ""}/catalogue`,
                title: "PC Games",
                subtitle: "Catalogue complet Jeux PC",
                icon: <SquaresFourIcon size={24} />,
              },
              {
                id: "home-hub-emulation",
                path: `${IS_DESKTOP ? "/big-picture" : ""}/emulation`,
                title: "Emulation",
                subtitle: "Consoles & émulateurs",
                icon: <GameControllerIcon size={24} />,
              },
            ] as const
          ).map((hub, idx) => (
            <FocusItem
              key={hub.id}
              id={hub.id}
              actions={{ primary: () => navigate(hub.path) }}
              navigationOverrides={
                idx === 0
                  ? {
                      left: getItemFocusTarget(
                        BIG_PICTURE_SIDEBAR_ITEM_IDS.home
                      ),
                    }
                  : undefined
              }
              asChild
            >
              <button
                type="button"
                className="home-page__hub-card"
                onClick={() => navigate(hub.path)}
              >
                <div className="home-page__hub-card-icon">{hub.icon}</div>
                <div>
                  <strong>{hub.title}</strong>
                  <span>{hub.subtitle}</span>
                </div>
              </button>
            </FocusItem>
          ))}
        </HorizontalFocusGroup>

        {recompItems.length > 0 && (
          <section className="home-page__recomps-section">
            <h2 className="home-page__challenge-title">
              Recompilations & Native Ports
            </h2>
            <HorizontalFocusGroup
              regionId={HOME_RECOMPS_ROW_REGION_ID}
              className="home-page__recomps-row"
              navigationOverrides={{
                up: getPreviousRegionAbove("recomps"),
                ...(getNextRegionBelow("recomps")
                  ? { down: getNextRegionBelow("recomps") }
                  : {}),
              }}
            >
              {recompItems.map((item, idx) => {
                const art = item.coverUrl || item.heroUrl || item.iconUrl;
                const targetPath = `${IS_DESKTOP ? "/big-picture" : ""}/recompilation/${encodeURIComponent(item.objectId)}/${encodeURIComponent(item.slug)}`;
                return (
                  <FocusItem
                    key={item.slug}
                    id={`home-recomp-card-${item.slug}`}
                    actions={{ primary: () => navigate(targetPath) }}
                    navigationOverrides={
                      idx === 0
                        ? {
                            left: getItemFocusTarget(
                              BIG_PICTURE_SIDEBAR_ITEM_IDS.home
                            ),
                          }
                        : undefined
                    }
                    asChild
                  >
                    <button
                      type="button"
                      className="bp-recomp-card"
                      onClick={() => navigate(targetPath)}
                    >
                      <div className="bp-recomp-card__media">
                        {art ? (
                          <img src={art} alt={item.name} loading="lazy" />
                        ) : (
                          <div className="bp-recomp-card__placeholder">
                            <CpuIcon size={28} />
                          </div>
                        )}
                        <div className="bp-recomp-card__badges">
                          {item.originName && (
                            <span className="bp-recomp-card__badge">
                              {item.originName}
                            </span>
                          )}
                          {item.installed && (
                            <span className="bp-recomp-card__badge bp-recomp-card__badge--installed">
                              Installed
                            </span>
                          )}
                        </div>
                      </div>
                      <div className="bp-recomp-card__body">
                        <h3>{item.name}</h3>
                        <p>{item.gameTitle}</p>
                      </div>
                    </button>
                  </FocusItem>
                );
              })}
            </HorizontalFocusGroup>
          </section>
        )}
        <FocusCarousel
          title="Popular on Hydra"
          cardVariant="vertical"
          games={weeklyGames}
          regionId={HOME_WEEKLY_GAMES_CAROUSEL_REGION_ID}
          getItemId={getHomeWeeklyGameItemId}
          getItemNavigationOverrides={getWeeklyGameNavigationOverrides}
          onCarouselItemOpenContextMenu={openCatalogMenu}
          onItemActivate={(game) => {
            navigate(getBigPictureGameDetailsPath(game));
          }}
          showRightFade
        />
        <FocusCarousel
          title="Trending Right Now"
          cardVariant="horizontal"
          games={hotGames}
          regionId={HOME_TRENDING_GAMES_CAROUSEL_REGION_ID}
          getItemId={getHomeTrendingGameItemId}
          getItemNavigationOverrides={getHotGameNavigationOverrides}
          onCarouselItemOpenContextMenu={openCatalogMenu}
          onItemActivate={(game) => {
            navigate(getBigPictureGameDetailsPath(game));
          }}
          showRightFade
        />
        {hardPlatinums.length > 0 ? (
          <section className="home-page__challenge-section">
            <h2 className="home-page__challenge-title">
              Challenge yourself: Hard platinums
            </h2>
            <GridFocusGroup
              className="home-page__challenge-grid"
              regionId={HOME_HARD_PLATINUMS_GRID_REGION_ID}
            >
              {hardPlatinums.map((game: HomeChallengeGame) => {
                const itemId = getHomeChallengeGameItemId(game);

                const openChallengeContextMenuSecondary = () => {
                  const element = document.getElementById(itemId);
                  const rect = element?.getBoundingClientRect();

                  if (!rect) return;

                  openCatalogMenu(
                    game,
                    {
                      x: rect.left + rect.width / 2,
                      y: rect.top + rect.height / 2,
                    },
                    itemId
                  );
                };

                const openChallengePointerMenu: MouseEventHandler<
                  HTMLElement
                > = (event) => {
                  event.preventDefault();
                  event.stopPropagation();

                  openCatalogMenu(
                    game,
                    { x: event.clientX, y: event.clientY },
                    itemId
                  );
                };

                return (
                  <FocusItem
                    key={itemId}
                    actions={{
                      primary: () => {
                        navigate(getBigPictureGameDetailsPath(game));
                      },
                      press: {
                        y: () => {
                          openChallengeContextMenuSecondary();
                        },
                      },
                    }}
                    navigationOverrides={
                      challengeNavigationOverridesByItemId[itemId]
                    }
                    id={itemId}
                  >
                    <ChallengeGameCard
                      coverImageUrl={getGameLandscapeImageSource(game)}
                      downloadSources={game.downloadSources}
                      gameTitle={game.title}
                      genres={game.genres}
                      onClick={() => {
                        navigate(getBigPictureGameDetailsPath(game));
                      }}
                      onContextMenu={openChallengePointerMenu}
                    />
                  </FocusItem>
                );
              })}
            </GridFocusGroup>
          </section>
        ) : null}

        <ContextMenu
          ariaLabel="Game context menu"
          items={menuItems}
          position={menuState.position}
          restoreFocusId={menuState.restoreFocusId}
          visible={
            Boolean(menuState.visible && menuState.catalogGame !== null) &&
            menuItems.length > 0
          }
          onClose={closeCatalogMenu}
        />

        {downloadModalGame ? (
          <DownloadGameModal
            key={`${downloadModalGame.shop}:${downloadModalGame.objectId}`}
            visible
            onClose={handleCloseDownloadModal}
            game={downloadModalGame}
          />
        ) : null}

        {pendingAction ? (
          <ConfirmationModal
            visible
            title={
              pendingAction.type === "remove-files"
                ? "Remove downloaded files?"
                : "Remove from library?"
            }
            description={
              pendingAction.type === "remove-files"
                ? "This deletes the downloaded game files from disk."
                : `Remove ${pendingAction.game.title} from your library. Downloaded files will not be deleted.`
            }
            confirmLabel={
              pendingAction.type === "remove-files" ? "Remove files" : "Remove"
            }
            danger
            loading={isSubmittingAction}
            onClose={closePendingAction}
            onConfirm={confirmPendingAction}
            sourceArchiveOption={sourceArchiveOption}
          />
        ) : null}

        {settingsModalGame ? (
          <LibraryGameSettingsModal
            visible
            game={settingsModalGame}
            onClose={handleCloseGameSettingsModal}
          />
        ) : null}
      </section>
    </VerticalFocusGroup>
  );
}
