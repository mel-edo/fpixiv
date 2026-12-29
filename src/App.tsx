import { createSignal } from "solid-js";

export function App() {
  const [status] = createSignal("Phase 1 Core Pipeline Ready");

  return (
    <main class="min-h-screen flex flex-col items-center justify-center p-6 bg-neutral-950 text-neutral-100">
      <div class="max-w-lg w-full rounded-xl border border-neutral-800 bg-neutral-900/60 p-6 shadow-xl">
        <div class="flex items-center justify-between mb-3">
          <h1 class="text-xl font-semibold tracking-tight text-white">
            f(ast) pixiv <span class="text-xs font-mono text-sky-400">fpixiv</span>
          </h1>
          <span class="inline-flex items-center rounded-full bg-emerald-500/10 px-2.5 py-0.5 text-xs font-medium text-emerald-400 border border-emerald-500/20">
            {status()}
          </span>
        </div>
        <p class="text-sm text-neutral-400 leading-relaxed">
          Tauri v2 + Rust + SolidJS desktop Pixiv viewer. Core HTTP/2 proxy
          (<code class="text-neutral-200 font-mono">pximg://</code>), singleflight
          deduplication, and two-tier L1/L2 cache initialized.
        </p>
      </div>
    </main>
  );
}

export default App;
