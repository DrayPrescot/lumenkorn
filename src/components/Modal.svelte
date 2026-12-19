<script lang="ts">
  // Gemeinsamer Rahmen für modale Dialoge: fängt Tastatureingaben ab (mit
  // Ausnahme von F11 fürs Vollbild), hält den Tastaturfokus im Dialog, stellt
  // ihn beim Schließen wieder her, schließt bei Escape und Klick auf den
  // Hintergrund (sofern nicht beschäftigt) und setzt `role="dialog"` sowie
  // `aria-modal="true"` einheitlich.
  import { onMount, type Snippet } from "svelte";

  let {
    onclose,
    busy = false,
    width = "460px",
    label,
    zIndex = 60,
    onkey,
    children,
  }: {
    onclose: () => void;
    busy?: boolean;
    width?: string;
    label?: string;
    zIndex?: number;
    onkey?: (e: KeyboardEvent) => void;
    children: Snippet;
  } = $props();

  let dialogEl: HTMLDivElement | undefined;
  // Schon beim Erzeugen merken, nicht erst in onMount: Bis dahin kann ein
  // Element im Dialog (autofocus) den Fokus genommen haben
  const prevFocus: HTMLElement | null = document.activeElement instanceof HTMLElement ? document.activeElement : null;

  const FOCUSABLE =
    'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

  function focusables(): HTMLElement[] {
    if (!dialogEl) return [];
    return [...dialogEl.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
      (el) => el.offsetParent !== null || el === document.activeElement,
    );
  }

  onMount(() => {
    if (!dialogEl?.contains(document.activeElement)) {
      const list = focusables();
      (list[0] ?? dialogEl)?.focus();
    }
    return () => {
      if (prevFocus?.isConnected) prevFocus.focus();
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "F11") return; // Vollbild bleibt auch bei offenem Dialog erreichbar
    if (e.key === "Tab" && dialogEl) {
      const list = focusables();
      if (list.length === 0) {
        e.preventDefault();
        dialogEl.focus();
      } else {
        const first = list[0];
        const last = list[list.length - 1];
        const active = document.activeElement;
        if (e.shiftKey && (active === first || !dialogEl.contains(active))) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (active === last || !dialogEl.contains(active))) {
          e.preventDefault();
          first.focus();
        }
      }
      e.stopPropagation();
      return;
    }
    e.stopPropagation();
    if (e.key === "Escape" && !busy) {
      onclose();
      return;
    }
    onkey?.(e);
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="backdrop" style:z-index={zIndex} role="presentation" onclick={() => !busy && onclose()}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
  <div
    bind:this={dialogEl}
    class="modal"
    style:--modal-w={width}
    role="dialog"
    aria-modal="true"
    aria-label={label}
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    {@render children()}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.5);
    padding: 16px;
  }
  .modal {
    width: min(var(--modal-w, 460px), 100%);
    max-height: calc(100vh - 32px);
    overflow: auto;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    padding: 18px;
  }
</style>
