import {
  ArrowSquareOutIcon,
  CheckCircleIcon,
  CpuIcon,
  DownloadSimpleIcon,
  FolderOpenIcon,
  PlayIcon,
  SparkleIcon,
  StarIcon,
  StopIcon,
  TrashIcon,
} from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { useParams } from "react-router-dom";
import { useTranslation } from "react-i18next";

import type { RecompilationDetails, RecompilationRomSuggestion } from "@types";
import { getRecompilation } from "@renderer/pages/recompilation/recompilations-api";
import {
  getInstallErrorKey,
  useRecompilationInstall,
} from "@renderer/pages/recompilation/use-recompilation-install";
import { useRecompilationRom } from "@renderer/pages/recompilation/use-recompilation-rom";
import { useBigPictureToast, useHeaderTitle, useLibrary } from "../../hooks";
import { BIG_PICTURE_SIDEBAR_ITEM_IDS } from "../../layout";
import { getItemFocusTarget } from "../../helpers";
import {
  Button,
  HorizontalFocusGroup,
  VerticalFocusGroup,
} from "../../components";
import "./page.scss";

export default function BigPictureRecompilationDetail() {
  const { objectId = "", slug = "" } = useParams<{
    objectId: string;
    slug: string;
  }>();
  const decodedObjectId = decodeURIComponent(objectId);
  const decodedSlug = decodeURIComponent(slug);

  const { t } = useTranslation("recompilation");
  const { showSuccessToast, showErrorToast } = useBigPictureToast();
  const { updateLibrary } = useLibrary();

  const [details, setDetails] = useState<RecompilationDetails | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [suggestedRom, setSuggestedRom] =
    useState<RecompilationRomSuggestion | null>(null);

  const install = useRecompilationInstall(decodedObjectId, decodedSlug);
  const rom = useRecompilationRom(decodedObjectId, decodedSlug);

  useHeaderTitle(details?.name ?? "Recompilation");

  useEffect(() => {
    if (!rom.state?.handlesRom || rom.state?.romPath) {
      setSuggestedRom(null);
      return;
    }

    let cancelled = false;
    void globalThis.window.electron
      .suggestRecompilationRom({
        objectId: decodedObjectId,
        slug: decodedSlug,
      })
      .then((suggestion) => {
        if (!cancelled) setSuggestedRom(suggestion);
      })
      .catch(() => {});

    return () => {
      cancelled = true;
    };
  }, [decodedObjectId, decodedSlug, rom.state?.handlesRom, rom.state?.romPath]);

  useEffect(() => {
    let cancelled = false;
    setIsLoading(true);
    getRecompilation(decodedObjectId, decodedSlug)
      .then((result) => {
        if (!cancelled) setDetails(result);
      })
      .catch(() => {
        if (!cancelled) setDetails(null);
      })
      .finally(() => {
        if (!cancelled) setIsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [decodedObjectId, decodedSlug]);

  const handlePlay = async (packGameId?: string) => {
    const played = await install.play(packGameId);
    if (played === "already_running") {
      showErrorToast(t("already_running"));
    } else if (!played) {
      showErrorToast(t("play_failed"));
    }
  };

  const handleInstall = async () => {
    const result = await install.install();
    if (!result.ok && result.reason !== "already_installing") {
      showErrorToast(t(getInstallErrorKey(result.reason)));
    } else if (result.ok) {
      updateLibrary();
    }
  };

  const handleClose = async () => {
    const ok = await install.close();
    if (!ok) showErrorToast(t("close_failed"));
  };

  const handleUninstall = async () => {
    const ok = await install.uninstall();
    if (ok) {
      updateLibrary();
      showSuccessToast(t("uninstall"));
    } else {
      showErrorToast(t("uninstall_failed"));
    }
  };

  const handleAdoptFolder = async () => {
    const picked = await globalThis.window.electron.showOpenDialog({
      properties: ["openDirectory"],
    });
    const folder = picked.filePaths?.[0];
    if (!folder || !details) return;

    const result = await install.adopt({
      installDirectory: folder,
      name: details.name,
      iconUrl: details.iconUrl,
      heroImageUrl: details.game.libraryHeroImageUrl,
      logoImageUrl: details.game.logoImageUrl,
      platform: details.game.platform,
    });

    if (result.ok) {
      updateLibrary();
      showSuccessToast(t("adopt_success", { name: details.name }));
    } else {
      showErrorToast(t(getInstallErrorKey(result.reason)));
    }
  };

  const handlePickExecutable = async () => {
    if (!state?.installPath) return;
    const picked = await globalThis.window.electron.showOpenDialog({
      defaultPath: state.installPath,
      properties: ["openFile"],
    });
    const filePath = picked.filePaths?.[0];
    if (!filePath) return;

    const result = await install.updateLaunchConfig({
      executablePath: filePath,
    });
    if (result.ok) {
      showSuccessToast(t("executable_updated"));
    } else {
      showErrorToast(t("install_no_executable"));
    }
  };

  const applyRomPath = async (romPath: string) => {
    const result = await rom.choose("file", romPath);
    if (result.ok) {
      setSuggestedRom(null);
      showSuccessToast(t("rom_saved"));
      await install.refresh();
    } else {
      showErrorToast(t("rom_invalid"));
    }
  };

  const handlePickRom = async () => {
    const isFolder = rom.state?.isFolder ?? false;
    const extensions = (rom.state?.extensions ?? []).map((ext) =>
      ext.replace(/^\./, "")
    );
    const picked = await globalThis.window.electron.showOpenDialog({
      properties: [isFolder ? "openDirectory" : "openFile"],
      ...(!isFolder && extensions.length > 0
        ? {
            filters: [{ name: "ROM", extensions }],
          }
        : {}),
    });
    const romPath = picked.filePaths?.[0];
    if (!romPath) return;
    await applyRomPath(romPath);
  };

  if (isLoading) {
    return (
      <section className="bp-recomp-detail__status">
        {t("catalog_loading")}
      </section>
    );
  }

  if (!details) {
    return (
      <section className="bp-recomp-detail__status">
        {t("catalog_empty")}
      </section>
    );
  }

  const state = install.state;
  const isInstalled = Boolean(state?.installed);
  const progressPct =
    install.progress?.loaded && install.progress.total
      ? Math.round((install.progress.loaded / install.progress.total) * 100)
      : null;

  const sidebarLeft = {
    left: getItemFocusTarget(BIG_PICTURE_SIDEBAR_ITEM_IDS.recompilations),
  };

  return (
    <VerticalFocusGroup regionId="bp-recomp-detail-page" asChild>
      <section className="bp-recomp-detail">
        <div className="bp-recomp-detail__hero">
          {details.game.libraryHeroImageUrl && (
            <img
              src={details.game.libraryHeroImageUrl}
              alt=""
              className="bp-recomp-detail__hero-bg"
            />
          )}
          <div className="bp-recomp-detail__hero-shade" />

          <div className="bp-recomp-detail__hero-content">
            <div className="bp-recomp-detail__identity">
              {details.iconUrl ? (
                <img
                  src={details.iconUrl}
                  alt={details.name}
                  className="bp-recomp-detail__icon"
                />
              ) : (
                <div className="bp-recomp-detail__icon bp-recomp-detail__icon--placeholder">
                  <CpuIcon size={36} />
                </div>
              )}

              <div>
                <div className="bp-recomp-detail__badges">
                  {details.originName && (
                    <span className="bp-recomp-detail__badge">
                      {details.originName}
                    </span>
                  )}
                  <span className="bp-recomp-detail__badge">
                    v{details.version}
                  </span>
                </div>
                <h1>{details.name}</h1>
                <p className="bp-recomp-detail__game-title">
                  {details.game.title}
                </p>
              </div>
            </div>

            {details.blurb && (
              <p className="bp-recomp-detail__blurb">{details.blurb}</p>
            )}

            {rom.state?.handlesRom && (
              <div className="bp-recomp-detail__rom-bar">
                {rom.state.romPath ? (
                  <span className="bp-recomp-detail__rom-pill bp-recomp-detail__rom-pill--ready">
                    <CheckCircleIcon size={16} weight="fill" />
                    ROM : {rom.state.romPath.split(/[\\/]/).pop()}
                  </span>
                ) : suggestedRom?.path ? (
                  <span className="bp-recomp-detail__rom-pill bp-recomp-detail__rom-pill--suggested">
                    <SparkleIcon size={16} weight="fill" />
                    ROM détectée : {suggestedRom.fileName}
                  </span>
                ) : (
                  <span className="bp-recomp-detail__rom-pill">
                    {details.romRequirement || t("rom_required")}
                  </span>
                )}
              </div>
            )}

            {install.isBusy && (
              <div className="bp-recomp-detail__progress">
                <span>
                  {progressPct !== null
                    ? t("downloading_percent", { percent: progressPct })
                    : t("extracting")}
                </span>
                <div className="bp-recomp-detail__progress-bar">
                  <div
                    style={{
                      width: `${progressPct ?? 45}%`,
                    }}
                  />
                </div>
              </div>
            )}

            <HorizontalFocusGroup
              regionId="bp-recompilation-actions"
              className="bp-recomp-detail__actions"
            >
              {install.isRunning ? (
                <Button
                  variant="danger"
                  focusId="bp-recomp-action-stop"
                  focusNavigationOverrides={sidebarLeft}
                  onClick={() => void handleClose()}
                >
                  <StopIcon size={18} weight="fill" />
                  {t("close")}
                </Button>
              ) : isInstalled ? (
                <Button
                  variant="primary"
                  focusId="bp-recomp-action-play"
                  focusNavigationOverrides={sidebarLeft}
                  disabled={install.isBusy || install.isLaunching}
                  onClick={() => void handlePlay()}
                >
                  <PlayIcon size={18} weight="fill" />
                  {t("play")}
                </Button>
              ) : (
                <Button
                  variant="primary"
                  focusId="bp-recomp-action-install"
                  focusNavigationOverrides={sidebarLeft}
                  disabled={install.isBusy}
                  onClick={() => void handleInstall()}
                >
                  <DownloadSimpleIcon size={18} weight="bold" />
                  {t("install")}
                </Button>
              )}

              {isInstalled &&
                state?.version &&
                details.version &&
                state.version !== details.version && (
                  <Button
                    variant="secondary"
                    focusId="bp-recomp-action-update"
                    disabled={install.isBusy}
                    onClick={() => void handleInstall()}
                  >
                    <DownloadSimpleIcon size={18} />
                    {t("update")} (v{details.version})
                  </Button>
                )}

              {rom.state?.handlesRom &&
                suggestedRom?.path &&
                !rom.state.romPath && (
                  <Button
                    variant="secondary"
                    focusId="bp-recomp-action-apply-rom"
                    disabled={install.isBusy}
                    onClick={() => void applyRomPath(suggestedRom.path)}
                  >
                    <SparkleIcon size={18} />
                    {t("use_detected_rom")}
                  </Button>
                )}

              {rom.state?.handlesRom && (
                <Button
                  variant="rounded"
                  focusId="bp-recomp-action-pick-rom"
                  disabled={install.isBusy}
                  onClick={() => void handlePickRom()}
                >
                  <FolderOpenIcon size={18} />
                  {rom.state.romPath ? t("change_rom") : t("choose_rom")}
                </Button>
              )}

              <Button
                variant="rounded"
                focusId="bp-recomp-action-adopt"
                disabled={install.isBusy}
                onClick={() => void handleAdoptFolder()}
              >
                <FolderOpenIcon size={18} />
                {t("import_existing")}
              </Button>

              {isInstalled && (
                <>
                  <Button
                    variant="rounded"
                    focusId="bp-recomp-action-open-folder"
                    onClick={() => void install.openFolder()}
                  >
                    <FolderOpenIcon size={18} />
                    {t("open_folder")}
                  </Button>
                  <Button
                    variant="rounded"
                    focusId="bp-recomp-action-pick-exe"
                    disabled={install.isBusy}
                    onClick={() => void handlePickExecutable()}
                  >
                    <FolderOpenIcon size={18} />
                    {t("choose_executable")}
                  </Button>
                  <Button
                    variant="danger"
                    focusId="bp-recomp-action-uninstall"
                    onClick={() => void handleUninstall()}
                  >
                    <TrashIcon size={18} />
                    {t("uninstall")}
                  </Button>
                </>
              )}

              {details.repository?.url && (
                <Button
                  variant="rounded"
                  focusId="bp-recomp-action-github"
                  onClick={() =>
                    globalThis.window.electron.openExternal(
                      details.repository.url
                    )
                  }
                >
                  <ArrowSquareOutIcon size={18} />
                  GitHub
                </Button>
              )}
            </HorizontalFocusGroup>

            {details.status && (
              <div
                className={`bp-recomp-detail__project-status bp-recomp-detail__project-status--${details.status}`}
              >
                <strong>{t(`status_${details.status}`)}</strong>
                {details.statusNote && <span>{details.statusNote}</span>}
              </div>
            )}

            {(details.packGames?.length ?? 0) > 1 && (
              <div className="bp-recomp-detail__pack">
                <h3>
                  {t("pack_games_title", {
                    count: details.packGames?.length ?? 0,
                  })}
                </h3>
                <HorizontalFocusGroup
                  regionId="bp-recompilation-pack"
                  className="bp-recomp-detail__pack-games"
                >
                  {(details.packGames ?? []).map((game) => (
                    <Button
                      key={game.id}
                      variant="rounded"
                      focusId={`bp-recomp-pack-${game.id}`}
                      disabled={
                        !isInstalled ||
                        install.isRunning ||
                        install.isBusy ||
                        install.isLaunching
                      }
                      onClick={() => void handlePlay(game.id)}
                    >
                      <PlayIcon size={16} weight="fill" />
                      {game.name}
                    </Button>
                  ))}
                </HorizontalFocusGroup>
              </div>
            )}

            <div className="bp-recomp-detail__stats">
              <span>
                <DownloadSimpleIcon size={16} />
                {details.downloadCount.toLocaleString()} {t("downloads")}
              </span>
              {details.stars !== undefined && (
                <span>
                  <StarIcon size={16} />
                  {details.stars.toLocaleString()} {t("stars")}
                </span>
              )}
              {details.license && <span>{details.license}</span>}
            </div>
          </div>
        </div>
      </section>
    </VerticalFocusGroup>
  );
}
