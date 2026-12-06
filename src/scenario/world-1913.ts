import { z } from "zod";
import mapData from "../../resources/1913-map.json" with { type: "json" };
import { scenario as legacyScenario } from "./scenario.ts";
import type { Scenario } from "./scenario.ts";

// Keep existing country IDs for continuing polities; new countries get IDs above 29.
const countrySpecs: Record<string, [id: string, capitalName: string, capitalStateId: string]> = {
  "中华民国": ["country_01","北京","Beijing"],
  "日本帝国": ["country_29","东京","Kanto"],
  "大不列颠及北爱尔兰联合王国": ["country_02","伦敦","Home_Counties"],
  "法兰西第三共和国": ["country_04","巴黎","Ile_De_France"],
  "德意志帝国": ["country_10","柏林","Brandenburg"],
  "奥匈帝国": ["country_11","维也纳","Austria"],
  "俄罗斯帝国": ["country_09","圣彼得堡","Ingria"],
  "尼德兰共和国": ["country_07","阿姆斯特丹","Holland"],
  "比利时王国": ["country_30","布鲁塞尔","Flanders"],
  "意大利王国": ["country_18","罗马","Lazio"],
  "西班牙王国": ["country_05","马德里","Toledo"],
  "葡萄牙共和国": ["country_06","里斯本","Estremadura"],
  "奥斯曼帝国": ["country_03","君士坦丁堡","Eastern_Thrace"],
  "希腊王国": ["country_21","雅典","Attica"],
  "黑山王国": ["country_31","采蒂涅","Montenegro"],
  "阿尔巴尼亚王国": ["country_32","发罗拉","Albania"],
  "塞尔维亚王国": ["country_33","贝尔格莱德","Northern_Serbia"],
  "罗马尼亚王国": ["country_34","布加勒斯特","Wallachia"],
  "保加利亚王国": ["country_35","索非亚","Bulgaria"],
  "瑞士联邦": ["country_12","伯尔尼","West_Switzerland"],
  "丹麦王国": ["country_15","哥本哈根","Zealand"],
  "挪威王国": ["country_36","克里斯蒂安尼亚","Eastern_Norway"],
  "瑞典王国": ["country_16","斯德哥尔摩","Svealand"],
  "内志第三王国": ["country_37","利雅得","Nejd"],
  "伊朗卡扎尔王朝": ["country_22","德黑兰","Irakajemi"],
  "阿富汗酋长国": ["country_38","喀布尔","Kabul"],
  "埃塞俄比亚帝国": ["country_39","亚的斯亚贝巴","Oromia"],
  "暹罗王国": ["country_25","曼谷","Bangkok"],
  "美利坚合众国": ["country_08","华盛顿","District_Of_Columbia"],
  "墨西哥共和国": ["country_40","墨西哥城","Mexico"],
  "古巴共和国": ["country_41","哈瓦那","Cuba"],
  "海地共和国": ["country_42","太子港","Haiti"],
  "危地马拉共和国": ["country_43","危地马拉城","Guatemala"],
  "萨尔瓦多共和国": ["country_44","圣萨尔瓦多","San_Salvador"],
  "尼加拉瓜共和国": ["country_45","马那瓜","Nicaragua"],
  "哥斯达黎加共和国": ["country_46","圣何塞","Costa_Rica"],
  "巴拿马共和国": ["country_47","巴拿马城","Panama"],
  "厄瓜多尔共和国": ["country_48","基多","Ecuador"],
  "哥伦比亚共和国": ["country_49","波哥大","Cundinamarca"],
  "委内瑞拉共和国": ["country_50","加拉加斯","Miranda"],
  "秘鲁共和国": ["country_51","利马","Lima"],
  "智利共和国": ["country_52","圣地亚哥","Santiago"],
  "玻利维亚共和国": ["country_53","拉巴斯","La_Paz"],
  "巴拉圭共和国": ["country_54","亚松森","Bajo_Paraguay"],
  "阿根廷共和国": ["country_55","布宜诺斯艾利斯","Buenos_Aires"],
  "乌拉圭共和国": ["country_56","蒙得维的亚","Uruguay"],
  "巴西共和国": ["country_57","里约热内卢","Rio_De_Janeiro"],
};
const map = z.object({
  title: z.literal("1913"),
  defaultColor: z.string().regex(/^#[0-9a-f]{6}$/i),
  groups: z.record(z.string().regex(/^#[0-9a-f]{6}$/i), z.object({
    label: z.string().min(1), paths: z.array(z.string()).nonempty(),
  })),
}).parse(mapData);

const countries: Scenario["countries"] = {};
const ownerByStateId = new Map<string, string>();
for (const [color, group] of Object.entries(map.groups)) {
  const spec = countrySpecs[group.label];
  if (!spec || Object.hasOwn(countries, spec[0])) throw new Error("1913 国家映射无效：" + group.label);
  const [id, capitalName, capitalStateId] = spec;
  if (!group.paths.includes(capitalStateId)) throw new Error("1913 首府不在本国领土内：" + group.label);
  const [x, y] = legacyScenario.states[capitalStateId].label;
  countries[id] = { id, name: group.label, color, mapColor: color, capital: { name: capitalName, x, y },
    treasury: 600_000 + group.paths.length * 150_000 };
  for (const stateId of group.paths) {
    if (!Object.hasOwn(legacyScenario.states, stateId) || ownerByStateId.has(stateId))
      throw new Error("1913 州不存在或重复归属：" + stateId);
    ownerByStateId.set(stateId, id);
  }
}
if (Object.keys(countries).length !== Object.keys(countrySpecs).length)
  throw new Error("1913 国家映射与地图分组不一致");

// The supplied file defines names, colors and ownership, not historical economic data.
// Retain the Demo population, industry and terrain balance, and the original geometry.
export const scenario: Scenario = {
  id: "world-1913",
  name: "1913 世界剧本",
  startDate: "1913-01-01",
  endDate: "1936-01-01",
  unownedColor: map.defaultColor,
  borderDispute: legacyScenario.borderDispute,
  countries,
  states: Object.fromEntries(Object.entries(legacyScenario.states).map(([id, site]) => {
    const { unownedStatus, ...base } = site;
    const ownerId = ownerByStateId.get(id) ?? null;
    return [id, { ...base, ownerId, startingOffices: ownerId === null ? 0 : 1,
      ...(ownerId === null ? { unownedStatus: unownedStatus ?? "LOCAL_POLITY" as const } : {}) }];
  })),
};
