use std::{
    fs,
    path::{Component, Path},
};

use crate::{
    Res,
    store::{DIR, Files, Repo, Snapshot, short, write_atomic},
};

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
    pub fn unmarked(&self, before: &Files, files: &Files) -> Res<()> {
        let marked = |h: &String| {
            self.blob(h).is_ok_and(|b| {
                String::from_utf8_lossy(&b)
                    .lines()
                    .any(|l| l == "<<<<<<< ours")
            })
        };
        let changed = files.iter().filter(|(p, h)| before.get(*p) != Some(*h));
        if let Some((p, _)) = changed.into_iter().find(|(_, h)| marked(h)) {
            return Err(format!("{p} still has conflict markers; fix them, then snap").into());
        }
        Ok(())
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
