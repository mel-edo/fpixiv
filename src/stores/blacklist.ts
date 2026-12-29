import { createSignal } from "solid-js";
import type { Artwork } from "./types";

const STORAGE_KEY = "fpixiv_blacklisted_tags";

function loadInitialBlacklist(): string[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter((s): s is string => typeof s === "string")
      : [];
  } catch {
    return [];
  }
}

const [blacklistedTags, setBlacklistedTags] = createSignal<string[]>(
  loadInitialBlacklist(),
);

function persist(tags: string[]) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(tags));
  } catch {
    // ignore storage quota errors
  }
}

export function addBlacklistedTag(tag: string) {
  const clean = tag.trim().toLowerCase();
  if (!clean) return;
  setBlacklistedTags((prev) => {
    if (prev.includes(clean)) return prev;
    const next = [...prev, clean];
    persist(next);
    return next;
  });
}

export function removeBlacklistedTag(tag: string) {
  setBlacklistedTags((prev) => {
    const next = prev.filter((t) => t !== tag);
    persist(next);
    return next;
  });
}

export function isArtworkBlacklisted(artwork: Artwork): boolean {
  const list = blacklistedTags();
  if (list.length === 0) return false;
  return artwork.tags.some((t) => {
    const n = t.name.toLowerCase();
    const tr = t.translated_name?.toLowerCase();
    return list.some((b) => n === b || tr === b || n.includes(b));
  });
}

export { blacklistedTags };
