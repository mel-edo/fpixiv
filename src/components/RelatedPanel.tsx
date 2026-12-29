import { For, Show, createEffect, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, PaginatedArtworks } from "../stores/types";
import { buildPximgUrl } from "../utils/pximg";

interface RelatedPanelProps {
  illustId: number;
  onSelectArtwork: (artwork: Artwork) => void;
  onClose?: () => void;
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
      setItems((prev) => (append ? [...prev, ...page.items] : page.items));
      setNextOffset(page.next_offset);

      // Prefetch top 8 related thumbnails in the background at P3 priority
      const topBatch = page.items.slice(0, 8).flatMap((art) => {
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

  return (
    <aside
      class={
        props.inline
          ? "w-full border-t border-neutral-800/80 bg-neutral-950 px-6 py-6 text-xs"
          : "w-80 shrink-0 flex flex-col border-l border-neutral-800 bg-neutral-900/90 text-xs"
      }
    >
      <div
        class={
          props.inline
            ? "mx-auto max-w-6xl mb-4 flex items-center justify-between"
            : "flex items-center justify-between border-b border-neutral-800 px-4 py-3"
        }
      >
        <h3 class={props.inline ? "text-sm font-semibold text-white" : "font-semibold text-white"}>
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
          class={
            props.inline
              ? "columns-2 sm:columns-3 md:columns-4 lg:columns-5 gap-3"
              : "columns-2 gap-2"
          }
        >
          <For each={items()}>
            {(art) => {
              const p0 = art.pages[0];
              const src = p0
                ? buildPximgUrl(art.id, 0, "medium", p0.medium || p0.square_medium)
                : "";
              const ratio = art.width > 0 ? art.height / art.width : 1;
              const clampedRatio = Math.min(2.6, Math.max(0.4, ratio));
              return (
                <button
                  type="button"
                  onClick={() => props.onSelectArtwork(art)}
                  class="group relative mb-3 block w-full break-inside-avoid overflow-hidden rounded-lg border border-neutral-800 bg-neutral-950 text-left"
                  style={{
                    "aspect-ratio": `1 / ${clampedRatio}`,
                  }}
                >
                  <img
                    src={src}
                    alt={art.title}
                    loading="lazy"
                    decoding="async"
                    class="h-full w-full object-cover group-hover:scale-105 transition-transform duration-150"
                  />
                  <Show when={art.page_count > 1}>
                    <span class="absolute top-1.5 right-1.5 rounded bg-black/75 px-1 py-0.5 text-[10px] font-semibold text-white">
                      {art.page_count}P
                    </span>
                  </Show>
                </button>
              );
            }}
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
