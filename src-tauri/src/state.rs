use std::sync::Arc;

use parking_lot::Mutex;
use phantom_scheduler::RunnerManager;
use phantom_storage::Storage;

pub struct AppState {
    pub storage: Mutex<Storage>,
    pub runner: Arc<RunnerManager>,
    pub failsafe_hotkey: String,
}

impl AppState {
    pub fn new(storage: Storage) -> Self {
        Self {
            storage: Mutex::new(storage),
            runner: Arc::new(RunnerManager::new()),
            failsafe_hotkey: "CommandOrControl+Alt+F12".to_string(),
        }
    }
}
