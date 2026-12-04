use serde::de::{self, Deserialize, Deserializer};
use serde_json::Value;

/// Tri-state field representation for partial PUT updates, matching Python's `model_dump(exclude_unset=True)`.
#[derive(Debug, Clone, Default)]
pub enum Patch<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}

impl<T> Patch<T> {
    pub fn is_missing(&self) -> bool {
        matches!(self, Patch::Missing)
    }
}

pub fn de_opt_i64<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Ok(Some(i))
            } else if let Some(f) = n.as_f64() {
                Ok(Some(f as i64))
            } else {
                Err(de::Error::custom("número inteiro inválido"))
            }
        }
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed
                    .parse::<i64>()
                    .map(Some)
                    .map_err(|_| de::Error::custom("número inteiro inválido"))
            }
        }
        _ => Err(de::Error::custom("número inteiro inválido")),
    }
}

pub fn de_opt_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_f64()
            .map(Some)
            .ok_or_else(|| de::Error::custom("número inválido")),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed
                    .parse::<f64>()
                    .map(Some)
                    .map_err(|_| de::Error::custom("número inválido"))
            }
        }
        _ => Err(de::Error::custom("número inválido")),
    }
}

pub fn de_opt_str_nonempty<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            if s.is_empty() {
                Ok(None)
            } else {
                Ok(Some(s))
            }
        }
        Some(other) => {
            let s = other.to_string();
            if s.is_empty() {
                Ok(None)
            } else {
                Ok(Some(s))
            }
        }
    }
}

pub fn de_flex_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| de::Error::custom("número inválido")),
        Value::String(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| de::Error::custom("número inválido")),
        _ => Err(de::Error::custom("número inválido")),
    }
}

pub fn de_flex_i64<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if let Some(f) = n.as_f64() {
                Ok(f as i64)
            } else {
                Err(de::Error::custom("número inteiro inválido"))
            }
        }
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .map_err(|_| de::Error::custom("número inteiro inválido")),
        _ => Err(de::Error::custom("número inteiro inválido")),
    }
}

pub fn de_flex_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Bool(b) => Ok(b),
        Value::Null => Ok(false),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0) != 0.0),
        Value::String(s) => {
            let lower = s.trim().to_ascii_lowercase();
            Ok(!matches!(lower.as_str(), "" | "false" | "0" | "no"))
        }
        _ => Ok(true),
    }
}

pub fn de_flex_vec_i64<'de, D>(deserializer: D) -> Result<Vec<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Vec<Value>>::deserialize(deserializer)?;
    let Some(items) = val else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    out.push(i);
                } else if let Some(f) = n.as_f64() {
                    out.push(f as i64);
                } else {
                    return Err(de::Error::custom("ID inválido"));
                }
            }
            Value::String(s) => {
                let parsed = s
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| de::Error::custom("ID inválido"))?;
                out.push(parsed);
            }
            _ => return Err(de::Error::custom("ID inválido")),
        }
    }
    Ok(out)
}

// --- Patch deserializers ---

pub fn de_patch_string<'de, D>(deserializer: D) -> Result<Patch<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Null => Ok(Patch::Null),
        Value::String(s) => Ok(Patch::Value(s)),
        other => Ok(Patch::Value(other.to_string())),
    }
}

pub fn de_patch_opt_string<'de, D>(deserializer: D) -> Result<Patch<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Null => Ok(Patch::Null),
        Value::String(s) => {
            if s.is_empty() {
                Ok(Patch::Null)
            } else {
                Ok(Patch::Value(s))
            }
        }
        other => Ok(Patch::Value(other.to_string())),
    }
}

pub fn de_patch_i64<'de, D>(deserializer: D) -> Result<Patch<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Null => Ok(Patch::Null),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Patch::Value(i))
            } else if let Some(f) = n.as_f64() {
                Ok(Patch::Value(f as i64))
            } else {
                Err(de::Error::custom("número inteiro inválido"))
            }
        }
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(Patch::Null)
            } else {
                trimmed
                    .parse::<i64>()
                    .map(Patch::Value)
                    .map_err(|_| de::Error::custom("número inteiro inválido"))
            }
        }
        _ => Err(de::Error::custom("número inteiro inválido")),
    }
}

pub fn de_patch_f64<'de, D>(deserializer: D) -> Result<Patch<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Null => Ok(Patch::Null),
        Value::Number(n) => n
            .as_f64()
            .map(Patch::Value)
            .ok_or_else(|| de::Error::custom("número inválido")),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(Patch::Null)
            } else {
                trimmed
                    .parse::<f64>()
                    .map(Patch::Value)
                    .map_err(|_| de::Error::custom("número inválido"))
            }
        }
        _ => Err(de::Error::custom("número inválido")),
    }
}

pub fn de_patch_bool<'de, D>(deserializer: D) -> Result<Patch<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Null => Ok(Patch::Null),
        Value::Bool(b) => Ok(Patch::Value(b)),
        Value::Number(n) => Ok(Patch::Value(n.as_f64().unwrap_or(0.0) != 0.0)),
        Value::String(s) => {
            let lower = s.trim().to_ascii_lowercase();
            Ok(Patch::Value(!matches!(
                lower.as_str(),
                "" | "false" | "0" | "no"
            )))
        }
        _ => Ok(Patch::Value(true)),
    }
}
