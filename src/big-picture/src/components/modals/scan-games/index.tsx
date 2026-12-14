import {
  ArrowsClockwiseIcon,
  DesktopIcon,
  FolderOpenIcon,
  PlusIcon,
  XIcon,
} from "@phosphor-icons/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { useNavigation } from "../../../hooks";
import {
  Button,
  HorizontalFocusGroup,
  Modal,
  VerticalFocusGroup,
} from "../../common";

import "./styles.scss";

type ScanMode = "automatic" | "manual";

interface FoundGame {
  title: string;
  executablePath: string;
  iconUrl: string | null;
}

interface AmbiguousChoice {
  objectId: string;
  title: string;
  iconUrl: string | null;
}

interface AmbiguousMatch {
  executablePath: string;
  choices: AmbiguousChoice[];
}

interface ScanResult {
  linkedGames: FoundGame[];
  addedGames: FoundGame[];
  ambiguousMatches: AmbiguousMatch[];
  total: number;
}

export interface ScanGamesModalProps {
  visible: boolean;
  onClose: () => void;
  onScanComplete?: () => void;
}

const BP_SCAN_CONTENT_REGION_ID = "bp-scan-games-modal-content";
const BP_SCAN_MODE_REGION_ID = "bp-scan-games-modal-mode";
const BP_SCAN_ACTIONS_REGION_ID = "bp-scan-games-modal-actions";
const BP_SCAN_PRIMARY_BUTTON_ID = "bp-scan-games-modal-primary-btn";

export function ScanGamesModal({
  visible,
  onClose,
  onScanComplete,
}: Readonly<ScanGamesModalProps>) {
  const { t } = useTranslation("header");
  const { setFocus } = useNavigation();

  const isWindows = globalThis.window.electron.platform === "win32";
  const [scanMode, setScanMode] = useState<ScanMode>(
    isWindows ? "automatic" : "manual"
  );
  const [selectedFolders, setSelectedFolders] = useState<string[]>([]);
  const [isScanning, setIsScanning] = useState(false);
  const [scanResult, setScanResult] = useState<ScanResult | null>(null);
  const [pending, setPending] = useState<AmbiguousMatch[]>([]);
  const [picks, setPicks] = useState<Record<string, string>>({});
  const [resolvedGames, setResolvedGames] = useState<FoundGame[]>([]);
  const [isResolving, setIsResolving] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const requestIdRef = useRef<string | null>(null);

  const isManualMode = !isWindows || scanMode === "manual";
  const requiresFolderSelection = isManualMode && selectedFolders.length === 0;

  useEffect(() => {
    if (!visible) return;
    const frameId = globalThis.window.requestAnimationFrame(() => {
      setFocus(BP_SCAN_PRIMARY_BUTTON_ID);
    });
    return () => {
      globalThis.window.cancelAnimationFrame(frameId);
    };
  }, [isScanning, scanResult, setFocus, visible]);

  const handleClose = useCallback(() => {
    if (isScanning && requestIdRef.current) {
      void globalThis.window.electron.cancelScanInstalledGames(
        requestIdRef.current
      );
    }
    setScanResult(null);
    setPending([]);
    setPicks({});
    setResolvedGames([]);
    setErrorMessage(null);
    onClose();
  }, [isScanning, onClose]);

  const handleAddFolder = async () => {
    const picked = await globalThis.window.electron.showOpenDialog({
      properties: ["openDirectory", "multiSelections"],
    });
    if (picked.canceled || !picked.filePaths?.length) return;
    setSelectedFolders((prev) => [
      ...prev,
      ...picked.filePaths.filter((folder) => !prev.includes(folder)),
    ]);
  };

  const handleRemoveFolder = (folder: string) => {
    setSelectedFolders((prev) => prev.filter((entry) => entry !== folder));
  };

  const handleAddCustomExecutable = async () => {
    const picked = await globalThis.window.electron.showOpenDialog({
      properties: ["openFile"],
      ...(isWindows
        ? { filters: [{ name: "Executables", extensions: ["exe"] }] }
        : {}),
    });
    const exePath = picked.filePaths?.[0];
    if (!exePath) return;

    const segments = exePath.split(/[\\/]/).filter(Boolean);
    const baseName = (segments.at(-1) ?? "Game").replace(/\.[^/.]+$/, "");
    const parentName = segments.at(-2) ?? "";
    const genericNames = new Set(["bin", "win64", "win32", "game", "release"]);
    const derivedTitle =
      parentName &&
      !genericNames.has(parentName.toLowerCase()) &&
      baseName.length <= 6
        ? parentName
        : baseName;

    try {
      const candidates = await globalThis.window.electron
        .searchCustomGameArtwork(derivedTitle)
        .catch(() => []);
      const topArtwork = candidates[0];
      const added = await globalThis.window.electron.addCustomGameToLibrary(
        derivedTitle,
        exePath,
        topArtwork?.iconUrl ?? undefined,
        topArtwork?.logoImageUrl ?? undefined,
        topArtwork?.libraryHeroImageUrl ?? undefined,
        topArtwork?.coverImageUrl ?? undefined
      );
      setScanResult({
        linkedGames: [],
        addedGames: [
          {
            title: added.title,
            executablePath: exePath,
            iconUrl: topArtwork?.coverImageUrl ?? added.iconUrl ?? null,
          },
        ],
        ambiguousMatches: [],
        total: 1,
      });
      onScanComplete?.();
    } catch {
      setErrorMessage(t("scan_games_no_results"));
    }
  };

  const handleStartScan = async () => {
    if (isScanning || requiresFolderSelection) return;
    const requestId = globalThis.crypto.randomUUID();
    requestIdRef.current = requestId;
    setIsScanning(true);
    setScanResult(null);
    setPending([]);
    setPicks({});
    setResolvedGames([]);
    setErrorMessage(null);

    try {
      const result = await globalThis.window.electron.scanInstalledGames(
        isManualMode ? selectedFolders : [],
        !isManualMode,
        true,
        requestId
      );
      setScanResult(result);
      setPending(result.ambiguousMatches);
      onScanComplete?.();
    } catch {
      setErrorMessage(t("scan_games_no_results"));
    } finally {
      setIsScanning(false);
      requestIdRef.current = null;
    }
  };

  const handleCancelScan = () => {
    if (requestIdRef.current) {
      void globalThis.window.electron.cancelScanInstalledGames(
        requestIdRef.current
      );
    }
  };

  const handleConfirmPicks = async () => {
    setIsResolving(true);
    try {
      const added = await globalThis.window.electron
        .addScannedGames(
          Object.entries(picks).map(([executablePath, objectId]) => ({
            objectId,
            executablePath,
          }))
        )
        .catch(() => []);
      setResolvedGames(added);
      onScanComplete?.();
    } finally {
      setIsResolving(false);
      setPending([]);
    }
  };

  const addedGames = [...(scanResult?.addedGames ?? []), ...resolvedGames];
  const linkedGames = scanResult?.linkedGames ?? [];
  const totalFound = addedGames.length + linkedGames.length;

  const addedText = t("scan_games_result_added", { count: addedGames.length });
  const linkedText = t("scan_games_result_linked", {
    count: linkedGames.length,
  });
  const resultSummary =
    addedGames.length === 0
      ? linkedText
      : linkedGames.length === 0
        ? addedText
        : t("scan_games_result_summary", {
            added: addedText,
            linked: linkedText,
          });

  return (
    <Modal
      visible={visible}
      onClose={handleClose}
      title={t("scan_games_title")}
      initialFocusId={BP_SCAN_PRIMARY_BUTTON_ID}
      closeOnBackdrop={!isScanning}
      closeOnEscape={!isScanning}
      busy={isScanning || isResolving}
    >
      <VerticalFocusGroup
        regionId={BP_SCAN_CONTENT_REGION_ID}
        className="bp-scan-games-modal"
      >
        {!scanResult && !isScanning && (
          <>
            <p className="bp-scan-games-modal__description">
              {t("scan_games_description")}
            </p>

            {isWindows && (
              <HorizontalFocusGroup
                regionId={BP_SCAN_MODE_REGION_ID}
                className="bp-scan-games-modal__mode-toggle"
              >
                <Button
                  variant={scanMode === "automatic" ? "primary" : "secondary"}
                  onClick={() => setScanMode("automatic")}
                >
                  {t("scan_games_mode_automatic")}
                </Button>
                <Button
                  variant={scanMode === "manual" ? "primary" : "secondary"}
                  onClick={() => setScanMode("manual")}
                >
                  {t("scan_games_mode_manual")}
                </Button>
              </HorizontalFocusGroup>
            )}

            {isManualMode && (
              <div className="bp-scan-games-modal__folders">
                <div className="bp-scan-games-modal__folders-header">
                  <span className="bp-scan-games-modal__folders-title">
                    {t("scan_games_folders_title")}
                  </span>
                  <Button
                    variant="secondary"
                    icon={<FolderOpenIcon size={18} />}
                    onClick={() => {
                      void handleAddFolder();
                    }}
                  >
                    {t("scan_games_add_folder")}
                  </Button>
                </div>

                {selectedFolders.length > 0 ? (
                  <ul className="bp-scan-games-modal__folders-list">
                    {selectedFolders.map((folder) => (
                      <li
                        key={folder}
                        className="bp-scan-games-modal__folder-item"
                      >
                        <span className="bp-scan-games-modal__folder-path">
                          {folder}
                        </span>
                        <Button
                          variant="secondary"
                          size="icon"
                          aria-label={t("scan_games_remove_folder")}
                          onClick={() => handleRemoveFolder(folder)}
                        >
                          <XIcon size={16} />
                        </Button>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p className="bp-scan-games-modal__folders-hint">
                    {t("scan_games_folders_hint_manual")}
                  </p>
                )}
              </div>
            )}

            {errorMessage && (
              <p className="bp-scan-games-modal__error">{errorMessage}</p>
            )}

            <HorizontalFocusGroup
              regionId={BP_SCAN_ACTIONS_REGION_ID}
              className="bp-scan-games-modal__actions"
            >
              <Button variant="secondary" onClick={handleClose}>
                {t("scan_games_cancel")}
              </Button>
              <Button
                variant="secondary"
                icon={<PlusIcon size={18} />}
                onClick={() => {
                  void handleAddCustomExecutable();
                }}
              >
                {t("add_game")} (.exe)
              </Button>
              <Button
                variant="primary"
                focusId={BP_SCAN_PRIMARY_BUTTON_ID}
                disabled={requiresFolderSelection}
                icon={<ArrowsClockwiseIcon size={18} />}
                onClick={() => {
                  void handleStartScan();
                }}
              >
                {t("scan_games_start")}
              </Button>
            </HorizontalFocusGroup>
          </>
        )}

        {isScanning && !scanResult && (
          <>
            <div className="bp-scan-games-modal__scanning">
              <ArrowsClockwiseIcon
                size={32}
                className="bp-scan-games-modal__spinner"
              />
              <p className="bp-scan-games-modal__summary">
                {t("scan_games_in_progress")}
              </p>
              <p className="bp-scan-games-modal__description">
                {t("scan_games_in_progress_hint")}
              </p>
            </div>
            <HorizontalFocusGroup
              regionId={BP_SCAN_ACTIONS_REGION_ID}
              className="bp-scan-games-modal__actions"
            >
              <Button
                variant="secondary"
                focusId={BP_SCAN_PRIMARY_BUTTON_ID}
                onClick={handleCancelScan}
              >
                {t("scan_games_cancel_scan")}
              </Button>
            </HorizontalFocusGroup>
          </>
        )}

        {scanResult && pending.length > 0 && (
          <div className="bp-scan-games-modal__ambiguous">
            <p className="bp-scan-games-modal__summary">
              {t("scan_games_ambiguous_title", { count: pending.length })}
            </p>
            <p className="bp-scan-games-modal__description">
              {t("scan_games_ambiguous_hint")}
            </p>

            <ul className="bp-scan-games-modal__ambiguous-list">
              {pending.map((match) => (
                <li
                  key={match.executablePath}
                  className="bp-scan-games-modal__ambiguous-item"
                >
                  <span className="bp-scan-games-modal__game-path">
                    {match.executablePath}
                  </span>
                  <div className="bp-scan-games-modal__ambiguous-choices">
                    {match.choices.map((choice) => (
                      <Button
                        key={choice.objectId}
                        variant={
                          picks[match.executablePath] === choice.objectId
                            ? "primary"
                            : "secondary"
                        }
                        onClick={() =>
                          setPicks((prev) => ({
                            ...prev,
                            [match.executablePath]: choice.objectId,
                          }))
                        }
                      >
                        {choice.title}
                      </Button>
                    ))}
                  </div>
                </li>
              ))}
            </ul>

            <HorizontalFocusGroup
              regionId={BP_SCAN_ACTIONS_REGION_ID}
              className="bp-scan-games-modal__actions"
            >
              <Button
                variant="secondary"
                disabled={isResolving}
                onClick={() => setPending([])}
              >
                {t("scan_games_ambiguous_skip")}
              </Button>
              <Button
                variant="primary"
                focusId={BP_SCAN_PRIMARY_BUTTON_ID}
                loading={isResolving}
                disabled={Object.keys(picks).length === 0}
                onClick={() => {
                  void handleConfirmPicks();
                }}
              >
                {t("scan_games_ambiguous_confirm")}
              </Button>
            </HorizontalFocusGroup>
          </div>
        )}

        {scanResult && pending.length === 0 && (
          <>
            {totalFound > 0 ? (
              <>
                <p className="bp-scan-games-modal__summary">{resultSummary}</p>
                <ul className="bp-scan-games-modal__games-list">
                  {[...addedGames, ...linkedGames].map((game) => (
                    <li
                      key={`${game.title}:${game.executablePath}`}
                      className="bp-scan-games-modal__game-item"
                    >
                      {game.iconUrl ? (
                        <img
                          src={game.iconUrl}
                          alt=""
                          className="bp-scan-games-modal__game-icon"
                        />
                      ) : (
                        <span className="bp-scan-games-modal__game-icon bp-scan-games-modal__game-icon--empty">
                          <DesktopIcon size={18} />
                        </span>
                      )}
                      <span className="bp-scan-games-modal__game-info">
                        <span className="bp-scan-games-modal__game-title">
                          {game.title}
                        </span>
                        <span className="bp-scan-games-modal__game-path">
                          {game.executablePath}
                        </span>
                      </span>
                    </li>
                  ))}
                </ul>
              </>
            ) : (
              <p className="bp-scan-games-modal__description">
                {t("scan_games_no_results")}
              </p>
            )}

            <HorizontalFocusGroup
              regionId={BP_SCAN_ACTIONS_REGION_ID}
              className="bp-scan-games-modal__actions"
            >
              <Button variant="secondary" onClick={() => setScanResult(null)}>
                {t("scan_games_scan_again")}
              </Button>
              <Button
                variant="primary"
                focusId={BP_SCAN_PRIMARY_BUTTON_ID}
                onClick={handleClose}
              >
                {t("scan_games_close")}
              </Button>
            </HorizontalFocusGroup>
          </>
        )}
      </VerticalFocusGroup>
    </Modal>
  );
}
