import { useTranslation } from "react-i18next";
import { PlayIcon } from "@primer/octicons-react";

import type { RecompilationDetails } from "@types";
import { Button } from "@renderer/components";
import { useToast } from "@renderer/hooks";
import type { RecompilationInstall } from "./use-recompilation-install";

import "./recompilation-pack-section.scss";

export interface RecompilationPackSectionProps {
  details: RecompilationDetails;
  install: RecompilationInstall;
}

/**
 * Where the project stands (from the catalog) and, for a recomp carrying
 * several games, one Play button per game.
 */
export function RecompilationPackSection({
  details,
  install,
}: Readonly<RecompilationPackSectionProps>) {
  const { t } = useTranslation("recompilation");
  const { showErrorToast } = useToast();
  const games = details.packGames ?? [];
  const canPlay =
    Boolean(install.state?.installed) &&
    !install.isRunning &&
    !install.isLaunching &&
    !install.isBusy;

  if (!details.status && games.length < 2) return null;

  const playGame = async (packGameId: string) => {
    const played = await install.play(packGameId);
    if (played === false) showErrorToast(t("pack_play_failed"));
  };

  return (
    <section className="recompilation-pack">
      {details.status && (
        <div
          className={`recompilation-pack__status recompilation-pack__status--${details.status}`}
        >
          <strong>{t(`status_${details.status}`)}</strong>
          {details.statusNote && <span>{details.statusNote}</span>}
        </div>
      )}

      {games.length > 1 && (
        <>
          <h3>{t("pack_games_title", { count: games.length })}</h3>
          <p className="recompilation-pack__hint">{t("pack_games_hint")}</p>
          <ul className="recompilation-pack__games">
            {games.map((game) => (
              <li key={game.id} className="recompilation-pack__game">
                {game.coverUrl ? (
                  <img src={game.coverUrl} alt="" loading="lazy" />
                ) : (
                  <span className="recompilation-pack__cover-placeholder" />
                )}
                <span className="recompilation-pack__name">{game.name}</span>
                <Button
                  theme="outline"
                  disabled={!canPlay}
                  onClick={() => void playGame(game.id)}
                >
                  <PlayIcon size={14} />
                  {t("pack_play")}
                </Button>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
