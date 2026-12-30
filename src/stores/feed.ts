import { createEffect, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, PaginatedArtworks, SearchSort } from "./types";
import { localFilters, queryText, setQueryError } from "./query";
import { blacklistedTags, isArtworkBlacklisted } from "./blacklist";
import {
  filterHistoryByRange,
  historyEntries,
  historyRange,
} from "./history";
import { buildPximgUrl } from "../utils/pximg";
import { decodedCardIds } from "../utils/lruSet";

export type FeedMode =
  | "recommended"
  | "search"
  | "ranking"
  | "bookmarks"
  | "history";
export type RankingMode = "day" | "week" | "month" | "day_r18";

interface CachedFeed {
  items: Artwork[];
  nextOffset: string | null;
}

const MAX_CACHED_FEEDS = 5;
const feedCache = new Map<string, CachedFeed>();

function setCachedFeed(key: string, entry: CachedFeed) {
  if (feedCache.has(key)) {
    feedCache.delete(key);
  } else if (feedCache.size >= MAX_CACHED_FEEDS) {
    const oldest = feedCache.keys().next().value;
    if (oldest !== undefined) feedCache.delete(oldest);
  }
  feedCache.set(key, entry);
}

const [feedMode, setFeedMode] = createSignal<FeedMode>("recommended");
const [rankingMode, setRankingMode] = createSignal<RankingMode>("day");
const [sortMode, setSortMode] = createSignal<SearchSort>("date_desc");
const [rawArtworks, setRawArtworks] = createSignal<Artwork[]>([]);
const [filteredArtworks, setFilteredArtworks] = createSignal<Artwork[]>([]);
const [nextOffset, setNextOffset] = createSignal<string | null>(null);
const [feedLoading, setFeedLoading] = createSignal(false);
const [initialImagesReady, setInitialImagesReady] = createSignal(false);
const [preloadProgress, setPreloadProgress] = createSignal(0);
const [feedLoadingMore, setFeedLoadingMore] = createSignal(false);
const [feedError, setFeedError] = createSignal<string | null>(null);

function cacheKeyFor(mode: FeedMode): string {
  if (mode === "ranking") return `ranking:${rankingMode()}`;
  if (mode === "search") return `search:${queryText().trim()}:${sortMode()}`;
  return mode;
}

let filterRunId = 0;
let filterTimer: ReturnType<typeof setTimeout> | undefined;

// Keep rawArtworks synced with local view history when on the History tab.
createEffect(() => {
  if (feedMode() === "history") {
    const items = filterHistoryByRange(historyEntries(), historyRange());
    setRawArtworks(items);
    setNextOffset(null);
    setFeedError(null);
    setFeedLoading(false);
  }
});

// Debounce local AST filtering + blacklist + sort so typing never flickers the grid.
createEffect(() => {
  const items = rawArtworks();
  const q = queryText();
  const filters = localFilters();
  const sort = sortMode();
  const _blacklist = blacklistedTags();

  if (filterTimer !== undefined) {
    clearTimeout(filterTimer);
  }

  if (items.length === 0) {
    setFilteredArtworks([]);
    return;
  }

  const runFilter = () => {
    const runId = ++filterRunId;
    void (async () => {
      try {
        const afterBlacklist =
          _blacklist.length > 0
            ? items.filter((a) => !isArtworkBlacklisted(a))
            : items;

        // Send only lean metadata over IPC and receive matching IDs (~98% smaller payload)
        const meta = afterBlacklist.map((a) => ({
          id: a.id,
          tags: a.tags,
          width: a.width,
          height: a.height,
          page_count: a.page_count,
          total_bookmarks: a.total_bookmarks,
          is_ai_generated: a.is_ai_generated,
        }));

        const matchingIds = await invoke<number[]>("filter_artwork_ids_local", {
          items: meta,
          queryText: q,
          filters,
        });
        if (runId === filterRunId) {
          const idSet = new Set(matchingIds);
          const filtered = afterBlacklist.filter((a) => idSet.has(a.id));
          const sorted =
            sort === "popular_desc"
              ? [...filtered].sort((a, b) => b.total_bookmarks - a.total_bookmarks)
              : sort === "date_asc" && feedMode() !== "search"
                ? [...filtered].reverse()
                : filtered;
          setFilteredArtworks(sorted);
          setQueryError(null);
        }
      } catch (err) {
        if (runId === filterRunId) {
          setQueryError(String(err));
        }
      }
    })();
  };

  filterTimer = setTimeout(runFilter, 180);
});

async function fetchPage(offset: string | null): Promise<PaginatedArtworks> {
  const mode = feedMode();
  if (mode === "recommended") {
    return invoke<PaginatedArtworks>("get_recommended_illusts", { offset });
  }
  if (mode === "ranking") {
    return invoke<PaginatedArtworks>("get_ranking_illusts", {
      mode: rankingMode(),
      offset,
    });
  }
  if (mode === "bookmarks") {
    return invoke<PaginatedArtworks>("get_user_bookmarks", {
      restrict: "public",
      maxBookmarkId: offset,
    });
  }

  const serverWord = await invoke<string>("build_server_query", {
    queryText: queryText(),
  });
  return invoke<PaginatedArtworks>("search_illusts", {
    params: {
      word: serverWord || queryText().trim(),
      search_target: localFilters().exact_tag_match
        ? "exact_match_for_tags"
        : "partial_match_for_tags",
      sort: sortMode(),
      offset,
    },
  });
}

export async function loadFeed(mode?: FeedMode, forceRefresh = false) {
  const targetMode = mode ?? feedMode();
  if (mode) {
    setFeedMode(mode);
  }

  if (targetMode === "history") {
    setRawArtworks(filterHistoryByRange(historyEntries(), historyRange()));
    setNextOffset(null);
    setFeedError(null);
    setFeedLoading(false);
    return;
  }

  const key = cacheKeyFor(targetMode);
  if (!forceRefresh) {
    const cached = feedCache.get(key);
    if (cached && cached.items.length > 0) {
      setRawArtworks(cached.items);
      setNextOffset(cached.nextOffset);
      setFeedError(null);
      setFeedLoading(false);
      return;
    }
  }

  setFeedLoading(true);
  setFeedError(null);
  try {
    const page = await fetchPage(null);
    setRawArtworks(page.items);
    setNextOffset(page.next_offset);
    setCachedFeed(key, { items: page.items, nextOffset: page.next_offset });

    if (!initialImagesReady()) {
      const batch = page.items.slice(0, 16);
      const total = Math.max(1, batch.length);
      let doneCount = 0;
      setPreloadProgress(0.35);

      const bump = () => {
        doneCount += 1;
        setPreloadProgress(0.35 + (doneCount / total) * 0.65);
      };

      const preload = Promise.all(
        batch.map(
          (art) =>
            new Promise<void>((resolve) => {
              const p0 = art.pages[0];
              if (!p0) {
                bump();
                return resolve();
              }
              const img = new Image();
              img.src = buildPximgUrl(
                art.id,
                0,
                "medium",
                p0.medium || p0.square_medium,
              );
              const finish = () => {
                decodedCardIds.add(art.id);
                bump();
                resolve();
              };
              img.onload = () => {
                if (typeof img.decode === "function") {
                  img.decode().then(finish).catch(finish);
                } else {
                  finish();
                }
              };
              img.onerror = () => {
                bump();
                resolve();
              };
            }),
        ),
      );
      const timeout = new Promise<void>((r) => setTimeout(r, 2200));
      await Promise.race([preload, timeout]);
      setPreloadProgress(1);
      setInitialImagesReady(true);
    }
  } catch (err) {
    setFeedError(String(err));
    setPreloadProgress(1);
    setInitialImagesReady(true);
  } finally {
    setFeedLoading(false);
  }
}

export async function loadMoreFeed() {
  const offset = nextOffset();
  if (!offset || feedLoading() || feedLoadingMore()) return;

  setFeedLoadingMore(true);
  try {
    const page = await fetchPage(offset);
    setRawArtworks((prev) => {
      const seen = new Set(prev.map((a) => a.id));
      const fresh = page.items.filter((a) => !seen.has(a.id));
      const merged = [...prev, ...fresh];
      setCachedFeed(cacheKeyFor(feedMode()), {
        items: merged,
        nextOffset: page.next_offset,
      });

      // Warm the next 20 medium thumbnails in the background at P3 priority
      const warmBatch = fresh.slice(0, 20).flatMap((art) => {
        const p0 = art.pages[0];
        const url = p0?.medium || p0?.square_medium;
        if (!url) return [];
        return [{ illust_id: art.id, page_index: 0, tier: "medium", url }];
      });
      if (warmBatch.length > 0) {
        void invoke("prefetch_low_priority", { items: warmBatch });
      }

      return merged;
    });
    setNextOffset(page.next_offset);
  } catch (err) {
    setFeedError(String(err));
  } finally {
    setFeedLoadingMore(false);
  }
}

export async function toggleBookmark(artwork: Artwork) {
  const nextState = !artwork.is_bookmarked;
  const updateList = (list: Artwork[]) =>
    list.map((a) =>
      a.id === artwork.id
        ? {
            ...a,
            is_bookmarked: nextState,
            total_bookmarks: Math.max(0, a.total_bookmarks + (nextState ? 1 : -1)),
          }
        : a,
    );

  setRawArtworks(updateList);
  for (const [k, cached] of feedCache.entries()) {
    feedCache.set(k, { ...cached, items: updateList(cached.items) });
  }

  try {
    await invoke("set_bookmark", {
      illustId: artwork.id,
      bookmarked: nextState,
    });
  } catch (err) {
    const revertList = (list: Artwork[]) =>
      list.map((a) =>
        a.id === artwork.id
          ? {
              ...a,
              is_bookmarked: artwork.is_bookmarked,
              total_bookmarks: artwork.total_bookmarks,
            }
          : a,
      );
    setRawArtworks(revertList);
    for (const [k, cached] of feedCache.entries()) {
      feedCache.set(k, { ...cached, items: revertList(cached.items) });
    }
    setFeedError(String(err));
  }
}

export {
  feedMode,
  setFeedMode,
  rankingMode,
  setRankingMode,
  sortMode,
  setSortMode,
  rawArtworks,
  filteredArtworks,
  nextOffset,
  feedLoading,
  initialImagesReady,
  preloadProgress,
  feedLoadingMore,
  feedError,
};
