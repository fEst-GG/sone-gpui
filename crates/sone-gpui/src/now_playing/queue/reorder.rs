pub struct Reordered {
    pub order: Vec<u64>,
    pub manual_count: usize,
}

pub fn move_entry(order: &[u64], manual_count: usize, from: usize, to: usize) -> Option<Reordered> {
    if from == to || from >= order.len() || to >= order.len() {
        return None;
    }
    let mut moved = order.to_vec();
    let entry = moved.remove(from);
    moved.insert(to, entry);
    let manual_count = match (from < manual_count, to < manual_count) {
        (true, false) => manual_count - 1,
        (false, true) => manual_count + 1,
        _ => manual_count,
    };
    Some(Reordered {
        order: moved,
        manual_count,
    })
}

#[cfg(test)]
mod tests {
    use super::move_entry;

    #[test]
    fn a_move_inside_a_section_keeps_the_boundary() {
        let moved = move_entry(&[1, 2, 3, 4, 5], 2, 0, 1).unwrap();
        assert_eq!(moved.order, [2, 1, 3, 4, 5]);
        assert_eq!(moved.manual_count, 2);
        let moved = move_entry(&[1, 2, 3, 4, 5], 2, 4, 2).unwrap();
        assert_eq!(moved.order, [1, 2, 5, 3, 4]);
        assert_eq!(moved.manual_count, 2);
    }

    #[test]
    fn a_move_across_the_boundary_moves_the_boundary_with_it() {
        let into_context = move_entry(&[1, 2, 3, 4, 5], 2, 0, 3).unwrap();
        assert_eq!(into_context.order, [2, 3, 4, 1, 5]);
        assert_eq!(into_context.manual_count, 1);
        let into_manual = move_entry(&[1, 2, 3, 4, 5], 2, 3, 0).unwrap();
        assert_eq!(into_manual.order, [4, 1, 2, 3, 5]);
        assert_eq!(into_manual.manual_count, 3);
    }

    #[test]
    fn dropping_on_the_dragged_row_or_off_the_queue_changes_nothing() {
        assert!(move_entry(&[1, 2, 3], 1, 1, 1).is_none());
        assert!(move_entry(&[1, 2, 3], 1, 0, 3).is_none());
        assert!(move_entry(&[1, 2, 3], 1, 3, 0).is_none());
    }
}
