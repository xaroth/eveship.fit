// The fits and edits that are replayed. A refused step checks that neither side changes the fit.

import type { Slot } from "../../../packages/fitting/src/index.js";
import type { Step } from "./generate.js";

const high = (index: number): Slot => ({ type: "high", index });
const medium = (index: number): Slot => ({ type: "medium", index });
const low = (index: number): Slot => ({ type: "low", index });
const rig = (index: number): Slot => ({ type: "rig", index });
const subsystem = (index: number): Slot => ({ type: "subsystem", index });
const service = (index: number): Slot => ({ type: "service", index });
const tube = (index: number): Slot => ({ type: "fighter_tube", index });
const implant = (index: number): Slot => ({ type: "implant", index });
const booster = (index: number): Slot => ({ type: "booster", index });

const EMP = "Republic Fleet EMP S";
const FUSION = "Republic Fleet Fusion S";
const EXTENDER = "Large Shield Extender II";
const HAMMERHEAD = "Hammerhead II";
const HOBGOBLIN = "Hobgoblin II";
const TEMPLAR = "Templar II";
const AMP = "Drone Damage Amplifier II";

export const cases: { name: string; eft: string; steps: Step[] }[] = [
  {
    name: "frigate",
    eft: `[Rifter, Frigate]
Damage Control II
Gyrostabilizer II

1MN Afterburner II
Warp Scrambler II
Stasis Webifier II

200mm AutoCannon II, Republic Fleet EMP S
200mm AutoCannon II, Republic Fleet EMP S
200mm AutoCannon II
Rocket Launcher II, Caldari Navy Mjolnir Rocket

Small Projectile Burst Aerator I
`,
    steps: [
      { op: "set_state", item: high(0), state: "overload" },
      { op: "set_state", item: high(0), state: "offline" },
      { op: "set_state", item: medium(0), state: "online" },
      { op: "fit", type: FUSION },
      { op: "fit", type: FUSION, refused: true },
      { op: "fit", type: EMP, target: high(1) },
      { op: "fit", type: EMP, target: high(3), refused: true },
      { op: "unload_charge", item: high(0) },
      { op: "unload_charge", item: high(0), refused: true },
      { op: "move", item: high(0), to: high(3) },
      { op: "move", item: high(1), to: high(0), copy: true },
      { op: "move", item: high(0), to: low(0), refused: true },
      { op: "swap", item: high(2), type: "150mm Light AutoCannon II" },
      { op: "swap", item: high(2), type: "150mm Light AutoCannon II", refused: true },
      { op: "swap", item: high(2), type: "Damage Control II", refused: true },
      { op: "fit", type: "Gyrostabilizer II" },
      { op: "fit", type: "Gyrostabilizer II" },
      { op: "fit", type: "Gyrostabilizer II", refused: true },
      { op: "fit", type: "Small Shield Extender II", target: low(0), refused: true },
      { op: "fit", type: HOBGOBLIN },
      { op: "fit", type: "Rifter", refused: true },
      { op: "remove", item: low(1) },
      { op: "remove", item: low(5), refused: true },
      { op: "unfit_to_cargo", item: high(1) },
      { op: "set_name", name: "Renamed" },
      { op: "set_name", name: "Renamed", refused: true },
      { op: "copy_to_bay", item: high(0), bay: "cargo" },
      { op: "copy_to_bay", item: high(0), bay: "fighter_bay", refused: true },
      { op: "strip", keep: false },
      { op: "strip", keep: false, refused: true },
    ],
  },
  {
    name: "cruiser with drones",
    eft: `[Vexor, Drones]
Drone Damage Amplifier II
Drone Damage Amplifier II
Medium Armor Repairer II

10MN Afterburner II

Heavy Electron Blaster II, Caldari Navy Antimatter Charge M


Hammerhead II x5
Hobgoblin II x5
`,
    steps: [
      { op: "active_drones", type: HAMMERHEAD, count: 2 },
      { op: "active_drones", type: HOBGOBLIN, count: 3 },
      { op: "active_drones", type: HOBGOBLIN, count: 9 },
      { op: "quantity", bay: "drone_bay", type: HOBGOBLIN, quantity: 7 },
      { op: "quantity", bay: "drone_bay", type: HAMMERHEAD, quantity: 1 },
      { op: "quantity", bay: "drone_bay", type: "Ogre II", quantity: 2, refused: true },
      { op: "fit", type: HAMMERHEAD },
      { op: "fit", type: "Warrior II", target: high(0), refused: true },
      { op: "fit_from", bay: "drone_bay", type: HAMMERHEAD, target: { type: "cargo" } },
      { op: "fit_from", bay: "cargo", type: HAMMERHEAD, target: { type: "drone_bay" } },
      { op: "fit_from", bay: "drone_bay", type: HAMMERHEAD, target: { type: "drone_bay" }, refused: true },
      { op: "fit_from", bay: "cargo", type: HOBGOBLIN, refused: true },
      { op: "remove_row", bay: "drone_bay", type: HOBGOBLIN },
      { op: "quantity", bay: "drone_bay", type: HAMMERHEAD, quantity: 0 },
      { op: "fit", type: HOBGOBLIN },
      { op: "empty_bay", bay: "drone_bay" },
      { op: "empty_bay", bay: "drone_bay", refused: true },
    ],
  },
  {
    name: "tech III cruiser",
    eft: `[Tengu, Subsystems]
Ballistic Control System II
Damage Control II

50MN Microwarpdrive II
Large Shield Extender II

Heavy Missile Launcher II, Scourge Fury Heavy Missile

Tengu Core - Augmented Graviton Reactor
Tengu Defensive - Supplemental Screening
Tengu Offensive - Accelerated Ejection Bay
Tengu Propulsion - Fuel Catalyst
`,
    steps: [
      { op: "remove", item: subsystem(2) },
      { op: "fit", type: "Tengu Offensive - Magnetic Infusion Basin" },
      { op: "fit", type: "Tengu Offensive - Accelerated Ejection Bay" },
      { op: "fit", type: "Tengu Offensive - Accelerated Ejection Bay", refused: true },
      { op: "fit", type: "Loki Core - Augmented Nuclear Reactor" },
      { op: "move", item: subsystem(0), to: subsystem(1), refused: true },
      { op: "fit", type: "Heavy Missile Launcher II" },
      { op: "fit", type: "Scourge Fury Heavy Missile" },
      { op: "swap", item: subsystem(0), type: "Tengu Core - Electronic Efficiency Gate", refused: true },
      { op: "set_state", item: medium(0), state: "overload" },
      { op: "unfit_to_cargo", item: subsystem(1) },
      { op: "strip", keep: true },
    ],
  },
  {
    name: "tactical destroyer",
    eft: `[Svipul, Modes]
Gyrostabilizer II

1MN Afterburner II

200mm AutoCannon II, Republic Fleet EMP S
200mm AutoCannon II, Republic Fleet EMP S
`,
    steps: [
      { op: "set_mode", mode: "Svipul Propulsion Mode" },
      { op: "set_mode", mode: "Svipul Sharpshooter Mode" },
      { op: "set_mode", mode: "Svipul Sharpshooter Mode", refused: true },
      { op: "set_mode", mode: "Confessor Propulsion Mode", refused: true },
      { op: "fit", type: "Gyrostabilizer II" },
      { op: "set_mode", mode: "Svipul Defense Mode" },
    ],
  },
  {
    name: "carrier",
    eft: `[Thanatos, Fighters]
Drone Damage Amplifier II


Templar II x6
Templar II x6
Dromi II x3
`,
    steps: [
      { op: "fit", type: TEMPLAR },
      { op: "squadron_size", item: tube(0), quantity: 2 },
      { op: "squadron_size", item: tube(0), quantity: 99 },
      { op: "squadron_size", item: tube(0), quantity: 99, refused: true },
      { op: "move", item: tube(0), to: tube(3) },
      { op: "move", item: tube(3), to: tube(1) },
      { op: "move", item: tube(1), to: high(0), refused: true },
      { op: "copy_to_bay", item: tube(2), bay: "fighter_bay" },
      { op: "unload", item: tube(2) },
      { op: "unload", item: tube(2), refused: true },
      { op: "fit", type: TEMPLAR, target: tube(0), refused: true },
      { op: "fit", type: "Dromi II", target: tube(0) },
      { op: "fit", type: TEMPLAR, target: tube(9), refused: true },
      { op: "fit", type: TEMPLAR, target: { type: "fighter_bay" } },
      { op: "quantity", bay: "fighter_bay", type: TEMPLAR, quantity: 3 },
      { op: "fit_from", bay: "fighter_bay", type: TEMPLAR },
      { op: "squadron_size", item: tube(1), quantity: 0 },
      { op: "fit", type: "Siren II" },
      { op: "fit", type: "Ametat II" },
      { op: "fit", type: "Standup Templar II" },
      { op: "fit", type: TEMPLAR, target: { type: "fighter_bay" } },
      { op: "remove_row", bay: "fighter_bay", type: TEMPLAR },
      { op: "strip", keep: true },
      { op: "empty_bay", bay: "fighter_bay", refused: true },
      { op: "fit", type: TEMPLAR },
      { op: "empty_bay", bay: "fighter_bay" },
    ],
  },
  {
    name: "supercarrier",
    eft: `[Hel, Heavy fighters]
`,
    steps: [
      { op: "fit", type: "Ametat II" },
      { op: "fit", type: "Einherji II" },
      { op: "fit", type: "Einherji II" },
      { op: "fit", type: "Einherji II" },
      { op: "fit", type: "Siren II" },
      { op: "unload", item: tube(0) },
      { op: "fit", type: "Capital Shield Extender II" },
      { op: "fit", type: "Networked Sensor Array" },
      { op: "empty_bay", bay: "fighter_bay" },
    ],
  },
  {
    name: "structure",
    eft: `[Astrahus, Services]
Standup Ballistic Control System I

Standup Cap Battery I

Standup Anticapital Missile Launcher I, Standup XL Cruise Missile

Standup Manufacturing Plant I
Standup Research Lab I

Standup Templar I x9
`,
    steps: [
      { op: "set_state", item: service(0), state: "offline" },
      { op: "set_state", item: service(1), state: "active" },
      { op: "fit", type: "Standup Cloning Center I" },
      { op: "move", item: service(0), to: service(2) },
      { op: "swap", item: service(2), type: "Standup Invention Lab I" },
      { op: "set_name", name: "" },
      { op: "fit", type: "Damage Control II" },
      { op: "fit", type: "High-grade Snake Alpha", refused: true },
      { op: "fit", type: "Strong Blue Pill Booster", refused: true },
      { op: "unfit_to_cargo", item: service(1), refused: true },
      { op: "copy_to_bay", item: service(1), bay: "cargo", refused: true },
      { op: "fit", type: "Standup Templar I" },
      { op: "squadron_size", item: tube(0), quantity: 4 },
      { op: "strip", keep: true },
      { op: "strip", keep: false },
    ],
  },
  {
    name: "mutated modules",
    eft: `[Drake, Mutated]
Ballistic Control System II

Large Shield Extender II
Large Shield Extender II

Heavy Missile Launcher II, Scourge Fury Heavy Missile
`,
    steps: [
      { op: "mutate", item: medium(0), roll: { base: EXTENDER, plasmid: 0, kind: "best" } },
      { op: "mutate", item: medium(0), roll: { base: EXTENDER, plasmid: 0, kind: "best" }, refused: true },
      { op: "mutate", item: medium(0), roll: { base: EXTENDER, plasmid: 1, kind: "worst" } },
      { op: "mutate", item: high(0), roll: { base: EXTENDER, plasmid: 0, kind: "best" }, refused: true },
      { op: "move", item: medium(0), to: medium(2), copy: true },
      { op: "mutate", item: medium(0) },
      { op: "mutate", item: medium(0), refused: true },
      { op: "unfit_to_cargo", item: medium(2) },
      { op: "fit_bay_item", item: { type: "cargo", name: EXTENDER, mutated: true }, target: medium(1), keep: true },
      { op: "fit_bay_item", item: { type: "cargo", name: EXTENDER, mutated: true }, target: medium(1) },
      { op: "fit_mutated", roll: { base: EXTENDER, plasmid: 0, kind: "base" } },
      { op: "fit", type: EXTENDER, target: { type: "cargo" } },
      { op: "fit", type: EXTENDER, target: { type: "cargo" } },
      {
        op: "mutate_bay_item",
        item: { type: "cargo", name: EXTENDER },
        roll: { base: EXTENDER, plasmid: 0, kind: "best" },
      },
      { op: "item_quantity", item: { type: "cargo", name: EXTENDER, mutated: true }, quantity: 2 },
      { op: "fit_bay_item", item: { type: "cargo", name: EXTENDER, mutated: true } },
      { op: "mutate_bay_item", item: { type: "cargo", name: EXTENDER, mutated: true } },
      { op: "item_quantity", item: { type: "cargo", name: EXTENDER }, quantity: 0 },
      { op: "fit_mutated", roll: { base: EXTENDER, plasmid: 0, kind: "best" }, target: medium(0) },
      { op: "fit_mutated", roll: { base: EXTENDER, plasmid: 0, kind: "worst" }, target: high(1), refused: true },
      { op: "fit_mutated", roll: { base: EXTENDER, plasmid: 0, kind: "worst" } },
      { op: "fit_mutated", roll: { base: EXTENDER, plasmid: 0, kind: "worst" } },
      { op: "fit_mutated", roll: { base: EXTENDER, plasmid: 0, kind: "worst" }, refused: true },
      { op: "swap", item: medium(0), type: EXTENDER },
    ],
  },
  {
    name: "mutated drones",
    eft: `[Vexor, Mutated drones]


Hammerhead II x5
`,
    steps: [
      { op: "mutate_drones", base: HAMMERHEAD, roll: { base: HAMMERHEAD, plasmid: 0, kind: "best" } },
      { op: "active_mutated_drones", base: HAMMERHEAD, count: 2 },
      { op: "mutated_drone_quantity", base: HAMMERHEAD, count: 7 },
      {
        op: "mutated_drones",
        base: HAMMERHEAD,
        rolls: [
          { base: HAMMERHEAD, plasmid: 0, kind: "best" },
          { base: HAMMERHEAD, plasmid: 0, kind: "worst" },
          { base: HAMMERHEAD, plasmid: 0, kind: "worst" },
        ],
      },
      { op: "mutated_drone_quantity", base: HAMMERHEAD, count: 4 },
      { op: "fit_mutated", roll: { base: HAMMERHEAD, plasmid: 0, kind: "base" } },
      { op: "fit", type: HAMMERHEAD },
      { op: "active_drones", type: HAMMERHEAD, count: 1 },
      { op: "quantity", bay: "drone_bay", type: HAMMERHEAD, quantity: 3 },
      { op: "remove_row", bay: "drone_bay", type: HAMMERHEAD },
      { op: "fit_bay_item", item: { type: "drone_bay", name: HAMMERHEAD, mutated: true }, refused: true },
      { op: "mutate_drones", base: HAMMERHEAD },
      { op: "mutate_drones", base: HAMMERHEAD, refused: true },
      { op: "fit", type: HAMMERHEAD, target: { type: "cargo" } },
      { op: "fit", type: HAMMERHEAD, target: { type: "cargo" } },
      {
        op: "mutate_bay_item",
        item: { type: "cargo", name: HAMMERHEAD },
        roll: { base: HAMMERHEAD, plasmid: 0, kind: "best" },
      },
      { op: "fit_bay_item", item: { type: "cargo", name: HAMMERHEAD, mutated: true }, keep: true },
      { op: "fit_bay_item", item: { type: "cargo", name: HAMMERHEAD, mutated: true } },
    ],
  },
  {
    name: "implants and boosters",
    eft: `[Wolf, Pod]
Gyrostabilizer II

200mm AutoCannon II, Republic Fleet EMP S

High-grade Snake Alpha
Eifyr and Co. 'Rogue' Navigation NN-605

Strong Blue Pill Booster
`,
    steps: [
      { op: "fit", type: "High-grade Snake Beta" },
      { op: "fit", type: "High-grade Amulet Alpha" },
      { op: "fit", type: "High-grade Amulet Alpha", refused: true },
      { op: "fit", type: "Standard Drop Booster" },
      { op: "fit", type: "High-grade Snake Alpha", target: implant(2), refused: true },
      { op: "swap", item: implant(1), type: "Low-grade Snake Alpha" },
      { op: "swap", item: booster(1), type: "Synth Blue Pill Booster" },
      { op: "remove", item: implant(2) },
      { op: "unfit_to_cargo", item: booster(1) },
      { op: "strip", keep: false },
    ],
  },
  {
    name: "charges",
    eft: `[Caracal, Charges]


Sensor Booster II, Scan Resolution Script
Sensor Booster II

Rapid Light Missile Launcher II, Scourge Fury Light Missile
Rapid Light Missile Launcher II
Rapid Light Missile Launcher II
`,
    steps: [
      { op: "fit", type: "Nova Fury Light Missile" },
      { op: "fit", type: "Inferno Fury Light Missile", target: high(1) },
      { op: "fit", type: "Targeting Range Script" },
      { op: "fit", type: "Scourge Heavy Missile", refused: true },
      { op: "fit", type: "Nova Fury Light Missile", target: medium(0), refused: true },
      { op: "unload_charge", item: medium(1) },
      { op: "swap", item: medium(0), type: "Sensor Booster I" },
      { op: "swap", item: high(0), type: "Heavy Missile Launcher II" },
      { op: "fit", type: "Scourge Fury Light Missile", target: { type: "cargo" } },
      { op: "fit_from", bay: "cargo", type: "Scourge Fury Light Missile", target: high(1) },
      { op: "fit_from", bay: "cargo", type: "Scourge Fury Light Missile" },
    ],
  },
  {
    name: "cargo",
    eft: `[Vexor, Cargo]
Damage Control II

10MN Afterburner II

Heavy Electron Blaster II, Caldari Navy Antimatter Charge M



Drone Damage Amplifier II x2
Caldari Navy Antimatter Charge M x500
Nanite Repair Paste x50
Hobgoblin II x3
`,
    steps: [
      { op: "quantity", bay: "cargo", type: "Nanite Repair Paste", quantity: 10 },
      { op: "quantity", bay: "cargo", type: "Nanite Repair Paste", quantity: 10, refused: true },
      { op: "quantity", bay: "cargo", type: "Tritanium", quantity: 10, refused: true },
      { op: "fit_from", bay: "cargo", type: AMP },
      { op: "fit_from", bay: "cargo", type: AMP, target: low(0) },
      { op: "fit_from", bay: "cargo", type: AMP, refused: true },
      { op: "fit_from", bay: "cargo", type: "Caldari Navy Antimatter Charge M", refused: true },
      { op: "fit_from", bay: "cargo", type: "Nanite Repair Paste", refused: true },
      { op: "fit_from", bay: "cargo", type: "Hobgoblin II" },
      { op: "fit_bay_item", item: { type: "cargo", name: "Damage Control II" }, target: low(1), keep: true },
      { op: "fit_bay_item", item: { type: "cargo", name: "Damage Control II" }, target: low(2) },
      { op: "fit", type: "Tritanium", refused: true },
      { op: "fit", type: "Tritanium", target: { type: "cargo" } },
      { op: "fit", type: "Rifter", target: { type: "cargo" }, refused: true },
      { op: "item_quantity", item: { type: "cargo", name: "Tritanium" }, quantity: 100000 },
      { op: "remove_row", bay: "cargo", type: "Tritanium" },
      { op: "unfit_to_cargo", item: high(0) },
      { op: "empty_bay", bay: "cargo" },
    ],
  },
  {
    name: "rigs and overload",
    eft: `[Hurricane, Rigs]
Gyrostabilizer II
1600mm Steel Plates II

50MN Microwarpdrive II

425mm AutoCannon II, Republic Fleet EMP M

Medium Trimark Armor Pump I
`,
    steps: [
      { op: "fit", type: "Medium Trimark Armor Pump I" },
      { op: "fit", type: "Medium Projectile Burst Aerator II" },
      { op: "fit", type: "Medium Trimark Armor Pump I", refused: true },
      { op: "fit", type: "Small Trimark Armor Pump I", target: rig(0) },
      { op: "move", item: rig(0), to: rig(2) },
      { op: "set_state", item: high(0), state: "overload" },
      { op: "set_state", item: medium(0), state: "offline" },
      { op: "swap", item: rig(2), type: "Medium Trimark Armor Pump II" },
      { op: "fit", type: "Medium Energy Neutralizer II" },
      { op: "fit", type: "Warp Disruptor II" },
      { op: "unfit_to_cargo", item: rig(1) },
      { op: "strip", keep: true },
    ],
  },
  {
    name: "launchers on a stealth bomber",
    eft: `[Manticore, Bombs]
Ballistic Control System II


Torpedo Launcher II, Nova Rage Torpedo
Bomb Launcher I, Scorch Bomb
Covert Ops Cloaking Device II
`,
    steps: [
      { op: "fit", type: "Shrapnel Bomb" },
      { op: "set_state", item: high(2), state: "offline" },
      { op: "fit", type: "Torpedo Launcher II" },
      { op: "swap", item: high(0), type: "Torpedo Launcher I" },
      { op: "fit", type: "Caldari Navy Nova Torpedo" },
    ],
  },
  {
    name: "mining",
    eft: `[Procurer, Mining]
Mining Laser Upgrade II

Medium Shield Extender II

Modulated Strip Miner II, Veldspar Mining Crystal II

Hobgoblin II x5
`,
    steps: [
      { op: "fit", type: "Scordite Mining Crystal II" },
      { op: "active_drones", type: HOBGOBLIN, count: 0 },
      { op: "active_drones", type: HOBGOBLIN, count: 5 },
      { op: "fit", type: "Modulated Strip Miner II" },
      { op: "set_state", item: high(0), state: "online" },
    ],
  },
];
