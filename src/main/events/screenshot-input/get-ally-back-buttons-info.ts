import { ScreenshotInputService } from "@main/services/screenshot-input";
import { registerEvent } from "../register-event";

const getAllyBackButtonsInfo = () =>
  ScreenshotInputService.getAllyBackButtonsInfo();

registerEvent("getAllyBackButtonsInfo", getAllyBackButtonsInfo);
