import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import map from "../resources/1913-map.json" with { type: "json" };
import { scenario } from "../src/scenario/world-1913.ts";
import { atlas, borderScenario, scenario as legacyScenario } from "../src/scenario/scenario.ts";
import { createGame, dispatch, getGameDate, isScenarioFinished, campaignEndDate } from "../src/game/engine.ts";
import { parseSave, saveVersion } from "../src/game/storage.ts";
import { encodeSnapshot, decodeSnapshot } from "../src/online/protocol.ts";
import { countryColor, countryLabels } from "../src/map/cartography.ts";
import { parseGeometry } from "../src/map/geometry.ts";
import { countryDisplayName } from "../src/game/constitution.ts";

const campaignId = "67dc097d-1110-4acf-b838-a9bd606a3f20";

test("1913 地图的47个国家、650个属州和原色与用户文件逐项一致", () => {
  const game = createGame(scenario);
  const countries = Object.values(scenario.countries);
  assert.equal(countries.length, 47);
  assert.equal(Object.keys(game.ownerByStateId).length, 650);
  assert.equal(Object.keys(scenario.states).length, 660);
  assert.equal(scenario.unownedColor, map.defaultColor);
  const assigned = new Set<string>();
  for (const [color, group] of Object.entries(map.groups)) {
    const country = countries.find((country) => country.name === group.label)!;
    assert.ok(country);
    assert.equal(country.color, color);
    assert.equal(countryColor(country), color);
    assert.equal(countryDisplayName(country, game.nations[country.id]), group.label);
    assert.notEqual(country.selectable, false);
    assert.deepEqual(Object.keys(scenario.states).filter((id) => scenario.states[id].ownerId === country.id).sort(),
      [...group.paths].sort());
    for (const id of group.paths) {
      assert.ok(!assigned.has(id));
      assigned.add(id);
      assert.equal(game.ownerByStateId[id], country.id);
      assert.equal(scenario.states[id].startingOffices, 1);
      assert.equal(scenario.states[id].unownedStatus, undefined);
      assert.equal(game.societies[id].bureaucracy, 1);
    }
    assert.equal(dispatch(scenario, game, { type: "selectCountry", countryId: country.id }).playerCountryId, country.id);
  }
  const unowned = Object.values(scenario.states).filter((site) => site.ownerId === null);
  assert.equal(unowned.length, 10);
  for (const site of unowned) {
    assert.ok(!assigned.has(site.id));
    assert.equal(game.ownerByStateId[site.id], undefined);
    assert.equal(game.stateEconomies[site.id], undefined);
    assert.equal(site.startingOffices, 0);
    assert.ok(site.unownedStatus);
  }
  // A previously assigned state omitted from the new file must not retain its old owner.
  assert.ok(legacyScenario.states.Jamaica.ownerId);
  assert.equal(scenario.states.Jamaica.ownerId, null);
});

test("1913 新国家均有本国首府、完整地图轮廓与国家标签", () => {
  const geometry = parseGeometry(JSON.parse(readFileSync(new URL(
    "../resources/victoria3_1820_states.geojson", import.meta.url), "utf8")), Object.keys(scenario.states));
  const game = createGame(scenario);
  assert.equal(Object.keys(geometry).length, 660);
  for (const country of Object.values(scenario.countries)) {
    assert.ok(country.capital?.name);
    assert.ok(Object.values(scenario.states).some((site) => site.ownerId === country.id &&
      site.label[0] === country.capital!.x && site.label[1] === country.capital!.y));
  }
  assert.equal(scenario.countries.country_06.capital!.name, "里斯本");
  assert.equal(scenario.countries.country_18.capital!.name, "罗马");
  assert.equal(countryLabels(scenario, game.ownerByStateId, geometry).length, 47);
  assert.deepEqual(Object.keys(atlas), Object.keys(scenario.states));
});

test("1913-01-01 暂停开局，可按日周推进且默认终局未过期", () => {
  const opening = createGame(scenario, 1913, "standard", { id: campaignId, endYear: 1936, tutorialEnabled: false });
  assert.equal(getGameDate(scenario, opening).toISOString().slice(0, 10), "1913-01-01");
  assert.equal(opening.elapsedDays, 0);
  assert.equal(opening.tickInDay, 0);
  assert.equal(opening.lastEconomy, null);
  assert.equal(opening.diplomaticTies, undefined);
  assert.equal(isScenarioFinished(scenario, opening), false);
  assert.equal(campaignEndDate(scenario, opening), "1936-01-01");
  const selected = dispatch(scenario, opening, { type: "selectCountry", countryId: "country_30" });
  const day = dispatch(scenario, selected, { type: "advanceDay" });
  assert.equal(getGameDate(scenario, day).toISOString().slice(0, 10), "1913-01-02");
  const week = dispatch(scenario, selected, { type: "advanceWeek" });
  assert.equal(getGameDate(scenario, week).toISOString().slice(0, 10), "1913-01-08");
  assert.ok(week.lastEconomy);
  assert.equal(Object.keys(week.lastEconomy.countries).length, 47);
  for (const endYear of [1821, 1912, 1913]) assert.throws(() =>
    createGame(scenario, 1913, "standard", { id: campaignId, endYear, tutorialEnabled: false }), /终局年份/);
});

test("1913 存读档与联机快照可续算，拒绝把1820或清越旧档解释成1913", async () => {
  const game = dispatch(scenario, createGame(scenario), { type: "selectCountry", countryId: "country_57" });
  const week = dispatch(scenario, game, { type: "advanceWeek" });
  const loaded = parseSave(scenario, { version: saveVersion, scenarioId: scenario.id, state: week });
  assert.deepEqual(loaded, week);
  assert.deepEqual(dispatch(scenario, loaded, { type: "advanceDay" }), dispatch(scenario, week, { type: "advanceDay" }));
  assert.deepEqual(await decodeSnapshot(scenario, await encodeSnapshot(scenario, week)), week);
  const old = dispatch(legacyScenario, createGame(legacyScenario), { type: "selectCountry", countryId: "country_01" });
  assert.throws(() => parseSave(scenario, { version: saveVersion, scenarioId: legacyScenario.id, state: old }));
  assert.throws(() => parseSave(scenario, { version: 4, scenarioId: borderScenario.id, state: {} }));
  const legacySnapshot = await encodeSnapshot(legacyScenario, old);
  await assert.rejects(() => decodeSnapshot(scenario, legacySnapshot));
});
