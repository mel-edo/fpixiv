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
      <div class="group pointer-events-auto flex origin-bottom scale-95 flex-col items-center gap-1 rounded-lg border border-white/10 bg-black/50 px-2.5 py-1 backdrop-blur-sm opacity-60 transition-all duration-200 ease-out hover:scale-110 hover:border-neutral-700 hover:bg-neutral-900/95 hover:opacity-100 hover:shadow-xl">
        <div class="flex items-center gap-2 text-[10px] font-mono text-neutral-300 leading-none transition-colors group-hover:text-white">
          <span>
            {props.currentPage + 1}/{props.pageCount}
          </span>
          <span class="text-neutral-400 group-hover:text-neutral-300">
            {cachedCount()}/{props.pageCount} cached
          </span>
        </div>

        <div class="flex h-1 w-36 gap-0.5 overflow-hidden rounded-full bg-white/15 transition-all duration-200 group-hover:h-1.5">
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
                    "bg-white/90 group-hover:bg-white": isCurrent(),
                    "bg-sky-400/60 group-hover:bg-sky-400/85": !isCurrent() && isCached(),
                    "bg-white/15 hover:bg-white/35":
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
