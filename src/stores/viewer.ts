import { createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork } from "./types";
import { recordViewHistory } from "./history";

export type ViewMode = "single" | "strip";
export type ViewerQuality = "large" | "original";

export interface SourceRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const [activeArtwork, setActiveArtwork] = createSignal<Artwork | null>(null);
const [openSourceRect, setOpenSourceRect] = createSignal<SourceRect | null>(null);
const [closingViewer, setClosingViewer] = createSignal(false);
let closeViewerTimer: ReturnType<typeof setTimeout> | undefined;
const [currentPage, setCurrentPage] = createSignal(0);
const [viewMode, setViewMode] = createSignal<ViewMode>("single");
const [viewerQuality, setViewerQuality] = createSignal<ViewerQuality>("large");
const [showMetadata, setShowMetadata] = createSignal(true);
const [showComments, setShowComments] = createSignal(false);
const [showRelated, setShowRelated] = createSignal(false);
const [historyStack, setHistoryStack] = createSignal<Artwork[]>([]);
const [viewerQueue, setViewerQueue] = createSignal<Artwork[]>([]);

export function enqueueArtwork(artwork: Artwork) {
  setViewerQueue((q) => {
    if (q.some((a) => a.id === artwork.id)) return q;
    return [...q, artwork];
  });
  const largeUrl = artwork.pages[0]?.large;
  if (largeUrl) {
    void invoke("prefetch_low_priority", {
      items: [
        {
          illust_id: artwork.id,
          page_index: 0,
          tier: "large",
          url: largeUrl,
        },
      ],
    });
  }
}

export function removeFromQueue(illustId: number) {
  setViewerQueue((q) => q.filter((a) => a.id !== illustId));
}

export function popNextQueued(): Artwork | null {
  const q = viewerQueue();
  if (q.length === 0) return null;
  const [next, ...rest] = q;
  setViewerQueue(rest);
  return next;
}

export function clearViewerQueue() {
  setViewerQueue([]);
}

export function openArtwork(
  artwork: Artwork,
  page = 0,
  pushHistory = false,
  sourceRect: SourceRect | null = null,
) {
  recordViewHistory(artwork);
  const prev = activeArtwork();
  if (pushHistory && prev && prev.id !== artwork.id) {
    setHistoryStack((stack) => [...stack, prev]);
  } else if (!pushHistory) {
    setHistoryStack([]);
  }
  if (closeViewerTimer !== undefined) {
    clearTimeout(closeViewerTimer);
    closeViewerTimer = undefined;
  }
  setClosingViewer(false);
  setOpenSourceRect(sourceRect);
  setActiveArtwork(artwork);
  setCurrentPage(page);
  setViewerQuality("large");
  setShowComments(false);
}

export function goBackArtwork(): boolean {
  const stack = historyStack();
  if (stack.length === 0) return false;
  const prev = stack[stack.length - 1];
  setHistoryStack(stack.slice(0, -1));
  setOpenSourceRect(null);
  setActiveArtwork(prev);
  setCurrentPage(0);
  setViewerQuality("large");
  setShowComments(false);
  return true;
}

export function closeViewer() {
  if (!activeArtwork()) return;
  const reduced =
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (reduced || closingViewer()) {
    if (closeViewerTimer !== undefined) {
      clearTimeout(closeViewerTimer);
      closeViewerTimer = undefined;
    }
    setClosingViewer(false);
    setActiveArtwork(null);
    setOpenSourceRect(null);
    setHistoryStack([]);
    setShowComments(false);
    return;
  }

  setClosingViewer(true);
  closeViewerTimer = setTimeout(() => {
    closeViewerTimer = undefined;
    setClosingViewer(false);
    setActiveArtwork(null);
    setOpenSourceRect(null);
    setHistoryStack([]);
    setShowComments(false);
  }, 190);
}

export {
  activeArtwork,
  setActiveArtwork,
  openSourceRect,
  closingViewer,
  currentPage,
  setCurrentPage,
  viewMode,
  setViewMode,
  viewerQuality,
  setViewerQuality,
  showMetadata,
  setShowMetadata,
  showComments,
  setShowComments,
  showRelated,
  setShowRelated,
  historyStack,
  viewerQueue,
};
