// This script is embedded only in the debug smoke build with a disposable database.
;(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke
  const wait = async (selector) => {
    for (let n = 0; n < 100; n++) {
      const el = document.querySelector(selector)
      if (el) return el
      await new Promise((resolve) => setTimeout(resolve, 60))
    }
    throw Error('Missing ' + selector + ' ' + document.body.innerText.slice(0, 400))
  }
  const fill = async (name, value) => {
    const input = await wait('[name=' + name + ']')
    input.value = value
    input.dispatchEvent(new Event('input', { bubbles: true }))
  }
  try {
    if (sessionStorage.getItem('ums-smoke')) {
      const card = await wait('.card')
      if (!card.textContent.includes('Mac smoke')) throw Error('Spool did not survive reload')
      const original = await invoke('library')
      if (original.spools[0].remaining !== 5123) throw Error('Invalid stored quantity')
      await invoke('export_library', { automatic: true })
      card.click()
      await fill('remaining', '3.001')
      ;(await wait('form .primary:enabled')).click()
      for (let i = 0; i < 100 && document.querySelector('dialog[open]'); i++)
        await new Promise((resolve) => setTimeout(resolve, 40))
      const edited = await invoke('library')
      if (edited.history[1]?.delta !== -2122) throw Error('Invalid recorded adjustment')
      const restored = await invoke('change_library', {
        revision: edited.revision,
        change: { type: 'restore', value: original },
      })
      if (restored.spools[0].remaining !== 5123) throw Error('Restore failed')
      document.querySelector('nav a[href="#device"]').click()
      await wait('.viewer select')
      if (document.querySelector('.viewer select').textContent.indexOf('Bench') < 0)
        throw Error('Camera persistence failed')
      const file = await wait('.viewer input[type=file]')
      const data = new DataTransfer()
      data.items.add(
        new File(
          [
            'M83\n; CHANGE_LAYER\n; Z_HEIGHT: 0.2\nG1 Z0.2\nG1 X10 Y10\nG1 X60 Y10 E2\nG1 X60 Y60 E2\nG1 X10 Y60 E2\nG1 X10 Y10 E2\n',
          ],
          'sample.gcode',
        ),
      )
      file.files = data.files
      file.dispatchEvent(new Event('change', { bubbles: true }))
      await wait('.viewer input[type=range]')
      return await invoke('finish_smoke', { error: '' })
    }
    await wait('#library .empty')
    const devices = await invoke('printers', { op: 'list', arg: {} })
    if (devices.devices.length !== 1 || devices.history.length)
      throw Error('Unexpected printer data')
    const camera = {
      serial: 'TEST123456',
      id: '',
      name: '',
      ip: '192.168.1.42',
      model: 'C110',
      user: 'tester',
      password: 'fake-secret',
      standard: true,
    }
    const saveCamera = (arg) => invoke('printers', { op: 'camera', arg })
    await saveCamera(camera)
    const result = await saveCamera(camera)
    const [first, second] = result.devices[0].cameras
    if (
      first.name !== 'cam' ||
      second.name !== 'cam[2]' ||
      JSON.stringify(result).includes(camera.password)
    )
      throw Error('Camera list incorrect')
    await saveCamera({ ...camera, id: first.id, name: 'Bench', password: '' })
    await invoke('printers', { op: 'forget', arg: { serial: camera.serial, id: second.id } })
    document.querySelector('#add').click()
    await fill('name', 'Mac smoke')
    await fill('remaining', '5.123')
    const save = await wait('form .primary:enabled')
    save.click()
    await wait('.card')
    sessionStorage.setItem('ums-smoke', 'reload')
    location.reload()
  } catch (e) {
    await invoke('finish_smoke', { error: String(e) })
  }
})()
