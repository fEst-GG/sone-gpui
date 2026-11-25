mod compact;
mod diagram;
mod diagram_parts;
mod flow;
mod format;
mod model;
mod verdict;
mod view;

pub use model::{SignalPathPanel, SignalPathSource};
pub use view::{SignalPathView, AMBER, MONO};

#[cfg(test)]
mod tests;
