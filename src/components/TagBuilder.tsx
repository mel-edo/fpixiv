import { For, Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import {
  localFilters,
  queryError,
  queryText,
  setLocalFilters,
  setQueryError,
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
  nextOffset,
  rawArtworks,
  setSortMode,
  sortMode,
} from "../stores/feed";
import { Dropdown } from "./Dropdown";

interface TagBuilderProps {
  onSearch: (query: string, explicit?: boolean) => void;
}

const SEARCH_HISTORY_KEY = "fpixiv_search_history";
const TAG_TRANSLATIONS_KEY = "fpixiv_tag_translations";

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

function loadTagTranslations(): Record<string, string> {
  try {
    const raw = localStorage.getItem(TAG_TRANSLATIONS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

interface SmartTagSuggestions {
  alias: string | null;
  autocomplete: Tag[];
  related: Tag[];
}

export function TagBuilder(props: TagBuilderProps) {
  const [showFilters, setShowFilters] = createSignal(false);
  const [filtersOverflowVisible, setFiltersOverflowVisible] = createSignal(false);
  createEffect(() => {
    if (!showFilters()) {
      setFiltersOverflowVisible(false);
    } else if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setFiltersOverflowVisible(true);
    }
  });
  const [suggestions, setSuggestions] = createSignal<Tag[]>([]);
  const [relatedTags, setRelatedTags] = createSignal<Tag[]>([]);
  const [activeIdx, setActiveIdx] = createSignal(-1);
  const [dropdownOpen, setDropdownOpen] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  const [recentSearches, setRecentSearches] = createSignal<string[]>(
    loadSearchHistory(),
  );
  const [tagTranslations, setTagTranslations] = createSignal<
    Record<string, string>
  >(loadTagTranslations());

  const recordTagTranslation = (name: string, translated?: string | null) => {
    const tr = translated?.trim();
    if (!tr || tr.toLowerCase() === name.toLowerCase()) return;
    setTagTranslations((prev) => {
      if (prev[name] === tr) return prev;
      const entries = Object.entries(prev).slice(-199);
      const next = Object.fromEntries([...entries, [name, tr]]);
      try {
        localStorage.setItem(TAG_TRANSLATIONS_KEY, JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  const translateRecentTerm = (term: string): string | null => {
    if (!/[^\x00-\x7F]/.test(term)) return null;
    const dict = tagTranslations();
    const tokens = term
      .split(/\s+/)
      .map((t) => t.replace(/^[(-]+|[)]+$/g, "").replace(/^"|"$/g, ""))
      .filter((t) => /[^\x00-\x7F]/.test(t));
    if (tokens.length === 0) return null;

    const out: string[] = [];
    const seen = new Set<string>();
    for (const tok of tokens) {
      let tr = dict[tok];
      if (!tr) {
        for (const art of rawArtworks()) {
          const found = art.tags.find((t) => t.name === tok && t.translated_name);
          if (found?.translated_name) {
            tr = found.translated_name;
            break;
          }
        }
      }
      if (tr && !seen.has(tr)) {
        seen.add(tr);
        out.push(tr);
      }
    }
    return out.length > 0 ? out.join(", ") : null;
  };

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
  let filtersRef: HTMLDivElement | undefined;
  let optionRefs: (HTMLButtonElement | undefined)[] = [];
  let acTimer: ReturnType<typeof setTimeout> | undefined;
  let liveSearchTimer: ReturnType<typeof setTimeout> | undefined;
  let acRunId = 0;
  let skipNextAutocomplete = false;
  let lastSubmittedQuery = "";
  const [acEmpty, setAcEmpty] = createSignal(false);

  onMount(() => {
    const onGlobalKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT" ||
        target?.isContentEditable;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        inputRef?.focus();
        inputRef?.select();
      } else if (e.key === "/" && !e.ctrlKey && !e.metaKey && !e.altKey && !inInput) {
        e.preventDefault();
        inputRef?.focus();
      }
    };
    const onAnyScroll = (e: Event) => {
      if (!showFilters()) return;
      if (filtersRef && e.target instanceof Node && filtersRef.contains(e.target)) {
        return;
      }
      setShowFilters(false);
    };
    window.addEventListener("keydown", onGlobalKeyDown);
    window.addEventListener("scroll", onAnyScroll, {
      passive: true,
      capture: true,
    });
    onCleanup(() => {
      window.removeEventListener("keydown", onGlobalKeyDown);
      window.removeEventListener("scroll", onAnyScroll, { capture: true });
      if (liveSearchTimer !== undefined) clearTimeout(liveSearchTimer);
    });
  });

  createEffect(() => {
    const idx = activeIdx();
    if (idx >= 0) {
      optionRefs[idx]?.scrollIntoView({ block: "nearest" });
    }
  });

  const activeFilterCount = () => {
    const f = localFilters();
    let count = 0;
    if (f.hide_ai) count += 1;
    if (f.exact_tag_match) count += 1;
    if (f.min_bookmarks !== null) count += 1;
    if (f.page_filter !== "all") count += 1;
    if (f.aspect_ratio !== "all") count += 1;
    if (f.safety !== "all") count += 1;
    return count;
  };

  const resetFilters = () => {
    setLocalFilters({
      hide_ai: false,
      min_bookmarks: null,
      page_filter: "all",
      aspect_ratio: "all",
      safety: "all",
      exact_tag_match: false,
    });
  };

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
      setAcEmpty(false);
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
            const ac = res.autocomplete.slice(0, 8);
            const rel = res.related.slice(0, 5);
            setSuggestions(ac);
            setRelatedTags(rel);
            setActiveIdx(-1);
            const hasAny = ac.length > 0 || rel.length > 0;
            setAcEmpty(!hasAny);
            setDropdownOpen(true);
          }
        } catch {
          if (runId === acRunId) {
            setSuggestions([]);
            setRelatedTags([]);
            setAcEmpty(false);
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
    recordTagTranslation(tag.name, tag.translated_name);
    const raw = queryText();
    const formatted = tag.name.includes(" ") ? `"${tag.name}"` : tag.name;
    const replaced = raw.replace(
      /(^|[\s(])(-?)([^\s()"]+)$/,
      (_full, lead: string, neg: string) => `${lead}${neg}${formatted} `,
    );
    skipNextAutocomplete = true;
    setQueryText(replaced);
    setDropdownOpen(false);
    setFocused(true);
    setSuggestions([]);
    setRelatedTags([]);
    setAcEmpty(false);
    setActiveIdx(-1);
    inputRef?.focus();
    const trimmed = replaced.trim();
    if (liveSearchTimer !== undefined) clearTimeout(liveSearchTimer);
    lastSubmittedQuery = trimmed;
    recordSearchHistory(trimmed);
    props.onSearch(trimmed, false);
  };

  const flushPendingSearch = () => {
    if (liveSearchTimer !== undefined) {
      clearTimeout(liveSearchTimer);
      liveSearchTimer = undefined;
    }
    const trimmed = queryText().trim();
    if (trimmed && trimmed !== lastSubmittedQuery) {
      lastSubmittedQuery = trimmed;
      recordSearchHistory(trimmed);
      props.onSearch(trimmed, false);
    }
  };

  const allDropdownTags = () => [...suggestions(), ...relatedTags()];
  const showingRecent = () =>
    focused() && recentSearches().length > 0 && !queryText().trim();

  const applyRecentSearch = (term: string) => {
    if (acTimer !== undefined) clearTimeout(acTimer);
    if (liveSearchTimer !== undefined) clearTimeout(liveSearchTimer);
    acRunId++;
    skipNextAutocomplete = true;
    setQueryText(term);
    setFocused(false);
    setDropdownOpen(false);
    setSuggestions([]);
    setActiveIdx(-1);
    inputRef?.blur();
    lastSubmittedQuery = term.trim();
    recordSearchHistory(term);
    props.onSearch(term, true);
  };

  const handleInputKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (dropdownOpen()) {
        setDropdownOpen(false);
      } else {
        setFocused(false);
        inputRef?.blur();
        flushPendingSearch();
      }
      return;
    }
    const recent = showingRecent();
    const listLen = recent
      ? recentSearches().length
      : dropdownOpen()
        ? allDropdownTags().length
        : 0;
    if (listLen === 0) return;

    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIdx((i) => (i + 1) % listLen);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIdx((i) => (i <= 0 ? listLen - 1 : i - 1));
    } else if (e.key === "Enter" && activeIdx() >= 0) {
      e.preventDefault();
      if (recent) {
        const picked = recentSearches()[activeIdx()];
        if (picked) applyRecentSearch(picked);
      } else {
        const picked = allDropdownTags()[activeIdx()];
        if (picked) applySuggestion(picked);
      }
    } else if (e.key === "Delete" && recent && activeIdx() >= 0) {
      e.preventDefault();
      const idx = activeIdx();
      const target = recentSearches()[idx];
      if (target) {
        removeSearchHistory(target);
        const nextLen = recentSearches().length;
        setActiveIdx(nextLen === 0 ? -1 : Math.min(idx, nextLen - 1));
      }
    }
  };

  const handleSubmit = async (e: Event) => {
    e.preventDefault();
    if (acTimer !== undefined) clearTimeout(acTimer);
    if (liveSearchTimer !== undefined) clearTimeout(liveSearchTimer);
    acRunId++;
    setDropdownOpen(false);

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

    const trimmed = finalQuery.trim();
    if (trimmed) {
      try {
        await invoke<string>("build_server_query", { queryText: finalQuery });
      } catch (err) {
        const msg = String(err);
        setQueryError(msg);
        setTimeout(() => {
          if (queryError() === msg) setQueryError(null);
        }, 3500);
        setFocused(true);
        inputRef?.focus();
        return;
      }
    }

    setFocused(false);
    inputRef?.blur();
    lastSubmittedQuery = trimmed;
    recordSearchHistory(finalQuery);
    props.onSearch(finalQuery, true);
  };

  return (
    <div class="w-full space-y-2">
      <form onSubmit={handleSubmit} class="flex items-center gap-2">
        <div class="relative flex-1">
          <svg
            xmlns="http://www.w3.org/2000/svg"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            class="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-neutral-500"
          >
            <circle cx="11" cy="11" r="8" />
            <path d="m21 21-4.3-4.3" />
          </svg>
          <input
            ref={inputRef}
            type="text"
            value={queryText()}
            onInput={(e) => {
              const val = e.currentTarget.value;
              setQueryText(val);
              if (queryError()) setQueryError(null);
              if (liveSearchTimer !== undefined) clearTimeout(liveSearchTimer);
              const trimmed = val.trim();
              if (!trimmed) {
                lastSubmittedQuery = "";
                if (feedMode() === "search") {
                  void loadFeed("recommended");
                }
                return;
              }
              if (trimmed && trimmed !== lastSubmittedQuery) {
                liveSearchTimer = setTimeout(() => {
                  liveSearchTimer = undefined;
                  lastSubmittedQuery = trimmed;
                  recordSearchHistory(trimmed);
                  props.onSearch(trimmed, false);
                }, 1100);
              }
            }}
            onKeyDown={handleInputKeyDown}
            onFocus={() => {
              setFocused(true);
              setActiveIdx(-1);
            }}
            onBlur={() =>
              setTimeout(() => {
                setDropdownOpen(false);
                setFocused(false);
                flushPendingSearch();
              }, 150)
            }
            placeholder="Search tags (English or Japanese)..."
            class="w-full rounded-lg border border-neutral-800/90 bg-neutral-900/90 py-1.5 pl-9 pr-16 text-sm text-white placeholder-neutral-500 transition-colors focus:border-sky-500/80 focus:bg-neutral-900 focus:outline-none font-mono"
          />
          <Show
            when={queryText().length > 0}
            fallback={
              <Show when={!focused()}>
                <kbd class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 rounded border border-neutral-700 bg-neutral-800/90 px-2 py-0.5 font-mono text-[11px] font-medium text-neutral-300">
                  /
                </kbd>
              </Show>
            }
          >
            <div class="absolute right-2 top-1/2 -translate-y-1/2 flex items-center gap-1.5">
              <Show when={queryText().trim().length > 0 && !queryError() && rawArtworks().length > 0}>
                <span class="rounded bg-neutral-800 px-1.5 py-0.5 text-[10px] font-mono text-neutral-400">
                  {filteredArtworks().length}
                  {nextOffset() ? "+" : ""}
                </span>
              </Show>
              <button
                type="button"
                onClick={() => {
                  setQueryText("");
                  setSuggestions([]);
                  setRelatedTags([]);
                  setAcEmpty(false);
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
                (suggestions().length > 0 || relatedTags().length > 0 || acEmpty())) ||
              (focused() && recentSearches().length > 0 && !queryText().trim())
            }
          >
            <div class="absolute left-0 right-0 top-full z-50 mt-1.5 max-h-72 overflow-y-auto rounded-lg border border-neutral-800 bg-neutral-900/95 shadow-2xl backdrop-blur-md">
              <Show when={dropdownOpen() && acEmpty() && suggestions().length === 0 && relatedTags().length === 0}>
                <div class="px-3 py-2 text-xs text-neutral-500">
                  No matching tags
                </div>
              </Show>
              <Show when={dropdownOpen() && suggestions().length > 0}>
                <For each={suggestions()}>
                  {(tag, idx) => (
                    <button
                      ref={(el) => {
                        optionRefs[idx()] = el;
                      }}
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
                  {(rel, relIdx) => {
                    const globalIdx = () => suggestions().length + relIdx();
                    return (
                      <button
                        ref={(el) => {
                          optionRefs[globalIdx()] = el;
                        }}
                        type="button"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          applySuggestion(rel);
                        }}
                        class="flex w-full items-center justify-between px-3 py-1.5 text-left text-xs transition-colors"
                        classList={{
                          "bg-sky-500/20 text-white": activeIdx() === globalIdx(),
                          "text-neutral-200 hover:bg-neutral-800":
                            activeIdx() !== globalIdx(),
                        }}
                      >
                        <span class="font-medium text-indigo-300">#{rel.name}</span>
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

              <Show when={showingRecent()}>
                <div class="px-3 py-1.5 text-[10px] font-semibold uppercase tracking-wider text-neutral-500 border-b border-neutral-800/70">
                  Recent Searches
                </div>
                <For each={recentSearches()}>
                  {(term, idx) => (
                    <div
                      class="flex items-center justify-between px-3 py-1.5 text-xs transition-colors"
                      classList={{
                        "bg-sky-500/20 text-white": activeIdx() === idx(),
                        "text-neutral-200 hover:bg-neutral-800":
                          activeIdx() !== idx(),
                      }}
                    >
                      <button
                        ref={(el) => {
                          optionRefs[idx()] = el;
                        }}
                        type="button"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          applyRecentSearch(term);
                        }}
                        class="flex flex-1 min-w-0 items-center justify-between gap-3 text-left"
                      >
                        <span class="truncate font-mono">{term}</span>
                        <Show when={translateRecentTerm(term)}>
                          {(tr) => (
                            <span class="shrink-0 truncate max-w-[45%] text-neutral-400">
                              {tr()}
                            </span>
                          )}
                        </Show>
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
          class="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors"
          classList={{
            "border-sky-500/50 bg-sky-500/15 text-sky-300":
              showFilters() || activeFilterCount() > 0,
            "border-neutral-800 bg-neutral-900 text-neutral-300 hover:bg-neutral-800":
              !showFilters() && activeFilterCount() === 0,
          }}
        >
          <span>Filters</span>
          <Show when={activeFilterCount() > 0}>
            <span class="inline-flex h-4 min-w-4 translate-y-[1px] items-center justify-center rounded bg-sky-500/25 px-1 font-sans text-[10px] font-semibold tabular-nums leading-none text-sky-200">
              <span class="translate-y-[0.5px]">{activeFilterCount()}</span>
            </span>
          </Show>
        </button>

        <button
          type="submit"
          class="rounded-lg bg-sky-500 px-4 py-1.5 text-xs font-semibold text-white hover:bg-sky-400 transition-colors"
        >
          Search
        </button>
      </form>

      <div
        ref={filtersRef}
        onTransitionEnd={(e) => {
          if (
            e.target === e.currentTarget &&
            e.propertyName === "grid-template-rows" &&
            showFilters()
          ) {
            setFiltersOverflowVisible(true);
          }
        }}
        class="grid transition-[grid-template-rows,opacity] duration-150 ease-out motion-reduce:transition-none"
        classList={{
          "grid-rows-[1fr] opacity-100": showFilters(),
          "grid-rows-[0fr] opacity-0 pointer-events-none": !showFilters(),
        }}
      >
        <div
          class="min-h-0"
          classList={{ "overflow-hidden": !filtersOverflowVisible() }}
        >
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

            <div class="inline-flex items-center gap-1.5 text-neutral-300">
              <span>Pages:</span>
              <Dropdown
                value={localFilters().page_filter}
                onChange={(val) =>
                  setLocalFilters((f) => ({
                    ...f,
                    page_filter: val as PageFilter,
                  }))
                }
                title="Page count filter"
                options={[
                  { value: "all", label: "All" },
                  { value: "single_page", label: "Single-page" },
                  { value: "multi_page", label: "Multi-page" },
                ]}
              />
            </div>

            <div class="inline-flex items-center gap-1.5 text-neutral-300">
              <span>Aspect:</span>
              <Dropdown
                value={localFilters().aspect_ratio}
                onChange={(val) =>
                  setLocalFilters((f) => ({
                    ...f,
                    aspect_ratio: val as AspectFilter,
                  }))
                }
                title="Aspect ratio filter"
                options={[
                  { value: "all", label: "All" },
                  { value: "portrait", label: "Portrait" },
                  { value: "landscape", label: "Landscape" },
                  { value: "square", label: "Square" },
                ]}
              />
            </div>

            <div class="inline-flex items-center gap-1.5 text-neutral-300">
              <span>Safety:</span>
              <Dropdown
                value={localFilters().safety}
                onChange={(val) =>
                  setLocalFilters((f) => ({
                    ...f,
                    safety: val as SafetyFilter,
                  }))
                }
                title="Safety filter"
                options={[
                  { value: "all", label: "All" },
                  { value: "safe_only", label: "Safe Only" },
                  { value: "r18_only", label: "R-18 Only" },
                ]}
              />
            </div>

            <Show when={activeFilterCount() > 0}>
              <button
                type="button"
                onClick={resetFilters}
                class="ml-auto rounded border border-neutral-700 px-2 py-1 text-[11px] text-neutral-300 hover:bg-neutral-800 hover:text-white transition-colors"
              >
                Reset
              </button>
            </Show>
          </div>
          </div>
        </div>
      </div>
    </div>
  );
}
