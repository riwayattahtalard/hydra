import type {
  AllyBackButtonAction,
  AllyBackButtonConfig,
  AllyBackButtonId,
  AllyBackButtonKey,
  AllyBackButtonsConfig,
  UserPreferences,
} from "@types";

/** Actions a ROG Ally M1/M2 back-button press can run. */
export const ALLY_BACK_BUTTON_ACTIONS: readonly AllyBackButtonAction[] = [
  "none",
  "screenshot",
  "quitGame",
  "openHydra",
  "openBigPicture",
];

export const ALLY_BACK_BUTTON_IDS: readonly AllyBackButtonId[] = ["m1", "m2"];

/**
 * Windows scan code of each key Armoury Crate can send. Armoury Crate sends
 * the US-layout key position, so on AZERTY ";" types "m" and "/" types "!".
 */
export const ALLY_BACK_BUTTON_KEY_SCAN_CODES: Readonly<
  Record<AllyBackButtonKey, number | null>
> = {
  original: null,
  semicolon: 0x27,
  slash: 0x35,
  f11: 0x57,
  f12: 0x58,
  scrollLock: 0x46,
  insert: 0xe052,
};

export const ALLY_BACK_BUTTON_KEYS = Object.keys(
  ALLY_BACK_BUTTON_KEY_SCAN_CODES
) as AllyBackButtonKey[];

export const DEFAULT_ALLY_BACK_BUTTON: AllyBackButtonConfig = {
  key: "original",
  shortPress: "screenshot",
  longPress: "none",
};

const pick = <T extends string>(
  values: readonly T[],
  value: unknown,
  fallback: T
): T => values.find((candidate) => candidate === value) ?? fallback;

export const normalizeAllyBackButtons = (
  value: UserPreferences["allyBackButtons"]
): AllyBackButtonsConfig => {
  const resolve = (id: AllyBackButtonId): AllyBackButtonConfig => ({
    key: pick(ALLY_BACK_BUTTON_KEYS, value?.[id]?.key, "original"),
    shortPress: pick(
      ALLY_BACK_BUTTON_ACTIONS,
      value?.[id]?.shortPress,
      DEFAULT_ALLY_BACK_BUTTON.shortPress
    ),
    longPress: pick(
      ALLY_BACK_BUTTON_ACTIONS,
      value?.[id]?.longPress,
      DEFAULT_ALLY_BACK_BUTTON.longPress
    ),
  });
  return { m1: resolve("m1"), m2: resolve("m2") };
};

export const isSameAllyBackButtons = (
  left: AllyBackButtonsConfig,
  right: AllyBackButtonsConfig
) =>
  ALLY_BACK_BUTTON_IDS.every(
    (id) =>
      left[id].key === right[id].key &&
      left[id].shortPress === right[id].shortPress &&
      left[id].longPress === right[id].longPress
  );

/**
 * M1 and M2 send the same ASUS report: when neither is remapped to a key,
 * Hydra cannot tell them apart and every press counts as M1.
 */
export const canTellAllyBackButtonsApart = (buttons: AllyBackButtonsConfig) =>
  buttons.m1.key !== "original" || buttons.m2.key !== "original";
