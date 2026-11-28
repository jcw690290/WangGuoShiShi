import assert from "node:assert/strict";
import { readFileSync, writeFileSync, renameSync } from "node:fs";
import "fake-indexeddb/auto";
import { advanceDay, createGame, dispatch, getGameDate } from "../src/game/engine.ts";
import { loadGame, parseSave, saveGame, saveVersion } from "../src/game/storage.ts";
import { scenario } from "../src/scenario/scenario.ts";

const checkpointPath = process.argv[2];
const humans = new Set();
const setup = { id: "bb1fe26a-5ca8-45b8-8679-be2d53825d43", endYear: 1936, tutorialEnabled: false };
const seed = 1820;
const stopYear = Number(process.argv[3] ?? setup.endYear);
assert.ok(Number.isInteger(stopYear) && stopYear >= 1821 && stopYear <= setup.endYear, "终年须在 1821 至 1936 年之间");

let game = dispatch(scenario, createGame(scenario, seed, "standard", setup), { type: "selectCountry", countryId: "country_01" });
if (checkpointPath) {
  try {
    game = parseSave(scenario, JSON.parse(readFileSync(checkpointPath, "utf8")));
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
}

function inspect(year, state) {
  let population = 0;
  for (const [id, site] of Object.entries(state.societies)) {
    const economy = state.stateEconomies[id];
    assert.equal(site.pops.reduce((total, pop) => total + pop.people, 0), economy.population, `${year} ${id} 人口`);
    for (const [good, amount] of Object.entries(economy.industrial?.stocks ?? {}))
      assert.ok(Number.isSafeInteger(amount) && amount >= 0, `${year} ${id} ${good} 库存`);
    population += economy.population;
  }
  const active = new Set(Object.values(state.ownerByStateId));
  const economies = [...active].map((id) => state.countryEconomies[id]);
  assert.ok(economies.every(({ treasury, fiscal }) => Number.isSafeInteger(treasury) &&
    (!fiscal || [fiscal.debt, fiscal.arrears, fiscal.week.interestDue].every(Number.isSafeInteger))), `${year} 财政数据`);
  const prices = Object.values(state.lastEconomy?.states ?? {}).map((site) => site.localPrices.grain);
  const weekly = state.lastEconomy && Object.entries(state.lastEconomy.states);
  assert.ok(prices.every((price) => Number.isFinite(price) && price > 0), `${year} 粮价`);
  return {
    year, population, countries: active.size, states: Object.keys(state.ownerByStateId).length,
    treasury: economies.reduce((total, country) => total + country.treasury, 0),
    debt: economies.reduce((total, country) => total + (country.fiscal?.debt ?? 0), 0),
    credit: economies.reduce((total, country) => total + (country.fiscal?.week.creditLimit ?? 0), 0),
    defaults: economies.filter((country) => country.fiscal?.week.risk === "defaulted").length,
    grainPrice: prices.length ? { min: Math.min(...prices), max: Math.max(...prices) } : null,
    foodFulfillment: weekly ? weekly.reduce((total, [id, report]) =>
      total + report.foodFulfillment * state.stateEconomies[id].population, 0) / population : null,
    activeWar: state.borderDispute?.phase === "war", civilWar: state.civilWar?.countryId ?? null,
    foreignWar: state.foreignTheater?.dispute.phase === "war",
    calibration: state.lastEconomy?.marketCalibration ? {
      rounds: state.lastEconomy.marketCalibration.rounds,
      limitedSites: state.lastEconomy.marketCalibration.limitedSites.length,
    } : null,
  };
}

console.log(JSON.stringify({ ...inspect(getGameDate(scenario, game).getUTCFullYear(), game), seed, stopYear }));
let lastYear = getGameDate(scenario, game).getUTCFullYear();
while (lastYear < stopYear) {
  if (game.campaign?.ending && !game.campaign.sandbox)
    game = dispatch(scenario, game, { type: "continueSandbox" });
  const before = game.elapsedDays;
  try {
    const next = advanceDay(scenario, game, humans);
    if (next.lastPopulation !== game.lastPopulation || next.elapsedDays % 7 === 0) {
      const invalid = Object.entries(next.societies).find(([, site]) => site.pops.some((pop) =>
        !Number.isSafeInteger(pop.people) || pop.people < 0 || !Number.isFinite(pop.wealth + pop.livingStandard + pop.literacy)));
      assert.equal(invalid?.[0], undefined, `第 ${next.elapsedDays} 天人口群体无效`);
    }
    game = next;
  } catch (error) {
    if (checkpointPath) writeFileSync(`${checkpointPath}.failure`, JSON.stringify({
      version: saveVersion, scenarioId: scenario.id, state: game,
    }));
    throw error;
  }
  assert.equal(game.elapsedDays, before + 1, `世界日期未推进，停在第 ${before} 天`);
  const year = getGameDate(scenario, game).getUTCFullYear();
  if (year === lastYear) continue;
  lastYear = year;
  const facts = inspect(year, game);
  if (year === 1850) {
    await saveGame(scenario, game, "local", true);
    const restored = await loadGame(scenario, "local");
    assert.deepEqual(restored, game, "1850 年读档一致性");
    assert.deepEqual(advanceDay(scenario, restored, humans), advanceDay(scenario, game, humans), "1850 年续算确定性");
    game = restored;
  }
  if (checkpointPath) {
    const temporary = `${checkpointPath}.writing`;
    writeFileSync(temporary, JSON.stringify({ version: saveVersion, scenarioId: scenario.id, state: game }));
    renameSync(temporary, checkpointPath);
  }
  console.log(JSON.stringify({ ...facts, ...(year === 1850 ? { saveRoundTrip: true } : {}) }));
}
