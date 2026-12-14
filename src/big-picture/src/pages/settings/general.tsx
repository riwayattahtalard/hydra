import "./general.scss";

import {
  ArrowsClockwiseIcon,
  CopyIcon,
  FolderOpenIcon,
} from "@phosphor-icons/react";
import { useState } from "react";
import { Button, HorizontalFocusGroup } from "../../components";
import { useBigPictureToast } from "../../hooks";
import { BehaviorSection } from "./behavior-section";
import { DownloadDirectoriesSection } from "./download-directories-section";
import { LanguageSection } from "./language-section";
import { SettingsSection } from "./settings-section";

interface SettingsSectionProps {
  className?: string;
}

export function GeneralSettingsSection({
  className,
}: Readonly<SettingsSectionProps>) {
  const { showSuccessToast, showErrorToast } = useBigPictureToast();
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateStatus, setUpdateStatus] = useState<string | null>(null);

  const handleCheckUpdates = async () => {
    setCheckingUpdates(true);
    setUpdateStatus(null);
    try {
      const result =
        await globalThis.window.electron.checkForUpdatesWithStatus();
      if (result.status === "available") {
        setUpdateStatus(
          `Update available: v${result.latestVersion} (current v${result.currentVersion})`
        );
      } else if (result.status === "up-to-date") {
        setUpdateStatus(`Up to date (v${result.currentVersion})`);
      } else if (result.status === "dev") {
        setUpdateStatus(`Development build (v${result.currentVersion})`);
      } else {
        setUpdateStatus(result.message || "Update check failed.");
      }
    } catch {
      setUpdateStatus("Update check failed.");
    } finally {
      setCheckingUpdates(false);
    }
  };

  const handleOpenLogs = async () => {
    await globalThis.window.electron.openLogsFolder().catch(() => {});
  };

  const handleCopyDiagnostics = async () => {
    try {
      const { summaryText } =
        await globalThis.window.electron.getDiagnosticsSummary();
      await globalThis.window.electron.clipboard.writeText(summaryText);
      showSuccessToast("Diagnostics copied to clipboard");
    } catch {
      showErrorToast("Failed to copy diagnostics");
    }
  };

  return (
    <div
      className={
        className
          ? `general-settings-section ${className}`
          : "general-settings-section"
      }
    >
      <DownloadDirectoriesSection />
      <LanguageSection />
      <BehaviorSection />
      <SettingsSection
        title="Updates & Diagnostics"
        description="Check for updates from riwayattahtalard/hydra or inspect logs."
      >
        <div className="general-settings-section__diagnostics">
          <HorizontalFocusGroup
            regionId="general-settings-diagnostics-actions"
            className="general-settings-section__diagnostics-actions"
          >
            <Button
              variant="secondary"
              focusId="bp-settings-check-updates"
              loading={checkingUpdates}
              icon={<ArrowsClockwiseIcon size={18} />}
              onClick={() => void handleCheckUpdates()}
            >
              Check for Updates
            </Button>

            <Button
              variant="secondary"
              focusId="bp-settings-open-logs"
              icon={<FolderOpenIcon size={18} />}
              onClick={() => void handleOpenLogs()}
            >
              Open Logs
            </Button>

            <Button
              variant="secondary"
              focusId="bp-settings-copy-diagnostics"
              icon={<CopyIcon size={18} />}
              onClick={() => void handleCopyDiagnostics()}
            >
              Copy Diagnostics
            </Button>
          </HorizontalFocusGroup>

          {updateStatus && (
            <p className="general-settings-section__diagnostics-status">
              {updateStatus}
            </p>
          )}
        </div>
      </SettingsSection>
    </div>
  );
}
