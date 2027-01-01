use crate::log::LogReader;
use crate::{Error, Record};

enum Feed {
    Log(LogReader),
    /// The retention gap, which is on disk only as the `trim` file.
    Once(Option<Record>),
}

struct Source {
    feed: Feed,
    head: Option<Record>,
}

/// A session's records in the order of their numbers: events, output and the retention gap
/// merged. It sees the records committed when it was made.
pub struct Reader {
    sources: [Source; 3],
}

impl Reader {
    pub(crate) fn new(output: LogReader, events: LogReader, gap: Option<Record>) -> Self {
        let source = |feed| Source { feed, head: None };
        Self {
            sources: [
                source(Feed::Log(output)),
                source(Feed::Log(events)),
                source(Feed::Once(gap)),
            ],
        }
    }

    /// The next record, or none at the end of the snapshot.
    pub fn next_record(&mut self) -> Result<Option<Record>, Error> {
        for source in &mut self.sources {
            if source.head.is_none() {
                source.head = match &mut source.feed {
                    Feed::Log(log) => log.next_record()?,
                    Feed::Once(record) => record.take(),
                };
            }
        }
        let oldest = self
            .sources
            .iter_mut()
            .filter(|source| source.head.is_some())
            .min_by_key(|source| source.head.as_ref().map(|record| record.seq));
        Ok(oldest.and_then(|source| source.head.take()))
    }
}
