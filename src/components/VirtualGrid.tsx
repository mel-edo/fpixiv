import {
  For,
  Show,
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
import { BoundedSet } from "../utils/lruSet";

interface VirtualGridProps {
  artworks: Artwork[];
  onSelect: (artwork: Artwork) => void;
  onToggleBookmark: (artwork: Artwork) => void;
  onLoadMore: () => void;
  loadingMore?: boolean;
}

interface PositionedCard {
  artwork: Artwork;
  x: number;
  y: number;
  width: number;
  height: number;
}

const GAP = 12;
const PADDING = 16;
const OVERSCAN_PX = 1400;
const SCROLL_BUCKET_PX = 240;
const SPATIAL_BUCKET_HEIGHT = 500;

// Bounded cache of decoded artwork IDs so re-entering cards appear instantly without leaking heap.
const decodedCardIds = new BoundedSet<number>(500);

export function VirtualGrid(props: VirtualGridProps) {
  let containerRef: HTMLDivElement | undefined;

  const [containerWidth, setContainerWidth] = createSignal(1200);
  const [viewportHeight, setViewportHeight] = createSignal(800);
  const [scrollBucket, setScrollBucket] = createSignal(0);

  let rafId: number | null = null;
  let loadMoreTriggeredForCount = -1;

  onMount(() => {
    if (!containerRef) return;

    const updateSize = () => {
      if (!containerRef) return;
      setContainerWidth(containerRef.clientWidth);
      setViewportHeight(containerRef.clientHeight);
    };

    updateSize();
    const ro = new ResizeObserver(updateSize);
    ro.observe(containerRef);

    onCleanup(() => {
      ro.disconnect();
      if (rafId !== null) cancelAnimationFrame(rafId);
    });
  });

  const layout = createMemo(() => {
    const width = Math.max(320, containerWidth() - PADDING * 2);
    const targetColWidth = Math.round(250 * (uiZoom() / 100));
    const cols = Math.max(1, Math.floor((width + GAP) / (targetColWidth + GAP)));
    const colWidth = Math.floor((width - GAP * (cols - 1)) / cols);
    const colHeights = new Array<number>(cols).fill(PADDING);
    const positioned: PositionedCard[] = [];

    for (const artwork of props.artworks) {
      let shortest = 0;
      for (let i = 1; i < cols; i++) {
        if (colHeights[i] < colHeights[shortest]) {
          shortest = i;
        }
      }

      const ratio =
        artwork.width > 0 ? artwork.height / artwork.width : 1.33;
      // Clamp extreme aspect ratios in the grid while preserving exact container reservation
      const clampedRatio = Math.min(2.6, Math.max(0.4, ratio));
      const cardHeight = Math.round(colWidth * clampedRatio);
      const x = PADDING + shortest * (colWidth + GAP);
      const y = colHeights[shortest];

      positioned.push({
        artwork,
        x,
        y,
        width: colWidth,
        height: cardHeight,
      });

      colHeights[shortest] = y + cardHeight + GAP;
    }

    const totalHeight = Math.max(...colHeights, 0) + PADDING;

    // Index cards into 500px vertical spatial buckets for O(1) viewport slicing
    const buckets = new Map<number, PositionedCard[]>();
    for (const card of positioned) {
      const startB = Math.floor(card.y / SPATIAL_BUCKET_HEIGHT);
      const endB = Math.floor((card.y + card.height) / SPATIAL_BUCKET_HEIGHT);
      for (let b = startB; b <= endB; b++) {
        let arr = buckets.get(b);
        if (!arr) {
          arr = [];
          buckets.set(b, arr);
        }
        arr.push(card);
      }
    }

    return { buckets, totalHeight };
  });

  const visibleCards = createMemo(() => {
    const top = Math.max(0, scrollBucket() - OVERSCAN_PX);
    const bottom = scrollBucket() + viewportHeight() + OVERSCAN_PX;
    const startB = Math.floor(top / SPATIAL_BUCKET_HEIGHT);
    const endB = Math.floor(bottom / SPATIAL_BUCKET_HEIGHT);
    const { buckets } = layout();

    const seen = new Set<number>();
    const out: PositionedCard[] = [];
    for (let b = startB; b <= endB; b++) {
      const list = buckets.get(b);
      if (!list) continue;
      for (const item of list) {
        if (!seen.has(item.artwork.id)) {
          seen.add(item.artwork.id);
          out.push(item);
        }
      }
    }
    return out;
  });

  const handleScroll = () => {
    if (!containerRef || rafId !== null) return;
    rafId = requestAnimationFrame(() => {
      rafId = null;
      if (!containerRef) return;
      const st = containerRef.scrollTop;
      const bucket = Math.floor(st / SCROLL_BUCKET_PX) * SCROLL_BUCKET_PX;
      if (bucket !== scrollBucket()) {
        setScrollBucket(bucket);
      }

      const total = layout().totalHeight;
      const vh = containerRef.clientHeight;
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
      onScroll={handleScroll}
      class="relative flex-1 overflow-y-auto overflow-x-hidden bg-neutral-950 select-none"
      style={{ "contain": "strict" }}
    >
      <div
        class="relative w-full"
        style={{ height: `${layout().totalHeight}px` }}
      >
        <For each={visibleCards()}>
          {(card) => (
            <GridCard
              card={card}
              onSelect={props.onSelect}
              onToggleBookmark={props.onToggleBookmark}
            />
          )}
        </For>
      </div>

      <Show when={props.loadingMore}>
        <div class="py-4 text-center text-xs text-neutral-500">
          Loading more artworks...
        </div>
      </Show>
    </div>
  );
}

interface GridCardProps {
  card: PositionedCard;
  onSelect: (artwork: Artwork) => void;
  onToggleBookmark: (artwork: Artwork) => void;
}

function GridCard(props: GridCardProps) {
  const [decoded, setDecoded] = createSignal(
    decodedCardIds.has(props.card.artwork.id),
  );
  const [showTags, setShowTags] = createSignal(false);
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let tagTimer: ReturnType<typeof setTimeout> | undefined;

  const handleMouseEnter = () => {
    const page0 = props.card.artwork.pages[0];
    if (page0?.large) {
      hoverTimer = setTimeout(() => {
        void invoke("prefetch_low_priority", {
          items: [
            {
              illust_id: props.card.artwork.id,
              page_index: 0,
              tier: "large",
              url: page0.large,
            },
          ],
        });
      }, 90);
    }

    tagTimer = setTimeout(() => {
      setShowTags(true);
    }, 280);
  };

  const handleMouseLeave = () => {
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

  onCleanup(handleMouseLeave);

  const r18Label = () => getR18Label(props.card.artwork);

  const thumbUrl = () => {
    const page0 = props.card.artwork.pages[0];
    if (!page0) return "";
    // Use `medium` in the grid so opening the viewer has `medium` pre-cached at 0ms.
    return buildPximgUrl(
      props.card.artwork.id,
      0,
      "medium",
      page0.medium || page0.square_medium,
    );
  };

  const handleLoad = (e: Event) => {
    const markDecoded = () => {
      decodedCardIds.add(props.card.artwork.id);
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
          enqueueArtwork(props.card.artwork);
          return;
        }
        props.onSelect(props.card.artwork);
      }}
      onAuxClick={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          enqueueArtwork(props.card.artwork);
        }
      }}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      class="group absolute overflow-hidden rounded-lg bg-neutral-900 border border-neutral-800/70 cursor-pointer"
      style={{
        transform: `translate3d(${props.card.x}px, ${props.card.y}px, 0)`,
        width: `${props.card.width}px`,
        height: `${props.card.height}px`,
        contain: "layout style paint",
      }}
    >
      <img
        ref={(el) => {
          if (el.complete && el.naturalWidth > 0) {
            decodedCardIds.add(props.card.artwork.id);
            setDecoded(true);
          }
        }}
        src={thumbUrl()}
        alt={props.card.artwork.title}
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
        <Show when={props.card.artwork.is_ai_generated}>
          <span class="rounded bg-amber-500/80 px-1.5 py-0.5 text-[10px] font-bold text-black">
            AI
          </span>
        </Show>
        <Show when={props.card.artwork.page_count > 1}>
          <span class="rounded bg-black/75 px-1.5 py-0.5 text-[10px] font-semibold text-white">
            {props.card.artwork.page_count}P
          </span>
        </Show>
      </div>

      {/* Hover overlay: smooth animated tags in bottom third + title, artist, and circular bookmark */}
      <div class="absolute inset-x-0 bottom-0 flex max-h-[36%] flex-col justify-end gap-1.5 bg-gradient-to-t from-black/90 via-black/65 to-transparent p-2.5 opacity-0 group-hover:opacity-100 transition-opacity duration-150">
        <Show when={props.card.artwork.tags.length > 0}>
          <div
            class="flex flex-wrap gap-1 overflow-hidden transition-all duration-200 ease-out"
            classList={{
              "max-h-14 opacity-100 translate-y-0": showTags(),
              "max-h-0 opacity-0 translate-y-1.5": !showTags(),
            }}
          >
            <For each={props.card.artwork.tags}>
              {(tag) => (
                <span class="rounded bg-white/15 px-1.5 py-0.5 text-[10px] leading-tight text-neutral-100 truncate max-w-[9rem]">
                  #{tag.translated_name || tag.name}
                </span>
              )}
            </For>
          </div>
        </Show>

        <div class="flex items-end justify-between gap-2">
          <div class="min-w-0">
            <div class="truncate text-xs font-medium text-white">
              {props.card.artwork.title}
            </div>
            <div class="truncate text-[11px] text-neutral-300">
              {props.card.artwork.user_name}
            </div>
          </div>
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              props.onToggleBookmark(props.card.artwork);
            }}
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-xs leading-none transition-colors"
            classList={{
              "bg-rose-500 text-white": props.card.artwork.is_bookmarked,
              "bg-black/60 text-neutral-200 hover:bg-rose-500/80":
                !props.card.artwork.is_bookmarked,
            }}
            title={props.card.artwork.is_bookmarked ? "Remove bookmark" : "Bookmark"}
          >
            ♥
          </button>
        </div>
      </div>
    </div>
  );
}
