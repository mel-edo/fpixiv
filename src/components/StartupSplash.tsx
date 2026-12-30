import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";

interface StartupSplashProps {
  ready: boolean;
  progress?: number; // 0..1
  isLoggedIn?: boolean;
}

export function StartupSplash(props: StartupSplashProps) {
  const [stage, setStage] = createSignal<"welcome" | "fpx" | "expanded">(
    "welcome",
  );
  const [minElapsed, setMinElapsed] = createSignal(false);
  const [maxElapsed, setMaxElapsed] = createSignal(false);
  const [barPercent, setBarPercent] = createSignal(8);
  const [fadingOut, setFadingOut] = createSignal(false);
  const [visible, setVisible] = createSignal(true);

  onMount(() => {
    // Stage 1: "Welcome back" masks initial auth + API + image preload
    const tFpx = setTimeout(() => setStage("fpx"), 520);
    // Stage 2 -> 3: Hold f(px) briefly, then morph into f(ast) pixiv
    const tExpand = setTimeout(() => setStage("expanded"), 920);
    const tMin = setTimeout(() => setMinElapsed(true), 1550);
    const tMax = setTimeout(() => setMaxElapsed(true), 3800);

    const interval = setInterval(() => {
      if (fadingOut()) return;
      const target = props.ready
        ? 100
        : Math.max(20, Math.min(96, Math.round((props.progress ?? 0.2) * 100)));
      setBarPercent((cur) => {
        if (cur >= target) return cur;
        const step = Math.max(1, Math.ceil((target - cur) * 0.25));
        return Math.min(100, cur + step);
      });
    }, 45);

    onCleanup(() => {
      clearTimeout(tFpx);
      clearTimeout(tExpand);
      clearTimeout(tMin);
      clearTimeout(tMax);
      clearInterval(interval);
    });
  });

  createEffect(() => {
    if (!visible() || fadingOut()) return;
    if ((minElapsed() && props.ready) || maxElapsed()) {
      setBarPercent(100);
      const tFade = setTimeout(() => setFadingOut(true), 160);
      const tHide = setTimeout(() => setVisible(false), 380);
      onCleanup(() => {
        clearTimeout(tFade);
        clearTimeout(tHide);
      });
    }
  });

  return (
    <Show when={visible()}>
      <div
        class="fixed inset-0 z-50 flex flex-col items-center justify-center bg-neutral-950 transition-opacity duration-220 ease-out"
        classList={{
          "opacity-0 pointer-events-none": fadingOut(),
          "opacity-100": !fadingOut(),
        }}
      >
        <div class="relative flex flex-col items-center justify-center gap-4 min-h-[4.5rem]">
          {/* Stage 1: Welcome / Welcome back */}
          <div
            class="absolute inset-x-0 top-0 flex justify-center text-xl font-medium tracking-wide text-neutral-200 select-none transition-all duration-300 ease-out"
            classList={{
              "opacity-100 translate-y-0": stage() === "welcome",
              "opacity-0 -translate-y-1 pointer-events-none":
                stage() !== "welcome",
            }}
          >
            {props.isLoggedIn ? "Welcome back" : "Welcome"}
          </div>

          {/* Stage 2 -> 3: f(px) morphing into f(ast) pixiv + progress bar */}
          <div
            class="flex flex-col items-center gap-4 transition-all duration-300 ease-out"
            classList={{
              "opacity-0 translate-y-1 pointer-events-none":
                stage() === "welcome",
              "opacity-100 translate-y-0": stage() !== "welcome",
            }}
          >
            <div class="flex items-baseline text-3xl font-bold tracking-tight text-white select-none">
              <span>f</span>
              <span class="text-sky-400">(</span>
              <span
                class="inline-block overflow-hidden align-bottom transition-all duration-450 ease-out text-sky-400"
                style={{
                  "max-width": stage() === "expanded" ? "3.2rem" : "2.1rem",
                }}
              >
                {stage() === "expanded" ? "ast" : "px"}
              </span>
              <span class="text-sky-400">)</span>
              <span
                class="inline-block overflow-hidden align-bottom transition-all duration-450 ease-out whitespace-nowrap"
                style={{
                  "max-width": stage() === "expanded" ? "6rem" : "0px",
                  opacity: stage() === "expanded" ? "1" : "0",
                  "margin-left": stage() === "expanded" ? "0.45rem" : "0px",
                }}
              >
                pixiv
              </span>
            </div>

            <div class="h-0.5 w-44 overflow-hidden rounded-full bg-neutral-800">
              <div
                class="h-full rounded-full bg-sky-400 transition-[width] duration-100 ease-linear"
                style={{ width: `${barPercent()}%` }}
              />
            </div>
          </div>
        </div>
      </div>
    </Show>
  );
}
