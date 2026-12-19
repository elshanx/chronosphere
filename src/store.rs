use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::Res;

pub const DIR: &str = ".chronosphere";

const ZSTD: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

pub type Files = BTreeMap<String, String>;

#[derive(Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<String>,
    pub time: u64,
    pub intent: Option<String>,
    pub prompt: Option<String>,
    pub model: Option<String>,
    pub files: Files,
}

pub struct Repo {
    pub root: PathBuf,
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Res<()> {
    let mut tmp = OsString::from(path);
    tmp.push(".tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

impl Repo {
    pub fn init(dir: &Path) -> Res<Self> {
        let repo = Self {
            root: dir.to_path_buf(),
        };
        if repo.path("").exists() {
            return Err(format!("{} already exists", repo.path("").display()).into());
        }
        for sub in ["objects", "snapshots", "refs"] {
            fs::create_dir_all(repo.path(sub))?;
        }
        fs::write(repo.path("HEAD"), "main")?;
        Ok(repo)
    }

    pub fn find(dir: &Path) -> Res<Self> {
        let root = dir.ancestors().find(|d| d.join(DIR).is_dir());
        Ok(Self {
            root: root
                .ok_or("not a chronosphere repo (run `cs init`)")?
                .to_path_buf(),
        })
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(DIR).join(rel)
    }

    pub fn read(&self, rel: &str) -> Res<Option<String>> {
        match fs::read_to_string(self.path(rel)) {
            Ok(s) => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn load(&self, id: &str) -> Res<Snapshot> {
        let bytes = fs::read(self.path(&format!("snapshots/{id}")))
            .map_err(|e| format!("snapshot {}: {e}", short(id)))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn parent_files(&self, s: &Snapshot) -> Res<Files> {
        s.parent
            .as_deref()
            .map_or(Ok(Files::new()), |p| Ok(self.load(p)?.files))
    }

    pub fn history(&self) -> Res<Vec<(String, Snapshot)>> {
        let (mut out, mut next) = (vec![], self.head()?);
        while let Some(id) = next {
            let s = self.load(&id)?;
            next = s.parent.clone();
            out.push((id, s));
        }
        Ok(out)
    }

    pub fn working(&self) -> Res<(Files, Files)> {
        let head = self.head()?.ok_or("no snapshots yet (run `cs snap`)")?;
        Ok((self.load(&head)?.files, self.scan()?))
    }

    pub fn blob(&self, hash: &str) -> Res<Vec<u8>> {
        let bytes = fs::read(self.path(&format!("objects/{hash}")))?;
        match bytes.starts_with(&ZSTD) {
            true => Ok(zstd::decode_all(&bytes[..])?),
            false => Ok(bytes),
        }
    }

    pub fn put_blob(&self, bytes: &[u8]) -> Res<String> {
        let id = hash(bytes);
        let path = self.path(&format!("objects/{id}"));
        if !path.exists() {
            write_atomic(&path, &zstd::encode_all(bytes, 3)?)?;
        }
        Ok(id)
    }

    pub fn save(&self, s: &Snapshot) -> Res<String> {
        let json = serde_json::to_vec_pretty(s)?;
        let id = hash(&json);
        write_atomic(&self.path(&format!("snapshots/{id}")), &json)?;
        Ok(id)
    }

    pub fn scan(&self) -> Res<Files> {
        let mut files = Files::new();
        let walk = WalkBuilder::new(&self.root)
            .hidden(false)
            .require_git(false)
            .filter_entry(|e| e.file_name() != DIR && e.file_name() != ".git")
            .build();
        for entry in walk {
            let entry = entry?;
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let rel = entry.path().strip_prefix(&self.root)?;
            let rel = rel
                .to_str()
                .ok_or_else(|| format!("{}: path is not UTF-8", rel.display()))?;
            files.insert(rel.to_string(), self.put_blob(&fs::read(entry.path())?)?);
        }
        Ok(files)
    }

    pub fn snap(&self, meta: Snapshot) -> Res<Option<String>> {
        let (parent, merged, files) = (self.head()?, self.read("MERGE")?, self.scan()?);
        let before = parent
            .as_deref()
            .map_or(Ok(Files::new()), |p| self.load(p).map(|s| s.files))?;
        if merged.is_none() && before == files {
            return Ok(None);
        }
        let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let id = self.save(&Snapshot {
            parent,
            merged,
            time,
            files,
            ..meta
        })?;
        self.set_head(&id)?;
        if self.path("MERGE").exists() {
            fs::remove_file(self.path("MERGE"))?;
        }
        Ok(Some(id))
    }
}
