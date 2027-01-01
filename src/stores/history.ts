import { createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { Artwork } from "./types";

export type HistoryRange = "all" | "day" | "week" | "month";

export interface HistoryEntry {
  artwork: Artwork;
  viewedAt: number; // Unix ms
}

const LEGACY_STORAGE_KEY = "fpixiv_view_history";
const MAX_HISTORY_ITEMS = 1000;

const [historyEntries, setHistoryEntries] = createSignal<HistoryEntry[]>([]);
const [historyRange, setHistoryRange] = createSignal<HistoryRange>("all");

export async function loadViewHistory() {
  try {
    const rows = await invoke<HistoryEntry[]>("get_view_history");
    if (rows.length > 0) {
      setHistoryEntries(rows);
      try {
        localStorage.removeItem(LEGACY_STORAGE_KEY);
      } catch {
        // ignore
      }
      return;
    }

    // One-time migration from legacy localStorage history if SQLite is empty.
    const raw = localStorage.getItem(LEGACY_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.length > 0) {
        const valid = parsed.filter(
          (e): e is HistoryEntry =>
            Boolean(e?.artwork?.id) && typeof e?.viewedAt === "number",
        );
        setHistoryEntries(valid.slice(0, MAX_HISTORY_ITEMS));
        for (const entry of valid.slice(0, 200)) {
          void invoke("record_view_history", {
            artwork: entry.artwork,
            viewedAt: Math.trunc(entry.viewedAt),
          });
        }
      }
      localStorage.removeItem(LEGACY_STORAGE_KEY);
    }
  } catch {
    // ignore
  }
}

export function recordViewHistory(artwork: Artwork) {
  const now = Date.now();
  setHistoryEntries((prev) => {
    const filtered = prev.filter((e) => e.artwork.id !== artwork.id);
    return [{ artwork, viewedAt: now }, ...filtered].slice(
      0,
      MAX_HISTORY_ITEMS,
    );
  });
  void invoke("record_view_history", {
    artwork,
    viewedAt: Math.trunc(now),
  }).catch(() => {
    // ignore
  });
}

export function clearViewHistory() {
  setHistoryEntries([]);
  try {
    localStorage.removeItem(LEGACY_STORAGE_KEY);
  } catch {
    // ignore
  }
  void invoke("clear_view_history").catch(() => {
    // ignore
  });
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
