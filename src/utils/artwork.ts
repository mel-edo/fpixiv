import type { Artwork } from "../stores/types";

export function getR18Label(artwork: Artwork): "R-18G" | "R-18" | null {
  for (const tag of artwork.tags) {
    const lower = tag.name.toLowerCase();
    if (lower === "r-18g") return "R-18G";
    if (lower === "r-18") return "R-18";
  }
  return null;
}
