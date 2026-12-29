import { createSignal } from "solid-js";

const STORAGE_KEY = "fpixiv_ui_zoom";
const MIN_ZOOM = 75;
const MAX_ZOOM = 150;

function loadInitialZoom(): number {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return 100;
    const n = Number(raw);
    if (Number.isFinite(n)) {
      return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(n)));
    }
  } catch {
    // ignore
  }
  return 100;
}

const [uiZoom, setUiZoomSignal] = createSignal<number>(loadInitialZoom());

export function applyUiZoom(percent: number) {
  const clamped = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(percent)));
  setUiZoomSignal(clamped);
  // Scale root rem size so all rem-based typography/spacing/components scale
  // responsively while 100vw/100vh containers remain bounded to the window.
  document.documentElement.style.zoom = "";
  document.documentElement.style.fontSize = `${(clamped / 100) * 16}px`;
  try {
    localStorage.setItem(STORAGE_KEY, String(clamped));
  } catch {
    // ignore
  }
}

// Apply persisted zoom on startup
applyUiZoom(uiZoom());

export { uiZoom, MIN_ZOOM, MAX_ZOOM };
