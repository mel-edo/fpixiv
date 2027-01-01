import {
  type Accessor,
  For,
  type Setter,
  Show,
  createEffect,
  createSignal,
  onCleanup,
  onMount,
  untrack,
} from "solid-js";
import type { Artwork } from "./stores/types";
import { AuthModal } from "./components/AuthModal";
import { Dropdown } from "./components/Dropdown";
import { FeedLoader } from "./components/FpxLoader";
import { SettingsModal } from "./components/SettingsModal";
import { StartupSplash } from "./components/StartupSplash";
import { TagBuilder } from "./components/TagBuilder";
import { UpNextQueue } from "./components/UpNextQueue";
import wordmarkUrl from "../assets/wordmark-dark.svg";
import { Viewer } from "./components/Viewer";
import { VirtualGrid } from "./components/VirtualGrid";
import { authStatus, refreshAuthStatus } from "./stores/auth";
import {
  type BookmarkRestrict,
  type FeedMode,
  type RankingMode,
  applyPendingHomeFeed,
  bookmarkRestrict,
  feedCrossfade,
  feedError,
  feedForceRefreshing,
  feedLoading,
  feedLoadingMore,
  feedMode,
  filteredArtworks,
  initialImagesReady,
  loadFeed,
  loadMoreFeed,
  nextOffset,
  pendingHomeFeed,
  preloadProgress,
  rankingMode,
  rawArtworks,
  setBookmarkRestrict,
  setRankingMode,
  toggleBookmark,
} from "./stores/feed";
import { loadPresets, queryError, queryText, setQueryError, setQueryText } from "./stores/query";
import {
  type HistoryRange,
  clearViewHistory,
  historyRange,
  loadViewHistory,
  setHistoryRange,
} from "./stores/history";
import { activeArtwork, openArtwork } from "./stores/viewer";
import { applyUiZoom, uiZoom } from "./stores/ui";

const FEED_TABS: { id: FeedMode; label: string }[] = [
  { id: "recommended", label: "Home" },
  { id: "ranking", label: "Ranking" },
  { id: "bookmarks", label: "Bookmarks" },
  { id: "history", label: "History" },
];

export function App() {
  const [authOpen, setAuthOpen] = createSignal(false);
  const [settingsOpen, setSettingsOpen] = createSignal(false);
  const [bootChecked, setBootChecked] = createSignal(false);

  type GridLayer = {
    id: number;
    frozen: Accessor<Artwork[] | null>;
    setFrozen: Setter<Artwork[] | null>;
    visible: Accessor<boolean>;
    setVisible: Setter<boolean>;
  };

  const makeLayer = (id: number, initiallyVisible: boolean): GridLayer => {
    const [frozen, setFrozen] = createSignal<Artwork[] | null>(null);
    const [visible, setVisible] = createSignal(initiallyVisible);
    return { id, frozen, setFrozen, visible, setVisible };
  };

  let nextLayerId = 2;
  const [gridLayers, setGridLayers] = createSignal<GridLayer[]>([
    makeLayer(1, true),
  ]);
  let crossfadeRevealTimer: number | undefined;
  let crossfadeCleanupTimer: number | undefined;
  let lastCrossfadeTick = 0;

  createEffect(() => {
    const cf = feedCrossfade();
    if (!cf || cf.tick === lastCrossfadeTick) return;
    lastCrossfadeTick = cf.tick;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    if (cf.outgoing.length === 0) return;

    const cur = untrack(() => gridLayers());
    const prevActive = cur[cur.length - 1];
    if (prevActive) {
      prevActive.setFrozen(cf.outgoing);
    }
    const next = makeLayer(nextLayerId++, false);
    setGridLayers([...cur, next]);

    if (crossfadeRevealTimer !== undefined) clearTimeout(crossfadeRevealTimer);
    crossfadeRevealTimer = window.setTimeout(() => {
      next.setVisible(true);
    }, 50);

    if (crossfadeCleanupTimer !== undefined) clearTimeout(crossfadeCleanupTimer);
    crossfadeCleanupTimer = window.setTimeout(() => {
      setGridLayers([next]);
    }, 380);
  });

  onCleanup(() => {
    if (crossfadeRevealTimer !== undefined) clearTimeout(crossfadeRevealTimer);
    if (crossfadeCleanupTimer !== undefined) clearTimeout(crossfadeCleanupTimer);
  });

  const handleReload = () => {
    if (feedLoading()) return;
    if (queryText().trim() || feedMode() === "search") {
      setQueryText("");
      setQueryError(null);
      void loadFeed("recommended", true);
      return;
    }
    if (feedMode() !== "history") {
      void loadFeed(feedMode(), true);
    }
  };

  onMount(async () => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      if (e.key === "=" || e.key === "+") {
        e.preventDefault();
        applyUiZoom(uiZoom() + 10);
      } else if (e.key === "-") {
        e.preventDefault();
        applyUiZoom(uiZoom() - 10);
      } else if (e.key === "0") {
        e.preventDefault();
        applyUiZoom(100);
      } else if (e.key.toLowerCase() === "r" && !e.shiftKey) {
        e.preventDefault();
        handleReload();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => window.removeEventListener("keydown", onKeyDown));

    await Promise.all([refreshAuthStatus(), loadPresets(), loadViewHistory()]);
    if (authStatus().has_refresh_token) {
      void loadFeed("recommended");
    }
    setBootChecked(true);
  });

  const splashReady = () =>
    bootChecked() &&
    (!authStatus().has_refresh_token || (!feedLoading() && initialImagesReady()));

  // Automatically load initial feed right after the user authenticates
  createEffect(() => {
    if (
      authStatus().is_authenticated &&
      rawArtworks().length === 0 &&
      !feedLoading()
    ) {
      void loadFeed("recommended");
    }
  });

  const handleSearch = (_query?: string, explicit = false) => {
    if (!queryText().trim()) {
      void loadFeed("recommended");
    } else {
      void loadFeed("search", false, explicit);
    }
  };

  return (
    <div class="flex h-screen w-screen flex-col overflow-hidden bg-neutral-950 text-neutral-100">
      {/* Top Navigation & Boolean Tag Bar */}
      <header class="shrink-0 border-b border-neutral-800/80 bg-neutral-950/95 px-4 py-3 space-y-2.5">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex flex-wrap items-center gap-3">
            <button
              type="button"
              onClick={() => {
                setQueryText("");
                setQueryError(null);
                void loadFeed("recommended");
              }}
              title="Go to Home"
              aria-label="Go to Home"
              class="flex items-center justify-center px-1 select-none cursor-pointer hover:opacity-90 transition-opacity"
            >
              <img src={wordmarkUrl} alt="fpixiv" class="h-7 w-auto" />
            </button>

            <nav class="flex items-center gap-1 rounded-lg bg-neutral-900 p-1 border border-neutral-800">
              <For each={FEED_TABS}>
                {(tab) => (
                  <button
                    type="button"
                    onClick={() => {
                      setQueryText("");
                      setQueryError(null);
                      void loadFeed(tab.id);
                    }}
                    class="rounded-md px-3 py-1 text-xs font-medium transition-colors"
                    classList={{
                      "bg-sky-500 text-white":
                        feedMode() === tab.id ||
                        (tab.id === "recommended" && feedMode() === "search"),
                      "text-neutral-400 hover:text-white":
                        feedMode() !== tab.id &&
                        !(tab.id === "recommended" && feedMode() === "search"),
                    }}
                  >
                    {tab.label}
                  </button>
                )}
              </For>
            </nav>

            <Show when={feedMode() === "recommended" || feedMode() === "search"}>
              <button
                type="button"
                onClick={handleReload}
                disabled={feedLoading()}
                title={
                  pendingHomeFeed()
                    ? "New artworks available, click to refresh (Ctrl+R)"
                    : "Reload Home feed (Ctrl+R)"
                }
                aria-label="Reload Home feed"
                class="inline-flex h-8 w-8 items-center justify-center rounded-lg border bg-neutral-900 hover:bg-neutral-800 disabled:opacity-60 transition-colors"
                classList={{
                  "border-sky-500/50 text-sky-400":
                    Boolean(pendingHomeFeed()) && !feedLoading(),
                  "border-neutral-800 text-neutral-400 hover:text-white":
                    !pendingHomeFeed() || feedLoading(),
                }}
              >
                <svg
                  xmlns="http://www.w3.org/2000/svg"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  class="h-3.5 w-3.5"
                  classList={{ "animate-spin text-sky-400": feedLoading() }}
                >
                  <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" />
                  <path d="M21 3v5h-5" />
                </svg>
              </button>
            </Show>

            <Show when={feedMode() === "ranking"}>
              <Dropdown
                value={rankingMode()}
                onChange={(val) => {
                  setRankingMode(val as RankingMode);
                  void loadFeed("ranking");
                }}
                title="Ranking period"
                options={[
                  { value: "day", label: "Daily" },
                  { value: "week", label: "Weekly" },
                  { value: "month", label: "Monthly" },
                  { value: "day_r18", label: "Daily R-18" },
                ]}
              />
            </Show>

            <Show when={feedMode() === "bookmarks"}>
              <Dropdown
                value={bookmarkRestrict()}
                onChange={(val) => {
                  setBookmarkRestrict(val as BookmarkRestrict);
                  void loadFeed("bookmarks");
                }}
                title="Bookmark visibility"
                options={[
                  { value: "public", label: "Public" },
                  { value: "private", label: "Private" },
                ]}
              />
            </Show>

            <Show when={feedMode() === "history"}>
              <div class="flex items-center gap-2">
                <Dropdown
                  value={historyRange()}
                  onChange={(val) => setHistoryRange(val as HistoryRange)}
                  title="History time range"
                  options={[
                    { value: "all", label: "All Time" },
                    { value: "day", label: "Past 24 Hours" },
                    { value: "week", label: "Past Week" },
                    { value: "month", label: "Past Month" },
                  ]}
                />
                <button
                  type="button"
                  onClick={() => clearViewHistory()}
                  class="rounded-lg border border-neutral-800 bg-neutral-900 px-2.5 py-1.5 text-xs text-neutral-400 hover:text-red-400 hover:bg-neutral-800 transition-colors"
                  title="Clear view history"
                >
                  Clear
                </button>
              </div>
            </Show>
          </div>

          <div class="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setSettingsOpen(true)}
              class="rounded-lg border border-neutral-800 bg-neutral-900 px-3 py-1.5 text-xs font-medium text-neutral-300 hover:bg-neutral-800 hover:text-white transition-colors"
            >
              Settings
            </button>
            <button
              type="button"
              onClick={() => setAuthOpen(true)}
              title={
                authStatus().is_authenticated
                  ? `Connected: ${authStatus().user_name ?? "Pixiv"}`
                  : authStatus().has_refresh_token
                    ? "Token saved (click to connect)"
                    : "Configure Pixiv Auth"
              }
              aria-label="Pixiv Authentication"
              class="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-neutral-800 bg-neutral-900 hover:bg-neutral-800 transition-colors"
              classList={{
                "text-emerald-400": authStatus().is_authenticated,
                "text-amber-400":
                  !authStatus().is_authenticated &&
                  authStatus().has_refresh_token,
                "text-neutral-400 hover:text-white":
                  !authStatus().is_authenticated &&
                  !authStatus().has_refresh_token,
              }}
            >
              <svg
                xmlns="http://www.w3.org/2000/svg"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
                class="h-4 w-4"
              >
                <path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" />
                <circle cx="12" cy="7" r="4" />
              </svg>
            </button>
          </div>
        </div>

        <TagBuilder onSearch={handleSearch} />
      </header>

      {/* Feed Status / Error Banner */}
      <Show when={feedError()}>
        <div class="mx-4 mt-2 rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-300">
          {feedError()}
        </div>
      </Show>

      {/* Virtualized Feed Grid (kept mounted to preserve exact scroll position) */}
      <div class="relative flex flex-1 flex-col min-h-0">
        <Show when={feedMode() === "recommended" && pendingHomeFeed()}>
          <button
            type="button"
            onClick={() => applyPendingHomeFeed()}
            class="absolute top-3 left-1/2 z-30 -translate-x-1/2 flex items-center gap-2 rounded-lg border border-neutral-700 bg-neutral-900/95 px-3 py-1.5 text-xs font-medium text-neutral-100 shadow-xl backdrop-blur-md hover:border-sky-500/60 hover:bg-neutral-800 transition-colors"
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
              class="h-3.5 w-3.5 text-sky-400"
            >
              <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" />
              <path d="M21 3v5h-5" />
            </svg>
            <span>New artworks available, click to refresh</span>
          </button>
        </Show>

        <div
          class="relative flex flex-1 flex-col min-h-0 transition-opacity duration-150 ease-out motion-reduce:transition-none"
          classList={{
            "opacity-50 pointer-events-none":
              feedLoading() && rawArtworks().length > 0,
            "opacity-100": !feedLoading() || rawArtworks().length === 0,
            "invisible pointer-events-none":
              filteredArtworks().length === 0 ||
              feedForceRefreshing() ||
              (feedLoading() &&
                !(
                  (rawArtworks().length > 0 && filteredArtworks().length > 0) ||
                  !initialImagesReady()
                )),
          }}
        >
          <For each={gridLayers()}>
            {(layer) => (
              <div
                class="absolute inset-0 flex flex-col bg-neutral-950 transition-opacity duration-300 ease-out motion-reduce:transition-none"
                classList={{
                  "opacity-100": layer.visible(),
                  "opacity-0": !layer.visible(),
                  "pointer-events-none": layer.frozen() !== null,
                }}
              >
                <VirtualGrid
                  artworks={layer.frozen() ?? filteredArtworks()}
                  onSelect={(art, rect) =>
                    openArtwork(
                      art,
                      0,
                      false,
                      rect
                        ? {
                            left: rect.left,
                            top: rect.top,
                            width: rect.width,
                            height: rect.height,
                          }
                        : null,
                    )
                  }
                  onToggleBookmark={(art) => void toggleBookmark(art)}
                  onLoadMore={() => void loadMoreFeed()}
                  loadingMore={layer.frozen() === null && feedLoadingMore()}
                />
              </div>
            )}
          </For>
        </div>

        <Show
          when={
            feedForceRefreshing() ||
            (feedLoading() &&
              !(
                (rawArtworks().length > 0 && filteredArtworks().length > 0) ||
                !initialImagesReady()
              )) ||
            (filteredArtworks().length === 0 &&
              (feedLoadingMore() ||
                (rawArtworks().length > 0 && Boolean(nextOffset()))))
          }
        >
          <div class="absolute inset-0 flex flex-col">
            <FeedLoader />
          </div>
        </Show>

        <Show
          when={
            !feedForceRefreshing() &&
            !feedLoading() &&
            filteredArtworks().length === 0 &&
            !feedLoadingMore() &&
            !(rawArtworks().length > 0 && Boolean(nextOffset()))
          }
        >
          <div class="absolute inset-0 flex flex-1 flex-col items-center justify-center gap-3 text-center p-6">
            <p class="text-sm text-neutral-400">
              {feedMode() === "history"
                ? "No view history yet."
                : authStatus().has_refresh_token
                  ? "No artworks match your current feed or filter."
                  : "Connect your Pixiv OAuth refresh token to start browsing."}
            </p>
            <Show when={!authStatus().has_refresh_token}>
              <button
                type="button"
                onClick={() => setAuthOpen(true)}
                class="rounded-lg bg-sky-500 px-4 py-2 text-xs font-semibold text-white hover:bg-sky-400"
              >
                Configure Pixiv Auth
              </button>
            </Show>
          </div>
        </Show>
      </div>

      {/* Fullscreen Artwork Viewer Overlay */}
      <Show when={activeArtwork()}>
        <Viewer
          artworks={filteredArtworks()}
          onSelectArtwork={(art) => openArtwork(art, 0)}
          onTagSearch={handleSearch}
        />
      </Show>

      {/* Global Sticky Bottom-Right Up Next Queue */}
      <UpNextQueue />

      {/* Query Syntax Error Toast */}
      <Show when={queryError()}>
        {(err) => (
          <div class="fixed bottom-5 left-1/2 z-50 flex max-w-[90vw] -translate-x-1/2 items-center gap-2.5 rounded-xl border border-red-500/40 bg-red-950/95 px-3.5 py-2 text-xs text-red-200 shadow-2xl backdrop-blur-md">
            <span class="truncate">{err()}</span>
            <button
              type="button"
              onClick={() => setQueryError(null)}
              class="text-red-300/70 hover:text-white"
              aria-label="Dismiss error"
            >
              ×
            </button>
          </div>
        )}
      </Show>

      <AuthModal open={authOpen()} onClose={() => setAuthOpen(false)} />
      <SettingsModal open={settingsOpen()} onClose={() => setSettingsOpen(false)} />
      <StartupSplash
        ready={splashReady()}
        isLoggedIn={authStatus().has_refresh_token || authStatus().is_authenticated}
        progress={
          authStatus().has_refresh_token ? preloadProgress() : bootChecked() ? 1 : 0.3
        }
      />
    </div>
  );
}

export default App;
