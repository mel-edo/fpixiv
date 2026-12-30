import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Tag } from "../stores/types";
import {
  addBlacklistedTag,
  blacklistedTags,
  removeBlacklistedTag,
} from "../stores/blacklist";
import { MAX_ZOOM, MIN_ZOOM, applyUiZoom, uiZoom } from "../stores/ui";

interface CacheStats {
  l1_entries: number;
  l1_bytes: number;
  l2_bytes: number;
}

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
}

function formatMiB(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
}

export function SettingsModal(props: SettingsModalProps) {
  const [stats, setStats] = createSignal<CacheStats | null>(null);
  const [concurrency, setConcurrency] = createSignal(4);
  const [l2MaxGiB, setL2MaxGiB] = createSignal(5);
  const [statusMsg, setStatusMsg] = createSignal<string | null>(null);
  const [newBlacklistTag, setNewBlacklistTag] = createSignal("");
  const [tagSuggestions, setTagSuggestions] = createSignal<Tag[]>([]);
  const [relatedSuggestions, setRelatedSuggestions] = createSignal<Tag[]>([]);
  const [suggestionIdx, setSuggestionIdx] = createSignal(-1);
  const [suggestionsOpen, setSuggestionsOpen] = createSignal(false);
  const [showNerd, setShowNerd] = createSignal(false);

  let acTimer: ReturnType<typeof setTimeout> | undefined;
  let acRunId = 0;

  createEffect(() => {
    const raw = newBlacklistTag().trim();
    if (acTimer !== undefined) clearTimeout(acTimer);

    const hasNonAscii = /[^\x00-\x7F]/.test(raw);
    if (!props.open || !raw || (!hasNonAscii && raw.length < 2)) {
      setTagSuggestions([]);
      setRelatedSuggestions([]);
      setSuggestionsOpen(false);
      return;
    }

    const runId = ++acRunId;
    acTimer = setTimeout(() => {
      void (async () => {
        try {
          const res = await invoke<{
            autocomplete: Tag[];
            related: Tag[];
          }>("autocomplete_tags_smart", { word: raw });
          if (runId === acRunId) {
            const ac = res.autocomplete.slice(0, 8);
            const rel = res.related.slice(0, 5);
            setTagSuggestions(ac);
            setRelatedSuggestions(rel);
            setSuggestionIdx(-1);
            setSuggestionsOpen(ac.length > 0 || rel.length > 0);
          }
        } catch {
          if (runId === acRunId) {
            setTagSuggestions([]);
            setRelatedSuggestions([]);
            setSuggestionsOpen(false);
          }
        }
      })();
    }, 180);

    onCleanup(() => {
      if (acTimer !== undefined) clearTimeout(acTimer);
    });
  });

  const loadSettings = async () => {
    try {
      const [cacheStats, conc, l2Bytes] = await Promise.all([
        invoke<CacheStats>("get_cache_stats"),
        invoke<number>("get_prefetch_concurrency"),
        invoke<number>("get_l2_max_bytes"),
      ]);
      setStats(cacheStats);
      setConcurrency(conc);
      setL2MaxGiB(Math.max(1, Math.round(l2Bytes / (1024 * 1024 * 1024))));
    } catch {
      // ignore
    }
  };

  createEffect(() => {
    if (!props.open) return;
    setStatusMsg(null);
    void loadSettings();

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        props.onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => window.removeEventListener("keydown", onKeyDown));
  });

  const handleConcurrencyChange = async (val: number) => {
    setConcurrency(val);
    await invoke("set_prefetch_concurrency", { concurrency: val });
  };

  const handleL2LimitChange = async (gib: number) => {
    setL2MaxGiB(gib);
    await invoke("set_l2_max_bytes", {
      maxBytes: gib * 1024 * 1024 * 1024,
    });
    await loadSettings();
  };

  const handleEvictCache = async () => {
    const evicted = await invoke<number>("run_cache_eviction");
    await loadSettings();
    setStatusMsg(`L1 cleared; evicted ${evicted} L2 entries.`);
  };

  const handleAddBlacklist = (e: Event) => {
    e.preventDefault();
    const val = newBlacklistTag().trim();
    if (!val) return;
    addBlacklistedTag(val);
    setNewBlacklistTag("");
    setTagSuggestions([]);
    setRelatedSuggestions([]);
    setSuggestionsOpen(false);
  };

  const applyBlacklistSuggestion = (tag: Tag) => {
    addBlacklistedTag(tag.name);
    setNewBlacklistTag("");
    setTagSuggestions([]);
    setRelatedSuggestions([]);
    setSuggestionsOpen(false);
  };

  const allBlacklistSuggestions = () => [
    ...tagSuggestions(),
    ...relatedSuggestions(),
  ];

  const handleBlacklistKeyDown = (e: KeyboardEvent) => {
    const all = allBlacklistSuggestions();
    if (!suggestionsOpen() || all.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSuggestionIdx((i) => (i + 1) % all.length);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSuggestionIdx((i) => (i <= 0 ? all.length - 1 : i - 1));
    } else if (e.key === "Enter" && suggestionIdx() >= 0) {
      e.preventDefault();
      const picked = all[suggestionIdx()];
      if (picked) applyBlacklistSuggestion(picked);
    } else if (e.key === "Escape") {
      e.stopPropagation();
      setSuggestionsOpen(false);
    }
  };

  return (
    <Show when={props.open}>
      <div
        onClick={(e) => {
          if (e.target === e.currentTarget) props.onClose();
        }}
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4"
      >
        <div class="w-full max-w-md rounded-xl border border-neutral-800 bg-neutral-900 p-6 shadow-2xl space-y-5">
          <div class="flex items-center justify-between">
            <h2 class="text-lg font-semibold text-white">Settings</h2>
            <button
              type="button"
              onClick={props.onClose}
              aria-label="Close"
              title="Close (Esc)"
              class="rounded-md px-2 py-1 text-sm leading-none text-neutral-400 hover:bg-red-500/15 hover:text-red-400 transition-colors"
            >
              ✕
            </button>
          </div>

          {/* Normal Settings: Overall UI Zoom */}
          <div class="space-y-2">
            <div class="flex items-center justify-between">
              <h3 class="text-xs font-semibold uppercase tracking-wider text-neutral-400">
                Interface Zoom
              </h3>
              <div class="flex items-center gap-2">
                <span class="font-mono text-xs text-sky-400">{uiZoom()}%</span>
                <Show when={uiZoom() !== 100}>
                  <button
                    type="button"
                    onClick={() => applyUiZoom(100)}
                    class="text-[11px] text-neutral-400 hover:text-white"
                  >
                    Reset
                  </button>
                </Show>
              </div>
            </div>
            <input
              type="range"
              min={MIN_ZOOM}
              max={MAX_ZOOM}
              step={5}
              value={uiZoom()}
              onInput={(e) => applyUiZoom(Number(e.currentTarget.value))}
              class="w-full accent-sky-500"
            />
            <p class="text-[11px] text-neutral-500">
              Shortcut: <code class="text-neutral-300 font-mono">Ctrl + =</code> /{" "}
              <code class="text-neutral-300 font-mono">Ctrl + -</code> /{" "}
              <code class="text-neutral-300 font-mono">Ctrl + 0</code>
            </p>
          </div>

          {/* Normal Settings: Blacklisted Tags */}
          <div class="space-y-2.5">
            <div>
              <h3 class="text-xs font-semibold uppercase tracking-wider text-neutral-400">
                Blacklisted Tags
              </h3>
              <p class="mt-0.5 text-[11px] text-neutral-500">
                Artworks with these tags (English or Japanese) are always hidden.
              </p>
            </div>

            <form onSubmit={handleAddBlacklist} class="relative flex gap-2">
              <div class="relative flex-1">
                <input
                  type="text"
                  value={newBlacklistTag()}
                  onInput={(e) => setNewBlacklistTag(e.currentTarget.value)}
                  onKeyDown={handleBlacklistKeyDown}
                  onBlur={() => setTimeout(() => setSuggestionsOpen(false), 150)}
                  placeholder="e.g. gore, ai_generated, R-18G"
                  class="w-full rounded-lg border border-neutral-700 bg-neutral-950 px-3 py-1.5 text-xs text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none"
                />

                <Show
                  when={
                    suggestionsOpen() &&
                    (tagSuggestions().length > 0 || relatedSuggestions().length > 0)
                  }
                >
                  <div class="absolute left-0 right-0 top-full z-50 mt-1 max-h-56 overflow-y-auto rounded-lg border border-neutral-700 bg-neutral-900 shadow-2xl">
                    <For each={tagSuggestions()}>
                      {(tag, idx) => (
                        <button
                          type="button"
                          onMouseDown={(e) => {
                            e.preventDefault();
                            applyBlacklistSuggestion(tag);
                          }}
                          class="flex w-full items-center justify-between px-3 py-1.5 text-left text-xs transition-colors"
                          classList={{
                            "bg-sky-500/20 text-white":
                              suggestionIdx() === idx(),
                            "text-neutral-200 hover:bg-neutral-800":
                              suggestionIdx() !== idx(),
                          }}
                        >
                          <span class="font-medium text-sky-300">
                            #{tag.name}
                          </span>
                          <Show when={tag.translated_name}>
                            <span class="text-neutral-400">
                              {tag.translated_name}
                            </span>
                          </Show>
                        </button>
                      )}
                    </For>
                    <Show when={relatedSuggestions().length > 0}>
                      <div class="border-t border-b border-neutral-800/70 px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-neutral-500">
                        Related
                      </div>
                      <For each={relatedSuggestions()}>
                        {(rel, relIdx) => {
                          const globalIdx = () =>
                            tagSuggestions().length + relIdx();
                          return (
                            <button
                              type="button"
                              onMouseDown={(e) => {
                                e.preventDefault();
                                applyBlacklistSuggestion(rel);
                              }}
                              class="flex w-full items-center justify-between px-3 py-1.5 text-left text-xs transition-colors"
                              classList={{
                                "bg-sky-500/20 text-white":
                                  suggestionIdx() === globalIdx(),
                                "text-neutral-200 hover:bg-neutral-800":
                                  suggestionIdx() !== globalIdx(),
                              }}
                            >
                              <span class="font-medium text-indigo-300">
                                #{rel.name}
                              </span>
                              <Show when={rel.translated_name}>
                                <span class="text-neutral-400">
                                  {rel.translated_name}
                                </span>
                              </Show>
                            </button>
                          );
                        }}
                      </For>
                    </Show>
                  </div>
                </Show>
              </div>
              <button
                type="submit"
                class="rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-400"
              >
                Add
              </button>
            </form>

            <Show
              when={blacklistedTags().length > 0}
              fallback={
                <div class="text-[11px] text-neutral-500">
                  No blacklisted tags yet.
                </div>
              }
            >
              <div class="flex flex-wrap gap-1.5 max-h-28 overflow-y-auto">
                <For each={blacklistedTags()}>
                  {(tag) => (
                    <span class="inline-flex items-center gap-1 rounded-full border border-neutral-700 bg-neutral-800 px-2.5 py-0.5 text-xs text-neutral-200">
                      <span>{tag}</span>
                      <button
                        type="button"
                        onClick={() => removeBlacklistedTag(tag)}
                        class="text-neutral-400 hover:text-red-400"
                        title="Remove tag"
                      >
                        ×
                      </button>
                    </span>
                  )}
                </For>
              </div>
            </Show>
          </div>

          {/* Collapsible Nerd Settings */}
          <div class="border-t border-neutral-800 pt-3">
            <button
              type="button"
              onClick={() => setShowNerd((v) => !v)}
              class="flex w-full items-center justify-between text-xs font-medium text-neutral-400 hover:text-neutral-200"
            >
              <span>Nerd Settings (Cache & Prefetch)</span>
              <span>{showNerd() ? "▾" : "▸"}</span>
            </button>

            <Show when={showNerd()}>
              <div class="mt-3 space-y-4">
                <div class="space-y-2">
                  <div class="flex items-center justify-between text-xs text-neutral-300">
                    <span>Prefetch Concurrency</span>
                    <span class="font-mono text-sky-400">
                      {concurrency()} streams
                    </span>
                  </div>
                  <input
                    type="range"
                    min={2}
                    max={8}
                    step={1}
                    value={concurrency()}
                    onInput={(e) =>
                      void handleConcurrencyChange(Number(e.currentTarget.value))
                    }
                    class="w-full accent-sky-500"
                  />
                  <p class="text-[11px] text-neutral-500">
                    Max parallel upstream downloads for P0–P3 prefetching (2–8).
                  </p>
                </div>

                <div class="space-y-1.5">
                  <div class="flex items-center justify-between text-xs text-neutral-300">
                    <span>Disk Cache Limit (L2)</span>
                    <span class="font-mono text-sky-400">{l2MaxGiB()} GiB</span>
                  </div>
                  <div class="flex gap-2">
                    <For each={[1, 2, 5]}>
                      {(gib) => (
                        <button
                          type="button"
                          onClick={() => void handleL2LimitChange(gib)}
                          class="flex-1 rounded-lg border py-1 text-xs font-mono transition-colors"
                          classList={{
                            "border-sky-500/60 bg-sky-500/15 text-sky-300":
                              l2MaxGiB() === gib,
                            "border-neutral-700 text-neutral-400 hover:bg-neutral-800":
                              l2MaxGiB() !== gib,
                          }}
                        >
                          {gib} GiB
                        </button>
                      )}
                    </For>
                  </div>
                </div>

                <div class="rounded-lg border border-neutral-800 bg-neutral-950/70 p-3 space-y-2 text-xs">
                  <div class="font-medium text-neutral-300">
                    Two-Tier Cache Usage
                  </div>
                  <Show when={stats()}>
                    {(s) => (
                      <div class="grid grid-cols-3 gap-2 font-mono text-neutral-200">
                        <div>
                          <div class="text-[10px] text-neutral-500">L1 Items</div>
                          <div>{s().l1_entries}</div>
                        </div>
                        <div>
                          <div class="text-[10px] text-neutral-500">L1 Memory</div>
                          <div>{formatMiB(s().l1_bytes)}</div>
                        </div>
                        <div>
                          <div class="text-[10px] text-neutral-500">L2 Disk</div>
                          <div>{formatMiB(s().l2_bytes)}</div>
                        </div>
                      </div>
                    )}
                  </Show>
                </div>

                <Show when={statusMsg()}>
                  <div class="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-300">
                    {statusMsg()}
                  </div>
                </Show>

                <button
                  type="button"
                  onClick={() => void handleEvictCache()}
                  class="w-full rounded-lg border border-neutral-700 px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-800"
                >
                  Clear L1 & Run L2 Eviction
                </button>
              </div>
            </Show>
          </div>

          <div class="flex justify-end pt-1">
            <button
              type="button"
              onClick={props.onClose}
              class="rounded-lg bg-sky-500 px-4 py-1.5 text-xs font-medium text-white hover:bg-sky-400"
            >
              Done
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}
