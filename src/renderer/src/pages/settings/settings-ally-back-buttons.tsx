import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { CheckboxField, SelectField } from "@renderer/components";
import {
  ALLY_BACK_BUTTON_ACTIONS,
  ALLY_BACK_BUTTON_IDS,
  ALLY_BACK_BUTTON_KEYS,
  canTellAllyBackButtonsApart,
} from "@shared";
import type {
  AllyBackButtonConfig,
  AllyBackButtonId,
  AllyBackButtonsConfig,
  UserPreferences,
} from "@types";

export interface AllyBackButtonsValues {
  backButtonsEnabled: boolean;
  backButtons: AllyBackButtonsConfig;
}

export interface SettingsAllyBackButtonsProps {
  values: AllyBackButtonsValues;
  disabled: boolean;
  onChange: (
    values: Partial<AllyBackButtonsValues>,
    preferences: Partial<UserPreferences>
  ) => void;
}

/** ROG Ally M1/M2 settings, shown only when this machine has them. */
export function SettingsAllyBackButtons({
  values,
  disabled,
  onChange,
}: Readonly<SettingsAllyBackButtonsProps>) {
  const { t } = useTranslation("settings");
  const [detected, setDetected] = useState(false);

  useEffect(() => {
    let cancelled = false;
    window.electron
      .getAllyBackButtonsInfo()
      .then((info) => {
        if (!cancelled) setDetected(info.detected);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  if (!detected) return null;

  const actionOptions = ALLY_BACK_BUTTON_ACTIONS.map((action) => ({
    key: action,
    value: action,
    label: t(`ally_back_buttons_action_${action}`),
  }));
  const keyOptions = ALLY_BACK_BUTTON_KEYS.map((key) => ({
    key,
    value: key,
    label: t(`ally_back_buttons_key_${key}`),
  }));
  const fieldsDisabled = disabled || !values.backButtonsEnabled;

  const updateButton = (
    id: AllyBackButtonId,
    change: Partial<AllyBackButtonConfig>
  ) => {
    const backButtons = {
      ...values.backButtons,
      [id]: { ...values.backButtons[id], ...change },
    };
    onChange({ backButtons }, { allyBackButtons: backButtons });
  };

  const findOption = <T extends string>(options: readonly T[], value: string) =>
    options.find((option) => option === value);

  return (
    <>
      <CheckboxField
        label={t("screenshots_back_buttons_enable")}
        checked={values.backButtonsEnabled}
        disabled={disabled}
        onChange={() =>
          onChange(
            { backButtonsEnabled: !values.backButtonsEnabled },
            { screenshotBackButtonsEnabled: !values.backButtonsEnabled }
          )
        }
      />

      {ALLY_BACK_BUTTON_IDS.map((id) => {
        const button = values.backButtons[id];
        const label = id.toUpperCase();
        return (
          <div key={id} className="settings-screenshots__ally-button">
            <SelectField
              className="settings-screenshots__select"
              label={t("ally_back_buttons_key", { button: label })}
              value={button.key}
              options={keyOptions}
              disabled={fieldsDisabled}
              onChange={(event) => {
                const key = findOption(
                  ALLY_BACK_BUTTON_KEYS,
                  event.target.value
                );
                if (key) updateButton(id, { key });
              }}
            />
            <SelectField
              className="settings-screenshots__select"
              label={t("ally_back_buttons_short_press", { button: label })}
              value={button.shortPress}
              options={actionOptions}
              disabled={fieldsDisabled}
              onChange={(event) => {
                const shortPress = findOption(
                  ALLY_BACK_BUTTON_ACTIONS,
                  event.target.value
                );
                if (shortPress) updateButton(id, { shortPress });
              }}
            />
            <SelectField
              className="settings-screenshots__select"
              label={t("ally_back_buttons_long_press", { button: label })}
              value={button.longPress}
              options={actionOptions}
              disabled={fieldsDisabled}
              onChange={(event) => {
                const longPress = findOption(
                  ALLY_BACK_BUTTON_ACTIONS,
                  event.target.value
                );
                if (longPress) updateButton(id, { longPress });
              }}
            />
          </div>
        );
      })}

      <small className="settings-screenshots__hint">
        {t(
          canTellAllyBackButtonsApart(values.backButtons)
            ? "screenshots_back_buttons_hint"
            : "screenshots_back_buttons_same_signal_hint"
        )}
      </small>
    </>
  );
}
