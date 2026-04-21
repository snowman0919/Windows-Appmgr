use std::sync::mpsc::Receiver;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub enum HotkeyEvent {
    ToggleLauncher,
}

pub struct GlobalHotkey {
    rx: Receiver<HotkeyEvent>,
    #[cfg(target_os = "windows")]
    #[allow(dead_code)]
    worker: windows_impl::HotkeyWorker,
}

impl GlobalHotkey {
    pub fn new(repaint_ctx: egui::Context) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            let (worker, rx) = windows_impl::HotkeyWorker::spawn(repaint_ctx)?;
            return Ok(Self { rx, worker });
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = repaint_ctx;
            let (_tx, rx) = std::sync::mpsc::channel();
            Ok(Self { rx })
        }
    }

    pub fn drain_toggle_events(&self) -> usize {
        let mut count = 0usize;
        while let Ok(event) = self.rx.try_recv() {
            match event {
                HotkeyEvent::ToggleLauncher => count += 1,
            }
        }
        count
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::HotkeyEvent;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{self, Receiver};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_SHIFT, VK_SPACE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, PostThreadMessageW, TranslateMessage, MSG, WM_APP,
        WM_HOTKEY, WM_QUIT,
    };

    const HOTKEY_ID: i32 = 1;
    const STOP_MESSAGE: u32 = WM_APP + 1;

    pub struct HotkeyWorker {
        thread_id: Arc<AtomicU32>,
        handle: Option<JoinHandle<()>>,
    }

    impl HotkeyWorker {
        pub fn spawn(repaint_ctx: egui::Context) -> Result<(Self, Receiver<HotkeyEvent>), String> {
            let (event_tx, event_rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::channel();
            let thread_id = Arc::new(AtomicU32::new(0));
            let thread_id_for_thread = Arc::clone(&thread_id);

            let handle = thread::spawn(move || {
                let current_id = unsafe { GetCurrentThreadId() };
                thread_id_for_thread.store(current_id, Ordering::SeqCst);
                let register_result = unsafe {
                    RegisterHotKey(
                        None,
                        HOTKEY_ID,
                        MOD_CONTROL | MOD_SHIFT,
                        VK_SPACE.0 as u32,
                    )
                };

                if register_result.is_ok() {
                    let _ = ready_tx.send(Ok(()));
                } else {
                    let _ = ready_tx.send(Err("Failed to register global hotkey".to_owned()));
                    return;
                }

                let mut message = MSG::default();
                loop {
                    let status = unsafe { GetMessageW(&mut message, None, 0, 0) };
                    if status.0 == -1 || message.message == WM_QUIT {
                        break;
                    }

                    if message.message == STOP_MESSAGE {
                        break;
                    }

                    if message.message == WM_HOTKEY && message.wParam == WPARAM(HOTKEY_ID as usize) {
                        let _ = event_tx.send(HotkeyEvent::ToggleLauncher);
                        repaint_ctx.request_repaint();
                    }

                    unsafe {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }

                let _ = unsafe { UnregisterHotKey(None, HOTKEY_ID) };
            });

            match ready_rx.recv() {
                Ok(Ok(())) => Ok((
                    Self {
                        thread_id,
                        handle: Some(handle),
                    },
                    event_rx,
                )),
                Ok(Err(err)) => {
                    let _ = handle.join();
                    Err(err)
                }
                Err(err) => {
                    let _ = handle.join();
                    Err(format!("Failed to initialize global hotkey thread: {err}"))
                }
            }
        }
    }

    impl Drop for HotkeyWorker {
        fn drop(&mut self) {
            let thread_id = self.thread_id.load(Ordering::SeqCst);
            if thread_id != 0 {
                let _ = unsafe {
                    PostThreadMessageW(
                        thread_id,
                        STOP_MESSAGE,
                        WPARAM::default(),
                        LPARAM::default(),
                    )
                };
            }

            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }
}
