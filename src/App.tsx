import { createSignal, onMount } from "solid-js";
import { AuthModal } from "./components/AuthModal";
import { authStatus, refreshAuthStatus } from "./stores/auth";

export function App() {
  const [authOpen, setAuthOpen] = createSignal(false);

  onMount(() => {
    void refreshAuthStatus();
  });

  return (
    <main class="min-h-screen flex flex-col items-center justify-center p-6 bg-neutral-950 text-neutral-100">
      <div class="max-w-lg w-full rounded-xl border border-neutral-800 bg-neutral-900/60 p-6 shadow-xl">
        <div class="flex items-center justify-between mb-3">
          <h1 class="text-xl font-semibold tracking-tight text-white">
            f(ast) pixiv <span class="text-xs font-mono text-sky-400">fpixiv</span>
          </h1>
          <button
            type="button"
            onClick={() => setAuthOpen(true)}
            class="inline-flex items-center rounded-full bg-sky-500/15 px-3 py-1 text-xs font-medium text-sky-300 border border-sky-500/30 hover:bg-sky-500/25 transition-colors"
          >
            {authStatus().is_authenticated
              ? `Connected: ${authStatus().user_name ?? "Pixiv"}`
              : authStatus().has_refresh_token
                ? "Token Saved (Connect)"
                : "Configure Auth"}
          </button>
        </div>
        <p class="text-sm text-neutral-400 leading-relaxed">
          Phase 2 ready: OS keyring credential storage, lean HTTP/2 Pixiv API
          client, and data normalization wired.
        </p>
      </div>

      <AuthModal open={authOpen()} onClose={() => setAuthOpen(false)} />
    </main>
  );
}

export default App;
