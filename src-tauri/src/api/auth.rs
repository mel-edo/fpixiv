use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use keyring::Entry;
use md5::{Digest, Md5};
use rand::RngCore;
use reqwest::Client;
use serde::Deserialize;
use sha2::Sha256;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, warn};
use url::Url;

use crate::error::{AppError, AppResult};
use crate::models::AuthStatus;

const KEYRING_SERVICE: &str = "fpixiv";
const KEY_REFRESH_TOKEN: &str = "pixiv_oauth_refresh_token";
const KEY_PHPSESSID: &str = "pixiv_phpsessid";

// Standard Pixiv Android App OAuth client credentials & hash secret.
const PIXIV_CLIENT_ID: &str = "MOBrBDS8blbauoSck0ZfDbtuzpyT";
const PIXIV_CLIENT_SECRET: &str = "lsACyCD94FhDUtGTXi3QzcFE2uU1hqtDaKeqrdwj";
const PIXIV_HASH_SECRET: &str = "28c1fdd170a5204386cb1313c7077b34f83e4aaf4aa829ce78c231e05b0bae2c";
const OAUTH_TOKEN_URL: &str = "https://oauth.secure.pixiv.net/auth/token";
const PIXIV_PKCE_REDIRECT_URI: &str = "https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback";

pub const APP_API_USER_AGENT: &str = "PixivAndroidApp/5.0.234 (Android 11; Pixel 5)";

#[derive(Debug, Clone)]
pub struct OAuthSession {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: Instant,
    pub user_id: u64,
    pub user_name: String,
}

#[derive(Debug, Deserialize)]
struct RawOAuthResponse {
    access_token: String,
    expires_in: u64,
    refresh_token: String,
    user: RawOAuthUser,
}

#[derive(Debug, Deserialize)]
struct RawOAuthUser {
    id: String,
    name: String,
}

/// Manages Pixiv credentials in the OS keyring and caches short-lived OAuth access tokens in memory.
pub struct AuthManager {
    client: Client,
    session: RwLock<Option<OAuthSession>>,
    refresh_lock: Mutex<()>,
    pkce_verifier: RwLock<Option<String>>,
    fallback_path: RwLock<Option<PathBuf>>,
}

impl AuthManager {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            session: RwLock::new(None),
            refresh_lock: Mutex::new(()),
            pkce_verifier: RwLock::new(None),
            fallback_path: RwLock::new(None),
        }
    }

    /// Configures a local fallback file path (used only when the OS keyring daemon is unavailable).
    pub async fn set_fallback_path(&self, path: PathBuf) {
        *self.fallback_path.write().await = Some(path);
    }

    /// Clears the cached in-memory OAuth session so the next request forces a refresh.
    pub async fn invalidate_session(&self) {
        *self.session.write().await = None;
    }

    /// Starts an OAuth2 PKCE login flow and returns the Pixiv login URL to open in the user's browser.
    pub async fn start_pkce_login(&self) -> String {
        let mut raw = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut raw);
        let verifier = URL_SAFE_NO_PAD.encode(raw);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

        *self.pkce_verifier.write().await = Some(verifier);

        format!(
            "https://app-api.pixiv.net/web/v1/login?code_challenge={challenge}&code_challenge_method=S256&client=pixiv-android"
        )
    }

    /// Completes the OAuth2 PKCE login using either the full `pixiv://account/login?code=...`
    /// redirect URL or the raw authorization `code`, saving the refresh token to the OS keyring.
    pub async fn complete_pkce_login(&self, code_or_url: &str) -> AppResult<AuthStatus> {
        let code = extract_pkce_code(code_or_url)?;
        let verifier = self
            .pkce_verifier
            .read()
            .await
            .clone()
            .ok_or_else(|| {
                AppError::AuthFailed(
                    "No active browser login session. Click 'Open Pixiv Login in Browser' first."
                        .into(),
                )
            })?;

        let (client_time, client_hash) = compute_client_auth_headers();
        let form = [
            ("client_id", PIXIV_CLIENT_ID),
            ("client_secret", PIXIV_CLIENT_SECRET),
            ("code", code.as_str()),
            ("code_verifier", verifier.as_str()),
            ("grant_type", "authorization_code"),
            ("include_policy", "true"),
            ("redirect_uri", PIXIV_PKCE_REDIRECT_URI),
        ];

        let resp = self
            .client
            .post(OAUTH_TOKEN_URL)
            .header("User-Agent", APP_API_USER_AGENT)
            .header("App-OS", "android")
            .header("App-OS-Version", "11")
            .header("App-Version", "5.0.234")
            .header("X-Client-Time", client_time)
            .header("X-Client-Hash", client_hash)
            .form(&form)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AuthFailed(format!(
                "OAuth code exchange failed ({status}): {body}"
            )));
        }

        let raw: RawOAuthResponse = resp.json().await?;
        let user_id = raw
            .user
            .id
            .parse::<u64>()
            .map_err(|_| AppError::AuthFailed("Invalid user id in OAuth response".into()))?;

        self.store_secret(KEY_REFRESH_TOKEN, &raw.refresh_token).await?;
        *self.pkce_verifier.write().await = None;
        *self.session.write().await = Some(OAuthSession {
            access_token: raw.access_token,
            refresh_token: raw.refresh_token,
            expires_at: Instant::now() + Duration::from_secs(raw.expires_in),
            user_id,
            user_name: raw.user.name,
        });

        Ok(self.status().await)
    }

    /// Saves OAuth refresh token and/or PHPSESSID into the OS keyring.
    pub async fn save_credentials(
        &self,
        refresh_token: Option<String>,
        phpsessid: Option<String>,
    ) -> AppResult<()> {
        if let Some(rt) = refresh_token {
            let trimmed = rt.trim();
            if trimmed.is_empty() {
                self.remove_secret(KEY_REFRESH_TOKEN).await?;
                *self.session.write().await = None;
            } else {
                self.store_secret(KEY_REFRESH_TOKEN, trimmed).await?;
                // Invalidate cached session so next request uses the new token.
                *self.session.write().await = None;
            }
        }

        if let Some(cookie) = phpsessid {
            let trimmed = cookie.trim();
            if trimmed.is_empty() {
                self.remove_secret(KEY_PHPSESSID).await?;
            } else {
                self.store_secret(KEY_PHPSESSID, trimmed).await?;
            }
        }

        Ok(())
    }

    /// Clears all stored credentials from the OS keyring and memory.
    pub async fn clear_credentials(&self) -> AppResult<()> {
        self.remove_secret(KEY_REFRESH_TOKEN).await?;
        self.remove_secret(KEY_PHPSESSID).await?;
        *self.session.write().await = None;
        Ok(())
    }

    pub async fn load_refresh_token(&self) -> AppResult<Option<String>> {
        self.read_secret(KEY_REFRESH_TOKEN).await
    }

    pub async fn load_phpsessid(&self) -> AppResult<Option<String>> {
        self.read_secret(KEY_PHPSESSID).await
    }

    pub async fn status(&self) -> AuthStatus {
        let has_refresh_token = self
            .load_refresh_token()
            .await
            .ok()
            .flatten()
            .is_some();
        let has_phpsessid = self.load_phpsessid().await.ok().flatten().is_some();

        let guard = self.session.read().await;
        match guard.as_ref() {
            Some(s) => AuthStatus {
                has_refresh_token,
                has_phpsessid,
                is_authenticated: true,
                user_id: Some(s.user_id),
                user_name: Some(s.user_name.clone()),
            },
            None => AuthStatus {
                has_refresh_token,
                has_phpsessid,
                is_authenticated: false,
                user_id: None,
                user_name: None,
            },
        }
    }

    /// Returns a valid OAuth access token, refreshing via the keyring refresh token if needed.
    pub async fn get_valid_access_token(&self) -> AppResult<String> {
        {
            let guard = self.session.read().await;
            if let Some(sess) = guard.as_ref() {
                if sess.expires_at > Instant::now() + Duration::from_secs(60) {
                    return Ok(sess.access_token.clone());
                }
            }
        }

        let _refresh_guard = self.refresh_lock.lock().await;

        // Re-check after acquiring lock in case another task already refreshed.
        {
            let guard = self.session.read().await;
            if let Some(sess) = guard.as_ref() {
                if sess.expires_at > Instant::now() + Duration::from_secs(60) {
                    return Ok(sess.access_token.clone());
                }
            }
        }

        let refresh_token = self
            .load_refresh_token()
            .await?
            .ok_or_else(|| AppError::AuthRequired("No Pixiv OAuth refresh token configured".into()))?;

        let session = self.exchange_refresh_token(&refresh_token).await?;
        let access_token = session.access_token.clone();

        // Persist rotated refresh token if Pixiv issued a new one.
        if session.refresh_token != refresh_token {
            let _ = self.store_secret(KEY_REFRESH_TOKEN, &session.refresh_token).await;
        }

        *self.session.write().await = Some(session);
        Ok(access_token)
    }

    /// Returns the authenticated user's ID (refreshing the session if necessary).
    pub async fn current_user_id(&self) -> AppResult<u64> {
        let _ = self.get_valid_access_token().await?;
        let guard = self.session.read().await;
        guard
            .as_ref()
            .map(|s| s.user_id)
            .ok_or_else(|| AppError::AuthRequired("Session not initialized".into()))
    }

    async fn exchange_refresh_token(&self, refresh_token: &str) -> AppResult<OAuthSession> {
        let (client_time, client_hash) = compute_client_auth_headers();
        debug!("Refreshing Pixiv OAuth access token");

        let form = [
            ("client_id", PIXIV_CLIENT_ID),
            ("client_secret", PIXIV_CLIENT_SECRET),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("include_policy", "true"),
        ];

        let resp = self
            .client
            .post(OAUTH_TOKEN_URL)
            .header("User-Agent", APP_API_USER_AGENT)
            .header("App-OS", "android")
            .header("App-OS-Version", "11")
            .header("App-Version", "5.0.234")
            .header("X-Client-Time", client_time)
            .header("X-Client-Hash", client_hash)
            .form(&form)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::AuthFailed(format!(
                "OAuth token exchange failed ({status}): {body}"
            )));
        }

        let raw: RawOAuthResponse = resp.json().await?;
        let user_id = raw
            .user
            .id
            .parse::<u64>()
            .map_err(|_| AppError::AuthFailed("Invalid user id in OAuth response".into()))?;

        Ok(OAuthSession {
            access_token: raw.access_token,
            refresh_token: raw.refresh_token,
            expires_at: Instant::now() + Duration::from_secs(raw.expires_in),
            user_id,
            user_name: raw.user.name,
        })
    }

    async fn store_secret(&self, key: &str, value: &str) -> AppResult<()> {
        match set_secret(key, value) {
            Ok(()) => Ok(()),
            Err(keyring_err) => {
                let path = self.fallback_path.read().await.clone();
                if let Some(p) = path {
                    warn!("Keyring unavailable ({}), using fallback credential file", keyring_err);
                    return write_fallback_secret(&p, key, Some(value));
                }
                Err(keyring_err)
            }
        }
    }

    async fn read_secret(&self, key: &str) -> AppResult<Option<String>> {
        match get_secret(key) {
            Ok(Some(v)) => Ok(Some(v)),
            Ok(None) => {
                let path = self.fallback_path.read().await.clone();
                if let Some(p) = path {
                    return read_fallback_secret(&p, key);
                }
                Ok(None)
            }
            Err(keyring_err) => {
                let path = self.fallback_path.read().await.clone();
                if let Some(p) = path {
                    warn!("Keyring unavailable ({}), reading fallback credential file", keyring_err);
                    return read_fallback_secret(&p, key);
                }
                Err(keyring_err)
            }
        }
    }

    async fn remove_secret(&self, key: &str) -> AppResult<()> {
        let kr_res = delete_secret(key);
        let path = self.fallback_path.read().await.clone();
        if let Some(p) = path {
            let _ = write_fallback_secret(&p, key, None);
        }
        if let Err(e) = kr_res {
            if self.fallback_path.read().await.is_none() {
                return Err(e);
            }
        }
        Ok(())
    }
}

fn read_fallback_map(path: &PathBuf) -> std::collections::HashMap<String, String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn read_fallback_secret(path: &PathBuf, key: &str) -> AppResult<Option<String>> {
    let map = read_fallback_map(path);
    Ok(map.get(key).filter(|v| !v.is_empty()).cloned())
}

fn write_fallback_secret(path: &PathBuf, key: &str, value: Option<&str>) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut map = read_fallback_map(path);
    match value {
        Some(v) => {
            map.insert(key.to_owned(), v.to_owned());
        }
        None => {
            map.remove(key);
        }
    }
    let json = serde_json::to_string(&map)
        .map_err(|e| AppError::Keyring(format!("Failed to serialize fallback credentials: {e}")))?;
    std::fs::write(path, json)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Extracts the OAuth `code` from either a `pixiv://account/login?code=...` URL or a raw code string.
pub fn extract_pkce_code(input: &str) -> AppResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::AuthFailed("Authorization code is empty".into()));
    }
    if trimmed.contains("://") {
        let parsed =
            Url::parse(trimmed).map_err(|e| AppError::AuthFailed(format!("Invalid URL: {e}")))?;
        if let Some((_, code)) = parsed.query_pairs().find(|(k, _)| k == "code") {
            let c = code.into_owned();
            if !c.is_empty() {
                return Ok(c);
            }
        }
        return Err(AppError::AuthFailed(
            "URL does not contain a 'code' query parameter".into(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Computes Pixiv's `X-Client-Time` (ISO-8601) and `X-Client-Hash` (`md5(time + hash_secret)`).
pub fn compute_client_auth_headers() -> (String, String) {
    let now = Utc::now().format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    let mut hasher = Md5::new();
    hasher.update(now.as_bytes());
    hasher.update(PIXIV_HASH_SECRET.as_bytes());
    let digest = hasher.finalize();
    let hash_hex = format!("{digest:x}");
    (now, hash_hex)
}

fn set_secret(key: &str, value: &str) -> AppResult<()> {
    let entry = Entry::new(KEYRING_SERVICE, key).map_err(|e| AppError::Keyring(e.to_string()))?;
    entry
        .set_password(value)
        .map_err(|e| AppError::Keyring(e.to_string()))
}

fn get_secret(key: &str) -> AppResult<Option<String>> {
    let entry = Entry::new(KEYRING_SERVICE, key).map_err(|e| AppError::Keyring(e.to_string()))?;
    match entry.get_password() {
        Ok(val) if !val.is_empty() => Ok(Some(val)),
        Ok(_) | Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::Keyring(e.to_string())),
    }
}

fn delete_secret(key: &str) -> AppResult<()> {
    let entry = Entry::new(KEYRING_SERVICE, key).map_err(|e| AppError::Keyring(e.to_string()))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::Keyring(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_auth_headers_are_well_formed() {
        let (time, hash) = compute_client_auth_headers();
        assert!(time.ends_with("+00:00"));
        assert_eq!(hash.len(), 32);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn extracts_pkce_code_from_redirect_url_or_raw() {
        assert_eq!(
            extract_pkce_code("pixiv://account/login?code=abc123XYZ&via=login").unwrap(),
            "abc123XYZ"
        );
        assert_eq!(extract_pkce_code("  raw_code_456  ").unwrap(), "raw_code_456");
        assert!(extract_pkce_code("pixiv://account/login?via=login").is_err());
        assert!(extract_pkce_code("   ").is_err());
    }
}
