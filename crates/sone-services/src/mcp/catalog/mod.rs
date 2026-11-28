mod tools;

use serde_json::{json, Map, Value};

pub use tools::TOOLS;

pub struct ToolDefinition {
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: &'static [Parameter],
}

#[derive(Clone, Copy)]
pub struct Parameter {
    pub name: &'static str,
    pub kind: ParameterKind,
    pub description: &'static str,
    pub is_required: bool,
}

#[derive(Clone, Copy)]
pub enum ParameterKind {
    Integer,
    Number,
    Text,
    IntegerList,
    Choice(&'static [&'static str]),
}

impl ParameterKind {
    fn to_schema(self) -> Value {
        match self {
            Self::Integer => json!({ "type": "integer", "minimum": 0 }),
            Self::Number => json!({ "type": "number" }),
            Self::Text => json!({ "type": "string" }),
            Self::IntegerList => json!({
                "type": "array",
                "items": { "type": "integer", "minimum": 0 },
            }),
            Self::Choice(choices) => json!({ "type": "string", "enum": choices }),
        }
    }
}

impl ToolDefinition {
    pub fn to_json(&self) -> Value {
        let mut properties = Map::new();
        for parameter in self.parameters {
            let mut schema = parameter.kind.to_schema();
            schema["description"] = parameter.description.into();
            properties.insert(parameter.name.into(), schema);
        }
        let required: Vec<&str> = self
            .parameters
            .iter()
            .filter(|parameter| parameter.is_required)
            .map(|parameter| parameter.name)
            .collect();
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
        })
    }
}

pub fn find_tool(name: &str) -> Option<&'static ToolDefinition> {
    TOOLS.iter().find(|tool| tool.name == name)
}

pub fn list_tools() -> Value {
    Value::Array(TOOLS.iter().map(ToolDefinition::to_json).collect())
}
