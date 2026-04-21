use std::sync::mpsc::{self, Receiver};
use std::thread;
use tray::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TraySignal {
    OpenManager,
    OpenMenu(egui::Pos2),
}

pub struct AppTray {
    _tray: TrayIcon,
    rx: Receiver<TraySignal>,
}

impl AppTray {
    pub fn new(repaint_ctx: egui::Context) -> Result<Self, String> {
        let icon = default_tray_icon().map_err(|err| format!("Failed to create tray icon: {err}"))?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("Desktop Organizer")
            .with_icon(icon)
            .build()
            .map_err(|err| format!("Failed to initialize tray icon: {err}"))?;
        let (tx, rx) = mpsc::channel();

        thread::spawn(move || {
            while let Ok(event) = TrayIconEvent::receiver().recv() {
                let signal = match event {
                    TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => Some(TraySignal::OpenManager),
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => Some(TraySignal::OpenManager),
                    TrayIconEvent::Click {
                        button: MouseButton::Right,
                        button_state: MouseButtonState::Up,
                        position,
                        ..
                    } => Some(TraySignal::OpenMenu(egui::pos2(
                        position.x as f32,
                        position.y as f32,
                    ))),
                    _ => None,
                };

                if let Some(signal) = signal {
                    let _ = tx.send(signal);
                    repaint_ctx.request_repaint();
                }
            }
        });

        Ok(Self { _tray: tray, rx })
    }

    pub fn drain_signals(&self) -> Vec<TraySignal> {
        let mut signals = Vec::new();
        while let Ok(signal) = self.rx.try_recv() {
            signals.push(signal);
        }
        signals
    }
}

fn default_tray_icon() -> Result<Icon, tray::BadIcon> {
    let width = 32u32;
    let height = 32u32;
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let in_card = x >= 4 && x <= 27 && y >= 4 && y <= 27;
            let in_inner = x >= 8 && x <= 23 && y >= 8 && y <= 23;
            let (r, g, b, a) = if in_inner {
                (95, 170, 255, 255)
            } else if in_card {
                (26, 34, 46, 255)
            } else {
                (0, 0, 0, 0)
            };
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = a;
        }
    }

    Icon::from_rgba(rgba, width, height)
}
