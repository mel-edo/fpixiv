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
import type { Artwork, PaginatedArtworks } from "../stores/types";
import { isArtworkBlacklisted } from "../stores/blacklist";
import { uiZoom } from "../stores/ui";
import { enqueueArtwork, viewerQueue } from "../stores/viewer";
import { getR18Label } from "../utils/artwork";
import { buildPximgUrl } from "../utils/pximg";

interface RelatedPanelProps {
  illustId: number;
  onSelectArtwork: (artwork: Artwork) => void;
  onClose?: () => void;
  onBackdropClick?: () => void;
  inline?: boolean;
}

const GAP = 12;

export function RelatedPanel(props: RelatedPanelProps) {
  const [items, setItems] = createSignal<Artwork[]>([]);
  const [nextOffset, setNextOffset] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [gridWidth, setGridWidth] = createSignal(1024);

  let gridRef: HTMLDivElement | undefined;

  onMount(() => {
    if (!gridRef) return;
    setGridWidth(gridRef.clientWidth);
    const ro = new ResizeObserver(() => {
      if (gridRef) setGridWidth(gridRef.clientWidth);
    });
    ro.observe(gridRef);
    onCleanup(() => ro.disconnect());
  });

  const loadRelated = async (offset: string | null, append = false) => {
    setLoading(true);
    setError(null);
    try {
      const page = await invoke<PaginatedArtworks>("get_related_illusts", {
        illustId: props.illustId,
        offset,
      });
      const clean = page.items.filter((a) => !isArtworkBlacklisted(a));
      setItems((prev) => (append ? [...prev, ...clean] : clean));
      setNextOffset(page.next_offset);

      const topBatch = clean.slice(0, 8).flatMap((art) => {
        const p0 = art.pages[0];
        if (!p0) return [];
        const url = p0.medium || p0.square_medium;
        if (!url) return [];
        return [
          {
            illust_id: art.id,
            page_index: 0,
            tier: "medium",
            url,
          },
        ];
      });
      if (topBatch.length > 0) {
        void invoke("prefetch_low_priority", { items: topBatch });
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  createEffect(() => {
    props.illustId;
    void loadRelated(null, false);
  });

  // Static JS-positioned masonry (identical to VirtualGrid, zero CSS column reflow lag)
  const masonry = createMemo(() => {
    const width = Math.max(240, gridWidth());
    const targetColWidth = Math.round(210 * (uiZoom() / 100));
    const cols = props.inline
      ? Math.max(1, Math.floor((width + GAP) / (targetColWidth + GAP)))
      : 2;
    const colWidth = Math.floor((width - GAP * (cols - 1)) / cols);
    const colHeights = new Array<number>(cols).fill(0);

    const cards = items().map((art) => {
      let shortest = 0;
      for (let i = 1; i < cols; i++) {
        if (colHeights[i] < colHeights[shortest]) shortest = i;
      }
      const ratio = art.width > 0 ? art.height / art.width : 1;
      const clamped = Math.min(2.4, Math.max(0.45, ratio));
      const height = Math.round(colWidth * clamped);
      const x = shortest * (colWidth + GAP);
      const y = colHeights[shortest];
      colHeights[shortest] = y + height + GAP;
      return { art, x, y, width: colWidth, height };
    });

    return {
      cards,
      totalHeight: Math.max(...colHeights, 0),
    };
  });

  const handleEmptyClick = (e: MouseEvent) => {
    if (props.inline && e.target === e.currentTarget) {
      props.onBackdropClick?.();
    }
  };

  return (
    <aside
      onClick={handleEmptyClick}
      class={
        props.inline
          ? "w-full border-t border-neutral-800/80 bg-neutral-950/75 px-6 py-6 text-xs"
          : "w-80 shrink-0 flex flex-col border-l border-neutral-800 bg-neutral-900/90 text-xs"
      }
    >
      <div
        onClick={handleEmptyClick}
        class={
          props.inline
            ? "mx-auto max-w-6xl mb-4 flex items-center justify-between"
            : "flex items-center justify-between border-b border-neutral-800 px-4 py-3"
        }
      >
        <h3
          class={
            props.inline
              ? "text-sm font-semibold text-white"
              : "font-semibold text-white"
          }
        >
          Related Artworks
        </h3>
        <Show when={!props.inline && props.onClose}>
          <button
            type="button"
            onClick={() => props.onClose?.()}
            class="text-neutral-400 hover:text-white px-1.5 py-0.5 rounded"
          >
            ×
          </button>
        </Show>
      </div>

      <div
        onClick={handleEmptyClick}
        class={
          props.inline
            ? "mx-auto max-w-6xl space-y-4"
            : "flex-1 overflow-y-auto p-3 space-y-3"
        }
      >
        <Show when={error()}>
          <div class="rounded border border-red-500/30 bg-red-500/10 p-2 text-red-300">
            {error()}
          </div>
        </Show>

        <div
          ref={gridRef}
          onClick={handleEmptyClick}
          class="relative w-full"
          style={{ height: `${masonry().totalHeight}px` }}
        >
          <For each={masonry().cards}>
            {(card) => (
              <RelatedCard
                art={card.art}
                x={card.x}
                y={card.y}
                width={card.width}
                height={card.height}
                onSelect={props.onSelectArtwork}
              />
            )}
          </For>
        </div>

        <Show when={loading()}>
          <div class="py-2 text-center text-neutral-500">Loading related...</div>
        </Show>

        <Show when={nextOffset() && !loading()}>
          <button
            type="button"
            onClick={() => void loadRelated(nextOffset(), true)}
            class="w-full rounded-lg border border-neutral-700 bg-neutral-800 py-1.5 text-neutral-200 hover:bg-neutral-700"
          >
            Load More Related
          </button>
        </Show>
      </div>
    </aside>
  );
}

interface RelatedCardProps {
  art: Artwork;
  x: number;
  y: number;
  width: number;
  height: number;
  onSelect: (artwork: Artwork) => void;
}

function RelatedCard(props: RelatedCardProps) {
  const [showTags, setShowTags] = createSignal(false);
  let tagTimer: ReturnType<typeof setTimeout> | undefined;

  const handleMouseEnter = () => {
    tagTimer = setTimeout(() => setShowTags(true), 280);
  };

  const handleMouseLeave = () => {
    if (tagTimer !== undefined) {
      clearTimeout(tagTimer);
      tagTimer = undefined;
    }
    setShowTags(false);
  };

  onCleanup(handleMouseLeave);

  const src = () => {
    const p0 = props.art.pages[0];
    return p0
      ? buildPximgUrl(
          props.art.id,
          0,
          "medium",
          p0.medium || p0.square_medium,
        )
      : "";
  };

  const r18Label = () => getR18Label(props.art);
  const isQueued = () => viewerQueue().some((a) => a.id === props.art.id);

  return (
    <div
      onClick={(e) => {
        if (e.ctrlKey || e.metaKey) {
          e.preventDefault();
          enqueueArtwork(props.art);
          return;
        }
        props.onSelect(props.art);
      }}
      onAuxClick={(e) => {
        if (e.button === 1) {
          e.preventDefault();
          enqueueArtwork(props.art);
        }
      }}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      class="group absolute overflow-hidden rounded-lg border border-neutral-800/80 bg-neutral-900 text-left cursor-pointer"
      style={{
        transform: `translate3d(${props.x}px, ${props.y}px, 0)`,
        width: `${props.width}px`,
        height: `${props.height}px`,
        contain: "layout style paint",
      }}
    >
      <img
        src={src()}
        alt={props.art.title}
        loading="lazy"
        decoding="async"
        class="h-full w-full object-cover"
      />

      {/* Top-left Queue (+) button (middle-click / Ctrl+click also queues) */}
      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          enqueueArtwork(props.art);
        }}
        title="Add to Up Next Queue (or Middle-click / Ctrl+click)"
        class="absolute top-1.5 left-1.5 flex h-6 w-6 items-center justify-center rounded-full text-xs font-bold transition-all"
        classList={{
          "bg-sky-500 text-white opacity-100": isQueued(),
          "bg-black/65 text-neutral-200 opacity-0 group-hover:opacity-100 hover:bg-sky-500":
            !isQueued(),
        }}
      >
        {isQueued() ? "✓" : "+"}
      </button>

      <div class="pointer-events-none absolute top-1.5 right-1.5 flex items-center gap-1">
        <Show when={r18Label()}>
          {(label) => (
            <span class="rounded bg-rose-600/90 px-1.5 py-0.5 text-[10px] font-bold text-white">
              {label()}
            </span>
          )}
        </Show>
        <Show when={props.art.is_ai_generated}>
          <span class="rounded bg-amber-500/80 px-1.5 py-0.5 text-[10px] font-bold text-black">
            AI
          </span>
        </Show>
        <Show when={props.art.page_count > 1}>
          <span class="rounded bg-black/75 px-1.5 py-0.5 text-[10px] font-semibold text-white">
            {props.art.page_count}P
          </span>
        </Show>
      </div>

      <Show when={props.art.tags.length > 0}>
        <div
          class="pointer-events-none absolute inset-x-0 bottom-0 flex flex-wrap gap-1 overflow-hidden bg-gradient-to-t from-black/90 via-black/65 to-transparent p-2 transition-all duration-200 ease-out"
          classList={{
            "max-h-[34%] opacity-100 translate-y-0": showTags(),
            "max-h-0 opacity-0 translate-y-1.5 py-0": !showTags(),
          }}
        >
          <For each={props.art.tags}>
            {(tag) => (
              <span class="rounded bg-white/15 px-1.5 py-0.5 text-[10px] leading-tight text-neutral-100 truncate max-w-[8rem]">
                #{tag.translated_name || tag.name}
              </span>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
