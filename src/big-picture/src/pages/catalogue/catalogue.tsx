import { CpuIcon } from "@phosphor-icons/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import type { ExtendedRecompCatalogItem } from "@types";
import { Button, HorizontalFocusGroup } from "../../components";
import { IS_DESKTOP } from "../../constants";
import { cancelNavigationAutoScrollForElement } from "../../helpers";
import { useHeaderTitle, useNavigationScreenActions } from "../../hooks";
import { CATALOGUE_PAGE_REGION_ID } from "./navigation";
import { CatalogueGrid } from "./grid";
import { CatalogueHeader } from "./header";
import { CatalogueFiltersModal } from "./filters-modal";
import { useCatalogueData } from "./use-catalogue-data";
import { NavigationAudioService } from "../../services";
import "./page.scss";

const POINTER_SCROLL_SUPPRESSION_DURATION_MS = 500;

export default function Catalogue() {
  useHeaderTitle("PC Games");
  const pageRef = useRef<HTMLElement | null>(null);
  const pointerScrollSuppressionTimeoutRef = useRef<ReturnType<
    typeof globalThis.setTimeout
  > | null>(null);
  const isPointerScrollSuppressedRef = useRef(false);
  const isLoadingMoreRef = useRef(false);
  const restorePointerScrollTopRef = useRef<number | null>(null);
  const wasLoadingMoreRef = useRef(false);
  const navigate = useNavigate();
  const [isFiltersModalOpen, setIsFiltersModalOpen] = useState(false);
  const [recompMatches, setRecompMatches] = useState<
    ExtendedRecompCatalogItem[]
  >([]);

  const {
    mode,
    filterTypes,
    values,
    updateSearchParams,
    catalogueData,
    search,
    pageSize,
    hasNextPage,
    loadMore,
  } = useCatalogueData();

  useEffect(() => {
    const query = values.title?.trim() ?? "";
    if (!IS_DESKTOP || query.length < 2) {
      setRecompMatches([]);
      return;
    }

    let cancelled = false;
    void globalThis.window.electron
      .queryExtendedRecompCatalog({ search: query, limit: 5 }, false)
      .then((res) => {
        if (!cancelled) setRecompMatches(res?.items ?? []);
      })
      .catch(() => {
        if (!cancelled) setRecompMatches([]);
      });

    return () => {
      cancelled = true;
    };
  }, [values.title]);

  useEffect(() => {
    isLoadingMoreRef.current = search.isLoadingMore;
  }, [search.isLoadingMore]);

  const schedulePointerScrollSuppressionRelease = useCallback(() => {
    if (pointerScrollSuppressionTimeoutRef.current !== null) {
      globalThis.clearTimeout(pointerScrollSuppressionTimeoutRef.current);
    }

    pointerScrollSuppressionTimeoutRef.current = globalThis.setTimeout(() => {
      pointerScrollSuppressionTimeoutRef.current = null;

      if (isLoadingMoreRef.current) {
        schedulePointerScrollSuppressionRelease();
        return;
      }

      isPointerScrollSuppressedRef.current = false;
      pageRef.current?.removeAttribute("data-suppress-navigation-autoscroll");
    }, POINTER_SCROLL_SUPPRESSION_DURATION_MS);
  }, []);

  const handlePointerScrollStart = useCallback(() => {
    cancelNavigationAutoScrollForElement(pageRef.current);
    isPointerScrollSuppressedRef.current = true;
    pageRef.current?.setAttribute(
      "data-suppress-navigation-autoscroll",
      "true"
    );
    schedulePointerScrollSuppressionRelease();
  }, [schedulePointerScrollSuppressionRelease]);

  const handleScroll = useCallback(() => {
    if (!isPointerScrollSuppressedRef.current) return;

    cancelNavigationAutoScrollForElement(pageRef.current);
    schedulePointerScrollSuppressionRelease();
  }, [schedulePointerScrollSuppressionRelease]);

  const handleLoadMore = useCallback(() => {
    if (isPointerScrollSuppressedRef.current) {
      restorePointerScrollTopRef.current = pageRef.current?.scrollTop ?? null;
      pageRef.current?.setAttribute(
        "data-suppress-navigation-autoscroll",
        "true"
      );
    }

    loadMore();
  }, [loadMore]);

  const openFiltersModal = useCallback(() => {
    if (isFiltersModalOpen) return;

    NavigationAudioService.getInstance().play("select");
    setIsFiltersModalOpen(true);
  }, [isFiltersModalOpen]);

  useEffect(() => {
    restorePointerScrollTopRef.current = null;
    wasLoadingMoreRef.current = false;
    isPointerScrollSuppressedRef.current = false;

    if (pointerScrollSuppressionTimeoutRef.current !== null) {
      globalThis.clearTimeout(pointerScrollSuppressionTimeoutRef.current);
      pointerScrollSuppressionTimeoutRef.current = null;
    }

    cancelNavigationAutoScrollForElement(pageRef.current);
    pageRef.current?.removeAttribute("data-suppress-navigation-autoscroll");

    if (pageRef.current) {
      pageRef.current.scrollTop = 0;
    }
  }, [search.key]);

  useEffect(() => {
    if (!search.isLoadingMore || !isPointerScrollSuppressedRef.current) return;

    restorePointerScrollTopRef.current =
      restorePointerScrollTopRef.current ?? pageRef.current?.scrollTop ?? null;
    pageRef.current?.setAttribute(
      "data-suppress-navigation-autoscroll",
      "true"
    );
    schedulePointerScrollSuppressionRelease();
  }, [schedulePointerScrollSuppressionRelease, search.isLoadingMore]);

  useEffect(() => {
    if (search.isLoadingMore) {
      wasLoadingMoreRef.current = true;
      return;
    }

    if (!wasLoadingMoreRef.current) return;

    wasLoadingMoreRef.current = false;

    const restoreScrollTop = restorePointerScrollTopRef.current;
    restorePointerScrollTopRef.current = null;

    if (restoreScrollTop === null || !isPointerScrollSuppressedRef.current) {
      return;
    }

    pageRef.current?.setAttribute(
      "data-suppress-navigation-autoscroll",
      "true"
    );

    const animationFrameId = globalThis.requestAnimationFrame(() => {
      if (pageRef.current) {
        pageRef.current.scrollTop = restoreScrollTop;
      }

      schedulePointerScrollSuppressionRelease();
    });

    return () => globalThis.cancelAnimationFrame(animationFrameId);
  }, [schedulePointerScrollSuppressionRelease, search.isLoadingMore]);

  useEffect(() => {
    return () => {
      if (pointerScrollSuppressionTimeoutRef.current !== null) {
        globalThis.clearTimeout(pointerScrollSuppressionTimeoutRef.current);
      }
    };
  }, []);

  useNavigationScreenActions(
    isFiltersModalOpen
      ? {}
      : {
          press: {
            y: openFiltersModal,
          },
        }
  );

  return (
    <HorizontalFocusGroup regionId={CATALOGUE_PAGE_REGION_ID} asChild>
      <section
        ref={pageRef}
        className="catalogue-results-page"
        onPointerDownCapture={handlePointerScrollStart}
        onScrollCapture={handleScroll}
        onWheelCapture={handlePointerScrollStart}
      >
        <div className="catalogue-container">
          <CatalogueHeader
            values={values}
            updateSearchParams={updateSearchParams}
            catalogueData={catalogueData}
            onOpenFilters={openFiltersModal}
          />

          <div className="catalogue-content">
            {recompMatches.length > 0 && (
              <HorizontalFocusGroup
                regionId="bp-catalogue-recomp-matches"
                style={{
                  display: "flex",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: "10px",
                  marginBottom: "16px",
                  padding: "10px 14px",
                  borderRadius: "12px",
                  background: "rgba(52, 242, 232, 0.08)",
                  border: "1px solid rgba(52, 242, 232, 0.28)",
                }}
              >
                <span
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: "6px",
                    fontSize: "13px",
                    fontWeight: 600,
                    color: "var(--primary)",
                  }}
                >
                  <CpuIcon size={16} />
                  Recompilations :
                </span>
                {recompMatches.map((item) => (
                  <Button
                    key={item.slug}
                    variant="rounded"
                    focusId={`bp-catalogue-recomp-match-${item.slug}`}
                    onClick={() =>
                      navigate(
                        `${IS_DESKTOP ? "/big-picture" : ""}/recompilation/${encodeURIComponent(item.objectId)}/${encodeURIComponent(item.slug)}`
                      )
                    }
                  >
                    {item.name}
                    {item.originName ? ` (${item.originName})` : ""}
                  </Button>
                ))}
                <Button
                  variant="primary"
                  focusId="bp-catalogue-recomp-see-all"
                  onClick={() =>
                    navigate(
                      `${IS_DESKTOP ? "/big-picture" : ""}/recompilations?title=${encodeURIComponent((values.title ?? "").trim())}`
                    )
                  }
                >
                  Voir dans Recompilations
                </Button>
              </HorizontalFocusGroup>
            )}

            <CatalogueGrid
              mode={mode}
              search={search}
              pageSize={pageSize}
              hasNextPage={hasNextPage}
              loadMore={handleLoadMore}
            />
          </div>
        </div>

        <CatalogueFiltersModal
          visible={isFiltersModalOpen}
          catalogueData={catalogueData}
          filterTypes={filterTypes}
          values={values}
          updateSearchParams={updateSearchParams}
          onClose={() => setIsFiltersModalOpen(false)}
        />
      </section>
    </HorizontalFocusGroup>
  );
}
