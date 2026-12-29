import { Show, createEffect, createSignal, onCleanup } from "solid-js";
import {
  authError,
  authLoading,
  authStatus,
  clearCredentials,
  saveCredentials,
  testConnection,
} from "../stores/auth";

interface AuthModalProps {
  open: boolean;
  onClose: () => void;
}

export function AuthModal(props: AuthModalProps) {
  const [refreshToken, setRefreshToken] = createSignal("");
  const [phpsessid, setPhpsessid] = createSignal("");
  const [testSuccess, setTestSuccess] = createSignal<string | null>(null);

  createEffect(() => {
    if (!props.open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        props.onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => window.removeEventListener("keydown", onKeyDown));
  });

  const handleSaveAndTest = async (e: Event) => {
    e.preventDefault();
    setTestSuccess(null);
    try {
      await saveCredentials(
        refreshToken().trim() || undefined,
        phpsessid().trim() || undefined,
      );
      const status = await testConnection();
      setTestSuccess(
        status.user_name
          ? `Connected as ${status.user_name} (ID ${status.user_id})`
          : "Connection verified",
      );
      setRefreshToken("");
      setPhpsessid("");
    } catch {
      // Error surfaced via authError signal
    }
  };

  return (
    <Show when={props.open}>
      <div
        onClick={(e) => {
          if (e.target === e.currentTarget) props.onClose();
        }}
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4"
      >
        <div class="w-full max-w-md rounded-xl border border-neutral-800 bg-neutral-900 p-6 shadow-2xl">
          <div class="flex items-center justify-between mb-4">
            <h2 class="text-lg font-semibold text-white">Pixiv Authentication</h2>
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

          <p class="text-xs text-neutral-400 mb-4 leading-relaxed">
            Credentials are stored securely in your OS keychain via{" "}
            <code class="text-neutral-200 font-mono">keyring</code> and never
            written to plaintext config files.
          </p>

          <form onSubmit={handleSaveAndTest} class="space-y-3">
            <div>
              <label class="block text-xs font-medium text-neutral-300 mb-1">
                OAuth Refresh Token (App API)
                <Show when={authStatus().has_refresh_token}>
                  <span class="ml-2 text-emerald-400">Saved</span>
                </Show>
              </label>
              <input
                type="password"
                value={refreshToken()}
                onInput={(e) => setRefreshToken(e.currentTarget.value)}
                placeholder="Enter Pixiv refresh_token..."
                class="w-full rounded-lg border border-neutral-700 bg-neutral-950 px-3 py-2 text-sm text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none"
              />
            </div>

            <div>
              <label class="block text-xs font-medium text-neutral-300 mb-1">
                PHPSESSID Cookie (Optional Web API)
                <Show when={authStatus().has_phpsessid}>
                  <span class="ml-2 text-emerald-400">Saved</span>
                </Show>
              </label>
              <input
                type="password"
                value={phpsessid()}
                onInput={(e) => setPhpsessid(e.currentTarget.value)}
                placeholder="Optional PHPSESSID..."
                class="w-full rounded-lg border border-neutral-700 bg-neutral-950 px-3 py-2 text-sm text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none"
              />
            </div>

            <Show when={authError()}>
              <div class="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-300">
                {authError()}
              </div>
            </Show>

            <Show when={testSuccess()}>
              <div class="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-300">
                {testSuccess()}
              </div>
            </Show>

            <div class="flex items-center justify-between pt-2">
              <button
                type="button"
                disabled={authLoading()}
                onClick={() => clearCredentials()}
                class="text-xs text-red-400 hover:text-red-300 disabled:opacity-50"
              >
                Clear Keychain
              </button>

              <div class="flex items-center gap-2">
                <button
                  type="button"
                  disabled={authLoading()}
                  onClick={() => testConnection()}
                  class="rounded-lg border border-neutral-700 px-3 py-1.5 text-xs font-medium text-neutral-200 hover:bg-neutral-800 disabled:opacity-50"
                >
                  Test Connection
                </button>
                <button
                  type="submit"
                  disabled={authLoading()}
                  class="rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-400 disabled:opacity-50"
                >
                  {authLoading() ? "Checking..." : "Save & Connect"}
                </button>
              </div>
            </div>
          </form>
        </div>
      </div>
    </Show>
  );
}
