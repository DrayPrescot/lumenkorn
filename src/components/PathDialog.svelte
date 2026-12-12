<script lang="ts">
  import Modal from "./Modal.svelte";
  import { t } from "../lib/i18n";

  let {
    title,
    hint,
    onsubmit,
    oncancel,
  }: { title: string; hint: string; onsubmit: (path: string) => void; oncancel: () => void } = $props();

  let value = $state("");
</script>

<Modal onclose={oncancel} label={title}>
  <form
    class="form"
    onsubmit={(e) => {
      e.preventDefault();
      if (value.trim()) onsubmit(value.trim());
    }}
  >
    <h3>{title}</h3>
    <!-- svelte-ignore a11y_autofocus -->
    <input type="text" bind:value placeholder={t("/pfad/zum/ordner")} autofocus spellcheck="false" />
    <p>{hint}</p>
    <div class="actions">
      <button type="button" class="btn quiet" onclick={oncancel}>{t("Abbrechen")}</button>
      <button type="submit" class="btn primary" disabled={!value.trim()}>{t("Hinzufügen")}</button>
    </div>
  </form>
</Modal>

<style>
  .form {
    display: grid;
    gap: 10px;
  }
  h3 {
    margin: 0;
    font-size: var(--step-1);
    font-weight: 600;
  }
  input {
    width: 100%;
    padding: 8px 10px;
  }
  p {
    margin: 0;
    color: var(--muted);
    font-size: var(--step--1);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }
</style>
