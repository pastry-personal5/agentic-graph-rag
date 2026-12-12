use agentic_graph_rag_core::search::{MediaId, PhotoQuery, SearchError, SearchRow};

pub struct SyntheticPhotos;

impl PhotoQuery for SyntheticPhotos {
    fn matching_rows(
        &self,
        query: &str,
        after: Option<MediaId>,
        limit: usize,
    ) -> Result<(Vec<SearchRow>, u64), SearchError> {
        let rows = [
            (10, "Coast at sunrise"),
            (20, "Mountain trail"),
            (30, "Coast and lighthouse"),
            (40, "Garden in bloom"),
            (50, "Coast from the ferry"),
            (60, "Evening market"),
            (70, "Coast after the storm"),
            (80, "River footbridge"),
        ]
        .into_iter()
        .filter(|(id, label)| {
            after.is_none_or(|after| MediaId(*id) > after) && label.to_lowercase().contains(query)
        })
        .take(limit)
        .map(|(id, label)| SearchRow {
            id: MediaId(id),
            label: label.into(),
        })
        .collect();
        Ok((rows, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentic_graph_rag_core::search::search_photos;

    #[test]
    fn returns_stable_fixture_ids_across_pages() {
        let first = search_photos(&SyntheticPhotos, "Coast", 3, None).unwrap();
        assert_eq!(
            first.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            [MediaId(10), MediaId(30), MediaId(50)],
        );
        let last = search_photos(&SyntheticPhotos, "Coast", 3, first.next.as_ref()).unwrap();
        assert_eq!(last.rows[0].id, MediaId(70));
        assert!(last.next.is_none());
        assert!(
            search_photos(&SyntheticPhotos, "desert", 3, None)
                .unwrap()
                .rows
                .is_empty()
        );
    }
}
