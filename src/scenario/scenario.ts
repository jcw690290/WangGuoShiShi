import { z } from "zod";
import { industrialGoods, byIndustrialGood, convertCommercialLevels } from "../game/industry.ts";
import type { ScenarioLevels } from "../game/industry.ts";
import type { DiplomaticTie } from "../game/diplomatic-ties.ts";
import { croplandPerLegacyFarm, occupiedCropland } from "../game/subsistence.ts";
import gameData from "../../resources/1820_game_data.json" with { type: "json" };
import demoData from "./qing-vietnam.json" with { type: "json" };

import stateNames from "./state-names.zh.json" with { type: "json" };
import worldData from "./world-states.json" with { type: "json" };

export interface Country {
  id: string;
  name: string;
  color: string;
  treasury: number;
  mapColor?: string;
  capital?: { name: string; x: number; y: number };
  selectable?: false;
}

interface ScenarioState {
  id: string;
  name: string;
  label: [number, number];
  ownerId: string | null;
  unownedStatus?: "UNCLAIMED" | "LOCAL_POLITY";
  startingOffices?: number;
  cropland?: number;
  population: number;
  neighbors: string[];
  terrain?: "平原" | "森林" | "山地";
  coastal?: boolean;
  grainTransport: number;
  capacity: ScenarioLevels;
  buildings: ScenarioLevels;
}

export interface Scenario {
  id: string;
  name: string;
  startDate: string;
  endDate?: string;
  unownedColor?: string;
  countries: Record<string, Country>;
  states: Record<string, ScenarioState>;
  borderDispute: z.infer<typeof borderDispute>;
  diplomaticTies?: readonly DiplomaticTie[];
}

const counts = z.object({ grain: z.int().nonnegative(), cloth: z.int().nonnegative() });
const borderDispute = z.object({
  targetStateId: z.string(),
  compromiseBorders: z.int().positive(),
  recruitPercent: z.int().min(1).max(100),
  supplyPercent: z.int().min(1).max(100),
  grainPerRecruit: z.int().positive(),
  strengthPerPoint: z.int().positive(),
  cessionProgress: z.int().min(1).max(100),
});
const demo = z
  .object({
    id: z.string(),
    name: z.string(),
    startDate: z.iso.date(),
    borderDispute,
    countries: z.array(z.object({ id: z.string(), treasury: z.int().nonnegative() })).nonempty(),
    states: z.array(
      z
        .object({
          id: z.string(),
          name: z.string(),
          label: z.tuple([z.number(), z.number()]),
          population: z.int().positive(),
          neighbors: z.array(z.string()).nonempty(),
          grainTransport: z.int().positive(),
          capacity: counts,
          buildings: counts,
        })
        .refine(
          ({ buildings, capacity }) => buildings.grain <= capacity.grain && buildings.cloth <= capacity.cloth,
        ),
    ),
  })
  .refine(({ states, borderDispute }) => {
    const byId = new Map(states.map((state) => [state.id, state]));
    return (
      byId.size === states.length &&
      byId.has(borderDispute.targetStateId) &&
      states.every(
        ({ id, neighbors }) =>
          new Set(neighbors).size === neighbors.length &&
          neighbors.every((neighbor) => neighbor !== id && byId.get(neighbor)?.neighbors.includes(id)),
      )
    );
  }, "争端州或剧本邻接无效")
  .parse(demoData);

const countryId = z.enum(demo.countries.map(({ id }) => id));
const countrySchema = z.object({
  id: countryId,
  name: z.string(),
  color: z.string().regex(/^#[0-9a-f]{6}$/i),
});
const stateOwnerSchema = z.object({ countryId });
const sourceCountries = new Map(gameData.countries.map((country) => [country.id, country]));
const sourceStates = new Map(Object.entries(gameData.states));

export const borderScenario: Scenario = {
  id: demo.id,
  name: demo.name,
  startDate: demo.startDate,
  borderDispute: demo.borderDispute,
  countries: Object.fromEntries(
    demo.countries.map(({ id, treasury }) => [
      id,
      { ...countrySchema.parse(sourceCountries.get(id)), treasury },
    ]),
  ),
  states: Object.fromEntries(
    demo.states.map((state) => {
      const buildings = convertCommercialLevels(state.buildings);
      const resources = { wood: Math.ceil(state.population / 5_000) + 1, iron: 1, coal: 1,
        tools: 1, fiber: Math.ceil(buildings.cloth * 0.7) };
      return [state.id, { ...state, ownerId: stateOwnerSchema.parse(sourceStates.get(state.id)).countryId,
        buildings: { ...buildings, ...resources, steel: 1, arms: 1, ammo: 1 },
        capacity: { ...convertCommercialLevels(state.capacity), ...resources, steel: 3, arms: 3, ammo: 3 } }];
    }),
  ),
};

const worldCounts = counts.extend(byIndustrialGood(() => z.int().nonnegative()));
const baseSiteSchema = z.object({
  label: z.tuple([z.number(), z.number()]),
  neighbors: z.array(z.string()),
  grainTransport: z.int().positive(),
  buildings: counts,
  capacity: counts,
  population: z.int().positive(),
  terrain: z.enum(["平原", "森林", "山地"]),
  coastal: z.boolean(),
});
const siteSchema = baseSiteSchema.extend({ name: z.string(), buildings: worldCounts, capacity: worldCounts });
const rawWorld = z.record(z.string(), baseSiteSchema).parse(worldData);
const openingShipyards = new Map<string, string>();
for (const [id, site] of Object.entries(rawWorld).sort(([, a], [, b]) => b.population - a.population)) {
  const owner = sourceStates.get(id)?.countryId;
  if (site.coastal && owner && !openingShipyards.has(owner)) openingShipyards.set(owner, id);
}
const productiveFarmDistricts = new Set([
  "Northern_Anhui", "Sichuan", "Punjab", "Zhejiang", "South_Bengal", "North_Bengal", "Iowa", "Indiana",
  "Flanders", "Venetia", "Lombardy", "Henan", "Jiangsu", "Bihar", "Kiev", "Normandy",
]);
const textileExportDistricts = new Set(["Norrland", "Flanders", "Lancashire", "Gujarat"]);
// Resource capacity is a scenario balance assumption. Production has to be built.
const oilDistricts = new Set(["Pennsylvania", "Texas", "Fars", "Khuzestan", "Elizavetpol", "East_Borneo", "South_Sumatra"]);
const rubberDistricts = new Set(["Para", "Amazonas", "Ceylon", "Malaya", "West_Java", "North_Borneo", "South_Sumatra", "Congo"]);
// Provisional market setup for the game's 1820 commodity balance.
const opiumDistricts = new Set(["Bihar", "Assam", "Punjab", "Yunnan", "Sichuan", "Burma"]);
export const atlas = z.record(z.string(), siteSchema).parse(
  Object.fromEntries(Object.entries(rawWorld).map(([id, state]) => {
    // The available 1820 map has terrain and population but no mineral survey.
    const resource = Math.floor(state.label[0] * 3 + state.label[1] * 7);
    const wood = state.terrain === "森林" ? 10 : 4;
    const iron = resource % 5 === 0 || state.terrain === "山地" ? 6 : 0;
    const coal = resource % 7 === 0 || state.terrain === "山地" ? 5 : 0;
    const tools = state.population >= 12_000 ? 5 : 1;
    const paper = state.population >= 16_000 ? 5 : 1;
    const services = Math.max(1, Math.ceil(state.population / 8_000) + 1);
    const food = Math.max(1, Math.ceil(state.population / 12_000) + 1);
    const regionalBuildings = convertCommercialLevels(state.buildings);
    if (textileExportDistricts.has(id)) regionalBuildings.cloth += 4;
    const openingFiber = Math.ceil(regionalBuildings.cloth * 0.7);
    const fiber = Math.max(state.terrain === "平原" ? 5 : 2, openingFiber + 2);
    const dailyGoods = Math.max(1, Math.ceil(state.population / 16_000));
    const luxury = Math.max(1, Math.ceil(state.population / 35_000));
    const owned = sourceStates.has(id);
    // Provisional opening industry based on available raw materials rather than historical factory counts.
    const openingSteel = owned && iron > 0 && coal > 0 && state.population >= 12_000 ? 1 : 0;
    return [id, {
      ...state, name: (stateNames as Record<string, string>)[id],
      capacity: { ...convertCommercialLevels(state.capacity), wood, iron, coal, tools, paper, services, food, fiber,
        dailyGoods, luxury, steel: 3, arms: 3, ammo: 3, shipGoods: state.coastal ? 3 : 0, electricity: 4,
        oil: oilDistricts.has(id) ? 6 : 0, rubber: rubberDistricts.has(id) ? 6 : 0, opium: opiumDistricts.has(id) ? 4 : 0 },
      buildings: {
        ...regionalBuildings,
        wood: owned ? Math.min(wood, Math.max(1, Math.ceil(state.population / 24_000))) : 0,
        iron: owned && iron > 0 ? 1 : 0,
        coal: owned && coal > 0 ? 1 : 0,
        tools: owned && regionalBuildings.cloth > 0 && state.population >= 12_000 ? 1 : 0,
        paper: owned && state.buildings.cloth > 0 && state.population >= 22_000 ? 1 : 0,
        services: owned && state.population >= 3_000 ? Math.ceil(state.population / 12_000) : 0,
        food: owned && state.population >= 8_000 ? 1 : 0,
        fiber: owned ? openingFiber : 0,
        dailyGoods: owned && state.buildings.cloth > 0 && state.population >= 16_000 ? 1 : 0,
        luxury: owned && state.buildings.cloth > 0 && state.population >= 32_000 ? 1 : 0,
        steel: openingSteel,
        shipGoods: openingShipyards.get(sourceStates.get(id)?.countryId ?? "") === id ? 1 : 0,
        electricity: 0,
        oil: 0,
        rubber: 0,
        opium: owned && (id === "Bihar" || id === "Yunnan") ? 1 : 0,
        arms: owned ? 1 : 0,
        ammo: owned ? 1 : 0,
      },
    }];
  })),
);
const countries = z
  .array(countrySchema.extend({ id: z.string(), stateCount: z.int().positive() }))
  .parse(gameData.countries);
const countryIds = new Set(countries.map((c) => c.id));
const backgroundIds = new Set(["country_17", "country_23", "country_27"]);
if (
  countryIds.size !== countries.length ||
  Object.keys(gameData.states).some((id) => !Object.hasOwn(atlas, id)) ||
  !Object.entries(atlas).every(
    ([id, site]) =>
      site.neighbors.every((other) => other !== id && atlas[other]?.neighbors.includes(id)) &&
      site.buildings.grain <= site.capacity.grain &&
      site.buildings.cloth <= site.capacity.cloth &&
      industrialGoods.every((good) => site.buildings[good] <= site.capacity[good]),
  )
) {
  throw new Error("世界剧本的国家、邻接或容量数据无效");
}
// The registry leaves these districts outside modeled state authority. The frontier list is a scenario balance assumption.
const openFrontiers = new Set([
  "Greenland", "Patagonia", "South_Atlantic_Islands", "East_Sahara", "Egyptian_Desert", "Sahara",
  "Northern_Territory", "Western_Australia", "South_Australia", "Equatoria", "Ubangi_Shari",
]);
export const scenario: Scenario = {
  id: "world-1820",
  name: "1820 世界剧本",
  diplomaticTies: [
    { kind: "investiture", senior: "country_01", partner: "country_26" },
    { kind: "investiture", senior: "country_01", partner: "country_28" },
    { kind: "tributeTrade", senior: "country_01", partner: "country_25" },
    { kind: "personalUnion", senior: "country_02", partner: "country_14" },
  ],
  startDate: demo.startDate,
  endDate: "1823-01-01",
  borderDispute: demo.borderDispute,
  countries: Object.fromEntries(
    countries.map(({ id, name, color, stateCount }) => [
      id,
      {
        id,
        name,
        color,
        treasury: 600_000 + stateCount * 150_000,
        ...(backgroundIds.has(id) ? { selectable: false as const } : {}),
      },
    ]),
  ),
  states: Object.fromEntries(
    Object.entries(atlas).map(([id, site]) => {
      const source = sourceStates.get(id);
      if (source && !countryIds.has(source.countryId)) throw new Error("州归属无效：" + id);
      // Farmland is a balance estimate based on the existing agricultural cap, population and terrain.
      const ruralShare = site.terrain === "平原" ? 0.12 : site.terrain === "森林" ? 0.09 : 0.06;
      const farmland = productiveFarmDistricts.has(id)
        ? occupiedCropland(site.buildings) + Math.floor(site.population * 0.235) : Math.floor(site.population * ruralShare);
      const legacy = rawWorld[id];
      const smallCrops = occupiedCropland({ grain: 0, cloth: 0, fiber: site.buildings.fiber, food: site.buildings.food });
      const arable = Math.max(legacy.capacity.grain * 600 + smallCrops, Math.floor(site.population * ruralShare)) +
        legacy.buildings.grain * croplandPerLegacyFarm;
      const cropland = Math.max(occupiedCropland(site.buildings), farmland, arable);
      return [id, { ...site, id, ownerId: source ? source.countryId : null, startingOffices: source ? 1 : 0, cropland,
        ...(source ? {} : { unownedStatus: openFrontiers.has(id) ? "UNCLAIMED" as const : "LOCAL_POLITY" as const }) }];
    }),
  ),
};
