use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::File;

use crate::libs::tdlib;
use crate::libs::tdlib::{PRIORITY_PREFETCH, PRIORITY_USER, fire};

type Watcher = Rc<dyn Fn(&File)>;

thread_local! {
    /// The last state TDLib reported for each file.
    static FILES: RefCell<HashMap<i32, File>> = RefCell::default();
    static WATCHERS: RefCell<HashMap<i32, Vec<(u64, Watcher)>>> = RefCell::default();
    static NEXT_TOKEN: Cell<u64> = const { Cell::new(1) };
    /// Files the user asked for: scrolling away must not cancel them.
    static REQUESTED: RefCell<HashSet<i32>> = RefCell::default();
}

pub fn file_updated(file: File) {
    let id = file.id;
    FILES.with_borrow_mut(|files| files.insert(id, file.clone()));
    notify(&file);
}

pub(super) fn notify(file: &File) {
    let watchers: Vec<Watcher> = WATCHERS.with_borrow(|watchers| {
        watchers
            .get(&file.id)
            .map(|list| list.iter().map(|(_, watcher)| watcher.clone()).collect())
            .unwrap_or_default()
    });
    watchers.iter().for_each(|watcher| watcher(file));
}

/// Tells the watchers of `file` its state changed, e.g. a voice note started playing.
pub fn touch(file: &File) {
    notify(&latest(file));
}

/// The freshest state known for a file the row holds a snapshot of.
pub fn latest(file: &File) -> File {
    FILES
        .with_borrow(|files| files.get(&file.id).cloned())
        .unwrap_or_else(|| file.clone())
}

/// A row's interest in a file. While it lives, `on_change` runs for every update of the
/// file. Dropping it, when the row is unbound or rebound, stops that, and a download nobody
/// asked for and nobody shows any more is cancelled.
pub struct Watch {
    file_id: i32,
    token: u64,
    /// The file was local already: there is no download to cancel.
    is_local: bool,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let is_last = WATCHERS.with_borrow_mut(|watchers| {
            let Some(list) = watchers.get_mut(&self.file_id) else {
                return false;
            };
            list.retain(|(token, _)| *token != self.token);
            let is_empty = list.is_empty();
            if is_empty {
                watchers.remove(&self.file_id);
            }
            is_empty
        });
        if !is_last
            || self.is_local
            || REQUESTED.with_borrow(|requested| requested.contains(&self.file_id))
        {
            return;
        }

        let file_id = self.file_id;
        fire(functions::cancel_download_file(
            file_id,
            true,
            tdlib::client_id(),
        ));
    }
}

pub fn watch(file: &File, on_change: impl Fn(&File) + 'static) -> Watch {
    let token = NEXT_TOKEN.replace(NEXT_TOKEN.get() + 1);
    WATCHERS.with_borrow_mut(|watchers| {
        watchers
            .entry(file.id)
            .or_default()
            .push((token, Rc::new(on_change)));
    });
    Watch {
        file_id: file.id,
        token,
        is_local: latest(file).local.is_downloading_completed,
    }
}

pub fn download(file: &File) {
    let id = file.id;
    REQUESTED.with_borrow_mut(|requested| requested.insert(id));
    fire(functions::download_file(
        id,
        PRIORITY_USER,
        0,
        0,
        false,
        tdlib::client_id(),
    ));
}

pub fn cancel(file: &File) {
    let id = file.id;
    REQUESTED.with_borrow_mut(|requested| requested.remove(&id));
    fire(functions::cancel_download_file(
        id,
        false,
        tdlib::client_id(),
    ));
}

pub fn clear() {
    FILES.with_borrow_mut(HashMap::clear);
    WATCHERS.with_borrow_mut(HashMap::clear);
    REQUESTED.with_borrow_mut(HashSet::clear);
}

pub(super) async fn download_now(file_id: i32) -> Option<String> {
    let result =
        functions::download_file(file_id, PRIORITY_PREFETCH, 0, 0, true, tdlib::client_id()).await;
    let Ok(enums::File::File(file)) = result else {
        return None;
    };
    file.local
        .is_downloading_completed
        .then_some(file.local.path)
}
