import { Show, createEffect, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, PaginatedArtworks } from "../stores/types";
import { isArtworkBlacklisted } from "../stores/blacklist";
import { VirtualGrid } from "./VirtualGrid";

interface RelatedPanelProps {
  illustId: number;
  onSelectArtwork: (artwork: Artwork) => void;
  onClose?: () => void;
  onBackdropClick?: () => void;
  scrollParent?: HTMLDivElement;
  inline?: boolean;
}

export function RelatedPanel(props: RelatedPanelProps) {
  const [items, setItems] = createSignal<Artwork[]>([]);
  const [nextOffset, setNextOffset] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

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
            : "flex-1 flex flex-col min-h-0 p-2 space-y-3"
        }
      >
        <Show when={error()}>
          <div class="rounded border border-red-500/30 bg-red-500/10 p-2 text-red-300">
            {error()}
          </div>
        </Show>

        <VirtualGrid
          artworks={items()}
          onSelect={props.onSelectArtwork}
          onLoadMore={() => {
            const off = nextOffset();
            if (off && !loading()) {
              void loadRelated(off, true);
            }
          }}
          loadingMore={loading()}
          targetCardWidth={props.inline ? 210 : 135}
          scrollParent={props.inline ? props.scrollParent : undefined}
          onBackdropClick={props.inline ? props.onBackdropClick : undefined}
        />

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
