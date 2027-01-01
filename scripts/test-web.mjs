// Exercise the shipped server and UI with an isolated, fictional workspace.
import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, readdirSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
const { chromium } = createRequire(import.meta.url)('playwright-core')
const cli = process.env.SAKINA_CLI || './target/debug/sakina'
const root = mkdtempSync(join(tmpdir(), 'sakina-web-test-'))
const errors = []
const browser = await chromium.launch({
  executablePath: process.env.CHROME || '/usr/bin/google-chrome', headless: true,
})
async function session(args, verify) {
  const child = spawn(cli, ['--json', ...args], {
    env: { ...process.env, SAKINA_VAULT: '', TMPDIR: root }, stdio: ['ignore', 'pipe', 'inherit'],
  })
  const exited = once(child, 'exit')
  const lines = createInterface({input: child.stdout})
  try {
    const first = await once(lines, 'line', { signal: AbortSignal.timeout(15000) })
    const url = new URL(JSON.parse(first[0]).url)
    assert.equal(url.hostname, '127.0.0.1')
    const page = await browser.newPage({viewport:{width:1180, height:830}})
    page.setDefaultTimeout(10000)
    page.on('pageerror', e => errors.push(e.message))
    page.on('request', r => {
      if (new URL(r.url()).origin !== url.origin || r.url().includes('token=')) errors.push('Unexpected network request')
    })
    if (args.join(' ') === '--example serve') {
      // Hold the real first event until after the first write. A late notice
      // from before a save must never replace the newer response.
      await page.addInitScript(() => {
        if (location.hash.startsWith('#token=')) {
          const fetch = window.fetch.bind(window)
          const release = new Promise(resolve => { window.releaseFirst = resolve })
          window.fetch = async (...args) => {
            const response = await fetch(...args)
            if (args[0] !== '/events') return response
            window.eventReady = true
            await release
            return response
          }
        }
      })
    }
    await page.goto(url.href)
    try {
      await page.locator('nav').waitFor()
      assert(!page.url().includes('token='))
      await verify(page, url)
    } catch (e) {
      console.error('Current view', await page.title(), 'alert', await page.locator('#alert').textContent(),
        'notice', await page.locator('#notice').textContent(), errors)
      throw e
    } finally {
      await page.close()
    }
  } finally {
    child.kill('SIGINT')
    const [code] = await exited
    assert.equal(code, 0, 'server did not exit cleanly')
  }
}
function views(page) {
  const link = name => page.getByRole('link', { name, exact:true })
  const mode = async name => {
    await page.locator('nav').getByRole('button', { name, exact:true }).click()
    await page.getByRole('heading', {name, exact:true, level:1}).waitFor()
    await page.locator('nav').getByRole('button', {name, exact:true, pressed:true}).waitFor()
  }
  const go = async name => {
    const dest = page.locator('nav').getByRole('link', { name, exact:true })
    await dest.click()
    await page.locator('nav [aria-current=page]').and(dest).waitFor()
    await page.locator('main h1').waitFor()
    assert.doesNotMatch(await page.locator('main h1').innerText(), /unavailable/i)
  }
  const click = name => page.getByRole('button',{name, exact:true}).click()
  const see = text => page.getByText(text, {exact:true}).first().waitFor()
  return { link, go, click, see, mode }
}
try {
  await session(['--example', 'serve'], async (page, url) => {
    const {go, click, see, link, mode} = views(page)
    const auth = { Authorization: 'Bearer ' + url.hash.slice(7), 'Content-Type': 'application/json' }
    const post = (headers, body = '{"method":"settings"}') => fetch(url.origin + '/api', {method:'POST', headers, body})
    assert.equal((await post({})).status, 401)
    assert.equal((await fetch(url.origin + '/events')).status, 401)
    assert.equal((await post({...auth, Origin:'https://example.org'})).status, 403)
    assert.equal((await post({...auth, 'Content-Type':'text/plain'})).status, 415)
    assert.equal((await post(auth, '{')).status, 400)
    assert.equal((await post(auth, '{"method":"tasks","path":"other"}')).status, 400)
    assert.equal((await fetch(url.origin + '/workspace.json')).status, 404)
    const shell = await fetch(url.origin)
    assert.equal(shell.headers.get('cache-control'),'no-store')
    assert.match(shell.headers.get('content-security-policy'),/frame-ancestors 'none'/)
    assert(!(await shell.text()).includes('Coast train'))
    await page.waitForFunction(() => window.eventReady)
    await page.getByRole('heading',{name:'Notes',exact:true,level:1}).waitFor()
    await mode('Tasks')
    await go('Day plan')
    await see('Saved headlines')
    await see('How to find a dark sky near the coast')
    await click('Dismiss prep')
    await see('Meeting prep dismissed.')
    const check = page.waitForResponse(r => r.url().endsWith('/api') && r.request().postDataJSON().method === 'settings')
    await page.evaluate(() => window.releaseFirst())
    await check
    await see('Meeting prep dismissed.')
    await page.reload()
    await click('Open meeting prep')
    await see('Meeting prep restored.')
    await page.getByRole('link', {name:'Open guide'}).click()
    await see('Pack for the meteor shower')
    await click('Only 5 min')
    await see('Pack a blanket')
    await click('Back to suggestion')
    await click('Reserve 15 min')
    await see('That’s it for now.')
    await page.reload()
    await click('Remove time block')
    await click('Swipe up for prep ↑')
    await click('Open note')
    await page.locator('main .prose').filter({hasText:'Fill the thermos'}).waitFor()
    await click('Back to guide')
    await page.getByRole('link', {name:'End guide'}).last().click()
    await click('Add to plan')
    await click('Remove from plan')
    await go('All tasks')
    await page.getByLabel(/^Task title/).fill('Fold map')
    await click('Add task')
    await see('Fold map')
    await page.locator('.line').filter({ hasText:'Fold map' }).getByRole('button',{name:'Done'}).click()
    await see('Reopen')
    await click('New note')
    const body = page.getByLabel('Note body')
    await body.waitFor()
    assert.equal(await body.evaluate(el => el === document.activeElement), true)
    await body.fill('Trip ideas\n- [ ] Reserve a campsite #outdoors')
    await go('All tasks')
    await click('Resume note')
    assert.equal(await body.inputValue(), 'Trip ideas\n- [ ] Reserve a campsite #outdoors')
    await body.press('Control+Enter')
    await click('Trip ideas.md')
    await page.getByText('Reserve a campsite').waitFor()
    await click('Edit note')
    await body.fill('Trip ideas\nConfirmed reservation')
    await click('Save note')
    await see('Confirmed reservation')
    await click('Back to notes')
    const text = 'Sequoia <img src=x onerror=alert(1)>'
    await click('New note')
    await page.getByLabel('Note title').fill('Field trip')
    await page.getByLabel('Note body').fill(text)
    await click('Save note')
    await page.getByLabel('Find a note').fill('Sequoia')
    await click('Field trip.md')
    await page.getByText(text).waitFor()
    assert.equal(await page.locator('main img').count(),0)
    assert.equal(new URL(page.url()).hash, '#notes')
    await page.goBack()
    assert.equal(await page.getByLabel('Find a note').inputValue(), 'Sequoia')
    await page.goForward()
    await page.getByText(text).waitFor()
    await click('Back to notes')
    await page.getByRole('button', {name:'Field trip.md'}).waitFor()
    await go('Chat')
    await page.getByRole('searchbox').fill('Sequoia')
    await page.getByText(text).waitFor()
    await click('Open Field trip.md')
    await click('Back to answer')
    await page.getByText(text).waitFor()
    assert.equal(await page.getByRole('searchbox').inputValue(), 'Sequoia')
    await click('What’s next today?')
    await page.getByText(/Saved workspace only/).waitFor()
    await mode('Health')
    await go('Daybook')
    await page.getByRole('group', {name:'Daybook views'}).getByRole('button', {name:'Log'}).click()
    await click('Weight')
    await page.getByLabel(/weight in kg/).fill('74.2')
    await click('Save weight')
    await see('74.2 kg')
    await click('Mood')
    await page.getByRole('radio').first().check()
    await page.getByLabel('Check-in note').fill('Walked in the park')
    await click('Save check-in')
    await see('Check-in saved.')
    await page.getByRole('group', {name:'Daybook views'}).getByRole('button', {name:'Timer'}).click()
    await click('Start fast')
    await click('End fast')
    await click('Keep fasting')
    await go('Knowledge graph')
    await click('Add person')
    await page.getByLabel('Person’s name').fill('Avery Cole')
    await click('Preview')
    await see('Review changes')
    await click('Save changes')
    await see('Saved to this folder.')
    await page.reload()
    await page.getByText('Avery Cole').first().waitFor()
    await mode('Money')
    await go('Ledger')
    await click('Portfolio')
    await see('Holdings by date')
    await see('Lots by date')
    await click('Transactions')
    await page.locator('tbody tr').first().waitFor()
    await go('Sources')
    await see('Bring the telescope')
    await go('Settings')
    await click('Disable Notes')
    await click('Enable Notes')
    await link('Chat').waitFor()
    await page.setViewportSize({width:375, height:812})
    for (const label of ['Home','Today','Tasks','Notes','Chat','Daybook','Finance','Sources','Knowledge graph','Settings']) {
      await go(label)
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), label + ' overflowed')
    }
  })
  await session(['--example','serve','--read-only'], async page => {
    const {click,go} = views(page)
    await go('Today')
    await click('Dismiss prep')
    await click('Open meeting prep')
    await page.getByText(/Platform 4/).waitFor()
  })
  assert.deepEqual(readdirSync(root), [], 'example files survived graceful shutdown')
  await session(['--workspace', root, 'serve'], async page => {
    const {go, link, click, see, mode} = views(page)
    const run = (...args) => execFileSync(cli, ['--workspace', root, ...args])
    await mode('Tasks')
    await go('All tasks')
    const field = page.getByLabel(/^Task title/)
    await field.fill('Unsaved draft')
    await page.locator('nav').getByRole('button',{name:'Money'}).click()
    await see('Finish your changes before switching modes.')
    assert.equal(await field.inputValue(),'Unsaved draft')
    run('tasks', 'add', 'From the CLI')
    await see('Refresh now')
    assert.equal(await field.inputValue(),'Unsaved draft')
    await click('Refresh now')
    await see('From the CLI')
    await go('Day plan')
    await link('Open guide').click()
    await see('What’s worth five minutes?')
    assert.equal(await page.getByRole('button', {name:'Reserve 15 min'}).count(), 0)
    await click('From the CLI')
    await see('No time reserved. The task stays on your list.')
    await click('Choose another task')
    await click('View tasks')
    await click('Back to guide')
    await see('What’s worth five minutes?')
    await link('End guide').click()
    await go('All tasks')
    run('plugins','disable','tasks')
    await link('All tasks').waitFor({state:'detached'})
    assert.equal(await link('Day plan').count(), 0)
    run('plugins','enable','tasks')
    await link('Day plan').waitFor()
    const names = ['Notes','Tasks','Learning','Health','Money']
    for (const heading of ['Learning','Health','Money','Notes','Tasks']) {
      await mode(heading)
      assert.deepEqual(await page.locator('nav button').allTextContents(), names)
      assert.equal(await page.getByRole('button',{name:'New note'}).isVisible(),heading==='Notes')
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), heading + ' overflowed')
    }
    await page.setViewportSize({width:375, height:812})
    await page.getByRole('combobox',{name:'Change mode'}).selectOption('Calm')
    await page.getByRole('heading',{name:'Notes',exact:true,level:1}).waitFor()
  })
  await session(['--workspace',root,'serve','--allow','tasks','--read-only'], async page => {
    await views(page).see('From the CLI')
    assert.equal(await page.locator('nav a').count(),2)
    assert.equal(await page.locator('main form, main button').count(),0)
  })
  assert.deepEqual(errors, [])
  console.log('Browser checks passed for all eleven pages, limited sessions and CLI edits.')
} finally {
  await browser.close()
  rmSync(root, {recursive:true, force:true})
}
