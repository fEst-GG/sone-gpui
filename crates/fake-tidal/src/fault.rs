#[derive(Debug, Clone)]
pub enum Fault {
    Status(u16, String),
    DropBeforeApply,
    DropAfterApply,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingFault {
    pub(crate) method: String,
    pub(crate) path_part: String,
    pub(crate) fault: Fault,
}

impl PendingFault {
    pub(crate) fn matches(&self, method: &str, path: &str) -> bool {
        self.method == method && path.contains(&self.path_part)
    }
}
