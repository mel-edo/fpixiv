import { createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AuthStatus } from "./types";
import { clearPersistedFeeds } from "./feed";

const [authStatus, setAuthStatus] = createSignal<AuthStatus>({
  has_refresh_token: false,
  has_phpsessid: false,
  is_authenticated: false,
  user_id: null,
  user_name: null,
});

const [authLoading, setAuthLoading] = createSignal(false);
const [authError, setAuthError] = createSignal<string | null>(null);

void listen<AuthStatus>("auth-updated", (event) => {
  setAuthStatus(event.payload);
  setAuthError(null);
  setAuthLoading(false);
});

void listen<string>("auth-error", (event) => {
  setAuthError(event.payload);
  setAuthLoading(false);
});

export async function refreshAuthStatus() {
  try {
    const status = await invoke<AuthStatus>("get_auth_status");
    setAuthStatus(status);
  } catch (err) {
    setAuthError(String(err));
  }
}

export async function saveCredentials(
  refreshToken?: string,
  phpsessid?: string,
) {
  setAuthLoading(true);
  setAuthError(null);
  try {
    const status = await invoke<AuthStatus>("save_credentials", {
      refreshToken: refreshToken ?? null,
      phpsessid: phpsessid ?? null,
    });
    setAuthStatus(status);
    return status;
  } catch (err) {
    setAuthError(String(err));
    throw err;
  } finally {
    setAuthLoading(false);
  }
}

export async function testConnection() {
  setAuthLoading(true);
  setAuthError(null);
  try {
    const status = await invoke<AuthStatus>("test_connection");
    setAuthStatus(status);
    return status;
  } catch (err) {
    setAuthError(String(err));
    throw err;
  } finally {
    setAuthLoading(false);
  }
}

export async function clearCredentials() {
  setAuthLoading(true);
  setAuthError(null);
  try {
    const status = await invoke<AuthStatus>("clear_credentials");
    setAuthStatus(status);
    clearPersistedFeeds();
  } catch (err) {
    setAuthError(String(err));
  } finally {
    setAuthLoading(false);
  }
}

export async function startBrowserPkceLogin(): Promise<string> {
  setAuthError(null);
  try {
    return await invoke<string>("start_browser_pkce_login");
  } catch (err) {
    setAuthError(String(err));
    throw err;
  }
}

export async function completeBrowserPkceLogin(
  codeOrUrl: string,
): Promise<AuthStatus> {
  setAuthLoading(true);
  setAuthError(null);
  try {
    const status = await invoke<AuthStatus>("complete_browser_pkce_login", {
      codeOrUrl,
    });
    setAuthStatus(status);
    return status;
  } catch (err) {
    setAuthError(String(err));
    throw err;
  } finally {
    setAuthLoading(false);
  }
}

export { authStatus, authLoading, authError };
