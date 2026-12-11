use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::budget::FuelAndCancelToken;
use crate::SolidCraftError;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ParamExpr {
    Constant(f64),
    Alias(String),
    Linear {
        input: String,
        scale: f64,
        offset: f64,
    },
    Sum(Vec<String>),
    Clamp {
        input: String,
        min_val: f64,
        max_val: f64,
    },
}

impl ParamExpr {
    fn deps(&self) -> Vec<String> {
        match self {
            ParamExpr::Constant(_) => Vec::new(),
            ParamExpr::Alias(id) => vec![id.clone()],
            ParamExpr::Linear { input, .. } => vec![input.clone()],
            ParamExpr::Sum(ids) => ids.clone(),
            ParamExpr::Clamp { input, .. } => vec![input.clone()],
        }
    }
}

/// Deterministic parametric dependency DAG supporting atomic delta patching and cycle detection.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParamDag {
    nodes: BTreeMap<String, ParamExpr>,
    cached: BTreeMap<String, f64>,
    dirty: BTreeSet<String>,
}

impl ParamDag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn define(&mut self, id: impl Into<String>, expr: ParamExpr) -> Result<(), SolidCraftError> {
        let key = id.into();
        if let ParamExpr::Constant(v) = expr {
            if !v.is_finite() {
                return Err(SolidCraftError::NonFiniteFloat(key));
            }
        }
        self.nodes.insert(key.clone(), expr);
        self.mark_dirty_recursive(&key)?;
        Ok(())
    }

    /// Sets a root parameter value atomically and returns all downstream dirty parameter IDs.
    pub fn patch_constant(
        &mut self,
        id: &str,
        value: f64,
    ) -> Result<Vec<String>, SolidCraftError> {
        if !value.is_finite() {
            return Err(SolidCraftError::NonFiniteFloat(id.to_string()));
        }
        if !self.nodes.contains_key(id) {
            return Err(SolidCraftError::ParamNotFound(id.to_string()));
        }
        self.nodes
            .insert(id.to_string(), ParamExpr::Constant(value));
        let affected = self.mark_dirty_recursive(id)?;
        Ok(affected)
    }

    fn mark_dirty_recursive(&mut self, root: &str) -> Result<Vec<String>, SolidCraftError> {
        let mut out = Vec::new();
        let mut queue = vec![root.to_string()];
        let mut visited = BTreeSet::new();
        while let Some(cur) = queue.pop() {
            if !visited.insert(cur.clone()) {
                continue;
            }
            self.dirty.insert(cur.clone());
            out.push(cur.clone());
            for (name, expr) in &self.nodes {
                if expr.deps().iter().any(|d| d == &cur) {
                    if name == root {
                        return Err(SolidCraftError::CyclicParam(name.clone()));
                    }
                    queue.push(name.clone());
                }
            }
        }
        Ok(out)
    }

    pub fn evaluate_all(
        &mut self,
        token: &mut FuelAndCancelToken,
    ) -> Result<&BTreeMap<String, f64>, SolidCraftError> {
        let keys: Vec<String> = self.nodes.keys().cloned().collect();
        let mut visiting = BTreeSet::new();
        for k in keys {
            let _ = self.eval_node(&k, &mut visiting, token)?;
        }
        self.dirty.clear();
        Ok(&self.cached)
    }

    fn eval_node(
        &mut self,
        id: &str,
        visiting: &mut BTreeSet<String>,
        token: &mut FuelAndCancelToken,
    ) -> Result<f64, SolidCraftError> {
        token.consume(1)?;
        if !self.dirty.contains(id) {
            if let Some(&val) = self.cached.get(id) {
                return Ok(val);
            }
        }
        if !visiting.insert(id.to_string()) {
            return Err(SolidCraftError::CyclicParam(id.to_string()));
        }
        let expr = self
            .nodes
            .get(id)
            .cloned()
            .ok_or_else(|| SolidCraftError::ParamNotFound(id.to_string()))?;

        let val = match expr {
            ParamExpr::Constant(v) => v,
            ParamExpr::Alias(dep) => self.eval_node(&dep, visiting, token)?,
            ParamExpr::Linear {
                input,
                scale,
                offset,
            } => self.eval_node(&input, visiting, token)? * scale + offset,
            ParamExpr::Sum(deps) => {
                let mut acc = 0.0;
                for dep in deps {
                    acc += self.eval_node(&dep, visiting, token)?;
                }
                acc
            }
            ParamExpr::Clamp {
                input,
                min_val,
                max_val,
            } => {
                let x = self.eval_node(&input, visiting, token)?;
                x.clamp(min_val.min(max_val), min_val.max(max_val))
            }
        };
        visiting.remove(id);
        if !val.is_finite() {
            return Err(SolidCraftError::NonFiniteFloat(id.to_string()));
        }
        self.cached.insert(id.to_string(), val);
        self.dirty.remove(id);
        Ok(val)
    }
}
