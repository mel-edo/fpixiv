import { For, Show, createEffect, createSignal } from "solid-js";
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

  const loadComments = async (offset: string | null, append = false) => {
    setLoading(true);
    setError(null);
    try {
      const page = await invoke<PaginatedComments>("get_illust_comments", {
        illustId: props.illustId,
        offset,
      });
      setComments((prev) => (append ? [...prev, ...page.items] : page.items));
      setNextOffset(page.next_offset);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  createEffect(() => {
    props.illustId;
    void loadComments(null, false);
  });

  return (
    <aside class="w-80 shrink-0 flex flex-col border-l border-neutral-800 bg-neutral-900/90 text-xs">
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
          <div class="rounded border border-red-500/30 bg-red-500/10 p-2 text-red-300">
            {error()}
          </div>
        </Show>

        <Show when={!loading() && comments().length === 0 && !error()}>
          <div class="py-8 text-center text-neutral-500">No comments yet.</div>
        </Show>

        <For each={comments()}>
          {(c) => (
            <div class="flex gap-2.5 rounded-lg border border-neutral-800/70 bg-neutral-950/60 p-2.5">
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
          <div class="py-2 text-center text-neutral-500">Loading comments...</div>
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
