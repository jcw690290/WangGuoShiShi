import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke, isTauri } from '@tauri-apps/api/core'
import './style.css'

type Summary = {
  smoke: boolean
  available: { id: string, version: string }[]
  session: { enabled: string[], completed_step: string, fault: unknown } | null
}
const counter = 'fixture.counter'
const observer = 'fixture.observer'
const list = () => invoke<Summary>('list_modules')
async function message(module_id: string, name: string, amount?: number) {
  const payload = amount === undefined ? {} : { amount }
  const result = await invoke<Record<string, unknown>>(name === 'add' ? 'dispatch' : 'query',
    { message: { module_id, name, schema: 1, payload } })
  if (!('Applied' in result)) throw result
  return result.Applied
}
const advance = () => invoke('step', { count: 1 })
const start = (enabled: boolean) => invoke('create_session', { observer: enabled })
const save = () => invoke('save_session')
const load = () => invoke('load_session')
const close = () => invoke('close_session')
async function inspect(enabled: string[]) {
  const value = await message(counter, 'value') as { value: number, sample: string | null }
  const summary = enabled.includes(observer)
    ? await message(observer, 'summary') as { changes: { step: string, value: number, seq: string }[], confirmations: string[] }
    : null
  return { ...value, summary }
}
function describe(e: unknown) {
  return e instanceof Error ? e.message : JSON.stringify(e, null, 2)
}

// Debug host only, with a separate file. Exercise the same calls as the controls.
async function smoke() {
  try {
    await start(false)
    const solo = await list()
    await start(true)
    await save()
    await message(counter, 'add', 7)
    const before = await inspect([counter, observer])
    await save()
    await close()
    await load()
    await advance()
    const first = await inspect([counter, observer])
    await advance()
    const second = await inspect([counter, observer])
    const status = await list()
    const passed = solo.session!.enabled.join() === counter && before.value === 7 && before.summary!.changes.length === 0 &&
      first.summary!.changes[0].value === 7 && first.summary!.changes[0].seq === '1' &&
      first.summary!.changes[0].step === '1' && first.summary!.confirmations.length === 0 &&
      second.summary!.confirmations[0] === '2' && status.session!.completed_step === '2'
    await close()
    await invoke('smoke_result', { passed, report: JSON.stringify({ before, first, second }) })
  } catch (e) {
    await invoke('smoke_result', { passed: false, report: describe(e) })
  }
}

function Lab() {
  const [info, setInfo] = useState<Summary>()
  const [busy, setBusy] = useState(true)
  const [enabled, setEnabled] = useState(true)
  const [amount, setAmount] = useState('7')
  const [data, setData] = useState<Awaited<ReturnType<typeof inspect>>>()
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  async function refresh() {
    const state = await list()
    setInfo(state)
    setData(state.session && !state.session.fault ? await inspect(state.session.enabled) : undefined)
    if (state.smoke) await smoke()
  }
  async function run(label: string, action?: () => Promise<unknown>) {
    setBusy(true)
    setNotice('')
    setError('')
    try {
      if (action) await action()
      setNotice(label)
    } catch (e) {
      setError(describe(e))
    } finally {
      try { await refresh() } catch (e) { setError(describe(e)) }
      setBusy(false)
    }
  }
  useEffect(() => { refresh().catch(e => setError(describe(e))).finally(() => setBusy(false)) }, [])
  const live = info?.session
  return <main>
    <header><div><small>王国史诗　/　KERNEL LAB　0.1</small><h1>内核验证</h1></div>
      <strong>{live ? live.fault ? '故障停止' : '运行中' : '未创建'}　·　步数 {live?.completed_step ?? '—'}</strong>
    </header>
    <section><h2>内建模块</h2>
      {info?.available.map(m => <details key={m.id}><summary>{m.id}　v{m.version}　{live?.enabled.includes(m.id) ? '已启用' : '未启用'}</summary><pre>{describe(m)}</pre></details>)}
      <fieldset disabled={busy}>
        <label><input type="checkbox" checked={enabled} onChange={e => setEnabled(e.target.checked)}/> 新会话启用观察者</label>
        <button onClick={() => run('已新建会话', () => start(enabled))}>新建会话</button>
        <button disabled={!data} onClick={() => run('已保存', save)}>保存</button>
        <button onClick={() => run('已读取', load)}>读取</button>
        <button disabled={!live} onClick={() => run('已关闭', close)}>关闭</button>
      </fieldset>
    </section>
    <section><h2>命令与查询</h2>
      <fieldset disabled={busy || !data}>
        <input aria-label="增加量" type="number" value={amount} onChange={e => setAmount(e.target.value)}/>
        <button disabled={!amount} onClick={() => run('命令已执行，事件等待下一步投递', () => message(counter, 'add', Number(amount)))}>增加</button>
        <button onClick={() => run('已推进一步', advance)}>推进一步</button>
        <button onClick={() => run('查询已刷新')}>查询</button>
      </fieldset>
      <p role="status">{busy ? '处理中…' : notice}</p>
      {(error || live?.fault) ? <pre role="alert">{error || describe(live!.fault)}</pre> : null}
      {data && <div className="grid"><article>计数值 <b>{data.value}</b><small>最近随机样本</small><pre>{data.sample ?? '—'}</pre></article>
        <article>观察记录<pre>{data.summary ? describe(data.summary) : '未启用'}</pre></article></div>}
    </section>
  </main>
}
createRoot(document.getElementById('root')!).render(isTauri() ? <Lab/> : <main>请在 Tauri 中运行 npm run lab。浏览器无法连接原生会话。</main>)
