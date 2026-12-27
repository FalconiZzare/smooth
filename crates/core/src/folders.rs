//! Folders among the pins of Start. A folder stands in the list of pins as `folder:1`; what is in it is kept next to the list.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const MARK: &str = "folder:";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    /// Empty until the user gives it one.
    pub name: String,
    pub apps: Vec<String>,
}
pub type Folders = BTreeMap<String, Folder>;

/// Where something that is dragged goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Drop {
    /// In front of another one of the list that is open, or to its end.
    Before(Option<String>),
    /// Into a folder, or together with an app into a new one.
    Into(String),
    /// Out of the open folder.
    Out,
}

pub fn is(id: &str) -> bool {
    id.starts_with(MARK)
}

/// What is pinned in Start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins {
    pub list: Vec<String>,
    pub folders: Folders,
}
impl Pins {
    pub fn contains(&self, id: &str) -> bool {
        self.list.iter().chain(self.folders.values().flat_map(|f| &f.apps)).any(|p| p == id)
    }
    fn take(&mut self, id: &str) {
        self.list.retain(|p| p != id);
        self.folders.values_mut().for_each(|f| f.apps.retain(|p| p != id));
    }
    /// Unpin an app, wherever it is.
    pub fn remove(&mut self, id: &str) {
        self.take(id);
        self.tidy();
    }
    /// Pin an app at the end of the list, outside of all folders.
    pub fn add(&mut self, id: &str) {
        self.take(id);
        self.list.push(id.into());
        self.tidy();
    }
    /// Let go of `id`. `open` is the folder that is being looked into.
    pub fn put(&mut self, id: &str, open: Option<&str>, to: &Drop) {
        let insert = |v: &mut Vec<String>, at: Option<usize>| v.insert(at.unwrap_or(v.len()), id.into());
        match to {
            Drop::Into(other) if other == id || is(id) || !self.list.contains(other) => return,
            // A folder does not go into a folder.
            Drop::Before(_) if open.is_some() && is(id) => return,
            Drop::Before(Some(next)) if next == id => return,
            _ => self.take(id),
        }
        match to {
            Drop::Before(next) => {
                let list = match open.and_then(|f| self.folders.get_mut(f)) {
                    Some(f) => &mut f.apps,
                    None => &mut self.list,
                };
                insert(list, next.as_ref().and_then(|n| list.iter().position(|p| p == n)));
            }
            Drop::Into(other) => match self.folders.get_mut(other) {
                Some(f) => f.apps.push(id.into()),
                None => {
                    let n = self.folders.keys().filter_map(|k| k.strip_prefix(MARK)?.parse::<u32>().ok()).max().unwrap_or(0);
                    let new = format!("{MARK}{}", n.saturating_add(1));
                    self.list.iter_mut().filter(|p| *p == other).for_each(|p| p.clone_from(&new));
                    self.folders.insert(new, Folder { name: String::new(), apps: vec![other.clone(), id.into()] });
                }
            },
            Drop::Out => {
                let after = self.list.iter().position(|p| Some(p.as_str()) == open).map(|i| i + 1);
                insert(&mut self.list, after);
            }
        }
        self.tidy();
    }
    /// Take a folder apart. What was in it stays in its place.
    pub fn dissolve(&mut self, folder: &str) {
        if let Some(f) = self.folders.remove(folder) {
            let at = self.list.iter().position(|p| p == folder).unwrap_or(self.list.len());
            self.list.splice(at..(at + 1).min(self.list.len()), f.apps);
        }
        self.tidy();
    }
    /// Everything is there once, and a folder has at least two things in it.
    pub fn tidy(&mut self) {
        let mut seen = HashSet::new();
        self.list.retain(|p| seen.insert(p.clone()) && (!is(p) || self.folders.contains_key(p)));
        for (k, f) in &mut self.folders {
            f.apps.retain(|p| !is(p) && seen.insert(p.clone()));
            // Nothing is lost when its place in the list is.
            if !self.list.contains(k) {
                self.list.push(k.clone());
            }
        }
        for k in self.folders.iter().filter(|f| f.1.apps.len() < 2).map(|f| f.0.clone()).collect::<Vec<_>>() {
            let f = self.folders.remove(&k).unwrap_or_default();
            let at = self.list.iter().position(|p| *p == k).unwrap_or(0);
            self.list.splice(at..at + 1, f.apps);
        }
    }
}

/// Where something dropped at a point of a grid goes; `None` if that changes nothing. The middle of a tile stands for the
/// tile itself if things can be put together (`group`), its sides for the places next to it.
pub fn drop_at(list: &[String], id: &str, (x, y): (f32, f32), cols: usize, tile: (f32, f32), group: bool) -> Option<Drop> {
    let rows = list.len().div_ceil(cols).max(1);
    let (row, col) = ((y / tile.1).floor(), (x / tile.0).floor().clamp(0.0, cols as f32 - 1.0));
    if !(0.0..rows as f32).contains(&row) {
        return None;
    }
    let i = row as usize * cols + col as usize;
    let part = x / tile.0 - col;
    let before = match list.get(i) {
        Some(p) if p == id => return None,
        Some(p) if group && !is(id) && (0.25..=0.75).contains(&part) => return Some(Drop::Into(p.clone())),
        Some(_) => i + (part > 0.5) as usize,
        None => list.len(),
    };
    let stays = list.iter().position(|p| p == id).is_some_and(|at| before == at || before == at + 1);
    (!stays).then(|| Drop::Before(list.get(before).cloned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pins(list: &[&str], folders: &[(&str, &[&str])]) -> Pins {
        let v = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Pins { list: v(list), folders: folders.iter().map(|(k, a)| (k.to_string(), Folder { name: String::new(), apps: v(a) })).collect() }
    }
    fn before(s: &str) -> Drop {
        Drop::Before(Some(s.into()))
    }
    #[test]
    fn two_apps_become_a_folder() {
        let mut p = pins(&["a", "b", "c"], &[]);
        p.put("c", None, &Drop::Into("a".into()));
        assert_eq!(p, pins(&["folder:1", "b"], &[("folder:1", &["a", "c"])]));
        // A third one joins them, also one that was not pinned at all.
        p.put("x", None, &Drop::Into("folder:1".into()));
        assert_eq!(p, pins(&["folder:1", "b"], &[("folder:1", &["a", "c", "x"])]));
        p.put("folder:1", None, &Drop::Into("b".into()));
        assert_eq!(p.list, ["folder:1", "b"], "a folder goes into nothing");
        p.put("folder:1", None, &Drop::Before(None));
        assert_eq!(p.list, ["b", "folder:1"]);
        p.put("y", None, &Drop::Into("b".into()));
        assert_eq!(p.list, ["folder:2", "folder:1"]);
    }
    #[test]
    fn a_folder_with_one_app_is_that_app() {
        let mut p = pins(&["b", "folder:1", "d"], &[("folder:1", &["a", "c"])]);
        p.put("c", Some("folder:1"), &Drop::Out);
        assert_eq!(p, pins(&["b", "a", "c", "d"], &[]));
        let mut p = pins(&["b", "folder:1"], &[("folder:1", &["a", "c"])]);
        p.remove("a");
        assert_eq!(p, pins(&["b", "c"], &[]));
    }
    #[test]
    fn things_move_within_and_between() {
        let mut p = pins(&["b", "folder:1", "d"], &[("folder:1", &["a", "c", "e"])]);
        p.put("e", Some("folder:1"), &before("a"));
        assert_eq!(p.folders["folder:1"].apps, ["e", "a", "c"]);
        p.put("d", None, &before("b"));
        assert_eq!(p.list, ["d", "b", "folder:1"]);
        p.put("d", None, &before("d"));
        assert_eq!(p.list, ["d", "b", "folder:1"]);
        p.add("a");
        assert_eq!((p.list.last().unwrap().as_str(), p.folders["folder:1"].apps.len()), ("a", 2));
        p.dissolve("folder:1");
        assert_eq!(p, pins(&["d", "b", "e", "c", "a"], &[]));
    }
    #[test]
    fn a_file_changed_by_hand_is_put_in_order() {
        let mut p = pins(&["a", "a", "folder:7", "folder:9"], &[("folder:9", &["a", "b", "c", "folder:7"]), ("folder:3", &["d", "e"]), ("folder:4", &[])]);
        p.tidy();
        assert_eq!(p, pins(&["a", "folder:9", "folder:3"], &[("folder:9", &["b", "c"]), ("folder:3", &["d", "e"])]));
    }
    #[test]
    fn the_middle_of_a_tile_is_the_tile() {
        let list: Vec<String> = ["a", "b", "c", "folder:1"].map(String::from).into();
        let at = |id: &str, x: f32, y: f32| drop_at(&list, id, (x, y), 3, (100.0, 90.0), true);
        assert_eq!(at("a", 250.0, 40.0), Some(Drop::Into("c".into())));
        assert_eq!((at("a", 210.0, 40.0), at("a", 295.0, 40.0)), (Some(before("c")), Some(before("folder:1"))));
        assert_eq!([at("a", 50.0, 40.0), at("a", 110.0, 40.0), at("b", 90.0, 40.0)], [None, None, None], "where it is already");
        assert_eq!(at("x", 250.0, 100.0), Some(Drop::Before(None)));
        assert_eq!((at("a", 50.0, -5.0), at("a", 50.0, 181.0)), (None, None));
        assert_eq!(at("folder:1", 140.0, 40.0), Some(before("b")), "a folder only moves");
        assert_eq!(drop_at(&[], "x", (20.0, 20.0), 3, (100.0, 90.0), true), Some(Drop::Before(None)));
    }
}
