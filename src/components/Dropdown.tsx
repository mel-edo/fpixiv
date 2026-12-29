import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";

export interface DropdownOption<T extends string> {
  value: T;
  label: string;
}

interface DropdownProps<T extends string> {
  value: T;
  options: DropdownOption<T>[];
  onChange: (value: T) => void;
  title?: string;
}

export function Dropdown<T extends string>(props: DropdownProps<T>) {
  const [open, setOpen] = createSignal(false);
  let rootRef: HTMLDivElement | undefined;

  const currentLabel = () =>
    props.options.find((o) => o.value === props.value)?.label ?? props.value;

  createEffect(() => {
    if (!open()) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef && !rootRef.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    });
  });

  return (
    <div ref={rootRef} class="relative inline-block">
      <button
        type="button"
        title={props.title}
        onClick={() => setOpen((o) => !o)}
        class="inline-flex items-center gap-2 rounded-lg border border-neutral-800 bg-neutral-900 px-3 py-1.5 text-xs font-medium text-neutral-200 hover:bg-neutral-800 focus:border-sky-500 focus:outline-none transition-colors"
      >
        <span>{currentLabel()}</span>
        <span class="text-[10px] text-neutral-400">▾</span>
      </button>

      <Show when={open()}>
        <div class="absolute left-0 top-full z-50 mt-1 min-w-[8rem] overflow-hidden rounded-lg border border-neutral-800 bg-neutral-900 py-1 shadow-2xl">
          <For each={props.options}>
            {(opt) => (
              <button
                type="button"
                onClick={() => {
                  props.onChange(opt.value);
                  setOpen(false);
                }}
                class="flex w-full items-center justify-between px-3 py-1.5 text-left text-xs transition-colors"
                classList={{
                  "bg-sky-500/20 text-sky-300 font-medium":
                    opt.value === props.value,
                  "text-neutral-200 hover:bg-neutral-800":
                    opt.value !== props.value,
                }}
              >
                <span>{opt.label}</span>
                <Show when={opt.value === props.value}>
                  <span class="text-[10px]">✓</span>
                </Show>
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
