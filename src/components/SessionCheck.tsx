import { useState } from 'react';
import { appError } from '../lib/api';
import { inspectSession, type DesktopKey, type DesktopStatus, type SessionReport } from '../lib/desktop-api';

const matches = {
  turn: '本轮指令与配置完全一致',
  message: '本轮开发者消息中找到完整指令',
  context: '此前上下文中有完整指令，本轮未单独记录',
  different: '本轮指令与配置不同',
  historical: '仅在旧上下文中找到',
  unknown: '未找到完整指令，暂时无法确认',
  unset: '未配置自定义指令',
};
const fields = [
  ['model_reasoning_effort', 'effort', '推理强度'],
  ['approval_policy', 'approval', '操作确认'],
  ['sandbox_mode', 'sandbox', '文件访问范围'],
] as const;
function when(time: number | string) {
  const d = new Date(time);
  return Number.isNaN(d.getTime()) ? '时间未知' : d.toLocaleString('zh-CN', { hour12: false });
}

export function SessionCheck({ status, disabled, valueLabel, perform }: {
  status: DesktopStatus;
  disabled: boolean;
  valueLabel: (key: DesktopKey, value: string | null) => string;
  perform: (message: string, task: () => Promise<void>) => Promise<void>;
}) {
  const [report, setReport] = useState<SessionReport | null>(null);
  const [error, setError] = useState('');
  const [id, setId] = useState('');
  const selected = report?.candidates.find(c => c.id === report.selected);
  const turn = report?.turn;
  const count = report?.candidates.filter(c => c.open).length ?? 0;
  const check = (session: string | null) => void perform('正在核对本地会话…', async () => {
    setError('');
    try {
      const next = await inspectSession(status, session);
      setReport(next);
      setId(next.selected ?? '');
    } catch (cause) {
      const detail = appError(cause);
      setReport(null);
      setError(detail.message + ' ' + detail.detail);
    }
  });
  return <div className="session-check">
    <div className="session-controls">
      <div><h3>会话生效检测</h3>
        <p className="desktop-scope">{report ? '检测于 ' + when(report.checked_at) : '仅在本机核对已保存的配置和会话记录。'}</p>
      </div>
      <button disabled={disabled} onClick={() => check(null)}>检测当前会话</button>
    </div>
    {error && <p className="desktop-warning" role="alert">{error}</p>}
    {(report || error) && <>
      {report && !selected && <p role="status" className="desktop-scope">{count > 1
        ? '桌面端打开了多个会话，请选择要核对的会话。'
        : report.candidates.length ? '未能唯一定位当前会话，可选择本地记录核对。' : '未发现会话记录。请核对目录，或在新会话中发送一条消息。'}</p>}
      <div className="session-picker">
        <select disabled={disabled} aria-label="选择本地会话" value={report?.selected ?? ''} onChange={e => check(e.target.value)}>
          <option value="" disabled>选择本地会话</option>
          {report?.candidates.map(item => <option key={item.id} value={item.id}>
            {item.open ? '已打开' : '本地记录'} · {item.project || '未知项目'} · {when(item.modified)} · {item.id.slice(-8)}
          </option>)}
        </select>
        <details><summary>通过会话 ID 核对</summary>
          <form onSubmit={e => { e.preventDefault(); check(id.trim()); }}>
            <input aria-label="会话 ID" value={id} onChange={e => setId(e.target.value)} placeholder="粘贴完整会话 ID" disabled={disabled} />
            <button disabled={!id.trim() || disabled}>核对会话</button>
          </form>
        </details>
      </div>
    </>}
    {selected && turn && <div className="session-result">
      <p className="desktop-scope">{report?.source === 'environment' ? '启动时指定的会话' : report?.source === 'only_open' ? '唯一打开的会话' :
        selected.open ? '所选会话已打开' : '仅核对本地记录，未确认正在运行'} · 最近一轮 {when(turn.timestamp)}</p>
      <dl className="desktop-checks">
        <div><dt>自定义指令</dt><dd className={['turn','message'].includes(turn.instruction) ? 'success' : 'muted'}>{matches[turn.instruction]}</dd></div>
        {fields.map(([key, field, label]) => {
          const config = status.settings.find(s => s.key === key);
          const actual = turn[field];
          const saved = config?.value;
          const different = actual && saved && saved !== actual;
          return <div key={field}><dt>{label}</dt><dd>
            {!actual ? '记录中未提供' : <>{valueLabel(key, actual)} <span className={different ? 'warning' : saved ? 'success' : 'muted'}>
              {different ? '与配置不同，已保存为' + valueLabel(key, saved) : saved ? '与配置一致' : '未设置默认值'}</span></>}
          </dd></div>;
        })}
      </dl>
      <p className="desktop-scope">结果来自本地记录，无法证明模型遵循了指令，也不代表云端任务。切换会话或发送新消息后请重新检测。</p>
    </div>}
  </div>;
}
