//! Journal privé des empreintes. L'index publié reste intact jusqu'à la fin du parcours.
use super::{Block, FileInfo};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_BATCH: usize = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct Entry {
    path: String,
    size: u64,
    mtime: i64,
    hash: [u8; 32],
    blocks: Vec<Block>,
}

#[derive(Serialize)]
struct Record<'a> {
    path: &'a str,
    size: u64,
    mtime: i64,
    hash: [u8; 32],
    blocks: &'a [Block],
}

pub(super) struct Journal<'a> {
    path: &'a Path,
    root: blake3::Hash,
    cached: HashMap<String, Entry>,
    file: Option<File>,
    offset: u64,
    pending: Vec<u8>,
    count: usize,
    bytes: u64,
    last: Instant,
}

impl<'a> Journal<'a> {
    pub fn open(path: &'a Path, root: &Path) -> Result<Self> {
        let mut journal = Self {
            path,
            root: blake3::hash(root.as_os_str().as_encoded_bytes()),
            cached: HashMap::new(),
            file: None,
            offset: 0,
            pending: Vec::new(),
            count: 0,
            bytes: 0,
            last: Instant::now(),
        };
        match File::open(path) {
            Ok(f) => journal.replay(BufReader::new(f))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(journal)
    }

    fn checksum(&self, batch: &[u8]) -> blake3::Hash {
        blake3::Hasher::new()
            .update(self.root.as_bytes())
            .update(batch)
            .finalize()
    }

    // Un lot incomplet ou corrompu ne remet pas en cause les lots précédents.
    fn replay(&mut self, mut reader: impl Read) -> Result<()> {
        let mut batch = Vec::new();
        loop {
            let mut header = [0; 36];
            match reader.read_exact(&mut header) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                other => other?,
            }
            let len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
            if len == 0 || len > MAX_BATCH {
                break;
            }
            batch.resize(len, 0);
            match reader.read_exact(&mut batch) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                other => other?,
            }
            if self.checksum(&batch).as_bytes() != &header[4..] {
                break;
            }
            let mut rest = &batch[..];
            while !rest.is_empty() {
                let (mut entry, tail) = postcard::take_from_bytes::<Entry>(rest)?;
                self.cached.insert(std::mem::take(&mut entry.path), entry);
                rest = tail;
            }
            self.offset += (header.len() + len) as u64;
        }
        Ok(())
    }

    pub fn take(&mut self, path: &str, size: u64, mtime: i64) -> Option<([u8; 32], Vec<Block>)> {
        let e = self.cached.remove(path)?;
        (mtime != 0 && e.size == size && e.mtime == mtime).then_some((e.hash, e.blocks))
    }

    pub fn record(&mut self, f: &FileInfo) -> Result<()> {
        let entry = Record {
            path: &f.path,
            size: f.size,
            mtime: f.mtime,
            hash: f.hash,
            blocks: &f.blocks,
        };
        postcard::to_io(&entry, &mut self.pending)?;
        self.count += 1;
        self.bytes += f.size;
        if self.count >= 512
            || self.bytes >= 256 * 1024 * 1024
            || self.last.elapsed() >= Duration::from_secs(5)
        {
            self.flush()?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        anyhow::ensure!(
            self.pending.len() <= MAX_BATCH,
            "lot d'empreintes trop volumineux"
        );
        let sum = self.checksum(&self.pending);
        if self.file.is_none() {
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(self.path)?;
            file.set_len(self.offset)?;
            file.seek(SeekFrom::Start(self.offset))?;
            self.file = Some(file);
        }
        let file = self.file.as_mut().unwrap();
        file.write_all(&(self.pending.len() as u32).to_le_bytes())?;
        file.write_all(sum.as_bytes())?;
        file.write_all(&self.pending)?;
        file.sync_data()?;
        self.pending.clear();
        self.count = 0;
        self.bytes = 0;
        self.last = Instant::now();
        Ok(())
    }
}
