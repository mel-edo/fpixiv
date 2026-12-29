import { createEffect, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork, PaginatedArtworks, SearchSort } from "./types";
import { localFilters, queryText, setQueryError } from "./query";
import { buildPximgUrl } from "../utils/pximg";

export type FeedMode = "recommended" | "search" | "ranking" | "bookmarks";
export type RankingMode = "day" | "week" | "month" | "day_r18";

const [feedMode, setFeedMode] = createSignal<FeedMode>("recommended");
const [rankingMode, setRankingMode] = createSignal<RankingMode>("day");
const [sortMode, setSortMode] = createSignal<SearchSort>("date_desc");
const [rawArtworks, setRawArtworks] = createSignal<Artwork[]>([]);
const [filteredArtworks, setFilteredArtworks] = createSignal<Artwork[]>([]);
const [nextOffset, setNextOffset] = createSignal<string | null>(null);
const [feedLoading, setFeedLoading] = createSignal(false);
const [initialImagesReady, setInitialImagesReady] = createSignal(false);
const [feedLoadingMore, setFeedLoadingMore] = createSignal(false);
const [feedError, setFeedError] = createSignal<string | null>(null);

let filterRunId = 0;
let filterTimer: ReturnType<typeof setTimeout> | undefined;

// Debounce local AST filtering when typing in the query bar so the grid never flickers per keystroke.
createEffect(() => {
  const items = rawArtworks();
  const q = queryText();
  const filters = localFilters();
  const sort = sortMode();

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
        const filtered = await invoke<Artwork[]>("filter_artworks_local", {
          artworks: items,
          queryText: q,
          filters,
        });
        if (runId === filterRunId) {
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
          // While user is mid-typing (e.g. "(cat"), keep existing items without flickering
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

  // Hybrid search: extract positive base terms for Pixiv server API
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

export async function loadFeed(mode?: FeedMode) {
  if (mode) {
    setFeedMode(mode);
  }
  setFeedLoading(true);
  setFeedError(null);
  try {
    const page = await fetchPage(null);
    setRawArtworks(page.items);
    setNextOffset(page.next_offset);

    // Pre-decode the first 10 visible thumbnails before dismissing startup splash
    if (!initialImagesReady()) {
      const preload = Promise.all(
        page.items.slice(0, 10).map(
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
              img.onload = () => {
                if (typeof img.decode === "function") {
                  img.decode().then(() => resolve()).catch(() => resolve());
                } else {
                  resolve();
                }
              };
              img.onerror = () => resolve();
            }),
        ),
      );
      const timeout = new Promise<void>((r) => setTimeout(r, 1500));
      await Promise.race([preload, timeout]);
      setInitialImagesReady(true);
    }
  } catch (err) {
    setFeedError(String(err));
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
      return [...prev, ...fresh];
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
  try {
    await invoke("set_bookmark", {
      illustId: artwork.id,
      bookmarked: nextState,
    });
  } catch (err) {
    // Revert optimistic update on failure
    setRawArtworks((list) =>
      list.map((a) =>
        a.id === artwork.id
          ? {
              ...a,
              is_bookmarked: artwork.is_bookmarked,
              total_bookmarks: artwork.total_bookmarks,
            }
          : a,
      ),
    );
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
  feedLoadingMore,
  feedError,
};
