//! The file ops of one folder on the runner's host. They use the live link and never wait for one:
//! with the runner unreachable every call fails at once with `NotLinked`, and a link that dies
//! under a call gives `LinkLost`. A write is not repeated for that reason; the caller cannot tell
//! whether it landed.

use std::io;
use std::sync::Arc;

use kira_base::ids::new_id;
use kira_runner_proto::message::{self, FILE_CHUNK, FileChange, FileEntry, FileInfo, Message};
use kira_runner_proto::mux::Stream;
use tokio::io::{AsyncRead, AsyncReadExt as _, BufReader};

use crate::client::Shared;
use crate::conn::next_message;
use crate::error::Error;

/// How many times a read starts over when the file changes between its chunks.
const READ_PASSES: u32 = 3;
/// A read reserves no more than this ahead, whatever size the runner names.
const MAX_RESERVE: usize = 1 << 20;

pub struct Files {
    shared: Arc<Shared>,
    root: String,
}

impl Files {
    pub(crate) fn new(shared: Arc<Shared>, root: &str) -> Self {
        Self {
            shared,
            root: root.to_owned(),
        }
    }

    /// The folder the ops act in.
    pub fn root(&self) -> &str {
        &self.root
    }

    async fn call(&self, request: Message) -> Result<Message, Error> {
        self.shared.live()?.round_trip(request).await
    }

    /// A path's info, without reading it.
    pub async fn stat(&self, path: &str) -> Result<FileInfo, Error> {
        let stat = message::FileStat {
            root: self.root.clone(),
            path: path.to_owned(),
            ..message::FileStat::default()
        };
        status(self.call(stat.into()).await?)
    }

    /// A whole file, read chunk by chunk and over again when it changes meanwhile. `max` is the
    /// size cap, 0 for the runner's default.
    pub async fn read(&self, path: &str, max: i64) -> Result<(Vec<u8>, FileInfo), Error> {
        for _ in 0..READ_PASSES {
            if let Some(read) = self.read_pass(path, max).await? {
                return Ok(read);
            }
        }
        Err(Error::FileMoved)
    }

    /// `None` when the file changed under the pass.
    async fn read_pass(&self, path: &str, max: i64) -> Result<Option<(Vec<u8>, FileInfo)>, Error> {
        let mut offset = 0i64;
        let mut data = Vec::new();
        let mut first: Option<FileInfo> = None;
        loop {
            let read = message::FileRead {
                root: self.root.clone(),
                path: path.to_owned(),
                max,
                offset,
                ..message::FileRead::default()
            };
            let Message::FileData(chunk) = self.call(read.into()).await? else {
                return Err(Error::Unexpected("file"));
            };
            match &first {
                None => {
                    let size = usize::try_from(chunk.info.size).unwrap_or(0);
                    data.reserve(size.min(MAX_RESERVE));
                }
                Some(first) if first.version != chunk.info.version => return Ok(None),
                Some(_) => {}
            }
            let info = first.get_or_insert(chunk.info);
            offset += i64::try_from(chunk.data.len()).unwrap_or(i64::MAX);
            data.extend_from_slice(&chunk.data);
            if chunk.eof {
                return Ok(Some((data, info.clone())));
            }
        }
    }

    /// The entries under the root in path order; 0 sets no bound. The flag says the runner cut
    /// the listing.
    pub async fn list(
        &self,
        max_depth: i64,
        max_files: i64,
    ) -> Result<(Vec<FileEntry>, bool), Error> {
        let list = message::FileList {
            root: self.root.clone(),
            max_depth,
            max_files,
            ..message::FileList::default()
        };
        match self.call(list.into()).await? {
            Message::FileEntries(entries) => Ok((entries.entries, entries.over)),
            _ => Err(Error::Unexpected("file")),
        }
    }

    /// Replaces a file whole. No `if_version` writes whatever is there; an empty one requires that
    /// nothing is.
    pub async fn write(
        &self,
        path: &str,
        data: &[u8],
        if_version: Option<&str>,
    ) -> Result<FileInfo, Error> {
        let mut write = self.write_request(path);
        if let Some(version) = if_version {
            write.if_set = true;
            write.if_version = version.to_owned();
        }
        if data.len() <= FILE_CHUNK {
            write.data = data.to_vec();
            return status(self.call(write.into()).await?);
        }
        write.upload = new_id();
        let mut offset = 0;
        loop {
            let end = (offset + FILE_CHUNK).min(data.len());
            let mut chunk = write.clone();
            chunk.data = data[offset..end].to_vec();
            chunk.offset = i64::try_from(offset).unwrap_or(i64::MAX);
            chunk.last = end == data.len();
            if let Some(info) = self.send_chunk(chunk).await? {
                return Ok(info);
            }
            offset = end;
        }
    }

    /// Replaces a file whole from `source`, which holds `size` bytes, without holding it in
    /// memory. A file over the default read cap asks the runner for a larger upload.
    pub async fn write_stream<R>(
        &self,
        path: &str,
        source: &mut R,
        size: u64,
    ) -> Result<FileInfo, Error>
    where
        R: AsyncRead + Unpin + ?Sized,
    {
        if size <= FILE_CHUNK as u64 {
            let mut data = Vec::new();
            source.take(size).read_to_end(&mut data).await?;
            return self.write(path, &data, None).await;
        }
        let mut write = self.write_request(path);
        write.upload = new_id();
        write.max = i64::try_from(size).unwrap_or(i64::MAX);
        let mut offset = 0u64;
        loop {
            let want = (size - offset).min(FILE_CHUNK as u64) as usize;
            let mut data = vec![0; want];
            fill(source, &mut data)
                .await
                .map_err(|error| Error::Upload {
                    offset,
                    size,
                    error: Arc::new(error),
                })?;
            let mut chunk = write.clone();
            chunk.data = data;
            chunk.offset = i64::try_from(offset).unwrap_or(i64::MAX);
            offset += want as u64;
            chunk.last = offset == size;
            if let Some(info) = self.send_chunk(chunk).await? {
                return Ok(info);
            }
        }
    }

    fn write_request(&self, path: &str) -> message::FileWrite {
        message::FileWrite {
            root: self.root.clone(),
            path: path.to_owned(),
            ..message::FileWrite::default()
        }
    }

    /// The written file's info after the last chunk.
    async fn send_chunk(&self, chunk: message::FileWrite) -> Result<Option<FileInfo>, Error> {
        let last = chunk.last;
        let reply = self.call(chunk.into()).await?;
        match (last, reply) {
            (true, reply) => status(reply).map(Some),
            (false, Message::FileDone(_)) => Ok(None),
            (false, _) => Err(Error::Unexpected("file")),
        }
    }

    /// Deletes a file, or a folder with everything in it.
    pub async fn remove(&self, path: &str) -> Result<(), Error> {
        let remove = message::FileRemove {
            root: self.root.clone(),
            path: path.to_owned(),
            ..message::FileRemove::default()
        };
        done(self.call(remove.into()).await?)
    }

    /// Moves a file or folder; an existing target is refused.
    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        let rename = message::FileRename {
            root: self.root.clone(),
            from: from.to_owned(),
            to: to.to_owned(),
            ..message::FileRename::default()
        };
        done(self.call(rename.into()).await?)
    }

    /// A feed of changed paths, which ends with its link. `max_depth` is the deepest listed path
    /// in segments, 0 for unlimited. A runner that cannot watch refuses.
    pub async fn changes(&self, max_depth: i64) -> Result<WatchStream, Error> {
        let watch = message::FileWatch {
            root: self.root.clone(),
            max_depth,
            ..message::FileWatch::default()
        };
        let stream = self.shared.live()?.open_with(watch.into()).await?;
        let mut read = BufReader::new(stream);
        match next_message(&mut read).await? {
            Message::FileWatching(_) => Ok(WatchStream(read)),
            _ => Err(Error::Unexpected("watch")),
        }
    }
}

/// One folder's change feed. Dropping it ends it.
pub struct WatchStream(BufReader<Stream>);

impl WatchStream {
    /// The next batch of changed paths. Not cancel safe: drop the future only with the stream.
    pub async fn next(&mut self) -> Result<FileChange, Error> {
        loop {
            if let Message::FileChange(change) = next_message(&mut self.0).await? {
                return Ok(change);
            }
        }
    }
}

fn status(reply: Message) -> Result<FileInfo, Error> {
    match reply {
        Message::FileStatus(status) => Ok(status.info),
        _ => Err(Error::Unexpected("file")),
    }
}

fn done(reply: Message) -> Result<(), Error> {
    match reply {
        Message::FileDone(_) => Ok(()),
        _ => Err(Error::Unexpected("file")),
    }
}

/// Fills `buffer`. A source that ends before its first byte says `EOF`, a later one an unexpected one.
async fn fill<R>(source: &mut R, buffer: &mut [u8]) -> io::Result<()>
where
    R: AsyncRead + Unpin + ?Sized,
{
    let mut filled = 0;
    while filled < buffer.len() {
        match source.read(&mut buffer[filled..]).await? {
            0 if filled == 0 => return Err(io::Error::other("EOF")),
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            read => filled += read,
        }
    }
    Ok(())
}
