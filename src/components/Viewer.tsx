import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, Tag } from "../stores/types";
import {
  activeArtwork,
  clearViewerQueue,
  closeViewer,
  closingViewer,
  currentPage,
  goBackArtwork,
  historyStack,
  openArtwork,
  openSourceRect,
  popNextQueued,
  removeFromQueue,
  setCurrentPage,
  setShowComments,
  setShowMetadata,
  setViewMode,
  setViewerQuality,
  showComments,
  showMetadata,
  viewMode,
  viewerQuality,
  viewerQueue,
} from "../stores/viewer";
import { toggleBookmark } from "../stores/feed";
import { appendTagToQuery, setQueryText } from "../stores/query";
import { ProgressiveImage } from "./ProgressiveImage";
import { CommentsDrawer } from "./CommentsDrawer";
import { PrefetchBar } from "./PrefetchBar";
import { RelatedPanel } from "./RelatedPanel";
import { buildPximgUrl } from "../utils/pximg";

interface ViewerProps {
  artworks: Artwork[];
  onSelectArtwork: (artwork: Artwork) => void;
  onTagSearch: () => void;
}

export function Viewer(props: ViewerProps) {
  const artwork = () => activeArtwork()!;

  // Pan & zoom state for Single-Page mode
  const [scale, setScale] = createSignal(1);
  const [panX, setPanX] = createSignal(0);
  const [panY, setPanY] = createSignal(0);
  const [dragging, setDragging] = createSignal(false);
  const [heartPopping, setHeartPopping] = createSignal(false);
  let heartPopTimer: ReturnType<typeof setTimeout> | undefined;
  const [queueHovered, setQueueHovered] = createSignal(false);
  let queueHoverTimer: number | undefined;
  const openQueueHover = () => {
    if (queueHoverTimer !== undefined) clearTimeout(queueHoverTimer);
    setQueueHovered(true);
  };
  const closeQueueHover = () => {
    if (queueHoverTimer !== undefined) clearTimeout(queueHoverTimer);
    queueHoverTimer = window.setTimeout(() => setQueueHovered(false), 120);
  };
  const [savingMode, setSavingMode] = createSignal<"single" | "all" | null>(null);
  const [downloadToast, setDownloadToast] = createSignal<{
    title: string;
    folder?: string;
    isError?: boolean;
  } | null>(null);
  let toastTimer: number | undefined;

  const showToast = (toast: { title: string; folder?: string; isError?: boolean }) => {
    if (toastTimer !== undefined) clearTimeout(toastTimer);
    setDownloadToast(toast);
    toastTimer = window.setTimeout(() => setDownloadToast(null), 4000);
  };

  let dragStartX = 0;
  let dragStartY = 0;
  let panStartX = 0;
  let panStartY = 0;
  let stageRef: HTMLDivElement | undefined;
  let scrollRef: HTMLDivElement | undefined;
  let hScrollRef: HTMLDivElement | undefined;
  let singleMediaRef: HTMLDivElement | undefined;
  let slideRefs: (HTMLDivElement | undefined)[] = [];
  let flipRafId: number | null = null;
  let flipCleanupTimer: number | undefined;
  let lastAnimatedId: number | null = null;

  const runOpenFlip = (el: HTMLElement | undefined) => {
    const src = openSourceRect();
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!el || !src || reduced) return;
    const target = el.getBoundingClientRect();
    if (target.width <= 0 || target.height <= 0) return;

    const dx = src.left + src.width / 2 - (target.left + target.width / 2);
    const dy = src.top + src.height / 2 - (target.top + target.height / 2);
    // Uniform scale keeps the image's aspect ratio intact even when grid card ratio was clamped.
    const s = Math.max(
      0.08,
      Math.min(src.width / target.width, src.height / target.height),
    );

    if (flipRafId !== null) cancelAnimationFrame(flipRafId);
    if (flipCleanupTimer !== undefined) clearTimeout(flipCleanupTimer);

    el.style.transition = "none";
    el.style.transform = `translate3d(${dx}px, ${dy}px, 0) scale(${s})`;
    el.style.opacity = "0.85";
    void el.getBoundingClientRect();

    flipRafId = requestAnimationFrame(() => {
      flipRafId = null;
      el.style.transition =
        "transform 180ms cubic-bezier(0.16, 1, 0.3, 1), opacity 150ms ease-out";
      el.style.transform = "translate3d(0px, 0px, 0) scale(1)";
      el.style.opacity = "1";
      flipCleanupTimer = window.setTimeout(() => {
        el.style.transition = "";
        el.style.opacity = "";
      }, 200);
    });
  };

  onCleanup(() => {
    if (flipRafId !== null) cancelAnimationFrame(flipRafId);
    if (flipCleanupTimer !== undefined) clearTimeout(flipCleanupTimer);
    if (heartPopTimer !== undefined) clearTimeout(heartPopTimer);
  });

  // Trigger FLIP grow animation once when opening from a grid thumbnail.
  createEffect(() => {
    const art = artwork();
    const page = currentPage();
    const mode = viewMode();
    const src = openSourceRect();
    if (!src || lastAnimatedId === art.id) return;
    lastAnimatedId = art.id;
    requestAnimationFrame(() => {
      const targetEl =
        art.page_count > 1 && mode === "single"
          ? slideRefs[page]
          : singleMediaRef;
      runOpenFlip(targetEl);
    });
  });
  let syncingFromScroll = false;
  let programmaticScrollUntil = 0;
  let hScrollTimer: ReturnType<typeof setTimeout> | undefined;

  const resetZoom = () => {
    setScale(1);
    setPanX(0);
    setPanY(0);
  };

  // Reset pan/zoom when switching artwork or page
  createEffect(() => {
    artwork().id;
    currentPage();
    resetZoom();
  });

  let lastCenteredId: number | null = null;

  // Scroll back to top when opening a new artwork (e.g. from Related Artworks)
  createEffect(() => {
    artwork().id;
    if (scrollRef) {
      scrollRef.scrollTop = 0;
    }
  });

  // Center the active slide in horizontal multi-page mode (instant on artwork change, smooth on page change)
  createEffect(() => {
    const art = artwork();
    const page = currentPage();
    const mode = viewMode();
    const isNewArtwork = art.id !== lastCenteredId;
    if (isNewArtwork) {
      lastCenteredId = art.id;
    }
    if (hScrollRef && !syncingFromScroll && mode === "single" && art.page_count > 1) {
      const centerSlide = () => {
        if (!hScrollRef) return;
        const targetSlide = slideRefs[page];
        if (!targetSlide) return;
        const targetLeft = Math.max(
          0,
          targetSlide.offsetLeft +
            targetSlide.offsetWidth / 2 -
            hScrollRef.clientWidth / 2,
        );
        if (isNewArtwork) {
          hScrollRef.scrollLeft = targetLeft;
        } else {
          programmaticScrollUntil = performance.now() + 500;
          hScrollRef.scrollTo({
            left: targetLeft,
            behavior: "smooth",
          });
        }
      };
      if (isNewArtwork) {
        requestAnimationFrame(centerSlide);
      } else {
        centerSlide();
      }
    }
  });

  // Trigger windowed P0-P2 prefetching (and background Original warming) for any opened artwork,
  // plus P3 Large warming for adjacent prev/next artworks in the feed.
  createEffect(() => {
    const art = artwork();
    const page = currentPage();
    const tier = viewerQuality();
    if (art.pages.length > 0) {
      void invoke("prefetch_post_window", {
        illustId: art.id,
        pages: art.pages,
        currentPage: page,
        tier,
      });
    }

    const idx = props.artworks.findIndex((a) => a.id === art.id);
    if (idx >= 0) {
      const neighbors = [
        props.artworks[idx + 1],
        props.artworks[idx + 2],
        props.artworks[idx + 3],
        props.artworks[idx - 1],
      ]
        .filter((n): n is Artwork => Boolean(n?.pages[0]?.large))
        .map((n) => ({
          illust_id: n.id,
          page_index: 0,
          tier: "large",
          url: n.pages[0].large,
        }));
      if (neighbors.length > 0) {
        void invoke("prefetch_low_priority", { items: neighbors });
      }
    }
  });

  onCleanup(() => {
    void invoke("cancel_post_prefetch");
  });

  const currentPageUrls = createMemo(() => {
    const pages = artwork().pages;
    const idx = Math.min(currentPage(), Math.max(0, pages.length - 1));
    return pages[idx];
  });

  const goPrev = () => {
    if (currentPage() > 0) {
      setCurrentPage((p) => p - 1);
      return;
    }
    const idx = props.artworks.findIndex((a) => a.id === artwork().id);
    if (idx > 0) {
      props.onSelectArtwork(props.artworks[idx - 1]);
    }
  };

  const goNext = () => {
    if (currentPage() + 1 < artwork().page_count) {
      setCurrentPage((p) => p + 1);
      return;
    }
    const queued = popNextQueued();
    if (queued) {
      openArtwork(queued, 0, true);
      return;
    }
    const idx = props.artworks.findIndex((a) => a.id === artwork().id);
    if (idx >= 0 && idx + 1 < props.artworks.length) {
      props.onSelectArtwork(props.artworks[idx + 1]);
    }
  };

  const toggleFitZoom = () => {
    if (scale() > 1.05) {
      resetZoom();
    } else {
      setScale(2);
      setPanX(0);
      setPanY(0);
    }
  };

  let lastNavAt = 0;

  onMount(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement
      ) {
        return;
      }

      if (e.altKey && e.key === "ArrowLeft") {
        e.preventDefault();
        goBackArtwork();
        return;
      }

      switch (e.key) {
        case "Escape":
          e.preventDefault();
          closeViewer();
          break;
        case "ArrowLeft":
        case "a":
        case "A": {
          e.preventDefault();
          if (e.repeat && performance.now() - lastNavAt < 180) return;
          lastNavAt = performance.now();
          goPrev();
          break;
        }
        case "ArrowRight":
        case "d":
        case "D": {
          e.preventDefault();
          if (e.repeat && performance.now() - lastNavAt < 180) return;
          lastNavAt = performance.now();
          goNext();
          break;
        }
        case " ":
          e.preventDefault();
          toggleFitZoom();
          break;
        case "o":
        case "O":
          e.preventDefault();
          setViewerQuality((q) => (q === "large" ? "original" : "large"));
          break;
        case "b":
        case "B":
          e.preventDefault();
          void toggleBookmark(artwork());
          break;
        case "c":
        case "C":
          e.preventDefault();
          setShowComments((c) => !c);
          break;
      }
    };

    const onMouseUp = (e: MouseEvent) => {
      if (e.button === 3) {
        e.preventDefault();
        goBackArtwork();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("mouseup", onMouseUp);
    onCleanup(() => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("mouseup", onMouseUp);
    });
  });

  const handleWheel = (e: WheelEvent) => {
    if (viewMode() !== "single" || !stageRef) return;
    // Allow normal mouse-wheel scrolling down to Related Artworks when at 1x zoom (unless Ctrl is held).
    if (!e.ctrlKey && scale() <= 1) return;
    e.preventDefault();

    const rect = stageRef.getBoundingClientRect();
    const cx = e.clientX - rect.left - rect.width / 2;
    const cy = e.clientY - rect.top - rect.height / 2;

    const prevScale = scale();
    const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
    const nextScale = Math.min(8, Math.max(1, prevScale * factor));
    if (nextScale === 1) {
      resetZoom();
      return;
    }

    const ratio = nextScale / prevScale;
    setPanX((px) => cx - (cx - px) * ratio);
    setPanY((py) => cy - (cy - py) * ratio);
    setScale(nextScale);
  };

  const handlePointerDown = (e: PointerEvent) => {
    if (viewMode() !== "single" || scale() <= 1 || e.button !== 0) return;
    setDragging(true);
    dragStartX = e.clientX;
    dragStartY = e.clientY;
    panStartX = panX();
    panStartY = panY();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };

  const handlePointerMove = (e: PointerEvent) => {
    if (!dragging()) return;
    setPanX(panStartX + (e.clientX - dragStartX));
    setPanY(panStartY + (e.clientY - dragStartY));
  };

  const handlePointerUp = () => {
    setDragging(false);
  };

  const handleTagClick = (tag: Tag, e: MouseEvent) => {
    const mode = e.shiftKey ? "not" : e.altKey ? "or" : "and";
    appendTagToQuery(tag.name, mode);
    closeViewer();
    props.onTagSearch();
  };

  const handleDownload = async (allPages: boolean) => {
    if (savingMode() !== null) return;
    const art = artwork();
    const pages = allPages
      ? art.pages.map((p, idx) => ({
          page_index: idx,
          original_url: p.original || p.large,
        }))
      : [
          {
            page_index: currentPage(),
            original_url:
              currentPageUrls()?.original || currentPageUrls()?.large || "",
          },
        ];
    try {
      setSavingMode(allPages ? "all" : "single");
      const res = await invoke<{
        folder: string;
        saved_count: number;
        skipped_existing: number;
      }>("download_original_pages", {
        illustId: art.id,
        userId: art.user_id,
        userName: art.user_name,
        pages,
      });
      const title =
        res.saved_count > 0
          ? res.saved_count === 1
            ? "Saved to"
            : `Saved ${res.saved_count} pages to`
          : `Already exists (${res.skipped_existing}) in`;
      showToast({ title, folder: res.folder });
    } catch {
      showToast({ title: "Failed to save artwork", isError: true });
    } finally {
      setSavingMode(null);
    }
  };

  return (
    <div
      class="fixed inset-0 z-40 flex flex-col bg-black/80 backdrop-blur-[1px] text-neutral-100"
      classList={{
        "animate-viewer-fade": !closingViewer(),
        "animate-viewer-fade-out pointer-events-none": closingViewer(),
      }}
    >
      {/* Top Toolbar */}
      <header class="flex h-12 shrink-0 items-center justify-between border-b border-neutral-800/80 bg-neutral-950/90 px-4 backdrop-blur-md">
          <div class="flex items-center gap-3 min-w-0">
            <button
              type="button"
              onClick={closeViewer}
              class="rounded-lg border border-neutral-700 bg-neutral-800 px-2.5 py-1 text-xs font-medium text-neutral-200 hover:bg-neutral-700"
            >
              Esc
            </button>
            <Show when={historyStack().length > 0}>
              <button
                type="button"
                onClick={goBackArtwork}
                class="rounded-lg border border-neutral-700 bg-neutral-800 px-2.5 py-1 text-xs text-neutral-300 hover:bg-neutral-700"
                title="Alt+Left"
              >
                ← History
              </button>
            </Show>
            <h2 class="truncate text-sm font-semibold text-white">
              {artwork().title}
            </h2>
            <span class="shrink-0 text-xs text-neutral-400">
              by {artwork().user_name}
            </span>
          </div>

          <div class="flex items-center gap-2 shrink-0">
            <Show when={artwork().page_count > 1}>
              <span class="rounded bg-neutral-800 px-2 py-1 font-mono text-xs text-neutral-300">
                {currentPage() + 1} / {artwork().page_count}
              </span>
              <button
                type="button"
                onClick={() =>
                  setViewMode((m) => (m === "single" ? "strip" : "single"))
                }
                class="rounded-lg border border-neutral-700 px-2.5 py-1 text-xs text-neutral-300 hover:bg-neutral-800"
              >
                {viewMode() === "single" ? "Strip Mode" : "Single Page"}
              </button>
            </Show>

            <button
              type="button"
              onClick={() =>
                setViewerQuality((q) => (q === "large" ? "original" : "large"))
              }
              class="rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors"
              classList={{
                "border-amber-500/50 bg-amber-500/15 text-amber-300":
                  viewerQuality() === "original",
                "border-neutral-700 text-neutral-300 hover:bg-neutral-800":
                  viewerQuality() === "large",
              }}
              title="Toggle Original Quality (O)"
            >
              {viewerQuality() === "original" ? "Original" : "Large (O)"}
            </button>

            <button
              type="button"
              onClick={() => setShowComments((c) => !c)}
              class="rounded-lg border px-2.5 py-1 text-xs"
              classList={{
                "border-sky-500/50 bg-sky-500/15 text-sky-300": showComments(),
                "border-neutral-700 text-neutral-300 hover:bg-neutral-800":
                  !showComments(),
              }}
              title="Comments (C)"
            >
              Comments
            </button>

            <button
              type="button"
              onClick={() => setShowMetadata((m) => !m)}
              class="rounded-lg border border-neutral-700 px-2.5 py-1 text-xs text-neutral-300 hover:bg-neutral-800"
            >
              Info
            </button>
          </div>
        </header>

      {/* Main Viewer Body */}
      <div class="relative flex flex-1 min-h-0 overflow-hidden">
        {/* Scrollable Stage + Related Artworks Below */}
        <div
          ref={scrollRef}
          onClick={(e) => {
            if (scale() <= 1 && e.target === e.currentTarget) {
              closeViewer();
            }
          }}
          class="flex-1 overflow-y-auto overflow-x-hidden"
        >
          <Show
            when={viewMode() === "single"}
            fallback={
              <div class="px-4 py-6 space-y-4">
                <For each={artwork().pages}>
                  {(pageUrls, idx) => (
                    <div
                      class="mx-auto max-w-4xl overflow-hidden rounded-lg bg-neutral-900"
                      style={{
                        "aspect-ratio": `${artwork().width} / ${Math.max(1, artwork().height)}`,
                      }}
                    >
                      <ProgressiveImage
                        illustId={artwork().id}
                        page={idx()}
                        urls={pageUrls}
                        targetTier={viewerQuality()}
                        alt={`${artwork().title} p${idx() + 1}`}
                        class="h-full w-full object-contain"
                      />
                    </div>
                  )}
                </For>
              </div>
            }
          >
            <div
              ref={stageRef}
              onClick={(e) => {
                if (
                  scale() <= 1 &&
                  (e.target === e.currentTarget || e.target === singleMediaRef)
                ) {
                  closeViewer();
                }
              }}
              onWheel={handleWheel}
              onDblClick={toggleFitZoom}
              onPointerDown={handlePointerDown}
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              class="relative flex w-full items-center justify-center overflow-hidden"
              style={{ "container-type": "size" }}
              classList={{
                "h-[calc(100vh-9.5rem)]": scale() <= 1,
                "h-[calc(100vh-3rem)]": scale() > 1,
                "cursor-grab": scale() > 1 && !dragging(),
                "cursor-grabbing": dragging(),
              }}
            >
              <Show
                when={artwork().page_count > 1 && scale() <= 1}
                fallback={
                  <Show when={currentPageUrls()}>
                    {(urls) => {
                      const ratio = () =>
                        artwork().width / Math.max(1, artwork().height);
                      return (
                        <div
                          ref={(el) => {
                            singleMediaRef = el;
                          }}
                          class="flex items-center justify-center will-change-transform"
                          style={{
                            transform: `translate3d(${panX()}px, ${panY()}px, 0) scale(${scale()})`,
                            width: `min(calc(100cqw - 2rem), calc((100cqh - 1rem) * ${ratio()}))`,
                            height: `min(calc(100cqh - 1rem), calc((100cqw - 2rem) / ${ratio()}))`,
                          }}
                        >
                          <ProgressiveImage
                            illustId={artwork().id}
                            page={currentPage()}
                            urls={urls()}
                            targetTier={viewerQuality()}
                            alt={artwork().title}
                            class="h-full w-full object-contain select-none"
                          />
                        </div>
                      );
                    }}
                  </Show>
                }
              >
                {/* Horizontal side-by-side multi-page strip: hugging image height so above/below clicks close viewer, while gaps between images do not */}
                <div
                  ref={hScrollRef}
                  onScroll={() => {
                    if (!hScrollRef || performance.now() < programmaticScrollUntil) {
                      return;
                    }
                    if (hScrollTimer !== undefined) clearTimeout(hScrollTimer);
                    hScrollTimer = setTimeout(() => {
                      if (!hScrollRef || performance.now() < programmaticScrollUntil) {
                        return;
                      }
                      const center =
                        hScrollRef.scrollLeft + hScrollRef.clientWidth / 2;
                      let closestIdx = currentPage();
                      let bestDist = Infinity;
                      for (let i = 0; i < slideRefs.length; i++) {
                        const el = slideRefs[i];
                        if (!el) continue;
                        const elCenter = el.offsetLeft + el.offsetWidth / 2;
                        const dist = Math.abs(elCenter - center);
                        if (dist < bestDist) {
                          bestDist = dist;
                          closestIdx = i;
                        }
                      }
                      if (closestIdx !== currentPage()) {
                        syncingFromScroll = true;
                        setCurrentPage(closestIdx);
                        requestAnimationFrame(() => {
                          syncingFromScroll = false;
                        });
                      }
                    }, 120);
                  }}
                  onClick={(e) => {
                    e.stopPropagation();
                    if (e.target !== e.currentTarget) return;
                    const first = slideRefs[0]?.getBoundingClientRect();
                    const last =
                      slideRefs[artwork().pages.length - 1]?.getBoundingClientRect();
                    const outsideLeft = first && e.clientX < first.left;
                    const outsideRight = last && e.clientX > last.right;
                    if (outsideLeft || outsideRight) {
                      closeViewer();
                    }
                  }}
                  class="flex max-h-[calc(100vh-10.5rem)] w-full items-center gap-4 overflow-x-auto overflow-y-hidden px-[50%]"
                >
                  <For each={artwork().pages}>
                    {(pageUrls, idx) => {
                      const ratio = () =>
                        artwork().width / Math.max(1, artwork().height);
                      return (
                        <div
                          ref={(el) => {
                            slideRefs[idx()] = el;
                          }}
                          onClick={(e) => {
                            e.stopPropagation();
                            if (idx() !== currentPage()) {
                              setCurrentPage(idx());
                            }
                          }}
                          class="flex shrink-0 items-center justify-center overflow-hidden rounded border border-neutral-800/60 bg-neutral-900/70"
                          classList={{
                            "cursor-pointer": idx() !== currentPage(),
                          }}
                          style={{
                            width: `min(78vw, calc((100vh - 10.5rem) * ${ratio()}))`,
                            height: `min(calc(100vh - 10.5rem), calc(78vw / ${ratio()}))`,
                          }}
                        >
                          <Show
                            when={Math.abs(idx() - currentPage()) <= 2}
                            fallback={
                              <div class="h-full w-full bg-neutral-900/70" />
                            }
                          >
                            <ProgressiveImage
                              illustId={artwork().id}
                              page={idx()}
                              urls={pageUrls}
                              targetTier={viewerQuality()}
                              alt={`${artwork().title} p${idx() + 1}`}
                              class="h-full w-full object-contain select-none rounded"
                            />
                          </Show>
                        </div>
                      );
                    }}
                  </For>
                </div>
              </Show>

              {/* Left / Right mouse navigation buttons */}
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  goPrev();
                }}
                class="absolute left-3 top-1/2 -translate-y-1/2 flex h-10 w-10 items-center justify-center rounded-full border border-white/15 bg-black/60 text-lg text-white opacity-70 hover:opacity-100 hover:bg-black/85 backdrop-blur-sm transition-all"
                title="Previous (Left / A)"
              >
                ‹
              </button>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  goNext();
                }}
                class="absolute right-3 top-1/2 -translate-y-1/2 flex h-10 w-10 items-center justify-center rounded-full border border-white/15 bg-black/60 text-lg text-white opacity-70 hover:opacity-100 hover:bg-black/85 backdrop-blur-sm transition-all"
                title="Next (Right / D)"
              >
                ›
              </button>

              <div
                class="absolute right-4 z-20 flex items-center gap-2"
                classList={{
                  "bottom-4": viewerQueue().length === 0,
                  "bottom-24": viewerQueue().length > 0,
                }}
              >
                <Show when={artwork().page_count > 1}>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleDownload(true);
                    }}
                    disabled={savingMode() !== null}
                    class="flex h-10 w-10 items-center justify-center rounded-full border border-white/15 bg-black/60 text-neutral-200 backdrop-blur-md shadow-lg transition-colors hover:border-sky-400/50 hover:bg-sky-500/80 hover:text-white disabled:opacity-60"
                    title={
                      savingMode() === "all"
                        ? "Saving all pages..."
                        : `Save all ${artwork().page_count} pages (original)`
                    }
                    aria-label="Save all pages"
                  >
                    <Show
                      when={savingMode() !== "all"}
                      fallback={
                        <span class="h-4 w-4 animate-spin rounded-full border-2 border-neutral-300 border-t-transparent" />
                      }
                    >
                      <svg
                        xmlns="http://www.w3.org/2000/svg"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        class="h-4.5 w-4.5"
                      >
                        <path d="M12 3v10" />
                        <path d="m8 9 4 4 4-4" />
                        <path d="M4 17h16" />
                        <path d="M6 21h12" />
                      </svg>
                    </Show>
                  </button>
                </Show>

                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    void handleDownload(false);
                  }}
                  disabled={savingMode() !== null}
                  class="flex h-10 w-10 items-center justify-center rounded-full border border-white/15 bg-black/60 text-neutral-200 backdrop-blur-md shadow-lg transition-colors hover:border-sky-400/50 hover:bg-sky-500/80 hover:text-white disabled:opacity-60"
                  title={
                    savingMode() === "single"
                      ? "Saving..."
                      : "Download original (current page)"
                  }
                  aria-label="Download original"
                >
                  <Show
                    when={savingMode() !== "single"}
                    fallback={
                      <span class="h-4 w-4 animate-spin rounded-full border-2 border-neutral-300 border-t-transparent" />
                    }
                  >
                    <svg
                      xmlns="http://www.w3.org/2000/svg"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="2"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                      class="h-4.5 w-4.5"
                    >
                      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                      <polyline points="7 10 12 15 17 10" />
                      <line x1="12" x2="12" y1="15" y2="3" />
                    </svg>
                  </Show>
                </button>

                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    setHeartPopping(false);
                    requestAnimationFrame(() => setHeartPopping(true));
                    if (heartPopTimer !== undefined) clearTimeout(heartPopTimer);
                    heartPopTimer = window.setTimeout(
                      () => setHeartPopping(false),
                      190,
                    );
                    void toggleBookmark(artwork());
                  }}
                  class="flex h-10 w-10 items-center justify-center rounded-full border shadow-lg transition-colors"
                  classList={{
                    "animate-heart-pop": heartPopping(),
                    "border-rose-400/60 bg-rose-500 text-white":
                      artwork().is_bookmarked,
                    "border-white/15 bg-black/60 text-neutral-200 backdrop-blur-md hover:border-rose-400/50 hover:bg-rose-500/80 hover:text-white":
                      !artwork().is_bookmarked,
                  }}
                  title={`Bookmark (B) · ${artwork().total_bookmarks}`}
                  aria-label={
                    artwork().is_bookmarked ? "Remove bookmark" : "Bookmark"
                  }
                >
                  <svg
                    xmlns="http://www.w3.org/2000/svg"
                    viewBox="0 0 24 24"
                    fill={artwork().is_bookmarked ? "currentColor" : "none"}
                    stroke="currentColor"
                    stroke-width="2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    class="h-4.5 w-4.5 translate-y-[0.5px]"
                  >
                    <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" />
                  </svg>
                </button>
              </div>

              <Show when={artwork().page_count > 1}>
                <div class="pointer-events-none absolute bottom-4 left-1/2 -translate-x-1/2">
                  <PrefetchBar
                    illustId={artwork().id}
                    pageCount={artwork().page_count}
                    currentPage={currentPage()}
                    tier={viewerQuality()}
                    onSelectPage={(p) => setCurrentPage(p)}
                  />
                </div>
              </Show>
            </div>
          </Show>

          {/* Inline Related Artworks Section (scroll down to view, just like Pixiv) */}
          <RelatedPanel
            illustId={artwork().id}
            onSelectArtwork={(rel) => openArtwork(rel, 0, true)}
            onBackdropClick={closeViewer}
            scrollParent={scrollRef}
            inline={true}
          />
        </div>

        {/* Collapsible Metadata Sidebar */}
        <Show when={showMetadata()}>
          <aside class="w-72 shrink-0 overflow-y-auto border-l border-neutral-800 bg-neutral-900/70 p-4 space-y-4 text-xs">
            <div>
              <h3 class="text-sm font-semibold text-white">{artwork().title}</h3>
              <button
                type="button"
                onClick={() => {
                  setQueryText(artwork().user_name);
                  closeViewer();
                  props.onTagSearch();
                }}
                class="mt-1 text-sky-400 hover:underline"
              >
                {artwork().user_name} (ID {artwork().user_id})
              </button>
            </div>

            <div class="grid grid-cols-2 gap-2 rounded-lg border border-neutral-800 bg-neutral-950/60 p-2.5 text-neutral-300">
              <div>
                <div class="text-[10px] text-neutral-500">Resolution</div>
                <div class="font-mono">
                  {artwork().width}×{artwork().height}
                </div>
              </div>
              <div>
                <div class="text-[10px] text-neutral-500">Views / Likes</div>
                <div class="font-mono">
                  {artwork().total_view} / {artwork().total_bookmarks}
                </div>
              </div>
            </div>

            <div>
              <div class="mb-1.5 text-[11px] font-medium text-neutral-400">
                Tags (Click: AND · Shift: NOT · Alt: OR)
              </div>
              <div class="flex flex-wrap gap-1.5">
                <For each={artwork().tags}>
                  {(tag) => (
                    <button
                      type="button"
                      onClick={(e) => handleTagClick(tag, e)}
                      class="rounded-md border border-neutral-700 bg-neutral-800/80 px-2 py-1 text-[11px] text-neutral-200 hover:border-sky-500/50 hover:text-sky-300 transition-colors"
                    >
                      #{tag.name}
                      <Show when={tag.translated_name}>
                        <span class="ml-1 text-neutral-400">
                          ({tag.translated_name})
                        </span>
                      </Show>
                    </button>
                  )}
                </For>
              </div>
            </div>
          </aside>
        </Show>

        {/* Lazy-Loaded Comments Drawer */}
        <Show when={showComments()}>
          <CommentsDrawer
            illustId={artwork().id}
            onClose={() => setShowComments(false)}
          />
        </Show>

        {/* Sticky Bottom-Right Expandable Up Next Queue */}
        <Show when={viewerQueue().length > 0}>
          <div
            onClick={(e) => e.stopPropagation()}
            onMouseEnter={openQueueHover}
            onMouseLeave={closeQueueHover}
            class="fixed bottom-5 right-5 z-40 flex flex-col items-end"
          >
            {/* Collapsed Dock */}
            <div
              class="flex items-center gap-2 rounded-2xl border border-neutral-800/90 bg-neutral-900/90 p-2 backdrop-blur-md shadow-2xl origin-bottom-right transition-all duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] will-change-transform"
              classList={{
                "opacity-100 scale-100 translate-y-0 pointer-events-auto":
                  !queueHovered(),
                "opacity-0 scale-95 translate-y-1 pointer-events-none":
                  queueHovered(),
              }}
            >
              <div class="flex flex-col px-1.5">
                <span class="text-[10px] font-semibold uppercase tracking-wider text-neutral-400">
                  Up Next
                </span>
                <span class="text-[11px] font-mono text-sky-400">
                  {viewerQueue().length} queued
                </span>
              </div>
              <For each={viewerQueue().slice(0, 4)}>
                {(item) => (
                  <button
                    type="button"
                    onClick={() => {
                      removeFromQueue(item.id);
                      openArtwork(item, 0, true);
                    }}
                    title={item.title}
                    class="relative h-14 w-14 overflow-hidden rounded-xl border border-neutral-700/80 hover:border-sky-400 transition-all duration-200 ease-out hover:-translate-y-0.5 hover:scale-[1.04] active:scale-95"
                  >
                    <img
                      src={
                        item.pages[0]
                          ? buildPximgUrl(
                              item.id,
                              0,
                              "square_medium",
                              item.pages[0].square_medium ||
                                item.pages[0].medium,
                            )
                          : ""
                      }
                      alt={item.title}
                      class="h-full w-full object-cover"
                    />
                  </button>
                )}
              </For>
              <Show when={viewerQueue().length > 4}>
                <span class="px-1.5 text-xs font-mono text-neutral-300">
                  +{viewerQueue().length - 4}
                </span>
              </Show>
            </div>

            {/* Expanded Grid Overlay */}
            <div
              class="absolute bottom-0 right-0 w-80 sm:w-96 rounded-2xl border border-neutral-800 bg-neutral-900/95 p-3 backdrop-blur-md shadow-2xl origin-bottom-right transition-all duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] will-change-transform"
              classList={{
                "opacity-100 scale-100 translate-y-0 pointer-events-auto":
                  queueHovered(),
                "opacity-0 scale-90 translate-y-2 pointer-events-none":
                  !queueHovered(),
              }}
            >
              <div class="mb-2.5 flex items-center justify-between border-b border-neutral-800 pb-2">
                <div class="flex items-center gap-2">
                  <span class="text-xs font-semibold uppercase tracking-wider text-neutral-200">
                    Up Next
                  </span>
                  <span class="rounded-full bg-sky-500/15 px-2 py-0.5 font-mono text-[11px] text-sky-300">
                    {viewerQueue().length}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    clearViewerQueue();
                    setQueueHovered(false);
                  }}
                  class="text-xs text-neutral-400 hover:text-red-400 transition-colors"
                >
                  Clear
                </button>
              </div>

              <div class="grid max-h-[55vh] grid-cols-3 gap-2 overflow-y-auto pr-0.5">
                <For each={viewerQueue()}>
                  {(item) => (
                    <div class="group relative aspect-square overflow-hidden rounded-xl border border-neutral-800 bg-neutral-950 hover:border-sky-400 transition-all duration-200 ease-out hover:-translate-y-0.5 hover:shadow-lg">
                      <button
                        type="button"
                        onClick={() => {
                          removeFromQueue(item.id);
                          setQueueHovered(false);
                          openArtwork(item, 0, true);
                        }}
                        title={item.title}
                        class="h-full w-full text-left"
                      >
                        <img
                          src={
                            item.pages[0]
                              ? buildPximgUrl(
                                  item.id,
                                  0,
                                  "square_medium",
                                  item.pages[0].square_medium ||
                                    item.pages[0].medium,
                                )
                              : ""
                          }
                          alt={item.title}
                          class="h-full w-full object-cover transition-transform duration-200 ease-out group-hover:scale-105"
                        />
                        <div class="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/85 via-black/40 to-transparent p-1.5 opacity-0 transition-opacity duration-200 group-hover:opacity-100">
                          <p class="truncate text-[10px] font-medium text-white">
                            {item.title}
                          </p>
                        </div>
                      </button>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          removeFromQueue(item.id);
                        }}
                        class="absolute right-1 top-1 flex h-5 w-5 items-center justify-center rounded-full bg-black/75 text-xs text-neutral-300 opacity-0 transition-all duration-150 hover:scale-110 hover:bg-red-500 hover:text-white group-hover:opacity-100"
                        title="Remove from queue"
                        aria-label="Remove from queue"
                      >
                        ×
                      </button>
                    </div>
                  )}
                </For>
              </div>
            </div>
          </div>
        </Show>

        {/* Save Toast Notification */}
        <Show when={downloadToast()}>
          {(toast) => (
            <div
              class="fixed bottom-5 left-1/2 z-50 flex max-w-[90vw] -translate-x-1/2 items-center gap-2.5 rounded-xl border px-3.5 py-2 text-xs shadow-2xl backdrop-blur-md"
              classList={{
                "border-emerald-500/40 bg-neutral-900/95 text-neutral-100":
                  !toast().isError,
                "border-red-500/40 bg-red-950/90 text-red-200":
                  toast().isError,
              }}
            >
              <span
                class="font-medium shrink-0"
                classList={{
                  "text-emerald-400": !toast().isError,
                  "text-red-300": toast().isError,
                }}
              >
                {toast().title}
              </span>
              <Show when={toast().folder}>
                <span
                  class="truncate font-mono text-[11px] text-neutral-300 max-w-[420px]"
                  title={toast().folder}
                >
                  {toast().folder}
                </span>
              </Show>
              <button
                type="button"
                onClick={() => setDownloadToast(null)}
                class="ml-1 text-neutral-500 hover:text-neutral-200"
                aria-label="Dismiss notification"
              >
                ×
              </button>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
