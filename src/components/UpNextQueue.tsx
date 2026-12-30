import { For, Show, createSignal, onCleanup } from "solid-js";
import {
  activeArtwork,
  clearViewerQueue,
  openArtwork,
  removeFromQueue,
  viewerQueue,
} from "../stores/viewer";
import { buildPximgUrl } from "../utils/pximg";

export function UpNextQueue() {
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

  onCleanup(() => {
    if (queueHoverTimer !== undefined) clearTimeout(queueHoverTimer);
  });

  return (
    <Show when={viewerQueue().length > 0}>
      <div
        onClick={(e) => e.stopPropagation()}
        onMouseEnter={openQueueHover}
        onMouseLeave={closeQueueHover}
        class="fixed bottom-5 right-5 z-50 flex flex-col items-end"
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
                  openArtwork(item, 0, activeArtwork() !== null);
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
                          item.pages[0].square_medium || item.pages[0].medium,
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
              <span class="rounded-md bg-neutral-800 px-1.5 py-0.5 font-mono text-[11px] text-neutral-300">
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
                      openArtwork(item, 0, activeArtwork() !== null);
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
  );
}
