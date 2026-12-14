import type {
  RecompilationDetails,
  RecompilationReadme,
  RecompilationReleases,
  RecompilationSummary,
} from "@types";
import { isExtendedRecompilationObjectId } from "@shared";

const gamePath = (objectId: string) =>
  `/games/launchbox/${encodeURIComponent(objectId)}/recompilations`;

const portPath = (objectId: string, slug: string) =>
  `${gamePath(objectId)}/${encodeURIComponent(slug)}`;

export const getGameRecompilations = (objectId: string) => {
  if (isExtendedRecompilationObjectId(objectId)) {
    return Promise.resolve([] as RecompilationSummary[]);
  }
  return window.electron.hydraApi.get<RecompilationSummary[]>(
    gamePath(objectId),
    {
      needsAuth: false,
    }
  );
};

export const getRecompilation = async (objectId: string, slug: string) => {
  if (isExtendedRecompilationObjectId(objectId)) {
    const details = await window.electron.getExtendedRecompilationDetails(slug);
    if (!details) throw new Error("Extended recompilation not found");
    return details;
  }
  return window.electron.hydraApi.get<RecompilationDetails>(
    portPath(objectId, slug),
    {
      needsAuth: false,
    }
  );
};

export const getRecompilationReadme = async (
  objectId: string,
  slug: string,
  language: string
) => {
  if (isExtendedRecompilationObjectId(objectId)) {
    const readme = await window.electron.getExtendedRecompilationReadme(slug);
    if (!readme) throw new Error("Extended recompilation README not found");
    return readme;
  }
  return window.electron.hydraApi.get<RecompilationReadme>(
    `${portPath(objectId, slug)}/readme`,
    { params: { language }, needsAuth: false }
  );
};

export const getRecompilationReleases = (objectId: string, slug: string) => {
  if (isExtendedRecompilationObjectId(objectId)) {
    return window.electron.getExtendedRecompilationReleases(slug);
  }
  return window.electron.hydraApi.get<RecompilationReleases>(
    `${portPath(objectId, slug)}/releases`,
    { needsAuth: false }
  );
};

export const buildRecompilationPath = (objectId: string, slug: string) =>
  `/recompilation/${encodeURIComponent(objectId)}/${encodeURIComponent(slug)}`;
