import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import {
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
import {
  feedMode,
  filteredArtworks,
  loadFeed,
  rawArtworks,
  setSortMode,
  sortMode,
} from "../stores/feed";
import { Dropdown } from "./Dropdown";

interface TagBuilderProps {
  onSearch: (query: string) => void;
}

const SEARCH_HISTORY_KEY = "fpixiv_search_history";

function loadSearchHistory(): string[] {
  try {
    const raw = localStorage.getItem(SEARCH_HISTORY_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter((s): s is string => typeof s === "string")
      : [];
  } catch {
    return [];
  }
}

interface SmartTagSuggestions {
  alias: string | null;
  autocomplete: Tag[];
  related: Tag[];
}

export function TagBuilder(props: TagBuilderProps) {
  const [presetName, setPresetName] = createSignal("");
  const [showFilters, setShowFilters] = createSignal(false);
  const [suggestions, setSuggestions] = createSignal<Tag[]>([]);
  const [relatedTags, setRelatedTags] = createSignal<Tag[]>([]);
  const [savedAlias, setSavedAlias] = createSignal<{ term: string; jp: string } | null>(null);
  const [pendingAliasOffer, setPendingAliasOffer] = createSignal<{
    term: string;
    jp: string;
  } | null>(null);
  const [activeIdx, setActiveIdx] = createSignal(-1);
  const [dropdownOpen, setDropdownOpen] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  const [recentSearches, setRecentSearches] = createSignal<string[]>(
    loadSearchHistory(),
  );

  const recordSearchHistory = (q: string) => {
    const trimmed = q.trim();
    if (!trimmed) return;
    setRecentSearches((prev) => {
      const next = [trimmed, ...prev.filter((item) => item !== trimmed)].slice(
        0,
        15,
      );
      try {
        localStorage.setItem(SEARCH_HISTORY_KEY, JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  const removeSearchHistory = (q: string) => {
    setRecentSearches((prev) => {
      const next = prev.filter((item) => item !== q);
      try {
        localStorage.setItem(SEARCH_HISTORY_KEY, JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  let inputRef: HTMLInputElement | undefined;
  let acTimer: ReturnType<typeof setTimeout> | undefined;
  let acRunId = 0;
  let skipNextAutocomplete = false;

  // Extract the last token being typed (preserving any '-' or '(' prefix)
  const extractActiveToken = (raw: string): { prefix: string; term: string } => {
    const match = raw.match(/(^|[\s(])(-?)([^\s()"]+)$/);
    if (!match) return { prefix: "", term: "" };
    return { prefix: match[2] ?? "", term: match[3] ?? "" };
  };

  createEffect(() => {
    const raw = queryText();
    if (acTimer !== undefined) clearTimeout(acTimer);

    if (skipNextAutocomplete) {
      skipNextAutocomplete = false;
      setSuggestions([]);
      setDropdownOpen(false);
      return;
    }

    const { term } = extractActiveToken(raw);
    const isOperator = term === "AND" || term === "OR" || term === "NOT";
    const hasNonAscii = /[^\x00-\x7F]/.test(term);

    if (!term || isOperator || (!hasNonAscii && term.length < 2)) {
      setSuggestions([]);
      setRelatedTags([]);
      setSavedAlias(null);
      setDropdownOpen(false);
      return;
    }

    const runId = ++acRunId;
    acTimer = setTimeout(() => {
      void (async () => {
        try {
          const res = await invoke<SmartTagSuggestions>(
            "autocomplete_tags_smart",
            { word: term },
          );
          if (runId === acRunId) {
            setSuggestions(res.autocomplete.slice(0, 8));
            setRelatedTags(res.related.slice(0, 5));
            setSavedAlias(
              res.alias ? { term, jp: res.alias } : null,
            );
            setActiveIdx(-1);
            setDropdownOpen(
              Boolean(res.alias) ||
                res.autocomplete.length > 0 ||
                res.related.length > 0,
            );
          }
        } catch {
          if (runId === acRunId) {
            setSuggestions([]);
            setRelatedTags([]);
            setSavedAlias(null);
            setDropdownOpen(false);
          }
        }
      })();
    }, 180);

    onCleanup(() => {
      if (acTimer !== undefined) clearTimeout(acTimer);
    });
  });

  const applySuggestion = (tag: Tag, offerAlias = false) => {
    const raw = queryText();
    const { term } = extractActiveToken(raw);
    const formatted = tag.name.includes(" ") ? `"${tag.name}"` : tag.name;
    const replaced = raw.replace(
      /(^|[\s(])(-?)([^\s()"]+)$/,
      (_full, lead: string, neg: string) => `${lead}${neg}${formatted}`,
    );
    skipNextAutocomplete = true;
    setQueryText(replaced);
    setDropdownOpen(false);
    setFocused(false);
    setSuggestions([]);
    setRelatedTags([]);
    if (offerAlias && term && term.toLowerCase() !== tag.name.toLowerCase()) {
      setPendingAliasOffer({ term, jp: tag.name });
    } else {
      setPendingAliasOffer(null);
    }
    inputRef?.blur();
    recordSearchHistory(replaced);
    props.onSearch(replaced);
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

  const handleSubmit = async (e: Event) => {
    e.preventDefault();
    if (acTimer !== undefined) clearTimeout(acTimer);
    acRunId++;
    setDropdownOpen(false);
    setFocused(false);
    setPendingAliasOffer(null);
    inputRef?.blur();

    let finalQuery = queryText();
    try {
      const expanded = await invoke<string>("expand_query_aliases", {
        queryText: finalQuery,
      });
      if (expanded && expanded !== finalQuery) {
        skipNextAutocomplete = true;
        finalQuery = expanded;
        setQueryText(expanded);
      }
    } catch {
      // ignore alias expansion errors
    }

    recordSearchHistory(finalQuery);
    props.onSearch(finalQuery);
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
            ref={inputRef}
            type="text"
            value={queryText()}
            onInput={(e) => setQueryText(e.currentTarget.value)}
            onKeyDown={handleInputKeyDown}
            onFocus={() => setFocused(true)}
            onBlur={() =>
              setTimeout(() => {
                setDropdownOpen(false);
                setFocused(false);
              }, 150)
            }
            placeholder='Search tags (English or Japanese): citlali, landscape, (cat OR fox) -ai_generated'
            class="w-full rounded-lg border border-neutral-800 bg-neutral-900 px-3 py-2 pr-8 text-sm text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none font-mono"
          />
          <Show when={queryText().length > 0}>
            <div class="absolute right-2 top-1/2 -translate-y-1/2 flex items-center gap-1.5">
              <Show when={queryText().trim().length > 0 && !queryError() && rawArtworks().length > 0}>
                <span class="rounded bg-neutral-800 px-1.5 py-0.5 text-[10px] font-mono text-neutral-400">
                  {filteredArtworks().length}
                </span>
              </Show>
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
                class="rounded px-1.5 py-0.5 text-xs text-neutral-400 hover:text-white"
              >
                ✕
              </button>
            </div>
          </Show>

          <Show
            when={
              (dropdownOpen() &&
                (Boolean(savedAlias()) ||
                  suggestions().length > 0 ||
                  relatedTags().length > 0)) ||
              (focused() && recentSearches().length > 0 && !queryText().trim())
            }
          >
            <div class="absolute left-0 right-0 top-full z-50 mt-1 max-h-72 overflow-y-auto rounded-lg border border-neutral-800 bg-neutral-900 shadow-2xl">
              <Show when={dropdownOpen() && savedAlias()}>
                {(alias) => (
                  <button
                    type="button"
                    onMouseDown={(e) => {
                      e.preventDefault();
                      applySuggestion({
                        name: `(${alias().term} OR ${alias().jp})`,
                        translated_name: null,
                      });
                    }}
                    class="flex w-full items-center justify-between border-b border-neutral-800 px-3 py-2 text-left text-xs text-emerald-300 hover:bg-neutral-800"
                  >
                    <span class="font-medium">
                      Alias: {alias().term} → {alias().jp}
                    </span>
                    <span class="text-[10px] text-neutral-400">Saved</span>
                  </button>
                )}
              </Show>

              <Show when={dropdownOpen() && suggestions().length > 0}>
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
                        <span class="text-neutral-400">
                          {tag.translated_name}
                        </span>
                      </Show>
                    </button>
                  )}
                </For>
              </Show>

              <Show when={dropdownOpen() && relatedTags().length > 0}>
                <div class="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-neutral-500 border-t border-b border-neutral-800/70">
                  Related
                </div>
                <For each={relatedTags()}>
                  {(rel) => (
                    <button
                      type="button"
                      onMouseDown={(e) => {
                        e.preventDefault();
                        applySuggestion(rel, true);
                      }}
                      class="flex w-full items-center justify-between px-3 py-1.5 text-left text-xs text-neutral-200 hover:bg-neutral-800"
                    >
                      <span class="font-medium text-indigo-300">#{rel.name}</span>
                      <Show when={rel.translated_name}>
                        <span class="text-neutral-400">
                          {rel.translated_name}
                        </span>
                      </Show>
                    </button>
                  )}
                </For>
              </Show>

              <Show
                when={
                  focused() &&
                  recentSearches().length > 0 &&
                  (!dropdownOpen() || suggestions().length === 0)
                }
              >
                <div class="px-3 py-1.5 text-[10px] font-semibold uppercase tracking-wider text-neutral-500 border-b border-neutral-800/70">
                  Recent Searches
                </div>
                <For each={recentSearches()}>
                  {(term) => (
                    <div class="flex items-center justify-between px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-800">
                      <button
                        type="button"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          if (acTimer !== undefined) clearTimeout(acTimer);
                          acRunId++;
                          skipNextAutocomplete = true;
                          setQueryText(term);
                          setFocused(false);
                          setDropdownOpen(false);
                          setSuggestions([]);
                          inputRef?.blur();
                          recordSearchHistory(term);
                          props.onSearch(term);
                        }}
                        class="flex-1 truncate text-left font-mono"
                      >
                        {term}
                      </button>
                      <button
                        type="button"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          removeSearchHistory(term);
                        }}
                        class="ml-2 text-neutral-500 hover:text-red-400"
                        title="Remove from history"
                      >
                        ×
                      </button>
                    </div>
                  )}
                </For>
              </Show>
            </div>
          </Show>
        </div>

        <Dropdown
          value={sortMode()}
          onChange={(val) => {
            setSortMode(val as SearchSort);
            if (feedMode() === "search") {
              props.onSearch(queryText());
            }
          }}
          title="Sort order"
          options={[
            { value: "date_desc", label: "Latest" },
            { value: "popular_desc", label: "Popular" },
            { value: "date_asc", label: "Oldest" },
          ]}
        />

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

      <Show when={pendingAliasOffer()}>
        {(offer) => (
          <div class="flex items-center justify-between rounded-lg border border-sky-500/30 bg-sky-500/10 px-3 py-1.5 text-xs text-sky-200">
            <span>
              Remember{" "}
              <code class="font-mono text-white">{offer().term}</code> →{" "}
              <code class="font-mono text-white">{offer().jp}</code> as an
              alias?
            </span>
            <div class="flex items-center gap-2">
              <button
                type="button"
                onClick={async () => {
                  await invoke("save_tag_alias", {
                    englishTerm: offer().term,
                    jpTag: offer().jp,
                  });
                  setPendingAliasOffer(null);
                }}
                class="rounded bg-sky-500 px-2.5 py-0.5 text-[11px] font-medium text-white hover:bg-sky-400"
              >
                Remember as Alias
              </button>
              <button
                type="button"
                onClick={() => setPendingAliasOffer(null)}
                class="text-neutral-400 hover:text-white"
              >
                ×
              </button>
            </div>
          </div>
        )}
      </Show>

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
