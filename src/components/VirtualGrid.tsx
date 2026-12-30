import {
  type Accessor,
  For,
  Show,
  type Setter,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork } from "../stores/types";
import { uiZoom } from "../stores/ui";
import { enqueueArtwork } from "../stores/viewer";
import { getR18Label } from "../utils/artwork";
import { buildPximgUrl } from "../utils/pximg";
import { decodedCardIds } from "../utils/lruSet";

interface VirtualGridProps {
  artworks: Artwork[];
  onSelect: (artwork: Artwork, sourceRect?: DOMRect) => void;
  onToggleBookmark?: (artwork: Artwork) => void;
  onLoadMore: () => void;
  loadingMore?: boolean;
  targetCardWidth?: number;
  scrollParent?: HTMLDivElement;
  onBackdropClick?: () => void;
}

interface CardRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface CardSlot {
  id: number;
  artwork: Accessor<Artwork>;
  setArtwork: Setter<Artwork>;
  rect: Accessor<CardRect>;
  setRect: Setter<CardRect>;
}

const GAP = 12;
const PADDING = 16;
const MOUNT_OVERSCAN_PX = 1600;
const UNMOUNT_OVERSCAN_PX = 5000;
const MAX_MOUNTS_PER_FRAME = 2;
const SCROLL_BUCKET_PX = 120;
const SPATIAL_BUCKET_HEIGHT = 250;

interface FrameCounters {
  mounted: number;
  unmounted: number;
  ipc: number;
  layoutRuns: number;
  decodes: number;
}

const devCounters: FrameCounters = {
  mounted: 0,
  unmounted: 0,
  ipc: 0,
  layoutRuns: 0,
  decodes: 0,
};

function resetDevCounters(): FrameCounters {
  const snap = { ...devCounters };
  devCounters.mounted = 0;
  devCounters.unmounted = 0;
  devCounters.ipc = 0;
  devCounters.layoutRuns = 0;
  devCounters.decodes = 0;
  return snap;
}

export function VirtualGrid(props: VirtualGridProps) {
  let containerRef: HTMLDivElement | undefined;

  const [containerWidth, setContainerWidth] = createSignal(1200);
  const [viewportHeight, setViewportHeight] = createSignal(800);
  const [scrollBucket, setScrollBucket] = createSignal(0);
  const [mountDrainTick, setMountDrainTick] = createSignal(0);

  let rafId: number | null = null;
  let mountDrainRafId: number | null = null;
  let loadMoreTriggeredForCount = -1;
  let scrollingUntil = 0;
  const isScrolling = () => performance.now() < scrollingUntil;
  const slotMap = new Map<number, CardSlot>();
  const mountedIds = new Set<number>();

  // Dev-only scroll frame-time logger (buffers during scroll, flushes when idle)
  let perfRafId: number | null = null;
  let perfFlushTimer: ReturnType<typeof setTimeout> | undefined;
  let perfLastNow = 0;
  let perfActiveUntil = 0;
  let perfTotalFrames = 0;
  let perfSlowFrames: Array<FrameCounters & { ms: number; scrollTop: number }> = [];

  const flushScrollPerf = () => {
    if (!import.meta.env.DEV) return;
    if (perfTotalFrames === 0 && perfSlowFrames.length === 0) return;
    const gridName = props.scrollParent ? "related" : "home";
    const slowCount = perfSlowFrames.length;
    const jankCount = perfSlowFrames.filter((f) => f.ms > 20).length;
    const maxMs =
      slowCount > 0 ? Math.max(...perfSlowFrames.map((f) => f.ms)) : 0;
    const sumMounted = perfSlowFrames.reduce((a, f) => a + f.mounted, 0);
    const sumUnmounted = perfSlowFrames.reduce((a, f) => a + f.unmounted, 0);
    const sumIpc = perfSlowFrames.reduce((a, f) => a + f.ipc, 0);
    const sumLayout = perfSlowFrames.reduce((a, f) => a + f.layoutRuns, 0);
    const sumDecodes = perfSlowFrames.reduce((a, f) => a + f.decodes, 0);
    console.log(
      `[scroll-perf:${gridName}] frames=${perfTotalFrames} slow(>16.7ms)=${slowCount} jank(>20ms)=${jankCount} maxMs=${maxMs}ms | slow-frame totals: mounted=${sumMounted} unmounted=${sumUnmounted} ipc=${sumIpc} layout=${sumLayout} decodes=${sumDecodes}`,
    );
    if (slowCount > 0) {
      console.table(perfSlowFrames.slice(0, 40));
    }
    perfTotalFrames = 0;
    perfSlowFrames = [];
  };

  const stepPerfMonitor = (now: number) => {
    if (!import.meta.env.DEV) return;
    if (perfLastNow > 0) {
      const dt = now - perfLastNow;
      const snap = resetDevCounters();
      perfTotalFrames += 1;
      if (dt > 16.7) {
        const scroller = props.scrollParent ?? containerRef;
        perfSlowFrames.push({
          ms: Math.round(dt * 10) / 10,
          mounted: snap.mounted,
          unmounted: snap.unmounted,
          ipc: snap.ipc,
          layoutRuns: snap.layoutRuns,
          decodes: snap.decodes,
          scrollTop: Math.round(scroller?.scrollTop ?? 0),
        });
      }
    }
    perfLastNow = now;
    if (now < perfActiveUntil) {
      perfRafId = requestAnimationFrame(stepPerfMonitor);
    } else {
      perfRafId = null;
      perfLastNow = 0;
      flushScrollPerf();
    }
  };

  const noteScrollActivity = () => {
    if (!import.meta.env.DEV) return;
    perfActiveUntil = performance.now() + 350;
    if (perfFlushTimer !== undefined) clearTimeout(perfFlushTimer);
    perfFlushTimer = setTimeout(() => {
      if (perfRafId === null) flushScrollPerf();
    }, 400);
    if (perfRafId === null) {
      resetDevCounters();
      perfLastNow = 0;
      perfRafId = requestAnimationFrame(stepPerfMonitor);
    }
  };

  onMount(() => {
    if (!containerRef) return;

    const updateSize = () => {
      if (!containerRef) return;
      setContainerWidth(containerRef.clientWidth);
      setViewportHeight(
        props.scrollParent
          ? props.scrollParent.clientHeight
          : containerRef.clientHeight,
      );
    };

    const onWindowBlur = () => {
      void invoke("cancel_hover_prefetch");
    };

    updateSize();
    const ro = new ResizeObserver(updateSize);
    ro.observe(containerRef);
    window.addEventListener("blur", onWindowBlur);

    const sp = props.scrollParent;
    if (sp) {
      sp.addEventListener("scroll", handleScroll, { passive: true });
    }

    onCleanup(() => {
      ro.disconnect();
      window.removeEventListener("blur", onWindowBlur);
      if (sp) {
        sp.removeEventListener("scroll", handleScroll);
      }
      if (rafId !== null) cancelAnimationFrame(rafId);
      if (mountDrainRafId !== null) cancelAnimationFrame(mountDrainRafId);
      if (perfRafId !== null) cancelAnimationFrame(perfRafId);
      if (perfFlushTimer !== undefined) clearTimeout(perfFlushTimer);
    });
  });

  const layout = createMemo(() => {
    if (import.meta.env.DEV) devCounters.layoutRuns += 1;
    const width = Math.max(240, containerWidth() - PADDING * 2);
    const baseWidth = props.targetCardWidth ?? 250;
    const targetColWidth = Math.round(baseWidth * (uiZoom() / 100));
    const cols = Math.max(1, Math.floor((width + GAP) / (targetColWidth + GAP)));
    const colWidth = Math.floor((width - GAP * (cols - 1)) / cols);
    const colHeights = new Array<number>(cols).fill(PADDING);
    const buckets = new Map<number, CardSlot[]>();
    const activeIds = new Set<number>();

    for (const artwork of props.artworks) {
      activeIds.add(artwork.id);
      let shortest = 0;
      for (let i = 1; i < cols; i++) {
        if (colHeights[i] < colHeights[shortest]) {
          shortest = i;
        }
      }

      const ratio =
        artwork.width > 0 ? artwork.height / artwork.width : 1.33;
      const clampedRatio = Math.min(2.6, Math.max(0.4, ratio));
      const cardHeight = Math.round(colWidth * clampedRatio);
      const x = PADDING + shortest * (colWidth + GAP);
      const y = colHeights[shortest];
      colHeights[shortest] = y + cardHeight + GAP;

      let slot = slotMap.get(artwork.id);
      if (!slot) {
        const [artSig, setArtSig] = createSignal(artwork);
        const [rectSig, setRectSig] = createSignal<CardRect>({
          x,
          y,
          width: colWidth,
          height: cardHeight,
        });
        slot = {
          id: artwork.id,
          artwork: artSig,
          setArtwork: setArtSig,
          rect: rectSig,
          setRect: setRectSig,
        };
        slotMap.set(artwork.id, slot);
      } else {
        if (slot.artwork() !== artwork) {
          slot.setArtwork(() => artwork);
        }
        const cur = slot.rect();
        if (
          cur.x !== x ||
          cur.y !== y ||
          cur.width !== colWidth ||
          cur.height !== cardHeight
        ) {
          slot.setRect({ x, y, width: colWidth, height: cardHeight });
        }
      }

      const startB = Math.floor(y / SPATIAL_BUCKET_HEIGHT);
      const endB = Math.floor((y + cardHeight) / SPATIAL_BUCKET_HEIGHT);
      for (let b = startB; b <= endB; b++) {
        let arr = buckets.get(b);
        if (!arr) {
          arr = [];
          buckets.set(b, arr);
        }
        arr.push(slot);
      }
    }

    // Prune slots no longer in the filtered list
    for (const id of slotMap.keys()) {
      if (!activeIds.has(id)) {
        slotMap.delete(id);
        mountedIds.delete(id);
      }
    }

    const colBottoms = colHeights.map((y, col) => ({
      x: PADDING + col * (colWidth + GAP),
      y,
      width: colWidth,
      height: Math.round(colWidth * 1.25),
    }));
    const placeholderHeight = Math.round(colWidth * 1.25) + GAP;
    const totalHeight = Math.max(...colHeights, 0) + PADDING;
    return { buckets, totalHeight, colBottoms, placeholderHeight };
  });

  const visibleCards = createMemo(() => {
    void mountDrainTick();
    const st = scrollBucket();
    const vh = viewportHeight();
    const mountTop = Math.max(0, st - MOUNT_OVERSCAN_PX);
    const mountBottom = st + vh + MOUNT_OVERSCAN_PX;
    const keepTop = Math.max(0, st - UNMOUNT_OVERSCAN_PX);
    const keepBottom = st + vh + UNMOUNT_OVERSCAN_PX;

    const keepStartB = Math.floor(keepTop / SPATIAL_BUCKET_HEIGHT);
    const keepEndB = Math.floor(keepBottom / SPATIAL_BUCKET_HEIGHT);
    const mountStartB = Math.floor(mountTop / SPATIAL_BUCKET_HEIGHT);
    const mountEndB = Math.floor(mountBottom / SPATIAL_BUCKET_HEIGHT);
    const { buckets } = layout();

    const keptIds = new Set<number>();
    const out: CardSlot[] = [];
    for (let b = keepStartB; b <= keepEndB; b++) {
      const list = buckets.get(b);
      if (!list) continue;
      for (const item of list) {
        if (mountedIds.has(item.id) && !keptIds.has(item.id)) {
          keptIds.add(item.id);
          out.push(item);
        }
      }
    }

    // Drop cards that scrolled beyond UNMOUNT_OVERSCAN_PX
    for (const id of mountedIds) {
      if (!keptIds.has(id)) {
        mountedIds.delete(id);
      }
    }

    const toMount: CardSlot[] = [];
    const seenMount = new Set<number>();
    for (let b = mountStartB; b <= mountEndB; b++) {
      const list = buckets.get(b);
      if (!list) continue;
      for (const item of list) {
        if (!mountedIds.has(item.id) && !seenMount.has(item.id)) {
          seenMount.add(item.id);
          toMount.push(item);
        }
      }
    }

    const isInitialMount = mountedIds.size === 0;
    const batchCount = isInitialMount
      ? toMount.length
      : Math.min(MAX_MOUNTS_PER_FRAME, toMount.length);

    for (let i = 0; i < batchCount; i++) {
      const item = toMount[i];
      mountedIds.add(item.id);
      out.push(item);
    }

    if (toMount.length > batchCount && mountDrainRafId === null) {
      mountDrainRafId = requestAnimationFrame(() => {
        mountDrainRafId = null;
        setMountDrainTick((t) => t + 1);
      });
    }

    return out;
  });

  const handleScroll = () => {
    scrollingUntil = performance.now() + 150;
    noteScrollActivity();
    const scroller = props.scrollParent ?? containerRef;
    if (!scroller || !containerRef || rafId !== null) return;
    rafId = requestAnimationFrame(() => {
      rafId = null;
      const activeScroller = props.scrollParent ?? containerRef;
      if (!activeScroller || !containerRef) return;
      const rawSt = activeScroller.scrollTop;
      const offsetTop = props.scrollParent ? containerRef.offsetTop : 0;
      const st = Math.max(0, rawSt - offsetTop);
      const bucket = Math.floor(st / SCROLL_BUCKET_PX) * SCROLL_BUCKET_PX;
      if (bucket !== scrollBucket()) {
        setScrollBucket(bucket);
      }

      const total = layout().totalHeight;
      const vh = activeScroller.clientHeight;
      if (
        total > 0 &&
        st + vh >= total * 0.75 &&
        loadMoreTriggeredForCount !== props.artworks.length
      ) {
        loadMoreTriggeredForCount = props.artworks.length;
        props.onLoadMore();
      }
    });
  };

  return (
    <div
      ref={containerRef}
      onScroll={props.scrollParent ? undefined : handleScroll}
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          props.onBackdropClick?.();
        }
      }}
      class={
        props.scrollParent
          ? "relative w-full select-none"
          : "relative flex-1 overflow-y-auto overflow-x-hidden bg-neutral-950 select-none"
      }
      style={props.scrollParent ? undefined : { contain: "strict" }}
    >
      <div
        onClick={(e) => {
          if (e.target === e.currentTarget) {
            props.onBackdropClick?.();
          }
        }}
        class="relative w-full"
        style={{
          height: `${
            layout().totalHeight +
            (props.loadingMore ? layout().placeholderHeight : 0)
          }px`,
        }}
      >
        <For each={visibleCards()}>
          {(slot) => (
            <GridCard
              slot={slot}
              onSelect={props.onSelect}
              onToggleBookmark={props.onToggleBookmark}
              isScrolling={isScrolling}
            />
          )}
        </For>

        <Show when={props.loadingMore}>
          <For each={layout().colBottoms}>
            {(col) => (
              <div
                aria-hidden="true"
                class="pointer-events-none absolute rounded-lg border border-neutral-800/60 bg-neutral-900/70"
                style={{
                  transform: `translate3d(${col.x}px, ${col.y}px, 0)`,
                  width: `${col.width}px`,
                  height: `${col.height}px`,
                }}
              />
            )}
          </For>
        </Show>
      </div>
    </div>
  );
}

interface GridCardProps {
  slot: CardSlot;
  onSelect: (artwork: Artwork, sourceRect?: DOMRect) => void;
  onToggleBookmark?: (artwork: Artwork) => void;
  isScrolling: () => boolean;
}

function GridCard(props: GridCardProps) {
  const artwork = () => props.slot.artwork();
  const rect = () => props.slot.rect();
  const [decoded, setDecoded] = createSignal(decodedCardIds.has(artwork().id));
  const [showTags, setShowTags] = createSignal(false);
  const [heartPopping, setHeartPopping] = createSignal(false);
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let tagTimer: ReturnType<typeof setTimeout> | undefined;
  let heartPopTimer: ReturnType<typeof setTimeout> | undefined;
  let prefetchStarted = false;

  onMount(() => {
    if (import.meta.env.DEV) devCounters.mounted += 1;
  });

  const clearHoverTimers = () => {
    if (hoverTimer !== undefined) {
      clearTimeout(hoverTimer);
      hoverTimer = undefined;
    }
    if (tagTimer !== undefined) {
      clearTimeout(tagTimer);
      tagTimer = undefined;
    }
    setShowTags(false);
  };

  const handleMouseEnter = () => {
    if (props.isScrolling()) return;
    const art = artwork();
    const hoverItems = art.pages
      .slice(0, art.page_count > 1 ? 3 : 1)
      .flatMap((p, pageIdx) =>
        p.large
          ? [
              {
                illust_id: art.id,
                page_index: pageIdx,
                tier: "large",
                url: p.large,
              },
            ]
          : [],
      );
    if (hoverItems.length > 0) {
      hoverTimer = setTimeout(() => {
        if (props.isScrolling()) return;
        prefetchStarted = true;
        if (import.meta.env.DEV) devCounters.ipc += 1;
        void invoke("prefetch_hover", { items: hoverItems });
      }, 90);
    }

    tagTimer = setTimeout(() => {
      if (props.isScrolling()) return;
      setShowTags(true);
    }, 280);
  };

  const handleMouseLeave = () => {
    clearHoverTimers();
    if (prefetchStarted) {
      prefetchStarted = false;
      if (import.meta.env.DEV) devCounters.ipc += 1;
      void invoke("cancel_hover_prefetch");
    }
  };

  onCleanup(() => {
    if (import.meta.env.DEV) devCounters.unmounted += 1;
    clearHoverTimers();
    if (heartPopTimer !== undefined) clearTimeout(heartPopTimer);
  });

  const r18Label = () => getR18Label(artwork());

  const thumbUrl = () => {
    const art = artwork();
    const page0 = art.pages[0];
    if (!page0) return "";
    return buildPximgUrl(
      art.id,
      0,
      "medium",
      page0.medium || page0.square_medium,
    );
  };

  const handleLoad = (e: Event) => {
    const markDecoded = () => {
      if (import.meta.env.DEV) devCounters.decodes += 1;
      decodedCardIds.add(artwork().id);
      setDecoded(true);
    };
    if (decoded()) return;
    const img = e.currentTarget as HTMLImageElement;
    if (typeof img.decode === "function") {
      img.decode().then(markDecoded).catch(markDecoded);
    } else {
      markDecoded();
    }
  };

  return (
    <div
      onClick={(e) => {
        if (e.ctrlKey || e.metaKey) {
          e.preventDefault();
          enqueueArtwork(artwork());
          return;
        }
        props.onSelect(
          artwork(),
          (e.currentTarget as HTMLElement).getBoundingClientRect(),
        );
      }}
      onAuxClick={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          enqueueArtwork(artwork());
        }
      }}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      class="group absolute overflow-hidden rounded-lg bg-neutral-900 border border-neutral-800/70 cursor-pointer"
      style={{
        transform: `translate3d(${rect().x}px, ${rect().y}px, 0)`,
        width: `${rect().width}px`,
        height: `${rect().height}px`,
        contain: "layout style paint",
      }}
    >
      <img
        ref={(el) => {
          if (el.complete && el.naturalWidth > 0) {
            decodedCardIds.add(artwork().id);
            setDecoded(true);
          }
        }}
        src={thumbUrl()}
        alt={artwork().title}
        decoding="async"
        onLoad={handleLoad}
        class="h-full w-full object-cover"
        classList={{
          "opacity-100": decoded(),
          "opacity-0 transition-opacity duration-150": !decoded(),
        }}
      />

      {/* Top-right badges */}
      <div class="pointer-events-none absolute top-2 right-2 flex items-center gap-1">
        <Show when={r18Label()}>
          {(label) => (
            <span class="rounded bg-rose-600/90 px-1.5 py-0.5 text-[10px] font-bold text-white">
              {label()}
            </span>
          )}
        </Show>
        <Show when={artwork().is_ai_generated}>
          <span class="rounded bg-amber-500/80 px-1.5 py-0.5 text-[10px] font-bold text-black">
            AI
          </span>
        </Show>
        <Show when={artwork().page_count > 1}>
          <span class="rounded bg-black/75 px-1.5 py-0.5 text-[10px] font-semibold text-white">
            {artwork().page_count}P
          </span>
        </Show>
      </div>

      {/* Hover overlay: smooth animated tags in bottom third + title, artist, and circular bookmark */}
      <div class="absolute inset-x-0 bottom-0 flex max-h-[40%] flex-col justify-end gap-1.5 bg-gradient-to-t from-black/95 via-black/80 to-transparent p-2.5 pt-6 opacity-0 group-hover:opacity-100 transition-opacity duration-150">
        <Show when={artwork().tags.length > 0}>
          <div
            class="flex flex-wrap gap-1 overflow-hidden transition-all duration-200 ease-out"
            classList={{
              "max-h-14 opacity-100 translate-y-0": showTags(),
              "max-h-0 opacity-0 translate-y-1.5": !showTags(),
            }}
          >
            <For each={artwork().tags}>
              {(tag) => (
                <span class="rounded border border-white/10 bg-black/55 px-1.5 py-0.5 text-[10px] leading-tight text-neutral-100 truncate max-w-[9rem]">
                  #{tag.translated_name || tag.name}
                </span>
              )}
            </For>
          </div>
        </Show>

        <div class="flex items-end justify-between gap-2">
          <div class="min-w-0">
            <div class="truncate text-xs font-medium text-white">
              {artwork().title}
            </div>
            <div class="truncate text-[11px] text-neutral-300">
              {artwork().user_name}
            </div>
          </div>
          <Show when={props.onToggleBookmark}>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                setHeartPopping(false);
                requestAnimationFrame(() => setHeartPopping(true));
                if (heartPopTimer !== undefined) clearTimeout(heartPopTimer);
                heartPopTimer = setTimeout(() => setHeartPopping(false), 190);
                props.onToggleBookmark?.(artwork());
              }}
              class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full border transition-colors"
              classList={{
                "animate-heart-pop": heartPopping(),
                "border-rose-400/60 bg-rose-500 text-white shadow-sm":
                  artwork().is_bookmarked,
                "border-white/15 bg-black/60 text-neutral-200 backdrop-blur-sm hover:border-rose-400/50 hover:bg-rose-500/80 hover:text-white":
                  !artwork().is_bookmarked,
              }}
              title={artwork().is_bookmarked ? "Remove bookmark" : "Bookmark"}
              aria-label={artwork().is_bookmarked ? "Remove bookmark" : "Bookmark"}
            >
              <svg
                xmlns="http://www.w3.org/2000/svg"
                viewBox="0 0 24 24"
                fill={artwork().is_bookmarked ? "currentColor" : "none"}
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                class="h-3.5 w-3.5 translate-y-[0.5px]"
              >
                <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" />
              </svg>
            </button>
          </Show>
        </div>
      </div>
    </div>
  );
}
