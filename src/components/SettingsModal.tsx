import { Show, createEffect, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";

interface CacheStats {
  l1_entries: number;
  l1_bytes: number;
  l2_bytes: number;
}

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
}

function formatMiB(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
}

export function SettingsModal(props: SettingsModalProps) {
  const [stats, setStats] = createSignal<CacheStats | null>(null);
  const [concurrency, setConcurrency] = createSignal(4);
  const [statusMsg, setStatusMsg] = createSignal<string | null>(null);

  const loadSettings = async () => {
    try {
      const [cacheStats, conc] = await Promise.all([
        invoke<CacheStats>("get_cache_stats"),
        invoke<number>("get_prefetch_concurrency"),
      ]);
      setStats(cacheStats);
      setConcurrency(conc);
    } catch {
      // ignore
    }
  };

  createEffect(() => {
    if (!props.open) return;
    setStatusMsg(null);
    void loadSettings();

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        props.onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => window.removeEventListener("keydown", onKeyDown));
  });

  const handleConcurrencyChange = async (val: number) => {
    setConcurrency(val);
    await invoke("set_prefetch_concurrency", { concurrency: val });
  };

  const handleEvictCache = async () => {
    const evicted = await invoke<number>("run_cache_eviction");
    await loadSettings();
    setStatusMsg(`L1 cleared; evicted ${evicted} L2 entries.`);
  };

  return (
    <Show when={props.open}>
      <div
        onClick={(e) => {
          if (e.target === e.currentTarget) props.onClose();
        }}
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4"
      >
        <div class="w-full max-w-md rounded-xl border border-neutral-800 bg-neutral-900 p-6 shadow-2xl space-y-5">
          <div class="flex items-center justify-between">
            <h2 class="text-lg font-semibold text-white">
              Performance & Cache
            </h2>
            <button
              type="button"
              onClick={props.onClose}
              aria-label="Close"
              title="Close (Esc)"
              class="rounded-md px-2 py-1 text-sm leading-none text-neutral-400 hover:bg-red-500/15 hover:text-red-400 transition-colors"
            >
              ✕
            </button>
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between text-xs text-neutral-300">
              <span>Prefetch Concurrency</span>
              <span class="font-mono text-sky-400">{concurrency()} streams</span>
            </div>
            <input
              type="range"
              min={2}
              max={8}
              step={1}
              value={concurrency()}
              onInput={(e) =>
                void handleConcurrencyChange(Number(e.currentTarget.value))
              }
              class="w-full accent-sky-500"
            />
            <p class="text-[11px] text-neutral-500">
              Controls max parallel upstream downloads for P0–P3 prefetching (2–8).
            </p>
          </div>

          <div class="rounded-lg border border-neutral-800 bg-neutral-950/70 p-3 space-y-2 text-xs">
            <div class="font-medium text-neutral-300">Two-Tier Cache Usage</div>
            <Show when={stats()}>
              {(s) => (
                <div class="grid grid-cols-3 gap-2 font-mono text-neutral-200">
                  <div>
                    <div class="text-[10px] text-neutral-500">L1 Items</div>
                    <div>{s().l1_entries}</div>
                  </div>
                  <div>
                    <div class="text-[10px] text-neutral-500">L1 Memory</div>
                    <div>{formatMiB(s().l1_bytes)}</div>
                  </div>
                  <div>
                    <div class="text-[10px] text-neutral-500">L2 Disk</div>
                    <div>{formatMiB(s().l2_bytes)}</div>
                  </div>
                </div>
              )}
            </Show>
          </div>

          <Show when={statusMsg()}>
            <div class="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-300">
              {statusMsg()}
            </div>
          </Show>

          <div class="flex items-center justify-between pt-1">
            <button
              type="button"
              onClick={() => void handleEvictCache()}
              class="rounded-lg border border-neutral-700 px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-800"
            >
              Clear L1 & Run L2 Eviction
            </button>
            <button
              type="button"
              onClick={props.onClose}
              class="rounded-lg bg-sky-500 px-4 py-1.5 text-xs font-medium text-white hover:bg-sky-400"
            >
              Done
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}
