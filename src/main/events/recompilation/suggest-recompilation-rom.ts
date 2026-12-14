import { registerEvent } from "../register-event";
import { suggestRecompilationRom } from "./recompilation-rom";

registerEvent(
  "suggestRecompilationRom",
  (_event: Electron.IpcMainInvokeEvent, ref: unknown) =>
    suggestRecompilationRom(ref)
);
