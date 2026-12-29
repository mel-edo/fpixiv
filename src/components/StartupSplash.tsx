import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";

interface StartupSplashProps {
  ready: boolean;
}

export function StartupSplash(props: StartupSplashProps) {
  const [expanded, setExpanded] = createSignal(false);
  const [minElapsed, setMinElapsed] = createSignal(false);
  const [maxElapsed, setMaxElapsed] = createSignal(false);
  const [progress, setProgress] = createSignal(8);
  const [fadingOut, setFadingOut] = createSignal(false);
  const [visible, setVisible] = createSignal(true);

  onMount(() => {
    // Hold f(px) briefly so it's clearly readable before morphing into f(ast) pixiv
    const tBarStart = setTimeout(() => setProgress(45), 60);
    const tExpand = setTimeout(() => {
      setExpanded(true);
      setProgress(78);
    }, 360);
    const tMin = setTimeout(() => setMinElapsed(true), 1050);
    const tMax = setTimeout(() => setMaxElapsed(true), 3200);

    onCleanup(() => {
      clearTimeout(tBarStart);
      clearTimeout(tExpand);
      clearTimeout(tMin);
      clearTimeout(tMax);
    });
  });

  createEffect(() => {
    if (!visible() || fadingOut()) return;
    if ((minElapsed() && props.ready) || maxElapsed()) {
      setProgress(100);
      const tFade = setTimeout(() => setFadingOut(true), 180);
      const tHide = setTimeout(() => setVisible(false), 420);
      onCleanup(() => {
        clearTimeout(tFade);
        clearTimeout(tHide);
      });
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
              class="inline-block overflow-hidden align-bottom transition-all duration-450 ease-out text-sky-400"
              style={{
                "max-width": expanded() ? "3.2rem" : "2.1rem",
              }}
            >
              {expanded() ? "ast" : "px"}
            </span>
            <span class="text-sky-400">)</span>
            <span
              class="inline-block overflow-hidden align-bottom transition-all duration-450 ease-out whitespace-nowrap"
              style={{
                "max-width": expanded() ? "6rem" : "0px",
                opacity: expanded() ? "1" : "0",
                "margin-left": expanded() ? "0.45rem" : "0px",
              }}
            >
              pixiv
            </span>
          </div>

          <div class="h-0.5 w-44 overflow-hidden rounded-full bg-neutral-800">
            <div
              class="h-full rounded-full bg-sky-400 transition-[width] duration-350 ease-out"
              style={{ width: `${progress()}%` }}
            />
          </div>
        </div>
      </div>
    </Show>
  );
}
