use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
    VK_N,
};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};

use crate::dock_window::{post_to_controller, WM_APP_WIDGETS_UPDATED};
use crate::windows_tracker::launch_app;

static DISMISSED_IDS: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();

fn dismissed_set() -> &'static Mutex<HashSet<u32>> {
    DISMISSED_IDS.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationState {
    pub access_allowed: bool,
    pub items: Vec<NotificationItem>,
}

pub fn start_notification_poller(shared: Arc<Mutex<NotificationState>>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            let next = poll_notifications_once();
            let changed = if let Ok(mut guard) = shared.lock() {
                if *guard != next {
                    *guard = next;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if changed {
                post_to_controller(WM_APP_WIDGETS_UPDATED);
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

fn poll_notifications_once() -> NotificationState {
    let Ok(listener) = UserNotificationListener::Current() else {
        return NotificationState::default();
    };
    let status = listener
        .GetAccessStatus()
        .unwrap_or(UserNotificationListenerAccessStatus::Unspecified);
    if status != UserNotificationListenerAccessStatus::Allowed {
        return NotificationState {
            access_allowed: false,
            items: Vec::new(),
        };
    }

    let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) else {
        return NotificationState {
            access_allowed: true,
            items: Vec::new(),
        };
    };
    let Ok(list) = op.get() else {
        return NotificationState {
            access_allowed: true,
            items: Vec::new(),
        };
    };

    let mut live_ids = HashSet::new();
    let mut raw_items = Vec::new();
    let count = list.Size().unwrap_or(0).min(24);
    let toast_binding = KnownNotificationBindings::ToastGeneric().ok();

    for i in 0..count {
        let Ok(un) = list.GetAt(i) else { continue };
        let id = un.Id().unwrap_or(0);
        live_ids.insert(id);
        let app_name = un
            .AppInfo()
            .and_then(|ai| ai.DisplayInfo())
            .and_then(|di| di.DisplayName())
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "Windows".into());

        let mut title = String::new();
        let mut body = String::new();
        if let (Ok(notif), Some(ref tb)) = (un.Notification(), &toast_binding) {
            if let Ok(vis) = notif.Visual() {
                if let Ok(binding) = vis.GetBinding(tb) {
                    if let Ok(texts) = binding.GetTextElements() {
                        let tcnt = texts.Size().unwrap_or(0);
                        if tcnt >= 1 {
                            title = texts
                                .GetAt(0)
                                .and_then(|e| e.Text())
                                .map(|s| s.to_string())
                                .unwrap_or_default();
                        }
                        if tcnt >= 2 {
                            body = texts
                                .GetAt(1)
                                .and_then(|e| e.Text())
                                .map(|s| s.to_string())
                                .unwrap_or_default();
                        }
                    }
                }
            }
        }
        if title.is_empty() && body.is_empty() {
            title = "Notification".into();
        }
        raw_items.push(NotificationItem {
            id,
            app_name,
            title,
            body,
        });
    }

    let items = if let Ok(mut dismissed) = dismissed_set().lock() {
        dismissed.retain(|id| live_ids.contains(id));
        raw_items
            .into_iter()
            .filter(|it| !dismissed.contains(&it.id))
            .collect()
    } else {
        raw_items
    };

    NotificationState {
        access_allowed: true,
        items,
    }
}

pub fn dismiss_notification(id: u32, shared: Arc<Mutex<NotificationState>>) {
    if let Ok(mut dismissed) = dismissed_set().lock() {
        dismissed.insert(id);
    }
    if let Ok(mut guard) = shared.lock() {
        guard.items.retain(|it| it.id != id);
    }
    post_to_controller(WM_APP_WIDGETS_UPDATED);

    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Ok(listener) = UserNotificationListener::Current() {
            let _ = listener.RemoveNotification(id);
        }
        unsafe {
            CoUninitialize();
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    });
}

pub fn clear_all_notifications(shared: Arc<Mutex<NotificationState>>) {
    let ids: Vec<u32> = if let Ok(mut guard) = shared.lock() {
        let collected: Vec<u32> = guard.items.iter().map(|it| it.id).collect();
        guard.items.clear();
        collected
    } else {
        Vec::new()
    };
    if let Ok(mut dismissed) = dismissed_set().lock() {
        for id in &ids {
            dismissed.insert(*id);
        }
    }
    post_to_controller(WM_APP_WIDGETS_UPDATED);

    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Ok(listener) = UserNotificationListener::Current() {
            let _ = listener.ClearNotifications();
            for id in ids {
                let _ = listener.RemoveNotification(id);
            }
        }
        unsafe {
            CoUninitialize();
        }
        post_to_controller(WM_APP_WIDGETS_UPDATED);
    });
}

pub fn open_notification_access_settings() {
    launch_app("ms-settings:privacy-notifications", "");
}

pub fn open_windows_action_center() {
    std::thread::spawn(|| {
        let keys: [VIRTUAL_KEY; 2] = [VK_LWIN, VK_N];
        let mut inputs = Vec::with_capacity(4);
        for &vk in &keys {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        ..Default::default()
                    },
                },
            });
        }
        for &vk in keys.iter().rev() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            });
        }
        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    });
}
