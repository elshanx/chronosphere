use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Component, Path},
};

use crate::{
    Res,
    store::{DIR, Files, Repo, Snapshot, short, write_atomic},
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

fn safe(path: &str) -> Res<()> {
    let ok = !path.is_empty()
        && Path::new(path).components().all(|c| match c {
            Component::Normal(p) => p != DIR && p != ".git",
            _ => false,
        });
    match ok {
        true => Ok(()),
        false => Err(format!("unsafe path in snapshot: {path}").into()),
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
        let mut out = vec![];
        for entry in fs::read_dir(self.path("refs"))? {
            out.push(entry?.file_name().to_string_lossy().into_owned());
        }
        out.retain(|n| valid(n).is_ok());
        out.sort();
        Ok(out)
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

    pub fn autosave(&self, why: &str) -> Res<Option<String>> {
        self.snap(Snapshot {
            intent: Some(format!("autosave before {why}")),
            ..Snapshot::default()
        })
    }

    pub fn checkout(&self, files: &Files) -> Res<()> {
        files.keys().try_for_each(|p| safe(p))?;
        let current = self.scan()?;
        if let Some(p) = files
            .keys()
            .find(|p| !current.contains_key(*p) && self.root.join(p).exists())
        {
            return Err(
                format!("{p} is untracked or ignored here and would be overwritten").into(),
            );
        }
        for (p, h) in files.iter().filter(|(p, h)| current.get(*p) != Some(*h)) {
            let path = self.root.join(p);
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, self.blob(h)?)?;
        }
        for p in current.keys().filter(|p| !files.contains_key(*p)) {
            fs::remove_file(self.root.join(p))?;
        }
        Ok(())
    }

    pub fn timewalk(&self, to: &str) -> Res<Option<String>> {
        let id = self.resolve(to)?;
        let files = self.load(&id)?.files;
        self.autosave("timewalk")?;
        self.checkout(&files)?;
        self.snap(Snapshot {
            intent: Some(format!("timewalk to {}", short(&id))),
            ..Snapshot::default()
        })
    }

    pub fn shukuchi(&self, name: &str, create: bool) -> Res<()> {
        let current = self.branch()?;
        match (self.tip(name)?.is_some(), create) {
            _ if name == current => return Err(format!("already on {name}").into()),
            (true, true) => return Err(format!("branch {name} already exists").into()),
            (false, false) => return Err(format!("no branch {name} (use -c to create it)").into()),
            _ => {}
        }
        self.autosave(&format!("shukuchi to {name}"))?;
        let head = self.head()?;
        if let Some(id) = &head {
            self.set_tip(&current, id)?;
        }
        match (create, head) {
            (true, Some(id)) => self.set_tip(name, &id)?,
            (false, _) => {
                let id = self.tip(name)?.ok_or("branch vanished")?;
                self.checkout(&self.load(&id)?.files)?;
            }
            (true, None) => {}
        }
        write_atomic(&self.path("HEAD"), name.as_bytes())
    }
}
