<script lang="ts">
  import coffeeIcon from './assets/icons/ko-fi.svg'
  import brandIcon from './assets/icons/spool-white.png'
  import { invoke } from '@tauri-apps/api/core'
  import { appVersion } from './services/version'
  import { onMount, tick, untrack } from 'svelte'
  import { monitor } from './services/sync.svelte'
  import Batch from './components/filament/Batch.svelte'
  import Device from './components/device/Device.svelte'
  let supportError = $state(false)
  async function support() {
    supportError = false
    if (mock) {
      window.open('https://ko-fi.com/totallyindecisive#payment-widget', '_blank', 'noopener,noreferrer')
      return
    }
    try {
      await invoke('open_kofi')
    } catch {
      supportError = true
    }
  }
  let page = $state('library')
  let section = $state('Connected devices')
  function preferences(tab = 'Connected devices') {
    restore = undefined
    notice = error = ''
    if (android && page !== 'settings') {
      if (page === 'library') history.pushState({ tab: true }, '')
      window.scrollTo(0, 0)
    }
    page = 'settings'
    section = tab
  }
  import Editor from './components/filament/Editor.svelte'
  import Reel from './components/filament/Reel.svelte'
  import Icon from './components/common/Icon.svelte'
  import {
    empty,
    newSpool,
    stats,
    grouped,
    low,
    ratio,
    grams,
    kg,
    money,
    currencies,
    readBackup,
    type Library,
    type Preferences,
    type Change,
    type Spool,
  } from './services/inventory'
  import { android, load, save, backup, mock } from './services/storage'
  let lib = $state(empty()),
    ready = $state(false),
    busy = $state(false),
    archive = $state(false),
    category = $state('All'),
    query = $state(''),
    error = $state(''),
    notice = $state('')
  let dialog: HTMLDialogElement = $state()!
  let panel = $state(''),
    selected: Spool = $state()!,
    restore: Library | undefined = $state()
  let file: HTMLInputElement = $state()!
  let prefs = $derived(lib.prefs)
  $effect(() => {
    document.body.classList.toggle('dark', prefs.dark)
  })
  let active = $derived(lib.spools.filter((s) => !s.archived))
  let current = $derived(archive ? lib.spools.filter((s) => s.archived) : active)
  let totals = $derived(stats(active))
  let metrics = $derived([
    [
      String(totals.count),
      'Spools',
      'M4 5h16M4 19h16M6 5v14m12-14v14M6 10l12-3M6 14l12-3M6 18l12-3',
    ],
    [kg(totals.remaining), 'Remaining (kg)', 'M5 8h14l3 12H2zM15 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0'],
    [money(totals.cost, prefs), 'Total value', 'M3 4h9l10 10-9 8L3 12zM8 8h.2'],
    [String(totals.critical), 'Critically low', 'M12 3 2 20h20zM12 9v5m0 3v.1'],
  ])
  let filters = $derived([
    'All',
    ...grouped(current, 'All', '').map(([k]) => k),
    ...(archive ? [] : ['Critically low']),
  ])
  let groups = $derived(grouped(current, category, query))
  async function start() {
    error = ''
    try {
      lib = await load()
      ready = true
    } catch (e) {
      error = String(e)
    }
  }
  // Let library() finish any first-launch migration before opening the sync connection.
  $effect(() => {
    if (ready) return untrack(monitor)
  })
  onMount(() => {
    start()
    if (!android) return
    function back() {
      if (history.state?.tab) return
      if (dialog.open) {
        if (busy) history.pushState({ editor: true }, '')
        else dismiss()
      } else {
        page = 'library'
        restore = undefined
        error = notice = ''
      }
    }
    window.addEventListener('popstate', back)
    return () => window.removeEventListener('popstate', back)
  })
  function reset(archived = false) {
    query = ''
    category = 'All'
    archive = archived
  }
  async function open(which: string, s?: Spool) {
    if (busy) return
    notice = error = ''
    restore = undefined
    if (s) selected = s
    panel = which
    await tick()
    if (android) {
      if (page !== 'library') {
        page = 'library'
        history.replaceState({ editor: true }, '')
      } else history.pushState({ editor: true }, '')
    }
    dialog.showModal()
    dialog.scrollTop = 0
    if (!android && which === 'editor')
      dialog.querySelector<HTMLInputElement>('[name=name]')?.focus()
  }
  function close() {
    if (android && (history.state?.editor || history.state?.tab)) history.back()
    dismiss()
  }
  function dismiss() {
    dialog.close()
    panel = ''
    error = ''
  }
  async function submit(change: Change) {
    if (busy) return
    busy = true
    error = ''
    try {
      lib = await save(lib, change)
      if (change.type !== 'settings') {
        if (change.type === 'batch') {
          reset()
        } else if (change.type === 'restore') {
          reset()
          page = 'library'
        } else if (change.type === 'save') reset(change.value.archived)
        else reset(archive)
        close()
      }
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }
  function settings(p: Partial<Preferences>) {
    return submit({ type: 'settings', value: { ...prefs, ...p } })
  }
  async function writeBackup(automatic: boolean) {
    busy = true
    notice = error = ''
    try {
      const path = await backup(lib, automatic)
      if (path) notice = android && automatic ? 'Backup saved in app storage.' : 'Saved to ' + path
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }
  async function chooseBackup(latest = false) {
    if (!android || mock) return file.click()
    busy = true
    error = notice = ''
    restore = undefined
    try {
      const json = await invoke<string | null>('import_json', { latest })
      if (json !== null) restore = readBackup(json, prefs)
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }
  async function readFile() {
    const source = file.files?.[0]
    file.value = ''
    if (!source) return
    error = notice = ''
    restore = undefined
    try {
      restore = readBackup(await source.text(), prefs)
    } catch (e) {
      error = String(e)
    }
  }
</script>

<header>
  <div class="wrap nav">
    <a
      class="brand"
      href="#library"
      onclick={(e) => {
        e.preventDefault()
        if (android && page !== 'library') history.back()
        else page = 'library'
        reset()
        if (android) window.scrollTo(0, 0)
      }}
    >
      <img class="brandIcon" src={brandIcon} alt="" /><span class="fullName">Update My Spool</span>
      {#if android}<span class="shortName">UMS</span>{/if}
    </a>
    {#if !android}<nav>
        <a
          href="#device"
          aria-current={page === 'device' ? 'page' : undefined}
          onclick={(e) => {
            e.preventDefault()
            page = 'device'
          }}
        >
          Device
        </a><a
          href="#library"
          aria-current={page === 'library' ? 'page' : undefined}
          onclick={(e) => {
            e.preventDefault()
            page = 'library'
            reset()
          }}
        >
          Filaments
        </a><a
          id="settings"
          href="#settings"
          aria-current={page === 'settings' ? 'page' : undefined}
          onclick={(e) => {
            e.preventDefault()
            preferences()
          }}
        >
          Settings
        </a>
      </nav>{/if}
    <div class="actions">
      <button
        id="kofi"
        aria-label="Support Update My Spool on Ko-fi (opens in browser)"
        title="Support Update My Spool on Ko-fi"
        onclick={support}
      >
        <img src={coffeeIcon} alt="" />
      </button>
      <button
        id="theme"
        disabled={!ready || busy}
        aria-label="Toggle dark mode"
        onclick={() => settings({ dark: !prefs.dark })}
      >
        <Icon
          path={prefs.dark
            ? 'M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0'
            : 'M21 14A9 9 0 0 1 10 3a9 9 0 1 0 11 11Z'}
        />
      </button>{#if android && page === 'library'}
        <button
          class="primary mobileAdd"
          id="add"
          aria-label="Add spool"
          disabled={!ready || busy}
          onclick={() => open('editor', newSpool())}
        >
          +
        </button>
      {:else if !android}<button
          class="primary"
          id="add"
          disabled={!ready}
          onclick={() => open('editor', newSpool())}
        >
          Add spool <span>+</span>
        </button>{/if}
    </div>
  </div>
  {#if supportError}
    <p class="wrap" role="alert">
      Couldn’t open the browser. Visit ko-fi.com/totallyindecisive.
      <button onclick={() => (supportError = false)}>Dismiss</button>
    </p>
  {/if}
</header>
{#if android && ready}
  <nav class="dock" aria-label="Library navigation">
    <button
      aria-current={page === 'library' ? 'page' : undefined}
      onclick={() => {
        if (page !== 'library') history.back()
        else {
          reset()
          window.scrollTo(0, 0)
        }
      }}
    >
      Filaments
    </button>
    <button
      id="device"
      aria-current={page === 'device' ? 'page' : undefined}
      onclick={() => {
        if (page === 'library') history.pushState({ tab: true }, '')
        page = 'device'
        restore = undefined
        window.scrollTo(0, 0)
      }}
    >
      Device
    </button>
    <button
      id="settings"
      aria-current={page === 'settings' ? 'page' : undefined}
      onclick={() => preferences('Preferences')}
    >
      Settings
    </button>
  </nav>
{/if}
{#if ready}<Device
    bind:lib
    bind:page
    bind:section
    {librarySettings}
    editing={!!panel || busy}
  />{/if}
<main class="wrap" id="library" hidden={page !== 'library' && ready}>
  {#if !panel && error}<p role="alert" class="danger">
      {error} <button onclick={start}>Reload library</button>
    </p>{/if}
  {#if ready}
    <section class="hero">
      <h1>Filament<br /><em>library<span>.</span></em></h1>
      <div class="stats">
        {#each metrics as [value, label, path]}<div>
            <span><Icon {path} />{label}</span><b>{value}</b>
          </div>{/each}
      </div>
    </section>
    <div style="display:flex;justify-content:flex-end;margin:14px 0">
      <button id="batch" class="softButton" onclick={() => open('batch')}>Scan / bulk add +</button>
    </div>
    <div class="toolbar">
      <div id="filters">
        {#each filters as filter}<button
            aria-pressed={category === filter}
            onclick={() => (category = filter)}
          >
            {filter}
          </button>{/each}
      </div>
      <div class="actions">
        <label class="search">
          <Icon path="M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6" /><input
            type="search"
            aria-label="Search spools"
            placeholder="Search spools"
            bind:value={query}
          />
        </label>
        <button
          id="layout"
          disabled={busy}
          onclick={() => settings({ list: !prefs.list })}
          aria-label={prefs.list ? 'Show grid' : 'Show list'}
        >
          <Icon
            path={prefs.list
              ? 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z'
              : 'M4 5h1m4 0h11M4 12h1m4 0h11M4 19h1m4 0h11'}
          />
        </button>
      </div>
    </div>
    {#if archive}<div class="row">
        <h2>Archived spools</h2>
        <button onclick={() => reset()}>Back to library ↗</button>
      </div>{/if}
    <div id="cards" class={{ list: prefs.list }}>
      {#each groups as [type, spools] (type)}
        <section>
          <div class="groupTitle">
            <h2>{type}</h2>
            <span>{spools.length} {spools.length === 1 ? 'spool' : 'spools'}</span><i></i><span>
              {kg(stats(spools).remaining)} kg
            </span>
          </div>
          <div class="grid">
            {#each spools as s, i (s.id)}
              <button
                class="card"
                style:--c={s.color}
                style:animation-delay={Math.min(i, 8) * 40 + 'ms'}
                onclick={() => open('editor', s)}
              >
                <div class="row">
                  <span class="tag"><i class="dot"></i>{s.material}</span><span class="arrow">
                    ↗
                  </span>
                </div>
                <Reel color={s.color} fill={ratio(s)} />
                <div>
                  <strong title={s.name}>{s.name}</strong><small>
                    {s.brand} · {money(s.cost * ratio(s), prefs)}
                  </small>
                </div>
                <div class="meter">
                  <div class="row">
                    {grams(s.remaining)}
                    <small>{low(s) ? 'Low · ' : ''}{Math.round(ratio(s) * 100)}%</small>
                  </div>
                  <div class="track"><i style:width={ratio(s) * 100 + '%'}></i></div>
                </div>
              </button>
            {/each}
          </div>
        </section>
      {:else}
        <section class="empty">
          {#if current.length}
            <h2>No matching spools</h2>
            <button onclick={() => reset(archive)}>Clear search and filters ↗</button>
          {:else if archive}
            <h2>No archived spools</h2>
            <p>Open an empty spool to archive it.</p>
          {:else}
            <Reel color="#b89aff" fill={0.85} />
            <div>
              <h2>Add your first spool</h2>
              <p>Track the weight and value of each colour in your library.</p>
              <div class="actions">
                <button class="primary" onclick={() => open('editor', newSpool())}>
                  Add spool <span>+</span>
                </button><button onclick={() => preferences('Preferences')}>
                  Import library ↗
                </button>
              </div>
            </div>
          {/if}
        </section>
      {/each}
    </div>
    <footer>
      <span>UMS &nbsp; / &nbsp; v{appVersion} {mock ? ' · Mock library' : ''}</span><button
        onclick={() => reset(!archive)}
      >
        {archive ? 'Back to library' : 'Archived (' + (lib.spools.length - active.length) + ')'} ↗
      </button>
    </footer>
  {/if}
</main>
<dialog
  bind:this={dialog}
  aria-labelledby="title"
  oncancel={(e) => {
    e.preventDefault()
    if (!busy) close()
  }}
>
  <button class="close" aria-label="Close" disabled={busy} onclick={close}>×</button>
  {#if panel === 'batch'}<Batch {lib} {busy} {error} {submit} />
  {:else if panel === 'editor'}
    <Editor {lib} initial={selected} {busy} {error} {submit} {close} />
  {/if}
</dialog>
{#snippet librarySettings()}
  <section class="prefCard">
    <h3>Appearance</h3>
    <div class="prefRow">
      Dark mode<button class="softButton" onclick={() => settings({ dark: !prefs.dark })}>
        {prefs.dark ? 'On' : 'Off'}
      </button>
    </div>
    <div class="prefRow">
      Library view<button class="softButton" onclick={() => settings({ list: !prefs.list })}>
        {prefs.list ? 'List' : 'Grid'}
      </button>
    </div>
  </section>
  <section class="prefCard">
    <h3>Filament library</h3>
    <div class="prefRow">
      <label>
        Display currency<select
          id="currency"
          disabled={busy}
          value={prefs.currency}
          onchange={(e) => settings({ currency: e.currentTarget.value as Preferences['currency'] })}
        >
          {#each Object.entries(currencies) as [code, symbol]}<option value={code}>
              {symbol} · {code}
            </option>{/each}
        </select>
      </label>
    </div>
    <p>Changes the currency label without converting prices.</p>
  </section>
  <section class="prefCard">
    <h3>Library backups</h3>
    {#if android}<p>
        Backups stay inside UMS. Export JSON to keep a copy outside the app or transfer your library
        to a Mac.
      </p>{/if}
    <div class="manage">
      <button disabled={busy} onclick={() => writeBackup(true)}>Back up</button><button
        disabled={busy}
        onclick={() => writeBackup(false)}
      >
        Export JSON
      </button><button disabled={busy} onclick={() => chooseBackup()}>Import JSON</button>
      {#if android && !mock}<button disabled={busy} onclick={() => chooseBackup(true)}>
          Restore latest backup
        </button>{/if}
    </div>
    <input hidden type="file" accept=".json" bind:this={file} onchange={readFile} />
    <p>
      Import a UMS backup or the filament inventory from a previous Update My Spool db.json. Legacy
      imports use the current currency and omit printer data and past jobs.
    </p>
    {#if restore}
      <div class="confirm">
        <b>
          Replace this library with {restore.spools.length}
          {restore.spools.length === 1 ? 'spool' : 'spools'}?
        </b>
        <p>
          {mock
            ? 'This replaces mock data only.'
            : 'UMS will first save a backup in its application data folder.'}
        </p>
        <div class="row">
          <button onclick={() => (restore = undefined)}>Cancel</button><button
            class="danger"
            disabled={busy}
            onclick={() => restore && submit({ type: 'restore', value: restore })}
          >
            Replace library
          </button>
        </div>
      </div>
    {/if}
    {#if error}<p role="alert" class="danger">{error}</p>{/if}
    {#if notice}<p role="status">{notice}</p>{/if}
  </section>
{/snippet}
