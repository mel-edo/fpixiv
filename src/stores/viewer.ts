import { createSignal } from "solid-js";
import type { Artwork } from "./types";
import { recordViewHistory } from "./history";

export type ViewMode = "single" | "strip";
export type ViewerQuality = "large" | "original";

const [activeArtwork, setActiveArtwork] = createSignal<Artwork | null>(null);
const [currentPage, setCurrentPage] = createSignal(0);
const [viewMode, setViewMode] = createSignal<ViewMode>("single");
const [viewerQuality, setViewerQuality] = createSignal<ViewerQuality>("large");
const [zenMode, setZenMode] = createSignal(false);
const [showMetadata, setShowMetadata] = createSignal(true);
const [showComments, setShowComments] = createSignal(false);
const [showRelated, setShowRelated] = createSignal(false);
const [historyStack, setHistoryStack] = createSignal<Artwork[]>([]);

export function openArtwork(artwork: Artwork, page = 0, pushHistory = false) {
  recordViewHistory(artwork);
  const prev = activeArtwork();
  if (pushHistory && prev && prev.id !== artwork.id) {
    setHistoryStack((stack) => [...stack, prev]);
  } else if (!pushHistory) {
    setHistoryStack([]);
  }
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
  setActiveArtwork(prev);
  setCurrentPage(0);
  setViewerQuality("large");
  setShowComments(false);
  return true;
}

export function closeViewer() {
  setActiveArtwork(null);
  setHistoryStack([]);
  setZenMode(false);
  setShowComments(false);
}

export {
  activeArtwork,
  setActiveArtwork,
  currentPage,
  setCurrentPage,
  viewMode,
  setViewMode,
  viewerQuality,
  setViewerQuality,
  zenMode,
  setZenMode,
  showMetadata,
  setShowMetadata,
  showComments,
  setShowComments,
  showRelated,
  setShowRelated,
  historyStack,
};
