import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, PaginatedArtworks } from "../stores/types";
import { isArtworkBlacklisted } from "../stores/blacklist";
import { VirtualGrid } from "./VirtualGrid";

interface RelatedPanelProps {
  illustId: number;
  sourceArtwork?: Artwork;
  onSelectArtwork: (artwork: Artwork) => void;
  onClose?: () => void;
  onBackdropClick?: () => void;
  scrollParent?: HTMLDivElement;
  inline?: boolean;
}

export function RelatedPanel(props: RelatedPanelProps) {
  const [items, setItems] = createSignal<Artwork[]>([]);
  const [nextOffset, setNextOffset] = createSignal<string | null>(null);
  const [seedIllustId, setSeedIllustId] = createSignal(props.illustId);
  const [exhausted, setExhausted] = createSignal(false);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  let activeReqId = 0;
  const usedSeeds = new Set<number>();
  const directRelatedIds = new Set<number>();

  const pickNextSeed = (): Artwork | undefined => {
    const candidates = items().filter((a) => !usedSeeds.has(a.id));
    if (candidates.length === 0) return undefined;

    const src = props.sourceArtwork;
    const srcTags = new Set(
      (src?.tags ?? []).map((t) => t.name.toLowerCase()),
    );
    const srcUserId = src?.user_id;

    let best = candidates[0];
    let bestScore = -Infinity;
    for (const c of candidates) {
      let score = 0;
      if (srcTags.size > 0) {
        let overlap = 0;
        for (const t of c.tags) {
          if (srcTags.has(t.name.toLowerCase())) overlap += 1;
        }
        score += overlap * 10;
      }
      if (srcUserId !== undefined && c.user_id === srcUserId) {
        score += 8;
      }
      if (directRelatedIds.has(c.id)) {
        score += 4;
      }
      score += Math.min(6, Math.log10(Math.max(10, c.total_bookmarks)));
      if (score > bestScore) {
        bestScore = score;
        best = c;
      }
    }
    return best;
  };

  const loadRelated = async (
    targetId: number,
    offset: string | null,
    append = false,
  ) => {
    const reqId = ++activeReqId;
    setLoading(true);
    setError(null);
    try {
      const page = await invoke<PaginatedArtworks>("get_related_illusts", {
        illustId: targetId,
        offset,
      });
      if (reqId !== activeReqId) return;
      const clean = page.items.filter(
        (a) => a.id !== props.illustId && !isArtworkBlacklisted(a),
      );
      if (targetId === props.illustId) {
        for (const a of clean) directRelatedIds.add(a.id);
      }
      let addedCount = clean.length;
      setItems((prev) => {
        if (!append) return clean;
        const seen = new Set(prev.map((a) => a.id));
        const fresh = clean.filter((a) => !seen.has(a.id));
        addedCount = fresh.length;
        return [...prev, ...fresh];
      });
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

      // If a chained seed yielded zero new items and no next_offset, advance to the next best seed.
      if (append && addedCount === 0 && !page.next_offset) {
        const nextSeed = pickNextSeed();
        if (nextSeed) {
          usedSeeds.add(nextSeed.id);
          setSeedIllustId(nextSeed.id);
          void loadRelated(nextSeed.id, null, true);
          return;
        }
        setExhausted(true);
      }
    } catch (err) {
      if (reqId !== activeReqId) return;
      setError(String(err));
    } finally {
      if (reqId === activeReqId) {
        setLoading(false);
      }
    }
  };

  const loadMoreRelated = () => {
    if (loading() || exhausted()) return;
    const off = nextOffset();
    if (off) {
      void loadRelated(seedIllustId(), off, true);
      return;
    }
    const nextSeed = pickNextSeed();
    if (nextSeed) {
      usedSeeds.add(nextSeed.id);
      setSeedIllustId(nextSeed.id);
      void loadRelated(nextSeed.id, null, true);
    } else {
      setExhausted(true);
    }
  };

  const illustId = createMemo(() => props.illustId);

  createEffect(() => {
    const id = illustId();
    usedSeeds.clear();
    directRelatedIds.clear();
    usedSeeds.add(id);
    setSeedIllustId(id);
    setExhausted(false);
    setItems([]);
    setNextOffset(null);
    void loadRelated(id, null, false);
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
          <div class="flex items-center justify-between gap-2 rounded border border-red-500/30 bg-red-500/10 p-2 text-red-300">
            <span class="min-w-0 break-words">{error()}</span>
            <button
              type="button"
              onClick={() => void loadRelated(props.illustId, null, false)}
              class="shrink-0 rounded border border-red-400/40 px-2 py-0.5 text-[11px] hover:bg-red-500/20"
            >
              Retry
            </button>
          </div>
        </Show>

        <Show
          when={items().length > 0}
          fallback={
            <Show
              when={loading()}
              fallback={
                <Show when={!error()}>
                  <div class="py-8 text-center text-neutral-500">
                    No related artworks found.
                  </div>
                </Show>
              }
            >
              <div
                class={
                  props.inline
                    ? "grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-3"
                    : "grid grid-cols-2 gap-2"
                }
              >
                <For each={props.inline ? [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] : [0, 1, 2, 3, 4, 5]}>
                  {() => (
                    <div class="aspect-[3/4] rounded-lg border border-neutral-800/70 bg-neutral-900" />
                  )}
                </For>
              </div>
            </Show>
          }
        >
          <div class="animate-viewer-fade flex-1 flex flex-col min-h-0">
            <VirtualGrid
              artworks={items()}
              onSelect={props.onSelectArtwork}
              onLoadMore={loadMoreRelated}
              loadingMore={loading()}
              targetCardWidth={props.inline ? 210 : 135}
              scrollParent={props.inline ? props.scrollParent : undefined}
              onBackdropClick={props.inline ? props.onBackdropClick : undefined}
            />
          </div>
        </Show>

        <Show when={exhausted() && !loading() && items().length > 0}>
          <div class="py-4 text-center text-[11px] text-neutral-500">
            End of related artworks
          </div>
        </Show>

        <Show when={!exhausted() && !loading() && items().length > 0}>
          <button
            type="button"
            onClick={loadMoreRelated}
            class="w-full rounded-lg border border-neutral-700 bg-neutral-800 py-1.5 text-neutral-200 hover:bg-neutral-700"
          >
            Load More Related
          </button>
        </Show>
      </div>
    </aside>
  );
}
