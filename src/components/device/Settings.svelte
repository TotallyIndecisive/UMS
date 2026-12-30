<script lang="ts">
  import { appVersion, isNewer } from '../../services/version'
  import { invoke } from '@tauri-apps/api/core'
  import type { Snippet } from 'svelte'
  import type { Fleet, Printer, Camera } from '../../services/devices'
  import { android, mock } from '../../services/storage'
  import Sync from '../Sync.svelte'
  import Icon from '../common/Icon.svelte'
  import '../../styles/settings.css'
  let {
    fleet,
    section = $bindable(),
    librarySettings,
    setup,
    view,
    refresh,
    fault,
    pending,
  }: {
    fleet: Fleet
    section: string
    librarySettings: Snippet
    setup: (d?: Printer, cloud?: boolean) => void
    view: (id: string, source?: string) => void
    refresh: (op: string, arg?: Record<string, unknown>) => Promise<boolean | undefined>
    fault: string
    pending: boolean
  } = $props()
  let camera = $state<{ serial: string; password: string } & Camera>()
  function configure(serial: string, c?: Camera) {
    camera = {
      serial,
      password: '',
      ...(c ?? { id: '', name: 'cam', model: 'C110', ip: '', user: '', standard: true }),
    }
    confirming = ''
  }
  const tabs = [
    ['Connected devices', 'M5 9V3h14v6M5 18H2V9h20v9h-3M6 14h12v7H6zM17 11h1'],
    ['Bambu Cloud', 'M7 19a5 5 0 0 1-1-10 7 7 0 0 1 13 1 4.5 4.5 0 0 1-1 9Z'],
    ['Cameras', 'M3 6h12v12H3zM15 10l6-4v12l-6-4'],
    [
      'Preferences',
      'M3 7h4m4 0h10M3 17h10m4 0h4M11 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M17 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
    ],
    ['Sync', 'M4 11a8 8 0 0 1 14-5l2 3m0-6v6h-6M20 13A8 8 0 0 1 6 18l-2-3m0 6v-6h6'],
    ['About', 'M12 21a9 9 0 1 1 0-18 9 9 0 1 1 0 18M12 11v5m0-9v.2'],
  ]
  let cloud = $derived(fleet.devices.filter((d) => d.mode === 'Cloud'))
  let message = $state(''),
    release = $state(''),
    confirming = $state('')
  async function updates() {
    message = 'Checking macOS releases…'
    release = ''
    try {
      if (mock) {
        message = 'Update checks are available in the desktop app.'
        return
      }
      const latest = await invoke<string>('mac_release')
      if (!latest) {
        message = 'No published macOS release found.'
        return
      }
      if (isNewer(latest)) {
        release = latest
        message = 'Version ' + latest + ' available.'
      } else message = 'You have the latest version.'
    } catch {
      message = 'Could not reach GitHub Releases. Try again later.'
    }
  }
</script>

<main id="preferences" class="wrap">
  <div class="settingsLayout">
    <div>
      <h1>Settings<em><span>.</span></em></h1>
      <div id="sections">
        {#each tabs as [label, path]}<a
            href="#settings"
            aria-current={section === label ? 'page' : undefined}
            onclick={(e) => {
              e.preventDefault()
              section = label
              confirming = ''
              camera = undefined
            }}
          >
            <Icon {path} />{label}
          </a>{/each}
      </div>
    </div>
    <section id="settingPage">
      <div class="prefHead">
        <h2>{section}</h2>
        {#if section === 'Connected devices'}<button class="primary" onclick={() => setup()}>
            Add device <span>+</span>
          </button>{/if}
      </div>
      {#if fault}<p role="alert" class="danger">{fault}</p>{/if}
      {#if section === 'Connected devices'}
        {#each fleet.devices as d (d.serial)}
          <section class="prefCard">
            <div class="deviceTitle">
              <Icon
                path={d.model === 'A1 mini'
                  ? 'M3 20h18v2H3zM5 17h12M18 20V2h2v18M3 6h15M7 5h5v5H7zM9 10v2'
                  : 'M3 2h18v20H3zM6 7h12v12H6zM7 16h10M10 7v4h4V7M15 4.5h3'}
              />
              <div>
                <h3>{d.name}</h3>
                <small>Bambu Lab · {d.model}</small>
              </div>
              <span class={{ prefBadge: true, online: d.status.connection === 'Online' }}>
                {d.mode} · {d.status.connection}
              </span>
            </div>
            <dl>
              <div>
                <dt>Serial number</dt>
                <dd>{d.serial}</dd>
              </div>
              <div>
                <dt>{d.mode === 'LAN' ? 'Local IP' : 'Access'}</dt>
                <dd>{d.ip || 'View only'}</dd>
              </div>
              <div>
                <dt>Camera</dt>
                <dd>Built-in</dd>
              </div>
            </dl>
            <div class="prefActions">
              <button class="softButton" onclick={() => setup(d)}>Edit device</button><button
                onclick={() => view(d.serial)}
              >
                View device ↗
              </button>
              <button class="dangerButton" onclick={() => (confirming = d.serial)}>Remove</button>
            </div>
            {#if confirming === d.serial}<div class="prefRow">
                <p>
                  Remove this connection and its cameras and feed assignments? Print history stays
                  in UMS.
                </p>
                <button onclick={() => (confirming = '')}>Cancel</button><button
                  class="dangerButton"
                  disabled={pending}
                  onclick={() => refresh('remove', { serial: d.serial })}
                >
                  Confirm removal
                </button>
              </div>{/if}
          </section>
        {:else}<p>Add a printer to start monitoring it.</p>{/each}
      {:else if section === 'Bambu Cloud'}
        <section class="prefCard">
          <h3>Bambu account</h3>
          <p>Optional. Connect using a Bambu access token. LAN printers work independently.</p>
          {#each cloud as d}<div class="prefRow">
              <div>
                {d.name}<small>{d.china ? 'China' : 'Global'} · {d.status.connection}</small>
              </div>
              <button class="softButton" onclick={() => setup(d)}>Renew access</button>
              <button
                class="dangerButton"
                disabled={pending || d.status.connection === 'Signed out'}
                onclick={() => refresh('logout', { serial: d.serial })}
              >
                Sign out
              </button>
            </div>{/each}
          <div class="prefActions">
            <button class="primary" onclick={() => setup(undefined, true)}>
              Connect Cloud printer
            </button>
          </div>
        </section>
        <section class="prefCard">
          <h3>Cloud limitations</h3>
          <p>
            Cloud is view-only. External spool and X2D AMS 2 Pro selections also try a direct LAN
            update. The printer must allow local commands. Some local prints lack Cloud weight data.
          </p>
          <p>
            Camera and print file access require the same network as your printer. This unofficial
            Bambu interface can change and may be restricted by Bambu’s terms.
          </p>
          <p>Signing out deletes the saved token for that printer.</p>
        </section>
      {:else if section === 'Cameras'}
        {#each fleet.devices as d (d.serial)}
          <section class="prefCard">
            <div class="deviceTitle">
              <h3>{d.name}</h3>
              {#if android || d.model === 'A1 mini'}<button
                  class="primary"
                  onclick={() => configure(d.serial)}
                >
                  Add camera ＋
                </button>{/if}
            </div>
            <div class="prefRow">
              <div>
                Built-in camera
                <p>
                  {d.model === 'X2D'
                    ? 'Enable LAN Only Liveview on the X2D.' + (android ? '' : ' FFmpeg required.')
                    : 'Close other viewers before connecting.'}
                </p>
              </div>
              <button class="softButton" onclick={() => view(d.serial, 'builtin')}>View ↗</button>
            </div>
            {#each d.cameras ?? [] as c (c.id)}
              <div class="prefRow cameraRow">
                <div>
                  <strong>{c.name}</strong>
                  <p>Tapo {c.model} · {c.ip} · {c.standard ? 'Standard' : 'High'}</p>
                </div>
                <button class="softButton" onclick={() => view(d.serial, c.id)}>View ↗</button>
                <button onclick={() => configure(d.serial, c)}>Edit</button>
                <button class="dangerButton" onclick={() => (confirming = c.id)}>Remove</button>
              </div>
              {#if confirming === c.id}<div class="prefRow">
                  Remove {c.name}?<button onclick={() => (confirming = '')}>Cancel</button><button
                    class="dangerButton"
                    disabled={pending}
                    onclick={() => {
                      camera = undefined
                      refresh('forget', { serial: d.serial, id: c.id })
                    }}
                  >
                    Confirm removal
                  </button>
                </div>{/if}
            {/each}
            {#if camera && camera.serial === d.serial}
              <form
                class="prefForm prefRow"
                autocomplete="off"
                onsubmit={async (e) => {
                  e.preventDefault()
                  const current = camera
                  if (
                    current &&
                    (await refresh('camera', { ...current, ip: current.ip.trim() })) &&
                    current === camera
                  )
                    camera = undefined
                }}
              >
                <h3>{camera.id ? 'Edit' : 'Add'} camera</h3>
                <p>
                  In the Tapo app, create a Camera Account under Advanced Settings. Use its
                  credentials here. Local RTSP requires trusted Wi-Fi{android ? '' : ' and FFmpeg'}.
                </p>
                <label>
                  Name<input
                    name="cameraName"
                    placeholder="cam"
                    maxlength="64"
                    bind:value={camera.name}
                  />
                </label>
                <label>
                  Preset<select bind:value={camera.model}>
                    {#each ['C100', 'C110', 'C111'] as preset}<option value={preset}>
                        Tapo {preset}
                      </option>{/each}
                  </select>
                </label>
                <label>
                  Camera IPv4<input
                    name="cameraIp"
                    required
                    placeholder="192.168.1.60"
                    bind:value={camera.ip}
                  />
                </label>
                <label>
                  Quality<select bind:value={camera.standard}>
                    <option value={true}>Standard · stream 2</option><option value={false}>
                      High · stream 1
                    </option>
                  </select>
                </label>
                <label>Username<input name="cameraUser" required bind:value={camera.user} /></label>
                <label>
                  Password<input
                    name="cameraPassword"
                    type="password"
                    autocomplete="new-password"
                    required={!camera.id}
                    placeholder={camera.id ? 'Keep current password' : ''}
                    bind:value={camera.password}
                  />
                </label>
                <div class="prefActions">
                  <button type="button" onclick={() => (camera = undefined)}>Cancel</button><button
                    class="primary"
                    disabled={pending}
                  >
                    Save camera
                  </button>
                </div>
              </form>
            {/if}
          </section>
        {:else}<p>Add a device to configure its cameras.</p>{/each}
      {:else if section === 'Sync'}<Sync />
      {:else if section === 'Preferences'}
        {@render librarySettings()}
      {:else}
        <section class="prefCard">
          <h3>Update My Spool</h3>
          <small>{android ? 'Android' : 'macOS'} · v{appVersion}</small>
          {#if !android}
            <div class="prefRow">
              <div>
                Software updates
                <p role="status">{message}</p>
              </div>
              <button class="softButton" onclick={updates}>Check for updates</button>
              {#if release}<button
                  class="primary"
                  onclick={() => invoke('mac_release', { open: true })}
                >
                  View releases ↗
                </button>{/if}
            </div>
          {/if}
        </section>
        <section class="prefCard">
          <h3>Storage and privacy</h3>
          <p>
            The library and printer profiles live in {android
              ? 'private app storage on this device'
              : 'this Mac’s Application Support folder'}. JSON backups exclude connection
            credentials and device assignments.
          </p>
        </section>
      {/if}
    </section>
  </div>
</main>
