const profiles = [
  { name: '执行与验证', text: '先确认目标和现有约束。完成可执行的工作后，运行相关测试或检查。交付时说明实际改动、验证结果和仍未验证的部分，避免把计划当作已完成的工作。' },
  { name: '故障排查', text: '先复现问题并记录观察结果，区分事实和假设。针对根因做最小范围的修复，复测原问题和相关功能，并说明如何回退。' },
  { name: '代码审查', text: '按影响程度报告问题，标出文件、触发条件和可复现的证据。区分已确认的缺陷与建议，说明缺少的测试。' },
];

const start = '[Codex Guard · ';
const end = '[/Codex Guard]';
function parse(value: string | null) {
  const text = value ?? '';
  const at = text.indexOf(start);
  if (at < 0 && !text.includes(end)) return { base: value, selected: -1, conflict: false };
  const prefix = text.slice(0, at);
  const selected = profiles.findIndex(profile => block(profile) === text.slice(at));
  if (selected < 0 || (prefix && !prefix.endsWith('\n\n')) || prefix.includes(end)) {
    return { base: value, selected: -1, conflict: true };
  }
  return { base: prefix ? prefix.slice(0, -2) : null, selected, conflict: false };
}
function block(profile: typeof profiles[number]) {
  return start + profile.name + ']\n' + profile.text + '\n' + end;
}

export function InstructionProfile({ value, advanced, change }: {
  value: string | null; advanced: boolean; change: (next: string | null) => void;
}) {
  const { base, selected, conflict } = parse(value);
  return <div className="instruction-profile">
    <div className="session-controls">
      <label htmlFor="guard-profile">指令增强</label>
      <select id="guard-profile" disabled={advanced || conflict} value={selected} onChange={e => {
        const next = profiles[Number(e.target.value)];
        change(next ? (base === null ? '' : base + '\n\n') + block(next) : base);
      }}>
        <option value={-1}>{conflict ? '自定义内容' : '关闭'}</option>
        {profiles.map((profile, i) => <option value={i} key={profile.name}>{profile.name}</option>)}
      </select>
    </div>
    <p className="desktop-scope">{conflict ? '增强指令已手动编辑。为保留修改，请直接编辑下方文本。'
      : advanced ? '当前指令使用高级格式，无法自动追加。'
      : '附加到原有指令末尾，关闭时只移除所选预设。预览并保存后，在新会话发送消息，再检测会话。'}</p>
  </div>;
}
