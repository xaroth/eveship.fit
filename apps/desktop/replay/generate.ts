// Runs the cases through packages/fitting, for crates/fitting/tests/replay.rs to compare with.

import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";

import { expect, it } from "vitest";

import {
  mutaplasmidsOf,
  rollMutation,
  type BaySlotType,
  type Fit,
  type FitStore,
  type RollKind,
  type Slot,
} from "../../../packages/fitting/src/index.js";
import { testEngine, typeIdOf } from "../../../packages/fitting/test/engine.js";
import { cases } from "./cases.js";

const require = createRequire(new URL("../../../packages/fitting/package.json", import.meta.url));
const version = (name: string): string => require(`${name}/package.json`).version;

/** An item of the fit: by its slot, or the first of a type in a bay. */
export type Item = Slot | { type: BaySlotType; name: string; mutated?: boolean };

/** A roll of the `plasmid`th mutaplasmid of `base`, the one that rolls least first. */
export interface Roll {
  base: string;
  plasmid: number;
  kind: Exclude<RollKind, "random">;
}

/** Named after what the desktop app calls; types by name, resolved against the fit of the step. */
export type Edit =
  | { op: "fit"; type: string; target?: Slot }
  | { op: "fit_from"; bay: BaySlotType; type: string; target?: Slot }
  | { op: "fit_bay_item"; item: Item; target?: Slot; keep?: boolean }
  | { op: "copy_to_bay"; item: Item; bay: "cargo" | "fighter_bay" }
  | { op: "move"; item: Item; to: Slot; copy?: boolean }
  | { op: "set_state"; item: Item; state: "offline" | "online" | "active" | "overload" }
  | { op: "unload_charge" | "remove" | "unfit_to_cargo"; item: Item }
  | { op: "unload"; item: Item }
  | { op: "squadron_size" | "item_quantity"; item: Item; quantity: number }
  | { op: "strip"; keep: boolean }
  | { op: "empty_bay"; bay: BaySlotType }
  | { op: "remove_row"; bay: BaySlotType; type: string }
  | { op: "quantity"; bay: BaySlotType; type: string; quantity: number }
  | { op: "active_drones"; type: string; count: number }
  | { op: "set_name"; name: string }
  | { op: "set_mode"; mode: string }
  | { op: "swap"; item: Item; type: string }
  | { op: "mutate" | "mutate_bay_item"; item: Item; roll?: Roll }
  | { op: "fit_mutated"; roll: Roll; target?: Slot }
  | { op: "mutate_drones"; base: string; roll?: Roll }
  | { op: "mutated_drones"; base: string; rolls: Roll[] }
  | { op: "active_mutated_drones" | "mutated_drone_quantity"; base: string; count: number };

export type Step = Edit & {
  /** The website leaves the fit as it is. */
  refused?: true;
};

const attributes = [
  "cpuOutput",
  "cpuLoad",
  "powerOutput",
  "powerLoad",
  "upgradeCapacity",
  "upgradeLoad",
  "capacity",
  "droneCapacity",
  "droneBandwidth",
  "droneBandwidthLoad",
  "droneActive",
  "damagePerSecondWithoutReload",
  "damagePerSecondWithReload",
  "droneDamagePerSecond",
  "damageAlpha",
  "hp",
  "armorHP",
  "shieldCapacity",
  "ehp",
  "maxVelocity",
  "alignTime",
  "signatureRadius",
  "scanResolution",
  "maxTargetRange",
  "capacitorCapacity",
  "capacitorDepletesIn",
  "turretSlotsLeft",
  "launcherSlotsLeft",
];

const usage = ({ used, total }: { used: number; total: number }) => [used, total];

const state = (store: FitStore) => {
  const { fit, stats } = store.getSnapshot();
  return {
    fit,
    ship: Object.fromEntries(attributes.map((name) => [name, stats.ship.get(name) ?? null])),
    slots: Object.fromEntries(Object.entries(stats.slots).map(([rack, { total }]) => [rack, total])),
    usage: {
      turrets: usage(stats.hardpoints.turret),
      launchers: usage(stats.hardpoints.launcher),
      cargo: usage(stats.cargo),
      drone_bay: usage(stats.droneBay),
      fighter_bay: usage(stats.fighterBay),
      light: usage(stats.fighterTubes.light),
      support: usage(stats.fighterTubes.support),
      heavy: usage(stats.fighterTubes.heavy),
    },
    tubes: stats.fighterTubes.all.total,
    fuel: stats.fuel,
    // The desktop app lists a missing skill once.
    violations: new Set(stats.violations.map(({ rule }, index) => (rule.type === "skill" ? rule.type_id : -1 - index)))
      .size,
    states: fit.items.map(({ slot }, ref) =>
      ["cargo", "drone_bay", "fighter_bay"].includes(slot.type)
        ? null
        : [stats.items[ref]?.state, stats.items[ref]?.maxState],
    ),
  };
};

it("writes the replay", async () => {
  const engine = await testEngine();
  const { sde } = engine;
  const id = (name: string) => typeIdOf(engine, name);

  const refOf = (fit: Fit, item: Item) => {
    const ref = fit.items.findIndex((one) =>
      "name" in item
        ? one.slot.type === item.type &&
          (one.mutation?.base ?? one.type_id) === id(item.name) &&
          (one.mutation !== undefined) === (item.mutated ?? false)
        : one.slot.type === item.type &&
          ("index" in one.slot ? one.slot.index : undefined) === ("index" in item ? item.index : undefined),
    );
    // Nothing is there, which both sides refuse.
    return ref === -1 ? fit.items.length : ref;
  };

  const rolled = ({ base, plasmid, kind }: Roll) =>
    rollMutation(sde, id(base), (mutaplasmidsOf(sde, id(base))[plasmid] as { id: number }).id, kind);

  /** Does the edit as the website does, and gives it with every name looked up. */
  const run = (store: FitStore, step: Edit) => {
    const { fit } = store.getSnapshot();
    const items = (keep: (item: Fit["items"][number]) => boolean) =>
      fit.items.flatMap((item, ref) => (keep(item) ? [ref] : []));
    const at = "item" in step ? refOf(fit, step.item) : 0;
    // An empty slot is named as it was asked for.
    const slot = "item" in step && !("name" in step.item) ? step.item : fit.items[at]?.slot;

    switch (step.op) {
      case "fit":
        store.fit(id(step.type), step.target);
        return { op: step.op, type_id: id(step.type), target: step.target };
      case "fit_from":
        store.fitFrom(step.bay, id(step.type), step.target);
        return { op: step.op, bay: { type: step.bay }, type_id: id(step.type), target: step.target };
      case "fit_bay_item": {
        const keep = step.keep ?? false;
        store.fitBayItem(at, step.target, keep);
        return { op: step.op, at, target: step.target, keep };
      }
      case "copy_to_bay":
        store.copyToBay(step.bay, at);
        return { op: step.op, slot, bay: { type: step.bay } };
      case "move": {
        const copy = step.copy ?? false;
        if (copy) store.copy(at, step.to);
        else store.move(at, step.to);
        return { op: step.op, from: slot, to: step.to, copy };
      }
      case "set_state":
        store.setState(at, step.state);
        return { op: step.op, slot, state: step.state };
      case "unload_charge":
        store.setCharge(at, undefined);
        return { op: step.op, slot };
      case "remove":
        store.remove(at);
        return { op: step.op, slot };
      case "unfit_to_cargo":
        store.moveToBay("cargo", at);
        return { op: step.op, slot };
      case "unload":
        store.moveToBay("fighter_bay", at);
        return { op: step.op, tube: slot && "index" in slot ? slot.index : 0 };
      case "squadron_size":
        store.setSquadronSize(at, step.quantity);
        return { op: step.op, tube: slot && "index" in slot ? slot.index : 0, quantity: step.quantity };
      case "item_quantity":
        store.setQuantity(at, step.quantity);
        return { op: step.op, at, quantity: step.quantity };
      // As the wheel's menu.
      case "strip": {
        const kept = ["subsystem", "rig", "implant", "booster", "cargo"];
        const stripped = items((item) => !kept.includes(item.slot.type));
        if (step.keep) store.moveToBay("cargo", ...stripped);
        else store.remove(...stripped);
        return step;
      }
      // As "Remove All" of a bay, and the close button of a row.
      case "empty_bay":
        store.remove(
          ...items(
            (item) => item.slot.type === step.bay || (step.bay === "fighter_bay" && item.slot.type === "fighter_tube"),
          ),
        );
        return { op: step.op, bay: { type: step.bay } };
      case "remove_row":
        store.remove(
          ...items(
            (item) => item.slot.type === step.bay && item.type_id === id(step.type) && item.mutation === undefined,
          ),
        );
        return { op: step.op, bay: { type: step.bay }, type_id: id(step.type) };
      case "quantity": {
        if (step.bay === "cargo") store.setCargoQuantity(id(step.type), step.quantity);
        else if (step.bay === "drone_bay") store.setDroneQuantity(id(step.type), step.quantity);
        else store.setFighterBayQuantity(id(step.type), step.quantity);
        return { op: step.op, bay: { type: step.bay }, type_id: id(step.type), quantity: step.quantity };
      }
      case "active_drones":
        store.setActiveDrones(id(step.type), step.count);
        return { op: step.op, type_id: id(step.type), count: step.count };
      case "set_name":
        store.setName(step.name);
        return step;
      case "set_mode":
        store.setMode(id(step.mode));
        return { op: step.op, mode: id(step.mode) };
      case "swap":
        store.setType(at, id(step.type));
        return { op: step.op, at, type_id: id(step.type) };
      case "mutate": {
        const roll = step.roll && rolled(step.roll);
        store.setMutation(at, roll);
        return { op: step.op, at, roll };
      }
      case "mutate_bay_item": {
        const roll = step.roll && rolled(step.roll);
        store.setBayItemMutation(at, roll);
        return { op: step.op, at, roll };
      }
      case "fit_mutated": {
        const roll = rolled(step.roll);
        store.fitMutated(roll, step.target);
        return { op: step.op, roll, target: step.target };
      }
      case "mutate_drones": {
        const refs = items((item) => item.slot.type === "drone_bay" && item.mutation?.base === id(step.base));
        const plain = items((item) => item.slot.type === "drone_bay" && item.type_id === id(step.base));
        const target = step.roll ? [...plain, ...refs] : refs;
        const roll = step.roll && rolled(step.roll);
        store.setDronesMutation(target, roll);
        return { op: step.op, refs: target, roll };
      }
      case "mutated_drones": {
        const rolls = step.rolls.map(rolled);
        store.setMutatedDrones(id(step.base), rolls);
        return { op: step.op, base: id(step.base), rolls };
      }
      case "active_mutated_drones":
        store.setActiveMutatedDrones(id(step.base), step.count);
        return { op: step.op, base: id(step.base), count: step.count };
      case "mutated_drone_quantity":
        store.setMutatedDroneQuantity(id(step.base), step.count);
        return { op: step.op, base: id(step.base), count: step.count };
    }
  };

  // One record to a line, so a diff shows which steps changed.
  const lines: unknown[] = [{ sde: version("@eveshipfit/sde"), engine: version("@eveshipfit/dogma-engine") }];
  for (const { name, eft, steps } of cases) {
    const store = engine.createFit(engine.loadText(eft));
    lines.push({ case: name, eft, state: state(store) });
    for (const [index, { refused = false, ...step }] of steps.entries()) {
      const before = store.getSnapshot();
      const resolved = run(store, step);
      const changed = store.getSnapshot() !== before;
      expect(changed, `${name}, step ${index + 1}: ${JSON.stringify(step)}`).toBe(!refused);
      lines.push({ edit: resolved, changed, state: state(store) });
    }
  }

  const text = lines.map((line) =>
    JSON.stringify(line, (_, value: unknown) => (value instanceof Map ? Object.fromEntries(value) : value)),
  );
  writeFileSync(new URL("../crates/fitting/tests/replay.jsonl", import.meta.url), `${text.join("\n")}\n`);
});
