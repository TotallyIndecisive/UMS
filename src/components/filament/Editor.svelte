<script lang="ts">
  import { tick, untrack } from 'svelte'
  import Reel from './Reel.svelte'
  import {
    uniqueName,
    materials,
    brands,
    colours,
    currencies,
    grams,
    money,
    costScale,
    type Library,
    type Spool,
    type Change,
  } from '../../services/inventory'
  interface Props {
    lib: Library
    initial: Spool
    close: () => void
    submit: (change: Change) => Promise<void>
    busy: boolean
    error: string
  }

  let { lib, initial, close, submit, busy, error }: Props = $props()
  const editing = $derived(lib.spools.some((x) => x.id === initial.id))
  let item = $state(untrack(() => ({ ...initial, temps: [...initial.temps] })))
  let capacity = $state(item.capacity / 1000),
    remaining = $state(item.remaining / 1000),
    cost = $state(item.cost / costScale)
  let hex = $state(item.color.toUpperCase()),
    show = $state(false),
    cursor = $state(-1),
    filter = $state(''),
    last = item.material
  let quantity = $state(1)
  let confirmDelete = $state(false)
  let archiveAfterSave = $state(false)
  let input: HTMLInputElement = $state()!
  const entries = $derived(lib.history.filter((h) => h.spool === item.id).reverse())
  const presets = $derived([...new Set([...Object.keys(materials), initial.material])])
  let suggestions = $derived(
    presets.filter((m) => m.toLowerCase().includes(filter.trim().toLowerCase())),
  )
  let resolved = $derived(uniqueName(lib.spools, item.name, item.id))
  let fraction = $derived(Math.max(0, Math.min(1, (remaining || 0) / (capacity || 1))))
  let valid = $derived(
    presets.includes(item.material) && item.name.trim() !== '' && /^#[0-9A-Fa-f]{6}$/.test(hex),
  )
  function changeColor(color: string) {
    hex = color.toUpperCase()
    if (/^#[0-9a-f]{6}$/i.test(color)) item.color = color.toLowerCase()
  }
  function choose(m: string) {
    item.material = m
    if (m !== last) item.temps = [...(Object.hasOwn(materials, m) ? materials[m] : initial.temps)]
    last = m
    show = false
  }
  function suggest(value: string) {
    filter = value
    cursor = -1
    show = true
  }
  async function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && show) {
      e.preventDefault()
      show = false
    }
    if (e.key === 'Enter' && show) {
      e.preventDefault()
      if (suggestions.length) choose(suggestions[Math.max(0, cursor)])
    }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (!show) suggest('')
      await tick()
      cursor = Math.max(
        0,
        Math.min(suggestions.length - 1, cursor + (e.key === 'ArrowDown' ? 1 : -1)),
      )
      await tick()
      document.getElementById('option-' + cursor)?.scrollIntoView({ block: 'nearest' })
    }
  }
  async function saveItem() {
    if (!valid || busy) return
    const spool = {
      ...item,
      archived: item.archived || (archiveAfterSave && remaining === 0),
      name: resolved,
      capacity: Math.round(capacity * 1000),
      remaining: Math.round(remaining * 1000),
      cost: Math.round(cost * costScale),
    }
    if (editing || quantity === 1) return submit({ type: 'save', value: spool })
    const spools: Spool[] = []
    for (let i = 0; i < quantity; i++) {
      const id = crypto.randomUUID()
      spools.push({ ...spool, id, name: uniqueName([...lib.spools, ...spools], item.name, id) })
    }
    await submit({ type: 'batch', value: { spools, products: {} } })
  }
  function duplicate() {
    const copy = { ...initial, id: crypto.randomUUID(), archived: false }
    copy.name = uniqueName(lib.spools, copy.name, copy.id)
    submit({ type: 'save', value: copy })
  }
</script>

<div class="editor">
  <aside style:--c={item.color}>
    <span class="tag">{item.brand} · {item.material}</span>
    <Reel color={item.color} fill={fraction} />
    <h3>{resolved || 'New spool'}</h3>
    <div class="meter">
      <div class="row">{remaining || 0} g remaining · {Math.round(fraction * 100)}%</div>
      <div class="track"><i style:width={fraction * 100 + '%'}></i></div>
    </div>
    <div class="row worth">
      <small>Remaining value</small><b>{money((cost || 0) * costScale * fraction, lib.prefs)}</b>
    </div>
    {#if editing}
      <div class="manage">
        <button disabled={busy} onclick={duplicate}>Duplicate</button>
        {#if !initial.remaining}
          <button
            disabled={busy}
            onclick={() =>
              submit({ type: 'save', value: { ...initial, archived: !initial.archived } })}
          >
            {initial.archived ? 'Restore' : 'Archive'}
          </button>
        {/if}
        <button class="danger" onclick={() => (confirmDelete = true)}>Delete</button>
      </div>
      <details>
        <summary>Weight history ({entries.length})</summary>
        <div class="history">
          {#each entries as h}
            <div class="row">
              <small>{new Date(h.recorded).toLocaleDateString('en-GB')}</small><span>
                {h.delta > 0 ? '+' : ''}{grams(h.delta)}
              </span><b>{grams(h.balance)}</b>
            </div>
          {/each}
        </div>
      </details>
    {/if}
  </aside>
  <section>
    {#if error}<p class="danger" role="alert">{error}</p>{/if}
    {#if confirmDelete}
      <h2 id="title">Delete spool?</h2>
      <p>This permanently removes {initial.name} and its weight history.</p>
      <div class="row">
        <button onclick={() => (confirmDelete = false)}>Keep spool</button><button
          class="danger"
          disabled={busy}
          onclick={() => submit({ type: 'delete', value: initial.id })}
        >
          Delete permanently
        </button>
      </div>
    {:else}
      <h2 id="title">{editing ? 'Edit' : 'Add'} spool</h2>
      <form
        autocomplete="off"
        onsubmit={(e) => {
          e.preventDefault()
          saveItem()
        }}
      >
        <label>
          Brand<select name="brand" bind:value={item.brand}>
            {#each [...new Set([...brands, initial.brand])] as brand}<option>{brand}</option>{/each}
          </select>
        </label>
        <div class="combo">
          <label for="material">Material</label>
          <input
            id="material"
            name="material"
            role="combobox"
            aria-controls="suggest"
            aria-expanded={show}
            aria-activedescendant={cursor >= 0 ? 'option-' + cursor : undefined}
            aria-autocomplete="list"
            required
            bind:this={input}
            value={item.material}
            onfocus={() => {
              input.select()
              suggest('')
            }}
            oninput={() => {
              item.material = input.value
              suggest(input.value)
              if (presets.includes(input.value)) choose(input.value)
            }}
            onkeydown={key}
            onblur={() => (show = false)}
          />
          <button
            type="button"
            id="browse"
            aria-label="Browse materials"
            onmousedown={(e) => e.preventDefault()}
            onclick={() => {
              if (show) show = false
              else {
                input.focus()
                suggest('')
              }
            }}
          >
            ⌄
          </button>
          <div role="listbox" id="suggest" hidden={!show} aria-label="Materials">
            {#each suggestions as m, i}<button
                type="button"
                tabindex="-1"
                role="option"
                aria-selected={i === cursor}
                id={'option-' + i}
                onmousedown={(e) => e.preventDefault()}
                onclick={() => choose(m)}
              >
                {m}
              </button>
            {:else}No matching materials{/each}
          </div>
        </div>
        {#if !presets.includes(item.material)}<small class="wide">
            Choose a material from the list.
          </small>{/if}
        <label class="wide">
          Spool name<input
            name="name"
            bind:value={item.name}
            required
            maxlength="80"
            placeholder="e.g. Signal Lime"
          />
        </label>
        <div class="wide">
          Colour
          <div class="palette">
            {#each colours as c}<button
                type="button"
                aria-label={c}
                style:--c={c}
                aria-pressed={c === item.color}
                onclick={() => changeColor(c)}
              ></button>{/each}
            <div class="custom">
              <input
                aria-label="Custom colour"
                type="color"
                value={item.color}
                oninput={(e) => changeColor(e.currentTarget.value)}
              />
              <input
                aria-label="HEX colour"
                name="hex"
                maxlength="7"
                pattern={'#[A-Fa-f0-9]{6}'}
                value={hex}
                oninput={(e) => changeColor(e.currentTarget.value)}
                required
              />
            </div>
          </div>
        </div>
        {#if !editing}<label class="wide">
            Quantity · weights and price per spool<input
              type="number"
              required
              min="1"
              max="500"
              bind:value={quantity}
            />
          </label>{/if}
        <div class="wide amounts">
          <label>
            Capacity bought<span class="numeric">
              <input
                name="capacity"
                value={capacity}
                type="number"
                min="0.001"
                max="1000000"
                step="0.001"
                required
                oninput={(e) => {
                  const n = e.currentTarget.valueAsNumber
                  if (remaining === capacity || (isNaN(remaining) && isNaN(capacity))) remaining = n
                  capacity = n
                }}
              /><span>g</span>
            </span>
          </label>
          <label>
            Remaining<span class="numeric">
              <input
                name="remaining"
                bind:value={remaining}
                type="number"
                min="0"
                max={item.archived ? 0 : capacity}
                step="0.001"
                required
              /><span>g</span>
            </span>
          </label>
          <label>
            Total cost<span class="numeric">
              <input
                name="cost"
                bind:value={cost}
                type="number"
                min="0"
                max="1000000000"
                step="0.01"
                required
              /><span>{currencies[lib.prefs.currency]}</span>
            </span>
          </label>
        </div>
        {#if !item.archived && remaining === 0}<label class="wide archiveOption">
            <input type="checkbox" bind:checked={archiveAfterSave} /> Archive this empty spool on save
          </label>{/if}
        {#if item.archived}<small class="wide">Restore this spool before adding weight.</small>{/if}
        <div class="wide temperatures">
          <div class="row">
            <b>Print temperatures</b><select
              name="plate"
              aria-label="Build plate"
              bind:value={item.plate}
            >
              <option>Textured PEI</option><option>Default plate</option>
            </select>
          </div>
          {#each ['Nozzle', 'Bed'] as label, i}
            <div class="range">
              <span>{label}</span><input
                aria-label={label + ' minimum'}
                type="number"
                min="0"
                max="500"
                bind:value={item.temps[i * 2]}
                required
              />
              –
              <input
                aria-label={label + ' maximum'}
                type="number"
                min={item.temps[i * 2]}
                max="500"
                bind:value={item.temps[i * 2 + 1]}
                required
              /> °C
            </div>
          {/each}
        </div>
        <div class="row wide">
          <button id="cancel" type="button" onclick={close}>Cancel</button><button
            class="primary"
            disabled={busy || !valid}
          >
            {editing ? 'Save changes' : quantity > 1 ? 'Add ' + quantity + ' spools' : 'Add spool'}
          </button>
        </div>
      </form>
    {/if}
  </section>
</div>
