//! The items a fit can have, in EVE's market groups.

use std::collections::{BTreeMap, HashMap};

use esf_data::Sde;
use esf_dogma_engine::Slot;

use crate::{Game, Placement, game::category};

const SHIPS: i32 = 4;
const SHIP_EQUIPMENT: i32 = 9;
const CHARGES: i32 = 11;
const IMPLANTS_AND_BOOSTERS: i32 = 24;
const FESTIVAL: i32 = 1663;
/// Drones, rigs, subsystems, structure equipment and structure modifications.
const MORE_MODULES: [i32; 5] = [157, 1111, 1112, 2202, 2203];

const FACTIONS: [(i32, &str); 4] =
    [(500_003, "Amarr"), (500_001, "Caldari"), (500_004, "Gallente"), (500_002, "Minmatar")];

/// The folders EVE shows after the other types of a group, with the meta group each has its icon from.
const FOLDERS: [(&str, i32); 3] = [("Faction & Storyline", 4), ("Officer", 5), ("Deadspace", 6)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Modules,
    Charges,
    Implants,
}

impl Tab {
    fn has(self, category: i32) -> bool {
        match self {
            Self::Modules => matches!(
                category,
                category::MODULE
                    | category::DRONE
                    | category::SUBSYSTEM
                    | category::STRUCTURE_MODULE
                    | category::FIGHTER
            ),
            Self::Charges => category == category::CHARGE,
            Self::Implants => category == category::IMPLANT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Branch(Branch),
    Type(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// Stays the same when the tree is built again.
    pub key: Key,
    pub label: String,
    pub icon: Option<Icon>,
    pub nodes: Vec<Node>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Market(i32),
    /// Of a market group.
    Folder(i32, usize),
    Group(i32),
    /// Of a group of hulls.
    Race(i32, usize),
    Slot(Slot),
}

/// Whose icon to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    MarketGroup(i32),
    MetaGroup(i32),
    Faction(i32),
}

struct MarketGroup {
    name: String,
    /// Both sorted by name.
    children: Vec<i32>,
    types: Vec<i32>,
}

pub(crate) struct Market {
    groups: HashMap<i32, MarketGroup>,
    roots: Vec<i32>,
    /// Sorted by name.
    hulls: Vec<i32>,
}

impl Market {
    pub fn new(sde: &Sde) -> Self {
        let mut groups = HashMap::new();
        let mut listed: Vec<_> = sde.root().market_groups().into_iter().flatten().collect();
        listed.sort_by_cached_key(|group| sort_key(group.name()));
        for group in &listed {
            groups.insert(
                group.id(),
                MarketGroup { name: group.name().to_owned(), children: Vec::new(), types: Vec::new() },
            );
        }
        let mut roots = Vec::new();
        for group in &listed {
            match groups.get_mut(&group.parent_group_id()) {
                Some(parent) => parent.children.push(group.id()),
                None => roots.push(group.id()),
            }
        }

        let mut types: Vec<_> = sde.types().filter(|one| one.published() && one.market_group_id() != 0).collect();
        types.sort_by_cached_key(|one| sort_key(one.name()));
        let mut hulls = Vec::new();
        for one in types {
            if matches!(one.category_id(), category::SHIP | category::STRUCTURE) {
                hulls.push(one.id());
            }
            if let Some(group) = groups.get_mut(&one.market_group_id()) {
                group.types.push(one.id());
            }
        }
        Self { groups, roots, hulls }
    }
}

type Keep<'a> = &'a dyn Fn(i32) -> bool;

impl Game {
    /// The hulls by group and race.
    pub fn hulls(&self, keep: Keep) -> Vec<Node> {
        let mut groups: BTreeMap<i32, BTreeMap<usize, Vec<i32>>> = BTreeMap::new();
        for &hull in self.market().hulls.iter().filter(|&&hull| keep(hull)) {
            let Some(found) = self.sde.get_type(hull) else { continue };
            let race = FACTIONS.iter().position(|(faction, _)| *faction == found.faction_id());
            let races = groups.entry(found.group_id()).or_default();
            races.entry(race.unwrap_or(FACTIONS.len())).or_default().push(hull);
        }
        let mut branches: Vec<Branch> = groups
            .into_iter()
            .map(|(group, races)| Branch {
                key: Key::Group(group),
                label: self.group(group).map_or(String::new(), |group| group.name().to_owned()),
                icon: None,
                nodes: races
                    .into_iter()
                    .map(|(race, mut hulls)| {
                        hulls.sort_by_key(|&hull| self.meta(hull));
                        let (name, icon) = match FACTIONS.get(race) {
                            Some(&(faction, name)) => (name, Icon::Faction(faction)),
                            None => ("Non-Empire", Icon::MarketGroup(SHIPS)),
                        };
                        Node::Branch(Branch {
                            key: Key::Race(group, race),
                            label: format!("{name} [{}]", hulls.len()),
                            icon: Some(icon),
                            nodes: hulls.into_iter().map(Node::Type).collect(),
                        })
                    })
                    .collect(),
            })
            .collect();
        branches.sort_by_cached_key(|branch| sort_key(&branch.label));
        branches.into_iter().map(Node::Branch).collect()
    }

    /// The groups of a tab, without those that have nothing left to show.
    pub fn market_tree(&self, tab: Tab, keep: Keep) -> Vec<Node> {
        let market = self.market();
        let children = |group: i32| market.groups.get(&group).map_or(&[][..], |group| &group.children);
        let build = |group: &i32| self.branch(tab, *group, keep);
        let mut branches: Vec<Branch> = match tab {
            Tab::Modules => children(SHIP_EQUIPMENT).iter().chain(&MORE_MODULES).filter_map(build).collect(),
            Tab::Charges => children(CHARGES).iter().filter_map(build).collect(),
            Tab::Implants => children(IMPLANTS_AND_BOOSTERS).iter().filter_map(build).collect(),
        };
        branches.sort_by_cached_key(|branch| (tab != Tab::Modules && is_last(branch), sort_key(&branch.label)));
        if tab == Tab::Charges {
            branches.extend(self.branch(tab, FESTIVAL, keep));
        }
        branches.into_iter().map(Node::Branch).collect()
    }

    fn branch(&self, tab: Tab, id: i32, keep: Keep) -> Option<Branch> {
        let group = self.market().groups.get(&id)?;
        let mut children: Vec<Branch> =
            group.children.iter().filter_map(|&child| self.branch(tab, child, keep)).collect();
        // The modules tab has everything of its groups, the other tabs only what they are about.
        let kept = |&one: &i32| {
            let category = || self.sde.get_type(one).map_or(0, |found| found.category_id());
            (tab == Tab::Modules || tab.has(category())) && keep(one)
        };
        let types: Vec<i32> = group.types.iter().copied().filter(kept).collect();
        let types = if tab == Tab::Modules {
            self.in_folders(id, types, true)
        } else {
            children.sort_by_key(is_last);
            let mut types = types;
            types.sort_by_key(|&one| self.meta(one));
            types.into_iter().map(Node::Type).collect()
        };
        if children.is_empty() && types.is_empty() {
            return None;
        }
        let nodes = children.into_iter().map(Node::Branch).chain(types).collect();
        Some(Branch { key: Key::Market(id), label: group.name.clone(), icon: Some(Icon::MarketGroup(id)), nodes })
    }

    /// What a search found: by root group, or only the types when they are all in one.
    pub fn market_search(&self, tab: Tab, keep: Keep) -> Vec<Node> {
        let mut found: Vec<Branch> = Vec::new();
        for &root in &self.market().roots {
            let mut types = Vec::new();
            self.collect(tab, root, keep, &mut types);
            if types.is_empty() {
                continue;
            }
            types.sort_by_cached_key(|&one| sort_key(self.type_name(one).unwrap_or_default()));
            found.push(Branch {
                key: Key::Market(root),
                label: self.market().groups[&root].name.clone(),
                icon: Some(Icon::MarketGroup(root)),
                nodes: self.in_folders(root, types, false),
            });
        }
        if found.len() == 1 {
            return found.remove(0).nodes;
        }
        found.into_iter().map(Node::Branch).collect()
    }

    fn collect(&self, tab: Tab, group: i32, keep: Keep, found: &mut Vec<i32>) {
        let Some(group) = self.market().groups.get(&group) else { return };
        let is_kept = |&one: &i32| self.sde.get_type(one).is_some_and(|one| tab.has(one.category_id())) && keep(one);
        found.extend(group.types.iter().copied().filter(is_kept));
        for &child in &group.children {
            self.collect(tab, child, keep, found);
        }
    }

    /// The charges a module takes.
    pub fn charge_list(&self, module: i32, keep: Keep) -> Vec<Node> {
        let mut charges: Vec<i32> = self.charges_of(module).into_iter().filter(|&one| keep(one)).collect();
        charges.sort_by_cached_key(|&one| sort_key(self.type_name(one).unwrap_or_default()));
        self.in_folders(module, charges, true)
    }

    /// The implants, and then the boosters, by slot.
    pub fn implant_slots(&self, keep: Keep) -> Vec<Node> {
        let mut slots: BTreeMap<(bool, u16), Branch> = BTreeMap::new();
        let mut stack = self.market_tree(Tab::Implants, keep);
        stack.reverse();
        while let Some(node) = stack.pop() {
            let one = match node {
                Node::Branch(branch) => {
                    stack.extend(branch.nodes.into_iter().rev());
                    continue;
                }
                Node::Type(one) => one,
            };
            let Some(Placement::Slot(slot)) = self.placement(one) else { continue };
            let (is_booster, index, kind) = match slot {
                Slot::Implant(index) => (false, u16::from(index), "Implant"),
                Slot::Booster(index) => (true, index, "Booster"),
                _ => continue,
            };
            let branch = slots.entry((is_booster, index)).or_insert_with(|| Branch {
                key: Key::Slot(slot),
                label: format!("{kind} Slot {index}"),
                icon: None,
                nodes: Vec::new(),
            });
            branch.nodes.push(Node::Type(one));
        }
        slots.into_values().map(Node::Branch).collect()
    }

    /// Types that are sorted by name, with those of a higher meta group in folders.
    fn in_folders(&self, group: i32, mut types: Vec<i32>, by_meta: bool) -> Vec<Node> {
        if by_meta {
            types.sort_by_key(|&one| self.meta(one));
        }
        let mut folders = [const { Vec::new() }; FOLDERS.len()];
        let mut nodes = Vec::new();
        for one in types {
            let into = match self.meta(one).0 {
                3 | 4 => &mut folders[0],
                5 => &mut folders[1],
                6 => &mut folders[2],
                _ => &mut nodes,
            };
            into.push(Node::Type(one));
        }
        for (index, (types, (label, meta_group))) in folders.into_iter().zip(FOLDERS).enumerate() {
            if !types.is_empty() {
                nodes.push(Node::Branch(Branch {
                    key: Key::Folder(group, index),
                    label: label.to_owned(),
                    icon: Some(Icon::MetaGroup(meta_group)),
                    nodes: types,
                }));
            }
        }
        nodes
    }

    /// Its meta group and meta level, which EVE sorts by.
    pub(crate) fn meta(&self, type_id: i32) -> (i32, i32) {
        let group = self.sde.get_type(type_id).map_or(0, |found| found.meta_group_id());
        // Those of structures count as their counterparts for ships.
        let group = match group {
            52 => 4,
            53 => 2,
            54 => 1,
            group => group,
        };
        (group, self.value(type_id, "metaLevelOld").unwrap_or(0.0) as i32)
    }
}

/// Outside of the modules tab, a group that only has types comes after those with groups.
fn is_last(branch: &Branch) -> bool {
    !branch.nodes.iter().any(|node| matches!(node, Node::Branch(_)))
}

/// Sorts text as a browser does in English: without case, and with punctuation in front.
pub(crate) fn sort_key(text: &str) -> Vec<u32> {
    const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let rank = |letter: char| PUNCTUATION.find(letter).map_or(letter as u32 + 64, |at| at as u32);
    text.chars().flat_map(char::to_lowercase).map(rank).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_punctuation_first_and_ignores_case() {
        let mut names = ["Afterburner", "10MN", "'Arbalest'", "abc", "Abd", "A b"];
        names.sort_by_cached_key(|name| sort_key(name));
        assert_eq!(names, ["'Arbalest'", "10MN", "A b", "abc", "Abd", "Afterburner"]);
    }
}
