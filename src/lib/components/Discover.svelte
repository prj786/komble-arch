<script>
  import { catalog, catalogLoading, catalogError, pendingSearch, eepOn, eepApps, eepError } from "../stores";
  import { searchCatalog } from "../fuzzy";
  import { onMount } from "svelte";
  import { loadCatalog, refreshPkgs, refreshEep } from "../actions";
  import * as api from "../api";
  import VirtualGrid from "./VirtualGrid.svelte";
  import AppCard from "./AppCard.svelte";
  import CuratedCard from "./CuratedCard.svelte";
  import { curatedCategories } from "../curated";
  import * as Select from "./ui/select/index.js";
  import Page from "./ui/Page.svelte";
  import Seg from "./ui/Seg.svelte";
  import SearchField from "./ui/SearchField.svelte";
  import Icon from "./ui/Icon.svelte";
  import { displayName } from "../names.js";

  // "" is a real value here (= no filter), but bits-ui reads "" as "nothing
  // selected" — so it travels under a sentinel, same as ui/SelectRow.svelte.
  const ALL = " all";
  const enc = (v) => (v === "" || v == null ? ALL : String(v));
  const dec = (v) => (v === ALL ? "" : v);

  let query = "";
  // opened INTO a search (`komble --search=pdf`): fill the box once
  $: if ($pendingSearch) {
    query = $pendingSearch;
    pendingSearch.set("");
  }
  let category = "";
  let source = "all"; // all | eep | appimage | pkg | aur
  let pkgRepo = "";
  let sections = []; // [name, count]
  let sectionsLoaded = false;
  let pkgResults = [];
  let pkgTotal = 0;
  let pkgSearching = false;
  let indexReady = false;
  let timer;
  // Curated "Popular" area: which category is picked ("" = none). It shows
  // only in the default "All" view with an empty search box — a query or an
  // explicit source filter hides it and search behaves exactly as before.
  let curated = "";
  // what pacman already has, for the curated cards' "Installed"
  onMount(refreshPkgs);

  // eep only where `eep` is on PATH (eep.rs)
  $: sources = [
    ["all", "All"],
    ...($eepOn ? [["eep", "eep"]] : []),
    ["appimage", "AppImages"],
    ["pkg", "Repositories"],
    ["aur", "AUR"]
  ];
  $: if (source === "eep" && !$eepOn) source = "all";
  // the AppImage catalog's loading and error states belong to these two
  $: usesCatalog = source === "all" || source === "appimage";

  $: cats = [...new Set($catalog.flatMap((i) => i.categories || []))].sort();
  $: repoOpts = [
    ["", "All repositories"],
    ...sections.map(([name, n]) => [name, `${name} (${n})`])
  ];
  $: catOpts = [["", "All categories"], ...cats.map((c) => [c, c])];
  $: repoLabel = (repoOpts.find(([v]) => v === pkgRepo) || repoOpts[0])[1];
  $: catLabel = category || "All categories";
  $: aiResults =
    source === "pkg" || source === "aur" || source === "eep" ? [] : searchCatalog($catalog, query, category);
  // eep apps have no categories: a category filter leaves them out
  $: eepResults =
    source === "eep" || (source === "all" && !category) ? searchCatalog($eepApps, query, "") : [];
  $: if (source === "pkg" && !sectionsLoaded) loadSections();
  $: schedulePkgQuery(query, source, category, pkgRepo);
  $: merged =
    source === "eep"
      ? eepResults
      : source === "appimage" || (source === "all" && category)
        ? aiResults
        : source === "pkg" || source === "aur"
          ? pkgResults
          : [...eepResults, ...aiResults, ...pkgResults];

  $: q2 = query.trim();
  $: subtitle =
    source === "pkg"
      ? pkgSearching && !indexReady
        ? "Building the package index…"
        : pkgSearching
          ? "Searching…"
          : `${pkgTotal.toLocaleString()} packages${pkgResults.length < pkgTotal ? ` · showing the first ${pkgResults.length.toLocaleString()}` : ""}`
      : source === "aur"
        ? pkgSearching
          ? "Searching the AUR…"
          : q2.length >= 2
            ? `${pkgTotal.toLocaleString()} AUR package${pkgTotal === 1 ? "" : "s"}`
            : "User-submitted packages, built from source after you review them"
        : source === "eep"
          ? $eepError
            ? "Couldn’t read the eep app list"
            : q2
              ? `${merged.length.toLocaleString()} result${merged.length === 1 ? "" : "s"}`
              : `${$eepApps.length.toLocaleString()} apps from eep, ready-built, installed to Applications`
        : $catalogLoading
          ? "Loading the catalog…"
          : q2
            ? `${merged.length.toLocaleString()} result${merged.length === 1 ? "" : "s"}${pkgSearching ? " · searching the repositories…" : ""}`
            : `${$eepApps.length ? `${$eepApps.length.toLocaleString()} eep apps, ` : ""}${$catalog.length.toLocaleString()} AppImages from the AM catalog, plus the Arch repositories and the AUR`;

  // Curated "Popular" shows only in the default view with no query typed.
  $: showPopular = source === "all" && !query.trim();
  $: popularCategory = showPopular
    ? curatedCategories.find((c) => c.id === curated) || null
    : null;

  // Single-select chips: tapping the picked one clears it, tapping another
  // switches (so "none" is always one tap away).
  function toggleCurated(id) {
    curated = curated === id ? "" : id;
  }

  async function loadSections() {
    sectionsLoaded = true;
    try {
      sections = await api.packageRepos();
      indexReady = true;
    } catch {
      sectionsLoaded = false;
    }
  }

  function toItem(p) {
    return {
      kind: "pkg",
      id: `pkg:${p.name}`,
      pkg: p.name,
      // the desktop's own apps by the name a person knows (ewe Settings)
      name: p.section === "ewe" ? displayName(p.name) : p.name,
      description: p.summary,
      plainDesc: p.summary,
      section: p.section,
      version: p.version,
      categories: [],
      installed: p.installed
    };
  }

  function schedulePkgQuery(q, src, cat, sec) {
    clearTimeout(timer);
    const trimmed = q.trim();

    // AUR search goes to the AUR RPC — network, so it needs a real query.
    if (src === "aur") {
      if (trimmed.length < 2) {
        pkgResults = [];
        pkgTotal = 0;
        pkgSearching = false;
        return;
      }
      pkgSearching = true;
      timer = setTimeout(async () => {
        try {
          const res = await api.aurSearch(trimmed);
          if (trimmed === query.trim()) {
            pkgTotal = res.length;
            pkgResults = res.map(toItem);
          }
        } catch {
          pkgResults = [];
          pkgTotal = 0;
        }
        pkgSearching = false;
      }, 300);
      return;
    }

    const browsing = src === "pkg";
    if (src === "appimage" || src === "eep" || (!browsing && (cat || trimmed.length < 2))) {
      pkgResults = [];
      pkgTotal = 0;
      pkgSearching = false;
      return;
    }
    pkgSearching = true;
    timer = setTimeout(
      async () => {
        try {
          const res = await api.browsePackages(
            trimmed,
            browsing ? sec : "",
            browsing ? 2000 : 400
          );
          indexReady = true;
          if (trimmed === query.trim()) {
            pkgTotal = res.total;
            pkgResults = res.items.map(toItem);
          }
        } catch {
          pkgResults = [];
          pkgTotal = 0;
        }
        pkgSearching = false;
      },
      browsing && !trimmed ? 0 : 250
    );
  }
</script>

<Page title="Discover" desc={subtitle} fill>
  <svelte:fragment slot="actions">
    <!-- Button, loading: a Spinner replaces the icon, the label says what runs -->
    <button
      class="ewe-btn ewe-btn--secondary"
      disabled={$catalogLoading}
      aria-busy={$catalogLoading}
      on:click={() => (loadCatalog(true), refreshEep(true))}
    >
      {#if $catalogLoading}
        <span class="ewe-spinner ewe-spinner--sm ewe-spinner--neutral" aria-hidden="true"></span>Refreshing…
      {:else}
        <Icon name="refresh" />Refresh
      {/if}
    </button>
  </svelte:fragment>

  <div class="toolbar">
    <SearchField
      bind:value={query}
      placeholder={source === "pkg"
        ? "Search the Arch repositories"
        : source === "aur"
          ? "Search the AUR"
          : source === "eep"
            ? "Search eep apps"
            : $eepOn
              ? "Search eep apps, AppImages and Arch packages"
              : "Search AppImages and Arch packages"}
    />
    {#if source === "pkg"}
      <Select.Root type="single" value={enc(pkgRepo)} onValueChange={(raw) => (pkgRepo = dec(raw))}>
        <Select.Trigger class="select-trigger" aria-label="Repository">{repoLabel}</Select.Trigger>
        <Select.Content>
          {#each repoOpts as [value, label] (enc(value))}
            <Select.Item value={enc(value)} {label} />
          {/each}
        </Select.Content>
      </Select.Root>
    {:else if source !== "aur" && source !== "eep"}
      <Select.Root type="single" value={enc(category)} onValueChange={(raw) => (category = dec(raw))}>
        <Select.Trigger class="select-trigger" aria-label="Category">{catLabel}</Select.Trigger>
        <Select.Content>
          {#each catOpts as [value, label] (enc(value))}
            <Select.Item value={enc(value)} {label} />
          {/each}
        </Select.Content>
      </Select.Root>
    {/if}
    <!-- the one primary filter of the view: the accent Segmented control -->
    <Seg options={sources} value={source} label="Source" accent picked={(v) => (source = v)} />
  </div>

  {#if showPopular}
    <!-- Curated "Popular": category chips plus the chosen category's apps,
         above the catalog grid. A typed query hides it and search is as it was. -->
    <section class="popular" aria-labelledby="popular-title">
      <h2 id="popular-title" class="ewe-section__title">Popular</h2>

      <div class="popular__chips" role="group" aria-label="Popular categories">
        {#each curatedCategories as c (c.id)}
          <button
            type="button"
            class="ewe-tag ewe-tag--md"
            class:is-selected={curated === c.id}
            aria-pressed={curated === c.id}
            on:click={() => toggleCurated(c.id)}
          >
            <Icon name={c.icon} />
            {c.title}
          </button>
        {/each}
      </div>

      {#if popularCategory}
        <p class="popular__blurb">
          {popularCategory.blurb}
          <button type="button" class="ewe-link" on:click={() => (curated = "")}>Back to the full catalog</button>
        </p>
      {:else}
        <p class="popular__hint">Choose a category to see the apps most people install first: a browser, an editor, a language toolchain.</p>
      {/if}
    </section>
  {/if}

  {#if popularCategory}
    <!-- the chosen category takes the page's grid: same columns, same scroll -->
    <div class="popular__grid" aria-label={popularCategory.title}>
      {#each popularCategory.apps as app (app.pkg)}
        <CuratedCard {app} />
      {/each}
    </div>
  {:else}
  {#if usesCatalog && $catalogLoading}
    <!-- Skeleton: the grid's own shape, nine App cards -->
    <div class="grid-static" aria-busy="true" aria-label="Loading the catalog">
      {#each Array(9) as _}
        <div class="ewe-appcard" aria-hidden="true">
          <div class="ewe-appcard__top">
            <span class="ewe-skel ewe-skel--block appicon--lg"></span>
            <div class="ewe-appcard__titles">
              <span class="ewe-skel ewe-skel--title w-3/5"></span>
              <span class="ewe-skel ewe-skel--text w-2/5"></span>
            </div>
          </div>
          <div class="ewe-appcard__summary">
            <span class="ewe-skel ewe-skel--text"></span>
            <span class="ewe-skel ewe-skel--text w-11/12"></span>
          </div>
          <div class="ewe-appcard__foot"><span class="ewe-skel ewe-skel--text w-3/5"></span></div>
        </div>
      {/each}
    </div>
  {:else if source === "eep" && $eepError}
    <div class="ewe-empty" role="alert">
      <span class="ewe-empty__icon"><Icon name="alert" /></span>
      <div class="ewe-empty__title">Couldn’t read the eep app list</div>
      <div class="ewe-empty__desc">{$eepError}</div>
      <div class="ewe-empty__actions">
        <button class="ewe-btn ewe-btn--secondary" on:click={() => refreshEep(true)}>Try again</button>
      </div>
    </div>
  {:else if usesCatalog && $catalogError}
    <div class="ewe-empty" role="alert">
      <span class="ewe-empty__icon"><Icon name="alert" /></span>
      <div class="ewe-empty__title">Couldn’t load the catalog</div>
      <div class="ewe-empty__desc">{$catalogError}</div>
      <div class="ewe-empty__actions">
        <button class="ewe-btn ewe-btn--secondary" on:click={() => loadCatalog(true)}>Try again</button>
      </div>
    </div>
  {:else if merged.length === 0}
    <div class="ewe-empty" aria-live="polite">
      {#if pkgSearching}
        <span class="ewe-empty__icon"><span class="ewe-spinner ewe-spinner--xl" aria-hidden="true"></span></span>
        <div class="ewe-empty__title">
          {source === "aur" ? "Searching the AUR…" : indexReady ? "Searching…" : "Building the package index…"}
        </div>
        {#if !indexReady && source !== "aur"}<div class="ewe-empty__desc">This happens only the first time.</div>{/if}
      {:else if source === "aur" && query.trim().length < 2}
        <span class="ewe-empty__icon"><Icon name="search" /></span>
        <div class="ewe-empty__title">Search the AUR</div>
        <div class="ewe-empty__desc">Type at least two characters.</div>
      {:else}
        <!-- the next step is the filter that hid the app: drop it -->
        <span class="ewe-empty__icon"><Icon name="search" /></span>
        <div class="ewe-empty__title">No apps match “{query}”</div>
        {#if category || pkgRepo}
          <div class="ewe-empty__desc">Nothing in {category || pkgRepo}. The app may sit in another one.</div>
          <div class="ewe-empty__actions">
            <button class="ewe-btn ewe-btn--secondary" on:click={() => ((category = ""), (pkgRepo = ""))}>Search every {category ? "category" : "repository"}</button>
          </div>
        {:else if source !== "all"}
          <div class="ewe-empty__desc">Only {source === "eep" ? "eep apps" : sources.find(([v]) => v === source)?.[1] || source} were searched.</div>
          <div class="ewe-empty__actions">
            <button class="ewe-btn ewe-btn--secondary" on:click={() => (source = "all")}>Search everything</button>
          </div>
        {:else}
          <div class="ewe-empty__desc">Nothing among {$eepOn ? "eep apps, " : ""}AppImages, the repositories or the AUR. Check the spelling, or try fewer words.</div>
          <div class="ewe-empty__actions">
            <button class="ewe-btn ewe-btn--secondary" on:click={() => (query = "")}>Clear the search</button>
          </div>
        {/if}
      {/if}
    </div>
  {:else}
    <VirtualGrid items={merged} let:item>
      <AppCard {item} />
    </VirtualGrid>
  {/if}
  {/if}
</Page>
