use std::{
    collections::{BTreeMap, HashSet},
    rc::Rc,
};

use itertools::Itertools;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    dataset::{DataSetConfs, DehydratedDataSetConf}, hydration::{Dehydrate, Rehydrate}, model::{DehydratedActiveProcess, DehydratedItem, DehydratedStack, Factory},
};

use crate::{
    dataset::DataSetConf,
    model::{ActiveProcess, Data, Item, Process, Stack},
};

///
/// Provide a way to fetch the blob of json that represents the data contents
pub trait FetchDataSet {
    #[allow(async_fn_in_trait)]
    async fn fetch(&self, relative_path: &str) -> Result<String, String>;
    // fn fetch(&self, dataset_id: &String) -> impl Future<Output = Result<String, String>> + Send;
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
pub enum Units {
    #[default]
    Second,
    Minute,
    Custom(f64),
}
impl From<String> for Units {
    /*
     * plain "minute", "second"
     * int + m
     * int + s
     */
    fn from(value: String) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "second" => Units::Second,
            "minute" => Units::Minute,
            _ => Units::Custom(15.0), // attempt to parse as f64 XXX
        }
    }
}
impl ToString for Units {
    fn to_string(&self) -> String {
        match &self {
            Units::Second => "second".to_string(),
            Units::Minute => "minute".to_string(),
            Units::Custom(n) => format!("{n}/s"),
        }
    }
}
impl Units {
    pub fn to_short_string(&self) -> String {
        match &self {
            Units::Second => "s".to_string(),
            Units::Minute => "m".to_string(),
            Units::Custom(n) => format!("{n}"),
        }
    }
    pub fn normalise_to_second(&self, value: f64) -> f64 {
        let m = match self {
            Units::Second => 1.0,
            Units::Minute => 60.0,
            Units::Custom(m) => m.clone(),
        };
        value * m
    }
    pub fn normalise_from_second(&self, value: f64) -> f64 {
        let m = match self {
            Units::Second => 1.0,
            Units::Minute => 60.0,
            Units::Custom(m) => m.clone(),
        };
        value / m
    }
}

// XXX (re-)hydrate this attribute

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphConfiguration {
    datasets: Option<DataSetConfs>,
    // everything needed in order to make a graph, mutable so that the UI can make changes.
    // It should only allow graph generation when it has enough information to do something.
    current_data_set: Option<DataSetConf>,
    current_data: Option<Data>,
    units: Units,

    requirements: Vec<Stack>,
    import_export: Vec<Rc<Item>>,
    processes: Vec<ActiveProcess>,
}

impl Dehydrate<DehydratedGraphConfiguration> for GraphConfiguration {
    fn dehydrate(&self) -> DehydratedGraphConfiguration {
        DehydratedGraphConfiguration {
            current_data_set: self.current_data_set.as_ref().map(|d| d.dehydrate()),
            requirements: self.requirements.iter().map(|s| s.dehydrate()).collect(),
            import_export: self.import_export.iter().map(|io| io.dehydrate()).collect(),
            processes: self.processes.iter().map(|p| p.dehydrate()).collect(),
            units: self.units.to_string(),
        }
    }
}

impl<T> Rehydrate<T, GraphConfiguration, String> for DehydratedGraphConfiguration
where
    T: FetchDataSet,
{
    async fn rehydrate(&self, fetcher: T) -> Result<GraphConfiguration, String> {
        let datasets = fetcher.fetch("data/datasets.json")
            .await.map(|r| -> DataSetConfs {
                serde_json::from_str(&r).unwrap()
            })?;

        let current_data_set = datasets.datasets.iter().find(
            |ds| ds.id == self.current_data_set.as_ref().unwrap().id
        ).cloned();
        let current_data = match current_data_set.clone() {
            Some(d) => Some(d.into_data(fetcher).await?),
            None => None,
        };
        let mut requirements = Vec::with_capacity(self.requirements.len());
        if current_data.is_some() {
            for req in &self.requirements {
                requirements.push(req.rehydrate(current_data.as_ref().unwrap()).await.unwrap());
            }
        };
        let mut import_export = Vec::with_capacity(self.import_export.len());
        if current_data.is_some() {
            for io in &self.import_export {
                import_export.push(io.rehydrate(current_data.as_ref().unwrap()).await.unwrap());
            }
        };
        let mut processes = Vec::with_capacity(self.processes.len());
        if current_data.is_some() {
            for proc in &self.processes {
                processes.push(
                    proc.rehydrate(&current_data.as_ref().unwrap())
                        .await
                        .unwrap(),
                );
            }
        };

        Ok(GraphConfiguration {
            datasets: Some(datasets),
            current_data_set: current_data_set,
            current_data,
            units: Units::from(self.units.clone()),
            requirements,
            import_export,
            processes,
        })
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct DehydratedGraphConfiguration {
    #[serde(rename = "d")]
    current_data_set: Option<DehydratedDataSetConf>,
    #[serde(rename = "r")]
    requirements: Vec<DehydratedStack>,
    #[serde(rename = "io")]
    import_export: Vec<DehydratedItem>,
    #[serde(rename = "p")]
    processes: Vec<DehydratedActiveProcess>,
    #[serde(rename = "u")]
    units: String,

}

impl GraphConfiguration {
    pub fn new() -> GraphConfiguration {
        GraphConfiguration {
            datasets: None,
            current_data_set: None,
            current_data: None,
            units: Units::Second,
            requirements: vec![],
            import_export: vec![],
            processes: vec![],
        }
    }

    pub fn item(&self, id: &str) -> Rc<Item> {
        self.current_data.as_ref().unwrap().item(id).unwrap()
    }

    pub fn get_current_data_set(&self) -> Option<DataSetConf> {
        self.current_data_set.clone()
    }

    pub fn can_render(&self) -> bool {
        !self.processes.is_empty()
    }

    pub fn add_requirement(&mut self, id: &str, quantity: f64) -> Stack {
        let req = Stack {
            item: self
                .current_data
                .as_ref()
                .unwrap()
                .items
                .get(id)
                .unwrap()
                .clone(),
            quantity,
        };
        self.requirements.push(req.clone());
        req
    }

    pub fn get_units(&self) -> &Units {
        &self.units
    }

    pub fn update_units(&mut self, units: Units) {
        self.units = units;
    }

    pub fn remove_requirement(&mut self, id: &str) {
        self.requirements.retain(|s| s.item.id != *id);
    }

    pub fn get_requirements(&self) -> &Vec<Stack> {
        &self.requirements
    }

    pub fn add_import_export(&mut self, id: &str) -> Rc<Item> {
        let io = self.current_data
                .as_ref()
                .unwrap()
                .items
                .get(id)
                .unwrap()
                .clone();
        self.import_export.push(io.clone());
        io
    }

    pub fn remove_import_export(&mut self, id: &str) {
        self.import_export.retain(|io| io.id != *id);
    }

    pub fn get_imports_exports(&self) -> &Vec<Rc<Item>> {
        &self.import_export
    }

    pub fn add_process(
        &mut self,
        id: &str,
        factory: &str,
        duration_multiplier: f64,
        inputs_multiplier: f64,
        outputs_multiplier: f64,
    ) {
        self.processes.push(self.create_active_process(
            id,
            factory,
            duration_multiplier,
            inputs_multiplier,
            outputs_multiplier,
        ));
    }

    pub fn create_active_process(
        &self,
        id: &str,
        factory: &str,
        duration_multiplier: f64,
        inputs_multiplier: f64,
        outputs_multiplier: f64
    ) -> ActiveProcess {
        ActiveProcess::new(
            self.current_data
                .as_ref()
                .unwrap()
                .processes
                .get(id)
                .unwrap()
                .clone(),
            self.get_factory(factory),
            self.current_data_set.as_ref().cloned().unwrap().modifier_style,
            duration_multiplier,
            inputs_multiplier,
            outputs_multiplier,
        )
    }

    pub fn remove_process(&mut self, id: &str) {
        self.processes.retain(|p| *p.id() != *id);
    }

    pub fn update_modifiers(
        &mut self,
        proc_id: String,
        factory_id: String,
        duration_multiplier: f64,
        inputs_multiplier: f64,
        outputs_multiplier: f64,
    ) {
        self.remove_process(&proc_id);
        self.add_process(
            &proc_id,
            &factory_id,
            duration_multiplier,
            inputs_multiplier,
            outputs_multiplier,
        );
    }

    pub fn get_factory(&self, factory_id: &str) -> Rc<Factory> {
        match &self.current_data {
            Some(data) => data.factories.get(factory_id).cloned().unwrap_or_default(),
            None => Rc::new(Factory::default()),
        }
    }

    pub fn get_fastest_factory_for_process(&self, proc_id: &String) -> String {
        match &self.current_data {
            Some(_data) => {
                self.factories_for_process(proc_id).clone()
                    .iter()
                    .sorted_by(|a, b| a.duration_multiplier.total_cmp(&b.duration_multiplier))
                    .next()
                    .unwrap()
                    .id
                    .clone()
            }
            None => "".to_string(),
        }
    }

    pub async fn update_data_sets(
        &mut self,
        fetcher: &impl FetchDataSet) -> Result<(), String> {
        if self.datasets.is_none() {
            let result = fetcher.fetch("data/datasets.json")
                .await.map(|r| -> Result<DataSetConfs, String> {
                    let r: Result<DataSetConfs, serde_json::Error> = serde_json::from_str(&r);
                    r.map_err(|e| format!("err parsing datasets {}", e))
                })?;
            self.datasets = Some(result?);
        }
        Ok(())
    }

    pub fn get_data_sets(&self) -> Result<DataSetConfs, String> {
        self.datasets.as_ref().cloned().ok_or("data sets not updated.".to_string())
    }

    pub fn factories_for_process(&self, proc_id: &String) -> Vec<Rc<Factory>> {
        match &self.current_data {
            Some(data) => {
                let fgs = &data.processes.get(proc_id).unwrap().groups;
                data.factories
                    .values()
                    .filter(|factory| {
                        // if the set intersection size > 0, then this factory is valid.
                        for g in &factory.groups {
                            if fgs.contains(&g) { return true; }
                        }
                        return false;
                    })
                    .sorted_by(|a, b| a.display.cmp(&b.display))
                    .cloned()
                    .collect()
            }
            None => Vec::new(),
        }
    }

    pub fn get_processes(&self) -> &Vec<ActiveProcess> {
        &self.processes
    }

    pub async fn update_data_set(
        &mut self,
        id: &str,
        fetcher: impl FetchDataSet,
    ) -> Result<(), String> {
        self.update_data_sets(&fetcher).await?;
        self.current_data_set = self.datasets.as_ref().unwrap().datasets.iter()
            .find(|ds| ds.id == id)
            .cloned();

        let parser = self.current_data_set.as_ref().unwrap().style.parser();

        let files = parser.files_to_fetch_list(self.current_data_set.as_ref().unwrap());
        let mut jsons = BTreeMap::new();
        for (key, path) in files {
            jsons.insert(key, fetcher.fetch(&path).await.unwrap());
        }

        self.current_data = Some(parser.parse(&mut jsons)?);
        Ok(())
    }

    pub fn set_data(&mut self, data: Data, data_conf: DataSetConf) {
        self.current_data_set = Some(data_conf);
        self.current_data = Some(data);
    }

    pub fn search_items(&self, search: &str) -> Result<Vec<Rc<Item>>, String> {
        match &self.current_data {
            Some(d) => {
                let matcher = Regex::new(search).map_err(|e| format!("{e:?}").clone())?;
                let mut v = d
                    .items
                    .iter()
                    .filter(|(_id, item)| {
                        matcher.is_match(&item.id) || matcher.is_match(&item.display)
                    })
                    .map(|(_id, i)| i.clone())
                    .collect::<Vec<Rc<Item>>>();
                v.sort_by(|a, b| {
                    a.display
                        .to_ascii_lowercase()
                        .cmp(&b.display.to_ascii_lowercase())
                });
                Ok(v)
            }
            None => Ok(vec![]),
        }
    }

    fn search_proc<P>(&self, mut predicate: P) -> Result<Vec<Rc<Process>>, String>
    where
        P: FnMut(&Rc<Process>) -> bool,
    {
        match &self.current_data {
            Some(d) => {
                let mut v = d
                    .processes
                    .iter()
                    .filter(|(_id, proc)| predicate(proc))
                    .map(|(_id, i)| i.clone())
                    .collect::<Vec<Rc<Process>>>();
                v.sort_by(|a, b| {
                    a.display
                        .to_ascii_lowercase()
                        .cmp(&b.display.to_ascii_lowercase())
                });
                Ok(v)
            }
            None => Ok(vec![]),
        }
    }

    pub fn search_processes(&self, search: &str) -> Result<Vec<Rc<Process>>, String> {
        let matcher = Regex::new(search).map_err(|e| format!("{e:?}").clone())?;
        self.search_proc(|proc| matcher.is_match(&proc.id) || matcher.is_match(&proc.display))
    }

    pub fn search_processes_by_output(&self, search: &str) -> Result<Vec<Rc<Process>>, String> {
        self.search_proc(|proc| {
            proc.outputs
                .iter()
                .any(|output| search == output.item.id && output.quantity > 0.0)
            ||
            proc.outputs_unmod
                .iter()
                .any(|output| search == output.item.id && output.quantity > 0.0)
        })
    }

    pub fn search_processes_by_input(&self, search: &str) -> Result<Vec<Rc<Process>>, String> {
        self.search_proc(|proc| {
            proc.inputs
                .iter()
                .any(|input| search == input.item.id && input.quantity > 0.0)
            ||
            proc.inputs_unmod
                .iter()
                .any(|input| search == input.item.id && input.quantity > 0.0)
        })
    }

    pub fn get_defaulted_items(&self) -> Vec<Rc<Item>> {
        // set of all process input items (I)
        // set of all process output items (O)
        // disjoint of I and O (symmetric_difference)
        // remove anything that is in io or req.
        let inputs: HashSet<Rc<Item>> = self
            .processes
            .iter()
            .flat_map(|proc| {
                proc.inputs()
                    .iter()
                    .map(|s| s.item.clone())
                    .collect::<Vec<Rc<Item>>>()
            })
            .collect();
        let outputs: HashSet<Rc<Item>> = self
            .processes
            .iter()
            .flat_map(|proc| {
                proc.outputs()
                    .iter()
                    .map(|s| s.item.clone())
                    .collect::<Vec<Rc<Item>>>()
            })
            .collect();
        let mut diff: HashSet<Rc<Item>> = inputs.symmetric_difference(&outputs).cloned().collect();
        for io in &self.import_export {
            diff.remove(io);
        }
        for req in &self.requirements {
            diff.remove(&req.item);
        }
        diff.iter().cloned().collect()
    }
    pub fn get_intermediate_items(&self) -> Vec<Rc<Item>> {
        // set of all process input items (I)
        // set of all process output items (O)
        // intersection of I and O (symmetric_difference)
        // remove anything that is in io or req.
        let inputs: HashSet<Rc<Item>> = self
            .processes
            .iter()
            .flat_map(|proc| {
                proc.inputs()
                    .iter()
                    .map(|s| s.item.clone())
                    .collect::<Vec<Rc<Item>>>()
            })
            .collect();
        let outputs: HashSet<Rc<Item>> = self
            .processes
            .iter()
            .flat_map(|proc| {
                proc.outputs()
                    .iter()
                    .map(|s| s.item.clone())
                    .collect::<Vec<Rc<Item>>>()
            })
            .collect();
        let mut diff: HashSet<Rc<Item>> = inputs.intersection(&outputs).cloned().collect();
        for io in &self.import_export {
            diff.remove(io);
        }
        for req in &self.requirements {
            diff.remove(&req.item);
        }
        diff.iter().cloned().collect()
    }
}

#[cfg(test)]
mod test {

    use approx::relative_eq;

    use super::*;
    use crate::fixtures;

    #[test]
    fn it_searches_items_with_no_data() {
        let gc = GraphConfiguration::new();
        let result = gc.search_items("part_1");
        assert_eq!(result.unwrap().len(), 0);
    }

    #[test]
    fn it_searches_items_with_full() {
        let gc = fixtures::create_config();
        let result = gc.search_items("part_1").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "part_1");
    }

    #[test]
    fn it_searches_items_with_partial_input() {
        let gc = fixtures::create_config();
        let result = gc.search_items("t_1").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "part_1");
    }

    #[test]
    fn it_searches_items_display_names() {
        let gc = fixtures::create_config();
        let result = gc.search_items("t 1").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "part_1");
    }

    #[test]
    fn it_searches_items_with_many_results() {
        let gc = fixtures::create_config();
        let result = gc.search_items("par").unwrap();
        assert_eq!(result.len(), 4);
    }

    #[test]
    fn it_searches_processes_with_no_data() {
        let gc = GraphConfiguration::new();
        let result = gc.search_items("make_a");
        assert_eq!(result.unwrap().len(), 0);
    }

    #[test]
    fn it_searches_processes_with_full() {
        let gc = fixtures::create_config();
        let result = gc.search_processes("make_a").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "make_a");
    }

    #[test]
    fn it_searches_processes_with_partial_input() {
        let gc = fixtures::create_config();
        let result = gc.search_processes("e_a").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "make_a");
    }

    #[test]
    fn it_searches_processes_display_names() {
        let gc = fixtures::create_config();
        let result = gc.search_processes("e A").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "make_a");
    }

    #[test]
    fn it_searches_processes_by_input_id() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_input("part_3").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "make_b");
    }

    #[test]
    fn it_searches_processes_by_fixed_input_id() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_input("par").unwrap();
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn it_searches_processes_by_output_id_zeros_are_excluded() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_output("part_3").unwrap();
        assert_eq!(result.len(), 3);
        assert_eq!(
            result.iter().map(|i| i.id.clone()).collect::<Vec<String>>(),
            ["slow_a_maker", "make_a", "several groups"]
        );
    }

    #[test]
    fn it_searches_processes_by_output_id() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_output("part_4").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "make_b");
    }

    #[test]
    fn it_searches_processes_by_output_id_with_temperature() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_output("part_4").unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.get(0).unwrap().id, "make_b");
    }

    #[test]
    fn it_searches_processes_by_input_id_zeros_are_excluded() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_input("part_4").unwrap();
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn it_searches_processes_by_fixed_output_id() {
        let gc = fixtures::create_config();
        let result = gc.search_processes_by_output("par").unwrap();
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn it_searches_processes_with_many_results() {
        let gc = fixtures::create_config();
        let result = gc.search_processes("mak").unwrap();
        assert_eq!(result.len(), 3);
    }

    #[test]
    fn it_discovers_unknown_io() {
        let mut gc = fixtures::create_config();
        gc.add_process("make_a", "basic", 1.0, 1.0, 1.0);
        let mut result = gc.get_defaulted_items();
        result.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<String> = result.iter().map(|i| i.id.clone()).collect();
        assert_eq!(ids, vec!["part_1", "part_2", "part_3"]);
    }

    #[test]
    fn it_discovers_unknown_intermediates() {
        let mut gc = fixtures::create_config();
        gc.add_process("make_a", "basic", 1.0, 1.0, 1.0);
        gc.add_process("make_b", "basic", 1.0, 1.0, 1.0);
        let mut result = gc.get_intermediate_items();
        result.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<String> = result.iter().map(|i| i.id.clone()).collect();
        assert_eq!(ids, vec!["part_2", "part_3"]);
    }

    #[test]
    fn it_finds_factories_for_processes() {
        let gc = fixtures::create_config();
        let result = gc
            .factories_for_process(&"make_a".to_string())
            .iter()
            .map(|fg| fg.id.clone())
            .collect::<Vec<String>>();
        assert_eq!(result, vec!["all_basics", "just_basic2"]);
    }

    #[test]
    fn it_normalises_units_second() {
        assert_f64_eq(Units::Second.normalise_to_second(30.0), 30.0);
    }

    #[test]
    fn it_normalises_units_from_seconds() {
        assert_f64_eq(Units::Second.normalise_from_second(30.0), 30.0);
    }

    #[test]
    fn it_normalises_units_minute() {
        assert_f64_eq(Units::Minute.normalise_to_second(1.0), 60.0);
    }

    #[test]
    fn it_normalises_units_from_minute() {
        assert_f64_eq(Units::Minute.normalise_from_second(60.0), 1.0);
    }

    #[test]
    fn it_normalises_units_minutes() {
        assert_f64_eq(Units::Minute.normalise_to_second(5.0), 300.0);
    }

    #[test]
    fn it_normalises_units_from_minutes() {
        assert_f64_eq(Units::Minute.normalise_from_second(300.0), 5.0);
    }

    fn assert_f64_eq(left: f64, right: f64) {
        let eq = relative_eq!(left, right, epsilon = 1e-10);
        assert!(
            eq,
            "{} is not equal to {} (epsilon: {})",
            left, right, 1e-10
        );
    }

    #[test]
    fn it_extracts_all_factories_from_a_process_with_several_groups() {
        let gc = fixtures::create_config();
        let factories = gc.factories_for_process(&"several groups".to_string());

        assert_eq!(
            vec!["all_basics", "just_basic2"],
            factories.iter().map(|f| f.id.clone()).collect::<Vec<String>>()
        );
    }
}
