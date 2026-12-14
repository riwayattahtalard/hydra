import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { FileDirectoryIcon, SearchIcon } from "@primer/octicons-react";
import type { CustomGameArtworkCandidate } from "@types";

import { Modal, TextField, Button } from "@renderer/components";
import { useLibrary, useToast } from "@renderer/hooks";
import {
  buildGameDetailsPath,
  getGameTitleFromExecutablePath,
} from "@renderer/helpers";
import { LINUX_GAME_EXECUTABLE_EXTENSIONS } from "@shared";

import "./sidebar-adding-custom-game-modal.scss";

export interface SidebarAddingCustomGameModalProps {
  visible: boolean;
  onClose: () => void;
}

export function SidebarAddingCustomGameModal({
  visible,
  onClose,
}: Readonly<SidebarAddingCustomGameModalProps>) {
  const { t } = useTranslation("sidebar");
  const { updateLibrary } = useLibrary();
  const { showSuccessToast, showErrorToast } = useToast();
  const navigate = useNavigate();

  const [gameName, setGameName] = useState("");
  const [executablePath, setExecutablePath] = useState("");
  const [isAdding, setIsAdding] = useState(false);
  const [artworkCandidates, setArtworkCandidates] = useState<
    CustomGameArtworkCandidate[]
  >([]);
  const [selectedArtwork, setSelectedArtwork] =
    useState<CustomGameArtworkCandidate | null>(null);
  const [isSearchingArtwork, setIsSearchingArtwork] = useState(false);
  const artworkSearchSeqRef = useRef(0);

  const searchArtworkForTitle = async (titleQuery: string) => {
    const trimmed = titleQuery.trim();
    if (trimmed.length < 2) {
      setArtworkCandidates([]);
      setSelectedArtwork(null);
      return;
    }
    const seq = ++artworkSearchSeqRef.current;
    setIsSearchingArtwork(true);
    try {
      const results = await window.electron.searchCustomGameArtwork(trimmed);
      if (seq !== artworkSearchSeqRef.current) return;
      setArtworkCandidates(results);
      setSelectedArtwork((prev) =>
        prev && results.some((item) => item.id === prev.id)
          ? prev
          : (results[0] ?? null)
      );
    } catch {
      if (seq !== artworkSearchSeqRef.current) return;
      setArtworkCandidates([]);
    } finally {
      if (seq === artworkSearchSeqRef.current) {
        setIsSearchingArtwork(false);
      }
    }
  };

  useEffect(() => {
    if (!visible) return;
    const trimmed = gameName.trim();
    if (trimmed.length < 2) {
      setArtworkCandidates([]);
      setSelectedArtwork(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void searchArtworkForTitle(trimmed);
    }, 380);
    return () => window.clearTimeout(timer);
  }, [gameName, visible]);

  const handleSelectExecutable = async () => {
    const filters =
      window.electron.platform === "linux"
        ? [
            {
              name: t("custom_game_modal_executable"),
              extensions: LINUX_GAME_EXECUTABLE_EXTENSIONS,
            },
            { name: t("all_files", { ns: "game_details" }), extensions: ["*"] },
          ]
        : [
            {
              name: t("custom_game_modal_executable"),
              extensions: [
                "exe",
                "msi",
                "bat",
                "cmd",
                "app",
                "deb",
                "rpm",
                "dmg",
              ],
            },
          ];

    const { filePaths } = await window.electron.showOpenDialog({
      properties: ["openFile"],
      filters,
    });

    if (filePaths && filePaths.length > 0) {
      const selectedPath = filePaths[0];
      const previousTitle = executablePath
        ? getGameTitleFromExecutablePath(executablePath)
        : "";

      setExecutablePath(selectedPath);

      if (!gameName.trim() || gameName === previousTitle) {
        setGameName(getGameTitleFromExecutablePath(selectedPath));
      }
    }
  };

  const handleGameNameChange = (event: React.ChangeEvent<HTMLInputElement>) => {
    setGameName(event.target.value);
  };

  const handleAddGame = async () => {
    if (!gameName.trim() || !executablePath.trim()) {
      showErrorToast(t("custom_game_modal_fill_required"));
      return;
    }

    setIsAdding(true);

    try {
      const newGame = await window.electron.addCustomGameToLibrary(
        gameName.trim(),
        executablePath,
        selectedArtwork?.iconUrl ?? "",
        selectedArtwork?.logoImageUrl ?? "",
        selectedArtwork?.libraryHeroImageUrl ?? "",
        selectedArtwork?.coverImageUrl ?? ""
      );

      showSuccessToast(t("custom_game_modal_success"));
      updateLibrary();

      const gameDetailsPath = buildGameDetailsPath({
        shop: "custom",
        objectId: newGame.objectId,
        title: newGame.title,
      });

      navigate(gameDetailsPath);

      setGameName("");
      setExecutablePath("");
      setArtworkCandidates([]);
      setSelectedArtwork(null);
      onClose();
    } catch (error) {
      console.error("Failed to add custom game:", error);
      showErrorToast(
        error instanceof Error ? error.message : t("custom_game_modal_failed")
      );
    } finally {
      setIsAdding(false);
    }
  };

  const handleClose = () => {
    if (!isAdding) {
      setGameName("");
      setExecutablePath("");
      setArtworkCandidates([]);
      setSelectedArtwork(null);
      onClose();
    }
  };

  const isFormValid = gameName.trim() && executablePath.trim();

  return (
    <Modal
      visible={visible}
      title={t("custom_game_modal")}
      description={t("custom_game_modal_description")}
      onClose={handleClose}
    >
      <div className="sidebar-adding-custom-game-modal__container">
        <div className="sidebar-adding-custom-game-modal__form">
          <TextField
            label={t("custom_game_modal_executable_path")}
            placeholder={t("custom_game_modal_select_executable")}
            value={executablePath}
            readOnly
            theme="dark"
            rightContent={
              <Button
                type="button"
                theme="outline"
                onClick={handleSelectExecutable}
                disabled={isAdding}
              >
                <FileDirectoryIcon />
                {t("custom_game_modal_browse")}
              </Button>
            }
          />

          <TextField
            label={t("custom_game_modal_title")}
            placeholder={t("custom_game_modal_enter_title")}
            value={gameName}
            onChange={handleGameNameChange}
            theme="dark"
            disabled={isAdding}
            rightContent={
              <Button
                type="button"
                theme="outline"
                onClick={() => void searchArtworkForTitle(gameName)}
                disabled={
                  isAdding || isSearchingArtwork || gameName.trim().length < 2
                }
              >
                <SearchIcon />
                {isSearchingArtwork ? "..." : "Jaquette"}
              </Button>
            }
          />
        </div>

        {artworkCandidates.length > 0 && (
          <div className="sidebar-adding-custom-game-modal__image-section">
            <div className="sidebar-adding-custom-game-modal__artwork-header">
              <span>Jaquette détectée ({artworkCandidates.length})</span>
              {selectedArtwork && (
                <button
                  type="button"
                  onClick={() => setSelectedArtwork(null)}
                  style={{
                    background: "none",
                    border: "none",
                    color: "inherit",
                    cursor: "pointer",
                    opacity: 0.8,
                    fontSize: "12px",
                  }}
                >
                  Aucune jaquette
                </button>
              )}
            </div>
            <div className="sidebar-adding-custom-game-modal__artwork-grid">
              {artworkCandidates.slice(0, 4).map((candidate) => {
                const thumbUrl =
                  candidate.coverImageUrl ||
                  candidate.libraryImageUrl ||
                  candidate.iconUrl ||
                  candidate.libraryHeroImageUrl ||
                  "";
                const isSelected = selectedArtwork?.id === candidate.id;

                return (
                  <button
                    key={candidate.id}
                    type="button"
                    className={`sidebar-adding-custom-game-modal__artwork-card ${
                      isSelected
                        ? "sidebar-adding-custom-game-modal__artwork-card--selected"
                        : ""
                    }`}
                    onClick={() => setSelectedArtwork(candidate)}
                  >
                    {thumbUrl && (
                      <img
                        className="sidebar-adding-custom-game-modal__artwork-thumb"
                        src={thumbUrl}
                        alt={candidate.title}
                      />
                    )}
                    <span className="sidebar-adding-custom-game-modal__artwork-title">
                      {candidate.title}
                    </span>
                    <span className="sidebar-adding-custom-game-modal__artwork-badge">
                      {candidate.badgeLabel}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        <div className="sidebar-adding-custom-game-modal__actions">
          <Button
            type="button"
            theme="outline"
            onClick={handleClose}
            disabled={isAdding}
          >
            {t("custom_game_modal_cancel")}
          </Button>
          <Button
            type="button"
            theme="primary"
            onClick={handleAddGame}
            disabled={!isFormValid || isAdding}
          >
            {isAdding
              ? t("custom_game_modal_adding")
              : t("custom_game_modal_add")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
