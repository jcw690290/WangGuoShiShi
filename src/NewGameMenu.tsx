export function ModeSelection({ busy, scenarioName, roleplay, scenario, back }: {
  busy: boolean;
  scenarioName: string;
  roleplay: () => void;
  scenario: () => void;
  back: () => void;
}) {
  return <section className="launcher mode-selection" aria-labelledby="mode-title">
    <span className="mode-eyebrow">新游戏</span>
    <h1 id="mode-title">选择游戏模式</h1>
    <p className="mode-intro">以领袖之名，或以国家为笔，书写你的史诗。</p>
    <div className="mode-choices">
      <button type="button" className="menu-button mode-card" disabled={busy} onClick={roleplay} autoFocus>
        <span className="mode-card-heading"><strong>角色扮演</strong><span className="mode-badge">筹备中</span></span>
        <span className="mode-card-subtitle">国家领导人</span>
        <span className="mode-card-description">以一位国家领导人的身份，走入时代的风云。</span>
        <span className="mode-card-action">了解模式 ›</span>
      </button>
      <button type="button" className="menu-button mode-card" disabled={busy} onClick={scenario}>
        <span className="mode-card-heading"><strong>剧本模式</strong><span className="mode-badge">原有玩法</span></span>
        <span className="mode-card-subtitle">{scenarioName}</span>
        <span className="mode-card-description">选择国家，统筹经济、政治、科技、外交与战争。</span>
        <span className="mode-card-action">选择国家 ›</span>
      </button>
    </div>
    <button type="button" className="launcher-secondary" onClick={back}>返回主菜单</button>
  </section>;
}

export function RoleplayIntro({ back }: { back: () => void }) {
  return <section className="launcher mode-selection" aria-labelledby="roleplay-title">
    <span className="mode-eyebrow">角色扮演 · 国家领导人</span>
    <h1 id="roleplay-title">以领袖之名</h1>
    <p className="mode-intro">从一位国家领导人的视角，书写属于你的时代篇章。</p>
    <p className="mode-pending" role="status">角色扮演模式尚未开放，本次仅开放模式入口。你可以返回选择剧本模式，体验现有玩法。</p>
    <button type="button" className="menu-button" onClick={back} autoFocus>返回模式选择</button>
  </section>;
}
