<script>
  /**
   * One app of Installed, the way ewe Files shows Applications: the app's
   * icon, its name under it and one quiet line (where it came from, or what
   * is happening to it). A click starts the app. ⋯ (on hover or keyboard
   * focus) and a right-click open the same menu: Open, then Remove — or
   * Hide for an app eep only found, or neither for one that comes with ewe.
   * Remove and Hide take two presses, as everywhere in Installed: the first
   * arms the item (4 s) and keeps the menu open, the second does it.
   */
  import { onDestroy } from "svelte";
  import { ContextMenu } from "bits-ui";
  import * as Menu from "./ui/dropdown-menu/index.js";
  import Icon from "./ui/Icon.svelte";
  import AppIcon from "./AppIcon.svelte";

  export let name = "";
  export let icon = "";
  /** the quiet line under the name */
  export let line = "";
  /** the quiet line in the accent text colour (an update waits) */
  export let lit = false;
  /** what is happening to it ("Removing…"): a spinner and this instead of the line */
  export let busy = "";
  /** removing or hiding: no opening, no menu */
  export let locked = false;
  export let title = "";
  /** "Remove" | "Hide" | "" (it comes with ewe: nothing to take away) */
  export let removal = "";
  /** false: nothing to start from here (a command-line tool) — the click says so */
  export let canOpen = true;
  /** → a promise: the tile says "Opening…" until it settles */
  export let open = async () => {};
  export let remove = () => {};

  let starting = false;
  async function start() {
    if (starting || locked) return;
    starting = true;
    try {
      await open();
    } finally {
      starting = false;
    }
  }

  let armed = false;
  let timer;
  function disarm() {
    armed = false;
    clearTimeout(timer);
  }
  function pick(e) {
    if (!armed) {
      // the menu stays open on the armed item: the second press does it
      e.preventDefault();
      armed = true;
      clearTimeout(timer);
      timer = setTimeout(() => (armed = false), 4000);
      return;
    }
    disarm();
    remove();
  }
  onDestroy(() => clearTimeout(timer));

  let moreOpen = false;
  $: removeIcon = removal === "Hide" ? "eyeOff" : "trash";
</script>

{#snippet items()}
  {#if canOpen}
    <Menu.Item onSelect={start}><Icon name="app" /><span class="ewe-menu__label">Open</span></Menu.Item>
  {/if}
  {#if removal}
    {#if canOpen}<Menu.Separator />{/if}
    <Menu.Item variant={removal === "Remove" ? "destructive" : "default"} class={armed ? "is-hover" : ""} onSelect={pick}>
      <Icon name={removeIcon} /><span class="ewe-menu__label">{armed ? `${removal} ${name}` : removal}</span>
    </Menu.Item>
  {/if}
{/snippet}

<ContextMenu.Root onOpenChange={(o) => !o && disarm()}>
  <ContextMenu.Trigger
    class="app-tile"
    disabled={locked || (!canOpen && !removal)}
    role="listitem"
    {title}
    aria-busy={busy ? "true" : undefined}
  >
    <button type="button" class="app-tile__open" disabled={locked} on:click={start}>
      <AppIcon {name} src={icon} size="xl" />
      <span class="app-tile__name">{name}</span>
      {#if busy || starting}
        <span class="app-tile__line"><span class="ewe-spinner ewe-spinner--sm" aria-hidden="true"></span>{busy || "Opening…"}</span>
      {:else if line}
        <span class="app-tile__line" class:is-lit={lit}>{line}</span>
      {/if}
    </button>
    {#if removal && !locked}
      <span class="app-tile__more" class:is-open={moreOpen}>
        <Menu.Root bind:open={moreOpen} onOpenChange={(o) => !o && disarm()}>
          <Menu.Trigger class="ewe-iconbtn ewe-iconbtn--ghost ewe-iconbtn--sm" aria-label="More for {name}">
            <Icon name="more" />
          </Menu.Trigger>
          <Menu.Content align="end">{@render items()}</Menu.Content>
        </Menu.Root>
      </span>
    {/if}
  </ContextMenu.Trigger>
  <ContextMenu.Portal>
    <ContextMenu.Content class="ewe-menu">{@render items()}</ContextMenu.Content>
  </ContextMenu.Portal>
</ContextMenu.Root>
