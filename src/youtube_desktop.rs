//! The browser's own tab strip and web document. Keep these objects on the blocking
//! thread that opened them (in particular, the Windows COM apartment).
use crate::read_later::{is_browser, private_window};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Tab,
    Document,
    Dialog,
    Link,
    Button,
    MenuItem,
    Slider,
    Other,
}

pub(super) use native::{active, bring_forward, key, Desktop, Node, Window};
use Role::*;

#[cfg(not(windows))]
mod native {
    use super::*;
    use crate::plasma;
    use zbus::blocking::{connection::Builder, Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    pub type Window = plasma::Window;
    type Ref = (String, OwnedObjectPath);
    const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";

    pub struct Desktop {
        root: Node,
        switched: bool,
    }

    impl Drop for Desktop {
        fn drop(&mut self) {
            if self.switched {
                let _ = crate::sonora::accessibility(false);
            }
        }
    }

    impl Desktop {
        pub fn connect() -> Result<Self, String> {
            let error = |_| "I couldn't reach the browser's accessibility service, Sir.".to_string();
            let session = Connection::session().map_err(error)?;
            let address: String =
                Proxy::new(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus").and_then(|b| b.call("GetAddress", &())).map_err(error)?;
            let bus = Builder::address(address.as_str()).and_then(|b| b.build()).map_err(error)?;
            let root = Node(bus, ("org.a11y.atspi.Registry".into(), "/org/a11y/atspi/accessible/root".try_into().unwrap()));
            let desktop = Self { root, switched: !crate::sonora::accessibility(true)? };
            // A missing registry looks like an empty tab strip. Don't open another
            // tab in that case, since we couldn't control that one either.
            desktop.root.call(ACCESSIBLE, "GetChildren", &()).ok_or("KDE's accessibility service isn't responding, Sir.")?;
            Ok(desktop)
        }

        pub fn windows(&self) -> Vec<(Window, Node)> {
            let windows = plasma::windows();
            let browsers: Vec<_> = windows.iter().filter(|w| is_browser(&w.program()) && !private_window(&w.title)).collect();
            if browsers.is_empty() {
                return Vec::new();
            }
            let Ok(dbus) = Proxy::new(&self.root.0, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus") else { return Vec::new() };
            let mut out = Vec::new();
            // The PID is available without waking other programs' accessibility trees.
            for app in self.root.children() {
                let Ok(pid) = dbus.call::<_, _, u32>("GetConnectionUnixProcessID", &(app.1 .0.as_str(),)) else { continue };
                if !browsers.iter().any(|w| w.pid == pid) {
                    continue;
                }
                for frame in app.children() {
                    let title = frame.name();
                    if !title.is_empty() && !private_window(&title) {
                        if let Some(w) = browsers.iter().find(|w| w.pid == pid && w.title == title) {
                            out.push(((*w).clone(), frame));
                        }
                    }
                }
            }
            out
        }
    }

    #[derive(Clone)]
    pub struct Node(Connection, Ref);

    impl Node {
        fn call(&self, interface: &str, method: &str, args: &(impl serde::Serialize + zbus::zvariant::DynamicType)) -> Option<zbus::Message> {
            self.0.call_method(Some(self.1 .0.as_str()), self.1 .1.as_str(), Some(interface), method, args).ok()
        }

        pub fn children(&self) -> Vec<Self> {
            let refs: Vec<Ref> = self.call(ACCESSIBLE, "GetChildren", &()).and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
            refs.into_iter().map(|r| Self(self.0.clone(), r)).collect()
        }

        fn property(&self, interface: &str, name: &str) -> Option<OwnedValue> {
            self.call("org.freedesktop.DBus.Properties", "Get", &(interface, name))?.body().deserialize().ok()
        }

        pub fn name(&self) -> String {
            self.property(ACCESSIBLE, "Name").and_then(|v| String::try_from(v).ok()).unwrap_or_default()
        }

        pub fn range(&self) -> Option<(f64, f64)> {
            let value = |name| f64::try_from(self.property("org.a11y.atspi.Value", name)?).ok();
            Some((value("CurrentValue")?, value("MaximumValue")?))
        }

        pub fn role(&self) -> Role {
            match self.call(ACCESSIBLE, "GetRole", &()).and_then(|m| m.body().deserialize::<u32>().ok()) {
                Some(37) => Tab,
                Some(95) => Document,
                Some(16) => Dialog,
                Some(88) => Link,
                Some(43 | 62) => Button,
                Some(35 | 45) => MenuItem,
                Some(51) => Slider,
                _ => Other,
            }
        }

        pub fn url(&self, link: bool) -> String {
            let reply = if link {
                self.call("org.a11y.atspi.Hyperlink", "GetURI", &(0i32,))
            } else {
                self.call("org.a11y.atspi.Document", "GetAttributeValue", &("DocURL",))
            };
            reply.and_then(|m| m.body().deserialize().ok()).unwrap_or_default()
        }

        // AT-SPI state bits: showing, selected, focused, pressed or checked.
        fn states(&self) -> u32 {
            self.call(ACCESSIBLE, "GetState", &()).and_then(|m| m.body().deserialize::<Vec<u32>>().ok()).and_then(|s| s.first().copied()).unwrap_or_default()
        }

        pub fn showing(&self) -> bool {
            self.states() & (1 << 25) != 0
        }
        pub fn selected(&self) -> bool {
            self.states() & (1 << 23) != 0
        }
        pub fn focused(&self) -> bool {
            self.states() & (1 << 12) != 0
        }
        pub fn toggled(&self) -> bool {
            self.states() & ((1 << 20) | (1 << 4)) != 0
        }
        pub fn expanded(&self) -> Option<bool> {
            let state = self.states();
            (state & (1 << 9) != 0).then_some(state & (1 << 10) != 0)
        }

        pub fn focus(&self) -> bool {
            self.call("org.a11y.atspi.Component", "GrabFocus", &()).and_then(|m| m.body().deserialize().ok()).unwrap_or(false)
        }

        pub fn press(&self) -> bool {
            self.call("org.a11y.atspi.Action", "DoAction", &(0i32,)).and_then(|m| m.body().deserialize().ok()).unwrap_or(false)
        }
    }

    pub fn active(window: &Window) -> bool {
        plasma::active().is_some_and(|w| w.uuid == window.uuid && !private_window(&w.title))
    }

    pub fn bring_forward(window: &Window) -> Result<(), String> {
        if active(window) {
            Ok(())
        } else {
            crate::winctl::to_front(window)
        }
    }

    pub fn key(name: &str) -> Result<(), String> {
        match name {
            "faster" | "slower" => {
                let german = matches!(plasma::layout().as_str(), "de" | "at" | "ch");
                if german {
                    plasma::chord(if name == "faster" { &[42] } else { &[] }, 86)
                } else {
                    plasma::chord(&[42], if name == "faster" { 52 } else { 51 })
                }
            }
            _ => plasma::press(name),
        }
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::win32;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    pub type Window = win32::WindowInfo;
    struct Apartment;
    pub struct Desktop(IUIAutomation, IUIAutomationCondition, Apartment);
    #[derive(Clone)]
    pub struct Node(IUIAutomationElement, IUIAutomationCondition);

    impl Desktop {
        pub fn connect() -> Result<Self, String> {
            // SAFETY: the desktop, its controls and the COM initialisation stay on this thread.
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(|e| e.to_string())?;
                let apartment = Apartment;
                let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
                let condition = automation.CreateTrueCondition().map_err(|e| e.to_string())?;
                Ok(Self(automation, condition, apartment))
            }
        }

        pub fn windows(&self) -> Vec<(Window, Node)> {
            win32::app_windows()
                .into_iter()
                .filter(|w| is_browser(&w.process) && !private_window(&w.title))
                .filter_map(|w| {
                    // SAFETY: a visible window handle. A window that has since closed fails the lookup.
                    let node = unsafe { self.0.ElementFromHandle(HWND(w.hwnd)).ok()? };
                    Some((w, Node(node, self.1.clone())))
                })
                .collect()
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: paired with the successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }

    impl Node {
        pub fn children(&self) -> Vec<Self> {
            // SAFETY: UI Automation owns its returned elements. A stale node has no children.
            unsafe {
                let Ok(items) = self.0.FindAll(TreeScope_Children, &self.1) else { return Vec::new() };
                (0..items.Length().unwrap_or(0)).filter_map(|i| items.GetElement(i).ok().map(|item| Self(item, self.1.clone()))).collect()
            }
        }

        pub fn name(&self) -> String {
            unsafe { self.0.CurrentName().map(|s| s.to_string()).unwrap_or_default() }
        }

        pub fn range(&self) -> Option<(f64, f64)> {
            unsafe {
                let slider = self.0.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId).ok()?;
                Some((slider.CurrentValue().ok()?, slider.CurrentMaximum().ok()?))
            }
        }

        pub fn role(&self) -> Role {
            match unsafe { self.0.CurrentControlType() } {
                Ok(t) if t == UIA_TabItemControlTypeId => Tab,
                Ok(t) if t == UIA_DocumentControlTypeId => Document,
                Ok(t)
                    if t == UIA_WindowControlTypeId
                        || (t == UIA_GroupControlTypeId && unsafe { self.0.CurrentAriaRole().is_ok_and(|s| s.to_string() == "dialog") }) =>
                {
                    Dialog
                }
                Ok(t) if t == UIA_HyperlinkControlTypeId => Link,
                Ok(t) if t == UIA_ButtonControlTypeId || t == UIA_CheckBoxControlTypeId => Button,
                Ok(t) if t == UIA_MenuItemControlTypeId || t == UIA_RadioButtonControlTypeId => MenuItem,
                Ok(t) if t == UIA_SliderControlTypeId => Slider,
                _ => Other,
            }
        }

        pub fn url(&self, _link: bool) -> String {
            // Firefox and Chromium expose document and hyperlink addresses as values.
            unsafe {
                self.0
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|p| p.CurrentValue())
                    .ok()
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        self.0.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId).and_then(|p| p.CurrentValue()).ok()
                    })
                    .map(|s| s.to_string())
                    .unwrap_or_default()
            }
        }

        pub fn showing(&self) -> bool {
            unsafe { self.0.CurrentIsOffscreen().is_ok_and(|b| !b.as_bool()) }
        }
        pub fn focused(&self) -> bool {
            unsafe { self.0.CurrentHasKeyboardFocus().is_ok_and(|b| b.as_bool()) }
        }
        pub fn focus(&self) -> bool {
            unsafe { self.0.SetFocus().is_ok() }
        }
        pub fn selected(&self) -> bool {
            unsafe {
                self.0
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    .and_then(|s| s.CurrentIsSelected())
                    .is_ok_and(|b| b.as_bool())
            }
        }
        pub fn toggled(&self) -> bool {
            unsafe {
                self.0
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .and_then(|t| t.CurrentToggleState())
                    .is_ok_and(|s| s == ToggleState_On)
            }
        }
        pub fn expanded(&self) -> Option<bool> {
            unsafe {
                let menu = self.0.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId).ok()?;
                let state = menu.CurrentExpandCollapseState().ok()?;
                (state != ExpandCollapseState_LeafNode).then_some(state == ExpandCollapseState_Expanded)
            }
        }
        pub fn press(&self) -> bool {
            unsafe {
                if self.role() == Tab {
                    if let Ok(item) = self.0.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
                        return item.Select().is_ok();
                    }
                }
                match self.0.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                    Ok(p) => p.Invoke().is_ok(),
                    Err(_) => self
                        .0
                        .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
                        .and_then(|p| p.DoDefaultAction())
                        .is_ok(),
                }
            }
        }
    }

    pub fn active(window: &Window) -> bool {
        win32::is_foreground(window.hwnd)
    }
    pub fn bring_forward(window: &Window) -> Result<(), String> {
        if active(window) {
            Ok(())
        } else {
            crate::winctl::bring_to_front(window)
        }
    }
    pub fn key(name: &str) -> Result<(), String> {
        let (held, key): (&[VIRTUAL_KEY], _) = match name {
            "shift+n" => (&[VK_SHIFT], VK_N),
            "shift+p" => (&[VK_SHIFT], VK_P),
            "ctrl+right" => (&[VK_CONTROL], VK_RIGHT),
            "ctrl+left" => (&[VK_CONTROL], VK_LEFT),
            "up" => (&[], VK_UP),
            "down" => (&[], VK_DOWN),
            "left" => (&[], VK_LEFT),
            "right" => (&[], VK_RIGHT),
            "faster" => (&[VK_SHIFT], VK_OEM_PERIOD),
            "slower" => (&[VK_SHIFT], VK_OEM_COMMA),
            _ if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() => (&[], VIRTUAL_KEY(name.as_bytes()[0].to_ascii_uppercase() as u16)),
            _ => return Err("I don't know that player key, Sir.".into()),
        };
        win32::send_chord(held, key)
    }
}
