import { createEffect, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, PaginatedArtworks, SearchSort } from "./types";
import { localFilters, queryError, queryText, setQueryError } from "./query";
import { blacklistedTags, isArtworkBlacklisted } from "./blacklist";
import { setActiveArtwork } from "./viewer";
import { authStatus } from "./auth";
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
export type BookmarkRestrict = "public" | "private";

interface CachedFeed {
  items: Artwork[];
  nextOffset: string | null;
}

const MAX_CACHED_FEEDS = 5;
const feedCache = new Map<string, CachedFeed>();
const LAST_USER_KEY = "fpixiv_last_user_id";
const LAST_FEED_PREFIX = "fpixiv_last_feed_";

function activeAccountKey(): string {
  const uid = authStatus().user_id;
  if (uid !== null && uid !== undefined) {
    try {
      localStorage.setItem(LAST_USER_KEY, String(uid));
    } catch {
      // ignore
    }
    return String(uid);
  }
  try {
    return localStorage.getItem(LAST_USER_KEY) || "default";
  } catch {
    return "default";
  }
}

function loadPersistedFeed(accountKey: string): CachedFeed | null {
  try {
    const raw = localStorage.getItem(`${LAST_FEED_PREFIX}${accountKey}`);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as CachedFeed;
    if (Array.isArray(parsed?.items) && parsed.items.length > 0) {
      return parsed;
    }
  } catch {
    // ignore
  }
  return null;
}

function savePersistedFeed(accountKey: string, entry: CachedFeed) {
  try {
    // Cap persisted snapshot to 60 items to keep localStorage fast and compact.
    const compact: CachedFeed = {
      items: entry.items.slice(0, 60),
      nextOffset: entry.nextOffset,
    };
    localStorage.setItem(
      `${LAST_FEED_PREFIX}${accountKey}`,
      JSON.stringify(compact),
    );
  } catch {
    // ignore quota errors
  }
}

export function clearPersistedFeeds() {
  try {
    const keys: string[] = [];
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && (k.startsWith(LAST_FEED_PREFIX) || k === LAST_USER_KEY)) {
        keys.push(k);
      }
    }
    for (const k of keys) {
      localStorage.removeItem(k);
    }
  } catch {
    // ignore
  }
  feedCache.clear();
}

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
const [bookmarkRestrict, setBookmarkRestrict] =
  createSignal<BookmarkRestrict>("public");
const [sortMode, setSortMode] = createSignal<SearchSort>("date_desc");
const [rawArtworks, setRawArtworks] = createSignal<Artwork[]>([]);
const [filteredArtworks, setFilteredArtworks] = createSignal<Artwork[]>([]);
const [nextOffset, setNextOffset] = createSignal<string | null>(null);
const [feedLoading, setFeedLoading] = createSignal(false);
const [feedForceRefreshing, setFeedForceRefreshing] = createSignal(false);
const [initialImagesReady, setInitialImagesReady] = createSignal(false);
const [preloadProgress, setPreloadProgress] = createSignal(0);
const [feedLoadingMore, setFeedLoadingMore] = createSignal(false);
const [feedCrossfade, setFeedCrossfade] = createSignal<{
  tick: number;
  outgoing: Artwork[];
} | null>(null);
const [feedError, setFeedError] = createSignal<string | null>(null);
const [pendingHomeFeed, setPendingHomeFeed] = createSignal<{
  items: Artwork[];
  nextOffset: string | null;
} | null>(null);

function cacheKeyFor(mode: FeedMode): string {
  if (mode === "ranking") return `ranking:${rankingMode()}`;
  if (mode === "bookmarks") return `bookmarks:${bookmarkRestrict()}`;
  if (mode === "search") return `search:${queryText().trim()}:${sortMode()}`;
  return mode;
}

let filterRunId = 0;
let filterTimer: ReturnType<typeof setTimeout> | undefined;
let activeFeedReqId = 0;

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
    filterRunId++;
    setFilteredArtworks([]);
    return;
  }

  const hasLocalFilter =
    q.trim().length > 0 ||
    filters.hide_ai ||
    filters.min_bookmarks !== null ||
    filters.page_filter !== "all" ||
    filters.aspect_ratio !== "all" ||
    filters.safety !== "all";

  if (!hasLocalFilter) {
    filterRunId++;
    const afterBlacklist =
      _blacklist.length > 0
        ? items.filter((a) => !isArtworkBlacklisted(a))
        : items;
    const sorted =
      sort === "popular_desc"
        ? [...afterBlacklist].sort((a, b) => b.total_bookmarks - a.total_bookmarks)
        : sort === "date_asc" && feedMode() !== "search"
          ? [...afterBlacklist].reverse()
          : afterBlacklist;
    setFilteredArtworks(sorted);
    setQueryError(null);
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
      } catch {
        // Ignore transient syntax errors while the user is still typing;
        // syntax errors are surfaced as a toast on explicit search submission.
      }
    })();
  };

  filterTimer = setTimeout(runFilter, 180);
});

let autoPaginateCount = 0;

createEffect(() => {
  queryText();
  localFilters();
  sortMode();
  blacklistedTags();
  autoPaginateCount = 0;
});

// If local filters (e.g. Hide AI / Safe Only) leave too few visible cards to scroll,
// auto-fetch up to 4 more pages so filtered searches don't get stuck with no scrollbar.
createEffect(() => {
  const count = filteredArtworks().length;
  const rawCount = rawArtworks().length;
  const offset = nextOffset();
  if (
    rawCount > 0 &&
    count < 24 &&
    offset &&
    !feedLoading() &&
    !feedLoadingMore() &&
    feedMode() !== "history" &&
    autoPaginateCount < 4
  ) {
    autoPaginateCount += 1;
    void loadMoreFeed();
  }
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
      restrict: bookmarkRestrict(),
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

export async function loadFeed(
  mode?: FeedMode,
  forceRefresh = false,
  explicitSubmit = false,
) {
  const reqId = ++activeFeedReqId;
  const targetMode = mode ?? feedMode();
  if (mode) {
    setFeedMode(mode);
  }

  const warmTopThumbnails = (items: Artwork[]) => {
    const batch = items.slice(0, 16).flatMap((art) => {
      const p0 = art.pages[0];
      const url = p0?.medium || p0?.square_medium;
      return url
        ? [{ illust_id: art.id, page_index: 0, tier: "medium", url }]
        : [];
    });
    if (batch.length > 0) {
      void invoke("warm_l1_thumbnails", { items: batch });
    }
  };

  const predecodeTopCards = async (items: Artwork[], timeoutMs = 2500) => {
    const batch = items.slice(0, 16);
    if (batch.length === 0) return;
    const preload = Promise.all(
      batch.map(
        (art) =>
          new Promise<void>((resolve) => {
            const p0 = art.pages[0];
            if (!p0) return resolve();
            const img = new Image();
            img.src = buildPximgUrl(
              art.id,
              0,
              "medium",
              p0.medium || p0.square_medium,
            );
            const finish = () => {
              decodedCardIds.add(art.id);
              resolve();
            };
            img.onload = () => {
              if (typeof img.decode === "function") {
                img.decode().then(finish).catch(finish);
              } else {
                finish();
              }
            };
            img.onerror = () => resolve();
          }),
      ),
    );
    await Promise.race([
      preload,
      new Promise<void>((r) => setTimeout(r, timeoutMs)),
    ]);
  };

  if (targetMode === "history") {
    const items = filterHistoryByRange(historyEntries(), historyRange());
    setRawArtworks(items);
    setNextOffset(null);
    setFeedError(null);
    setFeedLoading(false);
    warmTopThumbnails(items);
    return;
  }

  const key = cacheKeyFor(targetMode);
  if (forceRefresh && targetMode === "recommended" && pendingHomeFeed()) {
    applyPendingHomeFeed();
    return;
  }
  if (forceRefresh && targetMode === "recommended") {
    setPendingHomeFeed(null);
  }
  if (!forceRefresh) {
    const cached = feedCache.get(key);
    if (cached && cached.items.length > 0) {
      setRawArtworks(cached.items);
      setNextOffset(cached.nextOffset);
      setFeedError(null);
      setFeedLoading(false);
      warmTopThumbnails(cached.items);
      return;
    }

    // Instant launch: render persisted last Home feed immediately, then refresh in background.
    if (targetMode === "recommended") {
      const acct = activeAccountKey();
      const persisted = loadPersistedFeed(acct);
      if (persisted && persisted.items.length > 0) {
        setRawArtworks(persisted.items);
        setNextOffset(persisted.nextOffset);
        setCachedFeed(key, persisted);
        setPreloadProgress(1);
        setInitialImagesReady(true);
        setFeedError(null);
        setFeedLoading(false);

        const bgReqId = reqId;
        void (async () => {
          try {
            const fresh = await fetchPage(null);
            if (bgReqId !== activeFeedReqId || feedMode() !== "recommended") {
              return;
            }
            if (fresh.items.length > 0) {
              // Pre-decode the first 16 fresh thumbnails before swapping the grid
              // so already-loaded cards never turn into blank boxes.
              await predecodeTopCards(fresh.items);
              if (bgReqId !== activeFeedReqId || feedMode() !== "recommended") {
                return;
              }

              const entry = {
                items: fresh.items,
                nextOffset: fresh.next_offset,
              };
              savePersistedFeed(activeAccountKey(), entry);
              const changed =
                fresh.items.length !== persisted.items.length ||
                fresh.items.some((item, idx) => item.id !== persisted.items[idx]?.id);
              if (changed) {
                setPendingHomeFeed(entry);
              } else {
                setCachedFeed(key, entry);
              }
            }
          } catch {
            // Keep persisted feed visible on transient background refresh error
          }
        })();
        return;
      }
    }
  }

  autoPaginateCount = 0;
  setFeedLoading(true);
  setFeedForceRefreshing(forceRefresh);
  setFeedError(null);
  if (forceRefresh) {
    setRawArtworks([]);
    setFilteredArtworks([]);
    setNextOffset(null);
  }
  try {
    const page = await fetchPage(null);
    if (reqId !== activeFeedReqId) return;
    if (forceRefresh && initialImagesReady()) {
      await predecodeTopCards(page.items);
      if (reqId !== activeFeedReqId) return;
    }
    setRawArtworks(page.items);
    setNextOffset(page.next_offset);
    const entry = { items: page.items, nextOffset: page.next_offset };
    setCachedFeed(key, entry);
    if (targetMode === "recommended" && page.items.length > 0) {
      savePersistedFeed(activeAccountKey(), entry);
    }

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
      if (reqId !== activeFeedReqId) return;
      setPreloadProgress(1);
      setInitialImagesReady(true);
    }
  } catch (err) {
    if (reqId !== activeFeedReqId) return;
    const msg = String(err);
    const lower = msg.toLowerCase();
    const isSyntaxErr =
      targetMode === "search" &&
      (lower.includes("query") ||
        lower.includes("syntax") ||
        lower.includes("unexpected"));
    if (isSyntaxErr) {
      if (explicitSubmit) {
        setQueryError(msg);
        setTimeout(() => {
          if (queryError() === msg) setQueryError(null);
        }, 3500);
      }
    } else {
      setFeedError(msg);
    }
    setPreloadProgress(1);
    setInitialImagesReady(true);
  } finally {
    if (reqId === activeFeedReqId) {
      setFeedLoading(false);
      setFeedForceRefreshing(false);
    }
  }
}

export async function loadMoreFeed() {
  const offset = nextOffset();
  if (!offset || feedLoading() || feedLoadingMore()) return;

  const reqId = activeFeedReqId;
  const mode = feedMode();
  const key = cacheKeyFor(mode);
  setFeedLoadingMore(true);
  try {
    const page = await fetchPage(offset);
    if (reqId !== activeFeedReqId || mode !== feedMode()) return;
    setRawArtworks((prev) => {
      const seen = new Set(prev.map((a) => a.id));
      const fresh = page.items.filter((a) => !seen.has(a.id));
      const merged = [...prev, ...fresh];
      setCachedFeed(key, {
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
  const nextCount = Math.max(0, artwork.total_bookmarks + (nextState ? 1 : -1));
  const updateArt = (a: Artwork): Artwork =>
    a.id === artwork.id
      ? {
          ...a,
          is_bookmarked: nextState,
          total_bookmarks: nextCount,
        }
      : a;
  const updateList = (list: Artwork[]) => list.map(updateArt);

  setRawArtworks(updateList);
  setActiveArtwork((cur) => (cur ? updateArt(cur) : cur));
  for (const [k, cached] of feedCache.entries()) {
    feedCache.set(k, { ...cached, items: updateList(cached.items) });
  }

  try {
    await invoke("set_bookmark", {
      illustId: artwork.id,
      bookmarked: nextState,
      restrict: feedMode() === "bookmarks" ? bookmarkRestrict() : "public",
    });
  } catch (err) {
    const revertArt = (a: Artwork): Artwork =>
      a.id === artwork.id
        ? {
            ...a,
            is_bookmarked: artwork.is_bookmarked,
            total_bookmarks: artwork.total_bookmarks,
          }
        : a;
    const revertList = (list: Artwork[]) => list.map(revertArt);
    setRawArtworks(revertList);
    setActiveArtwork((cur) => (cur ? revertArt(cur) : cur));
    for (const [k, cached] of feedCache.entries()) {
      feedCache.set(k, { ...cached, items: revertList(cached.items) });
    }
    setFeedError(String(err));
  }
}

export async function applyPendingHomeFeed() {
  const pending = pendingHomeFeed();
  if (!pending) return;
  setPendingHomeFeed(null);
  setFeedMode("recommended");
  setCachedFeed("recommended", pending);
  setFeedError(null);
  setFeedLoading(false);
  setFeedForceRefreshing(false);

  const q = queryText();
  const filters = localFilters();
  const sort = sortMode();
  const _blacklist = blacklistedTags();
  const afterBlacklist =
    _blacklist.length > 0
      ? pending.items.filter((a) => !isArtworkBlacklisted(a))
      : pending.items;

  let nextFiltered = afterBlacklist;
  const hasLocalFilter =
    q.trim().length > 0 ||
    filters.hide_ai ||
    filters.min_bookmarks !== null ||
    filters.page_filter !== "all" ||
    filters.aspect_ratio !== "all" ||
    filters.safety !== "all";

  if (hasLocalFilter && afterBlacklist.length > 0) {
    try {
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
      const idSet = new Set(matchingIds);
      nextFiltered = afterBlacklist.filter((a) => idSet.has(a.id));
    } catch {
      // fall back to afterBlacklist
    }
  }

  const sorted =
    sort === "popular_desc"
      ? [...nextFiltered].sort((a, b) => b.total_bookmarks - a.total_bookmarks)
      : sort === "date_asc"
        ? [...nextFiltered].reverse()
        : nextFiltered;

  const outgoing = [...filteredArtworks()];
  if (filterTimer !== undefined) clearTimeout(filterTimer);
  filterRunId++;
  setFeedCrossfade((prev) => ({
    tick: (prev?.tick ?? 0) + 1,
    outgoing,
  }));
  setFilteredArtworks(sorted);
  setRawArtworks(pending.items);
  setNextOffset(pending.nextOffset);
}

export {
  feedMode,
  setFeedMode,
  rankingMode,
  setRankingMode,
  bookmarkRestrict,
  setBookmarkRestrict,
  sortMode,
  setSortMode,
  rawArtworks,
  filteredArtworks,
  nextOffset,
  feedLoading,
  feedForceRefreshing,
  feedCrossfade,
  initialImagesReady,
  preloadProgress,
  feedLoadingMore,
  feedError,
  pendingHomeFeed,
};
