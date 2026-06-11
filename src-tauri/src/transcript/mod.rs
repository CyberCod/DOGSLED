use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use uuid::Uuid;

pub struct TranscriptStore {
    path: PathBuf,
    offset: usize,
}

impl TranscriptStore {
    pub fn for_session(app_data: &PathBuf, session_id: Uuid) -> Result<Self> {
        let dir = app_data.join("transcripts");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{session_id}.bin"));
        if !path.exists() {
            File::create(&path)?;
        }
        let offset = std::fs::metadata(&path)?.len() as usize;
        Ok(Self { path, offset })
    }

    pub fn open_at_offset(app_data: &PathBuf, session_id: Uuid, offset: usize) -> Result<Self> {
        let mut store = Self::for_session(app_data, session_id)?;
        store.offset = offset;
        Ok(store)
    }

    pub fn append(&mut self, data: &[u8]) -> Result<usize> {
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        file.write_all(data)?;
        self.offset += data.len();
        Ok(self.offset)
    }

    pub fn current_offset(&self) -> usize {
        self.offset
    }

    pub fn read_range(&self, start: usize, end: usize) -> Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len() as usize;
        let end = end.min(len);
        if start >= end {
            return Ok(Vec::new());
        }
        file.seek(SeekFrom::Start(start as u64))?;
        let mut buf = vec![0u8; end - start];
        file.read_exact(&mut buf).context("read transcript range")?;
        Ok(buf)
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }
}
