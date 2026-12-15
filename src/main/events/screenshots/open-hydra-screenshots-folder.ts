import { openHydraScreenshotsFolder } from "@main/services/screenshots/hydra-window-capture";
import { registerEvent } from "../register-event";

registerEvent("openHydraScreenshotsFolder", () => openHydraScreenshotsFolder());
