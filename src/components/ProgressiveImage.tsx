import { createEffect, createSignal } from "solid-js";
import type { PageUrls } from "../stores/types";
import { type SizeTier, buildPximgUrl } from "../utils/pximg";

interface ProgressiveImageProps {
  illustId: number;
  page: number;
  urls: PageUrls;
  targetTier: "large" | "original";
  alt: string;
  class?: string;
  style?: Record<string, string>;
}

/**
 * Progressive "blur-up" / instant-swap image:
 * 1. Immediately renders the already-cached `medium` thumbnail at 0ms.
 * 2. Simultaneously fetches `large` (or `original`) and calls `await img.decode()`
 *    off the render path before swapping `src` in a single frame.
 */
export function ProgressiveImage(props: ProgressiveImageProps) {
  const mediumSrc = () =>
    buildPximgUrl(
      props.illustId,
      props.page,
      "medium",
      props.urls.medium || props.urls.square_medium,
    );

  const targetSrc = () => {
    const tier: SizeTier = props.targetTier;
    const raw =
      tier === "original"
        ? props.urls.original || props.urls.large
        : props.urls.large || props.urls.medium;
    return buildPximgUrl(props.illustId, props.page, tier, raw);
  };

  const [displaySrc, setDisplaySrc] = createSignal(mediumSrc());
  const [upgraded, setUpgraded] = createSignal(false);

  createEffect(() => {
    const med = mediumSrc();
    const hiRes = targetSrc();
    setDisplaySrc(med);
    setUpgraded(false);

    if (!hiRes || hiRes === med) {
      setUpgraded(true);
      return;
    }

    let cancelled = false;
    const loader = new Image();
    loader.src = hiRes;

    const commitSwap = () => {
      if (cancelled) return;
      setDisplaySrc(hiRes);
      setUpgraded(true);
    };

    loader.onload = () => {
      if (cancelled) return;
      if (typeof loader.decode === "function") {
        loader.decode().then(commitSwap).catch(commitSwap);
      } else {
        commitSwap();
      }
    };

    return () => {
      cancelled = true;
    };
  });

  return (
    <img
      src={displaySrc()}
      alt={props.alt}
      draggable={false}
      class={`${props.class ?? ""} transition-[filter] duration-200 ease-out ${upgraded() ? "blur-0" : "blur-[2px]"}`}
      style={props.style}
      data-upgraded={upgraded() ? "true" : "false"}
    />
  );
}
