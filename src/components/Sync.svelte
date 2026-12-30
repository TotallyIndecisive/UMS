<script lang="ts">
  import { sync, runSync } from '../services/sync.svelte'
  import { mock, android } from '../services/storage'
  import Scan from './Scan.svelte'
  let s = $derived(sync.info)
  let code = $state(''),
    ip = $state(''),
    scan = $state(false),
    choice = $state('host'),
    confirming = $state(false)
  async function qr(text: string) {
    return (await import('qrcode')).toDataURL(text, { width: 240 })
  }
</script>

<section class="prefCard">
  <h3>Library sync</h3>
  <p>
    Keep UMS open on the same Wi-Fi. Your Mac applies each print deduction. Android queues print
    reports while offline. Printer and camera credentials stay on each device.
  </p>
  {#if mock}<p>Pairing is available in the installed apps.</p>
  {:else}
    <fieldset disabled={sync.busy}>
      {#if s.role}
        <b>
          {s.paused
            ? 'Paused'
            : s.role === 'joining'
              ? 'Awaiting approval'
              : s.role === 'host'
                ? 'Mac · Primary'
                : 'Paired with Mac'} · {s.ip}
        </b>
        <p>
          {s.last
            ? 'Last sync ' + new Date(Number(s.last) * 1000).toLocaleString()
            : 'Waiting for first sync'}
          {s.count ? ' · ' + s.count + ' pending' : ''}
        </p>
        {#if s.role === 'joining'}<p>
            Compare <strong>{s.pending}</strong> on the Mac and approve there.
          </p>
          <button class="primary" onclick={() => runSync('sync')}>Finish pairing</button>
        {:else}
          <div class="prefActions">
            {#if android && !s.paused}<button class="primary" onclick={() => runSync('sync')}>
                Sync now
              </button>{/if}
            <button class="softButton" onclick={() => runSync('pause', !s.paused)}>
              {s.paused ? 'Resume' : 'Pause'}
            </button>
          </div>
          {#if android}
            <details>
              <summary>Mac address changed?</summary><input
                aria-label="Mac IPv4 address"
                placeholder={s.ip}
                bind:value={ip}
              /><button class="softButton" onclick={() => runSync('address', ip)}>
                Update address
              </button>
            </details>
          {/if}
        {/if}
        {#if s.conflicts?.length}
          <h3>Review changes</h3>
          <p>
            Both copies changed. Mac balances with newer transactions are protected. Choosing the
            Mac discards conflicting local edits.
          </p>
          {#each s.conflicts as key}<small>{key}</small>{/each}
          <div class="prefActions">
            <button class="primary" onclick={() => runSync('sync', 'host')}>
              {s.role === 'joining' ? 'Replace Android library' : 'Keep Mac changes'}
            </button>
            {#if s.role === 'client'}<button
                class="softButton"
                onclick={() => runSync('sync', 'local')}
              >
                Keep safe local edits
              </button>{/if}
          </div>
        {/if}
      {:else if android}
        {#if scan}<Scan
            found={(v) => {
              if (v.startsWith('ums1:')) {
                code = v
                scan = false
              }
            }}
          />{/if}
        <button class="softButton" onclick={() => (scan = !scan)}>
          {scan ? 'Stop camera' : 'Scan Mac QR'}
        </button>
        <label>Pairing code<input type="password" autocomplete="off" bind:value={code} /></label>
        <label>
          First sync<select bind:value={choice}>
            <option value="host">Use Mac library</option><option value="merge">
              Merge separate spools
            </option>
          </select>
        </label>
        <p>
          Android library data is backed up first. Mac print history, assignments and currency take
          priority. {choice === 'merge'
            ? 'Only merge distinct spools with unique names.'
            : 'Existing Android spools will be replaced.'} Pair between prints.
        </p>
        <button
          class="primary"
          disabled={!code}
          onclick={() => {
            scan = false
            runSync('join', { code, choice })
          }}
        >
          Request pairing
        </button>
      {:else if s.pending}
        <p>Approve only if Android shows <strong>{s.pending}</strong>.</p>
        <button class="primary" onclick={() => runSync('approve', s.pending)}>
          Approve Android
        </button>
      {:else if s.invite}
        <p>Scan in Android Settings → Sync within five minutes. Keep this code private.</p>
        {#await qr(s.invite) then src}<img {src} alt="Pair with this Mac" />{:catch}<p>
            Enter the pairing code manually.
          </p>{/await}
        <details><summary>Manual pairing code</summary><code>{s.invite}</code></details>
      {:else}
        <button class="primary" onclick={() => runSync('invite')}>Pair Android device</button>
      {/if}
      {#if s.invite || s.role}
        {#if confirming}<p>
            Finish syncing first. Disconnect on both devices to resume independent deductions.
          </p>
          <button
            class="softButton"
            onclick={() => {
              confirming = false
              runSync('disconnect')
            }}
          >
            Confirm disconnect
          </button>
          <button onclick={() => (confirming = false)}>Cancel</button>
        {:else}<button class="softButton" onclick={() => (confirming = true)}>
            {s.role ? 'Disconnect' : 'Cancel pairing'}
          </button>{/if}
      {/if}
    </fieldset>
    {#if sync.error}<p class="danger" role="alert">{sync.error}</p>{/if}
  {/if}
</section>

<style>
  fieldset {
    display: grid;
    justify-items: start;
    gap: 16px;
    border: none;
    padding: 0;
    margin: 18px 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  strong {
    font-size: 24px;
    letter-spacing: 3px;
  }
  img,
  label,
  input,
  select,
  details {
    max-width: 100%;
  }
  summary {
    cursor: pointer;
  }
  code {
    user-select: all;
    display: block;
    padding: 12px 0;
  }
  .prefActions {
    flex-wrap: wrap;
  }
</style>
