import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Comment, PaginatedComments } from "../stores/types";
import { buildPximgUrl } from "../utils/pximg";

interface CommentsDrawerProps {
  illustId: number;
  onClose: () => void;
}

export function CommentsDrawer(props: CommentsDrawerProps) {
  const [comments, setComments] = createSignal<Comment[]>([]);
  const [nextOffset, setNextOffset] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  let activeReqId = 0;

  const loadComments = async (offset: string | null, append = false) => {
    const reqId = ++activeReqId;
    setLoading(true);
    setError(null);
    try {
      const page = await invoke<PaginatedComments>("get_illust_comments", {
        illustId: props.illustId,
        offset,
      });
      if (reqId !== activeReqId) return;
      setComments((prev) => (append ? [...prev, ...page.items] : page.items));
      setNextOffset(page.next_offset);
    } catch (err) {
      if (reqId !== activeReqId) return;
      setError(String(err));
    } finally {
      if (reqId === activeReqId) {
        setLoading(false);
      }
    }
  };

  const illustId = createMemo(() => props.illustId);

  createEffect(() => {
    illustId();
    setComments([]);
    setNextOffset(null);
    void loadComments(null, false);
  });

  return (
    <aside class="w-80 shrink-0 flex flex-col border-l border-neutral-800 bg-neutral-900/90 text-xs animate-viewer-fade">
      <div class="flex items-center justify-between border-b border-neutral-800 px-4 py-3">
        <h3 class="font-semibold text-white">Comments</h3>
        <button
          type="button"
          onClick={props.onClose}
          class="text-neutral-400 hover:text-white px-1.5 py-0.5 rounded"
        >
          ×
        </button>
      </div>

      <div class="flex-1 overflow-y-auto p-3 space-y-3">
        <Show when={error()}>
          <div class="flex items-center justify-between gap-2 rounded border border-red-500/30 bg-red-500/10 p-2 text-red-300">
            <span class="min-w-0 break-words">{error()}</span>
            <button
              type="button"
              onClick={() => void loadComments(null, false)}
              class="shrink-0 rounded border border-red-400/40 px-2 py-0.5 text-[11px] hover:bg-red-500/20"
            >
              Retry
            </button>
          </div>
        </Show>

        <Show when={!loading() && comments().length === 0 && !error()}>
          <div class="py-8 text-center text-neutral-500">No comments yet.</div>
        </Show>

        <For each={comments()}>
          {(c) => (
            <div class="flex gap-2.5 rounded-lg border border-neutral-800/70 bg-neutral-950/60 p-2.5 animate-viewer-fade">
              <img
                src={
                  c.user_avatar_url
                    ? buildPximgUrl(c.user_id, 0, "square_medium", c.user_avatar_url)
                    : ""
                }
                alt={c.user_name}
                loading="lazy"
                class="h-7 w-7 shrink-0 rounded-full object-cover bg-neutral-800"
              />
              <div class="min-w-0 flex-1">
                <div class="flex items-baseline justify-between gap-2">
                  <span class="truncate font-medium text-neutral-200">
                    {c.user_name}
                  </span>
                </div>
                <p class="mt-1 whitespace-pre-wrap break-words text-neutral-300 leading-relaxed">
                  {c.comment}
                </p>
              </div>
            </div>
          )}
        </For>

        <Show when={loading()}>
          <For each={comments().length === 0 ? [0, 1, 2, 3, 4] : [0, 1]}>
            {() => (
              <div class="flex gap-2.5 rounded-lg border border-neutral-800/70 bg-neutral-950/60 p-2.5">
                <div class="h-7 w-7 shrink-0 rounded-full bg-neutral-800" />
                <div class="flex-1 space-y-2 py-0.5">
                  <div class="h-2.5 w-24 rounded bg-neutral-800" />
                  <div class="h-2.5 w-full rounded bg-neutral-800/70" />
                  <div class="h-2.5 w-3/4 rounded bg-neutral-800/70" />
                </div>
              </div>
            )}
          </For>
        </Show>

        <Show when={nextOffset() && !loading()}>
          <button
            type="button"
            onClick={() => void loadComments(nextOffset(), true)}
            class="w-full rounded-lg border border-neutral-700 bg-neutral-800 py-1.5 text-neutral-200 hover:bg-neutral-700"
          >
            Load More Comments
          </button>
        </Show>
      </div>
    </aside>
  );
}
