use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context as _, Result, ensure};
use jiff::civil::Date;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use evidence::format::Selector;

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ontology {
    #[schemars(extend("const" = 1))]
    pub version: u32,
    pub label: String,
    pub classes: BTreeMap<String, Class>,
    pub predicates: BTreeMap<String, Predicate>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Class {
    pub label: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Predicate {
    pub label: String,
    pub description: String,
    pub domain: Vec<String>,
    pub range: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Graph {
    #[schemars(extend("const" = 1))]
    pub version: u32,
    pub ontology: Ontology,
    pub entities: BTreeMap<String, Entity>,
    pub statements: BTreeMap<String, Statement>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub citations: BTreeMap<String, Vec<Citation>>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Citation {
    pub input: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entity {
    pub class: String,
    pub label: String,
    pub definition: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Decision {
    pub outcome: String,
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub decided_on: Option<Date>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Statement {
    pub subject: String,
    pub predicate: String,
    pub object: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub valid_from: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub valid_until: Option<Date>,
}

impl Ontology {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "unsupported ontology version {}",
            self.version
        );
        nonempty(&self.label, "ontology label")?;
        ensure!(
            !self.classes.is_empty(),
            "ontology must define at least one class"
        );
        for (id, class) in &self.classes {
            valid_id(id)?;
            nonempty(&class.label, id)?;
            nonempty(&class.description, id)?;
            let mut ancestors = BTreeSet::new();
            let mut current = id.as_str();
            loop {
                ensure!(
                    ancestors.insert(current),
                    "class hierarchy has a cycle at `{current}`"
                );
                let class = self
                    .classes
                    .get(current)
                    .with_context(|| format!("class `{id}` has unknown ancestor `{current}`"))?;
                let Some(parent) = &class.parent else { break };
                current = parent;
            }
        }
        for (id, predicate) in &self.predicates {
            valid_id(id)?;
            nonempty(&predicate.label, id)?;
            nonempty(&predicate.description, id)?;
            for classes in [&predicate.domain, &predicate.range] {
                ensure!(
                    !classes.is_empty(),
                    "predicate `{id}` needs a domain and range"
                );
                for class in classes {
                    ensure!(
                        self.classes.contains_key(class),
                        "predicate `{id}` names unknown class `{class}`"
                    );
                }
            }
        }
        Ok(())
    }

    fn accepts<'a>(&'a self, mut class: &'a str, allowed: &[String]) -> bool {
        loop {
            if allowed.iter().any(|candidate| candidate == class) {
                return true;
            }
            let Some(parent) = &self.classes[class].parent else {
                return false;
            };
            class = parent;
        }
    }
}

impl Graph {
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let graph: Self = parse_json(text).context("invalid knowledge graph JSON")?;
        graph.validate()?;
        Ok(graph)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "unsupported graph version {}",
            self.version
        );
        self.ontology.validate()?;
        for (id, entity) in &self.entities {
            valid_id(id)?;
            nonempty(&entity.label, id)?;
            nonempty(&entity.definition, id)?;
            ensure!(
                self.ontology.classes.contains_key(&entity.class),
                "entity `{id}` names unknown class `{}`",
                entity.class
            );
            for alias in &entity.aliases {
                nonempty(alias, id)?;
            }
            if let Some(decision) = &entity.decision {
                nonempty(&decision.outcome, id)?;
                nonempty(&decision.rationale, id)?;
            }
        }
        for (id, statement) in &self.statements {
            valid_id(id)?;
            let predicate = self
                .ontology
                .predicates
                .get(&statement.predicate)
                .with_context(|| {
                    format!(
                        "statement `{id}` names unknown predicate `{}`",
                        statement.predicate
                    )
                })?;
            for (endpoint, allowed) in [
                (&statement.subject, &predicate.domain),
                (&statement.object, &predicate.range),
            ] {
                let entity = self.entities.get(endpoint).with_context(|| {
                    format!("statement `{id}` has unknown endpoint `{endpoint}`")
                })?;
                ensure!(
                    self.ontology.accepts(&entity.class, allowed),
                    "statement `{id}`: class `{}` of `{endpoint}` is incompatible with predicate `{}`",
                    entity.class,
                    statement.predicate
                );
            }
            if let (Some(from), Some(until)) = (statement.valid_from, statement.valid_until) {
                ensure!(
                    from < until,
                    "statement `{id}` has an empty or reversed validity interval"
                );
            }
        }
        if !self.citations.is_empty() {
            let valid_pointers: BTreeSet<_> = self.entries().collect();
            for (pointer, list) in &self.citations {
                ensure!(
                    valid_pointers.contains(pointer),
                    "citation targets unknown graph entry `{pointer}`"
                );
                ensure!(
                    !list.is_empty(),
                    "citation list for `{pointer}` must not be empty"
                );
                for citation in list {
                    nonempty(&citation.input, pointer)?;
                    if let Some(select) = &citation.select {
                        select
                            .parse::<Selector>()
                            .with_context(|| format!("invalid selector in citation `{pointer}`"))?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once("/ontology".into())
            .chain(self.entities.keys().map(|id| format!("/entities/{id}")))
            .chain(self.statements.keys().map(|id| format!("/statements/{id}")))
    }
}

impl Entity {
    pub(crate) fn visible_at(&self, as_of: Date) -> bool {
        self.decision
            .as_ref()
            .and_then(|decision| decision.decided_on)
            .is_none_or(|day| day <= as_of)
    }

    pub(crate) fn rank(&self, id: &str, query: &str, words: &[&str]) -> Option<u8> {
        let names = [id.to_owned(), self.label.to_lowercase()];
        let aliases: Vec<_> = self
            .aliases
            .iter()
            .map(|alias| alias.to_lowercase())
            .collect();
        if names[0] == query {
            Some(0)
        } else if names[1] == query {
            Some(1)
        } else if aliases.iter().any(|alias| alias == query) {
            Some(2)
        } else if words
            .iter()
            .all(|word| names.iter().chain(&aliases).any(|name| name.contains(word)))
        {
            Some(3)
        } else {
            let body = format!(
                "{} {} {}",
                self.definition,
                self.class,
                self.decision
                    .as_ref()
                    .map_or("", |decision| decision.rationale.as_str())
            )
            .to_lowercase();
            words
                .iter()
                .all(|word| {
                    body.contains(word)
                        || names.iter().chain(&aliases).any(|name| name.contains(word))
                })
                .then_some(4)
        }
    }
}

impl Statement {
    pub(crate) fn visible_at(&self, day: Date) -> bool {
        self.valid_from.is_none_or(|from| from <= day)
            && self.valid_until.is_none_or(|until| day < until)
    }
}

fn valid_id(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id.len() <= 100
            && id.as_bytes()[0].is_ascii_lowercase()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'),
        "invalid graph ID `{id}`: use 1–100 lowercase ASCII letters, digits or hyphens, starting with a letter"
    );
    Ok(())
}

fn nonempty(value: &str, id: &str) -> Result<()> {
    ensure!(
        !value.trim().is_empty(),
        "empty label, description or decision text in `{id}`"
    );
    Ok(())
}

/// Require the same unambiguous JSON object keys as Core's evidence selectors.
pub(crate) fn parse_json<T: DeserializeOwned>(text: &str) -> Result<T> {
    Selector::Json(String::new()).resolve(text)?;
    Ok(serde_json::from_str(text)?)
}
