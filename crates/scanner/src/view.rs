use crate::{age, now, Node, Scan};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    Folder,
    File,
    /// Everything too small to draw on its own.
    Rest,
}

/// A bounded slice of the tree, small enough to hand to the UI.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Child positions from the scan root. The UI refers to items only by this.
    pub id: Vec<usize>,
    pub name: String,
    pub path: String,
    pub kind: ViewKind,
    pub size: u64,
    pub files: u64,
    pub age_days: Option<u32>,
    pub denied: bool,
    pub children: Vec<View>,
}

impl Scan {
    pub fn node(&self, id: &[usize]) -> Option<&Node> {
        id.iter().try_fold(&self.tree, |n, &i| n.children.get(i))
    }

    pub fn path(&self, id: &[usize]) -> Option<PathBuf> {
        let mut path = self.root.clone();
        let mut node = &self.tree;
        for &i in id {
            node = node.children.get(i)?;
            path.push(&node.name);
        }
        Some(path)
    }

    pub fn view(&self, id: &[usize], depth: usize, limit: usize) -> Option<View> {
        let min = self.node(id)?.size / 500;
        Some(build(self.node(id)?, id.to_vec(), self.path(id)?, depth, limit, min, now()))
    }
}

fn build(n: &Node, id: Vec<usize>, path: PathBuf, depth: usize, limit: usize, min: u64, now: i64) -> View {
    let mut children = Vec::new();
    if depth > 0 && n.is_dir {
        let shown = n.children.iter().take(limit).take_while(|c| c.size >= min.max(1)).count();
        for (i, c) in n.children[..shown].iter().enumerate() {
            let mut cid = id.clone();
            cid.push(i);
            children.push(build(c, cid, path.join(&c.name), depth - 1, limit, min, now));
        }
        let rest = &n.children[shown..];
        let size = n.loose_size + rest.iter().map(|c| c.size).sum::<u64>();
        if size > 0 {
            let weighted = n.loose_weighted + rest.iter().map(|c| c.weighted_mtime).sum::<f64>();
            children.push(View {
                id: id.clone(),
                name: "Smaller items".into(),
                path: path.to_string_lossy().into_owned(),
                kind: ViewKind::Rest,
                size,
                files: n.loose_files + rest.iter().map(|c| c.files).sum::<u64>(),
                age_days: age(weighted, size, now),
                denied: false,
                children: vec![],
            });
        }
    }
    View {
        id,
        name: n.name.clone(),
        path: path.to_string_lossy().into_owned(),
        kind: if n.is_dir { ViewKind::Folder } else { ViewKind::File },
        size: n.size,
        files: n.files,
        age_days: n.age_days(now),
        denied: n.denied,
        children,
    }
}
