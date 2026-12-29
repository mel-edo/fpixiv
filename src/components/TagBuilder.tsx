import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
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
import type {
  AspectFilter,
  PageFilter,
  SafetyFilter,
  SearchSort,
  Tag,
} from "../stores/types";
import { loadFeed, feedMode, setSortMode, sortMode } from "../stores/feed";

interface TagBuilderProps {
  onSearch: (query: string) => void;
}

export function TagBuilder(props: TagBuilderProps) {
  const [presetName, setPresetName] = createSignal("");
  const [showFilters, setShowFilters] = createSignal(false);
  const [suggestions, setSuggestions] = createSignal<Tag[]>([]);
  const [activeIdx, setActiveIdx] = createSignal(-1);
  const [dropdownOpen, setDropdownOpen] = createSignal(false);

  let acTimer: ReturnType<typeof setTimeout> | undefined;
  let acRunId = 0;

  // Extract the last token being typed (preserving any '-' or '(' prefix)
  const extractActiveToken = (raw: string): { prefix: string; term: string } => {
    const match = raw.match(/(^|[\s(])(-?)([^\s()"]+)$/);
    if (!match) return { prefix: "", term: "" };
    return { prefix: match[2] ?? "", term: match[3] ?? "" };
  };

  createEffect(() => {
    const raw = queryText();
    if (acTimer !== undefined) clearTimeout(acTimer);

    const { term } = extractActiveToken(raw);
    const isOperator = term === "AND" || term === "OR" || term === "NOT";
    const hasNonAscii = /[^\x00-\x7F]/.test(term);

    if (!term || isOperator || (!hasNonAscii && term.length < 2)) {
      setSuggestions([]);
      setDropdownOpen(false);
      return;
    }

    const runId = ++acRunId;
    acTimer = setTimeout(() => {
      void (async () => {
        try {
          const tags = await invoke<Tag[]>("autocomplete_tags", { word: term });
          if (runId === acRunId) {
            setSuggestions(tags.slice(0, 10));
            setActiveIdx(-1);
            setDropdownOpen(tags.length > 0);
          }
        } catch {
          if (runId === acRunId) {
            setSuggestions([]);
            setDropdownOpen(false);
          }
        }
      })();
    }, 180);

    onCleanup(() => {
      if (acTimer !== undefined) clearTimeout(acTimer);
    });
  });

  const applySuggestion = (tag: Tag) => {
    const raw = queryText();
    const formatted = tag.name.includes(" ") ? `"${tag.name}"` : tag.name;
    const replaced = raw.replace(
      /(^|[\s(])(-?)([^\s()"]+)$/,
      (_full, lead: string, neg: string) => `${lead}${neg}${formatted} `,
    );
    setQueryText(replaced);
    setDropdownOpen(false);
    setSuggestions([]);
  };

  const handleInputKeyDown = (e: KeyboardEvent) => {
    if (!dropdownOpen() || suggestions().length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIdx((i) => (i + 1) % suggestions().length);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIdx((i) => (i <= 0 ? suggestions().length - 1 : i - 1));
    } else if (e.key === "Enter" && activeIdx() >= 0) {
      e.preventDefault();
      applySuggestion(suggestions()[activeIdx()]);
    } else if (e.key === "Escape") {
      setDropdownOpen(false);
    }
  };

  const handleSubmit = (e: Event) => {
    e.preventDefault();
    setDropdownOpen(false);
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
            onKeyDown={handleInputKeyDown}
            onBlur={() => setTimeout(() => setDropdownOpen(false), 150)}
            placeholder='Search tags (English or Japanese): citlali, landscape, (cat OR fox) -ai_generated'
            class="w-full rounded-lg border border-neutral-800 bg-neutral-900 px-3 py-2 pr-8 text-sm text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none font-mono"
          />
          <Show when={queryText().length > 0}>
            <button
              type="button"
              onClick={() => {
                setQueryText("");
                setSuggestions([]);
                setDropdownOpen(false);
                if (feedMode() === "search") {
                  void loadFeed("recommended");
                }
              }}
              title="Clear search"
              class="absolute right-2 top-1/2 -translate-y-1/2 rounded px-1.5 py-0.5 text-xs text-neutral-400 hover:text-white"
            >
              ✕
            </button>
          </Show>

          <Show when={dropdownOpen() && suggestions().length > 0}>
            <div class="absolute left-0 right-0 top-full z-50 mt-1 max-h-64 overflow-y-auto rounded-lg border border-neutral-800 bg-neutral-900 shadow-2xl">
              <For each={suggestions()}>
                {(tag, idx) => (
                  <button
                    type="button"
                    onMouseDown={(e) => {
                      e.preventDefault();
                      applySuggestion(tag);
                    }}
                    class="flex w-full items-center justify-between px-3 py-2 text-left text-xs transition-colors"
                    classList={{
                      "bg-sky-500/20 text-white": activeIdx() === idx(),
                      "text-neutral-200 hover:bg-neutral-800":
                        activeIdx() !== idx(),
                    }}
                  >
                    <span class="font-medium text-sky-300">#{tag.name}</span>
                    <Show when={tag.translated_name}>
                      <span class="text-neutral-400">{tag.translated_name}</span>
                    </Show>
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>

        <select
          value={sortMode()}
          onChange={(e) => {
            setSortMode(e.currentTarget.value as SearchSort);
            if (feedMode() === "search") {
              props.onSearch(queryText());
            }
          }}
          title="Sort order"
          class="rounded-lg border border-neutral-800 bg-neutral-900 px-2.5 py-2 text-xs text-neutral-200 focus:border-sky-500 focus:outline-none"
        >
          <option value="date_desc" class="bg-neutral-900 text-neutral-200">
            Latest
          </option>
          <option value="popular_desc" class="bg-neutral-900 text-neutral-200">
            Popular
          </option>
          <option value="date_asc" class="bg-neutral-900 text-neutral-200">
            Oldest
          </option>
        </select>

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
