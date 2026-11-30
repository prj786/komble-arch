<script>
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    selectedApp,
    installedIds,
    progress,
    route,
    settings,
    trackedPkgs,
    aurReview,
    busyPkgs,
    setPkgBusy,
    eepApps,
    eepBusy,
    eepTwins,
    eepReady,
    toast
  } from "../stores";
  import { refreshInstalled, refreshPkgs, eepRun } from "../actions";
  import * as api from "../api";
  import { stripHtml, formatBytes } from "../utils";
  import { Dialog } from "bits-ui";
  import Icon from "./ui/Icon.svelte";
  import AppIcon from "./AppIcon.svelte";
  import AppNeeds from "./AppNeeds.svelte";

  let release = null;
  let pkgInfo = null;
  let relError = "";
  let loading = false;
  let iconError = false;
  let confirming = false;
  let lastId = null;

  $: item = $selectedApp;
  $: isPkg = item?.kind === "pkg";
  $: isAur = isPkg && item.section === "aur";
  $: isEwe = isPkg && item.section === "ewe"; // first-party (GitHub release)
  $: isEep = item?.kind === "eep";
  // an eep app's state moves under us (install, update): read the live entry
  $: live = isEep ? $eepApps.find((a) => a.id === item.id) || item : item;
  $: eepVerb = isEep && $eepBusy[item.id];
  // an app of eep's catalog found here installs and removes through eep
  // (eep.rs), its progress under this page's id
  $: twin = item && !isEep ? $eepTwins.get(item.id) : null;
  $: prog = item && $progress[item.id];
  // busy state is SHARED (stores.busyPkgs / eepBusy) so we agree with the card behind us
  $: pkgBusy = isPkg ? $busyPkgs.has(item.pkg) : !!eepVerb;
  $: isInstalled = item
    ? (isPkg
        ? item.installed || $trackedPkgs.some((d) => d.package === item.pkg)
        : isEep
          ? live.installed != null
          : $installedIds.has(item.id)) || twin?.installed != null
    : false;
  // where it will live: eep puts an app in /Applications (the same way the
  // backend picks: the twin's source, or `eep add` for any other AppImage)
  $: toApplications =
    !!item &&
    !isInstalled &&
    (isEep || (twin && !twin.unavailable ? !!$eepReady[twin.source] : !isPkg && !!$eepReady.appimage));
  $: pct = prog && prog.total > 0 ? Math.min(100, Math.round((prog.downloaded / prog.total) * 100)) : null;
  $: if (item && item.id !== lastId) loadDetails(item);


  async function loadDetails(it) {
    lastId = it.id;
    release = null;
    pkgInfo = null;
    relError = "";
    iconError = false;
    confirming = false;
    loading = true;
    try {
      if (it.kind === "eep") {
        // the list entry IS the detail; eep says why an app can't come
        if (it.unavailable) relError = `This release can’t install it: ${it.unavailable}`;
      } else if (it.kind === "pkg") {
        // pacman only knows an AUR or first-party package once it is
        // installed (-Qi); before that, the search result IS the detail.
        if ((it.section !== "aur" && it.section !== "ewe") || it.installed) {
          pkgInfo = await api.packageInfo(it.pkg);
        }
      } else if (it.github) {
        release = await api.resolveRelease(it.github, $settings.githubToken);
      } else if (it.source === "am") {
        const r = await api.resolveAmApp(it.id, $settings.githubToken);
        release = r.release;
        // remember the repo so install records it and updates get tracked
        if (r.github) it.github = r.github;
      }
    } catch (e) {
      relError = String(e);
    }
    loading = false;
  }

  function close() {
    selectedApp.set(null);
    lastId = null;
  }

  async function install() {
    if (prog || isInstalled || pkgBusy) return;
    if (isEep) {
      if (!live.unavailable) eepRun("install", [live]);
      return;
    }
    // AUR: hand over to the review gate — never a one-click build.
    if (isAur) {
      aurReview.set(item.pkg);
      route.set("aur");
      close();
      return;
    }
    if (isPkg) {
      setPkgBusy(item.pkg, true);
      try {
        toast(`Installing **${item.name}**. You may be asked for your password…`, "info");
        if (isEwe) await api.installFirstParty(item.pkg, $settings.githubToken);
        else await api.installPackage(item.pkg);
        toast(`Installed **${item.name}**`, "success");
        item.installed = true;
        refreshPkgs();
      } catch (e) {
        toast(e, "error");
      }
      setPkgBusy(item.pkg, false);
      return;
    }
    try {
      await api.installFromItem(item, $settings);
      toast(`Installed **${item.name}**`, "success");
    } catch (e) {
      toast(e, "error");
    }
  }

  async function remove() {
    if (!confirming) {
      confirming = true;
      setTimeout(() => (confirming = false), 4000);
      return;
    }
    confirming = false;
    if (isEep) {
      eepRun("remove", [live]);
      return;
    }
    try {
      if (isPkg) {
        setPkgBusy(item.pkg, true);
        toast(`Removing **${item.name}**. You may be asked for your password…`, "info");
        await api.removePackage(item.pkg);
        toast(`Removed **${item.name}**`, "success");
        item.installed = false;
        refreshPkgs();
        setPkgBusy(item.pkg, false);
      } else {
        // eep's (in Applications): eep asks for the password
        if (twin?.installed != null) toast(`Removing **${item.name}**. You may be asked for your password…`, "info");
        await api.removeAppimage(item.id);
        toast(`Removed **${item.name}**`, "success");
        refreshInstalled();
      }
    } catch (e) {
      toast(e, "error");
      if (isPkg) setPkgBusy(item.pkg, false);
    }
  }
</script>

<!-- The app's page, as a large Dialog: bits-ui gives the focus trap, Esc,
     click-outside (it closes, as before: nothing is lost) and focus return. -->
{#if item}
  <Dialog.Root open={true} onOpenChange={(v) => !v && close()}>
    <Dialog.Portal>
      <Dialog.Overlay class="scrim" />
      <Dialog.Content class="ewe-dialog ewe-dialog--lg is-floating detail" aria-describedby={undefined}>
        <div class="ewe-dialog__head">
          <AppIcon {item} size="xl" />
          <div class="ewe-dialog__titles">
            <Dialog.Title class="ewe-dialog__title">{item.name}</Dialog.Title>
            <div class="detail__meta">
              {#if isPkg}
                <span class="ewe-badge {isAur ? 'ewe-badge--warning' : isEwe ? 'ewe-badge--accent' : ''}">
                  <span class="ewe-badge__label">{isAur ? "AUR" : isEwe ? "ewe" : pkgInfo?.section || item.section || "Repository"}</span>
                </span>
                {#if loading}
                  <span>Loading details…</span>
                {:else if pkgInfo}
                  <span class="ver">{pkgInfo.version}</span>
                  {#if pkgInfo.installedSizeKb}<span>{formatBytes(pkgInfo.installedSizeKb * 1024)} installed</span>{/if}
                {:else if item.version}
                  <span class="ver">{item.version}</span>
                {/if}
              {:else if isEep}
                <span class="ewe-badge ewe-badge--accent"><span class="ewe-badge__label">eep</span></span>
                {#if live.installed}<span class="ver">{live.installed}</span>{:else if live.version}<span class="ver">{live.version}</span>{/if}
                {#if !live.installed && live.downloadSize}<span>{formatBytes(live.downloadSize)} download</span>{/if}
                {#if live.disk}<span>{formatBytes(live.disk)} on disk</span>{/if}
              {:else}
                <span class="ewe-badge ewe-badge--info"><span class="ewe-badge__label">AppImage</span></span>
                {#if item.authors?.[0]?.name}<span>by {item.authors[0].name}</span>{/if}
                {#if item.license}<span>{item.license}</span>{/if}
                {#if loading}
                  <span>Checking the latest version…</span>
                {:else if release}
                  <span class="ver">{release.version}</span>
                  {#if release.assets?.[0]?.size}<span>{formatBytes(release.assets[0].size)}</span>{/if}
                {/if}
              {/if}
              {#if toApplications}<span>Installs to Applications</span>{/if}
            </div>
            <div class="detail__actions">
              {#if isInstalled}
                <span class="ewe-badge ewe-badge--success"><Icon name="check" size="xs" /><span class="ewe-badge__label">Installed</span></span>
                {#if isEep && (live.update || eepVerb === "update")}
                  <button class="ewe-btn ewe-btn--sm ewe-btn--primary" disabled={pkgBusy} aria-busy={eepVerb === "update"} on:click={() => eepRun("update", [live])}>
                    {#if eepVerb === "update"}
                      <span class="ewe-spinner ewe-spinner--sm ewe-spinner--on-accent" aria-hidden="true"></span>{pct !== null ? `Updating… ${pct}%` : "Updating…"}
                    {:else}
                      <Icon name="download" />Update to {live.version}
                    {/if}
                  </button>
                {/if}
                <!-- two steps: the first press arms it (4 s), the second removes -->
                <button class="ewe-btn ewe-btn--sm {confirming ? 'ewe-btn--danger' : 'ewe-btn--secondary'}" disabled={pkgBusy} on:click={remove}>
                  <Icon name="trash" />{eepVerb === "remove" ? "Removing…" : confirming ? `Remove ${item.name}` : "Remove"}
                </button>
              {:else if pkgBusy || prog}
                <div
                  class="ewe-progress {pct === null ? 'ewe-progress--indeterminate' : ''} detail__progress"
                  role="progressbar"
                  aria-label="Installing {item.name}"
                  aria-valuemin="0"
                  aria-valuemax="100"
                  aria-valuenow={pct ?? undefined}
                >
                  <div class="ewe-progress__head">
                    <span class="ewe-progress__label">
                      {prog && prog.phase === "integrating" ? "Adding to the app menu…" : prog ? "Downloading…" : "Installing…"}
                    </span>
                    {#if pct !== null}<span class="ewe-progress__value">{pct}%</span>{/if}
                  </div>
                  <div class="ewe-progress__track"><div class="ewe-progress__fill" style="--value: {pct ?? 0}%"></div></div>
                </div>
              {:else}
                <button class="ewe-btn ewe-btn--primary" disabled={isEep && !!live.unavailable} on:click={install}>
                  {#if isAur}<Icon name="fileCode" />Review PKGBUILD…{:else}<Icon name="download" />Install{/if}
                </button>
              {/if}
              {#if isEep && live.homepage}
                <button class="ewe-btn ewe-btn--sm ewe-btn--ghost" on:click={() => openUrl(live.homepage)}>Homepage<Icon name="external" /></button>
              {/if}
              {#if isPkg && pkgInfo?.homepage}
                <button class="ewe-btn ewe-btn--sm ewe-btn--ghost" on:click={() => openUrl(pkgInfo.homepage)}>Homepage<Icon name="external" /></button>
              {/if}
              {#if !isPkg && item.github}
                <button class="ewe-btn ewe-btn--sm ewe-btn--ghost" on:click={() => openUrl(item.github)}>GitHub<Icon name="external" /></button>
              {/if}
              {#if !isPkg && item.download}
                <button class="ewe-btn ewe-btn--sm ewe-btn--ghost" on:click={() => openUrl(item.download)}>Download page<Icon name="external" /></button>
              {/if}
            </div>
            {#if relError}
              <p class="ewe-dialog__desc warn">{relError}</p>
            {/if}
          </div>
          <Dialog.Close class="ewe-iconbtn ewe-iconbtn--ghost ewe-iconbtn--sm" aria-label="Close">
            <Icon name="x" />
          </Dialog.Close>
        </div>

        <div class="detail__body">
          <AppNeeds id={isInstalled && !isEep ? (isPkg ? item.pkg : item.id) : null} name={item.name} />
          {#if !isPkg && item.screenshots?.length}
            <div class="shots">
              {#each item.screenshots as shot}
                <img src={shot} alt="Screenshot of {item.name}" on:error={(e) => e.currentTarget.remove()} />
              {/each}
            </div>
          {/if}
          <p class="detail__desc">
            {#if isPkg}
              {pkgInfo?.description || item.plainDesc || "No description."}
            {:else if isEep}
              {item.plainDesc || "No description."}
            {:else}
              {stripHtml(item.description, true) || "No description."}
            {/if}
          </p>
          {#if !isPkg && item.categories?.length}
            <div class="badges">
              {#each item.categories as cat}
                <span class="ewe-badge"><span class="ewe-badge__label">{cat}</span></span>
              {/each}
            </div>
          {/if}
          {#if isEep && live.installed && live.update}
            <dl class="ewe-kv">
              <dt>Installed</dt><dd class="ewe-kv__mono">{live.installed}</dd>
              <dt>Available</dt><dd class="ewe-kv__mono">{live.version}</dd>
            </dl>
          {/if}
          {#if isPkg && pkgInfo?.installedVersion && pkgInfo.installedVersion !== pkgInfo.version}
            <dl class="ewe-kv">
              <dt>Installed</dt><dd class="ewe-kv__mono">{pkgInfo.installedVersion}</dd>
              <dt>Available</dt><dd class="ewe-kv__mono">{pkgInfo.version}</dd>
            </dl>
          {/if}
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>
{/if}
