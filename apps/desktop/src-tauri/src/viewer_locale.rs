//! Local language preference propagated only to newly spawned native viewers.
use std::sync::atomic::{AtomicU8,Ordering};
use remote_ex_desktop_features::viewer_ui::{Locale,Theme};
use tauri::WebviewWindow;
static LOCALE:AtomicU8=AtomicU8::new(0);
static THEME:AtomicU8=AtomicU8::new(0);
pub(crate) fn current_theme()->Theme{Theme::from_index(THEME.load(Ordering::Acquire))}
pub(crate) fn current()->Locale{Locale::from_index(LOCALE.load(Ordering::Acquire))}
#[tauri::command]
pub fn set_viewer_locale(window:WebviewWindow,locale:String)->Result<(),String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    let locale=Locale::parse(&locale).ok_or("Unsupported local language")?;
    LOCALE.store(locale as u8,Ordering::Release);Ok(())
}
#[tauri::command]
pub fn set_viewer_theme(window:WebviewWindow,theme:String)->Result<(),String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    let theme=Theme::parse(&theme).ok_or("Unsupported local theme")?;
    THEME.store(theme as u8,Ordering::Release);Ok(())
}
