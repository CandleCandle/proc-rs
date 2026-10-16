use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::{Hash, Hasher},
    ops,
    rc::Rc,
};

use enum_id::EnumId;
use itertools::Itertools;
use serde::{Deserialize, Serialize};

use crate::{
    dataset::{DataSetConf, ModifierStyle}, hydration::{Dehydrate, Rehydrate},
};

pub trait DataParser {
    fn parse(&self, jsons: &mut BTreeMap<String, String>) -> Result<Data, String>;
    fn files_to_fetch_list(&self, conf: &DataSetConf) -> BTreeMap<String, String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Data {
    pub items: HashMap<String, Rc<Item>>,
    pub factory_groups: HashMap<String, Rc<FactoryGroup>>,
    pub factories: HashMap<String, Rc<Factory>>,
    pub processes: HashMap<String, Rc<Process>>,
}
impl Data {
    pub fn item(&self, id: &str) -> Option<Rc<Item>> {
        self.items.get(id).cloned()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Factory {
    pub id: String,
    pub display: String,
    pub groups: Vec<Rc<FactoryGroup>>,
    pub duration_multiplier: f64,
    pub inputs_multiplier: f64,
    pub outputs_multiplier: f64,
}
impl Default for Factory {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            display: "Default".to_string(),
            groups: vec![Rc::new(FactoryGroup::default())],
            duration_multiplier: 1.0,
            inputs_multiplier: 1.0,
            outputs_multiplier: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactoryGroup {
    pub id: String,
}
impl Default for FactoryGroup {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
        }
    }
}

// #[derive(Debug, Clone, PartialEq)]
// struct ProcessGroup {
//     processes: Vec<ProcessCount>,
// }

// #[derive(Debug, Clone, PartialEq)]
// struct ProcessCount {
//     process: ActiveProcess,
//     count: f64,
// }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Process {
    pub id: String,
    pub display: String,
    pub duration: f64,
    pub groups: Vec<Rc<FactoryGroup>>,
    pub inputs: Vec<Stack>,
    pub inputs_unmod: Vec<Stack>,
    pub outputs: Vec<Stack>,
    pub outputs_unmod: Vec<Stack>,
}
impl From<ProcessBuilder> for Process {
    fn from(pb: ProcessBuilder) -> Self {
        Process {
            id: pb.id.unwrap(),
            display: pb.display.unwrap(),
            duration: pb.duration.unwrap(),
            groups: pb.groups,
            inputs: pb.inputs,
            inputs_unmod: pb.inputs_unmod,
            outputs: pb.outputs,
            outputs_unmod: pb.outputs_unmod,
        }
    }
}

#[derive(Default)]
pub struct ProcessBuilder {
    id: Option<String>,
    display: Option<String>,
    duration: Option<f64>,
    groups: Vec<Rc<FactoryGroup>>,
    inputs: Vec<Stack>,
    inputs_unmod: Vec<Stack>,
    outputs: Vec<Stack>,
    outputs_unmod: Vec<Stack>,
}
impl ProcessBuilder {
    pub fn new() -> Self {
        ProcessBuilder {
            ..Default::default()
        }
    }
    pub fn id(mut self, id: String) -> Self {
        self.id = Some(id);
        self
    }
    pub fn display(mut self, display: String) -> Self {
        self.display = Some(display);
        self
    }
    pub fn duration(mut self, duration: f64) -> Self {
        self.duration = Some(duration);
        self
    }
    pub fn group(mut self, group: Rc<FactoryGroup>) -> Self {
        self.groups.push(group);
        self
    }
    pub fn with_input(mut self, input: Stack) -> Self {
        self.inputs.push(input);
        self
    }
    pub fn with_input_unmod(mut self, input: Stack) -> Self {
        self.inputs_unmod.push(input);
        self
    }
    pub fn with_output(mut self, output: Stack) -> Self {
        self.outputs.push(output);
        self
    }
    pub fn with_output_unmod(mut self, output: Stack) -> Self {
        self.outputs_unmod.push(output);
        self
    }
    pub fn build(self) -> Process {
        Process {
            id: self.id.unwrap(),
            display: self.display.unwrap(),
            duration: self.duration.unwrap(),
            groups: self.groups,
            inputs: self.inputs,
            inputs_unmod: self.inputs_unmod,
            outputs: self.outputs,
            outputs_unmod: self.outputs_unmod,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveProcess {
    process: Rc<Process>,
    factory: Rc<Factory>,
    modifier_style: ModifierStyle,
    duration_modifier: f64, // TODO rename these to *_modifier, so that ModifierStyle makes more sense.
    inputs_modifier: f64,
    outputs_modifier: f64,
}
impl ActiveProcess {
    pub fn new(
        process: Rc<Process>,
        factory: Rc<Factory>,
        modifier_style: ModifierStyle,
        duration_modifier: f64,
        inputs_modifier: f64,
        outputs_modifier: f64,
    ) -> Self {
        Self {
            process,
            factory,
            modifier_style,
            duration_modifier,
            inputs_modifier,
            outputs_modifier,
        }
    }

    pub fn id(&self) -> &str {
        &self.process.id
    }

    pub fn display(&self) -> &str {
        &self.process.display
    }

    pub fn factory(&self) -> Rc<Factory> {
        self.factory.clone()
    }

    pub fn extract_factory_groups(&self) -> Vec<Rc<FactoryGroup>> {
        self.process.groups.clone()
    }

    pub fn duration(&self) -> f64 {
        // self.process.duration * self.factory.duration_multiplier * self.duration_modifier
        self.process.duration * self.factory.duration_multiplier * self.modifier_style.to_multiplier(self.duration_modifier)
    }

    fn io_calc(
        modifiable: &[Stack],
        unmodifiable: &[Stack],
        multiplier: f64,
        duration: f64,
    ) -> Vec<Stack> {
        let unmodified = unmodifiable
            .iter()
            .map(|s| Stack::new(s.item.clone(), s.quantity / duration));

        let modified = modifiable
            .iter()
            .map(|s| Stack::new(s.item.clone(), multiplier * s.quantity / duration));

        let all = unmodified
            .chain(modified)
            .sorted_by(|a, b| a.item.id.cmp(&b.item.id));

        let mut result: Vec<Stack> = Vec::new();
        for stack in all {
            let last = result.pop();
            match last {
                Some(stk) => {
                    if stk.item.id == stack.item.id {
                        result.push(stack + stk.quantity);
                    } else {
                        result.push(stk);
                        result.push(stack);
                    }
                }
                None => result.push(stack),
            }
        }
        result
    }

    pub fn inputs(&self) -> Vec<Stack> {
        Self::io_calc(
            &self.process.inputs,
            &self.process.inputs_unmod,
            // self.inputs_modifier * self.factory.inputs_multiplier,
            self.modifier_style.to_multiplier(self.inputs_modifier) * self.factory.inputs_multiplier,
            // self.modifier_style.to_multiplier(self.inputs_modifier) * self.factory.inputs_multiplier,
            self.duration(),
        )
    }

    pub fn outputs(&self) -> Vec<Stack> {
        Self::io_calc(
            &self.process.outputs,
            &self.process.outputs_unmod,
            self.modifier_style.to_multiplier(self.outputs_modifier) * self.factory.outputs_multiplier,
            self.duration(),
        )
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct DehydratedActiveProcess {
    #[serde(rename = "p")]
    process: String,
    #[serde(rename = "f")]
    factory: String,
    #[serde(rename = "m")]
    modifier_style: String,
    #[serde(rename = "d")]
    duration_modifier: f64,
    #[serde(rename = "i")]
    inputs_modifier: f64,
    #[serde(rename = "o")]
    outputs_modifier: f64,
}

impl Dehydrate<DehydratedActiveProcess> for ActiveProcess {
    fn dehydrate(&self) -> DehydratedActiveProcess {
        DehydratedActiveProcess {
            process: self.process.id.clone(),
            factory: self.factory.id.clone(),
            modifier_style: self.modifier_style.name(),
            duration_modifier: self.duration_modifier,
            inputs_modifier: self.inputs_modifier,
            outputs_modifier: self.outputs_modifier,
        }
    }
}
impl Rehydrate<&Data, ActiveProcess, String> for DehydratedActiveProcess {
    async fn rehydrate(&self, data: &Data) -> Result<ActiveProcess, String> {
        Ok(ActiveProcess {
            process: data
                .processes
                .get(&self.process)
                .cloned()
                .ok_or_else(|| format!("missing process {} in data", self.process))?,
            factory: data
                .factories
                .get(&self.factory)
                .cloned()
                .ok_or_else(|| format!("missing factory {} in data", self.factory))?,
            modifier_style: self.modifier_style.clone().try_into()?,
            duration_modifier: self.duration_modifier,
            inputs_modifier: self.inputs_modifier,
            outputs_modifier: self.outputs_modifier,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    pub item: Rc<Item>,
    pub quantity: f64,
}
impl Stack {
    pub fn new(item: Rc<Item>, quantity: f64) -> Self {
        Stack { item, quantity }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct DehydratedStack {
    #[serde(rename = "i")]
    item: String,
    #[serde(rename = "q")]
    quantity: f64,
}
impl Dehydrate<DehydratedStack> for Stack {
    fn dehydrate(&self) -> DehydratedStack {
        DehydratedStack {
            item: self.item.id.clone(),
            quantity: self.quantity,
        }
    }
}
impl Rehydrate<&Data, Stack, String> for DehydratedStack {
    async fn rehydrate(&self, data: &Data) -> Result<Stack, String> {
        Ok(Stack {
            item: data
                .items
                .get(&self.item)
                .cloned()
                .ok_or_else(|| format!("missing item {} in data", self.item))?,
            quantity: self.quantity,
        })
    }
}

impl<'a> FromIterator<&'a Stack> for Stack {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = &'a Stack>,
    {
        let mut q = 0.0;
        let mut i: Option<Rc<Item>> = None;
        for s in iter {
            if i.is_none() {
                i = Some(s.item.clone());
            }
            q += s.quantity;
        }
        Stack {
            item: i.unwrap(),
            quantity: q,
        }
    }
}

impl ops::Mul<f64> for &Stack {
    type Output = Stack;
    fn mul(self, rhs: f64) -> Stack {
        Stack {
            item: self.item.clone(),
            quantity: self.quantity * rhs,
        }
    }
}
impl ops::Mul<f64> for Stack {
    type Output = Stack;
    fn mul(self, rhs: f64) -> Stack {
        Stack {
            item: self.item.clone(),
            quantity: self.quantity * rhs,
        }
    }
}
impl ops::Add<f64> for Stack {
    type Output = Stack;
    fn add(self, rhs: f64) -> Self::Output {
        Stack {
            item: self.item.clone(),
            quantity: self.quantity + rhs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub classification: Classification,
    pub display: String,
}
impl Item {
    pub fn named(id: String, classification: Classification, display: String) -> Self {
        Self {
            id,
            classification,
            display,
        }
    }
    pub fn new(id: String) -> Self {
        Self {
            id: id.clone(),
            classification: Classification::Solid,
            display: id,
        }
    }
}
impl Hash for Item {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct DehydratedItem {
    #[serde(rename = "i")]
    item: String,
}
impl Dehydrate<DehydratedItem> for Item {
    fn dehydrate(&self) -> DehydratedItem {
        DehydratedItem {
            item: self.id.clone(),
        }
    }
}
impl Rehydrate<&Data, Rc<Item>, String> for DehydratedItem {
    async fn rehydrate(&self, data: &Data) -> Result<Rc<Item>, String> {
        data.items
            .get(&self.item)
            .cloned()
            .ok_or_else(|| format!("missing item {} in data", self.item))
    }
}
// // XXX possible to derive a Display using the enum names?
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Classification {
    Energy,
    Gas,
    Liquid,
    Solid,
    Fluid, // liquid or gas
}

#[derive(Default)]
pub struct StackSet {
    combined: Vec<Stack>,
}

impl StackSet {
    pub fn add(&mut self, stack: Stack) {
        self.combined.push(stack);
    }

    pub fn sum_negative(&self, item: &Rc<Item>) -> Stack {
        [Stack {
            item: item.clone(),
            quantity: 0.0,
        }]
        .iter()
        .chain(self.combined.iter())
        .filter(|s| s.item.id == item.id)
        .filter(|s| s.quantity <= 0.0)
        .collect()
    }

    pub fn sum_positive(&self, item: &Rc<Item>) -> Stack {
        [Stack {
            item: item.clone(),
            quantity: 0.0,
        }]
        .iter()
        .chain(self.combined.iter())
        .filter(|s| s.item.id == item.id)
        .filter(|s| s.quantity >= 0.0)
        .collect()
    }

    pub fn sum(&self, item: &Rc<Item>) -> Stack {
        [Stack {
            item: item.clone(),
            quantity: 0.0,
        }]
        .iter()
        .chain(self.combined.iter())
        .filter(|s| s.item.id == item.id)
        .collect()
    }

    pub fn contained_items(&self) -> BTreeSet<Rc<Item>> {
        self.combined.iter().map(|s| s.item.clone()).collect()
    }
}

#[cfg(test)]
mod test {

    use crate::fixtures::simple_data_fixture;

    use super::*;

    #[test]
    fn stackset_sums() {
        let mut undertest = StackSet::default();
        let i0 = Rc::new(Item::new("id0".to_string()));
        let i1 = Rc::new(Item::new("id1".to_string()));
        undertest.add(Stack::new(i0.clone(), 1.0));
        undertest.add(Stack::new(i0.clone(), -4.0));
        undertest.add(Stack::new(i1.clone(), 7.0));

        assert_eq!(undertest.sum(&i0).quantity, -3.0);
    }

    #[test]
    fn stackset_sums_missing() {
        let mut undertest = StackSet::default();
        let i0 = Rc::new(Item::new("id0".to_string()));
        let i1 = Rc::new(Item::new("id1".to_string()));
        let i2 = Rc::new(Item::new("id2".to_string()));
        undertest.add(Stack::new(i0.clone(), 1.0));
        undertest.add(Stack::new(i1.clone(), 3.0));

        assert_eq!(undertest.sum(&i2).quantity, 0.0);
    }

    #[test]
    fn stackset_sums_negative() {
        let mut undertest = StackSet::default();
        let i0 = Rc::new(Item::new("id0".to_string()));
        let i1 = Rc::new(Item::new("id1".to_string()));
        undertest.add(Stack::new(i0.clone(), -1.0));
        undertest.add(Stack::new(i0.clone(), -7.0));
        undertest.add(Stack::new(i0.clone(), 3.0));
        undertest.add(Stack::new(i1.clone(), 5.0));

        assert_eq!(undertest.sum_negative(&i0).quantity, -8.0);
    }

    #[test]
    fn stackset_sums_positive() {
        let mut undertest = StackSet::default();
        let i0 = Rc::new(Item::new("id0".to_string()));
        let i1 = Rc::new(Item::new("id1".to_string()));
        undertest.add(Stack::new(i0.clone(), 5.0));
        undertest.add(Stack::new(i0.clone(), 3.0));
        undertest.add(Stack::new(i0.clone(), -1.0));
        undertest.add(Stack::new(i1.clone(), 7.0));

        assert_eq!(undertest.sum_positive(&i0).quantity, 8.0);
    }

    #[test]
    fn active_process_inputs_are_scaled_by_duration() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("slow_a_maker").unwrap().clone(),
            Rc::new(Factory::default()),
            ModifierStyle::Multiplier,
            1.0,
            1.0,
            1.0,
        );
        let actual = ap.inputs();
        let expected = vec![
            Stack::new(data.item("part_1").unwrap(), 1.0),
            Stack::new(data.item("part_2").unwrap(), 0.4),
        ];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_outputs_are_scaled_by_duration() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("slow_a_maker").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            1.0,
            1.0,
            1.0,
        );
        let actual = ap.outputs();
        let expected = vec![Stack::new(data.item("part_3").unwrap(), 1.0)];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_duration_is_modified() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            2.0,
            1.0,
            1.0,
        );
        let actual = ap.duration();
        let expected = 2.0;
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_duration_is_modified_with_factory_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("just_basic2").unwrap().clone(),
            ModifierStyle::Multiplier,
            3.0,
            1.0,
            1.0,
        );
        let actual = ap.duration();
        let expected = 1.5;
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_inputs_are_scaled_by_duration_with_duration_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            2.0,
            1.0,
            1.0,
        );
        let actual = ap.inputs();
        let expected = vec![
            Stack::new(data.item("part_1").unwrap(), 2.5),
            Stack::new(data.item("part_2").unwrap(), 1.0),
        ];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_outputs_are_scaled_by_duration_with_duration_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            2.0,
            1.0,
            1.0,
        );
        let actual = ap.outputs();
        let expected = vec![Stack::new(data.item("part_3").unwrap(), 2.5)];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_outputs_are_scaled_by_output_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("output_modifier").unwrap().clone(),
            ModifierStyle::Multiplier,
            1.0,
            1.0,
            1.0,
        );
        let actual = ap.outputs();
        let expected = vec![Stack::new(data.item("part_3").unwrap(), 10.0)];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_inputs_are_scaled_by_input_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("input_modifier").unwrap().clone(),
            ModifierStyle::Multiplier,
            1.0,
            1.0,
            1.0,
        );
        let actual = ap.inputs();
        let expected = vec![
            Stack::new(data.item("part_1").unwrap(), 10.0),
            Stack::new(data.item("part_2").unwrap(), 4.0),
        ];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_inputs_are_scaled_by_duration_with_input_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            1.0,
            2.0,
            1.0,
        );
        let actual = ap.inputs();
        let expected = vec![
            Stack::new(data.item("part_1").unwrap(), 10.0),
            Stack::new(data.item("part_2").unwrap(), 4.0),
        ];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_outputs_are_scaled_by_duration_with_output_modifier() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("make_a").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            1.0,
            1.0,
            3.0,
        );
        let actual = ap.outputs();
        let expected = vec![Stack::new(data.item("part_3").unwrap(), 15.0)];
        assert_eq!(expected, actual);
    }

    #[test]
    fn active_process_with_unmodifiable_inputs() {
        let items = [
            Rc::new(Item::new("id_0".to_string())),
            Rc::new(Item::new("id_1".to_string())),
            Rc::new(Item::new("id_2".to_string())),
        ];
        let proc = Rc::new(
            ProcessBuilder::new()
                .id("proc".to_string())
                .display("proc".to_string())
                .group(Rc::new(FactoryGroup {
                    id: "none".to_string(),
                }))
                .duration(1.0)
                .with_input(Stack {
                    item: items[0].clone(),
                    quantity: 5.0,
                })
                .with_input_unmod(Stack {
                    item: items[0].clone(),
                    quantity: 5.0,
                })
                .with_input(Stack {
                    item: items[1].clone(),
                    quantity: 1.0,
                })
                .with_output_unmod(Stack {
                    item: items[0].clone(),
                    quantity: 4.0,
                })
                .with_output(Stack {
                    item: items[2].clone(),
                    quantity: 2.0,
                })
                .build(),
        );

        let ap = ActiveProcess::new(
            proc.clone(),
            Rc::new(Factory::default()),
            ModifierStyle::Multiplier,
            1.0, 2.0, 3.0);

        assert_eq!(
            15.0,
            ap.inputs()
                .iter()
                .filter(|s| s.item.id == "id_0")
                .next()
                .unwrap()
                .quantity
        );
        assert_eq!(
            2.0,
            ap.inputs()
                .iter()
                .filter(|s| s.item.id == "id_1")
                .next()
                .unwrap()
                .quantity
        );
        assert_eq!(
            4.0,
            ap.outputs()
                .iter()
                .filter(|s| s.item.id == "id_0")
                .next()
                .unwrap()
                .quantity
        );
        assert_eq!(
            6.0,
            ap.outputs()
                .iter()
                .filter(|s| s.item.id == "id_2")
                .next()
                .unwrap()
                .quantity
        );
    }

    #[test]
    fn active_process_modifies_based_on_multiplier_modifier_style() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("modifiers").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Multiplier,
            2.0,
            3.0,
            5.0,
        );
        assert_eq!(4.0, ap.duration());
        assert_eq!(vec![Stack::new(data.item("part_1").unwrap(), 4.5)], ap.inputs());
        assert_eq!(vec![Stack::new(data.item("part_2").unwrap(), 10.0)], ap.outputs());
    }

    #[test]
    fn active_process_modifies_based_on_percent_modifier_style() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("modifiers").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::Percent,
            200.0,
            300.0,
            500.0,
        );
        assert_eq!(4.0, ap.duration());
        assert_eq!(vec![Stack::new(data.item("part_1").unwrap(), 4.5)], ap.inputs());
        assert_eq!(vec![Stack::new(data.item("part_2").unwrap(), 10.0)], ap.outputs());
    }

    #[test]
    fn active_process_modifies_based_on_percent_addition_modifier_style() {
        let data = simple_data_fixture();
        let ap = ActiveProcess::new(
            data.processes.get("modifiers").unwrap().clone(),
            data.factories.get("basic").unwrap().clone(),
            ModifierStyle::PercentAddition,
            100.0,
            200.0,
            400.0,
        );
        assert_eq!(4.0, ap.duration());
        assert_eq!(vec![Stack::new(data.item("part_1").unwrap(), 4.5)], ap.inputs());
        assert_eq!(vec![Stack::new(data.item("part_2").unwrap(), 10.0)], ap.outputs());
    }

}
