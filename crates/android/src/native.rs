mod settings;

use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{JNIEnv, JavaVM};
use ndk::native_window::NativeWindow;
use rune::TouchPhase;

use crate::host::{Effect, Host, Insets, Surface};
use crate::{keys, logcat};

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

static VIEW: Mutex<Option<(JavaVM, GlobalRef)>> = Mutex::new(None);
static WAKE_QUEUED: AtomicBool = AtomicBool::new(false);

fn view() -> std::sync::MutexGuard<'static, Option<(JavaVM, GlobalRef)>> {
    VIEW.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wake_from_any_thread() {
    if WAKE_QUEUED.swap(true, Ordering::AcqRel) {
        return;
    }
    let guard = view();
    let posted = guard.as_ref().is_some_and(|(vm, view)| {
        vm.attach_current_thread_permanently()
            .is_ok_and(|mut env| call(&mut env, view, "postWake", "()V", &[]))
    });
    if !posted {
        WAKE_QUEUED.store(false, Ordering::Release);
    }
}

fn call(env: &mut JNIEnv, view: &JObject, name: &str, sig: &str, args: &[JValue]) -> bool {
    let called = env.call_method(view, name, sig, args);
    settled(env, name, called).is_some()
}

fn settled<T>(env: &mut JNIEnv, name: &str, called: jni::errors::Result<T>) -> Option<T> {
    match called {
        Ok(value) => Some(value),
        Err(e) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            eprintln!("horde: {name}: {e}");
            None
        }
    }
}

fn call_with_text(env: &mut JNIEnv, view: &JObject, name: &str, text: String) {
    let made = env.new_string(text);
    if let Some(text) = settled(env, name, made) {
        let args = [JValue::Object(&text)];
        call(env, view, name, "(Ljava/lang/String;)V", &args);
    }
}

fn text_of(env: &mut JNIEnv, text: &JString) -> String {
    if text.is_null() {
        return String::new();
    }
    env.get_string(text).map(String::from).unwrap_or_default()
}

fn with_host<R>(env: &mut JNIEnv, f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    let (result, effects) = HOST.with(|slot| {
        let mut slot = slot.borrow_mut();
        let host = slot.as_mut()?;
        let result = f(host);
        Some((result, host.take_effects()))
    })?;
    perform(env, effects);
    Some(result)
}

fn perform(env: &mut JNIEnv, effects: Vec<Effect>) {
    if effects.is_empty() {
        return;
    }
    let Some(view) = view().as_ref().map(|(_, view)| view.clone()) else {
        return;
    };
    for effect in effects {
        match effect {
            Effect::Frame => {
                call(env, &view, "scheduleFrame", "()V", &[]);
            }
            Effect::WakeAfter(secs) => {
                let ms = (secs * 1000.0).ceil().clamp(1.0, 86_400_000.0) as jlong;
                call(env, &view, "wakeAfter", "(J)V", &[JValue::Long(ms)]);
            }
            Effect::Keyboard(on) => {
                call(
                    env,
                    &view,
                    "showKeyboard",
                    "(Z)V",
                    &[JValue::Bool(on.into())],
                );
            }
            Effect::Copy(text) => call_with_text(env, &view, "copy", text),
            Effect::OpenSettings(pages) => {
                let pages = serde_json::to_string(&pages).expect("pages always serialize");
                call_with_text(env, &view, "openSettings", pages);
            }
            Effect::SettingsChanged => {
                call(env, &view, "settingsChanged", "()V", &[]);
            }
            Effect::PickFonts => {
                call(env, &view, "pickFonts", "()V", &[]);
            }
            Effect::Paste(address) => {
                let read = env
                    .call_method(&view, "clipboardText", "()Ljava/lang/String;", &[])
                    .and_then(|v| v.l());
                if let Some(text) = settled(env, "clipboardText", read) {
                    let text = text_of(env, &JString::from(text));
                    with_host(env, |host| host.pasted(address.as_deref(), text));
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeCreate(
    mut env: JNIEnv,
    this: JObject,
    folder: JString,
    device_name: JString,
    since_launch_ms: jlong,
) {
    logcat::install();
    let (Ok(vm), Ok(global)) = (env.get_java_vm(), env.new_global_ref(&this)) else {
        eprintln!("horde: the view has no Java VM");
        return;
    };
    *view() = Some((vm, global));
    if with_host(&mut env, Host::view_replaced).is_some() {
        return;
    }
    let since = Duration::from_millis(since_launch_ms.max(0) as u64);
    let launched = Instant::now()
        .checked_sub(since)
        .unwrap_or_else(Instant::now);
    let folder = text_of(&mut env, &folder);
    let device_name = text_of(&mut env, &device_name);
    let host = Host::new(
        Path::new(&folder),
        &device_name,
        launched,
        Arc::new(wake_from_any_thread),
    );
    HOST.with(|slot| *slot.borrow_mut() = Some(host));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSurfaceCreated(
    mut env: JNIEnv,
    _: JObject,
    surface: JObject,
    width: jint,
    height: jint,
    density: jfloat,
    dark: jboolean,
) {
    let window = unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) };
    let Some(window) = window else {
        eprintln!("horde: the surface has no native window");
        return;
    };
    let surface = Surface {
        window,
        size: (width as f32 / density, height as f32 / density),
        scale: density,
        dark: dark != 0,
    };
    with_host(&mut env, |host| host.attach(surface));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSurfaceChanged(
    mut env: JNIEnv,
    _: JObject,
    width: jint,
    height: jint,
    density: jfloat,
) {
    let size = (width as f32 / density, height as f32 / density);
    with_host(&mut env, |host| host.resize(size, density));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSurfaceDestroyed(
    mut env: JNIEnv,
    _: JObject,
) {
    with_host(&mut env, Host::detach);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeFrame(mut env: JNIEnv, _: JObject) {
    with_host(&mut env, Host::frame);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeWake(mut env: JNIEnv, _: JObject) {
    WAKE_QUEUED.store(false, Ordering::Release);
    with_host(&mut env, Host::wake);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeInsets(
    mut env: JNIEnv,
    _: JObject,
    top: jint,
    right: jint,
    bottom: jint,
    left: jint,
    keyboard: jint,
    density: jfloat,
) {
    let insets = Insets {
        safe: [top, right, bottom, left].map(|px| px as f32 / density),
        keyboard: keyboard as f32 / density,
    };
    with_host(&mut env, |host| host.insets(insets));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeConfiguration(
    mut env: JNIEnv,
    _: JObject,
    dark: jboolean,
    hardware_keyboard: jboolean,
) {
    with_host(&mut env, |host| {
        host.dark(dark != 0);
        host.hardware_keyboard(hardware_keyboard != 0);
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeFocus(
    mut env: JNIEnv,
    _: JObject,
    focused: jboolean,
) {
    with_host(&mut env, |host| host.focus(focused != 0));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeTouch(
    mut env: JNIEnv,
    _: JObject,
    phase: jint,
    pointer: jint,
    x: jfloat,
    y: jfloat,
    time_ms: jlong,
) {
    let phase = match phase {
        0 => TouchPhase::Started,
        1 => TouchPhase::Moved,
        2 => TouchPhase::Ended,
        _ => TouchPhase::Cancelled,
    };
    let time = time_ms as f64 / 1000.0;
    with_host(&mut env, |host| {
        host.touch(pointer as u64, phase, (x, y), time)
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeKey(
    mut env: JNIEnv,
    _: JObject,
    key_code: jint,
    meta: jint,
    typed: jint,
    unmodified: jint,
    down: jboolean,
    repeat: jboolean,
) -> jboolean {
    let raw = keys::raw(key_code, meta, typed, unmodified);
    with_host(&mut env, |host| host.key(&raw, down != 0, repeat != 0))
        .unwrap_or(false)
        .into()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeText(
    mut env: JNIEnv,
    _: JObject,
    text: JString,
) {
    let text = text_of(&mut env, &text);
    with_host(&mut env, |host| host.text(&text));
}
