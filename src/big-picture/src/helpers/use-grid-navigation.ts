import { useEffect, useState } from "react";
import type { FocusOverrides } from "../services";
import {
  getActivePositionsInRegion,
  getCatalogueFocusPosition,
  getClosestPositionInDirection,
} from "../pages/catalogue/navigation-geometry";
import {
  getClosestItemByCenterX,
  groupItemsIntoRows,
} from "./row-navigation-utils";

interface GridItemPosition {
  id: string;
  rect: DOMRect;
  top: number;
  left: number;
  centerX: number;
}

interface UseGridNavigationOptions {
  itemIds: string[];
  sidebarItemId: string;
  aboveRegionIds?: string[];
  belowItemIds?: string[];
}

export function useGridNavigationOverrides({
  itemIds,
  sidebarItemId,
  aboveRegionIds = [],
  belowItemIds = [],
}: UseGridNavigationOptions): Record<string, FocusOverrides> {
  const [overridesByItemId, setOverridesByItemId] = useState<
    Record<string, FocusOverrides>
  >({});

  const itemIdsKey = itemIds.join("\u0000");
  const aboveKey = aboveRegionIds.join("\u0000");
  const belowKey = belowItemIds.join("\u0000");

  useEffect(() => {
    const ids = itemIdsKey ? itemIdsKey.split("\u0000") : [];
    const aboveRegions = aboveKey ? aboveKey.split("\u0000") : [];
    const belowCandidates = belowKey ? belowKey.split("\u0000") : [];

    if (ids.length === 0) {
      setOverridesByItemId({});
      return;
    }

    let frameId = 0;
    const resizeObserver = new ResizeObserver(() => scheduleCompute());
    const mutationObserver = new MutationObserver(() => scheduleCompute());

    const computeOverrides = () => {
      const positions: GridItemPosition[] = ids
        .map((id) => getCatalogueFocusPosition(id))
        .filter((pos): pos is NonNullable<typeof pos> => Boolean(pos))
        .map((pos) => ({
          ...pos,
          top: pos.rect.top,
          left: pos.rect.left,
          centerX: pos.rect.left + pos.rect.width / 2,
        }));

      if (positions.length === 0) {
        setOverridesByItemId({});
        return;
      }

      const abovePositions = aboveRegions.flatMap((regionId) =>
        getActivePositionsInRegion(regionId)
      );
      const belowTargetId =
        belowCandidates.find((id) => Boolean(getCatalogueFocusPosition(id))) ??
        null;

      const rows = groupItemsIntoRows(positions);
      const next: Record<string, FocusOverrides> = {};

      rows.forEach((row, rowIndex) => {
        row.forEach((item, colIndex) => {
          const leftItem = row[colIndex - 1];
          const rightItem = row[colIndex + 1];
          const upItem = getClosestItemByCenterX(
            rows[rowIndex - 1],
            item.centerX
          );
          const downItem = getClosestItemByCenterX(
            rows[rowIndex + 1],
            item.centerX
          );
          const upFallback = getClosestPositionInDirection(
            item,
            abovePositions,
            "up"
          );

          next[item.id] = {
            left: leftItem
              ? { type: "item", itemId: leftItem.id }
              : { type: "item", itemId: sidebarItemId },
            right: rightItem
              ? { type: "item", itemId: rightItem.id }
              : { type: "block" },
            up: upItem
              ? { type: "item", itemId: upItem.id }
              : upFallback
                ? { type: "item", itemId: upFallback.id }
                : undefined,
            down: downItem
              ? { type: "item", itemId: downItem.id }
              : belowTargetId
                ? { type: "item", itemId: belowTargetId }
                : { type: "block" },
          };
        });
      });

      setOverridesByItemId(next);
    };

    const scheduleCompute = () => {
      if (frameId) globalThis.cancelAnimationFrame(frameId);
      frameId = globalThis.requestAnimationFrame(() => {
        frameId = 0;
        computeOverrides();
      });
    };

    const firstEl = globalThis.document.getElementById(ids[0]);
    const gridContainer = firstEl?.closest("[data-focus-region-id]");
    if (gridContainer instanceof HTMLElement) {
      resizeObserver.observe(gridContainer);
      mutationObserver.observe(gridContainer, {
        childList: true,
        subtree: true,
      });
    }

    globalThis.window.addEventListener("resize", scheduleCompute);
    scheduleCompute();

    return () => {
      if (frameId) globalThis.cancelAnimationFrame(frameId);
      resizeObserver.disconnect();
      mutationObserver.disconnect();
      globalThis.window.removeEventListener("resize", scheduleCompute);
    };
  }, [aboveKey, belowKey, itemIdsKey, sidebarItemId]);

  return overridesByItemId;
}
