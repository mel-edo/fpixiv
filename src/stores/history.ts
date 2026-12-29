import { createSignal } from "solid-js";
import type { Artwork } from "./types";

export type HistoryRange = "all" | "day" | "week" | "month";

export interface HistoryEntry {
  artwork: Artwork;
  viewedAt: number; // Unix ms
}

const STORAGE_KEY = "fpixiv_view_history";
const MAX_HISTORY_ITEMS = 500;

function loadInitialHistory(): HistoryEntry[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

const [historyEntries, setHistoryEntries] = createSignal<HistoryEntry[]>(
  loadInitialHistory(),
);
const [historyRange, setHistoryRange] = createSignal<HistoryRange>("all");

function persist(entries: HistoryEntry[]) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(entries));
  } catch {
    // ignore storage quota errors
  }
}

export function recordViewHistory(artwork: Artwork) {
  const now = Date.now();
  setHistoryEntries((prev) => {
    const filtered = prev.filter((e) => e.artwork.id !== artwork.id);
    const next = [{ artwork, viewedAt: now }, ...filtered].slice(
      0,
      MAX_HISTORY_ITEMS,
    );
    persist(next);
    return next;
  });
}

export function clearViewHistory() {
  setHistoryEntries([]);
  persist([]);
}

export function filterHistoryByRange(
  entries: HistoryEntry[],
  range: HistoryRange,
): Artwork[] {
  if (range === "all") return entries.map((e) => e.artwork);
  const now = Date.now();
  const windowMs =
    range === "day"
      ? 24 * 60 * 60 * 1000
      : range === "week"
        ? 7 * 24 * 60 * 60 * 1000
        : 30 * 24 * 60 * 60 * 1000;

  return entries
    .filter((e) => now - e.viewedAt <= windowMs)
    .map((e) => e.artwork);
}

export { historyEntries, historyRange, setHistoryRange };
