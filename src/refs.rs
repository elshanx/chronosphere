use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    fs, io,
    path::PathBuf,
    thread::sleep,
    time::Duration,
};

use crate::{
    Res,
    store::{Files, Repo, Snapshot, write_atomic},
};

pub fn valid(name: &str) -> Res<&str> {
    let ok = (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    match ok {
        true => Ok(name),
        false => Err(format!("bad branch name `{name}` (use letters, digits, - and _)").into()),
    }
}

pub fn is_id(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Repo {
    pub fn branch(&self) -> Res<String> {
        let head = self.read("HEAD")?.unwrap_or_default();
        Ok(match head.is_empty() || is_id(&head) {
            true => "main".into(),
            false => head,
        })
    }

    pub fn tip(&self, branch: &str) -> Res<Option<String>> {
        self.read(&format!("refs/{}", valid(branch)?))
    }

    pub fn head(&self) -> Res<Option<String>> {
        let legacy = self.read("HEAD")?.filter(|h| is_id(h));
        Ok(self.tip(&self.branch()?)?.or(legacy))
    }

    pub fn set_tip(&self, branch: &str, id: &str) -> Res<()> {
        fs::create_dir_all(self.path("refs"))?;
        write_atomic(
            &self.path(&format!("refs/{}", valid(branch)?)),
            id.as_bytes(),
        )
    }

    pub fn set_head(&self, id: &str) -> Res<()> {
        let branch = self.branch()?;
        self.set_tip(&branch, id)?;
        write_atomic(&self.path("HEAD"), branch.as_bytes())
    }

    pub fn branches(&self) -> Res<Vec<String>> {
        let mut out: BTreeSet<String> = match fs::read_dir(self.path("refs")) {
            Ok(dir) => dir
                .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
                .collect::<Result<_, _>>()?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
            Err(e) => return Err(e.into()),
        };
        out.retain(|n| valid(n).is_ok());
        if self.head()?.is_some() {
            out.insert(self.branch()?);
        }
        Ok(out.into_iter().collect())
    }

    pub fn lock(&self) -> Res<Lock> {
        let path = self.path("LOCK");
        for _ in 0..100 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Lock(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    sleep(Duration::from_millis(50))
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err("repository is busy (delete .chronosphere/LOCK if no cs command is running)".into())
    }

    pub fn resolve(&self, name: &str) -> Res<String> {
        if let Some(id) = valid(name).ok().map(|b| self.tip(b)).transpose()?.flatten() {
            return Ok(id);
        }
        let mut hits = vec![];
        for entry in fs::read_dir(self.path("snapshots"))? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            if id.starts_with(name) && is_id(&id) {
                hits.push(id);
            }
        }
        match hits.len() {
            1 => Ok(hits.remove(0)),
            0 => Err(format!("no branch or snapshot matches `{name}`").into()),
            _ => Err(format!("`{name}` matches {} snapshots", hits.len()).into()),
        }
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
        let head = self.head()?.ok_or("no snapshots yet (run `cs commit`)")?;
        Ok((self.load(&head)?.files, self.scan()?))
    }

    pub fn ancestors(&self, id: &str) -> Res<Vec<String>> {
        let (mut seen, mut order, mut queue) =
            (HashSet::new(), vec![], VecDeque::from([id.to_string()]));
        while let Some(id) = queue.pop_front() {
            if !seen.insert(id.clone()) {
                continue;
            }
            let s = self.load(&id)?;
            queue.extend(s.parent.into_iter().chain(s.merged));
            order.push(id);
        }
        Ok(order)
    }

    pub fn base(&self, ours: &str, theirs: &str) -> Res<Option<String>> {
        let seen: HashSet<String> = self.ancestors(theirs)?.into_iter().collect();
        Ok(self.ancestors(ours)?.into_iter().find(|a| seen.contains(a)))
    }
}
