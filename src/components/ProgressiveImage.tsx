import { createEffect, createSignal, onCleanup } from "solid-js";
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
  holdPrevMs?: number;
  onLoadingChange?: (loading: boolean) => void;
}

/**
 * Progressive "blur-up" / instant-swap image:
 * 1. If hi-res URL was already decoded, renders it immediately at 0ms with zero blur.
 * 2. Otherwise starts loading & decoding hi-res immediately while holding the previous
 *    image for up to `holdPrevMs` (default 150ms). If hi-res finishes in time, swaps
 *    straight to sharp hi-res; otherwise shows blurred `medium` until `decode()` finishes.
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
  const [imgLoaded, setImgLoaded] = createSignal(
    decodedHiResUrls.has(initialHiRes),
  );
  let hasShownAny = false;
  let lastIllustId = props.illustId;
  let lastPage = props.page;

  createEffect(() => {
    const sameIllust = props.illustId === lastIllustId;
    const samePage = sameIllust && props.page === lastPage;
    lastIllustId = props.illustId;
    lastPage = props.page;

    if (!sameIllust) {
      hasShownAny = false;
      setImgLoaded(decodedHiResUrls.has(targetSrc()));
    }
    const med = mediumSrc();
    const hiRes = targetSrc();
    const startedAt = performance.now();
    const holdMs = props.holdPrevMs ?? 150;

    if (!hiRes || hiRes === med || decodedHiResUrls.has(hiRes)) {
      if (hiRes) {
        decodedHiResUrls.add(hiRes);
        console.debug("[perf] time-to-sharp", {
          illustId: props.illustId,
          page: props.page,
          tier: props.targetTier,
          ms: 0,
          cached: true,
        });
      }
      hasShownAny = true;
      setDisplaySrc(hiRes || med);
      setUpgraded(true);
      props.onLoadingChange?.(false);
      return;
    }

    let cancelled = false;
    let holdTimer: ReturnType<typeof setTimeout> | undefined;
    props.onLoadingChange?.(true);

    if (!hasShownAny) {
      hasShownAny = true;
      setDisplaySrc(med);
      setUpgraded(false);
    } else if (!samePage) {
      // Keep the old page visible for up to 150ms before falling back to blurred medium.
      holdTimer = setTimeout(() => {
        if (cancelled) return;
        setDisplaySrc(med);
        setUpgraded(false);
      }, holdMs);
    }

    const loader = new Image();
    loader.src = hiRes;

    const commitSwap = () => {
      if (cancelled) return;
      if (holdTimer !== undefined) {
        clearTimeout(holdTimer);
        holdTimer = undefined;
      }
      decodedHiResUrls.add(hiRes);
      setDisplaySrc(hiRes);
      setUpgraded(true);
      setImgLoaded(true);
      props.onLoadingChange?.(false);
      console.debug("[perf] time-to-sharp", {
        illustId: props.illustId,
        page: props.page,
        tier: props.targetTier,
        ms: Math.round(performance.now() - startedAt),
        cached: false,
      });
    };

    const handleError = () => {
      if (cancelled) return;
      if (holdTimer !== undefined) {
        clearTimeout(holdTimer);
        holdTimer = undefined;
      }
      props.onLoadingChange?.(false);
      if (!samePage && props.targetTier === "original" && props.urls.large) {
        const largeFallback = buildPximgUrl(
          props.illustId,
          props.page,
          "large",
          props.urls.large,
        );
        if (largeFallback && largeFallback !== hiRes) {
          setDisplaySrc(largeFallback);
          setUpgraded(true);
          setImgLoaded(true);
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
      loader.onerror = handleError;
    }

    onCleanup(() => {
      cancelled = true;
      loader.onload = null;
      loader.onerror = null;
      if (holdTimer !== undefined) {
        clearTimeout(holdTimer);
      }
    });
  });

  return (
    <img
      src={displaySrc()}
      alt={props.alt}
      draggable={false}
      onLoad={() => setImgLoaded(true)}
      class={`${props.class ?? ""} transition-[filter,opacity] duration-100 ease-out ${upgraded() ? "blur-0" : "blur-[2px]"} ${imgLoaded() ? "" : "bg-neutral-900/70"}`}
      style={props.style}
      data-upgraded={upgraded() ? "true" : "false"}
    />
  );
}
