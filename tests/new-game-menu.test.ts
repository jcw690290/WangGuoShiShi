import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { Children, isValidElement } from "react";
import type { ButtonHTMLAttributes, ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

// Node 的原生 TypeScript 测试运行器不解析 JSX，使用项目现有编译器加载纯展示组件。
const source = readFileSync(new URL("../src/NewGameMenu.tsx", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, { compilerOptions: {
  module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022,
} });
const compiled = { exports: {} };
new Function("require", "exports", outputText)(createRequire(import.meta.url), compiled.exports);
const { ModeSelection, RoleplayIntro } = compiled.exports as typeof import("../src/NewGameMenu.tsx");

function buttons(node: ReactNode): ReactElement<ButtonHTMLAttributes<HTMLButtonElement>>[] {
  return Children.toArray(node).flatMap((child) => {
    if (!isValidElement<{ children?: ReactNode }>(child)) return [];
    return child.type === "button"
      ? [child as ReactElement<ButtonHTMLAttributes<HTMLButtonElement>>]
      : buttons(child.props.children);
  });
}

test("模式选择展示两个独立入口，剧本保留原有玩法说明", () => {
  const html = renderToStaticMarkup(ModeSelection({ scenarioName: "1913 世界剧本", busy: false, roleplay() {}, scenario() {}, back() {} }));
  assert.match(html, /选择游戏模式/);
  assert.match(html, /角色扮演/);
  assert.match(html, /国家领导人/);
  assert.match(html, /剧本模式/);
  assert.match(html, /原有玩法/);
  assert.match(html, /1913 世界剧本/);
});

test("两个模式和返回按钮分别调用对应回调", () => {
  const calls: string[] = [];
  const view = ModeSelection({ scenarioName: "1913 世界剧本", busy: false, roleplay: () => calls.push("roleplay"),
    scenario: () => calls.push("scenario"), back: () => calls.push("back") });
  const actions = buttons(view);
  assert.equal(actions.length, 3);
  for (const action of actions) action.props.onClick!({} as never);
  assert.deepEqual(calls, ["roleplay", "scenario", "back"]);
});

test("忙碌时禁止进入新模式，仍可返回主菜单", () => {
  const actions = buttons(ModeSelection({ scenarioName: "1913 世界剧本", busy: true, roleplay() {}, scenario() {}, back() {} }));
  assert.equal(actions[0].props.disabled, true);
  assert.equal(actions[1].props.disabled, true);
  assert.notEqual(actions[2].props.disabled, true);
});

test("角色扮演入口明确未开放，不提供伪装的开局按钮", () => {
  let returned = false;
  const view = RoleplayIntro({ back: () => { returned = true; } });
  assert.match(renderToStaticMarkup(view), /角色扮演模式尚未开放/);
  const actions = buttons(view);
  assert.equal(actions.length, 1);
  assert.equal(actions[0].props.children, "返回模式选择");
  actions[0].props.onClick!({} as never);
  assert.equal(returned, true);
});
