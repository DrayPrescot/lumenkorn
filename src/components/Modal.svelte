<script lang="ts">
  // Gemeinsamer Rahmen für modale Dialoge: fängt Tastatureingaben ab (mit
  // Ausnahme von F11 fürs Vollbild), schließt bei Escape und Klick auf den
  // Hintergrund (sofern nicht beschäftigt) und setzt `role="dialog"` sowie
  // `aria-modal="true"` einheitlich.
  import type { Snippet } from "svelte";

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

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "F11") return; // Vollbild bleibt auch bei offenem Dialog erreichbar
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
