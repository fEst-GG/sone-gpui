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
    pub(crate) is_repeated: bool,
}

impl PendingFault {
    pub(crate) fn matches(&self, method: &str, target: &str) -> bool {
        self.method == method && target.contains(&self.path_part)
    }
}
