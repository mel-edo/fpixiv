import { For, Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { SizeTier } from "../utils/pximg";

interface PrefetchProgressPayload {
  illust_id: number;
  page_index: number;
  tier: SizeTier;
}

interface PrefetchBarProps {
  illustId: number;
  pageCount: number;
  currentPage: number;
  tier: SizeTier;
  onSelectPage: (page: number) => void;
}

export function PrefetchBar(props: PrefetchBarProps) {
  const [cachedPages, setCachedPages] = createSignal<boolean[]>([]);

  const refreshStatus = async () => {
    if (props.pageCount <= 1) return;
    try {
      const status = await invoke<boolean[]>("get_post_cache_status", {
        illustId: props.illustId,
        pageCount: props.pageCount,
        tier: props.tier,
      });
      setCachedPages(status);
    } catch {
      // Non-fatal UI indicator
    }
  };

  createEffect(() => {
    props.illustId;
    props.pageCount;
    props.tier;
    void refreshStatus();
  });

  onMount(() => {
    let unlisten: UnlistenFn | undefined;
    void listen<PrefetchProgressPayload>("prefetch-progress", (event) => {
      const p = event.payload;
      if (p.illust_id === props.illustId && p.tier === props.tier) {
        setCachedPages((prev) => {
          if (p.page_index >= prev.length) return prev;
          const next = prev.slice();
          next[p.page_index] = true;
          return next;
        });
      }
    }).then((fn) => {
      unlisten = fn;
    });

    onCleanup(() => {
      if (unlisten) unlisten();
    });
  });

  const cachedCount = () => cachedPages().filter(Boolean).length;

  return (
    <Show when={props.pageCount > 1}>
      <div class="pointer-events-auto flex flex-col items-center gap-1.5 rounded-xl border border-neutral-800/80 bg-neutral-900/85 px-3 py-2 backdrop-blur-md shadow-lg">
        <div class="flex items-center gap-3 text-[11px] font-mono text-neutral-300">
          <span>
            {props.currentPage + 1} / {props.pageCount}
          </span>
          <span class="text-neutral-500">
            {cachedCount()}/{props.pageCount} cached
          </span>
        </div>

        <div class="flex h-1.5 w-48 gap-0.5 overflow-hidden rounded-full bg-neutral-800">
          <For each={Array.from({ length: props.pageCount }, (_, i) => i)}>
            {(idx) => {
              const isCurrent = () => idx === props.currentPage;
              const isCached = () => cachedPages()[idx] ?? false;
              return (
                <button
                  type="button"
                  onClick={() => props.onSelectPage(idx)}
                  title={`Page ${idx + 1}${isCached() ? " (cached)" : " (pending)"}`}
                  class="h-full flex-1 transition-colors"
                  classList={{
                    "bg-white": isCurrent(),
                    "bg-sky-400/80": !isCurrent() && isCached(),
                    "bg-neutral-700 hover:bg-neutral-600":
                      !isCurrent() && !isCached(),
                  }}
                />
              );
            }}
          </For>
        </div>
      </div>
    </Show>
  );
}
