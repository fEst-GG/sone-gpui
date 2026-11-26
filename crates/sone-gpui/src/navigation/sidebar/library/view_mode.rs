use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ListView {
    #[default]
    List,
    CompactList,
    Grid,
    CompactGrid,
}

impl ListView {
    pub const ALL: [ListView; 4] = [
        ListView::List,
        ListView::CompactList,
        ListView::Grid,
        ListView::CompactGrid,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ListView::List => "List",
            ListView::CompactList => "Compact list",
            ListView::Grid => "Grid",
            ListView::CompactGrid => "Compact grid",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            ListView::List => "icons/list.svg",
            ListView::CompactList => "icons/rows-4.svg",
            ListView::Grid => "icons/layout-grid.svg",
            ListView::CompactGrid => "icons/grid-3x3.svg",
        }
    }

    fn key(self) -> &'static str {
        match self {
            ListView::List => "list",
            ListView::CompactList => "compact-list",
            ListView::Grid => "grid",
            ListView::CompactGrid => "compact-grid",
        }
    }

    pub fn is_grid(self) -> bool {
        matches!(self, ListView::Grid | ListView::CompactGrid)
    }

    pub fn to_value(self) -> Value {
        json!(self.key())
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let key = value.as_str()?;
        Self::ALL.into_iter().find(|view| view.key() == key)
    }
}
