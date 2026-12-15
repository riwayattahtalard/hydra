import { Fragment, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Outlet, useLocation, useNavigate } from "react-router-dom";
import {
  BIG_PICTURE_APP_LAYER_ID,
  BIG_PICTURE_CONTENT_REGION_ID,
  BIG_PICTURE_SHELL_REGION_ID,
  getBigPictureContentEntryRegionIdFromPathname,
  BIG_PICTURE_SIDEBAR_ITEM_IDS,
  getBigPictureGameRouteMatch,
  getBigPictureSidebarLibraryGameFocusId,
  getBigPictureSidebarItemIdFromPathname,
  Header,
  Sidebar,
} from "./layout";
import { IS_DESKTOP } from "./constants";
import {
  useBigPictureToast,
  useNavigation,
  useRunningGameIds,
  useUserPreferences,
} from "./hooks";
import {
  HorizontalFocusGroup,
  InputModeProvider,
  NavigationHistoryBridge,
  NavigationLayer,
  NavigationAutoScrollBridge,
  NavigationInputProvider,
  NavigationStateBridge,
  NavigationDiagnostics,
  VerticalFocusGroup,
  BigPictureToastHost,
  CloudGiftNotificationModal,
  MissingScreenshotsToast,
  ScreenshotUploadFailureToast,
  VirtualKeyboardProvider,
} from "./components";
import { getItemFocusTarget } from "./helpers";
import {
  initializeBigPictureRunningGamesStore,
  useInputModeStore,
} from "./stores";
import { NavigationAudioService, type FocusOverrides } from "./services";
import { BigPictureI18nBridge, ensureBigPictureI18nResources } from "./i18n";

import "./styles/globals.scss";

export default function App() {
  ensureBigPictureI18nResources();

  const { t } = useTranslation();
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const { showErrorToast, showSuccessToast, showWarningToast } =
    useBigPictureToast();
  const { nodes, regions, setFocusRegion } = useNavigation();
  const userPreferences = useUserPreferences();
  const inputMode = useInputModeStore((state) => state.mode);
  const [pendingRouteFocusPathname, setPendingRouteFocusPathname] = useState<
    string | null
  >(pathname);
  const activeSidebarItemId = getBigPictureSidebarItemIdFromPathname(pathname);
  const activeGameRoute = getBigPictureGameRouteMatch(pathname);
  const leftSidebarTargetId = activeGameRoute
    ? getBigPictureSidebarLibraryGameFocusId(activeGameRoute)
    : (activeSidebarItemId ?? BIG_PICTURE_SIDEBAR_ITEM_IDS.library);
  const contentNavigationOverrides: FocusOverrides = {
    left: getItemFocusTarget(leftSidebarTargetId),
  };

  useEffect(() => {
    if (!IS_DESKTOP) {
      document.documentElement.style.colorScheme = "dark";
      return;
    }

    initializeBigPictureRunningGamesStore();
  }, []);

  useEffect(() => {
    if (!IS_DESKTOP) return;

    return globalThis.window.electron.onNavigate((path) => {
      if (path.startsWith("/big-picture")) {
        navigate(path);
      }
    });
  }, [navigate]);

  useEffect(() => {
    if (!IS_DESKTOP) return;

    const unsubscribeExtractionFailed =
      globalThis.window.electron.onExtractionFailed(
        (_shop, _objectId, failure) => {
          if (failure?.reason === "unsupported-format") {
            showErrorToast(
              t("extraction_unsupported_format_title", { ns: "downloads" }),
              {
                message: t("extraction_unsupported_format_description", {
                  ns: "downloads",
                  format: failure.format,
                }),
              }
            );
            return;
          }

          if (failure?.reason === "file-not-found") {
            showErrorToast(
              t("extraction_file_not_found_title", { ns: "downloads" }),
              {
                message: t("extraction_file_not_found_description", {
                  ns: "downloads",
                }),
              }
            );
            return;
          }

          showErrorToast(t("extraction_failed_title", { ns: "downloads" }), {
            message: t("extraction_failed_description", { ns: "downloads" }),
          });
        }
      );

    const unsubscribeExecutableNotFound =
      globalThis.window.electron.onGameExecutableNotFound(() => {
        showErrorToast(
          t("executable_not_found_title", { ns: "game_details" }),
          {
            message: t("executable_not_found_big_picture_description", {
              ns: "game_details",
            }),
          }
        );
      });

    const unsubscribeInstallerClosed =
      globalThis.window.electron.onGameInstallerClosed(
        (_shop, _objectId, executableFound) => {
          if (executableFound) {
            showSuccessToast(t("game_installed_title", { ns: "downloads" }), {
              message: t("game_installed_description", { ns: "downloads" }),
              fallbackVisual: "downloads",
            });
            return;
          }

          showWarningToast(
            t("installed_game_not_found_title", { ns: "downloads" }),
            {
              message: t("installed_game_not_found_description", {
                ns: "downloads",
              }),
              fallbackVisual: "downloads",
            }
          );
        }
      );

    return () => {
      unsubscribeExtractionFailed();
      unsubscribeExecutableNotFound();
      unsubscribeInstallerClosed();
    };
  }, [showErrorToast, showSuccessToast, showWarningToast, t]);

  useEffect(() => {
    setPendingRouteFocusPathname(pathname);
  }, [pathname]);

  useEffect(() => {
    if (pendingRouteFocusPathname !== pathname) return;

    const entryRegionId =
      getBigPictureContentEntryRegionIdFromPathname(pathname);
    if (!entryRegionId) return;

    const hasRegion = regions.some((region) => region.id === entryRegionId);
    if (!hasRegion) return;

    const focusedId = setFocusRegion(entryRegionId, "right", {
      preferRememberedFocus: false,
    });

    if (focusedId) {
      setPendingRouteFocusPathname(null);
    }
  }, [
    leftSidebarTargetId,
    nodes,
    pathname,
    pendingRouteFocusPathname,
    regions,
    setFocusRegion,
  ]);

  useEffect(() => {
    NavigationAudioService.getInstance().setEnabled(
      (userPreferences?.bigPictureSoundsEnabled ?? true) &&
        inputMode === "gamepad"
    );
  }, [userPreferences?.bigPictureSoundsEnabled, inputMode]);

  const runningGameIds = useRunningGameIds();

  useEffect(() => {
    document.documentElement.dataset.bpBatterySaver =
      userPreferences?.bigPictureBatterySaver ? "true" : "false";
    return () => {
      delete document.documentElement.dataset.bpBatterySaver;
    };
  }, [userPreferences?.bigPictureBatterySaver]);

  useEffect(() => {
    return globalThis.window.electron.onGameQuitTriggered((closedCount) => {
      if (closedCount > 0) {
        showSuccessToast(
          t("game_quit_shortcut_triggered", {
            defaultValue: "Jeu fermé — retour à Hydra",
          })
        );
      }
    });
  }, [showSuccessToast, t]);

  useEffect(() => {
    const enabled = userPreferences?.bigPictureQuitComboEnabled ?? true;
    if (!enabled || runningGameIds.length === 0) return;

    let holdCount = 0;
    let triggered = false;
    const interval = globalThis.setInterval(() => {
      const pads = globalThis.navigator.getGamepads?.() ?? [];
      const comboHeld = Array.from(pads).some((pad) => {
        if (!pad) return false;
        const viewPressed = Boolean(pad.buttons?.[8]?.pressed);
        const menuPressed = Boolean(pad.buttons?.[9]?.pressed);
        return viewPressed && menuPressed;
      });

      if (!comboHeld) {
        holdCount = 0;
        triggered = false;
        return;
      }

      holdCount += 1;
      if (!triggered && holdCount >= 2) {
        triggered = true;
        void globalThis.window.electron
          .closeAllRunningGames()
          .then((closedCount) => {
            if (closedCount > 0) {
              showSuccessToast(
                t("game_quit_shortcut_triggered", {
                  defaultValue: "Jeu fermé — retour à Hydra",
                })
              );
            }
          });
      }
    }, 250);

    return () => globalThis.clearInterval(interval);
  }, [
    runningGameIds.length,
    showSuccessToast,
    t,
    userPreferences?.bigPictureQuitComboEnabled,
  ]);

  useEffect(() => {
    const mode = userPreferences?.bigPictureDisplayMode ?? "auto";
    let disposed = false;
    const applyMode = async () => {
      if (mode !== "auto") {
        document.documentElement.dataset.bpDisplayMode = mode;
        return;
      }
      // A handheld's own panel (ROG Ally) is "internal"; anything else is a
      // TV or monitor. Physical pixels keep a scaled 4K TV from reading as small.
      const display = await globalThis.window.electron
        .getWindowDisplayInfo()
        .catch(() => null);
      if (disposed) return;
      const resolved = display
        ? display.internal
          ? "handheld"
          : "tv"
        : globalThis.window.innerWidth * globalThis.window.devicePixelRatio >=
              2400 &&
            globalThis.window.innerHeight *
              globalThis.window.devicePixelRatio >=
              1300
          ? "tv"
          : "handheld";
      document.documentElement.dataset.bpDisplayMode = resolved;
    };

    const onResize = () => void applyMode();
    onResize();
    globalThis.window.addEventListener("resize", onResize);
    return () => {
      disposed = true;
      globalThis.window.removeEventListener("resize", onResize);
      delete document.documentElement.dataset.bpDisplayMode;
    };
  }, [userPreferences?.bigPictureDisplayMode]);

  return (
    <Fragment>
      <NavigationStateBridge />
      <NavigationAutoScrollBridge />
      <NavigationHistoryBridge />

      <NavigationInputProvider>
        <div id="big-picture">
          <BigPictureI18nBridge />

          <NavigationLayer
            layerId={BIG_PICTURE_APP_LAYER_ID}
            rootRegionId={BIG_PICTURE_SHELL_REGION_ID}
            initialFocusRegionId={BIG_PICTURE_CONTENT_REGION_ID}
          >
            <HorizontalFocusGroup
              regionId={BIG_PICTURE_SHELL_REGION_ID}
              autoScrollMode="auto"
              asChild
            >
              <div className="big-picture__app">
                <Sidebar />

                <VerticalFocusGroup
                  regionId={BIG_PICTURE_CONTENT_REGION_ID}
                  navigationOverrides={contentNavigationOverrides}
                  autoScrollMode="auto"
                  asChild
                >
                  <div className="big-picture__layout">
                    <Header />

                    <article className="big-picture__content">
                      <Outlet />
                    </article>

                    <VirtualKeyboardProvider />
                  </div>
                </VerticalFocusGroup>
              </div>
            </HorizontalFocusGroup>
          </NavigationLayer>

          <InputModeProvider />
          <NavigationDiagnostics />
          <BigPictureToastHost />
          <CloudGiftNotificationModal />
          <MissingScreenshotsToast />
          <ScreenshotUploadFailureToast />
        </div>
      </NavigationInputProvider>
    </Fragment>
  );
}
