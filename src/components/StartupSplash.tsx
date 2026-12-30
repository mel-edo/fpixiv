import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { FpxBrandLoader } from "./FpxLoader";

interface StartupSplashProps {
  ready: boolean;
  progress?: number; // 0..1
  isLoggedIn?: boolean;
}

export function StartupSplash(props: StartupSplashProps) {
  const [stage, setStage] = createSignal<"welcome" | "fpx" | "expanded">(
    "welcome",
  );
  const [animDone, setAnimDone] = createSignal(false);
  const [maxElapsed, setMaxElapsed] = createSignal(false);
  const [barPercent, setBarPercent] = createSignal(8);
  const [fadingOut, setFadingOut] = createSignal(false);
  const [visible, setVisible] = createSignal(true);

  onMount(() => {
    const tFpx = setTimeout(() => setStage("fpx"), 580);
    const tExpand = setTimeout(() => setStage("expanded"), 920);
    const tDone = setTimeout(() => setAnimDone(true), 1450);
    const tMax = setTimeout(() => setMaxElapsed(true), 3800);

    const interval = setInterval(() => {
      if (fadingOut()) return;
      const target =
        animDone() && props.ready
          ? 100
          : Math.max(20, Math.min(96, Math.round((props.progress ?? 0.35) * 100)));
      setBarPercent((cur) => {
        if (cur >= target) return cur;
        const step = Math.max(1, Math.ceil((target - cur) * 0.28));
        return Math.min(100, cur + step);
      });
    }, 45);

    onCleanup(() => {
      clearTimeout(tFpx);
      clearTimeout(tExpand);
      clearTimeout(tDone);
      clearTimeout(tMax);
      clearInterval(interval);
    });
  });

  createEffect(() => {
    if (!visible() || fadingOut()) return;
    if ((animDone() && props.ready) || maxElapsed()) {
      setBarPercent(100);
      const tFade = setTimeout(() => setFadingOut(true), 120);
      const tHide = setTimeout(() => setVisible(false), 320);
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
            class="transition-all duration-300 ease-out"
            classList={{
              "opacity-0 translate-y-1 pointer-events-none":
                stage() === "welcome",
              "opacity-100 translate-y-0": stage() !== "welcome",
            }}
          >
            <FpxBrandLoader
              expanded={stage() === "expanded"}
              progressPercent={barPercent()}
            />
          </div>
        </div>
      </div>
    </Show>
  );
}
