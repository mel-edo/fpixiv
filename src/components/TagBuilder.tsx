import { For, Show, createSignal } from "solid-js";
import {
  appendTagToQuery,
  deletePreset,
  localFilters,
  presets,
  queryError,
  queryText,
  savePreset,
  setLocalFilters,
  setQueryText,
} from "../stores/query";
import type { AspectFilter, PageFilter, SafetyFilter } from "../stores/types";

interface TagBuilderProps {
  onSearch: (query: string) => void;
}

export function TagBuilder(props: TagBuilderProps) {
  const [presetName, setPresetName] = createSignal("");
  const [showFilters, setShowFilters] = createSignal(false);

  const handleSubmit = (e: Event) => {
    e.preventDefault();
    props.onSearch(queryText());
  };

  const handleSavePreset = async () => {
    const name = presetName().trim();
    const q = queryText().trim();
    if (!name || !q) return;
    await savePreset(name, q);
    setPresetName("");
  };

  return (
    <div class="w-full space-y-2">
      <form onSubmit={handleSubmit} class="flex items-center gap-2">
        <div class="relative flex-1">
          <input
            type="text"
            value={queryText()}
            onInput={(e) => setQueryText(e.currentTarget.value)}
            placeholder='Boolean tags: landscape (cat OR fox) -ai_generated'
            class="w-full rounded-lg border border-neutral-800 bg-neutral-900 px-3 py-2 text-sm text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none font-mono"
          />
        </div>

        <button
          type="button"
          onClick={() => appendTagToQuery("OR", "and")}
          title="Insert OR operator"
          class="rounded-lg border border-neutral-800 bg-neutral-900 px-2.5 py-2 text-xs font-mono text-neutral-300 hover:bg-neutral-800"
        >
          OR
        </button>

        <button
          type="button"
          onClick={() => setShowFilters((v) => !v)}
          class="rounded-lg border border-neutral-800 bg-neutral-900 px-3 py-2 text-xs font-medium text-neutral-300 hover:bg-neutral-800"
        >
          Filters
        </button>

        <button
          type="submit"
          class="rounded-lg bg-sky-500 px-4 py-2 text-xs font-semibold text-white hover:bg-sky-400 transition-colors"
        >
          Search
        </button>
      </form>

      <Show when={queryError()}>
        <div class="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-1.5 text-xs text-red-300">
          {queryError()}
        </div>
      </Show>

      <Show when={showFilters()}>
        <div class="rounded-xl border border-neutral-800 bg-neutral-900/90 p-3 space-y-3 text-xs">
          <div class="flex flex-wrap items-center gap-4">
            <label class="inline-flex items-center gap-1.5 text-neutral-300 cursor-pointer">
              <input
                type="checkbox"
                checked={localFilters().hide_ai}
                onChange={(e) =>
                  setLocalFilters((f) => ({ ...f, hide_ai: e.currentTarget.checked }))
                }
                class="accent-sky-500"
              />
              Hide AI
            </label>

            <label class="inline-flex items-center gap-1.5 text-neutral-300 cursor-pointer">
              <input
                type="checkbox"
                checked={localFilters().exact_tag_match}
                onChange={(e) =>
                  setLocalFilters((f) => ({
                    ...f,
                    exact_tag_match: e.currentTarget.checked,
                  }))
                }
                class="accent-sky-500"
              />
              Exact Tag Match
            </label>

            <label class="inline-flex items-center gap-1.5 text-neutral-300">
              Min Bookmarks:
              <input
                type="number"
                min={0}
                value={localFilters().min_bookmarks ?? ""}
                onInput={(e) => {
                  const val = e.currentTarget.value.trim();
                  setLocalFilters((f) => ({
                    ...f,
                    min_bookmarks: val ? Number(val) : null,
                  }));
                }}
                placeholder="0"
                class="w-20 rounded border border-neutral-700 bg-neutral-950 px-2 py-1 text-white"
              />
            </label>

            <label class="inline-flex items-center gap-1.5 text-neutral-300">
              Pages:
              <select
                value={localFilters().page_filter}
                onChange={(e) =>
                  setLocalFilters((f) => ({
                    ...f,
                    page_filter: e.currentTarget.value as PageFilter,
                  }))
                }
                class="rounded border border-neutral-700 bg-neutral-950 px-2 py-1 text-white"
              >
                <option value="all">All</option>
                <option value="single_page">Single-page</option>
                <option value="multi_page">Multi-page</option>
              </select>
            </label>

            <label class="inline-flex items-center gap-1.5 text-neutral-300">
              Aspect:
              <select
                value={localFilters().aspect_ratio}
                onChange={(e) =>
                  setLocalFilters((f) => ({
                    ...f,
                    aspect_ratio: e.currentTarget.value as AspectFilter,
                  }))
                }
                class="rounded border border-neutral-700 bg-neutral-950 px-2 py-1 text-white"
              >
                <option value="all">All</option>
                <option value="portrait">Portrait</option>
                <option value="landscape">Landscape</option>
                <option value="square">Square</option>
              </select>
            </label>

            <label class="inline-flex items-center gap-1.5 text-neutral-300">
              Safety:
              <select
                value={localFilters().safety}
                onChange={(e) =>
                  setLocalFilters((f) => ({
                    ...f,
                    safety: e.currentTarget.value as SafetyFilter,
                  }))
                }
                class="rounded border border-neutral-700 bg-neutral-950 px-2 py-1 text-white"
              >
                <option value="all">All</option>
                <option value="safe_only">Safe Only</option>
                <option value="r18_only">R-18 Only</option>
              </select>
            </label>
          </div>

          <div class="flex flex-wrap items-center gap-2 pt-2 border-t border-neutral-800">
            <input
              type="text"
              value={presetName()}
              onInput={(e) => setPresetName(e.currentTarget.value)}
              placeholder="Preset name..."
              class="rounded border border-neutral-700 bg-neutral-950 px-2 py-1 text-white placeholder-neutral-500"
            />
            <button
              type="button"
              onClick={handleSavePreset}
              class="rounded bg-neutral-800 px-2.5 py-1 text-neutral-200 hover:bg-neutral-700"
            >
              Save Preset
            </button>

            <For each={presets()}>
              {(preset) => (
                <div class="inline-flex items-center gap-1 rounded-full border border-neutral-700 bg-neutral-800/70 px-2.5 py-0.5 text-neutral-200">
                  <button
                    type="button"
                    onClick={() => {
                      setQueryText(preset.query_text);
                      props.onSearch(preset.query_text);
                    }}
                    class="hover:text-sky-300"
                  >
                    {preset.name}
                  </button>
                  <button
                    type="button"
                    onClick={() => deletePreset(preset.id)}
                    class="text-neutral-500 hover:text-red-400 ml-1"
                    title="Delete preset"
                  >
                    ×
                  </button>
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>
    </div>
  );
}
