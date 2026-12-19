use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::Res;

const DIR: &str = ".chronosphere";

pub type Files = BTreeMap<String, String>;

#[derive(Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub parent: Option<String>,
    pub time: u64,
    pub intent: Option<String>,
    pub prompt: Option<String>,
    pub model: Option<String>,
    pub files: Files,
}

pub struct Repo {
    pub root: PathBuf,
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Res<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(())
}

impl Repo {
    pub fn init(dir: &Path) -> Res<Self> {
        let store = dir.join(DIR);
        if store.exists() {
            return Err(format!("{} already exists", store.display()).into());
        }
        fs::create_dir_all(store.join("objects"))?;
        fs::create_dir_all(store.join("snapshots"))?;
        Ok(Self {
            root: dir.to_path_buf(),
        })
    }

    pub fn find() -> Res<Self> {
        let cwd = std::env::current_dir()?;
        let root = cwd.ancestors().find(|d| d.join(DIR).is_dir());
        Ok(Self {
            root: root
                .ok_or("not a chronosphere repo (run `cs init`)")?
                .to_path_buf(),
        })
    }

    fn at(&self, kind: &str, name: &str) -> PathBuf {
        self.root.join(DIR).join(kind).join(name)
    }

    pub fn head(&self) -> Res<Option<String>> {
        match fs::read_to_string(self.root.join(DIR).join("HEAD")) {
            Ok(id) => Ok(Some(id.trim().to_string()).filter(|id| !id.is_empty())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn load(&self, id: &str) -> Res<Snapshot> {
        Ok(serde_json::from_slice(&fs::read(
            self.at("snapshots", id),
        )?)?)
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
        Ok(fs::read(self.at("objects", hash))?)
    }

    pub fn resolve(&self, prefix: &str) -> Res<String> {
        let mut hits = vec![];
        for entry in fs::read_dir(self.root.join(DIR).join("snapshots"))? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if name.starts_with(prefix) && !name.ends_with(".tmp") {
                hits.push(name);
            }
        }
        match hits.len() {
            1 => Ok(hits.remove(0)),
            0 => Err(format!("no snapshot matches `{prefix}`").into()),
            _ => Err(format!("`{prefix}` matches {} snapshots", hits.len()).into()),
        }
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
            let bytes = fs::read(entry.path())?;
            let hash = blake3::hash(&bytes).to_hex().to_string();
            let blob = self.at("objects", &hash);
            if !blob.exists() {
                write_atomic(&blob, &bytes)?;
            }
            files.insert(rel.to_string(), hash);
        }
        Ok(files)
    }

    pub fn snap(&self, meta: Snapshot) -> Res<Option<String>> {
        let parent = self.head()?;
        let files = self.scan()?;
        if let Some(p) = &parent
            && self.load(p)?.files == files
        {
            return Ok(None);
        }
        let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let json = serde_json::to_vec_pretty(&Snapshot {
            parent,
            time,
            files,
            ..meta
        })?;
        let id = blake3::hash(&json).to_hex().to_string();
        write_atomic(&self.at("snapshots", &id), &json)?;
        write_atomic(&self.root.join(DIR).join("HEAD"), id.as_bytes())?;
        Ok(Some(id))
    }
}
