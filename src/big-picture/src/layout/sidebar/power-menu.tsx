import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowClockwiseIcon,
  CaretRightIcon,
  MoonIcon,
  PowerIcon,
  SignOutIcon,
  XCircleIcon,
} from "@phosphor-icons/react";
import type { SystemPowerAction } from "@types";
import { FocusItem, Modal, VerticalFocusGroup } from "../../components/common";
import { ConfirmationModal } from "../../components/modals";
import { IS_DESKTOP } from "../../constants";
import { useBigPictureToast } from "../../hooks";
import "./power-menu.scss";

const POWER_OPTIONS = [
  { action: "suspend", key: "suspend", icon: MoonIcon },
  { action: "restart", key: "restart", icon: ArrowClockwiseIcon },
  { action: "power-off", key: "power_off", icon: PowerIcon },
] as const;

interface PowerMenuProps {
  visible: boolean;
  onClose: () => void;
  onExitBigPicture: () => void;
}

export function PowerMenu({
  visible,
  onClose,
  onExitBigPicture,
}: Readonly<PowerMenuProps>) {
  const [selectedAction, setSelectedAction] =
    useState<SystemPowerAction | null>(null);
  const [loading, setLoading] = useState(false);
  const [confirmQuit, setConfirmQuit] = useState(false);
  const pendingRef = useRef(false);
  const { showErrorToast } = useBigPictureToast();
  const { t } = useTranslation("big_picture_power");
  const selectedOption = POWER_OPTIONS.find(
    (option) => option.action === selectedAction
  );
  const canControlSystem =
    IS_DESKTOP &&
    ["win32", "linux", "darwin"].includes(globalThis.window.electron.platform);

  const closeConfirmation = () => {
    if (!pendingRef.current) setSelectedAction(null);
  };

  const confirmAction = async () => {
    if (!selectedAction || !canControlSystem || pendingRef.current) return;

    pendingRef.current = true;
    setLoading(true);
    try {
      await globalThis.window.electron.executeSystemPowerAction(selectedAction);
      setSelectedAction(null);
      onClose();
    } catch {
      setSelectedAction(null);
      showErrorToast(t("error_title"), {
        message: t("error_message"),
      });
    } finally {
      pendingRef.current = false;
      setLoading(false);
    }
  };

  return (
    <>
      <Modal
        visible={visible}
        onClose={() => {
          if (selectedAction || confirmQuit || pendingRef.current) return;
          onClose();
        }}
        title={t("title")}
        description={t("description")}
        initialFocusId="big-picture-power-exit"
        className="power-menu"
        backdropClassName="power-menu-backdrop"
        closeOnBackdrop={false}
      >
        <VerticalFocusGroup
          regionId="big-picture-power-options"
          className="power-menu__options"
          style={{ gap: 4 }}
        >
          <PowerMenuOption
            focusId="big-picture-power-exit"
            label={t("exit_label")}
            subtitle={t("exit_subtitle")}
            icon={SignOutIcon}
            onClick={() => {
              onClose();
              onExitBigPicture();
            }}
          />
          <PowerMenuOption
            focusId="big-picture-power-quit"
            label={t("quit_label")}
            subtitle={t("quit_subtitle")}
            icon={XCircleIcon}
            disabled={!IS_DESKTOP}
            onClick={() => setConfirmQuit(true)}
          />
          {POWER_OPTIONS.map((option) => (
            <PowerMenuOption
              key={option.action}
              focusId={`big-picture-power-${option.action}`}
              label={t(`${option.key}_label`)}
              subtitle={t(`${option.key}_subtitle`)}
              icon={option.icon}
              danger={option.action === "power-off"}
              disabled={!canControlSystem}
              onClick={() => setSelectedAction(option.action)}
            />
          ))}
        </VerticalFocusGroup>
      </Modal>
      {confirmQuit && (
        <ConfirmationModal
          visible={visible}
          title={t("quit_title")}
          description={t("quit_description")}
          confirmLabel={t("quit_label")}
          onClose={() => setConfirmQuit(false)}
          onConfirm={() => {
            void globalThis.window.electron.quitHydra();
          }}
          danger
          backdropClassName="power-menu-confirmation-backdrop"
        />
      )}
      {selectedOption && (
        <ConfirmationModal
          visible={visible}
          title={t(`${selectedOption.key}_title`)}
          description={t(`${selectedOption.key}_description`)}
          confirmLabel={t(`${selectedOption.key}_label`)}
          onClose={closeConfirmation}
          onConfirm={confirmAction}
          loading={loading}
          danger={selectedAction !== "suspend"}
          backdropClassName="power-menu-confirmation-backdrop"
        />
      )}
    </>
  );
}

function PowerMenuOption({
  focusId,
  label,
  subtitle,
  icon: Icon,
  disabled = false,
  danger = false,
  onClick,
}: Readonly<{
  focusId: string;
  label: string;
  subtitle: string;
  icon: typeof PowerIcon;
  disabled?: boolean;
  danger?: boolean;
  onClick: () => void;
}>) {
  return (
    <FocusItem
      id={focusId}
      navigationState={disabled ? "disabled" : "active"}
      actions={{ primary: onClick }}
      asChild
    >
      <button
        type="button"
        className="power-menu__option"
        data-danger={danger || undefined}
        disabled={disabled}
        onClick={onClick}
        aria-label={label}
        aria-describedby={`${focusId}-description`}
      >
        <span className="power-menu__icon" aria-hidden="true">
          <Icon size={22} />
        </span>
        <span className="power-menu__copy">
          <span className="power-menu__label">{label}</span>
          <span className="power-menu__subtitle" id={`${focusId}-description`}>
            {subtitle}
          </span>
        </span>
        <CaretRightIcon className="power-menu__chevron" size={16} aria-hidden />
      </button>
    </FocusItem>
  );
}
