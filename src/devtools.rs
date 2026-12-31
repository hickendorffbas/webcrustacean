use std::collections::VecDeque;
use std::fmt::{Display, Formatter};
use std::sync::Mutex;
use crate::MAX_DEV_TOOL_LOG_ENTRIES;


pub enum DevToolLogCategory {
    Network,
    Html,
    Css,
    Javascript,
}
impl Display for DevToolLogCategory {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        let name = match self {
            DevToolLogCategory::Network => "network",
            DevToolLogCategory::Html => "html",
            DevToolLogCategory::Css => "css",
            DevToolLogCategory::Javascript => "javascript",
        };
        return f.write_str(name);
    }
}


pub enum DevToolLogLevel {
    Error,
    Warning,
    Info,
}
impl Display for DevToolLogLevel {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        let name = match self {
            DevToolLogLevel::Error => "error",
            DevToolLogLevel::Warning => "warning",
            DevToolLogLevel::Info => "info",
        };
        return f.write_str(name);
    }
}


struct DevToolLogEntry {
    category: DevToolLogCategory,
    level: DevToolLogLevel,
    message: String,
}


struct DevToolsLog {
    entries: VecDeque<DevToolLogEntry>,
}
impl DevToolsLog {
    fn add(&mut self, category: DevToolLogCategory, level: DevToolLogLevel, message: String) {
        let entry = DevToolLogEntry { category, level, message };
        self.entries.push_back(entry);
        if self.entries.len() > MAX_DEV_TOOL_LOG_ENTRIES {
            self.entries.pop_front();
        }
    }
    fn clear(&mut self) {
        self.entries.clear()
    }
}


static DEV_TOOL_LOG: Mutex<DevToolsLog> = Mutex::new(DevToolsLog { entries: VecDeque::new() });


pub fn log(category: DevToolLogCategory, level: DevToolLogLevel, message: String) {
    println!("[{category}] [{level}] {message}"); //TODO: replace by rendering to the devtools window
    DEV_TOOL_LOG.lock().unwrap().add(category, level, message);
}

pub fn clear() {
    DEV_TOOL_LOG.lock().unwrap().clear();
}
