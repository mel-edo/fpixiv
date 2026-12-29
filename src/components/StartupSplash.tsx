import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";

interface StartupSplashProps {
  ready: boolean;
}

export function StartupSplash(props: StartupSplashProps) {
  const [expanded, setExpanded] = createSignal(false);
  const [minElapsed, setMinElapsed] = createSignal(false);
  const [maxElapsed, setMaxElapsed] = createSignal(false);
  const [fadingOut, setFadingOut] = createSignal(false);
  const [visible, setVisible] = createSignal(true);

  onMount(() => {
    const tExpand = setTimeout(() => setExpanded(true), 120);
    const tMin = setTimeout(() => setMinElapsed(true), 600);
    const tMax = setTimeout(() => setMaxElapsed(true), 2500);

    onCleanup(() => {
      clearTimeout(tExpand);
      clearTimeout(tMin);
      clearTimeout(tMax);
    });
  });

  createEffect(() => {
    if (!visible() || fadingOut()) return;
    if ((minElapsed() && props.ready) || maxElapsed()) {
      setFadingOut(true);
      const tHide = setTimeout(() => setVisible(false), 240);
      onCleanup(() => clearTimeout(tHide));
    }
  });

  return (
    <Show when={visible()}>
      <div
        class="fixed inset-0 z-50 flex flex-col items-center justify-center bg-neutral-950 transition-opacity duration-240 ease-out"
        classList={{
          "opacity-0 pointer-events-none": fadingOut(),
          "opacity-100": !fadingOut(),
        }}
      >
        <div class="flex flex-col items-center gap-4">
          <div class="flex items-baseline text-3xl font-bold tracking-tight text-white select-none">
            <span>f</span>
            <span class="text-sky-400">(</span>
            <span
              class="inline-block overflow-hidden align-bottom transition-all duration-350 ease-out text-sky-400"
              style={{
                "max-width": expanded() ? "3.2rem" : "1.8rem",
              }}
            >
              {expanded() ? "ast" : "px"}
            </span>
            <span class="text-sky-400">)</span>
            <span
              class="inline-block overflow-hidden align-bottom transition-all duration-350 ease-out whitespace-nowrap"
              style={{
                "max-width": expanded() ? "6rem" : "0px",
                opacity: expanded() ? "1" : "0",
                "margin-left": expanded() ? "0.45rem" : "0px",
              }}
            >
              pixiv
            </span>
          </div>

          <div class="h-0.5 w-40 overflow-hidden rounded-full bg-neutral-800">
            <div class="h-full w-1/2 rounded-full bg-gradient-to-r from-sky-500/40 via-sky-400 to-sky-500/40 animate-splash-bar" />
          </div>
        </div>
      </div>
    </Show>
  );
}
