import { createEffect, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { LocalFilters, QueryPreset } from "./types";

const LOCAL_FILTERS_KEY = "fpixiv_local_filters";

const DEFAULT_LOCAL_FILTERS: LocalFilters = {
  hide_ai: false,
  min_bookmarks: null,
  page_filter: "all",
  aspect_ratio: "all",
  safety: "all",
  exact_tag_match: false,
};

function loadLocalFilters(): LocalFilters {
  try {
    const raw = localStorage.getItem(LOCAL_FILTERS_KEY);
    if (!raw) return { ...DEFAULT_LOCAL_FILTERS };
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object"
      ? { ...DEFAULT_LOCAL_FILTERS, ...parsed }
      : { ...DEFAULT_LOCAL_FILTERS };
  } catch {
    return { ...DEFAULT_LOCAL_FILTERS };
  }
}

const [queryText, setQueryText] = createSignal("");
const [queryError, setQueryError] = createSignal<string | null>(null);
const [presets, setPresets] = createSignal<QueryPreset[]>([]);

const [localFilters, setLocalFilters] = createSignal<LocalFilters>(
  loadLocalFilters(),
);

createEffect(() => {
  try {
    localStorage.setItem(LOCAL_FILTERS_KEY, JSON.stringify(localFilters()));
  } catch {
    // ignore storage errors
  }
});

export async function loadPresets() {
  try {
    const list = await invoke<QueryPreset[]>("list_query_presets");
    setPresets(list);
  } catch (err) {
    setQueryError(String(err));
  }
}

export async function savePreset(name: string, text: string) {
  try {
    const saved = await invoke<QueryPreset>("save_query_preset", {
      name,
      queryText: text,
    });
    setPresets((prev) => [
      saved,
      ...prev.filter((p) => p.id !== saved.id && p.name !== saved.name),
    ]);
  } catch (err) {
    setQueryError(String(err));
  }
}

export async function deletePreset(id: number) {
  try {
    await invoke("delete_query_preset", { id });
    setPresets((prev) => prev.filter((p) => p.id !== id));
  } catch (err) {
    setQueryError(String(err));
  }
}

export function appendTagToQuery(
  tag: string,
  mode: "and" | "not" | "or" = "and",
) {
  const formatted = tag.includes(" ") ? `"${tag}"` : tag;
  setQueryText((prev) => {
    const trimmed = prev.trim();
    if (!trimmed) {
      return mode === "not" ? `-${formatted}` : formatted;
    }
    if (mode === "not") return `${trimmed} -${formatted}`;
    if (mode === "or") return `(${trimmed} OR ${formatted})`;
    return `${trimmed} ${formatted}`;
  });
}

export {
  queryText,
  setQueryText,
  queryError,
  setQueryError,
  presets,
  localFilters,
  setLocalFilters,
};
