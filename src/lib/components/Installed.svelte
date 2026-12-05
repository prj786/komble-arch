<script>
  // Installed is Applications (eep, RFC-010): every app on this computer is
  // a card there — eep's own and every one eep found (pacman's, AppImages,
  // Steam, the person's own launcher entries) — and the page shows them the
  // way ewe Files shows that folder, a grid of icons with the name under
  // each (eep.rs `eep_apps`). What Komble installed that has no card
  // (libraries, command-line tools) stays a compact list under the grid.
  // Without eep's answer the page keeps its lists (InstalledLists).
  //
  // Taking an app away keeps Komble's own ways: eep's own apps through eep;
  // an AppImage Komble installed by Komble; a package with pacman, except
  // ewe's own (it comes with ewe: nothing to remove); anything else eep only
  // found is hidden, not uninstalled (`eep remove sys-…`).
  import { onMount } from "svelte";
  import {
    installed,
    trackedPkgs,
    firstPartyPkgs,
    progress,
    route,
    toast,
    eepOn,
    eepApps,
    eepCards,
    eepInstalled,
    eepBusy,
    busyPkgs,
    setPkgBusy,
    updatesInfo
  } from "../stores";
  import { refreshInstalled, refreshPkgs, refreshEep, refreshCards, eepRun } from "../actions";
  import * as api from "../api";
  import { formatDate } from "../utils";
  import Page from "./ui/Page.svelte";
  import Group from "./ui/Group.svelte";
  import Icon from "./ui/Icon.svelte";
  import SearchField from "./ui/SearchField.svelte";
  import AppIcon from "./AppIcon.svelte";
  import AppNeeds from "./AppNeeds.svelte";
  import AppTile from "./AppTile.svelte";
  import InstalledLists from "./InstalledLists.svelte";

  // an app installed outside Komble (`eep` in a terminal, a card dropped in
  // Files, pacman) is here too: read eep again whenever the page opens, and
  // the cards whenever what Komble knows is installed changes
  onMount(() => refreshEep());
  $: $eepInstalled, $installed, $trackedPkgs, refreshCards();

  $: cards = $eepCards;
  $: grid = Array.isArray(cards) && ($eepOn || cards.length > 0);

  let query = "";

  // ── what each card is ──
  const KOMBLE_APPIMAGE = /^komble-(.+)\.desktop$/;
  const FROM = { appimage: "AppImage", steam: "Steam", flatpak: "Flatpak", toolbox: "JetBrains Toolbox", local: "Added by you", system: "System" };
  const SOURCE = { nix: "eep", appimage: "AppImage", arch: "Repository" };
  const EEP_DOING = { install: "Installing…", update: "Updating…", remove: "Removing…", hide: "Hiding…" };

  // a pacman package of ewe's own: one the `ewe` package depends on (eep.rs
  // `withEwe`), or one of the desktop's first-party apps
  $: ewePkgs = new Set($firstPartyPkgs.map((f) => f.pkg));
  $: tracked = new Map($trackedPkgs.map((d) => [d.package, d]));
  $: komble = new Map($installed.map((e) => [e.id, e]));

  /** card → what the tile shows and how it goes away */
  function describe(c, ewe, tracked, komble, eepApps, eepBusy, busyPkgs, removingAi, progress, updates) {
    const cli = c.kind === "cli" || c.kind === "tool";
    const base = { card: c, cli, line: "", lit: false, busy: "", locked: false, removal: "", remove: null, needs: null };
    if (c.source !== "system") {
      // eep's own app
      const key = `eep:${c.id}`;
      const known = eepApps.find((x) => x.id === key);
      const doing = eepBusy[key];
      return {
        ...base,
        line: known?.update ? "Update available" : cli ? "Command line" : !c.present ? "Waiting…" : SOURCE[c.source] || "eep",
        lit: !!known?.update,
        busy: doing ? EEP_DOING[doing] || "Working…" : "",
        locked: doing === "remove",
        removal: "Remove",
        remove: () => eepRun("remove", [{ eep: c.id, name: c.name }])
      };
    }
    const ai = c.from === "appimage" && KOMBLE_APPIMAGE.exec(c.entry)?.[1];
    if (ai && komble.has(ai)) {
      // an AppImage Komble installed: Komble removes it
      const p = progress[ai];
      const removing = removingAi.has(ai);
      return {
        ...base,
        line: updates.some((u) => u.id === ai) ? "Update available" : "AppImage",
        lit: updates.some((u) => u.id === ai),
        busy: removing ? "Removing…" : p ? "Updating…" : "",
        locked: removing,
        removal: "Remove",
        remove: () => removeAppimage(ai, c.name),
        needs: ai
      };
    }
    if (c.from === "pacman" && c.package) {
      if (c.withEwe || ewe.has(c.package)) return { ...base, line: "Comes with ewe" };
      const aur = c.aur || tracked.get(c.package)?.source === "aur";
      const removing = busyPkgs.has(c.package);
      return {
        ...base,
        line: aur ? "AUR" : "Repository",
        busy: removing ? "Removing…" : "",
        locked: removing,
        removal: "Remove",
        remove: () => removePackage(c.package, c.name),
        // what Komble installed (the others are pacman's own business)
        needs: tracked.has(c.package) ? c.package : null
      };
    }
    // found elsewhere (Steam, an entry of the person's own…): eep only hides it
    const doing = eepBusy[`eep:${c.id}`];
    return {
      ...base,
      line: FROM[c.from] || (c.from ? c.from[0].toUpperCase() + c.from.slice(1) : ""),
      busy: doing ? EEP_DOING[doing] || "Working…" : "",
      locked: !!doing,
      removal: "Hide",
      remove: () => eepRun("hide", [{ eep: c.id, name: c.name }])
    };
  }

  const byName = (a, b) => a.card.name.localeCompare(b.card.name, undefined, { numeric: true, sensitivity: "base" });
  $: tiles = (grid ? cards : [])
    .map((c) => describe(c, ewePkgs, tracked, komble, $eepApps, $eepBusy, $busyPkgs, removingAi, $progress, $updatesInfo.appimages || []))
    .sort(byName);

  // one alert per app that still needs something (two cards can share a package)
  $: needing = [...new Map(tiles.filter((t) => t.needs).map((t) => [t.needs, t.card.name])).entries()];

  // what Komble installed that has no card: libraries, command-line tools
  $: carded = new Set((grid ? cards : []).map((c) => c.package).filter(Boolean));
  $: others = $trackedPkgs.filter((d) => !carded.has(d.package));

  $: q = query.trim().toLowerCase();
  const has = (...parts) => parts.some((p) => p && String(p).toLowerCase().includes(q));
  $: shown = q ? tiles.filter((t) => has(t.card.name, t.card.package, t.line)) : tiles;
  $: othersShown = q ? others.filter((d) => has(d.package, d.description)) : others;

  const tip = (c) => [[c.name, c.version].filter(Boolean).join(" "), c.package && c.package !== c.name ? c.package : ""].filter(Boolean).join(" · ");

  // ── actions ──
  async function openApp(t) {
    const c = t.card;
    if (t.cli) {
      toast(`**${c.name}** is a command-line tool: type its name in a terminal.`, "info");
      return;
    }
    try {
      await api.eepStart(c.id);
    } catch (e) {
      toast(e, "error");
    }
  }

  let removingAi = new Set();
  async function removeAppimage(id, name) {
    removingAi = new Set(removingAi).add(id);
    try {
      await api.removeAppimage(id);
      toast(`Removed **${name}**`, "success");
    } catch (e) {
      toast(e, "error");
    }
    removingAi.delete(id);
    removingAi = new Set(removingAi);
    refreshInstalled();
  }

  async function removePackage(pkg, name) {
    setPkgBusy(pkg, true);
    try {
      const what = name === pkg ? `**${pkg}**` : `**${name}** (${pkg})`;
      toast(`Removing ${what}. You may be asked for your password…`, "info");
      await api.removePackage(pkg);
      toast(`Removed **${pkg}**`, "success");
    } catch (e) {
      toast(e, "error");
    }
    setPkgBusy(pkg, false);
    refreshPkgs();
  }

  // the compact list's Remove: two presses, as before
  let confirming = null;
  function removeOther(d) {
    if (confirming !== d.package) {
      confirming = d.package;
      setTimeout(() => {
        if (confirming === d.package) confirming = null;
      }, 4000);
      return;
    }
    confirming = null;
    removePackage(d.package, d.package);
  }

  const line = (...parts) => parts.filter(Boolean).join(" · ");
</script>

<Page title="Installed" desc={grid ? "Every app on this computer, as in Applications" : "Apps Komble manages on this machine"} class={grid ? "page--wide" : ""}>
  {#if grid}
    {#if !tiles.length && !others.length}
      <div class="ewe-empty">
        <span class="ewe-empty__icon"><Icon name="package" /></span>
        <div class="ewe-empty__title">Nothing installed yet</div>
        <div class="ewe-empty__desc">Apps you install from Discover, the AUR or an AppImage file show up here.</div>
        <div class="ewe-empty__actions">
          <button class="ewe-btn ewe-btn--primary" on:click={() => route.set("discover")}><Icon name="compass" />Discover apps</button>
        </div>
      </div>
    {:else}
      <!-- what an app still needs before it works (needs.rs): nothing, nearly always -->
      {#each needing as [id, name] (id)}
        <AppNeeds {id} {name} />
      {/each}

      <div class="toolbar">
        <SearchField bind:value={query} placeholder="Search installed apps" />
      </div>

      <Group title="Apps · {shown.length}" well={false}>
        {#if shown.length}
          <div class="app-grid" role="list" aria-label="Installed apps">
            {#each shown as t (t.card.id)}
              <AppTile
                name={t.card.name}
                icon={t.card.icon || $eepApps.find((x) => x.id === `eep:${t.card.id}`)?.icon || ""}
                line={t.line}
                lit={t.lit}
                busy={t.busy}
                locked={t.locked}
                title={tip(t.card)}
                removal={t.removal}
                canOpen={!t.cli}
                open={() => openApp(t)}
                remove={t.remove}
              />
            {/each}
          </div>
        {:else}
          <div class="ewe-empty ewe-empty--compact">
            <span class="ewe-empty__icon"><Icon name="search" /></span>
            <div class="ewe-empty__title">No app matches “{query.trim()}”</div>
          </div>
        {/if}
      </Group>

      {#if othersShown.length}
        <Group title="Other packages · {othersShown.length}" desc="Installed with Komble, with no app of their own: libraries and command-line tools">
          {#each othersShown as d (d.package)}
            <div class="ewe-row">
              <span class="ewe-row__lead"><AppIcon name={d.package} pkg size="sm" /></span>
              <div class="ewe-row__text">
                <div class="ewe-row__title">{d.package}</div>
                <div class="ewe-row__desc">{line(d.version, d.description, formatDate(d.installedAt))}</div>
              </div>
              <div class="ewe-row__trail">
                {#if d.source === "aur"}
                  <span class="ewe-badge ewe-badge--warning"><span class="ewe-badge__label">AUR</span></span>
                {:else}
                  <span class="ewe-tag">{d.source === "repo" || !d.source ? "Repository" : d.source}</span>
                {/if}
                {#if $busyPkgs.has(d.package)}
                  <span class="busy"><span class="ewe-spinner ewe-spinner--sm" aria-hidden="true"></span>Removing…</span>
                {:else}
                  <button
                    class="ewe-btn ewe-btn--sm {confirming === d.package ? 'ewe-btn--danger' : 'ewe-btn--ghost is-danger'}"
                    aria-label={confirming === d.package ? undefined : `Remove ${d.package}`}
                    on:click={() => removeOther(d)}
                  >
                    <Icon name="trash" />{confirming === d.package ? `Remove ${d.package}` : "Remove"}
                  </button>
                {/if}
              </div>
            </div>
            <AppNeeds id={d.package} name={d.package} />
          {/each}
        </Group>
      {/if}
    {/if}
  {:else if cards !== undefined}
    <InstalledLists />
  {/if}
</Page>
