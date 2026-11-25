pub struct QueueOrder {
    pub order: Vec<u64>,
    pub manual_count: usize,
}

pub fn move_entry(
    order: &[u64],
    manual_count: usize,
    source_index: usize,
    target_index: usize,
) -> Option<QueueOrder> {
    if source_index == target_index || source_index >= order.len() || target_index >= order.len() {
        return None;
    }
    let mut queue_order = order.to_vec();
    let entry = queue_order.remove(source_index);
    queue_order.insert(target_index, entry);
    let manual_count = match (source_index < manual_count, target_index < manual_count) {
        (true, false) => manual_count - 1,
        (false, true) => manual_count + 1,
        _ => manual_count,
    };
    Some(QueueOrder {
        order: queue_order,
        manual_count,
    })
}

#[cfg(test)]
mod tests {
    use super::move_entry;

    #[test]
    fn a_move_inside_a_section_keeps_the_boundary() {
        let queue_order = move_entry(&[1, 2, 3, 4, 5], 2, 0, 1).unwrap();
        assert_eq!(queue_order.order, [2, 1, 3, 4, 5]);
        assert_eq!(queue_order.manual_count, 2);
        let queue_order = move_entry(&[1, 2, 3, 4, 5], 2, 4, 2).unwrap();
        assert_eq!(queue_order.order, [1, 2, 5, 3, 4]);
        assert_eq!(queue_order.manual_count, 2);
    }

    #[test]
    fn a_move_across_the_boundary_moves_the_boundary_with_it() {
        let context_order = move_entry(&[1, 2, 3, 4, 5], 2, 0, 3).unwrap();
        assert_eq!(context_order.order, [2, 3, 4, 1, 5]);
        assert_eq!(context_order.manual_count, 1);
        let manual_order = move_entry(&[1, 2, 3, 4, 5], 2, 3, 0).unwrap();
        assert_eq!(manual_order.order, [4, 1, 2, 3, 5]);
        assert_eq!(manual_order.manual_count, 3);
    }

    #[test]
    fn dropping_on_the_dragged_row_or_off_the_queue_changes_nothing() {
        assert!(move_entry(&[1, 2, 3], 1, 1, 1).is_none());
        assert!(move_entry(&[1, 2, 3], 1, 0, 3).is_none());
        assert!(move_entry(&[1, 2, 3], 1, 3, 0).is_none());
    }
}
