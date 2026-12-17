//! El icono de una pieza de Dotrino en la bandeja del sistema (Linux y Windows).
//!
//! Lo lanza la pieza (un daemon) como hijo con la entrada por tubería, y vive lo que vive esa
//! tubería: cuando la pieza se va, la entrada llega a su fin y el icono se quita. Así el icono
//! está exactamente mientras la pieza corre, sin preguntarle nada.
//!
//! - Clic: `on_activate`. Menú: `items`.
//! - [`run`] devuelve [`NO_TRAY_EXIT`] si en esta sesión no puede haber icono (sin escritorio):
//!   quien lo lanzó entonces no lo vuelve a lanzar.
//!
//! Sacado del icono de la bóveda (`dotrino-vault/desktop/src/tray.rs`), que lo usa igual.

#![cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code, unused_variables))]

use std::sync::Arc;

/// El código que entiende quien lo lanzó como «aquí no hay bandeja».
pub const NO_TRAY_EXIT: i32 = 3;

/// Lo que se hace al pulsar.
pub type Action = Arc<dyn Fn() + Send + Sync>;

/// Una entrada del menú.
#[derive(Clone)]
pub struct Item {
    pub label: String,
    pub action: Action,
}

/// El icono: qué se llama, qué pinta y qué hace.
#[derive(Clone)]
pub struct Tray {
    /// Identificador estable (`dotrino-vault`, `dotrino-node`). En Linux es también el nombre
    /// del icono en el tema.
    pub id: String,
    pub title: String,
    /// La segunda línea de la ayuda («La bóveda está en marcha»).
    pub status: String,
    /// El PNG del icono.
    pub icon_png: &'static [u8],
    /// Al hacer clic en el icono.
    pub on_activate: Option<Action>,
    pub items: Vec<Item>,
}

/// El icono a `size` px, en RGBA.
fn icon_rgba(png: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(png).ok()?;
    let img = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

// ---------------------------------- Linux -----------------------------------

#[cfg(target_os = "linux")]
struct Sni {
    tray: Tray,
    icons: Vec<ksni::Icon>,
    theme_path: String,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for Sni {
    fn id(&self) -> String {
        self.tray.id.clone()
    }
    fn title(&self) -> String {
        self.tray.title.clone()
    }
    // Tres formas del mismo icono, porque cada panel lee una: el indicador de Ayatana (XFCE,
    // Ubuntu) ignora los píxeles y busca el NOMBRE, primero en `icon_theme_path` y después en
    // el tema; KDE usa los píxeles.
    fn icon_name(&self) -> String {
        self.tray.id.clone()
    }
    fn icon_theme_path(&self) -> String {
        self.theme_path.clone()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.tray.title.clone(), description: self.tray.status.clone(), ..Default::default() }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        if let Some(a) = &self.tray.on_activate {
            a()
        }
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.tray
            .items
            .iter()
            .map(|it| {
                let action = it.action.clone();
                ksni::menu::StandardItem { label: it.label.clone(), activate: Box::new(move |_: &mut Self| action()), ..Default::default() }.into()
            })
            .collect()
    }
    // Sin panel (aún no arrancó, o se reinicia) el icono espera a que vuelva.
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        true
    }
}

/// ARGB32 en orden de red, que es lo que pide StatusNotifierItem.
#[cfg(target_os = "linux")]
fn sni_icon(png: &[u8], size: u32) -> Option<ksni::Icon> {
    let (rgba, w, h) = icon_rgba(png, size)?;
    let data = rgba.chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
    Some(ksni::Icon { width: w as i32, height: h as i32, data })
}

/// Deja `<id>.png` en una carpeta propia para `icon_theme_path`. Va bajo
/// `~/.local/share/dotrino`, la única carpeta del home que una unidad de systemd con el home de
/// solo lectura deja escribir. Si no se puede, queda el icono del tema.
#[cfg(target_os = "linux")]
fn write_theme_icon(id: &str, png: &[u8]) -> String {
    let Some(home) = std::env::var_os("HOME") else { return String::new() };
    let dir = std::path::PathBuf::from(home).join(".local/share/dotrino/tray-icon");
    let ok = icon_rgba(png, 64)
        .and_then(|(rgba, w, h)| image::RgbaImage::from_raw(w, h, rgba))
        .is_some_and(|img| std::fs::create_dir_all(&dir).is_ok() && img.save(dir.join(format!("{id}.png"))).is_ok());
    if ok { dir.to_string_lossy().into_owned() } else { String::new() }
}

/// Pinta el icono hasta que se cierre la entrada. Devuelve el código de salida.
#[cfg(target_os = "linux")]
pub fn run(tray: Tray) -> i32 {
    use ksni::TrayMethods;
    use tokio::io::AsyncReadExt;
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return 1 };
    rt.block_on(async {
        let icons = [22, 32, 48, 64].into_iter().filter_map(|s| sni_icon(tray.icon_png, s)).collect();
        let theme_path = write_theme_icon(&tray.id, tray.icon_png);
        // El panel puede no estar todavía (la pieza arranca al entrar): se espera, no se falla.
        let handle = match (Sni { tray, icons, theme_path }).assume_sni_available(true).spawn().await {
            Ok(h) => h,
            Err(e) => {
                eprintln!("tray: {e}");
                return NO_TRAY_EXIT;
            }
        };
        let mut stdin = tokio::io::stdin();
        let mut buf = [0u8; 256];
        while matches!(stdin.read(&mut buf).await, Ok(n) if n > 0) {}
        handle.shutdown().await;
        0
    })
}

// --------------------------------- Windows ----------------------------------

#[cfg(windows)]
pub fn run(tray: Tray) -> i32 {
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage};

    let Some(icon) = icon_rgba(tray.icon_png, 32).and_then(|(rgba, w, h)| Icon::from_rgba(rgba, w, h).ok()) else { return 1 };
    let menu = Menu::new();
    let mut entries = Vec::new();
    for it in &tray.items {
        let mi = MenuItem::new(&it.label, true, None);
        if menu.append(&mi).is_err() {
            return 1;
        }
        entries.push((mi.id().clone(), it.action.clone()));
    }
    let icon = match TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip(format!("{} · {}", tray.title, tray.status))
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
    {
        Ok(t) => t,
        Err(_) => return NO_TRAY_EXIT,
    };

    let gone = Arc::new(AtomicBool::new(false));
    {
        let gone = gone.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 256];
            let mut stdin = std::io::stdin();
            while matches!(stdin.read(&mut buf), Ok(n) if n > 0) {}
            gone.store(true, Ordering::SeqCst);
        });
    }

    while !gone.load(Ordering::SeqCst) {
        // Los mensajes de la ventana oculta del icono (clics, menú, explorador reiniciado).
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if let Some((_, a)) = entries.iter().find(|(id, _)| *id == ev.id) {
                a()
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                if let Some(a) = &tray.on_activate {
                    a()
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    drop(icon);
    0
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn run(_tray: Tray) -> i32 {
    NO_TRAY_EXIT
}
