import { Show, createEffect, createSignal, onCleanup } from "solid-js";
import {
  authError,
  authLoading,
  authStatus,
  clearCredentials,
  completeBrowserPkceLogin,
  saveCredentials,
  startBrowserPkceLogin,
  testConnection,
} from "../stores/auth";

interface AuthModalProps {
  open: boolean;
  onClose: () => void;
}

export function AuthModal(props: AuthModalProps) {
  const [pkceStarted, setPkceStarted] = createSignal(false);
  const [codeOrUrl, setCodeOrUrl] = createSignal("");
  const [showManual, setShowManual] = createSignal(false);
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

  // Auto-close modal only when authentication transitions from false -> true while open
  let prevAuthenticated = authStatus().is_authenticated;
  createEffect(() => {
    const isAuth = authStatus().is_authenticated;
    if (props.open && isAuth && !prevAuthenticated) {
      setPkceStarted(false);
      setCodeOrUrl("");
      setTestSuccess(null);
      props.onClose();
    }
    prevAuthenticated = isAuth;
  });

  const handleOpenBrowser = async () => {
    setTestSuccess(null);
    try {
      await startBrowserPkceLogin();
      setPkceStarted(true);
    } catch {
      // Error surfaced via authError signal
    }
  };

  const handleCompletePkce = async (e: Event) => {
    e.preventDefault();
    setTestSuccess(null);
    try {
      const status = await completeBrowserPkceLogin(codeOrUrl());
      setTestSuccess(
        status.user_name
          ? `Connected as ${status.user_name} (ID ${status.user_id})`
          : "Connected via browser OAuth",
      );
      setCodeOrUrl("");
      setPkceStarted(false);
    } catch {
      // Error surfaced via authError signal
    }
  };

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
        <div class="w-full max-w-md rounded-xl border border-neutral-800 bg-neutral-900 p-6 shadow-2xl space-y-4">
          <div class="flex items-center justify-between">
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

          <p class="text-xs text-neutral-400 leading-relaxed">
            Sign in inside your own browser, never enter your Pixiv password in
            this app. Tokens are stored in your OS keychain via{" "}
            <code class="text-neutral-200 font-mono">keyring</code>.
          </p>

          <Show when={authStatus().is_authenticated}>
            <div class="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-300">
              Connected as{" "}
              <span class="font-semibold">
                {authStatus().user_name ?? "Pixiv User"}
              </span>
              <Show when={authStatus().user_id}>
                <span class="ml-1 text-emerald-400/80">
                  (ID {authStatus().user_id})
                </span>
              </Show>
            </div>
          </Show>

          {/* Primary: External Browser OAuth PKCE */}
          <div class="rounded-lg border border-neutral-800 bg-neutral-950/60 p-3.5 space-y-3">
            <div class="flex items-center justify-between">
              <span class="text-xs font-medium text-neutral-200">
                Browser Sign-In (OAuth PKCE)
              </span>
              <Show when={authStatus().has_refresh_token}>
                <span class="text-[11px] text-emerald-400">Token Saved</span>
              </Show>
            </div>

            <button
              type="button"
              disabled={authLoading()}
              onClick={() => void handleOpenBrowser()}
              class="w-full rounded-lg bg-sky-500 px-3 py-2 text-xs font-semibold text-white hover:bg-sky-400 disabled:opacity-50 transition-colors"
            >
              Open Pixiv Login in Browser
            </button>

            <Show when={pkceStarted()}>
              <form onSubmit={handleCompletePkce} class="space-y-2 pt-1">
                <p class="text-[11px] text-neutral-400 leading-relaxed">
                  Finish signing in inside your browser and it will redirect back
                  automatically. If your browser doesn&apos;t redirect, paste the{" "}
                  <code class="text-neutral-300 font-mono">
                    pixiv://account/login?code=...
                  </code>{" "}
                  URL (or <code class="text-neutral-300 font-mono">code</code>) below:
                </p>
                <div class="flex gap-2">
                  <input
                    type="text"
                    value={codeOrUrl()}
                    onInput={(e) => setCodeOrUrl(e.currentTarget.value)}
                    placeholder="pixiv://account/login?code=..."
                    class="flex-1 rounded-lg border border-neutral-700 bg-neutral-900 px-2.5 py-1.5 text-xs text-white placeholder-neutral-500 focus:border-sky-500 focus:outline-none font-mono"
                  />
                  <button
                    type="submit"
                    disabled={authLoading() || !codeOrUrl().trim()}
                    class="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-500 disabled:opacity-50"
                  >
                    Complete
                  </button>
                </div>
              </form>
            </Show>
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

          {/* Secondary: Manual Refresh Token / PHPSESSID */}
          <div class="pt-1 border-t border-neutral-800">
            <button
              type="button"
              onClick={() => setShowManual((v) => !v)}
              class="text-xs text-neutral-400 hover:text-neutral-200"
            >
              {showManual() ? "▾ Hide Manual Token / Cookie" : "▸ Or enter Refresh Token / PHPSESSID manually"}
            </button>

            <Show when={showManual()}>
              <form onSubmit={handleSaveAndTest} class="mt-3 space-y-3">
                <div>
                  <label class="block text-xs font-medium text-neutral-300 mb-1">
                    OAuth Refresh Token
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
                    PHPSESSID Cookie (Optional)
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

                <div class="flex justify-end gap-2">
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
              </form>
            </Show>
          </div>

          <div class="flex items-center justify-between pt-1">
            <button
              type="button"
              disabled={authLoading()}
              onClick={() => clearCredentials()}
              class="text-xs text-red-400 hover:text-red-300 disabled:opacity-50"
            >
              Clear Keychain
            </button>
            <button
              type="button"
              disabled={authLoading()}
              onClick={() => testConnection()}
              class="rounded-lg border border-neutral-700 px-3 py-1.5 text-xs font-medium text-neutral-200 hover:bg-neutral-800 disabled:opacity-50"
            >
              Test Connection
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}
