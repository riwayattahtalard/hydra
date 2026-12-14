import {
  CheckIcon,
  DeviceDesktopIcon,
  PlusIcon,
  QuestionIcon,
} from "@primer/octicons-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import type { CatalogueSearchResult, ShopAssets } from "@types";
import { Link } from "@renderer/components/link/link";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useAppSelector, useLibrary } from "@renderer/hooks";
import "./catalogue-showcase-card.scss";

export type ShowcaseGameLike = CatalogueSearchResult | ShopAssets;

export interface CatalogueShowcaseCardProps {
  game: ShowcaseGameLike;
  /** Render blurred background + contained foreground for box-art covers. */
  containCover?: boolean;
  /** Show console platform pill (used in Emulation catalogue). */
  showPlatformBadge?: boolean;
  /** Show Recompilation pill when LaunchBox entry has a recompilation. */
  showRecompilationBadge?: boolean;
  /** Fallback badge text shown top-left when no platform is attached. */
  fallbackBadge?: string;
}

const isCatalogueResult = (
  game: ShowcaseGameLike
): game is CatalogueSearchResult => "id" in game;

/** Displays a PC or Console game card using the RecompLauncher 16:9 showcase card layout. */
export function CatalogueShowcaseCard({
  game,
  containCover = false,
  showPlatformBadge = false,
  showRecompilationBadge = false,
  fallbackBadge,
}: Readonly<CatalogueShowcaseCardProps>) {
  const { i18n, t } = useTranslation("game_details");
  const language = i18n.language.split("-")[0];

  const { steamGenres } = useAppSelector((state) => state.catalogueSearch);
  const { library, updateLibrary } = useLibrary();

  const [isAddingToLibrary, setIsAddingToLibrary] = useState(false);
  const [added, setAdded] = useState(false);

  useEffect(() => {
    const exists = library.some(
      (libItem) =>
        libItem.shop === game.shop && libItem.objectId === game.objectId
    );
    setAdded(exists);
  }, [library, game.shop, game.objectId]);

  const handleAddToLibrary = async (
    event: React.MouseEvent<HTMLButtonElement>
  ) => {
    event.preventDefault();
    event.stopPropagation();
    if (added || isAddingToLibrary) return;

    setIsAddingToLibrary(true);
    try {
      const platform = isCatalogueResult(game) ? (game.platform ?? null) : null;
      await window.electron.addGameToLibrary(
        game.shop,
        game.objectId,
        game.title,
        platform
      );
      updateLibrary();
    } catch (error) {
      console.error(error);
    } finally {
      setIsAddingToLibrary(false);
    }
  };

  const localizedGenres = useMemo(() => {
    if (!isCatalogueResult(game) || !game.genres?.length) return [];

    return game.genres.map((genre) => {
      const index = steamGenres["en"]?.findIndex(
        (steamGenre) => steamGenre === genre
      );
      if (
        index !== undefined &&
        index >= 0 &&
        steamGenres[language] &&
        steamGenres[language][index]
      ) {
        return steamGenres[language][index];
      }
      return genre;
    });
  }, [game, language, steamGenres]);

  const platformName = isCatalogueResult(game) ? game.platform : null;
  const hasRecomp =
    showRecompilationBadge &&
    isCatalogueResult(game) &&
    (game.recompilations?.length ?? 0) > 0;
  const topLeftLabel = showPlatformBadge
    ? platformName
    : fallbackBadge || platformName;

  const sources = game.downloadSources ?? [];

  return (
    <article className="catalogue-showcase-card">
      <Link
        to={buildGameDetailsPath(game)}
        className="catalogue-showcase-card__link"
      >
        <div
          className={cn("catalogue-showcase-card__media", {
            "catalogue-showcase-card__media--contain": containCover,
          })}
        >
          {game.libraryImageUrl ? (
            containCover ? (
              <>
                <img
                  src={game.libraryImageUrl}
                  alt=""
                  aria-hidden="true"
                  className="catalogue-showcase-card__cover-backdrop"
                  loading="lazy"
                />
                <img
                  src={game.libraryImageUrl}
                  alt={game.title}
                  className="catalogue-showcase-card__cover-contain"
                  loading="lazy"
                />
              </>
            ) : (
              <img
                src={game.libraryImageUrl}
                alt={game.title}
                className="catalogue-showcase-card__cover"
                loading="lazy"
              />
            )
          ) : (
            <div className="catalogue-showcase-card__placeholder">
              <QuestionIcon size={28} />
            </div>
          )}

          <div className="catalogue-showcase-card__badges">
            <div className="catalogue-showcase-card__badges-left">
              {topLeftLabel && (
                <span className="catalogue-showcase-card__badge">
                  {topLeftLabel}
                </span>
              )}
              {hasRecomp && (
                <span className="catalogue-showcase-card__badge catalogue-showcase-card__badge--recomp">
                  <DeviceDesktopIcon size={11} />
                  {t("recompilation_badge", { ns: "catalogue" })}
                </span>
              )}
            </div>

            <button
              type="button"
              className={cn("catalogue-showcase-card__add-btn", {
                "catalogue-showcase-card__add-btn--added": added,
              })}
              onClick={handleAddToLibrary}
              title={added ? t("already_in_library") : t("add_to_library")}
              aria-label={added ? t("already_in_library") : t("add_to_library")}
              disabled={added || isAddingToLibrary}
            >
              {added ? <CheckIcon size={14} /> : <PlusIcon size={14} />}
            </button>
          </div>
        </div>

        <div className="catalogue-showcase-card__body">
          <h3 className="catalogue-showcase-card__title" title={game.title}>
            {game.title}
          </h3>

          {localizedGenres.length > 0 && (
            <span className="catalogue-showcase-card__genres">
              {localizedGenres.slice(0, 3).join(" · ")}
            </span>
          )}

          <div className="catalogue-showcase-card__sources">
            {sources.length > 0 ? (
              <>
                {sources.slice(0, 3).map((sourceName) => (
                  <span key={sourceName}>{sourceName}</span>
                ))}
                {sources.length > 3 && <span>+{sources.length - 3}</span>}
              </>
            ) : (
              <span className="catalogue-showcase-card__no-sources">
                {t("no_downloads")}
              </span>
            )}
          </div>
        </div>
      </Link>
    </article>
  );
}
