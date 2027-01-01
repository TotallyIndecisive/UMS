<script lang="ts">
  import { onMount, tick } from 'svelte'
  import {
    devices,
    discover,
    slots,
    supportsWrite,
    type Fleet,
    type Printer,
    type AccountPrinter,
    type Print,
  } from '../../services/devices'
  import { grams, ratio, type Library } from '../../services/inventory'
  import { android, load, mock } from '../../services/storage'
  import Reel from '../filament/Reel.svelte'
  import Settings from './Settings.svelte'
  import type { Snippet } from 'svelte'
  let {
    lib = $bindable(),
    editing,
    page = $bindable(),
    section = $bindable(),
    librarySettings,
  }: {
    lib: Library
    editing: boolean
    page: string
    section: string
    librarySettings: Snippet
  } = $props()
  import Preview from './Preview.svelte'
  let videoSource = $state('model')
  function view(serial: string, mode = 'model') {
    videoSource = mode
    selected = serial
    page = 'device'
    if (android) window.scrollTo(0, 0)
  }

  let fleet = $state<Fleet>({ devices: [], history: [], revision: -1 })
  let selected = $state(''),
    fault = $state(''),
    pending = $state(false),
    running = false
  let printer = $derived(fleet.devices.find((x) => x.serial === selected) ?? fleet.devices[0])
  let status = $derived(printer?.status)
  let popup: HTMLDialogElement
  let pane = $state(''),
    name = $state(''),
    model = $state('A1 mini'),
    mode = $state('LAN'),
    ip = $state(''),
    serial = $state(''),
    secret = $state(''),
    china = $state(false)
  let accounts = $state<AccountPrinter[]>([]),
    source = $state(''),
    query = $state(''),
    edit = $state(false)
  let lines = $state([{ id: '', g: 0 }]),
    job = $state<Print>()
  let active = $derived(lib.spools.filter((x) => !x.archived))
  let matches = $derived(
    active.filter((x) =>
      [x.name, x.brand, x.material].join(' ').toLowerCase().includes(query.trim().toLowerCase()),
    ),
  )
  let showAll = $state(false)
  let feeds = $derived(
    printer
      ? slots(printer).map((slot) => ({
          slot,
          x: active.find((x) => x.id === printer.feeds[slot.id]),
          tray: status.trays?.[slot.id],
          result: printer.sync?.[slot.id],
          control: printer.controls?.[slot.id],
        }))
      : [],
  )
  const syncing = $derived(
    Object.values(printer?.sync ?? {}).some((result) => result.state === 'pending'),
  )
  const moving = $derived(printer?.motion?.state === 'pending')
  let nextSpools = $state<Record<string, string>>({})
  let delay = $state(0),
    seconds = $state(0),
    unloadId = $state(''),
    autoSpool = $state('')
  function cancelAuto() {
    delay = seconds = 0
    autoSpool = ''
  }
  let chooseNext = $state(false),
    action = $state(''),
    started = $state(false),
    head = $state(''),
    whichPrinter = $state('')
  const available = $derived(
    active.filter(
      (x) =>
        x.remaining > 0 &&
        !fleet.devices.some((d) =>
          Object.entries(d.feeds).some(
            ([key, id]) =>
              id === x.id &&
              !(d.serial === whichPrinter && key === source && d.controls?.[key]?.empty),
          ),
        ),
    ),
  )
  let loading = $derived(action === 'load')
  const route = $derived(printer?.controls?.[source])
  const feedKey = $derived(printer?.serial + '/' + source)
  const chosen = $derived(available.find((x) => x.id === nextSpools[feedKey]))
  const progress = $derived(
    printer?.motion?.slot === source && printer.motion.action === action
      ? printer.motion
      : undefined,
  )
  const nozzle = (id: string) =>
    id === 'nozzle' ? 'Nozzle' : id === 'left' ? 'Left nozzle' : 'Right nozzle'
  function prepare(kind: string, slot: string) {
    cancelAuto()
    unloadId = ''
    source = slot
    whichPrinter = printer.serial
    action = kind
    started = false
    chooseNext = !!nextSpools[feedKey]
    head = kind === 'load' ? (route?.load.length === 1 ? route.load[0] : '') : (route?.unload ?? '')
    if (popup.open) {
      popup.scrollTop = 0
      fault = ''
    } else open('motion')
  }
  // Never persist or replay a timed load. Only the original visible dialog
  // can issue the follow-up for this specific successful unload.
  function checkAuto() {
    if (!delay || !started || loading || pending) return
    if (
      !popup.open ||
      page !== 'device' ||
      document.hidden ||
      pane !== 'motion' ||
      printer?.serial !== whichPrinter ||
      printer.mode !== 'LAN' ||
      printer.status.connection !== 'Online' ||
      !progress ||
      progress.id !== unloadId ||
      progress.state === 'error' ||
      !chosen ||
      JSON.stringify(chosen) !== autoSpool ||
      fault
    ) {
      cancelAuto()
      return
    }
    if (progress.state === 'pending') return
    if (!progress.completed || !route?.load.includes(head) || syncing || printer.feeds[source]) {
      cancelAuto()
      fault = 'Auto-load cancelled. Check the printer and feed.'
      return
    }
    const left = progress.completed + delay * 1000 - Date.now()
    if (left < -1500) {
      cancelAuto()
      fault = 'Auto-load expired. Start the load manually.'
      return
    }
    seconds = Math.max(0, Math.ceil(left / 1000))
    if (left <= 0) {
      const followUp = { afterUnload: unloadId, delay }
      cancelAuto()
      action = 'load'
      started = false
      void moveFilament(followUp)
    }
  }
  async function moveFilament(followUp?: { afterUnload: string; delay: number }) {
    if (pending || moving || syncing || printer.serial !== whichPrinter || !head) return
    const ok = await refresh('move', {
      serial: whichPrinter,
      slot: source,
      action,
      head,
      spool: action === 'load' ? chosen?.id : printer.feeds[source] || '',
      previous: printer.feeds[source],
      expectedSpool: followUp ? JSON.parse(JSON.stringify(chosen)) : undefined,
      ...followUp,
    })
    if (ok) {
      started = true
      if (action === 'load') delete nextSpools[feedKey]
      else unloadId = progress?.id ?? ''
    }
  }
  function assign(slot: string, spool: string) {
    return refresh('link', {
      serial: printer.serial,
      slot,
      spool,
      sync: !!spool && supportsWrite(printer, slot) && !printer.status.trays?.[slot]?.rfid,
    })
  }
  let swipe = 0
  let generation = 0
  async function refresh(op = 'list', arg: Record<string, unknown> = {}) {
    if (op === 'list' && (running || pending)) return
    const id = ++generation
    running = true
    if (op !== 'list') pending = true
    try {
      const result = await devices(op, arg)
      if (id !== generation) return false
      fleet = result
      if (['add', 'remove', 'forget', 'logout', 'camera'].includes(op)) videoSource = 'model'
      if (op === 'add') selected = serial.trim().toUpperCase()
      if (op !== 'list') {
        if (op !== 'move' && popup.open) popup.close()
        fault = ''
      } else if (!pane && page !== 'settings') fault = ''
      if (!mock && !editing && result.revision > lib.revision) {
        const next = await load()
        if (!editing && next.revision > lib.revision) lib = next
      }
      return true
    } catch (e) {
      fault = String(e)
      return false
    } finally {
      if (id === generation) {
        pending = false
        running = false
      }
    }
  }
  onMount(() => {
    function back() {
      if (!popup.open) return
      if (pending) history.pushState({ deviceDialog: true }, '')
      else popup.close()
    }
    if (android) window.addEventListener('popstate', back)
    refresh()
    let lastPoll = Date.now()
    const timer = setInterval(() => {
      if (Date.now() - lastPoll >= (pane === 'motion' || moving ? 500 : 2000)) {
        lastPoll = Date.now()
        void refresh()
      }
      checkAuto()
    }, 200)
    function visibility() {
      if (document.hidden) cancelAuto()
      else void refresh()
    }
    document.addEventListener('visibilitychange', visibility)
    window.addEventListener('pagehide', cancelAuto)
    return () => {
      clearInterval(timer)
      document.removeEventListener('visibilitychange', visibility)
      window.removeEventListener('pagehide', cancelAuto)
      window.removeEventListener('popstate', back)
    }
  })
  function step(n: number) {
    videoSource = 'model'
    const ds = fleet.devices
    if (ds.length)
      selected =
        ds[(ds.findIndex((d) => d.serial === printer.serial) + ds.length + n) % ds.length].serial
  }
  async function open(which: string) {
    pane = which
    fault = ''
    query = ''
    secret = ''
    accounts = []
    await tick()
    if (android) history.pushState({ deviceDialog: true }, '')
    popup.showModal()
    popup.scrollTop = 0
  }
  function setup(d?: Printer, cloud = false) {
    edit = !!d
    name = d?.name ?? ''
    serial = d?.serial ?? ''
    model = d?.model ?? 'A1 mini'
    mode = d?.mode ?? (cloud ? 'Cloud' : 'LAN')
    ip = d?.ip ?? ''
    china = d?.china ?? false
    open('setup')
  }
  async function account() {
    pending = true
    fault = ''
    try {
      accounts = await discover(secret, china)
      if (!accounts.length) fault = 'No printers found on this account.'
      else if (!edit) choose(accounts[0].serial)
      else if (!accounts.some((d) => d.serial === serial))
        fault = 'This printer is not linked to the selected account.'
    } catch (e) {
      fault = String(e)
    } finally {
      pending = false
    }
  }
  function choose(id: string) {
    const d = accounts.find((x) => x.serial === id)
    if (d) {
      serial = id
      name = d.name
      model = d.model?.toUpperCase().includes('X2D') ? 'X2D' : 'A1 mini'
    }
  }
  function temp(n?: number, t?: number) {
    return n == null ? '—' : Math.round(n) + '°' + (t ? ' / ' + t + '°' : '') + 'C'
  }
  function record() {
    if (job)
      refresh('manual', { id: job.id, lines: lines.map((x) => [x.id, Math.round(x.g * 1000)]) })
  }
</script>

{#if page === 'settings'}
  <Settings {fleet} bind:section {librarySettings} {setup} {view} {refresh} {fault} {pending} />
{/if}
<main class="wrap dashboard" hidden={page !== 'device'}>
  <section
    role="group"
    aria-label="Printer carousel"
    class="switcher"
    ontouchstart={(e) => (swipe = e.touches[0].clientX)}
    ontouchend={(e) => {
      const dx = swipe - e.changedTouches[0].clientX
      if (Math.abs(dx) > 50) step(Math.sign(dx))
    }}
  >
    <button class="pill" onclick={() => setup()}>＋ Add device</button>
    {#if printer}
      <div class="switch">
        <button
          disabled={fleet.devices.length < 2}
          aria-label="Previous device"
          onclick={() => step(-1)}
        >
          ←
        </button>
        <strong>{printer.name}</strong><button
          disabled={fleet.devices.length < 2}
          aria-label="Next device"
          onclick={() => step(1)}
        >
          →
        </button>
      </div>
      <button class="pill" onclick={() => setup(printer)}>Connection settings</button>
    {/if}
  </section>
  {#if fault && !pane}<p role="alert" class="danger">{fault}</p>{/if}
  {#if printer}
    {#key printer.serial}
      <div class="machine">
        <div class="column">
          <section>
            <div class="row">
              <h2>Device info</h2>
              <span class="badge">{printer.mode}</span>
            </div>
            <p>Bambu Lab · {printer.model} {printer.ip ? ' · ' + printer.ip : ''}</p>
            <div class="reading">Connection <b>{status.connection}</b></div>
            {#if printer.model === 'X2D'}
              <div class="reading">
                Left nozzle <b>{temp(status.left?.temp, status.left?.target)}</b>
              </div>
              <div class="reading">
                Right nozzle <b>{temp(status.right?.temp, status.right?.target)}</b>
              </div>
            {:else}<div class="reading">
                Nozzle <b>{temp(status.nozzle, status.target)}</b>
              </div>{/if}
            <div class="reading">Print bed <b>{temp(status.bed, status.bedTarget)}</b></div>
            <div class="reading">Wi-Fi <b>{status.wifi || '—'}</b></div>
            {#if status.seen}<small>
                Last report · {new Date(status.seen).toLocaleTimeString()}
              </small>{/if}
            {#if status.warning}<p class="danger">{status.warning}</p>{/if}
          </section>
          <section>
            <h2>Loaded filament</h2>
            <p>Select the library spool in each loaded position.</p>
            {#each feeds as { slot, x, tray, result, control }}
              <button
                disabled={pending || syncing || moving}
                class="feed"
                onclick={() => {
                  source = slot.id
                  open('link')
                }}
              >
                {#if x}<Reel color={x.color} fill={ratio(x)} />{:else}<span
                    class="unlinked"
                    style:background={tray?.color && /^[0-9a-f]{6}$/i.test(tray.color)
                      ? '#' + tray.color
                      : undefined}
                  >
                    +
                  </span>{/if}
                <span>
                  <small>
                    {slot.label}
                    {control?.empty
                      ? '· No filament detected'
                      : control?.unload
                        ? '· Filament detected'
                        : tray?.empty
                          ? '· Empty'
                          : tray?.material
                            ? '· ' + tray.material
                            : ''}
                    {tray?.rfid ? '· RFID' : ''}
                  </small>
                  <b>{x ? (control?.empty ? 'Previous · ' : '') + x.name : 'Select spool'}</b>
                </span><span>{x ? grams(x.remaining) : '↗'}</span>
              </button>
              {#if result && x && !control?.empty}
                <div
                  class={{ syncNote: true, confirmed: result.state === 'confirmed' }}
                  role="status"
                >
                  <span>{result.message}</span>
                  {#if result.state === 'unconfirmed'}<button
                      class="pill"
                      disabled={syncing || pending || moving}
                      onclick={() => assign(slot.id, x.id)}
                    >
                      Retry
                    </button>{/if}
                </div>
              {/if}
              {#if printer.mode === 'LAN' && control}
                <div class="motionBar">
                  <button
                    class="loadBtn"
                    disabled={(!!x && !control.empty) ||
                      !control.load.length ||
                      pending ||
                      syncing ||
                      moving}
                    onclick={() => prepare('load', slot.id)}
                  >
                    Load
                  </button>
                  <button
                    class="unloadBtn"
                    disabled={!control.unload || pending || syncing || moving}
                    onclick={() => prepare('unload', slot.id)}
                  >
                    Unload
                  </button>
                </div>
                {#if printer.motion?.slot === slot.id && printer.motion.state !== 'done'}
                  <small class="motionHint" role="status">{printer.motion.message}</small>
                {:else if control.reason}
                  <small class="motionHint">{control.reason}</small>
                {:else if !x && available.some((v) => v.id === nextSpools[printer.serial + '/' + slot.id])}
                  <small class="motionHint">
                    Next · {available.find(
                      (v) => v.id === nextSpools[printer.serial + '/' + slot.id],
                    )?.name}
                  </small>
                {/if}
              {/if}
            {/each}
          </section>
        </div>
        <div class="column">
          <section class="preview">
            {#if page === 'device'}<Preview {printer} bind:source={videoSource} />{/if}
          </section>
          <section>
            <small>Current print</small>
            {#if ['RUNNING', 'PAUSE', 'PREPARE', 'SLICING'].includes(status.state || '')}
              <div class="row">
                <h2>{status.title || status.file || 'Preparing print'}</h2>
                <h2>{status.percent ?? 0}%</h2>
              </div>
              <progress value={status.percent ?? 0} max="100"></progress>
              <div class="row">
                <span>{status.minutes ?? '—'} min left</span><span>
                  Layer {status.layer ?? '—'} / {status.layers ?? '—'}
                </span>
              </div>
            {:else}<h2>
                {status.state === 'FINISH'
                  ? 'Print finished'
                  : status.connection === 'Online'
                    ? 'No active print'
                    : 'Waiting for printer'}
              </h2>
              <p>{status.title || status.file || ''}</p>{/if}
          </section>
        </div>
      </div>
    {/key}
  {:else}<div class="empty">
      <h2>Connect your first printer</h2>
      <p>Choose LAN or Bambu Cloud to see live status.</p>
    </div>{/if}
  <section class={{ records: true, withDevice: !!printer }}>
    <div class="row past">
      <h2>Recent prints</h2>
      <small>All devices · Latest 15</small>
      {#if fleet.history.length > 3}<button class="pill" onclick={() => (showAll = !showAll)}>
          {showAll ? 'Show less' : 'View all'}
        </button>{/if}
    </div>
    {#each fleet.history.slice(0, showAll ? 15 : 3) as h}
      <div class="reading">
        <div>
          <b>{h.title || 'Print'}</b><small>
            {h.printer} · {new Date(h.ended).toLocaleString()}
          </small>
        </div>
        {#if h.status === 'pending'}<button
            class="pill"
            onclick={() => {
              job = h
              lines = [{ id: '', g: 0 }]
              open('manual')
            }}
          >
            Review usage
          </button>
        {:else if h.receipt}<div>
            {#each h.receipt as r}<small>
                {r.name} · −{grams(r.used)}
                {r.requested > r.used ? '(limited to balance)' : ''}
              </small>{/each}
          </div>
        {:else if h.status === 'queued'}Queued for sync{:else}Stopped · No deduction{/if}
      </div>
    {:else}<p>Prints monitored by UMS will appear here when they end.</p>{/each}
  </section>
</main>
<dialog
  class="deviceDialog"
  bind:this={popup}
  aria-labelledby="deviceTitle"
  onclose={() => {
    if (android && history.state?.deviceDialog) history.back()
    cancelAuto()
    pane = ''
    secret = ''
    fault = ''
  }}
  oncancel={(e) => {
    if (pending) e.preventDefault()
  }}
>
  <button class="close" disabled={pending} aria-label="Close" onclick={() => popup.close()}>
    ×
  </button>
  {#if pane === 'setup'}
    <h2 id="deviceTitle">{edit ? 'Edit' : 'Add'} device</h2>
    <form
      autocomplete="off"
      onsubmit={(e) => {
        e.preventDefault()
        refresh('add', {
          editing: edit,
          serial: serial.trim().toUpperCase(),
          name: name.trim(),
          model,
          mode,
          ip: ip.trim(),
          secret: secret.trim(),
          china,
        })
      }}
    >
      <label>
        Connection<select
          bind:value={mode}
          onchange={() => {
            secret = ''
            accounts = []
          }}
        >
          <option>LAN</option><option>Cloud</option>
        </select>
      </label>
      <label>
        Printer<select bind:value={model}><option>A1 mini</option><option>X2D</option></select>
      </label>
      {#if mode === 'LAN'}
        <label>
          Printer IPv4<input name="ip" required bind:value={ip} placeholder="192.168.1.50" />
        </label>
        <label>
          Access code<input
            name="access"
            required
            type="password"
            minlength="8"
            maxlength="8"
            bind:value={secret}
          />
        </label>
        <label class="wide">
          Serial number<input required name="serial" readonly={edit} bind:value={serial} />
        </label>
        <small class="wide">
          Enable LAN Only and Developer Mode if required. Use trusted Wi-Fi. UMS accepts the
          printer’s self-signed certificate.
        </small>
      {:else}
        <small class="wide">
          Bambu Cloud is optional and view-only. This unofficial connection can change. Enter a
          Bambu access token, not your password. Local prints may lack weight data.
          {#if android}Filament changes require local Wi-Fi and LAN access. Enter the printer IP if
            automatic detection fails.{/if}
        </small>
        <label>
          Local IP (optional)<input placeholder="Auto from printer" bind:value={ip} />
        </label><label>
          Region<select bind:value={china} onchange={() => (accounts = [])}>
            <option value={false}>Global</option><option value={true}>China</option>
          </select>
        </label>
        <label>
          Access token<input
            required
            type="password"
            bind:value={secret}
            oninput={() => (accounts = [])}
          />
        </label>
        <button type="button" class="pill wide" disabled={pending || !secret} onclick={account}>
          Find account printers
        </button>
        {#if accounts.length}<label class="wide">
            Account printer<select
              disabled={edit}
              value={serial}
              onchange={(e) => choose(e.currentTarget.value)}
            >
              {#each accounts as a}<option value={a.serial}>
                  {a.name} · {a.online ? 'Online' : 'Offline'}
                </option>{/each}
            </select>
          </label>{/if}
      {/if}
      <label class="wide">
        Device name<input name="printer" required maxlength="50" bind:value={name} />
      </label>
      <button
        class="primary"
        disabled={pending || (mode === 'Cloud' && !accounts.some((a) => a.serial === serial))}
      >
        {edit ? 'Save connection' : 'Add device'}
      </button>
      {#if edit}<button type="button" class="danger wide" onclick={() => (pane = 'remove')}>
          Remove device
        </button>{/if}
    </form>
  {:else if pane === 'remove'}
    <h2 id="deviceTitle">Remove device?</h2>
    <p>
      Delete {name} and its saved connection, cameras and feed assignments? Print history stays in UMS.
    </p>
    <button class="danger" onclick={() => refresh('remove', { serial })}>Confirm removal</button>
  {:else if pane === 'link'}
    <h2 id="deviceTitle">Select filament</h2>
    <p>{printer.name} · {slots(printer).find((s) => s.id === source)?.label}</p>
    {#if status.trays?.[source]?.rfid}
      <p>The AMS manages this RFID spool. Selecting a spool links it in UMS only.</p>
    {:else if supportsWrite(printer, source)}
      {#if status.trays?.[source]?.empty}<p>
          This slot is empty. Load a spool and wait for the AMS to detect it.
        </p>{/if}
      <p>
        Choosing a spool sends its material, colour and nozzle temperature range to the idle printer
        over LAN. Finish loading first. Unlinking only clears the UMS assignment.
      </p>
    {:else}<p>AMS assignments are saved in UMS only.</p>{/if}
    <label class="search">
      <input type="search" placeholder="Search your library" bind:value={query} />
    </label>
    <div class="options">
      {#each matches as x}
        <button class="feed" disabled={pending} onclick={() => assign(source, x.id)}>
          <i class="unlinked" style:background={x.color}></i><span>
            <b>{x.name}</b><small>{x.brand} · {x.material}</small>
          </span><span>{grams(x.remaining)}</span>
        </button>
      {:else}<p>No matching spools. Add a spool under Filaments.</p>{/each}
    </div>
    {#if printer.feeds[source]}<button class="pill" onclick={() => assign(source, '')}>
        Unlink spool
      </button>{/if}
  {:else if pane === 'motion' && printer?.serial === whichPrinter}
    <h2 id="deviceTitle">
      {started && moving
        ? loading
          ? 'Loading…'
          : 'Unloading…'
        : started && progress?.state === 'done'
          ? loading
            ? 'Filament loaded'
            : 'Filament unloaded'
          : started
            ? 'Check printer'
            : loading
              ? 'Load filament'
              : 'Unload filament'}
    </h2>
    <p>
      {printer.name} · {slots(printer).find((v) => v.id === source)?.label}{head
        ? ' · ' + nozzle(head)
        : ''}
    </p>
    {#if started}
      <p class="motionStatus" role="status">{progress?.message}</p>
      {#if moving}<progress aria-label="Waiting for printer"></progress>
        <p>
          Closing this window leaves the change running. Follow the prompts on the printer.
        </p>{/if}
    {:else}
      <p>
        This starts a physical change and may heat the nozzle. Stay with the printer and follow its
        prompts.
      </p>
      {#if !loading}<b>
          {active.find((x) => x.id === printer.feeds[source])?.name ?? 'Detected filament'}
        </b>
      {:else if (route?.load.length ?? 0) > 1}
        <label>
          Feed destination<select bind:value={head}>
            <option value="">Select an empty nozzle</option>{#each route?.load ?? [] as h}<option
                value={h}
              >
                {nozzle(h)}
              </option>{/each}
          </select>
        </label>
      {/if}
    {/if}
    {#if !loading}
      <label class="preselect">
        <input
          type="checkbox"
          disabled={pending || seconds > 0}
          checked={chooseNext}
          onchange={(e) => {
            chooseNext = e.currentTarget.checked
            if (!chooseNext) {
              cancelAuto()
              delete nextSpools[feedKey]
            }
          }}
        /> Choose the next spool
      </label>
    {/if}
    {#if (loading && !started) || (!loading && chooseNext)}
      <label>
        Library spool<select
          disabled={pending || seconds > 0}
          aria-label="Library spool"
          value={chosen?.id ?? ''}
          onchange={(e) => {
            cancelAuto()
            nextSpools[feedKey] = e.currentTarget.value
          }}
        >
          <option value="">Select filament</option>
          {#each available as x}<option value={x.id}>
              {x.name} · {x.material} · {grams(x.remaining)}
            </option>{/each}
        </select>
      </label>
      {#if !available.length}<p>No unassigned spools with filament remaining.</p>{/if}
      {#if !loading && chosen && (!started || moving || delay)}
        {#if seconds}
          <div class="countdown" role="status">Loading {chosen.name} in {seconds}s</div>
        {:else}
          <label>
            Auto-load after removal
            <select
              aria-label="Auto-load delay"
              disabled={pending}
              value={delay}
              onchange={(event) => {
                delay = Number(event.currentTarget.value)
                autoSpool = JSON.stringify(chosen)
              }}
            >
              <option value={0}>Off · load manually</option>
              {#each [5, 10, 15] as time}<option value={time}>{time} seconds</option>{/each}
            </select>
          </label>
        {/if}
        {#if delay}
          <p>
            After the printer confirms removal and is ready, UMS will start loading {chosen.name} at {Math.floor(
              (chosen.temps[0] + chosen.temps[1]) / 2,
            )} °C after {delay}s. Stay by the printer and follow its prompts. Closing this dialog or
            hiding UMS cancels the timer.
          </p>
          <button class="pill" onclick={cancelAuto}>Cancel auto-load</button>
        {/if}
      {/if}
    {/if}
    {#if !started}
      {#if route?.reason}<p>{route.reason}</p>{/if}
      {#if !loading || chosen}
        <p>
          Requested nozzle temperature · {loading && chosen
            ? Math.floor((chosen.temps[0] + chosen.temps[1]) / 2)
            : 210} °C
        </p>
      {/if}
      <button
        class={loading ? 'loadBtn' : 'unloadBtn'}
        disabled={pending ||
          moving ||
          syncing ||
          !head ||
          (loading ? !chosen || !route?.load.includes(head) : route?.unload !== head)}
        onclick={() => moveFilament()}
      >
        {loading ? 'Start load' : 'Start unload'}
      </button>
    {:else if !loading && !delay && progress?.state === 'done' && chosen}
      <button
        class="loadBtn"
        disabled={!route?.load.length || moving || syncing}
        onclick={() => prepare('load', source)}
      >
        Review load · {chosen.name}
      </button>
    {/if}
    {#if started}<button class="pill" onclick={() => popup.close()}>Close</button>{/if}
  {:else if pane === 'manual'}
    <h2 id="deviceTitle">Review usage</h2>
    <p>
      {job?.title} · Automatic usage is pending or unavailable. Enter the grams used per spool once.
    </p>
    <form
      onsubmit={(e) => {
        e.preventDefault()
        record()
      }}
    >
      {#each lines as line}
        <label>
          Spool<select required bind:value={line.id}>
            <option value="">Choose spool</option>{#each active as s}<option value={s.id}>
                {s.name}
              </option>{/each}
          </select>
        </label>
        <label>
          Used (g)<input type="number" required min="0.001" step="0.001" bind:value={line.g} />
        </label>
      {/each}
      <button type="button" onclick={() => lines.push({ id: '', g: 0 })}>＋ Another spool</button>
      {#if lines.length > 1}<button type="button" onclick={() => lines.pop()}>
          Remove last
        </button>{/if}
      <button class="primary" disabled={pending}>Deduct usage</button>
    </form>
  {/if}
  {#if fault}<p role="alert" class="danger">{fault}</p>{/if}
</dialog>

<style>
  .countdown {
    padding: 14px;
    margin: 14px 0;
    background: var(--lime);
    color: #121314;
    border-radius: 14px;
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .motionBar {
    display: flex;
    gap: 9px;
    margin: 6px 0 12px;
  }
  .loadBtn,
  .unloadBtn {
    flex: 1;
    min-height: 44px;
    padding: 10px 16px;
    color: white;
    border-radius: 26px;
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .loadBtn {
    background: #137344;
  }
  .unloadBtn {
    background: #ba3038;
  }
  .loadBtn:disabled,
  .unloadBtn:disabled {
    background: var(--line);
    color: var(--ash);
    cursor: not-allowed;
    opacity: 1;
  }
  .motionHint {
    display: block;
    margin: 0 0 14px;
    overflow-wrap: anywhere;
  }
  .preselect {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 16px 0;
  }
  .preselect input {
    width: 20px;
    height: 20px;
    accent-color: #137344;
  }
  .motionStatus {
    font-weight: 650;
    color: var(--ink);
  }
  progress {
    width: 100%;
    accent-color: #137344;
  }
  .deviceDialog select {
    max-width: 100%;
    min-width: 0;
  }
  .deviceDialog :is(.loadBtn, .unloadBtn) {
    margin: 14px 8px 0 0;
    max-width: 100%;
  }
  .dashboard {
    padding-bottom: 60px;
  }
  .switcher,
  .switch,
  .reading,
  .feed {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .switcher {
    padding: 34px 0;
    touch-action: pan-y;
  }
  .switch {
    gap: 24px;
    min-width: 0;
  }
  .switch strong {
    font-size: clamp(28px, 3.5vw, 52px);
    letter-spacing: -0.07em;
    font-weight: 500;
    text-align: center;
    overflow-wrap: anywhere;
  }
  .pill,
  .switch button {
    padding: 10px 16px;
    border: 1px solid var(--line);
    border-radius: 30px;
    flex: none;
  }
  .switch button {
    font-size: 21px;
    padding: 6px 13px;
  }
  .pill:hover,
  .switch button:hover,
  .feed:hover {
    background: var(--bone);
    box-shadow: 0 0 0 1px var(--line);
  }
  .dashboard {
    display: grid;
    grid-template-columns: minmax(340px, 35%) minmax(0, 1fr);
    column-gap: 14px;
    grid-template-rows: auto auto 1fr;
  }
  .switcher,
  .empty,
  .records,
  .dashboard > p {
    grid-column: 1/-1;
  }
  .syncNote {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: var(--bone);
    border-radius: 12px;
    padding: 10px 12px;
    margin-bottom: 10px;
    font-size: 14px;
    line-height: 1.4;
  }
  .syncNote.confirmed {
    background: none;
    padding: 0;
    color: var(--ash);
  }
  .syncNote.confirmed span::before {
    content: '✓ ';
    color: #15965e;
  }
  .machine {
    display: contents;
  }
  .column {
    animation: slide 0.45s var(--ease);
  }
  .column:first-child {
    grid-column: 1;
    grid-row: 2/4;
  }
  .column:nth-child(2) {
    grid-column: 2;
    grid-row: 2;
  }
  .records.withDevice {
    grid-column: 2;
    grid-row: 3;
  }
  .records {
    overflow-wrap: anywhere;
  }
  @keyframes slide {
    from {
      opacity: 0.15;
      transform: translateX(32px);
    }
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  .column section {
    background: var(--paper);
    border-radius: 20px;
    padding: 24px;
    overflow-wrap: anywhere;
  }
  .dashboard h2 {
    font-size: 26px;
    margin: 0;
    letter-spacing: -0.05em;
  }
  .badge {
    background: var(--bone);
    border-radius: 30px;
    padding: 7px 13px;
  }
  .reading,
  .feed {
    padding: 13px 0;
    border-top: 1px solid var(--line);
  }
  .feed {
    width: 100%;
    text-align: left;
    padding: 10px 4px;
    overflow-wrap: anywhere;
  }
  .feed span:last-child {
    margin-left: auto;
    white-space: nowrap;
  }
  .feed :global(.art) {
    width: 66px;
    height: 64px;
    flex: none;
  }
  .unlinked {
    display: grid;
    place-items: center;
    border: 1px dashed var(--line);
    border-radius: 50%;
    width: 36px;
    height: 36px;
    flex: none;
  }
  small {
    display: block;
    color: var(--ash);
    font-size: 14px;
  }
  .column .preview {
    display: flex;
    flex-direction: column;
    background: radial-gradient(ellipse at 50% 38%, #414149, #17171b 78%);
    color: white;
    flex: 1;
    min-height: clamp(250px, 30vh, 370px);
  }
  progress {
    width: 100%;
    accent-color: var(--lime);
    margin: 12px 0;
  }
  .past {
    margin: 34px 0 16px;
    justify-content: flex-start;
  }
  .past button {
    margin-left: auto;
  }
  .options {
    overflow: auto;
    max-height: 48vh;
    margin: 16px 0;
  }
  @media (max-width: 850px) {
    .dashboard {
      display: flex;
      flex-direction: column;
    }
    .records {
      order: 4;
    }
    .column:nth-child(2) {
      order: 0;
    }
    .column:first-child {
      order: 1;
    }
    .switcher {
      flex-wrap: wrap;
    }
    .switch {
      order: 3;
      width: 100%;
    }
  }
</style>
