import {
  CheckCircleFillIcon,
  DeviceDesktopIcon,
  DownloadIcon,
  StarIcon,
} from "@primer/octicons-react";
import { Gamepad2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { ExtendedRecompCatalogItem, RecompilationOs } from "@types";
import { useFormat } from "@renderer/hooks";
import "./recomp-catalog-card.scss";

const OS_SHORT_LABELS: Record<RecompilationOs, string> = {
  windows: "Win",
  linux: "Linux",
  macos: "Mac",
};

export interface RecompCatalogCardProps {
  item: ExtendedRecompCatalogItem;
  onClick: () => void;
}

/** Displays a native PC recompilation card matching the RecompLauncher showcase grid. */
export function RecompCatalogCard({
  item,
  onClick,
}: Readonly<RecompCatalogCardProps>) {
  const { t } = useTranslation("recompilation");
  const { numberFormatter } = useFormat();
  const art = item.coverUrl || item.heroUrl || item.iconUrl;

  return (
    <button type="button" className="recomp-showcase-card" onClick={onClick}>
      <div className="recomp-showcase-card__media">
        {art ? (
          <img src={art} alt={item.name} loading="lazy" />
        ) : (
          <div className="recomp-showcase-card__placeholder">
            <DeviceDesktopIcon size={28} />
          </div>
        )}
        <div className="recomp-showcase-card__badges">
          {item.originName && (
            <span className="recomp-showcase-card__badge">
              {item.originName}
            </span>
          )}
          {item.installed && (
            <span className="recomp-showcase-card__badge recomp-showcase-card__badge--installed">
              <CheckCircleFillIcon size={12} />
              {item.adopted ? t("badge_imported") : t("badge_installed")}
            </span>
          )}
        </div>
      </div>

      <div className="recomp-showcase-card__body">
        <div className="recomp-showcase-card__title-row">
          {item.iconUrl && (
            <img
              src={item.iconUrl}
              alt=""
              className="recomp-showcase-card__icon"
            />
          )}
          <div>
            <h3>{item.name}</h3>
            <span className="recomp-showcase-card__game">{item.gameTitle}</span>
          </div>
        </div>

        {item.blurb && (
          <p className="recomp-showcase-card__blurb">{item.blurb}</p>
        )}

        {item.tags.length > 0 && (
          <div className="recomp-showcase-card__tags">
            {item.tags.slice(0, 3).map((tag) => (
              <span key={tag}>{tag}</span>
            ))}
          </div>
        )}

        <div className="recomp-showcase-card__meta">
          <span>v{item.version}</span>
          <span>
            <DownloadIcon size={12} /> {numberFormatter.format(item.downloads)}
          </span>
          <span>
            <StarIcon size={12} /> {numberFormatter.format(item.stars)}
          </span>
          {item.systems.length > 0 && (
            <span className="recomp-showcase-card__os">
              {item.systems
                .map((system) => OS_SHORT_LABELS[system])
                .join(" · ")}
            </span>
          )}
          {item.handheld?.ok && (
            <span title={item.handheld.devices.join(", ")}>
              <Gamepad2 size={12} />
            </span>
          )}
        </div>
      </div>
    </button>
  );
}
