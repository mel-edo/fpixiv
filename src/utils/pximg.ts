export type SizeTier = "square_medium" | "medium" | "large" | "original";

/**
 * Builds a `pximg://` custom protocol URL for the Tauri backend proxy.
 * Format: `pximg://asset/<tier>/<illust_id>_p<page>.<ext>?url=<encoded_url>`
 */
export function buildPximgUrl(
  illustId: number,
  page: number,
  tier: SizeTier,
  upstreamUrl: string,
): string {
  const extMatch = upstreamUrl.split("?")[0].match(/\.([a-zA-Z0-9]+)$/);
  const ext = extMatch ? extMatch[1].toLowerCase() : "jpg";
  const encoded = encodeURIComponent(upstreamUrl);
  return `pximg://asset/${tier}/${illustId}_p${page}.${ext}?url=${encoded}`;
}
