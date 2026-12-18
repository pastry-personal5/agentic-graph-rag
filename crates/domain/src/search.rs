pub mod live;

/// Maximum number of results returned to a caller in one page.
pub const MAX_PAGE_SIZE: usize = 100;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct MediaId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchRow {
    pub id: MediaId,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchCursor {
    query: String,
    after: MediaId,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SearchPage {
    pub rows: Vec<SearchRow>,
    pub next: Option<SearchCursor>,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchError {
    InvalidCursor,
    Unavailable,
}

pub trait PhotoQuery {
    /// Return up to `limit` matching rows in ascending ID order, strictly after
    /// the supplied ID, together with the snapshot revision they came from.
    fn matching_rows(
        &self,
        normalized_query: &str,
        after: Option<MediaId>,
        limit: usize,
    ) -> Result<(Vec<SearchRow>, u64), SearchError>;
}

pub fn search_photos(
    source: &impl PhotoQuery,
    text: &str,
    size: usize,
    cursor: Option<&SearchCursor>,
) -> Result<SearchPage, SearchError> {
    let query = text.trim().to_lowercase();
    if cursor.is_some_and(|cursor| cursor.query != query) {
        return Err(SearchError::InvalidCursor);
    }
    let size = size.clamp(1, MAX_PAGE_SIZE);
    let (mut rows, revision) =
        source.matching_rows(&query, cursor.map(|cursor| cursor.after), size + 1)?;
    let next = if rows.len() > size {
        rows.truncate(size);
        Some(SearchCursor {
            query,
            after: rows[size - 1].id,
        })
    } else {
        None
    };
    Ok(SearchPage {
        rows,
        next,
        revision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl PhotoQuery for Fixture {
        fn matching_rows(
            &self,
            query: &str,
            after: Option<MediaId>,
            limit: usize,
        ) -> Result<(Vec<SearchRow>, u64), SearchError> {
            let rows = (1..=103)
                .map(MediaId)
                .filter(|id| after.is_none_or(|after| *id > after))
                .filter(|_| "coast".contains(query))
                .take(limit)
                .map(|id| SearchRow {
                    id,
                    label: "Coast".into(),
                })
                .collect();
            Ok((rows, 7))
        }
    }

    #[test]
    fn bounds_pages_and_binds_the_cursor_to_the_normalized_query() {
        let first = search_photos(&Fixture, " COAST ", usize::MAX, None).unwrap();
        assert_eq!(first.revision, 7);
        assert_eq!(first.rows.len(), MAX_PAGE_SIZE);
        assert_eq!(first.rows[0].id, MediaId(1));
        assert_eq!(first.rows[MAX_PAGE_SIZE - 1].id, MediaId(100));
        assert_eq!(
            search_photos(&Fixture, "another query", 10, first.next.as_ref()),
            Err(SearchError::InvalidCursor),
        );

        let last = search_photos(&Fixture, "coast", 10, first.next.as_ref()).unwrap();
        assert_eq!(
            last.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            [MediaId(101), MediaId(102), MediaId(103)],
        );
        assert!(last.next.is_none());
    }

    #[test]
    fn supports_empty_results_and_uses_a_positive_page_size() {
        assert_eq!(
            search_photos(&Fixture, "missing", 10, None).unwrap(),
            SearchPage {
                rows: vec![],
                next: None,
                revision: 7
            },
        );
        let first = search_photos(&Fixture, "", 0, None).unwrap();
        assert_eq!(first.rows.len(), 1);
        assert!(first.next.is_some());
    }
}
