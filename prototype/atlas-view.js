/* The portfolio atlas: one payload of daily values per holding, and every
   window, ranking and total computed here, so any time span is the same arithmetic.

   Three lenses share one window [i0, i1] and one drill path (group > asset class >
   holding): over time (stacked layers), map (sized by worth, inked by return) and
   ledger (one ruled row per holding). The page on the right is for the selected thing.

   ponytail: plain JS driving the DOM, ported from the approved concept so the design
   could be judged on real data quickly. Convert to typed React components once the
   design is settled; the arithmetic (tree, stats, rankings) is the part worth keeping. */
const echarts = window.echarts

const SERIF = '"Source Serif 4", Georgia, serif'
const RANGES = ['1W', '1M', '3M', '6M', 'YTD', '1Y', '3Y', 'Max']
const usd = (v) => '$' + Math.round(Math.abs(v)).toLocaleString('en-US')
const sgn = (v) => (v < 0 ? '−' : '+') + usd(v)
const pct = (v) => (Number.isFinite(v) ? (v < 0 ? '−' : '+') + Math.abs(v * 100).toFixed(1) + '%' : 'at mark')
const arrow = (v) => (v < 0 ? '▼' : '▲')
const short = (v) => (v < 0 ? '−' : '') + '$' + (Math.abs(v) >= 1e6 ? (Math.abs(v) / 1e6).toFixed(2) + 'M' : Math.round(Math.abs(v) / 1e3) + 'k')
const dfmt = (ts) => new Date(ts).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' })
const tone = (v) => (v < 0 ? 'a-down' : 'a-up')
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])
const share = (part, whole) => (whole ? Math.round((part / whole) * 100) + '%' : '')
function mix(a, b, t) {
  const h = (x) => [1, 3, 5].map((i) => parseInt(x.slice(i, i + 2), 16))
  const A = h(a), B = h(b)
  return '#' + A.map((v, i) => Math.round(v + (B[i] - v) * t).toString(16).padStart(2, '0')).join('')
}

/* Payload -> tree. A class no group claims becomes its own top-level row: nothing is dropped. */
function buildTree(data) {
  const N = data.days.length
  const dates = data.days.map((d) => new Date(d + 'T12:00:00').getTime())
  const byId = {}
  const root = { id: 'all', name: 'All holdings', kids: [], parent: null, depth: 0 }
  byId.all = root
  const groupOf = {}
  for (const [g, classes] of Object.entries(data.allocation_groups ?? {})) for (const c of classes) groupOf[c] = g
  const child = (parent, id, name) => {
    if (!byId[id]) { byId[id] = { id, name, kids: [], parent, depth: parent.depth + 1 }; parent.kids.push(byId[id]) }
    return byId[id]
  }
  const leaves = data.holdings.map((h) => {
    const g = child(root, 'g:' + (groupOf[h.class] ?? h.class), groupOf[h.class] ?? h.class)
    const cls = child(g, 'c:' + h.class, h.class)
    const leaf = { id: 'h:' + h.name, name: h.name, parent: cls, depth: 3, kind: h.kind, val: h.val, cum: h.moved, cost: h.cost, cov: h.cost ? h.val : null, ev: h.events, from: h.partial_from }
    byId[leaf.id] = leaf
    cls.kids.push(leaf)
    return leaf
  })
  ;(function sum(n) {
    if (!n.kids) return
    n.kids.forEach(sum)
    n.val = new Array(N).fill(0); n.cum = new Array(N).fill(0)
    // What it cost is on record for some holdings only. A parent carries the cost of those,
    // and `cov`: what those same holdings are worth, so a gain compares like with like.
    const some = n.kids.some((k) => k.cost)
    n.cost = some ? new Array(N).fill(0) : null
    n.cov = some ? new Array(N).fill(0) : null
    for (const k of n.kids) for (let i = 0; i < N; i++) { n.val[i] += k.val[i]; n.cum[i] += k.cum[i]; if (k.cost) { n.cost[i] += k.cost[i]; n.cov[i] += k.cov[i] } }
  })(root)
  return { N, dates, byId, root, leaves }
}

/* What a node did between two days. Market move is the change that money in or out does not explain. */
function stats(n, i0, i1) {
  const v0 = n.val[i0], v1 = n.val[i1], moved = n.cum[i1] - n.cum[i0], chg = v1 - v0, mk = chg - moved
  const den = v0 + Math.max(moved, 0), marked = !n.kids && n.kind !== 'priced'
  const cost = n.cost ? n.cost[i1] : null, cov = n.cov ? n.cov[i1] : null
  return { v0, v1, chg, moved, mk, ret: den > 1 && !marked ? mk / den : NaN, cost, cov, gain: cost ? cov - cost : null }
}

/* The sentence a reader wants first: how much, and what did it. */
function headline(root, leaves, i0, i1) {
  const s = stats(root, i0, i1)
  if (!Number.isFinite(s.ret) || Math.abs(s.mk) < 1) return 'Nothing moved in this window.'
  const down = s.mk < 0, side = (x) => (down ? Math.min(x, 0) : Math.max(x, 0))
  const total = leaves.reduce((t, l) => t + side(stats(l, i0, i1).mk), 0)
  const top = (nodes) => nodes.map((n) => [n, side(stats(n, i0, i1).mk)]).sort((a, b) => Math.abs(b[1]) - Math.abs(a[1]))[0]
  const [g, gm] = top(root.kids), [l, lm] = top(leaves)
  const word = down ? 'fall' : 'rise'
  return `${down ? 'Down' : 'Up'} ${Math.abs(s.ret * 100).toFixed(1)}% in this window, ${sgn(s.mk)} from the market. `
    + `${g.name} is ${share(gm, total)} of the ${word}; ${l.name} alone is ${share(lm, total)}.`
}

function mountAtlas(el, data, previous = {}) {
  const { N, dates, byId, root, leaves } = buildTree(data)
  const RM = matchMedia('(prefers-reduced-motion: reduce)').matches
  const css = (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim()
  const T = { bg: css('--bg-base'), sunken: css('--bg-sunken'), ink: css('--ink'), ink2: css('--ink-2'), ink3: css('--ink-3'), faint: css('--ink-faint'), line: css('--line'), strong: css('--line-strong'), neg: css('--neg'), pos: css('--pos'), grid: css('--chart-grid'), sans: css('--font-sans'), cat: [2, 3, 4, 1, 6, 7, 5].map((i) => css('--cat-' + i)) }
  const tip = () => ({ backgroundColor: T.bg, borderColor: T.strong, borderWidth: 1, padding: [8, 12], textStyle: { color: T.ink, fontFamily: T.sans, fontSize: 13 }, extraCssText: 'box-shadow:none;border-radius:3px;' })
  const anim = () => ({ animation: !RM, animationDuration: 500, animationDurationUpdate: 550, animationEasingUpdate: 'cubicOut' })
  const fig = (text) => `<span style="float:right;margin-left:24px;font-family:${SERIF}">${text}</span>`
  const idxFrom = (ts) => { let lo = 0, hi = N - 1; while (lo < hi) { const m = (lo + hi) >> 1; if (dates[m] < ts) lo = m + 1; else hi = m } return lo }
  const rangeWin = (r) => {
    const d = new Date(dates[N - 1])
    if (r === 'Max') return [0, N - 1]
    if (r === '1W') return [Math.max(0, N - 6), N - 1]
    if (r === 'YTD') d.setMonth(0, 1); else if (r.endsWith('Y')) d.setFullYear(d.getFullYear() - parseInt(r, 10)); else d.setMonth(d.getMonth() - parseInt(r, 10))
    return [Math.max(0, idxFrom(d.getTime()) - 1), N - 1]
  }
  // The lens can be named in the address (?lens=map), and so can the thing whose page is open
  // (?open=h:VTI), so a view can be bookmarked or opened directly.
  const asked = new URLSearchParams(location.search).get('lens')
  const S = { lens: ['strata', 'map', 'ledger'].includes(asked) ? asked : 'strata', range: '1M', cur: root, sel: byId[new URLSearchParams(location.search).get('open')] ?? root, win: rangeWin('1M'), asof: N - 1, axis: null, open: new Set(root.kids.map((k) => k.id)), sort: 'mk', play: null }

  Object.assign(S, { ...previous, cur: byId[previous.cur] ?? S.cur, sel: byId[previous.sel] ?? S.sel })

  el.innerHTML = `
    <div class="a-head">
      <nav class="a-tabs" data-role="lens" aria-label="Lens"><button data-lens="strata">Over time</button><button data-lens="map">Map</button><button data-lens="ledger">Ledger</button></nav>
      <span class="a-spacer"></span>
      <nav class="a-tabs a-small" data-role="range" aria-label="Time frame">${RANGES.map((r) => `<button data-range="${r}">${r}</button>`).join('')}</nav>
    </div>
    <div class="a-crumbs"></div>
    <p class="a-headline"></p>
    <div class="a-strip"></div>
    <div class="a-main">
      <div class="a-lens">
        <section data-lens="strata">
          <p class="a-note">The bar above the chart is the whole history: drag its handles to choose the window, and every figure follows. Click a layer, or its name, to see what it is made of.</p>
          <div class="a-inside"></div>
          <div class="a-chart a-strata"></div>
          <div class="a-two">
            <div><div class="a-subhead">Biggest moves in dollars <span>market move, largest fall first</span></div><div class="a-chart a-rank-usd"></div></div>
            <div><div class="a-subhead">Biggest moves in percent <span>holdings worth at least 0.2% of this view</span></div><div class="a-chart a-rank-pct"></div></div>
          </div>
        </section>
        <section data-lens="map" hidden>
          <p class="a-note">Each plot is sized by what it is worth and inked by how it did since the start of the window. Click a plot to read its page; drag the date to watch the map change.</p>
          <div class="a-chart a-map"></div>
          <div class="a-scrub"><button data-play>Play</button><label>As of <input type="range" min="0" max="1" value="1" aria-label="As of"></label><span class="a-fig a-asof"></span></div>
        </section>
        <section data-lens="ledger" hidden>
          <p class="a-note">Every holding on one ruled page. Click a heading to sort, a name to read its page, the arrow to open a row.</p>
          <div class="a-tablewrap"><table class="a-ledger"></table></div>
        </section>
      </div>
      <aside class="a-page"></aside>
    </div>
    <p class="a-foot"></p>`
  const $ = (s) => el.querySelector(s)
  const charts = {}, shown = {}
  const chart = (sel) => (charts[sel] ??= echarts.init($(sel), null, { renderer: 'canvas' }))
  const fresh = (sel) => { const f = shown[sel] !== S.cur; shown[sel] = S.cur; return f }
  const st = (n) => stats(n, S.win[0], S.win[1])
  const below = (n) => (n.kids ? n.kids.flatMap(below) : [n])
  const day = (d) => new Date(d + 'T12:00:00').getTime()

  function renderHead() {
    const [i0, i1] = S.win, s = st(S.cur), path = []
    for (let n = S.cur; n; n = n.parent) path.unshift(n)
    $('.a-crumbs').innerHTML = path.map((n, i) => (i === path.length - 1 ? `<b>${esc(n.name)}</b>` : `<button data-go="${esc(n.id)}">${esc(n.name)}</button> ›`)).join(' ')
      + `<span class="a-when">${dfmt(dates[i0])} to ${dfmt(dates[i1])}</span>`
    const under = below(S.cur)
    $('.a-headline').textContent = headline(S.cur, under, i0, i1)
    const worst = under.map((l) => [l, st(l).mk]).sort((a, b) => a[1] - b[1])[0]
    const kind = S.cur.depth === 2 ? ' holdings' : S.cur.depth === 1 ? ' asset classes' : ' groups'
    $('.a-strip').innerHTML = `
      <div><div class="a-lab">Worth</div><div class="a-fig">${usd(s.v1)}</div><div class="a-cap">${S.cur.kids.length}${kind}, ${under.length} holdings</div></div>
      <div><div class="a-lab">Change in this window</div><div class="a-fig ${tone(s.chg)}">${sgn(s.chg)}</div><div class="a-cap">market ${sgn(s.mk)} · money moved ${sgn(s.moved)}</div></div>
      <div><div class="a-lab">Return in this window</div><div class="a-fig ${tone(s.ret)}">${arrow(s.ret)} ${pct(s.ret)}</div><div class="a-cap">market move over what was invested</div></div>
      <div><div class="a-lab">Hardest hit</div><div class="a-fig ${tone(worst[1])}">${sgn(worst[1])}</div><div class="a-cap"><button data-sel="${esc(worst[0].id)}">${esc(worst[0].name)}</button> ${pct(st(worst[0]).ret)}</div></div>`
    el.querySelectorAll('[data-role="range"] button').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.range === S.range)))
    el.querySelectorAll('[data-role="lens"] button').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.lens === S.lens)))
  }

  /* ---- over time ---- */
  function strataKids() {
    const k = S.cur.kids.map((n, j) => ({ n, j }))
    if (k.length <= 6) return k
    const top = [...k].sort((a, b) => b.n.val[N - 1] - a.n.val[N - 1]).slice(0, 6)
    const rest = k.filter((x) => !top.includes(x)), other = { id: 'other', name: `Other (${rest.length})`, val: new Array(N).fill(0) }
    for (const { n } of rest) for (let i = 0; i < N; i++) other.val[i] += n.val[i]
    return [...top.sort((a, b) => a.j - b.j).map((t, j) => ({ n: t.n, j })), { n: other, j: 6 }]
  }
  const pairs = (n) => dates.map((d, i) => [d, n.val[i]])
  function buildStrata() {
    const c = chart('.a-strata'), kids = strataKids(), narrow = c.getWidth() < 620
    const zoom = { filterMode: 'none', startValue: dates[S.win[0]], endValue: dates[S.win[1]] }
    const series = kids.map(({ n, j }) => ({ id: n.id, name: n.name, type: 'line', stack: 'all', symbol: 'none', triggerLineEvent: true, universalTransition: { enabled: true },
      lineStyle: { width: 1, color: T.bg }, areaStyle: { color: T.cat[j], opacity: 0.94 }, itemStyle: { color: T.cat[j] }, emphasis: { focus: 'series' },
      endLabel: { show: !narrow, formatter: () => n.name, color: T.ink2, fontFamily: T.sans, fontSize: 13, distance: 10 }, labelLayout: { moveOverlap: 'shiftY' }, data: pairs(n) }))
    if (S.cur === root && data.recorded?.length) series.push({ id: 'recorded', name: 'Recorded month-end balance', type: 'line', symbol: 'circle', symbolSize: 5, z: 6,
      lineStyle: { width: 1.5, type: [5, 4], color: T.ink }, itemStyle: { color: T.ink },
      endLabel: { show: !narrow, formatter: 'Recorded balance', color: T.ink, fontFamily: T.sans, fontSize: 12, distance: 10 }, data: data.recorded.map(([d, v]) => [new Date(d + 'T12:00:00').getTime(), v]) })
    $('.a-inside').innerHTML = S.cur.kids.some((k) => k.kids)
      ? 'Go inside: ' + S.cur.kids.filter((k) => k.kids).map((k) => `<button data-go="${esc(k.id)}">${esc(k.name)}</button>`).join(' · ')
      : 'These are single holdings: click one for its page.'
    c.setOption({ ...anim(), textStyle: { fontFamily: T.sans }, grid: { left: narrow ? 50 : 62, right: narrow ? 10 : 178, top: 52, bottom: 26 },
      xAxis: { type: 'time', min: dates[0], max: dates[N - 1], axisLine: { lineStyle: { color: T.strong } }, axisLabel: { color: T.ink3, fontSize: 12 }, splitLine: { show: false } },
      yAxis: { type: 'value', axisLabel: { color: T.ink3, fontSize: 12, formatter: short }, splitLine: { lineStyle: { color: T.grid } } },
      tooltip: { trigger: 'axis', ...tip(), axisPointer: { type: 'line', lineStyle: { color: T.ink, width: 1 } },
        formatter(ps) {
          const rows = ps.filter((p) => p.seriesId !== 'recorded' && p.value[1] > 0).sort((a, b) => b.value[1] - a.value[1]), tot = rows.reduce((t, p) => t + p.value[1], 0)
          return `<b>${dfmt(ps[0].value[0])}</b><br>` + rows.map((p) => `${p.marker} ${esc(p.seriesName)} ${fig(usd(p.value[1]))}`).join('<br>') + `<br><span style="color:${T.ink3}">Together</span> ${fig(usd(tot))}`
        } },
      dataZoom: [{ type: 'inside', disabled: narrow, ...zoom },
        { type: 'slider', ...zoom, height: 22, top: 6, borderColor: T.line, backgroundColor: 'transparent', fillerColor: T.sunken, handleStyle: { color: T.ink, borderColor: T.ink }, moveHandleStyle: { color: T.strong },
          dataBackground: { lineStyle: { color: T.strong }, areaStyle: { color: T.line } }, selectedDataBackground: { lineStyle: { color: T.ink }, areaStyle: { color: T.faint } }, textStyle: { color: T.ink3, fontSize: 11 }, labelFormatter: (v) => dfmt(v) }],
      series }, { replaceMerge: ['series'] })
  }
  function buildRank(sel, rows, value, label) {
    const c = chart(sel), narrow = c.getWidth() < 420, pad = narrow ? 70 : 132
    c.setOption({ ...anim(), textStyle: { fontFamily: T.sans }, grid: { left: 4, right: pad, top: 2, bottom: 20, containLabel: true },
      xAxis: { type: 'value', axisLabel: { color: T.ink3, fontSize: 11, formatter: value === 'ret' ? (v) => (v * 100).toFixed(0) + '%' : short, hideOverlap: true }, splitLine: { lineStyle: { color: T.grid } } },
      yAxis: { type: 'category', inverse: true, data: rows.map((r) => r.n.name), axisLine: { lineStyle: { color: T.strong } }, axisTick: { show: false }, axisLabel: { color: T.ink, fontSize: 13, fontWeight: 500, width: narrow ? 84 : 128, overflow: 'truncate' } },
      tooltip: { trigger: 'axis', axisPointer: { type: 'shadow', shadowStyle: { color: T.sunken } }, ...tip(),
        formatter(ps) { const r = rows[ps[0].dataIndex]; return `<b>${esc(r.n.name)}</b> <span style="color:${T.ink3}">${esc(r.n.parent.name)}</span><br>Market move ${fig(sgn(r.s.mk) + ' (' + pct(r.s.ret) + ')')}<br>Money moved ${fig(sgn(r.s.moved))}<br>Worth now ${fig(usd(r.s.v1))}` } },
      series: [{ type: 'bar', barMaxWidth: 14, data: rows.map((r) => ({ value: r.s[value], id: r.n.id, itemStyle: { color: r.s.mk < 0 ? T.neg : T.pos, borderRadius: 1 } })),
        label: { show: true, position: 'right', fontFamily: SERIF, fontSize: 14, color: T.ink, formatter: (p) => label(rows[p.dataIndex].s) },
        labelLayout() { return { x: c.getWidth() - pad + 6, align: 'left' } } }] }, fresh(sel))
  }
  function buildRanks() {
    const all = below(S.cur).map((n) => ({ n, s: st(n) })), floor = 0.002 * S.cur.val[S.win[1]]
    const byUsd = [...all].sort((a, b) => Math.abs(b.s.mk) - Math.abs(a.s.mk)).slice(0, 9).sort((a, b) => a.s.mk - b.s.mk)
    const byPct = all.filter((r) => Number.isFinite(r.s.ret) && r.s.v1 >= floor).sort((a, b) => Math.abs(b.s.ret) - Math.abs(a.s.ret)).slice(0, 9).sort((a, b) => a.s.ret - b.s.ret)
    buildRank('.a-rank-usd', byUsd, 'mk', (s) => `${sgn(s.mk)}  ${pct(s.ret)}`)
    buildRank('.a-rank-pct', byPct, 'ret', (s) => `${arrow(s.ret)} ${pct(s.ret)}  ${sgn(s.mk)}`)
  }

  /* ---- map ---- */
  const heat = (r) => (Number.isFinite(r) ? mix(T.sunken, r < 0 ? T.neg : T.pos, 0.14 + 0.5 * Math.min(Math.abs(r) / 0.15, 1)) : T.sunken)
  function tnode(n, i0, ia) {
    const s = stats(n, i0, ia), o = { name: n.name, id: n.id, value: Math.max(n.val[ia], 1), ret: s.ret, mk: s.mk, cost: s.cost, gain: s.gain }
    if (n.kids) { o.children = n.kids.map((k) => tnode(k, i0, ia)); o.itemStyle = { color: T.bg } } else o.itemStyle = { color: heat(s.ret) }
    return o
  }
  function buildMap() {
    const i0 = S.win[0], ia = Math.min(Math.max(S.asof, i0 + 1), S.win[1]), c = chart('.a-map'), slider = $('.a-scrub input')
    slider.min = i0 + 1; slider.max = S.win[1]; slider.value = ia; $('.a-asof').textContent = dfmt(dates[ia])
    const did = (p) => (Number.isFinite(p.data.ret) ? arrow(p.data.ret) + ' ' + pct(p.data.ret) : 'at mark')
    c.setOption({ ...anim(), animationDurationUpdate: S.play ? 120 : 450, textStyle: { fontFamily: T.sans },
      tooltip: { ...tip(), formatter: (p) => `<b>${esc(p.name)}</b><br>Worth ${fig(usd(p.value))}<br>Market move ${fig(sgn(p.data.mk) + ' (' + pct(p.data.ret) + ')')}`
        + (p.data.cost ? `<br>Paid ${fig(usd(p.data.cost))}<br>Gain ${fig(sgn(p.data.gain) + ' (' + pct(p.data.gain / p.data.cost) + ')')}` : '') },
      series: [{ type: 'treemap', left: 0, right: 0, top: 0, bottom: 0, roam: false, nodeClick: false, breadcrumb: { show: false }, sort: 'desc',
        label: { show: true, formatter: (p) => `{n|${p.name}}\n{v|${usd(p.value)}}  {c|${did(p)}}`, overflow: 'truncate', padding: [6, 8], rich: { n: { fontSize: 14, fontWeight: 600, color: T.ink, lineHeight: 20 }, v: { fontFamily: SERIF, fontSize: 15, color: T.ink, lineHeight: 20 }, c: { fontSize: 13, color: T.ink } } },
        upperLabel: { show: true, height: 26, color: T.ink, fontSize: 13, fontWeight: 600, formatter: (p) => `${p.name}   ${usd(p.value)}   ${Number.isFinite(p.data.ret) ? did(p) : ''}` },
        itemStyle: { borderColor: T.bg },
        levels: [{ itemStyle: { borderWidth: 0, gapWidth: 10 }, upperLabel: { show: false } }, { itemStyle: { borderColor: T.bg, borderWidth: 0, gapWidth: 6 } }, { itemStyle: { borderColor: T.bg, borderWidth: 0, gapWidth: 2 } }, { itemStyle: { gapWidth: 2 } }],
        data: S.cur.kids.map((k) => tnode(k, i0, ia)) }] }, fresh('.a-map'))
  }

  /* ---- ledger ---- */
  const COLS = [['val', 'Worth'], ['wt', 'Share'], ['chg', 'Change'], ['ret', 'Return'], ['mk', 'Market move'], ['moved', 'Money moved'], ['cost', 'Paid'], ['gain', 'Gain']]
  function spark(n, i0, i1, down) {
    const w = 100, h = 26, step = Math.max(1, Math.floor((i1 - i0) / 60)), pts = []
    for (let i = i0; i < i1; i += step) pts.push(n.val[i])
    pts.push(n.val[i1])
    const lo = Math.min(...pts), hi = Math.max(...pts), y = (v) => (hi > lo ? h - 3 - ((v - lo) / (hi - lo)) * (h - 6) : h / 2).toFixed(1), x = (i) => ((i / Math.max(pts.length - 1, 1)) * (w - 6) + 1).toFixed(1)
    return `<svg class="a-spark" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="trend"><polyline fill="none" stroke="var(--ink-2)" stroke-width="1.5" stroke-linejoin="round" points="${pts.map((v, i) => x(i) + ',' + y(v)).join(' ')}"/><circle cx="${x(pts.length - 1)}" cy="${y(pts[pts.length - 1])}" r="2.5" fill="var(${down ? '--neg' : '--pos'})"/></svg>`
  }
  function buildLedger() {
    const [i0, i1] = S.win, total = S.cur.val[i1] || 1, out = []
    const key = (n) => { const s = st(n); return { val: -s.v1, wt: -s.v1, chg: s.chg, ret: Number.isFinite(s.ret) ? s.ret : 9, mk: s.mk, moved: -Math.abs(s.moved), cost: s.cost == null ? 1 : -s.cost, gain: s.gain == null ? Infinity : s.gain }[S.sort] }
    ;(function walk(n, d) { [...n.kids].sort((a, b) => key(a) - key(b)).forEach((k) => { out.push([k, d]); if (k.kids && S.open.has(k.id)) walk(k, d + 1) }) })(S.cur, 0)
    const maxMk = Math.max(...out.map(([n]) => Math.abs(st(n).mk)), 1)
    $('.a-ledger').innerHTML = `<thead><tr><th>Holding</th><th>Trend</th>${COLS.map(([k, l]) => `<th><button data-sort="${k}" aria-pressed="${S.sort === k}">${l}</button></th>`).join('')}</tr></thead><tbody>`
      + out.map(([n, d]) => {
        const s = st(n), w = (Math.abs(s.mk) / maxMk) * 50
        return `<tr class="a-d${d}${n === S.sel ? ' a-sel' : ''}"><td><div class="a-nm" style="padding-left:${d * 18}px"><button class="a-tw" data-open="${esc(n.id)}" aria-expanded="${S.open.has(n.id)}" aria-label="Open ${esc(n.name)}"${n.kids ? '' : ' disabled'}>▶</button><button data-sel="${esc(n.id)}">${esc(n.name)}</button></div></td>
          <td>${spark(n, i0, i1, s.chg < 0)}</td><td class="a-fig">${usd(s.v1)}</td><td class="a-fig">${((s.v1 / total) * 100).toFixed(1)}%</td>
          <td class="a-fig ${tone(s.chg)}">${sgn(s.chg)}</td><td class="a-fig ${Number.isFinite(s.ret) ? tone(s.ret) : ''}">${Number.isFinite(s.ret) ? arrow(s.ret) + ' ' + pct(s.ret) : '<span class="a-dim">at mark</span>'}</td>
          <td><div class="a-nm a-end"><div class="a-bar"><i class="${s.mk < 0 ? 'n' : ''}" style="${s.mk < 0 ? `right:50%;width:${w}%` : `left:50%;width:${w}%`}"></i></div><span class="a-fig a-mk">${sgn(s.mk)}</span></div></td>
          <td class="a-fig">${Math.abs(s.moved) < 1 ? '<span class="a-dim">none</span>' : sgn(s.moved)}</td>
          <td class="a-fig">${s.cost == null ? '<span class="a-dim">not on record</span>' : usd(s.cost)}</td>
          <td class="a-fig ${s.gain == null ? '' : tone(s.gain)}">${s.gain == null ? '' : sgn(s.gain) + ' <span class="a-pc">' + pct(s.gain / s.cost) + '</span>'}</td></tr>`
      }).join('') + '</tbody>'
  }

  /* ---- the page for the selected thing ---- */
  function renderPage(quiet) {
    const n = S.sel, [i0, i1] = S.win, s = st(n), path = []
    // From zero when what you paid is on record, so both lines show; close up otherwise. A choice, once made, stays.
    const mode = S.axis ?? (n.cost ? 'zero' : 'detail')
    for (let a = n.parent; a; a = a.parent) path.unshift(a.name)
    let hi = -Infinity, lo = Infinity
    for (let i = i0; i <= i1; i++) { hi = Math.max(hi, n.val[i]); lo = Math.min(lo, n.val[i]) }
    const total = root.val[i1] || 1
    const inside = n.kids
      ? `<div class="a-subhead">Inside this</div><div class="a-list">` + [...n.kids].sort((a, b) => b.val[i1] - a.val[i1]).map((k) => { const ks = st(k); return `<div class="a-row"><button data-sel="${esc(k.id)}">${esc(k.name)}</button><span class="a-fig">${usd(ks.v1)}</span><span class="a-fig ${Number.isFinite(ks.ret) ? tone(ks.ret) : ''}">${Number.isFinite(ks.ret) ? arrow(ks.ret) + ' ' + pct(ks.ret) : '<span class="a-dim">at mark</span>'}</span></div>` }).join('') + '</div>'
      : `<div class="a-subhead">Trades on record <span>${n.kind !== 'priced' ? 'valued at its last recorded balance, so it shows no market return' : n.ev.length ? `${n.ev.length} since ${dfmt(day(n.ev[0].d))}, in every account; a move between your own accounts shows as shares in or out` : ''}</span></div><div class="a-list a-trades">`
        + ([...n.ev].reverse().map((e) => `<div class="a-row a-ev"><span class="a-dim">${dfmt(day(e.d))}</span><span>${esc(e.type)}</span><span class="a-dim">${e.units.toLocaleString('en-US', { maximumFractionDigits: 2 })}${e.price ? ' at ' + usd(e.price) : ''}<br><span class="a-acct">${esc(e.account)}</span></span><span class="a-fig">${e.price ? (e.buy ? '' : '−') + usd(e.units * e.price) : ''}</span></div>`).join('') || '<div class="a-row"><span class="a-dim">No trades on record for it.</span></div>') + '</div>'
    for (const k of ['.a-pagechart', '.a-days']) if (charts[k]) { charts[k].dispose(); delete charts[k] }
    $('.a-page').innerHTML = `<div class="a-path">${path.length ? esc(path.join(' › ')) : 'The whole book'}</div>
      <h2>${esc(n.name)}${n.kids && n !== S.cur ? ` <button data-go="${esc(n.id)}">Go inside →</button>` : ''}</h2>
      <div class="a-kpis"><div><div class="a-lab">Worth</div><div class="a-fig">${usd(s.v1)}</div><div class="a-cap">${((s.v1 / total) * 100).toFixed(1)}% of all holdings</div></div>
        <div><div class="a-lab">This window</div><div class="a-fig ${tone(s.mk)}">${sgn(s.mk)}</div><div class="a-cap">${Number.isFinite(s.ret) ? arrow(s.ret) + ' ' + pct(s.ret) + ' market move' : 'valued at mark'}</div></div>
        <div><div class="a-lab">High in window</div><div class="a-fig">${usd(hi)}</div><div class="a-cap">${hi > 0 ? pct(s.v1 / hi - 1) + ' from the high' : ''}</div></div>
        <div><div class="a-lab">What you paid</div><div class="a-fig${s.cost == null ? ' a-none' : ''}">${s.cost == null ? 'Not on record' : usd(s.cost)}</div><div class="a-cap">${s.cost == null ? (n.kids ? 'nothing here has a cost on record' : 'the broker reports no cost for it') : `<span class="${tone(s.gain)}">${sgn(s.gain)} gain, ${pct(s.gain / s.cost)}</span>${s.cov < s.v1 * 0.98 ? ` on the ${share(s.cov, s.v1)} with a cost on record` : ''}`}</div></div></div>
      <div class="a-subhead">Worth${n.cost ? ' and what you paid' : ''} <span class="a-tabs a-small"><button data-axis="detail" aria-pressed="${mode === 'detail'}">Close up</button><button data-axis="zero" aria-pressed="${mode === 'zero'}">From zero</button></span><span class="a-axisnote"></span></div>
      <div class="a-chart a-pagechart"></div>
      <div class="a-subhead">Day by day <span class="a-daynote"></span></div><div class="a-chart a-days"></div>${inside}`
    const ev = (n.ev || []).filter((e) => e.here && e.i != null && e.i >= i0 && e.i <= i1 && /^(Buy|Sell|Shares)/.test(e.type)), slice = (arr) => { const o = []; for (let i = i0; i <= i1; i++) o.push([dates[i], arr[i]]); return o }
    const off = quiet ? { animation: false } : {}
    // The side chart has two scales. Close up fits the worth line, so small moves read; the left axis is
    // dollars and the right is percent since the window opened. From zero shows the whole of it, with
    // what you paid. Close up says so when the cost line is out of view, rather than hiding that.
    let pmax = 0, pmin = Infinity
    if (n.cost) for (let i = i0; i <= i1; i++) { pmax = Math.max(pmax, n.cost[i]); pmin = Math.min(pmin, n.cost[i]) }
    const pad = Math.max((hi - lo) * 0.08, hi * 0.004), zero = mode === 'zero'
    const paidShown = n.cost && (zero || (pmin >= lo - pad * 4 && pmax <= hi + pad * 4))
    const yLo = zero ? 0 : Math.max(0, Math.min(lo, paidShown ? pmin : lo) - pad), yHi = zero ? Math.max(hi, pmax) * 1.05 : Math.max(hi, paidShown ? pmax : hi) + pad
    const base = n.val[i0]
    $('.a-axisnote').textContent = zero ? '' : n.cost && !paidShown ? `paid ${usd(s.cost)} is off this scale; From zero shows it` : `axis starts at ${short(yLo)}, not zero`
    const lines = [{ name: 'Worth', type: 'line', symbol: 'none', lineStyle: { width: 2, color: T.ink }, itemStyle: { color: T.ink }, areaStyle: zero ? { color: T.sunken, opacity: 0.7 } : undefined, data: slice(n.val) }]
    if (paidShown) lines.push({ name: 'What you paid', type: 'line', step: 'end', symbol: 'none', lineStyle: { width: 1.5, type: [5, 4], color: T.ink3 }, itemStyle: { color: T.ink3 }, data: slice(n.cost), endLabel: { show: true, formatter: 'Paid', color: T.ink3, fontSize: 12, fontFamily: T.sans, distance: 4 } })
    lines.push({ name: 'In', type: 'scatter', symbol: 'triangle', symbolSize: 10, itemStyle: { color: T.ink, borderColor: T.bg, borderWidth: 1.5 }, data: ev.filter((e) => e.buy).map((e) => [dates[e.i], n.val[e.i]]), z: 5 },
      { name: 'Out', type: 'scatter', symbol: 'triangle', symbolRotate: 180, symbolSize: 10, itemStyle: { color: T.bg, borderColor: T.ink, borderWidth: 1.5 }, data: ev.filter((e) => !e.buy).map((e) => [dates[e.i], n.val[e.i]]), z: 5 })
    const ticks = { min: yLo, max: yHi, interval: (yHi - yLo) / 4 }
    chart('.a-pagechart').setOption({ ...anim(), ...off, textStyle: { fontFamily: T.sans }, grid: { left: 58, right: 52, top: 10, bottom: 24 },
      xAxis: { type: 'time', axisLine: { lineStyle: { color: T.strong } }, axisLabel: { color: T.ink3, fontSize: 11, hideOverlap: true }, splitLine: { show: false } },
      yAxis: [{ type: 'value', ...ticks, axisLabel: { color: T.ink3, fontSize: 11, formatter: short }, splitLine: { lineStyle: { color: T.grid } } },
        { type: 'value', ...ticks, position: 'right', show: base > 0, axisLine: { show: false }, splitLine: { show: false }, axisLabel: { color: T.ink3, fontSize: 11, formatter: (v) => pct(v / base - 1).replace('.0%', '%') } }],
      tooltip: { trigger: 'axis', ...tip(), formatter: (ps) => `<b>${dfmt(ps[0].value[0])}</b><br>` + ps.filter((p) => p.seriesType === 'line').map((p) => `${esc(p.seriesName)} ${fig(usd(p.value[1]))}`).join('<br>') },
      series: lines }, true)
    // Day by day: the market move of each day, or of each run of days when the window is long.
    const span = i1 - i0, size = Math.max(1, Math.ceil(span / 44)), bars = []
    for (let a = i0; a < i1; a += size) { const b = Math.min(a + size, i1), m = n.val[b] - n.val[a] - (n.cum[b] - n.cum[a]); bars.push({ value: [dates[b], m], itemStyle: { color: m < 0 ? T.neg : T.pos } }) }
    $('.a-daynote').textContent = size === 1 ? 'market move each day' : `market move per ${size} market days`
    chart('.a-days').setOption({ ...anim(), ...off, textStyle: { fontFamily: T.sans }, grid: { left: 54, right: 12, top: 6, bottom: 22 },
      xAxis: { type: 'category', data: bars.map((b) => b.value[0]), axisLine: { lineStyle: { color: T.strong } }, axisTick: { show: false }, axisLabel: { color: T.ink3, fontSize: 11, hideOverlap: true, formatter: (v) => new Date(+v).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' }) } },
      yAxis: { type: 'value', axisLabel: { color: T.ink3, fontSize: 11, formatter: short }, splitLine: { lineStyle: { color: T.grid } } },
      tooltip: { trigger: 'axis', axisPointer: { type: 'shadow', shadowStyle: { color: T.sunken } }, ...tip(), formatter: (ps) => `<b>${dfmt(+ps[0].name)}</b><br>Market move ${fig(sgn(ps[0].value))}` },
      series: [{ type: 'bar', barMaxWidth: 14, data: bars.map((b) => ({ value: b.value[1], itemStyle: b.itemStyle })) }] }, true)
  }

  function renderFoot() {
    const parts = [`Prices through ${dfmt(dates[N - 1])}`, data.trades_through ? `trades on record through ${dfmt(new Date(data.trades_through + 'T12:00:00').getTime())}` : null,
      'holdings you own today; positions sold since are not in this history', data.from_saved_copy ? `from a saved copy of ${data.saved_at}` : null,
      data.notes?.length ? `${data.notes.length} holdings start later than the first day, where their share history stops reconciling` : null]
    $('.a-foot').textContent = parts.filter(Boolean).join(' · ') + '.'
  }

  /* ---- wiring ---- */
  function renderLens(full) {
    el.querySelectorAll('.a-lens > section').forEach((s) => { s.hidden = s.dataset.lens !== S.lens })
    Object.values(charts).forEach((c) => c.resize())
    if (S.lens === 'strata') { if (full) buildStrata(); buildRanks() } else if (S.lens === 'map') buildMap(); else buildLedger()
  }
  const render = (full = true) => { renderHead(); renderLens(full); renderPage() }
  const select = (n) => { S.sel = n; renderPage(); if (S.lens === 'ledger') buildLedger() }
  function go(n) { if (!n.kids) return select(n); S.cur = n; S.sel = n; S.open = new Set(n.kids.map((k) => k.id)); render() }
  function stopPlay() { if (S.play) { clearInterval(S.play); S.play = null; $('[data-play]').textContent = 'Play' } }
  function setRange(r) {
    S.range = r; S.win = rangeWin(r); S.asof = N - 1; stopPlay()
    if (S.lens === 'strata') chart('.a-strata').dispatchAction({ type: 'dataZoom', startValue: dates[S.win[0]], endValue: dates[S.win[1]] })
    render(false)
  }
  const onClick = (e) => {
    const b = e.target.closest('button')
    if (!b || !el.contains(b)) return
    const d = b.dataset
    if (d.lens) { S.lens = d.lens; stopPlay(); render() }
    else if (d.range) setRange(d.range)
    else if (d.go) go(byId[d.go])
    else if (d.sel) select(byId[d.sel])
    else if (d.open) { if (S.open.has(d.open)) S.open.delete(d.open); else S.open.add(d.open); buildLedger() }
    else if (d.sort) { S.sort = d.sort; buildLedger() }
    else if (d.axis) { S.axis = d.axis; renderPage(true) }
    else if ('play' in d) {
      if (S.play) return stopPlay()
      const [i0, i1] = S.win, step = Math.max(1, Math.round((i1 - i0) / 70))
      S.asof = i0 + 1; b.textContent = 'Pause'
      S.play = setInterval(() => { S.asof = Math.min(i1, S.asof + step); buildMap(); if (S.asof >= i1) stopPlay() }, 130)
    }
  }
  el.addEventListener('click', onClick)
  $('.a-scrub input').addEventListener('input', (e) => { stopPlay(); S.asof = +e.target.value; buildMap() })

  let raf = 0
  chart('.a-strata').on('datazoom', () => {
    const z = chart('.a-strata').getOption().dataZoom[0], span = dates[N - 1] - dates[0]
    const zs = z.startValue != null ? +z.startValue : dates[0] + (span * z.start) / 100, ze = z.endValue != null ? +z.endValue : dates[0] + (span * z.end) / 100
    const a = idxFrom(zs), b = Math.min(N - 1, idxFrom(ze))
    if (b - a < 1 || (a === S.win[0] && b === S.win[1])) return
    S.win = [a, b]; S.range = RANGES.find((r) => { const w = rangeWin(r); return w[0] === a && w[1] === b }) || ''
    cancelAnimationFrame(raf); raf = requestAnimationFrame(() => { renderHead(); buildRanks(); renderPage(true) })
  })
  // A click anywhere in a layer goes inside it. The layer is found from where the click landed (the
  // day, then the running total up the stack), because a filled area does not report its own clicks.
  chart('.a-strata').getZr().on('click', (e) => {
    const c = chart('.a-strata'), at = [e.offsetX, e.offsetY]
    if (!c.containPixel('grid', at)) return
    const [x, y] = c.convertFromPixel('grid', at), i = Math.min(N - 1, idxFrom(x))
    let top = 0
    for (const { n } of strataKids()) { top += n.val[i]; if (y <= top) { if (byId[n.id]) go(n); return } }
  })
  for (const sel of ['.a-rank-usd', '.a-rank-pct']) chart(sel).on('click', (p) => { const n = p.data && byId[p.data.id]; if (n) select(n) })
  chart('.a-map').on('click', (p) => { const n = p.data && byId[p.data.id]; if (n) select(n) })
  chart('.a-map').on('dblclick', (p) => { const n = p.data && byId[p.data.id]; if (n) go(n.kids ? n : n.parent) })
  const onResize = () => Object.values(charts).forEach((c) => c.resize())
  addEventListener('resize', onResize)
  renderFoot(); render()

  return () => {
    stopPlay(); cancelAnimationFrame(raf)
    removeEventListener('resize', onResize); el.removeEventListener('click', onClick)
    Object.values(charts).forEach((c) => c.dispose())
    el.innerHTML = ''
    const { lens, range, cur, sel, win, asof, axis, open, sort } = S
    return { lens, range, cur: cur.id, sel: sel.id, win, asof, axis, open, sort }
  }
}

window.mountPortfolioAtlas = mountAtlas;
