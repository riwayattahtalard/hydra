import {
  ArrowLeftIcon,
  BatteryChargingIcon,
  BatteryFullIcon,
  GameControllerIcon,
  MagnifyingGlassIcon,
  MonitorIcon,
} from "@phosphor-icons/react";

import cn from "classnames";
import { AnimatePresence, motion } from "framer-motion";
import {
  type FormEvent,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { useLocation, useNavigate, useSearchParams } from "react-router-dom";
import { FocusItem, HorizontalFocusGroup, Typography } from "../../components";
import { IS_DESKTOP } from "../../constants";
import { useNavigationScreenActions, useUserPreferences } from "../../hooks";
import type { FocusOverrides } from "../../services";
import {
  useGamepadStore,
  useNavigationHistoryStore,
  useNavigationStore,
  useVirtualKeyboardStore,
} from "../../stores";
import {
  BIG_PICTURE_HEADER_REGION_ID,
  normalizeBigPicturePathname,
} from "../navigation";
import "./styles.scss";

const HEADER_BACK_BUTTON_ID = "header-back-button";
const HEADER_SEARCH_INPUT_ID = "header-search-input";
const MAX_SEARCH_LENGTH = 255;
const VIRTUAL_KEYBOARD_DISMISS_EVENT = "big-picture-virtual-keyboard-dismiss";
const VIRTUAL_KEYBOARD_KEY_FOCUS_ID_PREFIX =
  "big-picture-virtual-keyboard-key-";

const useCurrentPageTitle = () => {
  const stack = useNavigationHistoryStore((s) => s.stack);
  if (stack.length >= 1) return stack[stack.length - 1].title;
  return "Home";
};

const DISPLAY_MODE_CYCLE = ["auto", "handheld", "tv"] as const;

function HeaderStatusHud() {
  const connectedGamepads = useGamepadStore((s) => s.connectedGamepads);
  const activeGamepadIndex = useGamepadStore((s) => s.activeGamepadIndex);
  const userPreferences = useUserPreferences();
  const [displayModeOverride, setDisplayModeOverride] = useState<
    "auto" | "handheld" | "tv" | null
  >(null);
  const displayMode =
    displayModeOverride ?? userPreferences?.bigPictureDisplayMode ?? "auto";

  const [batterySaverOverride, setBatterySaverOverride] = useState<
    boolean | null
  >(null);
  const batterySaverEnabled =
    batterySaverOverride ?? userPreferences?.bigPictureBatterySaver ?? false;

  const toggleBatterySaver = () => {
    const next = !batterySaverEnabled;
    setBatterySaverOverride(next);
    void globalThis.window.electron.updateUserPreferences({
      bigPictureBatterySaver: next,
    });
  };

  const cycleDisplayMode = () => {
    const idx = DISPLAY_MODE_CYCLE.indexOf(displayMode);
    const next = DISPLAY_MODE_CYCLE[(idx + 1) % DISPLAY_MODE_CYCLE.length];
    setDisplayModeOverride(next);
    void globalThis.window.electron.updateUserPreferences({
      bigPictureDisplayMode: next,
    });
  };
  const [clock, setClock] = useState(() =>
    new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
  );
  const [battery, setBattery] = useState<{
    level: number;
    charging: boolean;
  } | null>(null);

  useEffect(() => {
    const id = globalThis.setInterval(() => {
      setClock(
        new Date().toLocaleTimeString([], {
          hour: "2-digit",
          minute: "2-digit",
        })
      );
    }, 30_000);
    return () => globalThis.clearInterval(id);
  }, []);

  useEffect(() => {
    const nav = globalThis.navigator as Navigator & {
      getBattery?: () => Promise<{
        level: number;
        charging: boolean;
        addEventListener: (type: string, cb: () => void) => void;
        removeEventListener: (type: string, cb: () => void) => void;
      }>;
    };
    if (typeof nav?.getBattery !== "function") return;
    let cleanup: (() => void) | undefined;
    nav
      .getBattery()
      .then((bat) => {
        const update = () =>
          setBattery({
            level: Math.round(bat.level * 100),
            charging: bat.charging,
          });
        update();
        bat.addEventListener("levelchange", update);
        bat.addEventListener("chargingchange", update);
        cleanup = () => {
          bat.removeEventListener("levelchange", update);
          bat.removeEventListener("chargingchange", update);
        };
      })
      .catch(() => {});
    return () => cleanup?.();
  }, []);

  const activeGamepad =
    connectedGamepads.find((g) => g.index === activeGamepadIndex) ??
    connectedGamepads[0] ??
    null;

  return (
    <div className="header__hud">
      <button
        type="button"
        className="header__hud-pill header__hud-pill--interactive"
        onClick={cycleDisplayMode}
        title="Display Profile (Auto / Handheld ROG Ally X / TV)"
      >
        <MonitorIcon size={14} />
        <span>
          {displayMode === "handheld"
            ? "Ally X"
            : displayMode === "tv"
              ? "TV"
              : "Auto"}
        </span>
      </button>
      <button
        type="button"
        className="header__hud-pill header__hud-pill--interactive"
        onClick={toggleBatterySaver}
        title="Mode Économie Batterie (Handheld)"
        style={
          batterySaverEnabled
            ? {
                borderColor: "var(--primary)",
                color: "var(--primary)",
              }
            : undefined
        }
      >
        <BatteryChargingIcon size={14} />
        <span>{batterySaverEnabled ? "Eco ON" : "Eco"}</span>
      </button>
      {activeGamepad && (
        <span className="header__hud-pill header__hud-pill--gamepad">
          <GameControllerIcon size={15} weight="fill" />
          <span>
            {/ally|asus/i.test(activeGamepad.name)
              ? "ROG Ally"
              : /xbox/i.test(activeGamepad.name)
                ? "Xbox"
                : "Controller"}
          </span>
        </span>
      )}
      {battery && (
        <span className="header__hud-pill">
          {battery.charging ? (
            <BatteryChargingIcon size={15} />
          ) : (
            <BatteryFullIcon size={15} />
          )}
          <span>{battery.level}%</span>
        </span>
      )}
      <span className="header__hud-pill">{clock}</span>
    </div>
  );
}

function Header() {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const [searchParams, setSearchParams] = useSearchParams();
  const pageTitle = useCurrentPageTitle();
  const normalizedPath = normalizeBigPicturePathname(pathname);
  const isOnCataloguePage = normalizedPath === "/catalogue";
  const isOnRecompilationsPage = normalizedPath === "/recompilations";
  const isOnEmulationPage = normalizedPath === "/emulation";
  const isOnSearchablePage =
    isOnCataloguePage || isOnRecompilationsPage || isOnEmulationPage;
  const catalogueSearchValue = searchParams.get("title") ?? "";
  const [isSearchOpen, setIsSearchOpen] = useState(false);
  const [isSearchInputFocused, setIsSearchInputFocused] = useState(false);
  const [searchValue, setSearchValue] = useState(() =>
    isOnSearchablePage ? catalogueSearchValue : ""
  );
  const currentFocusId = useNavigationStore((state) => state.currentFocusId);
  const virtualKeyboardTarget = useVirtualKeyboardStore(
    (state) => state.target
  );
  const closeVirtualKeyboard = useVirtualKeyboardStore(
    (state) => state.closeKeyboard
  );
  const isSearchFocused = currentFocusId === HEADER_SEARCH_INPUT_ID;
  const canAutoOpenSearchRef = useRef(
    currentFocusId !== null && currentFocusId !== HEADER_SEARCH_INPUT_ID
  );
  const isSearchDismissedWhileFocusedRef = useRef(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const searchTriggerRef = useRef<HTMLButtonElement>(null);
  const searchRef = useRef<HTMLFormElement>(null);
  const [isHovered, setIsHovered] = useState(false);
  const searchNavigationOverrides: FocusOverrides = {
    left: {
      type: "item",
      itemId: HEADER_BACK_BUTTON_ID,
    },
  };
  const isSearchVirtualKeyboardTarget =
    virtualKeyboardTarget !== null &&
    virtualKeyboardTarget === inputRef.current;

  const openSearch = useCallback(() => {
    isSearchDismissedWhileFocusedRef.current = false;
    setIsSearchOpen(true);
    inputRef.current?.focus();
  }, []);

  const closeSearch = useCallback(() => {
    setIsSearchOpen(false);
    inputRef.current?.blur();
  }, []);

  const dismissSearch = useCallback(
    ({ closeKeyboard = false }: { closeKeyboard?: boolean } = {}) => {
      if (closeKeyboard && isSearchVirtualKeyboardTarget) {
        closeVirtualKeyboard?.({ restoreFocus: false });
      }

      isSearchDismissedWhileFocusedRef.current = true;
      closeSearch();
    },
    [closeSearch, closeVirtualKeyboard, isSearchVirtualKeyboardTarget]
  );

  const closeSearchKeepingFocus = useCallback(() => {
    dismissSearch({ closeKeyboard: true });

    globalThis.window.requestAnimationFrame(() => {
      searchTriggerRef.current?.focus({ preventScroll: true });
    });
  }, [dismissSearch]);

  const updateCatalogueTitle = useCallback(
    (value: string) => {
      setSearchParams(
        (currentSearchParams) => {
          const nextSearchParams = new URLSearchParams(currentSearchParams);

          if (value.trim()) {
            nextSearchParams.set("title", value);
          } else {
            nextSearchParams.delete("title");
          }

          return nextSearchParams;
        },
        { replace: true }
      );
    },
    [setSearchParams]
  );

  const handleSearchChange = (value: string) => {
    const nextValue = value.slice(0, MAX_SEARCH_LENGTH);

    setSearchValue(nextValue);

    if (isOnSearchablePage) {
      updateCatalogueTitle(nextValue);
      return;
    }

    if (nextValue.trim()) {
      const nextSearchParams = new URLSearchParams({ title: nextValue });
      const basePath = IS_DESKTOP ? "/big-picture" : "";

      navigate(`${basePath}/catalogue?${nextSearchParams.toString()}`);
    }
  };

  const handleSearchSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();

    if (isOnSearchablePage) {
      dismissSearch();
      return;
    }

    if (!searchValue.trim()) {
      return;
    }

    const nextSearchParams = new URLSearchParams({ title: searchValue });
    const basePath = IS_DESKTOP ? "/big-picture" : "";

    dismissSearch();
    navigate(`${basePath}/catalogue?${nextSearchParams.toString()}`);
  };

  useEffect(() => {
    if (isSearchOpen) {
      inputRef.current?.focus();
    }
  }, [isSearchOpen]);

  useEffect(() => {
    const isInputHoldingDomFocus =
      globalThis.document.activeElement === inputRef.current;

    if (
      !isSearchFocused &&
      !isSearchVirtualKeyboardTarget &&
      !isInputHoldingDomFocus
    ) {
      if (currentFocusId !== null) {
        canAutoOpenSearchRef.current = true;
      }

      const isFocusStillInsideVirtualKeyboard =
        currentFocusId?.startsWith(VIRTUAL_KEYBOARD_KEY_FOCUS_ID_PREFIX) ??
        false;

      if (currentFocusId !== null && !isFocusStillInsideVirtualKeyboard) {
        isSearchDismissedWhileFocusedRef.current = false;
      }

      if (isSearchOpen) {
        setIsSearchOpen(false);
        inputRef.current?.blur();
      }

      return;
    }

    if (isSearchVirtualKeyboardTarget) {
      return;
    }

    if (
      canAutoOpenSearchRef.current &&
      !isSearchOpen &&
      !isSearchDismissedWhileFocusedRef.current
    ) {
      openSearch();
    }
  }, [
    currentFocusId,
    isSearchFocused,
    isSearchInputFocused,
    isSearchOpen,
    isSearchVirtualKeyboardTarget,
    openSearch,
  ]);

  useEffect(() => {
    if (isOnSearchablePage) {
      setSearchValue(catalogueSearchValue);
    }
  }, [catalogueSearchValue, isOnSearchablePage]);

  useEffect(() => {
    const handleVirtualKeyboardDismiss = (event: Event) => {
      if (!(event instanceof CustomEvent)) return;
      if (event.detail?.target !== inputRef.current) return;

      isSearchDismissedWhileFocusedRef.current = true;
      closeSearch();
    };

    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      const isVirtualKeyboardClick = Boolean(
        target?.closest(".virtual-keyboard")
      );

      if (isVirtualKeyboardClick && isSearchVirtualKeyboardTarget) {
        return;
      }

      if (isSearchOpen && !searchRef.current?.contains(e.target as Node)) {
        dismissSearch({ closeKeyboard: true });
      }
    };

    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === "Escape" && isSearchOpen) {
        closeSearchKeepingFocus();
      }
    };

    globalThis.window.addEventListener(
      VIRTUAL_KEYBOARD_DISMISS_EVENT,
      handleVirtualKeyboardDismiss
    );
    document.addEventListener("mousedown", handleClickOutside);
    document.addEventListener("keydown", handleEscape);

    return () => {
      globalThis.window.removeEventListener(
        VIRTUAL_KEYBOARD_DISMISS_EVENT,
        handleVirtualKeyboardDismiss
      );
      document.removeEventListener("mousedown", handleClickOutside);
      document.removeEventListener("keydown", handleEscape);
    };
  }, [
    closeSearch,
    closeSearchKeepingFocus,
    dismissSearch,
    isSearchOpen,
    isSearchVirtualKeyboardTarget,
  ]);

  useNavigationScreenActions(
    isSearchOpen
      ? {
          press: {
            b: closeSearchKeepingFocus,
          },
        }
      : {}
  );

  return (
    <div className="header">
      <HorizontalFocusGroup regionId={BIG_PICTURE_HEADER_REGION_ID} asChild>
        <header className="header__container">
          <FocusItem id={HEADER_BACK_BUTTON_ID} asChild>
            <button className="header__action" onClick={() => navigate(-1)}>
              <ArrowLeftIcon size={24} weight="bold" />
              <Typography variant="label" className="header__title">
                {pageTitle}
              </Typography>
            </button>
          </FocusItem>

          <form
            ref={searchRef}
            role="search"
            className={cn("header__search", {
              "header__search--open": isSearchOpen,
            })}
            onSubmit={handleSearchSubmit}
          >
            <AnimatePresence initial={false}>
              {isSearchOpen || isHovered ? (
                <motion.div
                  key="left"
                  initial={{ x: 24, opacity: 0 }}
                  animate={{ x: 0, opacity: 1 }}
                  exit={{ x: 24, opacity: 0 }}
                  transition={{
                    duration: 0.2,
                    ease: "easeInOut",
                    delay: 0.1,
                  }}
                  className="header__search-icon header__search-icon--left"
                >
                  <MagnifyingGlassIcon size={24} />
                </motion.div>
              ) : (
                <motion.div
                  key="right"
                  initial={{ x: -24, opacity: 0 }}
                  animate={{ x: 0, opacity: 1 }}
                  exit={{ x: -24, opacity: 0 }}
                  transition={{
                    duration: 0.2,
                    ease: "easeInOut",
                    delay: 0.1,
                  }}
                  className="header__search-icon header__search-icon--right"
                >
                  <MagnifyingGlassIcon size={24} />
                </motion.div>
              )}
            </AnimatePresence>

            <FocusItem
              id={HEADER_SEARCH_INPUT_ID}
              actions={{ primary: openSearch }}
              navigationOverrides={searchNavigationOverrides}
              asChild
            >
              <button
                ref={searchTriggerRef}
                type="button"
                aria-label="Search catalogue"
                className="header__search-trigger"
                onClick={openSearch}
                onMouseEnter={() => setIsHovered(true)}
                onMouseLeave={() => setIsHovered(false)}
              />
            </FocusItem>

            <input
              ref={inputRef}
              type="text"
              className="header__search-input typography typography--body"
              spellCheck={false}
              autoComplete="off"
              maxLength={MAX_SEARCH_LENGTH}
              tabIndex={isSearchOpen ? 0 : -1}
              placeholder="Looking for anything in particular?"
              value={searchValue}
              onChange={(event) => handleSearchChange(event.target.value)}
              onFocus={() => setIsSearchInputFocused(true)}
              onBlur={() => setIsSearchInputFocused(false)}
            />
          </form>

          <HeaderStatusHud />
        </header>
      </HorizontalFocusGroup>
    </div>
  );
}

export { Header };
