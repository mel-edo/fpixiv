import { createEffect, createSignal } from "solid-js";
import type { PageUrls } from "../stores/types";
import { type SizeTier, buildPximgUrl } from "../utils/pximg";
import { BoundedSet } from "../utils/lruSet";

// Bounded cache of hi-res URLs already decoded in this session so page switches never re-blur.
const decodedHiResUrls = new BoundedSet<string>(400);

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
 * 1. If hi-res URL was already decoded, renders it immediately at 0ms with zero blur.
 * 2. Otherwise renders cached `medium` at 0ms, fetches `large` (or `original`),
 *    calls `await img.decode()`, and swaps in a single frame.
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

  const initialHiRes = targetSrc();
  const [displaySrc, setDisplaySrc] = createSignal(
    decodedHiResUrls.has(initialHiRes) ? initialHiRes : mediumSrc(),
  );
  const [upgraded, setUpgraded] = createSignal(
    decodedHiResUrls.has(initialHiRes),
  );

  createEffect(() => {
    const med = mediumSrc();
    const hiRes = targetSrc();

    if (!hiRes || hiRes === med || decodedHiResUrls.has(hiRes)) {
      if (hiRes) decodedHiResUrls.add(hiRes);
      setDisplaySrc(hiRes || med);
      setUpgraded(true);
      return;
    }

    setDisplaySrc(med);
    setUpgraded(false);

    let cancelled = false;
    const loader = new Image();
    loader.src = hiRes;

    const commitSwap = () => {
      if (cancelled) return;
      decodedHiResUrls.add(hiRes);
      setDisplaySrc(hiRes);
      setUpgraded(true);

      // As soon as Large finishes decoding, warm Original in the background so 'O' is instant
      if (props.targetTier === "large" && props.urls.original) {
        const origUrl = buildPximgUrl(
          props.illustId,
          props.page,
          "original",
          props.urls.original,
        );
        if (origUrl !== hiRes && !decodedHiResUrls.has(origUrl)) {
          const origLoader = new Image();
          origLoader.src = origUrl;
          origLoader.onload = () => {
            if (typeof origLoader.decode === "function") {
              origLoader
                .decode()
                .then(() => decodedHiResUrls.add(origUrl))
                .catch(() => {});
            } else {
              decodedHiResUrls.add(origUrl);
            }
          };
        }
      }
    };

    if (loader.complete && loader.naturalWidth > 0) {
      if (typeof loader.decode === "function") {
        loader.decode().then(commitSwap).catch(commitSwap);
      } else {
        commitSwap();
      }
    } else {
      loader.onload = () => {
        if (cancelled) return;
        if (typeof loader.decode === "function") {
          loader.decode().then(commitSwap).catch(commitSwap);
        } else {
          commitSwap();
        }
      };
    }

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
