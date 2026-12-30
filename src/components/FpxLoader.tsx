import { createSignal, onCleanup, onMount } from "solid-js";

interface FpxBrandLoaderProps {
  expanded: boolean;
  progressPercent: number;
}

export function FpxBrandLoader(props: FpxBrandLoaderProps) {
  return (
    <div class="flex flex-col items-center gap-4">
      <div class="flex items-baseline text-3xl font-bold tracking-tight text-white select-none">
        <span>f</span>
        <span class="text-sky-400">(</span>
        <span
          class="inline-block overflow-hidden align-bottom transition-all duration-450 ease-out text-sky-400"
          style={{
            "max-width": props.expanded ? "3.2rem" : "2.1rem",
          }}
        >
          {props.expanded ? "ast" : "px"}
        </span>
        <span class="text-sky-400">)</span>
        <span
          class="inline-block overflow-hidden align-bottom transition-all duration-450 ease-out whitespace-nowrap"
          style={{
            "max-width": props.expanded ? "6rem" : "0px",
            opacity: props.expanded ? "1" : "0",
            "margin-left": props.expanded ? "0.45rem" : "0px",
          }}
        >
          pixiv
        </span>
      </div>

      <div class="h-0.5 w-44 overflow-hidden rounded-full bg-neutral-800">
        <div
          class="h-full rounded-full bg-sky-400 transition-[width] duration-100 ease-linear"
          style={{ width: `${props.progressPercent}%` }}
        />
      </div>
    </div>
  );
}

/** Inline loader that animates f(px) -> f(ast) pixiv with a smooth progress bar. */
export function FeedLoader() {
  const [expanded, setExpanded] = createSignal(false);
  const [barPercent, setBarPercent] = createSignal(12);

  onMount(() => {
    const tExpand = setTimeout(() => setExpanded(true), 340);
    const interval = setInterval(() => {
      setBarPercent((cur) => {
        if (cur >= 92) return cur;
        const step = Math.max(1, Math.ceil((92 - cur) * 0.14));
        return Math.min(92, cur + step);
      });
    }, 45);

    onCleanup(() => {
      clearTimeout(tExpand);
      clearInterval(interval);
    });
  });

  return (
    <div class="flex flex-1 items-center justify-center">
      <FpxBrandLoader expanded={expanded()} progressPercent={barPercent()} />
    </div>
  );
}
