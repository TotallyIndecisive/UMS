<script lang="ts">
  import { line, expand, type Line } from '../../services/batch'
  import {
    money,
    brands,
    currencies,
    materials,
    type Change,
    type Library,
  } from '../../services/inventory'
  import Scan from '../Scan.svelte'
  let {
    lib,
    busy,
    error,
    submit,
  }: { lib: Library; busy: boolean; error: string; submit: (c: Change) => Promise<void> } = $props()
  const draft = 'ums-batch-v1'
  function restore() {
    try {
      return JSON.parse(localStorage.getItem(draft) || '{}')
    } catch {
      return {}
    }
  }
  const saved = restore()
  let lines = $state<Line[]>(saved.lines ?? []),
    mode = $state<string>(saved.mode ?? 'each'),
    amount = $state<number>(saved.amount ?? 0)
  let scanning = $state(false),
    code = $state(''),
    note = $state(''),
    review = $state(false),
    last = $state(''),
    undo = $state(''),
    saving = $state(false)
  let count = $derived(lines.reduce((n, l) => n + l.qty, 0))
  let cost = $derived(
    mode === 'total'
      ? Math.round(amount * 100)
      : mode === 'unit'
        ? Math.round(amount * 100) * count
        : lines.reduce((n, l) => n + Math.round(l.price * 100) * l.qty, 0),
  )
  let currency = $derived(currencies[lib.prefs.currency])
  $effect(() => {
    if (!saving) localStorage.setItem(draft, JSON.stringify({ lines, amount, mode }))
  })
  function add(raw: string, auto = false) {
    const key = raw.trim().toUpperCase()
    if (auto && key === last) return
    if (key && !/^[A-Z0-9._+/-]{3,80}$/.test(key)) {
      note = 'Use the product barcode or five-digit colour number.'
      return
    }
    if (count >= 500) {
      note = 'Save this batch before adding more.'
      return
    }
    undo = JSON.stringify(lines)
    last = key
    const previous = key && lines.find((l) => l.code === key)
    const row = previous || line(lib, key)
    if (previous) previous.qty++
    else lines.push(row)
    note = (row.spool.name || row.source) + ' · ' + row.qty + ' added'
    if (auto) navigator.vibrate?.(70)
    code = ''
  }
  function back() {
    lines = JSON.parse(undo)
    undo = last = note = ''
  }
  function batch() {
    return expand(
      lib,
      mode === 'unit' ? lines.map((l) => ({ ...l, price: amount })) : lines,
      mode === 'total' ? amount : undefined,
    )
  }
  let preview = $derived.by(() => {
    if (review) return batch().spools
    return []
  })
  function check() {
    try {
      batch()
      scanning = false
      note = ''
      review = true
    } catch (e) {
      note = String(e)
    }
  }
  async function commit() {
    saving = true
    await submit({ type: 'batch', value: batch() })
    if (!error) localStorage.removeItem(draft)
    saving = false
  }
</script>

<section class="bulk">
  <h2 id="title">{review ? 'Review spools' : 'Scan / bulk add'}</h2>
  <p aria-live="polite">
    {count || 0} spools · {(lines.reduce((n, l) => n + l.left * l.qty, 0) / 1000 || 0).toFixed(2)} kg
    remaining · {money(cost || 0, lib.prefs)}
  </p>
  {#if error}<p role="alert" class="danger">{error}</p>{/if}
  {#if review}
    {#each preview as s}<div class="bar">
        <i style:background={s.color}></i><b>{s.name}</b><span>{s.brand} · {s.material}</span><span>
          {s.remaining / 1000} / {s.capacity / 1000} g · {money(s.cost, lib.prefs)}
        </span>
      </div>{/each}
    <div class="bar">
      <button class="softButton" disabled={busy} onclick={() => (review = false)}>
        Edit batch
      </button><button class="primary" disabled={busy} onclick={commit}>Save {count} spools</button>
    </div>
  {:else}
    {#if scanning}<Scan found={(v) => add(v, true)} />
      <p>Hold each code steady. For identical boxes increase quantity or re-arm.</p>{/if}
    <div class="bar">
      <button class="softButton" onclick={() => (scanning = !scanning)}>
        {scanning ? 'Stop camera' : 'Scan continuously'}
      </button>
      {#if scanning && last}<button class="softButton" onclick={() => (last = '')}>
          Re-arm
        </button>{/if}
      <button class="softButton" onclick={() => add('')}>Manual row +</button>
      {#if undo}<button onclick={back}>Undo last scan</button>{/if}
    </div>
    <form
      class="bar"
      onsubmit={(e) => {
        e.preventDefault()
        add(code)
      }}
    >
      <input
        required
        placeholder="Barcode, SKU or colour number"
        aria-label="Product code"
        bind:value={code}
      /><button class="primary">Add code</button>
    </form>
    <p role="status">{note || 'Draft saved on this device. Review every match before adding.'}</p>
    {#if lines.length}
      <form
        onsubmit={(e) => {
          e.preventDefault()
          check()
        }}
      >
        <div class="fields">
          <label>
            Pricing<select bind:value={mode}>
              <option value="each">Per row</option><option value="unit">
                Same unit price
              </option><option value="total">Split order total</option>
            </select>
          </label>
          {#if mode !== 'each'}<label>
              {mode === 'unit' ? 'Per spool' : 'Order total'} ({currency})<input
                type="number"
                required
                min="0"
                step=".01"
                bind:value={amount}
              />
            </label>{/if}
        </div>
        <datalist id="batch-materials">
          {#each Object.keys(materials) as m}<option value={m}></option>{/each}
        </datalist>
        {#each lines as l, i (l.spool.id)}
          <article>
            <div class="bar">
              <b>{l.source} {l.code}</b><button
                class="danger"
                type="button"
                onclick={() => {
                  lines.splice(i, 1)
                  undo = last = note = ''
                }}
              >
                Remove
              </button>
            </div>
            <div class="fields">
              <label>Spool name<input required bind:value={l.spool.name} /></label>
              <label>
                Brand<select bind:value={l.spool.brand}>
                  {#each brands as b}<option>{b}</option>{/each}
                </select>
              </label>
              <label>
                Material<input
                  required
                  list="batch-materials"
                  bind:value={l.spool.material}
                  onchange={() => {
                    l.spool.temps = Object.hasOwn(materials, l.spool.material)
                      ? [...materials[l.spool.material]]
                      : [0, 0, 0, 0]
                  }}
                />
              </label>
              <label>Colour<input type="color" bind:value={l.spool.color} /></label>
              <label>
                Quantity<input required type="number" min="1" max="500" bind:value={l.qty} />
              </label>
              <label>
                Capacity (g)<input
                  required
                  type="number"
                  min=".001"
                  step=".001"
                  bind:value={l.grams}
                />
              </label>
              <label>
                Remaining (g)<input
                  required
                  type="number"
                  min="0"
                  max={l.grams}
                  step=".001"
                  bind:value={l.left}
                />
              </label>
              {#if mode === 'each'}<label>
                  Per spool ({currency})<input
                    required
                    type="number"
                    min="0"
                    step=".01"
                    bind:value={l.price}
                  />
                </label>{/if}
            </div>
            <details open={!l.spool.temps[1]}>
              <summary>Temperature ranges · check packaging</summary>
              <div class="fields">
                {#each ['Nozzle min', 'Nozzle max', 'Bed min', 'Bed max'] as title, j}<label>
                    {title} °C<input
                      type="number"
                      min="0"
                      max="500"
                      required
                      bind:value={l.spool.temps[j]}
                    />
                  </label>{/each}
              </div>
            </details>
            {#if l.code}<label class="bar">
                <input type="checkbox" bind:checked={l.remember} /> Remember this product on future scans
              </label>{/if}
          </article>
        {/each}
        <button class="primary" disabled={count > 500}>Review batch</button>
      </form>
    {/if}
  {/if}
</section>

<style>
  .bulk {
    padding: clamp(18px, 4vw, 48px);
    overflow-wrap: anywhere;
  }
  h2 {
    padding-right: 40px;
    margin-top: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    margin: 14px 0;
  }
  .bar b {
    flex: 1;
  }
  .bar input:not([type='checkbox']) {
    flex: 1;
    min-width: min(185px, 100%);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(146px, 100%), 1fr));
    gap: 12px;
    margin: 16px 0;
  }
  .fields label {
    min-width: 0;
  }
  .fields input,
  select {
    display: block;
    width: 100%;
    min-width: 0;
    height: 46px;
    margin-top: 6px;
  }
  article {
    border-top: 1px solid var(--line);
    margin: 18px 0;
  }
  summary {
    cursor: pointer;
  }
  i {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--line);
  }
</style>
