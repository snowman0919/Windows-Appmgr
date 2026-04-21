use notify::{Config, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

pub struct DesktopWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<()>,
}

impl DesktopWatcher {
    pub fn new(paths: &[PathBuf], repaint_ctx: egui::Context) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = RecommendedWatcher::new(
            move |result: notify::Result<notify::Event>| {
                if result.is_ok() {
                    let _ = tx.send(());
                    repaint_ctx.request_repaint();
                }
            },
            Config::default(),
        )
        .map_err(|err| format!("Failed to create desktop watcher: {err}"))?;

        for path in paths {
            watcher
                .watch(path, RecursiveMode::NonRecursive)
                .map_err(|err| format!("Failed to watch {}: {err}", path.display()))?;
        }

        Ok(Self {
            _watcher: watcher,
            rx,
        })
    }

    pub fn drain_events(&self) -> bool {
        let mut has_event = false;
        while self.rx.try_recv().is_ok() {
            has_event = true;
        }
        has_event
    }
}
